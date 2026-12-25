use toplark_gfx::*;
use toplark_model::*;
use toplark_widgets::{starter, DesktopWidget, Tile};
use std::time::Duration;

struct World {
    state: State,
    config: Config,
    theme: Theme,
}
impl World {
    fn new(state: State) -> World {
        World { state, config: Config { motion: 0., ..Default::default() }, theme: Theme::builtin("ink") }
    }
    fn cx(&self) -> Cx<'_> {
        Cx { state: &self.state, config: &self.config, theme: &self.theme, backdrop: None, backdrop_origin: pt(0., 0.), monitor: Size::new(1920., 1080.) }
    }
}
const R: Rect = rect(0., 0., 240., 200.);

fn shown(k: WidgetKind, w: &World) -> Tile {
    let mut t = Tile::new(starter(k));
    paint(&mut t, w);
    t
}
fn paint(t: &mut Tile, w: &World) {
    t.update(0.016, &w.cx());
    t.draw(&mut Canvas::new(R.w, R.h, 1.), R, &w.cx());
}
/// Clicks across the tile on a fine grid and gathers what each press asks for.
fn click_everywhere(k: WidgetKind, w: &World) -> Vec<Action> {
    let mut out = vec![];
    for y in (2..200).step_by(9) {
        for x in (2..240).step_by(9) {
            let mut t = shown(k, w);
            let p = pt(x as f32, y as f32);
            t.event(&Event::Move(p), R, &w.cx());
            paint(&mut t, w);
            for a in t.event(&Event::Down(p, Button::Left), R, &w.cx()) {
                if !out.contains(&a) {
                    out.push(a);
                }
            }
        }
    }
    out
}

#[test]
fn draws_anything_at_any_size() {
    let mut odd = demo::state();
    odd.stats.cpu = f32::NAN;
    odd.todos.push(Todo { id: 9, text: "x".repeat(5000), done: false });
    odd.batteries.push(Battery { name: "ø".repeat(300), percent: 255, ..Default::default() });
    if let Some(m) = &mut odd.media {
        m.art = None;
        m.duration = 0.;
    }
    if let Some(w) = &mut odd.weather {
        w.hourly.clear();
        w.daily.clear();
    }
    for state in [State::default(), demo::state(), odd] {
        let mut w = World::new(state);
        for theme in ["ink", "paper"] {
            w.theme = Theme::builtin(theme);
            for &k in WidgetKind::ALL {
                for (rw, rh) in [(1., 1.), (12., 9.), (60., 20.), (200., 72.), (232., 92.), (90., 300.), (700., 500.)] {
                    let mut t = Tile::new(starter(k));
                    t.update(0.016, &w.cx());
                    t.draw(&mut Canvas::new(rw, rh, 1.), rect(0., 0., rw, rh), &w.cx());
                }
            }
        }
    }
}

#[test]
fn still_widgets_sleep_and_clocks_tick() {
    let mut state = demo::state();
    if let Some(m) = &mut state.media {
        m.playing = false;
    }
    state.spectrum.clear();
    let w = World::new(state);
    use WidgetKind::*;
    for &k in WidgetKind::ALL {
        let mut t = shown(k, &w);
        for _ in 0..200 {
            t.update(0.016, &w.cx());
        }
        let r = t.update(0.016, &w.cx());
        match k {
            DayClock | WorldClock | SunMoon | DayProgress | Calendar | WidgetKind::Claude => assert!(matches!(r, Redraw::In(d) if d <= Duration::from_secs(61)), "{k:?} {r:?}"),
            Weather => assert!(matches!(r, Redraw::In(d) if d <= Duration::from_secs(3601)), "{r:?}"),
            AnalogClock => assert!(matches!(r, Redraw::In(d) if d <= Duration::from_millis(1010)), "{r:?}"),
            _ => assert_eq!(r, Redraw::Idle, "{k:?}"),
        }
    }
}

