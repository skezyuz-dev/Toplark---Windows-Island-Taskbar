//! Contact sheets of the ledge in every state, and frame times.
//!
//! `cargo run -p toplark-ledge --example preview -- <folder> [themes] [scale] [name filter]`
//! `cargo run --release -p toplark-ledge --example preview -- time`
use toplark_gfx::*;
use toplark_ledge::Ledge;
use toplark_model::{demo, *};
use std::time::Instant;

struct Shot {
    name: String,
    state: State,
    config: Config,
    /// Opened on this tab.
    tab: Option<Tab>,
    /// Card points clicked after opening; negative x means hover only.
    clicks: Vec<Point>,
    drop: bool,
    /// Second state, applied after settling on the first.
    then: Option<State>,
}
fn shot(name: &str) -> Shot {
    let mut state = demo::state();
    // The demo has a focus timer running; most shots want a quiet PC.
    state.timer.running = false;
    // Its waiting session would show in every closed shot.
    state.claude.sessions.iter_mut().for_each(|s| s.agent.status = AgentStatus::Done);
    state.agents.iter_mut().for_each(|a| a.status = AgentStatus::Done);
    Shot { name: name.into(), state, config: Config::default(), tab: None, clicks: vec![], drop: false, then: None }
}
impl Shot {
    fn state(mut self, f: impl FnOnce(&mut State)) -> Self {
        f(&mut self.state);
        self
    }
    fn config(mut self, f: impl FnOnce(&mut Config)) -> Self {
        f(&mut self.config);
        self
    }
    fn tab(mut self, t: Tab) -> Self {
        self.tab = Some(t);
        self
    }
    fn click(mut self, x: f32, y: f32) -> Self {
        self.clicks.push(pt(x, y));
        self
    }
    fn toast(self, kind: ToastKind, title: &str, body: &str) -> Self {
        let (title, body) = (title.to_string(), body.to_string());
        self.state(|s| s.toast = Some(Toast { kind, title, body, icon: None, secs: 3. }))
    }
}

fn quiet(s: &mut State) {
    s.media = None;
    s.agents.clear();
    s.claude = Default::default();
    s.reminders.clear();
}

