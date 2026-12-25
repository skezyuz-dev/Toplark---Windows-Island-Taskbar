//! The few facts Toplark takes from what Claude Code sends.
use crate::locate::{self, Env};
use crate::logs::{clean, model_name};
use chrono::{DateTime, Utc};
use toplark_model::CLAUDE_PORT;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    Hook(Hook),
    Status(Status),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    FiveHours,
    SevenDays,
    Spend,
}

/// One hook event. Deliberately without the prompt, the tool's input and the answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hook {
    pub session: String,
    pub event: String,
    pub folder: Option<PathBuf>,
    pub model: Option<String>,
    pub window: Option<u64>,
    pub tool: String,
    /// Notification type or error type.
    pub kind: String,
    /// Subagents or workflows go on after the turn ended and will wake the session.
    pub background: bool,
    pub pid: Option<u32>,
}

/// What the status line is told: the only source of plan limits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub session: String,
    pub title: Option<String>,
    pub folder: Option<PathBuf>,
    pub model: Option<String>,
    pub used: Option<u64>,
    pub window: Option<u64>,
    /// Which, 0..=1 used, when it starts again.
    pub limits: Vec<(Limit, f32, Option<DateTime<Utc>>)>,
}

fn session(v: &Value) -> Option<String> {
    let id = v["session_id"].as_str()?;
    (!id.is_empty() && id.len() <= 128 && !id.contains(char::is_control)).then(|| id.into())
}
fn folder(v: &Value) -> Option<PathBuf> {
    v.as_str().filter(|s| !s.is_empty()).map(PathBuf::from)
}
fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().into()
}
fn window(v: &Value) -> Option<u64> {
    v["context_window"]["context_window_size"].as_u64().filter(|&n| n > 0)
}

impl Hook {
    pub fn parse(v: &Value, pid: Option<u32>) -> Option<Hook> {
        let tasks = v["background_tasks"].as_array().into_iter().flatten();
        Some(Hook {
            session: session(v)?,
            event: text(&v["hook_event_name"]),
            folder: folder(&v["cwd"]),
            // Inside a subagent this is the subagent's model.
            model: v["model"].as_str().filter(|_| v["agent_id"].is_null()).map(model_name),
            window: window(v).filter(|_| v["agent_id"].is_null()),
            tool: text(&v["tool_name"]),
            kind: text(if v["error"].is_string() { &v["error"] } else { &v["notification_type"] }),
            background: tasks.filter_map(|t| t["type"].as_str()).any(|t| matches!(t, "subagent" | "workflow")),
            pid,
        })
    }
}

const LIMITS: [(&str, Limit, &str); 3] = [("five_hour", Limit::FiveHours, "5h"), ("seven_day", Limit::SevenDays, "7d"), ("spend_limit", Limit::Spend, "spend")];

impl Status {
    pub fn parse(v: &Value) -> Option<Status> {
        let limits = LIMITS.iter().filter_map(|&(key, which, _)| {
            let l = &v["rate_limits"][key];
            let used = (l["used_percentage"].as_f64()? / 100.).clamp(0., 1.) as f32;
            Some((which, used, l["resets_at"].as_f64().and_then(|t| DateTime::from_timestamp(t as i64, 0))))
        });
        Some(Status {
            session: session(v)?,
            title: v["session_name"].as_str().and_then(clean),
            folder: folder(&v["workspace"]["project_dir"]).or_else(|| folder(&v["cwd"])),
            model: v["model"]["id"].as_str().map(model_name),
            used: v["context_window"]["total_input_tokens"].as_u64().filter(|&n| n > 0),
            window: window(v),
            limits: limits.collect(),
        })
    }
}

// ---- the other end: toplark.exe as Claude Code's status line ----

/// For `toplark.exe --claude-status`, which Claude Code runs while [`crate::ClaudeService`] is
/// connected: prints one line for the terminal and passes the plan limits on to the running Toplark.
/// Returns the exit code.
pub fn status_line() -> i32 {
    let mut input = vec![];
    let _ = std::io::stdin().take(4 << 20).read_to_end(&mut input);
    let v: Value = serde_json::from_slice(&input).unwrap_or_default();
    // Claude Code blanks the line when the program fails, so nothing here counts as a failure.
    let _ = writeln!(std::io::stdout(), "{}", line(&v));
    pass_on(&v, &locate::system_env, CLAUDE_PORT);
    0
}

/// Plain ASCII separators: the text passes through shells with all sorts of encodings.
fn line(v: &Value) -> String {
    let model = v["model"]["id"].as_str().map(model_name).or_else(|| v["model"]["display_name"].as_str().and_then(clean));
    let percent = |v: &Value| v["used_percentage"].as_f64().map(|p| p.round() as i64);
    let mut parts = vec![model.filter(|m| !m.is_empty()).unwrap_or_else(|| "Claude Code".into())];
    parts.extend(percent(&v["context_window"]).map(|p| format!("context {p}%")));
    parts.extend(LIMITS.iter().filter_map(|(key, _, name)| Some(format!("{name} {}%", percent(&v["rate_limits"][key])?))));
    parts.join(" | ")
}

/// Best effort within about 200 ms: a slow status line would hold up Claude Code's display.
fn pass_on(v: &Value, env: &Env, port: u16) -> Option<()> {
    // The settings that made Claude Code call us also hold the token. The app keeps its own copy
    // sealed, which this small process has no way to open.
    let settings = std::fs::read(locate::claude_dir(env)?.join("settings.json")).ok()?;
    let settings: Value = serde_json::from_slice(settings.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&settings)).ok()?;
    let token = crate::connect::token_in(&settings, port)?;
    let mut body = json!({});
    for key in ["session_id", "session_name", "cwd", "rate_limits"] {
        body[key] = v[key].clone();
    }
    body["model"] = json!({ "id": v["model"]["id"] });
    body["workspace"] = json!({ "project_dir": v["workspace"]["project_dir"] });
    body["context_window"] = json!({ "total_input_tokens": v["context_window"]["total_input_tokens"], "context_window_size": v["context_window"]["context_window_size"] });
    let body = body.to_string();
    // The one connection this crate opens, apart from the server waking itself up to stop.
    let mut s = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(100)).ok()?;
    s.set_write_timeout(Some(Duration::from_millis(50))).ok()?;
    s.set_read_timeout(Some(Duration::from_millis(50))).ok()?;
    let head = format!("POST /status HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len());
    s.write_all((head + &body).as_bytes()).ok()?;
    // Leaving before the answer could cut the request short.
    let _ = s.read(&mut [0; 256]);
    Some(())
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