#[test]
fn controls_ask_for_the_right_thing() {
    let mut state = demo::state();
    state.claude.sessions[1].pid = None;
    let w = World::new(state);
    let todo = click_everywhere(WidgetKind::Todo, &w);
    for a in [Action::ToggleTodo(1), Action::ToggleTodo(3), Action::DeleteTodo(2), Action::HoldLedge(true)] {
        assert!(todo.contains(&a), "{a:?} in {todo:?}");
    }
    let timer = click_everywhere(WidgetKind::FocusTimer, &w);
    for a in [Action::TimerToggle, Action::TimerAdjust(5), Action::TimerAdjust(-5)] {
        assert!(timer.contains(&a), "{a:?}");
    }
    for k in [WidgetKind::MusicCover, WidgetKind::SpinningRecord] {
        let m = click_everywhere(k, &w);
        for a in [Action::MediaPrev, Action::MediaPlayPause, Action::MediaNext] {
            assert!(m.contains(&a), "{k:?} {a:?}");
        }
    }
    // Watching only: the one thing a session does is come forward, and only if it has a window.
    assert_eq!(click_everywhere(WidgetKind::Claude, &w), vec![Action::OpenLedge(Tab::Claude), Action::FocusProcess(4242)]);
}

/// Where a press on the tile makes it take the keyboard.
fn field(k: WidgetKind, w: &World) -> Point {
    let spots = (2..200).step_by(4).flat_map(|y| (2..240).step_by(4).map(move |x| pt(x as f32, y as f32)));
    let takes = |p: &Point| {
        let mut t = shown(k, w);
        t.event(&Event::Down(*p, Button::Left), R, &w.cx());
        t.wants_keyboard()
    };
    { spots }.find(takes).expect("somewhere to type")
}

#[test]
fn every_look_and_layout_draws() {
    let mut w = World::new(demo::state());
    for state in [demo::state(), State::default()] {
        w.state = state;
        for &kind in WidgetKind::ALL {
            for layout in 0..=toplark_widgets::layouts(kind).len() as u8 {
                for (i, &look) in Look::ALL.iter().enumerate() {
                    let cfg = WidgetConfig {
                        id: 1,
                        layout,
                        look,
                        face: Face::ALL[i % Face::ALL.len()],
                        corners: Corners::ALL[i % Corners::ALL.len()],
                        color: (i % 2 == 0).then(|| "#3b2a7a".into()),
                        opacity: [1., 0.4, f32::NAN][i % 3],
                        ..starter(kind)
                    };
                    w.config.widgets = vec![cfg.clone()];
                    let mut d = DesktopWidget::new(cfg);
                    d.update(0.016, &w.cx());
                    let s = d.window(&w.cx());
                    assert!(s.w > 20. && s.w < 1200. && s.h > 20. && s.h < 1200., "{kind:?} {layout} {look:?} {s:?}");
                    let mut c = Canvas::new(s.w, s.h, 1.);
                    d.draw(&mut c, &w.cx());
                }
            }
        }
    }
}

#[test]
fn typing_a_task_adds_it() {
    let w = World::new(demo::state());
    let mut t = shown(WidgetKind::Todo, &w);
    t.event(&Event::Down(field(WidgetKind::Todo, &w), Button::Left), R, &w.cx());
    assert!(t.wants_keyboard());
    t.event(&Event::Text("Buy bread".into()), R, &w.cx());
    let got = t.event(&Event::Key(Key::Enter, Mods::default()), R, &w.cx());
    assert_eq!(got, vec![Action::AddTodo("Buy bread".into())]);
    // Leaving with something typed keeps it.
    t.event(&Event::Text("Milk".into()), R, &w.cx());
    assert_eq!(t.event(&Event::Blur, R, &w.cx()), vec![Action::AddTodo("Milk".into()), Action::HoldLedge(false)]);
    assert!(!t.wants_keyboard());
}

