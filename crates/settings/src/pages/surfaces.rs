//! Ledge, Taskbar, Start, Widgets.
use super::parse;
use crate::spec::*;
use toplark_model::*;
use toplark_gfx::Icon;
use toplark_widgets::*;
use std::rc::Rc;

pub fn tab_name(t: Tab) -> (&'static str, toplark_gfx::Icon) {
    use toplark_gfx::Icon as I;
    match t {
        Tab::Music => ("Music", I::EighthNotes),
        Tab::Web => ("Websites", I::AppWindow),
        Tab::Notifications => ("Notifications", I::Bell),
        Tab::Chat => ("Twitch chat", I::Radio),
        Tab::Agents => ("Coding agents", I::Bot),
        Tab::Shelf => ("File shelf", I::Layers),
        Tab::Clipboard => ("Clipboard", I::Clipboard),
        Tab::Widgets => ("Widgets", I::LayoutDashboard),
        Tab::Controls => ("Quick controls", I::SlidersHorizontal),
        Tab::Stats => ("PC stats", I::Activity),
        Tab::Launcher => ("Launcher", I::Rocket),
        Tab::Deck => ("Phone remote", I::Smartphone),
        Tab::Call => ("Calls", I::Phone),
        Tab::Reminders => ("Reminders", I::AlarmClock),
        Tab::Claude => ("Coding sessions", I::Code),
    }
}
fn shape_name(s: Shape) -> &'static str {
    match s {
        Shape::Edge => "Attached",
        Shape::Floating => "Floating",
    }
}
fn ledge_side(s: LedgeSide) -> &'static str {
    match s {
        LedgeSide::Top => "Top",
        LedgeSide::Left => "Left",
        LedgeSide::Right => "Right",
    }
}
fn bar_side(s: BarSide) -> &'static str {
    match s {
        BarSide::Bottom => "Bottom",
        BarSide::Left => "Left",
        BarSide::Right => "Right",
    }
}
fn percent(v: f32) -> String {
    format!("{:.0}%", v * 100.)
}
/// Apps kept as ids, shown and added by name.
fn app_list(ids: &[String], cx: &Cx, get: fn(&mut Config) -> &mut Vec<String>) -> Control {
    list(
        ids.iter().map(|i| parse::app_name(i, cx.state)).collect(),
        "Name of an app",
        move |c, s, st| {
            let id = parse::app(s, st)?;
            if !get(c).contains(&id) {
                get(c).push(id);
            }
            Ok(())
        },
        move |c, i| drop_at(get(c), i),
    )
}

