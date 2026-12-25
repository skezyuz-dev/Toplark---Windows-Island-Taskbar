//! The ledge: closed pill, banners, the opened card with its tabs, and the in-game strip.
//!
//! One silhouette (`shape::Morph`) chases whatever the current `Face` asks for, and the faces
//! cross-fade inside it, so everything flows into everything else.
mod banner;
mod card;
mod closed;
mod input;
mod paint;
mod shape;
mod strip;
mod tabs;
#[cfg(test)]
mod tests;
mod view;

use banner::Banner;
use closed::{Now, Pill};
use toplark_gfx::*;
use toplark_model::*;
use shape::{Frame, Morph, Place};
use std::cell::Cell;
use std::time::{Duration, Instant};
use tabs::{Geo, Tabs, W};
use view::{Hit, Out, Touch, Ui, What};

/// What fills the silhouette.
#[derive(Clone, PartialEq, Debug)]
enum Face {
    Hidden,
    Pill(Pill),
    Banner(Banner),
    Strip,
    Drop,
    Card,
}

/// Grace period before an abandoned card closes.
const LEAVE: f32 = 0.35;
/// How long a card opened by hotkey waits for someone to touch it.
const LINGER: f32 = 6.;
/// How long a new song's title stays on the closed ledge.
const REVEAL: f32 = 3.2;

pub struct Ledge {
    face: Face,
    prev: Option<Face>,
    /// Cross-fade from `prev` to `face`, 0..=1.
    swap: f32,
    morph: Morph,
    win: Size,
    open: bool,
    /// Opened by hotkey or by the app, waiting for its first `update`.
    asked: Option<Tab>,
    linger: f32,
    held: bool,
    pinned: bool,
    /// The list of all tabs stands in for the open one.
    index: bool,
    inside: bool,
    /// Off after a deliberate close, until the pointer has left.
    armed: bool,
    hover: f32,
    away: f32,
    /// Files being dragged over: how many, and where.
    dropping: Option<(usize, Point)>,
    tab: Tab,
    from_tab: Option<Tab>,
    slide: Spring,
    dot: Spring,
    tabs: Tabs,
    touch: Touch,
    hits: Vec<Hit>,
    decor: toplark_ui::Particles,
    bars: [f32; 5],
    level: Spring,
    song: Option<String>,
    /// Last status of each Claude Code session, to notice when one changes.
    claude: Option<Vec<(String, AgentStatus)>>,
    /// Our own banner about that, and how many seconds it still shows.
    notice: Option<(Banner, f32)>,
    reveal: f32,
    time: f32,
    moving: Cell<bool>,
    rested: bool,
    closed_at: Option<Instant>,
}
impl Default for Ledge {
    fn default() -> Self {
        let f = Frame { w: 132., h: closed::HEIGHT, radius: 17., flare: 11., off: 0. };
        Ledge {
            face: Face::Hidden,
            prev: None,
            swap: 1.,
            morph: Morph::new(Frame { off: -closed::HEIGHT - 8., ..f }),
            win: f.window(Place { side: LedgeSide::Top, shape: Shape::Edge, k: 1. }),
            open: false,
            asked: None,
            linger: 0.,
            held: false,
            pinned: false,
            index: false,
            inside: false,
            armed: true,
            hover: 0.,
            away: 0.,
            dropping: None,
            tab: Tab::Music,
            from_tab: None,
            slide: Spring::new(1., SpringCfg { stiffness: 260., damping: 30. }),
            dot: Spring::new(0., SpringCfg::SNAPPY),
            tabs: Tabs::default(),
            touch: Touch::default(),
            hits: vec![],
            decor: Default::default(),
            bars: [0.; 5],
            level: Spring::new(0., SpringCfg::SNAPPY),
            song: None,
            claude: None,
            notice: None,
            reveal: 0.,
            time: 0.,
            moving: Cell::new(false),
            rested: false,
            closed_at: None,
        }
    }
}

fn place(cx: &Cx) -> Place {
    let i = &cx.config.ledge;
    Place { side: i.side, shape: i.shape, k: i.size.clamp(0.6, 1.8) }
}

