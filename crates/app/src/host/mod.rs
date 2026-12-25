//! The Windows side of the app: one UI thread that owns the state, the scenes and their windows.
//!
//! `run` sleeps until a message, another thread's mail or a frame is due, then calls `App::tick`.
mod actions;
mod backdrop;
mod claude;
mod config;
mod crash;
mod desk;
mod dnd;
mod explorer;
mod hooks;
mod inbox;
mod input;
mod parts;
mod popups;
mod protect;
mod surfaces;
mod sys;
mod thumbs;
mod tray;
mod waiter;
mod wallpaper;
mod window;

use inbox::{Inbox, Mail};
use toplark_model::*;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use surfaces::{Env, Kind, SceneBox, Surface};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Posted by a second instance: 0 = open the ledge, 1 = open Settings, 2 = quit.
const WM_SECOND: u32 = WM_APP + 3;
const HOST_CLASS: windows::core::PCWSTR = w!("ToplarkHost");
const FADE_OUT: Duration = Duration::from_millis(110);
/// Frames due this soon are drawn now rather than after another short sleep.
const SLACK: Duration = Duration::from_micros(800);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mode {
    /// Sample data, nothing real is read or changed.
    pub demo: bool,
    /// Ledge only: for when something else misbehaves.
    pub safe: bool,
}

pub struct App {
    env: Env,
    surfaces: Vec<Surface>,
    next_id: u32,
    mode: Mode,
    host: HWND,
    inbox: Arc<Inbox>,
    win: Option<toplark_win::WinServices>,
    svc: Option<toplark_services::Services>,
    claude: Option<toplark_claude::ClaudeService>,
    /// Actions waiting to run, with the surface they came from.
    todo: VecDeque<(Action, Option<u32>)>,
    /// Files to drag out; done outside of `tick` because OLE runs its own message loop.
    drag_out: Option<Vec<PathBuf>>,
    drag: Option<input::Drag>,
    /// Last foreground window that is not ours: gets the focus back.
    back: HWND,
    toast_end: Option<Instant>,
    /// Alt+Tab appears only when Alt is held a moment, so quick switches do not flash.
    switcher_at: Option<Instant>,
    store: config::Store,
    parts: parts::Parts,
    thumbs: Vec<thumbs::Thumb>,
    /// Screen whose foreground window is full-screen.
    full: Option<usize>,
    /// When to look again whether widgets are still behind the apps.
    tidy: [Option<Instant>; 2],
    /// First run, and its Settings window has not been closed yet.
    welcoming: bool,
    _front: desk::ForegroundWatch,
    /// Settings is recording a shortcut, so ours must not get in the way.
    recording: bool,
    paused: bool,
    locked: bool,
    quit: bool,
}

enum Step {
    Wait(Option<Instant>),
    DragOut(HWND, Vec<PathBuf>),
    Quit,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

/// `None` when the app is already busy further up the stack or not running.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Called by the window procedure for WM_NCHITTEST.
fn hit_test(h: HWND, x: i32, y: i32) -> bool {
    with_app(|a| a.surfaces.iter().find(|s| s.win.hwnd == h).is_none_or(|s| s.pressed || s.hit(x, y, &a.env))).unwrap_or(true)
}

/// Appends a line to `toplark.log`; for problems worth knowing about that are not crashes.
pub fn log(s: &str) {
    use std::io::Write;
    if cfg!(debug_assertions) {
        eprintln!("{s}");
    }
    let p = sys::data_dir().join("toplark.log");
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 128 * 1024) {
        _ = std::fs::remove_file(&p);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        _ = writeln!(f, "{} {s}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
}

pub fn main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    if let Some(i) = args.iter().position(|a| a == "--guard") {
        if let Some(pid) = args.get(i + 1).and_then(|p| p.parse().ok()) {
            explorer::guard(pid);
        }
        return 0;
    }
    crash::install();
    let mode = Mode { demo: has("--demo"), safe: has("--safe") };
    // SAFETY: plain calls without borrowed memory; the mutex handle lives until the process ends.
    unsafe {
        let other = CreateMutexW(None, false, w!("Local\\ToplarkSingleInstance"));
        if other.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(HOST_CLASS, None) {
                let what = if has("--quit") { 2 } else { has("--settings") as usize };
                // The running instance may take the foreground, since the user started us.
                _ = AllowSetForegroundWindow(ASFW_ANY);
                _ = PostMessageW(Some(h), WM_SECOND, WPARAM(what), LPARAM(0));
            }
            return 0;
        }
        if has("--quit") {
            return 0;
        }
        _ = OleInitialize(None);
    }
    window::register_class();
    thumbs::register_class();
    // A crash may have left Windows' taskbar hidden.
    explorer::restore();
    let ok = App::start(mode, has("--settings"), has("--startup")).is_some();
    if ok {
        run();
    }
    let app = APP.with(|a| a.borrow_mut().take());
    drop(app);
    // SAFETY: matches OleInitialize; every COM object of this thread is gone.
    unsafe { OleUninitialize() };
    !ok as i32
}

