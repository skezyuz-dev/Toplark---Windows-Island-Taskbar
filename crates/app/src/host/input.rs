//! Input from windows, hotkeys, the tray and the keyboard hook; focus; dragging our windows.
use super::surfaces::{Kind, SceneBox, Surface};
use super::window::Raw;
use super::{sys, tray, App, WM_SECOND};
use crate::keys::HookEvent;
use crate::place::{monitor_at, nearest_free, snap, Px};
use toplark_model::*;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_MENU;
use windows::Win32::UI::Shell::{NINF_KEY, NIN_SELECT};
use windows::Win32::UI::WindowsAndMessaging::*;

/// One of our windows following the pointer.
pub struct Drag {
    pub surface: u32,
    /// Pointer position inside the window.
    grab: (i32, i32),
    moved: bool,
}

/// Popups that own the keyboard while open and close when they lose it.
fn is_popup(k: &Kind) -> bool {
    matches!(k, Kind::Start | Kind::Palette | Kind::Menu)
}

impl App {
    pub(super) fn raw(&mut self, hwnd: isize, r: Raw) {
        let h = HWND(hwnd as *mut _);
        match r {
            Raw::Host(m, w, l) => return self.host_message(m, w, l),
            Raw::Display => return self.displays_changed(false),
            Raw::Foreground => return self.front(h),
            Raw::Restack => return self.restacked(),
            _ => {}
        }
        let Some(i) = self.surfaces.iter().position(|s| s.win.hwnd == h && s.dying.is_none()) else { return };
        let (id, kind) = (self.surfaces[i].id, self.surfaces[i].kind.clone());
        let dragged = self.drag.as_ref().is_some_and(|d| d.surface == id);
        match &r {
            Raw::Gone => {
                self.surfaces.remove(i);
                return self.sync_surfaces();
            }
            Raw::Close => {
                match kind {
                    Kind::Settings => self.push(Action::CloseSettings),
                    k if is_popup(&k) => self.close_popup(&k),
                    _ => {}
                }
                return;
            }
            Raw::Move(..) if dragged => return self.drag_step(),
            Raw::Up(..) if dragged => self.drag_end(),
            Raw::Down(x, y, b) => {
                if kind != Kind::Menu {
                    self.close(&Kind::Menu);
                }
                let Some(s) = self.surfaces.iter_mut().find(|s| s.id == id) else { return };
                s.refused_focus = false;
                if let (SceneBox::Settings(p), Button::Left) = (&s.scene, b) {
                    if p.drag_region().contains(s.point(*x, *y, &self.env)) {
                        s.pressed = true;
                        return self.drag_start(id);
                    }
                }
            }
            Raw::Combo(t) => {
                let s = &mut self.surfaces[i];
                if let SceneBox::Settings(p) = &mut s.scene {
                    let cx = self.env.cx(s.id, &s.kind, s.monitor, s.win.pos());
                    let acts = p.captured(t, &cx);
                    self.todo.extend(acts.into_iter().map(|a| (a, Some(id))));
                    s.mark();
                }
                return self.run_todo();
            }
            Raw::Blur => {
                let s = &mut self.surfaces[i];
                s.focused = false;
                s.refused_focus = true;
            }
            _ => {}
        }
        let Some(i) = self.surfaces.iter().position(|s| s.id == id) else { return };
        let event = match r {
            Raw::Paste => match sys::clipboard_text(self.host) {
                Some(t) => Some(Event::Text(t)),
                None => Some(Event::Shortcut('v', Mods { ctrl: true, ..Default::default() })),
            },
            r => self.surfaces[i].translate(r, &self.env),
        };
        let Some(e) = event else { return };
        if e == Event::Blur && is_popup(&kind) {
            return self.popup_lost_focus(&kind, id);
        }
        let bar = self.surfaces[i].parent;
        self.send(i, &e);
        if let Event::Up(..) = e {
            // Leaving while a button was held went unreported.
            if let Some(i) = self.surfaces.iter().position(|s| s.id == id && s.hovered) {
                let ((x, y), r) = (sys::cursor_pos(), self.surfaces[i].win.rect());
                if !self.surfaces[i].hit(x, y, &self.env) || !r.contains(x, y) {
                    self.surfaces[i].hovered = false;
                    self.send(i, &Event::Leave);
                }
            }
        }
        if let (Kind::Preview(_), Event::Move(_) | Event::Leave, Some(bar)) = (&kind, &e, bar) {
            self.hold(bar, e != Event::Leave);
        }
    }

