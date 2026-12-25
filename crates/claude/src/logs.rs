//! Reads Claude Code's session logs, `projects/<project>/<session>.jsonl`, without ever writing.
//!
//! The format is internal to Claude Code and changes between versions, so every field is optional
//! here and a line that makes no sense is skipped.
use chrono::{DateTime, Days, NaiveDate, Utc};
use memchr::memmem;
use toplark_model::{AgentStatus, ClaudeUsage};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Longer lines are tool results with whole files or pictures in them; nothing we need.
const LONGEST_LINE: usize = 4 << 20;
/// A first look at a busy week can mean gigabytes: read them in portions with a pause in between.
const PORTION: u64 = 8 << 20;
const PAUSE: Duration = Duration::from_millis(8);
/// The start of a file, to notice that another one took its place.
const HEAD: usize = 128;

/// What a session was doing at a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub at: DateTime<Utc>,
    pub status: AgentStatus,
    pub detail: String,
}
impl Mark {
    pub fn new(at: DateTime<Utc>, status: AgentStatus, detail: impl Into<String>) -> Mark {
        Mark { at, status, detail: detail.into() }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Session {
    /// Best first: the user's own title, a generated one, a summary, the first prompt.
    titles: [Option<String>; 4],
    pub folder: Option<PathBuf>,
    pub model: String,
    /// Tokens in the context window after the last answer.
    pub used: u64,
    pub mark: Option<Mark>,
    /// The last time a tool finished or the user did something: whatever was asked is answered.
    pub moved_at: Option<DateTime<Utc>>,
    /// Start of the current turn.
    pub prompt_at: Option<DateTime<Utc>>,
    pub modified: DateTime<Utc>,
}
impl Session {
    pub fn title(&self) -> Option<&str> {
        self.titles.iter().flatten().map(|s| s.as_str()).next()
    }
}

struct Source {
    head: Vec<u8>,
    /// Everything before this was read; always the start of a line.
    offset: u64,
    len: u64,
    modified: DateTime<Utc>,
}

#[derive(Clone, Copy)]
struct Spent {
    day: NaiveDate,
    session: u64,
    fresh: u64,
    cached: u64,
    out: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    /// Tokens written per day, today last.
    pub week: [u64; 7],
    pub today: ClaudeUsage,
}

pub struct Logs {
    root: PathBuf,
    /// The local day of a moment.
    day: fn(DateTime<Utc>) -> NaiveDate,
    files: HashMap<PathBuf, Source>,
    pub sessions: HashMap<String, Session>,
    // One answer is written over several lines, and a branched session repeats its past in a second
    // file. Keyed by message, each counts once whatever file or line it is met in.
    answers: HashMap<u64, Spent>,
    prompts: HashMap<u64, (NaiveDate, u64)>,
}

struct Found {
    path: PathBuf,
    /// The session's id, and whether this is its own log rather than a subagent's.
    session: String,
    main: bool,
    len: u64,
    modified: DateTime<Utc>,
}

impl Logs {
    pub fn new(claude_dir: &Path, day: fn(DateTime<Utc>) -> NaiveDate) -> Logs {
        Logs { root: claude_dir.join("projects"), day, files: HashMap::new(), sessions: HashMap::new(), answers: HashMap::new(), prompts: HashMap::new() }
    }

    /// Reads what was added since the last call. Subagents' logs are looked for in sessions that
    /// moved lately, or in all of them with `all`.
    pub fn scan(&mut self, now: DateTime<Utc>, all: bool) {
        let first_day = (self.day)(now) - Days::new(6);
        // One day more than needed: a file is only opened when it can hold something recent.
        let oldest = now - chrono::Duration::days(8);
        let mut found = self.list(now, oldest, all);
        found.retain(|f| f.modified >= oldest);
        if all {
            let here: HashSet<&Path> = found.iter().map(|f| f.path.as_path()).collect();
            self.files.retain(|p, _| here.contains(p.as_path()));
            let ids: HashSet<&str> = found.iter().map(|f| f.session.as_str()).collect();
            self.sessions.retain(|id, _| ids.contains(id.as_str()));
            self.answers.retain(|_, a| a.day >= first_day);
            self.prompts.retain(|_, p| p.0 >= first_day);
        }
        found.sort_by_key(|f| std::cmp::Reverse(f.modified));
        let mut budget = PORTION;
        for f in found {
            let same = self.files.get(&f.path).is_some_and(|s| s.len == f.len && s.modified == f.modified);
            if !same {
                // A file that is locked or just vanished gets its turn next time.
                let _ = self.read(&f, first_day, &mut budget);
            }
        }
    }

    pub fn totals(&self, now: DateTime<Utc>) -> Totals {
        let today = (self.day)(now);
        let mut t = Totals::default();
        let mut active = HashSet::new();
        for a in self.answers.values() {
            let age = (today - a.day).num_days();
            if let Some(d) = usize::try_from(age).ok().and_then(|age| t.week.iter_mut().rev().nth(age)) {
                *d += a.out;
            }
            if age == 0 {
                active.insert(a.session);
                t.today.tokens_in += a.fresh;
                t.today.tokens_cached += a.cached;
                t.today.tokens_out += a.out;
            }
        }
        for (day, session) in self.prompts.values() {
            if *day == today {
                active.insert(*session);
                t.today.prompts += 1;
            }
        }
        t.today.sessions = active.len() as u32;
        t
    }

    fn list(&self, now: DateTime<Utc>, oldest: DateTime<Utc>, all: bool) -> Vec<Found> {
        let lately = now - chrono::Duration::minutes(10);
        let mut v = vec![];
        for project in dir(&self.root).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
            let mut busy = vec![];
            for e in dir(&project.path()) {
                let path = e.path();
                // Logs that were set aside have a second extension: `<session>.orphaned-….jsonl`.
                let Some(id) = path.file_name().and_then(|n| n.to_str()?.strip_suffix(".jsonl")).filter(|id| !id.contains('.')).map(String::from) else { continue };
                // A folder's listing can lag behind while the file is being written.
                let live = self.files.get(&path).is_some_and(|s| s.modified >= lately);
                let Some((len, modified)) = (if live { fs::metadata(&path) } else { e.metadata() }).ok().and_then(stat) else { continue };
                if modified >= if all { oldest } else { lately } {
                    busy.push(id.clone());
                }
                v.push(Found { path, session: id, main: true, len, modified });
            }
            for id in busy {
                nested(&project.path().join(&id).join("subagents"), 3, &mut |path, len, modified| {
                    v.push(Found { path, session: id.clone(), main: false, len, modified });
                });
            }
        }
        v
    }

    fn read(&mut self, f: &Found, first_day: NaiveDate, budget: &mut u64) -> io::Result<()> {
        let mut file = File::open(&f.path)?;
        let mut head = Vec::with_capacity(HEAD);
        file.by_ref().take(HEAD as u64).read_to_end(&mut head)?;
        let mut offset = match self.files.get(&f.path) {
            Some(s) if s.offset <= f.len && head.starts_with(&s.head) => s.offset,
            _ => {
                if f.main {
                    self.sessions.remove(&f.session);
                }
                0
            }
        };
        file.seek(SeekFrom::Start(offset))?;
        let source = hash(&f.session);
        let mut r = BufReader::with_capacity(256 << 10, file);
        let mut line = vec![];
        while let Some((read, whole)) = next_line(&mut r, &mut line)? {
            offset += read;
            if whole && worth_parsing(&line) {
                if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                    self.record(&v, f, source, first_day);
                }
            }
            *budget = budget.saturating_sub(read);
            if *budget == 0 {
                *budget = PORTION;
                std::thread::sleep(PAUSE);
            }
        }
        if f.main {
            self.sessions.entry(f.session.clone()).or_default().modified = f.modified;
        }
        self.files.insert(f.path.clone(), Source { head, offset, len: f.len, modified: f.modified });
        Ok(())
    }