fn run() {
    let waiter = waiter::Waiter::new();
    let watch = with_app(|a| a.store.watch_handle()).flatten();
    loop {
        pump();
        match with_app(App::tick).unwrap_or(Step::Quit) {
            Step::Quit => break,
            Step::DragOut(h, files) => {
                // OLE's message loop takes over; this timer keeps our frames coming.
                // SAFETY: timer on the host window, removed right after.
                unsafe {
                    let host = with_app(|a| a.host);
                    SetTimer(host, 1, 15, None);
                    dnd::drag_files(h, &files);
                    _ = KillTimer(host, 1);
                }
                with_app(|a| a.end_press(h));
            }
            Step::Wait(t) => waiter.wait(t, watch.as_slice()),
        }
    }
}

fn pump() {
    let mut m = MSG::default();
    // SAFETY: standard message loop.
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

unsafe extern "system" fn host_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        // Seen by `tick`, which runs after every message anyway.
        inbox::WM_WAKE => {}
        WM_TIMER => {
            // Only runs inside a foreign message loop. Whatever ends the app waits for the real one.
            with_app(|a| a.tick_nested());
        }
        WM_ENDSESSION if wp.0 != 0 => {
            // The process ends as soon as this returns.
            explorer::restore();
            with_app(|a| {
                a.store.flush(&a.env.config);
                if let Some(s) = &a.svc {
                    s.flush();
                }
            });
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => window::push(h, window::Raw::Display),
        WM_SETTINGCHANGE | WM_POWERBROADCAST | WM_HOTKEY | WM_WTSSESSION_CHANGE | WM_SECOND | tray::WM_TRAY => {
            window::push(h, window::Raw::Host(m, wp.0, lp.0));
        }
        // SAFETY: unchanged arguments of a live window; the message id never changes once registered.
        _ => unsafe {
            if m == taskbar_created() {
                window::push(h, window::Raw::Host(m, wp.0, lp.0));
            }
            return DefWindowProcW(h, m, wp, lp);
        },
    }
    // WM_POWERBROADCAST wants TRUE.
    LRESULT((m == WM_POWERBROADCAST) as isize)
}

