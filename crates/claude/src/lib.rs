//! Watches Claude Code: its sessions, usage and plan limits. Read-only except for its hooks in
//! `settings.json`, which are added and removed when the user asks. Runs and is tested on any
//! platform. Nothing leaves the PC: see docs/CLAUDE-MONITOR.md.
mod connect;
mod locate;
mod logs;
mod pid;
mod report;
mod server;
mod sessions;
#[cfg(test)]
mod testing;

use chrono::{DateTime, Local, NaiveDate, Utc};
use connect::{Entries, Settings};
use locate::Env;
use logs::Logs;
use toplark_model::*;
use report::Report;
use server::Server;
use sessions::Sessions;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

pub use report::status_line;

/// Encrypts data for the signed-in user. The app supplies Windows' DPAPI.
pub trait Protect: Send + Sync {
    fn seal(&self, plain: &[u8]) -> Option<Vec<u8>>;
    fn open(&self, sealed: &[u8]) -> Option<Vec<u8>>;
}

enum Msg {
    Enabled(bool),
    Connect,
    Disconnect,
    Report(Report),
    Quit,
}

pub struct ClaudeService {
    tx: Sender<Msg>,
}

impl ClaudeService {
    /// Starts the background work and sends the first [`Update::Claude`].
    pub fn start(cfg: &Config, data_dir: PathBuf, tx: Tx, protect: Option<Arc<dyn Protect>>) -> ClaudeService {
        ClaudeService::start_in(cfg, data_dir, tx, protect, Box::new(locate::system_env), CLAUDE_PORT)
    }

    fn start_in(cfg: &Config, data_dir: PathBuf, out: Tx, protect: Option<Arc<dyn Protect>>, env: Box<Env>, port: u16) -> ClaudeService {
        let (tx, rx) = channel();
        let worker = Worker { enabled: cfg.claude.enabled, data_dir, out, protect, env, port, tx: tx.clone(), sent: None, folder: None, look: Instant::now(), missed: false };
        // Without the thread the feature is off; that is no reason to take the app down.
        let _ = std::thread::Builder::new().name("claude".into()).spawn(move || worker.run(&rx));
        ClaudeService { tx }
    }

    /// Returns true when the action was one of ours. Never blocks.
    pub fn handle(&self, a: &Action) -> bool {
        let msg = match a {
            Action::ClaudeConnect => Msg::Connect,
            Action::ClaudeDisconnect => Msg::Disconnect,
            _ => return false,
        };
        let _ = self.tx.send(msg);
        true
    }

    pub fn config_changed(&self, cfg: &Config) {
        let _ = self.tx.send(Msg::Enabled(cfg.claude.enabled));
    }
}

impl Drop for ClaudeService {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Quit);
    }
}

/// How often to look whether Claude Code was installed, and into every session's subagent folder.
const RARELY: Duration = Duration::from_secs(600);

struct Worker {
    enabled: bool,
    data_dir: PathBuf,
    out: Tx,
    protect: Option<Arc<dyn Protect>>,
    env: Box<Env>,
    port: u16,
    tx: Sender<Msg>,
    sent: Option<Claude>,
    /// `None` while Claude Code is not on this PC, or the feature is off.
    folder: Option<Folder>,
    /// When to look at the files again.
    look: Instant,
    /// The port could not be opened; try again at the next look.
    missed: bool,
}

/// All we know about the Claude folder.
struct Folder {
    settings: Settings,
    settings_time: Option<SystemTime>,
    connected: bool,
    server: Option<Server>,
    logs: Logs,
    sessions: Sessions,
    looked_everywhere: Option<Instant>,
}

fn local_day(t: DateTime<Utc>) -> NaiveDate {
    t.with_timezone(&Local).date_naive()
}

