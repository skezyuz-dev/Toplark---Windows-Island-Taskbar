//! Things that exist only while a setting asks for them.
use super::backdrop::Backdrops;
use super::explorer::{self, Reserved, ShowWatch};
use super::hooks::Hooks;
use super::inbox::Inbox;
use super::sys;
use super::tray::Tray;
use super::wallpaper::{self, Setup, Wallpaper};
use crate::keys::{parse_hotkey, Grab};
use crate::place::{Monitor, Px};
use toplark_model::WallpaperConfig;
use std::collections::HashMap;
use std::sync::Arc;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub struct Parts {
    host: HWND,
    inbox: Arc<Inbox>,
    tray: Tray,
    backdrops: Option<Backdrops>,
    watched: HashMap<u32, (Px, f32)>,
    wallpaper: Option<Wallpaper>,
    hooks: Option<Hooks>,
    bar_watch: Option<ShowWatch>,
    reserved: Vec<(String, Reserved)>,
    bars_hidden: bool,
    guarded: bool,
    hotkeys: Vec<i32>,
}
impl Parts {
    pub fn new(host: HWND, inbox: Arc<Inbox>) -> Parts {
        Parts {
            host,
            inbox,
            tray: Tray::new(host),
            backdrops: None,
            watched: HashMap::new(),
            wallpaper: None,
            hooks: None,
            bar_watch: None,
            reserved: vec![],
            bars_hidden: false,
            guarded: false,
            hotkeys: vec![],
        }
    }

    /// Regions of the desktop to photograph for glass surfaces.
    pub fn watch(&mut self, regions: HashMap<u32, (Px, f32)>) {
        if regions != self.watched {
            self.watched = regions.clone();
            self.backdrops().watch(regions);
        }
    }
    fn backdrops(&mut self) -> &Backdrops {
        self.backdrops.get_or_insert_with(|| Backdrops::start(self.inbox.clone()))
    }

    /// `glass`: something needs a blurred picture of the wallpaper.
    pub fn wallpaper(&mut self, c: &WallpaperConfig, monitors: &[Monitor], glass: bool, on: bool) {
        let live = if on { wallpaper::sources(c, monitors) } else { vec![] };
        if live.is_empty() {
            self.wallpaper = None;
        } else {
            let s = Setup { config: c.clone(), monitors: monitors.to_vec(), snapshots: glass };
            match &self.wallpaper {
                Some(w) => w.setup(s),
                None => self.wallpaper = Some(Wallpaper::start(s, self.inbox.clone())),
            }
        }
        if glass {
            // Screens with a live wallpaper send their own pictures.
            let rest: Vec<Monitor> =
                (0..monitors.len()).filter(|i| !live.iter().any(|(l, _)| l == i)).map(|i| monitors[i].clone()).collect();
            if !rest.is_empty() {
                self.backdrops().wallpapers(rest);
            }
        }
    }
    pub fn hold_wallpaper(&self, on: bool) {
        if let Some(w) = &self.wallpaper {
            w.hold(on);
        }
    }

    pub fn hotkeys(&mut self, list: &[&str]) {
        for id in self.hotkeys.drain(..) {
            // SAFETY: ids we registered on our own window.
            unsafe { _ = UnregisterHotKey(Some(self.host), id) };
        }
        for (i, s) in list.iter().enumerate() {
            let Some((mods, vk)) = parse_hotkey(s) else { continue };
            // SAFETY: as above.
            match unsafe { RegisterHotKey(Some(self.host), i as i32, HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT, vk) } {
                Ok(()) => self.hotkeys.push(i as i32),
                Err(_) => super::log(&format!("the shortcut {s} is already used by another program")),
            }
        }
    }

    /// `wanted` decides whether the hook exists, `now` what it may take at the moment.
    pub fn hooks(&mut self, wanted: Grab, now: Grab) {
        Hooks::allow(now);
        let needed = wanted != Grab::default();
        if needed != self.hooks.is_some() {
            self.hooks = if needed { Hooks::start(self.inbox.clone()) } else { None };
        }
    }

    pub fn replace_taskbar(&mut self, on: bool) {
        if on {
            // Something must put the taskbar back even if we are killed.
            self.guarded = self.guarded || sys::spawn_self(&format!("--guard {}", std::process::id()));
            if self.guarded {
                explorer::hide();
                self.bars_hidden = true;
                if self.bar_watch.is_none() {
                    self.bar_watch = ShowWatch::new();
                }
            }
        } else if std::mem::take(&mut self.bars_hidden) {
            self.bar_watch = None;
            self.reserved.clear();
            explorer::restore();
        }
    }
    /// Explorer restarted: its windows, and all it knew about us, are new.
    pub fn explorer_restarted(&mut self) {
        self.tray.add();
        self.bar_watch = None;
        self.reserved.clear();
    }

    /// Reserves these strips (bar name, window, edge, area) and frees all others.
    pub fn reserve(&mut self, want: Vec<(String, HWND, u32, Px)>) {
        self.reserved.retain(|(n, _)| want.iter().any(|w| w.0 == *n));
        for (name, hwnd, edge, area) in want {
            match self.reserved.iter_mut().find(|(n, _)| *n == name) {
                Some((_, r)) => r.set(edge, area),
                None => self.reserved.push((name, Reserved::new(hwnd, edge, area))),
            }
        }
    }
}
impl Drop for Parts {
    fn drop(&mut self) {
        self.hotkeys(&[]);
        self.replace_taskbar(false);
    }
}