/// Broadcast by Explorer when it (re)starts.
fn taskbar_created() -> u32 {
    use std::sync::OnceLock;
    static ID: OnceLock<u32> = OnceLock::new();
    // SAFETY: registers a constant name.
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

impl App {
    fn start(mode: Mode, settings: bool, at_login: bool) -> Option<()> {
        // SAFETY: the class is copied; the window is destroyed when the thread ends.
        let host = unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(host_proc), hInstance: sys::instance(), lpszClassName: HOST_CLASS, ..Default::default() });
            // Hidden but not message-only: those miss broadcasts such as WM_DISPLAYCHANGE.
            CreateWindowExW(WS_EX_TOOLWINDOW, HOST_CLASS, w!("Toplark"), WS_POPUP, 0, 0, 0, 0, None, None, Some(sys::instance()), None).ok()?
        };
        // SAFETY: our window; Windows drops the registration together with it.
        unsafe { _ = WTSRegisterSessionNotification(host, NOTIFY_FOR_THIS_SESSION) };
        let data = sys::data_dir();
        let inbox = Arc::new(Inbox::default());
        inbox.set_host(host);
        let (state, config) =
            if mode.demo { (demo::state(), config::demo_config()) } else { (State::default(), toplark_services::load_config(&data)) };
        let first_run = config.first_run;
        let mut app = App {
            env: Env::new(state, config, sys::monitors()),
            surfaces: vec![],
            next_id: 1,
            mode,
            host,
            win: None,
            svc: None,
            claude: None,
            todo: VecDeque::new(),
            drag_out: None,
            drag: None,
            back: HWND::default(),
            toast_end: None,
            switcher_at: None,
            store: config::Store::new(data.clone(), !mode.demo),
            parts: parts::Parts::new(host, inbox.clone()),
            thumbs: vec![],
            full: None,
            tidy: [None; 2],
            welcoming: first_run && !mode.demo && !at_login,
            _front: desk::ForegroundWatch::new(),
            recording: false,
            paused: false,
            locked: false,
            quit: false,
            inbox,
        };
        // Windows first, so something is on screen before slower services start.
        app.config_applied(None);
        app.frames();
        if !mode.demo {
            let tx = |inbox: &Arc<Inbox>| {
                let i = inbox.clone();
                Tx::new(move |u| i.send(Mail::Update(u)))
            };
            app.svc = Some(toplark_services::Services::start_with(&app.env.config, data.clone(), tx(&app.inbox), Some(Box::new(protect::Dpapi))));
            app.claude = Some(toplark_claude::ClaudeService::start(&app.env.config, data, tx(&app.inbox), Some(Arc::new(protect::Dpapi))));
            app.win = Some(toplark_win::WinServices::start(&app.env.config, tx(&app.inbox)));
        }
        if first_run && !mode.demo && !at_login {
            let mut c = app.env.config.clone();
            c.first_run = false;
            app.push(Action::SetConfig(Box::new(c)));
            app.push(Action::OpenLedge(Tab::Controls));
            app.push(Action::OpenSettings(None));
        } else if settings {
            app.push(Action::OpenSettings(None));
        }
        APP.with(|a| *a.borrow_mut() = Some(app));
        Some(())
    }

    fn push(&mut self, a: Action) {
        self.todo.push_back((a, None));
    }

    fn tick(&mut self) -> Step {
        self.drain();
        self.timers();
        self.frames();
        self.drain();
        if self.quit {
            return Step::Quit;
        }
        if let Some(files) = self.drag_out.take() {
            let from = self.surfaces.iter().find(|s| s.pressed).map_or(self.host, |s| s.win.hwnd);
            return Step::DragOut(from, files);
        }
        Step::Wait(self.deadline())
    }

    fn tick_nested(&mut self) {
        self.drain();
        self.timers();
        self.frames();
    }

    fn drain(&mut self) {
        for m in self.inbox.take() {
            self.mail(m);
        }
        while let Some((h, r)) = window::take_raw() {
            self.raw(h, r);
        }
        self.run_todo();
        self.sync_recording();
    }

    fn mail(&mut self, m: Mail) {
        match m {
            Mail::Update(u) => self.update(u),
            Mail::Snap(id, s) => {
                self.env.snaps.insert(id, s);
                if let Some(s) = self.surfaces.iter_mut().find(|s| s.id == id) {
                    s.mark();
                }
            }
            Mail::Wall(name, s) => {
                let on = self.env.monitor_named(&name);
                self.env.walls.insert(name, s);
                for s in self.surfaces.iter_mut().filter(|s| s.monitor == on) {
                    if self.env.sees_through(&s.kind) && !self.env.snaps.contains_key(&s.id) {
                        s.mark();
                    }
                }
            }
            Mail::Hook(e) => self.hook(e),
            Mail::Thumbs(list) => {
                let Some(i) = self.find(&Kind::AltTab) else { return };
                for (h, picture) in list {
                    if let Some(w) = self.env.state.windows.iter_mut().find(|w| w.hwnd == h) {
                        w.thumb = Some(picture);
                    }
                }
                self.surfaces[i].mark();
            }
        }
    }

    fn update(&mut self, u: Update) {
        if let Some(s) = &self.svc {
            s.observe(&u);
        }
        if let Update::Run(a) = u {
            if crate::trust::may_run_remotely(&a) {
                self.push(a);
            } else {
                log("refused an action from outside the UI");
            }
            return;
        }
        for s in &mut self.surfaces {
            if s.cares(&u, &self.env) {
                s.mark();
            }
        }
        if let Update::Toast(t) = &u {
            self.toast_end = t.as_ref().map(|t| Instant::now() + Duration::from_secs_f32(t.secs.clamp(0.5, 30.)));
        }
        if let (Update::Windows(new), Some(s)) = (&u, self.find(&Kind::AltTab)) {
            // A window closed while the switcher is open.
            let gone: Vec<isize> = self.env.state.windows.iter().map(|w| w.hwnd).filter(|h| !new.iter().any(|w| w.hwnd == *h)).collect();
            if let SceneBox::AltTab(a) = &mut self.surfaces[s].scene {
                gone.into_iter().for_each(|h| a.remove(h));
            }
        }
        let foreground = matches!(u, Update::Foreground { .. } | Update::Game(_));
        let claude = matches!(u, Update::Claude(_));
        // An app can open or come forward without taking the focus.
        let windows = matches!(u, Update::Taskbar(_) | Update::Windows(_));
        let tick = matches!(u, Update::Stats(_));
        self.env.state.apply(u);
        if claude {
            self.offer_claude();
        }
        if foreground {
            self.foreground_changed();
        }
        if windows {
            self.restacked();
        } else if tick {
            self.tidy_widgets();
        }
    }

    fn timers(&mut self) {
        let now = Instant::now();
        let due = |t: &mut Option<Instant>| t.is_some_and(|x| x <= now) && t.take().is_some();
        if due(&mut self.toast_end) {
            self.update(Update::Toast(None));
        }
        // Both, not only the first: `|` does not stop early.
        if self.tidy.iter_mut().fold(false, |a, t| due(t) | a) {
            self.tidy_widgets();
        }
        if due(&mut self.switcher_at) {
            if let Some(i) = self.find(&Kind::AltTab) {
                self.surfaces[i].hidden = false;
                self.surfaces[i].mark();
            }
        }
        if let Some(c) = self.store.tick(&self.env.config, now) {
            self.set_config(c);
        }
    }

    /// Draws every surface that is due.
    fn frames(&mut self) {
        let now = Instant::now();
        let mut drawn = false;
        for i in 0..self.surfaces.len() {
            let s = &mut self.surfaces[i];
            if s.due(&self.env).is_none_or(|t| t > now + SLACK) {
                continue;
            }
            if let Some(since) = s.dying {
                let k = 1. - since.elapsed().as_secs_f32() / FADE_OUT.as_secs_f32();
                s.win.set_alpha((k.clamp(0., 1.) * 255.) as u8);
                s.wait_frame(now);
                continue;
            }
            s.frame(now, &self.env);
            let id = s.id;
            self.todo.extend(s.scene.get_mut().poll().into_iter().map(|a| (a, Some(id))));
            drawn = true;
            if matches!(s.kind, Kind::Preview(_)) {
                self.place_thumbs();
            }
        }
        self.surfaces.retain(|s| s.dying.is_none_or(|t| t.elapsed() < FADE_OUT));
        if drawn {
            self.sync_focus();
            self.watch_backdrops();
        }
    }

    fn deadline(&self) -> Option<Instant> {
        let frames = self.surfaces.iter().filter_map(|s| s.due(&self.env));
        let timers = [self.toast_end, self.switcher_at, self.store.due(), self.tidy[0], self.tidy[1]];
        frames.chain(timers.into_iter().flatten()).min()
    }

    // ---- surfaces ----

    fn find(&self, k: &Kind) -> Option<usize> {
        self.surfaces.iter().position(|s| s.dying.is_none() && same_slot(&s.kind, k))
    }

    /// Creates the surface, replacing one of the same kind.
    fn open(&mut self, kind: Kind, scene: SceneBox, monitor: usize, setup: impl FnOnce(&mut Surface)) -> Option<u32> {
        if let Some(i) = self.find(&kind) {
            self.surfaces.remove(i);
        }
        let id = self.next_id;
        self.next_id += 1;
        let mut s = match Surface::new(id, kind, scene, monitor) {
            Ok(s) => s,
            Err(e) => {
                log(&format!("cannot create a window: {e}"));
                return None;
            }
        };
        setup(&mut s);
        if let Kind::Widget(_) = s.kind {
            // New windows start in front of everything.
            desk::settle(&s.win);
        }
        if s.kind.takes_drops() {
            dnd::accept_files(s.win.hwnd);
        }
        self.surfaces.push(s);
        self.exclude_glass();
        Some(id)
    }

    /// Fades a surface out and gives the focus back.
    fn close(&mut self, kind: &Kind) {
        let Some(i) = self.find(kind) else { return };
        let (id, parent, focused) = (self.surfaces[i].id, self.surfaces[i].parent, self.surfaces[i].focused);
        if matches!(kind, Kind::Preview(_)) {
            self.thumbs.clear();
        }
        dnd::forget_window(self.surfaces[i].win.hwnd);
        if self.env.config.motion > 0. && !self.surfaces[i].hidden {
            self.surfaces[i].dying = Some(Instant::now());
            self.surfaces[i].win.set_click_through(true);
        } else {
            self.surfaces.remove(i);
        }
        self.env.snaps.remove(&id);
        if self.drag.as_ref().is_some_and(|d| d.surface == id) {
            self.drag = None;
        }
        if focused {
            self.return_focus(parent);
        }
        match kind {
            Kind::Menu => self.menu_closed(parent),
            // Pictures of every window are too big to keep.
            Kind::AltTab => self.env.state.windows.iter_mut().for_each(|w| w.thumb = None),
            Kind::Settings => {
                self.welcoming = false;
                self.offer_claude();
            }
            _ => {}
        }
    }

    fn place_thumbs(&mut self) {
        let Some(s) = self.find(&Kind::Preview(String::new())).map(|i| &self.surfaces[i]) else { return };
        let SceneBox::Preview(p) = &s.scene else { return };
        let want = p.thumbs();
        self.thumbs.retain(|t| want.iter().any(|(h, _)| *h == t.source));
        for (h, r) in want {
            let at = s.to_desktop(r, &self.env);
            match self.thumbs.iter_mut().find(|t| t.source == h) {
                Some(t) => t.place(at),
                None => {
                    if let Some(mut t) = thumbs::Thumb::new(s.win.hwnd, h) {
                        t.place(at);
                        self.thumbs.push(t);
                    }
                }
            }
        }
    }

    // ---- glass ----

    fn exclude_glass(&mut self) {
        for s in &mut self.surfaces {
            let want = self.env.theme_for(&s.kind).glass.is_some() && !matches!(s.kind, Kind::Widget(_));
            if want != s.sees_behind {
                // Under Wine the call succeeds without doing anything, and glass would see itself.
                s.sees_behind = want && !sys::is_wine() && s.win.exclude_from_capture(true);
                if !want {
                    s.win.exclude_from_capture(false);
                    self.env.snaps.remove(&s.id);
                }
            }
        }
    }

    fn watch_backdrops(&mut self) {
        let mut regions = HashMap::new();
        for s in self.surfaces.iter().filter(|s| s.sees_behind && !s.hidden && s.dying.is_none()) {
            let m = self.env.monitor(s.monitor);
            // Refraction looks past the edge; the grid keeps a growing window from asking for a
            // slightly different picture every frame.
            let r = s.win.rect().grow(m.px(16.));
            let (x, y) = (r.x.div_euclid(64) * 64, r.y.div_euclid(64) * 64);
            let area = crate::place::Px::new(x, y, (r.right() - x + 63) / 64 * 64, (r.bottom() - y + 63) / 64 * 64);
            regions.insert(s.id, (area.intersect(&m.rect), m.scale));
        }
        self.parts.watch(regions);
    }
}

/// Popups exist once, whatever they show.
fn same_slot(a: &Kind, b: &Kind) -> bool {
    a == b || matches!((a, b), (Kind::Preview(_), Kind::Preview(_)))
}