pub fn ledge(cx: &Cx) -> Vec<Section> {
    let i = &cx.config.ledge;
    let slot = |n: usize| {
        let label = ["Top left", "Top right", "Bottom left", "Bottom right"][n];
        Row::new(Id("ledge_widget", n as u64), label, "", Control::Choice {
            at: i.widgets.get(n).and_then(|k| WidgetKind::ALL.iter().position(|x| x == k)),
            options: WidgetKind::ALL.iter().map(|k| kind_name(*k).to_string()).collect(),
            set: Rc::new(move |v, cx| {
                edit(cx, |c| {
                    let Some(k) = WidgetKind::ALL.get(v) else { return };
                    let w = &mut c.ledge.widgets;
                    // Short lists come from older or hand-made files.
                    let have = w.len();
                    w.extend(LedgeConfig::default().widgets.into_iter().skip(have));
                    w[n] = *k;
                })
            }),
        }).words("widgets tab four")
    };
    vec![
        section("", vec![
            Row::new("ledge_on", "Show the ledge", "The small bar at the edge of the screen that opens into everything else.", toggle(i.enabled, |c, v| c.ledge.enabled = v)),
            Row::new("ledge_shape", "Shape", "Grown out of the screen's edge, or floating just off it.", choice(i.shape, Shape::ALL, shape_name, |c, v| c.ledge.shape = v)),
            Row::new("ledge_side", "Side of the screen", "", choice(i.side, LedgeSide::ALL, ledge_side, |c, v| c.ledge.side = v)).words("position edge"),
            Row::new("ledge_size", "Size", "", slider(i.size, (0.8, 1.4, 0.05), percent, |c, v| c.ledge.size = v)).words("scale bigger smaller"),
        ]),
        section("Behaviour", vec![
            Row::new("ledge_click", "Open with a click", "Off: pointing at it is enough.", toggle(i.open_on_click, |c, v| c.ledge.open_on_click = v)).words("hover"),
            Row::new("ledge_delay", "Wait before opening", "How long to point at it.", slider(i.open_delay, (0., 1., 0.02), |v| format!("{v:.2} s"), |c, v| c.ledge.open_delay = v)).words("hover delay"),
            Row::new("ledge_clock", "Clock when nothing is going on", "", toggle(i.show_clock_when_idle, |c, v| c.ledge.show_clock_when_idle = v)).words("time idle"),
            Row::new("ledge_max", "Step aside for maximised windows", "", toggle(i.hide_over_maximized, |c, v| c.ledge.hide_over_maximized = v)).words("hide full"),
        ]),
        section("Tabs", vec![Row::new("tabs", "", "", Control::Custom(Custom::LedgeTabs)).words("order reorder hide drag")]),
        section("Widgets tab", (0..4).map(slot).collect()),
        section("Launcher tab", vec![Row::new("launcher", "Apps", "Shown as big buttons on the Launcher tab.", app_list(&cx.config.launcher, cx, |c| &mut c.launcher)).words("shortcuts programs")]),
        section("Websites tab", vec![Row::new("sites", "Websites", "Each opens in a panel that opens beside the ledge.", list(
            cx.config.sites.iter().map(|s| format!("{}  {}", s.name, s.url.trim_start_matches("https://"))).collect(),
            "News https://example.com",
            |c, s, _| {
                let s = parse::site(s)?;
                if !c.sites.contains(&s) {
                    c.sites.push(s);
                }
                Ok(())
            },
            |c, i| drop_at(&mut c.sites, i),
        )).words("web browser pages")]),
        section("Chat tab", vec![Row::new("twitch", "Twitch channel", "Reads the channel's public chat without signing in. Empty means off.", text(&cx.config.twitch_channel, "channel name", |c, s| {
            c.twitch_channel = last_part(s).trim_start_matches('#').to_lowercase();
        })).words("stream live")]),
    ]
}
/// The name at the end of a profile address, or what was typed.
fn last_part(s: &str) -> &str {
    s.trim_end_matches('/').rsplit('/').next().unwrap_or("").trim_start_matches('@')
}

fn bar_widget(w: TaskbarWidget) -> &'static str {
    use TaskbarWidget::*;
    match w {
        None => "Nothing",
        Music => "Music",
        SystemStats => "CPU, GPU and RAM",
        Battery => "Battery",
        NetSpeed => "Network speed",
        Weather => "Weather",
        GitHub => "GitHub activity",
        Timer => "Focus timer",
        NextEvent => "Next event",
        AgentStatus => "Coding agents",
    }
}

