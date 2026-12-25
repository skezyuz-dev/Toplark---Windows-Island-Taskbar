//! Records the monitor under the pointer, with the PC's sound, to an MP4.
use crate::capture::{file_name, output_folder, pointer};
use crate::ctx::Ctx;
use crate::mp4::Writer;
use crate::spectrum::Loopback;
use crate::util::*;
use toplark_model::{Recording, Update};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{Error, Interface, Result, HSTRING};
use windows::Foundation::Metadata::ApiInformation;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Our own recording is running.
pub fn active() -> bool {
    ACTIVE.load(Relaxed)
}

#[derive(Default)]
pub struct Recorder {
    stop: Option<Arc<AtomicBool>>,
}
impl Recorder {
    pub fn toggle(&mut self, ctx: &Arc<Ctx>) {
        if active() {
            self.stop();
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        ACTIVE.store(true, Relaxed);
        let ctx = ctx.clone();
        spawn("recorder", move || {
            // Also resets the flag if recording panics.
            struct Done(Arc<Ctx>);
            impl Drop for Done {
                fn drop(&mut self) {
                    ACTIVE.store(false, Relaxed);
                    self.0.tx.send(Update::Recording(None));
                }
            }
            let done = Done(ctx.clone());
            let _com = Com::mta();
            let file = output_folder(true).map(|d| d.join(file_name("Recording", "mp4")));
            let r = file.as_deref().ok_or_else(|| Error::from(E_FAIL)).and_then(|f| record(&ctx, f, &stop));
            drop(done);
            match r {
                Ok(()) => ctx.info("Recording saved", "In Videos\\Screen Recordings"),
                Err(e) => {
                    if let Some(f) = file {
                        let _ = std::fs::remove_file(f);
                    }
                    ctx.info("Recording failed", e.message());
                }
            }
        });
    }
    pub fn stop(&mut self) {
        if let Some(s) = self.stop.take() {
            s.store(true, Relaxed);
        }
    }
    /// Stops and gives the file time to be completed.
    pub fn finish(&mut self) {
        self.stop();
        for _ in 0..100 {
            if !active() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn record(ctx: &Ctx, file: &Path, stop: &AtomicBool) -> Result<()> {
    if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
        return Err(Error::new(E_FAIL, "This version of Windows cannot capture the screen."));
    }
    // SAFETY: D3D, WinRT and Media Foundation objects all live on this thread; the device is marked
    // multithread-safe because the encoder uses it from its own threads.
    unsafe {
        let (mut dev, mut dc) = (None, None);
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut dc))?;
        let (Some(dev), Some(dc)) = (dev, dc) else { return Err(E_FAIL.into()) };
        let _ = dev.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        let rt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dev.cast::<IDXGIDevice>()?)?.cast()?;

        let monitor = MonitorFromPoint(pointer(), MONITOR_DEFAULTTONEAREST);
        let item: GraphicsCaptureItem = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForMonitor(monitor)?;
        let full = item.Size()?;
        // Encoders want even sizes.
        let size = (full.Width as u32 & !1, full.Height as u32 & !1);
        if size.0 < 16 || size.1 < 16 {
            return Err(E_FAIL.into());
        }
        let fps = if size.0 * size.1 <= 2560 * 1440 { 60 } else { 30 };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&rt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, full)?;
        let session = pool.CreateCaptureSession(&item)?;
        // Windows 11 can leave out the yellow frame.
        if ApiInformation::IsPropertyPresent(&HSTRING::from("Windows.Graphics.Capture.GraphicsCaptureSession"), &HSTRING::from("IsBorderRequired")).unwrap_or(false) {
            wait(GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless), 3.);
            let _ = session.SetIsBorderRequired(false);
        }

        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        struct Mf;
        impl Drop for Mf {
            fn drop(&mut self) {
                // SAFETY: pairs MFStartup, after every writer is gone.
                unsafe {
                    let _ = MFShutdown();
                }
            }
        }
        let _mf = Mf;
        let (mut token, mut manager) = (0, None);
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.ok_or_else(|| Error::from(E_FAIL))?;
        manager.ResetDevice(&dev, token)?;

        let sound = Loopback::open();
        let rate = sound.as_ref().map(|s| s.rate);
        // Some drivers cannot encode their own textures; go through memory then.
        let (writer, gpu) = match Writer::new(file, size, fps, Some(&manager), rate) {
            Ok(w) => (w, true),
            Err(_) => (Writer::new(file, size, fps, None, rate)?, false),
        };

        session.StartCapture()?;
        let start = Instant::now();
        ctx.tx.send(Update::Recording(Some(Recording { since: start, source: "Screen".into(), live: false })));
        let step = 1. / fps as f64;
        let mut last: Option<Frame> = None;
        let (mut wrote, mut samples) = (0f64, 0u64);
        let mut tick = 0u64;
        let result = (|| -> Result<()> {
            while !stop.load(Relaxed) {
                tick = (tick + 1).max((start.elapsed().as_secs_f64() / step) as u64);
                std::thread::sleep(Duration::from_secs_f64(tick as f64 * step).saturating_sub(start.elapsed()));
                let t = start.elapsed().as_secs_f64();
                let mut fresh = None;
                while let Ok(f) = pool.TryGetNextFrame() {
                    fresh = Some(f);
                }
                if let Some(f) = fresh {
                    let c = f.ContentSize()?;
                    if (c.Width, c.Height) != (full.Width, full.Height) {
                        // The display mode changed; the file cannot change size half-way, so end it here.
                        break;
                    }
                    let tex: ID3D11Texture2D = f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
                    last = Some(Frame::copy(&dev, &dc, &tex, size, gpu)?);
                    let _ = f.Close();
                } else if t - wrote < 0.5 {
                    // A still screen sends nothing; repeating the last frame now and then is enough.
                    continue;
                }
                if let Some(f) = &last {
                    f.write(&writer, t, step)?;
                    wrote = t;
                }
                if let Some(s) = &sound {
                    let mut pcm: Vec<i16> = vec![];
                    let clip = |v: f32| (v.clamp(-1., 1.) * 32767.) as i16;
                    s.read(|l, r| pcm.extend([clip(l), clip(r)]));
                    // Loopback is mute during silence, so fill up or the sound would drift ahead.
                    let due = (t * s.rate as f64) as u64;
                    let have = samples + pcm.len() as u64 / 2;
                    let missing = due.saturating_sub(have + s.rate as u64 / 10);
                    if missing > 0 {
                        let mut v = vec![0i16; missing as usize * 2];
                        v.append(&mut pcm);
                        pcm = v;
                    }
                    writer.sound(&pcm, samples as f64 / s.rate as f64)?;
                    samples += pcm.len() as u64 / 2;
                }
            }
            if let Some(f) = &last {
                f.write(&writer, start.elapsed().as_secs_f64(), step)?;
            }
            Ok(())
        })();
        let _ = session.Close();
        let _ = pool.Close();
        // Finish even after an error: what was recorded so far is worth keeping.
        writer.finish()?;
        if wrote == 0. { result } else { Ok(()) }
    }
}

