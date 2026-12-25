use super::*;
use crate::testing::*;
use chrono::TimeZone;

fn utc_day(t: DateTime<Utc>) -> NaiveDate {
    t.date_naive()
}
fn at(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().into()
}
// The files are written now, so the invented days have to be around now too.
fn days_ago(n: i64, time: &str) -> String {
    format!("{}T{time}Z", (Utc::now() - chrono::Duration::days(n)).date_naive())
}
fn noon() -> DateTime<Utc> {
    at(&days_ago(0, "12:00:00"))
}

#[test]
fn an_answer_counts_once_across_lines_files_and_reads() {
    let t = Temp::new();
    let now = days_ago(0, "10:00:00");
    let one = answer("m1", &now, text(), "tool_use", [10, 5, 100, 7]);
    let two = answer("m1", &now, tool("Bash"), "tool_use", [10, 5, 100, 7]);
    let log = prompt("u1", &now, "Fix the lighthouse") + &one + &two;
    t.write("projects/p/s1.jsonl", &log);
    // A branch repeats the past of the session it came from.
    t.write("projects/p/s2.jsonl", &(log.clone() + &answer("m2", &now, text(), "end_turn", [1, 0, 0, 2])));
    t.write("projects/p/s1/subagents/agent-1.jsonl", &answer("m3", &now, text(), "end_turn", [0, 0, 0, 30]));
    let mut l = Logs::new(&t.0, utc_day);
    l.scan(Utc::now(), true);
    let totals = l.totals(noon());
    assert_eq!(totals.today, ClaudeUsage { sessions: 2, prompts: 1, tokens_in: 16, tokens_cached: 100, tokens_out: 39 });
    assert_eq!(l.sessions.len(), 2, "a subagent is no session");
    let mut again = Logs::new(&t.0, utc_day);
    again.scan(Utc::now(), true);
    t.write("projects/p/s1.jsonl", &one);
    again.scan(Utc::now(), true);
    assert_eq!(again.totals(noon()).today.tokens_out, 39, "a rewritten file adds nothing twice");
}

#[test]
fn follows_a_growing_file_and_waits_for_whole_lines() {
    let t = Temp::new();
    let (now, name) = (days_ago(0, "10:00:00"), "projects/p/s.jsonl");
    t.write(name, &prompt("u1", &now, "  Paint\n the   boat "));
    let mut l = Logs::new(&t.0, utc_day);
    l.scan(Utc::now(), true);
    let s = &l.sessions["s"];
    assert_eq!((s.title(), s.mark.as_ref().unwrap().status), (Some("Paint the boat"), AgentStatus::Working));
    assert_eq!(s.folder.as_deref(), Some(Path::new("C:\\Code\\harbor")));
    let line = answer("m", &now, text(), "end_turn", [1, 2, 3, 4]);
    let (a, b) = line.split_at(40);
    t.append(name, a);
    l.scan(Utc::now(), false);
    assert_eq!(l.totals(noon()).today.tokens_out, 0);
    t.append(name, b);
    l.scan(Utc::now(), false);
    let s = &l.sessions["s"];
    assert_eq!((l.totals(noon()).today.tokens_out, s.used, s.model.as_str()), (4, 6, "Opus 4.6"));
    assert_eq!(s.mark.as_ref().unwrap().status, AgentStatus::Done);
    // Truncated and replaced: what was known about the old file is gone.
    t.write(name, &prompt("u9", &now, "Other"));
    l.scan(Utc::now(), false);
    assert_eq!(l.sessions["s"].title(), Some("Other"));
}

#[test]
fn odd_input_is_skipped() {
    let t = Temp::new();
    let now = days_ago(0, "10:00:00");
    let mut log = String::from("\n{}\nnull\n[1,2]\n{\"type\":\"user\"\nnot json \"user\"\n");
    log += "{\"type\":\"assistant\"}\n{\"type\":\"assistant\",\"message\":{\"id\":5,\"usage\":[],\"content\":7}}\n";
    log += "{\"type\":\"user\",\"timestamp\":\"yesterday\",\"message\":\"x\"}\n{\"type\":\"assistant\",\"message\":{\"id\":\"n\",\"usage\":{\"output_tokens\":-4,\"input_tokens\":\"9\"}}}\n";
    log += "{\"type\":\"brand-new-thing\",\"user\":\"user\"}\n{\"type\":\"custom-title\",\"customTitle\":[]}\n{\"type\":\"custom-title\",\"customTitle\":\"Kept\"}\n";
    log += &format!("{{\"type\":\"user\",\"message\":{{\"content\":\"{}\"}}}}\n", "x".repeat(LONGEST_LINE + 9));
    log += &answer("m", &now, text(), "end_turn", [1, 0, 0, 8]);
    let mut bytes = log.into_bytes();
    bytes.extend_from_slice(b"\xff\xfe \"user\" \x00\n");
    t.write("projects/p/s.jsonl", "");
    std::fs::write(t.0.join("projects/p/s.jsonl"), bytes).unwrap();
    t.write("projects/p/s.orphaned-1-x.jsonl", &answer("old", &now, text(), "end_turn", [0, 0, 0, 1000]));
    t.write("projects/stray.jsonl", "x");
    let mut l = Logs::new(&t.0, utc_day);
    l.scan(Utc::now(), true);
    assert_eq!(l.totals(noon()).today.tokens_out, 8);
    assert_eq!(l.sessions["s"].title(), Some("Kept"));
    Logs::new(&t.0.join("missing"), utc_day).scan(Utc::now(), true);
}

