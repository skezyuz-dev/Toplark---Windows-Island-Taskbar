use super::*;
use crate::banner::clock;
use chrono::Local;
use toplark_ui::fmt::clock_secs;
use toplark_ui::FieldResult;

pub struct Reminders {
    input: Input,
    scroll: Scroll,
}
impl Default for Reminders {
    fn default() -> Self {
        Reminders { input: Input::new("water the fern at 6"), scroll: Scroll::default() }
    }
}
const ROW: f32 = 40.;
const TIMER_W: f32 = 168.;

/// "in 12 min", "Today 17:30", "Tomorrow 9:00", "Wed 9:00", "3 Mar 9:00".
fn due(r: &Reminder, cfg: &Config) -> String {
    let now = Local::now();
    let left = r.due - now;
    let days = (r.due.date_naive() - now.date_naive()).num_days();
    if left.num_seconds() <= 0 {
        return "Now".into();
    }
    if left.num_minutes() < 60 {
        return format!("in {} min", left.num_minutes() + 1);
    }
    let at = clock(r.due, cfg);
    match days {
        0 => format!("Today {at}"),
        1 => format!("Tomorrow {at}"),
        2..=6 => format!("{} {at}", r.due.format("%a")),
        _ => format!("{} {at}", r.due.format("%-d %b")),
    }
}

