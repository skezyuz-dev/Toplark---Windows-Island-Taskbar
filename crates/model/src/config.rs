use crate::CustomTheme;
use serde::{Deserialize, Serialize};

/// All user settings. Every field has a default so old files keep loading.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub first_run: bool,
    pub launch_at_login: bool,
    pub theme: String,
    /// How controls and cards are shaped, on every theme.
    pub finish: Finish,
    /// Theme for the taskbar/Start/widgets; `None` follows `theme`.
    pub shell_theme: Option<String>,
    pub custom_themes: Vec<CustomTheme>,
    /// Tint the accent from the playing song's cover.
    pub accent_from_art: bool,
    /// Multiplies animation speed; 0 turns animation off.
    pub motion: f32,
    pub clock_24h: bool,
    pub fahrenheit: bool,
    pub ledge: LedgeConfig,
    pub taskbar: TaskbarConfig,
    pub start: StartConfig,
    pub alt_tab: AltTabConfig,
    pub widgets: Vec<WidgetConfig>,
    pub widgets_locked: bool,
    /// Widgets go quiet while an app is in front, and get their colours back on the desktop.
    pub widgets_fade: bool,
    pub wallpaper: WallpaperConfig,
    pub games: GameConfig,
    pub clipboard: ClipboardConfig,
    pub weather: WeatherConfig,
    pub media: MediaConfig,
    pub notifications: NotificationConfig,
    pub world_clocks: Vec<WorldClock>,
    /// iCalendar (.ics) addresses.
    pub calendars: Vec<String>,
    pub sites: Vec<Site>,
    pub launcher: Vec<String>,
    pub render_folder: Option<String>,
    /// Twitch channel shown in the chat tab (read anonymously).
    pub twitch_channel: String,
    pub github_user: String,
    pub hotkeys: Hotkeys,
    pub scripts_enabled: bool,
    pub claude: ClaudeConfig,
    /// List Codex sessions too (reads its local session files; sends nothing).
    pub watch_codex: bool,
}
impl Default for Config {
    fn default() -> Self {
        Config {
            first_run: true,
            launch_at_login: false,
            theme: "coal".into(),
            finish: Finish::Soft,
            shell_theme: None,
            custom_themes: vec![],
            accent_from_art: true,
            motion: 1.,
            clock_24h: false,
            fahrenheit: false,
            ledge: Default::default(),
            taskbar: Default::default(),
            start: Default::default(),
            alt_tab: Default::default(),
            widgets: vec![],
            widgets_locked: false,
            widgets_fade: true,
            wallpaper: Default::default(),
            games: Default::default(),
            clipboard: Default::default(),
            weather: Default::default(),
            media: Default::default(),
            notifications: Default::default(),
            world_clocks: vec![WorldClock { label: "Reykjavik".into(), offset_min: 0 }],
            calendars: vec![],
            sites: ["YouTube|https://www.youtube.com", "Spotify|https://open.spotify.com", "Wikipedia|https://en.wikipedia.org"]
                .iter()
                .map(|s| {
                    let (n, u) = s.split_once('|').unwrap();
                    Site { name: n.into(), url: u.into() }
                })
                .collect(),
            launcher: vec![],
            render_folder: None,
            twitch_channel: String::new(),
            github_user: String::new(),
            hotkeys: Default::default(),
            scripts_enabled: true,
            claude: Default::default(),
            watch_codex: true,
        }
    }
}

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $first:ident $(, $v:ident)* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $n { #[default] $first $(, $v)* }
        impl $n { pub const ALL: &'static [$n] = &[$n::$first $(, $n::$v)*]; }
    };
}

choice!(/// Soft: filled cards, round ends, smooth graphs. Crisp: hairlines, small corners, columns.
    Finish { Soft, Crisp });
choice!(/// Hangs from the screen edge, or floats just off it.
    Shape { Edge, Floating });
choice!(LedgeSide { Top, Left, Right });
choice!(BarSide { Bottom, Left, Right });
choice!(Progress { Bars, Line, Dots });
choice!(AltTabStyle { Ring, Fan, Flip3d });
choice!(InGames { Strip, Hide, Stay });
choice!(/// The ledge's tabs, in their default order.
    Tab { Music, Controls, Widgets, Reminders, Clipboard, Shelf, Notifications, Call, Stats, Launcher, Claude, Agents, Deck, Web, Chat });
choice!(TaskbarWidget { None, Music, SystemStats, Battery, NetSpeed, Weather, GitHub, Timer, NextEvent, AgentStatus });
choice!(DayClockStyle { Almanac, Ribbon, Minimal, Mono, Stacked, Spoken, Blocks });
choice!(/// What a desktop widget is made of. `Auto` is a card, or nothing for clocks and words.
    Look { Auto, Card, Bare, Outline, Solid, Gradient, Paper, Night, Glass, Blueprint, Stamp });