    fn send(&mut self, i: usize, e: &Event) {
        let mut acts = self.surfaces[i].send(e, &self.env);
        let s = &self.surfaces[i];
        if is_popup(&s.kind) {
            // Close first: what follows may act on the window that had the focus before.
            acts.sort_by_key(|a| !matches!(a, Action::CloseMenu | Action::CloseStart | Action::ClosePalette));
        }
        // A menu acts for the surface that opened it.
        let from = if s.kind == Kind::Menu { s.parent.or(Some(s.id)) } else { Some(s.id) };
        self.todo.extend(acts.into_iter().map(|a| (a, from)));
        if let SceneBox::AltTab(a) = &s.scene {
            if a.cancelled() || a.chosen() {
                self.switcher_done(false);
            }
        }
        // Actions change what the next event means, so they run before it.
        self.run_todo();
    }

    /// After OLE's drag loop, which swallowed the button release.
    pub(super) fn end_press(&mut self, h: HWND) {
        if let Some(i) = self.surfaces.iter().position(|s| s.win.hwnd == h) {
            self.surfaces[i].pressed = false;
            self.surfaces[i].hovered = false;
            self.send(i, &Event::Leave);
        }
    }

    /// Tells the surface that opened a popup whether the user is still busy there.
    pub(super) fn hold(&mut self, id: u32, on: bool) {
        if let Some(s) = self.surfaces.iter_mut().find(|s| s.id == id) {
            match &mut s.scene {
                SceneBox::Ledge(i) => i.hold(on),
                SceneBox::Bar(b) => b.hold(on),
                _ => return,
            }
            s.mark();
        }
    }

    // ---- focus ----

    /// Gives the keyboard to the surface that wants it, and takes it back when none does.
    pub(super) fn sync_focus(&mut self) {
        // Settings is a normal window and manages its own activation.
        let wants = |s: &Surface| {
            s.kind != Kind::Settings && !s.hidden && s.dying.is_none() && (is_popup(&s.kind) || s.scene.get().wants_keyboard())
        };
        for s in &mut self.surfaces {
            if !wants(s) {
                s.refused_focus = false;
            }
        }
        // The newest one wins: popups open on top of what asked for them.
        let pick = self.surfaces.iter().rposition(|s| wants(s) && !s.refused_focus);
        let mut lost = None;
        for (i, s) in self.surfaces.iter_mut().enumerate() {
            if Some(i) == pick {
                if !std::mem::replace(&mut s.focused, true) {
                    sys::focus(s.win.hwnd);
                }
            } else if s.kind != Kind::Settings && std::mem::take(&mut s.focused) && pick.is_none() {
                lost = Some(s.parent);
            }
        }
        if let Some(parent) = lost {
            self.return_focus(parent);
        }
    }

    /// Focus goes to the surface below a popup, or to the window the user came from.
    pub(super) fn return_focus(&mut self, parent: Option<u32>) {
        // SAFETY: no arguments.
        if !sys::is_ours(unsafe { GetForegroundWindow() }) {
            // Somebody else already took it, which is just as well.
            return;
        }
        let takes = |s: &Surface| matches!(s.kind, Kind::Settings | Kind::Start | Kind::Palette) || s.scene.get().wants_keyboard();
        match self.surfaces.iter_mut().find(|s| Some(s.id) == parent && s.dying.is_none() && takes(s)) {
            Some(s) => {
                (s.focused, s.refused_focus) = (true, false);
                sys::focus(s.win.hwnd);
            }
            None => sys::focus(self.back),
        }
    }

    fn popup_lost_focus(&mut self, kind: &Kind, id: u32) {
        // SAFETY: no arguments.
        let now = unsafe { GetForegroundWindow() };
        // A menu opened from Start does not close Start.
        if !self.surfaces.iter().any(|s| s.win.hwnd == now && s.parent == Some(id)) {
            self.close_popup(kind);
        }
    }
    fn close_popup(&mut self, k: &Kind) {
        if *k == Kind::Start { self.close_start() } else { self.close(k) }
    }