impl TabView for Reminders {
    fn height(&self, _cx: &Cx) -> f32 {
        204.
    }
    fn update(&mut self, dt: f32, _cx: &Cx) -> Redraw {
        if self.scroll.step(dt) { Redraw::Now } else { Redraw::In(std::time::Duration::from_secs(15)) }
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
    fn click(&mut self, id: Id, p: Point, _cx: &Cx, out: &mut Out) {
        match id.0 {
            "field" => self.input.click(p),
            "add" => match self.input.take() {
                Some(s) => out.push(Action::AddReminder(s)),
                None => self.input.field.focus(),
            },
            _ => {}
        }
    }
    fn key(&mut self, e: &Event, _cx: &Cx, out: &mut Out) -> bool {
        match self.input.key(e, out) {
            Some(FieldResult::Submit) => {
                if let Some(s) = self.input.take() {
                    out.push(Action::AddReminder(s));
                }
            }
            Some(FieldResult::Cancel) => self.blur(),
            r => return r.is_some(),
        }
        true
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        let (s, t) = (ui.cx.state, ui.t);
        let w = R - L - TIMER_W - 10.;
        self.input.draw(ui, Id("field", 0), rect(L, TOP - 4., w - 40., 30.), Some(Icon::Pencil));
        let add = rect(L + w - 34., TOP - 4., 34., 30.);
        let g = ui.hot_tip(Id("add", 0), add, What::Msg, "Add");
        ui.c.fill_rrect(add, 6., ui.accent.mix(t.text, g * 0.18));
        ui.c.icon(Icon::Plus, add.centered(15., 15.), 2.2, on(ui.accent));

        let view = rect(L, TOP + 34., w, h - TOP - 34. - 6.);
        let mut list: Vec<_> = s.reminders.iter().collect();
        list.sort_by_key(|r| r.due);
        if list.is_empty() {
            ui.empty(view, Icon::AlarmClock, "Nothing planned", "Type what and when; the ledge tells you in time.");
        } else {
            ui.scrolled(view, &self.scroll, list.len() as f32 * ROW, |ui, y| {
                for (i, r) in list.iter().enumerate() {
                    let q = rect(L, y + i as f32 * ROW, w, ROW);
                    if q.bottom() < view.y || q.y > view.bottom() {
                        continue;
                    }
                    let x_id = Id("del", r.id);
                    let done = Id("tick", r.id);
                    let over = ui.touch.pointer.is_some_and(|p| q.contains(p)) as u8 as f32;
                    ui.hot(Id("row", r.id), q, What::Block);
                    if r.ringing {
                        ui.c.fill_rect(q, t.warn.alpha(0.18));
                    } else {
                        ui.c.fill_rect(q, t.card_hover.fade(over * 0.6));
                    }
                    ui.c.fill_rect(rect(q.x, q.bottom() - 1., q.w, 1.), t.text.fade(0.13));
                    let o = pt(q.x + 12., q.y + ROW / 2.);
                    let g = ui.hot_tip(done, rect(o.x - 13., o.y - 13., 26., 26.), What::Act(Action::DoneReminder(r.id)), "Done");
                    ui.c.stroke_rrect(rect(o.x - 7., o.y - 7., 14., 14.), 3., 1.5, if r.ringing { t.warn } else { t.text_faint.mix(t.good, g) });
                    if g > 0.05 {
                        ui.c.icon(Icon::Check, rect(o.x - 4.5, o.y - 4.5, 9., 9.), 3.2, t.good.fade(g));
                    }
                    let tw = q.w - 40. - 34.;
                    ui.c.text_mid(&r.text, rect(q.x + 32., q.y + 3., tw, 18.), &ui.st(13.).medium());
                    let when = due(r, ui.cx.config);
                    let st = ui.dim(11.5).color(if r.ringing { t.warn } else { t.text_dim });
                    ui.c.text_mid(&when, rect(q.x + 32., q.y + 20., tw, 16.), &st);
                    let rep = match r.repeat {
                        Repeat::Never => "",
                        Repeat::Daily => "Every day",
                        Repeat::Weekdays => "Weekdays",
                        Repeat::Weekly => "Weekly",
                    };
                    if !rep.is_empty() {
                        let x = q.x + 32. + measure(&when, &st) + 9.;
                        ui.c.icon(Icon::Repeat, rect(x, q.y + 23., 10., 10.), 2.4, t.text_faint);
                        ui.c.text_mid(rep, rect(x + 14., q.y + 20., 80., 16.), &ui.dim(11.5).color(t.text_faint));
                    }
                    ui.close_x(x_id, pt(q.right() - 18., o.y), over.max(ui.touch.glow(x_id)), "Delete", What::Act(Action::DeleteReminder(r.id)));
                }
            });
        }
        focus(ui, rect(R - TIMER_W, TOP - 4., TIMER_W, h - TOP + 4. - 10.));
    }
}

/// Work/break timer.
fn focus(ui: &mut Ui, r: Rect) {
    let (k, t) = (&ui.cx.state.timer, ui.t);
    plate(ui, r, 0.);
    let col = if k.on_break { t.good } else { ui.accent };
    ui.c.text_mid(if k.on_break { "Break" } else { "Focus" }, rect(r.x + 13., r.y + 8., 70., 20.), &ui.st(16.).label());
    if k.done_today > 0 {
        ui.c.text_mid(&format!("{} done", k.done_today), rect(r.x + 60., r.y + 9., r.w - 73., 18.), &ui.dim(11.5).right());
    }
    let total = (if k.on_break { k.break_min } else { k.focus_min }).max(1) * 60;
    ui.c.text_mid(&clock_secs(k.left as f64), rect(r.x + 13., r.y + 34., r.w - 20., 44.), &ui.st(40.).display());
    // One mark for every minute of the round, taller at each five.
    let min = (total / 60).clamp(1, 120);
    let step = (r.w - 26.) / min as f32;
    for i in 0..min {
        let gone = i as f32 >= k.left as f32 / 60.;
        let h = if i % 5 == 0 { 14. } else { 8. };
        ui.c.fill_rect(rect(r.x + 13. + i as f32 * step, r.y + 100. - h, (step * 0.5).clamp(1., 3.), h), if gone { t.text.fade(0.18) } else { col });
    }
    let y = r.bottom() - 40.;
    let b = rect(r.x + 13., y, r.w - 26. - 66., 28.);
    let g = ui.hot(Id("toggle", 0), b, What::Act(Action::TimerToggle));
    ui.c.fill_rrect(b, 6., col.mix(t.text, g * 0.18));
    ui.c.icon_solid(if k.running { Icon::Pause } else { Icon::Play }, b.centered(14., 14.), on(col));
    // Length can change while stopped; while running this starts the round over.
    let q = rect(b.right() + 6., y, 28., 28.);
    if k.running {
        ui.icon_btn(Id("reset", 0), q, Icon::RotateCcw, 15., "Start over", What::Act(Action::TimerReset));
    } else {
        ui.icon_btn(Id("less", 0), q, Icon::Minus, 15., "5 min less", What::Act(Action::TimerAdjust(-5)));
    }
    ui.icon_btn(Id("more", 0), q.offset(32., 0.), Icon::Plus, 15., "5 min more", What::Act(Action::TimerAdjust(5)));
}
