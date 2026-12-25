//! The other arrangements of a widget, for people who want the same facts told differently.
use crate::sky::*;
use crate::system::hue;
use crate::util::*;
use crate::{tile::Hit, Tile};
use chrono::{DateTime, Datelike, Duration, Local, Timelike, Utc};
use std::f32::consts::{PI, TAU};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::fmt;

/// Point at a turn (0 = up, clockwise) and distance from `o`.
fn polar(o: Point, turn: f32, d: f32) -> Point {
    let a = turn * TAU - PI / 2.;
    pt(o.x + a.cos() * d, o.y + a.sin() * d)
}
fn arc(o: Point, d: f32, a: f32, b: f32) -> Vec<Point> {
    let n = (((b - a).abs() * d * 1.6) as usize).clamp(4, 160);
    (0..=n).map(|i| polar(o, a + (b - a) * i as f32 / n as f32, d)).collect()
}

// ---- clocks ----

const NUMBERS: [&str; 20] = [
    "twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "quarter",
    "sixteen", "seventeen", "eighteen", "nineteen",
];
fn minutes(m: u32) -> String {
    match m {
        1..=19 => NUMBERS[m as usize].into(),
        20 => "twenty".into(),
        m => format!("twenty-{}", NUMBERS[m as usize - 20]),
    }
}
/// "Ten past four" and "Quarter to nine".
pub(crate) fn in_words(h: u32, m: u32) -> (String, String) {
    let hour = |h: u32| match h % 24 {
        0 => "midnight".to_string(),
        12 => "noon".to_string(),
        h => NUMBERS[h as usize % 12].to_string(),
    };
    let cap = |s: String| s[..1].to_uppercase() + &s[1..];
    match m {
        0 if h % 12 == 0 => ("Exactly".into(), hour(h)),
        0 => (cap(hour(h)), "o'clock".into()),
        30 => ("Half past".into(), hour(h)),
        1..=29 => (format!("{} past", cap(minutes(m))), hour(h)),
        _ => (format!("{} to", cap(minutes(60 - m))), hour(h + 1)),
    }
}
/// The time as someone would say it.
pub(crate) fn spoken(c: &mut Canvas, r: Rect, t: &DateTime<Local>, k: &Ink) {
    let b = r.inset(if r.h < 120. { pad(r) } else { 8. });
    let (a, z) = in_words(t.hour(), t.minute());
    let big = b.h * 0.34;
    let base = b.center().y - big * 0.4;
    on_line(c, &a, b.x, base, fit(&a, display(big, k.text), b.w));
    on_line(c, &z, b.x, base + big * 1.02, fit(&z, label(big, k.accent), b.w));
    let part = match t.hour() {
        5..=11 => "in the morning",
        12..=16 => "in the afternoon",
        17..=21 => "in the evening",
        22.. => "night",
        _ => "before dawn",
    };
    let line = format!("{}, {}", t.format("%A"), part.trim_start_matches("in the "));
    on_line(c, &line, b.x, base + big * 1.72, ui((big * 0.36).max(10.), k.dim).medium());
}

const DIGITS: [u16; 10] = [0o75557, 0o26227, 0o71747, 0o71717, 0o55711, 0o74717, 0o74757, 0o71122, 0o75757, 0o75717];
/// Figures laid from square tiles, seconds as a course of bricks underneath.
pub(crate) fn blocks(c: &mut Canvas, r: Rect, time: &str, ap: &str, t: &DateTime<Local>, k: &Ink) {
    let b = r.inset(if r.h < 120. { pad(r) } else { 8. });
    // Three columns a figure, one for the colon, one of air between.
    let cols: i32 = time.chars().map(|ch| if ch == ':' { 2 } else { 4 }).sum::<i32>() - 1;
    let u = (b.w / cols as f32).min((b.h - 26.) / 5.);
    let y0 = b.center().y - (u * 5. + 22.) / 2.;
    let gap = (u * 0.14).max(1.);
    let mut x = b.x;
    let hours = time.split(':').next().map_or(0, str::len);
    for (i, ch) in time.chars().enumerate() {
        let col = if i < hours { k.text } else { k.accent };
        if ch == ':' {
            for y in [1., 3.] {
                c.fill_rect(rect(x, y0 + u * y, u - gap, u - gap), k.dim);
            }
            x += u * 2.;
            continue;
        }
        let bits = DIGITS[ch.to_digit(10).unwrap_or(0) as usize];
        for n in 0..15 {
            let q = rect(x + (n % 3) as f32 * u, y0 + (n / 3) as f32 * u, u - gap, u - gap);
            c.fill_rect(q, if bits >> (14 - n) & 1 == 1 { col } else { k.text.fade(0.07) });
        }
        x += u * 4.;
    }
    let date = format!("{}{}{}", ap, if ap.is_empty() { "" } else { ", " }, t.format("%A, %-d %B"));
    c.text_in(&date, rect(b.x, y0 + u * 5. + 5., b.w, 20.), &ui(13., k.dim).medium());
}

