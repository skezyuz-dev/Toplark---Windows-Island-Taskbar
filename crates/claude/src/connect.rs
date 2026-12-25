//! Adds Toplark's status hooks to Claude Code's `settings.json` and takes them out again.
//!
//! That file belongs to the user. It is only touched when they ask for it, everything else in it
//! stays as it is, and connecting followed by disconnecting gives back the same settings.
use crate::Protect;
use serde_json::{json, Map, Value};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Seconds Claude Code waits for us at most. The answer takes a millisecond; this only matters when
/// Toplark is not running and Windows is slow to say that nobody listens.
const TIMEOUT: u32 = 1;
/// The smallest set that tells working, waiting and finished apart. SessionStart only takes command
/// hooks, and PostToolUse would add a request to every single tool call.
const EVENTS: [(&str, Option<&str>); 6] = [
    ("UserPromptSubmit", None),
    ("PermissionRequest", None),
    ("Notification", Some("permission_prompt|elicitation_dialog|elicitation_url_dialog|agent_needs_input")),
    ("Stop", None),
    ("StopFailure", None),
    ("SessionEnd", None),
];
/// The argument that makes toplark.exe act as the status line; also how we recognise our own.
pub const STATUS_ARG: &str = "--claude-status";

pub fn hook_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/hook")
}

/// What our entries should say.
#[derive(Clone, Debug)]
pub struct Entries {
    pub port: u16,
    pub token: String,
    /// `None` when toplark.exe's path cannot be written safely for the shell.
    pub status_command: Option<String>,
}
impl Entries {
    fn hook(&self) -> Value {
        json!({
            "type": "http",
            "url": hook_url(self.port),
            "headers": { "Authorization": format!("Bearer {}", self.token) },
            "timeout": TIMEOUT,
        })
    }
}

type Object = Map<String, Value>;
const SHAPE: &str = "The hooks in Claude Code's settings.json have a form Toplark does not know. Nothing was changed.";

fn is_ours(handler: &Value, url: &str) -> bool {
    handler["url"].as_str() == Some(url)
}

fn is_our_status(line: &Value) -> bool {
    line["command"].as_str().is_some_and(|c| c.trim_end().ends_with(STATUS_ARG))
}

fn ours_in<'a, 'u>(root: &'a Value, event: &str, url: &'u str) -> impl Iterator<Item = &'a Value> + use<'a, 'u> {
    let groups = root["hooks"][event].as_array().into_iter().flatten();
    groups.flat_map(|g| g["hooks"].as_array().into_iter().flatten()).filter(move |h| is_ours(h, url))
}

/// Whether all our hooks are in these settings.
pub fn is_connected(root: &Value, port: u16) -> bool {
    let url = hook_url(port);
    EVENTS.iter().all(|(event, _)| ours_in(root, event, &url).next().is_some())
}

/// The token our entries carry.
pub fn token_in(root: &Value, port: u16) -> Option<&str> {
    let url = hook_url(port);
    EVENTS.iter().find_map(|(event, _)| ours_in(root, event, &url).find_map(|h| h["headers"]["Authorization"].as_str()?.strip_prefix("Bearer ").filter(|t| !t.is_empty())))
}

/// Something in the settings that keeps our hooks from running.
pub fn obstacle(root: &Value, port: u16) -> Option<&'static str> {
    if root["disableAllHooks"].as_bool() == Some(true) {
        return Some("Hooks are switched off in Claude Code's settings (disableAllHooks), so nothing will be reported until you allow them.");
    }
    let allowed = root["allowedHttpHookUrls"].as_array()?;
    let url = hook_url(port);
    // `*` stands for any text; being wrong here only costs a hint.
    let fits = |p: &str| p == url || p.split_once('*').is_some_and(|(start, _)| url.starts_with(start));
    (!allowed.iter().filter_map(Value::as_str).any(fits)).then_some("Claude Code's settings only allow certain hook addresses (allowedHttpHookUrls). Add http://127.0.0.1:47313/hook there.")
}

/// Puts our entries in, or brings those that are there up to date. `made` collects the containers
/// that did not exist before, for [`remove`].
pub fn add(root: &mut Object, e: &Entries, made: &mut Vec<String>) -> Result<(), &'static str> {
    let url = hook_url(e.port);
    // Look before changing anything, so that an error leaves everything as it was.
    if let Some(hooks) = root.get("hooks") {
        let hooks = hooks.as_object().ok_or(SHAPE)?;
        if EVENTS.iter().any(|(event, _)| hooks.get(*event).is_some_and(|v| !v.is_array())) {
            return Err(SHAPE);
        }
    } else {
        made.push("hooks".into());
        root.insert("hooks".into(), json!({}));
    }
    let hooks = root["hooks"].as_object_mut().ok_or(SHAPE)?;
    for (event, matcher) in EVENTS {
        if !hooks.contains_key(event) {
            made.push(event.into());
            hooks.insert(event.into(), json!([]));
        }
        let groups = hooks[event].as_array_mut().ok_or(SHAPE)?;
        let mut present = false;
        for h in groups.iter_mut().filter_map(|g| g.get_mut("hooks")?.as_array_mut()).flatten().filter(|h| is_ours(h, &url)) {
            present = true;
            *h = e.hook();
        }
        if !present {
            let mut group = Map::new();
            if let Some(m) = matcher {
                group.insert("matcher".into(), m.into());
            }
            group.insert("hooks".into(), json!([e.hook()]));
            groups.push(group.into());
        }
    }
    // A status line of the user's own stays; plan limits are then unknown.
    let free = match root.get("statusLine") {
        None => true,
        Some(line) => is_our_status(line),
    };
    if let (true, Some(command)) = (free, &e.status_command) {
        root.insert("statusLine".into(), json!({ "type": "command", "command": command }));
    }
    Ok(())
}

