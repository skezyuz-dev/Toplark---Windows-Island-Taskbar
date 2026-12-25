//! Short messages that borrow the ledge: levels, devices, notifications, ringing reminders.
use crate::view::{Id, Ui, What};
use chrono::{DateTime, Local, Timelike};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum Banner {
    Toast(Toast),
    Reminder { id: u64, text: String, due: DateTime<Local> },
    /// A Claude Code session started waiting for the user, or finished.
    Claude { title: String, detail: String, project: String, done: bool },
}

impl Banner {
    /// What deserves the ledge now. A ringing reminder outranks everything.
    pub fn of(s: &State) -> Option<Banner> {
        ringing(s)
            .map(|r| Banner::Reminder { id: r.id, text: r.text.clone(), due: r.due })
            .or_else(|| s.toast.clone().map(Banner::Toast))
    }
    /// Same message with new numbers, so no cross-fade is needed.
    pub fn same_kind(&self, o: &Banner) -> bool {
        match (self, o) {
            (Banner::Toast(a), Banner::Toast(b)) => {
                std::mem::discriminant(&a.kind) == std::mem::discriminant(&b.kind) && (level(&a.kind).is_some() || a == b)
            }
            (Banner::Reminder { id: a, .. }, Banner::Reminder { id: b, .. }) => a == b,
            _ => false,
        }
    }
    pub fn size(&self) -> Size {
        match self {
            Banner::Reminder { .. } => Size::new(480., 70.),
            Banner::Claude { .. } => Size::new(410., 58.),
            Banner::Toast(t) => match t.kind {
                ToastKind::Volume(_) | ToastKind::Brightness(_) => Size::new(300., 44.),
                ToastKind::Mic(_) => Size::new(230., 44.),
                ToastKind::Battery(..) | ToastKind::Device => Size::new(320., 56.),
                ToastKind::Color(_) => Size::new(300., 56.),
                ToastKind::Info | ToastKind::Notification => {
                    let w = measure(&t.title, &title(Color::WHITE)).max(measure(&t.body, &body(Color::WHITE)));
                    Size::new((w + 92.).clamp(300., 440.), if t.body.is_empty() { 48. } else { 64. })
                }
            },
        }
    }
    pub fn level(&self) -> Option<f32> {
        match self {
            Banner::Toast(t) => level(&t.kind),
            _ => None,
        }
    }
}
fn level(k: &ToastKind) -> Option<f32> {
    match k {
        ToastKind::Volume(v) | ToastKind::Brightness(v) => Some(v.clamp(0., 1.)),
        ToastKind::Battery(p, _) => Some((*p).min(100) as f32 / 100.),
        _ => None,
    }
}
pub fn ringing(s: &State) -> Option<&Reminder> {
    s.reminders.iter().filter(|r| r.ringing).min_by_key(|r| r.due)
}
fn title(c: Color) -> TextStyle {
    TextStyle::new(15., c).display()
}
fn body(c: Color) -> TextStyle {
    TextStyle::new(12.5, c)
}
/// "8:25 AM" or "20:25".
pub fn clock(d: DateTime<Local>, cfg: &Config) -> String {
    let (t, ap) = fmt::time_parts(d.hour(), d.minute(), cfg.clock_24h);
    if ap.is_empty() { t } else { format!("{t} {ap}") }
}

pub fn draw(ui: &mut Ui, b: &Banner, size: Size, level: f32) {
    let r = rect(0., 0., size.w, size.h);
    match b {
        Banner::Reminder { id, text, due } => reminder(ui, *id, text, *due, r),
        Banner::Toast(t) => toast(ui, t, r, level),
        Banner::Claude { title, detail, project, done } => claude(ui, title, detail, project, *done, r),
    }
}

/// Mark, time, text and two buttons laid out in `r`. Also used under the open card.
pub fn reminder(ui: &mut Ui, id: u64, text: &str, due: DateTime<Local>, r: Rect) {
    let t = ui.t;
    let mid = r.y + r.h / 2.;
    let x = r.x + 18.;
    // The mark at the left flashes slowly while it rings.
    let beat = if ui.cx.config.motion > 0. { 0.6 + 0.4 * (ui.time * 5.).sin() } else { 1. };
    ui.moving.set(true);
    ui.c.fill_rect(rect(x, r.y + 16., 4., r.h - 32.), t.warn.fade(beat));
    let done = rect(r.right() - 18. - 58., mid - 14., 58., 28.);
    let snooze = rect(done.x - 6. - 84., mid - 14., 84., 28.);
    let x = x + 16.;
    let w = (snooze.x - x - 12.).max(20.);
    ui.c.text_mid(&format!("Due {}", clock(due, ui.cx.config)), rect(x, mid - 21., w, 17.), &TextStyle::new(13., t.warn).label());
    ui.marquee(text, rect(x, mid - 4., w, 22.), &title(t.text).size(16.5));
    ui.pill(Id("snooze", id), snooze, "In 10 min", false, What::Act(Action::SnoozeReminder(id, 10)));
    ui.pill(Id("done", id), done, "Got it", true, What::Act(Action::DoneReminder(id)));
}

