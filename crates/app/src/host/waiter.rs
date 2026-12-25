//! Sleeping until a deadline, a message or a signal, whichever comes first.
use super::sys::Owned;
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// An auto-reset event other threads can raise.
pub struct Signal(Owned);
// SAFETY: event handles may be used from any thread.
unsafe impl Send for Signal {}
// SAFETY: as above; SetEvent is thread-safe.
unsafe impl Sync for Signal {}
impl Signal {
    pub fn new() -> Signal {
        // SAFETY: anonymous event with default security. An invalid handle only means no wake-ups.
        Signal(Owned(unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.unwrap_or_default()))
    }
    pub fn raise(&self) {
        // SAFETY: the handle lives as long as self.
        unsafe { _ = SetEvent(self.0 .0) };
    }
    pub fn handle(&self) -> HANDLE {
        self.0 .0
    }
}

pub struct Waiter(Owned);
impl Waiter {
    pub fn new() -> Waiter {
        let access = TIMER_ALL_ACCESS.0;
        // SAFETY: anonymous timer. Before Windows 10 1803 there is no high-resolution flavour.
        let h = unsafe {
            CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, access)
                .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, access))
        };
        Waiter(Owned(h.unwrap_or_default()))
    }

    /// Blocks; without a deadline there is no timer at all, so an idle app causes no wake-ups.
    pub fn wait(&self, until: Option<Instant>, signals: &[HANDLE]) {
        let mut handles = signals.to_vec();
        let mut timeout = INFINITE;
        if let Some(t) = until {
            let left = t.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            // Negative = relative, in 100 ns units.
            let due = -((left.as_nanos() / 100).clamp(1, i64::MAX as u128) as i64);
            // SAFETY: the timer handle lives as long as self.
            if !self.0 .0.is_invalid() && unsafe { SetWaitableTimer(self.0 .0, &due, 0, None, None, false) }.is_ok() {
                handles.push(self.0 .0);
            } else {
                timeout = left.as_millis().clamp(1, 0x7fff_ffff) as u32;
            }
        }
        // SAFETY: all handles are alive for the duration of the call.
        unsafe { MsgWaitForMultipleObjectsEx(Some(&handles), timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }
}
