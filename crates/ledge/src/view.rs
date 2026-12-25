//! A tiny immediate-mode toolkit for the ledge: controls draw themselves and register what a
//! click, drag or wheel on them does, so layout and behaviour live in one place.
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui as ui;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Stable name of a control plus an index for repeated ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Id(pub &'static str, pub u64);

/// What touching a control does.
#[derive(Clone)]
pub enum What {
    Act(Action),
    /// The owner handles it in `click`.
    Msg,
    /// A 0..=1 control along its width. `live` sends every move, otherwise only the release.
    Slide { v: f32, live: bool, f: Rc<dyn Fn(f32) -> Action> },
    /// Text entry: gets the click on press, so the caret lands under the pointer.
    Field,
    /// Swallows the pointer so whatever is underneath does not react.
    Block,
}

#[derive(Clone)]
pub struct Hit {
    pub r: Rect,
    pub id: Id,
    pub what: What,
    pub tip: &'static str,
    /// Sent when the control is dragged instead of clicked.
    pub drag: Option<Action>,
}

/// Collected results of an event.
#[derive(Default)]
pub struct Out {
    pub actions: Vec<Action>,
    pub go: Option<Tab>,
}
impl Out {
    pub fn push(&mut self, a: Action) {
        self.actions.push(a);
    }
    /// Sends a changed copy of the settings.
    pub fn config(&mut self, cx: &Cx, f: impl FnOnce(&mut Config)) {
        let mut c = cx.config.clone();
        f(&mut c);
        self.push(Action::SetConfig(Box::new(c)));
    }
}

/// Pointer state shared by everything on the ledge.
#[derive(Default)]
pub struct Touch {
    pub pointer: Option<Point>,
    pub hover: Option<Id>,
    /// Seconds the pointer has rested on `hover`.
    pub rest: f32,
    pressed: Option<(Hit, Point)>,
    /// Hover emphasis per control, easing in and out.
    glow: Vec<(Id, f32)>,
    /// Slider being dragged, or released so recently that the state may not have caught up.
    slide: Option<(Id, f32, f32)>,
}
impl Touch {
    pub fn busy(&self) -> bool {
        self.pressed.is_some()
    }
    pub fn glow(&self, id: Id) -> f32 {
        self.glow.iter().find(|g| g.0 == id).map_or(0., |g| g.1)
    }
    pub fn is_pressed(&self, id: Id) -> bool {
        self.pressed.as_ref().is_some_and(|p| p.0.id == id)
    }
    /// The value being dragged, when it is this slider's.
    pub fn sliding(&self, id: Id) -> Option<f32> {
        self.slide.filter(|s| s.0 == id).map(|s| s.1)
    }
    pub fn clear(&mut self) {
        *self = Touch { glow: std::mem::take(&mut self.glow), ..Default::default() };
    }
    fn frac(r: Rect, p: Point) -> f32 {
        ((p.x - r.x) / r.w.max(1.)).clamp(0., 1.)
    }
    pub fn moved(&mut self, p: Point, hits: &[Hit], out: &mut Out) {
        self.pointer = Some(p);
        if let Some((h, start)) = &self.pressed {
            if let What::Slide { live, f, .. } = &h.what {
                let v = Self::frac(h.r, p);
                self.slide = Some((h.id, v, f32::MAX));
                if *live {
                    out.push(f(v));
                }
            } else if h.drag.is_some() && (p.x - start.x).hypot(p.y - start.y) > 6. {
                out.actions.extend(h.drag.clone());
                self.pressed = None;
            }
            return;
        }
        self.retarget(hits);
    }
    /// Finds what is under the pointer again after the layout changed.
    pub fn retarget(&mut self, hits: &[Hit]) {
        if self.pressed.is_some() {
            return;
        }
        let now = self.pointer.and_then(|p| at(hits, p)).filter(|h| !matches!(h.what, What::Block)).map(|h| h.id);
        if now != self.hover {
            self.hover = now;
            self.rest = 0.;
        }
    }
    /// Returns a field that was pressed.
    pub fn down(&mut self, p: Point, hits: &[Hit], out: &mut Out) -> Option<Id> {
        self.pointer = Some(p);
        self.retarget(hits);
        let h = at(hits, p)?.clone();
        let field = matches!(h.what, What::Field).then_some(h.id);
        if let What::Slide { live, f, .. } = &h.what {
            let v = Self::frac(h.r, p);
            self.slide = Some((h.id, v, f32::MAX));
            if *live {
                out.push(f(v));
            }
        }
        self.pressed = Some((h, p));
        field
    }
    /// Returns a `Msg` control that was clicked.
    pub fn up(&mut self, p: Point, hits: &[Hit], out: &mut Out) -> Option<Id> {
        self.pointer = Some(p);
        let (h, _) = self.pressed.take()?;
        let id = h.id;
        let r = match h.what {
            What::Slide { f, live, .. } => {
                let v = self.slide.map_or(0., |s| s.1);
                self.slide = Some((id, v, 0.4));
                if !live {
                    out.push(f(v));
                }
                None
            }
            _ if at(hits, p).is_none_or(|x| x.id != id) => None,
            What::Act(a) => {
                out.push(a);
                None
            }
            What::Msg => Some(id),
            What::Field | What::Block => None,
        };
        self.retarget(hits);
        r
    }
    /// Wheel on a slider nudges it. True when something took the wheel.
    pub fn wheel(&mut self, p: Point, d: f32, hits: &[Hit], out: &mut Out) -> bool {
        let Some(Hit { id, what: What::Slide { v, live: true, f }, .. }) = at(hits, p) else { return false };
        let v = (self.sliding(*id).unwrap_or(*v) + d.signum() * 0.02).clamp(0., 1.);
        self.slide = Some((*id, v, 0.4));
        out.push(f(v));
        true
    }
    pub fn step(&mut self, dt: f32) -> bool {
        self.rest += dt;
        if let Some(s) = &mut self.slide {
            s.2 -= dt;
            if s.2 <= 0. {
                self.slide = None;
            }
        }
        let want = |g: &Id, hover: Option<Id>| if hover == Some(*g) { 1. } else { 0. };
        if let Some(h) = self.hover.filter(|h| self.glow.iter().all(|g| g.0 != *h)) {
            self.glow.push((h, 0.));
        }
        let mut moving = self.slide.is_some_and(|s| s.2 < 1.);
        let k = 1. - (-dt * 18.).exp();
        for (id, v) in &mut self.glow {
            let to = want(id, self.hover);
            if (to - *v).abs() > 0.01 {
                *v += (to - *v) * k;
                moving = true;
            } else {
                *v = to;
            }
        }
        self.glow.retain(|g| g.1 > 0. || self.hover == Some(g.0));
        moving
    }
}
/// Topmost control under `p`.
pub fn at(hits: &[Hit], p: Point) -> Option<&Hit> {
    hits.iter().rev().find(|h| h.r.contains(p))
}

/// Everything a tab needs to draw itself, in its own coordinates (0,0 = top left of the card).
pub struct Ui<'a> {
    pub c: &'a mut Canvas,
    pub cx: &'a Cx<'a>,
    pub t: &'a Theme,
    pub accent: Color,
    pub touch: &'a Touch,
    pub hits: &'a mut Vec<Hit>,
    /// Animation clock in seconds.
    pub time: f32,
    /// Set by anything that keeps moving on its own, so the scene asks for more frames.
    pub moving: &'a Cell<bool>,
    /// How far the card has opened, 0..=1.
    pub grow: f32,
    /// Area controls are visible in while scrolled.
    pub clip: Option<Rect>,
}
impl Ui<'_> {
    pub fn st(&self, size: f32) -> TextStyle {
        TextStyle::new(size, self.t.text)
    }
    pub fn dim(&self, size: f32) -> TextStyle {
        TextStyle::new(size, self.t.text_dim)
    }
    /// Registers a control and returns its hover emphasis.
    pub fn hot(&mut self, id: Id, r: Rect, what: What) -> f32 {
        self.hot_tip(id, r, what, "")
    }
    pub fn hot_tip(&mut self, id: Id, r: Rect, what: What, tip: &'static str) -> f32 {
        let r = self.clip.map_or(r, |c| intersect(r, c));
        if r.w > 0. && r.h > 0. {
            self.hits.push(Hit { r, id, what, tip, drag: None });
        }
        self.touch.glow(id)
    }
    pub fn icon_btn(&mut self, id: Id, r: Rect, icon: Icon, size: f32, tip: &'static str, what: What) {
        let g = self.hot_tip(id, r, what, tip);
        ui::icon_button(self.c, r, icon, size, self.t.text_dim.mix(self.t.text, g), g, self.t);
    }
    pub fn pill(&mut self, id: Id, r: Rect, label: &str, primary: bool, what: What) {
        let g = self.hot(id, r, what);
        ui::pill(self.c, r, label, self.t, primary, g);
    }
    /// Pill with an icon in front of the label.
    pub fn icon_pill(&mut self, id: Id, r: Rect, icon: Icon, label: &str, primary: bool, what: What) {
        let g = self.hot(id, r, what);
        let (bg, fg) = if primary {
            (self.t.text.fade(lerp(0.92, 1., g)), if self.t.light { Color::WHITE } else { Color::hex(0x0b0b0c) })
        } else {
            (self.t.card.mix(self.t.card_hover, g), self.t.text)
        };
        let soft = self.c.soft();
        self.c.fill_rrect(r, if soft { r.h / 2. } else { 6. }, bg);
        if !primary && !soft {
            self.c.stroke_rrect(r, 6., 1., self.t.text.fade(lerp(0.26, 0.5, g)));
        }
        let st = TextStyle::new(12.5, fg).medium();
        let w = measure(label, &st) + 20.;
        let x = r.x + (r.w - w) / 2.;
        self.c.icon(icon, rect(x, r.y + (r.h - 14.) / 2., 14., 14.), 2., fg);
        self.c.text_mid(label, rect(x + 20., r.y, w, r.h), &st);
    }
    /// Slider with the shared look; returns the value on screen, which is the drag's while dragging.
    pub fn slider(&mut self, id: Id, r: Rect, v: f32, fill: Color, live: bool, f: impl Fn(f32) -> Action + 'static) -> f32 {
        let v = self.touch.sliding(id).unwrap_or(v).clamp(0., 1.);
        let g = self.hot(id, r, What::Slide { v, live, f: Rc::new(f) });
        let g = if self.touch.is_pressed(id) { 1. } else { g };
        ui::slider(self.c, r, v, g, self.t, fill);
        v
    }
    /// One line of text; if it does not fit it glides to its end and back.
    pub fn marquee(&mut self, s: &str, r: Rect, st: &TextStyle) {
        let over = measure(s, st) - r.w;
        if over <= 0.5 || self.cx.config.motion <= 0. {
            self.c.text_mid(s, r, st);
            return;
        }
        self.moving.set(true);
        let (rest, travel) = (2.2, over / 28.);
        let t = self.time % (2. * (rest + travel));
        let k = if t < rest {
            0.
        } else if t < rest + travel {
            (t - rest) / travel
        } else if t < 2. * rest + travel {
            1.
        } else {
            1. - (t - 2. * rest - travel) / travel
        };
        self.c.scoped(|c| {
            c.clip_rrect(r, 0.);
            c.text_mid(s, rect(r.x - over * ease_in_out(k), r.y, r.w + over + 4., r.h), st);
        });
    }
    /// Friendly placeholder for a tab with nothing in it.
    pub fn empty(&mut self, r: Rect, icon: Icon, title: &str, body: &str) {
        let s = (r.h * 0.5).clamp(24., 64.);
        let y = r.y + (r.h - 62.) / 2.;
        self.c.icon(icon, rect(r.right() - s - 14., r.y + (r.h - s) / 2., s, s), 1.1, self.t.text_faint.fade(0.55));
        let w = r.w - s - 46.;
        self.c.text_mid(title, rect(r.x + 12., y, w, 26.), &self.st(18.).label());
        self.c.text_in(body, rect(r.x + 12., y + 28., w, 36.), &self.dim(12.5).lines(2).leading(1.3));
    }
    /// Draws `f` inside `r`, moved up by the scroll position. `f` gets the shifted top.
    pub fn scrolled(&mut self, r: Rect, s: &Scroll, content: f32, f: impl FnOnce(&mut Ui, f32)) {
        s.max.set((content - r.h).max(0.));
        let y = r.y - s.pos.min(s.max.get());
        let outer = self.clip.replace(r);
        self.c.save();
        self.c.clip_rrect(r, 4.);
        f(self, y);
        self.c.restore();
        self.clip = outer;
        if s.max.get() > 0. {
            let h = (r.h * r.h / content).max(18.);
            let y = r.y + (r.h - h) * (s.pos / s.max.get()).clamp(0., 1.);
            self.c.fill_rrect(rect(r.right() + 4., y, 3., h), 1.5, self.t.text_faint.fade(0.6));
        }
    }
    /// The sideways version of [`Ui::scrolled`]; `f` gets the shifted left edge.
    pub fn scrolled_x(&mut self, r: Rect, s: &Scroll, content: f32, f: impl FnOnce(&mut Ui, f32)) {
        s.max.set((content - r.w).max(0.));
        let x = r.x - s.pos.min(s.max.get());
        let outer = self.clip.replace(r);
        self.c.save();
        self.c.clip_rrect(r, 4.);
        f(self, x);
        self.c.restore();
        self.clip = outer;
    }
    pub fn close_x(&mut self, id: Id, center: Point, shown: f32, tip: &'static str, what: What) {
        if shown < 0.02 {
            return;
        }
        let r = rect(center.x - 10., center.y - 10., 20., 20.);
        let g = self.hot_tip(id, r, what, tip);
        let bg = if self.t.light { Color::hex(0xe2e2e6) } else { Color::hex(0x3a3a3d) };
        self.c.fill_rrect(rect(center.x - 8.5, center.y - 8.5, 17., 17.), 4., bg.mix(self.t.bad, g).fade(shown));
        let k = self.t.text.mix(Color::WHITE, g).fade(shown);
        let d = 2.9;
        self.c.line(pt(center.x - d, center.y - d), pt(center.x + d, center.y + d), 1.5, k);
        self.c.line(pt(center.x + d, center.y - d), pt(center.x - d, center.y + d), 1.5, k);
    }
}
pub fn intersect(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    rect(x, y, (a.right().min(b.right()) - x).max(0.), (a.bottom().min(b.bottom()) - y).max(0.))
}

