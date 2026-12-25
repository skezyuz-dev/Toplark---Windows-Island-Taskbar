//! Reading and steering other programs' windows.
use crate::logic::{
    parents::{self, Proc},
    rules::{self, Facts, R},
};
use crate::util::from_wide;
use crate::{hwnd, input, process};
use windows::core::{w, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn title(h: HWND) -> String {
    let mut b = [0u16; 512];
    // SAFETY: for windows of other processes this reads a cached copy and cannot hang.
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
pub fn class(h: HWND) -> String {
    let mut b = [0u16; 128];
    // SAFETY: the slice carries its length.
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
pub fn facts(h: HWND) -> Facts {
    // SAFETY: plain getters; a window that vanished yields zeros, which the rules reject.
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return Facts::default();
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        Facts {
            visible: true,
            cloaked: cloaked != 0,
            owned: GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()),
            tool_window: ex & WS_EX_TOOLWINDOW.0 != 0,
            app_window: ex & WS_EX_APPWINDOW.0 != 0,
            no_activate: ex & WS_EX_NOACTIVATE.0 != 0,
            tab_deleted: !GetPropW(h, w!("ITaskList_Deleted")).is_invalid(),
            title_empty: GetWindowTextLengthW(h) == 0,
            class: class(h),
        }
    }
}
/// Front to back.
pub fn top_level() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: `l` is the vector below, alive during the enumeration.
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut v: Vec<HWND> = vec![];
    // SAFETY: see above; EnumWindows is synchronous.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

pub fn window_aumid(h: HWND, pid: u32) -> Option<String> {
    // SAFETY: COM call; the PROPVARIANT frees itself.
    let own = unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(h).and_then(|s| s.GetValue(&PKEY_AppUserModel_ID)) };
    own.ok().map(|v| v.to_string()).filter(|s| !s.is_empty()).or_else(|| process::aumid(pid))
}

pub fn window_rect(h: HWND) -> R {
    let mut r = RECT::default();
    // SAFETY: valid out pointers; the frame bounds leave out the invisible resize border.
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, std::mem::size_of::<RECT>() as u32).is_err() {
            let _ = GetWindowRect(h, &mut r);
        }
    }
    R { l: r.left, t: r.top, r: r.right, b: r.bottom }
}
/// Bounds and device name of the window's monitor.
pub fn monitor(h: HWND) -> (R, String) {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: cbSize announces the extended struct.
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i as *mut _ as *mut MONITORINFO);
    }
    let r = i.monitorInfo.rcMonitor;
    (R { l: r.left, t: r.top, r: r.right, b: r.bottom }, from_wide(&i.szDevice))
}

/// (maximized, fullscreen)
pub fn cover(h: HWND) -> (bool, bool) {
    // SAFETY: plain getters.
    let (zoomed, caption, shown) = unsafe {
        (
            IsZoomed(h).as_bool(),
            GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0,
            IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool(),
        )
    };
    if !shown {
        return (false, false);
    }
    let shell = matches!(class(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostLedgeWindow" | "Windows.UI.Core.CoreWindow");
    rules::coverage(window_rect(h), monitor(h).0, zoomed, caption, shell)
}

/// Gives a window the keyboard, restoring it first and preferring its open dialog.
pub fn focus(id: isize) {
    let h = hwnd(id);
    input::claim_input();
    // SAFETY: calls on a window that may be gone fail harmlessly; the Async variant cannot hang.
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        let p = GetLastActivePopup(h);
        let target = if !p.is_invalid() && IsWindowVisible(p).as_bool() { p } else { h };
        if !SetForegroundWindow(target).as_bool() {
            SwitchToThisWindow(target, true);
        }
    }
}
/// What the window's own title-bar buttons do.
pub fn sys_command(id: isize, command: u32) {
    // SAFETY: posting cannot hang.
    unsafe {
        let _ = PostMessageW(Some(hwnd(id)), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0));
    }
}

/// The window a command-line program is running in.
///
/// Classic console windows report the shell as their owner process, so the walk finds them without
/// attaching to the console, which could hand this process a Ctrl+C meant for somebody else.
pub fn host_window(pid: u32) -> Option<isize> {
    let all: Vec<Proc> = process::list(&mut vec![])
        .into_iter()
        .map(|p| Proc { pid: p.pid, parent: p.parent, started: p.started, name: p.name })
        .collect();
    let windows: Vec<(HWND, u32, Facts)> = top_level()
        .into_iter()
        .map(|h| (h, process::window_pid(h.0 as isize), facts(h)))
        .filter(|(_, _, f)| f.visible && !f.owned && !f.cloaked)
        .collect();
    parents::window_hosts(&all, pid).into_iter().find_map(|p| {
        // A real window beats a nameless helper of the same process.
        let of = |good: bool| windows.iter().find(|(_, q, f)| *q == p && rules::on_taskbar(f) == good).map(|w| w.0 .0 as isize);
        of(true).or_else(|| of(false))
    })
}
