//! Believable sample data for previews, tests and `toplark --demo`.
use crate::*;
use chrono::{Duration, Local};
use toplark_gfx::*;
use std::time::Instant;

/// Original sample cover: a ringed planet over dunes.
pub fn cover() -> Image {
    let mut c = Canvas::new(256., 256., 1.);
    c.fill_rect(c.bounds(), Paint::vertical(c.bounds(), Color::hex(0x0f5e63), Color::hex(0x9fd3c4)));
    // A paper boat on long swells.
    let swell = |y: f32, d: f32| PathBuilder::new().move_to(0., y).cubic_to(60., y - d, 110., y + d, 160., y).cubic_to(195., y - d * 0.8, 225., y - d * 0.4, 256., y + 4.).line_to(256., 256.).line_to(0., 256.).close().build();
    c.fill_path(&swell(150., 18.), Color::hex(0x2f8a86));
    let part = |c: &mut Canvas, p: &[(f32, f32)], col: u32| {
        let mut b = PathBuilder::new();
        b.move_to(p[0].0, p[0].1);
        for q in &p[1..] {
            b.line_to(q.0, q.1);
        }
        c.fill_path(&b.close().build(), Color::hex(col));
    };
    part(&mut c, &[(128., 66.), (92., 138.), (128., 138.)], 0xfff4df);
    part(&mut c, &[(128., 66.), (164., 138.), (128., 138.)], 0xf0d2a8);
    part(&mut c, &[(62., 138.), (194., 138.), (164., 174.), (92., 174.)], 0xe9764a);
    c.fill_path(&swell(168., 14.), Color::hex(0x14625f));
    c.fill_path(&swell(206., 20.), Color::hex(0x0b3c42));
    c.to_image()
}
/// Rounded app tile with a glyph.
pub fn app_icon(color: u32, i: Icon) -> Image {
    let mut c = Canvas::new(48., 48., 1.);
    let r = rect(3., 3., 42., 42.);
    let k = Color::hex(color);
    c.fill_rrect(r, 11., Paint::vertical(r, k.mix(Color::WHITE, 0.15), k.mix(Color::BLACK, 0.2)));
    c.icon(i, r.centered(24., 24.), 2.2, Color::WHITE);
    c.to_image()
}