/// Smooth scrolling along one axis. The extent is learnt while drawing.
#[derive(Default)]
pub struct Scroll {
    pub pos: f32,
    to: f32,
    max: Cell<f32>,
}
impl Scroll {
    /// `d` in wheel notches, positive = up.
    pub fn wheel(&mut self, d: f32) -> bool {
        self.by(-d * 54.)
    }
    pub fn by(&mut self, d: f32) -> bool {
        self.to = (self.to + d).clamp(0., self.max.get());
        self.max.get() > 0.
    }
    /// Brings `a..b` (content coordinates) into a view of size `view`.
    pub fn reveal(&mut self, a: f32, b: f32, view: f32) {
        self.to = self.to.clamp((b - view).max(0.), a.max(0.));
    }
    pub fn at_end(&self) -> bool {
        self.to >= self.max.get() - 1.
    }
    pub fn end(&mut self) {
        self.to = self.max.get();
    }
    pub fn reset(&mut self) {
        self.pos = 0.;
        self.to = 0.;
    }
    pub fn step(&mut self, dt: f32) -> bool {
        self.to = self.to.clamp(0., self.max.get());
        let d = self.to - self.pos;
        if d.abs() < 0.3 {
            self.pos = self.to;
            return false;
        }
        self.pos += d * (1. - (-dt * 16.).exp());
        true
    }
}

