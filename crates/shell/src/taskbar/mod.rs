//! The taskbar: a bar along the screen edge or a dock floating off it.
//!
//! `slots` decides what is on the bar and where, `geo` maps that to the bottom, left or right
//! edge, `paint` draws it, `act` turns clicks into actions, `widgets` holds the live widgets.
mod act;
mod geo;
mod paint;
mod slots;
#[cfg(test)]
mod tests;
mod widgets;

use crate::common::*;
use chrono::{Local, Timelike};
use geo::{Geo, GAP, TRIGGER};
use toplark_gfx::*;
use toplark_model::*;
use slots::{Item, Slot};
use std::time::{Duration, Instant};

const TIP_DELAY: f32 = 0.45;
const PREVIEW_DELAY: f32 = 0.4;
/// Time to move from the bar to the preview above it.
const PREVIEW_GRACE: f32 = 0.3;
const HIDE_DELAY: f32 = 0.45;
/// How long a dragged file rests on an app before its window comes forward.
const SPRING_LOAD: f32 = 0.6;

struct Press {
    item: Item,
    button: Button,
    /// Pointer along the bar, relative to its middle.
    u: f32,
}

/// One bar on one monitor. The app keeps its window centred on the screen edge the bar is on.
pub struct Taskbar {
    monitor: String,
    primary: bool,
    geo: Geo,
    slots: Vec<Slot>,
    hidden: Vec<String>,
    /// Pointer along the bar relative to the window's middle, so it survives window resizes.
    ptr_u: f32,
    ptr: Option<Point>,
    over: Option<Item>,
    over_cell: Option<usize>,
    rest: f32,
    dock: Spring,
    shown: Spring,
    away: f32,
    held: bool,
    tray_open: bool,
    chevron: Spring,
    popup: bool,
    popup_k: Spring,
    tip: Spring,
    tip_of: Option<(Item, String)>,
    preview: Option<String>,
    preview_left: Option<f32>,
    /// Clicked item: no preview or tooltip until the pointer moves to another one.
    quiet: Option<Item>,
    press: Option<Press>,
    drag: Option<String>,
    order: Option<Vec<String>>,
    file_over: Option<(Item, f32)>,
    volume: Option<(f32, Instant)>,
    particles: toplark_ui::Particles,
    out: Vec<Action>,
}

impl Taskbar {
    /// `monitor` is the device name; only its windows are shown when bars are on every screen.
    pub fn new(monitor: String, primary: bool) -> Self {
        let snappy = |v| Spring::new(v, SpringCfg::SNAPPY);
        Taskbar {
            monitor,
            primary,
            geo: Geo::default(),
            slots: vec![],
            hidden: vec![],
            ptr_u: 0.,
            ptr: None,
            over: None,
            over_cell: None,
            rest: 0.,
            dock: snappy(0.),
            shown: Spring::new(1., SpringCfg { stiffness: 260., damping: 30. }),
            away: 10.,
            held: false,
            tray_open: false,
            chevron: snappy(0.),
            popup: false,
            popup_k: snappy(0.),
            tip: snappy(0.),
            tip_of: None,
            preview: None,
            preview_left: None,
            quiet: None,
            press: None,
            drag: None,
            order: None,
            file_over: None,
            volume: None,
            particles: Default::default(),
            out: vec![],
        }
    }

