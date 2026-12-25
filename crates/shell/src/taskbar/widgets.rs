//! The small live widgets that sit on the bar.
use crate::common::app_icon;
use chrono::Local;
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::{accent, fmt, sparkline};
use std::time::Duration;

/// What a click inside a widget landed on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Body,
    Prev,
    Play,
    Next,
}

const STAT_W: f32 = 66.;
/// One reading on a side bar: name, value, history.
const STAT_H: f32 = 37.;
/// Largest number of battery rings.
const RINGS: usize = 3;

fn small(c: Color) -> TextStyle {
    TextStyle::new(10., c).medium()
}
fn value(c: Color) -> TextStyle {
    TextStyle::new(15.5, c).display()
}
/// Two lines of text centred as a pair in `r`.
pub fn two_lines(c: &mut Canvas, r: Rect, a: &str, sa: &TextStyle, b: &str, sb: &TextStyle) {
    let (ha, hb) = (sa.size * 1.24, sb.size * 1.24);
    let y = r.y + (r.h - ha - hb) / 2.;
    c.text_mid(a, rect(r.x, y, r.w, ha), sa);
    c.text_mid(b, rect(r.x, y + ha, r.w, hb), sb);
}

/// Series colours: CPU, GPU, memory. Fixed per theme so each figure keeps its colour everywhere.
fn series(t: &Theme) -> [Color; 3] {
    if t.light {
        [t.accent, Color::hex(0x3f7f78), Color::hex(0x7a5c94)]
    } else {
        [t.accent, Color::hex(0x7fc0b4), Color::hex(0xb9a3cf)]
    }
}

struct Stat<'a> {
    name: &'static str,
    value: String,
    note: String,
    hot: bool,
    hist: &'a std::collections::VecDeque<f32>,
}
fn stats<'a>(cx: &'a Cx) -> [Stat<'a>; 3] {
    let s = &cx.state.stats;
    let temp = |t: Option<f32>| t.map_or(String::new(), |t| fmt::temp(t, cx.config));
    let hot = |t: Option<f32>| t.is_some_and(|t| t >= 85.);
    [
        Stat { name: "CPU", value: format!("{:.0}%", s.cpu), note: temp(s.cpu_temp), hot: hot(s.cpu_temp), hist: &s.cpu_hist },
        Stat { name: "GPU", value: s.gpu.map_or("–".into(), |g| format!("{g:.0}%")), note: temp(s.gpu_temp), hot: hot(s.gpu_temp), hist: &s.gpu_hist },
        Stat { name: "RAM", value: format!("{:.0}%", s.ram()), note: format!("{:.0}G", s.ram_used as f64 / 1073741824.), hot: false, hist: &s.ram_hist },
    ]
}

fn next_event<'a>(cx: &'a Cx) -> Option<&'a CalendarEvent> {
    let now = Local::now();
    cx.state.events.iter().filter(|e| !e.all_day && e.end > now).min_by_key(|e| e.start)
}
fn until(e: &CalendarEvent) -> String {
    let m = (e.start - Local::now()).num_seconds() as f64 / 60.;
    match m.ceil() as i64 {
        ..=0 => "Now".into(),
        m @ 1..=59 => format!("In {m} min"),
        m @ 60..=1439 => format!("In {} h {:02}", m / 60, m % 60),
        m => format!("In {} days", m / 1440),
    }
}
/// The agent most worth showing: one that waits for the user, else the newest that is working.
fn top_agent<'a>(cx: &'a Cx) -> Option<&'a Agent> {
    let rank = |a: &&Agent| match a.status {
        AgentStatus::NeedsYou => 0,
        AgentStatus::Failed => 1,
        AgentStatus::Working => 2,
        AgentStatus::Done => 3,
    };
    cx.state.agents.iter().min_by_key(rank)
}
/// Where the agent tile leads.
fn agent_tab(cx: &Cx) -> Tab {
    let a = &cx.state.agents;
    if !a.is_empty() && a.iter().all(|a| a.id.starts_with(CLAUDE_ID)) { Tab::Claude } else { Tab::Agents }
}
/// Current synced lyric line, and seconds until the next one.
pub fn lyric<'a>(cx: &'a Cx) -> Option<(&'a str, Option<f64>)> {
    let m = cx.state.media.as_ref()?;
    let l = &cx.state.lyrics;
    if !l.synced || l.key != format!("{}|{}", m.title, m.artist) {
        return None;
    }
    let now = m.now();
    let next = l.lines.iter().position(|(t, _)| *t > now);
    let i = next.unwrap_or(l.lines.len()).checked_sub(1)?;
    let wait = next.filter(|_| m.playing).map(|n| (l.lines[n].0 - now) / m.rate.max(0.1));
    Some((l.lines[i].1.as_str(), wait))
}

