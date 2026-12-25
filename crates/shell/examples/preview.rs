//! Renders every shell surface to PNG files: `cargo run -p toplark-shell --example preview -- <dir> [filter]`.
use toplark_gfx::*;
use toplark_model::*;
use toplark_shell::*;

struct Shot {
    name: String,
    theme: &'static str,
    config: Config,
    state: State,
    bg: Size,
    scale: f32,
}

impl Shot {
    fn new(name: &str, theme: &'static str) -> Shot {
        let mut config = Config::default();
        config.start.pins = ["explorer", "browser", "editor", "chat", "mail", "photos"].iter().map(|s| StartItem::App(s.to_string())).collect();
        config.start.pins.insert(3, StartItem::Folder { name: "Evenings".into(), apps: vec!["games".into(), "photos".into(), "notes".into()] });
        Shot { name: name.into(), theme, config, state: demo::state(), bg: Size::new(1440., 500.), scale: 1. }
    }
    /// Lets the scene settle, hands it the events, and saves the picture.
    fn save(&self, dir: &str, s: &mut dyn Scene, at: impl Fn(Size) -> Point, events: &dyn Fn(&dyn Scene, &Cx) -> Vec<Event>) {
        let theme = Theme::builtin(self.theme);
        let cx = Cx { state: &self.state, config: &self.config, theme: &theme, backdrop: None, backdrop_origin: pt(0., 0.), monitor: self.bg };
        for _ in 0..180 {
            s.update(1. / 60., &cx);
        }
        for e in events(s, &cx) {
            s.event(&e, &cx);
        }
        let c = demo::render_on_desktop(s, &self.state, &self.config, &theme, at, self.bg, self.scale);
        c.save_png(format!("{dir}/{}.png", self.name)).expect("write png");
    }
}
fn none(_: &dyn Scene, _: &Cx) -> Vec<Event> {
    vec![]
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "shots".into());
    let filter = std::env::args().nth(2).unwrap_or_default();
    std::fs::create_dir_all(&dir).expect("output folder");
    let on = |n: &str| n.contains(&filter);
    let bar = || Taskbar::new(String::new(), true);
    let bottom = |bg: Size| move |z: Size| pt((bg.w - z.w) / 2., bg.h - z.h);

    for theme in ["ink", "paper", "prism", "moss", "eclipse", "spectrum"] {
        for (shape, sn) in [(Shape::Edge, "edge"), (Shape::Floating, "floating")] {
            let name = format!("bar-{sn}-{theme}");
            if !on(&name) {
                continue;
            }
            let mut s = Shot::new(&name, theme);
            s.bg = Size::new(1440., 260.);
            s.config.taskbar.shape = shape;
            let mut b = bar();
            // Hover the second app so that magnification and the tooltip show.
            s.config.taskbar.previews = false;
            s.save(&dir, &mut b, bottom(s.bg), &|b, cx| {
                let z = b.window(cx);
                vec![Event::Move(pt(z.w / 2. - 330., z.h - 24.))]
            });
        }
    }
    for (name, set, theme) in [
        ("bar-widgets-1", vec![TaskbarWidget::Music, TaskbarWidget::Battery, TaskbarWidget::GitHub], "ink"),
        ("bar-widgets-2", vec![TaskbarWidget::Weather, TaskbarWidget::Timer, TaskbarWidget::NextEvent], "prism"),
        ("bar-widgets-3", vec![TaskbarWidget::AgentStatus, TaskbarWidget::NetSpeed, TaskbarWidget::SystemStats], "paper"),
    ] {
        if !on(name) {
            continue;
        }
        let mut s = Shot::new(name, theme);
        s.bg = Size::new(1500., 200.);
        s.scale = 2.;
        s.config.taskbar.widgets = set;
        s.config.taskbar.shape = Shape::Floating;
        s.config.taskbar.show_battery_percent = true;
        s.state.keyboard_layouts = 2;
        s.save(&dir, &mut bar(), bottom(s.bg), &none);
    }
    for (name, side, shape, theme) in [
        ("bar-left", BarSide::Left, Shape::Edge, "ink"),
        ("bar-right", BarSide::Right, Shape::Floating, "paper"),
        ("bar-left-glass", BarSide::Left, Shape::Floating, "prism"),
    ] {
        if !on(name) {
            continue;
        }
        let mut s = Shot::new(name, theme);
        s.bg = Size::new(460., 900.);
        s.config.taskbar.side = side;
        s.config.taskbar.shape = shape;
        s.config.taskbar.previews = false;
        s.config.taskbar.widgets.push(TaskbarWidget::Battery);
        let bg = s.bg;
        let at = move |z: Size| pt(if side == BarSide::Left { 0. } else { bg.w - z.w }, (bg.h - z.h) / 2.);
        s.save(&dir, &mut bar(), at, &|b, cx| {
            let z = b.window(cx);
            vec![Event::Move(pt(if side == BarSide::Left { 24. } else { z.w - 24. }, z.h / 2. - 190.))]
        });
    }
    if on("bar-overflow") {
        let mut s = Shot::new("bar-overflow", "ink");
        s.bg = Size::new(1100., 420.);
        let base = s.state.taskbar.clone();
        s.state.taskbar = (0..24).map(|i| TaskGroup { id: format!("{i}"), name: format!("App {i}"), ..base[i % base.len()].clone() }).collect();
        let mut b = bar();
        s.save(&dir, &mut b, bottom(s.bg), &|b, cx| {
            let z = b.window(cx);
            // The "..." button, left of the separator before the cover.
            let p = pt(406. - (1100. - z.w) / 2., z.h - 20.);
            vec![Event::Move(p), Event::Down(p, Button::Left), Event::Up(p, Button::Left)]
        });
    }

    for theme in ["ink", "paper", "prism", "moss", "eclipse"] {
        let centre = |bg: Size| move |z: Size| pt((bg.w - z.w) / 2., (bg.h - z.h) / 2.);
        let name = format!("start-{theme}");
        if on(&name) {
            let mut s = Shot::new(&name, theme);
            s.bg = Size::new(900., 720.);
            s.save(&dir, &mut Start::new(), centre(s.bg), &|_, _| vec![Event::Move(pt(360., 170.))]);
        }
        let name = format!("start-search-{theme}");
        if on(&name) {
            let mut s = Shot::new(&name, theme);
            s.bg = Size::new(900., 720.);
            s.state.search = search();
            s.save(&dir, &mut Start::new(), centre(s.bg), &|_, _| vec![Event::Text("ca".into())]);
        }
        let name = format!("palette-{theme}");
        if on(&name) {
            let mut s = Shot::new(&name, theme);
            s.bg = Size::new(900., 620.);
            s.save(&dir, &mut Palette::new(), centre(s.bg), &none);
        }
        let name = format!("menu-preview-{theme}");
        if on(&name) {
            let mut s = Shot::new(&name, theme);
            s.bg = Size::new(620., 260.);
            s.state.taskbar[1].windows[0].thumb = Some(page());
            s.save(&dir, &mut Preview::new("browser".into()), centre(s.bg), &|_, _| vec![Event::Move(pt(120., 100.))]);
            s.name = format!("menu-{theme}");
            s.bg = Size::new(420., 380.);
            let i = |l: &str, i| MenuItem::new(l, Action::Quit).icon(i);
            let mut off = i("Open file location", Icon::FolderOpen);
            off.action = None;
            let items = vec![
                i("New window", Icon::AppWindow),
                i("Run as administrator", Icon::Shield),
                off,
                i("Keep on top", Icon::Layers).checked(true).divider(),
                i("Unpin from taskbar", Icon::PinOff),
                i("Close all windows", Icon::CircleX).danger().divider(),
            ];
            s.save(&dir, &mut Menu::new(items), centre(s.bg), &|_, _| vec![Event::Move(pt(100., 80.))]);
        }
    }
    if on("start-folder") {
        let mut s = Shot::new("start-folder", "prism");
        s.bg = Size::new(900., 720.);
        s.scale = 2.;
        s.save(&dir, &mut Start::new(), |z| pt((900. - z.w) / 2., (720. - z.h) / 2.), &|_, _| {
            let p = pt(290. + 85. * 3. + 40., 180.);
            vec![Event::Down(p, Button::Left), Event::Up(p, Button::Left)]
        });
    }
    if on("palette-typed") {
        let mut s = Shot::new("palette-typed", "ink");
        s.bg = Size::new(900., 620.);
        s.scale = 2.;
        s.state.search = search();
        s.save(&dir, &mut Palette::new(), |z| pt((900. - z.w) / 2., 30.), &|_, _| vec![Event::Text("ca".into())]);
    }
    for (style, sn) in [(AltTabStyle::Ring, "ring"), (AltTabStyle::Fan, "fan"), (AltTabStyle::Flip3d, "flip")] {
        for (theme, n) in [("ink", 5), ("paper", 9)] {
            let name = format!("alttab-{sn}-{theme}");
            if !on(&name) {
                continue;
            }
            let mut s = Shot::new(&name, theme);
            s.bg = Size::new(1440., 810.);
            s.config.alt_tab.style = style;
            let icons: Vec<_> = s.state.apps.iter().map(|a| (a.name.clone(), a.icon.clone())).collect();
            let wins = (0..n)
                .map(|i| Win {
                    hwnd: i as isize + 1,
                    title: icons[i % icons.len()].0.clone(),
                    icon: icons[i % icons.len()].1.clone(),
                    thumb: (i % 3 == 1).then(page),
                    ..Default::default()
                })
                .collect();
            s.save(&dir, &mut AltTab::new(wins), |_| pt(0., 0.), &none);
        }
    }
}

