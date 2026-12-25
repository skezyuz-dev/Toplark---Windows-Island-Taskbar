//! Reads iCalendar files: enough to know what happens in the next two weeks.
use super::rrule::Rule;
use super::zones::{self, Zone};
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use toplark_model::CalendarEvent;

const MAX_EVENTS: usize = 300;

/// One property line: name, parameters, value.
struct Line {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}
impl Line {
    fn param(&self, k: &str) -> Option<&str> {
        self.params.iter().find(|p| p.0 == k).map(|p| p.1.as_str())
    }
}
/// A colon or semicolon inside quotes belongs to a parameter: `TZID="GMT+01:00":2026...`
fn line(s: &str) -> Option<Line> {
    let (mut quoted, mut cuts, mut colon) = (false, vec![], None);
    for (i, c) in s.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => cuts.push(i),
            ':' if !quoted => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    cuts.push(colon);
    let name = s[..cuts[0]].trim().to_ascii_uppercase();
    let params = cuts
        .windows(2)
        .filter_map(|w| s[w[0] + 1..w[1]].split_once('='))
        .map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string()))
        .collect();
    Some(Line { name, params, value: s[colon + 1..].to_string() })
}
/// Long lines are folded: a line starting with a space continues the one before.
fn unfold(s: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in s.split(['\n', '\r']).filter(|l| !l.is_empty()) {
        match (l.strip_prefix([' ', '\t']), out.last_mut()) {
            (Some(more), Some(prev)) => prev.push_str(more),
            _ => out.push(l.to_string()),
        }
    }
    out
}
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some('n' | 'N') => out.push(' '),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect()
}

#[derive(Clone, Copy, Debug)]
struct Moment {
    t: NaiveDateTime,
    zone: Zone,
    date_only: bool,
}
impl Moment {
    fn instant(&self) -> DateTime<Utc> {
        self.zone.instant(self.t)
    }
}
fn moment(value: &str, tzid: Option<&str>, offsets: &[(String, i32)]) -> Option<Moment> {
    let v = value.trim();
    if v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        return Some(Moment { t: d.and_time(NaiveTime::MIN), zone: Zone::Local, date_only: true });
    }
    let utc = v.ends_with(['Z', 'z']);
    let t = NaiveDateTime::parse_from_str(v.trim_end_matches(['Z', 'z']), "%Y%m%dT%H%M%S").ok()?;
    let zone = if utc { Zone::Named(chrono_tz::UTC) } else { tzid.map_or(Zone::Local, |z| zones::find(z, offsets)) };
    Some(Moment { t, zone, date_only: false })
}
/// "P1DT2H30M".
fn duration(s: &str) -> Option<Duration> {
    let s = s.trim();
    let (neg, s) = (s.starts_with('-'), s.trim_start_matches(['+', '-']).strip_prefix('P')?);
    let (mut secs, mut n) = (0i64, 0i64);
    for c in s.chars() {
        let unit = match c {
            '0'..='9' => {
                n = (n * 10 + (c as i64 - '0' as i64)).min(1_000_000);
                continue;
            }
            'W' => 604_800,
            'D' => 86_400,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            'T' => 0,
            _ => return None,
        };
        secs += n * unit;
        n = 0;
    }
    (!neg).then(|| Duration::seconds(secs))
}
fn offset(s: &str) -> Option<i32> {
    let s = s.trim();
    let sign = if s.starts_with('-') { -1 } else { 1 };
    let d = s.trim_start_matches(['+', '-']);
    let part = |a: usize| d.get(a..a + 2).and_then(|x| x.parse::<i32>().ok());
    Some(sign * (part(0)? * 3600 + part(2)? * 60))
}

#[derive(Default)]
struct Event {
    uid: String,
    title: String,
    location: String,
    start: Option<Moment>,
    end: Option<Moment>,
    length: Option<Duration>,
    rule: Option<String>,
    extra: Vec<Moment>,
    except: Vec<Moment>,
    /// This block replaces one repetition of the event with the same id.
    replaces: Option<Moment>,
    cancelled: bool,
}

