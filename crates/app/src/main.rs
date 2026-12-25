//! `toplark`: puts the scenes on screen. Everything that touches Windows is under `host`.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(any(windows, test))]
mod keys;
#[cfg(any(windows, test))]
mod place;
#[cfg(any(windows, test))]
mod trust;

#[cfg(windows)]
mod host;

#[cfg(windows)]
fn main() {
    // Claude Code runs this for its status line and waits for the output, so nothing comes first.
    if std::env::args().nth(1).as_deref() == Some("--claude-status") {
        std::process::exit(toplark_claude::status_line());
    }
    std::process::exit(host::main());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("{} runs on Windows 10 and 11 only.", toplark_model::APP_NAME);
}
