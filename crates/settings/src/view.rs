//! The window around the pages: title, navigation, search, scrolling.
use crate::controls;
use crate::pages::PAGES;
use crate::spec::Section;
use crate::{Hit, Settings};
use toplark_gfx::*;
use toplark_model::*;

/// Room for the shadow.
pub const MARGIN: f32 = 16.;
const SIZE: Size = Size::new(960., 690.);
pub const TITLE: f32 = 58.;
const NAV: f32 = 196.;
const RADIUS: f32 = 9.;

/// The window, shadow left out, in its own coordinates.
pub fn frame(cx: &Cx) -> Rect {
    let fit = |want: f32, room: f32| want.min(room - 2. * MARGIN - 40.).max(320.);
    rect(MARGIN, MARGIN, fit(SIZE.w, cx.monitor.w), fit(SIZE.h, cx.monitor.h))
}

impl Settings {
    /// Whether any of `r` shows in the scrolled part.
    pub(crate) fn visible(&self, r: Rect) -> bool {
        r.bottom() > self.view.y && r.y < self.view.bottom()
    }
    /// Adds a clickable area, cut to what can be seen.
    pub(crate) fn add(&mut self, r: Rect, h: Hit) {
        let (top, bottom) = (r.y.max(self.view.y), r.bottom().min(self.view.bottom()));
        if bottom > top {
            self.hits.add(rect(r.x, top, r.w, bottom - top), h);
        }
    }

    pub(crate) fn draw_window(&mut self, c: &mut Canvas, sections: &[Section], cx: &Cx) {
        let t = cx.theme;
        let f = frame(cx);
        self.hits.begin();
        let round = if c.soft() { 20. } else { RADIUS };
        c.shadow(f.offset(0., 3.), round, 12., Color::black(if t.light { 0.25 } else { 0.5 }));
        toplark_ui::paint_surface(c, &Path::rrect(f, round), cx);
        c.stroke_rrect(f.inset(0.5), round, 1., t.border);
        self.drag = rect(f.x, f.y, f.w - TITLE, TITLE);

        let body = rect(f.x + NAV, f.y + TITLE, f.w - NAV, f.h - TITLE);
        c.fill_rect(rect(body.x, f.y + 1., 1., f.h - 2.), t.border);
        let searching = !self.search.text.trim().is_empty();
        let title = if searching { "Search" } else { PAGES[self.page].title };
        c.text_mid(title, rect(body.x + 28., f.y + 5., body.w - 90., TITLE), &TextStyle::new(25., t.text).display());
        if !c.soft() {
            c.fill_rect(rect(body.x + 28., body.y, body.w - 56., 1.), t.text.fade(0.18));
            c.fill_rect(rect(body.x + 28., body.y - 0.5, 28., 2.), toplark_ui::accent(cx));
        }
        self.draw_nav(c, rect(f.x, f.y, NAV, f.h), searching, cx);
        self.draw_page(c, body, sections, cx);

        let x = rect(f.right() - 42., f.y + 9., 30., 30.);
        toplark_ui::icon_button(c, x, Icon::Plus, 0., t.text, self.hover.value(&Hit::Close), t);
        cross(c, x.center(), 5.5, t.text_dim.mix(t.text, self.hover.value(&Hit::Close)));
        self.hits.add(x, Hit::Close);
    }

    fn draw_nav(&mut self, c: &mut Canvas, r: Rect, searching: bool, cx: &Cx) {
        let t = cx.theme;
        c.text_mid(APP_NAME, rect(r.x + 20., r.y + 6., r.w, TITLE), &TextStyle::new(19., t.text).label());
        let q = rect(r.x + 14., r.y + TITLE, r.w - 28., 30.);
        let line = if self.search.focused { toplark_ui::accent(cx) } else { t.text.fade(0.3) };
        if c.soft() {
            c.fill_rrect(q, q.h / 2., t.card);
            if self.search.focused {
                c.stroke_rrect(q, q.h / 2., 1.5, line);
            }
        } else {
            c.fill_rect(rect(q.x, q.bottom() - 1.5, q.w, if self.search.focused { 2. } else { 1. }), line);
        }
        c.icon(Icon::Search, rect(q.x + if c.soft() { 9. } else { 4. }, q.center().y - 7., 14., 14.), 2., t.text_faint);
        let inner = rect(q.x + if c.soft() { 30. } else { 26. }, q.y, q.w - 56., q.h);
        self.search_rect = inner;
        self.search.draw(c, inner, &TextStyle::new(12.5, t.text), t, toplark_ui::accent(cx), self.caret_on());
        self.hits.add(q, Hit::Search);
        if !self.search.text.is_empty() {
            let x = rect(q.right() - 26., q.y + 5., 22., 22.);
            cross(c, x.center(), 4., t.text_dim);
            self.hits.add(x, Hit::ClearSearch);
        }
        let top = q.bottom() + 10.;
        // Small screens get tighter rows rather than a second thing that scrolls.
        let h = ((r.bottom() - 10. - top) / PAGES.len() as f32).min(33.);
        for (i, p) in PAGES.iter().enumerate() {
            let q = rect(r.x + 12., top + i as f32 * h, r.w - 24., h - 2.);
            let on = i == self.page && !searching;
            let hv = self.hover.value(&Hit::Nav(i));
            // The open page is marked in the margin and set in italics, like a chapter.
            if c.soft() {
                c.fill_rrect(q, 9., t.card_hover.fade(if on { 1. } else { 0.6 * hv }));
            } else {
                c.fill_rect(rect(r.x, q.y + 5., if on { 4. } else { 4. * hv }, q.h - 10.), if on { toplark_ui::accent(cx) } else { t.text.fade(0.3) });
            }
            let col = if on { t.text } else { t.text_dim.mix(t.text, hv) };
            c.icon(p.icon, rect(q.x + 6., q.center().y - 8., 16., 16.), 1.8, if on { toplark_ui::accent(cx) } else { col });
            let st = if on { TextStyle::new(15.5, col).label() } else { TextStyle::new(13., col).medium() };
            c.text_mid(p.title, rect(q.x + 34., q.y, q.w - 34., q.h), &st);
            self.hits.add(q, Hit::Nav(i));
        }
    }