pub(crate) fn analog(c: &mut Canvas, r: Rect, style: u8, k: &Ink) {
    let n = Local::now();
    let d = r.w.min(r.h) - 6.;
    let o = r.center();
    let e = d / 2.;
    let (h, m, s) = (n.hour() as f32, n.minute() as f32 + n.second() as f32 / 60., n.second() as f32);
    let hour = (h % 12. + m / 60.) / 12.;
    match style {
        // Four large figures and two plain batons.
        1 => {
            c.fill_circle(o, e, k.text.fade(0.06));
            c.stroke_circle(o, e - 1., 1.4, k.text.fade(0.45));
            for (i, w) in ["12", "3", "6", "9"].iter().enumerate() {
                let p = polar(o, i as f32 / 4., e * 0.74);
                c.text_mid(w, rect(p.x - 30., p.y - 20., 60., 40.), &display(e * 0.3, k.text).center());
            }
            for i in (0..12).filter(|i| i % 3 != 0) {
                c.fill_circle(polar(o, i as f32 / 12., e * 0.78), e * 0.025, k.dim);
            }
            c.line(o, polar(o, hour, e * 0.42), e * 0.075, k.text);
            c.line(o, polar(o, m / 60., e * 0.66), e * 0.04, k.text);
            c.line(polar(o, s / 60. + 0.5, e * 0.14), polar(o, s / 60., e * 0.7), e * 0.014, k.accent);
            c.fill_circle(o, e * 0.06, k.accent);
        }
        // Hours, minutes and seconds each go round a path of their own.
        2 => {
            for (i, (v, size)) in [(s / 60., 0.05), (m / 60., 0.085), (hour, 0.12)].into_iter().enumerate() {
                let path = e * (0.9 - 0.27 * i as f32);
                c.stroke_circle(o, path, 1., k.text.fade(0.22));
                c.polyline(&arc(o, path, 0., v), 1.6, if i == 2 { k.accent } else { k.text.fade(0.7) });
                let p = polar(o, v, path);
                c.fill_circle(p, e * size, if i == 2 { k.accent } else { k.text });
            }
            c.fill_circle(o, e * 0.14, k.accent.fade(0.3));
            c.fill_circle(o, e * 0.07, k.accent);
        }
        // A day of twenty-four hours and a single hand, for people in no hurry.
        _ => {
            let turn = (h + m / 60.) / 24. + 0.5;
            c.polyline(&arc(o, e * 0.93, 0.25, 0.75), e * 0.03, k.text.fade(0.3));
            for i in 0..96 {
                let len = if i % 24 == 0 { 0.16 } else if i % 4 == 0 { 0.1 } else { 0.04 };
                let t = i as f32 / 96.;
                c.line(polar(o, t, e * 0.88), polar(o, t, e * (0.88 - len)), 1.2, k.text.fade(if i % 4 == 0 { 0.7 } else { 0.35 }));
            }
            for i in 0..8 {
                let label = ((i * 3 + 12) % 24).to_string();
                let p = polar(o, i as f32 / 8., e * 0.61);
                c.text_mid(&label, rect(p.x - 20., p.y - 12., 40., 24.), &display(e * 0.15, k.dim).center());
            }
            c.line(polar(o, turn + 0.5, e * 0.18), polar(o, turn, e * 0.84), e * 0.035, k.accent);
            c.fill_circle(o, e * 0.07, k.accent);
        }
    }
}

