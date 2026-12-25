//! Draws the bar.
use super::slots::{clock_texts, date_style, pc_battery, time_style, Item, Slot};
use super::{widgets, Taskbar};
use crate::common::*;
use toplark_gfx::*;
use toplark_model::*;

fn badge_text(n: u32) -> String {
    if n > 99 { "99+".into() } else { n.to_string() }
}
/// Count on a small tag with its centre at `o`.
fn badge(c: &mut Canvas, o: Point, n: u32, t: &Theme) {
    let s = badge_text(n);
    let st = TextStyle::new(9.5, t.surface.alpha(1.)).bold();
    let w = (measure(&s, &st) + 6.).max(12.);
    let r = rect(o.x - w / 2., o.y - 6.5, w, 13.);
    let k = if c.soft() { 4. } else { 0. };
    c.fill_rrect(r.inset(-1.5), 4. + k, t.surface.alpha(0.9));
    c.fill_rrect(r, 2.5 + k, t.accent);
    c.text_mid(&s, r, &st.center());
}
fn volume_icon(a: &Audio) -> Icon {
    match a.volume {
        _ if a.muted => Icon::VolumeX,
        v if v <= 0.001 => Icon::Volume,
        v if v < 0.5 => Icon::Volume1,
        _ => Icon::Volume2,
    }
}
fn network_icon(k: &Controls) -> Icon {
    if k.ethernet {
        Icon::EthernetPort
    } else if k.wifi == Some(true) {
        Icon::Wifi
    } else {
        Icon::WifiOff
    }
}
/// Battery drawn as four strokes that fill one after the other.
fn battery(c: &mut Canvas, r: Rect, b: &Battery, t: &Theme) {
    let col = if b.charging { t.good } else if b.percent <= 20 { t.bad } else { t.text };
    let q = r.centered(18., 12.);
    for i in 0..4 {
        let k = (b.percent.min(100) as f32 / 25. - i as f32).clamp(0., 1.);
        let s = rect(q.x + i as f32 * 5., q.y, 3., q.h);
        c.fill_rect(s, t.text.fade(0.24));
        c.fill_rect(rect(s.x, s.bottom() - s.h * k, s.w, s.h * k), col);
    }
    if b.charging {
        c.fill_rect(rect(q.x, q.bottom() + 2., q.w, 1.5), col);
    }
}

impl Taskbar {
    pub fn widget_rect(&self, s: &Slot) -> Rect {
        let g = &self.geo;
        let u = s.center() + s.shift.value;
        let v = if g.vertical() { 4. } else { 5. };
        g.rect(u - (s.full - 8.) / 2., g.gap() + v, s.full - 8., g.h - 2. * v)
    }

    pub fn paint(&self, c: &mut Canvas, cx: &Cx) {
        let g = &self.geo;
        let t = cx.theme;
        if self.tucks(cx) {
            // Windows only sends pointer input for pixels that are not fully transparent, so the
            // trigger strip is painted, all but invisibly.
            let mut edge = *g;
            edge.slide = 0.;
            c.fill_rect(edge.rect(g.a, 0., g.b - g.a, super::TRIGGER), Color::black(0.006));
            if self.shown.value <= 0.01 {
                return;
            }
        } else if g.floating {
            c.fill_rect(g.rect(g.a, 0., g.b - g.a, g.gap()), Color::black(0.006));
        }
        let shape = g.outline();
        if g.floating {
            let mut r = g.rect(g.a, g.gap(), g.b - g.a, g.h);
            r = r.inset(1.);
            ring_shadow(c, r, g.radius(), if t.light { 0.45 } else { 0.8 });
        }
        toplark_ui::paint_surface(c, &shape, cx);
        if t.glass.is_none() && !t.light {
            c.stroke_path(&shape, 1., t.border);
        }
        if t.decor != Decor::None {
            c.scoped(|c| {
                c.clip_path(&shape);
                c.fade(0.55);
                self.particles.draw(c, g.rect(g.a, g.gap(), g.b - g.a, g.h), t);
            });
        }
        for s in &self.slots {
            if self.drag.as_ref().is_some_and(|d| s.item == Item::App(d.clone())) {
                continue;
            }
            self.paint_slot(c, s, s.center() + s.shift.value, cx);
        }
        if let Some(s) = self.drag.as_ref().and_then(|d| self.slot(&Item::App(d.clone()))) {
            let u = (self.ptr_u + g.len / 2.).clamp(g.a + g.icon, g.b - g.icon);
            self.paint_slot(c, s, u, cx);
        }
        self.paint_popup(c, cx);
        self.paint_tip(c, cx);
    }