/// Takes our entries out, and what `made` says we created if nothing else moved in.
pub fn remove(root: &mut Object, port: u16, made: &[String]) {
    let url = hook_url(port);
    let created = |name: &str| made.iter().any(|m| m == name);
    if let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) {
        for groups in hooks.values_mut().filter_map(Value::as_array_mut) {
            groups.retain_mut(|g| {
                let Some(list) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
                let before = list.len();
                list.retain(|h| !is_ours(h, &url));
                // A group that was already empty is not ours.
                list.len() == before || !list.is_empty()
            });
        }
        hooks.retain(|event, v| !(created(event) && v.as_array().is_some_and(Vec::is_empty)));
        if hooks.is_empty() && created("hooks") {
            // `remove` would move the last key into the gap.
            root.shift_remove("hooks");
        }
    }
    if root.get("statusLine").is_some_and(is_our_status) {
        root.shift_remove("statusLine");
    }
}

/// How toplark.exe is called as a status line. Claude Code hands the text to Git Bash or, without it,
/// to PowerShell. Forward slashes work in both; a quoted program needs `&` in one and must not have
/// it in the other.
pub fn status_command(exe: &Path, git_bash: bool) -> Option<String> {
    let path = exe.to_str()?;
    let path = if cfg!(windows) || path.contains(":\\") { path.replace('\\', "/") } else { path.to_owned() };
    if path.chars().all(|c| c.is_alphanumeric() || ":/._-".contains(c)) {
        return Some(format!("{path} {STATUS_ARG}"));
    }
    // Inside double quotes these still mean something, and PowerShell takes curly quotes for real ones.
    if path.chars().any(|c| c.is_control() || "\"$`\\\u{201c}\u{201d}\u{201e}".contains(c)) {
        return None;
    }
    Some(if git_bash { format!("\"{path}\" {STATUS_ARG}") } else { format!("& \"{path}\" {STATUS_ARG}") })
}

// ---- files ----

/// Claude Code's user settings, and our own notes about what we changed there.
pub struct Settings {
    path: PathBuf,
    notes: PathBuf,
    token: PathBuf,
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut n = path.file_name().unwrap_or_default().to_owned();
    n.push(suffix);
    path.with_file_name(n)
}

/// Virus scanners and sync clients hold files open for a moment; a few short retries get past them.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut wait = 10;
    loop {
        match fs::rename(from, to) {
            Err(e) if e.kind() != io::ErrorKind::NotFound && wait <= 80 => {
                std::thread::sleep(Duration::from_millis(wait));
                wait *= 2;
            }
            r => return r,
        }
    }
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = fs::File::create(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(bytes)?;
    f.sync_all()
}

/// `None` = there is no such file.
fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

const BOM: &[u8] = b"\xef\xbb\xbf";

fn parse(bytes: &[u8]) -> Option<Object> {
    match serde_json::from_slice(bytes.strip_prefix(BOM).unwrap_or(bytes)) {
        Ok(Value::Object(o)) => Some(o),
        _ => None,
    }
}

fn failed(what: &str, e: io::Error) -> String {
    format!("{what}: {e}")
}

impl Settings {
    pub fn new(claude_dir: &Path, data_dir: &Path) -> Settings {
        Settings { path: claude_dir.join("settings.json"), notes: data_dir.join("claude-connect.json"), token: data_dir.join("claude-token") }
    }

    pub fn modified(&self) -> Option<std::time::SystemTime> {
        fs::metadata(&self.path).ok()?.modified().ok()
    }

    /// The settings as they are now; null if there are none that make sense.
    pub fn load(&self) -> Value {
        read(&self.path).ok().flatten().and_then(|b| parse(&b)).map_or(Value::Null, Value::Object)
    }

    fn made(&self) -> Vec<String> {
        let notes: Option<Value> = fs::read(&self.notes).ok().and_then(|b| serde_json::from_slice(&b).ok());
        match notes.as_ref().and_then(|n| n["made"].as_array()) {
            Some(a) => a.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
            // Without notes, an empty container with nothing but our entries in it was most likely ours.
            None => EVENTS.iter().map(|e| e.0).chain(["hooks"]).map(String::from).collect(),
        }
    }

