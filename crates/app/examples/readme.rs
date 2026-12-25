//! Draws the pictures for the README with sample data: `cargo run --release -p toplark --example readme -- <dir>`.
//! Everything is painted by the same code that paints the real desktop.
use std::path::PathBuf;
use toplark_gfx::*;
use toplark_ledge::Ledge;
use toplark_model::*;
use toplark_settings::Settings;
use toplark_shell::{AltTab, Palette, Start, Taskbar};
use toplark_widgets::{starter, DesktopWidget};

const SCREEN: Size = Size { w: 1600., h: 900. };

struct Desk {
    state: State,
    config: Config,
    theme: Theme,
    blurred: Backdrop,
    out: Canvas,
    size: Size,
    scale: f32,
}
impl Desk {
    fn new(theme: &str, size: Size, scale: f32) -> Desk {
        let mut config = Config { theme: theme.into(), ..Default::default() };
        config.taskbar.enabled = true;
        config.world_clocks = vec![WorldClock { label: "Tokyo".into(), offset_min: 540 }, WorldClock { label: "New York".into(), offset_min: -300 }];
        config.start.pins = ["explorer", "browser", "editor", "chat", "mail", "photos"].iter().map(|s| StartItem::App(s.to_string())).collect();
        config.start.pins.insert(3, StartItem::Folder { name: "Evenings".into(), apps: vec!["games".into(), "photos".into(), "notes".into()] });
        let wall = demo::wallpaper(size.w, size.h, 1.);
        let mut out = Canvas::new(size.w, size.h, scale);
        out.image_rect(&wall, out.bounds(), 1.);
        let blurred = Backdrop { image: blur_image(&wall, 4), size };
        Desk { state: demo::state(), config, theme: Theme::builtin(theme), blurred, out, size, scale }
    }
    fn cx(&self, o: Point, glass: bool) -> Cx<'_> {
        let backdrop = (glass || self.theme.glass.is_some()).then_some(&self.blurred);
        Cx { state: &self.state, config: &self.config, theme: &self.theme, backdrop, backdrop_origin: o, monitor: self.size }
    }
    /// Lets the scene settle, then paints it where `at` puts a window of its size.
    fn put(&mut self, s: &mut dyn Scene, glass: bool, at: impl Fn(Size) -> Point) {
        let mut c = Canvas::new(1., 1., self.scale);
        c.set_soft(self.config.finish == Finish::Soft);
        let mut pos = pt(0., 0.);
        for k in 0..150 {
            s.update(1. / 60., &self.cx(pos, glass));
            if k % 10 == 9 {
                let w = s.window(&self.cx(pos, glass));
                pos = at(w);
                c.reset(w.w, w.h, self.scale);
                s.draw(&mut c, &self.cx(pos, glass));
            }
        }
        let area = rect(pos.x, pos.y, c.px_width() as f32 / self.scale, c.px_height() as f32 / self.scale);
        self.out.image_rect(&c.to_image(), area, 1.);
    }
    fn widget(&mut self, kind: WidgetKind, x: f32, y: f32, set: impl Fn(&mut WidgetConfig)) {
        let mut w = starter(kind);
        w.id = 1;
        set(&mut w);
        self.config.widgets = vec![w.clone()];
        let glass = w.look == Look::Glass;
        self.put(&mut DesktopWidget::new(w), glass, |_| pt(x, y));
    }
    fn bar(&mut self) {
        let size = self.size;
        self.put(&mut Taskbar::new(String::new(), true), false, |z| pt((size.w - z.w) / 2., size.h - z.h));
    }
    fn ledge(&mut self, tab: Option<Tab>) {
        let (size, mut l) = (self.size, Ledge::new());
        if let Some(t) = tab {
            l.hold(true);
            l.open(t);
        }
        self.put(&mut l, false, |z| pt((size.w - z.w) / 2., 0.));
    }
    fn middle(&mut self, s: &mut dyn Scene, bottom: Option<f32>) {
        let size = self.size;
        self.put(s, false, |z| pt((size.w - z.w) / 2., bottom.map_or((size.h - z.h) / 2., |b| size.h - b - z.h)));
    }
    /// The widgets most pictures share.
    fn widgets(&mut self) {
        use WidgetKind::*;
        self.widget(DayClock, 50., 46., |_| {});
        self.widget(Weather, 50., 246., |_| {});
        self.widget(Todo, 50., 520., |_| {});
        self.widget(MusicCover, 1270., 40., |_| {});
        self.widget(Claude, 1240., 330., |_| {});
        self.widget(Batteries, 1240., 625., |_| {});
    }
}

