//! Popup menu in the ledge's look.
use crate::common::*;
use toplark_gfx::*;
use toplark_model::*;

const ROW: f32 = 32.;
const PAD: f32 = 6.;
const DIVIDER: f32 = 9.;
const RADIUS: f32 = 7.;

/// Popup menu. Returns the chosen item's action followed by `Action::CloseMenu`.
pub struct Menu {
    items: Vec<MenuItem>,
    /// Row under the pointer or chosen with the keyboard.
    sel: Option<usize>,
    /// Highlight strength per row, so it glides instead of blinking.
    glow: Vec<Spring>,
    intro: Spring,
    scroll: Scroll,
    cache: PanelCache,
}

fn label_style(color: Color) -> TextStyle {
    TextStyle::new(13., color)
}

impl Menu {
    pub fn new(items: Vec<MenuItem>) -> Self {
        let mut intro = Spring::new(0., SpringCfg::SNAPPY);
        intro.to(1.);
        Menu {
            glow: vec![Spring::new(0., SpringCfg::SNAPPY); items.len()],
            items,
            sel: None,
            intro,
            scroll: Default::default(),
            cache: Default::default(),
        }
    }
    fn icons(&self) -> bool {
        self.items.iter().any(|i| i.icon.is_some())
    }
    /// Top of each row within the content, then the total height.
    fn tops(&self) -> (Vec<f32>, f32) {
        let mut y = PAD;
        let tops = self
            .items
            .iter()
            .enumerate()
            .map(|(n, i)| {
                if i.divider && n > 0 {
                    y += DIVIDER;
                }
                let t = y;
                y += ROW;
                t
            })
            .collect();
        (tops, y + PAD)
    }
    fn panel(&self, cx: &Cx) -> Rect {
        let st = label_style(Color::WHITE);
        let text = self.items.iter().map(|i| measure(&i.label, &st)).fold(0., f32::max).min(320.);
        let check = if self.items.iter().any(|i| i.checked) { 24. } else { 0. };
        let w = (text + 32. + check + if self.icons() { 26. } else { 0. }).ceil().max(184.);
        let h = self.tops().1.min((cx.monitor.h - 2. * MARGIN - 16.).max(ROW + 2. * PAD));
        rect(MARGIN, MARGIN, w, h)
    }
    fn row_at(&self, p: Point, cx: &Cx) -> Option<usize> {
        let r = self.panel(cx);
        if !r.contains(p) {
            return None;
        }
        let y = p.y - r.y + self.scroll.y();
        self.tops().0.iter().position(|t| y >= *t && y < t + ROW).filter(|i| self.items[*i].action.is_some())
    }
    fn choose(&self, i: Option<usize>) -> Vec<Action> {
        match i.and_then(|i| self.items.get(i)).and_then(|i| i.action.clone()) {
            Some(a) => vec![a, Action::CloseMenu],
            None => vec![],
        }
    }
    /// Next enabled row from the selection, wrapping round.
    fn step_sel(&mut self, dir: i32, cx: &Cx) {
        let n = self.items.len() as i32;
        let from = self.sel.map_or(if dir > 0 { -1 } else { n }, |i| i as i32);
        self.sel = (1..=n).map(|k| (from + dir * k).rem_euclid(n.max(1)) as usize).find(|i| self.items[*i].action.is_some());
        self.reveal(cx);
    }
    fn reveal(&mut self, cx: &Cx) {
        let (tops, total) = self.tops();
        let h = self.panel(cx).h;
        self.scroll.extent(total, h);
        if let Some(t) = self.sel.and_then(|i| tops.get(i)) {
            self.scroll.show(t - PAD, t + ROW + PAD, h);
        }
    }
}

