use crate::sky::*;
use crate::util::*;
use crate::Tile;
use chrono::{Local, Timelike, Utc};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::fmt;

const NO_CITY: (&str, &str) = ("No weather yet", "Set your city in Settings");

fn no_weather(cx: &Cx) -> (&'static str, &'static str) {
    if cx.config.weather.place.trim().is_empty() { NO_CITY } else { ("Getting the weather", "It shows here in a moment") }
}

impl Tile {
    pub(crate) fn weather(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let Some(w) = &cx.state.weather else {
            let (a, b) = no_weather(cx);
            return empty(c, r, Icon::CloudSun, a, b, k);
        };
        let b = r.inset(pad(r));
        let sky = sky_name(w.sky, w.is_day);
        if r.h < 142. {
            // Figure, then the words, then the day's range as an upright scale.
            let big = (b.h * 0.72).clamp(26., 52.);
            let base = b.center().y + big * 0.3;
            let tw = on_line(c, &fmt::temp(w.temp, cx.config), b.x, base, display(big, k.text));
            let x = b.x + tw + 12.;
            let room = b.right() - 40. - x;
            c.text_in(sky, rect(x, b.center().y - 19., room, 19.), &fit(sky, label(15., k.text), room));
            c.text_in(&w.place, rect(x, b.center().y + 1., room, 16.), &ui(12., k.dim));
            return range(c, rect(b.right() - 34., b.y, 34., b.h), w, cx, k);
        }
        let area = heading(c, b, &w.place, &format!("Feels like {}", fmt::temp(w.feels, cx.config)), k);
        let top = rect(area.x, area.y - 2., area.w, 54.);
        let tw = on_line(c, &fmt::temp(w.temp, cx.config), top.x, top.y + 43., display(50., k.text));
        let x = top.x + tw + 14.;
        let room = top.right() - 44. - x;
        c.text_in(sky, rect(x, top.y + 6., room, 20.), &fit(sky, label(16., k.text), room));
        c.text_in(&format!("Humidity {}%", w.humidity), rect(x, top.y + 27., room, 16.), &ui(12., k.dim));
        range(c, rect(top.right() - 36., top.y + 2., 36., top.h - 6.), w, cx, k);
        let mut y = top.bottom() + 8.;
        let left = b.bottom() - y;
        let days = !w.daily.is_empty() && left > 150.;
        let hours = if days { left * 0.46 } else { left };
        self.hourly(c, rect(b.x, y, b.w, hours.min(120.)), w, cx, k);
        y += hours.min(120.) + 10.;
        if days {
            c.fill_rect(rect(b.x, y, b.w, 1.), k.text.fade(0.16));
            daily(c, rect(b.x, y + 8., b.w, b.bottom() - y - 8.), w, cx, k);
        }
    }

