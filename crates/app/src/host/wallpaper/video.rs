//! Looped, muted video frames from Media Foundation, decoded on the GPU when it can.
use super::render::{Gpu, Picture};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::core::{implement, IUnknown, BSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

#[implement(IMFMediaEngineNotify)]
struct Notify(Arc<AtomicBool>);
impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _: usize, _: u32) -> windows::core::Result<()> {
        if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 {
            self.0.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
}

pub struct Video {
    engine: IMFMediaEngine,
    /// The engine only borrows the device through this.
    _manager: IMFDXGIDeviceManager,
    failed: Arc<AtomicBool>,
    playing: bool,
    pts: i64,
    pub frame: Option<Picture>,
}

impl Video {
    pub fn open(gpu: &Gpu, path: &Path) -> windows::core::Result<Video> {
        // SAFETY: COM calls on this thread's objects; out parameters are locals.
        unsafe {
            // Reference-counted by Media Foundation; left running for the life of the process.
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager: IMFDXGIDeviceManager = manager.ok_or_else(windows::core::Error::empty)?;
            manager.ResetDevice(&gpu.device, token)?;
            let mut attr = None;
            MFCreateAttributes(&mut attr, 3)?;
            let attr: IMFAttributes = attr.ok_or_else(windows::core::Error::empty)?;
            let failed = Arc::new(AtomicBool::new(false));
            let notify: IMFMediaEngineNotify = Notify(failed.clone()).into();
            attr.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &windows::core::Interface::cast::<IUnknown>(&notify)?)?;
            attr.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)?;
            attr.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            let factory: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let engine = factory.CreateInstance(MF_MEDIA_ENGINE_FORCEMUTE.0 as u32, &attr)?;
            engine.SetMuted(true)?;
            engine.SetLoop(true)?;
            engine.SetAutoPlay(true)?;
            engine.SetSource(&BSTR::from(path.to_string_lossy().as_ref()))?;
            Ok(Video { engine, _manager: manager, failed, playing: true, pts: -1, frame: None })
        }
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    pub fn play(&mut self, on: bool) {
        if self.playing != on {
            self.playing = on;
            // SAFETY: COM call.
            unsafe { _ = if on { self.engine.Play() } else { self.engine.Pause() } };
        }
    }

    /// Fetches the next frame when it is time for one. True when `frame` changed.
    pub fn tick(&mut self, gpu: &Gpu) -> bool {
        // SAFETY: COM calls; the rectangle matches the texture it refers to.
        unsafe {
            let Ok(pts) = self.engine.OnVideoStreamTick() else { return false };
            if pts == self.pts || !self.engine.HasVideo().as_bool() {
                return false;
            }
            let (mut w, mut h) = (0, 0);
            if self.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)).is_err() || w == 0 || h == 0 {
                return false;
            }
            // More than 4K would only be thrown away by the monitor.
            let k = (3840. / w as f32).min(2160. / h as f32).min(1.);
            let (w, h) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
            if self.frame.as_ref().is_none_or(|f| (f.w, f.h) != (w, h)) {
                self.frame = Picture::target(gpu, w, h).ok();
            }
            let Some(f) = &self.frame else { return false };
            let dst = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
            if self.engine.TransferVideoFrame(&f.texture, None, &dst, None).is_err() {
                return false;
            }
            self.pts = pts;
            true
        }
    }
}
impl Drop for Video {
    fn drop(&mut self) {
        // SAFETY: required before the last release, or worker threads keep the engine alive.
        unsafe { _ = self.engine.Shutdown() };
    }
}
