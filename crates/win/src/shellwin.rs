//! Open windows as taskbar buttons, the window in front, and time spent per app.
//!
//! One hidden top-level window (message-only windows miss broadcasts) collects shell hook,
//! accessibility and power/device/display messages. Handlers only queue; work happens in the loop,
//! so a message arriving in the middle of a call can never re-enter us.
use crate::ctx::Ctx;
use crate::logic::rules::{self, Click, GroupInfo};
use crate::logic::screentime::ScreenTime;
use crate::util::*;
use crate::winfo::*;
use crate::{brightness, controls, hwnd, icons, misc, pins, process};
use toplark_gfx::Image;
use toplark_model::{Action, TaskGroup, Update, Win};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::RegisterPowerSettingNotification;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::SystemServices::{GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING, GUID_POWERSCHEME_PERSONALITY};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, GetLastInputInfo, HKL, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Msg {
    Activate(String),
    LaunchNew(String),
    Focus(isize),
    /// Bring the window hosting this process forward.
    FocusProcess(u32),
    Close(isize),
    Minimize(isize),
    CloseGroup(String),
    /// Bring the program with this media-session id forward.
    FocusApp(String),
    Pin(String),
    Unpin(String),
    Reorder(Vec<String>),
    NextLayout,
    Config,
    Quit,
}

/// A queue whose reader sleeps in GetMessage and so needs a nudge.
pub struct Remote {
    pub tx: Sender<Msg>,
    pub hwnd: AtomicIsize,
}
impl Remote {
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        let h = self.hwnd.load(Relaxed);
        if h != 0 {
            // SAFETY: posting to a stale window only fails.
            unsafe {
                let _ = PostMessageW(Some(hwnd(h)), WM_APP, WPARAM(0), LPARAM(0));
            }
        }
    }
}

enum Ev {
    /// Message, wParam, lParam (only read when it is a plain number, never a pointer).
    Msg(u32, usize, isize),
    Win(u32, isize),
}
thread_local! { static QUEUE: RefCell<Vec<Ev>> = const { RefCell::new(vec![]) }; }
fn queue(e: Ev) {
    QUEUE.with(|q| q.borrow_mut().push(e));
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if matches!(m, WM_APP | WM_TIMER | WM_POWERBROADCAST | WM_DEVICECHANGE | WM_DISPLAYCHANGE) || m >= 0xC000 {
        queue(Ev::Msg(m, w.0, l.0));
    }
    // SAFETY: forwards the arguments we were called with.
    unsafe { DefWindowProcW(h, m, w, l) }
}
unsafe extern "system" fn on_win_event(_: HWINEVENTHOOK, ev: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && child == 0 && !h.is_invalid() {
        queue(Ev::Win(ev, h.0 as isize));
    }
}

/// Which program a taskbar group belongs to, for launching groups that are not in the app list.
static EXES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
pub fn exe_for(id: &str) -> Option<String> {
    EXES.lock().ok()?.as_ref()?.get(id).cloned()
}

struct Known {
    group: String,
    exe: String,
    icon: Option<Image>,
    since: f64,
}

const T_REFRESH: usize = 1;
const T_FRONT: usize = 2;
const T_SLOW: usize = 3;
const T_SECOND_LOOK: usize = 4;

struct Shell {
    ctx: Arc<Ctx>,
    h: HWND,
    known: HashMap<isize, Known>,
    mru: Vec<isize>,
    order: Vec<String>,
    attention: Vec<isize>,
    /// Last window in front that is not ours.
    front: isize,
    follow: Option<HWINEVENTHOOK>,
    system_pins: Vec<String>,
    groups: Vec<TaskGroup>,
    windows: Vec<Win>,
    cover: (bool, bool),
    layout: (String, usize),
    refresh_due: f64,
    time: ScreenTime,
    time_at: f64,
    time_app: String,
    time_sent: (f64, Vec<(String, u32)>),
}

