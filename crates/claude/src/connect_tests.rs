use super::*;
use crate::testing::Temp;

const PORT: u16 = 47313;

fn entries(token: &str) -> Entries {
    Entries { port: PORT, token: token.into(), status_command: Some("C:/Toplark/toplark.exe --claude-status".into()) }
}
fn settings(t: &Temp) -> Settings {
    Settings::new(&t.0.join("claude"), &t.0.join("data"))
}
fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap() + "\n"
}

/// All sorts of settings a user might have, combined with each other.
fn samples() -> Vec<Value> {
    let other = json!({ "type": "command", "command": "echo hi" });
    let hooks = [
        None,
        Some(json!({})),
        Some(json!({ "Stop": [] })),
        Some(json!({ "Stop": [{ "hooks": [] }], "Zebra": [], "PreToolUse": [{ "matcher": "Bash", "hooks": [other] }] })),
        Some(json!({ "PermissionRequest": [{ "matcher": "Bash", "hooks": [other, { "type": "http", "url": "http://127.0.0.1:9/hook" }] }, "odd", 7, { "x": 1 }], "Stop": [{ "hooks": "odd" }] })),
    ];
    let status = [None, Some(json!({ "type": "command", "command": "~/mine.sh" })), Some(Value::Null)];
    let mut v = vec![];
    for h in &hooks {
        for s in &status {
            for last in [false, true] {
                let mut o = Map::new();
                o.insert("zeta".into(), json!({ "b": 1, "a": [1.10, 1e3, -5, 18446744073709551615u64, "é \u{1f600} \\ \""] }));
                if !last {
                    o.extend(h.clone().map(|h| ("hooks".to_string(), h)));
                    o.extend(s.clone().map(|s| ("statusLine".to_string(), s)));
                }
                o.insert("alpha".into(), json!(null));
                if last {
                    o.extend(s.clone().map(|s| ("statusLine".to_string(), s)));
                    o.extend(h.clone().map(|h| ("hooks".to_string(), h)));
                }
                v.push(Value::Object(o));
            }
        }
    }
    v.push(json!({}));
    v
}

#[test]
fn connect_then_disconnect_gives_the_file_back() {
    for original in samples() {
        let t = Temp::new();
        let text = pretty(&original);
        let path = t.write("claude/settings.json", &text);
        let s = settings(&t);
        assert!(!is_connected(&s.load(), PORT));
        s.connect(&entries("aa")).unwrap();
        let connected = std::fs::read_to_string(&path).unwrap();
        let now = s.load();
        assert!(is_connected(&now, PORT));
        assert_eq!(token_in(&now, PORT), Some("aa"));
        assert_eq!(now["zeta"], original["zeta"]);
        let mine = original.get("statusLine");
        assert_eq!(now["statusLine"]["command"].as_str().is_some_and(|c| c.contains(STATUS_ARG)), mine.is_none());
        s.connect(&entries("aa")).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), connected, "twice changes nothing");
        s.connect(&entries("bb")).unwrap();
        assert_eq!(token_in(&s.load(), PORT), Some("bb"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), connected.replace("Bearer aa", "Bearer bb"), "updated in place");
        s.disconnect(PORT).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        assert_eq!(std::fs::read_to_string(t.0.join("claude/settings.json.toplark-backup")).unwrap(), text);
        assert_eq!(std::fs::read_dir(t.0.join("claude")).unwrap().count(), 2, "no temporary files stay");
    }
}

#[test]
fn hooks_are_status_only_and_quick() {
    let mut root = Map::new();
    add(&mut root, &entries("t"), &mut vec![]).unwrap();
    let text = Value::Object(root.clone()).to_string();
    assert!(!text.contains("onFailure") && !text.contains("PreToolUse") && !text.contains("SessionStart"));
    for (event, _) in EVENTS {
        let h = &root["hooks"][event][0]["hooks"][0];
        assert_eq!((h["type"].as_str(), h["url"].as_str(), h["timeout"].as_u64()), (Some("http"), Some("http://127.0.0.1:47313/hook"), Some(1)));
    }
}

#[test]
fn what_the_user_adds_meanwhile_stays() {
    let t = Temp::new();
    let path = t.write("claude/settings.json", "{}");
    let s = settings(&t);
    s.connect(&entries("aa")).unwrap();
    let mut v = s.load();
    let theirs = json!({ "type": "command", "command": "beep" });
    v["hooks"]["Stop"][0]["hooks"].as_array_mut().unwrap().push(theirs.clone());
    v["model"] = json!("opus");
    std::fs::write(&path, v.to_string()).unwrap();
    s.disconnect(PORT).unwrap();
    assert_eq!(s.load(), json!({ "hooks": { "Stop": [{ "hooks": [theirs] }] }, "model": "opus" }));
}

