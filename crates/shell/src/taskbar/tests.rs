use super::*;
use crate::common::test::Env;

const SIDES: [BarSide; 3] = [BarSide::Bottom, BarSide::Left, BarSide::Right];

fn bar(env: &Env) -> Taskbar {
    let mut t = Taskbar::new(String::new(), true);
    env.settle(&mut t);
    t
}
fn app(id: &str) -> Item {
    Item::App(id.into())
}
/// Middle of an item's button.
fn at(t: &Taskbar, item: &Item) -> Point {
    t.cell(t.slot(item).unwrap_or_else(|| panic!("{item:?} is not on the bar"))).center()
}
/// Lets time pass; collects what `poll` hands out.
fn wait(t: &mut Taskbar, env: &Env, secs: f32) -> Vec<Action> {
    let mut v = vec![];
    for _ in 0..(secs * 60.) as i32 {
        t.update(1. / 60., &env.cx());
        v.extend(t.poll());
    }
    v
}

#[test]
fn clicks_reach_what_is_drawn_on_every_side() {
    for side in SIDES {
        for shape in [Shape::Edge, Shape::Floating] {
            let mut env = Env::default();
            (env.config.taskbar.side, env.config.taskbar.shape) = (side, shape);
            env.config.taskbar.widgets = vec![TaskbarWidget::SystemStats];
            env.monitor = Size::new(1920., 1400.);
            let mut t = bar(&env);
            let mut click = |i: Item, b| {
                let p = at(&t, &i);
                env.click(&mut t, p, b)
            };
            assert_eq!(click(Item::Start, Button::Left), vec![Action::ToggleStart]);
            assert_eq!(click(app("editor"), Button::Left), vec![Action::ActivateGroup("editor".into())]);
            assert_eq!(click(app("editor"), Button::Middle), vec![Action::LaunchNew("editor".into())]);
            assert_eq!(click(Item::Widget(TaskbarWidget::SystemStats), Button::Left), vec![Action::OpenLedge(Tab::Stats)]);
            assert_eq!(click(Item::Quick, Button::Left), vec![Action::OpenQuickSettings]);
            assert_eq!(click(Item::Clock, Button::Left), vec![Action::OpenNotificationCenter]);
            assert_eq!(click(Item::Desktop, Button::Left), vec![Action::ShowDesktop]);
            assert!(matches!(&click(app("editor"), Button::Right)[..], [Action::ShowMenu { items, .. }] if items.iter().any(|m| m.action == Some(Action::UnpinApp("editor".into())))));
        }
    }
}

#[test]
fn every_item_is_inside_the_window_and_hit() {
    for side in SIDES {
        for shape in [Shape::Edge, Shape::Floating] {
            let mut env = Env::default();
            (env.config.taskbar.side, env.config.taskbar.shape) = (side, shape);
            let t = bar(&env);
            let z = t.window(&env.cx());
            for s in &t.slots {
                let r = t.cell(s);
                assert!(r.x >= -0.5 && r.y >= -0.5 && r.right() <= z.w + 0.5 && r.bottom() <= z.h + 0.5, "{:?} {r:?} in {z:?}", s.item);
                assert!(t.hit(r.center(), &env.cx()), "{:?}", s.item);
            }
            // The room for tooltips lets clicks through.
            let far = t.geo.point(t.geo.len / 2., t.geo.depth - 4.);
            assert!(!t.hit(far, &env.cx()));
            assert!(!t.hit(t.geo.point(2., 20.), &env.cx()), "outside the bar's end");
        }
    }
}

