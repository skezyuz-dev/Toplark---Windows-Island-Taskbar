//! Reads reminders the way people type them: "call mum in 20 min", "standup 9:30 weekdays".
use chrono::{DateTime, Datelike, Days, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Weekday};
use toplark_model::Repeat;

#[derive(Clone, Debug, PartialEq)]
pub enum When {
    /// A span from now; unaffected by clocks going forward or back.
    After(Duration),
    /// A wall-clock moment.
    At(NaiveDateTime),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    pub text: String,
    pub when: When,
    pub repeat: Repeat,
    /// No time was found in the text, so this one is a guess.
    pub guessed: bool,
}

/// Wall clock to instant. A time skipped when clocks go forward moves on by the gap, a time that
/// happens twice means the first one.
pub fn resolve<Tz: TimeZone>(tz: &Tz, t: NaiveDateTime) -> DateTime<Tz> {
    for step in 0..=8 {
        match tz.from_local_datetime(&(t + Duration::minutes(step * 30))) {
            LocalResult::Single(d) => return d,
            LocalResult::Ambiguous(a, b) => return if a.naive_utc() < b.naive_utc() { a } else { b },
            LocalResult::None => {}
        }
    }
    tz.from_utc_datetime(&t)
}

/// The first repetition of `from` that is later than `now`.
pub fn next_after(from: NaiveDateTime, repeat: Repeat, now: NaiveDateTime) -> Option<NaiveDateTime> {
    let step = match repeat {
        Repeat::Never => return None,
        Repeat::Weekly => 7,
        Repeat::Daily | Repeat::Weekdays => 1,
    };
    let behind = (now.date() - from.date()).num_days().max(0);
    let mut d = from.date().checked_add_days(Days::new((behind / step * step) as u64))?;
    loop {
        let t = d.and_time(from.time());
        let weekend = matches!(d.weekday(), Weekday::Sat | Weekday::Sun);
        if t > now && t > from && !(repeat == Repeat::Weekdays && weekend) {
            return Some(t);
        }
        d = d.checked_add_days(Days::new(step as u64))?;
    }
}

#[derive(Clone, Copy, Debug)]
struct Clock {
    h: u32,
    m: u32,
    /// Said with am/pm, as noon/midnight, or as something only a 24-hour clock has.
    sure: bool,
}

#[derive(Default)]
struct Found {
    span: Option<Duration>,
    clock: Option<Clock>,
    date: Option<NaiveDate>,
    weekday: Option<(Weekday, bool)>,
    part: Option<u32>,
    repeat: Repeat,
}

/// `h24`: the user reads a 24-hour clock, so "at 3" means 03:00 and not the afternoon.
pub fn parse(input: &str, now: NaiveDateTime, h24: bool) -> Parsed {
    let words: Vec<&str> = input.split_whitespace().take(200).collect();
    let low: Vec<String> = words.iter().map(|w| w.trim_matches([',', '.', ';', '!', '?', '(', ')']).to_lowercase()).collect();
    let mut used = vec![false; words.len()];
    let mut f = Found::default();
    let mut i = 0;
    while i < low.len() {
        let n = take(&low, i, now, &mut f);
        used[i..(i + n).min(low.len())].fill(true);
        i += n.max(1);
    }
    let nothing = |f: &Found| f.span.is_none() && f.clock.is_none() && f.date.is_none() && f.weekday.is_none() && f.part.is_none();
    if nothing(&f) && f.repeat == Repeat::Never {
        // "tea 4 min": a span without "in" counts only when nothing better was said.
        for i in 0..low.len() {
            if let Some((d, n)) = span(&low[i..]) {
                f.span = Some(d);
                used[i..i + n].fill(true);
                break;
            }
        }
    }
    let guessed = nothing(&f) && f.repeat == Repeat::Never;
    let when = if guessed { When::After(Duration::hours(1)) } else { decide(&f, now, h24) };
    Parsed { text: leftover(&words, &low, &used), when, repeat: f.repeat, guessed }
}