    /// The hours ahead as one line that rises and falls with the temperature.
    fn hourly(&self, c: &mut Canvas, r: Rect, w: &Weather, cx: &Cx, k: &Ink) {
        let n = ((r.w / 38.) as usize).clamp(1, 12).min(w.hourly.len());
        if n < 2 || r.h < 40. {
            return;
        }
        // From this hour on, but always a full row: late data starts a little earlier.
        let from = w.hourly.iter().position(|h| h.0 == Local::now().hour()).unwrap_or(0).min(w.hourly.len() - n);
        let list = &w.hourly[from..from + n];
        let lo = list.iter().map(|h| h.1).fold(f32::MAX, f32::min);
        let hi = list.iter().map(|h| h.1).fold(f32::MIN, f32::max);
        let step = r.w / n as f32;
        let art = r.h > 72.;
        let (y0, y1) = (r.y + 18., r.bottom() - if art { 42. } else { 20. });
        let at = |i: usize| pt(r.x + step * (i as f32 + 0.5), y1 - (y1 - y0) * (list[i].1 - lo) / (hi - lo).max(1.));
        let pts: Vec<Point> = (0..n).map(at).collect();
        let soft = c.soft();
        if soft {
            let mut b = PathBuilder::new();
            b.move_to(pts[0].x, pts[0].y);
            toplark_ui::curve(&mut b, &pts);
            c.stroke_path(&b.build(), 2., k.accent.fade(0.75));
        } else {
            c.polyline(&pts, 1.5, k.accent);
        }
        for (i, (h, t, sky)) in list.iter().enumerate() {
            let q = pts[i];
            // Rain and snow hours stand on a dotted stem.
            if matches!(sky, Sky::Rain | Sky::Drizzle | Sky::Snow | Sky::Storm) {
                let mut y = q.y + 6.;
                while y < y1 + 4. {
                    c.fill_rect(rect(q.x - 0.6, y, 1.2, 2.), k.dim);
                    y += 4.;
                }
            }
            if soft {
                c.fill_circle(q, 3., k.accent);
            } else {
                c.fill_rect(rect(q.x - 2.5, q.y - 2.5, 5., 5.), k.accent);
            }
            c.text_in(&fmt::temp(*t, cx.config), rect(q.x - step / 2., q.y - 19., step + 2., 14.), &ui(11., k.text).medium().center());
            let day = *h >= w.sunrise.hour() && *h < w.sunset.hour().max(1);
            if art {
                sky_art(c, rect(q.x - 8., r.bottom() - 34., 16., 16.), *sky, day, if soft { None } else { Some(k.dim) });
            }
            let label = if cx.config.clock_24h { format!("{h:02}") } else { format!("{} {}", if h % 12 == 0 { 12 } else { h % 12 }, if *h < 12 { "am" } else { "pm" }) };
            c.text_in(&label, rect(q.x - step / 2., r.bottom() - 14., step, 13.), &ui(10., k.dim).center());
        }
    }

    pub(crate) fn plain_weather(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let Some(w) = &cx.state.weather else {
            let (a, b) = no_weather(cx);
            return empty(c, r, Icon::CloudSun, a, b, k);
        };
        let b = r.inset(if self.on_wallpaper { 6. } else { pad(r) });
        let big = (r.h * 0.58).min(b.w * 0.24);
        let base = r.center().y + big * 0.32;
        let tw = on_line(c, &fmt::temp(w.temp, cx.config), b.x, base, display(big, k.text));
        let x = b.x + tw + big * 0.2;
        c.fill_rect(rect(x, base - big * 0.68, 1., big * 0.68), k.text.fade(0.4));
        let x = x + big * 0.2;
        let room = b.right() - x;
        let small = (big * 0.34).clamp(11., 26.);
        let name = sky_name(w.sky, w.is_day);
        let line = format!("{} to {}", fmt::temp(w.low, cx.config), fmt::temp(w.high, cx.config));
        if room > 40. {
            on_line(c, name, x, base - small * 1.18, fit(name, label(small * 1.1, k.text), room));
            on_line(c, &line, x, base, fit(&line, ui(small * 0.86, k.dim).medium(), room));
        }
    }

