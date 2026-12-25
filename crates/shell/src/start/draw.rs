//! Paints Start.
use super::layout::{pin_key, Load, FOOT, T, TITLE};
use super::pins::Spot;
use super::Start;
use crate::common::*;
use crate::palette::{draw_entry, Glyph, Row};
use toplark_gfx::*;
use toplark_model::*;

const RADIUS: f32 = 10.;

pub fn field_style(c: Color) -> TextStyle {
    TextStyle::new(19., c).display()
}
pub fn name_style(c: Color) -> TextStyle {
    TextStyle::new(18., c).label()
}
fn heading(c: &mut Canvas, s: &str, x: f32, y: f32, t: &Theme) {
    c.text_mid(s, rect(x, y, 240., 24.), &TextStyle::new(16., t.text).label());
}
/// Name and picture of a pinned id, also when the app is gone.
fn app_of<'a>(id: &'a str, cx: &'a Cx) -> (&'a str, Option<&'a Image>) {
    if let Some(a) = cx.state.apps.iter().find(|a| a.id == id) {
        return (&a.name, a.icon.as_ref());
    }
    if let Some(g) = cx.state.taskbar.iter().find(|g| g.id == id) {
        return (&g.name, g.icon.as_ref());
    }
    let tail = id.rsplit(['\\', '/']).next().unwrap_or(id);
    (tail.strip_suffix(".exe").unwrap_or(tail), None)
}

impl Start {
    /// Highlight behind the chosen target.
    fn mark(&self, c: &mut Canvas, t: T, r: Rect, radius: f32, cx: &Cx) {
        if self.sel == Some(t) {
            c.fill_rrect(r, radius, cx.theme.card_hover);
            if self.by_key {
                c.stroke_rrect(r, radius, 1.4, cx.theme.accent.fade(0.8));
            }
        }
    }

    pub fn paint(&mut self, c: &mut Canvas, cx: &Cx) {
        let t = cx.theme;
        let r = self.panel(cx);
        let k = self.intro.value.clamp(0., 1.);
        if k > 0.995 {
            self.cache.paint(c, r, RADIUS, cx);
        } else {
            c.fade(k);
            c.translate(0., (1. - k) * 14.);
            panel(c, r, RADIUS, cx);
        }

        let q = self.search_box(cx);
        if c.soft() {
            let f = q.inset_xy(0., 1.);
            c.fill_rrect(f, f.h / 2., t.card);
            if self.searching() {
                c.stroke_rrect(f, f.h / 2., 1.5, t.accent.fade(0.8));
            }
        } else {
            c.fill_rect(rect(q.x + 4., q.bottom() - 1., q.w - 8., 1.), t.text.fade(0.24));
            c.fill_rect(rect(q.x + 4., q.bottom() - 1.5, if self.searching() { q.w - 8. } else { 28. }, 2.), t.accent);
        }
        c.icon(Icon::Search, rect(q.x + if c.soft() { 13. } else { 8. }, q.y + 12.5, 17., 17.), 2., t.text_dim);
        self.field.draw(c, rect(q.x + 38., q.y, q.w - 54., q.h), &field_style(t.text), t, t.accent, self.blink < 0.53);

        if self.searching() {
            self.paint_results(c, cx);
        } else {
            self.paint_list(c, cx);
            self.paint_side(c, cx);
        }
        self.paint_foot(c, r, cx);
        if let Some((load, p)) = &self.drag {
            let o = rect(p.x - 26., p.y - 26., 52., 52.);
            c.fade(0.92);
            match load {
                Load::Pin(i) => {
                    if let Some(it) = cx.config.start.pins.get(*i) {
                        self.paint_pin_art(c, it, o, cx);
                    }
                }
                Load::App(id) => {
                    let (n, i) = app_of(id, cx);
                    app_icon(c, i, n, o.inset(6.));
                }
            }
        }
    }

