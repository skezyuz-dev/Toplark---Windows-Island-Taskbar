use crate::util::*;
use crate::Tile;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDateTime, Timelike, Utc};
use std::f32::consts::{PI, TAU};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::fmt;

/// What every day clock style shows.
struct Now {
    day: String,
    time: String,
    ap: &'static str,
    t: DateTime<Local>,
}
fn now(cfg: &Config) -> Now {
    let t = Local::now();
    let (time, ap) = fmt::time_parts(t.hour(), t.minute(), cfg.clock_24h);
    Now { day: t.format("%A").to_string(), time, ap, t }
}
fn day_share(h: u32, m: u32) -> f32 {
    (h * 60 + m) as f32 / 1440.
}

impl Tile {
    pub(crate) fn day_clock(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let n = now(cx.config);
        match self.cfg.style {
            DayClockStyle::Almanac => almanac(c, r, &n, k),
            DayClockStyle::Ribbon => ribbon(c, r, &n, k),
            DayClockStyle::Minimal => minimal(c, r, &n, k),
            DayClockStyle::Mono => mono(c, r, &n, k),
            DayClockStyle::Stacked => stacked(c, r, &n, k),
            DayClockStyle::Spoken => crate::layouts::spoken(c, r, &n.t, k),
            DayClockStyle::Blocks => crate::layouts::blocks(c, r, &n.time, n.ap, &n.t, k),
        }
    }

    pub(crate) fn analog(&mut self, c: &mut Canvas, r: Rect, k: &Ink) {
        if self.cfg.layout > 0 {
            return crate::layouts::analog(c, r, self.cfg.layout, k);
        }
        let n = Local::now();
        let wide = r.w > r.h * 1.5;
        let p = if self.on_wallpaper { 2. } else { pad(r) * 0.7 };
        let d = (r.h - 2. * p).min(r.w - 2. * p);
        let face = if wide { rect(r.right() - p - d, r.y + (r.h - d) / 2., d, d) } else { r.centered(d, d) };
        dial(c, face, &n, k, self.on_wallpaper);
        if wide {
            let x = r.x + pad(r);
            let w = face.x - x - 10.;
            let big = (r.h * 0.24).clamp(15., 30.);
            let day = n.format("%A").to_string();
            c.text_in(&day, rect(x, r.center().y - big * 1.25, w, big * 1.3), &fit(&day, label(big, k.text), w));
            c.text_in(&n.format("%-d %B").to_string(), rect(x, r.center().y + 3., w, big), &ui(big * 0.62, k.dim));
        }
    }

    /// Every place as a day laid out flat: night is hatched, and a pin stands at its hour.
    pub(crate) fn world(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        if self.cfg.layout == 1 {
            return crate::layouts::world_dials(c, r, cx, k);
        }
        let n = Local::now();
        let b = r.inset(pad(r));
        let clocks = &cx.config.world_clocks;
        let area = if r.h > 130. { heading(c, b, "World clock", &n.format("%a %-d %b").to_string(), k) } else { b };
        let mut rows = vec![("Here", n.naive_local())];
        rows.extend(clocks.iter().map(|w| (w.label.as_str(), Utc::now().naive_utc() + Duration::minutes(w.offset_min.clamp(-1440, 1440) as i64))));
        let min = if r.h < 88. { 20. } else { 24. };
        let fits = ((area.h + 4.) / min).floor().clamp(1., rows.len() as f32) as usize;
        let row = ((area.h + 4.) / fits as f32).min(34.);
        let y0 = if r.h > 130. { area.y - 2. } else { b.center().y - row * fits as f32 / 2. };
        let names = (area.w * 0.3).min(96.);
        let st = display(if row > 28. { 17. } else { 14.5 }, k.text);
        let times: Vec<String> = rows[..fits].iter().map(|x| world_time(x.1, n.naive_local(), cx.config)).collect();
        let tw = times.iter().map(|t| measure(t, &st)).fold(0., f32::max);
        for (i, (name, t)) in rows[..fits].iter().enumerate() {
            let line = rect(area.x, y0 + i as f32 * row, area.w, row);
            let col = if i == 0 { k.accent } else { k.text };
            c.text_mid(name, rect(line.x, line.y, names - 6., line.h), &ui(12.5, if i == 0 { k.accent } else { k.dim }).medium());
            c.text_mid(&times[i], line, &st.color(k.text).right());
            let strip = rect(line.x + names, line.center().y - 4., line.w - names - tw - 12., 8.);
            if strip.w > 30. {
                day_strip(c, strip, day_share(t.hour(), t.minute()), (0.25, 0.75), col, k);
            }
        }
        if clocks.is_empty() && area.h > row + 18. {
            c.text_in("Add cities in Settings", rect(b.x, b.bottom() - 16., b.w, 16.), &ui(12., k.faint));
        }
    }
}

