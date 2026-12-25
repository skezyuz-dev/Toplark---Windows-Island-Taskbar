//! Size and drawing of one row and its control.
use crate::spec::*;
use crate::{Hit, Settings};
use toplark_gfx::*;
use toplark_model::*;

pub const PAD: f32 = 16.;
const FIELD_H: f32 = 30.;
const ITEM_H: f32 = 34.;
/// Parts above this are the options of a segmented choice; 0 is the control as a whole.
pub const OPTION: usize = 100;
/// The "Add" button of a list.
pub const ADD: usize = 1000;

pub fn label_style(t: &Theme) -> TextStyle {
    TextStyle::new(13.5, t.text).medium()
}
pub fn help_style(t: &Theme) -> TextStyle {
    TextStyle::new(12., t.text_dim).leading(1.35).lines(6)
}
fn button_width(s: &str) -> f32 {
    measure(s, &TextStyle::new(13., Color::WHITE).medium()) + 28.
}
fn segment(s: &str) -> f32 {
    measure(s, &TextStyle::new(12.5, Color::WHITE).medium()) + 24.
}
/// Few short options sit side by side; the rest open a menu.
pub fn segmented(options: &[String]) -> bool {
    options.len() <= 4 && options.iter().map(|s| segment(s)).sum::<f32>() <= 300.
}
/// Width taken on the right of the label; 0 for controls below it.
fn control_width(c: &Control) -> f32 {
    match c {
        Control::Toggle { .. } => 40.,
        Control::Slider { .. } => 250.,
        Control::Choice { options, .. } if segmented(options) => options.iter().map(|s| segment(s)).sum::<f32>() + 4.,
        Control::Choice { .. } => 190.,
        Control::Text { .. } => 260.,
        Control::Color { swatches, .. } => 100. + swatches.len() as f32 * 27.,
        Control::Hotkey { .. } => 180.,
        Control::Buttons(b) => b.iter().map(|b| button_width(&b.label) + 8.).sum::<f32>() - 8.,
        _ => 0.,
    }
}
fn text_width(row: &Row, w: f32) -> f32 {
    let cw = control_width(&row.control);
    w - 2. * PAD - if cw > 0. { cw + 20. } else { 0. } - if row.icon.is_some() { 32. } else { 0. }
}
fn text_height(row: &Row, w: f32, t: &Theme) -> f32 {
    let label = if row.label.is_empty() { 0. } else { 19. };
    let help = if row.help.is_empty() { 0. } else { layout_text(&row.help, &help_style(t), Some(text_width(row, w).max(40.)), 1.).height };
    label + help
}
fn code_height(s: &str, w: f32) -> f32 {
    layout_text(s, &code_style(Color::WHITE), Some(w - 2. * PAD - 70.), 1.).height + 20.
}
fn code_style(c: Color) -> TextStyle {
    TextStyle::new(11.5, c).mono().leading(1.4).lines(12)
}

pub fn height(row: &Row, w: f32, cx: &Cx) -> f32 {
    let text = text_height(row, w, cx.theme);
    let below = match &row.control {
        Control::List { items, .. } => 10. + items.len() as f32 * ITEM_H + FIELD_H,
        Control::Ask { .. } => 10. + FIELD_H,
        Control::Code(s) => 10. + code_height(s, w),
        Control::Custom(c) => return c.height(w - 2. * PAD, cx) + 2. * PAD,
        _ => 0.,
    };
    (text + below + 24.).max(48.)
}

/// The theme's own card colours are made for lying on glass, not on a card; there they vanish.
pub fn plain_pill(c: &mut Canvas, r: Rect, label: &str, t: &Theme, primary: bool, hover: f32) {
    if primary {
        return toplark_ui::pill(c, r, label, t, true, hover);
    }
    let rad = (r.h * 0.22).min(6.);
    c.fill_rrect(r, rad, t.text.fade(lerp(0.03, 0.13, hover)));
    c.stroke_rrect(r, rad, 1., t.text.fade(lerp(0.28, 0.5, hover)));
    c.text_mid(label, r, &TextStyle::new((r.h * 0.46).min(13.), t.text).medium().center());
}
pub fn switch_shape(c: &mut Canvas, r: Rect, on: f32, t: &Theme, accent: Color) {
    toplark_ui::toggle(c, r, on, t, accent);
}