    fn paint_slot(&self, c: &mut Canvas, s: &Slot, u: f32, cx: &Cx) {
        let (g, t) = (&self.geo, cx.theme);
        let k = s.presence();
        if k < 0.05 {
            return;
        }
        let glow = s.glow.value.clamp(0., 1.);
        let cell = g.rect(u - s.full * s.scale / 2., g.gap(), s.full * s.scale, g.h);
        c.save();
        if k < 0.98 {
            c.clip_rrect(g.rect(u - s.w / 2., g.gap(), s.w, g.h + g.off(u)), 0.);
            c.fade(k * k);
        }
        // Highlight for everything that is not an app icon or a widget with a card of its own.
        let plate = |c: &mut Canvas, dw: f32| {
            let q = g.rect(u - s.full / 2. + dw, g.gap() + 5., s.full - 2. * dw, g.h - 10.);
            c.fill_rrect(q, 5., t.card_hover.fade(glow * 0.7));
            if !c.soft() {
                c.stroke_rrect(q.inset(0.5), 4.5, 1., t.text.fade(0.22 * glow));
            }
        };
        match &s.item {
            Item::Start | Item::App(_) | Item::More => self.paint_icon(c, s, u, glow, cx),
            Item::Sep => {
                // A double rule, the second one short.
                c.fill_rect(g.rect(u - 1.5, g.gap() + g.h * 0.2, 1., g.h * 0.6), t.text.fade(0.26));
                if c.soft() {
                    return c.restore();
                }
                c.fill_rect(g.rect(u + 1.5, g.gap() + g.h * 0.34, 1., g.h * 0.32), t.text.fade(0.18));
            }
            Item::Music => {
                plate(c, 1.);
                let Some(m) = &cx.state.media else { return c.restore() };
                let e = (g.h * 0.64).round();
                let (cover, play) = if g.vertical() {
                    (rect(cell.x + (cell.w - e) / 2., cell.y + 4., e, e), rect(cell.x, cell.y + e + 6., cell.w, 20.))
                } else {
                    (rect(cell.x + 6., cell.y + (cell.h - e) / 2., e, e), rect(cell.x + e + 9., cell.y, 18., cell.h))
                };
                widgets::draw_cover(c, m, cover, 3., t);
                if m.playing && !c.soft() {
                    c.stroke_rrect(cover.inset(-1.5), 4., 1., toplark_ui::accent(cx));
                }
                c.icon_solid(if m.playing { Icon::Pause } else { Icon::Play }, play.centered(13., 13.), t.text);
            }
            Item::Widget(w) => {
                let at = self.ptr.filter(|_| self.over.as_ref() == Some(&s.item));
                let mut r = self.widget_rect(s);
                let d = u - s.center() - s.shift.value;
                r = if g.vertical() { r.offset(0., d) } else { r.offset(d, 0.) };
                widgets::draw(c, *w, r, cx, g.vertical(), glow, at);
            }
            Item::TrayMore => {
                plate(c, 0.);
                let o = cell.center();
                let base = if g.vertical() { 180. } else { 90. };
                c.scoped(|c| {
                    // Points at where the icons are going to appear, and back once they are out.
                    c.transform(Transform::from_rotate_at(base + 180. * self.chevron.value, o.x, o.y));
                    c.icon(Icon::ChevronDown, rect(o.x - 7., o.y - 7., 14., 14.), 2., t.text_dim.mix(t.text, glow));
                });
            }
            Item::Tray(id) => {
                plate(c, 0.);
                if let Some(x) = cx.state.tray.iter().find(|x| x.id == *id) {
                    app_icon(c, x.icon.as_ref(), &x.tooltip, cell.centered(17., 17.));
                }
            }
            Item::Quick => {
                plate(c, 1.);
                self.paint_quick(c, cell, cx);
            }
            Item::Lang => {
                plate(c, 1.);
                c.text_mid(&cx.state.keyboard_layout, cell.inset_xy(2., 0.), &TextStyle::new(11.5, t.text).semibold().center());
            }
            Item::Clock => {
                plate(c, 2.);
                let (time, date) = clock_texts(cx);
                if g.vertical() {
                    let (hm, ap) = time.split_once(' ').unwrap_or((&time, ""));
                    let mut y = cell.y + (cell.h - if ap.is_empty() { 28. } else { 40. }) / 2.;
                    c.text_mid(hm, rect(cell.x, y, cell.w, 15.), &time_style(t.text).size(12.).center());
                    y += 14.;
                    if !ap.is_empty() {
                        c.text_mid(ap, rect(cell.x, y, cell.w, 12.), &time_style(t.text).size(9.5).center());
                        y += 12.;
                    }
                    // Day and month only: the weekday is in the tooltip.
                    let short = date.split_once(' ').map_or(date.as_str(), |d| d.1);
                    c.text_mid(short, rect(cell.x, y, cell.w, 13.), &date_style(t.text_dim).size(9.5).center());
                } else {
                    widgets::two_lines(c, cell, &time, &time_style(t.text).center(), &date, &date_style(t.text_dim).center());
                }
            }
            Item::Bell => {
                plate(c, 1.);
                let q = cell.centered(17., 17.);
                c.icon(Icon::Bell, q, 1.9, t.text);
                let n = cx.state.notifications.len() as u32;
                if n > 0 {
                    badge(c, pt(q.right() - 1., q.y + 1.5), n, t);
                }
            }
            Item::Desktop => {
                let l = lerp(0.3, 0.56, glow);
                c.fill_rrect(g.rect(u + 1., g.gap() + g.h * (1. - l) / 2., 1.5, g.h * l), 0.75, t.text.fade(lerp(0.14, 0.7, glow)));
            }
        }
        c.restore();
    }