#[test]
fn note_edits_are_saved() {
    let w = World::new(demo::state());
    let mut t = shown(WidgetKind::Note, &w);
    t.event(&Event::Down(pt(60., 180.), Button::Left), R, &w.cx());
    let got = t.event(&Event::Text("!".into()), R, &w.cx());
    assert_eq!(got, vec![Action::SetNote(format!("{}!", w.state.note))]);
}

#[test]
fn double_click_counts_once_however_the_host_reports_it() {
    let w = World::new(demo::state());
    for with_down in [true, false] {
        let mut t = shown(WidgetKind::Todo, &w);
        let q = pt(20., 50.);
        let mut n = t.event(&Event::Down(q, Button::Left), R, &w.cx()).len();
        t.event(&Event::Up(q, Button::Left), R, &w.cx());
        if with_down {
            n += t.event(&Event::Down(q, Button::Left), R, &w.cx()).len();
        }
        n += t.event(&Event::DoubleClick(q), R, &w.cx()).len();
        assert_eq!(n, 2);
    }
}

fn placed(k: WidgetKind, scale: f32) -> (World, DesktopWidget) {
    let mut w = World::new(demo::state());
    let cfg = WidgetConfig { id: 7, scale, ..starter(k) };
    w.config.widgets = vec![cfg.clone()];
    let mut d = DesktopWidget::new(cfg);
    d.update(0.016, &w.cx());
    let s = d.window(&w.cx());
    d.draw(&mut Canvas::new(s.w, s.h, 1.), &w.cx());
    (w, d)
}
fn new_scale(a: &[Action]) -> Option<f32> {
    a.iter().find_map(|a| if let Action::SetConfig(c) = a { Some(c.widgets[0].scale) } else { None })
}

#[test]
fn scrolling_past_a_widget_leaves_its_size_alone() {
    let (w, mut d) = placed(WidgetKind::SystemStats, 1.);
    assert!(d.event(&Event::Wheel(pt(100., 60.), 1.), &w.cx()).is_empty());
    // A mad saved value does not make a mad window.
    let (w, d) = placed(WidgetKind::SystemStats, f32::NAN);
    assert!(d.window(&w.cx()).w < 400.);
}

#[test]
fn dragging_starts_after_a_few_pixels_and_respects_the_lock() {
    let go = |k, locked: bool, from: Point| {
        let (mut w, mut d) = placed(k, 1.);
        w.config.widgets_locked = locked;
        let mut out = d.event(&Event::Down(from, Button::Left), &w.cx());
        out.extend(d.event(&Event::Move(pt(from.x + 2., from.y)), &w.cx()));
        assert!(!out.contains(&Action::DragWidget(7)));
        out.extend(d.event(&Event::Move(pt(from.x + 9., from.y)), &w.cx()));
        out.contains(&Action::DragWidget(7))
    };
    assert!(go(WidgetKind::DayClock, false, pt(100., 60.)));
    assert!(!go(WidgetKind::DayClock, true, pt(100., 60.)));
    // Pressing a calculator key is not a drag.
    assert!(!go(WidgetKind::Calculator, false, pt(50., 200.)));
}

#[test]
fn right_click_menu_covers_everything() {
    let (w, mut d) = placed(WidgetKind::DayClock, 1.);
    let a = d.event(&Event::Down(pt(50., 50.), Button::Right), &w.cx());
    let [Action::ShowMenu { items, .. }] = &a[..] else { panic!("{a:?}") };
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, ["Small", "Medium", "Large", "Extra large", "Colour", "Style", "Look", "Lettering", "Lock all widgets", "Edit widgets", "Remove widget"]);
    assert!(items[1].checked);
    assert_eq!(new_scale(&[items[2].action.clone().unwrap()]), Some(1.4));
    assert_eq!(items.last().unwrap().action, Some(Action::RemoveWidget(7)));
}
