use crate::util::*;
use crate::Tile;
use std::collections::VecDeque;
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::{fmt, sparkline};

/// Second to fourth colour of a set, after the accent.
const HUES: [u32; 3] = [0x9db8a0, 0xd9b25f, 0x8fb4d9];
pub(crate) fn hue(i: usize, cx: &Cx, k: &Ink) -> Color {
    match i % 4 {
        // On a painted card everything is told in one ink.
        i if k.accent == k.text => k.text.fade([1., 0.72, 0.5, 0.34][i]),
        0 => k.accent,
        i => Color::hex(HUES[i - 1]).mix(Color::BLACK, if cx.theme.light { 0.35 } else { 0. }),
    }
}

impl Tile {
    /// A column each for the processor, the graphics card and the memory: name, figure, and
    /// their last minute standing on the foot of the card.
    pub(crate) fn stats(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let s = &cx.state.stats;
        if s.ram_total == 0 {
            return empty(c, r, Icon::Cpu, "No readings yet", "They show here in a moment", k);
        }
        let b = r.inset(pad(r));
        let mut cols: Vec<(&str, Option<f32>, &VecDeque<f32>, Option<f32>)> = vec![("CPU", Some(s.cpu), &s.cpu_hist, s.cpu_temp)];
        if s.gpu.is_some() || !s.gpu_name.is_empty() {
            cols.push(("GPU", s.gpu, &s.gpu_hist, s.gpu_temp));
        }
        cols.push(("RAM", Some(s.ram()), &s.ram_hist, None));
        let net = if r.h > 104. { 22. } else { 0. };
        let gap = 18.;
        let w = (b.w - gap * (cols.len() - 1) as f32) / cols.len() as f32;
        let h = b.h - net;
        for (i, (name, v, hist, temp)) in cols.iter().enumerate() {
            let q = rect(b.x + (w + gap) * i as f32, b.y, w, h);
            if i > 0 {
                c.fill_rect(rect(q.x - gap / 2., q.y, 1., h), k.text.fade(0.16));
            }
            let col = hue(i, cx, k);
            let big = (h * 0.34).clamp(17., 34.).min(w * 0.5);
            c.text_mid(name, rect(q.x, q.y - 4., q.w, 15.), &ui(11., k.dim).medium().spacing(0.05));
            if let Some(t) = temp {
                let st = ui(11., if *t >= 85. { cx.theme.bad } else { k.dim }).right();
                c.text_mid(&fmt::temp(*t, cx.config), rect(q.x, q.y - 4., q.w, 15.), &st);
            }
            let base = q.y + 13. + big * 0.8;
            let val = v.map_or("-".into(), |v| format!("{:.0}", v.clamp(0., 100.)));
            let vw = on_line(c, &val, q.x, base, display(big, k.text));
            if v.is_some() {
                on_line(c, "%", q.x + vw + 2., base, label(big * 0.55, k.dim));
            }
            let g = rect(q.x, base + 6., q.w, q.bottom() - base - 6.);
            if g.h > 7. {
                sparkline(c, g, hist.iter().copied(), Some(100.), col, true);
            }
        }
        if net > 0. {
            let line = rect(b.x, b.bottom() - 13., b.w, 16.);
            let st = ui(12., k.dim).medium();
            c.text_mid(&format!("Down {}", fmt::rate(s.net_down)), line, &st);
            c.text_mid(&format!("Up {}", fmt::rate(s.net_up)), line, &st.right());
        }
    }

    pub(crate) fn batteries(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let list = &cx.state.batteries;
        if list.is_empty() {
            return empty(c, r, Icon::Battery, "No batteries found", "Wireless devices show here", k);
        }
        let b = r.inset(pad(r));
        let colour = |d: &Battery| match d.percent {
            _ if d.charging => cx.theme.good,
            0..=20 => cx.theme.bad,
            21..=35 => cx.theme.warn,
            _ => k.text.fade(0.7),
        };
        if r.h < 100. {
            // Side by side: figure, cells, name.
            let n = ((b.w / 62.) as usize).clamp(1, 4).min(list.len());
            let gap = 12.;
            let w = (b.w - gap * (n - 1) as f32) / n as f32;
            for (i, d) in list[..n].iter().enumerate() {
                let q = rect(b.x + (w + gap) * i as f32, b.y, w, b.h);
                let big = (q.h * 0.42).clamp(17., 30.);
                on_line(c, &d.percent.min(100).to_string(), q.x, q.y + big * 0.74, display(big, k.text));
                if d.charging {
                    c.icon_solid(Icon::Zap, rect(q.right() - 12., q.y + 2., 11., 11.), cx.theme.good);
                }
                cells(c, rect(q.x, q.y + big * 0.74 + 6., q.w, 6.), 8, d.percent as f32 / 100., k.text.fade(0.16), colour(d));
                c.text_in(&d.name, rect(q.x, q.bottom() - 13., q.w, 15.), &ui(11., k.dim));
            }
            return;
        }
        let area = heading(c, b, "Batteries", "", k);
        let n = ((area.h + 6.) / 30.).floor().clamp(1., list.len() as f32) as usize;
        let row = ((area.h + 6.) / n as f32).min(40.);
        for (i, d) in list[..n].iter().enumerate() {
            let q = rect(area.x, area.y - 3. + i as f32 * row, area.w, row - 6.);
            let line = rect(q.x, q.y, q.w, 17.);
            c.text_mid(&d.percent.min(100).to_string(), line, &display(16., if d.percent <= 20 && !d.charging { cx.theme.bad } else { k.text }).right());
            let name = if d.charging { format!("{}, charging", d.name) } else { d.name.clone() };
            c.text_mid(&name, rect(line.x, line.y, line.w - 34., line.h), &ui(12.5, k.text).medium());
            cells(c, rect(q.x, line.bottom() + 2., q.w, 6.), 20, d.percent as f32 / 100., k.text.fade(0.16), colour(d));
        }
    }

