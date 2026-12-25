use super::*;
use crate::testing::*;
use serde_json::json;

struct World {
    t: Temp,
    logs: Logs,
    s: Sessions,
    now: DateTime<Utc>,
}
impl World {
    fn new() -> World {
        let t = Temp::new();
        World { logs: Logs::new(&t.0, |t| t.date_naive()), t, s: Sessions::default(), now: Utc::now() }
    }
    fn log(&mut self, lines: &str) {
        let name = "projects/p/s.jsonl";
        if !self.t.0.join(name).exists() {
            self.t.write(name, "");
        }
        self.t.append(name, lines);
        self.logs.scan(Utc::now(), true);
    }
    fn hook(&mut self, secs: i64, v: serde_json::Value) {
        let mut v = v;
        v["session_id"] = json!("s");
        self.s.report(Report::Hook(Hook::parse(&v, Some(7)).unwrap()), self.at(secs));
    }
    fn at(&self, secs: i64) -> DateTime<Utc> {
        self.now + Duration::seconds(secs)
    }
    fn ts(&self, secs: i64) -> String {
        self.at(secs).to_rfc3339()
    }
    fn is(&self, secs: i64) -> (AgentStatus, String) {
        let v = self.s.list(&self.logs, self.at(secs));
        (v[0].agent.status, v[0].agent.detail.clone())
    }
}
use AgentStatus::*;

#[test]
fn a_turn_with_hooks() {
    let mut w = World::new();
    w.hook(0, json!({ "hook_event_name": "UserPromptSubmit", "cwd": "/work/harbor/" }));
    assert_eq!(w.is(1).0, Working);
    w.hook(2, json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "ls" }, "context_window": { "context_window_size": 1000 } }));
    assert_eq!(w.is(2), (NeedsYou, "Wants to use Bash".into()));
    // Lines of the answer that asked are no sign that the user did anything.
    let asked = answer("m", &w.ts(3), tool("Bash"), "tool_use", [100, 100, 50, 9]);
    w.log(&asked);
    w.hook(8, json!({ "hook_event_name": "Notification", "notification_type": "permission_prompt" }));
    assert_eq!(w.is(8), (NeedsYou, "Wants to use Bash".into()));
    let done = result(&w.ts(9));
    w.log(&done);
    assert_eq!(w.is(9).0, Working, "the tool ran, so somebody said yes");
    w.hook(10, json!({ "hook_event_name": "Stop" }));
    let v = w.s.list(&w.logs, w.at(11));
    assert_eq!((v[0].agent.status, v[0].agent.project.as_str(), v[0].pid, v[0].context), (Done, "harbor", Some(7), Some(0.25)));
    assert_eq!((v[0].agent.id.as_str(), v[0].agent.since), ("claude:s", w.at(10).with_timezone(&Local)));
    w.hook(12, json!({ "hook_event_name": "SessionEnd" }));
    assert_eq!(w.s.list(&w.logs, w.at(12))[0].pid, None);
}

#[test]
fn other_endings() {
    let mut w = World::new();
    w.hook(0, json!({ "hook_event_name": "UserPromptSubmit" }));
    let stopped = prompt("u", &w.ts(5), "[Request interrupted by user]");
    w.log(&stopped);
    assert_eq!(w.is(6), (Done, "Stopped by you".into()));
    w.hook(7, json!({ "hook_event_name": "StopFailure", "error": "rate_limit" }));
    assert_eq!(w.is(8), (Failed, "Usage limit reached".into()));
    w.hook(9, json!({ "hook_event_name": "Stop", "background_tasks": [{ "type": "shell" }] }));
    assert_eq!(w.is(9).0, Done, "a server left running is no work");
    w.hook(10, json!({ "hook_event_name": "Stop", "background_tasks": [{ "type": "subagent" }] }));
    assert_eq!(w.is(10).0, Working);
    assert_eq!(w.is(3600).0, Done, "nothing works for ever in silence");
    w.hook(20, json!({ "hook_event_name": "PermissionRequest", "tool_name": "ExitPlanMode" }));
    assert_eq!(w.is(7200), (NeedsYou, "Has a plan for you to review".into()));
    assert!(w.s.list(&w.logs, w.at(90_000)).is_empty());
}

#[test]
fn logs_alone_are_enough() {
    let mut w = World::new();
    let lines = prompt("u", &w.ts(-60), "Paint the boat") + &answer("m", &w.ts(-5), tool("Edit"), "tool_use", [1, 1, 1, 1]);
    w.log(&lines);
    let v = w.s.list(&w.logs, w.now);
    let a = &v[0].agent;
    assert_eq!((a.status, a.title.as_str(), a.detail.as_str(), a.project.as_str()), (Working, "Paint the boat", "Editing files", "harbor"));
    assert_eq!((v[0].model.as_str(), v[0].context, v[0].pid), ("Opus 4.6", None, None));
    assert_eq!((w.now - a.since.with_timezone(&Utc)).num_seconds(), 60);
}

#[test]
fn limits_follow_the_newest_window() {
    let mut w = World::new();
    let mut tell = |used: f64, resets: i64| {
        let v = json!({ "session_id": "s", "rate_limits": { "five_hour": { "used_percentage": used, "resets_at": resets } } });
        w.s.report(Report::Status(Status::parse(&v).unwrap()), w.now);
        w.s.limits(w.now).first().map(|l| (l.label.clone(), l.used))
    };
    let soon = Utc::now().timestamp() + 600;
    assert_eq!(tell(50., soon), Some(("5 hours".into(), 0.5)));
    assert_eq!(tell(90., soon - 100), Some(("5 hours".into(), 0.5)), "an old window");
    assert_eq!(tell(0., soon + 100), Some(("5 hours".into(), 0.)));
    assert!(w.s.limits(w.now + Duration::seconds(800)).is_empty());
    assert!(w.s.list(&w.logs, w.now).is_empty(), "a status line is no activity");
}