/// Length along the bar; 0 = nothing to show right now.
pub fn length(w: TaskbarWidget, cx: &Cx, vertical: bool) -> f32 {
    use TaskbarWidget::*;
    let s = cx.state;
    let some = |b: bool, h: f32, v: f32| if !b { 0. } else if vertical { v } else { h };
    match w {
        None => 0.,
        Music => some(s.media.is_some(), 236., 62.),
        SystemStats => some(true, 3. * STAT_W + 2. * 12. + 20., 3. * STAT_H + 4.),
        Battery => {
            let n = s.batteries.len().min(RINGS) as f32;
            some(n > 0., n * 60. + 10., n * 44. + 6.)
        }
        NetSpeed => some(true, 86., 58.),
        Weather => some(s.weather.is_some(), 92., 46.),
        GitHub => some(s.github.is_some(), 92., 44.),
        Timer => some(true, 92., 46.),
        NextEvent => {
            let Some(e) = next_event(cx) else { return 0. };
            some(true, (measure(&e.title, &value(Color::WHITE)).max(56.) + 34.).min(170.), 46.)
        }
        AgentStatus => {
            let Some(a) = top_agent(cx) else { return 0. };
            some(true, (measure(&a.title, &value(Color::WHITE)).max(56.) + 48.).min(180.), 46.)
        }
    }
}

/// When the widget changes by itself (rather than through a state update).
pub fn wakes(w: TaskbarWidget, cx: &Cx) -> Redraw {
    match (w, &cx.state.media) {
        (TaskbarWidget::Music, Some(m)) if m.playing => {
            let next = lyric(cx).and_then(|l| l.1).unwrap_or(1.).clamp(0.05, 1.);
            Redraw::In(Duration::from_secs_f64(next + 0.02))
        }
        _ => Redraw::Idle,
    }
}