#[test]
fn days_are_local_and_the_week_ends_today() {
    // Two hours ahead of UTC: 23:30 there is already the next day here.
    fn east(t: DateTime<Utc>) -> NaiveDate {
        t.with_timezone(&chrono::FixedOffset::east_opt(7200).unwrap()).date_naive()
    }
    let t = Temp::new();
    let mut log = String::new();
    for (i, (when, out)) in [(days_ago(1, "21:59:59"), 1), (days_ago(1, "22:00:00"), 10), (days_ago(6, "12:00:00"), 100), (days_ago(7, "12:00:00"), 1000)].iter().enumerate() {
        log += &answer(&format!("m{i}"), when, text(), "end_turn", [0, 0, 0, *out]);
        log += &prompt(&format!("u{i}"), when, "hi");
    }
    t.write("projects/p/s.jsonl", &log);
    let mut l = Logs::new(&t.0, east);
    l.scan(noon(), true);
    let totals = l.totals(noon());
    assert_eq!(totals.week, [100, 0, 0, 0, 0, 1, 10]);
    assert_eq!((totals.today.tokens_out, totals.today.prompts), (10, 1));
    let tomorrow = l.totals(noon() + chrono::Duration::days(1));
    assert_eq!((tomorrow.week, tomorrow.today.prompts), ([0, 0, 0, 0, 1, 10, 0], 0));
    // A clock that was set back does not break anything.
    assert_eq!(l.totals(Utc.with_ymd_and_hms(2001, 1, 1, 0, 0, 0).unwrap()), Totals::default());
}

#[test]
fn tells_what_a_session_is_doing() {
    let now = "2030-01-01T00:00:00Z";
    let of = |line: &str| {
        let t = Temp::new();
        t.write("projects/p/s.jsonl", line);
        let mut l = Logs::new(&t.0, utc_day);
        l.scan(Utc::now(), true);
        l.sessions["s"].mark.clone().map(|m| (m.status, m.detail))
    };
    let done = |s| Some((AgentStatus::Done, String::from(s)));
    assert_eq!(of(&answer("m", now, tool("Bash"), "tool_use", [1; 4])), Some((AgentStatus::Working, "Running a command".into())));
    assert_eq!(of(&answer("m", now, tool("mcp__maps__find"), "tool_use", [1; 4])), Some((AgentStatus::Working, "Using maps: find".into())));
    assert_eq!(of(&answer("m", now, tool("AskUserQuestion"), "tool_use", [1; 4])).unwrap().0, AgentStatus::NeedsYou);
    assert_eq!(of(&answer("m", now, text(), "end_turn", [1; 4])), done("Finished"));
    assert_eq!(of(&prompt("u", now, "[Request interrupted by user]")), done("Stopped by you"));
    assert_eq!(of(&result(now)), Some((AgentStatus::Working, "Working".into())));
    assert_eq!(of("{\"type\":\"user\",\"isMeta\":true,\"timestamp\":\"2030-01-01T00:00:00Z\"}\n"), None);
}

#[test]
fn names() {
    for (id, name) in [
        ("claude-opus-4-6", "Opus 4.6"),
        ("claude-opus-4-6[1m]", "Opus 4.6"),
        ("claude-haiku-4-5-20251001", "Haiku 4.5"),
        ("claude-3-5-sonnet-20241022", "Sonnet 3.5"),
        ("us.anthropic.claude-sonnet-5-v1:0", "Sonnet 5"),
        ("claude-opus-4@20250514", "Opus 4"),
        ("my-gateway-model", "my-gateway-model"),
        ("claude-", "claude-"),
        ("", ""),
    ] {
        assert_eq!(model_name(id), name, "{id}");
    }
    assert_eq!(clean("a\u{202e}b\n\tc\0"), Some("ab c".into()));
    assert_eq!(clean(" \u{200b} "), None);
    assert_eq!(clean(&"é".repeat(500)).unwrap().chars().count(), 80);
}
