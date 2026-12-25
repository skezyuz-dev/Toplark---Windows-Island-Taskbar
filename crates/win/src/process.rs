//! Processes: paths, friendly names, the full list.
use crate::logic::rules;
use crate::util::*;
use std::collections::HashMap;
use std::sync::Mutex;
use windows::core::{w, HSTRING, PWSTR};
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

pub fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Option<OwnedHandle> {
    if pid == 0 {
        return None;
    }
    // SAFETY: plain call; the guard closes the handle.
    unsafe { OpenProcess(access, false, pid) }.ok().map(OwnedHandle)
}
pub fn path(pid: u32) -> Option<String> {
    let h = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    // SAFETY: buffer and length match.
    unsafe { QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) }.ok()?;
    Some(from_wide(&b))
}
/// The app id of a packaged process.
pub fn aumid(pid: u32) -> Option<String> {
    let h = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut b = [0u16; 512];
    let mut n = b.len() as u32;
    type Get = unsafe extern "system" fn(windows::Win32::Foundation::HANDLE, *mut u32, *mut u16) -> u32;
    // Looked up rather than linked, as Wine does not have it.
    static GET: std::sync::OnceLock<Option<Get>> = std::sync::OnceLock::new();
    let get = (*GET.get_or_init(|| {
        let f = crate::util::system_proc("kernel32.dll", c"GetApplicationUserModelId")?;
        // SAFETY: the documented signature.
        Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Get>(f) })
    }))?;
    // SAFETY: buffer and length match.
    if unsafe { get(h.0, &mut n, b.as_mut_ptr()) } != 0 {
        return None;
    }
    Some(from_wide(&b)).filter(|s| !s.is_empty())
}
pub fn window_pid(hwnd: isize) -> u32 {
    let mut pid = 0;
    // SAFETY: a stale window handle just yields 0.
    unsafe { GetWindowThreadProcessId(crate::hwnd(hwnd), Some(&mut pid)) };
    pid
}
pub fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// "Visual Studio Code" rather than "Code.exe". Cached: reading version data touches the disk.
pub fn friendly_name(path: &str) -> String {
    static CACHE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let key = path.to_lowercase();
    if let Some(n) = CACHE.lock().ok().and_then(|c| c.as_ref()?.get(&key).cloned()) {
        return n;
    }
    let name = description(path).unwrap_or_else(|| rules::exe_stem(path));
    if let Ok(mut c) = CACHE.lock() {
        c.get_or_insert_default().insert(key, name.clone());
    }
    name
}
fn description(path: &str) -> Option<String> {
    let p = HSTRING::from(path);
    // SAFETY: the version block outlives the pointers read from it; lengths come from the API.
    unsafe {
        let n = GetFileVersionInfoSizeW(&p, None);
        if n == 0 {
            return None;
        }
        let mut block = vec![0u8; n as usize];
        GetFileVersionInfoW(&p, None, n, block.as_mut_ptr() as _).ok()?;
        let (mut v, mut len) = (std::ptr::null_mut(), 0u32);
        let mut lang = (0x0409u16, 0x04B0u16);
        if VerQueryValueW(block.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut v, &mut len).as_bool() && len >= 4 {
            lang = (v as *const (u16, u16)).read_unaligned();
        }
        let get = |field: &str| {
            let (mut v, mut len) = (std::ptr::null_mut(), 0u32);
            let q = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\{field}", lang.0, lang.1));
            (VerQueryValueW(block.as_ptr() as _, &q, &mut v, &mut len).as_bool() && len > 1)
                .then(|| from_wide(std::slice::from_raw_parts(v as *const u16, len as usize)))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s.len() < 60)
        };
        get("FileDescription").or_else(|| get("ProductName"))
    }
}

pub struct ProcInfo {
    pub pid: u32,
    pub parent: u32,
    pub started: i64,
    pub name: String,
    /// 100 ns of kernel + user time.
    pub time: u64,
    /// Private working set, what Task Manager's Memory column shows.
    pub ram: u64,
}

// The head of SYSTEM_PROCESS_INFORMATION; the `windows` crate hides the fields we need as "Reserved".
#[repr(C)]
struct RawProcess {
    next: u32,
    threads: u32,
    working_set_private: i64,
    hard_faults: u32,
    threads_high: u32,
    cycle_time: u64,
    create_time: i64,
    user_time: i64,
    kernel_time: i64,
    name_len: u16,
    name_max: u16,
    name: *const u16,
    base_priority: i32,
    pid: usize,
    parent: usize,
    handles: u32,
    session: u32,
    unique_key: usize,
    peak_virtual: usize,
    virtual_size: usize,
    page_faults: u32,
    peak_working_set: usize,
    working_set: usize,
}

/// Every process with one system call. `buf` is kept by the caller so a tick allocates nothing big.
pub fn list(buf: &mut Vec<u64>) -> Vec<ProcInfo> {
    if buf.is_empty() {
        buf.resize(64 * 1024, 0);
    }
    let mut out = vec![];
    // SAFETY: the kernel fills at most `len` bytes of the 8-aligned buffer; every entry is
    // bounds-checked against that length before it is read, names point into the same buffer.
    unsafe {
        let mut len = 0u32;
        loop {
            let size = (buf.len() * 8) as u32;
            let r = NtQuerySystemInformation(SystemProcessInformation, buf.as_mut_ptr() as _, size, &mut len);
            if r.is_ok() {
                break;
            }
            if len <= size || len > 64 << 20 {
                return out;
            }
            buf.resize(len as usize / 8 + 8 * 1024, 0);
        }
        let base = buf.as_ptr() as *const u8;
        let end = (len as usize).min(buf.len() * 8);
        let mut at = 0usize;
        while at + std::mem::size_of::<RawProcess>() <= end {
            let p = &*(base.add(at) as *const RawProcess);
            let (ns, n) = (p.name as usize, p.name_len as usize);
            let name = if ns >= base as usize && ns + n <= base as usize + end {
                String::from_utf16_lossy(std::slice::from_raw_parts(p.name, n / 2))
            } else {
                String::new()
            };
            let ram = if p.working_set_private > 0 { p.working_set_private as u64 } else { p.working_set as u64 };
            out.push(ProcInfo { pid: p.pid as u32, parent: p.parent as u32, started: p.create_time, name, time: (p.user_time + p.kernel_time).max(0) as u64, ram });
            if p.next == 0 {
                break;
            }
            at += p.next as usize;
        }
    }
    out
}