impl Ledge {
    pub fn new() -> Self {
        Self::default()
    }
    /// Opens on `tab` and waits there for the user, typing-ready where that makes sense.
    pub fn open(&mut self, tab: Tab) {
        self.asked = Some(tab);
    }
    pub fn close(&mut self) {
        self.asked = None;
        self.shut();
    }
    pub fn is_open(&self) -> bool {
        self.open || self.asked.is_some()
    }
    /// Stay open while the pointer is elsewhere.
    pub fn hold(&mut self, on: bool) {
        self.held = on;
    }

    fn shut(&mut self) {
        if self.open {
            self.closed_at = Some(Instant::now());
            self.tabs.get(self.tab).blur();
        }
        self.open = false;
        self.pinned = false;
        self.index = false;
        self.armed = !self.inside;
        self.hover = 0.;
        self.touch.clear();
    }
    fn start(&mut self, cx: &Cx) {
        let list = card::visible(cx);
        // Open where something is waiting; otherwise where the user left off a moment ago.
        let pill = Pill::of(cx, false);
        let waiting = [Some(pill.main), pill.also].into_iter().flatten().find_map(|n| match n {
            Now::Agent if closed::claude_asks(cx.state) && list.contains(&Tab::Claude) => Some(Tab::Claude),
            Now::Agent => Some(Tab::Agents),
            Now::Call => Some(Tab::Call),
            Now::Reminder => Some(Tab::Reminders),
            _ => None,
        });
        let recent = self.closed_at.is_some_and(|t| t.elapsed().as_secs() < 60);
        let tab = match waiting.filter(|t| list.contains(t)) {
            Some(t) if !recent => t,
            _ if !recent && closed::music_shown(cx.state) && list.contains(&Tab::Music) => Tab::Music,
            _ if list.contains(&self.tab) => self.tab,
            _ => list[0],
        };
        self.open_on(tab, false, cx);
    }
    fn open_on(&mut self, tab: Tab, keys: bool, cx: &Cx) {
        self.index = false;
        if self.open {
            self.go(tab, cx);
        } else {
            self.tab = tab;
            self.from_tab = None;
            self.slide.jump(1.);
        }
        self.tabs.get(tab).shown(keys, cx);
        self.dot.jump(self.dot.target);
        self.linger = if keys { LINGER } else { 0. };
        self.open = true;
        self.away = 0.;
        self.reveal = 0.;
        self.touch.rest = 0.;
    }
    /// The user chose `tab`, from the dial or from the list.
    fn pick(&mut self, tab: Tab, cx: &Cx) {
        self.index = false;
        self.go(tab, cx);
    }
    fn go(&mut self, tab: Tab, cx: &Cx) {
        if tab == self.tab {
            return;
        }
        self.tabs.get(self.tab).blur();
        self.from_tab = Some(self.tab);
        self.tab = tab;
        self.slide.jump(0.);
        self.slide.to(1.);
        self.tabs.get(tab).shown(false, cx);
        self.touch.hover = None;
    }
    fn typing(&self) -> bool {
        self.open && self.tabs.peek(self.tab).typing()
    }
    /// Something other than the pointer keeps the card open.
    fn kept(&self) -> bool {
        self.held || self.pinned || self.touch.busy() || self.linger > 0. || self.typing()
    }

    /// Raises a banner when a Claude Code session starts waiting for the user or finishes.
    fn watch_claude(&mut self, cx: &Cx) {
        let now = &cx.state.claude.sessions;
        let known = |a: &Agent| self.claude.as_ref().map(|k| k.iter().find(|x| x.0 == a.id).map(|x| x.1));
        let mut notice = None;
        for a in now.iter().map(|s| &s.agent) {
            // Nothing is news on the first look after starting up.
            let Some(before) = known(a) else { break };
            let done = a.status == AgentStatus::Done && before == Some(AgentStatus::Working);
            let asks = a.status == AgentStatus::NeedsYou && before != Some(AgentStatus::NeedsYou);
            if asks || (done && notice.is_none()) {
                let b = Banner::Claude { title: a.title.clone(), detail: a.detail.clone(), project: a.project.clone(), done };
                notice = Some((b, if done { 3.5 } else { 7. }));
            }
        }
        if notice.is_some() && !self.open {
            self.notice = notice;
        }
        let same = self.claude.as_ref().is_some_and(|k| k.len() == now.len() && k.iter().zip(now).all(|(k, s)| k.0 == s.agent.id && k.1 == s.agent.status));
        if !same {
            self.claude = Some(now.iter().map(|s| (s.agent.id.clone(), s.agent.status)).collect());
        }
    }