pub fn run(ctx: Arc<Ctx>, rx: Receiver<Msg>) {
    let _com = Com::sta();
    let Some(h) = create_window() else { return };
    ctx.to.shell.hwnd.store(h.0 as isize, Relaxed);
    // SAFETY: `h` lives until the end of this function; hooks are removed below.
    let (shellhook, created, hooks) = unsafe {
        let _ = RegisterShellHookWindow(h);
        for g in [&GUID_ACDC_POWER_SOURCE, &GUID_BATTERY_PERCENTAGE_REMAINING, &GUID_POWERSCHEME_PERSONALITY] {
            let _ = RegisterPowerSettingNotification(HANDLE(h.0), g, DEVICE_NOTIFY_WINDOW_HANDLE);
        }
        // Commands sent before the window existed.
        let _ = PostMessageW(Some(h), WM_APP, WPARAM(0), LPARAM(0));
        // CLOAKED covers virtual desktops and store apps, which never really hide.
        let hooks = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ]
        .map(|(a, b)| SetWinEventHook(a, b, None, Some(on_win_event), 0, 0, WINEVENT_OUTOFCONTEXT));
        (RegisterWindowMessageW(w!("SHELLHOOK")), RegisterWindowMessageW(w!("TaskbarCreated")), hooks)
    };
    let mut s = Shell {
        time: std::fs::read_to_string(data_dir().join("screentime.json")).ok().and_then(|t| ScreenTime::from_json(&t)).unwrap_or_default(),
        ctx,
        h,
        known: HashMap::new(),
        mru: vec![],
        order: vec![],
        attention: vec![],
        front: 0,
        follow: None,
        system_pins: pins::from_windows(),
        groups: vec![],
        windows: vec![],
        cover: (false, false),
        layout: Default::default(),
        refresh_due: f64::MAX,
        time_at: now(),
        time_app: String::new(),
        time_sent: (0., vec![]),
    };
    // SAFETY: plain getter.
    s.front_changed(unsafe { GetForegroundWindow() }.0 as isize);
    s.refresh();
    s.slow();

    let mut m = MSG::default();
    // SAFETY: standard message loop on the thread that owns the window.
    'main: while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
        unsafe {
            DispatchMessageW(&m);
        }
        loop {
            let evs = QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()));
            if evs.is_empty() {
                break;
            }
            for e in evs {
                match e {
                    Ev::Win(ev, h) => s.win_event(ev, h),
                    Ev::Msg(WM_APP, _, _) => {
                        while let Ok(m) = rx.try_recv() {
                            if matches!(m, Msg::Quit) {
                                break 'main;
                            }
                            s.command(m);
                        }
                    }
                    Ev::Msg(WM_TIMER, id, _) => s.timer(id),
                    Ev::Msg(WM_POWERBROADCAST, _, _) => {
                        let _ = s.ctx.to.controls.send(controls::Msg::Power);
                    }
                    Ev::Msg(WM_DEVICECHANGE, _, _) => {
                        let _ = s.ctx.to.controls.send(controls::Msg::Hardware);
                    }
                    Ev::Msg(WM_DISPLAYCHANGE, _, _) => {
                        let _ = s.ctx.to.brightness.send(brightness::Msg::Displays);
                        s.schedule(0.3);
                    }
                    Ev::Msg(m, w, l) if m == shellhook => s.shell_hook(w, l),
                    Ev::Msg(m, ..) if m == created => s.schedule(1.),
                    Ev::Msg(..) => {}
                }
            }
        }
    }
    s.save_time();
    // SAFETY: undoes the registrations above.
    unsafe {
        for h in hooks.into_iter().chain(s.follow) {
            let _ = UnhookWinEvent(h);
        }
        let _ = DeregisterShellHookWindow(h);
        let _ = DestroyWindow(h);
    }
}

/// Where Toplark keeps small files of its own.
pub fn data_dir() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA").map(Into::into).unwrap_or_else(std::env::temp_dir).join(toplark_model::APP_NAME)
}

fn create_window() -> Option<HWND> {
    // SAFETY: class and window are created with static strings and a matching procedure.
    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        let c = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: w!("ToplarkServices"), ..Default::default() };
        RegisterClassW(&c);
        CreateWindowExW(WS_EX_TOOLWINDOW, w!("ToplarkServices"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(hinst.into()), None).ok()
    }
}

impl Shell {
    /// Refreshes once after `delay` seconds, however many events ask for it.
    fn schedule(&mut self, delay: f64) {
        let due = now() + delay;
        if due < self.refresh_due {
            self.refresh_due = due;
            self.set_timer(T_REFRESH, (delay * 1000.) as u32);
        }
    }
    fn set_timer(&self, id: usize, ms: u32) {
        // SAFETY: our window; the same id replaces a pending timer.
        unsafe {
            SetTimer(Some(self.h), id, ms, None);
        }
    }
    fn timer(&mut self, id: usize) {
        if id != T_SLOW {
            // SAFETY: our own timer.
            unsafe {
                let _ = KillTimer(Some(self.h), id);
            }
        }
        match id {
            T_REFRESH | T_SECOND_LOOK => self.refresh(),
            T_FRONT => self.check_cover(),
            _ => self.slow(),
        }
    }

