//! Following the desktop: foreground changes, full-screen apps and "Show desktop".
use super::surfaces::Kind;
use super::window::{push, LayeredWindow, Raw};
use super::{sys, App};
use crate::place::monitor_at;
use std::time::{Duration, Instant};
use toplark_model::*;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Queues a [`Raw::Foreground`] whenever another window comes to the front, and a [`Raw::Restack`]
/// when one opens, is minimised or comes back.
pub struct ForegroundWatch([HWINEVENTHOOK; 3]);
impl ForegroundWatch {
    pub fn new() -> ForegroundWatch {
        unsafe extern "system" fn changed(_: HWINEVENTHOOK, e: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
            // Buttons, menus and tooltips appear all the time; only app windows matter here.
            if e == EVENT_OBJECT_SHOW && (object != OBJID_WINDOW.0 || !is_app(h)) {
                return;
            }
            push(h, if e == EVENT_SYSTEM_FOREGROUND { Raw::Foreground } else { Raw::Restack });
        }
        let hook = |from, to| {
            // SAFETY: out-of-context hook, delivered through our message loop; removed in Drop.
            unsafe { SetWinEventHook(from, to, None, Some(changed), 0, 0, WINEVENT_OUTOFCONTEXT) }
        };
        ForegroundWatch([
            hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            hook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            hook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW),
        ])
    }
}
impl Drop for ForegroundWatch {
    fn drop(&mut self) {
        // SAFETY: our hooks, on the thread that set them.
        self.0.iter().for_each(|h| unsafe { _ = UnhookWinEvent(*h) });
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

fn is_topmost(h: HWND) -> bool {
    // SAFETY: a plain getter.
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}
/// A visible window of an ordinary app: what widgets must never cover.
fn is_app(h: HWND) -> bool {
    // SAFETY: plain getters; `cloaked` outlives the call that fills it.
    unsafe {
        // Parts of windows are reported as well.
        if GetAncestor(h, GA_ROOT) != h {
            return false;
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        // Tool windows, unless they ask for a taskbar button, are helpers of something else.
        let helper = ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 && ex & WS_EX_APPWINDOW.0 == 0;
        if helper || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || is_desktop(h) {
            return false;
        }
        let (mut cloaked, r) = (0u32, sys::window_rect(h));
        _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        cloaked == 0 && r.w > 1 && r.h > 1
    }
}
/// Whether widget `w` covers an app or is covered by the desktop.
fn misplaced(w: HWND, desk: Option<HWND>) -> bool {
    let mut h = w;
    // SAFETY: walks sibling windows; ends at the last one or at an error.
    while let Ok(n) = unsafe { GetWindow(h, GW_HWNDNEXT) } {
        if Some(n) == desk {
            // What lies behind the desktop is out of sight ("Show desktop").
            return false;
        }
        if is_app(n) {
            return true;
        }
        h = n;
    }
    // The end of the stack without meeting the desktop: it is in front of the widget.
    desk.is_some()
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

/// Behind every app, but in front of the desktop itself. "Show desktop" raises the desktop above the
/// apps; this then puts the widget right above it, still behind whatever opens next.
pub fn settle(w: &LayeredWindow) {
    // Also takes away "always on top".
    w.set_order(HWND_BOTTOM);
    let Some(d) = desktop_window().filter(|d| above(*d, w.hwnd)) else { return };
    // SAFETY: a plain getter.
    let before = unsafe { GetWindow(d, GW_HWNDPREV) }.ok();
    // Behind an always-on-top window it would become always on top as well.
    w.set_order(before.filter(|b| !is_topmost(*b) || is_topmost(d)).unwrap_or(HWND_TOP));
    if above(d, w.hwnd) {
        // Windows may refuse the top to a program in the background, but not this way round.
        w.set_order(HWND_TOPMOST);
        w.set_order(HWND_NOTOPMOST);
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
            self.restacked();
            if self.surfaces.iter().any(|s| s.win.hwnd == h && s.kind == Kind::Settings) {
                self.set_desk_front(false);
            }
            return;
        }
        self.set_desk_front(is_desktop(h));
        // The desktop counts too: focus goes back there if it was there.
        self.back = h;
        self.restacked();
        self.foreground_changed();
    }

    /// Windows changed places. The event can come before the change is complete, so look now and
    /// twice more.
    pub(super) fn restacked(&mut self) {
        self.tidy_widgets();
        let now = Instant::now();
        self.tidy = [200, 1000].map(|ms| Some(now + Duration::from_millis(ms)));
    }

    /// Puts widgets back on the desktop if any of them covers an app or is hidden by the desktop.
    pub(super) fn tidy_widgets(&self) {
        let widgets = || self.surfaces.iter().filter(|s| matches!(s.kind, Kind::Widget(_)));
        if widgets().next().is_none() {
            return;
        }
        let desk = desktop_window();
        if widgets().any(|s| misplaced(s.win.hwnd, desk) || is_topmost(s.win.hwnd) && !desk.is_some_and(is_topmost)) {
            widgets().for_each(|s| settle(&s.win));
        }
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