    fn wanted(&self, cx: &Cx) -> Face {
        let s = cx.state;
        if self.dropping.is_some() {
            return Face::Drop;
        }
        if self.open {
            return Face::Card;
        }
        if !cx.config.ledge.enabled {
            return Face::Hidden;
        }
        if let Some(b) = Banner::of(s) {
            return Face::Banner(b);
        }
        if let Some((b, _)) = &self.notice {
            return Face::Banner(b.clone());
        }
        if s.fullscreen {
            match (cx.config.games.mode, &s.game) {
                (InGames::Strip, Some(_)) => return Face::Strip,
                (InGames::Stay, Some(_)) => {}
                _ => return Face::Hidden,
            }
        }
        let peek = self.reveal > 0. || (self.inside && cx.config.ledge.open_on_click);
        Face::Pill(Pill::of(cx, peek))
    }
    /// Size and outline the current face wants.
    fn target(&self, cx: &Cx) -> Frame {
        let p = place(cx);
        let (attached, side) = (p.shape == Shape::Edge, p.side != LedgeSide::Top);
        let gap = if attached { 0. } else { 8. };
        let mk = |s: Size, radius: f32, flare: f32| Frame { w: s.w, h: s.h, radius, flare, off: gap };
        let corner = if attached { 17. } else { 9. };
        match &self.face {
            Face::Hidden => {
                let s = Pill::of(cx, false).size(cx, side);
                let away = if side { s.w } else { s.h };
                Frame { off: -away - 8., ..mk(s, corner, 11.) }
            }
            Face::Pill(pill) => {
                let s = pill.size(cx, side);
                let f = mk(s, corner, 11.);
                let depth = if side { s.w } else { s.h };
                // Tucked to a thin lip over maximised windows until the pointer finds it.
                let tuck = cx.config.ledge.hide_over_maximized && cx.state.maximized && !self.inside && !pill.wide;
                if tuck { Frame { off: 3. - depth, ..f } } else { f }
            }
            Face::Banner(b) => {
                let s = b.size();
                mk(s, if attached { 18_f32.min(s.h * 0.42) } else { 12. }, 12.)
            }
            Face::Strip => {
                let s = strip::size(cx, side);
                mk(s, if attached { 13. } else { 7. }, 9.)
            }
            Face::Drop => mk(card::DROP, 20., 14.),
            Face::Card => mk(Size::new(W, self.card_h(cx)), 20., 14.),
        }
    }
    fn card_h(&self, cx: &Cx) -> f32 {
        let ring = if banner::ringing(cx.state).is_some() { card::RING } else { 0. };
        let inner = if self.index { card::index_h(card::visible(cx).len()) } else { self.tabs.peek(self.tab).height(cx) };
        inner + ring + tabs::DIAL
    }
    /// Where content of size `s` starts inside the body (both unscaled). Content sticks to the
    /// edge it came from, so the growing body uncovers it instead of dragging it along.
    fn inset(&self, s: Size, cx: &Cx) -> Point {
        let f = self.morph.now();
        match place(cx).side {
            LedgeSide::Top => pt((f.w - s.w) / 2., 0.),
            LedgeSide::Left => pt((f.w - s.w).min(0.), (f.h - s.h) / 2.),
            LedgeSide::Right => pt((f.w - s.w).max(0.), (f.h - s.h) / 2.),
        }
    }
    fn size_of(&self, face: &Face, cx: &Cx) -> Size {
        let side = place(cx).side != LedgeSide::Top;
        match face {
            Face::Hidden => Size::default(),
            Face::Pill(p) => p.size(cx, side),
            Face::Banner(b) => b.size(),
            Face::Strip => strip::size(cx, side),
            Face::Drop => card::DROP,
            Face::Card => Size::new(W, self.card_h(cx)),
        }
    }
    /// Window point to the current face's own coordinates.
    fn local(&self, p: Point, cx: &Cx) -> Point {
        let pl = place(cx);
        let b = self.morph.now().body(pl, self.win);
        let o = self.inset(self.size_of(&self.face, cx), cx);
        pt((p.x - b.x) / pl.k - o.x, (p.y - b.y) / pl.k - o.y)
    }
    fn geo(&self, cx: &Cx) -> Geo {
        let pl = place(cx);
        let b = self.morph.now().body(pl, self.win);
        let (m, w) = (cx.monitor, self.win);
        let origin = match pl.side {
            LedgeSide::Top => pt((m.w - w.w) / 2. + b.x, b.y),
            LedgeSide::Left => pt(b.x, (m.h - w.h) / 2. + b.y),
            LedgeSide::Right => pt(m.w - w.w + b.x, (m.h - w.h) / 2. + b.y),
        };
        Geo { bottom: b.h / pl.k, origin, k: pl.k }
    }
}

