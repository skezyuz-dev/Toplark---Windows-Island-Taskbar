use super::*;

/// Settings plus an app that saves what it is told to.
struct World {
    s: Settings,
    state: State,
    config: Config,
    other: Vec<Action>,
}
impl World {
    fn new(page: &str) -> World {
        let config = Config { motion: 0., ..Default::default() };
        let mut w = World { s: Settings::new(), state: demo::state(), config, other: vec![] };
        w.s.go(page);
        w.frame();
        w
    }
    fn with<R>(&mut self, f: impl FnOnce(&mut Settings, &Cx) -> R) -> R {
        let theme = Theme::resolve(&self.config.theme, &self.config.custom_themes);
        let cx = Cx { state: &self.state, config: &self.config, theme: &theme, backdrop: None, backdrop_origin: pt(0., 0.), monitor: Size::new(1920., 1080.) };
        f(&mut self.s, &cx)
    }
    fn frame(&mut self) {
        self.with(|s, cx| {
            s.update(0.016, cx);
            let z = s.window(cx);
            s.draw(&mut Canvas::new(z.w, z.h, 1.), cx);
        });
    }
    fn take(&mut self, a: Vec<Action>) {
        for a in a {
            match a {
                Action::SetConfig(c) => self.config = *c,
                a => self.other.push(a),
            }
        }
        self.frame();
    }
    fn send(&mut self, e: Event) {
        let a = self.with(|s, cx| s.event(&e, cx));
        self.take(a);
    }
    /// Scrolls to a part and gives its middle.
    fn find(&mut self, id: impl Into<Id>, part: usize) -> Point {
        let id = id.into();
        for y in 0..60 {
            self.s.scroll.jump(y as f32 * 80.);
            self.frame();
            if let Some(r) = self.s.hits.rect_of(&Hit::Part(id, part)).filter(|r| r.h > 18.) {
                return r.center();
            }
        }
        panic!("{id:?} {part} is not on the page");
    }
    fn click_at(&mut self, p: Point) {
        self.send(Event::Move(p));
        self.send(Event::Down(p, Button::Left));
        self.send(Event::Up(p, Button::Left));
    }
    fn click(&mut self, id: impl Into<Id>, part: usize) {
        let p = self.find(id, part);
        self.click_at(p);
    }
    fn key(&mut self, k: Key) {
        self.send(Event::Key(k, Mods::default()));
    }
    fn write(&mut self, s: &str) {
        self.send(Event::Shortcut('a', Mods { ctrl: true, ..Default::default() }));
        self.send(Event::Text(s.into()));
    }
}

/// Names of the settings that differ, as "ledge.size".
fn changed(a: &Config, b: &Config) -> Vec<String> {
    fn flat(p: &str, v: &str) -> Vec<(String, String)> {
        let mut group = p.to_string();
        let mut out = vec![];
        for l in v.lines() {
            let depth = l.len() - l.trim_start().len();
            let Some((k, v)) = l.trim().split_once(": ") else { continue };
            let k = k.trim_matches('"');
            if depth == 2 {
                group = k.into();
            }
            out.push((if depth == 2 { k.into() } else { format!("{group}.{k}") }, v.trim_end_matches(',').to_string()));
        }
        out
    }
    let (a, b) = (flat("", &a.to_json()), flat("", &b.to_json()));
    b.into_iter().filter(|x| !a.contains(x)).map(|x| x.0).collect()
}

#[test]
fn every_switch_changes_exactly_one_setting_and_back() {
    let mut seen = vec![];
    for p in PAGES {
        let mut w = World::new(p.id);
        let rows = w.with(|s, cx| s.sections(cx)).into_iter().flat_map(|s| s.rows);
        let ids: Vec<Id> = rows.filter(|r| matches!(r.control, Control::Toggle { .. })).map(|r| r.id).collect();
        for id in ids {
            let before = w.config.clone();
            w.click(id, 0);
            let diff = changed(&before, &w.config);
            assert_eq!(diff.len(), 1, "{id:?} changed {diff:?}");
            assert!(!seen.contains(&diff[0]), "{diff:?} has two switches");
            seen.extend(diff);
            w.click(id, 0);
            assert_eq!(w.config, before, "{id:?}");
        }
    }
    for want in ["launch_at_login", "taskbar.enabled", "taskbar.auto_hide", "ledge.open_on_click", "claude.enabled", "games.show_fps", "scripts_enabled", "media.lyrics", "alt_tab.enabled", "start.enabled"] {
        assert!(seen.iter().any(|s| s == want), "{want} missing from {seen:?}");
    }
}