    fn win_event(&mut self, ev: u32, h: isize) {
        match ev {
            EVENT_SYSTEM_FOREGROUND => self.front_changed(h),
            // Dragging a window sends hundreds of these.
            EVENT_OBJECT_LOCATIONCHANGE => {
                if h == self.front {
                    self.set_timer(T_FRONT, 80);
                }
            }
            // Titles with spinners change many times a second.
            EVENT_OBJECT_NAMECHANGE => {
                if self.known.contains_key(&h) {
                    self.schedule(0.4);
                }
            }
            EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED => {
                if self.known.contains_key(&h) {
                    self.schedule(0.04);
                }
            }
            // Child windows come through here too.
            // SAFETY: plain getter.
            _ => {
                if unsafe { GetAncestor(hwnd(h), GA_ROOT) } == hwnd(h) {
                    self.schedule(0.04);
                }
            }
        }
    }

    fn shell_hook(&mut self, code: usize, h: isize) {
        const FLASH: usize = 0x8006;
        const LANGUAGE: usize = 8;
        match code {
            LANGUAGE => self.read_layout(),
            FLASH => {
                // SAFETY: plain getter.
                if h != unsafe { GetForegroundWindow() }.0 as isize && !self.attention.contains(&h) {
                    self.attention.push(h);
                    self.schedule(0.02);
                }
            }
            _ => self.schedule(0.04),
        }
    }

    fn front_changed(&mut self, h: isize) {
        self.count_time();
        if h == 0 || process::window_pid(h) == std::process::id() {
            self.schedule(0.02);
            return;
        }
        self.front = h;
        self.attention.retain(|a| *a != h);
        self.mru.retain(|m| *m != h);
        self.mru.insert(0, h);
        let pid = process::window_pid(h);
        // SAFETY: the hook is limited to the program in front, so it costs nothing elsewhere.
        unsafe {
            if let Some(f) = self.follow.take() {
                let _ = UnhookWinEvent(f);
            }
            if pid != 0 {
                let ev = EVENT_OBJECT_LOCATIONCHANGE;
                self.follow = Some(SetWinEventHook(ev, ev, None, Some(on_win_event), pid, 0, WINEVENT_OUTOFCONTEXT)).filter(|h| !h.is_invalid());
            }
        }
        let path = process::path(pid).unwrap_or_default();
        let locked = process::file_name(&path).eq_ignore_ascii_case("lockapp.exe");
        self.time_app = if locked || path.is_empty() { String::new() } else { process::friendly_name(&path) };
        self.check_cover();
        self.read_layout();
        self.schedule(0.02);
    }

    fn check_cover(&mut self) {
        let c = cover(hwnd(self.front));
        if c != self.cover {
            self.cover = c;
            self.ctx.tx.send(Update::Foreground { maximized: c.0, fullscreen: c.1 });
        }
        let pid = process::window_pid(self.front);
        let game = c.1 && process::path(pid).is_some_and(|p| !rules::is_not_a_game(process::file_name(&p)));
        let game = if game { pid } else { 0 };
        if self.ctx.game_pid.swap(game, Relaxed) != game {
            self.ctx.fps.notify();
        }
    }

    fn read_layout(&mut self) {
        // SAFETY: plain getters with a sized buffer.
        let (id, n, first) = unsafe {
            let tid = GetWindowThreadProcessId(hwnd(self.front), None);
            let mut all = [HKL::default(); 16];
            let n = GetKeyboardLayoutList(Some(&mut all)).max(0) as usize;
            (GetKeyboardLayout(tid).0 as usize & 0xffff, n, all[0].0 as usize & 0xffff)
        };
        // Console windows report nothing; keep what we had, or take the first installed one.
        let id = match id {
            0 if self.layout.0.is_empty() => first,
            0 => return,
            id => id,
        };
        let l = (layout_name(id as u32), n);
        if l != self.layout {
            self.layout = l.clone();
            self.ctx.tx.send(Update::KeyboardLayout(l.0, l.1));
        }
    }