pub fn taskbar(cx: &Cx) -> Vec<Section> {
    let t = &cx.config.taskbar;
    let slot = |n: usize| {
        Row::new(Id("bar_widget", n as u64), ["First widget", "Second widget", "Third widget"][n], "", choice(
            t.widgets.get(n).copied().unwrap_or_default(),
            TaskbarWidget::ALL,
            bar_widget,
            move |c, v| {
                let w = &mut c.taskbar.widgets;
                while w.len() <= n {
                    w.push(TaskbarWidget::None);
                }
                w[n] = v;
                while w.last() == Some(&TaskbarWidget::None) {
                    w.pop();
                }
            },
        )).words("stats cpu gpu ram weather battery music github timer")
    };
    let show = |id, label: &str, help: &str, on, f: fn(&mut TaskbarConfig) -> &mut bool| Row::new(id, label, help, toggle(on, move |c, v| *f(&mut c.taskbar) = v)).words("show hide");
    vec![
        section("", vec![
            Row::new("bar_on", format!("Use {APP_NAME}'s taskbar"), format!("Hides Windows' taskbar while {APP_NAME} runs, and gives it back when you quit or switch this off."), toggle(t.enabled, |c, v| c.taskbar.enabled = v)).words("replace enable"),
            Row::new("bar_shape", "Shape", "Along the whole edge, or a floating dock.", choice(t.shape, Shape::ALL, |s| if s == Shape::Edge { "Full bar" } else { "Dock" }, |c, v| c.taskbar.shape = v)).words("floating"),
            Row::new("bar_side", "Side of the screen", "", choice(t.side, BarSide::ALL, bar_side, |c, v| c.taskbar.side = v)).words("position vertical"),
            Row::new("bar_height", "Thickness", "", slider(t.height, (36., 72., 2.), |v| format!("{v:.0} px"), |c, v| c.taskbar.height = v)).words("height size"),
            Row::new("bar_zoom", "Magnify under the pointer", "Icons grow as you move over them.", slider(t.dock_zoom, (1., 1.7, 0.05), |v| if v <= 1. { "Off".into() } else { percent(v) }, |c, v| c.taskbar.dock_zoom = v)).words("zoom dock"),
            show("bar_monitors", "On every display", "Off: only on the main one, with everything else that opens.", t.all_monitors, |t| &mut t.all_monitors),
        ]),
        section("Behaviour", vec![
            show("bar_autohide", "Hide until needed", "Slides away; point at the screen's edge to bring it back.", t.auto_hide, |t| &mut t.auto_hide),
            show("bar_max", "Hide behind maximised windows", "", t.hide_over_maximized, |t| &mut t.hide_over_maximized),
            show("bar_previews", "Window previews", "Live pictures of an app's windows when you point at it.", t.previews, |t| &mut t.previews),
            show("bar_numbers", "Win + number keys", "Win+1 opens the first app, and so on.", t.win_number_keys, |t| &mut t.win_number_keys),
        ]),
        section("What it shows", vec![
            slot(0),
            slot(1),
            slot(2),
            show("bar_music", "Playing song", "", t.show_music, |t| &mut t.show_music),
            show("bar_tray", "Tray icons", "", t.show_tray, |t| &mut t.show_tray),
            show("bar_language", "Keyboard language", "Appears when you have more than one.", t.show_language, |t| &mut t.show_language),
            show("bar_percent", "Battery percentage", "", t.show_battery_percent, |t| &mut t.show_battery_percent),
            show("bar_clock", "Clock and date", "", t.show_clock, |t| &mut t.show_clock),
            show("bar_clock_first", "Clock at the start of the bar", "Off puts it at the other end.", t.clock_first, |t| &mut t.clock_first),
            show("bar_bell", "Notification bell", "", t.show_bell, |t| &mut t.show_bell),
            Row::new("github", "GitHub user name", "For the GitHub widget. It counts your public events, nothing private. Empty means off.", text(&cx.config.github_user, "user name", |c, s| c.github_user = last_part(s).into())).words("commits contributions"),
        ]),
        section("Pinned apps", vec![Row::new("bar_pins", "Pins", "You can also right-click an app on the taskbar.", app_list(&t.pins, cx, |c| &mut c.taskbar.pins)).words("pin programs")]),
        section("Alt+Tab", vec![
            Row::new("alttab_on", format!("Use {APP_NAME}'s window switcher"), "Takes the place of Windows' Alt+Tab.", toggle(cx.config.alt_tab.enabled, |c, v| c.alt_tab.enabled = v)).words("task switcher"),
            Row::new("alttab_style", "Style", "", choice(cx.config.alt_tab.style, AltTabStyle::ALL, |s| match s {
                AltTabStyle::Ring => "Ring",
                AltTabStyle::Fan => "Fan",
                AltTabStyle::Flip3d => "Tilted stack",
            }, |c, v| c.alt_tab.style = v)).words("window switcher"),
        ]),
    ]
}

