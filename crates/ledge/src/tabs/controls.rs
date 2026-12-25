use super::*;

#[derive(Default)]
pub struct Controls {
    /// Per-app volumes instead of the main page.
    mixer: bool,
    plans: bool,
    scroll: Scroll,
}
const ROW: f32 = 38.;
/// Height of a switch in the list.
const SWITCH: f32 = 34.;

impl TabView for Controls {
    fn height(&self, cx: &Cx) -> f32 {
        if self.mixer {
            return (TOP + 36. + cx.state.audio.apps.len().clamp(2, 4) as f32 * (ROW + 5.) + 6.).max(168.);
        }
        TOP + 5. * SWITCH + 12.
    }
    fn shown(&mut self, _keys: bool, _cx: &Cx) {
        self.plans = false;
        self.mixer = false;
    }
    fn update(&mut self, dt: f32, _cx: &Cx) -> Redraw {
        if self.scroll.step(dt) { Redraw::Now } else { Redraw::Idle }
    }
    fn wheel(&mut self, _p: Point, d: f32) -> bool {
        self.mixer && self.scroll.wheel(d)
    }
    fn blur(&mut self) {
        self.plans = false;
    }
    fn click(&mut self, id: Id, _p: Point, cx: &Cx, out: &mut Out) {
        match id.0 {
            "mixer" => {
                self.mixer = true;
                self.plans = false;
            }
            "back" => self.mixer = false,
            "plans" => self.plans = !self.plans,
            "plan" => {
                if let Some(p) = cx.state.controls.power_plans.get(id.1 as usize) {
                    out.push(Action::SetPowerPlan(p.0.clone()));
                }
                self.plans = false;
            }
            "sheet" => self.plans = false,
            _ => {}
        }
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        if self.mixer {
            return self.apps(ui, h);
        }
        let s = ui.cx.state;
        let (c, a, t) = (&s.controls, &s.audio, ui.t);

        // Switches: a ruled list, a lever at the end of each line.
        let w = 206.;
        let net = if c.wifi == Some(true) && !c.wifi_name.is_empty() { c.wifi_name.as_str() } else if c.ethernet && c.wifi != Some(true) { "Ethernet" } else { "Wi-Fi" };
        let switches: [(&'static str, Icon, Icon, &str, Option<bool>, Action); 5] = [
            ("wifi", Icon::Wifi, if c.ethernet { Icon::EthernetPort } else { Icon::WifiOff }, net, c.wifi, Action::ToggleWifi),
            ("bt", Icon::Bluetooth, Icon::BluetoothOff, "Bluetooth", c.bluetooth, Action::ToggleBluetooth),
            ("night", Icon::Moon, Icon::Moon, "Night light", c.night_light, Action::ToggleNightLight),
            ("focus", Icon::MoonStar, Icon::MoonStar, "Focus", c.focus_assist, Action::ToggleFocusAssist),
            ("mute", Icon::VolumeX, Icon::Volume2, "Silence", Some(a.muted), Action::ToggleMute),
        ];
        for (i, (id, on_i, off_i, label, on, act)) in switches.into_iter().enumerate() {
            let r = rect(L, TOP - 6. + i as f32 * SWITCH, w, SWITCH);
            let g = match on {
                Some(_) => ui.hot(Id(id, 0), r, What::Act(act)),
                None => 0.,
            };
            let lit = on == Some(true);
            let accent = ui.accent;
            ui.c.scoped(|c| {
                c.fade(if on.is_some() { 1. } else { 0.4 });
                c.icon(if lit { on_i } else { off_i }, rect(r.x, r.y + 9., 16., 16.), 1.8, if lit { accent } else { t.text_dim.mix(t.text, g) });
                c.text_mid(label, rect(r.x + 27., r.y, w - 74., SWITCH), &TextStyle::new(13.5, t.text_dim.mix(t.text, if lit { 1. } else { g })).medium());
                toplark_ui::toggle(c, rect(r.right() - 36., r.y + 7.5, 34., 19.), if lit { 1. } else { 0. }, t, accent);
                if i < 4 {
                    c.fill_rect(rect(r.x, r.bottom() - 1., w, 1.), t.text.fade(0.1));
                }
            });
        }

        // Levels.
        let x = L + w + 26.;
        ui.c.fill_rect(rect(x - 13., TOP - 2., 1., 5. * SWITCH - 6.), t.text.fade(0.16));
        let rows: [(&'static str, Icon, Option<f32>, bool, fn(f32) -> Action, Option<Action>); 3] = [
            ("vol", if a.muted { Icon::VolumeX } else { Icon::Volume2 }, Some(a.volume), a.muted, Action::SetVolume, Some(Action::ToggleMute)),
            ("bright", Icon::Sun, c.brightness, false, Action::SetBrightness, None),
            ("mic", if a.mic_muted { Icon::MicOff } else { Icon::Mic }, Some(a.mic_volume), a.mic_muted, Action::SetMicVolume, Some(Action::ToggleMic)),
        ];
        for (i, (id, icon, v, off, f, tap)) in rows.into_iter().enumerate() {
            let y = TOP - 6. + i as f32 * 31.;
            let ib = rect(x, y + 2., 27., 26.);
            let g = tap.map_or(0., |a| ui.hot_tip(Id("tap", i as u64), ib, What::Act(a), if off { "Unmute" } else { "Mute" }));
            ui.c.icon(icon, ib.centered(16., 16.), 1.8, if off { t.bad } else { t.text_dim.mix(t.text, g) });
            let sr = rect(x + 36., y + 5., R - x - 36. - 42., 20.);
            match v {
                Some(v) => {
                    let v = ui.slider(Id(id, 0), sr, v, if off { t.text_faint } else { t.text }, true, f);
                    ui.c.text_mid(&format!("{:.0}", v * 100.), rect(R - 34., y, 34., 30.), &ui.st(16.).display().right());
                }
                None => {
                    ui.c.text_mid("This screen can't be dimmed from here", rect(sr.x, y, 230., 30.), &ui.dim(11.5).color(t.text_faint));
                }
            }
        }

        // Capture.
        let rec = s.recording.is_some();
        let caps: [(&'static str, Icon, &str, Action); 4] = [
            ("shot", Icon::Camera, "Full", Action::Screenshot),
            ("snip", Icon::Crop, "Part", Action::Snip),
            ("rec", if rec { Icon::Square } else { Icon::Video }, if rec { "Stop" } else { "Film" }, Action::ToggleRecording),
            ("pick", Icon::Pipette, "Pick", Action::PickColor),
        ];
        let gw = (R - x - 18.) / 4.;
        for (i, (id, icon, label, act)) in caps.into_iter().enumerate() {
            let r = rect(x + i as f32 * (gw + 6.), TOP + 93., gw, 28.);
            let g = ui.hot(Id(id, 0), r, What::Act(act));
            let hot = id == "rec" && rec;
            plate(ui, r, g);
            if hot {
                ui.c.fill_rrect(r, RAD, t.bad.alpha(0.24));
            }
            let st = ui.st(12.).medium();
            let q = r.x + (gw - measure(label, &st) - 18.) / 2.;
            ui.c.icon(icon, rect(q, r.y + 7.5, 13., 13.), 2., if hot { t.bad } else { t.text_dim });
            ui.c.text_mid(label, rect(q + 18., r.y, gw, r.h), &st);
        }

        // Bottom row.
        let y = TOP + 130.;
        let pw = 154.;
        ui.icon_pill(Id("mixer", 0), rect(x, y, R - x - pw - 6., 28.), Icon::SlidersHorizontal, "Each app", false, What::Msg);
        if let Some(p) = c.power_plans.iter().find(|p| p.2).or(c.power_plans.first()) {
            let r = rect(R - pw, y, pw, 28.);
            let g = ui.hot(Id("plans", 0), r, What::Msg);
            plate(ui, r, g);
            ui.c.icon(Icon::Zap, rect(r.x + 10., r.y + 7., 14., 14.), 1.8, t.text_dim);
            ui.c.text_mid(&p.1, rect(r.x + 30., r.y, r.w - 54., 28.), &ui.st(12.5).medium());
            ui.c.icon(Icon::ChevronDown, rect(r.right() - 22., r.y + 8., 12., 12.), 2., t.text_dim);
        }
        if self.plans {
            let list = &c.power_plans[..c.power_plans.len().min(5)];
            // Anything else closes the menu first.
            ui.hot(Id("sheet", 0), rect(0., 0., W, h), What::Msg);
            let mh = list.len() as f32 * 28. + 10.;
            let r = rect(R - 192., y - mh - 5., 192., mh);
            menu_back(ui, r);
            for (i, p) in list.iter().enumerate() {
                let q = rect(r.x + 5., r.y + 5. + i as f32 * 28., r.w - 10., 28.);
                menu_row(ui, Id("plan", i as u64), q, &p.1, p.2);
            }
            if s.controls.power_plans.len() == 1 {
                self.plans = false;
            }
        }
    }
}

/// Opaque panel for a menu inside the card.
pub fn menu_back(ui: &mut Ui, r: Rect) {
    let solid = if ui.t.light { Color::hex(0xfffdf8) } else if ui.t.glass.is_some() { Color::hex(0x1f1c19) } else { ui.t.surface.mix(Color::WHITE, 0.1) };
    for w in [14., 7., 2.] {
        ui.c.stroke_rrect(r.inset(-w / 2.), 8. + w / 2., w, Color::black(0.09));
    }
    ui.c.fill_rrect(r, 8., solid.alpha(1.));
    ui.c.stroke_rrect(r, 8., 1., ui.t.text.fade(0.3));
}
pub fn menu_row(ui: &mut Ui, id: Id, r: Rect, label: &str, on: bool) {
    let g = ui.hot(id, r, What::Msg);
    if g > 0.01 {
        ui.c.fill_rrect(r, 4., ui.t.text.fade(0.1 * g));
    }
    ui.c.text_mid(label, rect(r.x + 9., r.y, r.w - 34., r.h), &ui.st(12.5).weight(if on { 600 } else { 400 }));
    if on {
        ui.c.icon(Icon::Check, rect(r.right() - 21., r.y + r.h / 2. - 6., 12., 12.), 2.6, ui.accent);
    }
}

impl Controls {
    fn apps(&mut self, ui: &mut Ui, h: f32) {
        let t = ui.t;
        ui.icon_btn(Id("back", 0), rect(L - 5., TOP - 3., 26., 26.), Icon::ChevronLeft, 16., "Back", What::Msg);
        ui.c.text_mid("Each app's volume", rect(L + 26., TOP - 3., 200., 26.), &ui.st(17.).label());
        let apps = &ui.cx.state.audio.apps;
        let view = rect(L, TOP + 32., R - L, h - TOP - 32. - 6.);
        if apps.is_empty() {
            return ui.empty(view, Icon::Volume2, "Nothing is making sound", "Apps show up here while they play something.");
        }
        ui.scrolled(view, &self.scroll, apps.len() as f32 * (ROW + 5.) - 5., |ui, y| {
            for (i, a) in apps.iter().enumerate() {
                let r = rect(L, y + i as f32 * (ROW + 5.), R - L, ROW);
                if r.bottom() < view.y || r.y > view.bottom() {
                    continue;
                }
                plate(ui, r, 0.);
                let q = rect(r.x + 9., r.y + 7., 24., 24.);
                match &a.icon {
                    Some(i) => ui.c.image_contain(i, q, if a.muted { 0.5 } else { 1. }),
                    None => ui.c.icon(Icon::AppWindow, q.centered(18., 18.), 2., t.text_dim),
                }
                ui.c.text_mid(&a.name, rect(r.x + 43., r.y, 112., ROW), &ui.st(13.).medium());
                let pid = a.pid;
                let fill = if a.muted { t.text_faint } else { t.text };
                let v = ui.slider(Id("app", pid as u64), rect(r.x + 164., r.y + 9., 236., 20.), a.volume, fill, true, move |v| Action::SetAppVolume(pid, v));
                ui.c.text_mid(&format!("{:.0}", v * 100.), rect(r.right() - 98., r.y, 34., ROW), &ui.st(12.).mono().right());
                let m = rect(r.right() - 40., r.y + 5., 30., 28.);
                let g = ui.hot_tip(Id("app-mute", pid as u64), m, What::Act(Action::ToggleAppMute(pid)), if a.muted { "Unmute" } else { "Mute" });
                ui.c.icon(if a.muted { Icon::VolumeX } else { Icon::Volume2 }, m.centered(15., 15.), 2., if a.muted { t.bad } else { t.text_dim.mix(t.text, g) });
            }
        });
    }
}
