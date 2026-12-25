//! Start: search, pinned tiles and folders, every app from A to Z, recent files, power.
//!
//! `layout` works out every target, `actions` says what they do, `draw` paints them, `pins`
//! edits the tiles. This file holds the state and the input handling.
mod actions;
mod draw;
mod layout;
mod pins;
#[cfg(test)]
mod tests;

use crate::common::*;
use crate::palette::Row;
use layout::{Load, T};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::{FieldResult, TextField};
use pins::Spot;
use std::time::Duration;

/// Start menu.
pub struct Start {
    field: TextField,
    name: TextField,
    /// Index of the open folder.
    folder: Option<usize>,
    folder_k: Spring,
    jump: bool,
    /// Indices into `State::apps`, A to Z, and the fingerprint they were made from.
    order: Vec<usize>,
    order_key: u64,
    items: Vec<(T, Rect)>,
    sel: Option<T>,
    /// The highlight came from the keyboard and is drawn with an outline.
    by_key: bool,
    /// Button beside a search result the pointer is on; the result itself stays chosen.
    over_deed: Option<usize>,
    press: Option<(T, Point)>,
    drag: Option<(Load, Point)>,
    spot: Option<Spot>,
    /// Where each tile is on its way to its place.
    tiles: Vec<(String, Spring, Spring)>,
    list: Scroll,
    grid: Scroll,
    found: Scroll,
    results: Vec<Row>,
    results_key: Option<(String, u64)>,
    intro: Spring,
    blink: f32,
    /// A menu of ours is open, so losing focus does not mean the user left.
    menu: bool,
    user: String,
    cache: PanelCache,
}

impl Default for Start {
    fn default() -> Self {
        Start::new()
    }
}

impl Start {
    pub fn new() -> Self {
        let snappy = |v| Spring::new(v, SpringCfg::SNAPPY);
        let mut s = Start {
            field: TextField::new("Search apps, settings and files"),
            name: TextField::new("Folder name"),
            folder: None,
            folder_k: snappy(0.),
            jump: false,
            order: vec![],
            order_key: 0,
            items: vec![],
            sel: None,
            by_key: false,
            over_deed: None,
            press: None,
            drag: None,
            spot: None,
            tiles: vec![],
            list: Default::default(),
            grid: Default::default(),
            found: Default::default(),
            results: vec![],
            results_key: None,
            intro: snappy(0.),
            blink: 0.,
            menu: false,
            user: std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default(),
            cache: Default::default(),
        };
        s.open();
        s
    }
    /// Back to a fresh panel; call when showing an instance again.
    pub fn open(&mut self) {
        self.field.clear();
        self.field.focus();
        self.name.focused = false;
        (self.folder, self.jump, self.sel, self.drag, self.press, self.menu) = (None, false, None, None, None, false);
        self.list.reset();
        self.grid.reset();
        self.intro.jump(0.);
        self.intro.to(1.);
    }

    /// Moves the highlight to the nearest target in a direction.
    fn go(&mut self, dx: f32, dy: f32, cx: &Cx) {
        self.by_key = true;
        if self.searching() {
            let n = self.results.len() as i32;
            let cur = if let Some(T::Result(i)) = self.sel { i as i32 } else { -1 };
            let next = (1..=n).map(|k| (cur + dy as i32 * k).rem_euclid(n) as usize).find(|i| matches!(self.results[*i], Row::Item(_)));
            if let Some(i) = next {
                self.sel = Some(T::Result(i));
            }
        } else {
            let inside = self.folder.is_some();
            let ok = |t: &T| if inside { matches!(t, T::Inside(_)) } else { t.keyboard() && !matches!(t, T::Inside(_)) };
            let from = self.sel.filter(|s| ok(s)).and_then(|s| self.rect_of(s));
            let next = match from {
                None => [T::Inside(0), T::Pin(0), T::Listed(0)].into_iter().find(|t| ok(t) && self.rect_of(*t).is_some()),
                Some(a) => {
                    let gap = |a0: f32, a1: f32, b0: f32, b1: f32| (b0 - a1).max(a0 - b1).max(0.);
                    let (ac, near) = (a.center(), |a: f32, b: f32| (a - b).abs() * 0.05);
                    let cost = |b: &Rect| {
                        let bc = b.center();
                        let (ahead, off) = if dx != 0. {
                            ((bc.x - ac.x) * dx, gap(a.y, a.bottom(), b.y, b.bottom()) + near(bc.y, ac.y))
                        } else {
                            ((bc.y - ac.y) * dy, gap(a.x, a.right(), b.x, b.right()) + near(bc.x, ac.x))
                        };
                        // Straight ahead beats close but sideways.
                        (ahead > 4.).then_some(ahead + off * 4.)
                    };
                    let best = self.items.iter().filter(|(t, _)| ok(t)).filter_map(|(t, b)| Some((cost(b)?, *t)));
                    best.min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
                }
            };
            if next.is_some() {
                self.sel = next;
            }
        }
        let Some((t, r)) = self.sel.and_then(|t| Some((t, self.rect_of(t)?))) else { return };
        let z = self.zone(t, cx);
        let s = match t {
            T::Listed(_) => &mut self.list,
            T::Pin(_) => &mut self.grid,
            T::Result(_) => &mut self.found,
            _ => return,
        };
        let y = r.y - z.y + s.y();
        // Headings above the first row of a group come into view with it.
        s.show(y - if matches!(t, T::Pin(_)) { 0. } else { 30. }, y + r.h, z.h);
    }

