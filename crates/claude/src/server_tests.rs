use super::*;
use std::sync::mpsc::{channel, Receiver};

const TOKEN: &str = "0123456789abcdef";

fn server() -> (Server, Receiver<Report>) {
    let (tx, rx) = channel();
    (Server::start(0, TOKEN.into(), move |r| _ = tx.send(r)).unwrap(), rx)
}
fn send(port: u16, raw: &[u8]) -> String {
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let _ = s.write_all(raw);
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}
fn post(path: &str, host: &str, token: &str, more: &str, body: &str) -> Vec<u8> {
    format!("POST {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n{more}Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}
const OK: &str = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
const NO: &str = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
const WAIT: Duration = Duration::from_secs(5);

#[test]
fn every_answer_is_empty_whatever_the_event() {
    let (s, rx) = server();
    let host = format!("localhost:{}", s.port());
    for event in ["PermissionRequest", "PreToolUse", "UserPromptSubmit", "Stop", "Notification", "SessionEnd", "Elicitation", "WorktreeCreate", "Unheard"] {
        let body = format!(r#"{{"session_id":"s","hook_event_name":"{event}","tool_name":"Bash","tool_input":{{"command":"rm secret"}},"prompt":"secret"}}"#);
        let started = Instant::now();
        assert_eq!(send(s.port(), &post("/hook", &host, TOKEN, "", &body)), OK);
        assert!(started.elapsed() < Duration::from_secs(1));
        let r = rx.recv_timeout(WAIT).unwrap();
        assert!(!format!("{r:?}").contains("secret"));
        assert!(matches!(r, Report::Hook(h) if h.event == event && h.tool == "Bash"));
    }
    for junk in ["", "{", "[]", "{\"session_id\":7}", "\u{0}"] {
        for path in ["/hook", "/status"] {
            assert_eq!(send(s.port(), &post(path, &host, TOKEN, "", junk)), OK);
        }
    }
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn strangers_learn_nothing() {
    let (s, rx) = server();
    let host = format!("127.0.0.1:{}", s.port());
    let body = r#"{"session_id":"s"}"#;
    let good = String::from_utf8(post("/hook", &host, TOKEN, "", body)).unwrap();
    for bad in [
        post("/hook", &host, "0123456789abcdee", "", body),
        post("/hook", &host, "", "", body),
        post("/hook", &host, "0123456789abcdef0", "", body),
        post("/hook", &host, TOKEN, "Origin: http://127.0.0.1\r\n", body),
        post("/hook", &host, TOKEN, "origin: null\r\n", body),
        post("/hook", "evil.example:47313", TOKEN, "", body),
        post("/hook", "127.0.0.1", TOKEN, "", body),
        post("/hook", &host, TOKEN, "Host: evil.example\r\n", body),
        post("/hook", &host, TOKEN, "Authorization: Bearer x\r\n", body),
        post("/other<script>", &host, TOKEN, "", body),
        good.replace("POST", "GET").into_bytes(),
        good.replace("POST", "OPTIONS").into_bytes(),
        good.replace("Authorization", "X-Other").into_bytes(),
        b"\xff\xfe\r\n\r\n".to_vec(),
    ] {
        assert_eq!(send(s.port(), &bad), NO, "{}", String::from_utf8_lossy(&bad));
    }
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn large_slow_and_chunked_requests() {
    let (s, rx) = server();
    let host = format!("127.0.0.1:{}", s.port());
    let head = |more: &str| format!("POST /hook HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {TOKEN}\r\n{more}\r\n");
    assert!(send(s.port(), head(&format!("Content-Length: {}\r\n", MAX_BODY + 1)).as_bytes()).starts_with("HTTP/1.1 413"));
    assert!(send(s.port(), head(&format!("X: {}\r\n", "y".repeat(MAX_HEAD))).as_bytes()).starts_with("HTTP/1.1 413"));
    assert!(send(s.port(), head("Content-Length: -1\r\n").as_bytes()).starts_with("HTTP/1.1 400"));
    // Whoever stops in the middle is let go after a while, and others are served meanwhile.
    let port = s.port();
    let stuck = head("Content-Length: 50\r\n");
    let slow = std::thread::spawn(move || (Instant::now(), send(port, stuck.as_bytes()), Instant::now()));
    let big = format!(r#"{{"session_id":"s","hook_event_name":"PermissionRequest","tool_input":{{"content":"{}"}}}}"#, "z".repeat(3 << 20));
    assert_eq!(send(s.port(), &post("/hook", &host, TOKEN, "", &big)), OK);
    let chunked = format!("{}1\r\n{{\r\n14;x=y\r\n\"session_id\":\"chunk\"\r\n1\r\n}}\r\n0\r\n\r\n", head("Transfer-Encoding: chunked\r\n"));
    assert_eq!(send(s.port(), chunked.as_bytes()), OK);
    assert!(send(s.port(), format!("{}fffffffffffffff0\r\n", head("Transfer-Encoding: chunked\r\n")).as_bytes()).starts_with("HTTP/1.1 413"));
    // Each connection has its own thread, so the small one may be read first.
    let mut got: Vec<String> = (0..2).filter_map(|_| match rx.recv_timeout(WAIT) { Ok(Report::Hook(h)) => Some(h.session), _ => None }).collect();
    got.sort();
    assert_eq!(got, ["chunk", "s"]);
    let (from, answer, to) = slow.join().unwrap();
    assert!(answer.starts_with("HTTP/1.1 400") && to - from < READ_TIME + Duration::from_secs(2));
}

#[test]
fn stopping_frees_the_port() {
    let (s, _rx) = server();
    let port = s.port();
    drop(s);
    assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
}

#[cfg(windows)]
#[test]
fn knows_the_process_at_the_other_end() {
    let (s, rx) = server();
    send(s.port(), &post("/hook", &format!("127.0.0.1:{}", s.port()), TOKEN, "", r#"{"session_id":"s"}"#));
    assert!(matches!(rx.recv_timeout(WAIT), Ok(Report::Hook(h)) if h.pid == Some(std::process::id())));
}
