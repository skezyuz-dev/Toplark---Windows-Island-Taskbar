//! Starts the service threads and routes actions to them.
use crate::ctx::{Ctx, Senders};
use crate::*;
use toplark_model::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::channel;
use std::sync::{Arc, OnceLock};
use windows::Win32::Foundation::HWND;

static CTX: OnceLock<Arc<Ctx>> = OnceLock::new();
/// The running services, for free functions that want to tell the user something.
pub(crate) fn ctx() -> Option<&'static Arc<Ctx>> {
    CTX.get()
}
pub(crate) fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}

/// Handle to the running services; dropping it ends them.
pub struct WinServices {
    ctx: Arc<Ctx>,
}

impl WinServices {
    /// Starts all threads and returns at once; first results arrive through `tx` moments later.
    pub fn start(cfg: &Config, tx: Tx) -> WinServices {
        let (media, media_rx) = channel();
        let (audio, audio_rx) = channel();
        let (controls, controls_rx) = channel();
        let (brightness, brightness_rx) = channel();
        let (apps, apps_rx) = channel();
        let (misc, misc_rx) = channel();
        let (notify, notify_rx) = channel();
        let (input, input_rx) = channel();
        let (shell, shell_rx) = channel();
        let (tray, tray_rx) = channel();
        let to = Senders {
            media: media.clone(),
            audio: audio.clone(),
            controls: controls.clone(),
            brightness: brightness.clone(),
            apps: apps.clone(),
            misc,
            notify: notify.clone(),
            input,
            shell: shellwin::Remote { tx: shell, hwnd: Default::default() },
            tray: tray::Remote { tx: tray, hwnd: Default::default() },
        };
        let ctx = Arc::new(Ctx::new(tx, cfg.clone(), to));
        let _ = CTX.set(ctx.clone());
        let run = |name, f: Box<dyn FnOnce(Arc<Ctx>) + Send>| {
            let c = ctx.clone();
            util::spawn(name, move || f(c));
        };
        run("windows", Box::new(move |c| shellwin::run(c, shell_rx)));
        run("media", Box::new(move |c| media::run(c, media, media_rx)));
        run("audio", Box::new(move |c| audio::run(c, audio, audio_rx)));
        run("stats", Box::new(stats::run));
        run("controls", Box::new(move |c| controls::run(c, controls, controls_rx)));
        run("brightness", Box::new(move |c| brightness::run(c, brightness, brightness_rx)));
        run("spectrum", Box::new(spectrum::run));
        run("frames", Box::new(frames::run));
        run("tray", Box::new(move |c| tray::run(c, tray_rx)));
        run("clipboard", Box::new(clipboard::run));
        run("misc", Box::new(move |c| misc::run(c, misc_rx)));
        run("apps", Box::new(move |c| apps::run(c, apps, apps_rx)));
        run("notifications", Box::new(move |c| notify::run(c, notify, notify_rx)));
        util::spawn("input", move || {
            while let Ok(Some(i)) = input_rx.recv() {
                input::remote(&i);
            }
        });
        WinServices { ctx }
    }

