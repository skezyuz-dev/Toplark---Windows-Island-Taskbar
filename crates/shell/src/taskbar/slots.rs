//! Which items are on the bar and where: content, overflow, dock effect.
use super::geo::{bump, Geo, LIP};
use super::widgets;
use super::Taskbar;
use crate::common::step;
use chrono::{Datelike, Local, Timelike};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::fmt;

/// Something on the bar.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Start,
    App(String),
    /// Opens the popup with the apps that did not fit.
    More,
    Sep,
    Music,
    Widget(TaskbarWidget),
    TrayMore,
    Tray(String),
    Quick,
    Lang,
    Clock,
    Bell,
    Desktop,
}
impl Item {
    pub fn magnifies(&self) -> bool {
        matches!(self, Item::Start | Item::App(_) | Item::More)
    }
}

pub struct Slot {
    pub item: Item,
    /// Animated length along the bar.
    pub len: Spring,
    /// Length its content is laid out for.
    pub full: f32,
    /// Displacement left over from a reorder.
    pub shift: Spring,
    pub glow: Spring,
    pub dying: bool,
    /// Computed each frame: left edge, magnified length, scale.
    pub u: f32,
    pub w: f32,
    pub scale: f32,
}
impl Slot {
    fn new(item: Item, len: f32, grown: bool) -> Slot {
        let mut l = Spring::new(if grown { len } else { 0. }, SpringCfg::LEDGE);
        l.to(len);
        let zero = Spring::new(0., SpringCfg::SNAPPY);
        Slot { item, len: l, full: len, shift: zero, glow: zero, dying: false, u: 0., w: len, scale: 1. }
    }
    pub fn center(&self) -> f32 {
        self.u + self.w / 2.
    }
    /// 0..=1 while appearing or going away.
    pub fn presence(&self) -> f32 {
        (self.len.value / self.full.max(1.)).clamp(0., 1.)
    }
}

/// Reach of the dock effect in icon slots.
const REACH: f32 = 2.7;

pub fn clock_texts(cx: &Cx) -> (String, String) {
    let n = Local::now();
    let (hm, ap) = fmt::time_parts(n.hour(), n.minute(), cx.config.clock_24h);
    let time = if ap.is_empty() { hm } else { format!("{hm} {ap}") };
    (time, format!("{} {} {}", n.format("%a"), n.day(), n.format("%b")))
}
pub fn time_style(c: Color) -> TextStyle {
    TextStyle::new(17., c).display()
}
pub fn date_style(c: Color) -> TextStyle {
    TextStyle::new(12., c).label()
}

/// The PC's own battery, if it has one.
pub fn pc_battery<'a>(cx: &'a Cx) -> Option<&'a Battery> {
    cx.state.batteries.iter().find(|b| b.kind == BatteryKind::Pc)
}

