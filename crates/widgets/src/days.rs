use crate::util::*;
use crate::{tile::Hit, Tile};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, Timelike};
use toplark_gfx::*;
use toplark_model::*;

/// "2027-01-01", "2027-01-01 18:30" or with a T, then an optional name.
fn parse_countdown(s: &str) -> Option<(NaiveDateTime, bool, String)> {
    let s = s.trim();
    let day = NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()?;
    let rest = s[10..].trim_start_matches(['T', ' ']);
    let word = rest.split_whitespace().next().unwrap_or("");
    let time = ["%H:%M:%S", "%H:%M"].iter().find_map(|f| chrono::NaiveTime::parse_from_str(word, f).ok());
    let name = if time.is_some() { rest[word.len()..].trim() } else { rest.trim() };
    Some((day.and_time(time.unwrap_or_default()), time.is_some(), name.to_string()))
}

/// Big figure, its unit, and whether it changes every second.
fn remaining(to: NaiveDateTime, timed: bool, now: NaiveDateTime) -> (String, &'static str, bool) {
    if !timed {
        return match (to.date() - now.date()).num_days() {
            0 => ("Today".into(), "", false),
            1 => ("1".into(), "day to go", false),
            d @ 2.. => (d.to_string(), "days to go", false),
            -1 => ("1".into(), "day ago", false),
            d => ((-d).to_string(), "days ago", false),
        };
    }
    let left = to - now;
    let s = left.num_seconds();
    match s {
        ..0 if s > -86400 => ("Now".into(), "", false),
        ..0 => ((-left.num_days()).to_string(), if left.num_days() == -1 { "day ago" } else { "days ago" }, false),
        0..86400 => (format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60), "to go", true),
        _ => {
            let (d, h) = (s / 86400, s / 3600 % 24);
            (format!("{d}d {h}h"), "to go", false)
        }
    }
}

impl Tile {
    pub(crate) fn countdown_tick(&self) -> Redraw {
        match parse_countdown(&self.cfg.text) {
            Some((to, timed, _)) if remaining(to, timed, Local::now().naive_local()).2 => until_second(),
            Some(_) => until_minute(),
            None => Redraw::Idle,
        }
    }
    pub(crate) fn countdown(&mut self, c: &mut Canvas, r: Rect, k: &Ink) {
        let Some((to, timed, name)) = parse_countdown(&self.cfg.text) else {
            return empty(c, r, Icon::Hourglass, "No date yet", "Set a date in Settings", k);
        };
        let b = r.inset(pad(r));
        let now = Local::now().naive_local();
        let (big, unit, _) = remaining(to, timed, now);
        let date = to.format(if timed { "%-d %b, %H:%M" } else { "%-d %B %Y" }).to_string();
        let tall = r.h > 130.;
        let (title, note) = if name.is_empty() { (date.as_str(), String::new()) } else { (name.as_str(), to.format("%-d %b").to_string()) };
        let area = if tall { heading(c, b, title, &note, k) } else { b };
        let foot = 7.;
        let size = ((area.h - foot) * if tall { 0.7 } else { 0.62 }).clamp(24., 90.);
        let st = fit(&big, display(size, k.text), area.w * 0.7);
        let base = area.y + (area.h - foot) / 2. + st.size * if tall { 0.32 } else { 0.28 };
        let w = on_line(c, &big, area.x, base, st);
        let x = area.x + w + 10.;
        let room = area.right() - x;
        if tall {
            on_line(c, unit, x, base, fit(unit, label(19., k.dim), room));
        } else {
            c.text_in(title, rect(x, base - 36., room, 18.), &fit(title, label(15., k.text), room));
            let line = if note.is_empty() { unit.to_string() } else { format!("{unit}, {note}").trim_start_matches(", ").to_string() };
            c.text_in(&line, rect(x, base - 15., room, 16.), &ui(12., k.dim));
        }
        // Thirty cells for the last thirty days, or one for each hour of the last day.
        let left = (to - now).num_minutes().max(0) as f32 / 1440.;
        let (n, t) = if left < 1. { (24, 1. - left) } else { (30, 1. - left / 30.) };
        cells(c, rect(area.x, b.bottom() - 5., area.w, 5.), n, t, k.text.fade(0.16), k.accent);
    }