/// Tries every kind of phrase at word `i`; returns how many words it covered.
fn take(low: &[String], i: usize, now: NaiveDateTime, f: &mut Found) -> usize {
    let w = |k: usize| low.get(i + k).map_or("", |s| s.as_str());
    let rest = |k: usize| low.get(i + k..).unwrap_or(&[]);
    let lead = matches!(w(0), "at" | "on" | "by" | "in" | "after" | "@" | "this" | "next" | "every" | "each") as usize;

    if f.span.is_none() && matches!(w(0), "in" | "after") {
        if let Some((d, n)) = span(rest(1)) {
            f.span = Some(d);
            return n + 1;
        }
    }
    if f.repeat == Repeat::Never {
        let every = matches!(w(0), "every" | "each");
        let r = match (every, w(every as usize)) {
            (true, "day") | (false, "daily" | "everyday") => Some(Repeat::Daily),
            (true, "weekday" | "workday") | (false, "weekdays" | "workdays" | "mon-fri") => Some(Repeat::Weekdays),
            (true, "week") | (false, "weekly") => Some(Repeat::Weekly),
            (true, p) if part_of_day(p).is_some() => {
                f.part = part_of_day(p);
                Some(Repeat::Daily)
            }
            (true, d) if weekday(d, true).is_some() => {
                f.weekday = weekday(d, true).map(|d| (d, false));
                Some(Repeat::Weekly)
            }
            _ => None,
        };
        if let Some(r) = r {
            f.repeat = r;
            return 1 + every as usize;
        }
    }
    if f.clock.is_none() {
        if let Some((c, n)) = clock(rest(0), lead == 1 && matches!(w(0), "at" | "by" | "@")) {
            f.clock = Some(c);
            return n;
        }
    }
    if f.date.is_none() && f.weekday.is_none() {
        let day = match w(0) {
            "today" => Some(0),
            "tonight" => {
                f.part = Some(20);
                Some(0)
            }
            "tomorrow" | "tmr" | "tmrw" => Some(1),
            _ => None,
        };
        if let Some(d) = day {
            f.date = now.date().checked_add_days(Days::new(d));
            return 1 + follow_part(rest(1), f);
        }
        if let Some((d, n)) = date(rest((w(0) == "on") as usize), now.date()) {
            f.date = Some(d);
            return n + (w(0) == "on") as usize;
        }
        if let Some(d) = weekday(w(lead), lead == 1) {
            f.weekday = Some((d, w(0) == "next"));
            return lead + 1 + follow_part(rest(lead + 1), f);
        }
        if w(0) == "this" && part_of_day(w(1)).is_some() {
            f.date = Some(now.date());
            f.part = part_of_day(w(1));
            return 2;
        }
    }
    if f.part.is_none() && w(0) == "in" && w(1) == "the" {
        if let Some(p) = part_of_day(w(2)) {
            f.part = Some(p);
            return 3;
        }
    }
    0
}

