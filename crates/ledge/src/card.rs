//! Parts of the open card that are not a tab: the dial, tooltips and the drop target.
use crate::tabs::{self, on, DIAL, L, R, RAD, W};
use crate::view::*;
use toplark_gfx::*;
use toplark_model::*;

/// Tabs to show: the user's list without repeats, never empty.
pub fn visible(cx: &Cx) -> Vec<Tab> {
    let mut v: Vec<Tab> = vec![];
    for t in &cx.config.ledge.tabs {
        // Without Claude Code there is nothing to watch.
        if !v.contains(t) && (*t != Tab::Claude || cx.state.claude.found) {
            v.push(*t);
        }
    }
    if v.is_empty() {
        v.push(Tab::Music);
    }
    v
}

/// Something behind a tab is waiting for the user.
fn waits(t: Tab, cx: &Cx) -> bool {
    match t {
        Tab::Agents => cx.state.agents.iter().any(|a| a.status == AgentStatus::NeedsYou && !a.id.starts_with(CLAUDE_ID)),
        Tab::Deck => cx.state.deck.phones.iter().any(|p| p.allowed.is_none()),
        Tab::Claude => cx.state.claude.sessions.iter().any(|s| s.agent.status == AgentStatus::NeedsYou),
        _ => false,
    }
}

