//! Notices what other programs copy, and puts things on the clipboard for them to paste.
use crate::ctx::Ctx;
use crate::logic::pixels;
use crate::util::*;
use crate::process;
use toplark_gfx::Image;
use toplark_model::{ClipData, Update};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CF_DIB: u32 = 8;
const CF_DIBV5: u32 = 17;
const MAX_TEXT: usize = 4 << 20;
const MAX_IMAGE: usize = 200 << 20;

struct Formats {
    png: u32,
    /// Marks what we wrote ourselves.
    ours: u32,
    /// Set by password managers and the like.
    private: [u32; 2],
    history: u32,
    effect: u32,
}
fn formats() -> &'static Formats {
    static F: OnceLock<Formats> = OnceLock::new();
    // SAFETY: registering a named format is idempotent.
    F.get_or_init(|| unsafe {
        let f = |n: PCWSTR| RegisterClipboardFormatW(n);
        Formats {
            png: f(w!("PNG")),
            ours: f(w!("ToplarkOwnCopy")),
            private: [f(w!("ExcludeClipboardContentFromMonitorProcessing")), f(w!("Clipboard Viewer Ignore"))],
            history: f(w!("CanIncludeInClipboardHistory")),
            effect: f(w!("Preferred DropEffect")),
        }
    })
}

/// The clipboard, open for as long as this lives.
struct Open;
impl Open {
    fn new(owner: Option<HWND>) -> Option<Open> {
        // Whoever copied usually still holds it for a moment.
        for i in 0..8 {
            // SAFETY: closed in Drop.
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(Duration::from_millis(5 * (i + 1)));
        }
        None
    }
    fn bytes(&self, format: u32, max: usize) -> Option<Vec<u8>> {
        // SAFETY: the clipboard owns the memory; it is copied while locked.
        unsafe {
            let h = HGLOBAL(GetClipboardData(format).ok()?.0);
            let n = GlobalSize(h);
            if n == 0 || n > max {
                return None;
            }
            let p = GlobalLock(h) as *const u8;
            if p.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(p, n).to_vec();
            let _ = GlobalUnlock(h);
            Some(v)
        }
    }
    fn has(&self, format: u32) -> bool {
        // SAFETY: plain query.
        unsafe { IsClipboardFormatAvailable(format) }.is_ok()
    }
    fn text(&self) -> Option<String> {
        let b = self.bytes(CF_UNICODETEXT, MAX_TEXT)?;
        Some(from_wide(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())).filter(|s| !s.is_empty())
    }
    fn files(&self) -> Vec<PathBuf> {
        // SAFETY: the drop handle belongs to the clipboard; names are read into sized buffers.
        unsafe {
            let Ok(h) = GetClipboardData(CF_HDROP) else { return vec![] };
            let d = HDROP(h.0);
            (0..DragQueryFileW(d, u32::MAX, None).min(1000))
                .map(|i| {
                    let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
                    DragQueryFileW(d, i, Some(&mut b));
                    PathBuf::from(from_wide(&b))
                })
                .collect()
        }
    }
    fn image(&self) -> Option<(Image, Option<Vec<u8>>)> {
        if let Some(png) = self.bytes(formats().png, MAX_IMAGE) {
            if let Some(i) = Image::decode(&png, u32::MAX) {
                return Some((i, Some(png)));
            }
        }
        let dib = self.bytes(CF_DIB, MAX_IMAGE).or_else(|| self.bytes(CF_DIBV5, MAX_IMAGE))?;
        Some((Image::decode(&pixels::dib_to_bmp(&dib)?, u32::MAX)?, None))
    }
    fn put(&self, format: u32, data: &[u8]) -> bool {
        // SAFETY: moveable memory of the right size; the system takes it over on success.
        unsafe {
            let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)) else { return false };
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                let _ = GlobalFree(Some(h));
                return false;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(h);
            let ok = SetClipboardData(format, Some(HANDLE(h.0))).is_ok();
            if !ok {
                let _ = GlobalFree(Some(h));
            }
            ok
        }
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened in `new` on this thread.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn write(parts: &[(u32, &[u8])]) -> bool {
    let Some(c) = Open::new(None) else { return false };
    // SAFETY: the clipboard is open.
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    let ok = parts.iter().fold(false, |ok, (f, d)| c.put(*f, d) || ok);
    c.put(formats().ours, &[1]);
    ok
}
pub fn set_clipboard_text(s: &str) -> bool {
    let b: Vec<u8> = wide(&s.replace("\r\n", "\n").replace('\n', "\r\n")).into_iter().flat_map(u16::to_le_bytes).collect();
    write(&[(CF_UNICODETEXT, &b)])
}
/// `png`: the file bytes, as delivered with `Update::Copied`.
pub fn set_clipboard_image(png: &[u8]) -> bool {
    let Some(i) = Image::decode(png, u32::MAX) else { return false };
    write(&[(formats().png, png), (CF_DIBV5, &pixels::image_to_dibv5(&i))])
}
pub fn set_clipboard_files(files: &[PathBuf]) -> bool {
    if files.is_empty() {
        return false;
    }
    let head = DROPFILES { pFiles: std::mem::size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    // SAFETY: DROPFILES is plain data.
    let mut b = unsafe { std::slice::from_raw_parts(&head as *const _ as *const u8, std::mem::size_of::<DROPFILES>()) }.to_vec();
    for f in files {
        b.extend(HSTRING::from(f.as_os_str()).iter().chain(&[0]).flat_map(|c| c.to_le_bytes()));
    }
    b.extend([0, 0]);
    // DROPEFFECT_COPY, so pasting in Explorer never moves the originals.
    write(&[(CF_HDROP, &b), (formats().effect, &1u32.to_le_bytes())])
}
pub fn clipboard_text() -> Option<String> {
    Open::new(None)?.text()
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: forwards the arguments we were called with.
    unsafe { DefWindowProcW(h, m, w, l) }
}

pub fn run(ctx: Arc<Ctx>) {
    let _com = Com::sta();
    // SAFETY: a message-only window owned by this thread; both go when the process does.
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else { return };
        let c = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: w!("ToplarkClipboard"), ..Default::default() };
        RegisterClassW(&c);
        let Ok(h) = CreateWindowExW(Default::default(), w!("ToplarkClipboard"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hinst.into()), None)
        else {
            return;
        };
        if AddClipboardFormatListener(h).is_err() {
            eprintln!("toplark: clipboard history is unavailable");
            return;
        }
        let mut m = MSG::default();
        let mut seen = GetClipboardSequenceNumber();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_CLIPBOARDUPDATE {
                // Programs set several formats one after the other; read once they are done.
                std::thread::sleep(Duration::from_millis(30));
                let n = GetClipboardSequenceNumber();
                if n != seen {
                    seen = n;
                    if let Some(u) = read(&ctx, h) {
                        ctx.tx.send(u);
                    }
                }
            }
            DispatchMessageW(&m);
        }
    }
}

