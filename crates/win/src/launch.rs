//! Starting programs, opening places, ending processes and the PC's power buttons.
use crate::logic::{blobs, rules};
use crate::util::*;
use crate::{hwnd, icons, input, pins, process, shellwin, tray};
use toplark_model::PowerAction;
use std::path::Path;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn execute(file: &str, args: &str, verb: PCWSTR, dir: Option<&Path>, keep: bool) -> Option<Option<OwnedHandle>> {
    let (f, a) = (HSTRING::from(file), HSTRING::from(args));
    let d = dir.map(|d| HSTRING::from(d.as_os_str())).unwrap_or_default();
    let mut i = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | if keep { SEE_MASK_NOCLOSEPROCESS } else { SEE_MASK_ASYNCOK },
        lpVerb: verb,
        lpFile: PCWSTR(f.as_ptr()),
        lpParameters: PCWSTR(a.as_ptr()),
        lpDirectory: PCWSTR(d.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // What we start may take the foreground from us.
    input::claim_input();
    // SAFETY: all strings outlive the call; the process handle, if any, goes into a guard.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        ShellExecuteExW(&mut i).ok()?;
        Some((!i.hProcess.is_invalid()).then(|| OwnedHandle(i.hProcess)))
    }
}
/// `ms-settings:` pages and web addresses.
pub fn uri(u: &str) -> bool {
    execute(u, "", w!("open"), None, false).is_some()
}
/// Exit code, or `None` when the user declined the prompt.
pub fn run_elevated_and_wait(exe: &str, args: &str) -> Option<u32> {
    let p = execute(exe, args, w!("runas"), None, true)??;
    let mut code = 1;
    // SAFETY: a process handle we own.
    unsafe {
        WaitForSingleObject(p.0, 60_000);
        let _ = GetExitCodeProcess(p.0, &mut code);
    }
    Some(code)
}

fn is_path(id: &str) -> bool {
    id.contains(":\\") || id.starts_with("\\\\")
}
/// The program or file behind an app id.
fn target(id: &str) -> Option<String> {
    if is_path(id) {
        return Some(id.to_string());
    }
    // SAFETY: shell calls on the STA worker thread.
    let link = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(format!("shell:AppsFolder\\{id}")), None)
            .and_then(|i| i.GetString(&PKEY_Link_TargetParsingPath))
            .map(take_pwstr)
            .ok()
    };
    link.filter(|l| is_path(l)).or_else(|| shellwin::exe_for(id))
}

/// `id` is an app id, a path, a Windows tool such as `taskmgr.exe`, or a URI.
pub fn launch(id: &str, admin: bool) -> bool {
    let verb = if admin { w!("runas") } else { PCWSTR::null() };
    let open_path = |p: &str| {
        // A folder has no "run as administrator", and a program expects to start in its own folder.
        execute(p, "", verb, Path::new(p).parent(), false).is_some()
    };
    if is_path(id) {
        return open_path(id);
    }
    if icons::app_name(id).is_some() {
        // Packaged apps cannot be elevated through their id, desktop ones can.
        if admin && !blobs::is_packaged_id(id) {
            if let Some(t) = target(id) {
                return open_path(&t);
            }
        }
        return execute(&format!("shell:AppsFolder\\{id}"), "", verb, None, false).is_some();
    }
    if let Some(e) = shellwin::exe_for(id) {
        return open_path(&e);
    }
    if rules::is_system_tool(id) {
        // Our own folder must not be searched first, so give the full path where there is one.
        let root = std::env::var_os("SystemRoot").map_or_else(|| Path::new("C:\\Windows").to_path_buf(), Into::into);
        let full = [root.join("System32").join(id), root.join(id)].into_iter().find(|p| p.is_file());
        let file = full.map_or_else(|| id.to_string(), |p| p.display().to_string());
        let ok = execute(&file, "", verb, None, false).is_some();
        // Windows Terminal is an optional app.
        return ok || (id.eq_ignore_ascii_case("wt.exe") && execute("powershell.exe", "", verb, None, false).is_some());
    }
    id.contains(':') && uri(id)
}

