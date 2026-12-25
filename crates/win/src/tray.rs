//! Notification-area icons for our own taskbar.
//!
//! Programs find the taskbar with FindWindow("Shell_TrayWnd") and send it their icons. While our
//! taskbar is on, a hidden window of the same class sits above Explorer's, notes each message and
//! passes it on unchanged, so Explorer always knows every icon too. Nothing is injected. If Toplark
//! dies its window dies with it and programs reach Explorer again without noticing.
use crate::ctx::Ctx;
use crate::logic::{blobs, tray::*};
use crate::util::*;
use crate::{hwnd, icons, process};
use toplark_gfx::Image;
use toplark_model::{Button, TrayIcon, Update};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Msg {
    /// Our taskbar was switched on or off.
    Enable(bool),
    Click(String, Button),
    Quit,
}
pub struct Remote {
    pub tx: Sender<Msg>,
    pub hwnd: AtomicIsize,
}
impl Remote {
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        let h = self.hwnd.load(Relaxed);
        if h != 0 {
            // SAFETY: posting to a stale window only fails.
            unsafe {
                let _ = PostMessageW(Some(hwnd(h)), WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

const CLASS: PCWSTR = w!("Shell_TrayWnd");
/// Ours alone: programs also send the real taskbar all kinds of WM_USER messages.
const WAKE: u32 = WM_APP + 0x2F7;
const T_CHECK: usize = 1;
const T_PUBLISH: usize = 2;

struct Icon {
    id: String,
    hwnd: isize,
    uid: u32,
    guid: Option<[u8; 16]>,
    callback: u32,
    version: u32,
    tip: String,
    image: Option<Image>,
    hidden: bool,
    promoted: bool,
}

thread_local! {
    static ICONS: RefCell<Vec<Icon>> = const { RefCell::new(vec![]) };
    static EXPLORER: Cell<isize> = const { Cell::new(0) };
}

/// Explorer's taskbar window, never our stand-in; 0 when there is none.
///
/// Use this instead of FindWindow, which may find the stand-in.
pub fn explorer_taskbar() -> isize {
    let mut last = None;
    // SAFETY: plain enumeration by class name.
    unsafe {
        while let Ok(h) = FindWindowExW(None, last, CLASS, None) {
            if h.is_invalid() {
                return 0;
            }
            if process::window_pid(h.0 as isize) != std::process::id() {
                return h.0 as isize;
            }
            last = Some(h);
        }
    }
    0
}
fn explorer() -> isize {
    let h = EXPLORER.get();
    // SAFETY: plain getter.
    if h != 0 && unsafe { IsWindow(Some(hwnd(h))) }.as_bool() {
        return h;
    }
    let h = explorer_taskbar();
    EXPLORER.set(h);
    h
}
fn forward(m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    let h = explorer();
    if h == 0 {
        return None;
    }
    let mut r = 0usize;
    // SAFETY: same arguments, valid for the duration of this call; the time limit keeps a hung Explorer from hanging every program with an icon.
    let ok = unsafe { SendMessageTimeoutW(hwnd(h), m, w, l, SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG, 3000, Some(&mut r)) };
    (ok.0 != 0).then_some(LRESULT(r as isize))
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // A panic must not cross into Windows, and the message must reach Explorer either way.
    let r = std::panic::catch_unwind(|| {
        if m == WM_COPYDATA {
            // SAFETY: WM_COPYDATA guarantees a readable COPYDATASTRUCT and its buffer during the call.
            let note = unsafe {
                (l.0 as *const COPYDATASTRUCT).as_ref().filter(|c| c.dwData == 1 && !c.lpData.is_null()).and_then(|c| {
                    parse(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize))
                })
            };
            if let Some(n) = note {
                if take(n) {
                    // SAFETY: our window. Programs with animated icons send many changes in a row.
                    unsafe {
                        SetTimer(Some(h), T_PUBLISH, 60, None);
                    }
                }
            }
            // Without Explorer, claim success so programs keep their icon and offer it again later.
            return Some(forward(m, w, l).unwrap_or(LRESULT(1)));
        }
        if m == WM_COMMAND || (m >= WM_USER && m != WAKE) {
            return Some(forward(m, w, l).unwrap_or_default());
        }
        None
    });
    match r {
        Ok(Some(r)) => r,
        // SAFETY: forwards the arguments we were called with.
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}

/// Files one message; true when the visible icons changed.
fn take(n: TrayMessage) -> bool {
    if n.op == NIM_DELETE {
        return ICONS.with(|i| {
            let mut i = i.borrow_mut();
            let before = i.len();
            i.retain(|i| !matches_icon(i, &n));
            i.len() != before
        });
    }
    if n.guid.as_ref().is_some_and(is_system_icon) {
        return false;
    }
    // Copying the picture talks to other windows; do it before touching the list.
    let image = n.hicon.map(|h| if h == 0 { None } else { icons::hicon_image(HICON(h as usize as _)) });
    ICONS.with(|i| {
        let mut list = i.borrow_mut();
        let at = match list.iter().position(|i| matches_icon(i, &n)) {
            Some(at) => at,
            // Also adopt icons first seen in a change: their program started before we did.
            None if n.op == NIM_ADD || n.op == NIM_MODIFY => {
                list.push(Icon {
                    id: format!("{:x}:{}", n.hwnd, n.uid),
                    hwnd: n.hwnd as isize,
                    uid: n.uid,
                    guid: n.guid,
                    callback: 0,
                    version: 0,
                    tip: String::new(),
                    image: None,
                    hidden: false,
                    promoted: promoted(n.hwnd as isize, n.uid),
                });
                list.len() - 1
            }
            None => return false,
        };
        let i = &mut list[at];
        if n.op == NIM_SETVERSION {
            i.version = n.version;
            return false;
        }
        if n.guid.is_some() {
            (i.hwnd, i.uid) = (n.hwnd as isize, n.uid);
        }
        i.callback = n.callback.unwrap_or(i.callback);
        let mut changed = n.op == NIM_ADD;
        if let Some(img) = image {
            changed |= img.as_ref().map(|i| i.data()) != i.image.as_ref().map(|i| i.data());
            if changed {
                i.image = img;
            }
        }
        if let Some(t) = n.tip.filter(|t| *t != i.tip) {
            i.tip = t;
            changed = true;
        }
        if let Some(h) = n.hidden.filter(|h| *h != i.hidden) {
            i.hidden = h;
            changed = true;
        }
        changed
    })
}
fn matches_icon(i: &Icon, n: &TrayMessage) -> bool {
    match (&i.guid, &n.guid) {
        (Some(a), Some(b)) => a == b,
        _ => i.hwnd == n.hwnd as isize && i.uid == n.uid,
    }
}

/// Whether the user chose to see this icon on Windows 11's taskbar.
fn promoted(h: isize, uid: u32) -> bool {
    const K: &str = "Control Panel\\NotifyIconSettings";
    let Some(path) = process::path(process::window_pid(h)) else { return false };
    let keys = reg::subkeys(HKEY_CURRENT_USER, K);
    let mut same_program = keys.iter().map(|k| format!("{K}\\{k}")).filter(|k| {
        reg::string(HKEY_CURRENT_USER, k, "ExecutablePath").is_some_and(|p| blobs::stored_path_matches(&p, &path))
    });
    same_program.any(|k| reg::dword(HKEY_CURRENT_USER, &k, "UID").is_none_or(|u| u == uid) && reg::dword(HKEY_CURRENT_USER, &k, "IsPromoted") == Some(1))
}

pub fn run(ctx: Arc<Ctx>, rx: Receiver<Msg>) {
    let _com = Com::sta();
    loop {
        // Asleep without any window until our taskbar is switched on.
        while !ctx.own_bar.load(Relaxed) {
            if matches!(rx.recv(), Ok(Msg::Quit) | Err(_)) {
                return;
            }
        }
        let Some(h) = create() else { return };
        ctx.to.tray.hwnd.store(h.0 as isize, Relaxed);
        let quit = pump(&ctx, &rx, h);
        ctx.to.tray.hwnd.store(0, Relaxed);
        // SAFETY: our own window, on its thread.
        unsafe {
            let _ = DestroyWindow(h);
        }
        ICONS.with(|i| i.borrow_mut().clear());
        ctx.tx.send(Update::Tray(vec![]));
        if quit {
            return;
        }
    }
}

fn create() -> Option<HWND> {
    // SAFETY: static class name, matching procedure; never shown.
    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        let c = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&c);
        let r = {
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd(explorer()), &mut r);
            r
        };
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let h = CreateWindowExW(ex, CLASS, w!(""), WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(hinst.into()), None).ok()?;
        // Programs without administrator rights may be more restricted than we are.
        for m in [WM_COPYDATA, WM_COMMAND] {
            let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None);
        }
        raise(h);
        SetTimer(Some(h), T_CHECK, 2000, None);
        // The documented way to ask every program for its icons again.
        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
        Some(h)
    }
}
/// FindWindow returns the topmost match, so ours must stay above Explorer's.
fn raise(h: HWND) {
    // SAFETY: plain calls on our own window.
    unsafe {
        if FindWindowW(CLASS, None).is_ok_and(|f| f != h) {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING);
        }
    }
}