fn closed() -> Vec<Shot> {
    let now = chrono::Local::now();
    let call = |s: &mut State| s.call = Some(Call { app: "Chat".into(), since: Instant::now() - std::time::Duration::from_secs(754) });
    let mut v = vec![
        shot("idle clock").state(quiet),
        shot("idle bare").state(quiet).config(|c| c.ledge.show_clock_when_idle = false),
        shot("claude working").state(|s| {
            let claude = s.claude.clone();
            quiet(s);
            s.claude = claude;
            for x in &mut s.claude.sessions {
                x.agent.status = AgentStatus::Working;
            }
        }),
        shot("music"),
        shot("music, spectrum").state(|s| s.spectrum = (0..24).map(|i| 0.3 + 0.6 * (i as f32 * 0.9).sin().abs()).collect()),
        shot("music and timer").state(|s| s.timer.running = true),
        shot("call").state(quiet).state(call),
        shot("timer").state(quiet).state(|s| s.timer.running = true),
        shot("recording").state(quiet).state(|s| s.recording = Some(Recording { since: Instant::now() - std::time::Duration::from_secs(83), source: "Screen".into(), live: false })),
        shot("download").state(quiet).state(|s| s.downloads = vec![Download { name: "film.mp4".into(), done: 620, total: Some(1000), ..Default::default() }]),
        shot("agent needs you").state(|s| {
            let a = s.agents.clone();
            quiet(s);
            s.agents = a;
            s.agents[0].status = AgentStatus::NeedsYou;
        }),
        shot("reminder soon").state(quiet).state(|s| s.reminders = vec![Reminder { id: 9, text: "Take the bread out".into(), due: now + chrono::Duration::minutes(7), repeat: Repeat::Never, ringing: false }]),
        shot("music and call").state(call),
        shot("floating").config(|c| c.ledge.shape = Shape::Floating),
        shot("volume").toast(ToastKind::Volume(0.64), "", ""),
        shot("volume muted").state(|s| s.audio.muted = true).toast(ToastKind::Volume(0.), "", ""),
        shot("brightness").toast(ToastKind::Brightness(0.4), "", ""),
        shot("battery").toast(ToastKind::Battery(82, true), "Charging", ""),
        shot("battery low").toast(ToastKind::Battery(9, false), "Battery low", "Plug in soon"),
        shot("device").toast(ToastKind::Device, "Headphones", "Connected, 64%"),
        shot("mic").toast(ToastKind::Mic(true), "", ""),
        shot("mic on").toast(ToastKind::Mic(false), "", ""),
        shot("colour").toast(ToastKind::Color(0xff9d6b), "", ""),
        shot("info").toast(ToastKind::Info, "Screenshot saved", "In Pictures"),
        shot("notification").toast(ToastKind::Notification, "Ines", "The ferry leaves at ten past. Bring a warm jumper and the blue thermos!"),
        shot("notification, floating").config(|c| c.ledge.shape = Shape::Floating).toast(ToastKind::Notification, "Ines", "The ferry leaves at ten past."),
        shot("reminder").state(|s| s.reminders[0].ringing = true),
        shot("strip").state(game),
        shot("strip, graph").state(game).config(|c| c.games.frametime_graph = true),
    ];
    for done in [false, true] {
        let mut s = shot(if done { "claude done" } else { "claude asks" });
        s.state.claude.sessions[0].agent.status = AgentStatus::Working;
        let mut then = s.state.clone();
        then.claude.sessions[0].agent.status = if done { AgentStatus::Done } else { AgentStatus::NeedsYou };
        s.then = Some(then);
        v.push(s);
    }
    for (name, side) in [("left", LedgeSide::Left), ("right", LedgeSide::Right)] {
        v.push(shot(name).config(|c| c.ledge.side = side));
        v.push(shot(&format!("{name}, idle, floating")).state(quiet).config(|c| (c.ledge.side, c.ledge.shape) = (side, Shape::Floating)));
    }
    v
}
fn game(s: &mut State) {
    s.fullscreen = true;
    s.game = Some(Game { fps: Some(142.), low_1pct: Some(96.), frametimes: (0..60).map(|i| 7. + (i as f32 * 0.7).sin() * 1.6).collect(), ..Default::default() });
}

fn open() -> Vec<Shot> {
    let mut v: Vec<Shot> = Tab::ALL.iter().map(|t| shot(&format!("{t:?}")).tab(*t)).collect();
    v.extend([
        shot("drop").state(|_| {}),
        shot("music, lyrics").tab(Tab::Music).click(-1., -1.),
        shot("all tabs").tab(Tab::Music).click(-4., -1.),
        shot("music, themes").tab(Tab::Music).click(-3., -1.),
        shot("music, dots").tab(Tab::Music).config(|c| c.media.progress = Progress::Dots),
        shot("nothing playing").tab(Tab::Music).state(|s| s.media = None),
        shot("web, adding").tab(Tab::Web).click(-2., -1.),
        shot("no notifications").tab(Tab::Notifications).state(|s| s.notifications.clear()),
        shot("chat, setup").tab(Tab::Chat),
        shot("chat, live").tab(Tab::Chat).config(|c| c.twitch_channel = "claypot_ana".into()),
        shot("launcher, apps").tab(Tab::Launcher).config(|c| c.launcher = ["browser", "editor", "games", "photos", "mail"].map(String::from).to_vec()),
        shot("agents, busy").tab(Tab::Agents).state(|s| *s = demo::state()),
        shot("claude, busy").tab(Tab::Claude).state(|s| *s = demo::state()),
        shot("chat, quiet").tab(Tab::Chat).state(|s| s.chat.clear()),
        shot("shelf, phone").tab(Tab::Shelf).state(|s| {
            s.share = Some(Share { url: "http://192.168.1.20:47312/s/abc".into(), qr: s.deck.qr.clone(), qr_size: s.deck.qr_size, ..Default::default() })
        }),
        shot("shelf, empty").tab(Tab::Shelf).state(|s| s.shelf.clear()),
        shot("deck, off").tab(Tab::Deck).state(|s| s.deck = Deck::default()),
        shot("call, live").tab(Tab::Call).state(|s| {
            s.call = Some(Call { app: "Chat".into(), since: Instant::now() - std::time::Duration::from_secs(754) });
            s.audio.mic_level = 0.6;
        }),
        shot("claude, not connected").tab(Tab::Claude).state(|s| s.claude.connected = false),
        shot("claude, nothing open").tab(Tab::Claude).state(|s| s.claude.sessions.clear()),
        shot("ringing under a tab").tab(Tab::Music).state(|s| s.reminders[0].ringing = true),
        shot("floating").tab(Tab::Clipboard).config(|c| c.ledge.shape = Shape::Floating),
        shot("left").tab(Tab::Controls).config(|c| c.ledge.side = LedgeSide::Left),
        shot("right").tab(Tab::Stats).config(|c| c.ledge.side = LedgeSide::Right),
        shot("empty stats").tab(Tab::Stats).state(|s| *s = State::default()),
        shot("empty launcher").tab(Tab::Launcher).state(|s| *s = State::default()),
    ]);
    for s in &mut v {
        s.drop = s.name == "drop";
    }
    v
}

