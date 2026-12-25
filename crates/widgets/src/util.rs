use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::fmt;
use std::time::Duration;

/// Which control the pointer is on, with an eased 0..=1 highlight per control.
pub struct Hover<T> {
    hot: Option<T>,
    items: Vec<(T, Spring)>,
}
impl<T> Default for Hover<T> {
    fn default() -> Self {
        Hover { hot: None, items: vec![] }
    }
}
impl<T: Clone + PartialEq> Hover<T> {
    /// Returns true when the hot control changed.
    pub fn set(&mut self, hot: Option<T>) -> bool {
        if hot == self.hot {
            return false;
        }
        if let Some(h) = &hot {
            if !self.items.iter().any(|i| i.0 == *h) {
                self.items.push((h.clone(), Spring::new(0., SpringCfg::SNAPPY)));
            }
        }
        for (k, s) in &mut self.items {
            s.to(if Some(&*k) == hot.as_ref() { 1. } else { 0. });
        }
        self.hot = hot;
        true
    }
    pub fn hot(&self) -> Option<&T> {
        self.hot.as_ref()
    }
    pub fn value(&self, t: &T) -> f32 {
        self.items.iter().find(|i| i.0 == *t).map_or(0., |i| i.1.value.clamp(0., 1.))
    }
    /// Returns true while a highlight is still fading.
    pub fn update(&mut self, dt: f32, motion: f32) -> bool {
        let mut moving = false;
        for (_, s) in &mut self.items {
            moving |= step(s, dt, motion);
        }
        self.items.retain(|(_, s)| s.target > 0. || !s.settled());
        moving
    }
}

/// Steps a spring at the user's animation speed; 0 jumps to the end.
pub fn step(s: &mut Spring, dt: f32, motion: f32) -> bool {
    if motion <= 0. {
        let moved = s.value != s.target;
        s.jump(s.target);
        return moved;
    }
    s.step(dt * motion)
}

/// The colours one widget draws with.
#[derive(Clone, Copy)]
pub(crate) struct Ink {
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub accent: Color,
}

pub(crate) fn pad(r: Rect) -> f32 {
    (r.h.min(r.w) * 0.17).clamp(8., 16.)
}
pub(crate) fn ui(size: f32, color: Color) -> TextStyle {
    TextStyle::new(size, color)
}
/// Largest size up to `size` at which `s` fits in `w`.
pub(crate) fn fit(s: &str, st: TextStyle, w: f32) -> TextStyle {
    let full = measure(s, &st);
    if full <= w || full <= 0. { st } else { st.size((st.size * w / full * 0.99).max(7.)) }
}

/// For figures and headings.
pub(crate) fn display(size: f32, color: Color) -> TextStyle {
    TextStyle::new(size, color).display()
}
/// For labels.
pub(crate) fn label(size: f32, color: Color) -> TextStyle {
    TextStyle::new(size, color).label()
}
/// Text sitting on a baseline at `y`, so different sizes line up. Returns its width.
pub(crate) fn on_line(c: &mut Canvas, s: &str, x: f32, y: f32, st: TextStyle) -> f32 {
    let st = st.leading(1.);
    c.text(s, x, y - st.size * 0.84, &st).w
}
/// Height a [`heading`] takes, with the space under it.
pub(crate) const HEAD: f32 = 28.;
/// A card's heading: its name in italics over a ruled line, a note at the right. Returns the
/// room left below.
pub(crate) fn heading(c: &mut Canvas, b: Rect, title: &str, note: &str, k: &Ink) -> Rect {
    let line = rect(b.x, b.y - 4., b.w, 19.);
    let w = c.text_mid(note, line, &ui(11.5, k.dim).medium().right()).w;
    c.text_mid(title, rect(line.x, line.y, line.w - w - 8., line.h), &label(14.5, k.text));
    rule(c, b.x, b.y + 18., b.w, k);
    rect(b.x, b.y + HEAD, b.w, (b.h - HEAD).max(0.))
}
/// Hairline that starts with a short stroke of the accent.
pub(crate) fn rule(c: &mut Canvas, x: f32, y: f32, w: f32, k: &Ink) {
    // Space alone sets a heading apart in the Soft finish.
    if c.soft() {
        return;
    }
    c.fill_rect(rect(x, y, w, 1.), k.text.fade(0.16));
    c.fill_rect(rect(x, y - 0.5, 16_f32.min(w), 2.), k.accent);
}
/// Row of `n` cells with `t` of them filled; the cell in progress is filled part way.
pub(crate) fn cells(c: &mut Canvas, r: Rect, n: usize, t: f32, track: Color, fill: Color) {
    if c.soft() {
        return c.bar(rect(r.x, r.y + (r.h - r.h.min(5.)) / 2., r.w, r.h.min(5.)), t, track, fill);
    }
    let n = n.max(1);
    let gap = if r.w / n as f32 > 5. { 2. } else { 1. };
    let w = ((r.w - gap * (n - 1) as f32) / n as f32).max(0.5);
    for i in 0..n {
        let q = rect(r.x + (w + gap) * i as f32, r.y, w, r.h);
        let part = (t.clamp(0., 1.) * n as f32 - i as f32).clamp(0., 1.);
        c.fill_rect(q, track);
        c.fill_rect(rect(q.x, q.y, q.w * part, q.h), fill);
    }
}
/// Ink for something drawn on the accent.
pub(crate) fn on(accent: Color) -> Color {
    if accent.luma() > 0.5 { Color::hex(0x14110e) } else { Color::WHITE }
}

