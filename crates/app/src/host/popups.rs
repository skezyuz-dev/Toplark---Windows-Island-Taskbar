//! Opening and closing Start, the palette, menus, previews and Settings.
use super::surfaces::{Kind, SceneBox};
use super::{sys, App};
use crate::place::{monitor_at, Px};
use toplark_gfx::Rect;
use toplark_model::*;

/// Shadow margin the shell's popups keep around their panel, logical pixels.
pub const POPUP_MARGIN: f32 = 18.;

impl App {
    pub(super) fn open_menu(&mut self, items: Vec<MenuItem>, anchor: Px, parent: Option<u32>) {
        if items.is_empty() {
            return;
        }
        self.close(&Kind::Menu);
        let on = monitor_at(&self.env.monitors, anchor.x, anchor.y);
        let scene = SceneBox::Menu(Box::new(toplark_shell::Menu::new(items)));
        self.open(Kind::Menu, scene, on, |s| (s.anchor, s.parent) = (anchor, parent));
        if let Some(p) = parent {
            self.hold(p, true);
        }
    }
    pub(super) fn menu_for(&mut self, items: Vec<MenuItem>, anchor: Rect, from: Option<u32>) {
        let at = match from.and_then(|id| self.surfaces.iter().find(|s| s.id == id)) {
            Some(s) => s.to_desktop(anchor, &self.env),
            None => {
                let (x, y) = sys::cursor_pos();
                Px::new(x, y, 1, 1)
            }
        };
        self.open_menu(items, at, from);
    }
    pub(super) fn menu_closed(&mut self, parent: Option<u32>) {
        if let Some(p) = parent {
            self.hold(p, false);
        }
    }

    pub(super) fn toggle_start(&mut self, from: Option<u32>) {
        if self.find(&Kind::Start).is_some() {
            return self.close_start();
        }
        self.close(&Kind::Palette);
        self.close_preview();
        // On the bar that was clicked, else where the pointer is if there is a bar.
        let is_bar = |k: &Kind| matches!(k, Kind::Bar(_));
        let clicked = from.and_then(|id| self.surfaces.iter().find(|s| s.id == id && is_bar(&s.kind)));
        let bar = clicked.or_else(|| {
            let on = self.monitor_of_cursor();
            self.surfaces.iter().find(|s| is_bar(&s.kind) && s.monitor == on)
        });
        let (on, bar) = bar.map_or((0, None), |s| (s.monitor, Some(s.id)));
        self.open(Kind::Start, SceneBox::Start(Box::new(toplark_shell::Start::new())), on, |s| s.parent = bar);
        if let Some(b) = bar {
            self.hold(b, true);
        }
    }
    pub(super) fn close_start(&mut self) {
        let bar = self.find(&Kind::Start).and_then(|i| self.surfaces[i].parent);
        self.close(&Kind::Start);
        if let Some(b) = bar {
            self.hold(b, false);
        }
    }

    pub(super) fn toggle_palette(&mut self) {
        if self.find(&Kind::Palette).is_some() {
            return self.close(&Kind::Palette);
        }
        self.close_start();
        let on = self.monitor_of_cursor();
        self.open(Kind::Palette, SceneBox::Palette(Box::new(toplark_shell::Palette::new())), on, |_| {});
    }

    pub(super) fn show_preview(&mut self, group: String, anchor: Rect, from: Option<u32>) {
        let Some(bar) = from.and_then(|id| self.surfaces.iter().find(|s| s.id == id)) else { return };
        let (at, on, bar) = (bar.to_desktop(anchor, &self.env), bar.monitor, bar.id);
        let kind = Kind::Preview(group.clone());
        if let Some(i) = self.surfaces.iter().position(|s| s.kind == kind && s.dying.is_none()) {
            self.surfaces[i].anchor = at;
            return self.surfaces[i].mark();
        }
        self.thumbs.clear();
        self.open(kind, SceneBox::Preview(Box::new(toplark_shell::Preview::new(group))), on, |s| (s.anchor, s.parent) = (at, Some(bar)));
    }
    pub(super) fn close_preview(&mut self) {
        let slot = Kind::Preview(String::new());
        let Some(bar) = self.find(&slot).map(|i| self.surfaces[i].parent) else { return };
        self.close(&slot);
        if let Some(s) = self.surfaces.iter_mut().find(|s| Some(s.id) == bar) {
            if let SceneBox::Bar(b) = &mut s.scene {
                b.preview_closed();
                b.hold(false);
            }
            s.mark();
        }
    }

    pub(super) fn open_settings(&mut self, page: Option<String>) {
        if self.find(&Kind::Settings).is_none() {
            let on = self.monitor_of_cursor();
            self.open(Kind::Settings, SceneBox::Settings(Box::new(toplark_settings::Settings::new())), on, |_| {});
        }
        let Some(i) = self.find(&Kind::Settings) else { return };
        let s = &mut self.surfaces[i];
        if let (SceneBox::Settings(p), Some(page)) = (&mut s.scene, page) {
            p.go(&page);
        }
        s.focused = true;
        // Shown before it is focused; a hidden window cannot take the keyboard.
        s.frame(std::time::Instant::now(), &self.env);
        sys::focus(s.win.hwnd);
    }
}