    /// Thickness windows should not cover: 0 while the bar hides itself.
    pub fn reserved(&self, cx: &Cx) -> f32 {
        let cfg = &cx.config.taskbar;
        if cfg.auto_hide || cfg.hide_over_maximized {
            return 0.;
        }
        let h = Geo::new(cfg.side, cfg.shape, cfg.height).h;
        if cfg.shape == Shape::Floating { h + 2. * GAP } else { h }
    }
    /// Keep the bar out and its preview open: set while the pointer is in a preview, menu or
    /// Start panel that belongs to this bar.
    pub fn hold(&mut self, on: bool) {
        if self.held && !on && self.ptr.is_none() {
            self.away = 0.;
            if self.preview.is_some() {
                self.preview_left = Some(0.);
            }
        }
        self.held = on;
    }
    /// The app calls this when the preview was closed by something other than this bar.
    pub fn preview_closed(&mut self) {
        self.preview = None;
        self.preview_left = None;
    }
    /// Where an app's button is, in window coordinates (minimise animations aim here).
    pub fn app_rect(&self, group: &str) -> Option<Rect> {
        let s = self.slot(&Item::App(group.into())).or_else(|| self.slot(&Item::More).filter(|_| self.hidden.iter().any(|h| h == group)))?;
        Some(self.cell(s))
    }
    /// Id of the n-th app on the bar, for Win+1 to Win+0.
    pub fn nth_app(&self, n: usize, cx: &Cx) -> Option<String> {
        self.app_ids(cx).into_iter().nth(n)
    }

    fn cell(&self, s: &Slot) -> Rect {
        let g = &self.geo;
        g.rect(s.u + s.shift.value, g.gap(), s.w, g.h + g.off(s.center()))
    }
    fn tucks(&self, cx: &Cx) -> bool {
        let cfg = &cx.config.taskbar;
        cfg.auto_hide || (cfg.hide_over_maximized && cx.state.maximized)
    }
    fn wants_out(&self, cx: &Cx) -> bool {
        !self.tucks(cx) || self.ptr.is_some() || self.held || self.popup || self.drag.is_some() || self.file_over.is_some() || self.away < HIDE_DELAY
    }
    /// Whether a point reaches the bar, its hidden trigger strip or its popup.
    fn solid(&self, p: Point, cx: &Cx) -> bool {
        let (u, v) = self.geo.uv(p);
        if self.geo.slide > 0.5 && !self.wants_out(cx) {
            return v < TRIGGER && u >= self.geo.a && u < self.geo.b;
        }
        self.geo.contains(u, v) || (self.popup && self.in_popup(p, cx))
    }
    /// Inside the popup or the strip that joins it to the bar.
    fn in_popup(&self, p: Point, cx: &Cx) -> bool {
        self.popup_rect(cx).inset(-10.).contains(p)
    }
    fn set_over(&mut self, over: Option<Item>) {
        if over == self.over {
            return;
        }
        if self.quiet.is_some() && over != self.quiet {
            self.quiet = None;
        }
        self.over = over;
        self.rest = 0.;
        // A shown preview follows the pointer to the next app, and goes when it is over anything else.
        if self.preview.is_some() && !matches!(self.over, Some(Item::App(_))) {
            self.preview_left = Some(0.);
        }
    }
    fn hide_preview(&mut self) -> Option<Action> {
        self.preview_left = None;
        self.preview.take().map(|_| Action::HidePreview)
    }
    fn leave(&mut self) {
        self.ptr = None;
        self.over_cell = None;
        self.set_over(None);
        self.press = None;
        if self.preview.is_some() {
            self.preview_left = Some(0.);
        }
        self.away = 0.;
    }
    /// Reorders pins under the dragged icon.
    fn drag_to(&mut self, u: f32, cx: &Cx) {
        let Some(id) = &self.drag else { return };
        let mut order = self.order.clone().unwrap_or_else(|| Taskbar::pinned_ids(cx));
        let at = self
            .slots
            .iter()
            .filter(|s| matches!(&s.item, Item::App(a) if a != id && order.contains(a)))
            .filter(|s| s.center() < u)
            .count();
        order.retain(|x| x != id);
        order.insert(at.min(order.len()), id.clone());
        self.order = Some(order);
    }
    /// Volume the wheel works from: state lags a little behind fast turns.
    fn wheel_volume(&mut self, d: f32, cx: &Cx) -> Action {
        let base = match self.volume {
            Some((v, t)) if t.elapsed() < Duration::from_millis(700) => v,
            _ => cx.state.audio.volume,
        };
        let v = ((base + d * 0.02) * 100.).round() / 100.;
        let v = v.clamp(0., 1.);
        self.volume = Some((v, Instant::now()));
        self.rest = TIP_DELAY;
        Action::SetVolume(v)
    }
}

