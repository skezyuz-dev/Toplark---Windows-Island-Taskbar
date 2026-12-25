//! Everything that needs no Windows API: storage, clipboard history, reminders, weather, lyrics,
//! search, phone transfer and remote, scripts, agents. Runs and is tested on any platform.
//!
//! Each worker thread owns its data and answers with [`Update`]s. [`Services::handle`] and
//! [`Services::observe`] run on the UI thread and only pass messages on.
mod conf;
mod desk;
mod online;
mod search;
mod shared;
mod store;
mod watch;
mod web;

pub use conf::{export_profile, import_profile, load_config, save_config};
pub use desk::clips::expand_snippet;
pub use shared::Folders;

use desk::clips::Pictures;
use toplark_model::*;
use shared::{spawn, toast, Shared};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Duration;

/// Encrypts data for the signed-in user. The app supplies Windows' DPAPI.
pub trait Protect {
    fn seal(&self, plain: &[u8]) -> Option<Vec<u8>>;
    /// `None` when it was sealed by someone else or is damaged.
    fn open(&self, sealed: &[u8]) -> Option<Vec<u8>>;
}

pub struct Services {
    shared: Arc<Shared>,
    pictures: Arc<Pictures>,
    online: Sender<online::Msg>,
    lyrics: Sender<online::lyrics::Msg>,
    search: Sender<search::Msg>,
    web: Sender<web::Msg>,
    watch: Sender<watch::Msg>,
    desk_thread: Option<std::thread::JoinHandle<()>>,
}
impl Services {
    /// Starts background threads and sends the initial state through `tx`.
    pub fn start(cfg: &Config, data_dir: PathBuf, tx: Tx) -> Services {
        Services::start_with(cfg, data_dir, tx, None)
    }
    /// With `protect`, clipboard history is kept across restarts, encrypted. Without it only pinned
    /// items are written to disk.
    pub fn start_with(cfg: &Config, data_dir: PathBuf, tx: Tx, protect: Option<Box<dyn Protect + Send + Sync>>) -> Services {
        Services::start_in(cfg, data_dir, tx, protect, Folders::guess())
    }
    /// For callers that know where the user's folders really are (Windows' known folders can be
    /// moved to another drive).
    pub fn start_in(cfg: &Config, data_dir: PathBuf, tx: Tx, protect: Option<Box<dyn Protect + Send + Sync>>, folders: Folders) -> Services {
        let protect: Option<Arc<dyn Protect + Send + Sync>> = protect.map(Arc::from);
        let (desk, desk_rx) = channel();
        let shared = Arc::new(Shared::new(cfg, data_dir, folders, tx, desk));
        let pictures = Arc::new(Pictures::new(&shared.dir, protect.clone()));
        let (s, p) = (shared.clone(), pictures.clone());
        let desk_thread = spawn("toplark-desk", move || desk::run(s, desk_rx, protect, p));
        Services {
            online: worker(&shared, "toplark-online", online::run),
            lyrics: worker(&shared, "toplark-lyrics", online::lyrics::run),
            search: worker(&shared, "toplark-search", search::run),
            web: worker(&shared, "toplark-web", web::run),
            watch: worker(&shared, "toplark-watch", watch::run),
            desk_thread,
            pictures,
            shared,
        }
    }

