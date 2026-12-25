//! What clicks on the bar do, its menus and tooltips.
use super::slots::{pc_battery, Item};
use super::{widgets, Taskbar};
use chrono::{Datelike, Local};
use toplark_gfx::*;
use toplark_model::*;

impl Taskbar {
    pub fn activate(&mut self, item: &Item, b: Button, p: Point, anchor: Rect, cx: &Cx) -> Vec<Action> {
        let menu = |items| vec![Action::ShowMenu { items, anchor }];
        let setting = |s: &str| Action::Launch(format!("ms-settings:{s}"));
        match (item, b) {
            (Item::Start, Button::Left) => vec![if cx.config.start.enabled { Action::ToggleStart } else { Action::OpenSystemStart }],
            (Item::Start, Button::Right) => menu(start_menu()),
            (Item::App(id), Button::Left) => {
                self.popup = false;
                vec![Action::ActivateGroup(id.clone())]
            }
            (Item::App(id), Button::Middle) => vec![Action::LaunchNew(id.clone())],
            (Item::App(id), Button::Right) => cx.state.taskbar.iter().find(|g| g.id == *id).map_or(vec![], |g| menu(app_menu(g))),
            (Item::More, Button::Left) => {
                self.popup = !self.popup;
                vec![]
            }
            (Item::Music, Button::Left) => {
                let r = self.slot(item).map_or(anchor, |s| self.cell(s));
                let play = if self.geo.vertical() { p.y > r.y + r.h * 0.6 } else { p.x > r.x + 38. };
                vec![if play { Action::MediaPlayPause } else { Action::OpenLedge(Tab::Music) }]
            }
            (Item::Music | Item::Widget(TaskbarWidget::Music), Button::Middle) => vec![Action::MediaPlayPause],
            (Item::Music | Item::Widget(TaskbarWidget::Music), Button::Right) => {
                let mut v = vec![
                    MenuItem::new("Previous", Action::MediaPrev).icon(Icon::SkipBack),
                    MenuItem::new("Next", Action::MediaNext).icon(Icon::SkipForward),
                    MenuItem::new("Show the player", Action::MediaOpenApp).icon(Icon::ExternalLink),
                ];
                for (n, (id, name)) in cx.state.media_sessions.iter().enumerate() {
                    let mut m = MenuItem::new(name.clone(), Action::MediaSelectSession(id.clone())).icon(Icon::EighthNotes);
                    m.checked = cx.state.media.as_ref().is_some_and(|m| m.session == *id);
                    m.divider = n == 0;
                    v.push(m);
                }
                menu(v)
            }
            (Item::Widget(w), Button::Left) => {
                let r = self.slot(item).map_or(anchor, |s| self.widget_rect(s));
                widgets::click(*w, widgets::part_at(*w, r, p, self.geo.vertical()), cx)
            }
            (Item::Widget(TaskbarWidget::Timer), Button::Right) => menu(vec![
                MenuItem::new("Start again", Action::TimerReset).icon(Icon::RotateCcw),
                MenuItem::new("5 minutes more", Action::TimerAdjust(5)).icon(Icon::Plus),
                MenuItem::new("5 minutes less", Action::TimerAdjust(-5)).icon(Icon::Minus),
            ]),
            (Item::Widget(TaskbarWidget::SystemStats | TaskbarWidget::NetSpeed), Button::Right) => menu(vec![
                MenuItem::new("Task Manager", Action::Launch("taskmgr.exe".into())).icon(Icon::Activity),
                MenuItem::new("Details in the ledge", Action::OpenLedge(Tab::Stats)).icon(Icon::ChartLine),
                MenuItem::new("Taskbar settings", bar_settings()).icon(Icon::Settings).divider(),
            ]),
            (Item::Widget(TaskbarWidget::Weather), Button::Right) => menu(vec![
                MenuItem::new("Refresh", Action::RefreshWeather).icon(Icon::RefreshCw),
                MenuItem::new("Weather data by Open-Meteo.com", Action::Launch("https://open-meteo.com/".into())).icon(Icon::Globe),
                MenuItem::new("Taskbar settings", bar_settings()).icon(Icon::Settings),
            ]),
            (Item::TrayMore, Button::Left) => {
                self.tray_open = !self.tray_open;
                vec![]
            }
            (Item::Tray(id), b) => vec![Action::TrayClick(id.clone(), b)],
            (Item::Quick, Button::Left) => vec![Action::OpenQuickSettings],
            (Item::Quick, Button::Middle) => vec![Action::ToggleMute],
            (Item::Quick, Button::Right) => {
                let a = &cx.state.audio;
                let mut v = vec![MenuItem::new(if a.muted { "Unmute" } else { "Mute" }, Action::ToggleMute).icon(if a.muted { Icon::Volume2 } else { Icon::VolumeX })];
                for (n, o) in a.outputs.iter().take(8).enumerate() {
                    let mut m = MenuItem::new(o.name.clone(), Action::SelectOutput(o.id.clone())).icon(Icon::Headphones).checked(o.selected);
                    m.divider = n == 0;
                    v.push(m);
                }
                v.push(MenuItem::new("Sound settings", setting("sound")).icon(Icon::SlidersHorizontal).divider());
                v.push(MenuItem::new("Network settings", setting("network")).icon(Icon::Globe));
                if pc_battery(cx).is_some() {
                    v.push(MenuItem::new("Power settings", setting("powersleep")).icon(Icon::Battery));
                }
                menu(v)
            }
            (Item::Lang, Button::Left) => vec![Action::NextKeyboardLayout],
            (Item::Lang, Button::Right) => menu(vec![MenuItem::new("Language settings", setting("regionlanguage")).icon(Icon::Languages)]),
            (Item::Clock, Button::Left) => vec![Action::OpenNotificationCenter],
            (Item::Clock, Button::Right) => menu(vec![
                MenuItem::new("Date and time settings", setting("dateandtime")).icon(Icon::Clock),
                MenuItem::new("Taskbar settings", bar_settings()).icon(Icon::Settings),
            ]),
            (Item::Bell, Button::Left) => {
                vec![if cx.config.ledge.enabled { Action::OpenLedge(Tab::Notifications) } else { Action::OpenNotificationCenter }]
            }
            (Item::Bell, Button::Right) => {
                let mut clear = MenuItem::new("Clear all", Action::ClearNotifications).icon(Icon::Trash);
                if cx.state.notifications.is_empty() {
                    clear.action = None;
                }
                let on = cx.state.controls.focus_assist.unwrap_or(false);
                menu(vec![
                    clear,
                    MenuItem::new("Do not disturb", Action::ToggleFocusAssist).icon(Icon::MoonStar).checked(on),
                    MenuItem::new("Notification settings", setting("notifications")).icon(Icon::Settings).divider(),
                ])
            }
            (Item::Desktop, Button::Left) => vec![Action::ShowDesktop],
            (_, Button::Right) => menu(vec![
                MenuItem::new("Task Manager", Action::Launch("taskmgr.exe".into())).icon(Icon::Activity),
                MenuItem::new("Show desktop", Action::ShowDesktop).icon(Icon::Monitor),
                MenuItem::new("Taskbar settings", bar_settings()).icon(Icon::Settings).divider(),
            ]),
            _ => vec![],
        }
    }

