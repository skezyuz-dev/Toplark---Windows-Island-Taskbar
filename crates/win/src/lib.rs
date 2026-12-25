//! Windows system services: everything Toplark knows about the PC and everything it can do to it.
//!
//! Each service is a thread that sleeps until Windows reports a change and then sends an
//! `Update`; only the once-a-second statistics tick. COM objects never leave their thread.
//! [`logic`] holds the parts without Windows calls and builds everywhere.
pub mod logic;

#[cfg(windows)]
mod apps;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod audio_events;
#[cfg(windows)]
mod battery;
#[cfg(windows)]
mod brightness;
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod controls;
#[cfg(windows)]
mod ctx;
#[cfg(windows)]
mod dpapi;
#[cfg(windows)]
mod frames;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod input;
#[cfg(windows)]
mod launch;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod misc;
#[cfg(windows)]
mod mp4;
#[cfg(windows)]
mod notify;
#[cfg(windows)]
mod obs;
#[cfg(windows)]
mod pdh;
#[cfg(windows)]
mod pins;
#[cfg(windows)]
mod policy;
#[cfg(windows)]
mod power;
#[cfg(windows)]
mod process;
#[cfg(windows)]
mod record;
#[cfg(windows)]
mod services;
#[cfg(windows)]
mod shellwin;
#[cfg(windows)]
mod sites;
#[cfg(windows)]
mod spectrum;
#[cfg(windows)]
mod stats;
#[cfg(windows)]
mod thumbs;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod util;
#[cfg(windows)]
mod winfo;

#[cfg(windows)]
pub use {
    clipboard::{clipboard_text, set_clipboard_files, set_clipboard_image, set_clipboard_text},
    dpapi::{protect, unprotect},
    frames::{fps_needs_permission, request_fps_permission},
    input::paste,
    services::WinServices,
    thumbs::capture_thumbs,
    tray::explorer_taskbar,
};
#[cfg(windows)]
pub(crate) use services::{ctx, hwnd};

/// `dwExtraInfo` of every key and mouse event we inject, so our own hooks can let them pass.
pub const INJECTED: usize = 0x5045_5243;