impl Scene for Ledge {
    fn window(&self, _cx: &Cx) -> Size {
        self.win
    }
    fn hit(&self, p: Point, cx: &Cx) -> bool {
        if self.face == Face::Hidden {
            return false;
        }
        let (pl, f) = (place(cx), self.morph.now());
        if f.contains(pl, self.win, p) {
            return true;
        }
        // The sliver between a floating card and the screen edge belongs to the card.
        let b = f.body(pl, self.win);
        self.open
            && match pl.side {
                LedgeSide::Top => p.y >= 0. && p.y <= b.y + 1. && p.x > b.x && p.x < b.right(),
                LedgeSide::Left => p.x >= 0. && p.x <= b.x + 1. && p.y > b.y && p.y < b.bottom(),
                LedgeSide::Right => p.x >= b.right() - 1. && p.y > b.y && p.y < b.bottom(),
            }
    }
    fn event(&mut self, e: &Event, cx: &Cx) -> Vec<Action> {
        let mut out = Out::default();
        self.rested = false;
        match e {
            Event::Move(p) | Event::Down(p, _) => self.pointer(*p, cx),
            Event::Leave => {
                self.inside = false;
                self.armed = true;
                self.hover = 0.;
                if !self.touch.busy() {
                    self.touch.clear();
                }
            }
            Event::DragOver(p, n) => {
                self.dropping = Some((*n, *p));
                return vec![];
            }
            Event::DragLeave => {
                self.dropping = None;
                return vec![];
            }
            Event::Drop(p, files) => {
                let phone = self.face == Face::Drop && card::to_phone(self.local(*p, cx));
                self.dropping = None;
                if !files.is_empty() {
                    out.push(Action::ShelfAdd(files.clone()));
                    if phone && cx.state.share.is_none() {
                        out.push(Action::ShareStart);
                    }
                    self.asked = Some(Tab::Shelf);
                }
                return out.actions;
            }
            Event::Blur => {
                if self.open {
                    self.tabs.get(self.tab).key(e, cx, &mut out);
                    self.tabs.get(self.tab).blur();
                    self.linger = 0.;
                }
                return out.actions;
            }
            _ => {}
        }
        match &self.face {
            // The card may still be on its way in or out; `open` is what counts.
            _ if self.open => self.on_card(e, cx, &mut out),
            Face::Banner(_) => self.on_banner(e, cx, &mut out),
            Face::Pill(_) => self.on_pill(e, cx, &mut out),
            // Only a click opens the card in a game: the pointer passes the top edge all the time.
            Face::Strip => {
                if let Event::Down(_, Button::Left) = e {
                    self.start(cx);
                }
            }
            _ => {}
        }
        out.actions
    }

    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        let real = if dt.is_finite() { dt.clamp(0., 0.1) } else { 0. };
        let motion = cx.config.motion.clamp(0., 4.);
        let still = motion <= 0.;
        // After a pause the first frame would otherwise jump.
        let dt = real.min(1. / 30.) * motion;
        let mut next = Redraw::Idle;
        let soon = |s: f32| Redraw::In(Duration::from_secs_f32(s.clamp(0.004, 0.1)));
        self.time = (self.time + dt) % 36_000.;

