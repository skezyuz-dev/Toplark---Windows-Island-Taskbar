//! Small helpers shared by every service.
use std::sync::mpsc;
use std::time::Duration;
use windows::core::{Interface, Result, RuntimeType, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Registry::*;
use windows_future::{IAsyncOperation, AsyncOperationCompletedHandler};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
/// Text up to the first NUL.
pub fn from_wide(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}
/// Copies a string COM allocated for us and frees it.
pub fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: COM returned a NUL-terminated string that we own.
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

pub struct OwnedHandle(pub HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: we own the handle and close it once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Initialises COM for the current thread for as long as it lives.
pub struct Com(bool);
impl Com {
    pub fn mta() -> Com {
        // SAFETY: balanced by Drop on the same thread (the guard is not Send-able through our spawn).
        Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
    pub fn sta() -> Com {
        // SAFETY: as above.
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: pairs the successful CoInitializeEx.
            unsafe { CoUninitialize() }
        }
    }
}

/// A named background thread. A panic in one service must not take the others with it.
pub fn spawn(name: &'static str, f: impl FnOnce() + Send + 'static) {
    let r = std::thread::Builder::new().name(format!("toplark-{name}")).stack_size(1 << 20).spawn(move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err() {
            eprintln!("toplark: the {name} service stopped after an internal error");
        }
    });
    if let Err(e) = r {
        eprintln!("toplark: could not start the {name} service: {e}");
    }
}

/// Waits for a WinRT call, but never for ever: players and drivers do hang.
///
/// The callback runs on a thread of the system's, and few WinRT objects may change threads. So it
/// only says that the call is over, and the result is fetched here.
pub fn wait<T: RuntimeType + 'static>(op: Result<IAsyncOperation<T>>, secs: f32) -> Option<T> {
    let op = op.ok()?;
    let (tx, rx) = mpsc::channel();
    op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = tx.send(());
        Ok(())
    }))
    .ok()?;
    rx.recv_timeout(Duration::from_secs_f32(secs)).ok()?;
    // An error when the call failed.
    op.GetResults().ok()
}

/// Looks up an export that may be missing on this version of Windows.
pub fn system_proc(dll: &str, name: &std::ffi::CStr) -> Option<unsafe extern "system" fn() -> isize> {
    // SAFETY: only loads from System32; the module stays loaded for the life of the process.
    unsafe {
        let m = LoadLibraryExW(&HSTRING::from(dll), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        GetProcAddress(m, windows::core::PCSTR(name.as_ptr() as _))
    }
}

pub fn cast<T: Interface>(i: &impl Interface) -> Option<T> {
    i.cast().ok()
}

/// Read-mostly access to HKCU / HKLM.
pub mod reg {
    use super::*;

    pub struct Key(pub HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: opened by us, closed once.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
    pub fn open(root: HKEY, path: &str, access: REG_SAM_FLAGS) -> Option<Key> {
        let mut k = HKEY::default();
        // SAFETY: valid out pointer and NUL-terminated path.
        unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, access, &mut k) }.is_ok().then(|| Key(k))
    }
    pub fn bytes(root: HKEY, path: &str, name: &str) -> Option<Vec<u8>> {
        let (p, n) = (HSTRING::from(path), HSTRING::from(name));
        let mut len = 0u32;
        // SAFETY: first call asks for the size, second fills a buffer of that size.
        unsafe {
            RegGetValueW(root, &p, &n, RRF_RT_ANY, None, None, Some(&mut len)).ok().ok()?;
            let mut v = vec![0u8; len as usize];
            RegGetValueW(root, &p, &n, RRF_RT_ANY, None, Some(v.as_mut_ptr() as _), Some(&mut len)).ok().ok()?;
            v.truncate(len as usize);
            Some(v)
        }
    }
    pub fn string(root: HKEY, path: &str, name: &str) -> Option<String> {
        let b = bytes(root, path, name)?;
        Some(from_wide(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()))
    }
    pub fn dword(root: HKEY, path: &str, name: &str) -> Option<u32> {
        Some(u32::from_le_bytes(bytes(root, path, name)?.get(..4)?.try_into().ok()?))
    }
    pub fn write_binary(root: HKEY, path: &str, name: &str, data: &[u8]) -> bool {
        let Some(k) = open(root, path, KEY_SET_VALUE) else { return false };
        // SAFETY: the key is open for writing and `data` outlives the call.
        unsafe { RegSetValueExW(k.0, &HSTRING::from(name), None, REG_BINARY, Some(data)) }.is_ok()
    }
    pub fn subkeys(root: HKEY, path: &str) -> Vec<String> {
        let Some(k) = open(root, path, KEY_READ) else { return vec![] };
        let mut out = vec![];
        for i in 0..4096 {
            let mut b = [0u16; 256];
            let mut n = b.len() as u32;
            // SAFETY: buffer and length match.
            let r = unsafe { RegEnumKeyExW(k.0, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) };
            if r.is_err() {
                break;
            }
            out.push(from_wide(&b));
        }
        out
    }
}

/// Seconds on a clock that never jumps.
pub fn now() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// (build, revision), from the registry because GetVersionEx lies.
pub fn windows_build() -> (u32, u32) {
    const K: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let build = reg::string(HKEY_LOCAL_MACHINE, K, "CurrentBuildNumber").and_then(|s| s.parse().ok()).unwrap_or(19045);
    (build, reg::dword(HKEY_LOCAL_MACHINE, K, "UBR").unwrap_or(0))
}
