//! The slim readout shown over fullscreen games.
use chrono::{Local, Timelike};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui as ui;
use toplark_ui::fmt;

const PAD: f32 = 16.;
const GAP: f32 = 20.;
const DIAL: f32 = 15.;

enum Cell {
    /// Label, percent, temperature.
    Load(&'static str, f32, Option<f32>),
    /// Value (with the text its width is reserved for) and a dim unit.
    Value(String, &'static str, &'static str, Color),
    Net(f64),
    Graph,
}

fn cells(cx: &Cx) -> Vec<Cell> {
    let (g, s, t) = (&cx.config.games, &cx.state.stats, cx.theme);
    let mut v = vec![];
    let game = cx.state.game.as_ref();
    if g.show_fps {
        let show = |f: Option<f32>| f.map_or("--".to_string(), |f| format!("{f:.0}"));
        let fps = game.and_then(|g| g.fps);
        let col = match fps {
            Some(f) if f < 30. => t.bad,
            Some(f) if f < 55. => t.warn,
            Some(_) => t.good,
            None => t.text_dim,
        };
        v.push(Cell::Value(show(fps), "000", "fps", col));
        v.push(Cell::Value(show(game.and_then(|g| g.low_1pct)), "000", "low", t.text));
    }
    if g.frametime_graph {
        v.push(Cell::Graph);
    }
    if g.show_cpu {
        v.push(Cell::Load("cpu", s.cpu, s.cpu_temp));
    }
    if let (true, Some(p)) = (g.show_gpu, s.gpu) {
        v.push(Cell::Load("gpu", p, s.gpu_temp));
    }
    if g.show_ram {
        v.push(Cell::Load("mem", s.ram(), None));
    }
    if g.show_net {
        v.push(Cell::Net(s.net_down));
    }
    if g.show_clock {
        let n = Local::now();
        v.push(Cell::Value(fmt::time_parts(n.hour(), n.minute(), cx.config.clock_24h).0, "00:00", "", t.text));
    }
    v
}
fn st(c: Color) -> TextStyle {
    TextStyle::new(12.5, c).medium()
}
fn width(c: &Cell, cx: &Cx) -> f32 {
    let w = |s: &str| measure(s, &st(Color::WHITE));
    match c {
        Cell::Load(l, _, temp) => w(l) + 5. + DIAL + 5. + w("100") + if temp.is_some() { 5. + w(&fmt::temp(99., cx.config)) } else { 0. },
        Cell::Value(_, room, unit, _) => w(room) + if unit.is_empty() { 0. } else { 5. + w(unit) },
        Cell::Net(_) => 14. + w("000 MB/s"),
        Cell::Graph => 64.,
    }
}

pub fn size(cx: &Cx, vertical: bool) -> Size {
    let c = cells(cx);
    if vertical {
        return Size::new(66., c.len() as f32 * 31. + 20.);
    }
    let w: f32 = c.iter().map(|c| width(c, cx) + GAP).sum();
    Size::new((w - GAP + 2. * PAD).max(80.), 27.)
}
fn load_color(p: f32, t: &Theme) -> Color {
    if p >= 90. { t.bad } else if p >= 70. { t.warn } else { t.text }
}
fn graph(c: &mut Canvas, r: Rect, cx: &Cx) {
    let f = cx.state.game.as_ref().map(|g| g.frametimes.as_slice()).unwrap_or(&[]);
    let f = &f[f.len().saturating_sub(90)..];
    // A fixed 33 ms ceiling makes stutters comparable from one moment to the next.
    ui::sparkline(c, r, f.iter().copied(), Some(33.3), cx.theme.good, true);
}

pub fn draw(c: &mut Canvas, size: Size, vertical: bool, cx: &Cx) {
    let t = cx.theme;
    let list = cells(cx);
    if vertical {
        for (i, cell) in list.iter().enumerate() {
            let r = rect(0., 10. + i as f32 * 31., size.w, 31.);
            let (label, value, col) = match cell {
                Cell::Load(l, p, temp) => {
                    (*l, temp.map_or(format!("{p:.0}%"), |k| format!("{p:.0}% {}", fmt::temp(k, cx.config))), load_color(*p, t))
                }
                Cell::Value(v, _, "", col) => ("time", v.clone(), *col),
                Cell::Value(v, _, unit, col) => (*unit, v.clone(), *col),
                Cell::Net(d) => ("net", fmt::rate(*d), t.text),
                Cell::Graph => {
                    graph(c, r.inset_xy(8., 5.), cx);
                    continue;
                }
            };
            c.text_mid(label, rect(r.x, r.y + 2., r.w, 12.), &st(t.text_faint).size(8.5).center());
            c.text_mid(&value, rect(r.x, r.y + 13., r.w, 15.), &st(col).size(11.).center());
        }
        return;
    }
    let mut x = PAD;
    let h = size.h;
    for cell in &list {
        let w = width(cell, cx);
        match cell {
            Cell::Load(l, p, temp) => {
                let lw = measure(l, &st(t.text));
                c.text_mid(l, rect(x, 0., lw + 2., h), &st(t.text_dim));
                let col = load_color(*p, t);
                // A little gauge that fills from the bottom.
                let q = rect(x + lw + 5., h / 2. - 6.5, DIAL, 13.);
                c.stroke_rrect(q, 2., 1., t.text.fade(0.45));
                let v = (p / 100.).clamp(0., 1.) * (q.h - 4.);
                c.fill_rect(rect(q.x + 2., q.bottom() - 2. - v, q.w - 4., v), col);
                let nx = q.right() + 5.;
                let nw = measure("100", &st(t.text));
                c.text_mid(&format!("{:.0}", p.clamp(0., 100.)), rect(nx, 0., nw, h), &st(t.text).right());
                if let Some(k) = temp {
                    let col = if *k >= 85. { t.bad } else { t.text_dim };
                    c.text_mid(&fmt::temp(*k, cx.config), rect(nx + nw, 0., x + w - nx - nw + 1., h), &st(col).right());
                }
            }
            Cell::Value(v, room, unit, col) => {
                let nw = measure(room, &st(*col));
                c.text_mid(v, rect(x - 8., 0., nw + 8., h), &st(*col).right());
                c.text_mid(unit, rect(x + nw + 5., 0., 60., h), &st(t.text_faint));
            }
            Cell::Net(d) => {
                c.icon(Icon::ArrowDown, rect(x, h / 2. - 5.5, 11., 11.), 2.4, t.text_dim);
                c.text_mid(&fmt::rate(*d), rect(x + 14., 0., w - 14., h), &st(t.text).right());
            }
            Cell::Graph => graph(c, rect(x, 5., w, h - 10.), cx),
        }
        x += w + GAP;
    }
}