impl Settings {
    fn hot(&self, id: Id, part: usize) -> f32 {
        self.hover.value(&Hit::Part(id, part))
    }
    pub(crate) fn ring_around(&self, c: &mut Canvas, id: Id, part: usize, r: Rect, radius: f32, accent: Color) {
        if self.ring && self.focus == Some((id, part)) {
            c.stroke_rrect(r.inset(-3.), radius + 3., 2., accent);
        }
    }
    pub(crate) fn push_button(&mut self, c: &mut Canvas, r: Rect, label: &str, primary: bool, on: bool, id: Id, part: usize, cx: &Cx) {
        let hover = self.hot(id, part);
        c.scoped(|c| {
            if !on {
                c.fade(0.45);
            }
            plain_pill(c, r, label, cx.theme, primary, if on { hover } else { 0. });
        });
        if on {
            self.add(r, Hit::Part(id, part));
        }
        self.ring_around(c, id, part, r, 6., toplark_ui::accent(cx));
    }
    /// A text box; shows the text being typed, a draft that was not accepted, or `value`.
    #[allow(clippy::too_many_arguments)]
    fn text_box(&mut self, c: &mut Canvas, r: Rect, id: Id, part: usize, value: &str, hint: &str, mono: bool, cx: &Cx) {
        let t = cx.theme;
        let active = self.focus == Some((id, part));
        let edge = if active { toplark_ui::accent(cx) } else { t.border.mix(t.text_faint, self.hot(id, part) * 0.6) };
        c.fill_rrect(r, 5., t.text.fade(0.05));
        c.stroke_rrect(r.inset(0.5), 4.5, if active { 1.5 } else { 1. }, edge);
        let st = TextStyle::new(12.5, t.text);
        let st = if mono { st.mono() } else { st };
        let inner = r.inset_xy(10., 0.);
        if active {
            self.field.placeholder = hint.into();
            self.field.draw(c, inner, &st, t, toplark_ui::accent(cx), self.caret_on());
            self.field_rect = inner;
        } else {
            let shown = self.draft(id).unwrap_or(value);
            if shown.is_empty() { c.text_mid(hint, inner, &st.color(t.text_faint)) } else { c.text_mid(shown, inner, &st) };
        }
        self.add(r, Hit::Part(id, part));
    }

