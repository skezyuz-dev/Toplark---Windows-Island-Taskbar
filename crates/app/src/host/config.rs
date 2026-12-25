//! Settings on disk, and everything that has to follow when a setting changes.

use super::surfaces::{Kind, SceneBox};
use super::{sys, App};
use crate::keys::Grab;
use crate::place::{monitor_at, Px};
use toplark_model::*;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT};

const SAVE_DELAY: Duration = Duration::from_millis(400);
/// Editors write a file in several steps; look once they are done.
const LOAD_DELAY: Duration = Duration::from_millis(250);

/// Saves the settings a moment after the last change, and notices changes made by others.
pub struct Store {
    dir: PathBuf,
    enabled: bool,
    save_at: Option<Instant>,
    load_at: Option<Instant>,
    watch: Option<HANDLE>,
    seen: Option<SystemTime>,
}
impl Store {
    pub fn new(dir: PathBuf, enabled: bool) -> Store {
        let watch = enabled.then(|| {
            let d = sys::wide(&dir.to_string_lossy());
            // SAFETY: the path is terminated and outlives the call.
            unsafe { FindFirstChangeNotificationW(PCWSTR(d.as_ptr()), false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME) }.ok()
        });
        let mut s = Store { dir, enabled, save_at: None, load_at: None, watch: watch.flatten(), seen: None };
        s.seen = s.modified();
        s
    }
    fn file(&self) -> PathBuf {
        self.dir.join("config.json")
    }
    fn modified(&self) -> Option<SystemTime> {
        std::fs::metadata(self.file()).and_then(|m| m.modified()).ok()
    }
    pub fn watch_handle(&self) -> Option<HANDLE> {
        self.watch
    }
    pub fn changed(&mut self) {
        if self.enabled {
            self.save_at = Some(Instant::now() + SAVE_DELAY);
        }
    }
    pub fn due(&self) -> Option<Instant> {
        [self.save_at, self.load_at].into_iter().flatten().min()
    }
    pub fn flush(&mut self, c: &Config) {
        if self.save_at.take().is_some() {
            if let Err(e) = toplark_services::save_config(&self.dir, c) {
                super::log(&format!("cannot save settings: {e}"));
            }
            self.seen = self.modified();
        }
    }
    /// Does what is due. Returns settings somebody else wrote.
    pub fn tick(&mut self, now: &Config, t: Instant) -> Option<Config> {
        if let Some(h) = self.watch {
            // SAFETY: polls and re-arms our own notification handle.
            unsafe {
                if windows::Win32::System::Threading::WaitForSingleObject(h, 0) == WAIT_OBJECT_0 {
                    _ = FindNextChangeNotification(h);
                    // The folder also holds other files; only our own one matters.
                    if self.modified() != self.seen {
                        self.load_at = Some(t + LOAD_DELAY);
                    }
                }
            }
        }
        if self.save_at.is_some_and(|s| s <= t) {
            self.flush(now);
        }
        if self.load_at.is_some_and(|l| l <= t) {
            self.load_at = None;
            let m = self.modified();
            // What the user just changed here wins over what is on disk.
            if m != self.seen && self.save_at.is_none() {
                self.seen = m;
                // Half-edited files are ignored rather than treated as damaged.
                let text = std::fs::read_to_string(self.file()).unwrap_or_default();
                if Config::from_json(text.trim_start_matches('\u{feff}')).is_ok() {
                    return Some(toplark_services::load_config(&self.dir)).filter(|c| c != now);
                }
            }
        }
        None
    }
}
impl Drop for Store {
    fn drop(&mut self) {
        if let Some(h) = self.watch {
            // SAFETY: our handle, closed once.
            unsafe { _ = FindCloseChangeNotification(h) };
        }
    }
}

/// The settings `--demo` shows: every kind of standing surface at once.
pub fn demo_config() -> Config {
    let w = |id, kind, x, y| WidgetConfig { id, kind, x, y, ..Default::default() };
    let mut c = Config { first_run: false, ..Default::default() };
    c.taskbar.enabled = true;
    c.widgets = vec![
        w(1, WidgetKind::DayClock, 90., 130.),
        w(2, WidgetKind::Weather, 90., 330.),
        w(3, WidgetKind::MusicCover, 405., 330.),
        w(4, WidgetKind::Claude, 640., 330.),
    ];
    // For trying themes and wallpapers from the command line.
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    if let Some(t) = var("TOPLARK_THEME") {
        c.theme = t;
    }
    c.wallpaper.source = var("TOPLARK_WALLPAPER");
    c
}

/// Hotkeys by id: the index is what WM_HOTKEY reports. Handled in `App::hotkey`.
fn hotkeys(h: &Hotkeys) -> [&str; 5] {
    [&h.mute_mic, &h.pick_color, &h.palette, &h.clipboard, &h.toggle_ledge].map(|s| s.as_str())
}

