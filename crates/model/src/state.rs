use chrono::{DateTime, Local, NaiveDate};
use toplark_gfx::Image;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;

/// Everything the UI can show. Fields are plain data; `None`/empty means "not known yet".
#[derive(Clone, Debug, Default)]
pub struct State {
    pub media: Option<Media>,
    /// Other players reporting to Windows: id, name.
    pub media_sessions: Vec<(String, String)>,
    pub lyrics: Lyrics,
    /// 0..=1 per band, low to high; empty when silent or off.
    pub spectrum: Vec<f32>,
    pub audio: Audio,
    pub stats: Stats,
    pub game: Option<Game>,
    pub controls: Controls,
    pub batteries: Vec<Battery>,
    pub taskbar: Vec<TaskGroup>,
    pub tray: Vec<TrayIcon>,
    pub apps: Vec<App>,
    pub recent_files: Vec<PathBuf>,
    pub search: SearchResults,
    /// Newest first.
    pub notifications: Vec<Notification>,
    /// Newest first, pinned ones included.
    pub clips: Vec<Clip>,
    pub snippets: Vec<Snippet>,
    pub shelf: Vec<ShelfItem>,
    pub share: Option<Share>,
    pub deck: Deck,
    pub todos: Vec<Todo>,
    pub note: String,
    pub reminders: Vec<Reminder>,
    pub timer: Timer,
    pub weather: Option<Weather>,
    pub air: Option<AirQuality>,
    pub events: Vec<CalendarEvent>,
    pub agents: Vec<Agent>,
    pub agent_limits: Vec<(String, f32)>,
    pub claude: Claude,
    pub downloads: Vec<Download>,
    pub chat: Vec<ChatMessage>,
    pub recording: Option<Recording>,
    /// Set while any app uses the microphone.
    pub call: Option<Call>,
    pub github: Option<GitHub>,
    /// Currency pairs, "USD>EUR" -> rate.
    pub rates: Vec<(String, f64)>,
    /// Host -> milliseconds, `None` = unreachable.
    pub pings: Vec<(String, Option<f32>)>,
    /// Active seconds today by app name, largest first.
    pub screen_time: Vec<(String, u32)>,
    /// Tiles pushed by scripts.
    pub tiles: Vec<Tile>,
    pub windows: Vec<Win>,
    /// Transient banner; the app expires it.
    pub toast: Option<Toast>,
    /// Foreground window covers its monitor's work area.
    pub maximized: bool,
    /// A fullscreen app (game or video) is in front.
    pub fullscreen: bool,
    pub keyboard_layout: String,
    pub keyboard_layouts: usize,
    pub muted_by_hotkey: bool,
}