    fn draw_page(&mut self, c: &mut Canvas, body: Rect, sections: &[Section], cx: &Cx) {
        let t = cx.theme;
        self.view = rect(body.x + 1., body.y + 4., body.w - 1., body.h - 5.);
        let w = (body.w - 56.).max(200.);
        let x = body.x + 28.;
        // Lay everything out first: the keyboard needs to know where unseen rows are.
        self.tops.clear();
        let mut y = 14.;
        let mut plan = vec![];
        for s in sections {
            let title_y = y;
            if !s.title.is_empty() {
                y += 28.;
            }
            let top = y;
            let rows: Vec<(f32, f32)> = s.rows.iter().map(|r| {
                let h = controls::height(r, w, cx);
                self.tops.push((r.id, y, h));
                y += h;
                (y - h, h)
            }).collect();
            plan.push((title_y, top, y - top, rows));
            y += 18.;
        }
        self.max_scroll = (y + 8. - self.view.h).max(0.);
        let target = self.scroll.target.clamp(0., self.max_scroll);
        if target != self.scroll.target {
            self.scroll.jump(target);
        }
        let dy = self.view.y - self.scroll.value.clamp(0., self.max_scroll);
        self.live.clear();
        let view = self.view;
        c.scoped(|c| {
            c.clip_rrect(view, Radii(0., 0., RADIUS - 1., 0.));
            for (s, (title_y, top, h, rows)) in sections.iter().zip(&plan) {
                let card = rect(x, top + dy, w, *h);
                if !self.visible(rect(x, title_y + dy, w, card.bottom() - title_y - dy)) {
                    continue;
                }
                c.text_in(&s.title, rect(x + 4., title_y + dy + 4., w, 18.), &TextStyle::new(15., t.text).label());
                toplark_ui::card(c, card, 7., t, 0.);
                for (i, (r, (ry, rh))) in s.rows.iter().zip(rows).enumerate() {
                    let q = rect(x, ry + dy, w, *rh);
                    if i > 0 {
                        c.fill_rect(rect(q.x + controls::PAD, q.y, q.w - 2. * controls::PAD, 1.), t.border.fade(0.8));
                    }
                    if self.visible(q) {
                        self.draw_row(c, q, r, cx);
                    }
                }
            }
            if sections.is_empty() {
                c.text_mid("Nothing matches. Try another word.", rect(x, view.y, w, 60.), &TextStyle::new(13., t.text_dim));
            }
        });
        if self.max_scroll > 0. {
            let track = rect(view.right() - 10., view.y + 4., 6., view.h - 14.);
            let h = (track.h * view.h / (view.h + self.max_scroll)).max(30.);
            let at = (self.scroll.value / self.max_scroll).clamp(0., 1.);
            let q = rect(track.x, track.y + (track.h - h) * at, 5., h);
            c.fill_rrect(q, 1., t.text.fade(lerp(0.18, 0.4, self.hover.value(&Hit::Thumb))));
            self.hits.add(q.inset_xy(-4., 0.), Hit::Thumb);
            self.track = track.h - h;
        }
    }
}

fn cross(c: &mut Canvas, o: Point, s: f32, col: Color) {
    c.line(pt(o.x - s, o.y - s), pt(o.x + s, o.y + s), 1.6, col);
    c.line(pt(o.x + s, o.y - s), pt(o.x - s, o.y + s), 1.6, col);
}