    fn describe(&self, h: HWND) -> Known {
        let id = h.0 as isize;
        let pid = process::window_pid(id);
        let exe = process::path(pid).unwrap_or_default();
        let aumid = window_aumid(h, pid);
        let group = rules::canonical_id(aumid.as_deref().unwrap_or(&exe));
        let icon = match &aumid {
            Some(a) => icons::of_app(a).or_else(|| icons::of_window(id)).or_else(|| icons::of_path(&exe)),
            None if exe.is_empty() => icons::of_window(id),
            None => icons::of_path(&exe).or_else(|| icons::of_window(id)),
        };
        if let (Ok(mut e), false) = (EXES.lock(), exe.is_empty()) {
            e.get_or_insert_default().insert(group.clone(), exe.clone());
        }
        // Protected programs hide their path; the title is then the best name there is.
        Known { group: if group.is_empty() { format!("window:{}", title(h)) } else { group }, exe, icon, since: now() }
    }

    fn refresh(&mut self) {
        self.refresh_due = f64::MAX;
        let t = now();
        let mut wins = vec![];
        let mut fresh = false;
        for h in top_level() {
            let id = h.0 as isize;
            if !rules::on_taskbar(&facts(h)) {
                continue;
            }
            // Many programs set their app id a moment after showing the window, so look twice.
            let since = self.known.get(&id).map(|k| k.since);
            if since.is_none_or(|s| t - s < 1.) {
                fresh |= since.is_none();
                let k = Known { since: since.unwrap_or(t), ..self.describe(h) };
                self.known.insert(id, k);
            }
            let k = &self.known[&id];
            wins.push(Win {
                hwnd: id,
                title: title(h),
                group: k.group.clone(),
                icon: k.icon.clone(),
                // SAFETY: plain getter.
                minimized: unsafe { IsIconic(h) }.as_bool(),
                monitor: monitor(h).1,
                thumb: None,
            });
        }
        if fresh {
            self.set_timer(T_SECOND_LOOK, 900);
        }
        let open = |h: &isize| wins.iter().any(|w| w.hwnd == *h);
        self.known.retain(|h, _| open(h));
        self.mru.retain(open);
        self.attention.retain(open);
        // EnumWindows goes from front to back, the best guess for windows never seen in front.
        let unseen: Vec<isize> = wins.iter().map(|w| w.hwnd).filter(|h| !self.mru.contains(h)).collect();
        self.mru.extend(unseen);
        wins.sort_by_key(|w| self.mru.iter().position(|h| *h == w.hwnd));

        let (pins, active) = (self.pins(), self.active());
        let known = &self.known;
        let groups = rules::build_groups(&wins, &pins, &mut self.order, active, &self.attention, |id| {
            let of = known.values().find(|k| rules::same(&k.group, id));
            group_info(id, of.map(|k| (k.exe.as_str(), k.icon.clone())))
        });
        if groups != self.groups {
            self.groups = groups.clone();
            self.ctx.tx.send(Update::Taskbar(groups));
        }
        if wins != self.windows {
            self.windows = wins.clone();
            self.ctx.tx.send(Update::Windows(wins));
        }
    }

    /// The button to show as active: the window in front or, for dialogs, the one that owns it.
    fn active(&self) -> isize {
        // SAFETY: plain getters.
        let (front, owner) = unsafe {
            let f = GetForegroundWindow();
            (f.0 as isize, GetAncestor(f, GA_ROOTOWNER).0 as isize)
        };
        if self.known.contains_key(&front) { front } else { owner }
    }
    fn pins(&self) -> Vec<String> {
        let p = &self.ctx.cfg().taskbar.pins;
        if p.is_empty() { self.system_pins.clone() } else { p.clone() }
    }
    fn set_pins(&self, mut pins: Vec<String>) {
        pins.retain(|p| !p.is_empty());
        if pins.is_empty() {
            // An empty list means "use Windows' pins"; this one means "none".
            pins.push(String::new());
        }
        let mut c = (*self.ctx.cfg()).clone();
        c.taskbar.pins = pins;
        self.ctx.run(Action::SetConfig(Box::new(c)));
    }
    fn of_group<'a>(&'a self, id: &'a str) -> impl Iterator<Item = isize> + 'a {
        self.windows.iter().filter(move |w| rules::same(&w.group, id)).map(|w| w.hwnd)
    }

