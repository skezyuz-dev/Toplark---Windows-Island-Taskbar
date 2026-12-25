use super::controls::{menu_back, menu_row};
use super::*;
use toplark_ui::fmt::clock_secs;

pub struct Call {
    /// Open device list: outputs (false) or inputs (true).
    list: Option<bool>,
    mic: Spring,
    out: Spring,
}
impl Default for Call {
    fn default() -> Self {
        Call { list: None, mic: Spring::new(0., SpringCfg::SNAPPY), out: Spring::new(0., SpringCfg::SNAPPY) }
    }
}

impl TabView for Call {
    fn height(&self, _cx: &Cx) -> f32 {
        174.
    }
    fn shown(&mut self, _keys: bool, _cx: &Cx) {
        self.list = None;
    }
    fn blur(&mut self) {
        self.list = None;
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        let a = &cx.state.audio;
        self.mic.to(if a.mic_muted { 0. } else { a.mic_level.clamp(0., 1.) });
        self.out.to(if a.muted { 0. } else { a.out_level.clamp(0., 1.) });
        if self.mic.step(dt) | self.out.step(dt) {
            Redraw::Now
        } else if cx.state.call.is_some() {
            Redraw::In(std::time::Duration::from_millis(500))
        } else {
            Redraw::Idle
        }
    }
    fn click(&mut self, id: Id, _p: Point, cx: &Cx, out: &mut Out) {
        let a = &cx.state.audio;
        match id.0 {
            "out" => self.list = (self.list != Some(false)).then_some(false),
            "in" => self.list = (self.list != Some(true)).then_some(true),
            "sheet" => self.list = None,
            "device" => {
                let i = id.1 as usize;
                if self.list == Some(true) {
                    out.actions.extend(a.inputs.get(i).map(|d| Action::SelectInput(d.id.clone())));
                } else {
                    out.actions.extend(a.outputs.get(i).map(|d| Action::SelectOutput(d.id.clone())));
                }
                self.list = None;
            }
            _ => {}
        }
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        let (s, t) = (ui.cx.state, ui.t);
        let a = &s.audio;
        let muted = a.mic_muted;
        let col = if muted { t.bad } else { t.good };
        // The clock and the app at the left, one wide switch for the microphone at the right.
        let split = 210.;
        match &s.call {
            Some(c) => {
                let time = clock_secs(c.since.elapsed().as_secs_f64());
                ui.c.text_mid(&time, rect(L, TOP - 4., split, 42.), &ui.st(36.).display());
                ui.c.text_mid(&format!("on {}", c.app), rect(L, TOP + 36., split - 10., 19.), &ui.dim(14.).label());
            }
            None => {
                ui.c.text_mid("No call right now", rect(L, TOP - 1., split, 26.), &ui.st(19.).label());
                ui.c.text_in("The clock starts when an app uses the mic.", rect(L, TOP + 25., split - 20., 34.), &ui.dim(12.).lines(2).leading(1.3));
            }
        }
        let id = Id("mic", 0);
        let x = L + split;
        let r = rect(x, TOP - 2., R - x, 56.);
        let g = ui.hot(id, r, What::Act(Action::ToggleMic));
        let r = if ui.touch.is_pressed(id) { r.inset(1.) } else { r };
        if muted {
            ui.c.fill_rrect(r, RAD, col.mix(Color::WHITE, g * 0.1));
        } else {
            plate(ui, r, g);
            ui.c.stroke_rrect(r, RAD, 1.6, col);
        }
        let ink = if muted { Color::WHITE } else { t.text };
        ui.c.icon(if muted { Icon::MicOff } else { Icon::Mic }, rect(r.x + 16., r.y + 16., 24., 24.), 1.8, if muted { ink } else { col });
        let talking = a.mic_level > 0.08;
        let (l1, l2) = if muted { ("Muted", "Click to talk") } else if talking { ("Hearing you", "Click to mute") } else { ("Microphone on", "Click to mute") };
        ui.c.text_mid(l1, rect(r.x + 54., r.y + 9., 160., 21.), &TextStyle::new(17., ink).label());
        let key = &ui.cx.config.hotkeys.mute_mic;
        let l2 = if key.is_empty() {
            l2.to_string()
        } else {
            let keys = key.split('+').map(|k| if k.len() == 1 { k.to_uppercase() } else { k[..1].to_uppercase() + &k[1..] }).collect::<Vec<_>>().join(" + ");
            format!("{l2}, or {keys}")
        };
        ui.c.text_mid(&l2, rect(r.x + 54., r.y + 30., r.w - 66., 16.), &TextStyle::new(12., ink.fade(0.7)));

        let half = (R - L - 10.) / 2.;
        let r1 = rect(L, TOP + 66., half, 70.);
        let r2 = rect(L + half + 10., TOP + 66., half, 70.);
        let (x, w) = if self.list == Some(true) { (r2.x, half) } else { (r1.x, half) };
        let name = |d: &[Device], none: &str| d.iter().find(|d| d.selected).or(d.first()).map_or(none.to_string(), |d| d.name.clone());
        device(ui, "in", r2, "Microphone", &name(&a.inputs, "No microphone"), self.mic.value, t.good, 0.);
        let r = device(ui, "out", r1, "Speaker", &name(&a.outputs, "No speakers"), self.out.value, t.accent, 58.);
        ui.pill(Id("test", 0), rect(r.right() - 58., r.y + 9., 48., 22.), "Test", false, What::Act(Action::TestSpeakers));
        if let Some(input) = self.list {
            let list = if input { &a.inputs } else { &a.outputs };
            ui.hot(Id("sheet", 0), rect(0., 0., W, h), What::Msg);
            let n = list.len().clamp(1, 4);
            let below = if input { r2 } else { r1 };
            let mh = n as f32 * 28. + 10.;
            let y = below.y - mh - 4.;
            let r = rect(x, y, w, mh);
            menu_back(ui, r);
            for (i, d) in list.iter().take(4).enumerate() {
                menu_row(ui, Id("device", i as u64), rect(r.x + 5., r.y + 5. + i as f32 * 28., w - 10., 28.), &d.name, d.selected);
            }
            if list.is_empty() {
                ui.c.text_mid("Nothing connected", r, &ui.dim(12.5).center());
            }
        }
    }
}

/// A device with its live level as a row of cells; clicking opens the list.
#[allow(clippy::too_many_arguments)]
fn device(ui: &mut Ui, id: &'static str, r: Rect, what: &str, name: &str, level: f32, col: Color, room: f32) -> Rect {
    let t = ui.t;
    let g = ui.hot(Id(id, 0), r, What::Msg);
    plate(ui, r, g);
    ui.c.text_mid(what, rect(r.x + 12., r.y + 7., 100., 16.), &ui.dim(12.5).label());
    let st = ui.st(13.).medium();
    let w = measure(name, &st).min(r.w - 44. - room);
    ui.c.text_mid(name, rect(r.x + 12., r.y + 23., w + 1., 19.), &st);
    ui.c.icon(Icon::ChevronDown, rect(r.x + 18. + w, r.y + 28., 11., 11.), 2.4, t.text_dim);
    // Louder cells warm up towards the end.
    let n = 26;
    let step = (r.w - 24.) / n as f32;
    let lit = level.clamp(0., 1.) * n as f32;
    for i in 0..n {
        let part = (lit - i as f32).clamp(0., 1.);
        let hue = if i >= n - 3 { t.bad } else if i >= n - 8 { t.warn } else { col };
        ui.c.fill_rect(rect(r.x + 12. + i as f32 * step, r.y + 50., step - 2., 9.), t.text.fade(0.12).mix(hue, part));
    }
    r
}