pub fn state() -> State {
    let now = Local::now();
    let hist = |a: f32, b: f32, s: f32| (0..HISTORY).map(|i| a + b * (i as f32 * s).sin() + b * 0.4 * (i as f32 * s * 2.7).cos()).collect();
    let win = |hwnd, title: &str, group: &str| Win { hwnd, title: title.into(), group: group.into(), ..Default::default() };
    let apps = [
        ("explorer", "File Explorer", 0xf2b233, Icon::Folder),
        ("browser", "Browser", 0x3b82f6, Icon::Globe),
        ("editor", "Code Editor", 0x0ea5e9, Icon::Code),
        ("chat", "Chat", 0x6d5dfc, Icon::MessageCircle),
        ("games", "Game Library", 0x334155, Icon::Gamepad2),
        ("mail", "Mail", 0x2563eb, Icon::Send),
        ("photos", "Photos", 0xdb2777, Icon::Image),
        ("terminal", "Terminal", 0x1f2937, Icon::Terminal),
        ("calendar", "Calendar", 0xef4444, Icon::Calendar),
        ("notes", "Notes", 0xeab308, Icon::StickyNote),
    ];
    let icon = |id: &str| apps.iter().find(|a| a.0 == id).map(|a| app_icon(a.2, a.3));
    let group = |id: &str, wins: Vec<Win>, active: bool, badge: u32| TaskGroup {
        id: id.into(),
        name: apps.iter().find(|a| a.0 == id).map_or(id, |a| a.1).into(),
        icon: icon(id),
        pinned: true,
        windows: wins,
        active,
        badge,
        ..Default::default()
    };
    let windows = vec![
        win(1, "Release notes - Browser", "browser"),
        win(2, "toplark - Code Editor", "editor"),
        win(3, "Documents", "explorer"),
        win(4, "General - Chat", "chat"),
        win(5, "Terminal", "terminal"),
    ];
    let note = |id, app: &str, color, i, title: &str, body: &str, mins| Notification {
        id,
        app: app.into(),
        icon: Some(app_icon(color, i)),
        title: title.into(),
        body: body.into(),
        time: now - Duration::minutes(mins),
        action: None,
    };
    let clip = |id, data, pinned, mins, source: &str| Clip { id, data, pinned, time: now - Duration::minutes(mins), source: source.into() };
    let agent = |id: &str, tool: &str, title: &str, detail: &str, project: &str, status, s| Agent {
        id: id.into(),
        tool: tool.into(),
        title: title.into(),
        detail: detail.into(),
        project: project.into(),
        status,
        since: now - Duration::seconds(s),
    };
    let claude = {
        let session = |id: &str, title: &str, detail: &str, project: &str, status, s, model: &str, context| ClaudeSession {
            agent: agent(&format!("{CLAUDE_ID}{id}"), "Claude Code", title, detail, project, status, s),
            folder: format!("C:\\Code\\{project}").into(),
            model: model.into(),
            context: Some(context),
            pid: Some(4242),
        };
        Claude {
            found: true,
            connected: true,
            sessions: vec![
                session("1", "Teach the tide table about leap years", "Wants to run a command", "tidebook", AgentStatus::NeedsYou, 12, "Opus 4.6", 0.38),
                session("2", "Cache map tiles on disk", "Editing tiles.rs", "wayfinder", AgentStatus::Working, 184, "Opus 4.6", 0.61),
                session("3", "Rename the birdsong fields", "Finished", "fieldnotes", AgentStatus::Done, 610, "Sonnet 4.6", 0.17),
            ],
            week: [182_000, 96_400, 240_800, 310_200, 58_000, 12_300, 204_600],
            today: ClaudeUsage { sessions: 6, prompts: 41, tokens_in: 88_200, tokens_out: 204_600, tokens_cached: 6_410_000 },
            limits: vec![
                ClaudeLimit { label: "5 hours".into(), used: 0.36, resets: Some(now + Duration::minutes(134)) },
                ClaudeLimit { label: "7 days".into(), used: 0.51, resets: Some(now + Duration::days(3)) },
            ],
        }
    };
    let day = now.date_naive();
    let qr: Vec<bool> = (0..29 * 29)
        .map(|i| {
            let (x, y) = (i % 29, i / 29);
            let finder = |fx: i32, fy: i32| {
                let (dx, dy) = ((x - fx - 3).abs().max((y - fy - 3).abs()), 0);
                (dx <= 3).then_some(dx + dy != 2)
            };
            finder(0, 0).or(finder(22, 0)).or(finder(0, 22)).unwrap_or((x * 7 + y * 13 + x * y) % 3 == 0)
        })
        .collect();
    let mut state = State {
        media: Some(Media {
            session: "demo".into(),
            app_name: "Music".into(),
            app_icon: Some(app_icon(0x16a34a, Icon::EighthNotes)),
            title: "Low Tide".into(),
            artist: "The Long Exposure".into(),
            album: "Perihelion".into(),
            art: Some(cover()),
            playing: true,
            position: 43.,
            duration: 214.,
            at: Instant::now(),
            rate: 1.,
            can_next: true,
            can_prev: true,
            can_seek: true,
        }),
        lyrics: Lyrics {
            key: "Low Tide|The Long Exposure".into(),
            synced: true,
            lines: ["Boots by the door and salt on the stair", "The water went out and forgot the way back", "We counted the boats asleep on the sand", "Kettle on, somebody's home", "Leave the lamp in the window"]
                .iter()
                .enumerate()
                .map(|(i, l)| (36. + i as f64 * 6., l.to_string()))
                .collect(),
        },
        spectrum: (0..16).map(|i| 0.25 + 0.6 * ((i * i) as f32 * 0.7).sin().abs()).collect(),
        audio: Audio {
            volume: 0.62,
            outputs: vec![Device { id: "a".into(), name: "Speakers".into(), selected: true }, Device { id: "b".into(), name: "Headphones".into(), selected: false }],
            inputs: vec![Device { id: "m".into(), name: "Microphone".into(), selected: true }],
            mic_volume: 0.8,
            mic_level: 0.45,
            out_level: 0.6,
            apps: vec![
                AppVolume { pid: 10, name: "Music".into(), icon: Some(app_icon(0x16a34a, Icon::EighthNotes)), volume: 0.8, muted: false },
                AppVolume { pid: 11, name: "Browser".into(), icon: icon("browser"), volume: 0.5, muted: false },
                AppVolume { pid: 12, name: "Chat".into(), icon: icon("chat"), volume: 1., muted: true },
            ],
            ..Default::default()
        },
        stats: Stats {
            cpu: 21.,
            cpu_temp: Some(58.),
            cores: (0..16).map(|i| 12. + 60. * (i as f32 * 1.3).sin().abs()).collect(),
            cpu_name: "8-core processor".into(),
            gpu: Some(38.),
            gpu_temp: Some(61.),
            gpu_name: "Graphics card".into(),
            vram_used: 3 << 30,
            vram_total: 12 << 30,
            ram_used: 17 << 30,
            ram_total: 32 << 30,
            net_down: 1_430_000.,
            net_up: 82_000.,
            disk_read: 5_200_000.,
            disk_write: 910_000.,
            disks: vec![("C:".into(), 412 << 30, 931 << 30), ("D:".into(), 1210 << 30, 1863 << 30)],
            top: [("Game Library", 9.2, 812), ("Browser", 6.1, 2310), ("Code Editor", 3.4, 1180), ("Music", 0.9, 240), ("Chat", 0.6, 520)]
                .iter()
                .enumerate()
                .map(|(i, p)| Process { pid: 100 + i as u32, name: p.0.into(), cpu: p.1, ram: p.2 << 20 })
                .collect(),
            uptime: 93_600,
            cpu_hist: hist(22., 11., 0.31),
            gpu_hist: hist(36., 16., 0.17),
            ram_hist: hist(53., 1.5, 0.1),
            net_hist: hist(1.2e6, 8e5, 0.4),
        },
        controls: Controls {
            brightness: Some(0.7),
            wifi: Some(true),
            wifi_name: "Home".into(),
            bluetooth: Some(true),
            night_light: Some(false),
            focus_assist: Some(false),
            power_plans: vec![("b".into(), "Balanced".into(), true), ("h".into(), "High performance".into(), false)],
            ..Default::default()
        },
        batteries: vec![
            Battery { name: "Laptop".into(), kind: BatteryKind::Pc, percent: 82, charging: true },
            Battery { name: "Headphones".into(), kind: BatteryKind::Headphones, percent: 64, charging: false },
            Battery { name: "Mouse".into(), kind: BatteryKind::Mouse, percent: 18, charging: false },
        ],
        taskbar: vec![
            group("explorer", vec![windows[2].clone()], false, 0),
            group("browser", vec![windows[0].clone(), win(6, "Inbox - Browser", "browser")], true, 0),
            group("editor", vec![windows[1].clone()], false, 0),
            group("chat", vec![windows[3].clone()], false, 3),
            group("games", vec![], false, 0),
            TaskGroup { pinned: false, progress: Some(0.4), ..group("terminal", vec![windows[4].clone()], false, 0) },
        ],
        tray: [(0x7c3aed, Icon::Shield, true), (0x059669, Icon::Cloud, true), (0x475569, Icon::Cpu, false), (0xb45309, Icon::Rocket, false)]
            .iter()
            .enumerate()
            .map(|(i, t)| TrayIcon { id: i.to_string(), tooltip: format!("Tray app {}", i + 1), icon: Some(app_icon(t.0, t.1)), promoted: t.2 })
            .collect(),
        apps: apps.iter().map(|a| App { id: a.0.into(), name: a.1.into(), icon: Some(app_icon(a.2, a.3)), path: None }).collect(),
        recent_files: ["Seed list.xlsx", "Letter to Ines.docx", "Timelapse.mp4"].iter().map(|f| std::path::PathBuf::from("C:\\Users\\You\\Documents").join(f)).collect(),
        notifications: vec![
            note(1, "Chat", 0x6d5dfc, Icon::MessageCircle, "Ines", "The ferry leaves at ten past. Bring a warm jumper!", 0),
            note(2, "Builds", 0xdc2626, Icon::Terminal, "Nightly build is ready", "Everything passed on the first try", 6),
            note(3, "Mail", 0x2563eb, Icon::Send, "Your seeds have been posted", "Tomatoes, chard and two kinds of basil", 42),
            note(4, "Chat", 0x6d5dfc, Icon::MessageCircle, "Tomek", "Found the recipe, it was in the blue book", 95),
        ],
        clips: vec![
            clip(1, ClipData::Text("Leave the gate on the latch, the neighbour feeds the hens around six.".into()), false, 0, "Notes"),
            clip(2, ClipData::Link("https://www.rust-lang.org/learn".into()), true, 3, "Browser"),
            clip(3, ClipData::Image { thumb: cover(), w: 1024, h: 1024 }, false, 12, "Photos"),
            clip(4, ClipData::Files(vec!["C:\\Work\\Allotment plan.pdf".into(), "C:\\Work\\Herbs.png".into()]), false, 30, "File Explorer"),
            clip(5, ClipData::Text("#ff9d6b".into()), false, 55, "Code Editor"),
        ],
        snippets: vec![Snippet { id: 1, name: "Sign-off".into(), text: "Best,\nSam - {date}".into() }],
        shelf: vec![
            ShelfItem { path: "C:\\Work\\Allotment plan.pdf".into(), is_dir: false, size: 184_320, thumb: None },
            ShelfItem { path: "C:\\Work\\Coast walk".into(), is_dir: true, size: 0, thumb: None },
            ShelfItem { path: "C:\\Work\\cover.png".into(), is_dir: false, size: 912_000, thumb: Some(cover()) },
        ],
        share: None,
        deck: Deck {
            on: true,
            url: "http://192.168.1.20:47312/d/k7w2".into(),
            qr,
            qr_size: 29,
            phones: vec![Phone { id: "p".into(), name: "Pixel".into(), allowed: Some(true), connected: true }],
        },
        todos: [("Oil the bike chain", false), ("Return library books", false), ("Sharpen the knives", true)]
            .iter()
            .enumerate()
            .map(|(i, t)| Todo { id: i as u64 + 1, text: t.0.into(), done: t.1 })
            .collect(),
        note: "Paint for the shed:\nmoss green, two tins".into(),
        reminders: vec![
            Reminder { id: 1, text: "Take the bread out".into(), due: now + Duration::minutes(12), repeat: Repeat::Weekly, ringing: false },
            Reminder { id: 2, text: "Ring the bike shop".into(), due: now + Duration::hours(3), repeat: Repeat::Never, ringing: false },
        ],
        timer: Timer { running: true, left: 17 * 60 + 24, done_today: 3, ..Default::default() },
        weather: Some(Weather {
            place: "Bergen".into(),
            temp: 11.6,
            feels: 9.,
            high: 13.,
            low: 7.,
            sky: Sky::PartlyCloudy,
            is_day: true,
            humidity: 71,
            wind_kmh: 14.,
            sunrise: day.and_hms_opt(7, 12, 0).unwrap().and_local_timezone(Local).earliest().unwrap_or(now),
            sunset: day.and_hms_opt(18, 3, 0).unwrap().and_local_timezone(Local).earliest().unwrap_or(now),
            hourly: (0..12).map(|i| ((9 + i) % 24, 8. + (i as f32 * 0.5).sin() * 5., if i > 7 { Sky::Rain } else { Sky::PartlyCloudy })).collect(),
            daily: (0..5).map(|i| (day + Duration::days(i), 13. - i as f32, 7. - i as f32 * 0.5, if i == 2 { Sky::Rain } else { Sky::Clear })).collect(),
        }),
        air: Some(AirQuality { aqi: 32, pm25: 8.1, pm10: 14.2 }),
        events: vec![
            CalendarEvent { title: "Choir practice".into(), start: now + Duration::minutes(50), end: now + Duration::minutes(110), all_day: false, location: "Harbour hall".into() },
            CalendarEvent { title: "Supper at the Olsens".into(), start: now + Duration::hours(6), end: now + Duration::hours(8), all_day: false, location: String::new() },
        ],
        agents: vec![agent("codex:2", "Codex", "Retry failed uploads", "Editing queue.rs", "postbox", AgentStatus::Working, 240)],
        agent_limits: vec![("Codex".into(), 0.18)],
        chat: [("claypot_ana", "#ff8ad4", "the kiln shot looks so good"), ("orbitdan", "#7fdcff", "which glaze is that one?"), ("mossy", "#63e6b5", "hello from Lisbon")]
            .iter()
            .map(|m| ChatMessage { user: m.0.into(), color: m.1.into(), text: m.2.into() })
            .collect(),
        github: Some(GitHub { user: "you".into(), days: (0..70).map(|i| ((i * i * 7) % 11) as u32 / 2).collect(), today: 4 }),
        rates: vec![("USD>EUR".into(), 0.92)],
        pings: vec![("1.1.1.1".into(), Some(11.4))],
        screen_time: vec![("Code Editor".into(), 9200), ("Browser".into(), 5400), ("Chat".into(), 1900)],
        windows,
        keyboard_layout: "ENG".into(),
        keyboard_layouts: 1,
        ..Default::default()
    };
    state.apply(Update::Claude(Box::new(claude)));
    state
}