    pub(crate) fn day_progress(&mut self, c: &mut Canvas, r: Rect, k: &Ink) {
        let n = Local::now();
        let b = r.inset(pad(r));
        let day = n.num_seconds_from_midnight() as f32 / 86400.;
        let len = |y: i32| if NaiveDate::from_ymd_opt(y, 2, 29).is_some() { 366. } else { 365. };
        let year = (n.ordinal0() as f32 + day) / len(n.year());
        let month_len = days_in(n.year(), n.month()) as f32;
        let month = (n.day0() as f32 + day) / month_len;
        let week = (n.weekday().num_days_from_monday() as f32 + day) / 7.;
        // Each line has as many cells as the thing has parts: hours, days, months.
        let mut rows = vec![("Today".to_string(), day, 24, format!("hour {}", n.hour() + 1)), (n.year().to_string(), year, 12, format!("day {}", n.ordinal()))];
        if r.h > 150. {
            rows.insert(1, ("This week".into(), week, 7, n.format("%A").to_string()));
            rows.insert(2, (n.format("%B").to_string(), month, month_len as usize, format!("day {}", n.day())));
        }
        let step = b.h / rows.len() as f32;
        for (i, (name, v, parts, note)) in rows.iter().enumerate() {
            let cell = rect(b.x, b.y + i as f32 * step + (step - 27.) / 2., b.w, 27.);
            c.text_mid(name, rect(cell.x, cell.y - 1., cell.w, 17.), &label(14., k.text));
            c.text_mid(note, rect(cell.x, cell.y - 1., cell.w, 17.), &ui(11.5, k.dim).right());
            cells(c, rect(cell.x, cell.y + 19., cell.w, 7.), *parts, *v, k.text.fade(0.16), if i == 0 { k.accent } else { k.text.fade(0.62) });
        }
    }

