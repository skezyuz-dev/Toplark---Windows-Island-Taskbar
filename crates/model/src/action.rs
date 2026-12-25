use crate::*;
use toplark_gfx::Rect;
use std::path::PathBuf;

/// Everything the UI can ask for. Grouped by who handles it.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    // ---- app: windows and settings ----
    /// Change one or more settings; the app saves, then redraws.
    SetConfig(Box<Config>),
    /// `None` = first page.
    OpenSettings(Option<String>),
    CloseSettings,
    OpenLedge(Tab),
    CloseLedge,
    /// Keep the ledge open when the pointer leaves (menus, text entry).
    HoldLedge(bool),
    ToggleStart,
    CloseStart,
    TogglePalette,
    ClosePalette,
    /// Popup menu at a rect of the surface that asked. The chosen item's action is run.
    ShowMenu { items: Vec<MenuItem>, anchor: Rect },
    CloseMenu,
    /// Taskbar hover preview for an app group; `anchor` in the taskbar's coordinates.
    ShowPreview { group: String, anchor: Rect },
    HidePreview,
    AddWidget(WidgetConfig),
    RemoveWidget(u64),
    /// Start moving the widget's window with the pointer.
    DragWidget(u64),
    /// Start an OLE drag of files out of the ledge.
    DragFiles(Vec<PathBuf>),
    ExportProfile(PathBuf),
    ImportProfile(PathBuf),
    /// Hide everything and give Windows' own taskbar back, or undo that.
    TogglePause,
    Quit,

    // ---- win: media ----
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    /// Seconds.
    MediaSeek(f64),
    /// Bring the player's window forward.
    MediaOpenApp,
    MediaSelectSession(String),

    // ---- win: sound and controls ----
    SetVolume(f32),
    ToggleMute,
    SetAppVolume(u32, f32),
    ToggleAppMute(u32),
    SelectOutput(String),
    SelectInput(String),
    SetMicVolume(f32),
    ToggleMic,
    SetBrightness(f32),
    ToggleWifi,
    ToggleBluetooth,
    ToggleNightLight,
    ToggleFocusAssist,
    SetPowerPlan(String),
    TestSpeakers,

    // ---- win: windows, taskbar, apps ----
    /// Click on a taskbar button: focus, minimise or launch, as Windows does.
    ActivateGroup(String),
    LaunchNew(String),
    FocusWindow(isize),
    CloseWindow(isize),
    MinimizeWindow(isize),
    CloseGroup(String),
    PinApp(String),
    UnpinApp(String),
    ReorderPins(Vec<String>),
    /// An app id from `State::apps`, a path, or a URI such as `ms-settings:`.
    Launch(String),
    LaunchAdmin(String),
    OpenLocation(String),
    UninstallApp(String),
    TrayClick(String, Button),
    ShowDesktop,
    OpenQuickSettings,
    OpenNotificationCenter,
    /// Windows' own Start.
    OpenSystemStart,
    NextKeyboardLayout,
    EndProcess(u32),
    Power(PowerAction),

    // ---- win: capture ----
    Screenshot,
    Snip,
    ToggleRecording,
    PickColor,

    // ---- win: misc ----
    /// Put text on the clipboard.
    CopyText(String),
    /// Put a history item back on the clipboard; with `paste`, also into the active window.
    UseClip { id: u64, paste: bool, plain: bool },
    /// Open a pinned site in the drawer.
    OpenSite(String),
    CloseSite,

    // ---- services ----
    PinClip(u64, bool),
    DeleteClip(u64),
    /// Clears everything that is not pinned.
    ClearClips,
    AddSnippet(String, String),
    DeleteSnippet(u64),
    AddTodo(String),
    ToggleTodo(u64),
    DeleteTodo(u64),
    SetNote(String),
    /// Free text such as "call mum in 20 min" or "standup 9:30 weekdays".
    AddReminder(String),
    SnoozeReminder(u64, u32),
    DoneReminder(u64),
    DeleteReminder(u64),
    TimerToggle,
    TimerReset,
    /// Minutes to add to (or take from) the focus length.
    TimerAdjust(i32),
    DismissNotification(u64),
    ClearNotifications,
    ShelfAdd(Vec<PathBuf>),
    ShelfRemove(PathBuf),
    ShelfClear,
    /// Start serving the shelf to a phone; sets `State::share`.
    ShareStart,
    ShareStop,
    DeckStart,
    DeckStop,
    DeckAllow(String, bool),
    DeckForget(String),
    RefreshWeather,
    ClearAgents,
    // ---- claude ----
    /// Add our status hooks to Claude Code's settings file. Only ever sent by a click on a button that says so.
    ClaudeConnect,
    /// Take exactly our hooks out again.
    ClaudeDisconnect,
    /// `win`: bring the window that hosts this process (a terminal, an editor) to the front.
    FocusProcess(u32),

    /// Something typed in Start or the palette; results arrive in `State::search`.
    Search(String),
    /// Input from the phone remote; `win` injects it.
    Remote(RemoteInput),
    /// Show a transient message on the ledge.
    Toast(Toast),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAction {
    Lock,
    Sleep,
    Hibernate,
    Restart,
    ShutDown,
    SignOut,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub label: String,
    pub icon: Option<toplark_gfx::Icon>,
    /// `None` = disabled.
    pub action: Option<Action>,
    pub checked: bool,
    /// Draw a separator above.
    pub divider: bool,
    pub danger: bool,
}
impl MenuItem {
    pub fn new(label: impl Into<String>, action: Action) -> Self {
        MenuItem { label: label.into(), icon: None, action: Some(action), checked: false, divider: false, danger: false }
    }
    pub fn icon(mut self, i: toplark_gfx::Icon) -> Self {
        self.icon = Some(i);
        self
    }
    pub fn checked(mut self, c: bool) -> Self {
        self.checked = c;
        self
    }
    pub fn divider(mut self) -> Self {
        self.divider = true;
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RemoteInput {
    MouseMove(f32, f32),
    /// Button and pressed state.
    MouseButton(Button, bool),
    Scroll(f32, f32),
    Text(String),
    /// Named key: "enter", "esc", "space", "left", "f5", "ctrl+shift+t"...
    Key(String),
    /// Press (`true`) or release one named key, for the phone's game pad.
    KeyState(String, bool),
}