    // ---- moving our windows ----

    pub(super) fn drag_start(&mut self, id: u32) {
        let Some(s) = self.surfaces.iter().find(|s| s.id == id && s.pressed) else { return };
        let ((x, y), p) = (sys::cursor_pos(), s.win.pos());
        self.drag = Some(Drag { surface: id, grab: (x - p.0, y - p.1), moved: false });
    }

    fn drag_step(&mut self) {
        let Some(d) = &mut self.drag else { return };
        let Some(i) = self.surfaces.iter().position(|s| s.id == d.surface) else { return };
        let (x, y) = sys::cursor_pos();
        let s = &self.surfaces[i];
        // Widgets stay on the main display unless every display is in use.
        let stay = matches!(s.kind, Kind::Widget(_)) && !self.env.config.taskbar.all_monitors;
        let on = if stay { 0 } else { monitor_at(&self.env.monitors, x, y) };
        let m = &self.env.monitors[on];
        let mut to = (x - d.grab.0, y - d.grab.1);
        if let Kind::Widget(_) = s.kind {
            // Alt places freely.
            if !sys::key_held(VK_MENU) {
                let others: Vec<Px> =
                    self.surfaces.iter().filter(|o| matches!(o.kind, Kind::Widget(_)) && o.id != s.id).map(|o| o.win.rect()).collect();
                let r = s.win.rect();
                to = snap(Px::new(to.0, to.1, r.w, r.h), &m.work, &others, m.px(16.), m.px(8.));
            }
            if stay {
                let r = s.win.rect();
                to = (to.0.clamp(m.rect.x, (m.rect.right() - r.w).max(m.rect.x)), to.1.clamp(m.rect.y, (m.rect.bottom() - r.h).max(m.rect.y)));
            }
        } else {
            // The title strip has to stay reachable.
            to.1 = to.1.max(m.rect.y);
        }
        if to == s.win.pos() {
            return;
        }
        d.moved = true;
        let s = &mut self.surfaces[i];
        s.fixed = Some(to);
        s.win.move_to(to);
        // A new scale, or glass that now has something else behind it.
        if s.monitor != on || self.env.sees_through(&s.kind) {
            s.monitor = on;
            s.mark();
        }
    }

    fn drag_end(&mut self) {
        let Some(d) = self.drag.take() else { return };
        let Some(s) = self.surfaces.iter().find(|s| s.id == d.surface).filter(|_| d.moved) else { return };
        let (Kind::Widget(id), Some(p)) = (&s.kind, s.fixed) else { return };
        // Dropped on another widget: the nearest place where both fit. Alt places freely.
        let p = if sys::key_held(VK_MENU) {
            p
        } else {
            let others: Vec<Px> =
                self.surfaces.iter().filter(|o| matches!(o.kind, Kind::Widget(_)) && o.id != s.id).map(|o| o.win.rect()).collect();
            let (r, m) = (s.win.rect(), self.env.monitor(s.monitor));
            nearest_free(Px::new(p.0, p.1, r.w, r.h), &m.work, &others, m.px(24.))
        };
        let k = self.env.monitors[0].scale;
        let mut c = self.env.config.clone();
        if let Some(w) = c.widgets.iter_mut().find(|w| w.id == *id) {
            (w.x, w.y) = (p.0 as f32 / k, p.1 as f32 / k);
        }
        self.set_config(c);
    }

    // ---- everything that is not a surface ----

    fn host_message(&mut self, m: u32, w: usize, l: isize) {
        match m {
            WM_HOTKEY => self.hotkey(w),
            WM_SETTINGCHANGE => self.displays_changed(w == SPI_SETDESKWALLPAPER.0 as usize),
            // After sleep, clocks and pictures are out of date.
            WM_POWERBROADCAST => self.surfaces.iter_mut().for_each(|s| s.mark()),
            WM_WTSSESSION_CHANGE => {
                self.locked = match w as u32 {
                    WTS_SESSION_LOCK => true,
                    WTS_SESSION_UNLOCK => false,
                    _ => return,
                };
                self.hold_wallpaper();
            }
            WM_SECOND => match w {
                0 => self.push(Action::OpenLedge(self.first_tab())),
                1 => self.push(Action::OpenSettings(None)),
                _ => self.push(Action::Quit),
            },
            tray::WM_TRAY => match l as u32 & 0xffff {
                n if n & !NINF_KEY == NIN_SELECT => self.push(Action::OpenLedge(self.first_tab())),
                WM_CONTEXTMENU => self.tray_menu(w as i16 as i32, (w >> 16) as i16 as i32),
                _ => {}
            },
            _ if m == super::taskbar_created() => {
                self.parts.explorer_restarted();
                self.restacked();
                self.config_applied(None);
            }
            _ => {}
        }
    }