/// A day from midnight to midnight: strokes for the dark hours, a bar for daylight, a pin at `t`.
pub(crate) fn day_strip(c: &mut Canvas, r: Rect, t: f32, light: (f32, f32), pin: Color, k: &Ink) {
    let (a, b) = (light.0.clamp(0., 1.), light.1.clamp(0., 1.));
    c.fill_rect(rect(r.x + r.w * a, r.y + r.h * 0.25, r.w * (b - a).max(0.), r.h * 0.5), k.text.fade(0.24));
    let step = (r.w / 48.).max(3.);
    let mut x = r.x;
    while x < r.right() {
        let s = (x - r.x) / r.w;
        if s < a || s > b {
            c.fill_rect(rect(x, r.y + r.h * 0.25, 1., r.h * 0.5), k.text.fade(0.24));
        }
        x += step;
    }
    let x = r.x + r.w * t.clamp(0., 1.);
    c.fill_rrect(rect(x - 1.5, r.y - r.h * 0.2, 3., r.h * 1.4), 1., pin);
}

/// "2:32 PM", with "+1" or "-1" when it is another day there.
fn world_time(there: NaiveDateTime, here: NaiveDateTime, cfg: &Config) -> String {
    let t = time_text(there.hour(), there.minute(), cfg);
    match (there.date() - here.date()).num_days() {
        0 => t,
        d => format!("{t} {d:+}"),
    }
}

/// A page from an almanac: the day of the month as the great figure, the rest set beside it.
fn almanac(c: &mut Canvas, r: Rect, n: &Now, k: &Ink) {
    let p = if r.h < 120. { pad(r) } else { 8. };
    let b = r.inset(p);
    let h = b.h.min(b.w * 0.36);
    let num = n.t.day().to_string();
    let st = display(h * 1.12, k.text).spacing(-0.03);
    // Always as wide as two figures, so nothing shifts through the month.
    let w = measure("28", &st);
    let base = r.center().y + h * 0.4;
    let nw = measure(&num, &st);
    on_line(c, &num, b.x + (w - nw), base, st);
    let x = b.x + w + h * 0.16;
    c.fill_rect(rect(x, r.center().y - h * 0.42, 1., h * 0.84), k.text.fade(0.4));
    let x = x + h * 0.16;
    let room = b.right() - x;
    let day = label(h * 0.34, k.accent);
    on_line(c, &n.day, x, r.center().y - h * 0.16, fit(&n.day, day, room));
    let month = format!("{} {}, week {}", n.t.format("%B"), n.t.year(), n.t.iso_week().week());
    let small = ui((h * 0.125).max(9.5), k.dim).medium();
    on_line(c, &month, x, r.center().y + h * 0.07, fit(&month, small, room));
    let tw = on_line(c, &n.time, x, base, display(h * 0.32, k.text));
    on_line(c, n.ap, x + tw + h * 0.05, base, label((h * 0.18).max(9.), k.dim));
}

