//! The web drawer: a pinned site in a small browser window under the ledge.
//!
//! It is the user's own Edge or Chrome in app mode, so sign-ins, extensions and updates just work.
use crate::hwnd;
use crate::process;
use crate::util::*;
use crate::winfo::{class, top_level};
use toplark_model::{Config, LedgeSide};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Default)]
pub struct Sites {
    open: Option<(String, isize)>,
}

/// Browsers that understand `--app=`.
const CHROMIUM: [&str; 4] = ["msedge.exe", "chrome.exe", "brave.exe", "vivaldi.exe"];

fn browser() -> Option<String> {
    // The default browser if it can do it, else whichever is installed.
    let prog = reg::string(HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\https\\UserChoice", "ProgId").unwrap_or_default().to_lowercase();
    let mut names = CHROMIUM.to_vec();
    names.sort_by_key(|n| !prog.starts_with(n.trim_end_matches(".exe")));
    let find = |root: HKEY, n: &str| reg::string(root, &format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{n}"), "");
    names.into_iter().find_map(|n| find(HKEY_CURRENT_USER, n).or_else(|| find(HKEY_LOCAL_MACHINE, n))).map(|p| p.trim_matches('"').to_string()).filter(|p| std::path::Path::new(p).is_file())
}

/// Physical position and size of the drawer on the monitor that shows the ledge.
fn place(cfg: &Config) -> (i32, i32, i32, i32) {
    // SAFETY: plain getters with a sized struct.
    unsafe {
        let m = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut i);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = dx as f32 / 96.;
        let r = i.rcWork;
        let (ww, wh) = (r.right - r.left, r.bottom - r.top);
        let (w, h) = (((1040. * s) as i32).min(ww * 9 / 10), ((680. * s) as i32).min(wh * 8 / 10));
        // Clear of the closed ledge.
        let gap = (48. * s * cfg.ledge.size.clamp(0.5, 2.)) as i32;
        match cfg.ledge.side {
            LedgeSide::Top => (r.left + (ww - w) / 2, r.top + gap, w, h),
            LedgeSide::Left => (r.left + gap, r.top + (wh - h) / 2, w, h),
            LedgeSide::Right => (r.right - gap - w, r.top + (wh - h) / 2, w, h),
        }
    }
}

fn browser_windows(exe: &str) -> Vec<isize> {
    top_level()
        .into_iter()
        // SAFETY: plain getter.
        .filter(|h| unsafe { IsWindowVisible(*h) }.as_bool() && class(*h).starts_with("Chrome_WidgetWin"))
        .map(|h| h.0 as isize)
        .filter(|h| process::path(process::window_pid(*h)).is_some_and(|p| process::file_name(&p).eq_ignore_ascii_case(process::file_name(exe))))
        .collect()
}

impl Sites {
    /// Opens the site, or shows it again when it is already there.
    pub fn open(&mut self, url: &str, cfg: &Config) -> bool {
        // SAFETY: plain getter.
        let alive = |h: isize| unsafe { IsWindow(Some(hwnd(h))) }.as_bool();
        if let Some((u, h)) = &self.open {
            if u == url && alive(*h) {
                crate::winfo::focus(*h);
                return true;
            }
        }
        self.close();
        // Never hand anything but a web address to the browser's command line.
        if !(url.starts_with("https://") || url.starts_with("http://")) || url.contains(['"', ' ']) {
            return false;
        }
        let Some(exe) = browser() else { return false };
        let (x, y, w, h) = place(cfg);
        let before = browser_windows(&exe);
        const NO_CONSOLE: u32 = 0x0800_0000;
        let started = Command::new(&exe)
            .arg(format!("--app={url}"))
            .arg(format!("--window-size={w},{h}"))
            .arg(format!("--window-position={x},{y}"))
            .creation_flags(NO_CONSOLE)
            .spawn();
        if started.is_err() {
            return false;
        }
        // A running browser takes the request over, so the window rarely belongs to the process we started.
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(100));
            let Some(id) = browser_windows(&exe).into_iter().find(|h| !before.contains(h)) else { continue };
            // SAFETY: calls on another program's window; they fail harmlessly if it closed.
            unsafe {
                // App windows remember their last place and ignore the one asked for.
                let _ = SetWindowPos(hwnd(id), Some(HWND_TOPMOST), x, y, w, h, SWP_ASYNCWINDOWPOS);
            }
            self.open = Some((url.to_string(), id));
            return true;
        }
        true
    }
    pub fn close(&mut self) {
        if let Some((_, h)) = self.open.take() {
            // SAFETY: a polite close request; posting cannot hang.
            unsafe {
                let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}
