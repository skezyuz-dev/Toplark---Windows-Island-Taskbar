//! Behaviour through the public `Scene` calls: events in, actions and redraw requests out.
use crate::view::Id;
use crate::*;
use toplark_model::demo;

struct Rig {
    i: Ledge,
    state: State,
    config: Config,
    theme: Theme,
    last: Redraw,
}
impl Rig {
    fn new(mut state: State, config: Config) -> Rig {
        state.timer.running = false;
        let mut r = Rig { i: Ledge::new(), state, config, theme: Theme::builtin("ink"), last: Redraw::Idle };
        r.run(90);
        r
    }
    fn demo() -> Rig {
        Rig::new(demo::state(), Config::default())
    }
    fn open(tab: Tab) -> Rig {
        let mut r = Rig::demo();
        r.show(tab);
        r
    }
    fn show(&mut self, tab: Tab) {
        self.i.hold(true);
        self.i.open(tab);
        self.run(120);
    }
    fn with<T>(&mut self, f: impl FnOnce(&mut Ledge, &Cx) -> T) -> T {
        let cx = Cx { state: &self.state, config: &self.config, theme: &self.theme, backdrop: None, backdrop_origin: pt(0., 0.), monitor: Size::new(1600., 900.) };
        f(&mut self.i, &cx)
    }
    /// Frames at 60 Hz, drawing each, as controls are found by drawing.
    fn run(&mut self, n: usize) {
        for _ in 0..n {
            self.last = self.with(|i, cx| {
                let r = i.update(1. / 60., cx);
                let w = i.window(cx);
                let mut c = Canvas::new(w.w, w.h, 0.5);
                i.draw(&mut c, cx);
                r
            });
        }
    }
    /// What the app is told once it has drawn the one extra frame that follows a wake-up. The app
    /// does not call again after `Idle`, which `run` cannot know.
    fn settled(&mut self) -> Redraw {
        if !rare(self.last) {
            self.run(1);
        }
        self.last
    }
    fn send(&mut self, e: Event) -> Vec<Action> {
        self.with(|i, cx| i.event(&e, cx))
    }
    fn at(&mut self, id: &'static str, n: u64) -> Point {
        self.with(|i, cx| i.find(Id(id, n), cx)).unwrap_or_else(|| panic!("no {id} {n}")).center()
    }
    fn click_at(&mut self, p: Point) -> Vec<Action> {
        let mut v = self.send(Event::Move(p));
        v.extend(self.send(Event::Down(p, Button::Left)));
        v.extend(self.send(Event::Up(p, Button::Left)));
        self.run(60);
        v
    }
    fn click(&mut self, id: &'static str, n: u64) -> Vec<Action> {
        let p = self.at(id, n);
        self.click_at(p)
    }
    fn type_in(&mut self, s: &str) -> Vec<Action> {
        self.send(Event::Text(s.into()));
        self.send(Event::Key(Key::Enter, Mods::default()))
    }
    fn top(&self) -> Point {
        pt(self.i.win.w / 2., 12.)
    }
}
fn quiet() -> State {
    State::default()
}
fn rare(r: Redraw) -> bool {
    !matches!(r, Redraw::Now) && !matches!(r, Redraw::In(d) if d < Duration::from_millis(900))
}