fn music_parts(r: Rect, vertical: bool) -> [(Rect, Part); 3] {
    if vertical {
        let y = r.bottom() - 26.;
        return [(rect(0., 0., 0., 0.), Part::Prev), (rect(r.x, y, r.w, 24.), Part::Play), (rect(0., 0., 0., 0.), Part::Next)];
    }
    let b = |i: f32| rect(r.right() - 78. + i * 24., r.y + (r.h - 26.) / 2., 24., 26.);
    [(b(0.), Part::Prev), (b(1.), Part::Play), (b(2.), Part::Next)]
}
pub fn part_at(w: TaskbarWidget, r: Rect, p: Point, vertical: bool) -> Part {
    if w != TaskbarWidget::Music {
        return Part::Body;
    }
    music_parts(r, vertical).iter().find(|(q, _)| q.contains(p)).map_or(Part::Body, |x| x.1)
}
pub fn click(w: TaskbarWidget, part: Part, cx: &Cx) -> Vec<Action> {
    use TaskbarWidget::*;
    vec![match (w, part) {
        (Music, Part::Prev) => Action::MediaPrev,
        (Music, Part::Play) => Action::MediaPlayPause,
        (Music, Part::Next) => Action::MediaNext,
        (Music, _) => Action::OpenLedge(Tab::Music),
        (SystemStats | NetSpeed, _) => Action::OpenLedge(Tab::Stats),
        (Timer, _) => Action::TimerToggle,
        (AgentStatus, _) => Action::OpenLedge(agent_tab(cx)),
        (NextEvent, _) => Action::OpenLedge(Tab::Reminders),
        _ => Action::OpenLedge(Tab::Widgets),
    }]
}
pub fn tip(w: TaskbarWidget, cx: &Cx) -> String {
    use TaskbarWidget::*;
    let s = cx.state;
    match w {
        None => String::new(),
        Music => s.media.as_ref().map_or(String::new(), |m| format!("{} – {}", m.title, m.artist)),
        SystemStats => {
            let mut v = vec![format!("CPU {:.0}%", s.stats.cpu)];
            if let Some(g) = s.stats.gpu {
                v.push(format!("GPU {g:.0}%"));
            }
            v.push(format!("RAM {} of {}", fmt::bytes(s.stats.ram_used as f64), fmt::bytes(s.stats.ram_total as f64)));
            v.join(", ")
        }
        Battery => s.batteries.iter().take(RINGS).map(|b| format!("{} {}%", b.name, b.percent)).collect::<Vec<_>>().join(", "),
        NetSpeed => format!("Down {}, up {}", fmt::rate(s.stats.net_down), fmt::rate(s.stats.net_up)),
        Weather => s.weather.as_ref().map_or(String::new(), |w| format!("{}, feels like {}. Weather data by Open-Meteo.com", w.place, fmt::temp(w.feels, cx.config))),
        GitHub => s.github.as_ref().map_or(String::new(), |g| format!("{} on GitHub: {} today", g.user, g.today)),
        Timer => if s.timer.running { "Pause the timer" } else { "Start the timer" }.into(),
        NextEvent => next_event(cx).map_or(String::new(), |e| if e.location.is_empty() { e.title.clone() } else { format!("{}, {}", e.title, e.location) }),
        AgentStatus => top_agent(cx).map_or(String::new(), |a| format!("{}: {}", a.tool, a.detail)),
    }
}

/// Weather glyph.
pub fn sky_icon(s: Sky, day: bool) -> Icon {
    match (s, day) {
        (Sky::Clear, true) => Icon::Sun,
        (Sky::Clear, false) => Icon::Moon,
        (Sky::PartlyCloudy, true) => Icon::CloudSun,
        (Sky::PartlyCloudy, false) => Icon::CloudMoon,
        (Sky::Cloudy, _) => Icon::Cloud,
        (Sky::Fog, _) => Icon::CloudFog,
        (Sky::Drizzle, _) => Icon::CloudDrizzle,
        (Sky::Rain, _) => Icon::CloudRain,
        (Sky::Snow, _) => Icon::CloudSnow,
        (Sky::Storm, _) => Icon::CloudLightning,
    }
}
pub fn battery_icon(k: BatteryKind) -> Icon {
    match k {
        BatteryKind::Pc => Icon::Laptop,
        BatteryKind::Headphones => Icon::Headphones,
        BatteryKind::Mouse => Icon::Mouse,
        BatteryKind::Keyboard => Icon::Keyboard,
        BatteryKind::Phone => Icon::Smartphone,
        BatteryKind::Gamepad => Icon::Gamepad2,
        BatteryKind::Other => Icon::Bluetooth,
    }
}