        // Opening and closing.
        if let Some(t) = self.asked.take() {
            self.open_on(t, true, cx);
        }
        if self.open {
            if self.linger > 0. && !(self.typing() || self.held || self.pinned) {
                self.linger -= real;
                next = next.min(soon(self.linger));
            }
            if !self.inside && !self.kept() && self.dropping.is_none() {
                self.away += real;
                if self.away >= LEAVE {
                    self.shut();
                } else {
                    next = next.min(soon(LEAVE - self.away));
                }
            }
        } else if self.inside && self.armed && !cx.config.ledge.open_on_click && matches!(self.face, Face::Pill(_)) {
            self.hover += real;
            if self.hover >= cx.config.ledge.open_delay {
                self.start(cx);
            } else {
                next = next.min(soon(cx.config.ledge.open_delay - self.hover));
            }
        }

        // A new song shows its title for a moment.
        let song = cx.state.media.as_ref().map(|m| m.title.clone());
        if song != self.song {
            if self.song.is_some() && song.as_ref().is_some_and(|s| !s.is_empty()) && !self.open {
                self.reveal = REVEAL;
            }
            self.song = song;
        }
        if self.reveal > 0. {
            self.reveal -= real;
            next = next.min(soon(self.reveal));
        }

        self.watch_claude(cx);
        if let Some((_, left)) = &mut self.notice {
            // It waits while the pointer rests on it.
            if !self.inside {
                *left -= real;
            }
            next = next.min(soon(*left));
            if *left <= 0. || self.open {
                self.notice = None;
            }
        }

        // Face.
        let face = self.wanted(cx);
        if face != self.face {
            let same = matches!((&self.face, &face), (Face::Banner(a), Face::Banner(b)) if a.same_kind(b))
                || matches!((&self.face, &face), (Face::Pill(a), Face::Pill(b)) if a.main == b.main && a.also == b.also);
            let old = std::mem::replace(&mut self.face, face);
            if !same {
                if !self.open {
                    self.hits.clear();
                    self.touch.clear();
                }
                self.prev = Some(old);
                self.swap = 0.;
                if let Face::Banner(b) = &self.face {
                    self.level.jump(b.level().unwrap_or(0.));
                }
            }
        }
        if let Face::Banner(b) = &self.face {
            self.level.to(b.level().unwrap_or(0.));
        }
        if self.prev.is_some() {
            self.swap += dt / 0.24;
            if self.swap >= 1. || still {
                self.swap = 1.;
                self.prev = None;
            }
            next = Redraw::Now;
        }

        // Outline.
        let cfg = if self.open || self.face == Face::Drop { SpringCfg::LEDGE } else { SpringCfg { stiffness: 300., damping: 32. } };
        self.morph.to(self.target(cx), cfg);
        if let Some(i) = card::visible(cx).iter().position(|t| *t == self.tab) {
            self.dot.to(i as f32);
        }
        if still {
            self.morph.finish();
            for s in [&mut self.slide, &mut self.dot, &mut self.level] {
                s.jump(s.target);
            }
        }
        let shaped = self.morph.step(dt);
        if shaped | self.slide.step(dt) | self.dot.step(dt) | self.level.step(dt) {
            next = Redraw::Now;
        } else {
            self.from_tab = None;
        }
        // Grow the window at once, shrink it only when everything has come to rest.
        let pl = place(cx);
        let want = self.morph.target().window(pl);
        self.win = if shaped { Size::new(self.win.w.max(want.w), self.win.h.max(want.h)) } else { want };
        if self.face == Face::Hidden && !shaped {
            self.win = Size::new(1., 1.);
        }