impl App {
    pub(super) fn set_config(&mut self, mut c: Config) {
        // The Claude widget is offered once ever. Settings from another PC or an older file must
        // not bring back one that was removed.
        c.claude.widget_offered |= self.env.config.claude.widget_offered;
        if c == self.env.config {
            return;
        }
        let old = std::mem::replace(&mut self.env.config, c);
        self.store.changed();
        self.config_applied(Some(&old));
    }

    /// Whether anything beyond the ledge is allowed now.
    pub(super) fn shell_on(&self) -> bool {
        !self.mode.safe && !self.paused
    }
    fn any_glass(&self) -> bool {
        self.env.theme.glass.is_some() || self.env.shell_theme.glass.is_some() || self.env.config.widgets.iter().any(|w| w.look == Look::Glass)
    }

    /// Makes reality match the settings. `old` = `None` at start-up, after a pause and after
    /// Explorer restarted.
    pub(super) fn config_applied(&mut self, old: Option<&Config>) {
        let changed = |f: &dyn Fn(&Config) -> bool| old.is_none_or(f);
        self.env.resolve_themes();
        let c = self.env.config.clone();
        let live = !self.mode.demo;
        self.sync_surfaces();
        self.exclude_glass();
        if changed(&|o| o.hotkeys != c.hotkeys) {
            self.sync_hotkeys();
        }
        if live && changed(&|o| o.launch_at_login != c.launch_at_login) {
            // At start-up this also refreshes the path after the program was moved.
            if old.is_some() || c.launch_at_login {
                sys::set_autostart(c.launch_at_login);
            }
        }
        if live {
            self.parts.replace_taskbar(self.shell_on() && c.taskbar.enabled);
        }
        self.reserve_space();
        self.sync_grabs();
        let themes = |c: &Config| (c.theme.clone(), c.shell_theme.clone(), c.custom_themes.clone(), c.widgets.iter().any(|w| w.look == Look::Glass));
        // Also when the last glass goes away: pictures of the wallpaper are then no longer needed.
        if changed(&|o| o.wallpaper != c.wallpaper || themes(o) != themes(&c)) {
            self.sync_wallpaper();
        }
        if old.is_some() {
            if let Some(s) = &self.svc {
                s.config_changed(&c);
            }
            if let Some(s) = &self.claude {
                s.config_changed(&c);
            }
            if let Some(w) = &self.win {
                w.config_changed(&c);
            }
        }
        for s in &mut self.surfaces {
            s.mark();
        }
    }

    fn sync_wallpaper(&mut self) {
        let (glass, on) = (self.any_glass(), self.shell_on());
        self.parts.wallpaper(&self.env.config.wallpaper, &self.env.monitors, glass, on);
        self.hold_wallpaper();
    }
    pub(super) fn hold_wallpaper(&self) {
        self.parts.hold_wallpaper(self.locked);
    }

    /// The surfaces that are always there: ledge, bars, widgets.
    pub(super) fn sync_surfaces(&mut self) {
        let c = self.env.config.clone();
        let mut want: Vec<(Kind, usize)> = vec![];
        if !self.paused {
            // Also when switched off: a shortcut may still open it.
            want.push((Kind::Ledge, 0));
        }
        if self.shell_on() {
            if c.taskbar.enabled {
                let n = if c.taskbar.all_monitors { self.env.monitors.len() } else { 1 };
                want.extend((0..n).map(|i| (Kind::Bar(self.env.monitors[i].name.clone()), i)));
            }
            want.extend(c.widgets.iter().map(|w| (Kind::Widget(w.id), 0)));
        }
        let standing = |k: &Kind| matches!(k, Kind::Ledge | Kind::Bar(_) | Kind::Widget(_));
        let gone: Vec<Kind> =
            self.surfaces.iter().map(|s| s.kind.clone()).filter(|k| standing(k) && !want.iter().any(|w| w.0 == *k)).collect();
        gone.iter().for_each(|k| self.close(k));
        for (kind, mon) in want {
            let widget = match kind {
                Kind::Widget(id) => c.widgets.iter().find(|w| w.id == id),
                _ => None,
            };
            let pos = widget.map(|w| self.widget_px(w));
            let mon = pos.filter(|_| c.taskbar.all_monitors).map_or(mon, |p| monitor_at(&self.env.monitors, p.0, p.1));
            if let Some(i) = self.find(&kind) {
                let s = &mut self.surfaces[i];
                s.monitor = mon;
                if self.drag.as_ref().is_none_or(|d| d.surface != s.id) {
                    s.fixed = pos;
                }
                if let (SceneBox::Widget(d), Some(w)) = (&mut s.scene, widget) {
                    d.set_config(w.clone());
                }
                continue;
            }
            let scene = match (&kind, widget) {
                (Kind::Ledge, _) => SceneBox::Ledge(Box::new(toplark_ledge::Ledge::new())),
                (Kind::Bar(name), _) => {
                    SceneBox::Bar(Box::new(toplark_shell::Taskbar::new(name.clone(), self.env.monitors[mon].primary)))
                }
                (Kind::Widget(_), Some(w)) => SceneBox::Widget(Box::new(toplark_widgets::DesktopWidget::new(w.clone()))),
                _ => continue,
            };
            self.open(kind, scene, mon, |s| s.fixed = pos);
        }
        self.sync_visibility();
    }