/// Text field with a box around it that remembers where it was drawn.
pub struct Input {
    pub field: ui::TextField,
    r: Cell<Rect>,
    st: RefCell<TextStyle>,
}
impl Input {
    pub fn new(placeholder: &str) -> Self {
        Input { field: ui::TextField::new(placeholder), r: Cell::default(), st: RefCell::new(TextStyle::new(13., Color::WHITE)) }
    }
    pub fn draw(&self, ui: &mut Ui, id: Id, r: Rect, icon: Option<Icon>) {
        let f = self.field.focused;
        let g = ui.hot(id, r, What::Field);
        let soft = ui.c.soft();
        ui.c.fill_rrect(r, if soft { r.h / 2. } else { 6. }, ui.t.card.mix(ui.t.card_hover, g * 0.6));
        // A line to write on; it takes the accent while typing.
        let line = if f { ui.accent } else { ui.t.text.fade(lerp(0.3, 0.55, g)) };
        if !soft {
            ui.c.fill_rect(rect(r.x, r.bottom() - 1.5, r.w, 1.5), line);
        } else if f {
            ui.c.stroke_rrect(r, r.h / 2., 1.5, line);
        }
        let mut inner = r.inset_xy(if soft { 13. } else { 10. }, 0.);
        if let Some(i) = icon {
            ui.c.icon(i, rect(inner.x, r.y + (r.h - 14.) / 2., 14., 14.), 2., ui.t.text_dim);
            inner = rect(inner.x + 21., r.y, inner.w - 21., r.h);
        }
        let st = ui.st(13.);
        self.r.set(inner);
        *self.st.borrow_mut() = st;
        if f && ui.cx.config.motion > 0. {
            ui.moving.set(true);
        }
        let blink = ui.cx.config.motion <= 0. || ui.time.fract() < 0.55;
        self.field.draw(ui.c, inner, &st, ui.t, ui.accent, blink);
    }
    pub fn click(&mut self, p: Point) {
        let (r, st) = (self.r.get(), *self.st.borrow());
        self.field.click(p.x, r, &st);
    }
    /// Routes a key; `Some` when the field used it. Copying is answered here.
    pub fn key(&mut self, e: &Event, out: &mut Out) -> Option<ui::FieldResult> {
        match self.field.event(e) {
            ui::FieldResult::Ignored => None,
            ui::FieldResult::Copy(s) => {
                out.push(Action::CopyText(s));
                Some(ui::FieldResult::Moved)
            }
            r => Some(r),
        }
    }
    /// Takes the trimmed text out if there is any.
    pub fn take(&mut self) -> Option<String> {
        let s = self.field.text.trim().to_string();
        self.field.clear();
        (!s.is_empty()).then_some(s)
    }
}

