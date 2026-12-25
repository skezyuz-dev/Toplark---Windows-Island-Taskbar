//! A borderless per-pixel-alpha window fed by the CPU canvas, and the window procedure.
//!
//! The procedure never touches the app: it only queues [`Raw`] input, so Windows may call it at any
//! time (including from inside our own API calls) without re-entrancy trouble.
use crate::keys;
use toplark_gfx::Canvas;
use toplark_model::{Button, Key, Mods};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Input as it arrives, in client pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Raw {
    Move(i32, i32),
    Leave,
    Down(i32, i32, Button),
    Up(i32, i32, Button),
    Double(i32, i32),
    Wheel(i32, i32, f32),
    Key(Key, Mods),
    Shortcut(char, Mods),
    Paste,
    /// A key combination pressed while a shortcut is being recorded.
    Combo(String),
    Char(String),
    Blur,
    Close,
    DragOver(i32, i32, usize),
    DragLeave,
    Drop(i32, i32, Vec<PathBuf>),
    /// The window died without us asking (Explorer took it along).
    Gone,
    /// Monitors, scaling or the work area may have changed.
    Display,
    /// Another window came to the front.
    Foreground,
    /// A window was minimised or restored.
    Restack,
    /// A message for the host window.
    Host(u32, usize, isize),
}

thread_local! {
    static RAW: RefCell<VecDeque<(isize, Raw)>> = const { RefCell::new(VecDeque::new()) };
    /// Window that asked for WM_MOUSELEAVE.
    static HOVER: Cell<isize> = const { Cell::new(0) };
    static RECORD: Cell<bool> = const { Cell::new(false) };
    static CURSOR: Cell<HCURSOR> = const { Cell::new(HCURSOR(std::ptr::null_mut())) };
    static HIGH_SURROGATE: Cell<u16> = const { Cell::new(0) };
}

/// While on, key presses arrive as [`Raw::Combo`] only.
pub fn record(on: bool) {
    RECORD.set(on);
}

pub fn push(h: HWND, r: Raw) {
    RAW.with(|q| {
        let mut q = q.borrow_mut();
        // Only the latest position matters.
        if let (Raw::Move(..), Some((lh, last @ Raw::Move(..)))) = (&r, q.back_mut()) {
            if *lh == h.0 as isize {
                *last = r;
                return;
            }
        }
        q.push_back((h.0 as isize, r));
    });
}
pub fn take_raw() -> Option<(isize, Raw)> {
    RAW.with(|q| q.borrow_mut().pop_front())
}

pub fn set_cursor(c: toplark_model::Cursor) {
    use toplark_model::Cursor::*;
    thread_local!(static CACHE: RefCell<Vec<(toplark_model::Cursor, HCURSOR)>> = const { RefCell::new(vec![]) });
    let h = CACHE.with(|v| {
        let mut v = v.borrow_mut();
        if let Some(e) = v.iter().find(|e| e.0 == c) {
            return e.1;
        }
        let id = match c {
            Arrow => IDC_ARROW,
            Hand => IDC_HAND,
            Text => IDC_IBEAM,
            Move => IDC_SIZEALL,
            SizeNwse => IDC_SIZENWSE,
        };
        // SAFETY: system cursors are shared and never freed.
        let h = unsafe { LoadCursorW(None, id) }.unwrap_or_default();
        v.push((c, h));
        h
    });
    if CURSOR.replace(h) != h {
        // SAFETY: `h` is a live system cursor.
        unsafe { SetCursor(Some(h)) };
    }
}

pub const CLASS: PCWSTR = w!("ToplarkSurface");
/// Set in the window's user data: nothing but [`LayeredWindow::set_order`] changes its place in the
/// window stack, so clicks and typing never bring it in front of apps.
pub const KEEP_BOTTOM: isize = 1;
/// Set in the window's user data: clicks do not activate.
pub const NO_ACTIVATE: isize = 2;