#[test]
fn sliders_follow_the_pointer_and_stay_in_range() {
    let mut w = World::new("ledge");
    let p = w.find("ledge_size", 0);
    w.send(Event::Down(p, Button::Left));
    assert_eq!(w.config.ledge.size, 1.1);
    w.send(Event::Move(pt(p.x + 5000., p.y)));
    assert_eq!(w.config.ledge.size, 1.4);
    w.send(Event::Move(pt(p.x - 5000., p.y)));
    assert_eq!(w.config.ledge.size, 0.8);
    w.send(Event::Up(p, Button::Left));
    w.send(Event::Move(p));
    assert_eq!(w.config.ledge.size, 0.8);
}

#[test]
fn choices_inline_and_as_a_menu() {
    let mut w = World::new("ledge");
    w.click("ledge_side", OPTION + 1);
    assert_eq!(w.config.ledge.side, LedgeSide::Left);
    w.click(Id("ledge_widget", 0), 0);
    let Some(Action::ShowMenu { items, .. }) = w.other.pop() else { panic!() };
    assert_eq!(items.len(), WidgetKind::ALL.len());
    assert_eq!(items.iter().filter(|i| i.checked).count(), 1);
    let last = items.last().unwrap().action.clone().unwrap();
    w.take(vec![last]);
    assert_eq!(w.config.ledge.widgets[0], WidgetKind::Ping);
}

#[test]
fn a_new_city_is_looked_up_again() {
    let mut w = World::new("weather");
    w.config.weather = WeatherConfig { place: "Oslo".into(), lat: 59.9, lon: 10.7 };
    w.click("city", 0);
    assert!(w.s.wants_keyboard());
    w.key(Key::Enter);
    assert_eq!(w.config.weather.lat, 59.9, "same city, same place");
    w.click("city", 0);
    w.write(" Lima ");
    // Leaving the box saves too, and the click still does its own job.
    w.click("fahrenheit", 0);
    assert_eq!(w.config.weather, WeatherConfig { place: "Lima".into(), lat: 0., lon: 0. });
    assert!(w.config.fahrenheit);
    w.click("city", 0);
    w.write("Nowhere");
    w.key(Key::Escape);
    assert_eq!(w.config.weather.place, "Lima");
}

#[test]
fn lists_add_refuse_and_remove() {
    let mut w = World::new("widgets");
    w.click("clocks", 1);
    w.write("Mumbai");
    w.key(Key::Enter);
    assert_eq!(w.config.world_clocks.len(), 1);
    assert!(w.s.error.is_some());
    w.write("Mumbai +5:30");
    w.key(Key::Enter);
    assert_eq!(w.config.world_clocks[1], WorldClock { label: "Mumbai".into(), offset_min: 330 });
    w.send(Event::Text("Lima -5".into()));
    w.click("clocks", ADD);
    assert_eq!(w.config.world_clocks.len(), 3);
    w.click("clocks", 0);
    assert_eq!(w.config.world_clocks[0].label, "Mumbai");
}

#[test]
fn recording_a_shortcut() {
    let mut w = World::new("shortcuts");
    w.click("key_ledge", 0);
    assert!(w.s.capturing());
    let a = w.with(|s, cx| s.captured("m", cx));
    assert!(a.is_empty() && w.s.capturing() && w.s.error.is_some());
    // The microphone had this one; it cannot do both.
    let a = w.with(|s, cx| s.captured("ctrl+alt+m", cx));
    w.take(a);
    assert!(!w.s.capturing());
    assert_eq!((w.config.hotkeys.toggle_ledge.as_str(), w.config.hotkeys.mute_mic.as_str()), ("ctrl+alt+m", ""));
    w.click("key_ledge", 0);
    w.key(Key::Escape);
    assert_eq!(w.config.hotkeys.toggle_ledge, "ctrl+alt+m");
    w.click("key_ledge", 0);
    w.key(Key::Backspace);
    assert_eq!(w.config.hotkeys.toggle_ledge, "");
    w.click("key_reset", 0);
    assert_eq!(w.config.hotkeys, Hotkeys::default());
}

#[test]
fn themes_can_be_chosen_made_and_deleted() {
    let mut w = World::new("appearance");
    w.click("themes", 12);
    assert_eq!(w.config.theme, "moss");
    w.click("new_theme", 0);
    assert_eq!((w.config.theme.as_str(), w.config.custom_themes[0].base.as_str()), ("custom-1", "moss"));
    w.click("theme_accent", 1);
    assert_eq!(w.config.custom_themes[0].accent.as_deref(), Some("#ff9d5c"));
    w.click("theme_accent", 0);
    w.write("not a colour");
    w.key(Key::Enter);
    assert_eq!(w.config.custom_themes[0].accent.as_deref(), Some("#ff9d5c"));
    w.write("#112233");
    w.key(Key::Enter);
    assert_eq!(w.config.custom_themes[0].accent.as_deref(), Some("#112233"));
    w.click("theme_delete", 0);
    assert_eq!((w.config.theme.as_str(), w.config.custom_themes.len()), ("moss", 0));
}