/// Card positions of the two buttons some shots press.
fn press(p: Point) -> Point {
    match (p.x, p.y) {
        (-3., _) => pt(210., 140.),
        (-4., _) => pt(34., 189.),
        (-1., _) => pt(180., 140.),
        (-2., _) => pt(80., 110.),
        _ => p,
    }
}

fn render(s: &Shot, theme: &Theme, cell: Size, wall: &Image, bd: &Backdrop, out: &mut Canvas, at: Point, scale: f32) {
    let side = s.config.ledge.side;
    fn mk<'a>(state: &'a State, s: &'a Shot, theme: &'a Theme, bd: &'a Backdrop, o: Point) -> Cx<'a> {
        Cx { state, config: &s.config, theme, backdrop: theme.glass.is_some().then_some(bd), backdrop_origin: o, monitor: bd.size }
    }
    let mut i = Ledge::new();
    let zero = pt(0., 0.);
    let mut c = Canvas::new(1., 1., scale);
    c.set_soft(true);
    let mut settle = |i: &mut Ledge, st: &State, n: usize| {
        let cx = mk(st, s, theme, bd, zero);
        for k in 0..n {
            i.update(1. / 60., &cx);
            if k % 10 == 0 || k + 1 == n {
                let w = i.window(&cx);
                c.reset(w.w, w.h, scale);
                i.draw(&mut c, &cx);
            }
        }
    };
    settle(&mut i, &s.state, 5);
    if let Some(t) = s.tab {
        i.hold(true);
        i.open(t);
    }
    if s.drop {
        let w = i.window(&mk(&s.state, s, theme, bd, zero));
        i.event(&Event::DragOver(pt(w.w / 2. - 60., 20.), 2), &mk(&s.state, s, theme, bd, zero));
    }
    settle(&mut i, &s.state, 80);
    for p in &s.clicks {
        let w = i.window(&mk(&s.state, s, theme, bd, zero));
        let p = press(*p);
        let p = pt(w.w / 2. - 280. + p.x, p.y);
        for e in [Event::Move(p), Event::Down(p, Button::Left), Event::Up(p, Button::Left)] {
            i.event(&e, &mk(&s.state, s, theme, bd, zero));
        }
        settle(&mut i, &s.state, 60);
    }
    let st = s.then.as_ref().unwrap_or(&s.state);
    if s.then.is_some() {
        settle(&mut i, st, 60);
    }
    let w = i.window(&mk(st, s, theme, bd, zero));
    let o = match side {
        LedgeSide::Top => pt((cell.w - w.w) / 2., 0.),
        LedgeSide::Left => pt(0., (cell.h - w.h) / 2.),
        LedgeSide::Right => pt(cell.w - w.w, (cell.h - w.h) / 2.),
    };
    let mut c = Canvas::new(w.w, w.h, scale);
    c.set_soft(true);
    i.draw(&mut c, &mk(st, s, theme, bd, o));
    out.image_rect(wall, rect(at.x, at.y, cell.w, cell.h), 1.);
    out.image_rect(&c.to_image(), rect(at.x + o.x, at.y + o.y, c.px_width() as f32 / scale, c.px_height() as f32 / scale), 1.);
    out.text(&s.name, at.x + 8., at.y + cell.h - 18., &TextStyle::new(11., Color::white(0.6)));
}