    /// Start, an app or the overflow button: things that grow under the pointer.
    fn paint_icon(&self, c: &mut Canvas, s: &Slot, u: f32, glow: f32, cx: &Cx) {
        let (g, t) = (&self.geo, cx.theme);
        let e = g.icon * s.scale;
        let base = g.gap() + (g.h - g.icon) / 2.;
        // The plate follows the outline so the margin around it stays even.
        let plate = g.rect(u - (g.h - 6.) * s.scale / 2., g.gap() + 5., (g.h - 6.) * s.scale, (g.top(u) - g.gap() - 10.).max(1.));
        let group = if let Item::App(id) = &s.item { cx.state.taskbar.iter().find(|x| x.id == *id) } else { None };
        let wins = group.map_or(0, |x| self.windows_of(x, cx).len());
        let active = group.is_some_and(|x| x.active && wins > 0);
        let attention = group.is_some_and(|x| x.attention);
        let bg = if attention { t.warn.alpha(0.24) } else { t.card_hover.fade(0.75 * glow.max(if active { 0.6 } else { 0. })) };
        c.fill_rrect(plate, 5., bg);
        if (active || glow > 0.02) && !c.soft() {
            c.stroke_rrect(plate.inset(0.5), 4.5, 1., t.text.fade(0.2 * glow.max(if active { 1. } else { 0. })));
        }
        let icon = g.centered(u, base + e / 2., e, e);
        match &s.item {
            Item::Start => start_mark(c, icon.centered(e * 0.78, e * 0.78), glow, t.text),
            Item::More => {
                c.icon(Icon::Ellipsis, icon.centered(e * 0.8, e * 0.8), 2.2, t.text);
                let hid = |f: &dyn Fn(&TaskGroup) -> bool| cx.state.taskbar.iter().any(|x| self.hidden.contains(&x.id) && f(x));
                let col = if hid(&|x| x.attention) { Some(t.warn) } else { hid(&|x| x.active).then_some(t.accent) };
                if let Some(col) = col {
                    c.fill_rect(g.rect(u - 8., g.gap() + 3., 16., 2.), col);
                }
            }
            _ => {
                let Some(x) = group else { return };
                app_icon(c, x.icon.as_ref(), &x.name, icon);
                self.paint_marks(c, x, wins, active, u, s.scale, icon, cx);
            }
        }
    }