    fn pointer(&mut self, p: Point, cx: &Cx) {
        if let Some((t, from)) = self.press {
            if self.drag.is_none() && (p.x - from.x).hypot(p.y - from.y) > 7. {
                let load = match t {
                    T::Pin(i) => Some(Load::Pin(i)),
                    T::Listed(i) => self.listed(i, cx).filter(|a| !is_pinned(&cx.config.start.pins, &a.id)).map(|a| Load::App(a.id.clone())),
                    _ => None,
                };
                self.drag = load.map(|l| (l, p));
            }
        }
        if let Some(d) = &mut self.drag {
            d.1 = p;
            self.spot = self.drag_spot(p, cx);
            self.sel = None;
            return;
        }
        let at = self.at(p, cx);
        self.over_deed = if let Some(T::Deed(i)) = at { Some(i) } else { None };
        // In search something is always chosen; the pointer only takes over on a row.
        if !self.searching() || matches!(at, Some(T::Result(_))) {
            self.sel = at;
            self.by_key = false;
        }
    }

    fn press(&mut self, p: Point, b: Button, cx: &Cx) -> Vec<Action> {
        self.press = None;
        let at = self.at(p, cx);
        if self.folder.is_some() && !self.folder_rect(cx).contains(p) {
            return self.close_folder(cx);
        }
        if self.name.focused && at != Some(T::FolderName) {
            self.name.focused = false;
            self.field.focus();
            // The press still counts: committing the name must not eat a click on an app.
            self.press = at.filter(|_| b == Button::Left).map(|t| (t, p));
            return self.folder.map_or(vec![], |i| self.rename(i, cx));
        }
        if b == Button::Left {
            let q = self.search_box(cx);
            if q.contains(p) {
                self.field.click(p.x, rect(q.x + 44., q.y, q.w - 80., q.h), &draw::field_style(Color::WHITE));
            }
            if let (Some(T::FolderName), Some(r)) = (at, self.rect_of(T::FolderName)) {
                self.field.focused = false;
                self.name.click(p.x, r.inset_xy(8., 0.), &draw::name_style(Color::WHITE));
                return vec![];
            }
            self.press = at.map(|t| (t, p));
        }
        if at.is_none() {
            self.jump = false;
        }
        vec![]
    }

