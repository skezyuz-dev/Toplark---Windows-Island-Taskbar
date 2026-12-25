use super::*;
use crate::banner::clock;
use chrono::{Datelike, Local};
use std::time::Duration;

/// What Claude Code is doing on this PC: sessions, today's use and plan limits. It only watches.
#[derive(Default)]
pub struct Claude {
    scroll: Scroll,
}
const ROW: f32 = 54.;
const GAP: f32 = 6.;
/// Width of the use panel on the right.
const USE_W: f32 = 168.;

/// Waiting for the user first, then working, then the rest; newest first within each.
fn sorted(c: &toplark_model::Claude) -> Vec<&ClaudeSession> {
    let rank = |s: AgentStatus| match s {
        AgentStatus::NeedsYou => 0,
        AgentStatus::Working => 1,
        AgentStatus::Failed | AgentStatus::Done => 2,
    };
    let mut v: Vec<_> = c.sessions.iter().collect();
    v.sort_by_key(|s| (rank(s.agent.status), std::cmp::Reverse(s.agent.since)));
    v
}
fn foot(c: &toplark_model::Claude) -> f32 {
    if !c.connected { 44. } else if c.limits.is_empty() { 0. } else { 27. }
}

impl TabView for Claude {
    fn height(&self, cx: &Cx) -> f32 {
        let c = &cx.state.claude;
        if !c.found {
            return 128.;
        }
        TOP + 3. * (ROW + GAP) - GAP + foot(c) + FOOT
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        if self.scroll.step(dt) {
            Redraw::Now
        } else if cx.state.claude.sessions.is_empty() {
            Redraw::Idle
        } else {
            Redraw::In(Duration::from_secs(1))
        }
    }
    fn wheel(&mut self, _p: Point, d: f32) -> bool {
        self.scroll.wheel(d * 1.18)
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        let c = &ui.cx.state.claude;
        if !c.found {
            let r = rect(L, TOP - 6., R - L, h - TOP);
            return ui.empty(r, Icon::Code, "Claude Code isn't on this PC", "Its sessions and use show up here once it is installed.");
        }
        let bottom = h - foot(c) - FOOT;
        let view = rect(L, TOP, R - L - USE_W - 12., bottom - TOP);
        if c.sessions.is_empty() {
            ui.empty(view, Icon::Code, "No open sessions", "Start Claude Code in a terminal and it appears here.");
        } else {
            let list = sorted(c);
            ui.scrolled(view, &self.scroll, list.len() as f32 * (ROW + GAP) - GAP, |ui, y| {
                for (i, s) in list.iter().enumerate() {
                    let r = rect(L, y + i as f32 * (ROW + GAP), view.w, ROW);
                    if r.bottom() > view.y && r.y < view.bottom() {
                        session(ui, i as u64, s, r);
                    }
                }
            });
        }
        usage(ui, c, rect(R - USE_W, TOP, USE_W, bottom - TOP));
        if !c.connected {
            let st = ui.dim(12.5);
            let text = "Connect for live status and plan limits";
            let y = bottom + 10.;
            ui.c.text_mid(text, rect(L, y, 300., 28.), &st);
            ui.pill(Id("connect", 0), rect(R - 84., y, 84., 28.), "Connect", false, What::Act(Action::OpenSettings(Some("claude".into()))));
        } else {
            limits(ui, c, bottom + 9.);
        }
    }
}

