use super::*;
use toplark_ui::FieldResult;

pub struct Launcher {
    search: Input,
    picking: bool,
    scroll: Scroll,
}
impl Default for Launcher {
    fn default() -> Self {
        Launcher { search: Input::new("Find an app"), picking: false, scroll: Scroll::default() }
    }
}
const COLS: usize = 7;
const CELL: f32 = (R - L) / COLS as f32;
const ROW: f32 = 74.;

impl Launcher {
    fn found<'a>(&self, cx: &'a Cx) -> Vec<&'a App> {
        let q = self.search.field.text.trim().to_lowercase();
        let mut v: Vec<_> = cx.state.apps.iter().filter(|a| a.name.to_lowercase().contains(&q) && !cx.config.launcher.contains(&a.id)).collect();
        // Names that begin with the query come first.
        v.sort_by_key(|a| !a.name.to_lowercase().starts_with(&q));
        v.truncate(40);
        v
    }
    fn add(&mut self, id: String, cx: &Cx, out: &mut Out) {
        out.config(cx, |c| {
            if !c.launcher.contains(&id) {
                c.launcher.push(id)
            }
        });
        self.close();
    }
    fn close(&mut self) {
        self.picking = false;
        self.search.field.clear();
        self.search.field.focused = false;
        self.scroll.reset();
    }
}