    pub fn tip_text(&self, item: &Item, cx: &Cx) -> String {
        let s = cx.state;
        match item {
            Item::Start => "Start".into(),
            Item::App(id) => s.taskbar.iter().find(|g| g.id == *id).map_or(String::new(), |g| g.name.clone()),
            Item::More => format!("{} more", self.hidden.len()),
            Item::Sep => String::new(),
            Item::Music => widgets::tip(TaskbarWidget::Music, cx),
            Item::Widget(w) => widgets::tip(*w, cx),
            Item::TrayMore => if self.tray_open { "Show fewer icons" } else { "Hidden icons" }.into(),
            Item::Tray(id) => s.tray.iter().find(|t| t.id == *id).map_or(String::new(), |t| t.tooltip.clone()),
            Item::Quick => self.quick_tip(cx),
            Item::Lang => "Next keyboard layout".into(),
            Item::Clock => {
                let n = Local::now();
                format!("{}, {} {} {}", n.format("%A"), n.day(), n.format("%B"), n.year())
            }
            Item::Bell => match s.notifications.len() {
                0 => "No new notifications".into(),
                1 => "1 notification".into(),
                n => format!("{n} notifications"),
            },
            Item::Desktop => "Show desktop".into(),
        }
    }
    fn quick_tip(&self, cx: &Cx) -> String {
        let (a, k) = (&cx.state.audio, &cx.state.controls);
        if let Some((v, t)) = self.volume {
            if t.elapsed().as_secs_f32() < 1.5 {
                return format!("Volume {:.0}%", v * 100.);
            }
        }
        let net = if k.ethernet {
            "Ethernet".to_string()
        } else if k.wifi == Some(true) && !k.wifi_name.is_empty() {
            k.wifi_name.clone()
        } else if k.wifi == Some(true) {
            "Not connected".into()
        } else {
            "Wi-Fi off".into()
        };
        let mut v = vec![net, if a.muted { "Muted".into() } else { format!("Volume {:.0}%", a.volume * 100.) }];
        if let Some(b) = pc_battery(cx) {
            v.push(format!("Battery {}%{}", b.percent, if b.charging { ", charging" } else { "" }));
        }
        v.join("  ·  ")
    }
}