/// Draws the widget into its slot. `hover` 0..=1, `at` is the pointer when it is inside.
pub fn draw(c: &mut Canvas, w: TaskbarWidget, r: Rect, cx: &Cx, vertical: bool, hover: f32, at: Option<Point>) {
    use TaskbarWidget::*;
    let t = cx.theme;
    if w != None {
        if c.soft() {
            c.fill_rrect(r, (r.w.min(r.h) / 2.).min(15.), t.card.mix(t.card_hover, 0.7 * hover));
        }
        // No card, only a rule at the start: the bar reads as one line of notes.
        if hover > 0.01 && !c.soft() {
            c.fill_rrect(r, 4., t.card_hover.fade(0.7 * hover));
        }
        let q = if vertical { rect(r.x + r.w * 0.2, r.y - 4.5, r.w * 0.6, 1.) } else { rect(r.x - 4.5, r.y + r.h * 0.12, 1., r.h * 0.76) };
        if !c.soft() {
            c.fill_rect(q, t.text.fade(0.2));
        }
    }
    let dim = small(t.text_dim);
    match w {
        None => {}
        SystemStats => draw_stats(c, r, cx, vertical),
        Music => draw_music(c, r, cx, vertical, at),
        Battery => {
            for (i, b) in cx.state.batteries.iter().take(RINGS).enumerate() {
                let i = i as f32;
                let col = if b.charging || b.percent > 40 { t.good } else if b.percent > 20 { t.warn } else { t.bad };
                let v = b.percent as f32 / 100.;
                let o = if vertical { pt(r.x + r.w / 2., r.y + 19. + i * 44.) } else { pt(r.x + 20. + i * 60., r.y + r.h / 2.) };
                c.ring(o, 11., 2.6, v, col.alpha(0.22), col);
                c.icon(battery_icon(b.kind), rect(o.x - 5.5, o.y - 5.5, 11., 11.), 2.2, t.text);
                let s = format!("{}%", b.percent);
                if vertical {
                    c.text_mid(&s, rect(r.x, o.y + 12., r.w, 14.), &small(t.text).center());
                } else {
                    c.text_mid(&s, rect(o.x + 16., r.y, 34., r.h), &TextStyle::new(14., t.text).display());
                }
            }
        }
        NetSpeed => {
            let s = &cx.state.stats;
            if vertical {
                for (i, (ic, v)) in [(Icon::ArrowDown, s.net_down), (Icon::ArrowUp, s.net_up)].into_iter().enumerate() {
                    let b = fmt::bytes(v);
                    let (n, unit) = b.split_once(' ').unwrap_or((&b, ""));
                    let q = rect(r.x, r.y + 3. + i as f32 * 26., r.w, 26.);
                    c.text_mid(n, rect(q.x + 9., q.y + 1., q.w - 9., 14.), &TextStyle::new(11., t.text).semibold().center());
                    c.icon(ic, rect(q.x + 3., q.y + 3.5, 9., 9.), 2.6, series(t)[i]);
                    c.text_mid(unit, rect(q.x, q.y + 13., q.w, 12.), &TextStyle::new(8.5, t.text_faint).medium().center());
                }
            } else {
                for (i, (ic, v)) in [(Icon::ArrowDown, s.net_down), (Icon::ArrowUp, s.net_up)].into_iter().enumerate() {
                    let q = rect(r.x + 9., r.y + r.h / 2. - 14. + i as f32 * 14., r.w - 16., 14.);
                    c.icon(ic, rect(q.x, q.y + 1.5, 11., 11.), 2.4, series(t)[i]);
                    c.text_mid(&fmt::rate(v), rect(q.x + 15., q.y, q.w - 15., q.h), &TextStyle::new(11., t.text).medium());
                }
            }
        }
        Weather => {
            let Some(x) = &cx.state.weather else { return };
            let ic = sky_icon(x.sky, x.is_day);
            let temp = fmt::temp(x.temp, cx.config);
            if vertical {
                c.icon(ic, rect(r.x + (r.w - 18.) / 2., r.y + 6., 18., 18.), 1.8, t.text);
                c.text_mid(&temp, rect(r.x, r.y + 25., r.w, 16.), &value(t.text).center());
            } else {
                c.icon(ic, rect(r.x + 9., r.y + (r.h - 20.) / 2., 20., 20.), 1.8, t.text);
                let hl = format!("{} / {}", fmt::temp(x.high, cx.config), fmt::temp(x.low, cx.config));
                two_lines(c, rect(r.x + 36., r.y, r.w - 40., r.h), &temp, &value(t.text), &hl, &dim);
            }
        }
        GitHub => {
            let Some(g) = &cx.state.github else { return };
            // One bar per day, newest on the right.
            let n = if vertical { 7 } else { 12 };
            let q = if vertical { rect(r.x + 5., r.y + 8., r.w - 10., r.h - 16.) } else { rect(r.x + 9., r.y + 5., 42., r.h - 10.) };
            let max = g.days.iter().copied().max().unwrap_or(0).max(1) as f32;
            let step = q.w / n as f32;
            for i in 0..n {
                let v = g.days.len().checked_sub(n - i).map_or(0, |k| g.days[k]) as f32 / max;
                let h = (q.h * v).max(1.5);
                c.fill_rect(rect(q.x + i as f32 * step, q.bottom() - h, step - 1.2, h), if i + 1 == n { t.accent } else { t.text.fade(if v > 0. { 0.5 } else { 0.2 }) });
            }
            if !vertical {
                two_lines(c, rect(r.x + 57., r.y, 32., r.h), &g.today.to_string(), &value(t.text), "today", &small(t.text_dim).size(9.5));
            }
        }
        Timer => {
            let x = &cx.state.timer;
            let total = if x.on_break { x.break_min } else { x.focus_min }.max(1) * 60;
            let col = if x.on_break { t.good } else { accent(cx) };
            let v = 1. - x.left as f32 / total as f32;
            let left = fmt::clock_secs(x.left as f64);
            let o = if vertical { pt(r.x + r.w / 2., r.y + 17.) } else { pt(r.x + 21., r.y + r.h / 2.) };
            c.ring(o, 10.5, 2.4, v, t.text.fade(0.16), col);
            c.icon_solid(if x.running { Icon::Pause } else { Icon::Play }, rect(o.x - 4., o.y - 4., 8., 8.), t.text);
            if vertical {
                c.text_mid(&left, rect(r.x, o.y + 12., r.w, 14.), &small(t.text).semibold().center());
            } else {
                let what = if x.on_break { "Break" } else { "Focus" };
                two_lines(c, rect(o.x + 19., r.y, r.right() - o.x - 22., r.h), &left, &value(t.text), what, &dim);
            }
        }
        NextEvent => {
            let Some(e) = next_event(cx) else { return };
            if vertical {
                c.icon(Icon::Calendar, rect(r.x + (r.w - 16.) / 2., r.y + 6., 16., 16.), 1.9, t.accent);
                let (h, _) = fmt::time_parts(chrono::Timelike::hour(&e.start), chrono::Timelike::minute(&e.start), cx.config.clock_24h);
                c.text_mid(&h, rect(r.x, r.y + 25., r.w, 15.), &small(t.text).semibold().center());
            } else {
                c.fill_rect(rect(r.x + 9., r.y + 6., 2., r.h - 12.), t.accent);
                two_lines(c, rect(r.x + 19., r.y, r.w - 27., r.h), &e.title, &value(t.text), &until(e), &dim);
            }
        }
        AgentStatus => {
            let Some(a) = top_agent(cx) else { return };
            let (col, word) = match a.status {
                toplark_model::AgentStatus::Working => (t.accent, "Working"),
                toplark_model::AgentStatus::NeedsYou => (t.warn, "Waiting"),
                toplark_model::AgentStatus::Done => (t.good, "Done"),
                toplark_model::AgentStatus::Failed => (t.bad, "Failed"),
            };
            let o = if vertical { pt(r.x + r.w / 2., r.y + 16.) } else { pt(r.x + 20., r.y + r.h / 2.) };
            let icon = if a.id.starts_with(CLAUDE_ID) { Icon::Code } else { Icon::Bot };
            c.icon(icon, rect(o.x - 9., o.y - 9., 18., 18.), 1.8, t.text);
            c.fill_rect(rect(o.x - 8., o.y + 11., 16., 2.), col);
            if vertical {
                let n = cx.state.agents.iter().filter(|a| a.status == toplark_model::AgentStatus::Working || a.status == toplark_model::AgentStatus::NeedsYou).count();
                c.text_mid(&n.to_string(), rect(r.x, r.y + 27., r.w, 14.), &small(t.text).semibold().center());
            } else {
                two_lines(c, rect(r.x + 37., r.y, r.w - 45., r.h), &a.title, &value(t.text), word, &small(col));
            }
        }
    }
}