/// Room at either end of the dial for its buttons.
const ENDS: f32 = 66.;
/// The dial along the bottom edge. The tabs' names stand on a ruled scale that slides under a fixed
/// needle, like the stations of a radio. `dot` is the animated position on it, `y` the dial's top.
pub fn dial(ui: &mut Ui, list: &[Tab], tab: Tab, dot: f32, state: (bool, bool), y: f32) {
    let t = ui.t;
    let (pinned, index) = state;
    let soft = ui.c.soft();
    if !soft {
        ui.c.fill_rect(rect(L, y, R - L, 1.), t.text.fade(0.14));
    }
    let mid = W / 2.;
    let band = rect(L + ENDS, y + 1., R - L - 2. * ENDS, DIAL - 1.);
    let st = ui.st(if soft { 13. } else { 14. }).label();
    if soft {
        ui.c.fill_rrect(rect(band.x, y + 8., band.w, 28.), 14., t.card);
    }
    // Where each name stands on the scale.
    let mut end = 0.;
    let at: Vec<(f32, f32)> = list
        .iter()
        .map(|k| {
            let w = measure(tabs::name(*k), &st);
            end += w + 34.;
            (end - w / 2. - 17., w)
        })
        .collect();
    let i = (dot.max(0.) as usize).min(at.len() - 1);
    let next = at[(i + 1).min(at.len() - 1)].0;
    let stop = at[i].0 + (next - at[i].0) * (dot - i as f32).clamp(0., 1.);
    // The scale always has the open tab in the middle; the soft strip stops at its ends.
    let half = band.w / 2. - 1.;
    let here = if !soft { stop } else if end + 2. <= 2. * half { end / 2. - 17. } else { stop.clamp(half - 17., end - 17. - half) };
    let far = |x: f32| 1. - ((x - mid).abs() / (band.w / 2.)).min(1.).powi(2);
    const TICK: f32 = 8.5;
    let first = ((here - band.w / 2.) / TICK).ceil() as i32;
    if soft && !index {
        // A lens as wide as the name under it.
        let w = at[i].1 + (at[(i + 1).min(at.len() - 1)].1 - at[i].1) * (dot - i as f32).clamp(0., 1.) + 28.;
        ui.c.fill_rrect(rect(mid + stop - here - w / 2., y + 10., w, 24.), 12., t.card_hover);
    }
    for n in first..first + if soft { 0 } else { (band.w / TICK) as i32 + 1 } {
        let x = mid + n as f32 * TICK - here;
        let long = n.rem_euclid(5) == 0;
        ui.c.fill_rect(rect(x, y + 1., 1., if long { 7. } else { 4. }), t.text.fade(0.34 * far(x)));
    }
    for (i, k) in list.iter().enumerate() {
        let (c, w) = (mid + at[i].0 - here, at[i].1);
        let r = crate::view::intersect(rect(c - w / 2. - 15., y + 8., w + 30., DIAL - 9.), band);
        if r.w < 6. {
            continue;
        }
        let g = ui.hot(Id("tab", i as u64), r, What::Msg);
        let on = if index { 0. } else { 1. - (dot - i as f32).abs().min(1.) };
        // A name that runs off the strip fades with the part that is gone.
        let seen = crate::view::intersect(rect(c - w / 2., band.y, w, 1.), band.inset_xy(9., 0.)).w / w;
        let far = |x: f32| if soft { seen * seen * seen * 0.9 + 0.1 * seen } else { far(x) };
        let col = t.text_dim.mix(t.text, on.max(g)).fade(far(c + (mid - c).signum() * w / 3.).max(on));
        ui.c.scoped(|cv| {
            cv.clip_rrect(band, 0.);
            cv.text_mid(tabs::name(*k), rect(c - w / 2., y + 11., w + 3., 22.), &st.color(col));
            if waits(*k, ui.cx) {
                cv.fill_rrect(rect(c + w / 2. + 4., y + 15., 4., 4.), if soft { 2. } else { 0. }, t.warn.fade(far(c).max(0.4)));
            }
        });
    }
    // The needle.
    if !index && !soft {
        let tip = PathBuilder::new().move_to(mid - 5., y).line_to(mid + 5., y).line_to(mid + 1., y + 6.).line_to(mid + 1., y + 10.).line_to(mid - 1., y + 10.).line_to(mid - 1., y + 6.).close().build();
        ui.c.fill_path(&tip, ui.accent);
    }
    let r = rect(L - 6., y + 7., 58., 28.);
    let g = ui.hot(Id("index", 0), r, What::Msg);
    let st = ui.st(12.5).medium().color(if index { ui.accent } else { t.text_dim.mix(t.text, g) });
    let word = if index { "Back" } else { "All" };
    ui.c.text_mid(word, rect(L, y + 10., 40., 22.), &st);
    if !index && list.iter().any(|k| *k != tab && waits(*k, ui.cx)) {
        ui.c.fill_rrect(rect(L + measure(word, &st) + 5., y + 15., 4., 4.), if soft { 2. } else { 0. }, t.warn);
    }
    let r = rect(R - 54., y + 8., 26., 26.);
    let g = ui.hot_tip(Id("pin", 0), r, What::Msg, if pinned { "Let it close" } else { "Keep open" });
    if pinned {
        ui.c.icon_solid(Icon::Pin, r.centered(15., 15.), ui.accent);
    } else {
        ui.c.icon(Icon::Pin, r.centered(15., 15.), 1.7, t.text_faint.mix(t.text, g));
    }
    let r = rect(R - 24., y + 8., 26., 26.);
    let g = ui.hot_tip(Id("settings", 0), r, What::Act(Action::OpenSettings(None)), "Settings");
    ui.c.icon(Icon::Settings2, r.centered(16., 16.), 1.7, t.text_faint.mix(t.text, g));
}

const COLS: usize = 3;
const LINE: f32 = 34.;
pub fn index_h(n: usize) -> f32 {
    n.div_ceil(COLS) as f32 * LINE + 26.
}
/// Every tab by name, in place of the open one.
pub fn index(ui: &mut Ui, list: &[Tab], tab: Tab) {
    let t = ui.t;
    let rows = list.len().div_ceil(COLS);
    let w = (R - L - 2. * 18.) / COLS as f32;
    for (i, k) in list.iter().enumerate() {
        let r = rect(L + (i / rows) as f32 * (w + 18.), 13. + (i % rows) as f32 * LINE, w, LINE);
        let g = ui.hot(Id("tab", i as u64), r, What::Msg);
        let on = *k == tab;
        if ui.c.soft() {
            ui.c.fill_rrect(rect(r.x - 9., r.y + 2., r.w + 14., r.h - 4.), 15., t.card_hover.fade(if on { 1. } else { 0.7 * g }));
        } else {
            ui.c.fill_rect(rect(r.x, r.bottom() - 1., r.w, 1.), t.text.fade(0.14));
            ui.c.fill_rect(rect(r.x, r.bottom() - 1.5, r.w * if on { 0.16 } else { g }, 2.), ui.accent);
        }
        let st = ui.st(15.).label().color(if on { ui.accent } else { t.text.fade(0.8 + 0.2 * g) });
        let name = tabs::name(*k);
        ui.c.text_mid(name, rect(r.x + 5. * g, r.y, r.w - 12., r.h - 2.), &st);
        if waits(*k, ui.cx) {
            ui.c.fill_rect(rect(r.x + 5. * g + measure(name, &st) + 6., r.y + 13., 5., 5.), t.warn);
        }
    }
}

