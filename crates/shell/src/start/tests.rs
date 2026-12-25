use super::*;
use crate::common::test::Env;

fn env() -> Env {
    let mut e = Env::default();
    e.config.start.pins = ["explorer", "browser", "editor", "chat"].iter().map(|s| StartItem::App(s.to_string())).collect();
    e.config.start.show_recent = true;
    e
}
fn start(e: &Env) -> Start {
    let mut s = Start::new();
    e.settle_start(&mut s);
    s
}
impl Env {
    /// Start always wakes for its caret, so settling means no more `Now`.
    fn settle_start(&self, s: &mut Start) {
        assert!(matches!(self.settle(s), Redraw::In(_)));
    }
}
fn at(s: &Start, t: T) -> Point {
    s.rect_of(t).unwrap_or_else(|| panic!("{t:?} is not shown")).center()
}
fn pins(v: &[Action]) -> &[StartItem] {
    match v {
        [Action::SetConfig(c)] => &c.start.pins,
        v => panic!("expected new settings, got {v:?}"),
    }
}
fn launched(id: &str) -> Vec<Action> {
    vec![Action::CloseStart, Action::Launch(id.into())]
}
fn drag(s: &mut Start, e: &Env, a: Point, b: Point) -> Vec<Action> {
    s.event(&Event::Down(a, Button::Left), &e.cx());
    s.event(&Event::Move(pt(a.x + 9., a.y)), &e.cx());
    s.event(&Event::Move(b), &e.cx());
    e.settle_start(s);
    e.draw(s);
    s.event(&Event::Up(b, Button::Left), &e.cx())
}

#[test]
fn clicking_opens_apps_and_files() {
    let e = env();
    let mut s = start(&e);
    let p = at(&s, T::Pin(1));
    assert_eq!(e.click(&mut s, p, Button::Left), launched("browser"));
    let p = at(&s, T::Listed(0));
    let first = s.listed(0, &e.cx()).unwrap().id.clone();
    assert_eq!(e.click(&mut s, p, Button::Left), launched(&first));
    let p = at(&s, T::Recent(0));
    assert_eq!(e.click(&mut s, p, Button::Left), launched(&e.state.recent_files[0].to_string_lossy()));
    let p = at(&s, T::Settings);
    assert_eq!(e.click(&mut s, p, Button::Left), vec![Action::CloseStart, Action::OpenSettings(None)]);
}

#[test]
fn dragging_moves_groups_and_pins() {
    let e = env();
    let mut s = start(&e);
    let (a, r) = (at(&s, T::Pin(0)), s.rect_of(T::Pin(2)).unwrap());
    let v = drag(&mut s, &e, a, pt(r.right() - 4., r.center().y));
    assert_eq!(pins(&v)[2], StartItem::App("explorer".into()));
    let v = drag(&mut s, &e, a, r.center());
    assert!(matches!(&pins(&v)[1], StartItem::Folder { apps, .. } if apps == &["editor", "explorer"]));
    // From the list onto the empty part of the grid.
    let n = (0..e.state.apps.len()).find(|n| s.listed(*n, &e.cx()).unwrap().id == "calendar").unwrap();
    let (from, g) = (at(&s, T::Listed(n)), s.grid_view(&e.cx()));
    let v = drag(&mut s, &e, from, pt(g.right() - 20., g.y + 130.));
    assert_eq!(pins(&v).last(), Some(&StartItem::App("calendar".into())));
    // Let go outside the grid: nothing happens.
    assert!(drag(&mut s, &e, a, pt(60., 60.)).is_empty());
}

#[test]
fn folders_open_rename_and_ungroup() {
    let mut e = env();
    e.config.start.pins = vec![StartItem::Folder { name: "Folder".into(), apps: vec!["chat".into(), "mail".into()] }, StartItem::App("browser".into())];
    let mut s = start(&e);
    let p = at(&s, T::Pin(0));
    assert!(e.click(&mut s, p, Button::Left).is_empty());
    e.settle_start(&mut s);
    let p = at(&s, T::Inside(1));
    assert_eq!(s.event(&Event::Move(p), &e.cx()), vec![]);
    let name = at(&s, T::FolderName);
    e.click(&mut s, name, Button::Left);
    s.event(&Event::Text("s".into()), &e.cx());
    let v = e.key(&mut s, Key::Enter);
    assert!(matches!(&pins(&v)[0], StartItem::Folder { name, .. } if name.contains('s')));
    let p = at(&s, T::Ungroup);
    assert_eq!(pins(&e.click(&mut s, p, Button::Left)).len(), 3);
    // Clicking beside an open folder only closes it.
    let p = at(&s, T::Pin(0));
    e.click(&mut s, p, Button::Left);
    s.layout(&e.cx());
    let away = at(&s, T::Listed(5));
    assert!(e.click(&mut s, away, Button::Left).is_empty() && s.folder.is_none());
}

