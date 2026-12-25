//! Hover previews of one taskbar group's windows.
use crate::common::*;
use toplark_gfx::*;
use toplark_model::*;

const PAD: f32 = 8.;
const CARD: Size = Size::new(212., 158.);
const HEAD: f32 = 28.;
const ROW: f32 = 34.;
const LIST_W: f32 = 300.;
const RADIUS: f32 = 8.;
/// How long the pointer may be outside before the previews go.
const GRACE: f32 = 0.25;

/// Live previews of one taskbar group. The app puts DWM thumbnails into `thumbs`.
pub struct Preview {
    group: String,
    cards: Vec<Card>,
    list: bool,
    panel: Rect,
    hover: Option<usize>,
    on_close: bool,
    pressed: Option<(isize, bool)>,
    intro: Spring,
    outside: Option<f32>,
    /// Had windows at some point; an emptied group then closes the popup.
    filled: bool,
    out: Vec<Action>,
    scroll: Scroll,
    cache: PanelCache,
}
struct Card {
    hwnd: isize,
    r: Rect,
    glow: Spring,
}

impl Preview {
    pub fn new(group: String) -> Self {
        let mut intro = Spring::new(0., SpringCfg::SNAPPY);
        intro.to(1.);
        Preview {
            group,
            cards: vec![],
            list: false,
            panel: rect(MARGIN, MARGIN, CARD.w + 2. * PAD, CARD.h + 2. * PAD),
            hover: None,
            on_close: false,
            pressed: None,
            intro,
            outside: None,
            filled: false,
            out: vec![],
            scroll: Default::default(),
            cache: Default::default(),
        }
    }
    pub fn group(&self) -> &str {
        &self.group
    }
    /// Window handle and the area its live picture goes into.
    pub fn thumbs(&self) -> Vec<(isize, Rect)> {
        if self.list || self.intro.value < 0.9 {
            return vec![];
        }
        self.cards.iter().map(|c| (c.hwnd, picture(c.r))).collect()
    }
    fn windows<'a>(&self, cx: &'a Cx) -> &'a [Win] {
        cx.state.taskbar.iter().find(|g| g.id == self.group).map_or(&[], |g| &g.windows)
    }
    fn layout(&mut self, cx: &Cx) {
        let wins = self.windows(cx);
        let n = wins.len();
        let column = cx.config.taskbar.side != BarSide::Bottom;
        let room = if column { cx.monitor.h - 120. } else { cx.monitor.w - 40. };
        let step = if column { CARD.h } else { CARD.w } + PAD;
        self.list = n as f32 * step + PAD > room || n > 8;
        let (w, h) = if self.list {
            (LIST_W, (n as f32 * ROW).min((cx.monitor.h - 160.).max(ROW)) + 2. * PAD)
        } else {
            let k = n.max(1) as f32;
            let (a, b) = if column { (1., k) } else { (k, 1.) };
            (a * (CARD.w + PAD) + PAD, b * (CARD.h + PAD) + PAD)
        };
        self.panel = rect(MARGIN, MARGIN, w, h);
        if self.list {
            self.scroll.extent(n as f32 * ROW, h - 2. * PAD);
        }
        let mut old = std::mem::take(&mut self.cards);
        self.cards = wins
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let i = i as f32;
                let r = if self.list {
                    rect(self.panel.x + PAD, self.panel.y + PAD + i * ROW - self.scroll.y(), LIST_W - 2. * PAD, ROW)
                } else if column {
                    rect(self.panel.x + PAD, self.panel.y + PAD + i * step, CARD.w, CARD.h)
                } else {
                    rect(self.panel.x + PAD + i * step, self.panel.y + PAD, CARD.w, CARD.h)
                };
                let glow = old.iter().position(|c| c.hwnd == w.hwnd).map_or(Spring::new(0., SpringCfg::SNAPPY), |p| old.swap_remove(p).glow);
                Card { hwnd: w.hwnd, r, glow }
            })
            .collect();
        if n > 0 {
            self.filled = true;
        } else if std::mem::take(&mut self.filled) {
            self.out.push(Action::HidePreview);
        }
    }
    fn track(&mut self, p: Point) {
        self.hover = if self.panel.contains(p) { self.cards.iter().position(|c| c.r.contains(p)) } else { None };
        self.on_close = self.hover.is_some_and(|i| close_button(self.cards[i].r, self.list).contains(p));
    }
}
/// The live picture inside a card.
fn picture(r: Rect) -> Rect {
    rect(r.x + 6., r.y + HEAD, r.w - 12., r.h - HEAD - 6.)
}
fn close_button(r: Rect, list: bool) -> Rect {
    if list { rect(r.right() - 30., r.y + 5., 24., 24.) } else { rect(r.right() - 27., r.y + 2., 24., 24.) }
}