/// A picture standing in for a desktop: hills in the mist before sunrise.
pub fn wallpaper(w: f32, h: f32, scale: f32) -> Image {
    let mut c = Canvas::new(w, h, scale);
    let sky = vec![(0., Color::hex(0x1d2b3a)), (0.38, Color::hex(0x5b5f73)), (0.62, Color::hex(0xc98f74)), (0.78, Color::hex(0xf2c48f)), (1., Color::hex(0xf6d9ae))];
    c.fill_rect(c.bounds(), Paint::Linear { from: pt(0., 0.), to: pt(0., h * 0.8), stops: sky });
    let sun = pt(w * 0.64, h * 0.6);
    let glow = Color::hex(0xffe0ae);
    c.fill_circle(sun, h * 0.55, Paint::Radial { center: sun, radius: h * 0.55, stops: vec![(0., glow.alpha(0.6)), (0.3, glow.alpha(0.24)), (1., glow.alpha(0.))] });
    c.fill_circle(sun, h * 0.045, Color::hex(0xfff0cf));
    // Ridges, the nearest darkest; mist gathers at the foot of each.
    for i in 0..5 {
        let k = i as f32 / 4.;
        let base = h * (0.6 + 0.1 * i as f32);
        let mut b = PathBuilder::new();
        b.move_to(0., h);
        for x in 0..=80 {
            let u = x as f32 / 80.;
            let f = i as f32 * 1.7;
            let y = (u * (5. + 1.3 * f) + f * 2.1).sin() * 0.034 + (u * (13. + f) + f).sin() * 0.013 + (u * 41. + f * 5.).sin() * 0.003;
            b.line_to(u * w, base - y * h);
        }
        b.line_to(w, h).close();
        let near = Color::hex(0x9a7a78).mix(Color::hex(0x16232b), k.sqrt());
        let r = rect(0., base - h * 0.05, w, h * 0.22);
        c.fill_path(&b.build(), Paint::vertical(r, near, near.mix(Color::hex(0xe6b795), 0.4 * (1. - k))));
    }
    for (x, y, s) in [(0.3, 0.3, 1.), (0.335, 0.27, 0.7), (0.36, 0.315, 0.8), (0.27, 0.262, 0.55)] {
        let (o, s) = (pt(w * x, h * y), h.min(w * 0.5) * 0.012 * s);
        let wing = PathBuilder::new().move_to(o.x - s * 1.6, o.y - s * 0.5).quad_to(o.x - s * 0.7, o.y - s, o.x, o.y).quad_to(o.x + s * 0.7, o.y - s, o.x + s * 1.6, o.y - s * 0.5).build();
        c.stroke_path(&wing, (s * 0.2).max(1.), Color::hex(0x15202a).alpha(0.75));
    }
    c.to_image()
}

