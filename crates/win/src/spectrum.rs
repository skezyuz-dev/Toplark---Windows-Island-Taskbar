//! Listens to what the speakers play and turns it into bars. Runs only while something plays.
use crate::ctx::Ctx;
use crate::logic::spectrum::{Analyzer, BANDS};
use crate::util::*;
use toplark_model::Update;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};

const TICK: Duration = Duration::from_millis(33);
/// Seconds of silence after which the capture stream is closed again.
const QUIET: f32 = 5.;

/// A shared-mode capture of the default output.
pub struct Loopback {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    pub rate: u32,
    channels: usize,
    float: bool,
    bytes: usize,
}
impl Loopback {
    pub fn open() -> Option<Loopback> {
        // SAFETY: the format block is copied before being freed, everything else is owned by COM.
        unsafe {
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let d = e.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None).ok()?;
            let f = client.GetMixFormat().ok()?;
            let r = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, f, None);
            let head = f.read_unaligned();
            let tag = if head.wFormatTag as u32 == WAVE_FORMAT_EXTENSIBLE {
                // The first field of the sub-format GUID is the plain format tag.
                (f as *const WAVEFORMATEXTENSIBLE).read_unaligned().SubFormat.data1
            } else {
                head.wFormatTag as u32
            };
            CoTaskMemFree(Some(f as _));
            r.ok()?;
            let capture = client.GetService().ok()?;
            client.Start().ok()?;
            let bytes = head.wBitsPerSample as usize / 8;
            let l = Loopback { client, capture, rate: head.nSamplesPerSec, channels: head.nChannels as usize, float: tag == 3, bytes };
            (l.channels > 0 && (l.float && bytes == 4 || !l.float && (2..=4).contains(&bytes)) && l.rate > 0).then_some(l)
        }
    }
    /// Hands over everything captured so far as interleaved stereo; `None` when the device went away.
    pub fn read(&self, mut f: impl FnMut(f32, f32)) -> Option<usize> {
        let mut total = 0;
        // SAFETY: WASAPI guarantees `frames * block` readable bytes until ReleaseBuffer.
        unsafe {
            while self.capture.GetNextPacketSize().ok()? > 0 {
                let (mut p, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                self.capture.GetBuffer(&mut p, &mut frames, &mut flags, None, None).ok()?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null();
                let block = self.channels * self.bytes;
                for i in 0..frames as usize {
                    let at = |c: usize| if silent { 0. } else { self.sample(p.add(i * block + c * self.bytes)) };
                    let l = at(0);
                    f(l, if self.channels > 1 { at(1) } else { l });
                }
                total += frames as usize;
                self.capture.ReleaseBuffer(frames).ok()?;
            }
        }
        Some(total)
    }
    /// SAFETY: `p` must point at one sample of this stream's format.
    unsafe fn sample(&self, p: *const u8) -> f32 {
        match (self.float, self.bytes) {
            (true, _) => (p as *const f32).read_unaligned(),
            (_, 2) => (p as *const i16).read_unaligned() as f32 / 32768.,
            (_, 3) => (i32::from_le_bytes([0, *p, *p.add(1), *p.add(2)]) >> 8) as f32 / 8_388_608.,
            _ => (p as *const i32).read_unaligned() as f32 / 2_147_483_648.,
        }
    }
}
impl Drop for Loopback {
    fn drop(&mut self) {
        // SAFETY: stopping a stream we own.
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// Loudness of the default output right now, without opening a stream.
fn output_peak() -> f32 {
    // SAFETY: plain COM calls on this thread.
    unsafe {
        let read = || {
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let m: IAudioMeterInformation = e.GetDefaultAudioEndpoint(eRender, eConsole).ok()?.Activate(CLSCTX_ALL, None).ok()?;
            m.GetPeakValue().ok()
        };
        read().unwrap_or(0.)
    }
}

pub fn run(ctx: Arc<Ctx>) {
    let _com = Com::mta();
    while !ctx.stopping() {
        let wanted = || ctx.cfg().ledge.live_visualizer && (ctx.playing.load(Relaxed) || ctx.sounding.load(Relaxed)) && !ctx.stopping();
        if !wanted() {
            ctx.spectrum.wait(None);
            continue;
        }
        if output_peak() < 1e-4 {
            // A stream is open but nothing is heard: look again in a moment rather than capture silence.
            ctx.spectrum.wait(Some(Duration::from_secs(1)));
            continue;
        }
        let gen = ctx.output_gen.load(Relaxed);
        let Some(l) = Loopback::open() else {
            ctx.spectrum.wait(Some(Duration::from_secs(10)));
            continue;
        };
        let mut a = Analyzer::new(l.rate as f32);
        let mut quiet = 0f32;
        let mut shown = [0f32; BANDS];
        let mut t = now();
        while wanted() && quiet < QUIET && ctx.output_gen.load(Relaxed) == gen {
            std::thread::sleep(TICK);
            let dt = (now() - t) as f32;
            t = now();
            let mut mono = vec![];
            let Some(n) = l.read(|x, y| mono.push((x + y) / 2.)) else { break };
            if n == 0 {
                // Loopback delivers nothing at all during silence.
                mono.resize((dt * l.rate as f32).min(4096.) as usize, 0.);
            }
            a.push(mono.into_iter());
            let bars = a.bars(dt);
            quiet = if bars == [0.; BANDS] { quiet + dt } else { 0. };
            if bars.iter().zip(&shown).any(|(a, b)| (a - b).abs() > 0.004) {
                shown = bars;
                ctx.tx.send(Update::Spectrum(bars.to_vec()));
            }
        }
        ctx.tx.send(Update::Spectrum(vec![]));
    }
}