/// The whole day as a ruler, with the time standing on it at the present hour.
fn ribbon(c: &mut Canvas, r: Rect, n: &Now, k: &Ink) {
    let b = r.inset(if r.h < 120. { pad(r) } else { 8. });
    let h = b.h;
    let share = n.t.num_seconds_from_midnight() as f32 / 86400.;
    let y = b.bottom() - h * 0.2;
    let wide = b.w > 260.;
    for i in 0..=96 {
        if !wide && i % 4 != 0 {
            continue;
        }
        let x = b.x + b.w * i as f32 / 96.;
        let big = i % 24 == 0;
        let len = if big { 0.13 } else if i % 4 == 0 { 0.08 } else { 0.045 } * h;
        let past = i as f32 / 96. <= share;
        c.fill_rect(rect(x - 0.6, y - len, 1.2, len), if past { k.accent } else { k.text.fade(0.4) });
    }
    for (i, s) in ["midnight", "6", "noon", "18", "midnight"].iter().enumerate() {
        let st = ui((h * 0.085).clamp(9., 13.), k.dim);
        let x = b.x + b.w * i as f32 / 4.;
        let w = measure(s, &st);
        c.text(s, (x - w / 2.).clamp(b.x, (b.right() - w).max(b.x)), y + h * 0.04, &st);
    }
    let st = display(h * 0.46, k.text);
    let ap = label(h * 0.17, k.dim);
    let tw = measure(&n.time, &st) + if n.ap.is_empty() { 0. } else { measure(n.ap, &ap) + h * 0.05 };
    let at = b.x + b.w * share;
    let x = (at - tw / 2.).clamp(b.x, (b.right() - tw).max(b.x));
    let base = y - h * 0.26;
    let w = on_line(c, &n.time, x, base, st);
    on_line(c, n.ap, x + w + h * 0.05, base, ap);
    c.fill_rect(rect(at - 1., y - h * 0.2, 2., h * 0.2), k.accent);
    // The date goes to whichever side the time is not on.
    let date = n.t.format("%A, %-d %b").to_string();
    let ds = label((h * 0.125).max(11.), k.dim);
    let left = x - b.x > b.right() - x - tw;
    let room = if left { x - b.x } else { b.right() - x - tw } - 14.;
    if room > 60. {
        let q = rect(if left { b.x } else { b.right() - room }, base - ds.size * 1.05, room, ds.size * 1.3);
        let ds = fit(&date, ds, room);
        c.text_in(&date, q, &if left { ds } else { ds.right() });
    }
}

/// Time and date on one line's two ends, a rule under both.
fn minimal(c: &mut Canvas, r: Rect, n: &Now, k: &Ink) {
    let b = r.inset(if r.h < 120. { pad(r) } else { 8. });
    let big = (b.h * 0.62).min(b.w * 0.3);
    let base = r.center().y + big * 0.3;
    let w = on_line(c, &n.time, b.x, base, ui(big, k.text).medium().spacing(-0.04));
    let x = b.x + w + big * 0.16;
    let s = (big * 0.24).max(10.);
    let room = b.right() - x;
    let (top, low) = (n.t.format("%a").to_string(), n.t.format("%-d %b").to_string());
    if !n.ap.is_empty() {
        on_line(c, n.ap, x, base - s * 2.1, ui(s * 0.8, k.dim).medium());
    }
    on_line(c, &top, x, base - s * 1.05, fit(&top, label(s * 1.1, k.accent), room));
    on_line(c, &low, x, base, fit(&low, ui(s, k.text).medium(), room));
    c.fill_rect(rect(b.x, base + big * 0.16, b.w, 1.), k.text.fade(0.35));
}

fn mono(c: &mut Canvas, r: Rect, n: &Now, k: &Ink) {
    let big = (r.h * 0.44).min(r.w * 0.18);
    let small = (big * 0.28).max(10.5);
    let mx = pad(r).max(r.w * 0.05);
    let y = r.center().y - (big + small * 2.2) / 2.;
    let time = format!("{:0>5}", n.time);
    let st = fit(&time, ui(big, k.text).mono().bold().leading(1.), r.w - 2. * mx);
    // The first line reads like a label, the time like its value.
    let line = format!("{} {:03}/{}", n.t.format("%a").to_string().to_lowercase(), n.t.ordinal(), if chrono::NaiveDate::from_ymd_opt(n.t.year(), 2, 29).is_some() { 366 } else { 365 });
    let b = rect(r.x + mx, y, r.w - 2. * mx, small * 1.4);
    c.text_in(&line, b, &fit(&line, ui(small, k.accent).mono(), b.w));
    let w = c.text(&time, r.x + mx, y + small * 1.5, &st).w;
    let x = r.x + mx + w + big * 0.25;
    // Minutes of this hour as a six by ten block.
    let cell = (big * 0.88 / 6.).min((r.right() - mx - x) / 10.);
    if cell > 3. {
        for i in 0..60u32 {
            let q = rect(x + (i % 10) as f32 * cell, y + small * 1.55 + (i / 10) as f32 * cell, cell - 1.6, cell - 1.6);
            c.fill_rect(q, if i < n.t.minute() { k.accent } else { k.text.fade(0.2) });
        }
    }
}