    fn record(&mut self, v: &Value, f: &Found, source: u64, first_day: NaiveDate) {
        // Subagents write to files of their own; older versions marked their lines instead.
        let main = f.main && !flag(v, "isSidechain");
        let at = v["timestamp"].as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&Utc));
        let day = (self.day)(at.unwrap_or(f.modified));
        let kind = v["type"].as_str().unwrap_or_default();
        let message = &v["message"];
        if kind == "assistant" {
            if let (Some(usage), true) = (message["usage"].as_object(), day >= first_day) {
                let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
                let id = [&message["id"], &v["requestId"], &v["uuid"]].into_iter().find_map(|x| x.as_str());
                let s = Spent { day, session: source, fresh: n("input_tokens").saturating_add(n("cache_creation_input_tokens")), cached: n("cache_read_input_tokens"), out: n("output_tokens") };
                if let Some(id) = id {
                    let a = self.answers.entry(hash(id)).or_insert(s);
                    // Should a later line of the same answer know better, the larger number is it.
                    (a.fresh, a.cached, a.out) = (a.fresh.max(s.fresh), a.cached.max(s.cached), a.out.max(s.out));
                }
            }
        }
        if !main {
            return;
        }
        let s = self.sessions.entry(f.session.clone()).or_default();
        if s.folder.is_none() {
            s.folder = v["cwd"].as_str().filter(|c| !c.is_empty()).map(PathBuf::from);
        }
        match kind {
            "custom-title" => s.titles[0] = short(&v["customTitle"]).or(s.titles[0].take()),
            "ai-title" => s.titles[1] = short(&v["aiTitle"]).or(s.titles[1].take()),
            "summary" => s.titles[2] = short(&v["summary"]).or(s.titles[2].take()),
            "assistant" => {
                let u = &message["usage"];
                let used = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().filter_map(|k| u[*k].as_u64()).fold(0u64, u64::saturating_add);
                if used > 0 {
                    s.used = used;
                }
                if let Some(m) = message["model"].as_str().filter(|m| !m.starts_with('<')) {
                    s.model = model_name(m);
                }
                if let Some(at) = at {
                    s.mark = Some(answer_mark(at, v));
                }
            }
            "user" if flag(v, "isMeta") || flag(v, "isCompactSummary") => {}
            "user" => {
                let Some(at) = at else { return };
                let (text, result) = user_text(&message["content"]);
                s.moved_at = Some(at);
                if text.starts_with("[Request interrupted") {
                    s.mark = Some(Mark::new(at, AgentStatus::Done, "Stopped by you"));
                } else if result {
                    s.mark = Some(Mark::new(at, AgentStatus::Working, "Working"));
                } else if !text.starts_with('<') {
                    s.mark = Some(Mark::new(at, AgentStatus::Working, "Working"));
                    s.prompt_at = Some(at);
                    // Reports from background work arrive as messages too, but nobody typed them.
                    if v["origin"]["kind"].as_str().is_some_and(|k| k != "human") {
                        return;
                    }
                    s.titles[3] = s.titles[3].take().or_else(|| clean(text));
                    if let (Some(id), true) = (v["uuid"].as_str(), day >= first_day) {
                        self.prompts.entry(hash(id)).or_insert((day, source));
                    }
                }
            }
            _ => {}
        }
    }
}

