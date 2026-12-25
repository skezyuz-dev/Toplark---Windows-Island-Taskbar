//! One list from the logs of coding agents and from what scripts report. Claude Code has a crate
//! of its own.
use super::codex::Codex;
use crate::shared::Shared;
use chrono::Local;
use toplark_model::*;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// How long an agent that has finished stays in the list.
const KEEP_DONE_MIN: i64 = 45;
const MAX_REPORTED: usize = 32;

pub struct Agents {
    codex: Codex,
    reported: BTreeMap<String, Agent>,
    limits: BTreeMap<String, f32>,
    /// Hidden by the user until their status changes.
    hidden: HashMap<String, AgentStatus>,
    sent: (Vec<Agent>, Vec<(String, f32)>),
}
impl Agents {
    pub fn new(home: &Path) -> Agents {
        Agents { codex: Codex::new(home), reported: Default::default(), limits: Default::default(), hidden: Default::default(), sent: Default::default() }
    }
    pub fn report(&mut self, id: String, a: Option<Agent>) {
        match a {
            None => drop(self.reported.remove(&id)),
            Some(mut a) => {
                if let Some(old) = self.reported.get(&id).filter(|o| o.status == a.status) {
                    a.since = old.since;
                } else if self.reported.len() >= MAX_REPORTED && !self.reported.contains_key(&id) {
                    let oldest = self.reported.values().min_by_key(|a| a.since).map(|a| a.id.clone());
                    oldest.map(|o| self.reported.remove(&o));
                }
                self.reported.insert(id, a);
            }
        }
    }
    pub fn limit(&mut self, name: String, used: Option<f32>) {
        match used {
            Some(u) if self.limits.len() < 12 || self.limits.contains_key(&name) => drop(self.limits.insert(name, u)),
            Some(_) => {}
            None => drop(self.limits.remove(&name)),
        }
    }
    pub fn clear(&mut self) {
        self.hidden = self.sent.0.iter().map(|a| (a.id.clone(), a.status)).collect();
    }
    pub fn look(&mut self, shared: &Shared) {
        if shared.config().watch_codex {
            self.codex.look();
        } else {
            self.codex.forget();
        }
        let now = Local::now();
        let fresh = |a: &Agent| matches!(a.status, AgentStatus::Working | AgentStatus::NeedsYou) || (now - a.since).num_minutes() < KEEP_DONE_MIN;
        self.reported.retain(|_, a| fresh(a));
        let mut list = self.codex.agents();
        list.extend(self.reported.values().cloned());
        list.retain(fresh);
        self.hidden.retain(|id, status| list.iter().any(|a| a.id == *id && a.status == *status));
        list.retain(|a| !self.hidden.contains_key(&a.id));
        list.sort_by(|a, b| (b.status == AgentStatus::NeedsYou).cmp(&(a.status == AgentStatus::NeedsYou)).then(b.since.cmp(&a.since)));
        let mut limits = self.codex.limits();
        limits.extend(self.limits.iter().map(|(n, u)| (n.clone(), *u)));
        if self.sent.0 != list {
            shared.tx.send(Update::Agents(list.clone()));
            self.sent.0 = list;
        }
        if self.sent.1 != limits {
            shared.tx.send(Update::AgentLimits(limits.clone()));
            self.sent.1 = limits;
        }
    }
}