/// Events that touch `[from, to)`, in order.
pub fn events(text: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<CalendarEvent> {
    let lines: Vec<Line> = unfold(text).iter().filter_map(|l| line(l)).collect();
    let offsets = own_zones(&lines);
    let all = blocks(&lines, &offsets);
    let mut out = vec![];
    for e in &all {
        if e.cancelled {
            continue;
        }
        let Some(start) = e.start else { continue };
        let length = match (e.end, e.length) {
            (Some(end), _) => end.instant() - start.instant(),
            (_, Some(l)) => l,
            _ if start.date_only => Duration::days(1),
            _ => Duration::zero(),
        }
        .max(Duration::zero());
        let mut starts = match e.rule.as_deref().and_then(Rule::parse) {
            Some(rule) if e.replaces.is_none() => {
                // UNTIL is written in UTC even when the event is not.
                let until = rule.until.as_deref().and_then(|u| moment(u, None, &[])).map(|u| match u.date_only {
                    true => u.t + Duration::days(1) - Duration::seconds(1),
                    false => start.zone.wall(u.instant()),
                });
                let window = (start.zone.wall(from - length), start.zone.wall(to));
                rule.between(start.t, until, window.0, window.1)
            }
            _ => vec![start.t],
        };
        starts.extend(e.extra.iter().map(|x| start.zone.wall(x.instant())));
        starts.retain(|t| {
            let at = start.zone.instant(*t);
            let gone = |x: &Moment| if x.date_only { x.t.date() == t.date() } else { x.instant() == at };
            // The window first: it is cheap and leaves few to compare with every other block.
            at < to
                && at + length + Duration::days(1) >= from
                && !e.except.iter().any(gone)
                && !(e.replaces.is_none() && all.iter().any(|o| o.uid == e.uid && o.replaces.as_ref().is_some_and(gone)))
        });
        for t in starts {
            let (s, all_day) = (start.zone.instant(t), start.date_only);
            // Whole days are counted in days, so a clock change does not cut one short.
            let end = if all_day { start.zone.instant(t + Duration::days((length.num_hours() + 12) / 24)) } else { s + length };
            if s < to && (end > from || (s == end && s >= from)) {
                out.push(CalendarEvent {
                    title: if e.title.is_empty() { "Busy".into() } else { e.title.clone() },
                    start: Local.from_utc_datetime(&s.naive_utc()),
                    end: Local.from_utc_datetime(&end.naive_utc()),
                    all_day,
                    location: e.location.clone(),
                });
            }
        }
    }
    out.sort_by(|a, b| a.start.cmp(&b.start).then(a.title.cmp(&b.title)));
    out.truncate(MAX_EVENTS);
    out
}

/// Standard offsets of the zones a file defines itself.
fn own_zones(lines: &[Line]) -> Vec<(String, i32)> {
    let (mut out, mut id, mut standard): (Vec<(String, i32)>, String, bool) = (vec![], String::new(), false);
    for l in lines {
        match (l.name.as_str(), l.value.as_str()) {
            ("BEGIN", "VTIMEZONE") => id.clear(),
            ("BEGIN", "STANDARD") => standard = true,
            ("END", "STANDARD") => standard = false,
            ("TZID", v) => id = v.trim().to_string(),
            ("TZOFFSETTO", v) if standard && !id.is_empty() => {
                if let Some(o) = offset(v) {
                    out.push((id.clone(), o));
                }
            }
            _ => {}
        }
    }
    out
}

fn blocks(lines: &[Line], offsets: &[(String, i32)]) -> Vec<Event> {
    let (mut out, mut current, mut inner) = (vec![], None::<Event>, 0);
    for l in lines {
        match (l.name.as_str(), l.value.trim().to_ascii_uppercase().as_str()) {
            ("BEGIN", "VEVENT") => {
                current = Some(Event::default());
                inner = 0;
                continue;
            }
            ("END", "VEVENT") => {
                out.extend(current.take());
                continue;
            }
            // Alarms inside an event have properties of the same names.
            ("BEGIN", _) => inner += 1,
            ("END", _) => inner -= 1,
            _ => {}
        }
        let Some(e) = current.as_mut().filter(|_| inner == 0) else { continue };
        let tz = l.param("TZID");
        let many = || l.value.split(',').filter_map(|v| moment(v, tz, offsets)).collect::<Vec<_>>();
        match l.name.as_str() {
            "UID" => e.uid = l.value.trim().to_string(),
            "SUMMARY" => e.title = unescape(&l.value),
            "LOCATION" => e.location = unescape(&l.value),
            "DTSTART" => e.start = moment(&l.value, tz, offsets),
            "DTEND" => e.end = moment(&l.value, tz, offsets),
            "DURATION" => e.length = duration(&l.value),
            "RRULE" => e.rule = Some(l.value.clone()),
            "RDATE" => e.extra.extend(many()),
            "EXDATE" => e.except.extend(many()),
            "RECURRENCE-ID" => e.replaces = moment(&l.value, tz, offsets),
            "STATUS" => e.cancelled = l.value.trim().eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn window() -> (DateTime<Utc>, DateTime<Utc>) {
        let f = Utc.with_ymd_and_hms(2026, 3, 23, 0, 0, 0).unwrap();
        (f, f + Duration::days(14))
    }
    /// Title and UTC start.
    fn list(body: &str) -> Vec<(String, String)> {
        let (a, b) = window();
        let text = format!("BEGIN:VCALENDAR\r\n{}\r\nEND:VCALENDAR\r\n", body.replace('\n', "\r\n"));
        events(&text, a, b).iter().map(|e| (e.title.clone(), e.start.with_timezone(&Utc).format("%m-%d %H:%M").to_string())).collect()
    }
    fn want(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|x| (x.0.into(), x.1.into())).collect()
    }
    #[test]
    fn weekly_meeting_keeps_its_wall_clock_over_the_clock_change() {
        // Paris moves to summer time on 29 March 2026: 09:00 is 08:00 UTC, then 07:00.
        let ev = "BEGIN:VEVENT\nUID:a\nSUMMARY:Team\\, weekly \n  sync\nDTSTART;TZID=Romance Standard Time:20250106T090000\nDTEND;TZID=Romance Standard Time:20250106T093000\nRRULE:FREQ=WEEKLY;BYDAY=MO,TH\nEXDATE;TZID=Europe/Paris:20260326T090000\nBEGIN:VALARM\nDURATION:PT5M\nSUMMARY:no\nEND:VALARM\nEND:VEVENT";
        let moved = "\nBEGIN:VEVENT\nUID:a\nSUMMARY:Moved\nRECURRENCE-ID;TZID=Europe/Paris:20260330T090000\nDTSTART:20260331T120000Z\nDURATION:PT1H\nEND:VEVENT";
        assert_eq!(
            list(&(ev.to_string() + moved)),
            want(&[("Team, weekly sync", "03-23 08:00"), ("Moved", "03-31 12:00"), ("Team, weekly sync", "04-02 07:00")])
        );
    }
    #[test]
    fn until_count_and_ongoing() {
        let e = |x: &str| format!("BEGIN:VEVENT\nUID:{x}\nSUMMARY:x\n{x}\nEND:VEVENT");
        assert_eq!(list(&e("DTSTART:20260320T100000Z\nRRULE:FREQ=DAILY;UNTIL=20260324T100000Z")), want(&[("x", "03-23 10:00"), ("x", "03-24 10:00")]));
        assert_eq!(list(&e("DTSTART:20260322T230000Z\nDTEND:20260323T010000Z")), want(&[("x", "03-22 23:00")]));
        assert_eq!(list(&e("DTSTART:20260322T230000Z\nDTEND:20260323T000000Z")), want(&[]));
        assert_eq!(list(&e("DTSTART:20260324T100000Z\nSTATUS:CANCELLED")), want(&[]));
    }
    #[test]
    fn all_day_events() {
        let (a, b) = window();
        let v = events("BEGIN:VEVENT\nSUMMARY:Trip\nDTSTART;VALUE=DATE:20260328\nDTEND;VALUE=DATE:20260331\nEND:VEVENT", a, b);
        assert!(v[0].all_day);
        assert_eq!(v[0].start.naive_local().to_string(), "2026-03-28 00:00:00");
        assert_eq!(v[0].end.naive_local().to_string(), "2026-03-31 00:00:00");
    }
    #[test]
    fn damaged_files_give_what_can_be_read() {
        let (a, b) = window();
        for s in ["", "BEGIN:VEVENT", "BEGIN:VEVENT\nDTSTART:2026\nEND:VEVENT", "END:VEVENT\n: \n;;;:\n\"", "BEGIN:VEVENT\nDTSTART:20260324T100000Z\nDTEND:19990101T000000Z\nRRULE:FREQ=DAILY;INTERVAL=0\nDURATION:P999999999W"] {
            events(s, a, b);
        }
        // The colon is part of the zone's name.
        let v = events("BEGIN:VTIMEZONE\nTZID:X +01:00\nBEGIN:STANDARD\nTZOFFSETTO:+0100\nEND:STANDARD\nEND:VTIMEZONE\nBEGIN:VEVENT\nDTSTART;TZID=\"X +01:00\":20260324T100000\nEND:VEVENT", a, b);
        assert_eq!((v[0].title.as_str(), v[0].start.with_timezone(&Utc)), ("Busy", Utc.with_ymd_and_hms(2026, 3, 24, 9, 0, 0).unwrap()));
    }
}
