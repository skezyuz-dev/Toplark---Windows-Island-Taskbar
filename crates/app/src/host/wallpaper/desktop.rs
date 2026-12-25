//! Finding the place behind the desktop icons.
use crate::host::sys;
use crate::place::Px;
use windows::core::{w, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    /// `None`: no Explorer desktop, use a bottom-most window instead.
    pub parent: Option<HWND>,
    /// Icons window we must stay below (Windows 11 24H2 layout).
    below: Option<HWND>,
}

pub fn find() -> Layer {
    // SAFETY: lookups and one documented-by-use message with a timeout.
    unsafe {
        let Ok(progman) = FindWindowW(w!("Progman"), None) else { return Layer { parent: None, below: None } };
        // Asks Explorer to split wallpaper and icons into two windows.
        SendMessageTimeoutW(progman, 0x052c, WPARAM(0xd), LPARAM(1), SMTO_NORMAL, 1000, None);
        // Since 24H2 both live inside Progman, which then has no surface of its own.
        let raised = GetWindowLongPtrW(progman, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0;
        if let (true, Ok(icons)) = (raised, FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None)) {
            return Layer { parent: Some(progman), below: Some(icons) };
        }
        // Before: the WorkerW right behind the top-level window that holds the icons.
        unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
            // SAFETY: `out` is the local below; the enumeration is synchronous.
            unsafe {
                if FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).is_ok() {
                    if let Ok(worker) = FindWindowExW(None, Some(h), w!("WorkerW"), None) {
                        *(out.0 as *mut HWND) = worker;
                    }
                }
            }
            true.into()
        }
        let mut worker = HWND::default();
        _ = EnumWindows(Some(each), LPARAM(&mut worker as *mut _ as isize));
        Layer { parent: (!worker.is_invalid()).then_some(worker), below: None }
    }
}

impl Layer {
    /// A window covering `area` in this layer. It ignores all input.
    pub fn window(&self, area: Px) -> windows::core::Result<HWND> {
        // Layered: gives the window its own surface even inside a Progman that has none.
        let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        // SAFETY: the class is registered by the caller; the parent may vanish, which only fails the calls.
        unsafe {
            let h = CreateWindowExW(ex, super::CLASS, None, WS_POPUP, area.x, area.y, area.w, area.h, None, None, Some(sys::instance()), None)?;
            _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            let mut at = [POINT { x: area.x, y: area.y }];
            if let Some(p) = self.parent {
                SetWindowLongPtrW(h, GWL_STYLE, WS_CHILD.0 as isize);
                if let Err(e) = SetParent(h, Some(p)) {
                    _ = DestroyWindow(h);
                    return Err(e);
                }
                MapWindowPoints(None, Some(p), &mut at);
            }
            _ = SetWindowPos(h, Some(self.below.unwrap_or(HWND_BOTTOM)), at[0].x, at[0].y, area.w, area.h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            Ok(h)
        }
    }
    pub fn alive(&self) -> bool {
        // SAFETY: only asks.
        self.parent.is_none_or(|p| unsafe { IsWindow(Some(p)).as_bool() })
    }
    /// Lets Explorer paint its own wallpaper again where our windows were.
    pub fn repaint(&self) {
        if let Some(p) = self.parent {
            // SAFETY: only marks the window as needing paint.
            unsafe { _ = RedrawWindow(Some(p), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN) };
        }
    }
}

/// For each monitor area: is its desktop hidden by a maximised or full-screen window?
pub fn covered(areas: &[Px]) -> Vec<bool> {
    struct Look<'a> {
        areas: &'a [Px],
        out: Vec<bool>,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
        // SAFETY: `l` is the local below; the enumeration is synchronous.
        unsafe {
            let l = &mut *(l.0 as *mut Look);
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || sys::is_ours(h) {
                return true.into();
            }
            let r = sys::window_rect(h);
            for (a, c) in l.areas.iter().zip(&mut l.out) {
                // Maximised windows leave out the taskbar, so ask for most of the screen, not all.
                let i = r.intersect(a);
                if *c || (i.w as f32) < a.w as f32 * 0.94 || (i.h as f32) < a.h as f32 * 0.9 {
                    continue;
                }
                let mut cloaked = 0u32;
                _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
                let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
                let see_through = ex & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) != 0;
                *c = cloaked == 0 && !see_through && !matches!(sys::class_name(h).as_str(), "Progman" | "WorkerW");
            }
            l.out.iter().any(|c| !c).into()
        }
    }
    let mut l = Look { areas, out: vec![false; areas.len()] };
    // SAFETY: see above. Stopping early is reported as an error and is fine.
    unsafe { _ = EnumWindows(Some(each), LPARAM(&mut l as *mut _ as isize)) };
    l.out
}
