//! Live window pictures for the taskbar previews.
//!
//! DWM does not draw thumbnails into layered windows, and all our surfaces are layered. So each
//! picture gets a small plain window of its own, owned by the preview and floating just above it.
use super::sys;
use crate::place::Px;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Thumb {
    pub source: isize,
    win: HWND,
    id: isize,
    at: Px,
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_NCHITTEST {
        // The preview below belongs to the same thread, so it receives the mouse instead.
        return LRESULT(HTTRANSPARENT as isize);
    }
    // SAFETY: unchanged arguments of a live window.
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

pub fn register_class() {
    // SAFETY: the structure is copied by the call.
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: sys::instance(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: w!("ToplarkThumb"),
            ..Default::default()
        });
    }
}

impl Thumb {
    /// `None` when there is no desktop compositor or the source is gone; the scene's own
    /// placeholder stays visible then.
    pub fn new(owner: HWND, source: isize) -> Option<Thumb> {
        // SAFETY: every failure path destroys what was created; `Drop` undoes the rest.
        unsafe {
            let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            let win =
                CreateWindowExW(ex, w!("ToplarkThumb"), None, WS_POPUP, 0, 0, 1, 1, Some(owner), None, Some(sys::instance()), None).ok()?;
            let Ok(id) = DwmRegisterThumbnail(win, HWND(source as *mut _)) else {
                _ = DestroyWindow(win);
                return None;
            };
            let round = DWMWCP_ROUNDSMALL;
            _ = DwmSetWindowAttribute(win, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), size_of_val(&round) as u32);
            Some(Thumb { source, win, id, at: Px::default() })
        }
    }

    /// Fits the window's picture into `area`, keeping its proportions.
    pub fn place(&mut self, area: Px) {
        // SAFETY: live thumbnail and window handles owned by self.
        unsafe {
            let size = DwmQueryThumbnailSourceSize(self.id).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 || area.is_empty() {
                _ = ShowWindow(self.win, SW_HIDE);
                self.at = Px::default();
                return;
            }
            let k = (area.w as f32 / size.cx as f32).min(area.h as f32 / size.cy as f32);
            let (w, h) = (((size.cx as f32 * k) as i32).max(1), ((size.cy as f32 * k) as i32).max(1));
            let at = Px::new(area.x + (area.w - w) / 2, area.y + (area.h - h) / 2, w, h);
            if at == self.at {
                return;
            }
            self.at = at;
            let p = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT { left: 0, top: 0, right: w, bottom: h },
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            _ = DwmUpdateThumbnailProperties(self.id, &p);
            _ = SetWindowPos(self.win, Some(HWND_TOPMOST), at.x, at.y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}
impl Drop for Thumb {
    fn drop(&mut self) {
        // SAFETY: created in `new`, released once.
        unsafe {
            _ = DwmUnregisterThumbnail(self.id);
            _ = DestroyWindow(self.win);
        }
    }
}