/// True when the whole service should end.
fn pump(ctx: &Ctx, rx: &Receiver<Msg>, h: HWND) -> bool {
    let mut sent: Vec<TrayIcon> = vec![];
    let mut m = MSG::default();
    // SAFETY: standard message loop on the window's thread.
    while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
        match m.message {
            WAKE => {
                while let Ok(c) = rx.try_recv() {
                    match c {
                        Msg::Quit => return true,
                        Msg::Enable(false) => return false,
                        Msg::Enable(true) => {}
                        Msg::Click(id, b) => click(&id, b),
                    }
                }
            }
            WM_TIMER if m.hwnd == h => {
                if m.wParam.0 == T_PUBLISH {
                    // SAFETY: our own timer.
                    unsafe {
                        let _ = KillTimer(Some(h), T_PUBLISH);
                    }
                } else {
                    raise(h);
                }
                let list = ICONS.with(|i| {
                    let mut i = i.borrow_mut();
                    // Programs that crash never take their icon back.
                    // SAFETY: plain getter.
                    i.retain(|i| unsafe { IsWindow(Some(hwnd(i.hwnd))) }.as_bool());
                    i.iter()
                        .filter(|i| !i.hidden)
                        .map(|i| TrayIcon { id: i.id.clone(), tooltip: i.tip.clone(), icon: i.image.clone(), promoted: i.promoted })
                        .collect::<Vec<_>>()
                });
                if list != sent {
                    sent = list.clone();
                    ctx.tx.send(Update::Tray(list));
                }
            }
            // SAFETY: forwards what GetMessage returned.
            _ => unsafe {
                DispatchMessageW(&m);
            },
        }
    }
    true
}

fn click(id: &str, b: Button) {
    let Some((h, uid, cb, ver)) = ICONS.with(|i| i.borrow().iter().find(|i| i.id == id).map(|i| (i.hwnd, i.uid, i.callback, i.version))) else { return };
    if cb == 0 {
        return;
    }
    let press = match b {
        Button::Left => Press::Left,
        Button::Right => Press::Right,
        Button::Middle => Press::Middle,
    };
    crate::input::claim_input();
    // SAFETY: posts plain numbers to the icon's own window.
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // Its menu only closes properly if it may take the foreground.
        let _ = AllowSetForegroundWindow(process::window_pid(h));
        for (w, l) in click_messages(ver, uid, press, p.x, p.y) {
            let _ = PostMessageW(Some(hwnd(h)), cb, WPARAM(w), LPARAM(l));
        }
    }
}