pub fn start(cx: &Cx) -> Vec<Section> {
    let s = &cx.config.start;
    let pins = s.pins.iter().map(|p| match p {
        StartItem::App(id) => parse::app_name(id, cx.state),
        StartItem::Folder { name, apps } => format!("{name}  (folder, {})", apps.len()),
    });
    vec![
        section("", vec![
            Row::new("start_on", format!("Use {APP_NAME}'s Start"), "Opens with the Win key. Off: Windows' own Start opens instead.", toggle(s.enabled, |c, v| c.start.enabled = v)).words("menu win key"),
            Row::new("start_recent", "Recent files", "A row with what you opened last.", toggle(s.show_recent, |c, v| c.start.show_recent = v)).words("documents history"),
        ]),
        section("Pinned", vec![Row::new("start_pins", "Pins", "To make a folder in Start, drop one app on top of another.", list(
            pins.collect(),
            "Name of an app",
            |c, s, st| {
                let id = parse::app(s, st)?;
                let there = c.start.pins.iter().any(|p| match p {
                    StartItem::App(a) => *a == id,
                    StartItem::Folder { apps, .. } => apps.contains(&id),
                });
                if !there {
                    c.start.pins.push(StartItem::App(id));
                }
                Ok(())
            },
            |c, i| drop_at(&mut c.start.pins, i),
        )).words("apps programs folders")]),
    ]
}

// The widget whose choices are unfolded, 0 for none.
thread_local!(static OPEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });
const ALL_WIDGETS: u64 = u64::MAX;

/// Look, lettering, corners and so on, for one widget or for all of them.
fn dress(w: &WidgetConfig, id: u64) -> Vec<Row> {
    fn on(c: &mut Config, id: u64, f: impl Fn(&mut WidgetConfig)) {
        c.widgets.iter_mut().filter(|w| id == ALL_WIDGETS || w.id == id).for_each(f);
    }
    let row = |name, label: &str, control| Row::new(Id(name, id), label, "", control).words("widget customise customize style look");
    let mut v = vec![];
    if id != ALL_WIDGETS {
        if has_styles(w.kind) {
            v.push(row("w_style", "Style", choice(w.style, DayClockStyle::ALL, style_name, move |c, s| on(c, id, |w| w.style = s))));
        }
        let names = layouts(w.kind);
        if names.len() > 1 {
            v.push(row("w_layout", "Layout", Control::Choice {
                at: Some(w.layout as usize),
                options: names.iter().map(|n| n.to_string()).collect(),
                set: Rc::new(move |i, cx| edit(cx, |c| on(c, id, |w| w.layout = i as u8))),
            }));
        }
        v.push(row("w_size", "Size", slider(w.scale, (0.6, 2.5, 0.05), percent, move |c, s| on(c, id, |w| w.scale = s))));
    }
    v.push(row("w_look", "Look", choice(w.look, Look::ALL, look_name, move |c, l| on(c, id, |w| w.look = l))));
    v.push(row("w_face", "Lettering", choice(w.face, Face::ALL, face_name, move |c, f| on(c, id, |w| w.face = f))));
    if id == ALL_WIDGETS || has_corners(w) {
        v.push(row("w_corners", "Corners", choice(w.corners, Corners::ALL, corners_name, move |c, k| on(c, id, |w| w.corners = k))));
    }
    if id == ALL_WIDGETS || has_card(w) {
        v.push(row("w_solid", "How solid the card is", slider(w.opacity, (0.2, 1., 0.05), percent, move |c, o| on(c, id, |w| w.opacity = o))));
    }
    let run: Run = Rc::new(move |s, cx| {
        let hex = match s.trim() {
            "" => None,
            s => Some(toplark_gfx::Color::parse(s).ok_or("Write a colour as #rrggbb, or nothing")?.to_hex()),
        };
        Ok(edit(cx, |c| on(c, id, |w| w.color = hex.clone())))
    });
    v.push(row("w_colour", "Colour", Control::Color { value: w.color.clone().unwrap_or_default(), swatches: super::look::ACCENTS, run }));
    v
}
fn unfold(id: u64) -> PushButton {
    let open = OPEN.get() == id;
    button(if open { "Close" } else { "Customise" }, move |_| {
        OPEN.set(if open { 0 } else { id });
        vec![]
    })
}

