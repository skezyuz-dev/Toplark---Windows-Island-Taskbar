//! Throwaway folders and invented session logs.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("toplark claude test {}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&p).unwrap();
        Temp(p)
    }
    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let p = self.0.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }
    pub fn append(&self, name: &str, text: &str) {
        use std::io::Write;
        std::fs::OpenOptions::new().append(true).open(self.0.join(name)).unwrap().write_all(text.as_bytes()).unwrap();
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Surroundings in which only our folder exists.
pub fn env(claude: &Path) -> impl Fn(&str) -> Option<OsString> + Send + Sync + 'static {
    let dir = claude.to_owned();
    move |n| (n == "CLAUDE_CONFIG_DIR").then(|| dir.clone().into())
}

pub fn prompt(id: &str, at: &str, text: &str) -> String {
    serde_json::json!({ "type": "user", "uuid": id, "timestamp": at, "cwd": "C:\\Code\\harbor", "message": { "role": "user", "content": text } }).to_string() + "\n"
}
pub fn result(at: &str) -> String {
    serde_json::json!({ "type": "user", "uuid": at, "timestamp": at, "message": { "role": "user", "content": [{ "type": "tool_result", "content": "ok" }] } }).to_string() + "\n"
}
/// `usage`: fresh, written to the cache, read from it, output.
pub fn answer(id: &str, at: &str, block: serde_json::Value, stop: &str, usage: [u64; 4]) -> String {
    let [i, w, r, o] = usage;
    let usage = serde_json::json!({ "input_tokens": i, "cache_creation_input_tokens": w, "cache_read_input_tokens": r, "output_tokens": o });
    serde_json::json!({ "type": "assistant", "timestamp": at, "message": { "id": id, "model": "claude-opus-4-6", "content": [block], "stop_reason": stop, "usage": usage } }).to_string() + "\n"
}
pub fn text() -> serde_json::Value {
    serde_json::json!({ "type": "text", "text": "Done." })
}
pub fn tool(name: &str) -> serde_json::Value {
    serde_json::json!({ "type": "tool_use", "name": name, "input": { "command": "secret-command" } })
}
