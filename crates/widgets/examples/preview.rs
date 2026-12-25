//! Renders every widget to PNG: `cargo run -p toplark-widgets --example preview -- <folder> [theme] [scale]`.
use toplark_gfx::*;
use toplark_model::{demo, *};
use toplark_widgets::{kind_name, starter, DesktopWidget, Tile};

fn cx<'a>(state: &'a State, config: &'a Config, theme: &'a Theme) -> Cx<'a> {
    Cx { state, config, theme, backdrop: None, backdrop_origin: pt(0., 0.), monitor: Size::new(1600., 900.) }
}

/// Ledge-sized cards in a grid.
fn tiles(state: &State, config: &Config, theme: &Theme, size: Size, cols: usize, scale: f32) -> Canvas {
    let n = WidgetKind::ALL.len();
    let (cw, ch) = (size.w + 16., size.h + 30.);
    let mut c = Canvas::new(cw * cols as f32 + 16., ch * n.div_ceil(cols) as f32 + 16., scale);
    c.set_soft(true);
    c.fill_rect(c.bounds(), theme.surface);
    let cx = cx(state, config, theme);
    for (i, k) in WidgetKind::ALL.iter().enumerate() {
        let r = rect(16. + (i % cols) as f32 * cw, 24. + (i / cols) as f32 * ch, size.w, size.h);
        c.text(kind_name(*k), r.x, r.y - 16., &TextStyle::new(10., theme.text_faint));
        toplark_ui::card(&mut c, r, 10., theme, 0.);
        let mut cfg = starter(*k);
        match k {
            WidgetKind::Countdown => cfg.text = "2027-06-12 Summer trip".into(),
            WidgetKind::SiteCheck => cfg.text = "example.com".into(),
            _ => {}
        }
        let mut t = Tile::new(cfg);
        for _ in 0..60 {
            t.update(1. / 60., &cx);
        }
        t.draw(&mut c, r, &cx);
    }
    c
}

/// Widgets on the sample desktop at their own size.
fn desktop(state: &State, config: &Config, theme: &Theme, scale: f32, list: Vec<(WidgetConfig, f32, f32)>) -> Canvas {
    let low = list.iter().map(|w| w.2).fold(0., f32::max);
    let right = list.iter().map(|w| w.1).fold(0., f32::max);
    let bg = Size::new(1440_f32.max(right + 290.), 900_f32.max(low + if right > 1200. { 170. } else { 330. }));
    let wall = demo::wallpaper(bg.w, bg.h, 1.);
    let mut out = Canvas::new(bg.w, bg.h, scale);
    out.set_soft(true);
    out.image_rect(&wall, out.bounds(), 1.);
    let bd = Backdrop { image: blur_image(&wall, 4), size: bg };
    for (mut cfg, x, y) in list {
        cfg.id = 1;
        let config = Config { widgets: vec![cfg.clone()], ..config.clone() };
        let mut w = DesktopWidget::new(cfg);
        let cx = Cx { state, config: &config, theme, backdrop: (theme.glass.is_some() || config.widgets[0].look == Look::Glass).then_some(&bd), backdrop_origin: pt(x, y), monitor: bg };
        for _ in 0..90 {
            w.update(1. / 60., &cx);
        }
        let s = w.window(&cx);
        let mut c = Canvas::new(s.w, s.h, scale);
        c.set_soft(true);
        w.draw(&mut c, &cx);
        out.image_rect(&c.to_image(), rect(x, y, c.px_width() as f32 / scale, c.px_height() as f32 / scale), 1.);
    }
    out
}

