//! Codex writes one log per session, `~/.codex/sessions/2026/12/22/rollout-….jsonl`, a JSON value
//! per line. Only new lines are read. The format is not documented, so anything unexpected is
//! skipped. Of the conversation nothing is kept but the start of the last request, as a title.
use chrono::{DateTime, Local};
use toplark_model::{Agent, AgentStatus};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// A resumed session goes on in its old file, so older days are looked at too.
const DAYS: usize = 7;
const LIST_EVERY: Duration = Duration::from_secs(10);
/// Sessions older than this are over.
const RECENT: Duration = Duration::from_secs(2 * 3600);
/// A session that says it works but has been silent this long was closed or killed.
const SILENT: Duration = Duration::from_secs(15 * 60);
/// The first line holds the project folder and long instructions.
const HEAD: u64 = 512 << 10;
const TAIL: u64 = 512 << 10;

pub struct Codex {
    root: PathBuf,
    listed: Option<Instant>,
    sessions: HashMap<PathBuf, Session>,
    limits: Option<(DateTime<Local>, Vec<(String, f32)>)>,
}
#[derive(Default)]
struct Session {
    read: u64,
    changed: Option<SystemTime>,
    id: String,
    project: String,
    title: String,
    detail: String,
    status: AgentStatus,
    since: Option<DateTime<Local>>,
    /// Calls that asked for more rights and have no result yet.
    asking: Vec<String>,
    side: bool,
    limits: Option<(DateTime<Local>, Vec<(String, f32)>)>,
}

impl Codex {
    pub fn new(home: &Path) -> Codex {
        Codex { root: home.join(".codex").join("sessions"), listed: None, sessions: HashMap::new(), limits: None }
    }
    pub fn look(&mut self) {
        if self.listed.is_none_or(|t| t.elapsed() >= LIST_EVERY) {
            self.listed = Some(Instant::now());
            let recent = |p: &PathBuf| age(p).is_some_and(|a| a < RECENT);
            let found: Vec<PathBuf> = days(&self.root).iter().flat_map(|d| logs(d)).filter(recent).collect();
            self.sessions.retain(|p, _| found.contains(p));
            for p in found {
                self.sessions.entry(p).or_default();
            }
        }
        for (p, s) in &mut self.sessions {
            s.look(p);
            if let Some(l) = s.limits.take() {
                if self.limits.as_ref().is_none_or(|old| old.0 <= l.0) {
                    self.limits = Some(l);
                }
            }
        }
    }
    pub fn forget(&mut self) {
        self.listed = None;
        self.sessions.clear();
        self.limits = None;
    }
    pub fn agents(&self) -> Vec<Agent> {
        self.sessions.values().filter(|s| !s.side).filter_map(Session::agent).collect()
    }
    pub fn limits(&self) -> Vec<(String, f32)> {
        self.limits.as_ref().map(|l| l.1.clone()).unwrap_or_default()
    }
}

fn age(p: &Path) -> Option<Duration> {
    Some(fs::metadata(p).ok()?.modified().ok()?.elapsed().unwrap_or_default())
}
fn children(d: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v.reverse();
    v
}
/// The newest day folders, without listing years of them.
fn days(root: &Path) -> Vec<PathBuf> {
    let months = children(root).into_iter().flat_map(|y| children(&y));
    months.flat_map(|m| children(&m)).take(DAYS).collect()
}
fn logs(day: &Path) -> Vec<PathBuf> {
    children(day).into_iter().filter(|p| p.extension().is_some_and(|e| e == "jsonl")).collect()
}

/// One line without control characters, at most `n` letters.
fn short(s: &str, n: usize) -> String {
    let line = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let mut out: String = line.chars().filter(|c| !c.is_control()).take(n).collect();
    if line.chars().count() > n {
        out.push('…');
    }
    out
}
fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

impl Session {
    fn look(&mut self, p: &Path) {
        let Ok(m) = fs::metadata(p) else { return };
        let (size, changed) = (m.len(), m.modified().ok());
        if size == self.read && changed == self.changed {
            return;
        }
        self.changed = changed;
        if size < self.read {
            *self = Session { changed, ..Default::default() };
        }
        let Ok(mut f) = File::open(p) else { return };
        if self.read == 0 && size > HEAD + TAIL {
            let mut head = Vec::new();
            let _ = Read::by_ref(&mut f).take(HEAD).read_to_end(&mut head);
            if let Some(end) = head.iter().position(|b| *b == b'\n') {
                self.line(&head[..end]);
            }
        }
        // After a long gap only the end matters.
        let skip = size.saturating_sub(self.read) > HEAD + TAIL;
        let from = if skip { size - TAIL } else { self.read };
        let mut b = Vec::new();
        if f.seek(SeekFrom::Start(from)).is_err() || f.take(HEAD + TAIL).read_to_end(&mut b).is_err() {
            return;
        }
        let start = if skip { b.iter().position(|b| *b == b'\n').map_or(b.len(), |i| i + 1) } else { 0 };
        // The last line may be half written; it is read again next time.
        let end = b.iter().rposition(|b| *b == b'\n').map_or(start, |i| i + 1).max(start);
        for l in b[start..end].split(|b| *b == b'\n') {
            self.line(l);
        }
        self.read = if end > start || skip { from + end as u64 } else { from };
    }