#[test]
fn magnified_icons_stay_under_the_pointer() {
    let mut env = Env::default();
    env.config.taskbar.dock_zoom = 1.5;
    env.config.taskbar.previews = false;
    let mut t = bar(&env);
    let resting = t.geo.b - t.geo.a;
    for id in ["explorer", "browser", "chat", "terminal"] {
        let p = at(&t, &app(id));
        let before = t.window(&env.cx()).w;
        t.event(&Event::Move(p), &env.cx());
        env.settle(&mut t);
        // The window can grow, but stays centred on the screen: compare from its middle.
        let q = pt(p.x + (t.window(&env.cx()).w - before) / 2., t.window(&env.cx()).h - 20.);
        assert_eq!(t.item_at(q), Some(app(id)));
        let r = t.cell(t.slot(&app(id)).unwrap());
        assert!(r.h > t.geo.h, "bar grows with the icon");
        assert_eq!(env.click(&mut t, q, Button::Left), vec![Action::ActivateGroup(id.into())]);
        assert!(t.geo.b - t.geo.a > resting);
        t.event(&Event::Leave, &env.cx());
        env.settle(&mut t);
    }
    // Sweeping along the bar passes every app once and in order.
    let (a, b) = (at(&t, &app("explorer")).x - t.geo.len / 2., at(&t, &app("terminal")).x - t.geo.len / 2.);
    let mut seen: Vec<String> = vec![];
    for i in 0..=60 {
        let z = t.window(&env.cx());
        t.event(&Event::Move(pt(z.w / 2. + a + (b - a) * i as f32 / 60., z.h - 20.)), &env.cx());
        env.settle(&mut t);
        if let Some(Item::App(id)) = t.item_at(pt(t.geo.len / 2. + t.ptr_u, t.geo.depth - 20.)) {
            if seen.last() != Some(&id) {
                seen.push(id);
            }
        }
    }
    let ids: Vec<String> = env.state.taskbar.iter().map(|g| g.id.clone()).collect();
    assert_eq!(seen, ids);
    t.event(&Event::Leave, &env.cx());
    env.settle(&mut t);
    assert!((t.geo.b - t.geo.a - resting).abs() < 0.5);
}

#[test]
fn dragging_reorders_pins() {
    let env = Env::default();
    let mut t = bar(&env);
    let pins = Taskbar::pinned_ids(&env.cx());
    let (first, third) = (pins[0].clone(), pins[2].clone());
    let (a, b) = (at(&t, &app(&first)), at(&t, &app(&third)));
    t.event(&Event::Move(a), &env.cx());
    t.event(&Event::Down(a, Button::Left), &env.cx());
    t.event(&Event::Move(pt(a.x + 20., a.y)), &env.cx());
    t.event(&Event::Move(pt(b.x + 8., b.y)), &env.cx());
    wait(&mut t, &env, 0.3);
    let got = t.event(&Event::Up(pt(b.x + 8., b.y), Button::Left), &env.cx());
    let mut want = pins.clone();
    want.remove(0);
    want.insert(2, first);
    assert_eq!(got, vec![Action::ReorderPins(want)]);
}

#[test]
fn a_dropped_drag_that_changes_nothing_says_nothing() {
    let env = Env::default();
    let mut t = bar(&env);
    let a = at(&t, &app("explorer"));
    t.event(&Event::Down(a, Button::Left), &env.cx());
    t.event(&Event::Move(pt(a.x + 9., a.y)), &env.cx());
    assert!(t.event(&Event::Up(pt(a.x + 9., a.y), Button::Left), &env.cx()).is_empty());
}

#[test]
fn too_many_apps_go_into_the_popup() {
    let mut env = Env::default();
    let one = env.state.taskbar[0].clone();
    env.state.taskbar = (0..40).map(|i| TaskGroup { id: format!("a{i}"), ..one.clone() }).collect();
    env.monitor = Size::new(1366., 768.);
    let mut t = bar(&env);
    assert!(t.window(&env.cx()).w <= 1366. + 64.);
    assert!(t.geo.b - t.geo.a <= 1366.);
    assert!(t.hidden.len() > 5);
    let p = at(&t, &Item::More);
    assert!(env.click(&mut t, p, Button::Left).is_empty());
    env.settle(&mut t);
    let last = t.hidden.len() - 1;
    let id = t.hidden[last].clone();
    let q = t.popup_cell(last, &env.cx()).center();
    assert!(t.hit(q, &env.cx()));
    assert_eq!(env.click(&mut t, q, Button::Left), vec![Action::ActivateGroup(id)]);
    assert!(!t.popup);
}

#[test]
fn a_resting_bar_sleeps() {
    let mut env = Env::default();
    for theme in ["ink", "moss", "eclipse"] {
        env.theme = Theme::builtin(theme);
        env.config.taskbar.widgets = vec![TaskbarWidget::SystemStats];
        let mut t = bar(&env);
        let Redraw::In(d) = env.settle(&mut t) else { panic!("the clock needs a wake") };
        assert!(d <= Duration::from_secs(61));
        env.config.taskbar.show_clock = false;
        assert_eq!(env.settle(&mut bar(&env)), Redraw::Idle);
        env.config.taskbar.show_clock = true;
    }
}