    pub(crate) fn calendar(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let now = Local::now();
        let today = now.date_naive();
        let mut events: Vec<&CalendarEvent> = cx.state.events.iter().filter(|e| e.end > now).collect();
        events.sort_by_key(|e| e.start);
        let b = r.inset(pad(r));
        if r.h < 170. {
            return self.agenda(c, b, &events, now, cx, k);
        }
        let side = r.w > r.h * 1.5;
        let grid_w = if side { (b.w * 0.52).min(b.h * 1.15) } else { b.w };
        let grid_h = if side { b.h } else { b.h.min(grid_w * 0.9) };
        let grid = rect(b.x, b.y, grid_w, grid_h);
        let shown = shift_month(today, self.month);
        let title = if self.month == 0 { shown.format("%B").to_string() } else { shown.format("%B %Y").to_string() };
        c.text_mid(&title, rect(grid.x, grid.y - 5., grid.w - 60., 24.), &label(18., k.text));
        rule(c, grid.x, grid.y + 22., grid.w, k);
        for (hit, icon, x) in [(Hit::PrevMonth, Icon::ChevronLeft, 50.), (Hit::NextMonth, Icon::ChevronRight, 24.)] {
            let q = rect(grid.right() - x, grid.y - 3., 24., 24.);
            toplark_ui::icon_button(c, q, icon, 15., k.dim, self.hover.value(&hit), cx.theme);
            self.hits.add(q, hit);
        }
        if self.month != 0 {
            self.hits.add(rect(grid.x, grid.y - 3., grid.w - 60., 24.), Hit::ThisMonth);
        }
        let cw = grid.w / 7.;
        let first = shown.with_day(1).unwrap_or(shown);
        let lead = first.weekday().num_days_from_monday() as i64;
        let n = days_in(shown.year(), shown.month()) as i64;
        let weeks = (lead + n + 6) / 7;
        let top = grid.y + 28.;
        for (i, d) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].iter().enumerate() {
            c.text_mid(d, rect(grid.x + i as f32 * cw, top, cw, 16.), &ui(10., k.dim).center());
        }
        let ch = ((grid.bottom() - top - 18.) / weeks as f32).min(34.);
        for i in 0..weeks * 7 {
            let d = first + Duration::days(i - lead);
            let cell = rect(grid.x + (i % 7) as f32 * cw, top + 18. + (i / 7) as f32 * ch, cw, ch);
            let out = d.month() != shown.month();
            let col = if out { k.faint.fade(0.55) } else if d == today { if c.soft() { on(k.accent) } else { k.accent } } else if i % 7 > 4 { k.dim } else { k.text };
            // Past days are struck through, as on a wall calendar.
            if d < today && !out && !c.soft() {
                let q = cell.centered(cw * 0.5, 1.);
                c.line(pt(q.x, q.y + 3.5), pt(q.right(), q.y - 3.5), 1., k.text.fade(0.28));
            }
            if d == today {
                if c.soft() {
                    c.fill_circle(cell.center(), (cw.min(ch) / 2. - 0.5).min(14.), k.accent);
                } else {
                    c.stroke_rrect(cell.centered((cw - 3.).min(30.), (ch - 2.).min(26.)), 3., 1.6, k.accent);
                }
            }
            let st = if d == today { display(14., col) } else { ui(12., col) };
            c.text_mid(&d.day().to_string(), cell, &st.center());
            if !out && cx.state.events.iter().any(|e| e.start.date_naive() <= d && e.end.date_naive() >= d && !(e.all_day && e.end.date_naive() == d && e.start.date_naive() != d)) {
                c.fill_rect(rect(cell.center().x - 5., cell.center().y + 8., 10., 1.5), if d == today && c.soft() { on(k.accent) } else { k.accent });
            }
        }
        let list = if side { rect(grid.right() + 18., b.y - 3., b.right() - grid.right() - 18., b.h + 3.) } else { rect(b.x + 4., top + 18. + weeks as f32 * ch + 8., b.w - 8., b.bottom() - top - 18. - weeks as f32 * ch - 8.) };
        if !side && list.h > 24. {
            c.fill_rect(rect(list.x, list.y - 5., list.w, 1.), k.text.fade(0.1));
        }
        self.event_rows(c, list, &events, now, cx, k);
    }

    /// Small card: today's number, and what comes next.
    fn agenda(&mut self, c: &mut Canvas, b: Rect, events: &[&CalendarEvent], now: DateTime<Local>, cx: &Cx, k: &Ink) {
        let num = now.day().to_string();
        let st = display((b.h * 0.8).min(54.), k.text);
        let w = measure("28", &st);
        let base = b.center().y + st.size * 0.33;
        on_line(c, &num, b.x + (w - measure(&num, &st)) / 2., base, st);
        c.fill_rect(rect(b.x + w + 10., b.y, 1., b.h), k.text.fade(0.24));
        let list = rect(b.x + w + 21., b.y - 2., b.w - w - 21., b.h + 4.);
        if events.is_empty() {
            c.text_in(&now.format("%A").to_string(), rect(list.x, b.center().y - 20., list.w, 20.), &label(15., k.accent));
            return self.event_rows(c, rect(list.x, b.center().y - 6., list.w, 32.), events, now, cx, k);
        }
        self.event_rows(c, list, events, now, cx, k);
    }

    fn event_rows(&self, c: &mut Canvas, r: Rect, events: &[&CalendarEvent], now: DateTime<Local>, cx: &Cx, k: &Ink) {
        const ROW: f32 = 36.;
        let n = ((r.h / ROW + 0.12) as usize).min(events.len());
        if events.is_empty() && r.h > 16. {
            let s = if cx.config.calendars.is_empty() { "Add a calendar in Settings" } else { "Nothing coming up" };
            c.text_mid(s, rect(r.x, r.y, r.w, r.h.min(34.)), &ui(12.5, k.faint));
        }
        let off = if r.h < 90. { (r.h - n as f32 * ROW).max(0.) / 2. } else { 0. };
        for (i, e) in events[..n].iter().enumerate() {
            let y = r.y + off + i as f32 * ROW;
            let x = r.x;
            if i > 0 {
                c.fill_rect(rect(r.x, y, r.w, 1.), k.text.fade(0.12));
            }
            c.text_in(&e.title, rect(x, y + 3., r.right() - x, 17.), &ui(13., k.text).medium());
            let day = (e.start.date_naive() - now.date_naive()).num_days();
            let when = match day {
                ..=0 => String::new(),
                1 => "Tomorrow ".into(),
                2..=6 => e.start.format("%A ").to_string(),
                _ => e.start.format("%-d %b ").to_string(),
            };
            let t = if e.all_day { if day <= 0 { "All day".into() } else { String::new() } } else { time_text(e.start.hour(), e.start.minute(), cx.config) };
            let mut s = format!("{when}{t}");
            if !e.location.is_empty() {
                s = format!("{}, {}", s.trim_end(), e.location);
            }
            c.text_in(&s, rect(x, y + 19., r.right() - x, 15.), &ui(11.5, if i == 0 { k.accent } else { k.dim }));
        }
    }
}
fn days_in(y: i32, m: u32) -> u32 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    NaiveDate::from_ymd_opt(ny, nm, 1).and_then(|d| d.pred_opt()).map_or(30, |d| d.day())
}
/// First of the month `by` months away.
fn shift_month(d: NaiveDate, by: i32) -> NaiveDate {
    let m = d.year() * 12 + d.month0() as i32 + by;
    if by == 0 { d } else { NaiveDate::from_ymd_opt(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1).unwrap_or(d) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }
    #[test]
    fn countdown_text() {
        let now = d("2026-12-22 17:00");
        let go = |s: &str| parse_countdown(s).map(|(t, timed, n)| (remaining(t, timed, now).0, n));
        assert_eq!(go("2027-01-01 New Year"), Some(("10".into(), "New Year".into())));
        assert_eq!(go("2026-12-22"), Some(("Today".into(), "".into())));
        assert_eq!(go("2026-12-23T01:30 Launch day"), Some(("8:30:00".into(), "Launch day".into())));
        assert_eq!(go("2026-12-25 18:00"), Some(("3d 1h".into(), "".into())));
        assert_eq!(go("2026-12-20"), Some(("2".into(), "".into())));
        assert_eq!(go("soon"), None);
        assert_eq!(go("2026-13-01"), None);
        assert_eq!(go("ééééééééé"), None);
    }
    #[test]
    fn months() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(shift_month(d(2026, 12, 31), 1), d(2027, 1, 1));
        assert_eq!(shift_month(d(2026, 1, 31), -1), d(2025, 12, 1));
        assert_eq!((days_in(2024, 2), days_in(2026, 12)), (29, 31));
    }
}
