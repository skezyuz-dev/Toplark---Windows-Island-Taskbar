//! Writes panics to `crash.log` and puts Windows' taskbar back before the process goes.
use std::io::Write;

pub fn install() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let path = super::sys::data_dir().join("crash.log");
        // Keep the file from growing for ever.
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
            _ = std::fs::remove_file(&path);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let thread = std::thread::current();
            _ = writeln!(
                f,
                "{} {} v{} thread '{}': {info}\n{}\n",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                toplark_model::APP_NAME,
                env!("CARGO_PKG_VERSION"),
                thread.name().unwrap_or("?"),
                std::backtrace::Backtrace::force_capture()
            );
        }
        if std::thread::current().name() == Some("main") {
            super::explorer::restore();
        }
        default(info);
    }));
}