    pub(crate) fn air(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let Some(a) = &cx.state.air else {
            let hint = if cx.config.weather.place.trim().is_empty() { "Set your city in Settings" } else { "It shows here in a moment" };
            return empty(c, r, Icon::Leaf, "No air reading yet", hint, k);
        };
        let b = r.inset(pad(r));
        let (name, col) = air_band(a.aqi, cx.theme.light);
        let big = (r.h * 0.38).clamp(26., 48.);
        let w = on_line(c, &a.aqi.to_string(), b.x, b.y + big * 0.72, display(big, k.text));
        let x = b.x + w + 10.;
        c.text_in(name, rect(x, b.y - 3., b.right() - x, 19.), &label(15., col));
        if b.bottom() - 13. > b.y + 30. {
            c.text_in(&format!("PM2.5 {:.0}, PM10 {:.0}", a.pm25, a.pm10), rect(x, b.y + 16., b.right() - x, 15.), &ui(11.5, k.dim));
        }
        // Six steps, the present one standing taller with a pointer under it.
        let y = b.bottom() - 9.;
        let gap = 3.;
        let sw = (b.w - gap * 5.) / 6.;
        let at = air_step(a.aqi);
        for i in 0..6 {
            let q = rect(b.x + (sw + gap) * i as f32, y - 5., sw, 5.);
            let hue = air_band((i * 20 + 10) as u16, cx.theme.light).1;
            let q = if i == at { rect(q.x, q.y - 4., q.w, 9.) } else { q };
            c.fill_rect(q, hue.fade(if i == at { 1. } else { 0.32 }));
        }
        let within = if at == 5 { 0.5 } else { (a.aqi as f32 - at as f32 * 20.) / 20. };
        let x = b.x + (sw + gap) * at as f32 + sw * within.clamp(0.1, 0.9);
        let tri = PathBuilder::new().move_to(x, y + 2.).line_to(x + 4., y + 8.).line_to(x - 4., y + 8.).close().build();
        c.fill_path(&tri, k.text);
    }

    pub(crate) fn sun_moon(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let b = r.inset(pad(r));
        let compact = r.h < 112.;
        let phase = moon_phase(Utc::now());
        let name = moon_name(phase);
        let mr = if compact { 9. } else { 12. };
        let lit = if cx.theme.light && !self.on_wallpaper { Color::hex(0x7d6f55) } else { Color::hex(0xf0e6d0) };
        let area = if compact {
            moon(c, pt(b.x + mr, b.y + mr), mr, phase, lit);
            c.text_mid(name, rect(b.x + mr * 2. + 8., b.y, b.w * 0.6, mr * 2.), &label(14., k.text));
            rect(b.x, b.y + mr * 2. + 6., b.w, b.h - mr * 2. - 6.)
        } else {
            let area = heading(c, b, "Daylight", "", k);
            let w = measure(name, &ui(12., k.dim));
            c.text_mid(name, rect(b.right() - w - 1., b.y - 4., w + 1., 19.), &ui(12., k.dim));
            moon(c, pt(b.right() - w - 9. - 7., b.y + 5.5), 7., phase, lit);
            area
        };
        let Some(w) = &cx.state.weather else {
            let line = rect(area.x, area.center().y - 9., area.w, 18.);
            c.text_mid("Set your city in Settings for sun times", line, &ui(11.5, k.dim));
            return;
        };
        // Weather may be yesterday's right after midnight; only the time of day matters here.
        let share = |t: chrono::DateTime<Local>| t.num_seconds_from_midnight() as f32 / 86400.;
        let (rise, set, now) = (share(w.sunrise), share(w.sunset), share(Local::now()));
        let time = |t: chrono::DateTime<Local>| time_text(t.hour(), t.minute(), cx.config);
        let h = if compact { 10. } else { 18. };
        let strip = rect(area.x, area.center().y - h / 2. - if compact { 4. } else { 6. }, area.w, h);
        let sun = Color::hex(if cx.theme.light { 0xc07a10 } else { 0xffc65c });
        crate::clocks::day_strip(c, strip, now, (rise, set), if (rise..set).contains(&now) { sun } else { k.text }, k);
        let y = strip.bottom() + 4.;
        let st = ui(if compact { 10.5 } else { 12. }, k.text).medium();
        for (label, t, s) in [("up", w.sunrise, rise), ("down", w.sunset, set)] {
            let words = if compact { time(t) } else { format!("{label} {}", time(t)) };
            let tw = measure(&words, &st);
            let x = strip.x + strip.w * s;
            c.fill_rect(rect(x - 0.6, strip.y - 1., 1.2, h + 5.), sun);
            c.text(&words, (x - tw / 2.).clamp(strip.x, (strip.right() - tw).max(strip.x)), y, &st);
        }
        if !compact && area.h > 62. {
            let len = ((set - rise).max(0.) * 1440.).round() as u32;
            let line = format!("{} h {:02} min of daylight", len / 60, len % 60);
            c.text_in(&line, rect(area.x, area.bottom() - 14., area.w, 15.), &ui(11.5, k.dim));
        }
    }
}