#[test]
fn tabs_reorder_by_drag_and_keyboard_and_never_run_out() {
    let mut w = World::new("ledge");
    w.find("tabs", OPTION);
    // Far enough down that the row below shows as well.
    w.s.scroll.jump(w.s.scroll.value + 90.);
    w.frame();
    let a = w.s.hits.rect_of(&Hit::Part("tabs".into(), OPTION)).unwrap().center();
    w.send(Event::Down(a, Button::Left));
    w.send(Event::Move(pt(a.x, a.y + 38.)));
    w.send(Event::Up(a, Button::Left));
    assert_eq!(w.config.ledge.tabs[..2], [Tab::Controls, Tab::Music]);
    w.click("tabs", 0);
    assert!(!w.config.ledge.tabs.contains(&Tab::Controls));
    w.config.ledge.tabs = vec![Tab::Stats];
    w.click("tabs", 0);
    assert_eq!(w.config.ledge.tabs, [Tab::Stats]);
}

#[test]
fn claude_page_only_watches() {
    let mut w = World::new("claude");
    w.click("claude_hooks", 0);
    w.click("claude_widget", 0);
    assert!(matches!(&w.other[..], [Action::ClaudeDisconnect, Action::AddWidget(c)] if c.kind == WidgetKind::Claude));
    w.other.clear();
    w.state.claude.connected = false;
    w.click("claude_hooks", 0);
    assert_eq!(w.other, [Action::ClaudeConnect]);
}

#[test]
fn search_works_across_pages() {
    let mut w = World::new("general");
    w.send(Event::Text("autostart".into()));
    let ids = |w: &mut World| w.with(|s, cx| s.sections(cx)).into_iter().flat_map(|s| s.rows).map(|r| r.id.0).collect::<Vec<_>>();
    assert_eq!(ids(&mut w), ["login"]);
    w.click("login", 0);
    assert!(w.config.launch_at_login);
    w.send(Event::Text("x".into()));
    assert!(ids(&mut w).is_empty());
    w.key(Key::Escape);
    assert!(ids(&mut w).len() > 3);
}

#[test]
fn keyboard_reaches_every_control() {
    for p in PAGES {
        let mut w = World::new(p.id);
        let stops: usize = w.with(|s, cx| s.sections(cx).iter().flat_map(|s| &s.rows).map(|r| r.stops(cx)).sum());
        for _ in 0..stops {
            w.key(Key::Tab);
            let f = w.s.focus.expect("a control has the focus");
            let shown = w.s.hits.rect_of(&Hit::Part(f.0, f.1)).or(w.s.hits.rect_of(&Hit::Part(f.0, OPTION)));
            let dead = matches!(w.with(|s, cx| s.find(f.0, cx)).unwrap().control, Control::Buttons(b) if b[f.1].press.is_none());
            assert!(shown.is_some() || dead, "{f:?} is out of sight");
        }
        assert_eq!(w.config, World::new(p.id).config, "looking around changes nothing");
    }
    let mut w = World::new("general");
    w.key(Key::Tab);
    w.send(Event::Text(" ".into()));
    assert!(w.config.launch_at_login);
}

#[test]
fn dropping_a_file_sets_the_wallpaper() {
    let mut w = World::new("wallpaper");
    w.click("wall_builtin", 0);
    assert_eq!(w.config.wallpaper.source.as_deref(), Some("builtin:first-light"));
    w.send(Event::Drop(pt(500., 500.), vec!["D:\\sea.mp4".into()]));
    assert_eq!(w.config.wallpaper.source.as_deref(), Some("D:\\sea.mp4"));
    w.click("wall_builtin", 1);
    assert_eq!(w.config.wallpaper.source, None);
}

#[test]
fn sleeps_when_still_and_survives_odd_data() {
    for p in PAGES.iter().filter(|p| p.id != "widgets") {
        let mut w = World::new(p.id);
        w.frame();
        assert_eq!(w.with(|s, cx| s.update(0.016, cx)), Redraw::Idle, "{}", p.id);
    }
    for p in PAGES {
        let mut w = World::new(p.id);
        w.state = State::default();
        w.state.deck.on = true;
        w.config.ledge.tabs.clear();
        w.config.ledge.widgets.clear();
        w.config.ledge.size = f32::NAN;
        w.config.theme = "gone".into();
        w.config.weather.place = "x".repeat(3000);
        w.frame();
        let theme = Theme::builtin("paper");
        let cx = Cx { state: &w.state, config: &w.config, theme: &theme, backdrop: None, backdrop_origin: pt(0., 0.), monitor: Size::new(200., 100.) };
        w.s.draw(&mut Canvas::new(50., 40., 1.), &cx);
    }
}
