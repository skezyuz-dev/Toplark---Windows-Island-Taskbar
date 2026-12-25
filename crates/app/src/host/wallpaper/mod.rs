//! Live wallpaper: images, looped video and the built-in "First Light", drawn behind the desktop icons
//! by a thread of its own. The thread sleeps while every screen is covered or paused.
mod desktop;
mod render;
mod video;

use super::inbox::{Inbox, Mail};
use super::surfaces::Snap;
use super::sys;
use super::waiter::{Signal, Waiter};
use crate::place::{Monitor, Px};
use desktop::Layer;
use toplark_gfx::{blur_image, Backdrop, Image, Size};
use toplark_model::WallpaperConfig;
use render::{Gpu, Output, Picture};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use video::Video;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("ToplarkWallpaper");
const DAWN: &str = "builtin:first-light";
const DAWN_FRAME: Duration = Duration::from_millis(33);
const VIDEO_FRAME: Duration = Duration::from_millis(16);
/// How often to look whether the desktop is visible.
const CHECK: Duration = Duration::from_millis(1000);

pub struct Setup {
    pub config: WallpaperConfig,
    pub monitors: Vec<Monitor>,
    /// Send small copies for glass widgets.
    pub snapshots: bool,
}
enum Order {
    Setup(Box<Setup>),
    /// Locked, paused by the user, or a game is running.
    Hold(bool),
}

pub struct Wallpaper {
    tx: Option<Sender<Order>>,
    signal: Arc<Signal>,
    join: Option<std::thread::JoinHandle<()>>,
}
impl Wallpaper {
    pub fn start(s: Setup, inbox: Arc<Inbox>) -> Wallpaper {
        let (tx, rx) = channel();
        _ = tx.send(Order::Setup(Box::new(s)));
        let signal = Arc::new(Signal::new());
        let theirs = signal.clone();
        let join = std::thread::Builder::new().name("wallpaper".into()).spawn(move || run(&rx, &theirs, &inbox)).ok();
        Wallpaper { tx: Some(tx), signal, join }
    }
    fn send(&self, o: Order) {
        if let Some(tx) = &self.tx {
            _ = tx.send(o);
            self.signal.raise();
        }
    }
    pub fn setup(&self, s: Setup) {
        self.send(Order::Setup(Box::new(s)));
    }
    pub fn hold(&self, on: bool) {
        self.send(Order::Hold(on));
    }
}
impl Drop for Wallpaper {
    fn drop(&mut self) {
        self.tx = None;
        self.signal.raise();
        if let Some(j) = self.join.take() {
            _ = j.join();
        }
    }
}

/// The source for each monitor that has one.
pub fn sources(c: &WallpaperConfig, monitors: &[Monitor]) -> Vec<(usize, String)> {
    let clean = |s: &String| (!s.trim().is_empty()).then(|| s.clone());
    (0..monitors.len())
        .filter_map(|i| {
            let own = c.per_monitor.iter().find(|(n, _)| *n == monitors[i].name).and_then(|(_, s)| clean(s));
            Some((i, own.or_else(|| c.source.as_ref().and_then(clean))?))
        })
        .collect()
}

enum Content {
    Image(Picture),
    Video(Box<Video>),
    Dawn,
}
impl Content {
    fn open(gpu: &Gpu, source: &str, max: u32) -> Option<Content> {
        if source == DAWN {
            return Some(Content::Dawn);
        }
        let path = Path::new(source);
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "ico") {
            let img = Image::decode(&std::fs::read(path).ok()?, max)?;
            return Picture::from_image(gpu, &img).ok().map(Content::Image);
        }
        path.is_file().then(|| Video::open(gpu, path).ok().map(|v| Content::Video(Box::new(v))))?
    }
    fn picture(&self) -> Option<&Picture> {
        match self {
            Content::Image(p) => Some(p),
            Content::Video(v) => v.frame.as_ref(),
            Content::Dawn => None,
        }
    }
    fn frame_time(&self) -> Option<Duration> {
        match self {
            Content::Image(_) => None,
            Content::Video(_) => Some(VIDEO_FRAME),
            Content::Dawn => Some(DAWN_FRAME),
        }
    }
}

