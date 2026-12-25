//! Icons and names of files, apps and windows, cached for the life of the process.
use crate::logic::pixels;
use crate::util::*;
use toplark_gfx::Image;
use std::collections::HashMap;
use std::sync::Mutex;
use windows::core::HSTRING;
use windows::Win32::Foundation::{LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Enough for a 32 px slot at 200% or a zoomed dock icon at 150%.
const SIZE_PX: i32 = 64;

static NAMES: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
static CACHE: Mutex<Option<HashMap<String, Option<Image>>>> = Mutex::new(None);

fn cached(key: &str, make: impl FnOnce() -> Option<Image>) -> Option<Image> {
    if let Some(i) = CACHE.lock().ok().and_then(|c| c.as_ref()?.get(key).cloned()) {
        return i;
    }
    let i = make();
    if let Ok(mut c) = CACHE.lock() {
        c.get_or_insert_default().insert(key.to_string(), i.clone());
    }
    i
}

/// A file, folder or anything else the shell can name.
pub fn of_path(path: &str) -> Option<Image> {
    cached(&path.to_lowercase(), || shell_image(path))
}
/// An installed app by its id.
pub fn of_app(id: &str) -> Option<Image> {
    cached(&format!("app:{id}"), || shell_image(&format!("shell:AppsFolder\\{id}")))
}

fn shell_image(name: &str) -> Option<Image> {
    // SAFETY: COM is initialised on every service thread; the bitmap is freed after copying.
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(name), None).ok()?;
        item_image(&f).filter(|i| !blank(i)).or_else(|| file_icon(name))
    }
}
/// Some shell extensions, and Wine, hand out a bitmap with nothing drawn on it.
fn blank(i: &Image) -> bool {
    let p = i.data();
    p.chunks_exact(4).all(|x| x == &p[..4])
}
fn file_icon(path: &str) -> Option<Image> {
    let mut i = SHFILEINFOW::default();
    // SAFETY: the structure's size is passed along; the icon is ours to destroy.
    unsafe {
        SHGetFileInfoW(&HSTRING::from(path), Default::default(), Some(&mut i), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
        if i.hIcon.is_invalid() {
            return None;
        }
        let image = hicon_image(i.hIcon).filter(|i| !blank(i));
        let _ = DestroyIcon(i.hIcon);
        image
    }
}
pub fn item_image(f: &IShellItemImageFactory) -> Option<Image> {
    // SAFETY: GetImage hands us a bitmap we must delete.
    unsafe {
        let b = f.GetImage(SIZE { cx: SIZE_PX, cy: SIZE_PX }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let i = bitmap_image(b, true);
        let _ = DeleteObject(b.into());
        i.map(|i| pixels::shrink(&i, 2 * SIZE_PX as u32))
    }
}

/// Copies a GDI bitmap.
pub fn bitmap_image(b: HBITMAP, premultiplied: bool) -> Option<Image> {
    let (w, h, px) = bitmap_bytes(b)?;
    pixels::from_bgra(w, h, px, premultiplied)
}
fn bitmap_bytes(b: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    // SAFETY: sizes come from GetObject; the buffer is exactly w*h*4 as the 32-bit header asks.
    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(b.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as _)) == 0 {
            return None;
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
        if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
            return None;
        }
        let mut info = bgra_info(w, h);
        let mut px = vec![0u8; w as usize * h as usize * 4];
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (n == h).then_some((w as u32, h as u32, px))
    }
}
/// A top-down 32-bit header.
pub fn bgra_info(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Copies an icon; the caller keeps ownership of the handle.
pub fn hicon_image(icon: HICON) -> Option<Image> {
    // SAFETY: GetIconInfo gives us two bitmaps to delete; a dead handle makes it fail.
    unsafe {
        let mut ii = ICONINFO::default();
        GetIconInfo(icon, &mut ii).ok()?;
        let color = bitmap_bytes(ii.hbmColor);
        let mask = bitmap_bytes(ii.hbmMask);
        let _ = DeleteObject(ii.hbmColor.into());
        let _ = DeleteObject(ii.hbmMask.into());
        let (w, h, mut px) = color?;
        // Icons from before Windows XP keep their shape in the mask.
        if px.chunks_exact(4).all(|p| p[3] == 0) {
            if let Some((mw, mh, m)) = mask {
                if mw == w && mh >= h {
                    for (p, m) in px.chunks_exact_mut(4).zip(m.chunks_exact(4)) {
                        p[3] = if m[0] == 0 { 255 } else { 0 };
                    }
                }
            }
        }
        pixels::from_bgra(w, h, px, false)
    }
}

/// The icon a window set for itself.
pub fn of_window(hwnd: isize) -> Option<Image> {
    let h = crate::hwnd(hwnd);
    // SAFETY: SendMessageTimeout cannot hang on a stuck program; class data is plain integers.
    unsafe {
        for kind in [ICON_BIG, ICON_SMALL2] {
            let mut r = 0usize;
            SendMessageTimeoutW(h, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, 100, Some(&mut r));
            if r != 0 {
                if let Some(i) = hicon_image(HICON(r as _)) {
                    return Some(i);
                }
            }
        }
        let c = GetClassLongPtrW(h, GCLP_HICON);
        if c != 0 { hicon_image(HICON(c as _)) } else { None }
    }
}

/// Display name of an installed app.
pub fn app_name(id: &str) -> Option<String> {
    if let Some(n) = NAMES.lock().ok().and_then(|c| c.as_ref()?.get(id).cloned()) {
        return n;
    }
    // SAFETY: as in shell_image.
    let n = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(format!("shell:AppsFolder\\{id}")), None)
            .and_then(|i| i.GetDisplayName(SIGDN_NORMALDISPLAY))
            .ok()
            .map(take_pwstr)
            .filter(|n| !n.is_empty() && n != id)
    };
    if let Ok(mut c) = NAMES.lock() {
        c.get_or_insert_default().insert(id.to_string(), n.clone());
    }
    n
}
/// Forget misses after apps were installed.
pub fn forget_misses() {
    fn clean<T>(m: &Mutex<Option<HashMap<String, Option<T>>>>) {
        if let Ok(mut c) = m.lock() {
            if let Some(c) = c.as_mut() {
                c.retain(|_, v| v.is_some());
            }
        }
    }
    clean(&CACHE);
    clean(&NAMES);
}