fn draw_stats(c: &mut Canvas, r: Rect, cx: &Cx, vertical: bool) {
    let t = cx.theme;
    for (i, (s, col)) in stats(cx).iter().zip(series(t)).enumerate() {
        let i = i as f32;
        let note = small(if s.hot { t.bad } else { t.text_dim }).size(9.5);
        if vertical {
            let q = rect(r.x + 4., r.y + 4. + i * STAT_H, r.w - 8., STAT_H);
            sparkline(c, rect(q.x, q.y + 24., q.w, 9.), s.hist.iter().copied(), Some(100.), col, true);
            c.text_mid(s.name, rect(q.x, q.y + 1., q.w, 9.), &TextStyle::new(9.5, t.text_dim).label().center());
            c.text_mid(&s.value, rect(q.x, q.y + 10., q.w, 14.), &TextStyle::new(13., t.text).display().center());
            continue;
        }
        let q = rect(r.x + 10. + i * (STAT_W + 12.), r.y, STAT_W, r.h);
        let mid = q.y + q.h / 2.;
        c.text_mid(s.name, rect(q.x, mid - 14., 30., 12.), &TextStyle::new(10.5, t.text_dim).label());
        c.text_mid(&s.note, rect(q.x + 26., mid - 14., q.w - 26., 12.), &note.right());
        // "100%" is wider than its place.
        let st = value(t.text);
        let st = st.size(st.size * (37. / measure(&s.value, &st).max(1.)).min(1.));
        c.text_mid(&s.value, rect(q.x, mid - 1.5, 40., 15.), &st);
        sparkline(c, rect(q.x + 39., mid - 0.5, q.w - 39., 13.), s.hist.iter().copied(), Some(100.), col, true);
    }
}

