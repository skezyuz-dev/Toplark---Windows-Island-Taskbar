use crate::util::*;
use crate::{tile::Hit, Tile};
use toplark_gfx::*;
use toplark_model::*;

impl Tile {
    pub(crate) fn todo(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let b = r.inset(pad(r));
        let compact = r.h < 100.;
        let todos = &cx.state.todos;
        let open = todos.iter().filter(|t| !t.done).count();
        let bs = 20.;
        let plus = rect(b.right() - bs, b.y - 5., bs, bs);
        let icon = if self.field.focused { Icon::X } else { Icon::Plus };
        let list = if compact {
            // No room for a heading: the add button stands in a margin of its own.
            c.fill_rect(rect(plus.x - 8., b.y - 2., 1., b.h + 4.), k.text.fade(0.16));
            c.text_in(&open.to_string(), rect(plus.x - 4., b.bottom() - 19., bs + 8., 22.), &display(17., k.accent).center());
            rect(b.x, b.y - 4., b.w - bs - 16., b.h + 8.)
        } else {
            let head = rect(b.x, b.y, b.w, b.h);
            let area = heading(c, head, "To do", "", k);
            let left = if open == 0 { "all done".into() } else { format!("{open} left") };
            c.text_mid(&left, rect(b.x, b.y - 4., b.w - bs - 8., 19.), &ui(11.5, k.dim).medium().right());
            rect(area.x, area.y - 5., area.w, b.bottom() + 6. - area.y)
        };
        round_button(c, plus, icon, 12., k, self.hover.value(&Hit::TodoAdd));
        let row = if compact { (list.h / 3.).clamp(17., 24.) } else { 27. };
        let adding = self.field.focused;
        // Unfinished first, each part in the order it was written.
        let mut order: Vec<&Todo> = todos.iter().filter(|t| !t.done).collect();
        order.extend(todos.iter().filter(|t| t.done));
        let total = (order.len() + adding as usize) as f32 * row;
        self.max_scroll = (total - list.h).max(0.);
        let scroll = self.scroll.value.clamp(0., self.max_scroll);
        if order.is_empty() && !adding {
            c.text_mid("Nothing to do. Add a task with +", rect(list.x, list.y, list.w, list.h.min(40.)), &ui(12.5, k.dim));
        }
        let (hits, hover) = (&mut self.hits, &self.hover);
        hits.add(list, Hit::Area);
        c.scoped(|c| {
            if self.max_scroll > 0. {
                c.clip_rrect(list.inset_xy(-6., 0.), 0.);
            }
            let mut y = list.y - scroll;
            let text = ui(if compact { 12.5 } else { 13.5 }, k.text);
            let boxed = |line: Rect| rect(line.x, line.center().y - 6., 12., 12.);
            if adding {
                let line = rect(list.x, y, list.w, row);
                tick(c, boxed(line), false, 1., k);
                let f = rect(line.x + 21., line.y, line.w - 21., line.h);
                self.field.draw(c, f, &text, cx.theme, k.accent, self.phase % 1. < 0.55);
                self.field_rect = f;
                hits.add(line, Hit::Field);
                y += row;
            }
            for t in order {
                let line = rect(list.x, y, list.w, row);
                y += row;
                if line.bottom() < list.y || line.y > list.bottom() - 6. {
                    continue;
                }
                let hv = hover.value(&Hit::TodoToggle(t.id)).max(hover.value(&Hit::TodoDelete(t.id)));
                if !compact && !c.soft() {
                    c.fill_rect(rect(line.x, line.bottom() - 0.5, line.w, 1.), k.text.fade(0.1));
                }
                let q = boxed(line);
                // Finished tasks get a pen stroke through the box, not a tick.
                if c.soft() {
                    tick(c, q, t.done, hv, k);
                } else if t.done {
                    c.stroke_rrect(q, 2., 1.2, k.faint);
                    c.line(pt(q.x + 2.5, q.bottom() - 2.5), pt(q.right() + 2.5, q.y - 2.5), 2., k.accent);
                } else {
                    c.stroke_rrect(q, 2., 1.4, k.dim.mix(k.accent, hv));
                    c.line(pt(q.x + 2.5, q.bottom() - 2.5), pt(q.x + 2.5 + 12. * hv, q.bottom() - 2.5 - 12. * hv), 2., k.accent.fade(0.6 * hv));
                }
                let tr = rect(line.x + 21., line.y, line.w - 21. - 22. * hv, line.h);
                c.text_mid(&t.text, tr, &if t.done { text.color(k.faint) } else { text });
                hits.add(line, Hit::TodoToggle(t.id));
                if hv > 0.02 {
                    let x = rect(line.right() - 20., line.center().y - 10., 20., 20.);
                    let on = hover.value(&Hit::TodoDelete(t.id));
                    c.icon(Icon::Trash, x.centered(13., 13.), 2., k.dim.mix(cx.theme.bad, on).fade(hv));
                    hits.add(x, Hit::TodoDelete(t.id));
                }
            }
        });
        if self.max_scroll > 0. {
            scrollbar(c, list, scroll, total, k);
        }
        self.hits.add(plus, Hit::TodoAdd);
    }

    pub(crate) fn note(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let mut b = r.inset(pad(r));
        if r.h >= 100. {
            b = heading(c, b, "Note", "", k);
        }
        // The margin line of a notebook page.
        if !c.soft() {
            c.fill_rect(rect(b.x + 1., b.y - 2., 1., b.h + 2.), k.accent.fade(0.55));
            b = rect(b.x + 12., b.y, b.w - 12., b.h);
        }
        // While it is being typed in, this copy is the newest one.
        if !self.area.focused {
            self.area.set(&cx.state.note);
        }
        let blink = self.blink();
        self.area.draw(c, b, &ui(13.5, k.text).leading(1.5), cx.theme, k.accent, blink);
        self.hits.add(b.inset(-4.), Hit::Note);
    }

    pub(crate) fn field_style(&self) -> TextStyle {
        match self.cfg.kind {
            WidgetKind::Currency => crate::money::amount_style(Color::WHITE),
            _ => ui(14., Color::WHITE),
        }
    }
}

/// Mark in front of a task: a square, or a circle that fills up in the Soft finish.
fn tick(c: &mut Canvas, q: Rect, done: bool, hover: f32, k: &Ink) {
    if !c.soft() {
        return c.stroke_rrect(q, 2., 1.4, k.accent);
    }
    let (o, r) = (q.center(), 7.5);
    if done {
        c.fill_circle(o, r, k.accent);
        c.icon(Icon::Check, q.centered(10., 10.), 3., on(k.accent));
    } else {
        c.fill_circle(o, r, k.accent.fade(0.3 * hover));
        c.stroke_circle(o, r - 0.75, 1.5, k.dim.mix(k.accent, hover));
    }
}

pub(crate) fn scrollbar(c: &mut Canvas, list: Rect, scroll: f32, total: f32, k: &Ink) {
    let h = (list.h * list.h / total).max(12.);
    let y = list.y + (list.h - h) * (scroll / (total - list.h).max(1.)).clamp(0., 1.);
    c.fill_rect(rect(list.right() + 5., y, 1.5, h), k.text.fade(0.35));
}