#[test]
fn arrows_walk_and_enter_opens() {
    let e = env();
    let mut s = start(&e);
    e.key(&mut s, Key::Down);
    assert_eq!(s.sel, Some(T::Pin(0)));
    e.key(&mut s, Key::Right);
    e.key(&mut s, Key::Right);
    assert_eq!(e.key(&mut s, Key::Enter), launched("editor"));
    for _ in 0..8 {
        if !matches!(s.sel, Some(T::Listed(_))) {
            e.key(&mut s, Key::Right);
        }
    }
    assert!(matches!(s.sel, Some(T::Listed(_))));
    // Every app can be reached, and the list follows.
    for _ in 0..e.state.apps.len() + 2 {
        e.key(&mut s, Key::Down);
        e.settle_start(&mut s);
        let (t, r) = (s.sel.unwrap(), s.rect_of(s.sel.unwrap()).unwrap());
        assert!(s.zone(t, &e.cx()).contains(r.center()), "{t:?} is out of view");
    }
}

#[test]
fn typing_searches() {
    let e = env();
    let mut s = start(&e);
    assert_eq!(s.event(&Event::Text("cal".into()), &e.cx()), vec![Action::Search("cal".into())]);
    assert_eq!(s.chosen().map(|c| c.title.as_str()), Some("Calendar"));
    assert_eq!(e.key(&mut s, Key::Enter), launched("calendar"));
    let v = s.event(&Event::Key(Key::Enter, Mods { ctrl: true, shift: true, ..Default::default() }), &e.cx());
    assert_eq!(v, vec![Action::CloseStart, Action::LaunchAdmin("calendar".into())]);
    // The card beside the result: pinning keeps the panel open.
    let i = s.deeds(&e.cx()).iter().position(|m| m.label == "Pin to Start").unwrap();
    let p = at(&s, T::Deed(i));
    assert_eq!(pins(&e.click(&mut s, p, Button::Left)).len(), 5);
    assert!(e.key(&mut s, Key::Escape).is_empty());
    assert!(!s.searching());
    assert_eq!(e.key(&mut s, Key::Escape), vec![Action::CloseStart]);
}

#[test]
fn letters_jump() {
    let e = env();
    let mut s = start(&e);
    let p = s.items.iter().find(|i| matches!(i.0, T::Letter(_))).unwrap().1.center();
    e.click(&mut s, p, Button::Left);
    s.layout(&e.cx());
    let p = at(&s, T::Jump('P'));
    e.click(&mut s, p, Button::Left);
    e.settle_start(&mut s);
    assert!(s.list_view(&e.cx()).contains(at(&s, T::Letter('P'))));
}

#[test]
fn menus_do_not_close_start() {
    let e = env();
    let mut s = start(&e);
    let p = at(&s, T::Pin(1));
    let v = e.click(&mut s, p, Button::Right);
    let [Action::ShowMenu { items, .. }] = &v[..] else { panic!("{v:?}") };
    let unpin = items.iter().find(|m| m.label == "Unpin from Start").and_then(|m| m.action.clone()).unwrap();
    assert_eq!(pins(&[unpin]).len(), 3);
    assert!(items.iter().any(|m| m.danger && m.action == Some(Action::UninstallApp("browser".into()))));
    assert!(s.event(&Event::Blur, &e.cx()).is_empty());
    s.event(&Event::Move(p), &e.cx());
    assert_eq!(s.event(&Event::Blur, &e.cx()), vec![Action::CloseStart]);
}

#[test]
fn empty_and_tiny() {
    let e = Env { state: State::default(), monitor: Size::new(500., 400.), ..Env::default() };
    let mut s = start(&e);
    for k in [Key::Down, Key::Up, Key::Left, Key::Right, Key::PageDown, Key::Enter] {
        e.key(&mut s, k);
    }
    e.draw(&mut s);
    s.event(&Event::Text("zzzz".into()), &e.cx());
    e.key(&mut s, Key::Down);
    e.key(&mut s, Key::Enter);
    e.draw(&mut s);
}
