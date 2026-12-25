//! Puts together what the logs and the hooks say about each session. Both carry the time they speak
//! of, and the later one is right.
use crate::logs::{question, tool_name, Logs, Mark, Session};
use crate::report::{Hook, Limit, Report, Status};
use chrono::{DateTime, Duration, Local, Utc};
use toplark_model::{Agent, AgentStatus, ClaudeLimit, ClaudeSession, CLAUDE_ID};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

const MOST: usize = 20;

/// What hooks and the status line said about a session.
#[derive(Default)]
struct Live {
    mark: Option<Mark>,
    prompt_at: Option<DateTime<Utc>>,
    title: Option<String>,
    folder: Option<PathBuf>,
    model: Option<String>,
    used: Option<u64>,
    window: Option<u64>,
    pid: Option<u32>,
    seen: DateTime<Utc>,
}

#[derive(Default)]
pub struct Sessions {
    live: HashMap<String, Live>,
    limits: Vec<(Limit, f32, Option<DateTime<Utc>>)>,
}

impl Sessions {
    /// Without hooks nothing would ever correct these.
    pub fn disconnected(&mut self) {
        self.live.clear();
        self.limits.clear();
    }

    pub fn report(&mut self, r: Report, now: DateTime<Utc>) {
        self.live.retain(|_, l| now - l.seen < Duration::hours(24));
        match r {
            Report::Hook(h) => self.hook(h, now),
            Report::Status(s) => self.status(s, now),
        }
    }

    fn hook(&mut self, h: Hook, now: DateTime<Utc>) {
        let l = self.live.entry(h.session).or_default();
        l.seen = now;
        l.pid = h.pid.or(l.pid);
        l.folder = l.folder.take().or(h.folder);
        l.model = h.model.or(l.model.take());
        l.window = h.window.or(l.window);
        let (status, detail) = match h.event.as_str() {
            "UserPromptSubmit" => {
                l.prompt_at = Some(now);
                (AgentStatus::Working, "Working".into())
            }
            "PermissionRequest" => (AgentStatus::NeedsYou, question(&h.tool).map_or_else(|| format!("Wants to use {}", tool_name(&h.tool)), String::from)),
            "Notification" => match h.kind.as_str() {
                // Comes some seconds after the request itself, which names the tool.
                "permission_prompt" if l.mark.as_ref().is_some_and(|m| m.status == AgentStatus::NeedsYou) => return,
                "permission_prompt" => (AgentStatus::NeedsYou, "Needs your permission".into()),
                "elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input" => (AgentStatus::NeedsYou, "Needs your input".into()),
                _ => return,
            },
            "Stop" if h.background => (AgentStatus::Working, "Waiting for background work".into()),
            "Stop" => (AgentStatus::Done, "Finished".into()),
            "StopFailure" => (AgentStatus::Failed, failure(&h.kind).into()),
            "SessionEnd" => {
                l.pid = None;
                (AgentStatus::Done, "Closed".into())
            }
            _ => return,
        };
        l.mark = Some(Mark::new(now, status, detail));
    }

    fn status(&mut self, s: Status, now: DateTime<Utc>) {
        let l = self.live.entry(s.session).or_default();
        l.seen = now;
        l.title = s.title.or(l.title.take());
        l.folder = s.folder.or(l.folder.take());
        l.model = s.model.or(l.model.take());
        l.used = s.used.or(l.used);
        l.window = s.window.or(l.window);
        for new in s.limits {
            match self.limits.iter_mut().find(|o| o.0 == new.0) {
                // An idle session can still be showing the window before this one.
                Some(old) if new.2 < old.2 => {}
                Some(old) => *old = new,
                None => self.limits.push(new),
            }
        }
    }

    pub fn limits(&self, now: DateTime<Utc>) -> Vec<ClaudeLimit> {
        let mut v: Vec<_> = self.limits.iter().filter(|l| l.2.is_none_or(|t| t > now)).collect();
        v.sort_by_key(|l| l.0 as u8);
        let label = |l| match l {
            Limit::FiveHours => "5 hours",
            Limit::SevenDays => "7 days",
            Limit::Spend => "Spending",
        };
        v.into_iter().map(|&(which, used, resets)| ClaudeLimit { label: label(which).into(), used, resets: resets.map(|t| t.with_timezone(&Local)) }).collect()
    }

