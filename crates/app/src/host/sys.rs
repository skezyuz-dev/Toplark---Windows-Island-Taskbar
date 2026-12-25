//! Small wrappers over Windows calls used in several places.
use crate::place::{Monitor, Px};
use std::path::PathBuf;
use windows::core::{w, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
/// Copies `s` into a fixed UTF-16 field, truncating on a character boundary.
pub fn fill_wide(dst: &mut [u16], s: &str) {
    let mut n = 0;
    for c in s.chars() {
        let mut b = [0; 2];
        let u = c.encode_utf16(&mut b);
        if n + u.len() >= dst.len() {
            break;
        }
        dst[n..n + u.len()].copy_from_slice(u);
        n += u.len();
    }
    dst[n..].fill(0);
}
pub fn from_wide(s: &[u16]) -> String {
    let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..n])
}

pub fn instance() -> HINSTANCE {
    // SAFETY: a null name asks for our own module, which is always loaded.
    unsafe { GetModuleHandleW(None) }.map(Into::into).unwrap_or_default()
}

pub fn is_wine() -> bool {
    use std::sync::OnceLock;
    static WINE: OnceLock<bool> = OnceLock::new();
    // SAFETY: plain symbol lookup in a module that is always loaded.
    *WINE.get_or_init(|| unsafe {
        GetModuleHandleW(w!("ntdll.dll")).is_ok_and(|m| GetProcAddress(m, windows::core::s!("wine_get_version")).is_some())
    })
}

/// Handle closed on drop.
pub struct Owned(pub HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: we own the handle and nothing uses it after this.
            unsafe { _ = CloseHandle(self.0) };
        }
    }
}

impl From<RECT> for Px {
    fn from(r: RECT) -> Px {
        Px::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}
impl Px {
    pub fn to_rect(self) -> RECT {
        RECT { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

/// All monitors, primary first. Never empty.
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the vector passed below; the call is synchronous.
        unsafe { (*(out.0 as *mut Vec<HMONITOR>)).push(h) };
        true.into()
    }
    let mut handles: Vec<HMONITOR> = vec![];
    // SAFETY: the callback only runs during the call, while `handles` is alive.
    unsafe { _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut handles as *mut _ as isize)) };
    let mut out: Vec<Monitor> = handles
        .into_iter()
        .filter_map(|h| {
            let mut mi = MONITORINFOEXW::default();
            mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let (mut dx, mut dy) = (96, 96);
            let mut dm = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            // SAFETY: structures carry their sizes; MONITORINFOEXW starts with MONITORINFO.
            unsafe {
                if !GetMonitorInfoW(h, &mut mi.monitorInfo).as_bool() {
                    return None;
                }
                _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                _ = EnumDisplaySettingsW(PCWSTR(mi.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm);
            }
            Some(Monitor {
                name: from_wide(&mi.szDevice),
                rect: mi.monitorInfo.rcMonitor.into(),
                work: mi.monitorInfo.rcWork.into(),
                scale: (dx as f32 / 96.).clamp(0.5, 6.),
                // 0 and 1 mean "hardware default".
                hz: if dm.dmDisplayFrequency > 1 { dm.dmDisplayFrequency } else { 60 },
                primary: mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            })
        })
        .collect();
    out.sort_by_key(|m| (!m.primary, m.rect.x, m.rect.y));
    if out.is_empty() {
        let r = Px::new(0, 0, 1280, 720);
        out.push(Monitor { name: String::new(), rect: r, work: r, scale: 1., hz: 60, primary: true });
    }
    out
}

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: writes one POINT.
    unsafe { _ = GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub fn window_rect(h: HWND) -> Px {
    let mut r = RECT::default();
    // SAFETY: writes one RECT; fails harmlessly on dead windows.
    unsafe { _ = GetWindowRect(h, &mut r) };
    r.into()
}

pub fn class_name(h: HWND) -> String {
    let mut b = [0u16; 128];
    // SAFETY: the buffer length is passed by the wrapper.
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

pub fn is_ours(h: HWND) -> bool {
    let mut pid = 0;
    // SAFETY: writes one u32.
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

/// Gives `h` keyboard focus. Windows only allows that to the process that got the last input, which
/// is not us when we were called from a global hook, hence the borrowed input queue.
pub fn focus(h: HWND) {
    // SAFETY: window and thread ids are checked by the calls; attach is always undone.
    unsafe {
        if h.is_invalid() || !IsWindow(Some(h)).as_bool() || GetForegroundWindow() == h {
            return;
        }
        if SetForegroundWindow(h).as_bool() && GetForegroundWindow() == h {
            return;
        }
        let fg = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let me = GetCurrentThreadId();
        let attached = fg != 0 && fg != me && AttachThreadInput(me, fg, true).as_bool();
        _ = BringWindowToTop(h);
        _ = SetForegroundWindow(h);
        if attached {
            _ = AttachThreadInput(me, fg, false);
        }
    }
}

pub fn key_held(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: no pointers.
    unsafe { GetAsyncKeyState(vk.0 as i32) < 0 }
}

/// Text on the clipboard, or `None` when it holds something else or is busy.
pub fn clipboard_text(owner: HWND) -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    struct Open;
    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: only built after OpenClipboard succeeded on this thread.
            unsafe { _ = CloseClipboard() };
        }
    }
    // SAFETY: the clipboard stays open while the memory is read; the length is bounded by GlobalSize.
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let _open = Open;
        let h = HGLOBAL(GetClipboardData(CF_UNICODETEXT).ok()?.0);
        let p = GlobalLock(h) as *const u16;
        if p.is_null() {
            return None;
        }
        let s = from_wide(std::slice::from_raw_parts(p, GlobalSize(h) / 2));
        _ = GlobalUnlock(h);
        Some(s)
    }
}