    pub(crate) fn processes(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let top = &cx.state.stats.top;
        if top.is_empty() {
            return empty(c, r, Icon::ListChecks, "No readings yet", "Busy apps show here", k);
        }
        let mut b = r.inset(pad(r));
        let tall = r.h > 110.;
        if tall {
            b = heading(c, b, "Busiest apps", "processor, memory", k);
        }
        let n = (((b.h + 6.) / 21.) as usize).clamp(1, top.len());
        let row = ((b.h + 4.) / n as f32).min(28.);
        let y0 = if tall { b.y - 5. } else { r.center().y - row * n as f32 / 2. };
        let most = top.iter().map(|p| p.cpu).fold(1., f32::max);
        for (i, p) in top[..n].iter().enumerate() {
            let line = rect(b.x, y0 + i as f32 * row, b.w, row);
            c.text_mid(&fmt::bytes(p.ram as f64), line, &ui(11.5, k.dim).right());
            c.text_mid(&format!("{:.1}%", p.cpu), rect(line.x, line.y, line.w - 58., line.h), &ui(12., k.text).medium().right());
            c.text_mid(&p.name, rect(line.x, line.y, line.w - 110., line.h), &ui(12.5, k.text));
            // The line under each name is as long as its share of the busiest one.
            c.fill_rect(rect(line.x, line.bottom() - 1.5, line.w, 1.), k.text.fade(0.1));
            c.fill_rect(rect(line.x, line.bottom() - 2., line.w * (p.cpu / most).clamp(0.02, 1.), 2.), k.accent.fade(0.8));
        }
    }

    pub(crate) fn screen_time(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let list = &cx.state.screen_time;
        let total: u32 = list.iter().map(|x| x.1).fold(0, u32::saturating_add);
        if total == 0 {
            return empty(c, r, Icon::Hourglass, "Nothing counted yet", "Time in apps today shows here", k);
        }
        let b = r.inset(pad(r));
        // The day's apps as one ribbon; each piece is as long as the time spent in it.
        let ribbon = |c: &mut Canvas, q: Rect| {
            let mut x = q.x;
            for (i, a) in list.iter().take(6).enumerate() {
                let w = q.w * a.1 as f32 / total as f32;
                c.fill_rect(rect(x, q.y, (w - 2.).max(1.), q.h), hue(i, cx, k).fade(if i > 3 { 0.4 } else { 1. }));
                x += w;
            }
        };
        if r.h < 110. {
            let big = (r.h * 0.3).clamp(20., 30.);
            let w = on_line(c, &span(total), b.x, b.y + big * 0.72, display(big, k.text));
            on_line(c, "on screen", b.x + w + 7., b.y + big * 0.72, label(13., k.dim));
            ribbon(c, rect(b.x, b.bottom() - 26., b.w, 9.));
            let mut x = b.x;
            for (i, a) in list.iter().take(3).enumerate() {
                let st = ui(11., k.dim);
                let w = measure(&a.0, &st);
                if x + 10. + w > b.right() + 1. {
                    break;
                }
                c.fill_rect(rect(x, b.bottom() - 9., 6., 6.), hue(i, cx, k));
                c.text_in(&a.0, rect(x + 10., b.bottom() - 13., w + 2., 14.), &st);
                x += w + 22.;
            }
            return;
        }
        let area = heading(c, b, "Screen time", "today", k);
        let base = area.y + 24.;
        on_line(c, &span(total), area.x, base, display(30., k.text));
        ribbon(c, rect(area.x, base + 11., area.w, 10.));
        let y0 = base + 28.;
        let n = (((b.bottom() + 4. - y0) / 21.) as usize).clamp(1, list.len());
        let row = ((b.bottom() + 4. - y0) / n as f32).min(26.);
        for (i, a) in list[..n].iter().enumerate() {
            let line = rect(area.x, y0 + i as f32 * row, area.w, row);
            c.fill_rect(rect(line.x, line.center().y - 4., 8., 8.), hue(i, cx, k).fade(if i > 3 { 0.4 } else { 1. }));
            c.text_mid(&a.0, rect(line.x + 16., line.y, line.w - 86., line.h), &ui(12.5, k.text));
            c.text_mid(&span(a.1), line, &ui(12., k.dim).medium().right());
        }
    }
}

/// 9200 seconds -> "2h 33m".
fn span(s: u32) -> String {
    match s {
        0..60 => "<1m".into(),
        60..3600 => format!("{}m", s / 60),
        _ => format!("{}h {}m", s / 3600, s / 60 % 60),
    }
}