    /// Running, active, progress and unread marks of an app.
    #[allow(clippy::too_many_arguments)]
    fn paint_marks(&self, c: &mut Canvas, x: &TaskGroup, wins: usize, active: bool, u: f32, k: f32, icon: Rect, cx: &Cx) {
        let (g, t) = (&self.geo, cx.theme);
        let v = g.gap() + 3.;
        if let Some(p) = x.progress {
            let w = g.icon * k;
            c.fill_rect(g.rect(u - w / 2., v, w, 2.), t.text.fade(0.2));
            let p = if p.is_finite() { p.clamp(0.06, 1.) } else { 1. };
            // Fills left to right, or top to bottom on a side bar.
            c.fill_rect(g.rect(u - w / 2., v, w * p, 2.), t.good);
        } else if wins > 0 {
            let col = if x.attention { t.warn } else if active { toplark_ui::accent(cx) } else { t.text.fade(0.5) };
            if c.soft() {
                // A dot for each window, or a short bar under the app in use.
                if active {
                    return self.unread(c, x, icon, t, |c| c.fill_rrect(g.rect(u - 7., v - 1., 14., 3.), 1.5, col));
                }
                let n = wins.min(3);
                return self.unread(c, x, icon, t, |c| {
                    for i in 0..n {
                        let q = g.rect(u + (i as f32 - (n - 1) as f32 / 2.) * 5. - 1.5, v - 1., 3., 3.);
                        c.fill_circle(q.center(), 1.5, col);
                    }
                });
            }
            // A tally: one stroke for each window, crossed by a line under the app in use.
            let n = wins.min(5);
            for i in 0..n {
                c.fill_rect(g.rect(u + (i as f32 - (n - 1) as f32 / 2.) * 3.5 - 0.75, v, 1.5, if active { 5. } else { 4. }), col);
            }
            if active {
                let w = g.icon * 0.9 * k;
                c.fill_rect(g.rect(u - w / 2., v - 1., w, 2.), col);
            }
        }
        self.unread(c, x, icon, t, |_| {});
    }
    fn unread(&self, c: &mut Canvas, x: &TaskGroup, icon: Rect, t: &Theme, marks: impl FnOnce(&mut Canvas)) {
        marks(c);
        if x.badge > 0 {
            badge(c, pt(icon.right() - 1., icon.y + 2.), x.badge, t);
        }
    }

    fn paint_quick(&self, c: &mut Canvas, cell: Rect, cx: &Cx) {
        let t = cx.theme;
        let bat = pc_battery(cx);
        let icons = [network_icon(&cx.state.controls), volume_icon(&cx.state.audio)];
        if self.geo.vertical() {
            for (i, ic) in icons.into_iter().enumerate() {
                c.icon(ic, rect(cell.x + (cell.w - 16.) / 2., cell.y + 8. + i as f32 * 25., 16., 16.), 1.9, t.text);
            }
            if let Some(b) = bat {
                battery(c, rect(cell.x, cell.y + 56., cell.w, 14.), b, t);
                if cx.config.taskbar.show_battery_percent {
                    c.text_mid(&format!("{}%", b.percent), rect(cell.x, cell.y + 71., cell.w, 13.), &TextStyle::new(9.5, t.text).medium().center());
                }
            }
            return;
        }
        for (i, ic) in icons.into_iter().enumerate() {
            c.icon(ic, rect(cell.x + 10. + i as f32 * 26., cell.y + (cell.h - 17.) / 2., 17., 17.), 1.9, t.text);
        }
        if let Some(b) = bat {
            battery(c, rect(cell.x + 60., cell.y, 22., cell.h), b, t);
            if cx.config.taskbar.show_battery_percent {
                c.text_mid(&format!("{}%", b.percent), rect(cell.x + 86., cell.y, 32., cell.h), &TextStyle::new(11.5, t.text).medium());
            }
        }
    }

