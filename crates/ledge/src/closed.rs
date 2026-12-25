//! What the closed ledge shows: the clock, the song, or whatever is going on.
use crate::view::middle;
use chrono::{Local, Timelike};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    Idle,
    Music,
    Recording,
    Call,
    Agent,
    Reminder,
    Download,
    Timer,
    /// A Claude Code session is working and nothing else goes on.
    Claude,
}

/// One or two things sharing the closed ledge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pill {
    pub main: Now,
    pub also: Option<Now>,
    /// Song title revealed.
    pub wide: bool,
}

/// Reminders show up on the closed ledge this long before they are due.
const SOON_MIN: i64 = 10;
pub const HEIGHT: f32 = 34.;
/// Width while music plays.
pub const MUSIC_W: f32 = 234.;

pub fn music_shown(s: &State) -> bool {
    // A paused song steps aside after a while.
    s.media.as_ref().is_some_and(|m| m.playing || m.at.elapsed().as_secs() < 45)
}
/// The agent waiting for the user is Claude Code.
pub fn claude_asks(s: &State) -> bool {
    s.agents.iter().find(|a| a.status == AgentStatus::NeedsYou).is_some_and(|a| a.id.starts_with(CLAUDE_ID))
}
fn claude_works(cx: &Cx) -> bool {
    cx.config.motion > 0. && cx.state.claude.sessions.iter().any(|s| s.agent.status == AgentStatus::Working)
}
fn soon(s: &State) -> Option<&Reminder> {
    let now = Local::now();
    s.reminders
        .iter()
        .filter(|r| !r.ringing && r.due > now && (r.due - now).num_minutes() < SOON_MIN)
        .min_by_key(|r| r.due)
}
fn download(s: &State) -> Option<&Download> {
    s.downloads.iter().find(|d| !d.finished)
}

impl Pill {
    pub fn of(cx: &Cx, wide: bool) -> Pill {
        let s = cx.state;
        let mut list = vec![];
        let mut add = |on: bool, n: Now| {
            if on {
                list.push(n)
            }
        };
        add(s.recording.is_some(), Now::Recording);
        add(s.call.is_some(), Now::Call);
        add(s.agents.iter().any(|a| a.status == AgentStatus::NeedsYou), Now::Agent);
        add(soon(s).is_some(), Now::Reminder);
        add(cx.config.notifications.download_popup && download(s).is_some(), Now::Download);
        add(s.timer.running, Now::Timer);
        let mut it = list.into_iter();
        if music_shown(s) {
            // The cover always keeps its place on the left.
            Pill { main: Now::Music, also: it.next(), wide }
        } else {
            let quiet = if claude_works(cx) { Now::Claude } else { Now::Idle };
            Pill { main: it.next().unwrap_or(quiet), also: it.next(), wide: false }
        }
    }
    /// Along the edge and away from it, unscaled.
    pub fn size(&self, cx: &Cx, vertical: bool) -> Size {
        if vertical && !self.wide {
            let one = |n: Now| match n {
                Now::Idle => if cx.config.ledge.show_clock_when_idle { 40. } else { 60. },
                Now::Claude => 60.,
                Now::Music => 24.,
                n => if part(n, cx).short.is_empty() { 20. } else { 36. },
            };
            let h = match (self.main, self.also) {
                (Now::Music, None) => 140.,
                (a, None) => one(a) + 44.,
                (a, Some(b)) => one(a) + one(b) + 60.,
            };
            return Size::new(HEIGHT, h);
        }
        let w = match (self.main, self.also) {
            (Now::Idle, _) => if cx.config.ledge.show_clock_when_idle { 132. } else { 120. },
            (Now::Claude, _) => 150.,
            (Now::Music, None) => if self.wide { 336. } else { MUSIC_W },
            (Now::Music, Some(b)) => 7. + 23. + 60. + part(b, cx).compact_w() + 13.,
            (a, None) => {
                let p = part(a, cx);
                (p.compact_w() + 44. + measure(&p.detail, &detail_style(cx)).min(120.) + 26.).max(170.)
            }
            (a, Some(b)) => part(a, cx).compact_w() + part(b, cx).compact_w() + 70.,
        };
        // Steps of 6 keep the width still while digits change.
        Size::new((w / 6.).ceil() * 6., HEIGHT)
    }
    /// Seconds until something in here looks different.
    pub fn next_change(&self, cx: &Cx) -> Option<f32> {
        let has = |n: Now| self.main == n || self.also == Some(n);
        let now = Local::now();
        let second = 1.005 - now.nanosecond().min(999_999_999) as f32 / 1e9;
        let minute = 60.2 - now.second() as f32;
        if has(Now::Recording) || has(Now::Call) {
            Some(second)
        } else if (has(Now::Idle) || has(Now::Claude)) && cx.config.ledge.show_clock_when_idle || !cx.state.reminders.is_empty() || cx.state.media.is_some() {
            Some(minute)
        } else {
            None
        }
    }
}

