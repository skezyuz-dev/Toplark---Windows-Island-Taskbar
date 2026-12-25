use super::*;

/// The phone as a remote for this PC.
#[derive(Default)]
pub struct Deck {
    scroll: Scroll,
}
impl TabView for Deck {
    fn height(&self, cx: &Cx) -> f32 {
        if cx.state.deck.on { 212. } else { 152. }
    }
    fn update(&mut self, dt: f32, _cx: &Cx) -> Redraw {
        if self.scroll.step(dt) { Redraw::Now } else { Redraw::Idle }
    }
    fn wheel(&mut self, _p: Point, d: f32) -> bool {
        self.scroll.wheel(d)
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        let (d, t) = (&ui.cx.state.deck, ui.t);
        if !d.on {
            ui.empty(rect(L, TOP - 8., R - L, 92.), Icon::Smartphone, "Use your phone as a remote", "Trackpad, keyboard, music and apps, over your own Wi-Fi. Nothing to install.");
            ui.pill(Id("start", 0), rect(L + 12., h - 40., 92., 28.), "Turn on", true, What::Act(Action::DeckStart));
            return;
        }
        let s = h - TOP - FOOT - 18.;
        let q = rect(R - s, TOP - 2., s, s);
        qr(ui.c, q, &d.qr, d.qr_size);
        let id = Id("copy", 0);
        let lr = rect(q.x - 10., q.bottom() + 5., s + 14., 18.);
        let g = ui.hot_tip(id, lr, What::Act(Action::CopyText(d.url.clone())), "Copy address");
        let short = d.url.trim_start_matches("http://");
        ui.c.text_mid(short, lr, &ui.dim(11.).center().color(t.text_dim.mix(t.text, g)));

        let x = L;
        let w = q.x - 24. - x;
        ui.c.text_mid("Phone remote", rect(x, TOP - 3., w, 25.), &ui.st(18.).label());
        ui.c.text_in("With the phone on this Wi-Fi, scan the code. A new phone has to be let in here first.", rect(x, TOP + 23., w - 60., 34.), &ui.dim(12.).lines(2));
        let sw = rect(x + w - 40., TOP - 2., 40., 23.);
        ui.hot_tip(Id("off", 0), sw.inset(-4.), What::Act(Action::DeckStop), "Turn off");
        toplark_ui::toggle(ui.c, sw, 1., t, t.good);

        let view = rect(x, TOP + 64., w, h - TOP - 64. - 8.);
        if d.phones.is_empty() {
            plate(ui, rect(x, view.y, w, 44.), 0.);
            ui.c.text_mid("No phone has asked yet", rect(x, view.y, w, 44.), &ui.dim(12.5).center());
            return;
        }
        let mut phones: Vec<_> = d.phones.iter().enumerate().collect();
        phones.sort_by_key(|p| p.1.allowed.is_some());
        ui.scrolled(view, &self.scroll, phones.len() as f32 * 50. - 6., |ui, y| {
            for (row, (i, p)) in phones.iter().enumerate() {
                let r = rect(x, y + row as f32 * 50., w, 44.);
                let i = *i as u64;
                let waiting = p.allowed.is_none();
                marked(ui, r, 0., if waiting { t.warn } else if p.connected { t.good } else { t.text_faint });
                ui.c.icon(Icon::Smartphone, rect(r.x + 11., r.y + 13., 18., 18.), 1.9, if waiting { t.warn } else { t.text });
                let bw = if waiting { 134. } else { 40. };
                let name = if p.name.is_empty() { "Phone" } else { &p.name };
                ui.c.text_mid(name, rect(r.x + 39., r.y + 5., w - 39. - bw - 6., 18.), &ui.st(13.).medium());
                let (line, col) = match p.allowed {
                    None => ("Wants to connect", t.warn),
                    Some(true) if p.connected => ("Connected", t.good),
                    Some(true) => ("Allowed", t.text_dim),
                    Some(false) => ("Blocked", t.bad),
                };
                ui.c.text_mid(line, rect(r.x + 39., r.y + 23., w - 39. - bw - 6., 16.), &TextStyle::new(11.5, col));
                if waiting {
                    ui.pill(Id("deny", i), rect(r.right() - 132., r.y + 9., 58., 26.), "Block", false, What::Act(Action::DeckAllow(p.id.clone(), false)));
                    ui.pill(Id("allow", i), rect(r.right() - 70., r.y + 9., 60., 26.), "Allow", true, What::Act(Action::DeckAllow(p.id.clone(), true)));
                } else {
                    ui.icon_btn(Id("forget", i), rect(r.right() - 36., r.y + 8., 28., 28.), Icon::Trash, 14., "Forget", What::Act(Action::DeckForget(p.id.clone())));
                }
            }
        });
    }
}
