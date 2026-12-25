//! Claude Code at a glance: who needs you, what is running, how much was used. It only watches.
use crate::util::*;
use crate::{tile::Hit, Tile};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::{agent_status, fmt};

/// Plan limits shown, and the height of each line.
const LIMITS: usize = 2;
const LIMIT_ROW: f32 = 19.;
fn limits_height(s: &Claude) -> f32 {
    match s.limits.len().min(LIMITS) {
        0 => 0.,
        n => n as f32 * LIMIT_ROW + 8.,
    }
}

pub(crate) const HOME: &str = "https://code.claude.com";

/// Needs you first, then working, then the rest; newest first within each.
fn ordered(s: &[ClaudeSession]) -> Vec<(usize, &ClaudeSession)> {
    let mut v: Vec<_> = s.iter().enumerate().collect();
    v.sort_by_key(|(_, x)| match x.agent.status {
        AgentStatus::NeedsYou => 0,
        AgentStatus::Working => 1,
        _ => 2,
    });
    v
}

impl Tile {
    pub(crate) fn claude_session(&self, i: usize, cx: &Cx) -> Vec<Action> {
        cx.state.claude.sessions.get(i).and_then(|s| s.pid).map(Action::FocusProcess).into_iter().collect()
    }

    fn claude_pill(&mut self, c: &mut Canvas, r: Rect, label: &str, k: &Ink, hit: Hit) {
        let hv = self.hover.value(&hit);
        c.fill_rrect(r, 5., k.text.fade(0.14 * hv));
        c.stroke_rrect(r, 5., 1., k.text.fade(lerp(0.3, 0.6, hv)));
        c.text_mid(label, r, &ui((r.h * 0.5).min(12.5), k.text).semibold().center());
        self.hits.add(r, hit);
    }

    pub(crate) fn claude_height(&self, cx: &Cx) -> f32 {
        let s = &cx.state.claude;
        // The logs name sessions even before the user connects.
        if s.connected || !s.sessions.is_empty() {
            112. + s.sessions.len().clamp(1, 3) as f32 * 38. + limits_height(s)
        } else {
            118.
        }
    }