    /// Widget positions are logical pixels from the primary screen's corner, in its scale.
    pub(super) fn widget_px(&self, w: &WidgetConfig) -> (i32, i32) {
        let k = self.env.monitors[0].scale;
        let (x, y) = ((w.x * k).round() as i32, (w.y * k).round() as i32);
        // Bring widgets back that were left on a screen that is gone now.
        let on = if self.env.config.taskbar.all_monitors { monitor_at(&self.env.monitors, x, y) } else { 0 };
        let m = &self.env.monitors[on];
        let keep = m.px(48.);
        (x.clamp(m.rect.x - keep, m.rect.right() - keep), y.clamp(m.rect.y, m.rect.bottom() - keep))
    }

    fn reserve_space(&mut self) {
        let side = self.env.config.taskbar.side;
        let mut want = vec![];
        for s in self.surfaces.iter().filter(|s| s.dying.is_none() && !self.mode.demo) {
            let (Kind::Bar(name), SceneBox::Bar(bar)) = (&s.kind, &s.scene) else { continue };
            let m = self.env.monitor(s.monitor);
            let (r, d) = (m.rect, m.px(bar.reserved(&self.env.cx(s.id, &s.kind, s.monitor, s.win.pos()))));
            if d <= 0 {
                continue;
            }
            let (edge, area) = match side {
                BarSide::Bottom => (ABE_BOTTOM, Px::new(r.x, r.bottom() - d, r.w, d)),
                BarSide::Left => (ABE_LEFT, Px::new(r.x, r.y, d, r.h)),
                BarSide::Right => (ABE_RIGHT, Px::new(r.right() - d, r.y, d, r.h)),
            };
            want.push((name.clone(), s.win.hwnd, edge, area));
        }
        self.parts.reserve(want);
    }

    fn sync_hotkeys(&mut self) {
        let list = hotkeys(&self.env.config.hotkeys);
        self.parts.hotkeys(if self.recording { &[] } else { &list });
    }
    /// While Settings records a shortcut, key presses go there as text instead of doing things.
    pub(super) fn sync_recording(&mut self) {
        let on = self.find(&Kind::Settings).is_some_and(|i| match &self.surfaces[i].scene {
            // SAFETY: no arguments.
            SceneBox::Settings(s) => s.capturing() && unsafe { GetForegroundWindow() } == self.surfaces[i].win.hwnd,
            _ => false,
        });
        if on != self.recording {
            self.recording = on;
            super::window::record(on);
            self.sync_hotkeys();
            self.sync_grabs();
        }
    }

    /// What the keyboard hook may take over at this moment.
    pub(super) fn sync_grabs(&mut self) {
        let c = &self.env.config;
        let on = !self.mode.demo && self.shell_on();
        let wanted = Grab {
            start: on && c.taskbar.enabled && c.start.enabled,
            digits: on && c.taskbar.enabled && c.taskbar.win_number_keys,
            alt_tab: on && c.alt_tab.enabled,
        };
        // Games keep their keys, but the hook stays so that leaving one needs no set-up.
        let busy = self.recording || self.env.state.fullscreen || self.env.state.game.is_some();
        self.parts.hooks(wanted, if busy { Grab::default() } else { wanted });
    }

    /// Screens were added, removed, moved or rescaled, or the desktop picture changed.
    pub(super) fn displays_changed(&mut self, new_picture: bool) {
        let now = sys::monitors();
        // A change of only the work area is usually our own doing.
        let same = now.len() == self.env.monitors.len()
            && now.iter().zip(&self.env.monitors).all(|(a, b)| (&a.name, a.rect, a.scale, a.hz) == (&b.name, b.rect, b.scale, b.hz));
        let names: Vec<String> = self.surfaces.iter().map(|s| self.env.monitor(s.monitor).name.clone()).collect();
        self.env.monitors = now;
        if !same {
            for (s, n) in self.surfaces.iter_mut().zip(names) {
                s.monitor = self.env.monitors.iter().position(|m| m.name == n).unwrap_or(0);
                if s.kind == Kind::Settings {
                    s.fixed = None;
                }
                s.mark();
            }
            self.env.snaps.clear();
            self.sync_surfaces();
            self.reserve_space();
        }
        if !same || new_picture && self.any_glass() {
            self.sync_wallpaper();
        }
    }

}