impl TabView for Launcher {
    fn height(&self, cx: &Cx) -> f32 {
        if self.picking {
            return 224.;
        }
        let rows = (cx.config.launcher.len() + 1).div_ceil(COLS).clamp(1, 2) as f32;
        (TOP + rows * (ROW + 6.) + 8.).max(112.)
    }
    fn update(&mut self, dt: f32, _cx: &Cx) -> Redraw {
        if self.scroll.step(dt) { Redraw::Now } else { Redraw::Idle }
    }
    fn wheel(&mut self, _p: Point, d: f32) -> bool {
        self.scroll.wheel(d)
    }
    fn typing(&self) -> bool {
        self.search.field.focused
    }
    fn blur(&mut self) {
        self.search.field.focused = false;
    }
    fn shown(&mut self, _keys: bool, _cx: &Cx) {
        self.close();
    }
    fn click(&mut self, id: Id, p: Point, cx: &Cx, out: &mut Out) {
        match id.0 {
            "add" => {
                self.picking = true;
                self.scroll.reset();
                self.search.field.focus();
            }
            "search" => self.search.click(p),
            "back" => self.close(),
            "pick" => {
                if let Some(a) = self.found(cx).get(id.1 as usize) {
                    let a = a.id.clone();
                    self.add(a, cx, out);
                }
            }
            "remove" => out.config(cx, |c| {
                if (id.1 as usize) < c.launcher.len() {
                    c.launcher.remove(id.1 as usize);
                }
            }),
            _ => {}
        }
    }
    fn key(&mut self, e: &Event, cx: &Cx, out: &mut Out) -> bool {
        match self.search.key(e, out) {
            Some(FieldResult::Submit) => {
                if let Some(a) = self.found(cx).first() {
                    let a = a.id.clone();
                    self.add(a, cx, out);
                }
            }
            Some(FieldResult::Cancel) => self.close(),
            Some(FieldResult::Changed) => self.scroll.reset(),
            r => return r.is_some(),
        }
        true
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        let t = ui.t;
        if self.picking {
            ui.icon_btn(Id("back", 0), rect(L - 4., TOP - 3., 28., 28.), Icon::ChevronLeft, 16., "Back", What::Msg);
            self.search.draw(ui, Id("search", 0), rect(L + 28., TOP - 4., R - L - 28., 30.), Some(Icon::Search));
            let view = rect(L, TOP + 34., R - L, h - TOP - 34. - 8.);
            let list = self.found(ui.cx);
            if list.is_empty() {
                let body = if ui.cx.state.apps.is_empty() { "Still reading the list of installed apps." } else { "Try fewer letters." };
                return ui.empty(view, Icon::Search, "No app found", body);
            }
            let w = (R - L - 8.) / 2.;
            ui.scrolled(view, &self.scroll, list.len().div_ceil(2) as f32 * 40. - 4., |ui, y| {
                for (i, a) in list.iter().enumerate() {
                    let r = rect(L + (i % 2) as f32 * (w + 8.), y + (i / 2) as f32 * 40., w, 36.);
                    if r.bottom() < view.y || r.y > view.bottom() {
                        continue;
                    }
                    let g = ui.hot(Id("pick", i as u64), r, What::Msg);
                    plate(ui, r, g);
                    app_icon(ui.c, rect(r.x + 7., r.y + 6., 24., 24.), Some(a), t);
                    ui.c.text_mid(&a.name, rect(r.x + 39., r.y, r.w - 66., r.h), &ui.st(13.));
                    ui.c.icon(Icon::Plus, rect(r.right() - 22., r.y + 12., 12., 12.), 2.4, t.text_faint.mix(t.text, g));
                }
            });
            return;
        }
        let ids = &ui.cx.config.launcher;
        let rows = (ids.len() + 1).div_ceil(COLS);
        let view = rect(L, TOP - 2., R - L, h - TOP + 2. - 6.);
        ui.scrolled(view, &self.scroll, rows as f32 * (ROW + 6.) - 6., |ui, y| {
            let spot = |i: usize| rect(L + (i % COLS) as f32 * CELL + 3., y + (i / COLS) as f32 * (ROW + 6.), CELL - 6., ROW);
            for (i, id) in ids.iter().enumerate() {
                let app = ui.cx.state.apps.iter().find(|a| a.id == *id);
                let r = spot(i);
                let hid = Id("app", i as u64);
                let g = ui.hot(hid, r, What::Act(Action::Launch(id.clone())));
                let xid = Id("remove", i as u64);
                let g = g.max(ui.touch.glow(xid));
                if g > 0.01 {
                    ui.c.stroke_rrect(r, RAD, 1., t.text.fade(0.3 * g));
                    ui.c.fill_rect(rect(r.center().x - 12. * g, r.bottom() - 2., 24. * g, 2.), ui.accent.fade(g));
                }
                let s = 40. * if ui.touch.is_pressed(hid) { 0.92 } else { 1. + 0.05 * g };
                app_icon(ui.c, rect(r.x, r.y + 6., r.w, 42.).centered(s, s), app, t);
                // Without a match the id itself is still a usable label.
                let name = app.map_or_else(|| shelf::file_name(std::path::Path::new(id)), |a| a.name.clone());
                ui.c.text_mid(&name, rect(r.x + 3., r.y + 52., r.w - 6., 16.), &ui.st(11.5).center());
                ui.close_x(xid, pt(r.right() - 11., r.y + 11.), g, "Remove", What::Msg);
            }
            let r = spot(ids.len());
            let g = ui.hot(Id("add", 0), r, What::Msg);
            let q = rect(r.x, r.y + 6., r.w, 42.).centered(40., 40.);
            ui.c.fill_rrect(q, RAD, t.card.fade(g));
            ui.c.stroke_dashed(&Path::rrect(q.inset(0.7), RAD), 1.2, Some((4., 4.5)), t.text_faint);
            ui.c.icon(Icon::Plus, q.centered(16., 16.), 2., t.text_dim.mix(t.text, g));
            ui.c.text_mid("Add app", rect(r.x, r.y + 52., r.w, 16.), &ui.dim(11.5).center());
        });
    }
}
fn app_icon(c: &mut Canvas, r: Rect, a: Option<&App>, t: &Theme) {
    match a.and_then(|a| a.icon.as_ref()) {
        Some(i) => c.image_contain(i, r, 1.),
        None => {
            c.stroke_rrect(r.inset(1.), r.w * 0.18, 1.2, t.text.fade(0.35));
            c.icon(Icon::AppWindow, r.centered(r.w * 0.5, r.w * 0.5), 2., t.text_dim);
        }
    }
}