    pub(crate) fn claude(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let s = &cx.state.claude;
        let small = r.h < 100.;
        let b = r.inset(if small { 10. } else { 16. });
        if !cx.config.claude.enabled {
            return empty(c, r, Icon::Terminal, "Coding sessions are off", "Switch it on in Settings", k);
        }
        if !s.found {
            let y = b.center().y - 27.;
            c.text_in("Claude Code was not found", rect(b.x, y, b.w, 18.), &ui(13.5, k.text).semibold().center());
            c.text_in("Its sessions show here once it is installed", rect(b.x, y + 18., b.w, 16.), &ui(11.5, k.dim).center());
            let q = rect(b.center().x - 41., y + 38., 82., 20.);
            return self.claude_pill(c, q, "Get it", k, Hit::GetClaude);
        }
        let t = cx.theme;
        let working = s.sessions.iter().filter(|x| x.agent.status == AgentStatus::Working).count();
        let waiting = s.sessions.iter().filter(|x| x.agent.status == AgentStatus::NeedsYou).count();
        let head = rect(b.x, b.y - 1., b.w, 20.);
        c.text_mid("Coding sessions", rect(head.x, head.y - 3., head.w, 19.), &label(14.5, k.text));
        rule(c, b.x, b.y + 18., b.w, k);
        // The heading opens the Claude tab; the rest of the card stays free for dragging.
        self.hits.add(rect(head.x, head.y - 3., 110., head.h), Hit::OpenClaude);
        if s.connected {
            let (line, col) = match (waiting, working) {
                (0, 0) => ("Nothing running".to_string(), k.dim),
                (0, n) => (format!("{n} working"), agent_status(AgentStatus::Working, t).1),
                (1, _) => ("1 waiting".into(), t.warn),
                (n, _) => (format!("{n} waiting"), t.warn),
            };
            c.text_mid(&line, rect(head.x, head.y - 3., head.w, 19.), &ui(12., col).medium().right());
        } else {
            let q = rect(head.right() - 66., head.y - 5., 66., 19.);
            self.claude_pill(c, q, "Connect", k, Hit::ConnectClaude);
        }
        // Usage sits at the bottom; limits and sessions take what is left between.
        let foot = rect(b.x, b.bottom() - 30., b.w, 30.);
        let small_line = match s.limits.first() {
            Some(l) if small => format!("{} limit {:.0}% used", l.label, l.used * 100.),
            _ => {
                let n = |k: u32, s: &str| format!("{k} {s}{}", if k == 1 { "" } else { "s" });
                format!("{} in {} today", n(s.today.prompts, "prompt"), n(s.today.sessions, "session"))
            }
        };
        let bars = 70.;
        let w = foot.w - bars - 8.;
        let tokens = fmt::tokens(s.today.tokens_out);
        let tw = on_line(c, &tokens, foot.x, foot.y + 13., display(17., k.text));
        on_line(c, "tokens written", foot.x + tw + 5., foot.y + 13., ui(12., k.dim));
        c.text_in(&small_line, rect(foot.x, foot.y + 17., w, 15.), &ui(11.5, k.dim));
        let week: Vec<f32> = s.week.iter().map(|v| *v as f32).collect();
        let most = week.iter().copied().fold(1., f32::max);
        for (i, v) in week.iter().enumerate() {
            let x = foot.right() - bars + i as f32 * bars / 7.;
            let h = (v / most * foot.h).max(2.);
            c.fill_rect(rect(x + 3., foot.bottom() - h, bars / 7. - 3., h), if i == 6 { k.accent } else { k.text.fade(0.28) });
        }
        if small {
            return;
        }
        let mut area = rect(b.x, b.y + HEAD, b.w, foot.y - b.y - HEAD - 10.);
        let lh = limits_height(s);
        if lh > 0. && area.h >= lh {
            let q = rect(area.x, area.bottom() - lh + 10., area.w, lh);
            area.h -= lh;
            limits(c, q, &s.limits, cx, k);
        }
        let n = (((area.h + 4.) / 38.) as usize).min(s.sessions.len());
        if n == 0 && s.connected && area.h > 20. {
            c.text_mid("No open sessions", rect(area.x, area.y, area.w, area.h.min(34.)), &ui(12.5, k.faint));
        }
        let now = chrono::Local::now();
        for (j, (i, x)) in ordered(&s.sessions).into_iter().take(n).enumerate() {
            let row = rect(area.x, area.y + j as f32 * 38., area.w, 34.);
            let hv = if x.pid.is_some() { self.hover.value(&Hit::Session(i)) } else { 0. };
            if hv > 0.01 {
                c.fill_rect(row.inset_xy(0., -2.), k.text.fade(0.08 * hv));
            }
            let (word, col) = agent_status(x.agent.status, t);
            // Status is the coloured edge of the row, and the first word under the title.
            c.fill_rrect(rect(row.x, row.y, 3., row.h - 2.), if c.soft() { 1.5 } else { 0. }, col);
            let age = fmt::ago((now - x.agent.since).num_seconds());
            let aw = c.text_in(&age, rect(row.x, row.y + 1., row.w, 16.), &ui(11.5, k.faint).right()).w;
            c.text_in(&x.agent.title, rect(row.x + 11., row.y, row.w - aw - 19., 17.), &ui(13., k.text).medium());
            let sub = [word, &x.agent.project, &x.model].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(", ");
            c.text_in(&sub, rect(row.x + 11., row.y + 17., row.w - 11., 15.), &ui(11.5, k.dim));
            // Without a process there is no window to bring forward.
            if x.pid.is_some() {
                self.hits.add(row, Hit::Session(i));
            }
        }
    }
}

/// ", resets 11:10 PM", or the weekday when it is further off.
fn resets(l: &ClaudeLimit, cx: &Cx) -> String {
    use chrono::Timelike;
    l.resets.map_or(String::new(), |t| {
        if (t - chrono::Local::now()).num_hours() < 20 {
            format!(", resets {}", time_text(t.hour(), t.minute(), cx.config))
        } else {
            t.format(", resets %a").to_string()
        }
    })
}
fn limits(c: &mut Canvas, r: Rect, list: &[ClaudeLimit], cx: &Cx, k: &Ink) {
    for (i, l) in list.iter().take(LIMITS).enumerate() {
        let q = rect(r.x, r.y + i as f32 * LIMIT_ROW, r.w, LIMIT_ROW);
        let col = if l.used >= 0.9 { cx.theme.bad } else if l.used >= 0.7 { cx.theme.warn } else { k.accent };
        let st = ui(11.5, k.dim).medium();
        c.text_mid(&l.label, rect(q.x, q.y, 50., q.h), &st);
        c.text_mid(&format!("{:.0}%{}", l.used * 100., resets(l, cx)), q, &st.right());
        cells(c, rect(q.x + 54., q.center().y - 3., (q.w - 54. - 138.).max(10.), 6.), 10, l.used, k.text.fade(0.16), col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn those_who_need_you_come_first() {
        let list = demo::state().claude.sessions;
        let mut list: Vec<_> = list.into_iter().rev().collect();
        list.push(list[0].clone());
        let got: Vec<_> = ordered(&list).iter().map(|x| x.1.agent.status).collect();
        assert_eq!(got[0], AgentStatus::NeedsYou);
        assert_eq!(got[1], AgentStatus::Working);
        assert_eq!(got.len(), 4);
    }
}