/// A drawn stand-in for a window's picture.
fn page(paper: u32, ink: u32, a: u32, b: u32, kind: usize) -> Image {
    let mut c = Canvas::new(960., 600., 1.);
    c.fill_rect(c.bounds(), Color::hex(paper));
    c.fill_rect(rect(0., 0., 960., 56.), Color::hex(ink).alpha(0.12));
    c.fill_rrect(rect(300., 14., 360., 28.), 8., Color::hex(ink).alpha(0.12));
    let line = |c: &mut Canvas, x: f32, y: f32, w: f32, k: f32| c.fill_rrect(rect(x, y, w, 12.), 4., Color::hex(ink).alpha(k));
    let art = |c: &mut Canvas, r: Rect| c.fill_rrect(r, 10., Paint::vertical(r, Color::hex(a), Color::hex(b)));
    match kind {
        0 => (0..8).for_each(|i| art(&mut c, rect(60. + (i % 4) as f32 * 215., 100. + (i / 4) as f32 * 235., 195., 200.))),
        1 => {
            art(&mut c, rect(60., 100., 840., 220.));
            (0..9).for_each(|i| line(&mut c, 60. + (i % 3) as f32 * 290., 360. + (i / 3) as f32 * 34., 250. - (i * 37 % 90) as f32, 0.45));
        }
        2 => (0..15).for_each(|i| {
            let x = 110. + (i % 5 % 3) as f32 * 44.;
            line(&mut c, 50., 92. + i as f32 * 32., 26., 0.2);
            c.fill_rrect(rect(x, 92. + i as f32 * 32., 90. + (i * 53 % 120) as f32, 12.), 4., Color::hex(if i % 3 == 0 { a } else { b }));
            line(&mut c, x + 230., 92. + i as f32 * 32., 100. + (i * 71 % 260) as f32, 0.45);
        }),
        _ => (0..6).for_each(|i| {
            let x = if i % 2 == 0 { 60. } else { 420. };
            c.fill_rrect(rect(x, 86. + i as f32 * 82., 480., 62.), 14., Color::hex(if i % 2 == 0 { a } else { b }).alpha(0.85));
            c.fill_rrect(rect(x + 22., 110. + i as f32 * 82., 200. + (i * 61 % 200) as f32, 12.), 4., Color::white(0.85));
        }),
    }
    c.to_image()
}
fn windows(state: &State) -> Vec<Win> {
    let looks = [("Browser", 0xfaf7f0, 0x22304a, 0xff9d6b, 0x7a4bb0, 1), ("Code Editor", 0x14171f, 0xd7dcea, 0x6bc5ff, 0x9be08a, 2), ("Photos", 0x101214, 0xffffff, 0x2f9c95, 0x123f52, 0), ("Chat", 0xffffff, 0x20242c, 0x9aa4b5, 0x6d5ae6, 3), ("Mail", 0xf3f6fa, 0x1d2b3a, 0x8cc6ff, 0x2d6fb8, 1)];
    looks
        .iter()
        .enumerate()
        .map(|(i, l)| Win {
            hwnd: i as isize + 1,
            title: l.0.into(),
            icon: state.apps.iter().find(|a| a.name == l.0).and_then(|a| a.icon.clone()),
            thumb: Some(page(l.1, l.2, l.3, l.4, l.5)),
            ..Default::default()
        })
        .collect()
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "pictures".into()));
    std::fs::create_dir_all(&dir).expect("output folder");
    let save = |d: &Desk, n: &str| d.out.save_png(dir.join(format!("{n}.png"))).expect("write picture");
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut d = Desk::new("coal", SCREEN, 1.25);
            d.widgets();
            d.widget(WidgetKind::Calendar, 390., 300., |_| {});
            d.widget(WidgetKind::SystemStats, 700., 300., |_| {});
            d.widget(WidgetKind::FocusTimer, 700., 460., |_| {});
            d.widget(WidgetKind::AnalogClock, 1010., 300., |_| {});
            d.bar();
            d.ledge(Some(Tab::Music));
            save(&d, "desktop");
        });
        s.spawn(|| {
            let mut d = Desk::new("coal", SCREEN, 1.25);
            d.widgets();
            d.bar();
            d.ledge(None);
            let above = d.config.taskbar.height + 12.;
            d.middle(&mut Start::new(), Some(above));
            save(&d, "start");
            let mut d = Desk::new("coal", SCREEN, 1.25);
            d.widgets();
            d.bar();
            d.ledge(None);
            d.middle(&mut Palette::new(), None);
            save(&d, "palette");
        });
        s.spawn(|| {
            for (style, n) in [(AltTabStyle::Ring, "ring"), (AltTabStyle::Fan, "fan"), (AltTabStyle::Flip3d, "flip")] {
                let mut d = Desk::new("coal", SCREEN, 1.);
                d.config.alt_tab.style = style;
                let w = windows(&d.state);
                d.put(&mut AltTab::new(w), false, |_| pt(0., 0.));
                save(&d, &format!("alttab-{n}"));
            }
            let mut d = Desk::new("coal", Size::new(1100., 780.), 1.5);
            let mut p = Settings::new();
            d.config.widgets = vec![starter(WidgetKind::DayClock), starter(WidgetKind::Weather)];
            p.go("appearance");
            d.middle(&mut p, None);
            save(&d, "settings");
        });
        s.spawn(|| {
            use WidgetKind::*;
            let mut d = Desk::new("coal", Size::new(1540., 790.), 1.3);
            let mut put = |k, x, y, look, layout, color: &str, style| {
                d.widget(k, x, y, |w| (w.look, w.layout, w.style, w.color) = (look, layout, style, (!color.is_empty()).then(|| color.into())))
            };
            use DayClockStyle::*;
            put(DayClock, 40., 40., Look::Gradient, 0, "#2f9c7a", Almanac);
            put(Weather, 40., 226., Look::Paper, 0, "", Almanac);
            put(SystemStats, 40., 520., Look::Solid, 1, "#7a5bb0", Almanac);
            put(Weather, 482., 40., Look::Gradient, 2, "#7a4bb0", Almanac);
            put(SystemStats, 482., 210., Look::Blueprint, 0, "", Almanac);
            put(Calendar, 482., 390., Look::Auto, 0, "", Almanac);
            put(Weather, 925., 40., Look::Stamp, 1, "", Almanac);
            put(Batteries, 925., 210., Look::Glass, 0, "", Almanac);
            put(Todo, 925., 420., Look::Outline, 0, "#ffd27a", Almanac);
            put(SystemStats, 925., 612., Look::Solid, 2, "#e8a33d", Almanac);
            put(MusicCover, 1240., 40., Look::Auto, 0, "", Almanac);
            put(AnalogClock, 1240., 330., Look::Auto, 0, "", Almanac);
            put(WorldClock, 1212., 560., Look::Paper, 0, "", Almanac);
            save(&d, "widgets");
        });
        for id in ["coal", "paper", "prism", "moss", "eclipse", "spectrum"] {
            s.spawn(move || {
                let mut d = Desk::new(id, Size::new(1200., 675.), 1.);
                d.widget(WidgetKind::DayClock, 40., 60., |_| {});
                d.widget(WidgetKind::Weather, 40., 260., |_| {});
                d.widget(WidgetKind::MusicCover, 890., 60., |_| {});
                d.widget(WidgetKind::Calendar, 480., 200., |_| {});
                d.bar();
                d.ledge(None);
                save(&d, &format!("theme-{id}"));
                let mut d = Desk::new(id, Size::new(1200., 110.), 2.);
                d.config.taskbar.shape = if matches!(id, "coal" | "prism" | "eclipse") { Shape::Edge } else { Shape::Floating };
                d.config.taskbar.widgets.push(TaskbarWidget::Weather);
                d.config.taskbar.widgets.push(TaskbarWidget::Battery);
                d.bar();
                save(&d, &format!("bar-{id}"));
            });
        }
        s.spawn(|| {
            for t in [Tab::Music, Tab::Controls, Tab::Widgets, Tab::Clipboard, Tab::Shelf, Tab::Notifications, Tab::Stats, Tab::Claude, Tab::Deck] {
                let mut d = Desk::new("coal", Size::new(640., 300.), 1.5);
                d.ledge(Some(t));
                save(&d, &format!("ledge-{t:?}").to_lowercase());
            }
            // For the pictures of the phone's page.
            let d = Desk::new("coal", Size::new(10., 10.), 1.);
            let png = |i: &Image, n: String| std::fs::write(dir.join(n), i.to_png().expect("png")).expect("write picture");
            if let Some(a) = d.state.media.as_ref().and_then(|m| m.art.as_ref()) {
                png(a, "art.png".into());
            }
            for a in &d.state.apps {
                a.icon.iter().for_each(|i| png(i, format!("app-{}.png", a.name)));
            }
            png(&demo::wallpaper(1500., 640., 1.), "wall.png".into());
        });
    });
}
