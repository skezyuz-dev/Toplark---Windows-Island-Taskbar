//! Writes an MP4 (H.264 + AAC) with Media Foundation, on the graphics card where possible.
use std::path::Path;
use windows::core::{Interface, Result, GUID, HSTRING};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Media::MediaFoundation::*;

pub struct Writer {
    w: IMFSinkWriter,
    video: u32,
    audio: Option<u32>,
    rate: u32,
}

fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}
/// Seconds to Media Foundation's 100 ns units.
fn ticks(t: f64) -> i64 {
    (t * 1e7) as i64
}

// SAFETY for this file: every object is created here and used on one thread; buffers are filled within their declared size.
impl Writer {
    /// Frames are BGRA. With `gpu`, they are textures of that device, otherwise memory.
    pub fn new(path: &Path, size: (u32, u32), fps: u32, gpu: Option<&IMFDXGIDeviceManager>, audio_rate: Option<u32>) -> Result<Writer> {
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 4)?;
            let a = a.ok_or(windows::Win32::Foundation::E_FAIL)?;
            a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            if let Some(m) = gpu {
                a.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, m)?;
            }
            let w = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &a)?;
            let kind = |sub: &GUID| -> Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pair(size.0, size.1))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                Ok(t)
            };
            let out = kind(&MFVideoFormat_H264)?;
            let bits = (size.0 as u64 * size.1 as u64 * fps as u64 / 10).clamp(4_000_000, 40_000_000);
            out.SetUINT32(&MF_MT_AVG_BITRATE, bits as u32)?;
            let video = w.AddStream(&out)?;
            let input = kind(&MFVideoFormat_RGB32)?;
            // Positive stride: top row first.
            input.SetUINT32(&MF_MT_DEFAULT_STRIDE, size.0 * 4)?;
            w.SetInputMediaType(video, &input, None)?;

            // AAC takes only these two rates; a recording without sound beats none.
            let audio = audio_rate.filter(|r| matches!(r, 44_100 | 48_000)).and_then(|r| add_audio(&w, r).ok());
            w.BeginWriting()?;
            Ok(Writer { w, video, audio, rate: audio_rate.unwrap_or(0) })
        }
    }
    pub fn texture(&self, t: &ID3D11Texture2D, at: f64, secs: f64) -> Result<()> {
        unsafe {
            let b = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, t, 0, false)?;
            b.SetCurrentLength(b.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
            self.write(self.video, &b, at, secs)
        }
    }
    pub fn pixels(&self, bgra: &[u8], at: f64, secs: f64) -> Result<()> {
        self.write(self.video, &memory(bgra)?, at, secs)
    }
    /// Interleaved 16-bit stereo.
    pub fn sound(&self, pcm: &[i16], at: f64) -> Result<()> {
        let Some(s) = self.audio.filter(|_| !pcm.is_empty()) else { return Ok(()) };
        let bytes: Vec<u8> = pcm.iter().flat_map(|v| v.to_le_bytes()).collect();
        self.write(s, &memory(&bytes)?, at, pcm.len() as f64 / 2. / self.rate as f64)
    }
    fn write(&self, stream: u32, b: &IMFMediaBuffer, at: f64, secs: f64) -> Result<()> {
        unsafe {
            let s = MFCreateSample()?;
            s.AddBuffer(b)?;
            s.SetSampleTime(ticks(at))?;
            s.SetSampleDuration(ticks(secs))?;
            self.w.WriteSample(stream, &s)
        }
    }
    pub fn finish(self) -> Result<()> {
        unsafe { self.w.Finalize() }
    }
}

fn memory(data: &[u8]) -> Result<IMFMediaBuffer> {
    unsafe {
        let b = MFCreateMemoryBuffer(data.len() as u32)?;
        let mut p = std::ptr::null_mut();
        b.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        b.Unlock()?;
        b.SetCurrentLength(data.len() as u32)?;
        Ok(b)
    }
}
fn add_audio(w: &IMFSinkWriter, rate: u32) -> Result<u32> {
    let kind = |sub: &GUID, bytes: u32| -> Result<IMFMediaType> {
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            t.SetGUID(&MF_MT_SUBTYPE, sub)?;
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)?;
            Ok(t)
        }
    };
    unsafe {
        let s = w.AddStream(&kind(&MFAudioFormat_AAC, 20_000)?)?;
        let pcm = kind(&MFAudioFormat_PCM, rate * 4)?;
        pcm.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        w.SetInputMediaType(s, &pcm, None)?;
        Ok(s)
    }
}
