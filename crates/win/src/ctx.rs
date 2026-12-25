//! What the service threads share.
use crate::{apps, audio, brightness, controls, media, misc, notify, shellwin, tray};
use toplark_model::{Action, Config, RemoteInput, Toast, ToastKind, Tx, Update};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::Duration;

pub struct Ctx {
    pub tx: Tx,
    cfg: RwLock<Arc<Config>>,
    pub to: Senders,
    /// A media player says it is playing.
    pub playing: AtomicBool,
    /// Some program has an open sound stream.
    pub sounding: AtomicBool,
    /// Goes up when the default output changes.
    pub output_gen: AtomicU32,
    /// The Call tab is open, so sound levels are worth measuring.
    pub levels: AtomicBool,
    pub stop: AtomicBool,
    pub spectrum: Wake,
    /// Process id of the fullscreen game in front, 0 for none.
    pub game_pid: AtomicU32,
    pub fps: Wake,
    /// Our own taskbar shows the notification area.
    pub own_bar: AtomicBool,
}

/// One queue per service thread. Sending never blocks, which is what the UI thread needs.
pub struct Senders {
    pub media: Sender<media::Msg>,
    pub audio: Sender<audio::Msg>,
    pub controls: Sender<controls::Msg>,
    pub brightness: Sender<brightness::Msg>,
    pub apps: Sender<apps::Msg>,
    pub misc: Sender<misc::Msg>,
    pub notify: Sender<notify::Msg>,
    /// Phone remote input; `None` ends the thread.
    pub input: Sender<Option<RemoteInput>>,
    pub shell: shellwin::Remote,
    pub tray: tray::Remote,
}

impl Ctx {
    pub fn new(tx: Tx, cfg: Config, to: Senders) -> Ctx {
        Ctx {
            tx,
            own_bar: AtomicBool::new(cfg.taskbar.enabled && cfg.taskbar.show_tray),
            cfg: RwLock::new(Arc::new(cfg)),
            to,
            playing: Default::default(),
            sounding: Default::default(),
            output_gen: Default::default(),
            levels: Default::default(),
            stop: Default::default(),
            spectrum: Default::default(),
            game_pid: Default::default(),
            fps: Default::default(),
        }
    }
    pub fn cfg(&self) -> Arc<Config> {
        self.cfg.read().map(|c| c.clone()).unwrap_or_default()
    }
    pub fn set_cfg(&self, c: Config) {
        if let Ok(mut g) = self.cfg.write() {
            *g = Arc::new(c);
        }
    }
    pub fn stopping(&self) -> bool {
        self.stop.load(Relaxed)
    }
    pub fn toast(&self, kind: ToastKind, title: impl Into<String>, body: impl Into<String>) {
        self.tx.send(Update::Toast(Some(Toast { kind, title: title.into(), body: body.into(), icon: None, secs: 2.5 })));
    }
    pub fn info(&self, title: impl Into<String>, body: impl Into<String>) {
        self.toast(ToastKind::Info, title, body);
    }
    pub fn run(&self, a: Action) {
        self.tx.send(Update::Run(a));
    }
}

/// Lets a worker sleep for real while it has nothing to do.
#[derive(Default)]
pub struct Wake(Mutex<bool>, Condvar);
impl Wake {
    pub fn notify(&self) {
        if let Ok(mut g) = self.0.lock() {
            *g = true;
            self.1.notify_all();
        }
    }
    /// Until notified, or until the time is up.
    pub fn wait(&self, d: Option<Duration>) {
        let Ok(g) = self.0.lock() else { return };
        let mut g = match d {
            Some(d) => match self.1.wait_timeout_while(g, d, |n| !*n) {
                Ok((g, _)) => g,
                Err(_) => return,
            },
            None => match self.1.wait_while(g, |n| !*n) {
                Ok(g) => g,
                Err(_) => return,
            },
        };
        *g = false;
    }
}