struct Part {
    icon: Icon,
    color: Color,
    text: String,
    /// Fits the narrow vertical pill.
    short: String,
    detail: String,
    /// Ring around the icon.
    progress: Option<f32>,
    mono: bool,
}
impl Part {
    fn compact_w(&self) -> f32 {
        24. + measure(&self.text, &self.style(Color::WHITE)).min(110.)
    }
    fn style(&self, c: Color) -> TextStyle {
        let st = TextStyle::new(13., c).medium();
        if self.mono { st.mono() } else { st }
    }
}
fn detail_style(cx: &Cx) -> TextStyle {
    TextStyle::new(12., cx.theme.text_dim).right()
}

fn part(n: Now, cx: &Cx) -> Part {
    let (s, t) = (cx.state, cx.theme);
    let mut p = Part {
        icon: Icon::Circle,
        color: t.text,
        text: String::new(),
        short: String::new(),
        detail: String::new(),
        progress: None,
        mono: true,
    };
    match n {
        Now::Idle | Now::Music | Now::Claude => {}
        Now::Recording => {
            if let Some(r) = &s.recording {
                p.text = fmt::clock_secs(r.since.elapsed().as_secs_f64());
                p.color = t.bad;
                p.detail = if r.live { "Live".into() } else { r.source.clone() };
            }
        }
        Now::Call => {
            if let Some(c) = &s.call {
                let muted = s.audio.mic_muted;
                p.icon = if muted { Icon::MicOff } else { Icon::Mic };
                p.color = if muted { t.bad } else { t.good };
                p.text = fmt::clock_secs(c.since.elapsed().as_secs_f64());
                p.detail = if muted { "Muted".into() } else { c.app.clone() };
            }
        }
        Now::Agent => {
            let mut it = s.agents.iter().filter(|a| a.status == AgentStatus::NeedsYou);
            if let Some(a) = it.next() {
                p.icon = if a.id.starts_with(CLAUDE_ID) { Icon::Code } else { Icon::Terminal };
                p.color = t.warn;
                p.text = "Waiting".into();
                p.mono = false;
                p.detail = match it.count() {
                    0 => a.tool.clone(),
                    n => format!("{} agents", n + 1),
                };
            }
        }
        Now::Reminder => {
            if let Some(r) = soon(s) {
                let min = (r.due - Local::now()).num_minutes() + 1;
                p.icon = Icon::Bell;
                p.text = r.text.clone();
                p.short = format!("{min}m");
                p.mono = false;
                p.detail = format!("in {min} min");
            }
        }
        Now::Download => {
            if let Some(d) = download(s) {
                p.icon = Icon::ArrowDown;
                p.color = t.accent;
                p.mono = false;
                p.text = middle(&d.name, &TextStyle::new(13., t.text).medium(), 108.);
                p.detail = fmt::rate(d.speed);
                p.short = fmt::bytes(d.done as f64).split(' ').next().unwrap_or("").into();
                if let Some(total) = d.total.filter(|t| *t > 0) {
                    let v = (d.done as f64 / total as f64).clamp(0., 1.) as f32;
                    p.progress = Some(v);
                    p.detail = format!("{:.0}%", v * 100.);
                    p.short = p.detail.clone();
                }
            }
        }
        Now::Timer => {
            let k = &s.timer;
            let total = (if k.on_break { k.break_min } else { k.focus_min }).max(1) * 60;
            p.icon = if k.on_break { Icon::Coffee } else { Icon::Timer };
            p.color = if k.on_break { t.good } else { t.accent };
            p.text = fmt::clock_secs(k.left as f64);
            p.progress = Some(k.left as f32 / total as f32);
            p.detail = if k.on_break { "Break" } else { "Focus" }.into();
        }
    }
    if p.short.is_empty() && p.mono {
        p.short = if p.text.len() > 5 { p.text.split(':').take(2).collect::<Vec<_>>().join(":") } else { p.text.clone() };
    }
    p
}

