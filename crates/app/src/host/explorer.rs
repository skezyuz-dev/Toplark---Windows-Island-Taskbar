//! Hides Windows' own taskbars, reserves space for ours, and always puts things back.
//!
//! While hidden, a marker file holds the original taskbar state. Whoever finds the marker without a
//! running Toplark restores it: we do on exit, panic and logoff; `toplark --guard` does when we are
//! killed; the next start does if both died.
use super::sys;
use crate::place::Px;
use std::path::PathBuf;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn marker() -> PathBuf {
    sys::data_dir().join("taskbar.hidden")
}

fn is_bar(h: HWND) -> bool {
    matches!(sys::class_name(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") && !sys::is_ours(h)
}

/// Explorer's taskbars. Our tray helper owns a window of the same class that sits in front of
/// Explorer's, so a plain FindWindow would return that one.
fn windows_taskbars() -> Vec<HWND> {
    let mut v = vec![];
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = None;
        // SAFETY: plain lookups; the loop ends when no further window is found.
        while let Ok(h) = unsafe { FindWindowExW(None, after, class, None) } {
            if h.is_invalid() {
                break;
            }
            if !sys::is_ours(h) {
                v.push(h);
            }
            after = Some(h);
        }
    }
    v
}

/// Hides one taskbar. Explorer slides an auto-hidden bar back in when the pointer touches the
/// screen's edge, so it is also clipped to nothing: then it can be neither seen nor clicked.
fn put_away(h: HWND) {
    // SAFETY: showing is asynchronous and a hung Explorer is skipped, so it cannot hang us.
    // Windows owns the region once SetWindowRgn succeeded.
    unsafe {
        _ = ShowWindowAsync(h, SW_HIDE);
        let mut r = RECT::default();
        if GetWindowRgnBox(h, &mut r) != NULLREGION && !IsHungAppWindow(h).as_bool() {
            let none = CreateRectRgn(0, 0, 0, 0);
            if SetWindowRgn(h, Some(none), true) == 0 {
                _ = DeleteObject(none.into());
            }
        }
    }
}

fn bar_state(set: Option<u32>) -> u32 {
    let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
    // SAFETY: the structure carries its size.
    unsafe {
        d.hWnd = windows_taskbars().first().copied().unwrap_or_default();
        match set {
            Some(s) => {
                d.lParam = LPARAM(s as isize);
                SHAppBarMessage(ABM_SETSTATE, &mut d) as u32
            }
            None => SHAppBarMessage(ABM_GETSTATE, &mut d) as u32,
        }
    }
}

pub fn hide() {
    let m = marker();
    if !m.exists() {
        // Without the marker nobody could restore the taskbar, so do not hide it.
        if std::fs::write(&m, bar_state(None).to_string()).is_err() {
            return;
        }
    }
    // Auto-hide makes Windows give up the space it reserves.
    bar_state(Some(ABS_AUTOHIDE));
    rehide();
}

/// Explorer shows its bar again on some events (new screens, notifications).
pub fn rehide() {
    for h in windows_taskbars() {
        put_away(h);
    }
}

/// Safe to call at any time, from any thread; does nothing when nothing was hidden.
pub fn restore() {
    let m = marker();
    let Ok(s) = std::fs::read_to_string(&m) else { return };
    for h in windows_taskbars() {
        // SAFETY: see `put_away`. Without a region the whole window shows again.
        unsafe {
            if !IsHungAppWindow(h).as_bool() {
                SetWindowRgn(h, None, true);
            }
            _ = ShowWindowAsync(h, SW_SHOWNOACTIVATE);
        }
    }
    bar_state(Some(s.trim().parse().unwrap_or(0)));
    _ = std::fs::remove_file(m);
}

/// `toplark --guard <pid>`: waits for that process to end, then restores.
pub fn guard(pid: u32) {
    // SAFETY: the handle is closed by `Owned`.
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let h = sys::Owned(h);
            WaitForSingleObject(h.0, INFINITE);
        }
    }
    restore();
}

/// Tells us when Explorer shows its taskbar.
pub struct ShowWatch(HWINEVENTHOOK);
impl ShowWatch {
    pub fn new() -> Option<ShowWatch> {
        unsafe extern "system" fn shown(_: HWINEVENTHOOK, _: u32, h: HWND, obj: i32, _: i32, _: u32, _: u32) {
            if obj == OBJID_WINDOW.0 && is_bar(h) {
                put_away(h);
            }
        }
        // SAFETY: out-of-context hook limited to the taskbar's thread; removed in Drop.
        unsafe {
            let bar = *windows_taskbars().first()?;
            let mut pid = 0;
            let tid = GetWindowThreadProcessId(bar, Some(&mut pid));
            let h = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(shown), pid, tid, WINEVENT_OUTOFCONTEXT);
            (!h.is_invalid()).then_some(ShowWatch(h))
        }
    }
}
impl Drop for ShowWatch {
    fn drop(&mut self) {
        // SAFETY: our hook, on the thread that set it.
        unsafe { _ = UnhookWinEvent(self.0) };
    }
}

/// Screen space reserved for one of our bars, so maximised windows stop at its edge.
pub struct Reserved {
    hwnd: HWND,
    pub area: Px,
    pub edge: u32,
}
impl Reserved {
    pub fn new(hwnd: HWND, edge: u32, area: Px) -> Reserved {
        let mut r = Reserved { hwnd, area: Px::default(), edge };
        r.message(ABM_NEW);
        r.set(edge, area);
        r
    }
    pub fn set(&mut self, edge: u32, area: Px) {
        if (edge, area) != (self.edge, self.area) {
            (self.edge, self.area) = (edge, area);
            self.message(ABM_SETPOS);
        }
    }
    fn message(&self, m: u32) {
        let mut d = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            // Notifications about other bars; the window procedure ignores them.
            uCallbackMessage: WM_APP + 9,
            uEdge: self.edge,
            rc: self.area.to_rect(),
            ..Default::default()
        };
        // SAFETY: the structure carries its size.
        unsafe { SHAppBarMessage(m, &mut d) };
    }
}
impl Drop for Reserved {
    fn drop(&mut self) {
        self.message(ABM_REMOVE);
    }
}