#[derive(Clone, Debug)]
pub struct Media {
    pub session: String,
    pub app_name: String,
    pub app_icon: Option<Image>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: Option<Image>,
    pub playing: bool,
    /// Seconds at `at`; use [`Media::now`].
    pub position: f64,
    /// 0 when the player reports none.
    pub duration: f64,
    pub at: Instant,
    pub rate: f64,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
}
impl Media {
    /// Position extrapolated to this moment.
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() * self.rate } else { 0. };
        if self.duration > 0. { p.clamp(0., self.duration) } else { p.max(0.) }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    /// "title|artist" these belong to.
    pub key: String,
    pub synced: bool,
    /// Start second (0 when not synced) and text.
    pub lines: Vec<(f64, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Audio {
    pub volume: f32,
    pub muted: bool,
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    pub mic_volume: f32,
    pub mic_muted: bool,
    /// 0..=1 peak while the Call tab is open.
    pub mic_level: f32,
    pub out_level: f32,
    pub apps: Vec<AppVolume>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub selected: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppVolume {
    pub pid: u32,
    pub name: String,
    pub icon: Option<Image>,
    pub volume: f32,
    pub muted: bool,
}

/// Length of the history buffers in [`Stats`] (one sample per second).
pub const HISTORY: usize = 60;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    /// Percentages are 0..=100, temperatures °C.
    pub cpu: f32,
    pub cpu_temp: Option<f32>,
    pub cores: Vec<f32>,
    pub cpu_name: String,
    pub gpu: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub gpu_name: String,
    /// Bytes.
    pub vram_used: u64,
    pub vram_total: u64,
    pub ram_used: u64,
    pub ram_total: u64,
    /// Bytes per second.
    pub net_down: f64,
    pub net_up: f64,
    pub disk_read: f64,
    pub disk_write: f64,
    /// Name, used, total.
    pub disks: Vec<(String, u64, u64)>,
    pub top: Vec<Process>,
    pub uptime: u64,
    pub cpu_hist: VecDeque<f32>,
    pub gpu_hist: VecDeque<f32>,
    pub ram_hist: VecDeque<f32>,
    pub net_hist: VecDeque<f32>,
}
impl Stats {
    pub fn ram(&self) -> f32 {
        if self.ram_total == 0 { 0. } else { self.ram_used as f32 / self.ram_total as f32 * 100. }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub ram: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    pub name: String,
    pub fps: Option<f32>,
    pub low_1pct: Option<f32>,
    /// Recent frame times, ms.
    pub frametimes: Vec<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Controls {
    /// `None` = no controllable display.
    pub brightness: Option<f32>,
    pub wifi: Option<bool>,
    pub wifi_name: String,
    pub ethernet: bool,
    pub bluetooth: Option<bool>,
    pub night_light: Option<bool>,
    pub focus_assist: Option<bool>,
    /// Id, name, active.
    pub power_plans: Vec<(String, String, bool)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Battery {
    pub name: String,
    pub kind: BatteryKind,
    /// 0..=100
    pub percent: u8,
    pub charging: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BatteryKind {
    #[default]
    Pc,
    Headphones,
    Mouse,
    Keyboard,
    Phone,
    Gamepad,
    Other,
}

/// One taskbar button.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskGroup {
    /// AppUserModelID or lower-cased exe path; also what pins store.
    pub id: String,
    pub name: String,
    pub icon: Option<Image>,
    pub pinned: bool,
    pub windows: Vec<Win>,
    pub active: bool,
    pub attention: bool,
    /// Unread count; 0 = none.
    pub badge: u32,
    pub progress: Option<f32>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Win {
    pub hwnd: isize,
    pub title: String,
    pub group: String,
    pub icon: Option<Image>,
    pub minimized: bool,
    /// Device name of its monitor.
    pub monitor: String,
    /// Still picture for Alt+Tab.
    pub thumb: Option<Image>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrayIcon {
    pub id: String,
    pub tooltip: String,
    pub icon: Option<Image>,
    /// Shown on the bar rather than in the overflow.
    pub promoted: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: Option<Image>,
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchResults {
    pub query: String,
    pub items: Vec<SearchItem>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SearchItem {
    pub title: String,
    pub subtitle: String,
    pub kind: SearchKind,
    pub icon: Option<Image>,
    pub action: crate::Action,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKind {
    App,
    Setting,
    File,
    /// Sum, unit or currency conversion.
    Answer,
    Command,
    Clip,
    Web,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub id: u64,
    pub app: String,
    pub icon: Option<Image>,
    pub title: String,
    pub body: String,
    pub time: DateTime<Local>,
    /// Run on click.
    pub action: Option<crate::Action>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub id: u64,
    pub data: ClipData,
    pub pinned: bool,
    pub time: DateTime<Local>,
    /// App it was copied from.
    pub source: String,
}
#[derive(Clone, Debug, PartialEq)]
pub enum ClipData {
    Text(String),
    Link(String),
    /// Thumbnail plus original pixel size; the full image stays with the clipboard service.
    Image { thumb: Image, w: u32, h: u32 },
    Files(Vec<PathBuf>),
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snippet {
    pub id: u64,
    pub name: String,
    /// May contain {date}, {time}, {clipboard}.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShelfItem {
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub thumb: Option<Image>,
}
/// An active phone transfer page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Share {
    pub url: String,
    /// Square QR modules, row by row, true = dark.
    pub qr: Vec<bool>,
    pub qr_size: usize,
    pub downloads: u32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deck {
    pub on: bool,
    pub url: String,
    pub qr: Vec<bool>,
    pub qr_size: usize,
    pub phones: Vec<Phone>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Phone {
    pub id: String,
    pub name: String,
    /// `None` = waiting for the user to decide.
    pub allowed: Option<bool>,
    #[serde(skip)]
    pub connected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub id: u64,
    pub text: String,
    pub done: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Never,
    Daily,
    Weekdays,
    Weekly,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reminder {
    pub id: u64,
    pub text: String,
    pub due: DateTime<Local>,
    pub repeat: Repeat,
    /// Due and waiting for Snooze or Done.
    #[serde(skip)]
    pub ringing: bool,
}
/// Focus timer (work/break).
#[derive(Clone, Debug, PartialEq)]
pub struct Timer {
    pub running: bool,
    pub on_break: bool,
    /// Seconds.
    pub left: u32,
    pub focus_min: u32,
    pub break_min: u32,
    pub done_today: u32,
}
impl Default for Timer {
    fn default() -> Self {
        Timer { running: false, on_break: false, left: 25 * 60, focus_min: 25, break_min: 5, done_today: 0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sky {
    #[default]
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Storm,
}
/// Always °C; the UI converts.
#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub place: String,
    pub temp: f32,
    pub feels: f32,
    pub high: f32,
    pub low: f32,
    pub sky: Sky,
    pub is_day: bool,
    pub humidity: u8,
    pub wind_kmh: f32,
    pub sunrise: DateTime<Local>,
    pub sunset: DateTime<Local>,
    /// Hour of day, °C, sky.
    pub hourly: Vec<(u32, f32, Sky)>,
    pub daily: Vec<(NaiveDate, f32, f32, Sky)>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AirQuality {
    /// European AQI.
    pub aqi: u16,
    pub pm25: f32,
    pub pm10: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarEvent {
    pub title: String,
    pub start: DateTime<Local>,
    pub end: DateTime<Local>,
    pub all_day: bool,
    pub location: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentStatus {
    #[default]
    Working,
    NeedsYou,
    Done,
    Failed,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub id: String,
    /// "Claude Code", "Codex"...
    pub tool: String,
    pub title: String,
    pub detail: String,
    pub project: String,
    pub status: AgentStatus,
    pub since: DateTime<Local>,
}

/// Prefix of the ids of agents that come from [`Update::Claude`].
pub const CLAUDE_ID: &str = "claude:";

/// What Claude Code is doing on this PC. Toplark only watches: it never answers for the user and
/// never talks to an online service about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Claude {
    /// Claude Code is on this PC.
    pub found: bool,
    /// Our hooks are in its settings, so status is live and plan limits are known.
    pub connected: bool,
    /// Newest first. [`State::apply`] also lists them under `State::agents`.
    pub sessions: Vec<ClaudeSession>,
    /// Tokens written per day for the last seven days, today last.
    pub week: [u64; 7],
    pub today: ClaudeUsage,
    /// Plan limits, when Claude Code has reported them.
    pub limits: Vec<ClaudeLimit>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ClaudeSession {
    pub agent: Agent,
    pub folder: PathBuf,
    /// Short name such as "Opus 4.6".
    pub model: String,
    /// 0..=1 of the context window, when known.
    pub context: Option<f32>,
    /// For [`crate::Action::FocusProcess`].
    pub pid: Option<u32>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClaudeUsage {
    pub sessions: u32,
    pub prompts: u32,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub tokens_cached: u64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ClaudeLimit {
    /// "5 hours", "7 days".
    pub label: String,
    /// 0..=1
    pub used: f32,
    pub resets: Option<DateTime<Local>>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Download {
    pub name: String,
    pub done: u64,
    pub total: Option<u64>,
    /// Bytes per second.
    pub speed: f64,
    pub finished: bool,
    pub path: PathBuf,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ChatMessage {
    pub user: String,
    /// `#rrggbb`
    pub color: String,
    pub text: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    pub since: Instant,
    /// "Screen" for our own, "OBS" for OBS.
    pub source: String,
    pub live: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub app: String,
    pub since: Instant,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GitHub {
    pub user: String,
    /// Last days' contribution counts, oldest first.
    pub days: Vec<u32>,
    pub today: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tile {
    pub id: String,
    pub title: String,
    pub value: String,
    pub progress: Option<f32>,
    pub color: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub kind: ToastKind,
    pub title: String,
    pub body: String,
    pub icon: Option<Image>,
    /// Seconds on screen.
    pub secs: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToastKind {
    Info,
    /// Level 0..=1.
    Volume(f32),
    Brightness(f32),
    Battery(u8, bool),
    Device,
    Notification,
    Mic(bool),
    Color(u32),
}

/// A change sent by a service to the app thread.
#[derive(Clone, Debug)]
pub enum Update {
    Media(Option<Media>),
    MediaSessions(Vec<(String, String)>),
    Lyrics(Lyrics),
    Spectrum(Vec<f32>),
    Audio(Audio),
    Stats(Box<Stats>),
    Game(Option<Game>),
    Controls(Controls),
    Batteries(Vec<Battery>),
    Taskbar(Vec<TaskGroup>),
    Tray(Vec<TrayIcon>),
    Apps(Vec<App>),
    RecentFiles(Vec<PathBuf>),
    Search(SearchResults),
    /// Added to the front of the list.
    Notify(Notification),
    Notifications(Vec<Notification>),
    /// Something new was copied; the clipboard service files it and answers with `Clips`.
    Copied(ClipData, Option<Vec<u8>>, String),
    Clips(Vec<Clip>),
    Snippets(Vec<Snippet>),
    Shelf(Vec<ShelfItem>),
    Share(Option<Share>),
    Deck(Deck),
    Todos(Vec<Todo>),
    Note(String),
    Reminders(Vec<Reminder>),
    Timer(Timer),
    Weather(Option<Weather>),
    Air(Option<AirQuality>),
    Events(Vec<CalendarEvent>),
    Agents(Vec<Agent>),
    AgentLimits(Vec<(String, f32)>),
    Claude(Box<Claude>),
    Downloads(Vec<Download>),
    Chat(ChatMessage),
    Recording(Option<Recording>),
    Call(Option<Call>),
    GitHub(Option<GitHub>),
    Rates(Vec<(String, f64)>),
    Pings(Vec<(String, Option<f32>)>),
    ScreenTime(Vec<(String, u32)>),
    Tiles(Vec<Tile>),
    Windows(Vec<Win>),
    Toast(Option<Toast>),
    Foreground { maximized: bool, fullscreen: bool },
    KeyboardLayout(String, usize),
    /// Something outside the UI (hotkey, phone, script) wants an action run.
    Run(crate::Action),
}

impl State {
    pub fn apply(&mut self, u: Update) {
        match u {
            Update::Media(v) => self.media = v,
            Update::MediaSessions(v) => self.media_sessions = v,
            Update::Lyrics(v) => self.lyrics = v,
            Update::Spectrum(v) => self.spectrum = v,
            Update::Audio(v) => self.audio = v,
            Update::Stats(mut v) => {
                // Histories live here so services stay stateless.
                let push = |old: &mut VecDeque<f32>, x: f32| {
                    let mut h = std::mem::take(old);
                    h.push_back(x);
                    while h.len() > HISTORY {
                        h.pop_front();
                    }
                    h
                };
                v.cpu_hist = push(&mut self.stats.cpu_hist, v.cpu);
                v.gpu_hist = push(&mut self.stats.gpu_hist, v.gpu.unwrap_or(0.));
                v.ram_hist = push(&mut self.stats.ram_hist, v.ram());
                v.net_hist = push(&mut self.stats.net_hist, (v.net_down + v.net_up) as f32);
                self.stats = *v;
            }
            Update::Game(v) => self.game = v,
            Update::Controls(v) => self.controls = v,
            Update::Batteries(v) => self.batteries = v,
            Update::Taskbar(v) => self.taskbar = v,
            Update::Tray(v) => self.tray = v,
            Update::Apps(v) => self.apps = v,
            Update::RecentFiles(v) => self.recent_files = v,
            Update::Search(v) => self.search = v,
            Update::Notify(n) => {
                self.notifications.retain(|o| o.id != n.id);
                self.notifications.insert(0, n);
                self.notifications.truncate(100);
            }
            Update::Notifications(v) => self.notifications = v,
            Update::Copied(..) | Update::Run(_) => {}
            Update::Clips(v) => self.clips = v,
            Update::Snippets(v) => self.snippets = v,
            Update::Shelf(v) => self.shelf = v,
            Update::Share(v) => self.share = v,
            Update::Deck(v) => self.deck = v,
            Update::Todos(v) => self.todos = v,
            Update::Note(v) => self.note = v,
            Update::Reminders(v) => self.reminders = v,
            Update::Timer(v) => self.timer = v,
            Update::Weather(v) => self.weather = v,
            Update::Air(v) => self.air = v,
            Update::Events(v) => self.events = v,
            // Claude Code's sessions and limits have their own source; neither overwrites the other.
            Update::Agents(v) => {
                self.agents.retain(|a| a.id.starts_with(CLAUDE_ID));
                self.agents.extend(v);
            }
            Update::AgentLimits(v) => {
                self.agent_limits.retain(|l| l.0.starts_with("Claude"));
                self.agent_limits.extend(v);
            }
            Update::Claude(c) => {
                self.agents.retain(|a| !a.id.starts_with(CLAUDE_ID));
                self.agents.splice(0..0, c.sessions.iter().map(|s| s.agent.clone()));
                self.agent_limits.retain(|l| !l.0.starts_with("Claude"));
                self.agent_limits.splice(0..0, c.limits.iter().map(|l| (format!("Claude {}", l.label), l.used)));
                self.claude = *c;
            }
            Update::Downloads(v) => self.downloads = v,
            Update::Chat(m) => {
                self.chat.push(m);
                if self.chat.len() > 200 {
                    self.chat.drain(..50);
                }
            }
            Update::Recording(v) => self.recording = v,
            Update::Call(v) => self.call = v,
            Update::GitHub(v) => self.github = v,
            Update::Rates(v) => self.rates = v,
            Update::Pings(v) => self.pings = v,
            Update::ScreenTime(v) => self.screen_time = v,
            Update::Tiles(v) => self.tiles = v,
            Update::Windows(v) => self.windows = v,
            Update::Toast(v) => self.toast = v,
            Update::Foreground { maximized, fullscreen } => {
                self.maximized = maximized;
                self.fullscreen = fullscreen;
            }
            Update::KeyboardLayout(l, n) => {
                self.keyboard_layout = l;
                self.keyboard_layouts = n;
            }
        }
    }
}

/// How services talk to the app thread. Cheap to clone, usable from any thread.
#[derive(Clone)]
pub struct Tx(std::sync::Arc<dyn Fn(Update) + Send + Sync>);
impl Tx {
    pub fn new(f: impl Fn(Update) + Send + Sync + 'static) -> Tx {
        Tx(std::sync::Arc::new(f))
    }
    pub fn send(&self, u: Update) {
        (self.0)(u)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn claude_and_other_agents_share_the_list() {
        let agent = |id: &str| Agent {
            id: id.into(),
            tool: String::new(),
            title: String::new(),
            detail: String::new(),
            project: String::new(),
            status: AgentStatus::Working,
            since: Local::now(),
        };
        let claude = |ids: &[&str]| {
            let sessions = ids.iter().map(|i| ClaudeSession { agent: agent(i), folder: PathBuf::new(), model: String::new(), context: None, pid: None });
            Update::Claude(Box::new(Claude { sessions: sessions.collect(), ..Default::default() }))
        };
        let ids = |s: &State| s.agents.iter().map(|a| a.id.clone()).collect::<Vec<_>>();
        let mut s = State::default();
        s.apply(claude(&["claude:a", "claude:b"]));
        s.apply(Update::Agents(vec![agent("codex:1")]));
        assert_eq!(ids(&s), ["claude:a", "claude:b", "codex:1"]);
        s.apply(claude(&["claude:b"]));
        s.apply(Update::Agents(vec![]));
        assert_eq!(ids(&s), ["claude:b"]);
    }
    #[test]
    fn stats_history_is_bounded() {
        let mut s = State::default();
        for i in 0..100 {
            s.apply(Update::Stats(Box::new(Stats { cpu: i as f32, ..Default::default() })));
        }
        assert_eq!(s.stats.cpu_hist.len(), HISTORY);
        assert_eq!(s.stats.cpu_hist.back(), Some(&99.));
    }
}