#[test]
fn hover_opens_and_leaving_closes() {
    let mut r = Rig::demo();
    let p = r.top();
    r.send(Event::Move(p));
    r.run(60);
    assert!(r.i.is_open());
    r.send(Event::Leave);
    r.run(90);
    assert!(!r.i.is_open());
}
#[test]
fn held_pinned_and_typing_keep_it_open() {
    let mut r = Rig::open(Tab::Music);
    r.send(Event::Leave);
    r.run(400);
    assert!(r.i.is_open(), "held");
    let mut r = Rig::demo();
    let p = r.top();
    r.send(Event::Move(p));
    r.run(90);
    r.click("pin", 0);
    r.send(Event::Leave);
    r.run(200);
    assert!(r.i.is_open(), "pinned");
    let mut r = Rig::demo();
    r.i.open(Tab::Clipboard);
    r.run(500);
    assert!(r.i.is_open() && r.i.wants_keyboard(), "typing");
    r.send(Event::Blur);
    r.run(90);
    assert!(!r.i.is_open() && !r.i.wants_keyboard());
}
#[test]
fn click_only_setting() {
    let mut c = Config::default();
    c.ledge.open_on_click = true;
    let mut r = Rig::new(demo::state(), c);
    let p = r.top();
    r.send(Event::Move(p));
    r.run(90);
    assert!(!r.i.is_open());
    r.click_at(p);
    assert!(r.i.is_open());
    r.send(Event::Key(Key::Escape, Mods::default()));
    r.run(60);
    assert!(!r.i.is_open(), "Escape closes, and the resting pointer does not reopen");
}
#[test]
fn tabs_by_click_and_wheel() {
    let mut r = Rig::open(Tab::Music);
    r.click("tab", 2);
    assert_eq!(r.i.tab, Tab::Widgets);
    let p = r.at("tab", 2);
    r.send(Event::Wheel(p, -1.));
    assert_eq!(r.i.tab, Tab::Reminders);
    r.send(Event::Wheel(p, 1.));
    assert_eq!(r.i.tab, Tab::Widgets);
}
#[test]
fn the_list_of_tabs_stands_in_for_the_open_one() {
    let mut r = Rig::open(Tab::Clipboard);
    r.click("index", 0);
    r.run(60);
    assert!(r.i.index && !r.i.wants_keyboard());
    let n = r.with(|_, cx| card::visible(cx)).len();
    r.click("tab", n as u64 - 1);
    assert!(!r.i.index && r.i.is_open());
    let last = r.with(|_, cx| card::visible(cx))[n - 1];
    assert_eq!(r.i.tab, last);
    r.click("index", 0);
    r.run(60);
    let p = r.at("pin", 0);
    r.send(Event::Wheel(p, 1.));
    assert!(r.i.index, "the wheel leaves the list alone");
    r.send(Event::Key(Key::Escape, Mods::default()));
    assert!(!r.i.index && r.i.is_open(), "Escape puts the list away first");
}
#[test]
fn the_outline_curves_into_the_edge() {
    let f = Frame { w: 100., h: 40., radius: 10., flare: 12., off: 0. };
    for &side in LedgeSide::ALL {
        let p = Place { side, shape: Shape::Edge, k: 1. };
        let f = if side == LedgeSide::Top { f } else { Frame { w: f.h, h: f.w, ..f } };
        let win = f.window(p);
        let b = f.body(p, win);
        // `u` along the edge, `v` away from it.
        let at = |u: f32, v: f32| match side {
            LedgeSide::Top => pt(b.x + u, b.y + v),
            LedgeSide::Left => pt(b.x + v, b.y + u),
            LedgeSide::Right => pt(b.right() - v, b.y + u),
        };
        assert!(f.contains(p, win, at(-6., 1.)), "{side:?} curve at the edge");
        assert!(!f.contains(p, win, at(-8., 25.)));
        assert!(!f.contains(p, win, at(2., 38.)), "{side:?} round corner");
        assert!(f.contains(p, win, at(50., 38.)));
    }
}
#[test]
fn hit_follows_the_outline() {
    let mut r = Rig::demo();
    let w = r.i.win;
    assert!(r.with(|i, cx| i.hit(pt(w.w / 2., 5.), cx)));
    assert!(!r.with(|i, cx| i.hit(pt(3., 5.), cx)), "transparent margin");
    assert!(!r.with(|i, cx| i.hit(pt(w.w / 2., w.h - 2.), cx)));
    // While growing, the window is already big but the outline is not.
    r.i.open(Tab::Music);
    r.run(2);
    let w = r.i.win;
    assert!(w.h > 190.);
    assert!(!r.with(|i, cx| i.hit(pt(w.w / 2., 185.), cx)));
}
#[test]
fn window_keeps_its_size_while_opening() {
    let mut r = Rig::demo();
    r.i.open(Tab::Music);
    let mut sizes = vec![];
    for _ in 0..90 {
        r.run(1);
        if sizes.last() != Some(&r.i.win) {
            sizes.push(r.i.win);
        }
    }
    assert!(sizes.len() <= 2, "{sizes:?}");
}
#[test]
fn quiet_ledge_sleeps() {
    let mut c = Config::default();
    c.ledge.show_clock_when_idle = false;
    let mut r = Rig::new(quiet(), c);
    assert_eq!(r.last, Redraw::Idle);
    for t in [Tab::Web, Tab::Shelf, Tab::Launcher, Tab::Notifications, Tab::Claude] {
        r.show(t);
        assert!(rare(r.settled()), "{t:?}: {:?}", r.last);
    }
    r.state.toast = Some(Toast { kind: ToastKind::Volume(0.4), title: String::new(), body: String::new(), icon: None, secs: 2. });
    r.i.hold(false);
    r.i.close();
    r.run(150);
    assert_eq!(r.settled(), Redraw::Idle, "a settled banner");
}
#[test]
fn no_motion_is_instant() {
    let mut r = Rig::new(quiet(), Config { motion: 0., ..Default::default() });
    r.i.open(Tab::Shelf);
    r.run(1);
    assert_eq!(r.i.morph.now(), r.i.morph.target());
    assert_eq!(r.i.swap, 1.);
}
#[test]
fn nothing_and_nonsense_do_not_panic() {
    let long_text = "wide \u{202e} 🙂 ".repeat(1000);
    let mut odd = demo::state();
    let m = odd.media.as_mut().unwrap();
    (m.title, m.duration, m.art) = (long_text.clone(), f64::NAN, None);
    odd.audio.volume = f32::NAN;
    odd.stats.cores = vec![f32::NAN; 300];
    odd.notifications[0].body = long_text.clone();
    odd.claude.sessions[0].agent.title = long_text;
    odd.claude.sessions[0].context = Some(f32::NAN);
    odd.claude.week = [0; 7];
    odd.deck.qr_size = 999;
    for state in [quiet(), odd] {
        for side in [LedgeSide::Top, LedgeSide::Left] {
            let mut c = Config::default();
            c.ledge.side = side;
            let mut r = Rig::new(state.clone(), c);
            for t in Tab::ALL {
                r.i.hold(true);
                r.i.open(*t);
                r.run(8);
                let p = pt(r.i.win.w / 2., r.i.win.h / 2.);
                for e in [Event::Move(p), Event::Down(p, Button::Left), Event::Up(p, Button::Left), Event::Wheel(p, -3.)] {
                    r.send(e);
                }
                r.run(4);
            }
        }
    }
    // No tabs chosen at all.
    let mut c = Config::default();
    c.ledge.tabs.clear();
    Rig::new(quiet(), c).show(Tab::Music);
}
#[test]
fn music_controls() {
    let mut r = Rig::open(Tab::Music);
    assert_eq!(r.click("play", 0), [Action::MediaPlayPause]);
    assert_eq!(r.click("next", 0), [Action::MediaNext]);
    let half = r.state.media.as_ref().unwrap().duration / 2.;
    assert!(matches!(r.click("seek", 0)[..], [Action::MediaSeek(s)] if (s - half).abs() < 2.));
    let v = r.click("volume", 0);
    assert!(v.iter().all(|a| matches!(a, Action::SetVolume(v) if (v - 0.5).abs() < 0.05)) && !v.is_empty(), "{v:?}");
    r.click("palette", 0);
    assert!(matches!(&r.click("look", 3)[..], [Action::SetConfig(c)] if c.theme == "paper"));
}
#[test]
fn closed_pill_shortcuts() {
    let mut r = Rig::demo();
    let p = r.top();
    assert_eq!(r.send(Event::Down(p, Button::Middle)), [Action::MediaPlayPause]);
    assert!(matches!(r.send(Event::Wheel(p, 1.))[..], [Action::SetVolume(v)] if v > r.state.audio.volume));
}
#[test]
fn clipboard_use_and_search() {
    let mut r = Rig::open(Tab::Clipboard);
    assert!(matches!(r.click("clip", 2)[..], [Action::UseClip { id: 2, .. }]));
    let mut r = Rig::open(Tab::Clipboard);
    let v = r.type_in("rust");
    assert!(matches!(v[..], [Action::UseClip { id: 2, .. }]), "{v:?}");
}
#[test]
fn text_entry_makes_actions() {
    let mut r = Rig::open(Tab::Reminders);
    r.click("field", 0);
    assert!(r.i.wants_keyboard());
    assert_eq!(r.type_in("tea in 4 min"), [Action::AddReminder("tea in 4 min".into())]);
    let mut r = Rig::open(Tab::Web);
    r.click("add", 0);
    let v = r.type_in("example.com");
    assert!(matches!(&v[..], [Action::SetConfig(c)] if c.sites.last().unwrap().url.contains("example.com")), "{v:?}");
}
#[test]
fn dropped_files_reach_the_shelf() {
    let mut r = Rig::demo();
    let p = r.top();
    r.send(Event::DragOver(p, 1));
    r.run(60);
    assert_eq!(r.i.face, Face::Drop);
    let f = vec![std::path::PathBuf::from("C:\\a.txt")];
    let left = pt(r.i.win.w / 2. - 90., 60.);
    assert_eq!(r.send(Event::Drop(left, f.clone())), [Action::ShelfAdd(f.clone())]);
    r.run(60);
    assert_eq!((r.i.open, r.i.tab), (true, Tab::Shelf));
    r.send(Event::DragOver(left, 1));
    r.run(60);
    let right = pt(r.i.win.w / 2. + 90., 60.);
    assert_eq!(r.send(Event::Drop(right, f.clone())), [Action::ShelfAdd(f), Action::ShareStart]);
}
#[test]
fn reminder_banner_buttons() {
    let mut r = Rig::demo();
    r.state.reminders[0].ringing = true;
    r.state.fullscreen = true;
    r.run(60);
    assert_eq!(r.click("snooze", 1), [Action::SnoozeReminder(1, 10)]);
    assert_eq!(r.click("done", 1), [Action::DoneReminder(1)]);
}
#[test]
fn ending_a_task_is_confirmed() {
    let mut r = Rig::open(Tab::Stats);
    let pid = r.state.stats.top[0].pid;
    let p = r.at("row", 0);
    r.send(Event::Move(p));
    r.run(30);
    assert!(r.click("end", pid as u64).is_empty());
    assert_eq!(r.click("kill", 0), [Action::EndProcess(pid)]);
}
#[test]
fn pulling_a_widget_off_adds_it() {
    let mut r = Rig::open(Tab::Widgets);
    let p = pt(r.i.win.w / 2. - 200., 60.);
    r.send(Event::Move(p));
    r.send(Event::Down(p, Button::Left));
    let mut v = vec![];
    for k in 1..12 {
        v.extend(r.send(Event::Move(pt(p.x, p.y + k as f32 * 30.))));
        r.run(1);
    }
    let [Action::AddWidget(c), Action::DragWidget(id)] = &v[..] else { panic!("{v:?}") };
    assert_eq!((c.kind, c.id), (r.config.ledge.widgets[0], *id));
}
#[test]
fn games_videos_and_maximised_windows() {
    let mut r = Rig::demo();
    r.state.fullscreen = true;
    r.run(90);
    assert_eq!(r.i.face, Face::Hidden, "video");
    assert_eq!(r.i.win, Size::new(1., 1.));
    r.state.game = Some(Game { fps: Some(120.), ..Default::default() });
    r.run(90);
    assert_eq!(r.i.face, Face::Strip);
    r.config.games.mode = InGames::Hide;
    r.run(90);
    assert_eq!(r.i.face, Face::Hidden);
    let mut r = Rig::demo();
    r.config.ledge.hide_over_maximized = true;
    r.state.maximized = true;
    r.run(90);
    let (x, f) = (r.i.win.w / 2., r.i.morph.now());
    assert!((f.off + f.h - 3.).abs() < 0.5, "a thin lip stays");
    r.send(Event::Move(pt(x, 1.)));
    r.run(120);
    assert!(r.i.morph.now().off >= 0.);
}
#[test]
fn claude_sessions() {
    let mut r = Rig::demo();
    assert!(!matches!(r.i.face, Face::Banner(_)), "nothing is news at startup");
    let n = r.state.claude.sessions.iter().position(|s| s.agent.status == AgentStatus::Working).unwrap();
    r.state.claude.sessions[n].agent.status = AgentStatus::Done;
    r.run(60);
    assert!(matches!(r.i.face, Face::Banner(Banner::Claude { done: true, .. })));
    r.run(300);
    assert!(matches!(r.i.face, Face::Pill(_)), "it goes away by itself");
    r.state.claude.sessions[n].agent.status = AgentStatus::NeedsYou;
    r.run(60);
    let p = r.top();
    r.click_at(p);
    assert_eq!((r.i.open, r.i.tab), (true, Tab::Claude));
    // Known process: a click shows its window. Unknown: not a control at all.
    r.i.hold(true);
    r.state.claude.sessions.iter_mut().for_each(|s| s.pid = None);
    r.state.claude.sessions[n].pid = Some(77);
    r.run(30);
    let found: Vec<u64> = (0..3).filter(|i| r.with(|s, cx| s.find(Id("session", *i), cx)).is_some()).collect();
    assert_eq!(found.len(), 1);
    assert_eq!(r.click("session", found[0]), [Action::FocusProcess(77)]);
    r.state.claude = Default::default();
    assert!(!r.with(|_, cx| card::visible(cx)).contains(&Tab::Claude));
}