    fn first_tab(&self) -> Tab {
        self.env.config.ledge.tabs.first().copied().unwrap_or_default()
    }

    /// `id` is the position in `config::hotkeys`.
    fn hotkey(&mut self, id: usize) {
        self.push(match id {
            0 => Action::ToggleMic,
            1 => Action::PickColor,
            2 => Action::TogglePalette,
            3 => Action::OpenLedge(Tab::Clipboard),
            4 if self.ledge_open() => Action::CloseLedge,
            4 => Action::OpenLedge(self.first_tab()),
            _ => return,
        });
    }
    fn ledge_open(&self) -> bool {
        self.surfaces.iter().any(|s| matches!(&s.scene, SceneBox::Ledge(i) if i.is_open()))
    }

    fn tray_menu(&mut self, x: i32, y: i32) {
        let items = vec![
            MenuItem::new("Open", Action::OpenLedge(self.first_tab())),
            MenuItem::new("Settings", Action::OpenSettings(None)),
            MenuItem::new("Pause", Action::TogglePause).checked(self.paused).divider(),
            MenuItem::new(format!("Quit {APP_NAME}"), Action::Quit).divider(),
        ];
        self.open_menu(items, Px::new(x, y, 1, 1), None);
    }

    pub(super) fn hook(&mut self, e: HookEvent) {
        match e {
            HookEvent::Start => self.push(Action::ToggleStart),
            HookEvent::Digit(n) => {
                let app = self.surfaces.iter().find_map(|s| match &s.scene {
                    SceneBox::Bar(b) => b.nth_app(n as usize, &self.env.cx(s.id, &s.kind, s.monitor, s.win.pos())),
                    _ => None,
                });
                if let Some(a) = app {
                    self.push(Action::ActivateGroup(a));
                }
            }
            HookEvent::AltTab(dir) => self.switcher_step(dir),
            HookEvent::AltTabCommit => self.switcher_done(true),
            HookEvent::AltTabCancel => self.switcher_done(false),
        }
    }

    fn switcher_step(&mut self, dir: i32) {
        if let Some(i) = self.find(&Kind::AltTab) {
            if let SceneBox::AltTab(a) = &mut self.surfaces[i].scene {
                a.step(dir);
            }
            return self.surfaces[i].mark();
        }
        let windows = self.switcher_windows();
        if windows.is_empty() {
            return;
        }
        let mut scene = toplark_shell::AltTab::new(windows);
        if dir < 0 {
            // It starts on the second window; backwards starts on the last.
            scene.step(-1);
            scene.step(-1);
        }
        let on = self.monitor_of_cursor();
        self.open(Kind::AltTab, SceneBox::AltTab(Box::new(scene)), on, |s| s.hidden = true);
        self.switcher_at = Some(Instant::now() + Duration::from_millis(110));
    }

    pub(super) fn switcher_done(&mut self, switch: bool) {
        self.switcher_at = None;
        let Some(i) = self.find(&Kind::AltTab) else { return };
        let chosen = match &self.surfaces[i].scene {
            SceneBox::AltTab(a) if switch => a.selected(),
            _ => None,
        };
        self.close(&Kind::AltTab);
        if let Some(h) = chosen {
            self.push(Action::FocusWindow(h));
        }
    }

    /// Where something opened by a shortcut goes: the main display, unless every display is in use.
    pub(super) fn monitor_of_cursor(&self) -> usize {
        if !self.env.config.taskbar.all_monitors {
            return 0;
        }
        let (x, y) = sys::cursor_pos();
        monitor_at(&self.env.monitors, x, y)
    }
}