#[test]
fn hidden_bar_leaves_a_trigger() {
    for side in SIDES {
        let mut env = Env::default();
        env.config.taskbar.auto_hide = true;
        env.config.taskbar.side = side;
        let mut t = bar(&env);
        assert_eq!(t.reserved(&env.cx()), 0.);
        let mid = t.geo.len / 2.;
        assert!(t.geo.slide > t.geo.h, "slid out");
        assert!(!t.hit(t.geo.rect(mid, t.geo.slide + 20., 1., 1.).center(), &env.cx()));
        // The strip along the screen edge itself.
        let edge = match side {
            BarSide::Bottom => pt(mid, t.geo.depth - 1.),
            BarSide::Left => pt(1., mid),
            BarSide::Right => pt(t.geo.depth - 1., mid),
        };
        assert!(t.hit(edge, &env.cx()));
        t.event(&Event::Move(edge), &env.cx());
        env.settle(&mut t);
        assert!(t.geo.slide < 1., "back");
        t.event(&Event::Leave, &env.cx());
        wait(&mut t, &env, 2.);
        assert!(t.geo.slide > t.geo.h);
    }
}

#[test]
fn reserved_height_follows_shape_and_hiding() {
    let mut env = Env::default();
    let t = bar(&env);
    env.config.taskbar.shape = Shape::Edge;
    (env.config.taskbar.auto_hide, env.config.taskbar.hide_over_maximized) = (false, false);
    assert_eq!(t.reserved(&env.cx()), env.config.taskbar.height);
    env.config.taskbar.shape = Shape::Floating;
    assert_eq!(t.reserved(&env.cx()), env.config.taskbar.height + 2. * GAP);
    env.config.taskbar.hide_over_maximized = true;
    assert_eq!(t.reserved(&env.cx()), 0.);
}

#[test]
fn previews_wait_and_go_away() {
    let env = Env::default();
    let mut t = bar(&env);
    let p = at(&t, &app("browser"));
    t.event(&Event::Move(p), &env.cx());
    assert!(wait(&mut t, &env, 0.2).is_empty());
    assert!(matches!(&wait(&mut t, &env, 0.5)[..], [Action::ShowPreview { group, .. }] if group == "browser"));
    // Over the preview itself the app holds the bar.
    t.event(&Event::Leave, &env.cx());
    t.hold(true);
    assert!(wait(&mut t, &env, 1.).is_empty());
    t.hold(false);
    assert_eq!(wait(&mut t, &env, 1.), vec![Action::HidePreview]);
    // A click means the user is done looking.
    t.event(&Event::Move(p), &env.cx());
    env.click(&mut t, p, Button::Left);
    assert!(wait(&mut t, &env, 1.).is_empty());
}

#[test]
fn wheel_over_quick_settings_changes_the_volume() {
    let mut env = Env::default();
    env.state.audio.volume = 0.5;
    let mut t = bar(&env);
    let p = at(&t, &Item::Quick);
    assert_eq!(t.event(&Event::Wheel(p, 1.), &env.cx()), vec![Action::SetVolume(0.52)]);
    // The state has not caught up yet; the next step still builds on the first.
    assert_eq!(t.event(&Event::Wheel(p, 1.), &env.cx()), vec![Action::SetVolume(0.54)]);
}

#[test]
fn agent_tile_leads_to_the_right_tab() {
    let mut env = Env::default();
    env.config.taskbar.widgets = vec![TaskbarWidget::AgentStatus];
    let item = Item::Widget(TaskbarWidget::AgentStatus);
    let agent = env.state.agents[0].clone();
    for (ids, tab) in [(vec![format!("{CLAUDE_ID}1"), format!("{CLAUDE_ID}2")], Tab::Claude), (vec![format!("{CLAUDE_ID}1"), "other".into()], Tab::Agents)] {
        env.state.agents = ids.into_iter().map(|id| Agent { id, ..agent.clone() }).collect();
        let mut t = bar(&env);
        let p = at(&t, &item);
        assert_eq!(env.click(&mut t, p, Button::Left), vec![Action::OpenLedge(tab)]);
    }
}

#[test]
fn odd_settings_and_empty_state_draw() {
    let mut env = Env { state: State::default(), ..Env::default() };
    for side in SIDES {
        for (h, zoom) in [(0., 0.), (f32::NAN, f32::NAN), (900., 9.)] {
            (env.config.taskbar.side, env.config.taskbar.height, env.config.taskbar.dock_zoom) = (side, h, zoom);
            env.config.taskbar.widgets = vec![TaskbarWidget::Music, TaskbarWidget::Battery, TaskbarWidget::Weather];
            let mut t = bar(&env);
            let p = at(&t, &Item::Start);
            t.event(&Event::Move(p), &env.cx());
            env.settle(&mut t);
            env.draw(&mut t);
        }
    }
}