fn follow_part(rest: &[String], f: &mut Found) -> usize {
    match rest.first().and_then(|w| part_of_day(w)) {
        Some(p) => {
            f.part = Some(p);
            1
        }
        None => 0,
    }
}
fn part_of_day(w: &str) -> Option<u32> {
    Some(match w {
        "morning" => 9,
        "afternoon" => 15,
        "evening" => 19,
        "night" => 21,
        _ => return None,
    })
}
/// `led`: a word such as "on" or "every" came before, so "sun" is the day and not the star.
fn weekday(w: &str, led: bool) -> Option<Weekday> {
    use Weekday::*;
    Some(match w {
        "monday" | "mon" => Mon,
        "tuesday" | "tue" | "tues" => Tue,
        "wednesday" | "wed" => Wed,
        "thursday" | "thu" | "thur" | "thurs" => Thu,
        "friday" | "fri" => Fri,
        "saturday" => Sat,
        "sunday" => Sun,
        "sat" if led => Sat,
        "sun" if led => Sun,
        _ => return None,
    })
}
fn month(w: &str) -> Option<u32> {
    const M: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    let i = M.iter().position(|m| *m == w || (w.len() == 3 && m.starts_with(w)))?;
    Some(i as u32 + 1)
}
/// "2026-12-24", "24 dec", "december 24th".
fn date(ws: &[String], today: NaiveDate) -> Option<(NaiveDate, usize)> {
    let first = ws.first()?;
    if let Ok(d) = NaiveDate::parse_from_str(first, "%Y-%m-%d") {
        return Some((d, 1));
    }
    let second = ws.get(1)?;
    let day = |w: &str| -> Option<u32> {
        let digits = w.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let tail = &w[digits.len()..];
        matches!(tail, "" | "st" | "nd" | "rd" | "th").then(|| digits.parse().ok()).flatten().filter(|d| (1..=31).contains(d))
    };
    let (d, m) = match (day(first), month(second)) {
        (Some(d), Some(m)) => (d, m),
        _ => (day(second)?, month(first)?),
    };
    let this = NaiveDate::from_ymd_opt(today.year(), m, d);
    let next = || (1..=8).find_map(|y| NaiveDate::from_ymd_opt(today.year() + y, m, d));
    Some((this.filter(|t| *t >= today).or_else(next)?, 2))
}

/// "9:30", "8am", "8 pm", "21h30", "at 9", "noon". `led`: the first word is "at" or similar.
fn clock(ws: &[String], led: bool) -> Option<(Clock, usize)> {
    let at = led as usize;
    let mut w = ws.get(at)?.as_str();
    if let Some(x) = w.strip_prefix('@') {
        w = x;
    }
    let led = led || ws[at].starts_with('@');
    match w {
        "noon" | "midday" => return Some((Clock { h: 12, m: 0, sure: true }, at + 1)),
        "midnight" => return Some((Clock { h: 0, m: 0, sure: true }, at + 1)),
        _ => {}
    }
    let mer = |s: &str| match s {
        "am" | "a.m" | "a" => Some(false),
        "pm" | "p.m" | "p" => Some(true),
        _ => None,
    };
    let split = w.find(|c: char| !(c.is_ascii_digit() || c == ':' || c == '.' || c == 'h')).unwrap_or(w.len());
    let (num, tail) = w.split_at(split);
    let (h, m, exact) = match num.split_once([':', '.', 'h']) {
        Some((h, m)) => {
            // "2h" and "3.5" are amounts, not times.
            let dotted = num.contains('.');
            if m.len() != 2 || (dotted && !led && mer(tail).is_none()) {
                return None;
            }
            (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?, true)
        }
        None => (num.parse::<u32>().ok()?, 0, false),
    };
    let next = ws.get(at + 1).map_or("", |s| s.as_str());
    let (pm, n) = match (mer(tail), tail) {
        (Some(p), _) => (Some(p), at + 1),
        // A lone "a" is an article: only "am"/"pm" may stand apart.
        (None, "") if next.len() > 1 && mer(next).is_some() => (mer(next), at + 2),
        (None, "") => (None, at + 1),
        _ => return None,
    };
    if m > 59 || (pm.is_none() && !exact && !led) {
        return None;
    }
    Some((
        match pm {
            Some(p) if (1..=12).contains(&h) => Clock { h: h % 12 + if p { 12 } else { 0 }, m, sure: true },
            Some(_) => return None,
            None if h < 24 => Clock { h, m, sure: h == 0 || h > 12 || num.starts_with('0') },
            None => return None,
        },
        n,
    ))
}