    /// Returns true when the action was one of ours. Only queues, so it is safe on the UI thread.
    pub fn handle(&self, a: &Action, state: &State) -> bool {
        use Action as A;
        let to = &self.ctx.to;
        let media = |m| drop(to.media.send(m));
        let audio = |m| drop(to.audio.send(m));
        let controls = |m| drop(to.controls.send(m));
        let misc = |m| drop(to.misc.send(m));
        let shell = |m| to.shell.send(m);
        match a {
            A::MediaPlayPause => media(media::Msg::PlayPause),
            A::MediaNext => media(media::Msg::Next),
            A::MediaPrev => media(media::Msg::Prev),
            A::MediaSeek(t) => media(media::Msg::Seek(*t)),
            A::MediaOpenApp => media(media::Msg::OpenApp),
            A::MediaSelectSession(id) => media(media::Msg::Select(id.clone())),

            A::SetVolume(v) => audio(audio::Msg::SetVolume(*v)),
            A::ToggleMute => audio(audio::Msg::ToggleMute),
            A::SetAppVolume(p, v) => audio(audio::Msg::SetApp(*p, *v)),
            A::ToggleAppMute(p) => audio(audio::Msg::ToggleApp(*p)),
            A::SelectOutput(id) => audio(audio::Msg::Output(id.clone())),
            A::SelectInput(id) => audio(audio::Msg::Input(id.clone())),
            A::SetMicVolume(v) => audio(audio::Msg::MicVolume(*v)),
            A::ToggleMic => audio(audio::Msg::ToggleMic),

            A::SetBrightness(v) => drop(to.brightness.send(brightness::Msg::Set(*v))),
            A::ToggleWifi => controls(controls::Msg::ToggleWifi),
            A::ToggleBluetooth => controls(controls::Msg::ToggleBluetooth),
            A::ToggleNightLight => controls(controls::Msg::ToggleNightLight),
            A::ToggleFocusAssist => controls(controls::Msg::ToggleFocus),
            A::SetPowerPlan(id) => controls(controls::Msg::Plan(id.clone())),

            A::ActivateGroup(id) => shell(shellwin::Msg::Activate(id.clone())),
            A::LaunchNew(id) => shell(shellwin::Msg::LaunchNew(id.clone())),
            A::FocusWindow(h) => shell(shellwin::Msg::Focus(*h)),
            A::FocusProcess(pid) => shell(shellwin::Msg::FocusProcess(*pid)),
            A::CloseWindow(h) => shell(shellwin::Msg::Close(*h)),
            A::MinimizeWindow(h) => shell(shellwin::Msg::Minimize(*h)),
            A::CloseGroup(id) => shell(shellwin::Msg::CloseGroup(id.clone())),
            A::PinApp(id) => shell(shellwin::Msg::Pin(id.clone())),
            A::UnpinApp(id) => shell(shellwin::Msg::Unpin(id.clone())),
            A::ReorderPins(p) => shell(shellwin::Msg::Reorder(p.clone())),
            A::NextKeyboardLayout => shell(shellwin::Msg::NextLayout),
            A::TrayClick(id, b) => to.tray.send(tray::Msg::Click(id.clone(), *b)),

            A::Launch(id) => misc(misc::Msg::Launch(id.clone(), false)),
            A::LaunchAdmin(id) => misc(misc::Msg::Launch(id.clone(), true)),
            A::OpenLocation(id) => misc(misc::Msg::Location(id.clone())),
            A::UninstallApp(id) => misc(misc::Msg::Uninstall(id.clone())),
            A::ShowDesktop => misc(misc::Msg::ShowDesktop),
            A::OpenQuickSettings => misc(misc::Msg::QuickSettings),
            A::OpenNotificationCenter => misc(misc::Msg::NotificationCenter),
            A::OpenSystemStart => misc(misc::Msg::SystemStart),
            A::EndProcess(pid) => misc(misc::Msg::EndProcess(*pid)),
            A::Power(p) => misc(misc::Msg::Power(*p)),
            A::TestSpeakers => misc(misc::Msg::TestSpeakers),
            A::Screenshot => misc(misc::Msg::Screenshot),
            A::Snip => misc(misc::Msg::Snip),
            A::ToggleRecording => misc(misc::Msg::Record),
            A::PickColor => misc(misc::Msg::PickColor),
            A::CopyText(s) => misc(misc::Msg::Copy(s.clone())),
            A::UseClip { id, paste, plain } => {
                let Some(c) = state.clips.iter().find(|c| c.id == *id) else { return true };
                let data = match &c.data {
                    ClipData::Files(f) if *plain => ClipData::Text(f.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\r\n")),
                    // Only the clipboard service has the full picture; the app uses `use_image`.
                    ClipData::Image { .. } => return false,
                    d => d.clone(),
                };
                misc(misc::Msg::Use(data, *paste));
            }
            A::OpenSite(url) => misc(misc::Msg::OpenSite(url.clone())),
            A::CloseSite => misc(misc::Msg::CloseSite),
            A::Remote(i) => drop(to.input.send(Some(i.clone()))),

            // Belong to the notification service too, so they are not claimed here.
            A::DismissNotification(id) => {
                let _ = to.notify.send(notify::Msg::Remove(*id));
                return false;
            }
            A::ClearNotifications => {
                let _ = to.notify.send(notify::Msg::RemoveAll);
                return false;
            }
            _ => return false,
        }
        true
    }

    /// Puts a picture from the history on the clipboard and, if asked, pastes it.
    pub fn use_image(&self, png: Vec<u8>, paste: bool) {
        let _ = self.ctx.to.misc.send(misc::Msg::UseImage(png, paste));
    }

    /// Measure microphone and output levels; on only while something shows them.
    pub fn watch_levels(&self, on: bool) {
        if self.ctx.levels.swap(on, Relaxed) != on {
            let _ = self.ctx.to.audio.send(audio::Msg::Refresh);
        }
    }

    pub fn config_changed(&self, cfg: &Config) {
        let c = &self.ctx;
        c.set_cfg(cfg.clone());
        c.spectrum.notify();
        c.fps.notify();
        c.to.shell.send(shellwin::Msg::Config);
        let _ = c.to.notify.send(notify::Msg::Config);
        let bar = cfg.taskbar.enabled && cfg.taskbar.show_tray;
        if c.own_bar.swap(bar, Relaxed) != bar {
            c.to.tray.send(tray::Msg::Enable(bar));
        }
    }
}

impl Drop for WinServices {
    fn drop(&mut self) {
        let c = &self.ctx;
        c.stop.store(true, Relaxed);
        c.spectrum.notify();
        c.fps.notify();
        // First of all let programs reach Explorer's tray again.
        c.to.tray.send(tray::Msg::Quit);
        c.to.shell.send(shellwin::Msg::Quit);
        let _ = c.to.media.send(media::Msg::Quit);
        let _ = c.to.audio.send(audio::Msg::Quit);
        let _ = c.to.controls.send(controls::Msg::Quit);
        let _ = c.to.brightness.send(brightness::Msg::Quit);
        let _ = c.to.apps.send(apps::Msg::Quit);
        let _ = c.to.notify.send(notify::Msg::Quit);
        let _ = c.to.input.send(None);
        // This one may still be finishing a recording.
        let (done, wait) = channel();
        if c.to.misc.send(misc::Msg::Quit(done)).is_ok() {
            let _ = wait.recv_timeout(std::time::Duration::from_secs(6));
        }
    }
}
