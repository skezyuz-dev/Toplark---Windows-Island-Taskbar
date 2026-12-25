use super::*;
use crate::testing::{env, Temp};

fn sample() -> Value {
    json!({
        "session_id": "s1", "session_name": "Paint the boat", "cwd": "/work/harbor/src", "workspace": { "project_dir": "/work/harbor" },
        "model": { "id": "claude-opus-4-6", "display_name": "Opus" },
        "context_window": { "total_input_tokens": 50_000, "context_window_size": 200_000, "used_percentage": 25 },
        "rate_limits": { "five_hour": { "used_percentage": 41.6, "resets_at": 1_900_000_000 }, "seven_day": { "used_percentage": 23 } },
        "transcript_path": "private",
    })
}

#[test]
fn the_line_shows_what_is_known() {
    assert_eq!(line(&sample()), "Opus 4.6 | context 25% | 5h 42% | 7d 23%");
    assert_eq!(line(&json!({ "model": { "display_name": "Opus\u{1b}[31m" }, "context_window": { "used_percentage": null } })), "Opus [31m");
    assert_eq!(line(&Value::Null), "Claude Code");
}

#[test]
fn passes_the_limits_on_to_the_running_app() {
    let (tx, rx) = std::sync::mpsc::channel();
    let server = crate::server::Server::start(0, "abc".into(), move |r| _ = tx.send(r)).unwrap();
    let t = Temp::new();
    let hook = json!({ "type": "http", "url": format!("http://127.0.0.1:{}/hook", server.port()), "headers": { "Authorization": "Bearer abc" } });
    t.write("settings.json", &json!({ "hooks": { "Stop": [{ "hooks": [hook] }] } }).to_string());
    pass_on(&sample(), &env(&t.0), server.port()).unwrap();
    let Ok(Report::Status(s)) = rx.recv_timeout(Duration::from_secs(5)) else { panic!("nothing arrived") };
    assert_eq!((s.session.as_str(), s.title.as_deref(), s.used, s.window), ("s1", Some("Paint the boat"), Some(50_000), Some(200_000)));
    assert_eq!(s.folder, Some("/work/harbor".into()));
    assert_eq!(s.limits, [(Limit::FiveHours, 0.416, DateTime::from_timestamp(1_900_000_000, 0)), (Limit::SevenDays, 0.23, None)]);
    // Toplark closed, or not connected: nothing happens, and soon.
    let port = server.port();
    drop(server);
    let started = std::time::Instant::now();
    assert!(pass_on(&sample(), &env(&t.0), port).is_none());
    assert!(started.elapsed() < Duration::from_millis(400));
}

#[test]
fn odd_reports() {
    assert_eq!(Hook::parse(&json!({}), None), None);
    assert_eq!(Hook::parse(&json!({ "session_id": "a\nb" }), None), None);
    let h = Hook::parse(&json!({ "session_id": "a", "agent_id": "x", "model": "claude-haiku-5-5", "background_tasks": [{ "type": "subagent" }, 5] }), Some(3)).unwrap();
    assert_eq!((h.model, h.background, h.pid), (None, true, Some(3)));
    let s = Status::parse(&json!({ "session_id": "a", "rate_limits": { "five_hour": { "used_percentage": 900, "resets_at": 1e300 }, "seven_day": 5 } })).unwrap();
    assert_eq!((s.limits.len(), s.limits[0].1), (1, 1.));
}