choice!(/// Typeface of a widget. `Mixed` is the design's own: bold figures, plain text.
    Face { Mixed, Serif, Sans, Mono });
choice!(Corners { Own, Square, Soft, Round });
choice!(WidgetKind {
    // Time, sky, desk, sound, the PC, the net.
    DayClock, Calendar, AnalogClock, DayProgress, Countdown, WorldClock,
    Weather, SunMoon, PlainWeather, AirQuality,
    Text, Note, Todo, FocusTimer, Photo, Calculator,
    MusicCover, SpinningRecord, Visualizer,
    SystemStats, TopProcesses, ScreenTime, Batteries,
    Claude, Currency, SiteCheck, Ping
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LedgeConfig {
    pub enabled: bool,
    pub shape: Shape,
    pub side: LedgeSide,
    /// 0.8..=1.4
    pub size: f32,
    pub tabs: Vec<Tab>,
    /// Seconds of hover before opening.
    pub open_delay: f32,
    pub open_on_click: bool,
    pub hide_over_maximized: bool,
    pub show_clock_when_idle: bool,
    /// Bars that follow the real sound output.
    pub live_visualizer: bool,
    /// Widgets shown in the ledge's Widgets tab.
    pub widgets: Vec<WidgetKind>,
}
impl Default for LedgeConfig {
    fn default() -> Self {
        LedgeConfig {
            enabled: true,
            shape: Shape::Edge,
            side: LedgeSide::Top,
            size: 1.,
            tabs: Tab::ALL.to_vec(),
            open_delay: 0.08,
            open_on_click: false,
            hide_over_maximized: false,
            show_clock_when_idle: true,
            live_visualizer: true,
            widgets: vec![WidgetKind::FocusTimer, WidgetKind::SunMoon, WidgetKind::Todo, WidgetKind::Batteries],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskbarConfig {
    /// Off by default: replacing Windows' taskbar is opt-in.
    pub enabled: bool,
    pub shape: Shape,
    pub side: BarSide,
    /// Off: everything stays on the main display. Renamed when the default changed, so that
    /// settings saved before follow the new default.
    #[serde(rename = "every_display")]
    pub all_monitors: bool,
    /// Logical pixels.
    pub height: f32,
    /// 1.0 = off, up to 1.7.
    pub dock_zoom: f32,
    pub auto_hide: bool,
    pub hide_over_maximized: bool,
    pub previews: bool,
    pub win_number_keys: bool,
    pub show_tray: bool,
    pub show_clock: bool,
    /// The clock opens the bar instead of closing it.
    pub clock_first: bool,
    pub show_bell: bool,
    pub show_music: bool,
    pub show_battery_percent: bool,
    pub show_language: bool,
    /// Up to three.
    pub widgets: Vec<TaskbarWidget>,
    pub pins: Vec<String>,
}
impl Default for TaskbarConfig {
    fn default() -> Self {
        TaskbarConfig {
            enabled: false,
            shape: Shape::Edge,
            side: BarSide::Bottom,
            all_monitors: false,
            height: 44.,
            dock_zoom: 1.35,
            auto_hide: false,
            hide_over_maximized: false,
            previews: true,
            win_number_keys: true,
            show_tray: true,
            show_clock: true, clock_first: true,
            show_bell: true,
            show_music: true,
            show_battery_percent: false,
            show_language: true,
            widgets: vec![TaskbarWidget::SystemStats],
            pins: vec![],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartConfig {
    pub enabled: bool,
    pub pins: Vec<StartItem>,
    pub show_recent: bool,
}
impl Default for StartConfig {
    fn default() -> Self {
        StartConfig { enabled: true, pins: vec![], show_recent: true }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartItem {
    App(String),
    Folder { name: String, apps: Vec<String> },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AltTabConfig {
    pub enabled: bool,
    pub style: AltTabStyle,
}

/// One widget on the desktop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetConfig {
    pub id: u64,
    pub kind: WidgetKind,
    /// Logical position on the virtual desktop.
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    /// `#rrggbb`; `None` follows the theme.
    pub color: Option<String>,
    pub style: DayClockStyle,
    pub look: Look,
    pub face: Face,
    pub corners: Corners,
    /// Which of the kind's arrangements; 0 is the first.
    pub layout: u8,
    /// How solid the card is, 0.2..=1.
    pub opacity: f32,
    /// Free text: the Text widget's words, a photo folder, a site to check, "USD>EUR", an ISO date...
    pub text: String,
}
impl Default for WidgetConfig {
    fn default() -> Self {
        WidgetConfig {
            id: 0,
            kind: WidgetKind::DayClock,
            x: 80.,
            y: 120.,
            scale: 1.,
            color: None,
            style: DayClockStyle::Almanac,
            look: Look::Auto,
            face: Face::Mixed,
            corners: Corners::Own,
            layout: 0,
            opacity: 1.,
            text: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperConfig {
    /// Video or image file, or `builtin:first-light`. `None` leaves Windows' wallpaper alone.
    pub source: Option<String>,
    /// Per-monitor overrides: device name -> source.
    pub per_monitor: Vec<(String, String)>,
    /// Degrees.
    pub hue: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub pause_on_battery: bool,
}
impl Default for WallpaperConfig {
    fn default() -> Self {
        WallpaperConfig { source: None, per_monitor: vec![], hue: 0., saturation: 1., brightness: 1., contrast: 1., pause_on_battery: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameConfig {
    pub mode: InGames,
    pub show_fps: bool,
    pub show_cpu: bool,
    pub show_gpu: bool,
    pub show_ram: bool,
    pub show_net: bool,
    pub show_clock: bool,
    pub frametime_graph: bool,
}
impl Default for GameConfig {
    fn default() -> Self {
        GameConfig {
            mode: InGames::Strip,
            show_fps: true,
            show_cpu: true,
            show_gpu: true,
            show_ram: true,
            show_net: true,
            show_clock: true,
            frametime_graph: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardConfig {
    pub enabled: bool,
    pub max_items: usize,
    pub keep_after_restart: bool,
    /// Executable names never recorded, on top of the clipboard-viewer-ignore format apps can set.
    pub ignore_apps: Vec<String>,
}
impl Default for ClipboardConfig {
    fn default() -> Self {
        ClipboardConfig {
            enabled: true,
            max_items: 200,
            keep_after_restart: true,
            ignore_apps: ["keepass.exe", "keepassxc.exe", "1password.exe", "bitwarden.exe"].map(String::from).to_vec(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherConfig {
    /// Empty = weather off, nothing is fetched.
    pub place: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaConfig {
    /// Fetch synced lyrics from LRCLIB. Opt-in: it sends the song's title and artist.
    pub lyrics: bool,
    pub progress: Progress,
}
impl Default for MediaConfig {
    fn default() -> Self {
        MediaConfig { lyrics: false, progress: Progress::Bars }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationConfig {
    pub mirror: bool,
    pub volume_popup: bool,
    pub battery_popup: bool,
    pub device_popup: bool,
    pub download_popup: bool,
}
impl Default for NotificationConfig {
    fn default() -> Self {
        NotificationConfig { mirror: true, volume_popup: true, battery_popup: true, device_popup: true, download_popup: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldClock {
    pub label: String,
    /// Minutes east of UTC.
    pub offset_min: i32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Site {
    pub name: String,
    pub url: String,
}

/// Watching Claude Code's sessions and usage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaudeConfig {
    /// Look for Claude Code on this PC (reads its local session files; sends nothing).
    pub enabled: bool,
    /// The widget is added once, when Claude Code is first found. Removing it is final.
    pub widget_offered: bool,
}
impl Default for ClaudeConfig {
    fn default() -> Self {
        ClaudeConfig { enabled: true, widget_offered: false }
    }
}

/// "ctrl+alt+m" style; empty = off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub mute_mic: String,
    pub pick_color: String,
    pub palette: String,
    pub clipboard: String,
    pub toggle_ledge: String,
}
impl Default for Hotkeys {
    fn default() -> Self {
        Hotkeys {
            mute_mic: "ctrl+alt+m".into(),
            pick_color: "ctrl+alt+c".into(),
            palette: "ctrl+alt+space".into(),
            clipboard: "ctrl+alt+v".into(),
            toggle_ledge: "ctrl+alt+l".into(),
        }
    }
}

impl Config {
    pub fn from_json(s: &str) -> serde_json::Result<Config> {
        serde_json::from_str(s)
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("config serialises")
    }
    pub fn next_widget_id(&self) -> u64 {
        self.widgets.iter().map(|w| w.id).max().unwrap_or(0) + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trips_and_tolerates_missing_fields() {
        let c = Config::default();
        assert_eq!(Config::from_json(&c.to_json()).unwrap(), c);
        let c = Config::from_json(r#"{"theme":"ember","ledge":{"size":1.2}}"#).unwrap();
        assert_eq!((c.theme.as_str(), c.ledge.size, c.ledge.enabled), ("ember", 1.2, true));
        // Settings from before there were finishes keep their theme and get the soft one.
        assert_eq!(c.finish, Finish::Soft);
        assert_eq!(Config::from_json(r#"{"finish":"crisp"}"#).unwrap().finish, Finish::Crisp);
    }
}