    fn paint_popup(&self, c: &mut Canvas, cx: &Cx) {
        let k = self.popup_k.value.clamp(0., 1.);
        if k < 0.01 || self.hidden.is_empty() || !self.popup {
            return;
        }
        let t = cx.theme;
        c.scoped(|c| {
            let r = self.popup_rect(cx);
            c.fade(k);
            c.scale_about(r.center(), lerp(0.96, 1., k));
            panel(c, r, 8., cx);
            for (i, id) in self.hidden.iter().enumerate() {
                let q = self.popup_cell(i, cx);
                if q.bottom() > r.bottom() {
                    break;
                }
                let Some(x) = cx.state.taskbar.iter().find(|x| x.id == *id) else { continue };
                if self.over_cell == Some(i) || x.active {
                    c.fill_rrect(q.inset(2.), 5., t.card_hover.fade(if self.over_cell == Some(i) { 1. } else { 0.6 }));
                }
                let ic = rect(q.x + (q.w - 28.) / 2., q.y + 9., 28., 28.);
                app_icon(c, x.icon.as_ref(), &x.name, ic);
                if x.badge > 0 {
                    badge(c, pt(ic.right() - 1., ic.y + 2.), x.badge, t);
                }
                c.text_mid(&x.name, rect(q.x + 5., q.y + 42., q.w - 10., 16.), &TextStyle::new(10.5, t.text).center());
                if !x.windows.is_empty() {
                    let col = if x.active { t.accent } else { t.text.fade(0.5) };
                    c.fill_rect(rect(q.x + q.w / 2. - 6., q.bottom() - 6., 12., 1.5), col);
                }
            }
        });
    }

    fn paint_tip(&self, c: &mut Canvas, cx: &Cx) {
        let k = self.tip.value.clamp(0., 1.);
        let Some((item, text)) = self.tip_of.as_ref().filter(|_| k > 0.01) else { return };
        let Some(s) = self.slot(item) else { return };
        let (g, t) = (&self.geo, cx.theme);
        let st = TextStyle::new(12.5, t.text).label();
        let max = if g.vertical() { 226. } else { (g.len - 40.).max(60.) };
        let w = measure(text, &st).min(max - 22.).ceil() + 22.;
        let u = s.center();
        let r = if g.vertical() {
            let p = g.point(u, g.top(u) + 8. + (k - 1.) * 4.);
            let x = if g.side == BarSide::Left { p.x } else { p.x - w };
            rect(x, p.y - 14., w, 28.)
        } else {
            let p = g.point(u, g.top(u) + 8. + (k - 1.) * 4.);
            rect((p.x - w / 2.).clamp(4., (g.len - w - 4.).max(4.)), p.y - 28., w, 28.)
        };
        c.scoped(|c| {
            c.fade(k);
            let shape = Path::rrect(r, 5.);
            ring_shadow(c, r, 5., 0.4);
            if t.glass.is_some() {
                // Glass this small is hard to read; a dark plate keeps the words clear.
                c.fill_path(&shape, t.surface.alpha(0.88));
            } else {
                toplark_ui::paint_surface(c, &shape, cx);
            }
            c.stroke_rrect(r, 5., 1., t.border);
            c.fill_rect(rect(r.x + 5., r.y, 14., 1.5), t.accent);
            c.text_mid(text, r.inset_xy(11., 0.), &st.center());
        });
    }
}