    /// Whether something is going on that is worth looking at often.
    pub fn active(&self, logs: &Logs, now: DateTime<Utc>) -> bool {
        let lately = now - Duration::minutes(5);
        logs.sessions.values().any(|s| s.modified > lately) || self.live.values().any(|l| l.seen > lately)
    }

    /// Sessions of the last 24 hours, the latest first.
    pub fn list(&self, logs: &Logs, now: DateTime<Utc>) -> Vec<ClaudeSession> {
        let ids: HashSet<&String> = logs.sessions.keys().chain(self.live.keys()).collect();
        let mut v: Vec<_> = ids.into_iter().filter_map(|id| self.one(id, logs.sessions.get(id), self.live.get(id), now)).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.agent.id.cmp(&b.1.agent.id)));
        v.into_iter().take(MOST).map(|s| s.1).collect()
    }

    fn one(&self, id: &str, log: Option<&Session>, live: Option<&Live>, now: DateTime<Utc>) -> Option<(DateTime<Utc>, ClaudeSession)> {
        // A session is on the list once something happened in it.
        let told = live.and_then(|l| l.mark.as_ref());
        // While a request waits, the answer it belongs to can still be written on.
        let waiting = told.filter(|m| m.status == AgentStatus::NeedsYou).map(|m| m.at);
        let logged = log.filter(|l| waiting.is_none_or(|w| l.moved_at.is_some_and(|m| m > w))).and_then(|l| l.mark.as_ref());
        let marks = [logged, told];
        let mark = marks.into_iter().flatten().max_by_key(|m| m.at)?;
        let seen = [Some(mark.at), log.map(|l| l.modified), live.map(|l| l.seen)].into_iter().flatten().max()?;
        if now - seen > Duration::hours(24) {
            return None;
        }
        let mut status = mark.status;
        let mut detail = mark.detail.as_str();
        // A window that was closed or a PC that slept leaves a turn open for ever.
        let patience = Duration::minutes(if live.is_some() { 30 } else { 10 });
        let quiet = now - seen > patience && (status == AgentStatus::Working || (live.is_none() && status == AgentStatus::NeedsYou));
        if quiet {
            (status, detail) = (AgentStatus::Done, "Quiet for a while");
        }
        // A running turn is timed from its prompt, everything else from the moment it happened.
        let prompt = [log.and_then(|l| l.prompt_at), live.and_then(|l| l.prompt_at)].into_iter().flatten().max();
        let since = if status == AgentStatus::Working { prompt.unwrap_or(mark.at) } else { mark.at };
        let folder = log.and_then(|l| l.folder.clone()).or_else(|| live.and_then(|l| l.folder.clone())).unwrap_or_default();
        let project = folder.to_string_lossy().trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        let title = live.and_then(|l| l.title.as_deref()).or_else(|| log.and_then(|l| l.title())).unwrap_or("New session");
        let model = log.map(|l| l.model.clone()).filter(|m| !m.is_empty()).or_else(|| live.and_then(|l| l.model.clone())).unwrap_or_default();
        // The size of the window is only known from Claude Code itself; the logs do not name it.
        let used = log.map(|l| l.used).filter(|&u| u > 0).or(live.and_then(|l| l.used));
        let context = used.zip(live.and_then(|l| l.window)).map(|(u, w)| (u as f64 / w as f64).min(1.) as f32);
        let agent = Agent { id: format!("{CLAUDE_ID}{id}"), tool: "Claude Code".into(), title: title.into(), detail: detail.into(), project, status, since: since.with_timezone(&Local) };
        Some((seen, ClaudeSession { agent, folder, model, context, pid: live.and_then(|l| l.pid) }))
    }
}

fn failure(kind: &str) -> &'static str {
    match kind {
        "rate_limit" => "Usage limit reached",
        "authentication_failed" | "oauth_org_not_allowed" => "Needs you to sign in again",
        "account_on_hold" | "billing_error" => "Stopped by a billing problem",
        "server_error" => "Claude's servers had a problem",
        "model_not_found" => "The model is not available",
        "max_output_tokens" => "The answer was too long",
        _ => "Stopped by an error",
    }
}

#[cfg(test)]
#[path = "sessions_tests.rs"]
mod tests;