    fn paint_list(&self, c: &mut Canvas, cx: &Cx) {
        let t = cx.theme;
        let v = self.list_view(cx);
        c.scoped(|c| {
            c.clip_rrect(v, 0.);
            if self.jump {
                heading(c, "Jump to", v.x + 6., v.y, t);
            }
            if self.order.is_empty() {
                c.text_mid("Looking for apps…", rect(v.x, v.y, v.w, 60.), &TextStyle::new(13., t.text_dim).center());
            }
            for (it, r) in &self.items {
                if r.bottom() < v.y || r.y > v.bottom() {
                    continue;
                }
                match it {
                    T::Letter(l) => {
                        self.mark(c, *it, rect(r.x, r.y + 2., 34., r.h - 4.), 4., cx);
                        c.text_mid(&l.to_string(), rect(r.x + 12., r.y, 40., r.h), &TextStyle::new(17., t.accent).display());
                        if !c.soft() {
                            c.fill_rect(rect(r.x + 36., r.center().y, r.w - 44., 1.), t.text.fade(0.14));
                        }
                    }
                    T::Listed(i) => {
                        let Some(a) = self.listed(*i, cx) else { continue };
                        self.mark(c, *it, r.inset_xy(0., 1.), 4., cx);
                        app_icon(c, a.icon.as_ref(), &a.name, rect(r.x + 9., r.y + 7., 24., 24.));
                        c.text_mid(&a.name, rect(r.x + 44., r.y, r.w - 52., r.h), &TextStyle::new(13., t.text));
                    }
                    T::Jump(l) => {
                        self.mark(c, *it, *r, 4., cx);
                        c.text_mid(&l.to_string(), *r, &TextStyle::new(20., t.text).display().center());
                    }
                    _ => {}
                }
            }
        });
        if !self.jump {
            self.list.bar(c, v, t);
        }
        c.fill_rect(rect(v.x - 12., v.y, 1., v.h - 4.), t.text.fade(if c.soft() { 0.07 } else { 0.18 }));
    }

    fn paint_side(&self, c: &mut Canvas, cx: &Cx) {
        let t = cx.theme;
        let g = self.grid_view(cx);
        let pins = &cx.config.start.pins;
        heading(c, "Pinned", g.x + 8., g.y - TITLE, t);
        c.scoped(|c| {
            c.clip_rrect(rect(g.x - 4., g.y, g.w + 8., g.h), 0.);
            if pins.is_empty() {
                c.icon(Icon::Pin, rect(g.x + g.w / 2. - 13., g.y + g.h / 2. - 44., 26., 26.), 1.7, t.text_faint);
                c.text_mid("Drag apps here from the list", rect(g.x, g.y + g.h / 2. - 8., g.w, 20.), &TextStyle::new(13., t.text_dim).center());
            }
            for (i, p) in pins.iter().enumerate() {
                if matches!(self.drag, Some((Load::Pin(d), _)) if d == i) {
                    continue;
                }
                let Some(home) = self.rect_of(T::Pin(i)) else { continue };
                let key = pin_key(p);
                let r = self.tiles.iter().find(|x| x.0 == key).map_or(home, |x| rect(g.x + x.1.value, g.y + x.2.value - self.grid.y(), home.w, home.h));
                if r.bottom() < g.y || r.y > g.bottom() {
                    continue;
                }
                if self.spot == Some(Spot::Into(i)) {
                    c.fill_rrect(rect(r.x + 12., r.y + 2., r.w - 24., r.w - 24.), 6., t.accent.fade(0.3));
                }
                self.mark(c, T::Pin(i), r.inset(2.), 4., cx);
                self.paint_tile(c, p, r, cx);
            }
        });
        self.grid.bar(c, g, t);

        let recents = self.recents(cx);
        if !recents.is_empty() {
            heading(c, "Recent files", g.x + 8., g.bottom() + 8., t);
        }
        for (i, f) in recents.iter().enumerate() {
            let Some(r) = self.rect_of(T::Recent(i)) else { continue };
            self.mark(c, T::Recent(i), r, 4., cx);
            let e = rect(r.x + 8., r.y + (r.h - 30.) / 2., 30., 30.);
            c.stroke_rrect(e, 4., 1., t.text.fade(0.2));
            c.icon(file_icon(f), e.inset(7.), 1.8, t.text_dim);
            let w = r.w - 56.;
            c.text_mid(&file_name(f), rect(r.x + 48., r.y + 6., w, 18.), &TextStyle::new(12.5, t.text).medium());
            c.text_mid(&folder_name(f), rect(r.x + 48., r.y + 23., w, 15.), &TextStyle::new(11., t.text_dim));
        }
        self.paint_folder(c, cx);
    }