/// QR code on a white card.
pub fn qr(c: &mut Canvas, r: Rect, modules: &[bool], n: usize) {
    c.fill_rrect(r, 5., Color::WHITE);
    if n == 0 || modules.len() < n * n {
        return;
    }
    let q = r.inset(r.w * 0.075);
    let s = q.w / n as f32;
    // One path for all modules, so neighbours share edges without hairline seams.
    let mut b = PathBuilder::new();
    for (i, _) in modules[..n * n].iter().enumerate().filter(|m| *m.1) {
        let (x, y) = (q.x + (i % n) as f32 * s, q.y + (i / n) as f32 * s);
        b.move_to(x, y).line_to(x + s, y).line_to(x + s, y + s).line_to(x, y + s).close();
    }
    c.fill_path(&b.build(), Color::hex(0x101012));
}
/// Keeps both ends of a long name: "Tide tables 20….pdf".
pub fn middle(s: &str, st: &TextStyle, w: f32) -> String {
    if measure(s, st) <= w {
        return s.to_string();
    }
    let ch: Vec<char> = s.chars().collect();
    let tail: String = ch[ch.len().saturating_sub(5)..].iter().collect();
    let (mut lo, mut hi) = (1, ch.len().min(120));
    while lo < hi {
        let m = (lo + hi).div_ceil(2);
        let t: String = ch[..m].iter().chain(&['…']).collect::<String>() + &tail;
        if measure(&t, st) <= w { lo = m } else { hi = m - 1 }
    }
    ch[..lo].iter().chain(&['…']).collect::<String>() + &tail
}