fn dir(p: &Path) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(p).into_iter().flatten().flatten()
}

fn stat(m: fs::Metadata) -> Option<(u64, DateTime<Utc>)> {
    m.is_file().then_some((m.len(), m.modified().ok()?.into()))
}

fn nested(at: &Path, depth: u8, found: &mut dyn FnMut(PathBuf, u64, DateTime<Utc>)) {
    for e in dir(at) {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if depth > 1 {
                nested(&path, depth - 1, found);
            }
        } else if path.extension().is_some_and(|x| x == "jsonl") {
            if let Some((len, modified)) = e.metadata().ok().and_then(stat) {
                found(path, len, modified);
            }
        }
    }
}

fn hash(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// The next complete line without its end: bytes consumed, and whether `line` holds all of it.
/// `None` at the end of the file or in the middle of a line that is still being written.
fn next_line(r: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<Option<(u64, bool)>> {
    line.clear();
    let mut read = 0;
    let mut whole = true;
    loop {
        let buf = r.fill_buf()?;
        if buf.is_empty() {
            return Ok(None);
        }
        let end = memchr::memchr(b'\n', buf);
        let part = &buf[..end.unwrap_or(buf.len())];
        whole &= line.len() + part.len() <= LONGEST_LINE;
        if whole {
            line.extend_from_slice(part);
        }
        let n = part.len() + usize::from(end.is_some());
        r.consume(n);
        read += n as u64;
        if end.is_some() {
            return Ok(Some((read, whole)));
        }
    }
}

/// Most of a log is attachments and bookkeeping. Quotes inside JSON strings are escaped, so these
/// only match real fields (a nested one costs a needless parse, nothing more).
fn worth_parsing(line: &[u8]) -> bool {
    ["\"assistant\"", "\"user\"", "-title\"", "\"summary\""].iter().any(|k| memmem::find(line, k.as_bytes()).is_some())
}

fn flag(v: &Value, key: &str) -> bool {
    v[key].as_bool() == Some(true)
}

/// The first text of a message, and whether it carries a tool's result.
fn user_text(content: &Value) -> (&str, bool) {
    match content {
        Value::String(s) => (s, false),
        Value::Array(a) => {
            let text = a.iter().find_map(|b| b["text"].as_str()).unwrap_or_default();
            (text.trim_start(), a.iter().any(|b| b["type"] == "tool_result"))
        }
        _ => ("", false),
    }
}

fn answer_mark(at: DateTime<Utc>, v: &Value) -> Mark {
    if flag(v, "isApiErrorMessage") {
        return Mark::new(at, AgentStatus::Failed, "Stopped by an error");
    }
    let message = &v["message"];
    let blocks = message["content"].as_array().map_or(&[][..], |a| a);
    if let Some(tool) = blocks.iter().rev().find(|b| b["type"] == "tool_use") {
        let name = tool["name"].as_str().unwrap_or_default();
        return match question(name) {
            Some(q) => Mark::new(at, AgentStatus::NeedsYou, q),
            None => Mark::new(at, AgentStatus::Working, doing(name)),
        };
    }
    let over = match message["stop_reason"].as_str() {
        Some(reason) => !matches!(reason, "tool_use" | "pause_turn"),
        // Older versions leave it out.
        None => blocks.iter().any(|b| b["type"] == "text"),
    };
    if over { Mark::new(at, AgentStatus::Done, "Finished") } else { Mark::new(at, AgentStatus::Working, "Working") }
}

/// Tools that always wait for the person at the keyboard.
pub fn question(tool: &str) -> Option<&'static str> {
    match tool {
        "AskUserQuestion" => Some("Has a question for you"),
        "ExitPlanMode" => Some("Has a plan for you to review"),
        _ => None,
    }
}

fn doing(tool: &str) -> String {
    match tool {
        "Bash" | "PowerShell" => "Running a command".into(),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => "Editing files".into(),
        "Read" => "Reading files".into(),
        "Grep" | "Glob" => "Searching files".into(),
        "WebSearch" | "WebFetch" => "Looking on the web".into(),
        "Agent" | "Task" => "Running a subagent".into(),
        "" => "Working".into(),
        t => format!("Using {}", tool_name(t)),
    }
}

/// `mcp__github__create_issue` is GitHub's `create_issue`; other names are shown as they are.
pub fn tool_name(tool: &str) -> String {
    let t = tool.strip_prefix("mcp__").map_or(tool.into(), |t| t.replace("__", ": "));
    clean(&t).unwrap_or_else(|| "a tool".into())
}

fn short(v: &Value) -> Option<String> {
    clean(v.as_str()?)
}

/// One line of at most 80 characters with nothing invisible in it. `None` if nothing is left.
pub fn clean(s: &str) -> Option<String> {
    let hidden = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    // Enough for 80 characters after long runs of space, without walking through a pasted book.
    let mut out = String::new();
    for word in s.split(|c: char| c.is_whitespace() || c.is_control()).take(2000).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().take(81).filter(|&c| !hidden(c)));
        if out.chars().count() > 80 {
            let cut: String = out.chars().take(79).collect();
            return Some(cut.trim_end().to_owned() + "…");
        }
    }
    let out = out.trim();
    (!out.is_empty()).then(|| out.into())
}

/// "claude-opus-4-6" -> "Opus 4.6". Names that follow no known pattern stay as they are.
pub fn model_name(id: &str) -> String {
    let base = id.split('[').next().unwrap_or_default();
    let base = base.rfind("claude-").map_or(base, |i| &base[i + 7..]);
    let digits = |p: &str| p.chars().all(|c| c.is_ascii_digit());
    // A date or a revision ("20251001", "v1") ends the part people know.
    let parts: Vec<&str> = base.split(['-', '@', ':']).take_while(|p| !(p.len() > 2 && digits(p)) && !p.strip_prefix('v').is_some_and(digits)).collect();
    let family = parts.iter().find(|p| p.len() > 2 && p.chars().all(|c| c.is_ascii_alphabetic()));
    let version: Vec<&str> = parts.iter().copied().filter(|p| !p.is_empty() && digits(p)).take(2).collect();
    match family {
        Some(f) if id.contains("claude-") => {
            let name = f[..1].to_ascii_uppercase() + &f[1..];
            if version.is_empty() { name } else { format!("{name} {}", version.join(".")) }
        }
        _ => clean(id).unwrap_or_default(),
    }
}

#[cfg(test)]
#[path = "logs_tests.rs"]
mod tests;