    pub(crate) fn draw_row(&mut self, c: &mut Canvas, r: Rect, row: &Row, cx: &Cx) {
        let (t, id, accent) = (cx.theme, row.id, toplark_ui::accent(cx));
        if let Control::Custom(k) = &row.control {
            return self.draw_custom(c, r.inset(PAD), *k, id, cx);
        }
        let mut x = r.x + PAD;
        let tw = text_width(row, r.w);
        let th = text_height(row, r.w, t);
        let cw = control_width(&row.control);
        let y = if cw > 0. || matches!(row.control, Control::Plain) { r.y + (r.h - th) / 2. } else { r.y + 12. };
        if let Some(i) = row.icon {
            c.icon(i, rect(x, r.center().y - 9., 18., 18.), 1.8, t.text_dim);
            x += 32.;
        }
        let mut hy = y;
        if !row.label.is_empty() {
            c.text_in(&row.label, rect(x, y, tw, 19.), &label_style(t));
            hy += 19.;
        }
        match self.error.filter(|e| e.0 == id) {
            Some((_, e)) if row.help.is_empty() => _ = c.text_in(e, rect(x, r.bottom() - 15., tw, 14.), &TextStyle::new(11., t.bad)),
            Some((_, e)) => _ = c.text_in(e, rect(x, hy, tw, 40.), &help_style(t).color(t.bad)),
            None => _ = c.text_in(&row.help, rect(x, hy, tw, 200.), &help_style(t)),
        }
        let q = rect(r.right() - PAD - cw, r.center().y - FIELD_H / 2., cw, FIELD_H);
        let below = rect(r.x + PAD, y + th + 10., r.w - 2. * PAD, FIELD_H);
        match &row.control {
            Control::Toggle { on, .. } => {
                let s = rect(q.x, q.center().y - 11., 40., 22.);
                let v = self.switch(id, *on);
                switch_shape(c, s, v, t, accent);
                // The whole row switches it.
                self.add(r, Hit::Part(id, 0));
                self.ring_around(c, id, 0, s, 11., accent);
            }
            Control::Slider { v, min, max, show, .. } => {
                let s = rect(q.x, q.y, q.w - 62., q.h);
                let held = self.sliding == Some(id);
                toplark_ui::slider(c, s, (v - min) / (max - min), if held { 1. } else { 0.55 + 0.45 * self.hot(id, 0) }, t, accent);
                c.text_mid(&show(*v), q, &TextStyle::new(12.5, t.text_dim).right());
                self.add(s, Hit::Part(id, 0));
                self.ring_around(c, id, 0, s.inset_xy(-4., 4.), 8., accent);
            }
            Control::Choice { at, options, .. } if segmented(options) => {
                let soft = c.soft();
                if soft {
                    c.fill_rrect(q, q.h / 2., t.text.fade(0.09));
                } else {
                    c.fill_rect(rect(q.x, q.bottom() - 3., q.w, 1.), t.text.fade(0.2));
                }
                let mut x = q.x + 2.;
                for (i, o) in options.iter().enumerate() {
                    let s = rect(x, q.y + 2., segment(o), q.h - 4.);
                    x += s.w;
                    let on = *at == Some(i);
                    if on && soft {
                        c.fill_rrect(s, s.h / 2., t.text.fade(0.18));
                    } else if on {
                        c.fill_rrect(rect(s.x, s.y, s.w, s.h - 2.), Radii(4., 4., 0., 0.), t.text.fade(0.09));
                        c.fill_rect(rect(s.x, s.bottom() - 2.5, s.w, 2.5), accent);
                    }
                    let col = if on { t.text } else { t.text_dim.mix(t.text, self.hot(id, OPTION + i)) };
                    c.text_mid(o, s, &TextStyle::new(12.5, col).medium().center());
                    self.add(s, Hit::Part(id, OPTION + i));
                }
                self.ring_around(c, id, 0, q, 9., accent);
            }
            Control::Choice { at, options, .. } => {
                c.fill_rrect(q, 5., t.text.fade(lerp(0.07, 0.13, self.hot(id, 0))));
                let now = at.and_then(|i| options.get(i)).map_or("Choose", |s| s.as_str());
                c.text_mid(now, rect(q.x + 12., q.y, q.w - 38., q.h), &TextStyle::new(12.5, t.text).medium());
                c.icon(Icon::ChevronDown, rect(q.right() - 24., q.center().y - 7., 14., 14.), 2., t.text_dim);
                self.add(q, Hit::Part(id, 0));
                self.ring_around(c, id, 0, q, 8., accent);
            }
            Control::Text { value, hint, .. } => self.text_box(c, q, id, 0, value, hint, false, cx),
            Control::Ask { hint, start, button, .. } => {
                let bw = button_width(button);
                self.text_box(c, rect(below.x, below.y, below.w - bw - 10., FIELD_H), id, 0, start, hint, false, cx);
                self.push_button(c, rect(below.right() - bw, below.y, bw, FIELD_H), button, false, true, id, 1, cx);
            }
            Control::List { items, hint, .. } => {
                for (i, s) in items.iter().enumerate() {
                    let q = rect(below.x, below.y + i as f32 * ITEM_H, below.w, ITEM_H - 4.);
                    c.fill_rrect(q, 5., t.text.fade(0.045));
                    c.text_mid(s, rect(q.x + 12., q.y, q.w - 50., q.h), &TextStyle::new(12.5, t.text));
                    let x = rect(q.right() - 30., q.y + 2., 26., 26.);
                    toplark_ui::icon_button(c, x, Icon::Trash, 14., t.text_dim, self.hot(id, i), t);
                    self.add(x, Hit::Part(id, i));
                    self.ring_around(c, id, i, x, 8., accent);
                }
                let q = below.offset(0., items.len() as f32 * ITEM_H);
                self.text_box(c, rect(q.x, q.y, q.w - 72., q.h), id, items.len(), "", hint, false, cx);
                self.push_button(c, rect(q.right() - 62., q.y, 62., q.h), "Add", false, true, id, ADD, cx);
            }
            Control::Color { value, swatches, .. } => {
                for (i, s) in swatches.iter().enumerate() {
                    let o = pt(q.x + 12. + i as f32 * 27., q.center().y);
                    let part = i + 1;
                    c.fill_circle(o, 9. + self.hot(id, part), Color::parse(s).unwrap_or(t.text));
                    c.stroke_circle(o, 9.5, 1., t.text.fade(0.25));
                    if value.eq_ignore_ascii_case(s) {
                        c.stroke_circle(o, 12.5, 1.5, t.text);
                    }
                    let b = rect(o.x - 13., o.y - 13., 26., 26.);
                    self.add(b, Hit::Part(id, part));
                    self.ring_around(c, id, part, b.inset(3.), 10., accent);
                }
                self.text_box(c, rect(q.right() - 90., q.y, 90., q.h), id, 0, value, "#rrggbb", true, cx);
            }
            Control::Hotkey { value, .. } => {
                let rec = self.recording == Some(id);
                c.fill_rrect(q, 5., t.text.fade(lerp(0.06, 0.12, self.hot(id, 0))));
                if rec {
                    c.stroke_rrect(q.inset(0.5), 4.5, 1.5, accent);
                }
                let (s, col) = if rec { ("Press the keys".into(), accent) } else if value.is_empty() { ("Off".into(), t.text_faint) } else { (crate::keys::pretty(value), t.text) };
                c.text_mid(&s, q, &TextStyle::new(12.5, col).medium().center());
                self.add(q, Hit::Part(id, 0));
                self.ring_around(c, id, 0, q, 8., accent);
            }
            Control::Buttons(b) => {
                let mut x = q.x;
                for (i, b) in b.iter().enumerate() {
                    let w = button_width(&b.label);
                    self.push_button(c, rect(x, q.y, w, q.h), &b.label, b.primary, b.press.is_some(), id, i, cx);
                    x += w + 8.;
                }
            }
            Control::Code(s) => {
                let q = rect(below.x, below.y, below.w, code_height(s, r.w));
                c.fill_rrect(q, 5., t.text.fade(0.05));
                c.text_in(s, rect(q.x + 12., q.y + 10., q.w - 82., q.h), &code_style(t.text));
                self.push_button(c, rect(q.right() - 62., q.y + 5., 56., 24.), "Copy", false, true, id, 0, cx);
            }
            Control::Plain | Control::Custom(_) => {}
        }
    }
}
