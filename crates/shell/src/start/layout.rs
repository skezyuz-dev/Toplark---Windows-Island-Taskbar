//! Where everything in Start is. Drawing, the pointer and the arrow keys all read the same list.
use super::pins::Spot;
use super::Start;
use crate::common::*;
use crate::palette::{self, Row};
use toplark_gfx::*;
use toplark_model::*;

const SIZE: Size = Size::new(730., 632.);
const HEAD: f32 = 78.;
pub const FOOT: f32 = 58.;
const LIST_W: f32 = 236.;
const ROW: f32 = 38.;
const LETTER: f32 = 28.;
/// Heading above the tiles and the recent files.
pub const TITLE: f32 = 30.;
const COLS: usize = 5;
const TILE: Size = Size::new(85., 90.);
const RECENT: Size = Size::new(210., 48.);

/// Everything that can be pointed at or reached with the arrow keys.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum T {
    Pin(usize),
    /// Index into the open folder's apps.
    Inside(usize),
    /// Index into the sorted app list.
    Listed(usize),
    Letter(char),
    Jump(char),
    Recent(usize),
    Result(usize),
    /// Buttons beside a search result.
    Deed(usize),
    Settings,
    Power,
    User,
    FolderName,
    Ungroup,
}
impl T {
    pub fn keyboard(&self) -> bool {
        matches!(self, T::Pin(_) | T::Inside(_) | T::Listed(_) | T::Recent(_) | T::Settings | T::Power | T::User)
    }
}

/// What is being dragged.
#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    Pin(usize),
    App(String),
}

/// First letter an app is filed under.
fn initial(name: &str) -> char {
    match name.trim().chars().next() {
        Some(c) if c.is_alphabetic() => c.to_uppercase().next().unwrap_or(c),
        _ => '#',
    }
}
/// Identity of a tile across reorders.
pub fn pin_key(p: &StartItem) -> String {
    match p {
        StartItem::App(a) => a.clone(),
        StartItem::Folder { apps, .. } => format!("/{}", apps.first().map_or("", |a| a)),
    }
}

