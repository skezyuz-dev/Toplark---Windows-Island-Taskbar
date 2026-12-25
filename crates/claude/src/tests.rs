//! The whole service, from start to disconnect, in a folder of its own.
use super::*;
use crate::testing::*;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;

fn until(rx: &mpsc::Receiver<Update>, what: &str, f: impl Fn(&Update) -> bool) -> Update {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(u) if f(&u) => return u,
            Ok(_) => {}
            Err(_) => panic!("never happened: {what}"),
        }
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

#[test]
fn from_start_to_disconnect() {
    let t = Temp::new();
    let (dir, port) = (t.0.join("claude"), free_port());
    let now = Utc::now().to_rfc3339();
    t.write("claude/projects/p/s.jsonl", &(prompt("u", &now, "Paint the boat") + &answer("m", &now, text(), "end_turn", [1, 1, 1, 5])));
    let settings = t.write("claude/settings.json", "{\n  \"model\": \"opus\"\n}\n");
    let before = std::fs::read(&settings).unwrap();
    let (tx, rx) = mpsc::channel();
    let start = || ClaudeService::start_in(&Config::default(), t.0.join("data"), { let tx = tx.clone(); Tx::new(move |u| _ = tx.send(u)) }, None, Box::new(env(&dir)), port);
    let s = start();
    until(&rx, "found", |u| matches!(u, Update::Claude(c) if c.found && !c.connected && c.today.tokens_out == 5 && c.sessions.len() == 1));
    assert_eq!(std::fs::read(&settings).unwrap(), before, "nothing is changed unasked");
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "nor is a port open");
    assert!(!s.handle(&Action::MediaNext));

    assert!(s.handle(&Action::ClaudeConnect));
    until(&rx, "connected", |u| matches!(u, Update::Claude(c) if c.connected));
    drop(s);
    // The hooks outlive the app, and a new start listens to them again.
    std::thread::sleep(Duration::from_millis(300));
    let s = start();
    until(&rx, "still connected", |u| matches!(u, Update::Claude(c) if c.connected));
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    let token = connect::token_in(&v, port).unwrap();
    let body = r#"{"session_id":"s","hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"x"}}"#;
    let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(c, "POST /hook HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut answer = String::new();
    c.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200") && answer.ends_with("\r\n\r\n"));
    until(&rx, "needs you", |u| matches!(u, Update::Claude(c) if c.sessions[0].agent.status == AgentStatus::NeedsYou && c.sessions[0].agent.detail == "Wants to use Bash"));

    assert!(s.handle(&Action::ClaudeDisconnect));
    until(&rx, "disconnected", |u| matches!(u, Update::Claude(c) if !c.connected && c.sessions[0].agent.status == AgentStatus::Done));
    assert_eq!(std::fs::read(&settings).unwrap(), before);
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());

    std::fs::write(&settings, "{ oops").unwrap();
    s.handle(&Action::ClaudeConnect);
    until(&rx, "an explanation", |u| matches!(u, Update::Toast(Some(t)) if t.body.contains("not valid JSON")));
    let mut off = Config::default();
    off.claude.enabled = false;
    s.config_changed(&off);
    until(&rx, "off", |u| matches!(u, Update::Claude(c) if **c == Claude::default()));
}

#[test]
fn without_claude_code() {
    let t = Temp::new();
    let (tx, rx) = mpsc::channel();
    let s = ClaudeService::start_in(&Config::default(), t.0.join("data"), Tx::new(move |u| _ = tx.send(u)), None, Box::new(env(&t.0.join("none"))), free_port());
    until(&rx, "first update", |u| matches!(u, Update::Claude(c) if !c.found));
    s.handle(&Action::ClaudeConnect);
    until(&rx, "an explanation", |u| matches!(u, Update::Toast(Some(t)) if t.body.contains("not found")));
    assert!(!t.0.join("none").exists());
}
