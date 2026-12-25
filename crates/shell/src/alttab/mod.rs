//! Alt+Tab in three dimensions: a ring that turns, a fan of cards, a Flip stack.
mod pose;
mod warp;

use crate::common::*;
use toplark_gfx::*;
use toplark_model::*;
use pose::Pose;

/// Corner radius of a card.
const CORNER: f32 = 12.;
/// Longest side of a card's picture, in pixels.
const MAX_PX: f32 = 1500.;

/// Alt+Tab switcher; covers the monitor.
pub struct AltTab {
    cards: Vec<Card>,
    /// Continuous position; whole numbers are cards, and it may run past either end.
    pos: Spring,
    intro: Spring,
    cancelled: bool,
    done: bool,
    wheel: f32,
    down: Option<isize>,
    /// Cards as last drawn, back to front, for the pointer.
    placed: Vec<(usize, [Point; 4])>,
}
struct Card {
    win: Win,
    /// The rendered card at full, half, quarter... size.
    mips: Vec<Image>,
    made: Option<(u32, Option<u64>, Size)>,
}

impl AltTab {
    /// Windows in most-recently-used order; starts on the second.
    pub fn new(windows: Vec<Win>) -> Self {
        let mut pos = Spring::new(0., SpringCfg { stiffness: 210., damping: 26. });
        if windows.len() > 1 {
            pos.to(1.);
        }
        let mut intro = Spring::new(0., SpringCfg::SNAPPY);
        intro.to(1.);
        AltTab {
            cards: windows.into_iter().map(|win| Card { win, mips: vec![], made: None }).collect(),
            pos,
            intro,
            cancelled: false,
            done: false,
            wheel: 0.,
            down: None,
            placed: vec![],
        }
    }
    /// +1 for Tab, -1 for Shift+Tab.
    pub fn step(&mut self, dir: i32) {
        if self.cards.len() > 1 {
            self.pos.to(self.pos.target.round() + dir as f32);
        }
    }
    fn index(&self) -> Option<usize> {
        let n = self.cards.len() as i64;
        (n > 0).then(|| (self.pos.target.round() as i64).rem_euclid(n) as usize)
    }
    pub fn selected(&self) -> Option<isize> {
        self.index().map(|i| self.cards[i].win.hwnd)
    }
    /// Removes a closed window.
    pub fn remove(&mut self, hwnd: isize) {
        let Some(i) = self.cards.iter().position(|c| c.win.hwnd == hwnd) else { return };
        let cur = self.index().unwrap_or(0);
        self.cards.remove(i);
        let n = self.cards.len();
        let to = if i < cur { cur - 1 } else { cur };
        let to = if to >= n { 0 } else { to } as f32;
        self.pos.jump(to);
        if i == cur && n > 1 {
            // The next window slides into the empty place.
            self.pos.value = to - 0.8;
        }
    }
    /// The user pressed Esc or clicked past the cards: close without switching.
    pub fn cancelled(&self) -> bool {
        self.cancelled
    }
    /// The user chose a window with a click or Enter: close, its `FocusWindow` has been returned.
    pub fn chosen(&self) -> bool {
        self.done
    }
    fn go_to(&mut self, i: usize) {
        // Shortest way round.
        let n = self.cards.len() as f32;
        let d = (i as f32 - self.pos.target.round()).rem_euclid(n);
        self.pos.to(self.pos.target.round() + if d > n / 2. { d - n } else { d });
    }
    fn at(&self, p: Point) -> Option<usize> {
        self.placed.iter().rev().find(|(_, q)| warp::inside(q, p)).map(|x| x.0)
    }
    fn choose(&mut self) -> Vec<Action> {
        self.done = true;
        self.selected().map(Action::FocusWindow).into_iter().collect()
    }

    /// Size of a card at the front: the window's own shape inside the box the style allows.
    fn card_size(w: &Win, room: Size) -> Size {
        let a = w.thumb.as_ref().map_or(1.6, |t| t.width() as f32 / t.height() as f32).clamp(0.6, 2.4);
        let k = (room.w / a).min(room.h);
        Size::new((k * a).max(8.), k.max(8.))
    }
}