pub(crate) fn world_dials(c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
    let b = r.inset(pad(r));
    let now = Utc::now().naive_utc();
    let mut list = vec![("Here", Local::now().naive_local())];
    list.extend(cx.config.world_clocks.iter().map(|w| (w.label.as_str(), now + Duration::minutes(w.offset_min.clamp(-1440, 1440) as i64))));
    let n = list.len().min(((b.w / 70.) as usize).clamp(1, 5));
    let w = b.w / n as f32;
    let e = ((w - 14.) / 2.).min((b.h - 38.) / 2.);
    for (i, (name, t)) in list[..n].iter().enumerate() {
        let o = pt(b.x + w * (i as f32 + 0.5), b.y + e);
        // Filled while it is night there.
        let night = !(6..18).contains(&t.hour());
        let (back, ink) = if night { (k.text.fade(0.9), if k.text.luma() > 0.5 { Color::hex(0x14110e) } else { Color::WHITE }) } else { (k.text.fade(0.07), k.text) };
        c.fill_circle(o, e, back);
        c.stroke_circle(o, e, 1.2, k.text.fade(0.5));
        for j in 0..12 {
            c.line(polar(o, j as f32 / 12., e * 0.82), polar(o, j as f32 / 12., e * 0.92), 1., ink.fade(0.5));
        }
        let m = t.minute() as f32 / 60.;
        c.line(o, polar(o, (t.hour() as f32 % 12. + m) / 12., e * 0.48), 3., ink);
        c.line(o, polar(o, m, e * 0.74), 1.8, k.accent);
        let line = rect(o.x - w / 2., b.bottom() - 34., w, 18.);
        c.text_mid(&time_text(t.hour(), t.minute(), cx.config), line, &display(14.5, k.text).center());
        c.text_mid(name, line.offset(0., 18.), &ui(11.5, if i == 0 { k.accent } else { k.dim }).center());
    }
}

// ---- weather and sky ----

pub(crate) fn weather(c: &mut Canvas, r: Rect, style: u8, cx: &Cx, k: &Ink) {
    let Some(w) = &cx.state.weather else { return };
    let b = r.inset(pad(r));
    let deg = |t: f32| fmt::temp(t, cx.config);
    if style == 1 {
        let big = b.h * 0.86;
        let st = display(big, k.text).spacing(-0.04);
        on_line(c, &deg(w.temp), b.x - 2., b.center().y + big * 0.34, fit(&deg(w.temp), st, b.w * 0.62));
        let s = b.h * 0.42;
        sky_art(c, rect(b.right() - s, b.y, s, s), w.sky, w.is_day, Some(k.accent));
        c.text_in(&w.place, rect(b.x + b.w * 0.55, b.bottom() - 34., b.w * 0.45, 19.), &label(14.5, k.text).right());
        c.text_in(&format!("{} to {}", deg(w.low), deg(w.high)), rect(b.x + b.w * 0.5, b.bottom() - 15., b.w * 0.5, 16.), &ui(11.5, k.dim).right());
        return;
    }
    // The coming hours side by side; warmer hours stand higher.
    let left = 104.;
    on_line(c, &deg(w.temp), b.x, b.y + 38., display(44., k.text));
    let name = sky_name(w.sky, w.is_day);
    c.text_in(name, rect(b.x, b.y + 52., left - 8., 19.), &fit(name, label(14., k.accent), left - 8.));
    c.text_in(&w.place, rect(b.x, b.y + 72., left - 8., 16.), &ui(11.5, k.dim));
    let area = rect(b.x + left, b.y, b.w - left, b.h);
    c.fill_rect(rect(area.x - 6., b.y, 1., b.h), k.text.fade(0.18));
    let n = ((area.w / 33.) as usize).min(w.hourly.len());
    if n == 0 {
        return;
    }
    let from = w.hourly.iter().position(|h| h.0 == Local::now().hour()).unwrap_or(0).min(w.hourly.len() - n);
    let list = &w.hourly[from..from + n];
    let lo = list.iter().map(|h| h.1).fold(f32::MAX, f32::min);
    let hi = list.iter().map(|h| h.1).fold(f32::MIN, f32::max);
    let step = area.w / n as f32;
    let foot = area.bottom() - 34.;
    for (i, (h, t, sky)) in list.iter().enumerate() {
        let x = area.x + step * i as f32 + 3.;
        let v = (t - lo) / (hi - lo).max(1.);
        let q = rect(x, foot - 14. - v * (foot - area.y - 32.), step - 6., 14. + v * (foot - area.y - 32.));
        c.fill_rrect(q, Radii(3., 3., 0., 0.), k.accent.fade(0.35 + 0.65 * v));
        c.text_mid(&deg(*t), rect(x - 6., q.y - 17., step + 6., 15.), &ui(11., k.text).medium().center());
        let day = *h >= w.sunrise.hour() && *h < w.sunset.hour().max(1);
        sky_art(c, rect(x + (step - 6.) / 2. - 8., foot + 2., 16., 16.), *sky, day, Some(k.dim));
        c.text_mid(&h.to_string(), rect(x - 4., foot + 19., step + 2., 14.), &ui(10., k.dim).center());
    }
}