impl Scene for Menu {
    fn window(&self, cx: &Cx) -> Size {
        let r = self.panel(cx);
        Size::new(r.w + 2. * MARGIN, r.h + 2. * MARGIN)
    }
    fn hit(&self, p: Point, cx: &Cx) -> bool {
        self.panel(cx).contains(p)
    }
    fn event(&mut self, e: &Event, cx: &Cx) -> Vec<Action> {
        match e {
            Event::Move(p) => self.sel = self.row_at(*p, cx),
            Event::Leave => self.sel = None,
            // On release, as Windows does; the press may have happened on the button that opened us.
            Event::Up(p, Button::Left | Button::Right) => return self.choose(self.row_at(*p, cx)),
            Event::Wheel(_, d) => {
                self.scroll.extent(self.tops().1, self.panel(cx).h);
                self.scroll.wheel(*d);
            }
            Event::Key(k, m) => match k {
                Key::Down => self.step_sel(1, cx),
                Key::Up => self.step_sel(-1, cx),
                Key::Tab => self.step_sel(if m.shift { -1 } else { 1 }, cx),
                Key::Home => {
                    self.sel = None;
                    self.step_sel(1, cx);
                }
                Key::End => {
                    self.sel = None;
                    self.step_sel(-1, cx);
                }
                Key::Enter => return self.choose(self.sel),
                Key::Escape | Key::Left => return vec![Action::CloseMenu],
                _ => {}
            },
            // First letters jump to the next row that starts with them.
            Event::Text(t) => {
                let t = t.trim().to_lowercase();
                let n = self.items.len();
                let from = self.sel.map_or(0, |i| i + 1);
                if !t.is_empty() {
                    if let Some(i) = (0..n).map(|k| (from + k) % n).find(|i| {
                        self.items[*i].action.is_some() && self.items[*i].label.to_lowercase().starts_with(&t)
                    }) {
                        self.sel = Some(i);
                        self.reveal(cx);
                    }
                }
            }
            Event::Blur => return vec![Action::CloseMenu],
            _ => {}
        }
        vec![]
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        self.scroll.extent(self.tops().1, self.panel(cx).h);
        let mut moving = step(&mut self.intro, dt, cx) | self.scroll.update(dt, cx);
        for (i, g) in self.glow.iter_mut().enumerate() {
            moving |= approach(g, self.sel == Some(i), dt * 1.4, cx);
        }
        if moving { Redraw::Now } else { Redraw::Idle }
    }
    fn draw(&mut self, c: &mut Canvas, cx: &Cx) {
        let t = cx.theme;
        let r = self.panel(cx);
        let k = self.intro.value.clamp(0., 1.);
        if k > 0.995 {
            self.cache.paint(c, r, RADIUS, cx);
        } else {
            c.fade(k);
            c.translate(0., (1. - k) * 6.);
            panel(c, r, RADIUS, cx);
        }
        let (tops, total) = self.tops();
        let icons = self.icons();
        let y0 = r.y - self.scroll.y();
        c.scoped(|c| {
            if total > r.h + 0.5 {
                c.clip_rrect(r.inset(1.), corner(c, RADIUS) - 1.);
            }
            for (n, (it, top)) in self.items.iter().zip(&tops).enumerate() {
                let row = rect(r.x + PAD, y0 + top, r.w - 2. * PAD, ROW);
                if row.bottom() < r.y - DIVIDER || row.y > r.bottom() {
                    continue;
                }
                if it.divider && n > 0 {
                    c.fill_rect(rect(row.x + 10., row.y - DIVIDER / 2. - 0.5, row.w - 20., 1.), t.text.fade(0.18));
                }
                let g = self.glow[n].value.clamp(0., 1.);
                if g > 0.01 {
                    let bg = if it.danger { t.bad.alpha(0.16) } else { t.card_hover };
                    c.fill_rrect(row, 3., bg.fade(g));
                    if !c.soft() {
                        c.fill_rect(rect(row.x, row.y + 6., 2.5 * g, row.h - 12.), if it.danger { t.bad } else { t.accent });
                    }
                }
                let fg = match (&it.action, it.danger) {
                    (None, _) => t.text_faint.fade(0.8),
                    (_, true) => t.bad,
                    _ => t.text,
                };
                let mut x = row.x + 10.;
                if icons {
                    if let Some(i) = it.icon {
                        let col = if it.danger || it.action.is_none() { fg } else { t.text_dim.mix(t.text, g) };
                        c.icon(i, rect(x, row.y + 8.5, 15., 15.), 1.9, col);
                    }
                    x += 26.;
                }
                let end = row.right() - if it.checked { 28. } else { 10. };
                c.text_mid(&it.label, rect(x, row.y, end - x, ROW), &label_style(fg));
                if it.checked {
                    c.icon(Icon::Check, rect(row.right() - 25., row.y + 8.5, 15., 15.), 2.4, t.accent);
                }
            }
        });
        self.scroll.bar(c, r.inset_xy(3., 10.), t);
    }
    fn cursor(&self, p: Point, cx: &Cx) -> Cursor {
        if self.row_at(p, cx).is_some() { Cursor::Hand } else { Cursor::Arrow }
    }
    fn wants_keyboard(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::test::Env;

    fn menu() -> Menu {
        let mut off = MenuItem::new("Off", Action::Quit);
        off.action = None;
        Menu::new(vec![
            off,
            MenuItem::new("Open", Action::Snip).icon(Icon::Folder),
            MenuItem::new("Muted", Action::ToggleMute).checked(true).divider(),
            MenuItem::new("Close", Action::ShowDesktop).danger().divider(),
        ])
    }
    fn row(m: &Menu, i: usize) -> Point {
        pt(MARGIN + 40., MARGIN + m.tops().0[i] + ROW / 2.)
    }
    #[test]
    fn keyboard_skips_disabled_rows_and_wraps() {
        let env = Env::default();
        let mut m = menu();
        env.key(&mut m, Key::Down);
        assert_eq!(env.key(&mut m, Key::Enter), vec![Action::Snip, Action::CloseMenu]);
        env.key(&mut m, Key::Up);
        assert_eq!(env.key(&mut m, Key::Enter), vec![Action::ShowDesktop, Action::CloseMenu]);
        env.key(&mut m, Key::Down);
        assert_eq!(m.sel, Some(1));
        m.event(&Event::Text("m".into()), &env.cx());
        assert_eq!(m.sel, Some(2));
        assert_eq!(env.key(&mut m, Key::Escape), vec![Action::CloseMenu]);
    }
    #[test]
    fn clicks_choose_and_disabled_rows_do_nothing() {
        let env = Env::default();
        let mut m = menu();
        assert_eq!(env.settle(&mut m), Redraw::Idle);
        let p = row(&m, 2);
        assert_eq!(env.click(&mut m, p, Button::Left), vec![Action::ToggleMute, Action::CloseMenu]);
        let p = row(&m, 0);
        assert!(m.hit(p, &env.cx()) && env.click(&mut m, p, Button::Left).is_empty());
        assert!(!m.hit(pt(4., 4.), &env.cx()));
    }
    #[test]
    fn long_and_empty_menus_are_safe() {
        let mut env = Env::default();
        env.monitor = Size::new(800., 300.);
        let mut m = Menu::new((0..60).map(|i| MenuItem::new(format!("Row {i}"), Action::PinClip(i, true))).collect());
        assert!(m.window(&env.cx()).h <= 300.);
        env.key(&mut m, Key::End);
        env.settle(&mut m);
        let p = pt(60., m.window(&env.cx()).h - MARGIN - 20.);
        assert_eq!(env.click(&mut m, p, Button::Left)[0], Action::PinClip(59, true));
        env.draw(&mut m);
        let mut m = Menu::new(vec![]);
        env.key(&mut m, Key::Down);
        env.key(&mut m, Key::Enter);
        m.event(&Event::Text("a".into()), &env.cx());
        env.draw(&mut m);
    }
}