/// Today's low and high on an upright scale, a mark at the temperature now.
fn range(c: &mut Canvas, r: Rect, w: &Weather, cx: &Cx, k: &Ink) {
    let x = r.right() - 5.;
    let (y0, y1) = (r.y + 2., r.bottom() - 2.);
    c.fill_rect(rect(x - 0.6, y0, 1.2, y1 - y0), k.text.fade(0.4));
    for i in 0..=6 {
        let y = y0 + (y1 - y0) * i as f32 / 6.;
        c.fill_rect(rect(x - 3., y - 0.5, 6., 1.), k.text.fade(0.4));
    }
    let t = ((w.temp - w.low) / (w.high - w.low).max(1.)).clamp(0., 1.);
    let y = y1 - (y1 - y0) * t;
    c.fill_rect(rect(x - 5., y - 1.5, 10., 3.), k.accent);
    let st = ui(11., k.dim).medium().right();
    c.text_mid(&fmt::temp(w.high, cx.config), rect(r.x - 6., y0 - 7., r.w - 8., 14.), &st);
    c.text_mid(&fmt::temp(w.low, cx.config), rect(r.x - 6., y1 - 7., r.w - 8., 14.), &st);
}

/// The next days as columns side by side: warmest above, coolest below, a post between them.
fn daily(c: &mut Canvas, r: Rect, w: &Weather, cx: &Cx, k: &Ink) {
    let n = ((r.w / 46.) as usize).min(w.daily.len());
    if n == 0 || r.h < 70. {
        return;
    }
    let lo = w.daily[..n].iter().map(|d| d.2).fold(f32::MAX, f32::min);
    let hi = w.daily[..n].iter().map(|d| d.1).fold(f32::MIN, f32::max);
    let step = r.w / n as f32;
    let (y0, y1) = (r.y + 34., r.bottom() - 16.);
    for (i, d) in w.daily[..n].iter().enumerate() {
        let x = r.x + step * (i as f32 + 0.5);
        let today = d.0 == Local::now().date_naive();
        let col = rect(x - step / 2., r.y, step, 16.);
        c.text_in(&d.0.format("%a").to_string(), col, &if today { label(13., k.accent) } else { label(13., k.text) }.center());
        let y = |t: f32| y1 - (y1 - y0) * (t - lo) / (hi - lo).max(1.);
        let (a, b) = (y(d.1), y(d.2));
        c.fill_rect(rect(x - 2., a, 4., (b - a).max(2.)), if today { k.accent } else { k.text.fade(0.5) });
        c.text_in(&fmt::temp(d.1, cx.config), rect(col.x, a - 16., col.w, 14.), &ui(11., k.text).medium().center());
        c.text_in(&fmt::temp(d.2, cx.config), rect(col.x, b + 2., col.w, 14.), &ui(11., k.dim).center());
    }
}

fn air_step(aqi: u16) -> usize {
    (aqi.saturating_sub(1) / 20).min(5) as usize
}
/// European air quality index bands.
fn air_band(aqi: u16, light: bool) -> (&'static str, Color) {
    let (n, h) = match aqi {
        0..=20 => ("Good", 0x50c8a0),
        21..=40 => ("Fair", 0x9ccf4f),
        41..=60 => ("Moderate", 0xf2c94c),
        61..=80 => ("Poor", 0xf2994a),
        81..=100 => ("Very poor", 0xeb5757),
        _ => ("Extremely poor", 0xb06be8),
    };
    let c = Color::hex(h);
    (n, if light { c.mix(Color::BLACK, 0.38) } else { c })
}