fn session(ui: &mut Ui, i: u64, s: &ClaudeSession, r: Rect) {
    let t = ui.t;
    let a = &s.agent;
    let g = match s.pid {
        Some(pid) => ui.hot_tip(Id("session", i), r, What::Act(Action::FocusProcess(pid)), "Show its window"),
        None => 0.,
    };
    let (word, col) = toplark_ui::agent_status(a.status, t);
    let urgent = a.status == AgentStatus::NeedsYou;
    marked(ui, r, g, col);
    if a.status == AgentStatus::Working && ui.cx.config.motion > 0. {
        let k = (ui.time * 0.8).fract();
        ui.c.fill_rect(rect(r.x, r.y + k * (r.h - 12.), 3.5, 12.), t.text.fade(0.7));
        ui.moving.set(true);
    }
    let x = r.x + 15.;
    let mut right = r.right() - 12.;
    if let Some(v) = s.context {
        // How full its context window is.
        let v = v.clamp(0., 1.);
        let q = rect(right - 46., r.y, 46., r.h);
        ui.c.text_mid(&format!("{:.0}%", v * 100.), rect(q.x, q.y + 9., q.w, 18.), &ui.st(14.).display().right());
        ui.c.bar(rect(q.x, q.y + 33., q.w, 6.), v, t.text.fade(0.13), if v > 0.85 { t.warn } else { t.text_dim });
        right -= 58.;
    }
    ui.c.text_mid(&a.title, rect(x, r.y + 4., right - x, 18.), &ui.st(13.5).medium());
    // A finished session still carries what it did last.
    let detail = if a.status == AgentStatus::Done {
        "Finished"
    } else if a.detail.is_empty() {
        word
    } else { &a.detail };
    ui.c.text_mid(detail, rect(x, r.y + 20.5, right - x, 17.), &TextStyle::new(12.5, if urgent { col } else { t.text_dim }).label());
    let secs = (Local::now() - a.since).num_seconds().max(0);
    let age = if secs < 60 { format!("{secs}s") } else { toplark_ui::fmt::ago(secs) };
    let parts: Vec<&str> = [a.project.as_str(), s.model.as_str(), &age].into_iter().filter(|s| !s.is_empty()).collect();
    ui.c.text_mid(&parts.join(", "), rect(x, r.y + 36.5, right - x, 14.), &ui.dim(11.).color(t.text_faint));
}

/// Tokens written today and on the six days before.
fn usage(ui: &mut Ui, c: &toplark_model::Claude, r: Rect) {
    let t = ui.t;
    let x = r.x + 14.;
    ui.c.fill_rect(rect(r.x, r.y, 1., r.h), t.text.fade(0.16));
    ui.c.text_mid("Today", rect(x, r.y, 80., 18.), &TextStyle::new(14., ui.accent).label());
    let st = ui.st(28.).display();
    let big = toplark_ui::fmt::tokens(c.today.tokens_out);
    let bw = measure(&big, &st);
    ui.c.text_mid(&big, rect(x, r.y + 18., bw + 2., 34.), &st);
    ui.c.text_mid("tokens", rect(x + bw + 7., r.y + 29., r.w, 18.), &ui.dim(12.));
    let n = |k: u32, s: &str| format!("{k} {s}{}", if k == 1 { "" } else { "s" });
    let line = format!("{}, {}", n(c.today.prompts, "prompt"), n(c.today.sessions, "session"));
    ui.c.text_mid(&line, rect(x, r.y + 54., r.w - 14., 16.), &ui.dim(11.5));

    let most = c.week.iter().copied().max().unwrap_or(0).max(1) as f32;
    let plot = rect(x, r.y + 82., r.w - 14., r.h - 82. - 18.);
    let step = plot.w / 7.;
    let today = Local::now().date_naive().weekday();
    for (i, v) in c.week.iter().enumerate() {
        let h = (*v as f32 / most * plot.h).max(3.);
        let q = rect(plot.x + i as f32 * step, plot.bottom() - h, step - 3., h);
        let last = i == 6;
        ui.c.fill_rect(q, if last { ui.accent } else { t.text.fade(0.22) });
        let day = (0..6 - i).fold(today, |d, _| d.pred()).to_string();
        let st = TextStyle::new(10., if last { t.text } else { t.text_faint }).medium().center();
        ui.c.text_mid(&day[..1], rect(plot.x + i as f32 * step, plot.bottom() + 3., step - 3., 14.), &st);
    }
}

fn limits(ui: &mut Ui, c: &toplark_model::Claude, y: f32) {
    let now = Local::now();
    let n = c.limits.len();
    let list: Vec<_> = c
        .limits
        .iter()
        .take(3)
        .map(|l| {
            // Three fit only without their reset times.
            let at = l.resets.filter(|at| *at > now && n < 3);
            let tail = at.map_or(String::new(), |at| {
                let soon = (at - now).num_hours() < 20;
                format!(", resets {}", if soon { clock(at, ui.cx.config) } else { at.format("%a").to_string() })
            });
            (l.label.as_str(), l.used, tail)
        })
        .collect();
    meters(ui, y, &list);
}
