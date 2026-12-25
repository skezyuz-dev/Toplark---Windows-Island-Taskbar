//! Screenshots and the colour picker.
use crate::clipboard;
use crate::ctx::Ctx;
use crate::logic::pixels;
use crate::process;
use crate::util::*;
use toplark_gfx::Image;
use toplark_model::{ClipData, Toast, ToastKind, Update};
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;
use windows::core::GUID;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::{FOLDERID_Pictures, FOLDERID_Screenshots, FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
use windows::Win32::UI::WindowsAndMessaging::*;

fn folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the returned string is freed by take_pwstr.
    unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok().map(take_pwstr).map(PathBuf::from)
}
/// Where captures go, created if missing.
pub fn output_folder(video: bool) -> Option<PathBuf> {
    let d = if video {
        folder(&FOLDERID_Videos)?.join("Screen Recordings")
    } else {
        folder(&FOLDERID_Screenshots).or_else(|| Some(folder(&FOLDERID_Pictures)?.join("Screenshots")))?
    };
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}
pub fn file_name(kind: &str, ext: &str) -> String {
    format!("{kind} {}.{ext}", chrono::Local::now().format("%Y-%m-%d %H%M%S"))
}

pub fn pointer() -> POINT {
    let mut p = POINT::default();
    // SAFETY: valid out pointer.
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

/// Copies a rectangle of the screen.
fn grab(r: RECT) -> Option<Image> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    // SAFETY: every GDI object is released before returning.
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp.into());
        // CAPTUREBLT also takes layered windows, such as our own.
        let ok = BitBlt(dc, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY | CAPTUREBLT).is_ok();
        SelectObject(dc, old);
        let i = if ok { crate::icons::bitmap_image(bmp, true) } else { None };
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        // The screen has no transparency, whatever the driver left in the fourth byte.
        i.and_then(|i| crate::thumbs::crop(&i, 0, 0, w, h))
    }
}

/// The monitor under the pointer, to the clipboard and Pictures\Screenshots.
pub fn screenshot(ctx: &Ctx) {
    // Let the menu or ledge that asked for this get out of the picture.
    std::thread::sleep(std::time::Duration::from_millis(250));
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: sized struct.
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromPoint(pointer(), MONITOR_DEFAULTTONEAREST), &mut i);
    }
    let shot = grab(i.rcMonitor).and_then(|img| Some((img.to_png()?, img)));
    let Some((png, img)) = shot else {
        ctx.info("Screenshot failed", "Windows did not hand out the picture.");
        return;
    };
    let file = output_folder(false).map(|d| d.join(file_name("Screenshot", "png")));
    let saved = file.as_ref().is_some_and(|f| std::fs::write(f, &png).is_ok());
    clipboard::set_clipboard_image(&png);
    let thumb = pixels::shrink(&img, 512);
    // The clipboard watcher skips our own copies, but this one belongs in the history.
    ctx.tx.send(Update::Copied(ClipData::Image { thumb: thumb.clone(), w: img.width(), h: img.height() }, Some(png), toplark_model::APP_NAME.into()));
    let body = if saved { "Copied and saved in Pictures" } else { "Copied" };
    ctx.tx.send(Update::Toast(Some(Toast { kind: ToastKind::Info, title: "Screenshot".into(), body: body.into(), icon: Some(thumb), secs: 2.5 })));
}

fn pixel(p: POINT) -> Option<u32> {
    // SAFETY: the screen DC is released.
    let c = unsafe {
        let dc = GetDC(None);
        let c = GetPixel(dc, p.x, p.y).0;
        ReleaseDC(None, dc);
        c
    };
    // CLR_INVALID outside the desktop; COLORREF is 0x00BBGGRR.
    (c != u32::MAX).then_some((c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff)
}
fn deliver(ctx: &Ctx, p: POINT) {
    if let Some(rgb) = pixel(p) {
        let hex = format!("#{rgb:06X}");
        clipboard::set_clipboard_text(&hex);
        ctx.tx.send(Update::Copied(ClipData::Text(hex.clone()), None, toplark_model::APP_NAME.into()));
        ctx.toast(ToastKind::Color(rgb), hex, "Copied");
    }
}

/// With a hotkey: the pixel under the pointer. From our own UI: the next click decides.
pub fn pick_color(ctx: Arc<Ctx>) {
    let p = pointer();
    // SAFETY: plain getter.
    let over = unsafe { WindowFromPoint(p) };
    if process::window_pid(over.0 as isize) != std::process::id() {
        deliver(&ctx, p);
        return;
    }
    spawn("color-picker", move || {
        ctx.info("Pick a colour", "Click anywhere. Right-click cancels.");
        if let Some(p) = next_click() {
            deliver(&ctx, p);
        }
    });
}

/// Waits for one click and keeps it from reaching the program under it.
fn next_click() -> Option<POINT> {
    thread_local! { static HIT: Cell<Option<Option<(i32, i32)>>> = const { Cell::new(None) }; }
    unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        let m = w.0 as u32;
        if code >= 0 && matches!(m, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP) {
            // SAFETY: valid during the hook call.
            let p = unsafe { (*(l.0 as *const MSLLHOOKSTRUCT)).pt };
            // Finish on release, or the program below would get a stray button-up.
            match m {
                WM_LBUTTONUP => HIT.set(Some(Some((p.x, p.y)))),
                WM_RBUTTONUP => HIT.set(Some(None)),
                _ => {}
            }
            return LRESULT(1);
        }
        // SAFETY: passes the event on.
        unsafe { CallNextHookEx(None, code, w, l) }
    }
    const LIMIT_MS: u32 = 20_000;
    // SAFETY: the hook lives only inside this function, on a thread that pumps messages.
    unsafe {
        let h = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0).ok()?;
        let timer = SetTimer(None, 0, 50, None);
        let end = now() + LIMIT_MS as f64 / 1000.;
        let mut m = MSG::default();
        while HIT.get().is_none() && now() < end && GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
        let _ = KillTimer(None, timer);
        let _ = UnhookWindowsHookEx(h);
    }
    HIT.take().flatten().map(|(x, y)| POINT { x, y })
}
