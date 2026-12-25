use super::*;
use chrono::Local;
use toplark_ui::fmt::ago;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Notifications {
    scroll: Scroll,
    /// Apps whose stack is spread out.
    open: BTreeSet<String>,
}

const ROW: f32 = 50.;
const GAP: f32 = 5.;

/// Newest first, one entry per app with everything from it.
fn groups(s: &State) -> Vec<(&str, Vec<&Notification>)> {
    let mut g: Vec<(&str, Vec<&Notification>)> = vec![];
    for n in &s.notifications {
        match g.iter_mut().find(|x| x.0 == n.app) {
            Some(x) => x.1.push(n),
            None => g.push((&n.app, vec![n])),
        }
    }
    g
}

impl TabView for Notifications {
    fn height(&self, cx: &Cx) -> f32 {
        let n = self.rows(cx.state);
        if n == 0 { 128. } else { (TOP + 36. + n as f32 * (ROW + GAP) + 6.).clamp(150., 230.) }
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        if self.scroll.step(dt) {
            Redraw::Now
        } else if cx.state.notifications.is_empty() {
            Redraw::Idle
        } else {
            Redraw::In(std::time::Duration::from_secs(20))
        }
    }
    fn wheel(&mut self, _p: Point, d: f32) -> bool {
        self.scroll.wheel(d)
    }
    fn click(&mut self, id: Id, _p: Point, cx: &Cx, out: &mut Out) {
        let find = |id: u64| cx.state.notifications.iter().find(|n| n.id == id);
        match id.0 {
            "note" => {
                if let Some(n) = find(id.1) {
                    let many = cx.state.notifications.iter().filter(|o| o.app == n.app).count() > 1;
                    if many && !self.open.contains(&n.app) {
                        self.open.insert(n.app.clone());
                    } else {
                        out.actions.extend(n.action.clone());
                    }
                }
            }
            "stack" => {
                if let Some(n) = find(id.1) {
                    self.open.remove(&n.app);
                }
            }
            "dismiss-app" => {
                if let Some(n) = find(id.1) {
                    let same = cx.state.notifications.iter().filter(|o| o.app == n.app);
                    out.actions.extend(same.map(|o| Action::DismissNotification(o.id)));
                }
            }
            _ => {}
        }
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        let s = ui.cx.state;
        if s.notifications.is_empty() {
            let body = if ui.cx.config.notifications.mirror { "What apps tell you shows up here and stays on this PC." } else { "Mirroring Windows' notifications is off in Settings." };
            return ui.empty(rect(L, TOP - 6., R - L, h - TOP), Icon::Leaf, "All quiet", body);
        }
        heading(ui, "Notifications", &s.notifications.len().to_string());
        ui.pill(Id("clear", 0), rect(R - 72., TOP - 2., 72., 23.), "Clear all", false, What::Act(Action::ClearNotifications));
        let view = rect(L, TOP + 36., R - L, h - TOP - 36. - 6.);
        let content = self.rows(s) as f32 * (ROW + GAP) - GAP + 4.;
        let now = Local::now();
        ui.scrolled(view, &self.scroll, content, |ui, mut y| {
            for (app, list) in groups(s) {
                let spread = self.open.contains(app) && list.len() > 1;
                for (i, n) in list.iter().enumerate() {
                    if i > 0 && !spread {
                        break;
                    }
                    let r = rect(L, y, R - L, ROW);
                    y += ROW + GAP;
                    if r.bottom() < view.y - 8. || r.y > view.bottom() {
                        continue;
                    }
                    let stacked = !spread && list.len() > 1;
                    let id = Id("note", n.id);
                    let clickable = stacked || n.action.is_some();
                    let g = ui.hot(id, r, if clickable { What::Msg } else { What::Block });
                    let (what, tip) = if stacked { (What::Msg, "Dismiss all") } else { (What::Act(Action::DismissNotification(n.id)), "Dismiss") };
                    let xid = Id(if stacked { "dismiss-app" } else { "dismiss" }, n.id);
                    let over = ui.touch.pointer.is_some_and(|p| r.contains(p));
                    let near = g.max(ui.touch.glow(xid)).max(if over { 1. } else { 0. });
                    let t = ui.t;
                    if stacked {
                        // The edge of the next card peeks out below.
                        ui.c.fill_rect(rect(r.x + 8., r.bottom() + 1.5, r.w - 16., 1.), t.text.fade(0.3));
                    }
                    plate(ui, r, g);
                    let q = rect(r.x + 11., r.y + 11., 28., 28.);
                    match &n.icon {
                        Some(i) => ui.c.image_contain(i, q, 1.),
                        None => {
                            ui.c.stroke_rrect(q, 6., 1., t.text.fade(0.25));
                            ui.c.icon(Icon::Bell, q.centered(16., 16.), 2., t.text);
                        }
                    }
                    let when = ago((now - n.time).num_seconds());
                    let ws = ui.dim(11.5).mono().right();
                    ui.c.text_mid(&when, rect(r.right() - 74., r.y + 6., 62., 18.), &ws.color(t.text_dim.fade(1. - near)));
                    ui.close_x(xid, pt(r.right() - 19., r.y + 17.), near, tip, what);
                    let x = q.right() + 11.;
                    let mut w = r.right() - x - 84.;
                    ui.c.text_mid(if n.title.is_empty() { &n.app } else { &n.title }, rect(x, r.y + 6., w, 19.), &ui.st(14.).medium());
                    w += 70.;
                    if stacked || (spread && i == 0) {
                        let label = if stacked { format!("+{}", list.len() - 1) } else { "Less".into() };
                        let st = ui.st(11.).medium().center();
                        let cw = measure(&label, &st) + 14.;
                        let c = rect(r.right() - 11. - cw, r.y + 25.5, cw, 18.);
                        let g = ui.hot(Id(if stacked { "note" } else { "stack" }, n.id), c, What::Msg);
                        ui.c.stroke_rrect(c, 4., 1., t.text.fade(lerp(0.25, 0.6, g)));
                        ui.c.text_mid(&label, c, &st);
                        w -= cw;
                    }
                    ui.c.text_mid(&n.body, rect(x, r.y + 25.5, w, 17.), &ui.dim(12.5));
                }
            }
        });
    }
}
impl Notifications {
    fn rows(&self, s: &State) -> usize {
        groups(s).iter().map(|(a, l)| if self.open.contains(*a) { l.len() } else { 1 }).sum()
    }
}
