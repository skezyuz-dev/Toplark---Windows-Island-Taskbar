use super::*;
use toplark_ui as ui;
use toplark_ui::fmt::{bytes, rate, temp};

#[derive(Default)]
pub struct Stats {
    /// Process the user asked to end, waiting for a yes.
    ending: Option<(u32, String)>,
}
const GAP: f32 = 8.;
/// Width of the measurements; processes take the rest.
const LEFT: f32 = 336.;

fn heat(p: f32, t: &Theme) -> Color {
    if p >= 90. { t.bad } else if p >= 75. { t.warn } else { t.text }
}
/// Percentages keep their own colour, so the graphs can be told apart.
const CPU: Color = Color::hex(0x8fb7c9);
const GPU: Color = Color::hex(0xd59a86);
const RAM: Color = Color::hex(0xe0bb6a);
const NET: Color = Color::hex(0x9fbf8f);

impl TabView for Stats {
    fn height(&self, _cx: &Cx) -> f32 {
        TOP - 4. + 104. + GAP + 68. + 12.
    }
    fn shown(&mut self, _keys: bool, _cx: &Cx) {
        self.ending = None;
    }
    fn click(&mut self, id: Id, _p: Point, cx: &Cx, out: &mut Out) {
        match id.0 {
            "end" => self.ending = cx.state.stats.top.iter().find(|p| p.pid as u64 == id.1).map(|p| (p.pid, p.name.clone())),
            "keep" => self.ending = None,
            "kill" => {
                if let Some((pid, _)) = self.ending.take() {
                    out.push(Action::EndProcess(pid));
                }
            }
            _ => {}
        }
    }
    fn draw(&mut self, ui: &mut Ui, _h: f32) {
        let (s, t, cfg) = (&ui.cx.state.stats, ui.t, ui.cx.config);
        let w2 = (LEFT - GAP) / 2.;
        let w3 = (LEFT - 2. * GAP) / 3.;
        let dot = |k: Color| if t.light { k.mix(Color::BLACK, 0.15) } else { k };

        // Label, value and temperature on top of a card.
        let head = |ui: &mut Ui, r: Rect, k: Color, name: &str, v: &str, col: Color, extra: Option<f32>| {
            plate(ui, r, 0.);
            if !ui.c.soft() {
                ui.c.fill_rect(rect(r.x + 11., r.y - 0.5, 20., 3.), dot(k));
            }
            ui.c.text_mid(name, rect(r.x + 11., r.y + 7., 60., 19.), &ui.dim(14.).label());
            let st = TextStyle::new(20., col).display().right();
            ui.c.text_mid(v, rect(r.right() - 76., r.y + 5., 65., 24.), &st);
            if let Some(c) = extra {
                let st = ui.dim(11.5);
                let col = if c >= 85. { t.bad } else { t.text_dim };
                ui.c.text_mid(&temp(c, cfg), rect(r.x + 46., r.y + 8., 43., 19.), &st.color(col));
            }
        };

        // Processor: history, then a bar per core.
        let r = rect(L, TOP - 4., w2, 104.);
        head(ui, r, CPU, "CPU", &format!("{:.0}%", s.cpu), heat(s.cpu, t), s.cpu_temp);
        ui::sparkline(ui.c, rect(r.x + 11., r.y + 31., r.w - 22., 34.), s.cpu_hist.iter().copied(), Some(100.), dot(CPU), true);
        let cores = rect(r.x + 11., r.y + 72., r.w - 22., 22.);
        let n = s.cores.len().min(64);
        if n > 0 {
            let step = cores.w / n as f32;
            let bw = (step - if n > 24 { 1. } else { 2. }).clamp(1., 9.);
            for (i, v) in s.cores[..n].iter().enumerate() {
                let x = cores.x + step * i as f32 + (step - bw) / 2.;
                let v = (v / 100.).clamp(0., 1.);
                ui.c.fill_rect(rect(x, cores.y, bw, cores.h), t.text.fade(0.1));
                let h = (cores.h * v).max(1.5);
                ui.c.fill_rect(rect(x, cores.bottom() - h, bw, h), if v >= 0.9 { t.bad } else { dot(CPU) });
            }
        } else {
            ui.c.text_mid(&s.cpu_name, cores, &ui.dim(11.));
        }

        // Graphics: history, then its memory.
        let r = rect(L + w2 + GAP, TOP - 4., w2, 104.);
        match s.gpu {
            Some(g) => {
                head(ui, r, GPU, "GPU", &format!("{g:.0}%"), heat(g, t), s.gpu_temp);
                ui::sparkline(ui.c, rect(r.x + 11., r.y + 31., r.w - 22., 34.), s.gpu_hist.iter().copied(), Some(100.), dot(GPU), true);
                if s.vram_total > 0 {
                    let v = s.vram_used as f32 / s.vram_total as f32;
                    ui.c.bar(rect(r.x + 11., r.y + 73., r.w - 22., 6.), v, t.text.fade(0.12), dot(GPU));
                    ui.c.text_mid("VRAM", rect(r.x + 11., r.y + 81., 40., 15.), &ui.dim(11.));
                    let l = format!("{} / {}", bytes(s.vram_used as f64), bytes(s.vram_total as f64));
                    ui.c.text_mid(&l, rect(r.x + 45., r.y + 81., r.w - 56., 15.), &ui.dim(11.).right());
                } else {
                    ui.c.text_mid(&s.gpu_name, rect(r.x + 11., r.y + 76., r.w - 22., 16.), &ui.dim(11.));
                }
            }
            None => {
                plate(ui, r, 0.);
                ui.c.text_mid("No GPU readings", r, &ui.dim(12.).center());
            }
        }

        // Memory.
        let y = TOP - 4. + 104. + GAP;
        let r = rect(L, y, w3, 68.);
        small(ui, r, dot(RAM), "RAM");
        ui.c.text_mid(&format!("{:.0}%", s.ram()), rect(r.x + 30., r.y + 6., r.w - 40., 18.), &TextStyle::new(17., heat(s.ram(), t)).display().right());
        ui.c.bar(rect(r.x + 11., r.y + 31., r.w - 22., 6.), s.ram() / 100., t.text.fade(0.12), dot(RAM));
        let gb = |b: u64| format!("{:.1}", b as f64 / 1073741824.);
        ui.c.text_mid(&format!("{} / {} GB", gb(s.ram_used), gb(s.ram_total).trim_end_matches(".0")), rect(r.x + 11., r.y + 43., r.w - 18., 16.), &ui.dim(11.));

        // Network.
        let r = rect(L + w3 + GAP, y, w3, 68.);
        small(ui, r, dot(NET), "Net");
        ui::sparkline(ui.c, rect(r.x + 51., r.y + 9., r.w - 62., 15.), s.net_hist.iter().copied(), None, dot(NET), false);
        arrows(ui, r, s.net_down, s.net_up, [Icon::ArrowDown, Icon::ArrowUp]);

        // Disks: activity, and how full the first one is.
        let r = rect(L + 2. * (w3 + GAP), y, w3, 68.);
        small(ui, r, t.text_dim, "Disk");
        if let Some((_, used, total)) = s.disks.first().filter(|d| d.2 > 0) {
            let v = *used as f32 / *total as f32 * 100.;
            ui.c.text_mid(&format!("{v:.0}%"), rect(r.x + 48., r.y + 6., r.w - 58., 18.), &ui.st(17.).display().right().color(heat(v, t)));
        }
        arrows(ui, r, s.disk_read, s.disk_write, [Icon::Eye, Icon::Pencil]);

        self.processes(ui, rect(L + LEFT + GAP, TOP - 4., R - L - LEFT - GAP, 104. + GAP + 68.));
    }
}
fn small(ui: &mut Ui, r: Rect, k: Color, name: &str) {
    plate(ui, r, 0.);
    if !ui.c.soft() {
        ui.c.fill_rect(rect(r.x + 11., r.y - 0.5, 20., 3.), k);
    }
    ui.c.text_mid(name, rect(r.x + 11., r.y + 6., 40., 19.), &ui.dim(14.).label());
}
fn arrows(ui: &mut Ui, r: Rect, a: f64, b: f64, icons: [Icon; 2]) {
    for (i, v) in [a, b].into_iter().enumerate() {
        let y = r.y + 27. + i as f32 * 17.;
        ui.c.icon(icons[i], rect(r.x + 11., y + 2.5, 10., 10.), 2.4, ui.t.text_faint);
        ui.c.text_mid(&rate(v), rect(r.x + 24., y, r.w - 34., 15.), &ui.st(11.5).medium().right());
    }
}
impl Stats {
    fn processes(&mut self, ui: &mut Ui, r: Rect) {
        let t = ui.t;
        ui.c.fill_rect(rect(r.x, r.y, 1., r.h), t.text.fade(0.16));
        if let Some((_, name)) = &self.ending {
            ui.c.icon(Icon::TriangleExclamationPoint, rect(r.x + r.w / 2. - 10., r.y + 30., 20., 20.), 2., t.warn);
            let q = format!("End {name}?");
            ui.c.text_in(&q, rect(r.x + 10., r.y + 56., r.w - 20., 38.), &ui.st(17.).label().center().lines(2));
            ui.c.text_in("Anything unsaved in it is lost.", rect(r.x + 10., r.y + 93., r.w - 20., 34.), &ui.dim(11.5).center().lines(2));
            let y = r.bottom() - 44.;
            ui.pill(Id("keep", 0), rect(r.x + 12., y, 62., 28.), "Keep", false, What::Msg);
            let k = rect(r.right() - 74., y, 62., 28.);
            let g = ui.hot(Id("kill", 0), k, What::Msg);
            ui.c.fill_rrect(k, 6., t.bad.fade(lerp(0.88, 1., g)));
            ui.c.text_mid("End", k, &TextStyle::new(13., Color::WHITE).semibold().center());
            return;
        }
        ui.c.text_mid("Busiest", rect(r.x + 13., r.y + 1., 80., 22.), &ui.st(16.).label());
        let up = ui.cx.state.stats.uptime;
        if up > 0 {
            let l = if up >= 86400 { format!("up {}d {}h", up / 86400, up / 3600 % 24) } else { format!("up {}h {}m", up / 3600, up / 60 % 60) };
            ui.c.text_mid(&l, rect(r.x + 70., r.y + 3., r.w - 72., 19.), &ui.dim(11.).color(t.text_faint).right());
        }
        for (i, p) in ui.cx.state.stats.top.iter().take(5).enumerate() {
            let q = rect(r.x + 5., r.y + 28. + i as f32 * 30., r.w - 5., 29.);
            let id = Id("row", i as u64);
            let end = Id("end", p.pid as u64);
            let g = ui.hot(id, q, What::Block);
            let over = ui.touch.pointer.is_some_and(|p| q.contains(p));
            let g = g.max(ui.touch.glow(end)).max(if over { 1. } else { 0. });
            if g > 0.01 {
                ui.c.fill_rrect(q, 5., t.card_hover.fade(g));
            }
            let vals = (q.w * 0.5).min(54.);
            ui.c.text_mid(&p.name, rect(q.x + 8., q.y, q.w - 16. - lerp(vals, 24., g), 28.), &ui.st(12.));
            let st = ui.st(11.5).medium().right();
            ui.c.text_mid(&format!("{:.1}%", p.cpu), rect(q.right() - 58., q.y + 1.5, 50., 13.), &st.color(t.text.fade(1. - g)));
            ui.c.text_mid(&bytes(p.ram as f64), rect(q.right() - 78., q.y + 13.5, 70., 12.), &st.size(9.5).color(t.text_dim.fade(1. - g)));
            ui.close_x(end, pt(q.right() - 14., q.y + 14.), g, "End task", What::Msg);
        }
    }
}