fn read(ctx: &Ctx, h: HWND) -> Option<Update> {
    let cfg = ctx.cfg();
    if !cfg.clipboard.enabled {
        return None;
    }
    // SAFETY: plain getters.
    let owner = unsafe { GetClipboardOwner().ok().filter(|o| !o.is_invalid()).unwrap_or_else(|| GetForegroundWindow()) };
    let path = process::path(process::window_pid(owner.0 as isize)).unwrap_or_default();
    let exe = process::file_name(&path);
    if cfg.clipboard.ignore_apps.iter().any(|a| a.eq_ignore_ascii_case(exe)) {
        return None;
    }
    let c = Open::new(Some(h))?;
    let f = formats();
    if c.has(f.ours) || f.private.iter().any(|p| c.has(*p)) {
        return None;
    }
    // Present and zero means "keep this out of any history".
    if c.has(f.history) && c.bytes(f.history, 64).is_some_and(|b| b.iter().take(4).all(|x| *x == 0)) {
        return None;
    }
    let source = if path.is_empty() { String::new() } else { process::friendly_name(&path) };
    let files = if c.has(CF_HDROP) { c.files() } else { vec![] };
    if !files.is_empty() {
        return Some(Update::Copied(ClipData::Files(files), None, source));
    }
    // Office offers a picture next to copied text; the text is what people mean.
    if let Some(t) = c.text() {
        let one = t.trim();
        let link = (one.starts_with("https://") || one.starts_with("http://")) && !one.contains(char::is_whitespace);
        let data = if link { ClipData::Link(one.to_string()) } else { ClipData::Text(t) };
        return Some(Update::Copied(data, None, source));
    }
    let (img, png) = c.image()?;
    drop(c);
    let png = png.or_else(|| img.to_png())?;
    let data = ClipData::Image { thumb: pixels::shrink(&img, 512), w: img.width(), h: img.height() };
    Some(Update::Copied(data, Some(png), source))
}