#[test]
fn without_a_file_one_is_made_and_removed() {
    let t = Temp::new();
    let s = settings(&t);
    s.disconnect(PORT).unwrap();
    s.connect(&entries("aa")).unwrap();
    s.connect(&entries("bb")).unwrap();
    assert!(is_connected(&s.load(), PORT));
    s.disconnect(PORT).unwrap();
    assert!(!t.0.join("claude/settings.json").exists());
}

#[test]
fn a_file_we_do_not_understand_is_left_alone() {
    for bad in ["", "{", "[]", "3", "{\"a\":1,}", "// note\n{}", "{\"hooks\":[]}", "{\"hooks\":{\"Stop\":{}}}", "{\"hooks\":null}"] {
        let t = Temp::new();
        let path = t.write("claude/settings.json", bad);
        assert!(settings(&t).connect(&entries("aa")).is_err(), "{bad}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
        assert_eq!(std::fs::read_dir(t.0.join("claude")).unwrap().count(), 1);
    }
}

#[test]
fn keeps_line_ends_and_byte_order_mark() {
    let t = Temp::new();
    let text = "\u{feff}{\r\n  \"a\": 1\r\n}";
    let path = t.write("claude/settings.json", text);
    let s = settings(&t);
    s.connect(&entries("aa")).unwrap();
    assert!(is_connected(&s.load(), PORT));
    s.disconnect(PORT).unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), text);
}

#[test]
fn a_change_in_between_is_noticed() {
    let t = Temp::new();
    let path = t.write("claude/settings.json", "{\"new\":1}");
    let s = settings(&t);
    assert!(!s.replace(&path, Some(b"{}"), b"{\"ours\":1}").unwrap());
    assert!(!s.replace(&path, None, b"{\"ours\":1}").unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"new\":1}");
}

#[cfg(unix)]
#[test]
fn writes_through_a_link_and_keeps_permissions() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let t = Temp::new();
    let real = t.write("dotfiles/claude.json", "{}");
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o640)).unwrap();
    std::fs::create_dir_all(t.0.join("claude")).unwrap();
    let link = t.0.join("claude/settings.json");
    symlink(&real, &link).unwrap();
    settings(&t).connect(&entries("aa")).unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert!(std::fs::read_to_string(&real).unwrap().contains("Bearer aa"));
    assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
}

struct Xor;
impl Protect for Xor {
    fn seal(&self, p: &[u8]) -> Option<Vec<u8>> {
        Some(p.iter().map(|b| b ^ 0x5a).collect())
    }
    fn open(&self, s: &[u8]) -> Option<Vec<u8>> {
        self.seal(s)
    }
}

#[test]
fn the_token_is_made_once_and_sealed() {
    let t = Temp::new();
    let s = settings(&t);
    let a = s.token(Some(&Xor)).unwrap();
    assert_eq!((a.len(), s.token(Some(&Xor)).unwrap()), (64, a.clone()));
    assert!(!String::from_utf8_lossy(&std::fs::read(t.0.join("data/claude-token")).unwrap()).contains(&a));
    std::fs::write(t.0.join("data/claude-token"), "junk").unwrap();
    assert_ne!(s.token(Some(&Xor)).unwrap(), a);
}

#[test]
fn status_command_fits_the_shell() {
    let c = |p: &str, bash| status_command(Path::new(p), bash);
    assert_eq!(c("C:\\Apps\\Toplark\\toplark.exe", true).unwrap(), "C:/Apps/Toplark/toplark.exe --claude-status");
    assert_eq!(c("C:\\Program Files\\toplark.exe", true).unwrap(), "\"C:/Program Files/toplark.exe\" --claude-status");
    assert_eq!(c("C:\\Program Files\\toplark.exe", false).unwrap(), "& \"C:/Program Files/toplark.exe\" --claude-status");
    assert_eq!(c("C:\\a & (b)\\toplark.exe", true).unwrap(), "\"C:/a & (b)/toplark.exe\" --claude-status");
    for bad in ["C:\\$HOME\\toplark.exe", "C:\\a`b c\\toplark.exe", "C:\\\u{201c}x\\toplark.exe"] {
        assert_eq!(c(bad, true), None);
    }
}

#[cfg(unix)]
#[test]
fn a_real_shell_finds_the_program() {
    use std::os::unix::fs::PermissionsExt;
    let t = Temp::new();
    let exe = t.write("it's (a) & b/toplark", "#!/bin/sh\necho \"got $1\"\n");
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = std::process::Command::new("sh").arg("-c").arg(status_command(&exe, true).unwrap()).output().unwrap();
    assert_eq!(out.stdout, b"got --claude-status\n");
}

#[test]
fn says_what_blocks_the_hooks() {
    assert!(obstacle(&json!({ "disableAllHooks": true }), PORT).is_some());
    assert!(obstacle(&json!({ "allowedHttpHookUrls": ["https://example.com/*"] }), PORT).is_some());
    for fine in [json!({}), json!({ "allowedHttpHookUrls": ["http://127.0.0.1:*"] }), json!({ "disableAllHooks": false })] {
        assert_eq!(obstacle(&fine, PORT), None);
    }
}
