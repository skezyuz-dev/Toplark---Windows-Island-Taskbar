//! Our icon in the notification area.
use super::sys::fill_wide;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

/// Sent to the host window with the mouse message in the low word of lparam.
pub const WM_TRAY: u32 = WM_APP + 2;

pub struct Tray(HWND);
impl Tray {
    pub fn new(host: HWND) -> Tray {
        let t = Tray(host);
        t.add();
        t
    }
    /// Also called when Explorer restarts and has forgotten every icon.
    pub fn add(&self) {
        let mut d = self.data();
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = super::window::app_icon();
        fill_wide(&mut d.szTip, toplark_model::APP_NAME);
        // SAFETY: the structure carries its size; the icon is a shared resource.
        unsafe {
            _ = Shell_NotifyIconW(NIM_ADD, &d);
            d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
        }
    }
    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.0, uID: 1, ..Default::default() }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: as in `add`.
        unsafe { _ = Shell_NotifyIconW(NIM_DELETE, &self.data()) };
    }
}