/// "Nothing here yet", said the same way by every widget: words at the left, the picture faint
/// at the right.
pub(crate) fn empty(c: &mut Canvas, r: Rect, i: Icon, title: &str, hint: &str, k: &Ink) {
    let b = r.inset(pad(r));
    let is = (b.h * 0.6).clamp(12., 34.);
    c.icon(i, rect(b.right() - is, b.bottom() - is, is, is), 1.4, k.faint.fade(0.8));
    let w = b.w - is - 8.;
    let y = if r.h > 130. { b.y } else { b.center().y - if hint.is_empty() { 10. } else { 18. } };
    c.text_in(title, rect(b.x, y, w, 20.), &fit(title, label(15., k.text), w));
    let st = ui(11.5, k.dim).lines(2).leading(1.25);
    c.text_in(hint, rect(b.x, y + 20., w, 30.), &st);
}

/// Small outlined key with an icon; the caller registers the hit.
pub(crate) fn round_button(c: &mut Canvas, r: Rect, i: Icon, size: f32, k: &Ink, hover: f32) {
    let rad = r.w.min(r.h) * 0.2;
    if c.soft() {
        c.fill_circle(r.center(), r.w.min(r.h) / 2., k.text.fade(lerp(0.12, 0.22, hover)));
    } else {
        c.fill_rrect(r, rad, k.text.fade(0.14 * hover));
        c.stroke_rrect(r, rad, 1., k.text.fade(lerp(0.26, 0.6, hover)));
    }
    c.icon(i, r.centered(size, size), 1.9, k.text.fade(lerp(0.85, 1., hover)));
}

pub(crate) fn time_text(h: u32, m: u32, cfg: &Config) -> String {
    let (t, ap) = fmt::time_parts(h, m, cfg.clock_24h);
    if ap.is_empty() { t } else { format!("{t} {ap}") }
}

pub(crate) fn until_minute() -> Redraw {
    use chrono::Timelike;
    let n = chrono::Local::now();
    let ms = (n.second() as u64 % 60) * 1000 + n.timestamp_subsec_millis() as u64 % 1000;
    // A hair late, so the clock has certainly turned when we wake.
    Redraw::In(Duration::from_millis(60_010 - ms.min(60_000)))
}
pub(crate) fn until_hour() -> Redraw {
    use chrono::Timelike;
    let n = chrono::Local::now();
    Redraw::In(Duration::from_secs(3601 - (n.minute() * 60 + n.second()) as u64))
}
pub(crate) fn until_second() -> Redraw {
    let ms = chrono::Local::now().timestamp_subsec_millis() as u64 % 1000;
    Redraw::In(Duration::from_millis(1005 - ms))
}