fn search() -> SearchResults {
    let item = |t: &str, s: &str, kind| SearchItem { title: t.into(), subtitle: s.into(), kind, icon: None, action: Action::Launch(format!("C:\\{t}")) };
    SearchResults {
        query: "ca".into(),
        items: vec![
            item("Camera privacy", "Privacy & security", SearchKind::Setting),
            item("Captions", "Accessibility", SearchKind::Setting),
            item("Car insurance.pdf", "Documents", SearchKind::File),
            item("Cake recipe.docx", "Documents", SearchKind::File),
            item("call the bank before noon", "Copied from Notes", SearchKind::Clip),
        ],
    }
}
/// A drawn stand-in for a window's picture.
fn page() -> Image {
    let mut c = Canvas::new(640., 400., 1.);
    c.set_soft(true);
    c.fill_rect(c.bounds(), Color::hex(0xf6f4ef));
    c.fill_rect(rect(0., 0., 640., 44.), Color::hex(0x24324a));
    c.fill_rrect(rect(180., 10., 280., 24.), 12., Color::white(0.18));
    c.fill_rrect(rect(40., 80., 250., 250.), 14., Paint::vertical(rect(40., 80., 250., 250.), Color::hex(0xff9d6b), Color::hex(0x6d3ad0)));
    c.fill_rrect(rect(320., 84., 220., 22.), 6., Color::hex(0x24324a));
    for i in 0..8 {
        c.fill_rrect(rect(320., 128. + i as f32 * 24., 270. - (i * 37 % 90) as f32, 9.), 4., Color::hex(0xb9bcc6));
    }
    c.to_image()
}