/// Icon, recording mark or progress ring in an 18px box centred at `o`.
fn glyph(c: &mut Canvas, n: Now, p: &Part, o: Point, t: &Theme) {
    if n == Now::Recording {
        c.stroke_rrect(rect(o.x - 7.5, o.y - 7.5, 15., 15.), 3., 1.5, p.color);
        c.fill_rect(rect(o.x - 3.5, o.y - 3.5, 7., 7.), p.color);
    } else if let Some(v) = p.progress {
        c.ring(o, 7.5, 2., v, t.text.fade(0.18), p.color);
        c.icon(p.icon, rect(o.x - 4., o.y - 4., 8., 8.), 2.8, p.color);
    } else {
        c.icon(p.icon, rect(o.x - 8., o.y - 8., 16., 16.), 1.9, p.color);
    }
}

/// The song's cover as a small disc, how far it has played drawn around it.
fn disc(c: &mut Canvas, o: Point, cx: &Cx, accent: Color) {
    cover(c, rect(o.x - 10., o.y - 10., 20., 20.), 10., cx, accent);
    if let Some(m) = cx.state.media.as_ref().filter(|m| m.duration > 0.) {
        c.ring(o, 12., 1.6, (m.now() / m.duration) as f32, cx.theme.text.fade(0.2), accent);
    }
}

pub fn cover(c: &mut Canvas, r: Rect, radius: f32, cx: &Cx, accent: Color) {
    match cx.state.media.as_ref().and_then(|m| m.art.as_ref().or(m.app_icon.as_ref())) {
        Some(img) => c.image_cover(img, r, radius, 1.),
        None => {
            c.fill_rrect(r, radius, Paint::vertical(r, accent.mix(cx.theme.surface, 0.25), accent.mix(cx.theme.surface, 0.6)));
            c.icon(Icon::EighthNotes, r.centered(r.w * 0.5, r.h * 0.5), 2., Color::WHITE);
        }
    }
}

/// Five stacks of cells; `lv` are heights 0..=1.
pub fn equaliser(c: &mut Canvas, o: Point, lv: &[f32; 5], color: Color) {
    for (i, v) in lv.iter().enumerate() {
        let lit = (v.clamp(0., 1.) * 4.).max(0.6);
        for k in 0..4 {
            let part = (lit - k as f32).clamp(0., 1.);
            c.fill_rect(rect(o.x + (i as f32 - 2.) * 5. - 2., o.y + 5. - k as f32 * 4., 4., 3.), color.fade(0.16 + 0.84 * part));
        }
    }
}

/// Draws the pill's content in a body of the given size.
#[allow(clippy::too_many_arguments)]
pub fn draw(c: &mut Canvas, pill: &Pill, size: Size, vertical: bool, cx: &Cx, accent: Color, bars: &[f32; 5], time: f32) {
    if vertical && !pill.wide {
        return draw_vertical(c, pill, size, cx, accent, bars, time);
    }
    let t = cx.theme;
    let (w, h) = (size.w, size.h);
    let mid = h / 2.;
    let mut left = 13.;
    match pill.main {
        Now::Idle | Now::Claude => {
            let clock = cx.config.ledge.show_clock_when_idle;
            let mut shift = 0.;
            if pill.main == Now::Claude {
                shift = if clock { 13. } else { 0. };
                typing(c, pt(if clock { 25. } else { w / 2. }, mid), time, accent);
            }
            if clock {
                let now = Local::now();
                let time = fmt::time_parts(now.hour(), now.minute(), cx.config.clock_24h).0;
                let day = now.format("%a").to_string();
                let (a, b) = (TextStyle::new(13.5, accent).label(), TextStyle::new(15., t.text).display());
                let (wa, wb) = (measure(&day, &a), measure(&time, &b));
                let x = (w - wa - wb - 7.) / 2. + shift;
                c.text_mid(&day, rect(x, 0.5, wa + 4., h), &a);
                c.text_mid(&time, rect(x + wa + 7., 0., wb + 4., h), &b);
            }
            return;
        }
        Now::Music => {
            // Sound at the left, the disc at the right, the title between them.
            disc(c, pt(w - 19., mid), cx, accent);
            if pill.also.is_none() {
                equaliser(c, pt(24., mid), bars, accent);
                if let Some(m) = &cx.state.media {
                    let (x, right) = (46., w - 40.);
                    let ts = TextStyle::new(13.5, t.text).display();
                    let full = measure(&m.title, &ts);
                    let more = pill.wide && !m.artist.is_empty();
                    let tw = full.min((right - x) * if more { 0.62 } else { 1. });
                    c.text_mid(&m.title, rect(x, 0., tw + 1., h), &ts);
                    if more {
                        let x = x + tw + 8.;
                        c.text_mid(&m.artist, rect(x, 0., (right - x).max(1.), h), &TextStyle::new(12.5, accent).label());
                    }
                }
                return;
            }
            let p = part(pill.also.unwrap_or(Now::Idle), cx);
            glyph(c, pill.also.unwrap_or(Now::Idle), &p, pt(left + 8., mid), t);
            c.text_mid(&p.text, rect(left + 25., 0., p.compact_w() - 22., h), &p.style(t.text));
            return;
        }
        n => {
            let p = part(n, cx);
            glyph(c, n, &p, pt(left + 7.5, mid), t);
            let tw = p.compact_w() - 24.;
            c.text_mid(&p.text, rect(left + 24., 0., tw + 2., h), &p.style(t.text));
            left += 24. + tw;
            if pill.also.is_none() {
                let st = if n == Now::Recording && p.detail == "Live" { detail_style(cx).color(t.bad).semibold() } else { detail_style(cx) };
                c.text_mid(&p.detail, rect(left + 10., 0., w - left - 24., h), &st);
            }
        }
    }
    match pill.also {
        Some(n) => {
            let p = part(n, cx);
            let cw = p.compact_w();
            let x = (w - 13. - cw).max(left + 8.);
            glyph(c, n, &p, pt(x + 7.5, mid), t);
            c.text_mid(&p.text, rect(x + 24., 0., cw - 22., h), &p.style(t.text));
        }
        None => {}
    }
}

