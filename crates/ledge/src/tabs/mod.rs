//! The card's tabs. Each one draws itself with [`Ui`] and answers for its own controls.
mod agents;
mod call;
mod chat;
mod claude;
mod clipboard;
mod controls;
mod deck;
mod launcher;
mod music;
mod notifications;
mod reminders;
mod shelf;
mod stats;
mod web;
mod widgets;

use crate::view::*;
use toplark_gfx::*;
use toplark_model::*;

/// Card width; content keeps to `L..R`.
pub const W: f32 = 560.;
pub const L: f32 = 24.;
pub const R: f32 = W - 24.;
/// Where content starts.
pub const TOP: f32 = 20.;
/// Kept free above the dial.
pub const FOOT: f32 = 14.;
/// Height of the dial along the bottom edge.
pub const DIAL: f32 = 42.;
/// Corner of the cards inside a tab.
pub const RAD: f32 = 7.;

pub trait TabView {
    /// Height this tab wants above the dial.
    fn height(&self, cx: &Cx) -> f32;
    fn draw(&mut self, ui: &mut Ui, h: f32);
    /// Advances the tab's own animation.
    fn update(&mut self, _dt: f32, _cx: &Cx) -> Redraw {
        Redraw::Idle
    }
    /// A `What::Msg` control was clicked or a `What::Field` pressed.
    fn click(&mut self, _id: Id, _p: Point, _cx: &Cx, _out: &mut Out) {}
    /// Returns true when the wheel was used.
    fn wheel(&mut self, _p: Point, _d: f32) -> bool {
        false
    }
    /// Sees pointer events before the generic controls; true = handled.
    fn raw(&mut self, _e: &Event, _g: &Geo, _cx: &Cx, _out: &mut Out) -> bool {
        false
    }
    /// Keyboard and typed text; true = handled.
    fn key(&mut self, _e: &Event, _cx: &Cx, _out: &mut Out) -> bool {
        false
    }
    fn typing(&self) -> bool {
        false
    }
    /// Leave text entry.
    fn blur(&mut self) {}
    /// The tab came into view; `keys` when it was asked for by hotkey rather than by pointer.
    fn shown(&mut self, _keys: bool, _cx: &Cx) {}
}

/// Where the card is, for things that leave it.
pub struct Geo {
    /// Card bottom in card coordinates.
    pub bottom: f32,
    /// Card origin on the monitor.
    pub origin: Point,
    pub k: f32,
}

#[derive(Default)]
pub struct Tabs {
    music: music::Music,
    web: web::Web,
    notifications: notifications::Notifications,
    chat: chat::Chat,
    agents: agents::Agents,
    shelf: shelf::Shelf,
    clipboard: clipboard::Clipboard,
    widgets: widgets::Widgets,
    controls: controls::Controls,
    stats: stats::Stats,
    launcher: launcher::Launcher,
    deck: deck::Deck,
    call: call::Call,
    reminders: reminders::Reminders,
    claude: claude::Claude,
}
impl Tabs {
    pub fn get(&mut self, t: Tab) -> &mut dyn TabView {
        match t {
            Tab::Music => &mut self.music,
            Tab::Web => &mut self.web,
            Tab::Notifications => &mut self.notifications,
            Tab::Chat => &mut self.chat,
            Tab::Agents => &mut self.agents,
            Tab::Shelf => &mut self.shelf,
            Tab::Clipboard => &mut self.clipboard,
            Tab::Widgets => &mut self.widgets,
            Tab::Controls => &mut self.controls,
            Tab::Stats => &mut self.stats,
            Tab::Launcher => &mut self.launcher,
            Tab::Deck => &mut self.deck,
            Tab::Call => &mut self.call,
            Tab::Reminders => &mut self.reminders,
            Tab::Claude => &mut self.claude,
        }
    }
    pub fn peek(&self, t: Tab) -> &dyn TabView {
        match t {
            Tab::Music => &self.music,
            Tab::Web => &self.web,
            Tab::Notifications => &self.notifications,
            Tab::Chat => &self.chat,
            Tab::Agents => &self.agents,
            Tab::Shelf => &self.shelf,
            Tab::Clipboard => &self.clipboard,
            Tab::Widgets => &self.widgets,
            Tab::Controls => &self.controls,
            Tab::Stats => &self.stats,
            Tab::Launcher => &self.launcher,
            Tab::Deck => &self.deck,
            Tab::Call => &self.call,
            Tab::Reminders => &self.reminders,
            Tab::Claude => &self.claude,
        }
    }
}