/// Shows the program's file in Explorer.
pub fn open_location(id: &str) -> bool {
    let Some(mut t) = target(id) else { return false };
    if t.to_lowercase().ends_with(".lnk") {
        t = pins::read_shortcut(Path::new(&t)).and_then(|s| s.target).unwrap_or(t);
    }
    // SAFETY: the item list is freed after use.
    unsafe {
        let l = ILCreateFromPathW(&HSTRING::from(t));
        if l.is_null() {
            return false;
        }
        input::claim_input();
        let ok = SHOpenFolderAndSelectItems(l, None, 0).is_ok();
        ILFree(Some(l));
        ok
    }
}
/// Opens the settings page Windows' own Start opens; we never remove anything ourselves.
pub fn uninstall(id: &str) -> bool {
    match id.split_once('!').filter(|_| blobs::is_packaged_id(id)) {
        Some((family, _)) => uri(&format!("ms-settings:appsfeatures-app?{family}")),
        None => uri("ms-settings:appsfeatures"),
    }
}

/// `Err` carries what to tell the user.
pub fn end_process(pid: u32) -> Result<(), &'static str> {
    let path = process::path(pid).unwrap_or_default();
    if pid == std::process::id() || rules::is_vital_process(pid, process::file_name(&path)) {
        return Err("Windows needs this process.");
    }
    let Some(h) = process::open(pid, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION) else { return Err("Windows denied access.") };
    // SAFETY: a handle we own.
    unsafe {
        let mut critical = windows::core::BOOL(0);
        if IsProcessCritical(h.0, &mut critical).is_ok() && critical.as_bool() {
            return Err("Windows needs this process.");
        }
        TerminateProcess(h.0, 1).map_err(|_| "Windows denied access.")
    }
}

pub fn power(a: PowerAction) -> bool {
    let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
    // SAFETY: plain system calls; the shutdown privilege is only switched on, never granted.
    unsafe {
        match a {
            PowerAction::Lock => LockWorkStation().is_ok(),
            PowerAction::Sleep => SetSuspendState(false, false, false),
            PowerAction::Hibernate => SetSuspendState(true, false, false),
            PowerAction::SignOut => ExitWindowsEx(EWX_LOGOFF, reason).is_ok(),
            PowerAction::Restart => shutdown_privilege() && ExitWindowsEx(EWX_REBOOT, reason).is_ok(),
            // Hybrid is what the Start menu does ("fast startup").
            PowerAction::ShutDown => shutdown_privilege() && ExitWindowsEx(EWX_POWEROFF | EWX_HYBRID_SHUTDOWN, reason).is_ok(),
        }
    }
}
fn shutdown_privilege() -> bool {
    // SAFETY: token closed by the guard, struct fully initialised.
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t).is_err() {
            return false;
        }
        let t = OwnedHandle(t);
        let mut luid = LUID::default();
        if LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid).is_err() {
            return false;
        }
        let p = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
        AdjustTokenPrivileges(t.0, false, Some(&p), 0, None, None).is_ok()
    }
}

pub fn show_desktop() {
    // SAFETY: Explorer's automation object, used once.
    let done = unsafe { CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_ALL).and_then(|s| s.ToggleDesktop()) }.is_ok();
    if !done {
        input::combo(&[0x5B, b'D' as u16]);
    }
}
/// Windows' own Start menu, even while its taskbar is hidden.
pub fn system_start() {
    let bar = tray::explorer_taskbar();
    if bar == 0 {
        input::tap(0x5B);
        return;
    }
    input::claim_input();
    // SAFETY: posting cannot hang.
    unsafe {
        let _ = PostMessageW(Some(hwnd(bar)), WM_SYSCOMMAND, WPARAM(SC_TASKLIST as usize), LPARAM(0));
    }
}
pub fn quick_settings() {
    input::combo(&[0x5B, b'A' as u16]);
}
pub fn notification_center() {
    // Windows 10 has one panel for both.
    input::combo(&[0x5B, if windows_build().0 >= 22000 { b'N' } else { b'A' } as u16]);
}