impl Scene for Preview {
    fn window(&self, _cx: &Cx) -> Size {
        Size::new(self.panel.w + 2. * MARGIN, self.panel.h + 2. * MARGIN)
    }
    fn hit(&self, p: Point, _cx: &Cx) -> bool {
        self.panel.contains(p)
    }
    fn event(&mut self, e: &Event, _cx: &Cx) -> Vec<Action> {
        match e {
            Event::Move(p) => {
                self.outside = None;
                self.track(*p);
            }
            Event::Leave => {
                self.hover = None;
                self.on_close = false;
                self.pressed = None;
                self.outside = Some(0.);
            }
            Event::Down(p, Button::Left) => {
                self.track(*p);
                self.pressed = self.hover.map(|i| (self.cards[i].hwnd, self.on_close));
            }
            Event::Up(p, Button::Left) => {
                self.track(*p);
                let now = self.hover.map(|i| (self.cards[i].hwnd, self.on_close));
                let was = self.pressed.take();
                if let (Some((h, close)), true) = (now, now == was) {
                    return if close { vec![Action::CloseWindow(h)] } else { vec![Action::FocusWindow(h), Action::HidePreview] };
                }
            }
            Event::Up(p, Button::Middle) => {
                self.track(*p);
                return self.hover.map(|i| Action::CloseWindow(self.cards[i].hwnd)).into_iter().collect();
            }
            Event::Up(p, Button::Right) => {
                self.track(*p);
                let Some(i) = self.hover else { return vec![] };
                let h = self.cards[i].hwnd;
                let items = vec![
                    MenuItem::new("Bring forward", Action::FocusWindow(h)).icon(Icon::AppWindow),
                    MenuItem::new("Minimise", Action::MinimizeWindow(h)).icon(Icon::Minus),
                    MenuItem::new("Close window", Action::CloseWindow(h)).icon(Icon::CircleX).danger().divider(),
                ];
                return vec![Action::ShowMenu { items, anchor: rect(p.x, p.y, 1., 1.) }];
            }
            Event::Wheel(_, d) if self.list => self.scroll.wheel(*d),
            Event::Key(Key::Escape, _) => return vec![Action::HidePreview],
            _ => {}
        }
        vec![]
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        self.layout(cx);
        let mut moving = step(&mut self.intro, dt, cx) | self.scroll.update(dt, cx);
        for (i, c) in self.cards.iter_mut().enumerate() {
            moving |= approach(&mut c.glow, self.hover == Some(i), dt, cx);
        }
        let mut next = if moving { Redraw::Now } else { Redraw::Idle };
        if let Some(t) = &mut self.outside {
            *t += dt;
            if *t >= GRACE {
                self.outside = None;
                self.out.push(Action::HidePreview);
            } else {
                next = next.min(Redraw::In(std::time::Duration::from_secs_f32(GRACE - *t + 0.005)));
            }
        }
        next
    }
    fn poll(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.out)
    }
    fn draw(&mut self, c: &mut Canvas, cx: &Cx) {
        let t = cx.theme;
        let k = self.intro.value.clamp(0., 1.);
        if k > 0.995 {
            self.cache.paint(c, self.panel, RADIUS, cx);
        } else {
            c.fade(k);
            c.translate(0., (1. - k) * 8.);
            panel(c, self.panel, RADIUS, cx);
        }
        let wins = self.windows(cx);
        let group = cx.state.taskbar.iter().find(|g| g.id == self.group);
        let name = group.map_or(self.group.as_str(), |g| g.name.as_str());
        let icon = group.and_then(|g| g.icon.as_ref());
        if wins.is_empty() {
            c.text_mid(name, self.panel.inset(12.), &TextStyle::new(13., t.text).medium().center());
            return;
        }
        let (hover, on_close, list) = (self.hover, self.on_close, self.list);
        c.save();
        if list {
            c.clip_rrect(self.panel.inset(PAD), 6.);
        }
        for (i, card) in self.cards.iter().enumerate() {
            let Some(w) = wins.iter().find(|w| w.hwnd == card.hwnd) else { continue };
            let r = card.r;
            if r.bottom() < self.panel.y || r.y > self.panel.bottom() {
                continue;
            }
            let g = card.glow.value.clamp(0., 1.);
            if list {
                c.fill_rrect(r, 5., t.card_hover.fade(g));
            } else {
                toplark_ui::card(c, r, 11., t, g);
            }
            let head = rect(r.x + 9., r.y, r.w - 18., if list { r.h } else { HEAD });
            let img = w.icon.as_ref().or(icon);
            app_icon(c, img, name, rect(head.x, head.y + (head.h - 16.) / 2., 16., 16.));
            let title = if w.title.trim().is_empty() { name } else { &w.title };
            let right = if g > 0.5 { 26. } else { 0. };
            c.text_mid(title, rect(head.x + 23., head.y, head.w - 23. - right, head.h), &TextStyle::new(13.5, t.text).label());
            if !list {
                let q = picture(r);
                c.fill_rrect(q, 3., if t.light { Color::black(0.06) } else { Color::black(0.28) });
                let thumb = w.thumb.as_ref().or_else(|| cx.state.windows.iter().find(|x| x.hwnd == w.hwnd).and_then(|x| x.thumb.as_ref()));
                match thumb {
                    Some(i) => c.scoped(|c| {
                        c.clip_rrect(q, 3.);
                        c.image_contain(i, q, 1.);
                    }),
                    None => app_icon(c, img, name, q.centered(44., 44.)),
                }
                if w.minimized && thumb.is_none() {
                    c.text_mid("Minimised", rect(q.x, q.bottom() - 24., q.w, 18.), &TextStyle::new(10.5, t.text_faint).center());
                }
            }
            if g > 0.02 {
                let b = close_button(r, list);
                let over = on_close && hover == Some(i);
                if over {
                    c.fill_rrect(b, 3., t.bad);
                }
                let (o, s) = (b.center(), 4.);
                let col = if over { Color::WHITE } else { t.text_dim.fade(g) };
                c.line(pt(o.x - s, o.y - s), pt(o.x + s, o.y + s), 1.5, col);
                c.line(pt(o.x + s, o.y - s), pt(o.x - s, o.y + s), 1.5, col);
            }
        }
        c.restore();
        if list {
            self.scroll.bar(c, self.panel.inset_xy(3., 10.), t);
        }
    }
    fn cursor(&self, _p: Point, _cx: &Cx) -> Cursor {
        if self.hover.is_some() { Cursor::Hand } else { Cursor::Arrow }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::test::Env;

    #[test]
    fn click_focuses_and_the_cross_closes() {
        let env = Env::default();
        let mut p = Preview::new("browser".into());
        assert_eq!(env.settle(&mut p), Redraw::Idle);
        let th = p.thumbs();
        assert_eq!(th.len(), 2);
        let z = p.window(&env.cx());
        assert!(th.iter().all(|(_, r)| r.right() < z.w && r.bottom() < z.h));
        assert_eq!(env.click(&mut p, th[1].1.center(), Button::Left), vec![Action::FocusWindow(6), Action::HidePreview]);
        let x = close_button(p.cards[0].r, false).center();
        assert_eq!(env.click(&mut p, x, Button::Left), vec![Action::CloseWindow(1)]);
        assert_eq!(env.click(&mut p, th[0].1.center(), Button::Middle), vec![Action::CloseWindow(1)]);
    }
    #[test]
    fn leaving_hides_after_a_moment_and_coming_back_does_not() {
        let env = Env::default();
        let mut p = Preview::new("browser".into());
        env.settle(&mut p);
        p.event(&Event::Leave, &env.cx());
        assert!(matches!(env.settle(&mut p), Redraw::In(_)));
        p.event(&Event::Move(pt(60., 60.)), &env.cx());
        for _ in 0..60 {
            p.update(1. / 60., &env.cx());
        }
        assert!(p.poll().is_empty());
        p.event(&Event::Leave, &env.cx());
        for _ in 0..60 {
            p.update(1. / 60., &env.cx());
        }
        assert_eq!(p.poll(), vec![Action::HidePreview]);
    }
    #[test]
    fn many_windows_become_a_list_and_none_closes_it() {
        let mut env = Env::default();
        env.state.taskbar[1].windows = (0..40).map(|i| Win { hwnd: i + 1, title: format!("Tab {i}"), ..Default::default() }).collect();
        let mut p = Preview::new("browser".into());
        env.settle(&mut p);
        assert!(p.list && p.thumbs().is_empty() && p.window(&env.cx()).h < 1080.);
        env.draw(&mut p);
        env.state.taskbar[1].windows.clear();
        env.settle(&mut p);
        assert_eq!(p.poll(), vec![Action::HidePreview]);
        env.draw(&mut p);
        let mut p = Preview::new("nothing".into());
        env.settle(&mut p);
        env.draw(&mut p);
        assert!(p.poll().is_empty());
    }
}