struct Screen {
    monitor: Monitor,
    source: String,
    hwnd: HWND,
    out: Output,
    covered: bool,
    /// Needs one draw even if nothing moves.
    stale: bool,
}
impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: our window on its own thread; dead ones fail harmlessly.
        unsafe { _ = DestroyWindow(self.hwnd) };
    }
}

struct Stage {
    config: WallpaperConfig,
    snapshots: bool,
    layer: Layer,
    // Screens hold swap chains, so they go before the device.
    screens: Vec<Screen>,
    contents: HashMap<String, Content>,
    gpu: Gpu,
}

impl Stage {
    fn build(s: &Setup) -> Option<Stage> {
        let list = sources(&s.config, &s.monitors);
        if list.is_empty() {
            return None;
        }
        let gpu = Gpu::new().map_err(|e| super::log(&format!("wallpaper: {e}"))).ok()?;
        let layer = desktop::find();
        let (mut contents, mut screens) = (HashMap::new(), vec![]);
        for (i, source) in list {
            let m = &s.monitors[i];
            if !contents.contains_key(&source) {
                let max = s.monitors.iter().map(|m| m.rect.w.max(m.rect.h)).max().unwrap_or(1920) as u32;
                let Some(c) = Content::open(&gpu, &source, max) else {
                    super::log(&format!("wallpaper: cannot open {source}"));
                    continue;
                };
                contents.insert(source.clone(), c);
            }
            // The scene is soft; half resolution looks the same and costs a quarter.
            let k = if source == DAWN { 2 } else { 1 };
            let screen = layer.window(m.rect).and_then(|hwnd| {
                let out = Output::new(&gpu, hwnd, (m.rect.w / k).max(1) as u32, (m.rect.h / k).max(1) as u32);
                // SAFETY: our window.
                out.inspect_err(|_| unsafe { _ = DestroyWindow(hwnd) }).map(|out| Screen {
                    monitor: m.clone(),
                    source,
                    hwnd,
                    out,
                    covered: false,
                    stale: true,
                })
            });
            match screen {
                Ok(s) => screens.push(s),
                Err(e) => super::log(&format!("wallpaper: {e}")),
            }
        }
        (!screens.is_empty()).then(|| Stage { config: s.config.clone(), snapshots: s.snapshots, layer, screens, contents, gpu })
    }

    fn look(&mut self) {
        let areas: Vec<Px> = self.screens.iter().map(|s| s.monitor.rect).collect();
        for (s, c) in self.screens.iter_mut().zip(desktop::covered(&areas)) {
            s.stale |= s.covered && !c;
            s.covered = c;
        }
    }

    /// Draws what changed. `Err` = the device is gone.
    fn frame(&mut self, run: bool, t: f32) -> Result<(), ()> {
        self.contents.retain(|name, c| {
            let bad = matches!(c, Content::Video(v) if v.failed());
            if bad {
                super::log(&format!("wallpaper: cannot play {name}"));
            }
            !bad
        });
        let contents = &self.contents;
        self.screens.retain(|s| contents.contains_key(&s.source));
        for (name, c) in &mut self.contents {
            let seen = run && self.screens.iter().any(|s| s.source == *name && !s.covered);
            let fresh = match c {
                Content::Image(_) => false,
                Content::Video(v) => {
                    v.play(seen);
                    seen && v.tick(&self.gpu)
                }
                Content::Dawn => seen,
            };
            for s in self.screens.iter_mut().filter(|s| s.source == *name && !s.covered) {
                let ready = matches!(c, Content::Dawn) || c.picture().is_some();
                if ready && (fresh || std::mem::take(&mut s.stale)) && !s.out.show(&self.gpu, c.picture(), &self.config, t) {
                    return Err(());
                }
            }
        }
        Ok(())
    }

    fn send_snapshots(&self, inbox: &Inbox, t: f32) {
        for s in self.screens.iter().filter(|s| !s.covered) {
            let Some(c) = self.contents.get(&s.source) else { continue };
            if !matches!(c, Content::Dawn) && c.picture().is_none() {
                continue;
            }
            let (r, k) = (s.monitor.rect, s.monitor.scale);
            let size = Size::new(r.w as f32 / k, r.h as f32 / k);
            let small = ((size.w / 4.).ceil().max(1.) as u32, (size.h / 4.).ceil().max(1.) as u32);
            if let Ok(i) = self.gpu.snapshot(small.0, small.1, c.picture(), &self.config, t) {
                inbox.send(Mail::Wall(s.monitor.name.clone(), Snap { picture: Backdrop { image: blur_image(&i, 2), size }, area: r }));
            }
        }
    }
}