fn draw_vertical(c: &mut Canvas, pill: &Pill, size: Size, cx: &Cx, accent: Color, bars: &[f32; 5], time: f32) {
    let t = cx.theme;
    let mid = size.w / 2.;
    let one = |c: &mut Canvas, n: Now, y: f32| {
        let p = part(n, cx);
        glyph(c, n, &p, pt(mid, y + 9.), t);
        c.text_mid(&p.short, rect(0., y + 20., size.w, 16.), &TextStyle::new(10., t.text).medium().center());
    };
    match pill.main {
        Now::Idle | Now::Claude => {
            if pill.main == Now::Claude {
                typing(c, pt(mid, 20.), time, accent);
            }
            if cx.config.ledge.show_clock_when_idle {
                let now = Local::now();
                let hour = fmt::time_parts(now.hour(), 0, cx.config.clock_24h).0;
                let st = TextStyle::new(15., t.text).display().center();
                let y = size.h / 2. + if pill.main == Now::Claude { 10. } else { 0. };
                c.text_mid(hour.split(':').next().unwrap_or(""), rect(0., y - 18., size.w, 18.), &st);
                c.text_mid(&format!("{:02}", now.minute()), rect(0., y, size.w, 18.), &st.color(t.text_dim));
            }
            return;
        }
        Now::Music => disc(c, pt(mid, 26.), cx, accent),
        n => one(c, n, if pill.also.is_some() { 12. } else { (size.h - 38.) / 2. }),
    }
    match pill.also {
        Some(n) => one(c, n, size.h - 50.),
        None if pill.main == Now::Music => equaliser(c, pt(mid, size.h - 24.), bars, accent),
        None => {}
    }
}

/// A prompt with a caret that steps along: a coding session is at work.
fn typing(c: &mut Canvas, o: Point, time: f32, color: Color) {
    c.polyline(&[pt(o.x - 9., o.y - 4.), pt(o.x - 5., o.y), pt(o.x - 9., o.y + 4.)], 1.8, color);
    let at = (time * 2.5).rem_euclid(3.) as usize;
    for i in 0..3 {
        c.fill_rect(rect(o.x - 1. + i as f32 * 4.5, o.y + 2.5, 3.5, 2.), color.fade(if i == at { 1. } else { 0.3 }));
    }
}

/// Bar heights: the real sound when there is any, otherwise a gentle made-up motion.
pub fn bar_targets(s: &State, live: bool, time: f32) -> [f32; 5] {
    let playing = s.media.as_ref().is_some_and(|m| m.playing);
    if !playing {
        return [0.; 5];
    }
    if live && !s.spectrum.is_empty() {
        let n = s.spectrum.len();
        return std::array::from_fn(|i| {
            let (a, b) = (i * n / 5, ((i + 1) * n / 5).max(i * n / 5 + 1).min(n));
            s.spectrum.get(a..b).filter(|x| !x.is_empty()).map_or(0., |x| x.iter().sum::<f32>() / x.len() as f32)
        });
    }
    std::array::from_fn(|i| {
        let k = i as f32;
        let v = (time * (3.1 + k * 0.7) + k * 1.9).sin() * 0.5 + (time * (5.3 - k * 0.4) + k * 0.8).sin() * 0.3;
        0.42 + 0.5 * v * v.abs().sqrt().max(0.4)
    })
}