    pub fn connect(&self, e: &Entries) -> Result<(), String> {
        self.edit(true, |root, existed| {
            let connected_before = EVENTS.iter().any(|(event, _)| ours_in(&Value::Object(root.clone()), event, &hook_url(e.port)).next().is_some());
            let mut made = if connected_before { self.made() } else { vec![] };
            if !existed {
                made.push("file".into());
            }
            add(root, e, &mut made)?;
            if let Some(dir) = self.notes.parent() {
                let _ = fs::create_dir_all(dir);
            }
            write_new(&self.notes, json!({ "made": made }).to_string().as_bytes()).map_err(|e| failed("Toplark could not write to its own folder", e))
        })
    }

    pub fn disconnect(&self, port: u16) -> Result<(), String> {
        let made = self.made();
        self.edit(false, |root, _| {
            remove(root, port, &made);
            Ok(())
        })?;
        if made.iter().any(|m| m == "file") && self.load().as_object().is_some_and(Map::is_empty) {
            let _ = fs::remove_file(&self.path);
        }
        let _ = fs::remove_file(&self.notes);
        let _ = fs::remove_file(&self.token);
        Ok(())
    }

    fn edit(&self, create: bool, change: impl Fn(&mut Object, bool) -> Result<(), String>) -> Result<(), String> {
        const NO_ACCESS: &str = "Claude Code's settings.json could not be read";
        // Write through a link instead of replacing it: people keep this file with their dotfiles.
        let linked = fs::symlink_metadata(&self.path).is_ok_and(|m| m.file_type().is_symlink());
        let target = if linked { fs::canonicalize(&self.path).map_err(|e| failed(NO_ACCESS, e))? } else { self.path.clone() };
        for _ in 0..5 {
            let before = read(&target).map_err(|e| failed(NO_ACCESS, e))?;
            let mut root = match &before {
                None if !create => return Ok(()),
                None => Map::new(),
                Some(b) => parse(b).ok_or("Claude Code's settings.json is not valid JSON, so Toplark left it alone. Fix or remove the file, then try again.")?,
            };
            let old = root.clone();
            change(&mut root, before.is_some())?;
            // Maps compare equal in any order, which is fine: we never reorder.
            if before.is_some() && root == old {
                return Ok(());
            }
            let mut text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
            let original = before.as_deref().unwrap_or(b"\n");
            if original.ends_with(b"\n") {
                text.push('\n');
            }
            if original.windows(2).any(|w| w == b"\r\n") {
                text = text.replace('\n', "\r\n");
            }
            if original.starts_with(BOM) {
                text.insert(0, '\u{feff}');
            }
            if self.replace(&target, before.as_deref(), text.as_bytes()).map_err(|e| failed("Claude Code's settings.json could not be written", e))? {
                return Ok(());
            }
        }
        Err("Claude Code's settings.json keeps changing. Try again in a moment.".into())
    }

    /// False if the file is no longer what `before` says.
    fn replace(&self, target: &Path, before: Option<&[u8]>, after: &[u8]) -> io::Result<bool> {
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        if let Some(b) = before {
            let backup = sibling(&self.path, ".toplark-backup");
            if !backup.exists() {
                write_new(&backup, b)?;
            }
        }
        let tmp = sibling(target, ".toplark-tmp");
        let done = (|| {
            write_new(&tmp, after)?;
            if let Ok(m) = fs::metadata(target) {
                if m.permissions().readonly() {
                    return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the file is read-only"));
                }
                fs::set_permissions(&tmp, m.permissions())?;
            }
            if read(target)?.as_deref() != before {
                return Ok(false);
            }
            rename(&tmp, target)?;
            Ok(true)
        })();
        if !matches!(done, Ok(true)) {
            let _ = fs::remove_file(&tmp);
        }
        done
    }

    /// The secret Claude Code shows us with every report. Made once and kept sealed for this user.
    pub fn token(&self, protect: Option<&dyn Protect>) -> io::Result<String> {
        let valid = |b: Vec<u8>| String::from_utf8(b).ok().filter(|t| t.len() == 64 && t.bytes().all(|c| c.is_ascii_hexdigit()));
        let stored = fs::read(&self.token).ok().and_then(|b| match protect {
            Some(p) => p.open(&b),
            None => Some(b),
        });
        if let Some(t) = stored.and_then(valid) {
            return Ok(t);
        }
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw).map_err(|e| io::Error::other(e.to_string()))?;
        let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        let bytes = protect.map_or(Some(token.clone().into_bytes()), |p| p.seal(token.as_bytes())).ok_or_else(|| io::Error::other("the token could not be protected"))?;
        if let Some(dir) = self.token.parent() {
            fs::create_dir_all(dir)?;
        }
        write_new(&self.token, &bytes)?;
        Ok(token)
    }
}

#[cfg(test)]
#[path = "connect_tests.rs"]
mod tests;
