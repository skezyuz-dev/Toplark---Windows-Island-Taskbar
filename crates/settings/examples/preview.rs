//! cargo run -p toplark-settings --example preview -- <dir> [theme] [scale] [page or ?search]...
use toplark_gfx::*;
use toplark_model::*;
use toplark_settings::Settings;

const PAGES: &[&str] = &["general", "appearance", "ledge", "taskbar", "start", "widgets", "wallpaper", "games", "clipboard", "music", "weather", "notifications", "phone", "claude", "agents", "shortcuts", "about"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.first().map_or(".", |s| s);
    let theme_id = args.get(1).map_or("ink", |s| s);
    let scale: f32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1.);
    let wanted: Vec<&str> = if args.len() > 3 { args[3..].iter().map(|s| s.as_str()).collect() } else { PAGES.to_vec() };
    std::fs::create_dir_all(dir).expect("folder for the pictures");
    let state = demo::state();
    let mut config = Config { theme: theme_id.into(), ..Default::default() };
    config.weather.place = "Bergen".into();
    config.widgets = [WidgetKind::DayClock, WidgetKind::Photo].iter().enumerate().map(|(i, k)| WidgetConfig { id: i as u64 + 1, kind: *k, ..Default::default() }).collect();
    let theme = Theme::resolve(theme_id, &[]);
    let bg = Size::new(1100., 780.);
    for page in wanted {
        let mut s = Settings::new();
        if let Some(q) = page.strip_prefix('?') {
            let cx = Cx { state: &state, config: &config, theme: &theme, backdrop: None, backdrop_origin: pt(0., 0.), monitor: bg };
            s.event(&Event::Text(q.into()), &cx);
        }
        s.go(page);
        let c = demo::render_on_desktop(&mut s, &state, &config, &theme, |z| pt((bg.w - z.w) / 2., (bg.h - z.h) / 2.), bg, scale);
        let name = page.trim_start_matches('?');
        c.save_png(format!("{dir}/{name}-{theme_id}-{scale}x.png")).expect("write picture");
    }
}
