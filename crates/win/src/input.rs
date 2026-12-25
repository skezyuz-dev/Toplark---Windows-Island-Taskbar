//! Injected keyboard and mouse input.
use crate::logic::keys;
use crate::INJECTED;
use toplark_model::{Button, RemoteInput};
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

fn send(v: &[INPUT]) {
    if !v.is_empty() {
        // SAFETY: a slice of fully initialised INPUTs.
        unsafe {
            SendInput(v, std::mem::size_of::<INPUT>() as i32);
        }
    }
}
fn key(vk: u16, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if keys::is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    // SAFETY: plain mapping call.
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: INJECTED } } }
}

/// Presses the keys in order and releases them in reverse.
pub fn combo(vks: &[u16]) {
    let v: Vec<INPUT> = vks.iter().map(|&k| key(k, false)).chain(vks.iter().rev().map(|&k| key(k, true))).collect();
    send(&v);
}
pub fn tap(vk: u16) {
    combo(&[vk]);
}

/// Lets go of modifiers the user still holds from a hotkey, so they do not join the next combination.
fn release_modifiers() {
    // SAFETY: plain state query.
    let held: Vec<INPUT> =
        [0xA0u16, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C].into_iter().filter(|&k| unsafe { GetAsyncKeyState(k as i32) } < 0).map(|k| key(k, true)).collect();
    send(&held);
}

/// Ctrl+V into the active window.
pub fn paste() {
    release_modifiers();
    combo(&[0x11, b'V' as u16]);
}

/// A key nobody listens to. Afterwards Windows lets this process bring windows forward.
pub fn claim_input() {
    send(&[key(0xE8, true)]);
}

fn text(s: &str) {
    let mut v = vec![];
    for c in s.replace("\r\n", "\n").encode_utf16() {
        if c == b'\n' as u16 {
            v.extend([key(0x0D, false), key(0x0D, true)]);
            continue;
        }
        for up in [false, true] {
            let flags = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
            v.push(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: c, dwFlags: flags, time: 0, dwExtraInfo: INJECTED } } });
        }
    }
    for part in v.chunks(100) {
        send(part);
        if v.len() > 100 {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: INJECTED } } }
}

/// The whole pixels (or wheel units) of `new` plus what was left over last time.
fn whole(slot: usize, x: f32, y: f32) -> (i32, i32) {
    static REST: Mutex<[(f32, f32); 2]> = Mutex::new([(0., 0.); 2]);
    let Ok(mut r) = REST.lock() else { return (0, 0) };
    let ok = |v: f32| if v.is_finite() { v.clamp(-5000., 5000.) } else { 0. };
    let (x, y) = (r[slot].0 + ok(x), r[slot].1 + ok(y));
    r[slot] = (x.fract(), y.fract());
    (x as i32, y as i32)
}

/// Input from the phone remote.
pub fn remote(i: &RemoteInput) {
    match i {
        RemoteInput::MouseMove(x, y) => {
            let (x, y) = whole(0, *x, *y);
            if (x, y) != (0, 0) {
                send(&[mouse(MOUSEEVENTF_MOVE, x, y, 0)]);
            }
        }
        RemoteInput::MouseButton(b, down) => {
            let f = match (b, down) {
                (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
                (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
                (Button::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
                (Button::Middle, false) => MOUSEEVENTF_MIDDLEUP,
                (_, true) => MOUSEEVENTF_LEFTDOWN,
                (_, false) => MOUSEEVENTF_LEFTUP,
            };
            send(&[mouse(f, 0, 0, 0)]);
        }
        RemoteInput::Scroll(x, y) => {
            let (x, y) = whole(1, *x, *y);
            let mut v = vec![];
            if y != 0 {
                v.push(mouse(MOUSEEVENTF_WHEEL, 0, 0, y));
            }
            if x != 0 {
                v.push(mouse(MOUSEEVENTF_HWHEEL, 0, 0, x));
            }
            send(&v);
        }
        RemoteInput::KeyState(k, down) => {
            if let Some(v) = keys::parse_combo(k) {
                // A combination goes down in order and comes up in reverse.
                let v: Vec<INPUT> = if *down { v.iter().map(|&k| key(k, false)).collect() } else { v.iter().rev().map(|&k| key(k, true)).collect() };
                send(&v);
            }
        }
        RemoteInput::Text(s) => text(s),
        RemoteInput::Key(k) => {
            if let Some(v) = keys::parse_combo(k) {
                combo(&v);
            }
        }
    }
}
