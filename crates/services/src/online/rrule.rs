//! The repeat rules calendars really contain: daily, weekly, monthly and yearly, with interval,
//! count, until, by-day, by-month-day, by-month and by-set-position.
use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, Weekday};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    freq: Freq,
    interval: u32,
    count: Option<u32>,
    pub until: Option<String>,
    /// Position (0 = every) and weekday.
    by_day: Vec<(i32, Weekday)>,
    by_month_day: Vec<i32>,
    by_month: Vec<u32>,
    by_set_pos: Vec<i32>,
    week_start: Weekday,
}

fn weekday(s: &str) -> Option<Weekday> {
    use Weekday::*;
    Some(match s {
        "MO" => Mon,
        "TU" => Tue,
        "WE" => Wed,
        "TH" => Thu,
        "FR" => Fri,
        "SA" => Sat,
        "SU" => Sun,
        _ => return None,
    })
}

impl Rule {
    /// `None` for hourly and other rules we do not follow; the event then shows once.
    pub fn parse(s: &str) -> Option<Rule> {
        let get = |k: &str| s.split(';').filter_map(|p| p.split_once('=')).find(|p| p.0.trim().eq_ignore_ascii_case(k)).map(|p| p.1.trim().to_uppercase());
        let list = |k: &str| get(k).map(|v| v.split(',').filter_map(|x| x.trim().parse::<i32>().ok()).collect::<Vec<_>>()).unwrap_or_default();
        Some(Rule {
            freq: match get("FREQ")?.as_str() {
                "DAILY" => Freq::Daily,
                "WEEKLY" => Freq::Weekly,
                "MONTHLY" => Freq::Monthly,
                "YEARLY" => Freq::Yearly,
                _ => return None,
            },
            interval: get("INTERVAL").and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 1000),
            count: get("COUNT").and_then(|v| v.parse().ok()),
            until: get("UNTIL"),
            by_day: get("BYDAY")
                .map(|v| {
                    v.split(',')
                        .filter_map(|d| {
                            let d = d.trim();
                            let (n, w) = d.split_at_checked(d.len().checked_sub(2)?)?;
                            Some((if n.is_empty() { 0 } else { n.parse().ok()? }, weekday(w)?))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            by_month_day: list("BYMONTHDAY"),
            by_month: list("BYMONTH").into_iter().filter_map(|m| u32::try_from(m).ok()).collect(),
            by_set_pos: list("BYSETPOS"),
            week_start: get("WKST").and_then(|w| weekday(&w)).unwrap_or(Weekday::Mon),
        })
    }

    /// Start times in `[from, to)`, by the wall clock of the event's own zone. `until` is inclusive.
    pub fn between(&self, start: NaiveDateTime, until: Option<NaiveDateTime>, from: NaiveDateTime, to: NaiveDateTime) -> Vec<NaiveDateTime> {
        let mut out = vec![];
        let mut seen = 0u32;
        // Without a count, everything before the window can be skipped over at once.
        let mut period = if self.count.is_none() { self.periods_before(start.date(), from.date()) } else { 0 };
        // Enough for a daily event since 1990; also ends rules that never match ("30 February").
        for _ in 0..15_000 {
            let Some(mut days) = self.days(start.date(), period) else { break };
            period += 1;
            days.retain(|d| *d >= start.date());
            for d in days {
                let t = d.and_time(start.time());
                if t >= to || until.is_some_and(|u| t > u) || self.count.is_some_and(|c| seen >= c) {
                    return out;
                }
                seen += 1;
                if t >= from {
                    out.push(t);
                }
            }
        }
        out
    }

    /// A period safely before `from`.
    fn periods_before(&self, start: NaiveDate, from: NaiveDate) -> u32 {
        let days = (from - start).num_days().max(0);
        let whole = match self.freq {
            Freq::Daily => days,
            Freq::Weekly => days / 7,
            Freq::Monthly => days / 31,
            Freq::Yearly => days / 366,
        };
        (whole / self.interval as i64).saturating_sub(1).max(0) as u32
    }

    /// The dates of the n-th day, week, month or year, in order. `None` past the calendar's end.
    fn days(&self, start: NaiveDate, n: u32) -> Option<Vec<NaiveDate>> {
        let step = n.checked_mul(self.interval)?;
        let mut v = match self.freq {
            Freq::Daily => vec![start.checked_add_days(Days::new(step as u64))?],
            Freq::Weekly => {
                let back = start.weekday().days_since(self.week_start);
                let first = start.checked_sub_days(Days::new(back as u64))?.checked_add_days(Days::new(step as u64 * 7))?;
                let on = |d: &NaiveDate| {
                    if self.by_day.is_empty() { d.weekday() == start.weekday() } else { self.by_day.iter().any(|b| b.1 == d.weekday()) }
                };
                (0..7).filter_map(|i| first.checked_add_days(Days::new(i))).filter(on).collect()
            }
            Freq::Monthly => {
                let m = start.year() as i64 * 12 + start.month0() as i64 + step as i64;
                self.month(start, i32::try_from(m / 12).ok().filter(|y| *y < 9000)?, (m % 12) as u32 + 1)
            }
            Freq::Yearly => {
                let year = start.year().checked_add(step as i32).filter(|y| *y < 9000)?;
                let months = if self.by_month.is_empty() { vec![start.month()] } else { self.by_month.clone() };
                months.into_iter().flat_map(|m| self.month(start, year, m)).collect()
            }
        };
        if !self.by_month.is_empty() {
            v.retain(|d| self.by_month.contains(&d.month()));
        }
        if self.freq == Freq::Daily && !self.by_day.is_empty() {
            v.retain(|d| self.by_day.iter().any(|b| b.1 == d.weekday()));
        }
        v.sort();
        v.dedup();
        if !self.by_set_pos.is_empty() {
            let len = v.len() as i32;
            let keep: Vec<i32> = self.by_set_pos.iter().map(|p| if *p < 0 { len + p } else { p - 1 }).collect();
            let mut i = -1;
            v.retain(|_| {
                i += 1;
                keep.contains(&i)
            });
        }
        Some(v)
    }

    fn month(&self, start: NaiveDate, year: i32, month: u32) -> Vec<NaiveDate> {
        let all: Vec<NaiveDate> = (1..=31).filter_map(|d| NaiveDate::from_ymd_opt(year, month, d)).collect();
        let len = all.len() as i32;
        if self.by_day.is_empty() && self.by_month_day.is_empty() {
            return all.into_iter().filter(|d| d.day() == start.day()).collect();
        }
        let day_ok = |d: &NaiveDate| {
            let n = d.day() as i32;
            self.by_month_day.is_empty() || self.by_month_day.iter().any(|m| *m == n || (*m < 0 && len + 1 + m == n))
        };
        let week_ok = |d: &NaiveDate| {
            let n = d.day() as i32;
            self.by_day.is_empty()
                || self.by_day.iter().any(|(p, w)| {
                    *w == d.weekday() && (*p == 0 || (*p > 0 && (n - 1) / 7 + 1 == *p) || (*p < 0 && (len - n) / 7 + 1 == -*p))
                })
        };
        all.into_iter().filter(|d| day_ok(d) && week_ok(d)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> NaiveDateTime {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap().and_hms_opt(9, 0, 0).unwrap()
    }
    #[track_caller]
    fn check(rule: &str, start: &str, from: &str, to: &str, want: &[&str]) {
        let r = Rule::parse(rule).unwrap();
        let got: Vec<String> = r.between(d(start), None, d(from), d(to)).iter().map(|t| t.format("%m-%d").to_string()).collect();
        assert_eq!(got, want, "{rule}");
    }
    #[test]
    fn common_rules() {
        check("FREQ=DAILY;INTERVAL=3", "2026-01-01", "2026-12-20", "2026-12-28", &["12-21", "12-24", "12-27"]);
        check("FREQ=DAILY;COUNT=5", "2026-12-18", "2026-12-20", "2026-12-28", &["12-20", "12-21", "12-22"]);
        check("FREQ=WEEKLY;BYDAY=MO,WE,FR", "2026-12-16", "2026-12-10", "2026-12-24", &["12-16", "12-18", "12-21", "12-23"]);
        check("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU", "2020-01-07", "2026-12-15", "2027-01-10", &["12-15", "12-29"]);
        check("FREQ=MONTHLY;BYDAY=2TU", "2025-01-14", "2026-12-01", "2027-02-01", &["12-08", "01-12"]);
        check("FREQ=MONTHLY;BYDAY=-1FR", "2025-01-31", "2026-12-01", "2027-02-01", &["12-25", "01-29"]);
        check("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", "2025-01-31", "2026-12-01", "2027-02-01", &["12-31", "01-29"]);
        check("FREQ=MONTHLY", "2026-01-31", "2026-02-01", "2026-06-01", &["03-31", "05-31"]);
        check("FREQ=MONTHLY;BYMONTHDAY=-1", "2026-01-31", "2026-02-01", "2026-04-02", &["02-28", "03-31"]);
        check("FREQ=YEARLY", "1990-12-24", "2026-12-20", "2028-01-01", &["12-24", "12-24"]);
        check("FREQ=MONTHLY;BYMONTHDAY=30;BYMONTH=2", "2020-01-01", "2026-01-01", "2027-01-01", &[]);
    }
    #[test]
    fn refuses_what_it_does_not_know() {
        for s in ["", "FREQ=HOURLY", "BYDAY=MO", "garbage;;=;"] {
            assert!(Rule::parse(s).is_none(), "{s}");
        }
        assert!(Rule::parse("FREQ=WEEKLY;BYDAY=é,X,99").unwrap().by_day.is_empty());
    }
}