fn draw_music(c: &mut Canvas, r: Rect, cx: &Cx, vertical: bool, at: Option<Point>) {
    let (Some(m), t) = (&cx.state.media, cx.theme) else { return };
    let col = accent(cx);
    let s = 26.;
    let cover = if vertical { rect(r.x + (r.w - s) / 2., r.y + 5., s, s) } else { rect(r.x + 4., r.y + (r.h - s) / 2., s, s) };
    draw_cover(c, m, cover, 3., t);
    for (q, part) in music_parts(r, vertical) {
        if q.w <= 0. {
            continue;
        }
        let over = at.is_some_and(|p| q.contains(p));
        let (ic, on, size) = match part {
            Part::Prev => (Icon::SkipBack, m.can_prev, 12.),
            Part::Next => (Icon::SkipForward, m.can_next, 12.),
            _ => (if m.playing { Icon::Pause } else { Icon::Play }, true, 13.),
        };
        let k = if !on { t.text_faint.fade(0.5) } else if over { t.text } else { t.text.fade(0.82) };
        c.icon_solid(ic, q.centered(size, size), k);
    }
    if !vertical {
        let q = rect(cover.right() + 9., r.y, r.right() - 82. - cover.right() - 9., r.h);
        let line = lyric(cx).map(|l| l.0).filter(|l| !l.trim().is_empty());
        let (sub, sc) = line.map_or((m.artist.as_str(), t.text_dim), |l| (l, col));
        two_lines(c, q, &m.title, &value(t.text), sub, &TextStyle::new(10.5, sc).medium());
        if m.duration > 0. {
            let b = rect(r.x + 12., r.bottom() - 2., r.w - 24., 1.5);
            c.bar(b, (m.now() / m.duration) as f32, Color::CLEAR, col.fade(0.9));
        }
    }
}

/// Album art, or the player's icon, or a note.
pub fn draw_cover(c: &mut Canvas, m: &Media, r: Rect, radius: f32, t: &Theme) {
    match (&m.art, &m.app_icon) {
        (Some(a), _) => c.image_cover(a, r, radius, 1.),
        (_, Some(i)) => app_icon(c, Some(i), &m.app_name, r),
        _ => {
            c.fill_rrect(r, radius, t.card_hover);
            c.icon(Icon::EighthNotes, r.inset(r.w * 0.24), 2., t.text);
        }
    }
}