    /// Returns true when the action was one of ours.
    pub fn handle(&self, a: &Action, state: &State) -> bool {
        use Action::*;
        match a {
            PinClip(..) | DeleteClip(_) | ClearClips | AddSnippet(..) | DeleteSnippet(_) | AddTodo(_) | ToggleTodo(_) | DeleteTodo(_)
            | SetNote(_) | AddReminder(_) | SnoozeReminder(..) | DoneReminder(_) | DeleteReminder(_) | TimerToggle | TimerReset
            | TimerAdjust(_) | ShelfAdd(_) | ShelfRemove(_) | ShelfClear => {
                let _ = self.shared.desk.send(desk::Msg::Do(a.clone()));
            }
            DismissNotification(id) => {
                let rest = state.notifications.iter().filter(|n| n.id != *id).cloned().collect();
                self.shared.tx.send(Update::Notifications(rest));
            }
            ClearNotifications => self.shared.tx.send(Update::Notifications(vec![])),
            ShareStart | ShareStop | DeckStart | DeckStop | DeckAllow(..) | DeckForget(_) => {
                let _ = self.web.send(web::Msg::Do(a.clone()));
            }
            RefreshWeather => {
                let _ = self.online.send(online::Msg::RefreshWeather);
            }
            ClearAgents => {
                let _ = self.watch.send(watch::Msg::ClearAgents);
            }
            Search(q) => {
                let _ = self.search.send(search::Msg::Query(q.clone()));
            }
            Launch(id) => {
                // Not ours to do, but what people open often should come first in search.
                let _ = self.search.send(search::Msg::Launched(id.clone()));
                return false;
            }
            _ => return false,
        }
        true
    }

    /// Sees every update before the state does (copied items, song changes, app list...).
    pub fn observe(&self, u: &Update) {
        match u {
            Update::Copied(data, png, source) => {
                let _ = self.shared.desk.send(desk::Msg::Copied(data.clone(), png.clone(), source.clone()));
            }
            Update::Media(m) => {
                let _ = self.lyrics.send(online::lyrics::Msg::Song(m.as_ref().map(online::lyrics::Song::of)));
                self.shared.live(|l| l.media = m.clone());
            }
            Update::Audio(a) => self.shared.live(|l| (l.volume, l.muted, l.mic_muted) = (a.volume, a.muted, a.mic_muted)),
            Update::Stats(s) => self.shared.live(|l| {
                l.stats = [Some(s.cpu), s.gpu, Some(s.ram()), s.cpu_temp.or(s.gpu_temp)];
            }),
            Update::Apps(apps) => {
                self.shared.live(|l| l.apps = Arc::new(apps.clone()));
                let _ = self.search.send(search::Msg::Apps(apps.clone()));
            }
            Update::RecentFiles(f) => {
                let _ = self.search.send(search::Msg::Recent(f.clone()));
            }
            _ => {}
        }
    }

    pub fn config_changed(&self, cfg: &Config) {
        self.shared.set_config(cfg);
        let _ = self.shared.desk.send(desk::Msg::ConfigChanged);
        let _ = self.online.send(online::Msg::ConfigChanged);
        let _ = self.lyrics.send(online::lyrics::Msg::ConfigChanged);
        let _ = self.web.send(web::Msg::ConfigChanged);
        let _ = self.watch.send(watch::Msg::ConfigChanged);
    }

    /// Full bytes of an image clip (PNG), for putting it back on the clipboard.
    pub fn clip_png(&self, id: u64) -> Option<Vec<u8>> {
        self.pictures.png(id)
    }

    /// Writes pending changes now, for the moment Windows says it is shutting down. Waits two
    /// seconds at most.
    pub fn flush(&self) {
        let (tx, rx) = channel();
        if self.shared.desk.send(desk::Msg::Flush(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(2));
        }
    }
}
impl Drop for Services {
    /// Saves everything and closes the network ports.
    fn drop(&mut self) {
        let (done, wait) = channel();
        if self.web.send(web::Msg::Quit(done)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_secs(1));
        }
        let _ = self.shared.desk.send(desk::Msg::Quit);
        if let Some(t) = self.desk_thread.take() {
            let _ = t.join();
        }
    }
}

fn worker<M: Send + 'static>(shared: &Arc<Shared>, name: &str, run: fn(Arc<Shared>, std::sync::mpsc::Receiver<M>)) -> Sender<M> {
    let (tx, rx) = channel();
    let s = shared.clone();
    spawn(name, move || run(s, rx));
    tx
}
