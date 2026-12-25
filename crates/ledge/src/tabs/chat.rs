use super::*;

pub struct Chat {
    input: Input,
    scroll: Scroll,
    seen: usize,
    editing: bool,
}
impl Default for Chat {
    fn default() -> Self {
        Chat { input: Input::new("Channel name"), scroll: Scroll::default(), seen: 0, editing: false }
    }
}

const LINE: f32 = 18.5;

/// Nudges a chosen name colour until it reads on the surface.
fn readable(c: &str, t: &Theme) -> Color {
    let k = Color::parse(c).unwrap_or(t.accent);
    if t.light && k.luma() > 0.45 {
        k.mix(Color::BLACK, 0.5)
    } else if !t.light && k.luma() < 0.35 {
        k.mix(Color::WHITE, 0.45)
    } else {
        k
    }
}

impl TabView for Chat {
    fn height(&self, cx: &Cx) -> f32 {
        if cx.config.twitch_channel.is_empty() || self.editing { 160. } else { 222. }
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        // Follow new lines unless the user scrolled back to read.
        if cx.state.chat.len() != self.seen {
            if self.scroll.at_end() || self.seen == 0 {
                self.scroll.end();
            }
            self.seen = cx.state.chat.len();
            return Redraw::Now;
        }
        if self.scroll.step(dt) { Redraw::Now } else { Redraw::Idle }
    }
    fn wheel(&mut self, _p: Point, d: f32) -> bool {
        self.scroll.wheel(d)
    }
    fn typing(&self) -> bool {
        self.input.field.focused
    }
    fn blur(&mut self) {
        self.input.field.focused = false;
    }
    fn click(&mut self, id: Id, p: Point, cx: &Cx, out: &mut Out) {
        match id.0 {
            "field" => self.input.click(p),
            "ok" => self.submit(cx, out),
            "edit" => {
                self.editing = true;
                self.input.field.set(&cx.config.twitch_channel);
                self.input.field.focus();
            }
            _ => {}
        }
    }
    fn key(&mut self, e: &Event, cx: &Cx, out: &mut Out) -> bool {
        match self.input.key(e, out) {
            Some(toplark_ui::FieldResult::Submit) => self.submit(cx, out),
            Some(toplark_ui::FieldResult::Cancel) => {
                self.blur();
                self.editing = false;
            }
            r => return r.is_some(),
        }
        true
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        let cfg = ui.cx.config;
        if cfg.twitch_channel.is_empty() || self.editing {
            ui.empty(rect(L, TOP - 8., R - L, 90.), Icon::MessageCircle, "Read a Twitch chat here", "Type a channel. Reading needs no account, and nothing is posted.");
            let w = 270.;
            let x = L + 12.;
            self.input.draw(ui, Id("field", 0), rect(x, h - 46., w, 30.), Some(Icon::AtSign));
            ui.pill(Id("ok", 0), rect(x + w + 8., h - 46., 70., 30.), "Show", true, What::Msg);
            return;
        }
        heading(ui, &cfg.twitch_channel, "on Twitch");
        ui.icon_btn(Id("edit", 0), rect(R - 26., TOP - 3., 26., 26.), Icon::Pencil, 14., "Change channel", What::Msg);
        let view = rect(L, TOP + 35., R - L, h - TOP - 35. - 8.);
        if ui.cx.state.chat.is_empty() {
            ui.c.text_mid("Nobody has said anything yet", view, &ui.dim(13.).center());
            return;
        }
        let name = ui.st(13.).semibold();
        let body = ui.st(13.).lines(4).leading(LINE / 13.);
        // Heights first: the view sticks to the last line.
        let rows: Vec<(f32, f32)> = ui.cx.state.chat.iter().rev().take(80).map(|m| {
            let nw = measure(&m.user, &name).min(150.) + 8.;
            (nw, layout_text(&m.text, &body, Some(view.w - nw), 1.).lines.max(1) as f32 * LINE + 5.)
        }).collect();
        let total: f32 = rows.iter().map(|r| r.1).sum();
        ui.scrolled(view, &self.scroll, total, |ui, y| {
            let mut y = y + total + (view.h - total).max(0.);
            for (m, (nw, rh)) in ui.cx.state.chat.iter().rev().zip(&rows) {
                y -= rh;
                if y > view.bottom() || y + rh < view.y {
                    continue;
                }
                ui.c.text_in(&m.user, rect(view.x, y + 0.8, nw - 6., LINE), &name.color(readable(&m.color, ui.t)));
                ui.c.text_in(&m.text, rect(view.x + nw, y, view.w - nw, *rh), &body);
            }
        });
    }
}
impl Chat {
    fn submit(&mut self, cx: &Cx, out: &mut Out) {
        // People paste the page's address as often as the name.
        let s = self.input.field.text.trim().trim_end_matches('/');
        let s = s.rsplit('/').next().unwrap_or(s).trim_start_matches(['@', '#']).to_lowercase();
        let ok = s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if ok && (!s.is_empty() || self.editing) {
            out.config(cx, |c| c.twitch_channel = s);
            self.blur();
            self.editing = false;
        }
    }
}
