//! Following the desktop: foreground changes, full-screen apps and "Show desktop".
use super::surfaces::Kind;
use super::window::{push, LayeredWindow, Raw};
use super::{sys, App};
use crate::place::monitor_at;
use toplark_model::*;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Queues a [`Raw::Foreground`] whenever another window comes to the front.
pub struct ForegroundWatch(HWINEVENTHOOK);
impl ForegroundWatch {
    pub fn new() -> ForegroundWatch {
        unsafe extern "system" fn changed(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
            push(h, Raw::Foreground);
        }
        // SAFETY: out-of-context hook, delivered through our message loop; removed in Drop.
        ForegroundWatch(unsafe {
            SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(changed), 0, 0, WINEVENT_OUTOFCONTEXT)
        })
    }
}
impl Drop for ForegroundWatch {
    fn drop(&mut self) {
        // SAFETY: our hook, on the thread that set it.
        unsafe { _ = UnhookWinEvent(self.0) };
    }
}

fn is_desktop(h: HWND) -> bool {
    matches!(sys::class_name(h).as_str(), "Progman" | "WorkerW")
}
/// Whether `a` is above `b` in the window stack.
fn above(a: HWND, b: HWND) -> bool {
    let mut h = a;
    // SAFETY: walks sibling windows; ends at the last one or at an error.
    while let Ok(n) = unsafe { GetWindow(h, GW_HWNDNEXT) } {
        if n == b {
            return true;
        }
        h = n;
    }
    false
}

/// Whether an ordinary app window is open in front of `desk`.
fn app_above(desk: HWND) -> bool {
    let mut h = desk;
    // SAFETY: walks sibling windows with plain getters; ends at the first one or at an error.
    unsafe {
        while let Ok(n) = GetWindow(h, GW_HWNDPREV) {
            h = n;
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            let special = ex & (WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0;
            if special || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || is_desktop(h) {
                continue;
            }
            let (mut cloaked, r) = (0u32, sys::window_rect(h));
            _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            if cloaked == 0 && r.w > 1 && r.h > 1 {
                return true;
            }
        }
    }
    false
}

/// The window that shows the desktop icons.
fn desktop_window() -> Option<HWND> {
    for class in [w!("Progman"), w!("WorkerW")] {
        let mut after = None;
        // SAFETY: plain lookups; the loop ends when no further window is found.
        while let Ok(h) = unsafe { FindWindowExW(None, after, class, None) } {
            // SAFETY: as above.
            if unsafe { FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None) }.is_ok() {
                return Some(h);
            }
            after = Some(h);
        }
    }
    None
}

/// Behind every app, but in front of the desktop itself.
pub fn settle(w: &LayeredWindow) {
    w.set_order(HWND_BOTTOM);
    if let Some(d) = desktop_window().filter(|d| above(*d, w.hwnd)) {
        // SAFETY: a plain getter; without a window in front the top is right above the desktop.
        w.set_order(unsafe { GetWindow(d, GW_HWNDPREV) }.unwrap_or(HWND_TOP));
    }
}
pub fn desktop_in_front() -> bool {
    // SAFETY: no arguments.
    let h = unsafe { GetForegroundWindow() };
    h.is_invalid() || is_desktop(h)
}

impl App {
    /// `h` has just come to the front.
    pub(super) fn front(&mut self, h: HWND) {
        if h.is_invalid() {
            return;
        }
        if sys::is_ours(h) {
            // Settings is an ordinary window, so widgets go behind it as well.
            if self.surfaces.iter().any(|s| s.win.hwnd == h && s.kind == Kind::Settings) {
                self.settle_widgets();
                self.set_desk_front(false);
            }
            return;
        }
        self.set_desk_front(is_desktop(h));
        // The desktop counts too: focus goes back there if it was there.
        self.back = h;
        self.lift_widgets(h);
        self.foreground_changed();
    }

    /// "Show desktop" puts the desktop above all windows, our widgets included. Lift them for as
    /// long as that lasts. A plain click on the desktop must not: apps stay in front of widgets.
    fn lift_widgets(&mut self, front: HWND) {
        let widgets = || self.surfaces.iter().filter(|s| matches!(s.kind, Kind::Widget(_)));
        let Some(first) = widgets().next().map(|s| s.win.hwnd) else { return };
        let covered = is_desktop(front) && above(front, first);
        let up = is_desktop(front) && (self.lifted || covered) && !app_above(front);
        if up != self.lifted {
            for s in widgets() {
                if up { s.win.set_order(HWND_TOPMOST) } else { settle(&s.win) }
            }
        } else if covered && !up {
            widgets().for_each(|s| settle(&s.win));
        }
        self.lifted = up;
    }

    /// Puts every widget back on the desktop, behind all apps.
    pub(super) fn settle_widgets(&mut self) {
        self.lifted = false;
        self.surfaces.iter().filter(|s| matches!(s.kind, Kind::Widget(_))).for_each(|s| settle(&s.win));
    }

    fn set_desk_front(&mut self, on: bool) {
        if std::mem::replace(&mut self.env.desk_front, on) != on && self.env.config.widgets_fade {
            self.surfaces.iter_mut().filter(|s| matches!(s.kind, Kind::Widget(_))).for_each(|s| s.mark());
        }
    }

    pub(super) fn foreground_changed(&mut self) {
        self.full = self.env.state.fullscreen.then(|| {
            // SAFETY: no arguments.
            let r = sys::window_rect(unsafe { GetForegroundWindow() });
            monitor_at(&self.env.monitors, r.x + r.w / 2, r.y + r.h / 2)
        });
        self.sync_grabs();
        self.sync_visibility();
        if self.env.state.fullscreen {
            // Borderless games make themselves topmost; go above them again.
            for s in self.surfaces.iter().filter(|s| s.kind == Kind::Ledge && !s.hidden) {
                s.win.raise(true);
            }
        }
    }

    pub(super) fn sync_visibility(&mut self) {
        let (hide, full) = (self.env.config.games.mode == InGames::Hide, self.full);
        for s in &mut self.surfaces {
            let hidden = match &s.kind {
                Kind::Ledge => hide && full == Some(s.monitor),
                Kind::Bar(_) => full == Some(s.monitor),
                _ => continue,
            };
            if hidden != s.hidden {
                s.hidden = hidden;
                if hidden {
                    s.win.set_visible(false);
                } else {
                    s.mark();
                }
            }
        }
    }
}
