//! What the worker threads have in common.
use crate::desk;
use toplark_model::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, RwLock};
use std::thread::JoinHandle;

/// A value one thread replaces and others read. The lock is only ever held for a copy, so the UI
/// thread may use it.
pub struct Slot<T>(RwLock<T>);
impl<T: Clone> Slot<T> {
    pub fn new(t: T) -> Slot<T> {
        Slot(RwLock::new(t))
    }
    pub fn get(&self) -> T {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn set(&self, t: T) {
        self.edit(|x| *x = t)
    }
    pub fn edit(&self, f: impl FnOnce(&mut T)) {
        f(&mut self.0.write().unwrap_or_else(|e| e.into_inner()))
    }
}

/// The user's own folders.
#[derive(Clone, Debug, Default)]
pub struct Folders {
    pub home: PathBuf,
    /// More than one when OneDrive keeps its own Desktop or Documents.
    pub desktop: Vec<PathBuf>,
    pub documents: Vec<PathBuf>,
    pub downloads: PathBuf,
}
impl Folders {
    /// From the environment; right unless the user moved a folder.
    pub fn guess() -> Folders {
        let var = |n: &str| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute());
        let home = var("USERPROFILE").or_else(|| var("HOME")).unwrap_or_default();
        let roots: Vec<PathBuf> = [Some(home.clone()), var("OneDrive")].into_iter().flatten().collect();
        let under = |n: &str| roots.iter().map(|r| r.join(n)).filter(|p| p.is_dir()).collect::<Vec<_>>();
        Folders { desktop: under("Desktop"), documents: under("Documents"), downloads: home.join("Downloads"), home }
    }
}

/// What the phone remote shows of the PC.
#[derive(Clone, Default)]
pub struct Live {
    pub media: Option<Media>,
    pub volume: f32,
    pub muted: bool,
    pub mic_muted: bool,
    /// CPU, GPU, RAM (percent) and temperature.
    pub stats: [Option<f32>; 4],
    pub apps: Arc<Vec<App>>,
}

/// Euro reference rates: currency code -> units per euro.
pub type Rates = Arc<std::collections::BTreeMap<String, f64>>;

type Listener = Box<dyn Fn() + Send + Sync>;

pub struct Shared {
    pub tx: Tx,
    pub dir: PathBuf,
    pub folders: Folders,
    pub desk: Sender<desk::Msg>,
    config: Slot<Arc<Config>>,
    pub clips: Slot<Arc<Vec<Clip>>>,
    pub snippets: Slot<Arc<Vec<Snippet>>>,
    pub shelf: Slot<Arc<Vec<ShelfItem>>>,
    pub rates: Slot<Rates>,
    live: Slot<Live>,
    /// Told when `live` changes; set while phones are connected.
    live_listener: RwLock<Option<Listener>>,
    /// Reports from scripts go to the thread that keeps the list of agents.
    pub agents: Slot<Option<Sender<crate::watch::Msg>>>,
}
impl Shared {
    pub fn new(cfg: &Config, dir: PathBuf, folders: Folders, tx: Tx, desk: Sender<desk::Msg>) -> Shared {
        Shared {
            tx,
            dir,
            folders,
            desk,
            config: Slot::new(Arc::new(cfg.clone())),
            clips: Slot::new(Default::default()),
            snippets: Slot::new(Default::default()),
            shelf: Slot::new(Default::default()),
            rates: Slot::new(Default::default()),
            live: Slot::new(Default::default()),
            live_listener: RwLock::new(None),
            agents: Slot::new(None),
        }
    }
    pub fn config(&self) -> Arc<Config> {
        self.config.get()
    }
    pub fn set_config(&self, cfg: &Config) {
        self.config.set(Arc::new(cfg.clone()))
    }
    pub fn live(&self, f: impl FnOnce(&mut Live)) {
        self.live.edit(f);
        if let Some(l) = &*self.live_listener.read().unwrap_or_else(|e| e.into_inner()) {
            l();
        }
    }
    pub fn live_now(&self) -> Live {
        self.live.get()
    }
    pub fn listen_live(&self, l: Option<Listener>) {
        *self.live_listener.write().unwrap_or_else(|e| e.into_inner()) = l;
    }
    /// Adds a line to the notification list.
    pub fn notify(&self, app: &str, title: &str, body: &str, action: Option<Action>) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let time = chrono::Local::now();
        // Far above ids handed out by Windows, and different after a restart.
        let id = (1 << 62) | ((time.timestamp_millis() as u64) << 12) | (NEXT.fetch_add(1, Ordering::Relaxed) & 0xfff);
        self.tx.send(Update::Notify(Notification { id, app: app.into(), icon: None, title: title.into(), body: body.into(), time, action }));
    }
}

pub fn toast(title: impl Into<String>, body: impl Into<String>, secs: f32) -> Update {
    Update::Toast(Some(Toast { kind: ToastKind::Info, title: title.into(), body: body.into(), icon: None, secs }))
}

/// `None` only when the system is out of threads; the feature is then missing, the app is not.
pub fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> Option<JoinHandle<()>> {
    std::thread::Builder::new().name(name.into()).spawn(f).ok()
}