fn number(w: &str) -> Option<f64> {
    const N: [&str; 13] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
    match w {
        "a" | "an" => Some(1.),
        "fifteen" => Some(15.),
        "twenty" => Some(20.),
        "thirty" => Some(30.),
        "forty" => Some(40.),
        _ => N.iter().position(|n| *n == w).map(|i| i as f64).or_else(|| {
            w.starts_with(|c: char| c.is_ascii_digit()).then(|| w.replace(',', ".").parse().ok()).flatten()
        }),
    }
}
fn unit(w: &str) -> Option<f64> {
    Some(match w {
        "s" | "sec" | "secs" | "second" | "seconds" => 1.,
        "m" | "min" | "mins" | "minute" | "minutes" => 60.,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600.,
        "d" | "day" | "days" => 86400.,
        "w" | "week" | "weeks" => 604800.,
        _ => return None,
    })
}
/// "20 min", "1h30", "2h 15m", "half an hour", "an hour and a half", "1.5 hours".
fn span(ws: &[String]) -> Option<(Duration, usize)> {
    let w = |k: usize| ws.get(k).map_or("", |s| s.as_str());
    if w(0) == "half" && matches!(w(1), "a" | "an") {
        return Some((Duration::seconds((unit(w(2))? / 2.) as i64), 3));
    }
    let (mut secs, mut n, mut last) = (0., 0, 0.);
    loop {
        let and = (n > 0 && w(n) == "and") as usize;
        if and == 1 && w(n + 1) == "a" && w(n + 2) == "half" {
            secs += last / 2.;
            n += 3;
            break;
        }
        if let Some((s, l)) = glued(w(n + and)) {
            (secs, last) = (secs + s, l);
            n += 1 + and;
        } else if let (Some(x), Some(u)) = (number(w(n + and)), unit(w(n + and + 1))) {
            (secs, last) = (secs + x * u, u);
            n += 2 + and;
        } else {
            break;
        }
    }
    // Ten years is past anything meant seriously, and keeps the date arithmetic in range.
    (n > 0 && secs >= 1. && secs < 3.2e8).then(|| (Duration::seconds(secs.round() as i64), n))
}
/// "1h30", "90min", "2h15m": total seconds and the last unit.
fn glued(w: &str) -> Option<(f64, f64)> {
    if !w.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let (mut rest, mut total, mut last) = (w, 0., 0.);
    while !rest.is_empty() {
        let d = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
        let x: f64 = rest[..d].parse().ok()?;
        rest = &rest[d..];
        let l = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
        let u = match (&rest[..l], last) {
            // The "30" of "1h30".
            ("", 3600.) => 60.,
            ("", _) => return None,
            (u, _) => unit(u)?,
        };
        rest = &rest[l..];
        total += x * u;
        last = u;
    }
    Some((total, last))
}

fn decide(f: &Found, now: NaiveDateTime, h24: bool) -> When {
    let today = now.date();
    let mut date = f.date;
    if let Some(d) = f.span {
        // "in 2 days at 8am" names a day; "in 20 min" is exact.
        if f.clock.is_none() || d < Duration::days(1) {
            return When::After(d);
        }
        date = Some((now + d).date());
    }
    let evening = f.part.is_some_and(|p| p >= 15);
    let anchored = date.is_some() || f.weekday.is_some() || f.repeat != Repeat::Never;
    let mut time = match f.clock {
        Some(c) => {
            let pm = !c.sure && c.h < 12 && (evening || (!h24 && anchored && f.part.is_none() && c.h <= 6));
            at(if pm { c.h + 12 } else { c.h }, c.m)
        }
        None => at(f.part.unwrap_or(9), 0),
    };
    // "at 4" said at two in the afternoon: the next four o'clock of either kind.
    let flexible = f.clock.is_some_and(|c| !c.sure && c.h < 12) && f.part.is_none() && !h24;
    if flexible && date.is_none_or(|d| d == today) && f.weekday.is_none() && f.repeat == Repeat::Never {
        let later = time + Duration::hours(12);
        if today.and_time(time) <= now && today.and_time(later) > now {
            time = later;
        }
    }
    let next_day = |from: NaiveDate, ok: &dyn Fn(Weekday) -> bool| {
        (0..8)
            .filter_map(|i| from.checked_add_days(Days::new(i)))
            .find(|d| ok(d.weekday()) && d.and_time(time) > now)
            .unwrap_or(from)
    };
    let day = match (date, f.weekday) {
        (Some(d), _) if d == today && today.and_time(time) <= now => {
            if f.clock.is_none() {
                // "today" with nothing more precise, late in the day.
                return When::After(Duration::hours(1));
            }
            next_day(today, &|_| true)
        }
        (Some(d), _) => d,
        (None, Some((w, next))) => next_day(if next { today + Duration::days(1) } else { today }, &|d| d == w),
        (None, None) if f.repeat == Repeat::Weekdays => next_day(today, &|d| !matches!(d, Weekday::Sat | Weekday::Sun)),
        (None, None) => next_day(today, &|_| true),
    };
    When::At(day.and_time(time))
}
fn at(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h % 24, m % 60, 0).unwrap_or_default()
}