/// Hours over minutes in large type, the words running down the side.
fn stacked(c: &mut Canvas, r: Rect, n: &Now, k: &Ink) {
    let (hh, mm) = n.time.split_once(':').unwrap_or((&n.time, ""));
    let hh = format!("{hh:0>2}");
    if r.h < 120. {
        let b = r.inset(pad(r));
        let big = b.h * 0.82;
        let base = r.center().y + big * 0.32;
        let w = on_line(c, &hh, b.x, base, display(big, k.text));
        let w2 = on_line(c, mm, b.x + w + 8., base, label(big, k.accent));
        let x = b.x + w + w2 + 22.;
        let w = b.right() - x;
        c.text_in(&n.day, rect(x, r.center().y - 18., w, 17.), &fit(&n.day, label(14., k.text), w));
        c.text_in(&n.t.format("%-d %b").to_string(), rect(x, r.center().y + 1., w, 16.), &ui(12., k.dim));
        return;
    }
    let big = (r.h * 0.5).min(r.w * 0.44);
    let x = r.x + r.w * 0.06;
    let mid = r.center().y;
    let w = on_line(c, &hh, x, mid - big * 0.06, display(big, k.text)).max(measure(mm, &label(big, k.text)));
    on_line(c, mm, x, mid + big * 0.76, label(big, k.accent));
    let x = x + w + big * 0.2;
    c.fill_rect(rect(x, mid - big * 0.68, 1., big * 1.44), k.text.fade(0.35));
    let x = x + big * 0.12;
    let w = r.right() - x - 4.;
    let small = big * 0.17;
    let words = [n.day.clone(), n.t.format("%-d %B").to_string(), n.t.year().to_string(), n.ap.to_string()];
    for (i, s) in words.iter().enumerate() {
        let st = if i == 0 { label(small * 1.15, k.text) } else { ui(small, k.dim).medium() };
        c.text_in(s, rect(x, mid - big * 0.7 + i as f32 * small * 1.5, w, small * 1.5), &fit(s, st, w));
    }
}

/// The rim counts the minutes, a leaf points at the hour, and a dot runs the seconds.
fn dial(c: &mut Canvas, f: Rect, n: &DateTime<Local>, k: &Ink, wallpaper: bool) {
    let o = f.center();
    let r = f.w / 2.;
    if wallpaper {
        c.fill_circle(o, r, Color::hex(0x100e0d).alpha(0.55));
    }
    let at = |turn: f32, d: f32| pt(o.x + (turn * TAU - PI / 2.).cos() * r * d, o.y + (turn * TAU - PI / 2.).sin() * r * d);
    let (h, m, s) = (n.hour() as f32, n.minute(), n.second() as f32);
    for i in 0..60u32 {
        let five = i % 5 == 0;
        if !five && r < 34. {
            continue;
        }
        let t = i as f32 / 60.;
        let lit = i <= m;
        let col = if lit { k.accent } else { k.text.fade(if five { 0.45 } else { 0.22 }) };
        c.line(at(t, if five { 0.76 } else { 0.83 }), at(t, 0.92), (r * if five { 0.035 } else { 0.022 }).max(1.), col);
    }
    // The hour as a leaf: broad in the middle, a point at each end.
    let turn = (h % 12. + m as f32 / 60.) / 12.;
    let (tip, tail) = (at(turn, 0.64), at(turn + 0.5, 0.16));
    let (l, q) = (at(turn - 0.045, 0.32), at(turn + 0.045, 0.32));
    let leaf = PathBuilder::new().move_to(tail.x, tail.y).quad_to(l.x, l.y, tip.x, tip.y).quad_to(q.x, q.y, tail.x, tail.y).close().build();
    c.fill_path(&leaf, k.text);
    c.fill_circle(o, r * 0.045, k.accent);
    if r > 60. {
        // The date keeps to the half the hour hand is not in.
        let low = (0.25..0.75).contains(&turn);
        let y = o.y + if low { -r * 0.5 } else { r * 0.3 };
        c.text_in(&n.format("%a %-d").to_string(), rect(o.x - r * 0.5, y, r, r * 0.22), &label(r * 0.15, k.dim).center());
    }
    if r > 40. {
        c.fill_circle(at(s / 60., 0.97), (r * 0.022).max(1.4), k.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    #[test]
    fn other_day_is_marked() {
        let d = |d, h| NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, 5, 0).unwrap();
        let cfg = Config { clock_24h: true, ..Default::default() };
        assert_eq!(world_time(d(23, 2), d(22, 17), &cfg), "02:05 +1");
        assert_eq!(world_time(d(22, 2), d(22, 17), &cfg), "02:05");
    }
}