impl Start {
    pub fn panel(&self, cx: &Cx) -> Rect {
        let w = SIZE.w.min(cx.monitor.w - 2. * MARGIN).max(420.);
        let h = SIZE.h.min(cx.monitor.h - 2. * MARGIN - 56.).max(320.);
        rect(MARGIN, MARGIN, w, h)
    }
    pub fn searching(&self) -> bool {
        !self.field.text.trim().is_empty()
    }
    pub fn search_box(&self, cx: &Cx) -> Rect {
        let r = self.panel(cx);
        rect(r.x + 18., r.y + 18., r.w - 36., 42.)
    }
    fn body(&self, cx: &Cx) -> Rect {
        let r = self.panel(cx);
        rect(r.x + 14., r.y + HEAD, r.w - 28., (r.h - HEAD - FOOT - 6.).max(0.))
    }
    /// The scrolling app list.
    pub fn list_view(&self, cx: &Cx) -> Rect {
        let b = self.body(cx);
        rect(b.right() - LIST_W, b.y, LIST_W, b.h)
    }
    fn side(&self, cx: &Cx) -> Rect {
        let b = self.body(cx);
        rect(b.x, b.y, b.w - LIST_W - 24., b.h)
    }
    pub fn recents<'a>(&self, cx: &'a Cx) -> &'a [std::path::PathBuf] {
        let f = &cx.state.recent_files;
        if cx.config.start.show_recent { &f[..f.len().min(4)] } else { &[] }
    }
    /// The scrolling tiles.
    pub fn grid_view(&self, cx: &Cx) -> Rect {
        let s = self.side(cx);
        let n = self.recents(cx).len().div_ceil(2) as f32;
        let below = if n > 0. { TITLE + n * RECENT.h + 8. } else { 0. };
        rect(s.x, s.y + TITLE, s.w, (s.h - TITLE - below).max(TILE.h))
    }
    fn tile(&self, cx: &Cx, i: usize) -> Rect {
        let v = self.grid_view(cx);
        rect(v.x + (i % COLS) as f32 * TILE.w, v.y + (i / COLS) as f32 * TILE.h - self.grid.y(), TILE.w, TILE.h)
    }
    pub fn folder_rect(&self, cx: &Cx) -> Rect {
        let s = self.side(cx);
        let n = self.folder_apps(cx).map_or(0, |a| a.len());
        let rows = n.div_ceil(COLS).max(1) as f32;
        rect(s.x - 8., s.y - 2., s.w + 12., (58. + rows * TILE.h + 12.).min(s.h))
    }
    pub fn folder_apps<'a>(&self, cx: &'a Cx) -> Option<&'a Vec<String>> {
        match cx.config.start.pins.get(self.folder?) {
            Some(StartItem::Folder { apps, .. }) => Some(apps),
            _ => None,
        }
    }
    fn letters(&self, cx: &Cx) -> Vec<char> {
        let mut v: Vec<char> = self.order.iter().filter_map(|i| cx.state.apps.get(*i)).map(|a| initial(&a.name)).collect();
        v.dedup();
        v
    }

    /// Works out every target for the current state.
    pub fn layout(&mut self, cx: &Cx) {
        let apps = &cx.state.apps;
        let mix = |h: u64, b: u8| h.wrapping_mul(1_099_511_628_211) ^ b as u64;
        let key = apps.iter().flat_map(|a| a.name.bytes().chain([0])).fold(apps.len() as u64 + 1, mix);
        if key != self.order_key {
            self.order_key = key;
            let mut v: Vec<(char, String, usize)> = apps.iter().enumerate().map(|(i, a)| (initial(&a.name), a.name.to_lowercase(), i)).collect();
            v.sort();
            self.order = v.into_iter().map(|x| x.2).collect();
        }
        if self.folder.is_some() && self.folder_apps(cx).is_none() {
            self.folder = None;
        }
        let mut items = vec![];
        let p = self.panel(cx);
        let fy = p.bottom() - FOOT + (FOOT - 38.) / 2.;
        items.push((T::User, rect(p.x + 16., fy, 190., 38.)));
        items.push((T::Settings, rect(p.right() - 16. - 38. * 2. - 6., fy, 38., 38.)));
        items.push((T::Power, rect(p.right() - 16. - 38., fy, 38., 38.)));
        if self.searching() {
            self.layout_results(&mut items, cx);
        } else {
            self.layout_list(&mut items, cx);
            self.layout_side(&mut items, cx);
        }
        self.items = items;
        if self.sel.is_some_and(|s| self.rect_of(s).is_none()) {
            self.sel = None;
        }
    }
    fn layout_list(&mut self, items: &mut Vec<(T, Rect)>, cx: &Cx) {
        let v = self.list_view(cx);
        if self.jump {
            for (n, c) in self.letters(cx).into_iter().enumerate() {
                items.push((T::Jump(c), rect(v.x + (n % 5) as f32 * 45., v.y + TITLE + (n / 5) as f32 * 44., 42., 41.)));
            }
            return;
        }
        let y0 = v.y - self.list.y();
        let mut y = 0.;
        let mut last = None;
        for (n, i) in self.order.iter().enumerate() {
            let c = initial(&cx.state.apps[*i].name);
            if last != Some(c) {
                last = Some(c);
                items.push((T::Letter(c), rect(v.x, y0 + y, v.w - 8., LETTER)));
                y += LETTER;
            }
            items.push((T::Listed(n), rect(v.x, y0 + y, v.w - 8., ROW)));
            y += ROW;
        }
        self.list.extent(y + 6., v.h);
    }
    fn layout_side(&mut self, items: &mut Vec<(T, Rect)>, cx: &Cx) {
        let pins = &cx.config.start.pins;
        let g = self.grid_view(cx);
        // An app dragged in from the list needs a free place.
        let n = pins.len() + matches!(self.drag, Some((Load::App(_), _))) as usize;
        self.grid.extent(n.div_ceil(COLS) as f32 * TILE.h, g.h);
        for i in 0..pins.len() {
            items.push((T::Pin(i), self.tile(cx, i)));
        }
        for i in 0..self.recents(cx).len() {
            let y = g.bottom() + TITLE + 8. + (i / 2) as f32 * RECENT.h;
            items.push((T::Recent(i), rect(g.x + (i % 2) as f32 * (RECENT.w + 4.), y, RECENT.w, RECENT.h - 2.)));
        }
        if let Some(a) = self.folder_apps(cx) {
            let r = self.folder_rect(cx);
            items.push((T::FolderName, rect(r.x + 14., r.y + 10., r.w - 140., 34.)));
            items.push((T::Ungroup, rect(r.right() - 104., r.y + 12., 92., 30.)));
            for i in 0..a.len() {
                let q = rect(r.x + 8. + (i % COLS) as f32 * TILE.w, r.y + 54. + (i / COLS) as f32 * TILE.h, TILE.w, TILE.h);
                if q.y < r.bottom() - 20. {
                    items.push((T::Inside(i), q));
                }
            }
        }
    }
    fn layout_results(&mut self, items: &mut Vec<(T, Rect)>, cx: &Cx) {
        let key = palette::fingerprint(&self.field.text, cx);
        if self.results_key.as_ref() != Some(&key) {
            let same = self.results_key.as_ref().is_some_and(|k| k.0 == key.0);
            self.results = palette::build(&self.field.text, cx);
            self.results_key = Some(key);
            if !same {
                self.found.reset();
                self.sel = None;
            }
        }
        if !matches!(self.sel, Some(T::Result(i)) if matches!(self.results.get(i), Some(Row::Item(_)))) {
            self.sel = self.results.iter().position(|r| matches!(r, Row::Item(_))).map(T::Result);
        }
        let v = self.found_view(cx);
        let mut y = 0.;
        for (i, r) in self.results.iter().enumerate() {
            if matches!(r, Row::Item(_)) {
                items.push((T::Result(i), rect(v.x, v.y + y - self.found.y(), v.w - 6., r.h())));
            }
            y += r.h();
        }
        self.found.extent(y, v.h);
        let d = self.detail(cx);
        for i in 0..self.deeds(cx).len() {
            items.push((T::Deed(i), rect(d.x + 12., d.y + 162. + i as f32 * 36., d.w - 24., 34.)));
        }
    }
    pub fn found_view(&self, cx: &Cx) -> Rect {
        let b = self.body(cx);
        rect(b.x, b.y, b.w * 0.6, b.h)
    }
    /// Card beside the results describing the chosen one.
    pub fn detail(&self, cx: &Cx) -> Rect {
        let b = self.body(cx);
        rect(b.x + b.w * 0.6 + 12., b.y, b.w * 0.4 - 12., b.h)
    }
    /// Part of the panel a target scrolls in; outside it the target cannot be hit.
    pub fn zone(&self, t: T, cx: &Cx) -> Rect {
        match t {
            T::Listed(_) | T::Letter(_) | T::Jump(_) => self.list_view(cx),
            T::Pin(_) => self.grid_view(cx),
            T::Result(_) => self.found_view(cx),
            _ => self.panel(cx),
        }
    }
    pub fn rect_of(&self, t: T) -> Option<Rect> {
        self.items.iter().find(|i| i.0 == t).map(|i| i.1)
    }
    pub fn at(&self, p: Point, cx: &Cx) -> Option<T> {
        // An open folder covers the tiles under it.
        let open = self.folder.is_some() && self.folder_rect(cx).contains(p);
        self.items
            .iter()
            .rev()
            .filter(|(t, _)| !open || matches!(t, T::Inside(_) | T::FolderName | T::Ungroup))
            .find(|(t, r)| r.contains(p) && self.zone(*t, cx).contains(p))
            .map(|x| x.0)
    }

    // ---- dragging ----

    pub fn drag_spot(&self, p: Point, cx: &Cx) -> Option<Spot> {
        let v = self.grid_view(cx);
        if !v.inset(-12.).contains(p) {
            return None;
        }
        let pins = &cx.config.start.pins;
        let from = if let (Load::Pin(i), _) = self.drag.as_ref()? { Some(*i) } else { None };
        let col = ((p.x - v.x) / TILE.w).clamp(0., COLS as f32 - 0.01);
        let row = ((p.y - v.y + self.grid.y()) / TILE.h).max(0.);
        let i = row as usize * COLS + col as usize;
        if i >= pins.len() {
            return Some(Spot::At(pins.len()));
        }
        let fx = col.fract();
        // The middle of a tile means "together", its edges mean "between".
        let folder = matches!(from.and_then(|f| pins.get(f)), Some(StartItem::Folder { .. }));
        if Some(i) != from && !folder && (0.28..0.72).contains(&fx) {
            return Some(Spot::Into(i));
        }
        Some(Spot::At(if fx > 0.5 { i + 1 } else { i }))
    }
    /// Moves tiles towards their places, making room for a dragged one. True while moving.
    pub fn move_tiles(&mut self, dt: f32, cx: &Cx) -> bool {
        let from = match &self.drag {
            Some((Load::Pin(i), _)) => Some(*i),
            _ => None,
        };
        // Where the gap opens, counted without the dragged tile.
        let hole = match self.spot {
            Some(Spot::At(i)) => Some(i - from.is_some_and(|f| f < i) as usize),
            _ => from,
        };
        let mut old = std::mem::take(&mut self.tiles);
        let mut moving = false;
        let mut place = 0;
        for (i, p) in cx.config.start.pins.iter().enumerate() {
            let to = if from == Some(i) {
                i
            } else {
                if hole == Some(place) {
                    place += 1;
                }
                place += 1;
                place - 1
            };
            let (x, y) = ((to % COLS) as f32 * TILE.w, (to / COLS) as f32 * TILE.h);
            let key = pin_key(p);
            let (mut sx, mut sy) = match old.iter().position(|t| t.0 == key) {
                Some(k) => {
                    let t = old.swap_remove(k);
                    (t.1, t.2)
                }
                None => (Spring::new(x, SpringCfg::SNAPPY), Spring::new(y, SpringCfg::SNAPPY)),
            };
            sx.to(x);
            sy.to(y);
            moving |= step(&mut sx, dt, cx) | step(&mut sy, dt, cx);
            self.tiles.push((key, sx, sy));
        }
        moving
    }
}
