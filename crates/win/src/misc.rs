//! One STA thread for everything that is asked for and done: launching, clipboard, screenshots...
use crate::ctx::Ctx;
use crate::logic::sound;
use crate::sites::Sites;
use crate::util::*;
use crate::{capture, clipboard, input, launch, record};
use toplark_model::{ClipData, PowerAction};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};

pub enum Msg {
    /// App id, path or URI; as administrator.
    Launch(String, bool),
    Location(String),
    Uninstall(String),
    EndProcess(u32),
    Power(PowerAction),
    ShowDesktop,
    QuickSettings,
    NotificationCenter,
    SystemStart,
    TestSpeakers,
    Copy(String),
    /// Put a history item back; with the flag, also paste it.
    Use(ClipData, bool),
    /// The same for a picture, as PNG bytes.
    UseImage(Vec<u8>, bool),
    PickColor,
    Screenshot,
    Snip,
    Record,
    OpenSite(String),
    CloseSite,
    /// Answers once open files are complete.
    Quit(Sender<()>),
}

pub fn run(ctx: Arc<Ctx>, rx: Receiver<Msg>) {
    let _com = Com::sta();
    let mut sites = Sites::default();
    let mut recorder = record::Recorder::default();
    while let Ok(m) = rx.recv() {
        let failed = |what: &str, body: &str| ctx.info(what, body);
        match m {
            Msg::Launch(id, admin) => {
                // Declining the administrator prompt is not an error worth a banner.
                if !launch::launch(&id, admin) && !admin {
                    failed("Could not open that", &id);
                }
            }
            Msg::Location(id) => {
                if !launch::open_location(&id) {
                    failed("No file location", "Store apps have none.");
                }
            }
            Msg::Uninstall(id) => {
                launch::uninstall(&id);
            }
            Msg::EndProcess(pid) => {
                if let Err(e) = launch::end_process(pid) {
                    failed("Process not ended", e);
                }
            }
            Msg::Power(a) => {
                if !launch::power(a) {
                    failed("Windows refused", "Another program or a policy is in the way.");
                }
            }
            Msg::ShowDesktop => launch::show_desktop(),
            Msg::QuickSettings => launch::quick_settings(),
            Msg::NotificationCenter => launch::notification_center(),
            Msg::SystemStart => launch::system_start(),
            Msg::TestSpeakers => spawn("speaker-test", || {
                let w = sound::speaker_test_wav();
                // SAFETY: SND_MEMORY reads a complete WAV file; synchronous, so it outlives playback.
                unsafe {
                    let _ = PlaySoundW(PCWSTR(w.as_ptr() as _), None, SND_MEMORY | SND_SYNC | SND_NODEFAULT);
                }
            }),
            Msg::Copy(s) => {
                clipboard::set_clipboard_text(&s);
            }
            Msg::Use(data, paste) => {
                let ok = match &data {
                    ClipData::Text(s) | ClipData::Link(s) => clipboard::set_clipboard_text(s),
                    ClipData::Files(f) => clipboard::set_clipboard_files(f),
                    ClipData::Image { thumb, .. } => thumb.to_png().is_some_and(|p| clipboard::set_clipboard_image(&p)),
                };
                used(&ctx, ok, paste);
            }
            Msg::UseImage(png, paste) => used(&ctx, clipboard::set_clipboard_image(&png), paste),
            Msg::PickColor => capture::pick_color(ctx.clone()),
            Msg::Screenshot => capture::screenshot(&ctx),
            Msg::Snip => {
                if !launch::uri("ms-screenclip:") {
                    input::combo(&[0x5B, 0x10, b'S' as u16]);
                }
            }
            Msg::Record => recorder.toggle(&ctx),
            Msg::OpenSite(url) => {
                if !sites.open(&url, &ctx.cfg()) {
                    failed("Could not open the site", "Toplark needs Edge or Chrome for this.");
                }
            }
            Msg::CloseSite => sites.close(),
            Msg::Quit(done) => {
                sites.close();
                recorder.finish();
                let _ = done.send(());
                return;
            }
        }
    }
}

fn used(ctx: &Ctx, ok: bool, paste: bool) {
    if !ok {
        ctx.info("Clipboard is busy", "Another program is holding it.");
    } else if paste {
        // Give our own popup time to close and hand the keyboard back.
        std::thread::sleep(Duration::from_millis(90));
        input::paste();
    }
}