    fn paint_tile(&self, c: &mut Canvas, p: &StartItem, r: Rect, cx: &Cx) {
        self.paint_pin_art(c, p, rect(r.x + (r.w - 48.) / 2., r.y + 8., 48., 48.), cx);
        let name = match p {
            StartItem::App(id) => app_of(id, cx).0,
            StartItem::Folder { name, .. } => name,
        };
        c.text_mid(name, rect(r.x + 5., r.y + 60., r.w - 10., 18.), &TextStyle::new(11.5, cx.theme.text).center());
    }
    /// An app's picture, or a folder's with up to four of its apps.
    fn paint_pin_art(&self, c: &mut Canvas, p: &StartItem, r: Rect, cx: &Cx) {
        match p {
            StartItem::App(id) => {
                let (n, i) = app_of(id, cx);
                app_icon(c, i, n, r.inset(r.w * 0.08));
            }
            StartItem::Folder { apps, .. } => {
                let q = r.inset(1.);
                c.fill_rrect(q, 6., cx.theme.card);
                if !c.soft() {
                    c.stroke_rrect(q, 6., 1., cx.theme.border);
                }
                for (i, a) in apps.iter().take(4).enumerate() {
                    let (n, img) = app_of(a, cx);
                    let e = q.w * 0.37;
                    let at = |k: usize| q.w * 0.1 + k as f32 * (e + q.w * 0.06);
                    app_icon(c, img, n, rect(q.x + at(i % 2), q.y + at(i / 2), e, e));
                }
            }
        }
    }

    fn paint_folder(&self, c: &mut Canvas, cx: &Cx) {
        let k = self.folder_k.value.clamp(0., 1.);
        let Some(apps) = self.folder_apps(cx).filter(|_| k > 0.01) else { return };
        let t = cx.theme;
        let r = self.folder_rect(cx);
        c.scoped(|c| {
            c.fade(k);
            c.scale_about(pt(r.x + r.w / 2., r.y + 40.), lerp(0.95, 1., k));
            ring_shadow(c, r, 8., 1.);
            // Opaque on every theme: the tiles under it must not shine through.
            c.fill_rrect(r, 8., t.surface.alpha(1.));
            c.fill_rrect(r, 8., if t.glass.is_some() { Color::white(0.07) } else { t.card });
            c.stroke_rrect(r, 8., 1., t.border);
            if let Some(q) = self.rect_of(T::FolderName) {
                if self.name.focused || self.sel == Some(T::FolderName) {
                    c.fill_rrect(q, 4., t.card_hover);
                }
                self.name.draw(c, q.inset_xy(8., 0.), &name_style(t.text), t, t.accent, self.blink < 0.53);
            }
            if let Some(q) = self.rect_of(T::Ungroup) {
                toplark_ui::pill(c, q, "Ungroup", t, false, (self.sel == Some(T::Ungroup)) as u8 as f32);
            }
            for (i, id) in apps.iter().enumerate() {
                if let Some(q) = self.rect_of(T::Inside(i)) {
                    self.mark(c, T::Inside(i), q.inset(2.), 4., cx);
                    self.paint_tile(c, &StartItem::App(id.clone()), q, cx);
                }
            }
        });
    }