/// The sun on its way over the horizon.
pub(crate) fn sun_arc(c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
    let Some(w) = &cx.state.weather else { return };
    let b = r.inset(pad(r));
    let share = |t: DateTime<Local>| t.num_seconds_from_midnight() as f32 / 86400.;
    let (rise, set, now) = (share(w.sunrise), share(w.sunset), share(Local::now()));
    let y0 = b.bottom() - 42.;
    let tall = y0 - b.y - 8.;
    let half = ((set - rise) / 2.).max(0.01);
    let mid = (rise + set) / 2.;
    // One day as a wave that crosses the horizon at sunrise and at sunset: tall above it, shallow below.
    let at = |t: f32| {
        let u = (t - mid + 1.5).rem_euclid(1.) - 0.5;
        let y = if u.abs() <= half { (u / half * PI / 2.).cos() * tall } else { -((u.abs() - half) / (0.5 - half).max(0.01) * PI / 2.).sin() * 13. };
        pt(b.x + b.w * t, y0 - y)
    };
    let pts: Vec<Point> = (0..=80).map(|i| at(i as f32 / 80.)).collect();
    let up: Vec<Point> = (0..=60).map(|i| at(rise + (set - rise) * i as f32 / 60.)).collect();
    let mut p = PathBuilder::new();
    p.move_to(up[0].x, y0);
    for q in &up {
        p.line_to(q.x, q.y);
    }
    p.line_to(up[60].x, y0).close();
    c.fill_path(&p.build(), k.accent.fade(0.16));
    c.polyline(&pts, 1.2, k.text.fade(0.3));
    c.polyline(&up, 2., k.accent);
    c.fill_rect(rect(b.x, y0, b.w, 1.), k.text.fade(0.45));
    let q = at(now);
    let day = (rise..set).contains(&now);
    if day {
        for i in 0..8 {
            c.line(polar(q, i as f32 / 8., 9.5), polar(q, i as f32 / 8., 13.), 1.5, k.accent);
        }
        c.fill_circle(q, 6.5, k.accent);
    } else {
        moon(c, q, 7., moon_phase(Utc::now()), k.text);
    }
    let time = |t: DateTime<Local>| time_text(t.hour(), t.minute(), cx.config);
    let foot = rect(b.x, b.bottom() - 15., b.w, 17.);
    c.text_mid(&time(w.sunrise), foot, &display(14., k.text));
    c.text_mid(&time(w.sunset), foot, &display(14., k.text).right());
    let len = ((set - rise).max(0.) * 1440.).round() as u32;
    c.text_mid(&format!("{} h {:02} of light", len / 60, len % 60), foot, &label(12.5, k.dim).center());
}

// ---- the PC ----