impl Scene for Taskbar {
    fn window(&self, cx: &Cx) -> Size {
        if self.slots.is_empty() {
            // Not laid out yet: work it out on a copy that is thrown away.
            let mut t = Taskbar::new(self.monitor.clone(), self.primary);
            t.layout(0., cx);
            return t.geo.window();
        }
        self.geo.window()
    }
    fn hit(&self, p: Point, cx: &Cx) -> bool {
        self.solid(p, cx)
    }
    fn event(&mut self, e: &Event, cx: &Cx) -> Vec<Action> {
        if self.slots.is_empty() {
            self.layout(0., cx);
        }
        match e {
            Event::Move(p) => {
                let (u, _) = self.geo.uv(*p);
                let mid = self.geo.len / 2.;
                if let Some(pr) = &self.press {
                    let far = (u - mid - pr.u).abs() > 5.;
                    if let (Item::App(id), Button::Left, true, None) = (&pr.item, pr.button, far, &self.drag) {
                        if cx.state.taskbar.iter().any(|g| g.id == *id && g.pinned) {
                            self.drag = Some(id.clone());
                            self.set_over(None);
                        }
                    }
                }
                if self.drag.is_some() {
                    self.ptr_u = u - mid;
                    self.ptr = Some(*p);
                    self.drag_to(u, cx);
                    return self.hide_preview().into_iter().collect();
                }
                self.over_cell = self.popup_at(*p, cx);
                if !self.solid(*p, cx) {
                    if self.ptr.is_some() {
                        self.leave();
                    }
                    return vec![];
                }
                self.ptr = Some(*p);
                let over = self.item_at(*p);
                if self.over_cell.is_none() {
                    self.ptr_u = u - mid;
                }
                self.set_over(over);
            }
            Event::Leave => {
                if self.drag.is_none() {
                    self.leave();
                }
            }
            Event::Down(p, b) => {
                if self.popup && !self.in_popup(*p, cx) && self.item_at(*p) != Some(Item::More) {
                    self.popup = false;
                }
                self.over_cell = self.popup_at(*p, cx);
                let (u, _) = self.geo.uv(*p);
                self.press = match self.over_cell {
                    Some(i) => Some(Press { item: Item::App(self.hidden[i].clone()), button: *b, u: u - self.geo.len / 2. }),
                    None => self.item_at(*p).map(|item| Press { item, button: *b, u: u - self.geo.len / 2. }),
                };
                if self.press.is_none() && self.solid(*p, cx) && *b == Button::Right {
                    // The bar's own menu opens on release, from the empty places between items.
                    self.press = Some(Press { item: Item::Sep, button: *b, u: 0. });
                }
            }
            Event::Up(p, b) => {
                let press = self.press.take();
                if self.drag.take().is_some() {
                    self.set_over(self.item_at(*p));
                    let order = self.order.clone().unwrap_or_default();
                    return if order != Taskbar::pinned_ids(cx) { vec![Action::ReorderPins(order)] } else { vec![] };
                }
                let Some(pr) = press.filter(|pr| pr.button == *b) else { return vec![] };
                let cell = self.popup_at(*p, cx);
                let now = match cell {
                    Some(i) => Item::App(self.hidden[i].clone()),
                    None => self.item_at(*p).unwrap_or(Item::Sep),
                };
                if now != pr.item || !self.solid(*p, cx) {
                    return vec![];
                }
                self.quiet = Some(now.clone());
                let mut v: Vec<Action> = self.hide_preview().into_iter().collect();
                let anchor = match cell {
                    Some(i) => self.popup_cell(i, cx),
                    None => self.slot(&now).filter(|_| now != Item::Sep).map_or(rect(p.x, p.y, 1., 1.), |s| self.cell(s)),
                };
                v.extend(self.activate(&now, *b, *p, anchor, cx));
                return v;
            }
            Event::Wheel(p, d) => {
                let on = self.item_at(*p);
                if matches!(on, Some(Item::Quick | Item::Music | Item::Widget(TaskbarWidget::Music))) {
                    self.quiet = None;
                    return vec![self.wheel_volume(*d, cx)];
                }
            }
            Event::DragOver(p, _) => {
                self.ptr = Some(*p);
                let it = self.item_at(*p);
                if self.file_over.as_ref().map(|f| &f.0) != it.as_ref() {
                    self.file_over = it.map(|i| (i, 0.));
                }
            }
            Event::DragLeave => {
                self.file_over = None;
                self.leave();
            }
            Event::Drop(_, files) => {
                self.file_over = None;
                self.leave();
                // Programs and shortcuts become pins; other files belong in the window that came forward.
                return files
                    .iter()
                    .filter(|f| f.extension().and_then(|e| e.to_str()).is_some_and(|e| ["exe", "lnk", "url", "appref-ms"].contains(&e.to_ascii_lowercase().as_str())))
                    .map(|f| Action::PinApp(f.to_string_lossy().into_owned()))
                    .collect();
            }
            Event::Key(Key::Escape, _) | Event::Blur => self.popup = false,
            _ => {}
        }
        vec![]
    }

    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        // An order set by dragging holds until the taskbar service reports it, or something else changed.
        if let (Some(o), None) = (&self.order, &self.drag) {
            let pins = Taskbar::pinned_ids(cx);
            if pins == *o || pins.len() != o.len() || !pins.iter().all(|p| o.contains(p)) {
                self.order = None;
            }
        }
        if let Some(d) = &self.drag {
            if !cx.state.taskbar.iter().any(|g| g.id == *d) {
                self.drag = None;
            }
        }
        if self.ptr.is_none() {
            self.away = (self.away + dt).min(10.);
        }
        let near = self.ptr.is_some() && self.over_cell.is_none() && self.drag.is_none() && cx.config.taskbar.dock_zoom > 1.;
        let out = self.wants_out(cx);
        let mut moving = approach(&mut self.dock, near, dt, cx);
        moving |= approach(&mut self.shown, out, dt, cx);
        moving |= approach(&mut self.chevron, self.tray_open, dt, cx);
        moving |= approach(&mut self.popup_k, self.popup && !self.hidden.is_empty(), dt, cx);
        moving |= self.layout(dt, cx);
        for i in 0..self.slots.len() {
            let s = &self.slots[i];
            let on = self.drag.is_none()
                && (self.over.as_ref() == Some(&s.item) || self.file_over.as_ref().is_some_and(|f| f.0 == s.item) || (self.popup && s.item == Item::More));
            moving |= approach(&mut self.slots[i].glow, on, dt, cx);
        }
        let mut next = if moving { Redraw::Now } else { Redraw::Idle };
        let mut wait = |t: f32, limit: f32| next = next.min(Redraw::In(Duration::from_secs_f32((limit - t).max(0.) + 0.004)));