/// Paints the flat picture of one window; perspective comes later.
fn render(card: &mut Card, size: Size, scale: f32, cx: &Cx) {
    let scale = scale.min(MAX_PX / size.w.max(size.h));
    let w = &card.win;
    let key = (scale.to_bits(), w.thumb.as_ref().map(|t| t.id()), size);
    if card.made == Some(key) {
        return;
    }
    card.made = Some(key);
    let t = cx.theme;
    let mut c = Canvas::new(size.w, size.h, scale);
    c.set_soft(cx.config.finish == Finish::Soft);
    let r = c.bounds();
    let radius = CORNER;
    match &w.thumb {
        Some(i) => {
            // Captured pictures can have holes; a card must be opaque.
            c.fill_rrect(r, radius, t.surface.alpha(1.));
            c.image_cover(i, r, radius, 1.);
        }
        None => {
            let plate = if t.light { Color::hex(0xf4efe6) } else { Color::hex(0x24211e).mix(t.surface.alpha(1.), 0.35) };
            c.fill_rrect(r, radius, plate);
            c.fill_rrect(rect(0., 0., r.w, 34.), Radii(radius, radius, 0., 0.), t.text.fade(0.06));
            app_icon(&mut c, w.icon.as_ref(), &w.title, rect(12., 9., 16., 16.));
            c.text_mid(&w.title, rect(36., 0., r.w - 52., 34.), &TextStyle::new(12.5, t.text_dim.alpha(0.85)).medium());
            let e = (size.h * 0.3).min(112.);
            app_icon(&mut c, w.icon.as_ref(), &w.title, rect(0., 34., r.w, r.h - 34.).centered(e, e));
        }
    }
    c.stroke_rrect(r, radius, 1., if t.light { Color::black(0.14) } else { Color::white(0.16) });
    // Far cards sample a smaller copy, otherwise text in them shimmers as the ring turns.
    let mut mips = vec![c.to_image()];
    while let Some(m) = mips.last().filter(|m| m.width().min(m.height()) > 60 && mips.len() < 5).and_then(half) {
        mips.push(m);
    }
    card.mips = mips;
}
/// Half-size copy by averaging 2x2 blocks.
fn half(i: &Image) -> Option<Image> {
    let (w, h) = (i.width() as usize, i.height() as usize);
    let (nw, nh) = (w / 2, h / 2);
    let d = i.data();
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        let (a, b) = (&d[y * 2 * w * 4..], &d[(y * 2 + 1) * w * 4..]);
        for x in 0..nw {
            for c in 0..4 {
                let o = x * 8 + c;
                out.push(((a[o] as u32 + a[o + 4] as u32 + b[o] as u32 + b[o + 4] as u32 + 2) / 4) as u8);
            }
        }
    }
    Image::from_premul(nw as u32, nh as u32, out)
}