/// A gauge open at the foot, with a figure in it.
#[allow(clippy::too_many_arguments)]
fn gauge(c: &mut Canvas, o: Point, e: f32, v: f32, col: Color, big: &str, k: &Ink) {
    let (a, z) = (-0.36, 0.36);
    c.polyline(&arc(o, e, a, z), e * 0.15, k.text.fade(0.14));
    if v > 0.005 {
        c.polyline(&arc(o, e, a, a + (z - a) * v.clamp(0., 1.)), e * 0.15, col);
    }
    c.text_mid(big, rect(o.x - e, o.y - e * 0.5, e * 2., e), &display(e * 0.72, k.text).center());
}

pub(crate) fn stats(c: &mut Canvas, r: Rect, style: u8, cx: &Cx, k: &Ink) {
    let s = &cx.state.stats;
    let b = r.inset(pad(r));
    let mut list = vec![("CPU", s.cpu, s.cpu_temp.map(|t| fmt::temp(t, cx.config)))];
    if let Some(g) = s.gpu {
        list.push(("GPU", g, s.gpu_temp.map(|t| fmt::temp(t, cx.config))));
    }
    list.push(("RAM", s.ram(), Some(fmt::bytes(s.ram_used as f64))));
    if style == 1 {
        let w = b.w / list.len() as f32;
        let e = (w * 0.4).min((b.h - 26.) / 1.75);
        for (i, (name, v, note)) in list.iter().enumerate() {
            let o = pt(b.x + w * (i as f32 + 0.5), b.y + e + 2.);
            gauge(c, o, e, v / 100., hue(i, cx, k), &format!("{v:.0}"), k);
            let line = rect(o.x - w / 2., b.bottom() - 30., w, 16.);
            c.text_mid(name, line, &ui(12., k.text).semibold().center());
            c.text_mid(note.as_deref().unwrap_or(""), line.offset(0., 15.), &ui(11., k.dim).center());
        }
        return;
    }
    let row = b.h / list.len() as f32;
    for (i, (name, v, note)) in list.iter().enumerate() {
        let q = rect(b.x, b.y + row * i as f32, b.w, row - 6.);
        let col = hue(i, cx, k);
        // The bar is the row: words stand on it.
        c.fill_rrect(q, 4., k.text.fade(0.07));
        c.fill_rrect(rect(q.x, q.y, (q.w * v / 100.).clamp(4., q.w.max(4.)), q.h), 4., col.fade(0.42));
        c.text_mid(name, q.inset_xy(9., 0.), &ui(12., k.text).semibold());
        c.text_mid(note.as_deref().unwrap_or(""), rect(q.x + 54., q.y, 84., q.h), &ui(11., k.dim));
        c.text_mid(&format!("{v:.0}%"), q.inset_xy(9., 0.), &display(16., k.text).right());
    }
}

pub(crate) fn batteries(c: &mut Canvas, r: Rect, style: u8, cx: &Cx, k: &Ink) {
    let list = &cx.state.batteries;
    let b = r.inset(pad(r));
    let n = list.len().min(((b.w / 52.) as usize).max(1));
    let w = b.w / n as f32;
    for (i, d) in list[..n].iter().enumerate() {
        let v = d.percent.min(100) as f32 / 100.;
        let col = if d.charging { cx.theme.good } else if d.percent <= 20 { cx.theme.bad } else { k.accent };
        let mid = b.x + w * (i as f32 + 0.5);
        let foot = rect(mid - w / 2. + 2., b.bottom() - 15., w - 4., 16.);
        c.text_mid(&d.name, foot, &ui(11., k.dim).center());
        if style == 2 {
            let e = ((w - 14.) / 2.).min((b.h - 22.) / 2.);
            gauge(c, pt(mid, b.y + e + 4.), e, v, col, &d.percent.to_string(), k);
            continue;
        }
        // A jar, filled as far as the charge goes.
        let q = rect(mid - 16., b.y + 5., 32., b.h - 26.);
        c.fill_rrect(rect(mid - 8., b.y, 16., 4.), 1.5, k.text.fade(0.5));
        c.stroke_rrect(q, 6., 1.4, k.text.fade(0.5));
        let i = q.inset(3.5);
        let h = (i.h * v).max(3.);
        c.fill_rrect(rect(i.x, i.bottom() - h, i.w, h), 3., col.fade(0.85));
        let st = display(15., k.text).center();
        // Figures sit above the level, or on it once there is no room above.
        let y = if h < i.h - 20. { i.bottom() - h - 19. } else { i.bottom() - h + 3. };
        let st = if h < i.h - 20. { st } else { st.color(on(col)) };
        c.text_mid(&d.percent.to_string(), rect(q.x - 6., y, q.w + 12., 18.), &st);
    }
}

