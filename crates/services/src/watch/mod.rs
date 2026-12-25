//! Things that change on disk: coding agents' logs, downloads, rendered files. Everything here
//! polls, and only looks inside a folder when its time stamp says that something happened.
mod agents;
mod codex;
mod downloads;

use crate::shared::Shared;
use toplark_model::*;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

pub enum Msg {
    ClearAgents,
    ConfigChanged,
    /// A script's agent; `None` removes it.
    Reported(String, Option<Agent>),
    /// How much of a limit is used, 0..1; `None` removes it.
    Limit(String, Option<f32>),
}

pub fn run(shared: Arc<Shared>, rx: Receiver<Msg>) {
    let (scripts, reports) = channel();
    shared.agents.set(Some(scripts));
    let mut agents = agents::Agents::new(&shared.folders.home);
    let mut downloads = downloads::Downloads::new(&shared.folders.downloads);
    let mut renders = downloads::Renders::default();
    loop {
        let cfg = shared.config();
        agents.look(&shared);
        let active = downloads.look(&shared, cfg.notifications.download_popup);
        renders.look(&shared, cfg.render_folder.as_deref());
        // Reports from scripts wait for the next look, which is soon enough for a status line.
        let wait = Duration::from_millis(if active { 1000 } else { 2000 });
        let mut m = rx.recv_timeout(wait);
        loop {
            match m {
                Ok(Msg::ClearAgents) => agents.clear(),
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return shared.agents.set(None),
            }
            m = rx.recv_timeout(Duration::ZERO);
        }
        while let Ok(m) = reports.try_recv() {
            match m {
                Msg::Reported(id, a) => agents.report(id, a),
                Msg::Limit(name, used) => agents.limit(name, used),
                Msg::ClearAgents | Msg::ConfigChanged => {}
            }
        }
    }
}
