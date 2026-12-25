use super::*;
use chrono::Local;

#[derive(Default)]
pub struct Agents {
    scroll: Scroll,
}
const ROW: f32 = 46.;
const GAP: f32 = 6.;

fn look(s: AgentStatus, t: &Theme) -> (Color, &'static str) {
    match s {
        AgentStatus::NeedsYou => (t.warn, "waiting"),
        AgentStatus::Working => (t.accent, "working"),
        AgentStatus::Done => (t.good, "done"),
        AgentStatus::Failed => (t.bad, "failed"),
    }
}
/// Those waiting for the user first, then newest.
fn sorted(s: &State) -> Vec<&Agent> {
    let mut v: Vec<_> = s.agents.iter().collect();
    v.sort_by_key(|a| (a.status != AgentStatus::NeedsYou, a.status != AgentStatus::Working, std::cmp::Reverse(a.since)));
    v
}

impl TabView for Agents {
    fn height(&self, cx: &Cx) -> f32 {
        let s = cx.state;
        let bars = if s.agent_limits.is_empty() { 0. } else { 24. };
        if s.agents.is_empty() {
            return 128. + bars;
        }
        TOP + 38. + s.agents.len().min(3) as f32 * (ROW + GAP) + bars + 8.
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        if self.scroll.step(dt) {
            Redraw::Now
        } else if cx.state.agents.is_empty() {
            Redraw::Idle
        } else {
            Redraw::In(std::time::Duration::from_secs(1))
        }
    }
    fn wheel(&mut self, _p: Point, d: f32) -> bool {
        self.scroll.wheel(d)
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        let (s, t) = (ui.cx.state, ui.t);
        let foot = if s.agent_limits.is_empty() { 0. } else { 24. };
        if foot > 0. {
            let list: Vec<_> = s.agent_limits.iter().take(3).map(|l| (l.0.replace(" hours", "h").replace(" days", "d"), l.1)).collect();
            let list: Vec<_> = list.iter().map(|l| (l.0.as_str(), l.1, String::new())).collect();
            meters(ui, h - 28., &list);
        }
        if s.agents.is_empty() {
            let r = rect(L, TOP - 6., R - L, h - TOP - foot);
            return ui.empty(r, Icon::Terminal, "No agents running", &format!("Coding agents report here through a hook or a script on port {SCRIPT_PORT}."));
        }
        let count = |st: AgentStatus| s.agents.iter().filter(|a| a.status == st).count();
        let words: Vec<String> = [AgentStatus::NeedsYou, AgentStatus::Working, AgentStatus::Done, AgentStatus::Failed]
            .into_iter()
            .map(|st| (count(st), st))
            .filter(|(n, _)| *n > 0)
            .map(|(n, st)| format!("{n} {}", look(st, t).1))
            .collect();
        heading(ui, "Agents", &words.join(", "));
        ui.pill(Id("clear", 0), rect(R - 52., TOP - 2., 52., 23.), "Clear", false, What::Act(Action::ClearAgents));

        let view = rect(L, TOP + 38., R - L, h - TOP - 38. - foot - 8.);
        let list = sorted(s);
        let now = Local::now();
        ui.scrolled(view, &self.scroll, list.len() as f32 * (ROW + GAP) - GAP, |ui, y| {
            for (i, a) in list.iter().enumerate() {
                let r = rect(L, y + i as f32 * (ROW + GAP), R - L, ROW);
                if r.bottom() < view.y || r.y > view.bottom() {
                    continue;
                }
                let (col, word) = look(a.status, t);
                marked(ui, r, 0., col);
                if a.status == AgentStatus::Working && ui.cx.config.motion > 0. {
                    // A lighter stretch runs down the stripe while it works.
                    ui.moving.set(true);
                    let k = (ui.time * 0.8).fract();
                    ui.c.fill_rect(rect(r.x, r.y + k * (r.h - 12.), 3.5, 12.), t.text.fade(0.7));
                }
                let secs = (now - a.since).num_seconds().max(0);
                let age = if secs < 60 { format!("{secs}s") } else { toplark_ui::fmt::ago(secs) };
                let right = r.right() - 13.;
                let x = r.x + 16.;
                let big = ui.st(18.).display().right();
                let aw = measure(&age, &big);
                ui.c.text_mid(&age, rect(right - aw - 2., r.y, aw + 2., r.h), &big);
                let w = right - aw - 16. - x;
                ui.c.text_mid(&a.title, rect(x, r.y + 5., w, 19.), &ui.st(13.5).medium());
                let done = a.status == AgentStatus::Done && a.id.starts_with(CLAUDE_ID);
                let detail = if done { "Finished" } else if a.detail.is_empty() { word } else { &a.detail };
                let st = TextStyle::new(12.5, col).label();
                let dw = measure(detail, &st).min(w * 0.6);
                ui.c.text_mid(detail, rect(x, r.y + 24., dw + 1., 17.), &st);
                let from: Vec<&str> = [a.tool.as_str(), a.project.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
                ui.c.text_mid(&from.join(", "), rect(x + dw + 9., r.y + 24., w - dw - 9., 17.), &ui.dim(11.5));
            }
        });
    }
}