// ---- days ----

pub(crate) fn calendar(c: &mut Canvas, r: Rect, style: u8, cx: &Cx, k: &Ink) {
    let now = Local::now();
    let today = now.date_naive();
    let b = r.inset(pad(r));
    let mut next: Vec<&CalendarEvent> = cx.state.events.iter().filter(|e| e.end > now).collect();
    next.sort_by_key(|e| e.start);
    let line = |e: &CalendarEvent| {
        let day = match (e.start.date_naive() - today).num_days() {
            ..=0 => String::new(),
            1 => "tomorrow ".into(),
            _ => e.start.format("%a ").to_string(),
        };
        if e.all_day { format!("{day}{}", e.title) } else { format!("{day}{} {}", time_text(e.start.hour(), e.start.minute(), cx.config), e.title) }
    };
    if style == 1 {
        // This week as seven columns; a bead for every appointment.
        let first = today - Duration::days(today.weekday().num_days_from_monday() as i64);
        let w = b.w / 7.;
        for i in 0..7 {
            let d = first + Duration::days(i);
            let q = rect(b.x + w * i as f32 + 2., b.y - 2., w - 4., 62.);
            let is = d == today;
            if is {
                c.fill_rrect(q, 5., k.accent);
            }
            let ink = if is { on(k.accent) } else if d < today { k.dim } else { k.text };
            c.text_mid(&d.format("%a").to_string(), rect(q.x, q.y + 5., q.w, 15.), &ui(11., ink.fade(0.8)).center());
            c.text_mid(&d.day().to_string(), rect(q.x, q.y + 20., q.w, 24.), &display(20., ink).center());
            let n = cx.state.events.iter().filter(|e| e.start.date_naive() == d).count().min(4);
            for j in 0..n {
                c.fill_circle(pt(q.center().x + (j as f32 - (n as f32 - 1.) / 2.) * 6., q.y + 52.), 1.8, ink);
            }
        }
        let s = next.first().map_or_else(|| "Nothing coming up".into(), |e| format!("Next: {}", line(e)));
        c.text_mid(&s, rect(b.x + 2., b.bottom() - 17., b.w - 4., 18.), &label(13.5, k.dim));
        return;
    }
    // A page from a tear-off pad.
    let head = 34.;
    c.fill_rrect(rect(b.x, b.y, b.w, head), Radii(5., 5., 0., 0.), k.accent);
    c.text_mid(&now.format("%B").to_string(), rect(b.x, b.y, b.w, head), &label(17., on(k.accent)).center());
    c.stroke_rrect(rect(b.x, b.y, b.w, b.h), 5., 1.2, k.text.fade(0.3));
    let big = ((b.h - head) * 0.58).min(b.w * 0.6);
    let y = b.y + head + (b.h - head - 44.) / 2.;
    c.text_mid(&now.day().to_string(), rect(b.x, y - big * 0.6, b.w, big * 1.2), &display(big, k.text).center());
    c.text_mid(&now.format("%A").to_string(), rect(b.x, b.bottom() - 46., b.w, 20.), &label(15., k.accent).center());
    let s = next.first().map_or_else(|| format!("week {}", now.iso_week().week()), |e| line(e));
    c.text_mid(&s, rect(b.x + 8., b.bottom() - 26., b.w - 16., 17.), &ui(11.5, k.dim).center());
}