    fn line(&mut self, l: &[u8]) {
        let Ok(v) = serde_json::from_slice::<Value>(l) else { return };
        let at = DateTime::parse_from_rfc3339(text(&v, "timestamp")).map(|t| t.with_timezone(&Local)).unwrap_or_else(|_| Local::now());
        let Some(p) = v.get("payload") else { return };
        match text(&v, "type") {
            "session_meta" => {
                // A forked session repeats the parent's header.
                if self.id.is_empty() {
                    self.id = short(text(p, "id"), 64);
                    // Written on Windows or in WSL, so both separators count.
                    let cwd = text(p, "cwd").trim_end_matches(['/', '\\']);
                    self.project = short(cwd.rsplit(['/', '\\']).next().unwrap_or(""), 60);
                    // Helpers that a session starts by itself are not worth a line.
                    self.side = p.get("source").and_then(|s| s.get("subagent")).is_some();
                }
            }
            "event_msg" => self.event(p, at),
            "response_item" => self.item(p, at),
            _ => {}
        }
    }
    fn set(&mut self, s: AgentStatus, detail: &str, at: DateTime<Local>) {
        if self.status != s || self.since.is_none() {
            self.since = Some(at);
        }
        self.status = s;
        self.detail = detail.into();
    }
    fn event(&mut self, p: &Value, at: DateTime<Local>) {
        match text(p, "type") {
            "task_started" | "turn_started" => {
                self.asking.clear();
                self.set(AgentStatus::Working, "Thinking", at);
            }
            "user_message" => {
                let t = short(text(p, "message"), 60);
                if !t.is_empty() && !t.starts_with('<') {
                    self.title = t;
                }
            }
            "task_complete" | "turn_complete" => self.set(AgentStatus::Done, "Finished", at),
            "turn_aborted" => self.set(AgentStatus::Done, "Stopped", at),
            "error" => self.set(AgentStatus::Failed, "Stopped with an error", at),
            "exec_approval_request" | "apply_patch_approval_request" | "request_permissions" => self.set(AgentStatus::NeedsYou, "Asks for approval", at),
            "request_user_input" | "elicitation_request" => self.set(AgentStatus::NeedsYou, "Has a question", at),
            "token_count" => {
                let of = |k: &str| {
                    let l = p.get("rate_limits")?.get(k)?;
                    let used = l.get("used_percent")?.as_f64().filter(|u| u.is_finite())?;
                    let name = match l.get("window_minutes").and_then(Value::as_u64) {
                        Some(m) if m >= 6 * 1440 => "Codex week".to_string(),
                        Some(m) if m >= 60 => format!("Codex {} h", (m + 30) / 60),
                        _ => "Codex".to_string(),
                    };
                    Some((name, (used / 100.).clamp(0., 1.) as f32))
                };
                let l: Vec<_> = ["primary", "secondary"].into_iter().filter_map(of).collect();
                if !l.is_empty() {
                    self.limits = Some((at, l));
                }
            }
            _ => {}
        }
    }
    fn item(&mut self, p: &Value, at: DateTime<Local>) {
        let id = text(p, "call_id").to_string();
        match text(p, "type") {
            "function_call" | "custom_tool_call" | "local_shell_call" => {
                let args = text(p, "arguments");
                let what = match text(p, "name") {
                    "apply_patch" => "Editing files",
                    "update_plan" => "Planning",
                    _ => "Running a command",
                };
                if text(p, "name") == "request_user_input" {
                    self.asking.push(id);
                    self.set(AgentStatus::NeedsYou, "Has a question", at);
                } else if args.contains("require_escalated") || args.contains("\"with_escalated_permissions\":true") {
                    // Requests for approval are not always logged; this call usually leads to one.
                    self.asking.push(id);
                    self.set(AgentStatus::NeedsYou, "May wait for approval", at);
                } else {
                    self.set(AgentStatus::Working, what, at);
                }
            }
            "function_call_output" | "custom_tool_call_output" => {
                self.asking.retain(|x| *x != id);
                if self.asking.is_empty() && self.status == AgentStatus::NeedsYou {
                    self.set(AgentStatus::Working, "Thinking", at);
                }
            }
            _ => {}
        }
    }
    fn agent(&self) -> Option<Agent> {
        let since = self.since?;
        let silent = self.changed.and_then(|c| c.elapsed().ok()).is_some_and(|e| e > SILENT);
        let gone = silent && self.status == AgentStatus::Working;
        Some(Agent {
            id: format!("codex:{}", self.id),
            tool: "Codex".into(),
            title: if self.title.is_empty() { "Session".into() } else { self.title.clone() },
            detail: if gone { "No sign of life".into() } else { self.detail.clone() },
            project: self.project.clone(),
            status: if gone { AgentStatus::Done } else { self.status },
            since,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn add(p: &Path, lines: &[&str]) {
        let mut f = fs::OpenOptions::new().create(true).append(true).open(p).unwrap();
        lines.iter().for_each(|l| writeln!(f, "{l}").unwrap());
    }
    fn ev(kind: &str, rest: &str) -> String {
        format!(r#"{{"timestamp":"2026-12-22T10:00:00.000Z","type":"event_msg","payload":{{"type":"{kind}"{rest}}}}}"#)
    }

    #[test]
    fn follows_a_session() {
        let home = crate::store::temp_dir("codex");
        let day = home.join(".codex/sessions/2026/12/22");
        fs::create_dir_all(&day).unwrap();
        let p = day.join("rollout-1.jsonl");
        let mut c = Codex::new(&home);
        c.look();
        assert!(c.agents().is_empty());

        add(&p, &[
            r#"{"timestamp":"2026-12-22T09:59:00Z","type":"session_meta","payload":{"id":"abc","cwd":"C:\\code\\shop\\"}}"#,
            "not json",
            &ev("task_started", ""),
            &ev("user_message", r#","message":"Fix the login page\nand a secret second line""#),
            &ev("token_count", r#","rate_limits":{"primary":{"used_percent":18.0,"window_minutes":300},"secondary":{"used_percent":250,"window_minutes":10080}}"#),
        ]);
        c.listed = None;
        c.look();
        let a = c.agents().remove(0);
        assert_eq!((a.id.as_str(), a.project.as_str(), a.title.as_str(), a.status), ("codex:abc", "shop", "Fix the login page", AgentStatus::Working));
        assert_eq!(c.limits(), [("Codex 5 h".to_string(), 0.18), ("Codex week".to_string(), 1.)]);

        add(&p, &[r#"{"type":"response_item","payload":{"type":"function_call","name":"shell","call_id":"1","arguments":"{\"sandbox_permissions\":\"require_escalated\"}"}}"#]);
        c.look();
        assert_eq!(c.agents()[0].status, AgentStatus::NeedsYou);
        add(&p, &[r#"{"type":"response_item","payload":{"type":"function_call_output","call_id":"1","output":"ok"}}"#]);
        c.look();
        assert_eq!(c.agents()[0].status, AgentStatus::Working);

        // Half a line waits for its other half.
        let done = ev("task_complete", "");
        let mut f = fs::OpenOptions::new().append(true).open(&p).unwrap();
        f.write_all(&done.as_bytes()[..30]).unwrap();
        c.look();
        assert_eq!(c.agents()[0].status, AgentStatus::Working);
        f.write_all(&done.as_bytes()[30..]).unwrap();
        f.write_all(b"\n").unwrap();
        c.look();
        assert_eq!(c.agents()[0].status, AgentStatus::Done);
    }

    #[test]
    fn reads_only_the_ends_of_a_long_log() {
        let home = crate::store::temp_dir("codex-long");
        let day = home.join(".codex/sessions/2026/01/02");
        fs::create_dir_all(&day).unwrap();
        let p = day.join("rollout-2.jsonl");
        add(&p, &[r#"{"type":"session_meta","payload":{"id":"x","cwd":"/home/a/tool"}}"#]);
        let filler = ev("agent_message", &format!(r#","message":"{}""#, "x".repeat(1000)));
        add(&p, &vec![filler.as_str(); 3000]);
        add(&p, &[&ev("task_complete", "")]);
        let mut c = Codex::new(&home);
        c.look();
        let a = c.agents().remove(0);
        assert_eq!((a.project.as_str(), a.status), ("tool", AgentStatus::Done));
    }
}