fn run(rx: &Receiver<Order>, signal: &Signal, inbox: &Inbox) {
    let waiter = Waiter::new();
    let mut last = Instant::now();
    unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match m {
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_ERASEBKGND => LRESULT(1),
            // SAFETY: unchanged arguments of a live window.
            _ => unsafe { DefWindowProcW(h, m, wp, lp) },
        }
    }
    // SAFETY: balanced below; class registration copies its argument.
    let com = unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: sys::instance(), lpszClassName: CLASS, ..Default::default() });
        CoInitializeEx(None, COINIT_MULTITHREADED).is_ok()
    };
    let (mut setup, mut stage, mut hold): (Option<Setup>, Option<Stage>, bool) = (None, None, false);
    let (start, mut check, mut snap) = (Instant::now(), Instant::now(), Instant::now());
    loop {
        let run = !hold && !(setup.as_ref().is_some_and(|s| s.config.pause_on_battery) && sys::on_battery());
        let order = match rx.try_recv() {
            Ok(o) => Some(o),
            Err(TryRecvError::Disconnected) => break,
            Err(TryRecvError::Empty) => {
                let until = stage.as_ref().map(|s| {
                    let visible = s.screens.iter().filter(|x| !x.covered);
                    let frame = visible.filter_map(|x| s.contents.get(&x.source)?.frame_time()).min();
                    let next = frame.filter(|_| run).map_or(check + CHECK, |f| (last + f).min(check + CHECK));
                    if s.snapshots && run { next.min(snap) } else { next }
                });
                waiter.wait(until, &[signal.handle()]);
                pump();
                // Woken for a message or an order: come round again.
                if until.is_none_or(|u| Instant::now() < u) {
                    continue;
                }
                None
            }
        };
        last = Instant::now();
        pump();
        let mut rebuild = false;
        match order {
            Some(Order::Hold(h)) => hold = h,
            Some(Order::Setup(s)) => {
                // Colour changes come many times a second from a slider; keep everything else.
                let same = setup.as_ref().is_some_and(|o| {
                    o.monitors == s.monitors && o.config.source == s.config.source && o.config.per_monitor == s.config.per_monitor
                });
                match &mut stage {
                    Some(st) if same && st.layer.alive() => {
                        st.config = s.config.clone();
                        st.snapshots = s.snapshots;
                        st.screens.iter_mut().for_each(|s| s.stale = true);
                        snap = Instant::now();
                    }
                    _ => rebuild = true,
                }
                setup = Some(*s);
            }
            None => {}
        }
        let t = start.elapsed().as_secs_f32();
        if let Some(st) = &mut stage {
            if check.elapsed() >= CHECK {
                check = Instant::now();
                st.look();
                rebuild |= !st.layer.alive();
            }
            rebuild |= st.frame(run, t).is_err();
        }
        if rebuild {
            if let Some(old) = stage.take() {
                let layer = old.layer;
                drop(old);
                layer.repaint();
            }
            stage = setup.as_ref().and_then(Stage::build);
            snap = Instant::now();
            continue;
        }
        if let Some(st) = stage.as_ref().filter(|s| s.snapshots && run && snap <= Instant::now()) {
            st.send_snapshots(inbox, t);
            // Something that never moves needs one good picture; a video needs a few while it loads.
            let still = st.contents.values().all(|c| matches!(c, Content::Image(_)));
            snap = Instant::now() + Duration::from_secs(if still { 3600 } else { 1 });
        }
    }
    if let Some(s) = stage.take() {
        let layer = s.layer;
        drop(s);
        layer.repaint();
    }
    if com {
        // SAFETY: matches the successful initialisation above; all COM objects are gone.
        unsafe { CoUninitialize() };
    }
}

/// Our windows are children of Explorer's, so it must never have to wait for us.
fn pump() {
    let mut m = MSG::default();
    // SAFETY: standard message loop.
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    }
}