/// A dot for each day of the year, one column a week.
pub(crate) fn year_dots(c: &mut Canvas, r: Rect, k: &Ink) {
    let n = Local::now();
    let b = r.inset(pad(r));
    let days = if chrono::NaiveDate::from_ymd_opt(n.year(), 2, 29).is_some() { 366 } else { 365 };
    let left = days - n.ordinal();
    let line = rect(b.x, b.y - 3., b.w, 22.);
    c.text_mid(&n.year().to_string(), line, &display(19., k.text));
    c.text_mid(&if left == 0 { "last day".into() } else { format!("{left} days left") }, line, &label(13.5, k.dim).right());
    let area = rect(b.x, b.y + 26., b.w, b.h - 26.);
    let rows = ((area.h * days as f32 / area.w).sqrt().round() as u32).clamp(3, 14);
    let cols = (days as u32).div_ceil(rows);
    let (sx, sy) = (area.w / cols as f32, area.h / rows as f32);
    let e = (sx.min(sy) * 0.33).max(0.8);
    for d in 0..days as u32 {
        let p = pt(area.x + sx * ((d / rows) as f32 + 0.5), area.y + sy * ((d % rows) as f32 + 0.5));
        match (d + 1).cmp(&n.ordinal()) {
            std::cmp::Ordering::Less => c.fill_circle(p, e, k.text.fade(0.75)),
            std::cmp::Ordering::Equal => c.fill_circle(p, e * 1.6, k.accent),
            std::cmp::Ordering::Greater => c.fill_circle(p, e, k.text.fade(0.18)),
        }
    }
}

// ---- sound ----

pub(crate) fn sound(c: &mut Canvas, r: Rect, style: u8, bars: &[f32], k: &Ink) {
    let b = r.inset(6.);
    let at = |i: usize, n: usize| bars.get(i * bars.len().saturating_sub(1) / (n - 1).max(1)).copied().unwrap_or(0.);
    match style {
        // One line of hills.
        1 => {
            let n = 28;
            for (shift, fade) in [(0.62, 0.2), (0.82, 0.4), (1., 1.)] {
                let y = |i: usize| b.bottom() - 2. - at((i + ((1. - shift) * 14.) as usize) % n, n) * (b.h - 6.) * (1.5 - shift * 0.5);
                let x = |i: usize| b.x + b.w * i as f32 / (n - 1) as f32;
                let mut p = PathBuilder::new();
                p.move_to(b.x, b.bottom()).line_to(b.x, y(0));
                for i in 1..n {
                    let (x0, x1) = (x(i - 1), x(i));
                    let m = (x0 + x1) / 2.;
                    p.cubic_to(m, y(i - 1), m, y(i), x1, y(i));
                }
                p.line_to(b.right(), b.bottom()).close();
                c.fill_path(&p.build(), k.accent.fade(fade * 0.8));
            }
        }
        // Beads on strings.
        2 => {
            let n = ((b.w / 14.) as usize).max(4);
            for i in 0..n {
                let x = b.x + b.w * (i as f32 + 0.5) / n as f32;
                let v = at(i, n);
                let y = b.bottom() - 6. - v * (b.h - 12.);
                c.fill_rect(rect(x - 0.5, b.y, 1., b.h), k.text.fade(0.16));
                c.fill_circle(pt(x, y), 2.6 + 2.4 * v, if v > 0.6 { k.accent } else { k.text });
            }
        }
        // Up and down from a water line.
        _ => {
            let n = ((b.w / 8.) as usize).max(4);
            let step = b.w / n as f32;
            let y = b.y + b.h * 0.62;
            for i in 0..n {
                // Low notes in the middle.
                let d = (i as f32 - (n - 1) as f32 / 2.).abs() * 2.;
                let v = at(d as usize, n).max(0.03);
                let x = b.x + step * i as f32 + 1.;
                c.fill_rrect(rect(x, y - v * b.h * 0.6, step - 2.5, v * b.h * 0.6), 1., k.accent);
                c.fill_rrect(rect(x, y + 2., step - 2.5, v * b.h * 0.34), 1., k.accent.fade(0.32));
            }
        }
    }
}