fn sheet(shots: &[Shot], theme: &Theme, cell: Size, cols: usize, scale: f32) -> Canvas {
    let wall = demo::wallpaper(cell.w, cell.h, 1.);
    let bd = Backdrop { image: blur_image(&wall, 4), size: cell };
    let rows = shots.len().div_ceil(cols);
    let mut out = Canvas::new((cell.w + 6.) * cols as f32, (cell.h + 6.) * rows as f32, scale);
    out.set_soft(true);
    for (i, s) in shots.iter().enumerate() {
        let at = pt((i % cols) as f32 * (cell.w + 6.), (i / cols) as f32 * (cell.h + 6.));
        render(s, theme, cell, &wall, &bd, &mut out, at, scale);
    }
    out
}

/// Average milliseconds for update + draw of settled, animating scenes.
fn times() {
    let mut state = demo::state();
    state.timer.running = false;
    state.spectrum = vec![0.5; 24];
    let wall = blur_image(&demo::wallpaper(1600., 900., 1.), 4);
    let bd = Backdrop { image: wall, size: Size::new(1600., 900.) };
    for id in ["ink", "paper", "prism", "moss"] {
        let theme = Theme::builtin(id);
        for (name, tab) in [("closed", None), ("Music", Some(Tab::Music)), ("Stats", Some(Tab::Stats)), ("Clipboard", Some(Tab::Clipboard)), ("Claude", Some(Tab::Claude))] {
            let config = Config::default();
            let cx = Cx { state: &state, config: &config, theme: &theme, backdrop: theme.glass.is_some().then_some(&bd), backdrop_origin: pt(500., 0.), monitor: bd.size };
            let mut i = Ledge::new();
            i.hold(true);
            if let Some(t) = tab {
                i.open(t);
            }
            let mut c = Canvas::new(1., 1., 1.5);
            c.set_soft(true);
            let mut frame = |i: &mut Ledge| {
                i.update(1. / 60., &cx);
                let w = i.window(&cx);
                c.reset(w.w, w.h, 1.5);
                i.draw(&mut c, &cx);
            };
            let t = Instant::now();
            let n = 20;
            (0..n).for_each(|_| frame(&mut i));
            let opening = t.elapsed().as_secs_f32() * 1000. / n as f32;
            (0..100).for_each(|_| frame(&mut i));
            let t = Instant::now();
            (0..200).for_each(|_| frame(&mut i));
            println!("{id:8} {name:10} settled {:5.2} ms   opening {opening:5.2} ms", t.elapsed().as_secs_f32() * 5.);
        }
    }
}

fn main() {
    let mut a = std::env::args().skip(1);
    let dir = a.next().unwrap_or_else(|| ".".into());
    if dir == "time" {
        return times();
    }
    let dir = std::path::PathBuf::from(dir);
    let themes = a.next().unwrap_or_else(|| "ink,paper,prism,moss".into());
    let scale: f32 = a.next().and_then(|s| s.parse().ok()).unwrap_or(1.);
    std::fs::create_dir_all(&dir).expect("folder");
    let only = a.next();
    let pick = |v: Vec<Shot>| v.into_iter().filter(|s| only.as_ref().is_none_or(|o| s.name.to_lowercase().contains(o.as_str()))).collect::<Vec<_>>();
    for id in themes.split(',') {
        let theme = Theme::builtin(id);
        let (shut, wide) = (pick(closed()), pick(open()));
        sheet(&shut, &theme, Size::new(720., 110.), 2, scale).save_png(dir.join(format!("closed-{id}-{scale}x.png"))).expect("write");
        sheet(&wide, &theme, Size::new(600., 330.), 3, scale).save_png(dir.join(format!("open-{id}-{scale}x.png"))).expect("write");
    }
}