fn bar_settings() -> Action {
    Action::OpenSettings(Some("taskbar".into()))
}

/// Right-click on an app button.
fn app_menu(g: &TaskGroup) -> Vec<MenuItem> {
    let id = || g.id.clone();
    let mut v = vec![
        MenuItem::new(if g.windows.is_empty() { "Open" } else { "New window" }, Action::LaunchNew(id())).icon(Icon::AppWindow),
        MenuItem::new("Run as administrator", Action::LaunchAdmin(id())).icon(Icon::Shield),
        MenuItem::new("Open file location", Action::OpenLocation(id())).icon(Icon::FolderOpen),
        if g.pinned {
            MenuItem::new("Unpin from taskbar", Action::UnpinApp(id())).icon(Icon::PinOff)
        } else {
            MenuItem::new("Pin to taskbar", Action::PinApp(id())).icon(Icon::Pin)
        }
        .divider(),
    ];
    if !g.windows.is_empty() {
        let label = if g.windows.len() == 1 { "Close window" } else { "Close all windows" };
        v.push(MenuItem::new(label, Action::CloseGroup(id())).icon(Icon::CircleX).danger().divider());
    }
    v
}
/// Right-click on Start: the places people go to that menu for.
fn start_menu() -> Vec<MenuItem> {
    let run = |s: &str| Action::Launch(s.into());
    vec![
        MenuItem::new("Installed apps", run("ms-settings:appsfeatures")).icon(Icon::LayoutGrid),
        MenuItem::new("System", run("ms-settings:about")).icon(Icon::Info),
        MenuItem::new("Device Manager", run("devmgmt.msc")).icon(Icon::Cpu),
        MenuItem::new("Disk Management", run("diskmgmt.msc")).icon(Icon::HardDrive),
        MenuItem::new("Terminal", run("wt.exe")).icon(Icon::Terminal).divider(),
        MenuItem::new("Task Manager", run("taskmgr.exe")).icon(Icon::Activity),
        MenuItem::new("File Explorer", run("explorer.exe")).icon(Icon::Folder),
        MenuItem::new("Windows Settings", run("ms-settings:")).icon(Icon::Settings),
        MenuItem::new("Lock", Action::Power(PowerAction::Lock)).icon(Icon::Lock).divider(),
        MenuItem::new("Sleep", Action::Power(PowerAction::Sleep)).icon(Icon::Moon),
        MenuItem::new("Restart", Action::Power(PowerAction::Restart)).icon(Icon::RotateCw),
        MenuItem::new("Shut down", Action::Power(PowerAction::ShutDown)).icon(Icon::Power).danger(),
    ]
}