pub fn name(t: Tab) -> &'static str {
    match t {
        Tab::Music => "Music",
        Tab::Web => "Web",
        Tab::Notifications => "Notifications",
        Tab::Chat => "Stream chat",
        Tab::Agents => "Agents",
        Tab::Shelf => "Shelf",
        Tab::Clipboard => "Clipboard",
        Tab::Widgets => "Widgets",
        Tab::Controls => "Controls",
        Tab::Stats => "Performance",
        Tab::Launcher => "Apps",
        Tab::Deck => "Phone remote",
        Tab::Call => "Calls",
        Tab::Reminders => "Reminders",
        Tab::Claude => "Coding sessions",
    }
}

/// A tab's heading with a dim count behind it, over a ruled line. Returns where the
/// words end.
pub fn heading(ui: &mut Ui, text: &str, sub: &str) -> f32 {
    heading_to(ui, text, sub, R)
}
/// The same, with the line ending at `right`.
pub fn heading_to(ui: &mut Ui, text: &str, sub: &str, right: f32) -> f32 {
    let st = ui.st(17.).label();
    let w = measure(text, &st);
    ui.c.text_mid(text, rect(L, TOP - 2., w + 4., 26.), &st);
    let ds = ui.dim(12.5);
    ui.c.text_mid(sub, rect(L + 10. + w, TOP - 1., 200., 26.), &ds);
    rule(ui, L, TOP + 27., right - L);
    L + 10. + w + measure(sub, &ds)
}
/// Hairline that starts with a short stroke of the accent.
pub fn rule(ui: &mut Ui, x: f32, y: f32, w: f32) {
    if ui.c.soft() {
        return;
    }
    ui.c.fill_rect(rect(x, y, w, 1.), ui.t.text.fade(0.16));
    ui.c.fill_rect(rect(x, y - 0.5, 18_f32.min(w), 2.), ui.accent);
}
/// Outlined card inside a tab.
pub fn plate(ui: &mut Ui, r: Rect, hover: f32) {
    toplark_ui::card(ui.c, r, RAD, ui.t, hover);
}
/// Card whose left edge carries a colour, for things with a state.
pub fn marked(ui: &mut Ui, r: Rect, hover: f32, col: Color) {
    plate(ui, r, hover);
    if ui.c.soft() {
        return ui.c.fill_rrect(rect(r.x + 5., r.y + 9., 3., (r.h - 18.).max(8.)), 1.5, col);
    }
    ui.c.fill_rrect(rect(r.x, r.y, 3.5, r.h), Radii(RAD, 0., 0., RAD), col);
}
/// A lighter stretch at `k` (0..=1) of the stripe of a [`marked`] card.
pub fn pulse(ui: &mut Ui, r: Rect, k: f32) {
    let col = ui.t.text.fade(0.7);
    if ui.c.soft() {
        return ui.c.fill_rrect(rect(r.x + 5., r.y + 9. + k * (r.h - 30.).max(0.), 3., 12.), 1.5, col);
    }
    ui.c.fill_rect(rect(r.x, r.y + k * (r.h - 12.), 3.5, 12.), col);
}
/// Ink for something drawn on the accent.
pub fn on(accent: Color) -> Color {
    if accent.luma() > 0.5 { Color::hex(0x14110e) } else { Color::WHITE }
}

/// A line of small gauges, such as plan limits: name, how full (0..=1), and words after the figure.
fn meters(ui: &mut Ui, y: f32, items: &[(&str, f32, String)]) {
    let (x0, room) = (L, R - L);
    let st = ui.dim(11.5);
    let n = items.len().max(1) as f32;
    let tails: Vec<String> = items.iter().map(|i| format!("{:.0}%{}", i.1.clamp(0., 1.) * 100., i.2)).collect();
    let tw: Vec<f32> = tails.iter().map(|t| measure(t, &st) + 1.).collect();
    let fixed = tw.iter().sum::<f32>() + n * 18. + (n - 1.) * 22.;
    let names: Vec<f32> = items.iter().map(|i| (measure(i.0, &st) + 1.).min(((room - fixed) / n - 20.).max(20.))).collect();
    let bar = ((room - fixed - names.iter().sum::<f32>()) / n).clamp(8., 72.);
    let mut x = x0;
    for (i, item) in items.iter().enumerate() {
        let v = item.1.clamp(0., 1.);
        let col = if v > 0.9 { ui.t.bad } else if v > 0.7 { ui.t.warn } else { ui.accent };
        ui.c.text_mid(item.0, rect(x, y, names[i], 20.), &st);
        x += names[i] + 9.;
        ui.c.bar(rect(x, y + 6.5, bar, 7.), v, ui.t.text.fade(0.16), col);
        x += bar + 9.;
        ui.c.text_mid(&tails[i], rect(x, y, tw[i], 20.), &st);
        x += tw[i] + 22.;
    }
}
