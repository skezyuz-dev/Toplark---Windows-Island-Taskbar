//! The low-level keyboard hook. It runs on its own thread so that a slow frame can never delay
//! typing, and exists only while a feature needs it.
use super::inbox::{Inbox, Mail};
use crate::keys::{Grab, KeyMachine, Pass, VK_LWIN};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static GRAB: AtomicU32 = AtomicU32::new(0);
/// Marks our own injected keys so the hook lets them pass.
const TAG: usize = 0x5045_5243;
/// Unassigned key code: pressing it does nothing in any app.
const UNUSED_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xe8);

struct Ctx {
    keys: KeyMachine,
    inbox: Arc<Inbox>,
}
thread_local!(static CTX: RefCell<Option<Ctx>> = const { RefCell::new(None) });

fn pack(g: Grab) -> u32 {
    g.start as u32 | (g.digits as u32) << 1 | (g.alt_tab as u32) << 2
}

pub struct Hooks {
    thread: u32,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Hooks {
    /// What the hook may take over; cheap enough to call on every foreground change.
    pub fn allow(g: Grab) {
        GRAB.store(pack(g), Ordering::Relaxed);
    }

    pub fn start(inbox: Arc<Inbox>) -> Option<Hooks> {
        let (tx, rx) = std::sync::mpsc::channel();
        let join = std::thread::Builder::new()
            .name("keys".into())
            .spawn(move || {
                CTX.with(|c| *c.borrow_mut() = Some(Ctx { keys: KeyMachine::default(), inbox }));
                // SAFETY: the hook procedure lives in this module; the hook is removed on this same
                // thread after its message loop ends.
                unsafe {
                    let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(super::sys::instance()), 0);
                    _ = tx.send(hook.is_ok().then(|| GetCurrentThreadId()));
                    let Ok(hook) = hook else { return };
                    let mut m = MSG::default();
                    while GetMessageW(&mut m, None, 0, 0).0 > 0 {}
                    _ = UnhookWindowsHookEx(hook);
                }
            })
            .ok()?;
        let thread = rx.recv().ok().flatten()?;
        Some(Hooks { thread, join: Some(join) })
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: the thread owns a message queue by the time `start` returned.
        unsafe { _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(j) = self.join.take() {
            _ = j.join();
        }
    }
}

fn input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if vk == VK_LWIN_KEY || vk == VK_RWIN {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: TAG } },
    }
}
const VK_LWIN_KEY: VIRTUAL_KEY = VIRTUAL_KEY(VK_LWIN as u16);

fn inject(keys: &[INPUT]) -> bool {
    // SAFETY: fully initialised INPUT structures of the stated size.
    unsafe { SendInput(keys, size_of::<INPUT>() as i32) == keys.len() as u32 }
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION `lp` points at this structure.
        let k = unsafe { *(lp.0 as *const KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo != TAG && take(&k, matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN)) {
            return LRESULT(1);
        }
    }
    // SAFETY: passes on exactly what we were given.
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// True when the key must not reach anyone else.
fn take(k: &KBDLLHOOKSTRUCT, down: bool) -> bool {
    CTX.with(|c| {
        let mut c = c.borrow_mut();
        let Some(c) = c.as_mut() else { return false };
        let bits = GRAB.load(Ordering::Relaxed);
        let grab = Grab { start: bits & 1 != 0, digits: bits & 2 != 0, alt_tab: bits & 4 != 0 };
        let held = super::sys::key_held;
        // A release is reported while the key still counts as held, so resync only on presses.
        if down && k.vkCode != VK_LWIN && k.vkCode != VK_RWIN.0 as u32 {
            // Alt itself is not counted as held yet while its own press is reported.
            let alt = held(VK_MENU) || matches!(k.vkCode, 0x12 | 0xa4 | 0xa5);
            if let Some(e) = c.keys.resync(held(VK_LWIN_KEY) || held(VK_RWIN), alt) {
                c.inbox.send(Mail::Hook(e));
            }
        }
        let (pass, event) = c.keys.key(k.vkCode, down, grab);
        let swallow = match pass {
            Pass::Through => false,
            Pass::Swallow => true,
            Pass::SwallowMasked => {
                inject(&[input(UNUSED_KEY, false), input(UNUSED_KEY, true)]);
                true
            }
            // If injection is refused the release must go through, or Win would stay down.
            Pass::ReplaceWinUp => inject(&[input(UNUSED_KEY, false), input(UNUSED_KEY, true), input(VIRTUAL_KEY(k.vkCode as u16), true)]),
        };
        if let Some(e) = event {
            c.inbox.send(Mail::Hook(e));
        }
        swallow
    })
}