fn claude(ui: &mut Ui, name: &str, detail: &str, project: &str, done: bool, r: Rect) {
    let t = ui.t;
    let col = if done { t.good } else { t.warn };
    ui.c.fill_rect(rect(18., 14., 4., r.h - 28.), col);
    let (x, right) = (34., r.w - 18.);
    let state = if done { "Done" } else { "Waiting" };
    let ss = TextStyle::new(14., col).label().right();
    let sw = measure(state, &ss);
    ui.c.text_mid(state, rect(right - sw - 1., 10., sw + 1., 19.), &ss);
    ui.c.text_mid(name, rect(x, 10., right - sw - 12. - x, 19.), &title(t.text));
    let ps = body(t.text_faint).right();
    let pw = measure(project, &ps).min(120.);
    ui.c.text_mid(project, rect(right - pw - 1., 30., pw + 1., 17.), &ps);
    let line = if done {
        "Finished"
    } else if detail.is_empty() { "Claude Code" } else { detail };
    ui.c.text_mid(line, rect(x, 30., right - pw - 12. - x, 17.), &body(t.text_dim));
}

fn toast(ui: &mut Ui, m: &Toast, r: Rect, lv: f32) {
    let t = ui.t;
    let mid = r.h / 2.;
    // A bar with an icon in front and the number behind.
    let gauge = |ui: &mut Ui, icon: Icon, v: f32, off: bool| {
        ui.c.icon(icon, rect(18., mid - 9., 18., 18.), 2., if off { t.text_faint } else { t.text });
        ui.c.bar(rect(48., mid - 4.5, r.w - 48. - 62., 9.), v, t.text.fade(0.16), if off { t.text_faint } else { t.text });
        ui.c.text_mid(&format!("{:.0}", v * 100.), rect(r.w - 54., 0., 36., r.h), &ui.st(19.).display().right());
    };
    match m.kind {
        ToastKind::Volume(v) => {
            let muted = ui.cx.state.audio.muted || v <= 0.;
            let icon = if muted { Icon::VolumeX } else if v < 0.5 { Icon::Volume1 } else { Icon::Volume2 };
            gauge(ui, icon, lv, muted);
        }
        ToastKind::Brightness(_) => gauge(ui, Icon::Sun, lv, false),
        ToastKind::Mic(muted) => {
            let (i, col, s) = if muted { (Icon::MicOff, t.bad, "Microphone muted") } else { (Icon::Mic, t.good, "Microphone on") };
            let st = title(t.text);
            let w = measure(s, &st) + 26.;
            let x = (r.w - w) / 2.;
            ui.c.icon(i, rect(x, mid - 9., 18., 18.), 2., col);
            ui.c.text_mid(s, rect(x + 26., 0., w, r.h), &st);
        }
        ToastKind::Battery(p, charging) => {
            let col = if p <= 20 && !charging { t.bad } else if charging { t.good } else { t.text };
            let icon = if charging { Icon::BatteryCharging } else if p <= 20 { Icon::BatteryLow } else { Icon::BatteryFull };
            let name = if m.title.is_empty() { "Battery" } else { &m.title };
            lead(ui, Icon::Battery, None, name, &m.body, rect(0., 0., r.w - 66., r.h), Some((icon, col)));
            let o = pt(r.w - 40., mid);
            ui.c.ring(o, 17., 4., lv, t.text.fade(0.14), col);
            ui.c.text_mid(&p.to_string(), rect(o.x - 16., o.y - 10., 32., 20.), &ui.st(12.).display().center());
        }
        ToastKind::Color(rgb) => {
            let col = Color::hex(rgb & 0xff_ffff);
            let q = rect(16., mid - 18., 36., 36.);
            ui.c.fill_rrect(q, 5., col);
            ui.c.stroke_rrect(q, 5., 1., t.text.fade(0.3));
            ui.c.text_mid(&col.to_hex(), rect(62., mid - 18., r.w - 80., 19.), &title(t.text));
            let line = if m.body.is_empty() { "Copied to the clipboard" } else { &m.body };
            ui.c.text_mid(line, rect(62., mid + 1., r.w - 80., 17.), &body(t.text_dim));
        }
        ToastKind::Device => lead(ui, Icon::Headphones, m.icon.as_ref(), &m.title, &m.body, r, None),
        ToastKind::Notification => lead(ui, Icon::Bell, m.icon.as_ref(), &m.title, &m.body, r, None),
        ToastKind::Info => lead(ui, Icon::Info, m.icon.as_ref(), &m.title, &m.body, r, None),
    }
}

/// Icon tile, title and a line of text.
fn lead(ui: &mut Ui, icon: Icon, img: Option<&Image>, head: &str, line: &str, r: Rect, tint: Option<(Icon, Color)>) {
    let t = ui.t;
    let s = (r.h - 24.).clamp(26., 38.);
    let q = rect(r.x + 18., r.y + (r.h - s) / 2., s, s);
    match img {
        Some(i) => ui.c.image_contain(i, q, 1.),
        None => {
            let (i, col) = tint.unwrap_or((icon, t.text));
            ui.c.stroke_rrect(q, 6., 1.2, col.fade(0.45));
            ui.c.icon(i, q.centered(s * 0.52, s * 0.52), 1.8, col);
        }
    }
    let (x, mid) = (q.right() + 12., r.y + r.h / 2.);
    let w = r.right() - x - 16.;
    if line.is_empty() {
        ui.c.text_mid(head, rect(x, r.y, w, r.h), &title(t.text));
    } else {
        ui.c.text_mid(head, rect(x, mid - 19., w, 19.), &title(t.text));
        ui.c.text_mid(line, rect(x, mid + 1., w, 17.), &body(t.text_dim));
    }
}