        // Tooltip and preview after a rest.
        self.rest += dt;
        let quiet = self.over.is_some() && self.over == self.quiet;
        let app = match &self.over {
            Some(Item::App(id)) if !quiet && cx.config.taskbar.previews => {
                cx.state.taskbar.iter().find(|g| g.id == *id && !self.windows_of(g, cx).is_empty()).map(|g| g.id.clone())
            }
            _ => None,
        };
        if let Some(id) = &app {
            if self.preview.as_ref() == Some(id) {
                self.preview_left = None;
            } else {
                // Once one preview is up the next app's follows at once.
                let delay = if self.preview.is_some() { 0.08 } else { PREVIEW_DELAY };
                if self.rest >= delay {
                    if let Some(s) = self.slot(&Item::App(id.clone())) {
                        self.out.push(Action::ShowPreview { group: id.clone(), anchor: self.cell(s) });
                        self.preview = Some(id.clone());
                        self.preview_left = None;
                    }
                } else {
                    wait(self.rest, delay);
                }
            }
        } else if self.preview.is_some() && self.preview_left.is_none() && self.over.is_some() {
            self.preview_left = Some(0.);
        }
        if let Some(t) = self.preview_left.as_mut().filter(|_| !self.held) {
            *t += dt;
            if *t >= PREVIEW_GRACE {
                self.preview_left = None;
                self.preview = None;
                self.out.push(Action::HidePreview);
            } else {
                wait(*t, PREVIEW_GRACE);
            }
        }
        let text = self.over.as_ref().filter(|_| !quiet && app.is_none() && self.popup_k.target < 0.5).map(|i| (i.clone(), self.tip_text(i, cx))).filter(|t| !t.1.is_empty());
        // The tooltip goes back from the volume being set to the usual summary.
        if let Some(t) = self.volume.map(|v| v.1.elapsed().as_secs_f32()).filter(|t| *t < 1.5 && self.over == Some(Item::Quick)) {
            wait(t, 1.55);
        }
        let ready = text.is_some() && (self.rest >= TIP_DELAY || self.tip.value > 0.4);
        if text.is_some() && !ready {
            wait(self.rest, TIP_DELAY);
        }
        if ready {
            self.tip_of = text;
        }
        let tip_moves = approach(&mut self.tip, ready, dt, cx);

