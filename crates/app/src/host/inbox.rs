//! Mail from other threads to the UI thread. Any number of senders cause one wake-up.
use super::surfaces::Snap;
use crate::keys::HookEvent;
use toplark_model::Update;
use std::mem::discriminant;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_WAKE: u32 = WM_APP + 1;

pub enum Mail {
    Update(Update),
    /// A new picture of what is behind a surface.
    Snap(u32, Snap),
    /// Blurred wallpaper of a monitor.
    Wall(String, Snap),
    Hook(HookEvent),
    /// Pictures of windows for Alt+Tab.
    Thumbs(Vec<(isize, toplark_gfx::Image)>),
}

#[derive(Default)]
pub struct Inbox {
    queue: Mutex<Vec<Mail>>,
    woken: AtomicBool,
    host: AtomicIsize,
}

impl Inbox {
    pub fn set_host(&self, h: HWND) {
        self.host.store(h.0 as isize, Ordering::Release);
        if !self.lock().is_empty() {
            self.wake();
        }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Mail>> {
        // A sender that panicked cannot have left the Vec half-written.
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn send(&self, m: Mail) {
        {
            let mut q = self.lock();
            match &m {
                Mail::Update(u) if replaceable(u) => {
                    let d = discriminant(u);
                    if let Some(old) = q.iter_mut().find(|o| matches!(o, Mail::Update(o) if discriminant(o) == d)) {
                        *old = m;
                        return;
                    }
                }
                Mail::Snap(id, _) => q.retain(|o| !matches!(o, Mail::Snap(i, _) if i == id)),
                _ => {}
            }
            q.push(m);
        }
        self.wake();
    }
    fn wake(&self) {
        let h = self.host.load(Ordering::Acquire);
        if h != 0 && !self.woken.swap(true, Ordering::AcqRel) {
            // SAFETY: posting to a dead window only fails.
            if unsafe { PostMessageW(Some(HWND(h as *mut _)), WM_WAKE, WPARAM(0), LPARAM(0)) }.is_err() {
                self.woken.store(false, Ordering::Release);
            }
        }
    }
    pub fn take(&self) -> Vec<Mail> {
        self.woken.store(false, Ordering::Release);
        std::mem::take(&mut *self.lock())
    }
}

/// Updates that carry the whole new value; only the newest matters.
fn replaceable(u: &Update) -> bool {
    use Update::*;
    !matches!(u, Notify(_) | Copied(..) | Chat(_) | Run(_) | Toast(_) | Stats(_) | Notifications(_))
}