fn main() {
    let mut a = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(a.next().unwrap_or_else(|| ".".into()));
    let theme = Theme::builtin(&a.next().unwrap_or_else(|| "ink".into()));
    let scale: f32 = a.next().and_then(|s| s.parse().ok()).unwrap_or(1.);
    std::fs::create_dir_all(&dir).expect("folder");
    let mut state = demo::state();
    state.pings.push(("example.com".into(), Some(83.)));
    let config = Config { world_clocks: vec![toplark_model::WorldClock { label: "Tokyo".into(), offset_min: 540 }, toplark_model::WorldClock { label: "New York".into(), offset_min: -300 }], ..Default::default() };
    let save = |c: Canvas, n: &str| c.save_png(dir.join(format!("{n}-{}-{scale}x.png", theme.id))).expect("write");
    save(tiles(&state, &config, &theme, Size::new(231., 80.), 5, scale), "tiles-small");
    save(tiles(&state, &config, &theme, Size::new(280., 280.), 6, scale), "tiles-large");
    save(tiles(&State::default(), &Config::default(), &theme, Size::new(231., 80.), 5, scale), "tiles-empty");
    use WidgetKind::*;
    let w = |k, x, y| (starter(k), x, y);
    let set = |k, x, y, f: fn(&mut WidgetConfig)| {
        let mut c = starter(k);
        f(&mut c);
        (c, x, y)
    };
    let one = vec![
        w(DayClock, 40., 30.),
        w(Weather, 40., 220.),
        w(WorldClock, 40., 484.),
        w(Batteries, 40., 640.),
        w(DayProgress, 40., 816.),
        w(SystemStats, 355., 220.),
        w(Todo, 355., 372.),
        w(TopProcesses, 355., 535.),
        w(AirQuality, 355., 720.),
        w(Currency, 355., 840.),
        w(Calendar, 655., 40.),
        w(ScreenTime, 655., 375.),
        w(FocusTimer, 655., 560.),
        w(Note, 655., 675.),
        w(Calculator, 935., 40.),
        w(SunMoon, 935., 362.),
        w(WidgetKind::Claude, 935., 532.),
        w(MusicCover, 1245., 40.),
        w(SpinningRecord, 1245., 330.),
        w(AnalogClock, 1275., 510.),
    ];
    save(desktop(&state, &config, &theme, scale, one), "desktop");
    let styles = DayClockStyle::ALL.iter().enumerate().map(|(i, s)| {
        let mut c = starter(DayClock);
        c.style = *s;
        (c, 40. + (i % 2) as f32 * 520., 30. + (i / 2) as f32 * 200.)
    });
    let mut two: Vec<_> = styles.collect();
    two.extend([
        set(Text, 560., 860., |c| c.text = "Kettle first".into()),
        set(Text, 560., 700., |c| {
            c.text = "Toplark".into();
            c.style = DayClockStyle::Ribbon;
            c.scale = 1.6;
        }),
        set(Text, 40., 860., |c| {
            c.text = "hello, world".into();
            c.style = DayClockStyle::Minimal;
            c.color = Some("#ffb347".into());
        }),
        w(Visualizer, 1040., 40.),
        w(PlainWeather, 1040., 200.),
        w(Ping, 1040., 330.),
        set(Countdown, 1040., 450., |c| c.text = "2027-06-12 Summer trip".into()),
        set(SiteCheck, 1040., 580., |c| c.text = "example.com".into()),
        set(DayClock, 1000., 720., |c| {
            c.scale = 0.8;
            c.color = Some("#ff4d4d".into());
        }),
    ]);
    save(desktop(&state, &config, &theme, scale, two), "desktop2");
    let grid = |list: Vec<WidgetConfig>, cols: usize, w: f32, h: f32| list.into_iter().enumerate().map(|(i, c)| (c, 24. + (i % cols) as f32 * w, 20. + (i / cols) as f32 * h)).collect::<Vec<_>>();
    // Every arrangement of every kind, then every look, lettering and corner.
    let mut all = vec![];
    for k in WidgetKind::ALL.iter().filter(|k| toplark_widgets::layouts(**k).len() > 1) {
        for i in 0..toplark_widgets::layouts(*k).len() {
            let mut c = starter(*k);
            c.layout = i as u8;
            c.scale = 0.75;
            if *k == Countdown {
                c.text = "2027-06-12 Summer trip".into();
            }
            all.push(c);
        }
    }
    save(desktop(&state, &config, &theme, scale, grid(all, 4, 350., 260.)), "layouts");
    let colours = ["#e8a33d", "#3f8f7a", "#d9577a", "#4a6fd1", "#f0e2c0", "#7a5bb0"];
    let mut all = vec![];
    for (i, l) in Look::ALL.iter().enumerate() {
        for (j, k) in [Weather, SystemStats, DayClock].into_iter().enumerate() {
            let mut c = starter(k);
            c.look = *l;
            c.layout = if k == DayClock { 0 } else { (i % 3) as u8 };
            c.scale = 0.9;
            c.style = DayClockStyle::ALL[(i + j) % DayClockStyle::ALL.len()];
            if matches!(l, Look::Solid | Look::Gradient | Look::Outline) {
                c.color = Some(colours[(i + j) % 6].into());
            }
            all.push(c);
        }
    }
    for (i, f) in Face::ALL.iter().enumerate() {
        let mut c = starter([Batteries, WorldClock, SunMoon, Todo][i]);
        (c.face, c.corners, c.opacity) = (*f, Corners::ALL[i], [1., 0.85, 0.65, 0.45][i]);
        all.push(c);
    }
    save(desktop(&state, &config, &theme, scale, grid(all, 3, 470., 250.)), "looks");
    // Claude before our hooks are in place.
    let mut busy = state.clone();
    busy.claude = Default::default();
    busy.claude.found = true;
    save(desktop(&busy, &config, &theme, scale, vec![w(WidgetKind::Claude, 20., 20.)]), "claude-unconnected");
}