impl Tile {
    /// Only the task at hand, large enough to read from across the room.
    pub(crate) fn todo_next(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let b = r.inset(pad(r));
        let open: Vec<&Todo> = cx.state.todos.iter().filter(|t| !t.done).collect();
        self.max_scroll = 0.;
        let plus = rect(b.right() - 22., b.y - 3., 22., 22.);
        round_button(c, plus, Icon::Plus, 12., k, self.hover.value(&Hit::TodoAdd));
        self.hits.add(plus, Hit::TodoAdd);
        let note = match open.len() {
            0 => "Nothing left".into(),
            1 => "Last one".into(),
            n => format!("Now, {} after it", n - 1),
        };
        c.text_mid(&note, rect(b.x, b.y - 2., b.w - 30., 18.), &label(13.5, k.accent));
        let Some(t) = open.first() else {
            c.text_mid("Put the kettle on", rect(b.x, b.y + 24., b.w, 32.), &display(22., k.text));
            return;
        };
        let q = rect(b.x, b.y + 32., 20., 20.);
        let hv = self.hover.value(&Hit::TodoToggle(t.id));
        let rad = if c.soft() { 10. } else { 4. };
        c.fill_rrect(q, rad, k.accent.fade(0.25 * hv));
        c.stroke_rrect(q, rad, 1.6, k.accent);
        if hv > 0.01 {
            c.icon(Icon::Check, q.inset(3.), 2.6, k.accent.fade(hv));
        }
        let st = display(21., k.text);
        let st = if measure(&t.text, &st) > b.w - 32. { st.size(16.).lines(2).leading(1.15) } else { st };
        let h = st.size * st.leading * st.max_lines as f32;
        let h = if st.max_lines > 1 { h } else { st.size * 1.3 };
        c.text_in(&t.text, rect(b.x + 32., q.center().y - h / 2., b.w - 32., h), &st);
        self.hits.add(rect(b.x, q.y - 4., b.w, 28.), Hit::TodoToggle(t.id));
    }

    /// The picture to the edges, words on a dark foot.
    pub(crate) fn cover_full(&mut self, c: &mut Canvas, r: Rect, cx: &Cx) {
        let Some(m) = &cx.state.media else { return };
        let k = Ink { text: Color::hex(0xfaf4ea), dim: Color::hex(0xfaf4ea).alpha(0.78), faint: Color::hex(0xfaf4ea).alpha(0.5), accent: toplark_ui::accent(cx) };
        let rad = self.radius.min(r.w * 0.2);
        crate::music::art_or_note(c, m, r, rad, &k);
        self.hits.add(r, Hit::Area);
        let foot = rect(r.x, r.y + r.h * 0.42, r.w, r.h * 0.58);
        c.fill_rrect(foot, Radii(0., 0., rad, rad), Paint::vertical(foot, Color::black(0.), Color::black(0.78)));
        let v = self.over.value.clamp(0., 1.);
        let x = r.x + 14.;
        let y = r.bottom() - 52. - 24. * v;
        let st = display((r.w * 0.09).clamp(14., 26.), k.text);
        c.text_in(&m.title, rect(x, y, r.w - 28., 28.), &st);
        c.text_in(&m.artist, rect(x, y + st.size * 1.3, r.w - 28., 17.), &ui(12.5, k.dim));
        if v > 0.02 {
            self.transport(c, pt(x + 28., r.bottom() - 18.), 15., m, k.text, v);
        }
        if m.duration > 0. {
            let t = (m.now() / m.duration) as f32;
            c.fill_rect(rect(x, r.bottom() - 6., (r.w - 28.) * t.clamp(0., 1.), 2.), k.accent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_time_in_words() {
        let w = |h, m| {
            let (a, b) = in_words(h, m);
            format!("{a} {b}")
        };
        assert_eq!(w(16, 10), "Ten past four");
        assert_eq!(w(8, 45), "Quarter to nine");
        assert_eq!(w(23, 59), "One to midnight");
        assert_eq!(w(12, 0), "Exactly noon");
        assert_eq!(w(7, 0), "Seven o'clock");
        assert_eq!(w(18, 37), "Twenty-three to seven");
        for m in 0..1440 {
            assert!(!in_words(m / 60, m % 60).0.is_empty());
        }
    }
}