    fn keyboard(&mut self, e: &Event, cx: &Cx) -> Vec<Action> {
        self.blink = 0.;
        if self.name.focused {
            return match self.name.event(e) {
                FieldResult::Submit => {
                    self.name.focused = false;
                    self.field.focus();
                    self.folder.map_or(vec![], |i| self.rename(i, cx))
                }
                FieldResult::Cancel => {
                    self.name.focused = false;
                    self.close_folder(cx)
                }
                FieldResult::Copy(s) => vec![Action::CopyText(s)],
                _ => vec![],
            };
        }
        let typing = self.searching();
        match e {
            Event::Key(Key::Down, _) => self.go(0., 1., cx),
            Event::Key(Key::Up, _) => self.go(0., -1., cx),
            Event::Key(Key::Left, _) if !typing => self.go(-1., 0., cx),
            Event::Key(Key::Right, _) if !typing => self.go(1., 0., cx),
            Event::Key(k @ (Key::PageDown | Key::PageUp), _) => {
                for _ in 0..6 {
                    self.go(0., if *k == Key::PageDown { 1. } else { -1. }, cx);
                }
            }
            Event::Key(Key::Enter, m) => {
                let Some(t) = self.sel else { return vec![] };
                let mut v = self.activate(t, cx);
                // Ctrl+Shift+Enter runs as administrator, as in Windows' own Start.
                if m.ctrl && m.shift {
                    for a in &mut v {
                        if let Action::Launch(id) = a {
                            *a = Action::LaunchAdmin(std::mem::take(id));
                        }
                    }
                }
                return v;
            }
            Event::Key(Key::Escape, _) => {
                if self.drag.take().is_some() {
                    self.spot = None;
                    self.press = None;
                } else if self.folder.is_some() {
                    return self.close_folder(cx);
                } else if self.jump {
                    self.jump = false;
                } else if !self.field.text.is_empty() {
                    self.field.clear();
                    self.sel = None;
                } else {
                    return vec![Action::CloseStart];
                }
            }
            e => match self.field.event(e) {
                FieldResult::Changed => {
                    self.folder = None;
                    self.jump = false;
                    self.by_key = false;
                    self.sel = None;
                    self.layout(cx);
                    return vec![Action::Search(self.field.text.clone())];
                }
                FieldResult::Copy(s) => return vec![Action::CopyText(s)],
                _ => {}
            },
        }
        vec![]
    }
}

impl Scene for Start {
    fn window(&self, cx: &Cx) -> Size {
        let r = self.panel(cx);
        Size::new(r.w + 2. * MARGIN, r.h + 2. * MARGIN)
    }
    fn hit(&self, p: Point, cx: &Cx) -> bool {
        self.panel(cx).contains(p)
    }
    fn event(&mut self, e: &Event, cx: &Cx) -> Vec<Action> {
        self.layout(cx);
        if !matches!(e, Event::Blur | Event::Leave) {
            self.menu = false;
        }
        match e {
            Event::Move(p) => self.pointer(*p, cx),
            Event::Leave if self.drag.is_none() && !self.searching() => self.sel = None,
            Event::Down(p, b) => return self.press(*p, *b, cx),
            Event::Up(p, Button::Left) => {
                let was = self.press.take();
                if self.drag.is_some() {
                    return self.finish_drag(*p, cx);
                }
                if let Some(t) = self.at(*p, cx).filter(|t| was.is_some_and(|w| w.0 == *t)) {
                    return self.activate(t, cx);
                }
            }
            Event::Up(p, Button::Right) => {
                if let Some(t) = self.at(*p, cx) {
                    let items = self.context(t, cx);
                    return self.show_menu(items, rect(p.x, p.y, 1., 1.));
                }
            }
            Event::Wheel(p, d) => {
                if self.searching() {
                    self.found.wheel(*d);
                } else if self.list_view(cx).contains(*p) {
                    self.list.wheel(*d);
                } else {
                    self.grid.wheel(*d);
                }
            }
            Event::Blur if !self.menu => {
                let mut v = self.close_folder(cx);
                v.push(Action::CloseStart);
                return v;
            }
            Event::Key(..) | Event::Text(_) | Event::Shortcut(..) => return self.keyboard(e, cx),
            _ => {}
        }
        vec![]
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        self.layout(cx);
        let mut moving = step(&mut self.intro, dt, cx) | self.list.update(dt, cx) | self.grid.update(dt, cx) | self.found.update(dt, cx);
        let open = self.folder.is_some();
        moving |= approach(&mut self.folder_k, open, dt, cx);
        moving |= self.move_tiles(dt, cx);
        self.blink = (self.blink + dt) % 1.06;
        if moving {
            // Rows moved under a resting pointer.
            self.layout(cx);
            return Redraw::Now;
        }
        let left = if self.blink < 0.53 { 0.53 - self.blink } else { 1.06 - self.blink };
        Redraw::In(Duration::from_secs_f32(left.max(0.01) + 0.005))
    }
    fn draw(&mut self, c: &mut Canvas, cx: &Cx) {
        if self.items.is_empty() {
            self.layout(cx);
        }
        self.paint(c, cx);
    }
    fn cursor(&self, p: Point, cx: &Cx) -> Cursor {
        match self.at(p, cx) {
            _ if self.drag.is_some() => Cursor::Move,
            Some(T::FolderName) => Cursor::Text,
            Some(_) => Cursor::Hand,
            None if self.search_box(cx).contains(p) => Cursor::Text,
            None => Cursor::Arrow,
        }
    }
    fn wants_keyboard(&self) -> bool {
        true
    }
}