/// Renders a scene over the sample desktop, for previews: settles animations, then draws.
/// `at` places the scene's window; `bg` is the desktop's logical size.
pub fn render_on_desktop(s: &mut dyn Scene, state: &State, config: &Config, theme: &Theme, at: impl Fn(Size) -> Point, bg: Size, scale: f32) -> Canvas {
    let wall = wallpaper(bg.w, bg.h, 1.);
    let bd = Backdrop { image: blur_image(&wall, 4), size: bg };
    let mk = |origin| Cx { state, config, theme, backdrop: theme.glass.is_some().then_some(&bd), backdrop_origin: origin, monitor: bg };
    for _ in 0..180 {
        s.update(1. / 60., &mk(pt(0., 0.)));
    }
    let size = s.window(&mk(pt(0., 0.)));
    let o = at(size);
    let mut sc = Canvas::new(size.w, size.h, scale);
    s.draw(&mut sc, &mk(o));
    // Drawn twice because scenes may learn their layout while drawing.
    sc.reset(size.w, size.h, scale);
    s.draw(&mut sc, &mk(o));
    let mut out = Canvas::new(bg.w, bg.h, scale);
    out.image_rect(&wall, rect(0., 0., bg.w, bg.h), 1.);
    out.image_rect(&sc.to_image(), rect(o.x, o.y, sc.px_width() as f32 / scale, sc.px_height() as f32 / scale), 1.);
    out
}