        // Dragging something onto a button and waiting raises that window; over the end it shows the desktop.
        if let Some((item, t)) = &mut self.file_over {
            let before = *t;
            *t += dt;
            if before < SPRING_LOAD && *t >= SPRING_LOAD {
                match item {
                    Item::App(id) => {
                        if let Some(w) = cx.state.taskbar.iter().find(|g| g.id == *id).and_then(|g| g.windows.first()) {
                            self.out.push(Action::FocusWindow(w.hwnd));
                        }
                    }
                    Item::Desktop => self.out.push(Action::ShowDesktop),
                    _ => {}
                }
            } else if *t < SPRING_LOAD {
                wait(*t, SPRING_LOAD);
            }
        }
        if self.tucks(cx) && self.ptr.is_none() && !self.held && self.away < HIDE_DELAY {
            wait(self.away, HIDE_DELAY);
        }

        let visible = self.shown.value > 0.01;
        if visible {
            if cx.config.taskbar.show_clock || cx.config.taskbar.widgets.contains(&TaskbarWidget::NextEvent) {
                let n = Local::now();
                let left = 60_000 - (n.second() * 1000 + n.timestamp_subsec_millis()).min(59_999);
                next = next.min(Redraw::In(Duration::from_millis(left as u64 + 15)));
            }
            for w in cx.config.taskbar.widgets.iter().take(3) {
                next = next.min(widgets::wakes(*w, cx));
            }
        }
        // Theme particles only drift while the pointer is here: a bar that is always on screen
        // must not keep the processor awake.
        if visible && self.ptr.is_some() && self.particles.update(dt * cx.config.motion.max(0.), cx.theme) {
            next = Redraw::Now;
        }
        if tip_moves { Redraw::Now } else { next }
    }
    fn poll(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.out)
    }
    fn draw(&mut self, c: &mut Canvas, cx: &Cx) {
        if self.slots.is_empty() {
            self.layout(0., cx);
        }
        self.paint(c, cx);
    }
    fn cursor(&self, p: Point, cx: &Cx) -> Cursor {
        if self.drag.is_none() && (self.item_at(p).is_some() || self.popup_at(p, cx).is_some()) { Cursor::Hand } else { Cursor::Arrow }
    }
}