/// Name of the control under a resting pointer.
pub fn tooltip(ui: &mut Ui, h: f32) {
    let k = ((ui.touch.rest - 0.55) * 8.).clamp(0., 1.);
    let Some(id) = ui.touch.hover.filter(|_| k > 0. && !ui.touch.busy()) else { return };
    let Some(hit) = ui.hits.iter().rev().find(|x| x.id == id && !x.tip.is_empty()) else { return };
    let t = ui.t;
    let st = TextStyle::new(11.5, if t.light { Color::WHITE } else { Color::hex(0x111113) }).medium().center();
    let w = measure(hit.tip, &st) + 16.;
    let below = hit.r.bottom() + 25. < h;
    let y = if below { hit.r.bottom() + 1. } else { hit.r.y - 23. };
    let r = rect((hit.r.center().x - w / 2.).clamp(10., (W - w - 10.).max(10.)), y, w, 21.);
    ui.c.fill_rrect(r, 4., t.text.fade(0.96 * k).alpha(0.96 * k));
    ui.c.text_mid(hit.tip, r, &st.color(st.color.fade(k)));
}

pub const DROP: Size = Size::new(440., 132.);
/// Files are being dragged over the ledge: keep them, or send them straight to a phone.
pub fn drop_target(ui: &mut Ui, n: usize, at: Option<Point>, off: Point) {
    let t = ui.t;
    let half = (DROP.w - 36. - 8.) / 2.;
    let what = if n == 1 { "1 item".to_string() } else { format!("{n} items") };
    for (i, (icon, title, line)) in [(Icon::Folder, "Keep here", what.as_str()), (Icon::Smartphone, "To a phone", "Scan a code to fetch it")].into_iter().enumerate() {
        let r = rect(18. + i as f32 * (half + 8.), 16., half, DROP.h - 32.);
        let here = at.is_some_and(|p| to_phone(pt(p.x - off.x, p.y - off.y)) == (i == 1));
        toplark_ui::card(ui.c, r, RAD, t, if here { 1. } else { 0. });
        if here {
            ui.c.fill_rrect(r, RAD, ui.accent);
        }
        let ink = if here { on(ui.accent) } else { t.text };
        let bob = if here && ui.cx.config.motion > 0. { (ui.time * 5.).sin() * 2. } else { 0. };
        ui.c.icon(icon, rect(r.right() - 42., r.y + 14. + bob, 28., 28.), 1.6, ink.fade(0.8));
        ui.c.text_mid(title, rect(r.x + 14., r.bottom() - 48., half - 20., 22.), &TextStyle::new(17., ink).label());
        ui.c.text_mid(line, rect(r.x + 14., r.bottom() - 26., half - 20., 17.), &TextStyle::new(12., ink.fade(0.7)));
    }
    ui.moving.set(true);
}
/// Which half of the drop target a point (in its coordinates) falls on.
pub fn to_phone(p: Point) -> bool {
    p.x > DROP.w / 2.
}

/// Height of the strip above the dial while a reminder rings.
pub const RING: f32 = 58.;
pub fn ringing(ui: &mut Ui, r: &Reminder, h: f32) {
    let y = h - RING;
    ui.c.fill_rect(rect(L, y, R - L, 1.), ui.t.warn.fade(0.7));
    crate::banner::reminder(ui, r.id, &r.text, r.due, rect(L - 18., y, R - L + 36., RING));
}
/// Over the dial the wheel changes tabs.
pub fn on_dial(p: Point, bottom: f32) -> bool {
    p.y > bottom - DIAL
}