    fn command(&mut self, m: Msg) {
        match m {
            Msg::Activate(id) => {
                let hs: Vec<isize> = self.of_group(&id).collect();
                match rules::click(&hs, self.active(), &self.mru) {
                    Click::Launch => self.launch(id),
                    Click::Focus(h) => focus(h),
                    Click::Minimize(h) => sys_command(h, SC_MINIMIZE),
                }
            }
            Msg::LaunchNew(id) => self.launch(id),
            Msg::Focus(h) => focus(h),
            Msg::FocusProcess(pid) => {
                if let Some(h) = host_window(pid) {
                    focus(h);
                }
            }
            Msg::Close(h) => sys_command(h, SC_CLOSE),
            Msg::Minimize(h) => sys_command(h, SC_MINIMIZE),
            Msg::CloseGroup(id) => self.of_group(&id).for_each(|h| sys_command(h, SC_CLOSE)),
            Msg::FocusApp(id) => {
                let exe = |w: &Win| self.known.get(&w.hwnd).is_some_and(|k| rules::same(process::file_name(&k.exe), process::file_name(&id)));
                match self.windows.iter().find(|w| rules::same(&w.group, &id) || exe(w)) {
                    Some(w) => focus(w.hwnd),
                    None => self.launch(id),
                }
            }
            Msg::Pin(id) => {
                let id = rules::canonical_id(&id);
                let mut p = self.pins();
                if !p.iter().any(|x| rules::same(&rules::canonical_id(x), &id)) {
                    p.push(id);
                    self.set_pins(p);
                }
            }
            Msg::Unpin(id) => {
                let id = rules::canonical_id(&id);
                let mut p = self.pins();
                p.retain(|x| !rules::same(&rules::canonical_id(x), &id));
                self.set_pins(p);
            }
            Msg::Reorder(p) => self.set_pins(p),
            Msg::NextLayout => self.next_layout(),
            Msg::Config => self.refresh(),
            Msg::Quit => {}
        }
    }
    fn launch(&self, id: String) {
        let _ = self.ctx.to.misc.send(misc::Msg::Launch(id, false));
    }
    fn next_layout(&self) {
        // SAFETY: plain getters, then a posted request the window may refuse.
        unsafe {
            let mut all = [HKL::default(); 16];
            let n = GetKeyboardLayoutList(Some(&mut all)).clamp(0, 16) as usize;
            let cur = GetKeyboardLayout(GetWindowThreadProcessId(hwnd(self.front), None));
            if n > 1 {
                let i = all[..n].iter().position(|l| *l == cur).map_or(0, |i| (i + 1) % n);
                let _ = PostMessageW(Some(hwnd(self.front)), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(all[i].0 as isize));
            }
        }
        // The change lands a moment later and not every program announces it.
        self.set_timer(T_SLOW, 300);
    }

    fn slow(&mut self) {
        // Back to the slow rhythm after `next_layout` hurried it.
        self.set_timer(T_SLOW, 15_000);
        self.read_layout();
        self.count_time();
        let list = self.time.list();
        let due = self.time_sent.0 == 0. || now() - self.time_sent.0 >= 60.;
        if due && list != self.time_sent.1 {
            self.time_sent = (now(), list.clone());
            self.ctx.tx.send(Update::ScreenTime(list));
            self.save_time();
        }
    }
    fn count_time(&mut self) {
        let t = now();
        let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: cbSize is set; tick counts wrap together.
        let idle = unsafe { if GetLastInputInfo(&mut i).as_bool() { GetTickCount().wrapping_sub(i.dwTime) } else { 0 } } / 1000;
        // Watching something counts as use even without touching the mouse.
        if idle < 120 || (idle < 7200 && self.cover.1 && self.ctx.playing.load(Relaxed)) {
            self.time.add(chrono::Local::now().date_naive(), &self.time_app, t - self.time_at);
        }
        self.time_at = t;
    }
    fn save_time(&self) {
        let d = data_dir();
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("screentime.json"), self.time.to_json());
    }
}

/// "ENG", "DEU"...
fn layout_name(lang: u32) -> String {
    use windows::Win32::Globalization::{GetLocaleInfoW, LOCALE_SISO639LANGNAME2};
    let mut b = [0u16; 16];
    // SAFETY: the slice carries its length.
    unsafe {
        GetLocaleInfoW(lang, LOCALE_SISO639LANGNAME2, Some(&mut b));
    }
    from_wide(&b).to_uppercase()
}

/// Name and icon of an app id or program path.
fn group_info(id: &str, running: Option<(&str, Option<Image>)>) -> GroupInfo {
    let is_path = id.contains(":\\") || id.starts_with("\\\\");
    let (exe, icon) = running.unwrap_or_default();
    let name = if is_path {
        process::friendly_name(id)
    } else if let Some(n) = icons::app_name(id) {
        n
    } else if !exe.is_empty() {
        process::friendly_name(exe)
    } else {
        id.trim_start_matches("window:").to_string()
    };
    GroupInfo { name, icon: icon.or_else(|| if is_path { icons::of_path(id) } else { icons::of_app(id) }) }
}