pub fn widgets(cx: &Cx) -> Vec<Section> {
    let c = cx.config;
    let open = OPEN.get();
    let mut placed = vec![];
    if c.widgets.len() > 1 {
        placed.push(Row::new("restyle", "All of them", "One look for every widget. Each can still differ afterwards.", Control::Buttons(vec![unfold(ALL_WIDGETS)])).icon(Icon::Palette).words("customise theme"));
        if open == ALL_WIDGETS {
            placed.extend(dress(&c.widgets[0], ALL_WIDGETS));
        }
    }
    for w in &c.widgets {
        let id = w.id;
        placed.push(Row::new(Id("placed", id), kind_name(w.kind), "", Control::Buttons(vec![unfold(id), act("Remove", Action::RemoveWidget(id))])).icon(kind_icon(w.kind)).words("placed remove delete"));
        if let Some((label, example)) = text_hint(w.kind) {
            placed.push(Row::new(Id("placed_text", id), label, "", text(&w.text, example, move |c, s| {
                if let Some(w) = c.widgets.iter_mut().find(|w| w.id == id) {
                    w.text = if w.kind == WidgetKind::Photo { parse::path(s) } else { s.into() };
                }
            })).words("placed"));
        }
        if open == id {
            placed.extend(dress(w, id));
        }
    }
    if placed.is_empty() {
        placed.push(Row::new("placed_none", "None yet", "Add one from the gallery below.", Control::Plain));
    }
    vec![
        section("", vec![Row::new("widgets_lock", "Lock in place", "No accidental dragging. Buttons on widgets keep working.", toggle(c.widgets_locked, |c, v| c.widgets_locked = v)).words("move drag"),
            Row::new("widgets_fade", "Fade behind apps", "Widgets lose their colour while an app is in front.", toggle(c.widgets_fade, |c, v| c.widgets_fade = v)).words("dim monochrome tint")]),
        section("On your desktop", placed),
        section("Gallery", vec![Row::new("gallery", "", "", Control::Custom(Custom::Gallery)).words("add new desktop clock photo note calculator widget")]),
        section("World clocks", vec![Row::new("clocks", "Cities", "For the world clock widget. The offset is fixed, so change it when a place moves to summer time.", list(
            c.world_clocks.iter().map(parse::show_clock).collect(),
            "Tokyo +9",
            |c, s, _| {
                c.world_clocks.push(parse::world_clock(s)?);
                Ok(())
            },
            |c, i| drop_at(&mut c.world_clocks, i),
        )).words("time zone utc")]),
        section("Calendars", vec![Row::new("calendars", "Calendar addresses", "Google, Outlook and iCloud all offer a private iCal address. This PC fetches it directly.", list(
            c.calendars.clone(),
            "https://example.com/basic.ics",
            |c, s, _| {
                let s = parse::calendar(s)?;
                if !c.calendars.contains(&s) {
                    c.calendars.push(s);
                }
                Ok(())
            },
            |c, i| drop_at(&mut c.calendars, i),
        )).words("ics ical events google outlook")]),
    ]
}
/// Adds a widget of this kind to the desktop.
pub fn add(k: WidgetKind) -> Action {
    Action::AddWidget(starter(k))
}