impl Worker {
    fn run(mut self, rx: &Receiver<Msg>) {
        self.locate();
        self.update_entries();
        // Reading a week of logs can take a moment; say what is known before that.
        self.publish();
        self.look();
        self.publish();
        loop {
            let msg = if self.enabled {
                rx.recv_timeout(self.look.saturating_duration_since(Instant::now()))
            } else {
                rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match msg {
                Ok(Msg::Enabled(on)) if on == self.enabled => continue,
                Ok(Msg::Enabled(on)) => {
                    self.enabled = on;
                    self.folder = None;
                    self.locate();
                    self.look();
                }
                Ok(Msg::Connect) => self.connect(),
                Ok(Msg::Disconnect) => self.disconnect(),
                Ok(Msg::Report(r)) => {
                    if let Some(f) = self.folder.as_mut().filter(|f| f.connected) {
                        f.sessions.report(r, Utc::now());
                        // The log follows a moment later.
                        self.look = self.look.min(Instant::now() + Duration::from_secs(1));
                    }
                }
                Err(RecvTimeoutError::Timeout) => self.look(),
                Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => return,
            }
            self.publish();
        }
    }

    fn locate(&mut self) {
        let dir = locate::claude_dir(&*self.env).filter(|d| self.enabled && (d.join("projects").is_dir() || locate::installed(&*self.env)));
        self.folder = match (dir, self.folder.take()) {
            (Some(_), Some(f)) => Some(f),
            (Some(dir), None) => Some(Folder {
                settings: Settings::new(&dir, &self.data_dir),
                settings_time: None,
                connected: false,
                server: None,
                logs: Logs::new(&dir, local_day),
                sessions: Sessions::default(),
                looked_everywhere: None,
            }),
            (None, _) => None,
        };
        self.check_settings();
    }

    /// Follows edits to the settings file: the server is open exactly while our hooks are in it.
    fn check_settings(&mut self) {
        let Some(f) = &mut self.folder else { return };
        let time = f.settings.modified();
        if time != f.settings_time || self.missed {
            f.settings_time = time;
            f.connected = time.is_some() && connect::is_connected(&f.settings.load(), self.port);
        }
        if !f.connected {
            f.server = None;
            f.sessions.disconnected();
        } else if f.server.is_none() {
            let tx = self.tx.clone();
            let server = f.settings.token(self.protect.as_deref()).and_then(|t| Server::start(self.port, t, move |r| _ = tx.send(Msg::Report(r))));
            self.missed = server.is_err();
            f.server = server.ok();
        }
    }

    fn entries(&self, f: &Folder) -> std::io::Result<Entries> {
        let exe = std::env::current_exe().ok();
        let status_command = exe.and_then(|e| connect::status_command(&e, locate::git_bash(&*self.env)));
        Ok(Entries { port: self.port, token: f.settings.token(self.protect.as_deref())?, status_command })
    }

    /// Toplark may have moved, or its token may be a new one, since the entries were written. Only
    /// done at the start, so that two copies of Toplark cannot keep correcting each other.
    fn update_entries(&mut self) {
        if let Some(f) = self.folder.as_ref().filter(|f| f.connected) {
            if let Ok(e) = self.entries(f) {
                let _ = f.settings.connect(&e);
            }
        }
    }

    fn connect(&mut self) {
        self.locate();
        let done = match &self.folder {
            None => Err("Claude Code was not found on this PC.".into()),
            Some(f) => self.entries(f).map_err(|e| format!("Toplark could not make its token: {e}")).and_then(|e| f.settings.connect(&e)),
        };
        self.reread_settings();
        match (done, &self.folder) {
            (Err(e), _) => self.toast("Could not connect to Claude Code", &e),
            (Ok(()), Some(f)) => {
                if let Some(o) = connect::obstacle(&f.settings.load(), self.port) {
                    self.toast("Connected, but hooks are blocked", o);
                } else if self.missed {
                    self.toast("Connected, but not listening yet", &format!("Another program uses port {}. Toplark keeps trying.", self.port));
                }
            }
            _ => {}
        }
    }

    fn disconnect(&mut self) {
        let done = self.folder.as_ref().map_or(Ok(()), |f| f.settings.disconnect(self.port));
        self.reread_settings();
        if let Err(e) = done {
            self.toast("Could not disconnect from Claude Code", &e);
        }
    }

    fn reread_settings(&mut self) {
        if let Some(f) = &mut self.folder {
            f.settings_time = None;
        }
        self.check_settings();
    }

    fn toast(&self, title: &str, body: &str) {
        self.out.send(Update::Toast(Some(Toast { kind: ToastKind::Info, title: title.into(), body: body.into(), icon: None, secs: 8. })));
    }

    fn look(&mut self) {
        let all = self.folder.as_ref().is_none_or(|f| f.looked_everywhere.is_none_or(|t| t.elapsed() >= RARELY));
        if all {
            self.locate();
        } else {
            self.check_settings();
        }
        let wait = match &mut self.folder {
            None => RARELY,
            Some(f) => {
                f.logs.scan(Utc::now(), all);
                if all {
                    f.looked_everywhere = Some(Instant::now());
                }
                // Hooks do not tell about interrupted turns, so even connected the logs of a
                // session at work are looked at now and then.
                let active = f.sessions.active(&f.logs, Utc::now());
                Duration::from_secs(match (f.server.is_some(), active) {
                    (false, true) => 5,
                    (false, false) => 30,
                    (true, true) => 10,
                    (true, false) => 60,
                })
            }
        };
        self.look = Instant::now() + wait;
    }

    fn publish(&mut self) {
        let now = Utc::now();
        let c = match &mut self.folder {
            None => Claude::default(),
            Some(f) => {
                let t = f.logs.totals(now);
                Claude { found: true, connected: f.connected, sessions: f.sessions.list(&f.logs, now), week: t.week, today: t.today, limits: f.sessions.limits(now) }
            }
        };
        if self.sent.as_ref() != Some(&c) {
            self.sent = Some(c.clone());
            self.out.send(Update::Claude(Box::new(c)));
        }
    }
}

#[cfg(test)]
mod tests;