enum Frame {
    Texture(ID3D11Texture2D),
    Memory(Vec<u8>),
}
impl Frame {
    /// The capture pool reuses its textures, so each frame needs its own copy.
    unsafe fn copy(dev: &ID3D11Device, dc: &ID3D11DeviceContext, from: &ID3D11Texture2D, size: (u32, u32), gpu: bool) -> Result<Frame> {
        // SAFETY: the copy stays inside both textures; mapped rows are read within RowPitch * height.
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            from.GetDesc(&mut d);
            (d.Width, d.Height, d.MiscFlags, d.MipLevels, d.ArraySize) = (size.0, size.1, 0, 1, 1);
            if gpu {
                (d.Usage, d.CPUAccessFlags, d.BindFlags) = (D3D11_USAGE_DEFAULT, 0, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32);
            } else {
                (d.Usage, d.CPUAccessFlags, d.BindFlags) = (D3D11_USAGE_STAGING, D3D11_CPU_ACCESS_READ.0 as u32, 0);
            }
            let mut t = None;
            dev.CreateTexture2D(&d, None, Some(&mut t))?;
            let t = t.ok_or_else(|| Error::from(E_FAIL))?;
            let part = D3D11_BOX { left: 0, top: 0, front: 0, right: size.0, bottom: size.1, back: 1 };
            dc.CopySubresourceRegion(&t, 0, 0, 0, 0, from, 0, Some(&part));
            if gpu {
                return Ok(Frame::Texture(t));
            }
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            dc.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let row = size.0 as usize * 4;
            let mut v = Vec::with_capacity(row * size.1 as usize);
            for y in 0..size.1 as usize {
                v.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), row));
            }
            dc.Unmap(&t, 0);
            Ok(Frame::Memory(v))
        }
    }
    fn write(&self, w: &Writer, at: f64, secs: f64) -> Result<()> {
        match self {
            Frame::Texture(t) => w.texture(t, at, secs),
            Frame::Memory(v) => w.pixels(v, at, secs),
        }
    }
}