        // Contents.
        if self.open {
            self.touch.retarget(&self.hits);
        }
        if self.touch.step(real) {
            next = Redraw::Now;
        }
        let ambient = Redraw::In(Duration::from_millis(33));
        match &self.face {
            Face::Card => {
                next = next.min(self.tabs.get(self.tab).update(if still { 1. } else { dt }, cx));
                if self.touch.hover.is_some() && self.touch.rest < 0.75 {
                    next = next.min(ambient);
                }
                if !still && self.decor.update(dt, cx.theme) {
                    next = next.min(ambient);
                }
            }
            Face::Pill(p) => {
                if p.main == Now::Music {
                    let want = closed::bar_targets(cx.state, cx.config.ledge.live_visualizer, self.time);
                    let mut moved = false;
                    for (b, w) in self.bars.iter_mut().zip(want) {
                        // Quick up, slower down, like a level meter.
                        let k = 1. - (-real * if w > *b { 30. } else { 11. }).exp();
                        moved |= (w - *b).abs() > 0.004;
                        *b = if still || (w - *b).abs() < 0.002 { w } else { *b + (w - *b) * k };
                    }
                    let playing = cx.state.media.as_ref().is_some_and(|m| m.playing);
                    if !still && (moved || playing) {
                        next = next.min(ambient);
                    }
                }
                if p.main == Now::Claude && !still {
                    // Its shimmer is slow, so half the frames do.
                    next = next.min(Redraw::In(Duration::from_millis(66)));
                }
                if let Some(s) = p.next_change(cx) {
                    next = next.min(Redraw::In(Duration::from_secs_f32(s)));
                }
            }
            Face::Strip if cx.config.games.show_clock => next = next.min(Redraw::In(Duration::from_secs(20))),
            _ => {}
        }
        // Whatever drew itself moving last time wants another frame. What a state change set in
        // motion is only known after drawing it, hence one extra frame after waking up.
        let flagged = self.moving.replace(false) && !still;
        let drawn = matches!(self.face, Face::Card | Face::Banner(_) | Face::Drop);
        if drawn && (flagged || !self.rested) {
            next = next.min(ambient);
        }
        self.rested = !matches!(next, Redraw::Idle) && !matches!(next, Redraw::In(d) if d > Duration::from_millis(150));
        next
    }

    fn draw(&mut self, c: &mut Canvas, cx: &Cx) {
        let (pl, f) = (place(cx), self.morph.now());
        self.hits.clear();
        let depth = if pl.side == LedgeSide::Top { f.h } else { f.w };
        if f.off + depth <= 0. {
            return;
        }
        let path = f.path(pl, self.win);
        let body = f.body(pl, self.win);
        let quiet = matches!(self.face, Face::Strip);
        if !quiet {
            shape::shadow(c, &path, cx.theme.light, if self.open { 1. } else { 0.7 });
        }
        toplark_ui::paint_surface(c, &path, cx);
        let accent = toplark_ui::accent(cx);
        let moving = self.prev.is_some() || self.morph.target() != f;
        let decor = self.open && cx.theme.decor != Decor::None;
        c.save();
        if moving || decor {
            c.clip_path(&path);
        }
        if decor {
            c.scoped(|c| {
                c.fade(self.swap);
                self.decor.draw(c, body, cx.theme);
            });
            if !moving {
                // Only the particles needed it, and text is faster without.
                c.restore();
                c.save();
            }
        }
        c.translate(body.x, body.y);
        c.scale_about(pt(0., 0.), pl.k);
        if let Some(p) = self.prev.clone() {
            self.paint_face(c, &p, cx, accent, 1. - self.swap * 2.4, false);
        }
        let face = self.face.clone();
        let a = if self.prev.is_some() { ((self.swap - 0.2) / 0.6).clamp(0., 1.) } else { 1. };
        self.paint_face(c, &face, cx, accent, a, true);
        c.restore();
    }

    fn cursor(&self, p: Point, cx: &Cx) -> Cursor {
        if !matches!(self.face, Face::Card | Face::Banner(_)) {
            return Cursor::Arrow;
        }
        match view::at(&self.hits, self.local(p, cx)).map(|h| &h.what) {
            Some(What::Field) => Cursor::Text,
            Some(What::Block) | None => Cursor::Arrow,
            Some(_) => Cursor::Hand,
        }
    }
    fn wants_keyboard(&self) -> bool {
        self.typing()
    }
}

/// Rectangle of a control in window coordinates, for tests.
#[cfg(test)]
impl Ledge {
    fn find(&self, id: view::Id, cx: &Cx) -> Option<Rect> {
        let k = place(cx).k;
        let b = self.morph.now().body(place(cx), self.win);
        let o = self.inset(self.size_of(&self.face, cx), cx);
        let r = self.hits.iter().rev().find(|h| h.id == id)?.r;
        Some(rect(b.x + (r.x + o.x) * k, b.y + (r.y + o.y) * k, r.w * k, r.h * k))
    }
}