    fn paint_results(&self, c: &mut Canvas, cx: &Cx) {
        let t = cx.theme;
        let v = self.found_view(cx);
        let d = self.detail(cx);
        c.scoped(|c| {
            c.clip_rrect(v, 0.);
            if self.results.is_empty() {
                c.text_mid("Nothing found", rect(v.x, v.y + 10., v.w, 40.), &TextStyle::new(14., t.text_dim).center());
            }
            let mut y = v.y - self.found.y();
            for (i, row) in self.results.iter().enumerate() {
                let q = rect(v.x, y, v.w - 6., row.h());
                y += row.h();
                if q.bottom() < v.y || q.y > v.bottom() {
                    continue;
                }
                match row {
                    Row::Group(g) => {
                        c.text_mid(g, rect(q.x + 12., q.y + 4., q.w - 24., q.h - 4.), &TextStyle::new(14., t.text_dim).label());
                    }
                    Row::Item(e) => {
                        self.mark(c, T::Result(i), q, 4., cx);
                        draw_entry(c, q, e, self.sel == Some(T::Result(i)), t);
                    }
                }
            }
        });
        self.found.bar(c, v, t);
        let Some(e) = self.chosen() else { return };
        toplark_ui::card(c, d, 8., t, 0.);
        let i = rect(d.x + (d.w - 60.) / 2., d.y + 24., 60., 60.);
        match &e.glyph {
            Glyph::Icon(g) => {
                c.stroke_rrect(i, 7., 1., t.text.fade(0.25));
                c.icon(*g, i.inset(16.), 1.8, t.text);
            }
            Glyph::Image(p) => app_icon(c, Some(p), &e.title, i),
            Glyph::Letter => app_icon(c, None, &e.title, i),
        }
        c.text_mid(&e.title, rect(d.x + 14., d.y + 96., d.w - 28., 22.), &TextStyle::new(20., t.text).display().center());
        let note = if e.note.is_empty() { "App" } else { &e.note };
        c.text_mid(note, rect(d.x + 14., d.y + 118., d.w - 28., 18.), &TextStyle::new(12., t.text_dim).center());
        c.fill_rect(rect(d.x + 14., d.y + 148., d.w - 28., 1.), t.border);
        for (n, m) in self.deeds(cx).iter().enumerate() {
            let Some(q) = self.rect_of(T::Deed(n)).filter(|q| q.bottom() <= d.bottom()) else { continue };
            if self.over_deed == Some(n) {
                c.fill_rrect(q, 4., t.card_hover);
            }
            if let Some(i) = m.icon {
                c.icon(i, rect(q.x + 10., q.y + 9., 16., 16.), 1.8, t.text_dim);
            }
            c.text_mid(&m.label, rect(q.x + 38., q.y, q.w - 46., q.h), &TextStyle::new(12.5, t.text));
        }
    }

    fn paint_foot(&self, c: &mut Canvas, p: Rect, cx: &Cx) {
        let t = cx.theme;
        c.fill_rect(rect(p.x + 1., p.bottom() - FOOT, p.w - 2., 1.), t.border);
        if let Some(r) = self.rect_of(T::User) {
            self.mark(c, T::User, r, 4., cx);
            let a = rect(r.x + 6., r.y + 5., 28., 28.);
            if c.soft() {
                c.fill_circle(a.center(), a.w / 2., t.accent.fade(0.22));
            } else {
                c.stroke_rrect(a, 5., 1.2, t.accent);
            }
            let name = if self.user.trim().is_empty() { "Account" } else { self.user.trim() };
            let first: String = name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
            c.text_mid(&first, a, &TextStyle::new(17., t.accent).display().center());
            c.text_mid(name, rect(a.right() + 10., r.y, r.right() - a.right() - 18., r.h), &TextStyle::new(13., t.text).medium());
        }
        for (k, i) in [(T::Settings, Icon::Settings), (T::Power, Icon::Power)] {
            if let Some(r) = self.rect_of(k) {
                self.mark(c, k, r, 4., cx);
                c.icon(i, r.inset(10.5), 1.9, t.text);
            }
        }
    }
}