pub fn register_class() {
    // SAFETY: the class structure is copied by the call; the procedure lives as long as the program.
    unsafe {
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: super::sys::instance(),
            hIcon: app_icon(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
}
pub fn app_icon() -> HICON {
    // SAFETY: resource id 1 is our icon; a missing one yields the default below.
    unsafe {
        #[allow(clippy::manual_dangling_ptr)] // MAKEINTRESOURCE
        LoadIconW(Some(super::sys::instance()), PCWSTR(1 as *const u16)).or_else(|_| LoadIconW(None, IDI_APPLICATION)).unwrap_or_default()
    }
}

fn xy(l: LPARAM) -> (i32, i32) {
    (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32)
}
fn mods() -> Mods {
    // SAFETY: no pointers.
    let d = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
    Mods { ctrl: d(VK_CONTROL), shift: d(VK_SHIFT), alt: d(VK_MENU) }
}
fn named_key(vk: u16) -> Option<Key> {
    Some(match VIRTUAL_KEY(vk) {
        VK_RETURN => Key::Enter,
        VK_ESCAPE => Key::Escape,
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_TAB => Key::Tab,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        _ => return None,
    })
}

/// Joins surrogate pairs that arrive as two WM_CHAR messages.
fn utf16_unit(u: u16) -> Option<String> {
    let hi = HIGH_SURROGATE.replace(0);
    match u {
        0xd800..=0xdbff => {
            HIGH_SURROGATE.set(u);
            None
        }
        0xdc00..=0xdfff => String::from_utf16(&[hi, u]).ok(),
        // Control characters are handled as keys.
        0..=0x1f | 0x7f => None,
        _ => String::from_utf16(&[u]).ok(),
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let zero = LRESULT(0);
    // SAFETY (whole body): `h` is the live window Windows is calling us for, and pointers in
    // `lp` are valid for the duration of the message that defines them.
    unsafe {
        let button_down = |b| {
            SetCapture(h);
            let (x, y) = xy(lp);
            push(h, Raw::Down(x, y, b));
        };
        let button_up = |b| {
            let (x, y) = xy(lp);
            push(h, Raw::Up(x, y, b));
            // Release only when the last button goes up, or a drag would lose its tail.
            if wp.0 & 0x13 == 0 {
                _ = ReleaseCapture();
            }
        };
        match msg {
            WM_NCHITTEST => {
                let (x, y) = xy(lp);
                let r = super::sys::window_rect(h);
                return LRESULT(if super::hit_test(h, x - r.x, y - r.y) { HTCLIENT as isize } else { HTTRANSPARENT as isize });
            }
            WM_MOUSEMOVE => {
                if HOVER.replace(h.0 as isize) != h.0 as isize {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    _ = TrackMouseEvent(&mut t);
                }
                let (x, y) = xy(lp);
                push(h, Raw::Move(x, y));
            }
            WM_MOUSELEAVE => {
                if HOVER.get() == h.0 as isize {
                    HOVER.set(0);
                }
                push(h, Raw::Leave);
            }
            WM_LBUTTONDOWN => button_down(Button::Left),
            WM_RBUTTONDOWN => button_down(Button::Right),
            WM_MBUTTONDOWN => button_down(Button::Middle),
            WM_LBUTTONDBLCLK => {
                // Scenes that only know Down must still get every press of a fast clicker.
                button_down(Button::Left);
                let (x, y) = xy(lp);
                push(h, Raw::Double(x, y));
            }
            WM_RBUTTONDBLCLK => button_down(Button::Right),
            WM_MBUTTONDBLCLK => button_down(Button::Middle),
            WM_LBUTTONUP => button_up(Button::Left),
            WM_RBUTTONUP => button_up(Button::Right),
            WM_MBUTTONUP => button_up(Button::Middle),
            WM_MOUSEWHEEL => {
                let (x, y) = xy(lp);
                let r = super::sys::window_rect(h);
                push(h, Raw::Wheel(x - r.x, y - r.y, (wp.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32));
            }
            WM_KEYDOWN | WM_SYSKEYDOWN if RECORD.get() => {
                let m = mods();
                let win = super::sys::key_held(VK_LWIN) || super::sys::key_held(VK_RWIN);
                let bits = [(m.ctrl, keys::MOD_CTRL), (m.alt, keys::MOD_ALT), (m.shift, keys::MOD_SHIFT), (win, keys::MOD_WIN)];
                let bits = bits.iter().filter(|b| b.0).map(|b| b.1).sum();
                if let Some(t) = keys::hotkey_text(bits, wp.0 as u32) {
                    push(h, Raw::Combo(t));
                }
            }
            // The same key presses, as text.
            WM_CHAR | WM_SYSCHAR if RECORD.get() => {}
            WM_KEYDOWN => {
                let (vk, m) = (wp.0 as u16, mods());
                if let Some(k) = named_key(vk) {
                    push(h, Raw::Key(k, m));
                } else if m.ctrl && !m.alt && ((0x30..=0x39).contains(&vk) || (0x41..=0x5a).contains(&vk)) {
                    if vk == 0x56 {
                        push(h, Raw::Paste);
                    } else {
                        push(h, Raw::Shortcut((vk as u8 as char).to_ascii_lowercase(), m));
                    }
                }
            }
            WM_CHAR => {
                let m = mods();
                // AltGr reports Ctrl+Alt and does type characters.
                if !m.ctrl || m.alt {
                    if let Some(s) = utf16_unit(wp.0 as u16) {
                        push(h, Raw::Char(s));
                    }
                }
            }
            WM_IME_STARTCOMPOSITION => {
                place_ime(h);
                return DefWindowProcW(h, msg, wp, lp);
            }
            WM_SETCURSOR if (lp.0 & 0xffff) as u32 == HTCLIENT => {
                SetCursor(Some(CURSOR.get()));
                return LRESULT(1);
            }
            WM_MOUSEACTIVATE if GetWindowLongPtrW(h, GWLP_USERDATA) & NO_ACTIVATE != 0 => return LRESULT(MA_NOACTIVATE as isize),
            WM_KILLFOCUS => push(h, Raw::Blur),
            WM_WINDOWPOSCHANGING if GetWindowLongPtrW(h, GWLP_USERDATA) & KEEP_BOTTOM != 0 => {
                (*(lp.0 as *mut WINDOWPOS)).flags |= SWP_NOZORDER;
            }
            WM_DPICHANGED | WM_DISPLAYCHANGE => push(h, Raw::Display),
            // Alt alone would beep and enter menu mode.
            WM_SYSCOMMAND if wp.0 & 0xfff0 == SC_KEYMENU as usize => return zero,
            WM_CLOSE => push(h, Raw::Close),
            WM_DESTROY => push(h, Raw::Gone),
            _ => return DefWindowProcW(h, msg, wp, lp),
        }
        zero
    }
}

/// Puts the IME's candidate list by the last click, which is where the text field is.
fn place_ime(h: HWND) {
    // SAFETY: the input context is released before returning.
    unsafe {
        let ctx = ImmGetContext(h);
        if ctx.is_invalid() {
            return;
        }
        let (r, (x, y)) = (super::sys::window_rect(h), super::sys::cursor_pos());
        let at = if r.contains(x, y) { POINT { x: x - r.x, y: y - r.y } } else { POINT { x: r.w / 4, y: r.h / 4 } };
        let f = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: at, ..Default::default() };
        _ = ImmSetCompositionWindow(ctx, &f);
        _ = ImmReleaseContext(h, ctx);
    }
}

/// A memory DC with a 32-bit top-down bitmap; `cap` may exceed what is shown.
struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    cap: (i32, i32),
}
impl Dib {
    fn new(w: i32, h: i32) -> Option<Dib> {
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: the bitmap is selected into a DC owned by the same struct and both are freed in Drop.
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() || bits.is_null() {
                _ = DeleteObject(bmp.into());
                return None;
            }
            let old = SelectObject(dc, bmp.into());
            Some(Dib { dc, bmp, old, bits: bits.cast(), cap: (w, h) })
        }
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: created in `new`, freed once.
        unsafe {
            SelectObject(self.dc, self.old);
            _ = DeleteObject(self.bmp.into());
            _ = DeleteDC(self.dc);
        }
    }
}

pub struct LayeredWindow {
    pub hwnd: HWND,
    dib: Option<Dib>,
    pos: (i32, i32),
    size: (i32, i32),
    alpha: u8,
    shown: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Style {
    pub topmost: bool,
    pub bottom: bool,
    /// Normal window: activates on click and has a taskbar button.
    pub app_window: bool,
}

impl LayeredWindow {
    pub fn new(title: &str, s: Style) -> windows::core::Result<LayeredWindow> {
        let mut ex = WS_EX_LAYERED;
        ex |= if s.app_window { WS_EX_APPWINDOW } else { WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE };
        if s.topmost {
            ex |= WS_EX_TOPMOST;
        }
        let style = if s.app_window { WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX } else { WS_POPUP };
        let title = super::sys::wide(title);
        // SAFETY: the class is registered at start-up; the title outlives the call.
        unsafe {
            let hwnd = CreateWindowExW(ex, CLASS, PCWSTR(title.as_ptr()), style, 0, 0, 1, 1, None, None, Some(super::sys::instance()), None)?;
            let flags = if s.bottom { KEEP_BOTTOM } else { 0 } | if s.app_window { 0 } else { NO_ACTIVATE };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, flags);
            Ok(LayeredWindow { hwnd, dib: None, pos: (0, 0), size: (0, 0), alpha: 255, shown: false })
        }
    }

    pub fn pos(&self) -> (i32, i32) {
        self.pos
    }
    pub fn rect(&self) -> crate::place::Px {
        crate::place::Px::new(self.pos.0, self.pos.1, self.size.0, self.size.1)
    }

    /// Shows the canvas at `pos`. Position, size and pixels change in one step, so there is no flicker,
    /// and only rows that differ from what is on screen are uploaded.
    pub fn present(&mut self, pos: (i32, i32), c: &Canvas) {
        let (w, h) = (c.px_width() as i32, c.px_height() as i32);
        let fits = self.dib.as_ref().is_some_and(|d| {
            let (cw, ch) = d.cap;
            w <= cw && h <= ch && cw as i64 * ch as i64 <= 4 * (w as i64 * h as i64) + 65536
        });
        let mut fresh = self.size != (w, h);
        if !fits {
            // Rounded up so that a growing window does not need a new bitmap every frame.
            self.dib = Dib::new((w + 63) & !63, (h + 63) & !63);
            fresh = true;
        }
        let Some(d) = &self.dib else { return };
        let (mut top, mut bottom) = (h, 0);
        for (y, src) in c.pixels().chunks_exact(w as usize * 4).enumerate() {
            // SAFETY: y < h <= cap.1 and w <= cap.0, so the row lies inside the bitmap, which only
            // this thread writes; GDI is not using it between UpdateLayeredWindow calls.
            let dst = unsafe { std::slice::from_raw_parts_mut(d.bits.add(y * d.cap.0 as usize), w as usize) };
            let mut diff = 0;
            for (s, d) in src.chunks_exact(4).zip(dst) {
                let v = u32::from_le_bytes([s[2], s[1], s[0], s[3]]);
                diff |= v ^ *d;
                *d = v;
            }
            if diff != 0 {
                top = top.min(y as i32);
                bottom = y as i32 + 1;
            }
        }
        if !fresh && top >= bottom {
            self.move_to(pos);
            return;
        }
        let dirty = RECT { left: 0, top, right: w, bottom };
        self.pos = pos;
        self.size = (w, h);
        self.update((!fresh).then_some(&dirty));
        if !self.shown {
            self.shown = true;
            // SAFETY: our window.
            unsafe { _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
        }
    }

    fn update(&self, dirty: Option<&RECT>) {
        let Some(d) = &self.dib else { return };
        let dst = POINT { x: self.pos.0, y: self.pos.1 };
        let size = SIZE { cx: self.size.0, cy: self.size.1 };
        let src = POINT::default();
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: self.alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &dst,
            psize: &size,
            hdcSrc: d.dc,
            pptSrc: &src,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: dirty.map_or(std::ptr::null(), |r| r),
            ..Default::default()
        };
        // SAFETY: every pointer refers to a local that outlives the call.
        unsafe {
            if !UpdateLayeredWindowIndirect(self.hwnd, &info).as_bool() && dirty.is_some() {
                // Some drivers reject a dirty rectangle; the full update always works.
                _ = UpdateLayeredWindowIndirect(self.hwnd, &UPDATELAYEREDWINDOWINFO { prcDirty: std::ptr::null(), ..info });
            }
        }
    }

    pub fn move_to(&mut self, pos: (i32, i32)) {
        if pos != self.pos {
            self.pos = pos;
            // SAFETY: our window.
            unsafe { _ = SetWindowPos(self.hwnd, None, pos.0, pos.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
        }
    }

    /// Whole-window opacity, used for fading out.
    pub fn set_alpha(&mut self, a: u8) {
        if a != self.alpha {
            self.alpha = a;
            self.update(None);
        }
    }

    pub fn set_visible(&mut self, on: bool) {
        if self.shown != on {
            self.shown = on;
            // SAFETY: our window.
            unsafe { _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        }
    }

    pub fn raise(&self, topmost: bool) {
        let after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
        // SAFETY: our window.
        unsafe { _ = SetWindowPos(self.hwnd, Some(after), 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE) };
    }

    /// Moves a window with KEEP_BOTTOM right behind `after`.
    pub fn set_order(&self, after: HWND) {
        // SAFETY: our window.
        unsafe {
            let f = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, f & !KEEP_BOTTOM);
            _ = SetWindowPos(self.hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, f);
        }
    }

    /// Clicks and hover go to whatever is below.
    pub fn set_click_through(&self, on: bool) {
        // SAFETY: our window.
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let bit = WS_EX_TRANSPARENT.0 as isize;
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if on { ex | bit } else { ex & !bit });
        }
    }

    /// Keeps the window out of screen captures, so glass does not see itself. False when Windows
    /// cannot do that.
    pub fn exclude_from_capture(&self, on: bool) -> bool {
        // SAFETY: our window.
        unsafe { SetWindowDisplayAffinity(self.hwnd, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }).is_ok() }
    }

}
impl Drop for LayeredWindow {
    fn drop(&mut self) {
        // SAFETY: our window, on its own thread. Already dead windows make this fail harmlessly.
        unsafe { _ = DestroyWindow(self.hwnd) };
        let me = self.hwnd.0 as isize;
        RAW.with(|q| q.borrow_mut().retain(|e| e.0 != me));
        if HOVER.get() == me {
            HOVER.set(0);
        }
    }
}