impl Taskbar {
    pub fn pitch(g: &Geo) -> f32 {
        g.h - 2.
    }
    /// The group with only the windows this bar is responsible for.
    pub fn windows_of<'a>(&self, g: &'a TaskGroup, cx: &Cx) -> Vec<&'a Win> {
        let all = !cx.config.taskbar.all_monitors;
        g.windows.iter().filter(|w| all || w.monitor.is_empty() || w.monitor == self.monitor).collect()
    }
    /// App ids shown on this bar, in order.
    pub fn app_ids(&self, cx: &Cx) -> Vec<String> {
        let mut v: Vec<&TaskGroup> = cx.state.taskbar.iter().filter(|g| g.pinned || !self.windows_of(g, cx).is_empty()).collect();
        if let Some(o) = &self.order {
            let at = |g: &TaskGroup| if g.pinned { o.iter().position(|i| *i == g.id).unwrap_or(o.len()) } else { usize::MAX };
            v.sort_by_key(|g| at(g));
        }
        v.into_iter().map(|g| g.id.clone()).collect()
    }
    pub fn pinned_ids(cx: &Cx) -> Vec<String> {
        cx.state.taskbar.iter().filter(|g| g.pinned).map(|g| g.id.clone()).collect()
    }

    /// Everything that should be on the bar with its length. Also fills `hidden`.
    fn wanted(&mut self, g: &Geo, cx: &Cx) -> Vec<(Item, f32)> {
        let cfg = &cx.config.taskbar;
        let s = cx.state;
        let vert = g.vertical();
        let pitch = Taskbar::pitch(g);
        let or = |h: f32, v: f32| if vert { v } else { h };
        let mut tail: Vec<(Item, f32)> = vec![];
        let mut wids: Vec<(Item, f32)> = vec![];
        for w in cfg.widgets.iter().take(3) {
            let l = widgets::length(*w, cx, vert);
            if l > 0. && !wids.iter().any(|x| x.0 == Item::Widget(*w)) {
                wids.push((Item::Widget(*w), l + 8.));
            }
        }
        if cfg.show_music && s.media.is_some() && !cfg.widgets.iter().take(3).any(|w| *w == TaskbarWidget::Music) {
            wids.insert(0, (Item::Music, or(62., 60.)));
        }
        // Windows keeps the tray on the main screen only.
        if cfg.show_tray && self.primary {
            let (on, more): (Vec<_>, Vec<_>) = s.tray.iter().partition(|t| t.promoted);
            if self.tray_open {
                tail.extend(more.iter().map(|t| (Item::Tray(t.id.clone()), 28.)));
            }
            if !more.is_empty() {
                tail.push((Item::TrayMore, 24.));
            }
            tail.extend(on.iter().map(|t| (Item::Tray(t.id.clone()), 28.)));
        }
        let pct = cfg.show_battery_percent && pc_battery(cx).is_some();
        let bat = match (pc_battery(cx).is_some(), pct) {
            (false, _) => 0.,
            (_, false) => or(27., 25.),
            _ => or(58., 38.),
        };
        tail.push((Item::Quick, or(63., 57.) + bat));
        if cfg.show_language && s.keyboard_layouts > 1 && !s.keyboard_layout.is_empty() {
            let w = measure(&s.keyboard_layout, &TextStyle::new(11.5, Color::WHITE).semibold());
            tail.push((Item::Lang, or(w.min(60.) + 18., 26.)));
        }
        let mut clock = None;
        if cfg.show_clock {
            let (t, d) = clock_texts(cx);
            let w = measure(&t, &time_style(Color::WHITE)).max(measure(&d, &date_style(Color::WHITE)));
            let item = (Item::Clock, or(w.ceil() + 24., if cx.config.clock_24h { 40. } else { 52. }));
            if cfg.clock_first { clock = Some(item) } else { tail.push(item) }
        }
        if cfg.show_bell {
            tail.push((Item::Bell, or(36., 34.)));
        }
        tail.push((Item::Desktop, 10.));

        let apps = self.app_ids(cx);
        let edge = if vert { cx.monitor.h } else { cx.monitor.w };
        // Room for the dock effect to grow into, plus air at both ends.
        let zoom = cfg.dock_zoom.clamp(1., 1.7) - 1.;
        let avail = edge - 2. * (g.pad() + LIP + 10.) - zoom * pitch * REACH;
        let sum = |v: &[(Item, f32)]| v.iter().map(|x| x.1).sum::<f32>();
        let fixed = |w: &[(Item, f32)]| pitch + 13. + sum(w) + sum(&tail) + clock.as_ref().map_or(0., |c| c.1 + 13.);
        // At least three apps stay reachable; widgets give way first.
        while !wids.is_empty() && fixed(&wids) + pitch * (apps.len().min(3) as f32 + 1.) > avail {
            wids.pop();
        }
        let room = avail - fixed(&wids);
        let fit = if apps.len() as f32 * pitch <= room { apps.len() } else { ((room - pitch) / pitch).max(0.) as usize };
        self.hidden = apps[fit.min(apps.len())..].to_vec();
        let mut v = vec![];
        if let Some(c) = clock {
            v.extend([c, (Item::Sep, 12.)]);
        }
        v.push((Item::Start, pitch));
        v.extend(apps.into_iter().take(fit).map(|a| (Item::App(a), pitch)));
        if !self.hidden.is_empty() {
            v.push((Item::More, pitch));
        }
        v.push((Item::Sep, 13.));
        v.extend(wids);
        v.extend(tail);
        v
    }

    /// Brings the slots in line with the content, then advances and places them.
    /// Returns true while anything moves.
    pub fn layout(&mut self, dt: f32, cx: &Cx) -> bool {
        let cfg = &cx.config.taskbar;
        let zoom = if cfg.dock_zoom.is_finite() { cfg.dock_zoom.clamp(1., 1.7) } else { 1. };
        let mut g = Geo::new(cfg.side, cfg.shape, cfg.height);
        g.soft = cx.config.finish == Finish::Soft;
        let first = self.slots.is_empty();
        let want = self.wanted(&g, cx);
        let total: f32 = want.iter().map(|w| w.1).sum();
        if self.hidden.is_empty() {
            self.popup = false;
        }

        let before: Vec<(Item, f32)> = self.slots.iter().map(|s| (s.item.clone(), s.u)).collect();
        let same = self.slots.iter().filter(|s| !s.dying).map(|s| &s.item).eq(want.iter().map(|w| &w.0));
        if !same {
            self.merge(&want, first);
        }
        let mut live = self.slots.iter_mut().filter(|s| !s.dying);
        for (_, len) in &want {
            if let Some(s) = live.next() {
                s.full = *len;
                s.len.to(*len);
            }
        }
        drop(live);
        let mut moving = false;
        for s in &mut self.slots {
            moving |= step(&mut s.len, dt, cx) | step(&mut s.shift, dt, cx);
        }
        self.slots.retain(|s| !(s.dying && s.len.value < 0.5));

        // The window is a little larger than needed and changes in steps, because resizing it
        // costs far more than leaving transparent pixels.
        let edge = if g.vertical() { cx.monitor.h } else { cx.monitor.w };
        let pitch = Taskbar::pitch(&g);
        let now: f32 = self.slots.iter().map(|s| s.len.value).sum();
        let grow = (zoom - 1.) * pitch * REACH;
        let need = total.max(now) + 2. * (g.pad() + LIP) + grow + 80.;
        let need = ((need / 64.).ceil() * 64.).min(edge.max(64.)).max(64.);
        let old = self.geo.len;
        g.len = if need > old || (!moving && dt > 0.) || first { need } else { old.min(edge.max(64.)) };
        let popup = if self.popup { self.popup_size(&g, cx) } else { Size::default() };
        g.set_depth(zoom, if g.vertical() { popup.w } else { popup.h } + if self.popup { 30. } else { 0. });

        // Dock effect. Scales come from resting positions and the pointer stays over the same
        // spot of the bar, so growing never moves an icon away from under it.
        let amt = self.dock.value.clamp(0., 1.);
        let mut left = (g.len - now) / 2.;
        let p = self.ptr_u + g.len / 2.;
        let mut centers = (f32::MAX, f32::MIN);
        let mut strength: f32 = 0.;
        let mut held = 0.;
        let mut extra = vec![];
        for s in &mut self.slots {
            let l = s.len.value.max(0.);
            let mid = left + l / 2.;
            let f = if s.item.magnifies() { bump((p - mid) / (pitch * REACH)) * amt } else { 0. };
            if s.item.magnifies() {
                centers = (centers.0.min(mid), centers.1.max(mid));
                strength = strength.max(f);
            }
            s.scale = 1. + (zoom - 1.) * f;
            let e = l * (s.scale - 1.);
            held += e * ((p - left) / l.max(0.01)).clamp(0., 1.);
            extra.push(e);
            s.u = left;
            left += l;
        }
        let mut sum = 0.;
        for (s, e) in self.slots.iter_mut().zip(extra) {
            s.u += sum - held;
            s.w = s.len.value.max(0.) + e;
            sum += e;
        }
        if !same && !first {
            // Items that changed places glide from where they were.
            for s in &mut self.slots {
                if let Some((_, u)) = before.iter().find(|b| b.0 == s.item).filter(|_| matches!(s.item, Item::App(_))) {
                    let d = u + (g.len - old) / 2. - s.u;
                    if d.abs() > 1. && cx.config.motion > 0.01 {
                        s.shift.value = (s.shift.value + d).clamp(-600., 600.);
                        moving = true;
                    }
                }
            }
        }
        let (a, b) = (self.slots.first().map_or(0., |s| s.u), self.slots.last().map_or(0., |s| s.u + s.w));
        (g.a, g.b) = (a - g.pad(), b + g.pad());
        let c = if centers.0 <= centers.1 { p.clamp(centers.0, centers.1) } else { p };
        g.bulge = (c, g.icon * (zoom - 1.) * 0.85 * strength, pitch * REACH * 1.15);
        g.slide = (1. - self.shown.value).max(0.) * (g.gap() + g.h + 2.);
        self.geo = g;
        moving
    }

    /// Rebuilds the slot list for new content, keeping the state of what stays and letting what
    /// left shrink in place.
    fn merge(&mut self, want: &[(Item, f32)], first: bool) {
        let mut old = std::mem::take(&mut self.slots);
        // Seps and widgets are unique, so an item identifies its slot.
        let mut out: Vec<Slot> = vec![];
        for (item, len) in want {
            match old.iter().position(|s| s.item == *item) {
                Some(i) => {
                    // Anything that stood before it and is gone stays there while it shrinks.
                    let gone: Vec<usize> = (0..i).filter(|k| !want.iter().any(|w| w.0 == old[*k].item)).collect();
                    let mut taken = 0;
                    for k in gone {
                        let mut s = old.remove(k - taken);
                        taken += 1;
                        s.dying = true;
                        s.len.to(0.);
                        out.push(s);
                    }
                    let mut s = old.remove(i - taken);
                    s.dying = false;
                    out.push(s);
                }
                None => out.push(Slot::new(item.clone(), *len, first)),
            }
        }
        for mut s in old {
            s.dying = true;
            s.len.to(0.);
            out.push(s);
        }
        self.slots = out;
    }

    pub fn slot(&self, item: &Item) -> Option<&Slot> {
        self.slots.iter().find(|s| s.item == *item)
    }
    /// The item at window point `p`.
    pub fn item_at(&self, p: Point) -> Option<Item> {
        let (u, v) = self.geo.uv(p);
        if !self.geo.contains(u, v) {
            return None;
        }
        // The outermost pixels belong to the first and last item: corners are easy targets.
        let first = self.slots.iter().find(|s| !s.dying)?;
        if u < first.u {
            return Some(first.item.clone());
        }
        let hit = self.slots.iter().filter(|s| !s.dying).find(|s| u >= s.u && u < s.u + s.w);
        let last = self.slots.iter().rev().find(|s| !s.dying)?;
        let s = hit.or((u >= last.u + last.w).then_some(last))?;
        (s.item != Item::Sep).then(|| s.item.clone())
    }

    // ---- overflow popup ----

    fn popup_cols(&self) -> usize {
        ((self.hidden.len() as f32 * 1.4).sqrt().ceil() as usize).clamp(3, 10)
    }
    pub fn popup_size(&self, g: &Geo, cx: &Cx) -> Size {
        let (cols, n) = (self.popup_cols().min(self.hidden.len().max(1)), self.hidden.len().max(1));
        let rows = n.div_ceil(cols);
        let max = cx.monitor.h - g.h - 80.;
        Size::new(cols as f32 * POP_CELL.w + 16., (rows as f32 * POP_CELL.h + 16.).min(max.max(POP_CELL.h + 16.)))
    }
    /// The popup's window rect; its nearest edge sits just outside the bar.
    pub fn popup_rect(&self, cx: &Cx) -> Rect {
        let z = self.popup_size(&self.geo, cx);
        let g = &self.geo;
        let (du, dv) = if g.vertical() { (z.h, z.w) } else { (z.w, z.h) };
        let mid = self.slot(&Item::More).map_or(g.len / 2., |s| s.center());
        let u = (mid - du / 2.).min(g.len - du - 6.).max(6.);
        g.rect(u, g.gap() + g.h + 10., du, dv)
    }
    pub fn popup_cell(&self, i: usize, cx: &Cx) -> Rect {
        let r = self.popup_rect(cx);
        let cols = self.popup_cols().min(self.hidden.len().max(1));
        rect(r.x + 8. + (i % cols) as f32 * POP_CELL.w, r.y + 8. + (i / cols) as f32 * POP_CELL.h, POP_CELL.w, POP_CELL.h)
    }
    pub fn popup_at(&self, p: Point, cx: &Cx) -> Option<usize> {
        if !self.popup || !self.popup_rect(cx).contains(p) {
            return None;
        }
        (0..self.hidden.len()).find(|i| self.popup_cell(*i, cx).contains(p))
    }
}
const POP_CELL: Size = Size::new(76., 68.);