impl Scene for AltTab {
    fn window(&self, cx: &Cx) -> Size {
        cx.monitor
    }
    fn hit(&self, _p: Point, _cx: &Cx) -> bool {
        true
    }
    fn event(&mut self, e: &Event, _cx: &Cx) -> Vec<Action> {
        match e {
            Event::Key(k, m) => match k {
                Key::Tab => self.step(if m.shift { -1 } else { 1 }),
                Key::Right | Key::Down => self.step(1),
                Key::Left | Key::Up => self.step(-1),
                Key::Home if !self.cards.is_empty() => self.go_to(0),
                Key::End if !self.cards.is_empty() => self.go_to(self.cards.len() - 1),
                Key::Delete => return self.selected().map(Action::CloseWindow).into_iter().collect(),
                Key::Enter => return self.choose(),
                Key::Escape => self.cancelled = true,
                _ => {}
            },
            Event::Wheel(_, d) => {
                self.wheel += d;
                while self.wheel.abs() >= 1. {
                    let s = self.wheel.signum();
                    self.wheel -= s;
                    self.step(-s as i32);
                }
            }
            Event::Down(p, _) => self.down = Some(self.at(*p).map_or(0, |i| self.cards[i].win.hwnd)),
            Event::Up(p, b) => {
                let Some(was) = self.down.take() else { return vec![] };
                let at = self.at(*p);
                if at.map_or(0, |i| self.cards[i].win.hwnd) != was {
                    return vec![];
                }
                match (at, b) {
                    (Some(i), Button::Left) => {
                        self.go_to(i);
                        return self.choose();
                    }
                    (Some(_), Button::Middle) => return vec![Action::CloseWindow(was)],
                    (None, Button::Left) => self.cancelled = true,
                    _ => {}
                }
            }
            _ => {}
        }
        vec![]
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        // Pictures arrive while the switcher is already up.
        for c in &mut self.cards {
            if let Some(w) = cx.state.windows.iter().find(|w| w.hwnd == c.win.hwnd) {
                if w.thumb.is_some() {
                    c.win.thumb = w.thumb.clone();
                }
                if w.icon.is_some() {
                    c.win.icon = w.icon.clone();
                }
            }
        }
        let n = self.cards.len() as f32;
        if self.pos.settled() && n > 0. && self.pos.target.abs() > n * 4. {
            // Keep the unbounded position small after many turns.
            let v = self.pos.target.rem_euclid(n);
            self.pos.jump(v);
        }
        if step(&mut self.pos, dt, cx) | step(&mut self.intro, dt, cx) { Redraw::Now } else { Redraw::Idle }
    }
    fn draw(&mut self, c: &mut Canvas, cx: &Cx) {
        let t = cx.theme;
        let k = self.intro.value.clamp(0., 1.);
        // Straight into the buffer: the whole monitor is one flat colour.
        let dim = if t.light { Color::hex(0xe9ebf0).alpha(0.78 * k) } else { t.surface.mix(Color::BLACK, 0.4).alpha(0.74 * k) };
        let px = [dim.r, dim.g, dim.b, 1.].map(|v| (v * dim.a * 255.).round() as u8);
        c.pixels_mut().chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&px));
        self.placed.clear();
        let m = c.size();
        let Some(sel) = self.index() else {
            c.text_mid("No open windows", c.bounds(), &TextStyle::new(24., t.text_dim).label().center());
            return;
        };
        let style = cx.config.alt_tab.style;
        let room = pose::room(style, m);
        let mut list: Vec<(usize, Pose)> = pose::poses(style, self.cards.len(), self.pos.value, room, m);
        list.sort_by(|a, b| b.1.z.total_cmp(&a.1.z));
        // Far to near; what nearer cards cover is not worth drawing.
        let mut todo = vec![];
        for (i, p) in list {
            let card = &self.cards[i];
            let size = AltTab::card_size(&card.win, room);
            let q = p.quad(size, m, lerp(0.92, 1., k));
            let alpha = p.alpha * k;
            if alpha < 0.01 || q.iter().all(|p| p.x < 0.) || q.iter().all(|p| p.x > m.w) {
                continue;
            }
            todo.push((i, q, size, p.shade, alpha));
        }
        for n in 0..todo.len() {
            let (i, q, size, shade, alpha) = todo[n];
            let hidden: Vec<_> = todo[n + 1..].iter().filter(|f| f.4 > 0.999).map(|f| warp::core(&f.1, (CORNER / f.2.w, CORNER / f.2.h))).collect();
            let card = &mut self.cards[i];
            render(card, size, c.scale(), cx);
            let wide = ((q[1].x - q[0].x).hypot(q[1].y - q[0].y) * c.scale()).max(1.);
            let mip = card.mips.iter().rposition(|i| i.width() as f32 >= wide * 0.95).unwrap_or(0);
            if let Some(img) = card.mips.get(mip) {
                warp::blit(c, img, &q, shade, alpha, &hidden);
            }
            if alpha > 0.5 {
                self.placed.push((i, q));
            }
        }
        // Name of the chosen window.
        c.fade(k);
        let w = &self.cards[sel].win;
        let title = if w.title.trim().is_empty() { "Untitled window" } else { &w.title };
        let st = TextStyle::new(23., t.text).display();
        let tw = measure(title, &st).min(m.w * 0.6).ceil();
        let count = format!("{} of {}", sel + 1, self.cards.len());
        let cs = TextStyle::new(15., t.text_dim).label();
        let cw = measure(&count, &cs).ceil();
        let total = 28. + 10. + tw + 14. + cw;
        let y = m.h * 0.87;
        let x = (m.w - total) / 2.;
        let bar = rect(x - 18., y - 24., total + 36., 48.);
        let round = if c.soft() { bar.h / 2. } else { 7. };
        let shape = Path::rrect(bar, round);
        ring_shadow(c, bar, round, 0.7);
        c.fill_path(&shape, t.surface.alpha(if t.light { 0.96 } else { 0.9 }));
        c.stroke_rrect(bar, round, 1., t.border);
        if !c.soft() {
            c.fill_rect(rect(bar.x + 18., bar.bottom() - 2.5, 26., 2.5), t.accent);
        }
        app_icon(c, w.icon.as_ref(), title, rect(x, y - 13., 26., 26.));
        c.text_mid(title, rect(x + 38., bar.y, tw + 1., bar.h), &st);
        c.text_mid(&count, rect(x + 38. + tw + 14., bar.y, cw + 2., bar.h), &cs);
    }
    fn cursor(&self, p: Point, _cx: &Cx) -> Cursor {
        if self.at(p).is_some() { Cursor::Hand } else { Cursor::Arrow }
    }
    fn wants_keyboard(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::test::Env;

    fn env(style: AltTabStyle) -> Env {
        let mut e = Env::default();
        e.config.alt_tab.style = style;
        e.monitor = Size::new(960., 540.);
        e
    }
    #[test]
    fn steps_wrap_and_start_on_the_second() {
        let e = env(AltTabStyle::Ring);
        let mut a = AltTab::new(e.state.windows.clone());
        assert_eq!(a.selected(), Some(2));
        a.step(-1);
        a.step(-1);
        assert_eq!(a.selected(), Some(5));
        e.key(&mut a, Key::Tab);
        assert_eq!(a.selected(), Some(1));
        a.event(&Event::Wheel(pt(0., 0.), -1.), &e.cx());
        assert_eq!(a.selected(), Some(2));
        assert_eq!(e.key(&mut a, Key::Delete), vec![Action::CloseWindow(2)]);
        a.remove(2);
        assert_eq!(a.selected(), Some(3));
        assert_eq!(e.settle(&mut a), Redraw::Idle);
        assert!(!a.cancelled());
        assert!(e.key(&mut a, Key::Escape).is_empty() && a.cancelled());
    }
    #[test]
    fn a_click_picks_the_card_under_the_pointer() {
        for style in AltTabStyle::ALL {
            let e = env(*style);
            let mut a = AltTab::new(e.state.windows.clone());
            e.settle(&mut a);
            e.draw(&mut a);
            let (_, q) = *a.placed.iter().find(|p| p.0 == 1).unwrap();
            let mid = pt((q[0].x + q[2].x) / 2., (q[0].y + q[2].y) / 2.);
            assert_eq!(e.click(&mut a, mid, Button::Left), vec![Action::FocusWindow(2)], "{style:?}");
            assert!(a.chosen());
            let mut a = AltTab::new(e.state.windows.clone());
            assert!(e.click(&mut a, pt(1., 1.), Button::Left).is_empty() && a.cancelled());
        }
    }
    #[test]
    fn any_number_of_windows_is_fine() {
        for style in AltTabStyle::ALL {
            for n in [0usize, 1, 2, 3, 45] {
                let e = env(*style);
                let mut a = AltTab::new((0..n).map(|i| Win { hwnd: i as isize + 1, ..Default::default() }).collect());
                a.step(1);
                a.step(-3);
                a.update(0.05, &e.cx());
                e.draw(&mut a);
                a.remove(1);
                e.settle(&mut a);
                e.draw(&mut a);
                assert_eq!(a.selected().is_some(), n > 1);
            }
        }
    }
}
