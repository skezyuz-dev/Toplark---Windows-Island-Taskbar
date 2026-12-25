//! Still pictures of windows for Alt+Tab and hover previews.
use crate::logic::pixels;
use crate::winfo::window_rect;
use crate::{hwnd, icons};
use toplark_gfx::Image;
use std::collections::HashMap;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::{IsHungAppWindow, IsIconic, IsWindow};

const MAX_SIDE: u32 = 640;
/// PW_RENDERFULLCONTENT: also gets windows that draw with the graphics card.
const FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

/// Minimised windows cannot be drawn, so the last picture of each window is kept.
static LAST: Mutex<Option<HashMap<isize, Image>>> = Mutex::new(None);

/// Pictures of the given windows, in order; windows that give none are left out.
///
/// Takes up to about 0.4 s when a program is slow to draw; call it off the UI thread for many windows.
pub fn capture_thumbs(windows: &[isize]) -> Vec<(isize, Image)> {
    let end = Instant::now() + Duration::from_millis(400);
    let (tx, rx) = mpsc::channel();
    let mut got: HashMap<isize, Image> = HashMap::new();
    // Detached threads, because PrintWindow waits for the other program and that may never answer.
    let queue = std::sync::Arc::new(Mutex::new(windows.to_vec()));
    let workers = windows.len().min(4);
    for _ in 0..workers {
        let (tx, queue) = (tx.clone(), queue.clone());
        crate::util::spawn("thumbnails", move || {
            while let Some(h) = queue.lock().ok().and_then(|mut q| q.pop()) {
                if Instant::now() > end || tx.send((h, capture(h))).is_err() {
                    return;
                }
            }
        });
    }
    drop(tx);
    for _ in windows {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok((h, Some(i))) => {
                got.insert(h, i);
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let Ok(mut last) = LAST.lock() else { return vec![] };
    let last = last.get_or_insert_default();
    // SAFETY: plain getter.
    last.retain(|h, _| unsafe { IsWindow(Some(hwnd(*h))) }.as_bool());
    last.extend(got);
    windows.iter().filter_map(|h| Some((*h, last.get(h)?.clone()))).collect()
}

fn capture(id: isize) -> Option<Image> {
    let h = hwnd(id);
    let r = window_rect(h);
    let mut full = windows::Win32::Foundation::RECT::default();
    // SAFETY: every GDI object created here is released before returning.
    unsafe {
        if IsIconic(h).as_bool() || IsHungAppWindow(h).as_bool() || windows::Win32::UI::WindowsAndMessaging::GetWindowRect(h, &mut full).is_err() {
            return None;
        }
        let (w, hh) = (full.right - full.left, full.bottom - full.top);
        if w < 8 || hh < 8 || w > 16384 || hh > 16384 {
            return None;
        }
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, hh);
        let old = SelectObject(dc, bmp.into());
        let ok = PrintWindow(h, dc, FULL_CONTENT).as_bool();
        SelectObject(dc, old);
        let img = if ok { icons::bitmap_image(bmp, true) } else { None };
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        // Cut off the invisible resize border.
        let img = crop(&img?, r.l - full.left, r.t - full.top, r.r - r.l, r.b - r.t)?;
        Some(pixels::shrink(&img, MAX_SIDE))
    }
}
pub fn crop(i: &Image, x: i32, y: i32, w: i32, h: i32) -> Option<Image> {
    let (iw, ih) = (i.width() as i32, i.height() as i32);
    let (x0, y0) = (x.clamp(0, iw), y.clamp(0, ih));
    let (x1, y1) = ((x + w).clamp(x0, iw), (y + h).clamp(y0, ih));
    let mut v = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 4) as usize);
    for row in y0..y1 {
        let a = ((row * iw + x0) * 4) as usize;
        v.extend_from_slice(&i.data()[a..a + ((x1 - x0) * 4) as usize]);
    }
    // Window captures carry junk alpha.
    v.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    Image::from_premul((x1 - x0) as u32, (y1 - y0) as u32, v)
}