/// `%APPDATA%\Toplark`, created on demand.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let d = base.join(toplark_model::APP_NAME);
    _ = std::fs::create_dir_all(&d);
    d
}

/// Adds or removes ourselves from the current user's Run key.
pub fn set_autostart(on: bool) {
    let Ok(exe) = std::env::current_exe() else { return };
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = HSTRING::from(toplark_model::APP_NAME);
    let value = wide(&format!("\"{}\" --startup", exe.display()));
    // SAFETY: the byte view covers exactly the UTF-16 buffer.
    unsafe {
        let mut h = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, key, None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut h, None).is_err() {
            return;
        }
        if on {
            let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2);
            _ = RegSetValueExW(h, &name, None, REG_SZ, Some(bytes));
        } else {
            _ = RegDeleteValueW(h, &name);
        }
        _ = RegCloseKey(h);
    }
}

/// The picture Windows shows on the desktop, if any.
pub fn wallpaper_path() -> Option<PathBuf> {
    let mut b = [0u16; 1024];
    // SAFETY: the element count is passed along with the buffer.
    unsafe {
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr().cast()), Default::default()).ok()?;
    }
    let s = from_wide(&b);
    (!s.is_empty()).then(|| PathBuf::from(s))
}

pub fn on_battery() -> bool {
    use windows::Win32::System::Power::*;
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: writes one struct.
    unsafe { GetSystemPowerStatus(&mut s).is_ok() && s.ACLineStatus == 0 }
}

/// Starts our own exe with arguments, detached.
pub fn spawn_self(args: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut cmd = wide(&format!("\"{}\" {args}", exe.display()));
    let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: the command line is a writable, terminated buffer; both returned handles are closed.
    unsafe {
        // Leave the parent's job when allowed, so the guard outlives a killed process tree.
        for flags in [CREATE_BREAKAWAY_FROM_JOB | CREATE_NO_WINDOW, CREATE_NO_WINDOW] {
            if CreateProcessW(None, Some(PWSTR(cmd.as_mut_ptr())), None, None, false, flags, None, None, &si, &mut pi).is_ok() {
                _ = (Owned(pi.hProcess), Owned(pi.hThread));
                return true;
            }
        }
    }
    false
}