/// The words that were not about time, without the scaffolding around them.
fn leftover(words: &[&str], low: &[String], used: &[bool]) -> String {
    let mut keep: Vec<usize> = (0..words.len()).filter(|i| !used[*i]).collect();
    let starts = |keep: &[usize], p: &[&str]| keep.len() >= p.len() && p.iter().zip(keep).all(|(p, i)| *p == low[*i]);
    for p in [&["remind", "me"][..], &["reminder"], &["to"], &["that"]] {
        if starts(&keep, p) {
            keep.drain(..p.len());
        }
    }
    while keep.last().is_some_and(|i| matches!(low[*i].as_str(), "at" | "on" | "in" | "by" | "@" | "" | "and")) {
        keep.pop();
    }
    while keep.first().is_some_and(|i| matches!(low[*i].as_str(), "" | "and")) {
        keep.remove(0);
    }
    let s = keep.iter().map(|i| words[*i]).collect::<Vec<_>>().join(" ");
    let s = s.trim_matches([',', ' ', ';', ':', '-']);
    let mut c = s.chars();
    match c.next() {
        Some(a) => a.to_uppercase().chain(c).take(300).collect(),
        None => "Reminder".into(),
    }
}

/// "14:05" or "2:05 pm".
pub fn clock_text(t: NaiveDateTime, h24: bool) -> String {
    if h24 {
        return t.format("%H:%M").to_string();
    }
    let (pm, h) = t.hour12();
    format!("{h}:{:02} {}", t.minute(), if pm { "pm" } else { "am" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Europe::Paris;

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }
    /// Tuesday, mid-morning.
    const NOW: &str = "2026-12-22 10:15";
    #[track_caller]
    fn check(input: &str, text: &str, when: When, repeat: Repeat) {
        let p = parse(input, dt(NOW), false);
        assert_eq!((p.text.as_str(), &p.when, p.repeat, p.guessed), (text, &when, repeat, false), "{input}");
    }
    fn on(s: &str) -> When {
        When::At(dt(s))
    }
    fn mins(m: i64) -> When {
        When::After(Duration::minutes(m))
    }

    #[test]
    fn spans() {
        check("call mum in 20 min", "Call mum", mins(20), Repeat::Never);
        check("in 1h30", "Reminder", mins(90), Repeat::Never);
        check("in 1 hour 30 minutes stretch", "Stretch", mins(90), Repeat::Never);
        check("in an hour and a half check the oven", "Check the oven", mins(90), Repeat::Never);
        check("remind me to stand up in half an hour", "Stand up", mins(30), Repeat::Never);
        check("tea 4min", "Tea", mins(4), Repeat::Never);
        check("watch the 30 min video in 2 hours", "Watch the 30 min video", mins(120), Repeat::Never);
        check("In 2 days at 8am post the parcel", "Post the parcel", on("2026-12-24 08:00"), Repeat::Never);
    }
    #[test]
    fn clocks_and_days() {
        check("tomorrow 8am pay rent", "Pay rent", on("2026-12-23 08:00"), Repeat::Never);
        check("tomorrow morning gym", "Gym", on("2026-12-23 09:00"), Repeat::Never);
        check("lunch with Ana at noon", "Lunch with Ana", on("2026-12-22 12:00"), Repeat::Never);
        check("buy 2 milk at 18:45", "Buy 2 milk", on("2026-12-22 18:45"), Repeat::Never);
        check("choir friday 3pm", "Choir", on("2026-12-25 15:00"), Repeat::Never);
        check("choir next tuesday", "Choir", on("2026-12-29 09:00"), Repeat::Never);
        check("tonight at 9 film", "Film", on("2026-12-22 21:00"), Repeat::Never);
        check("wrap gifts 24 dec 6 pm", "Wrap gifts", on("2026-12-24 18:00"), Repeat::Never);
        check("taxes on march 3rd", "Taxes", on("2027-03-03 09:00"), Repeat::Never);
        check("walk in the sun at 9", "Walk in the sun", on("2026-12-22 21:00"), Repeat::Never);
        check("tomorrow at 3 call Bo", "Call Bo", on("2026-12-23 15:00"), Repeat::Never);
        check("call at 7am", "Call", on("2026-12-23 07:00"), Repeat::Never);
    }
    #[test]
    fn a_24_hour_reader_means_what_they_type() {
        assert_eq!(parse("backup at 3", dt(NOW), true).when, on("2026-12-23 03:00"));
        assert_eq!(parse("standup 9:30", dt(NOW), true).when, on("2026-12-23 09:30"));
    }
    #[test]
    fn repeats() {
        check("standup 9:30 weekdays", "Standup", on("2026-12-23 09:30"), Repeat::Weekdays);
        check("every day 22:00 vitamins", "Vitamins", on("2026-12-22 22:00"), Repeat::Daily);
        check("every monday 10am planning", "Planning", on("2026-12-28 10:00"), Repeat::Weekly);
        check("water plants every evening", "Water plants", on("2026-12-22 19:00"), Repeat::Daily);
        // Said on a Friday evening, the first one is on Monday.
        assert_eq!(parse("standup 9:30 weekdays", dt("2026-12-25 18:00"), false).when, on("2026-12-28 09:30"));
    }
    #[test]
    fn midnight_and_nonsense() {
        assert_eq!(parse("at 0:10 check server", dt("2026-12-31 23:55"), false).when, on("2027-01-01 00:10"));
        let p = parse("buy milk", dt(NOW), false);
        assert!(p.guessed && p.text == "Buy milk");
        for junk in ["", "   ", "at", "in", "every", "at 99", "in 99999999999999999999 days", "31 feb x", "🎂🎂 @", "25:99", "9:3é"] {
            let p = parse(junk, dt(NOW), false);
            assert!(!p.text.is_empty(), "{junk:?}");
        }
    }
    #[test]
    fn repeats_across_dst_keep_the_wall_clock() {
        // Paris: clocks went forward at 02:00 on 29 March 2026 and back at 03:00 on 25 October.
        let n = next_after(dt("2026-03-28 08:00"), Repeat::Daily, dt("2026-03-28 08:01")).unwrap();
        assert_eq!(n, dt("2026-03-29 08:00"));
        assert_eq!(resolve(&Paris, n).to_rfc3339(), "2026-03-29T08:00:00+02:00");
        assert_eq!(resolve(&Paris, dt("2026-03-29 02:30")).to_rfc3339(), "2026-03-29T03:00:00+02:00");
        assert_eq!(resolve(&Paris, dt("2026-10-25 02:30")).to_rfc3339(), "2026-10-25T02:30:00+02:00");
    }
    #[test]
    fn missed_repeats_skip_to_the_next_one() {
        assert_eq!(next_after(dt("2026-12-01 09:30"), Repeat::Weekdays, dt("2026-12-25 18:00")), Some(dt("2026-12-28 09:30")));
        assert_eq!(next_after(dt("2026-12-01 09:30"), Repeat::Weekly, dt("2026-12-22 09:30")), Some(dt("2026-12-29 09:30")));
        // Done before it was due still moves on.
        assert_eq!(next_after(dt("2026-12-23 09:30"), Repeat::Daily, dt("2026-12-22 09:30")), Some(dt("2026-12-24 09:30")));
        assert_eq!(next_after(dt("2026-12-01 09:30"), Repeat::Never, dt("2026-12-22 09:30")), None);
    }
}
