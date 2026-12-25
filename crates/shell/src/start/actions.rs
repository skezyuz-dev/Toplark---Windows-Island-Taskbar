//! What the things in Start do.
use super::layout::{Load, T};
use super::pins::{self, Spot};
use super::Start;
use crate::common::is_pinned;
use crate::palette::{Entry, Row};
use toplark_gfx::*;
use toplark_model::*;

impl Start {
    /// The settings with changed pins; the only way Start edits anything.
    fn with_pins(cx: &Cx, f: impl FnOnce(&mut Vec<StartItem>)) -> Action {
        let mut c = cx.config.clone();
        f(&mut c.start.pins);
        Action::SetConfig(Box::new(c))
    }
    pub fn listed<'a>(&self, i: usize, cx: &'a Cx) -> Option<&'a App> {
        cx.state.apps.get(*self.order.get(i)?)
    }
    pub fn chosen(&self) -> Option<&Entry> {
        let Some(T::Result(i)) = self.sel else { return None };
        match self.results.get(i) {
            Some(Row::Item(e)) => Some(e),
            _ => None,
        }
    }
    /// What can be done with the chosen search result.
    pub fn deeds(&self, cx: &Cx) -> Vec<MenuItem> {
        let Some(e) = self.chosen() else { return vec![] };
        let mut v = vec![MenuItem::new("Open", e.action.clone()).icon(Icon::ExternalLink)];
        if let Action::Launch(id) = &e.action {
            if cx.state.apps.iter().any(|a| a.id == *id) {
                v.extend(self.app_menu(id, cx).into_iter().filter(|m| !m.danger));
            } else if !id.contains("://") && !id.starts_with("ms-") {
                v.push(MenuItem::new("Open file location", Action::OpenLocation(id.clone())).icon(Icon::FolderOpen));
                v.push(MenuItem::new("Copy path", Action::CopyText(id.clone())).icon(Icon::Copy));
            }
        }
        v
    }

    fn app_menu(&self, id: &str, cx: &Cx) -> Vec<MenuItem> {
        let s = || id.to_string();
        let pins = &cx.config.start.pins;
        let mut v = vec![];
        if let Some(i) = self.folder.filter(|_| self.folder_apps(cx).is_some_and(|a| a.iter().any(|x| x == id))) {
            v.push(MenuItem::new("Take out of folder", Start::with_pins(cx, |p| pins::take_out(p, i, id))).icon(Icon::FolderOpen));
        }
        if is_pinned(pins, id) {
            let at = pins.iter().position(|p| matches!(p, StartItem::App(a) if a == id));
            if let Some(from @ 1..) = at {
                v.push(MenuItem::new("Move to front", Start::with_pins(cx, |p| pins::drop_on(p, from, Spot::At(0)))).icon(Icon::ArrowLeft));
            }
            v.push(MenuItem::new("Unpin from Start", Start::with_pins(cx, |p| pins::remove(p, id))).icon(Icon::PinOff));
        } else {
            v.push(MenuItem::new("Pin to Start", Start::with_pins(cx, |p| pins::add(p, id, Spot::At(usize::MAX)))).icon(Icon::Pin));
        }
        let on_bar = cx.state.taskbar.iter().any(|g| g.pinned && g.id == id);
        v.push(if on_bar {
            MenuItem::new("Unpin from taskbar", Action::UnpinApp(s())).icon(Icon::PanelBottom)
        } else {
            MenuItem::new("Pin to taskbar", Action::PinApp(s())).icon(Icon::PanelBottom)
        });
        v.push(MenuItem::new("Run as administrator", Action::LaunchAdmin(s())).icon(Icon::Shield).divider());
        v.push(MenuItem::new("Open file location", Action::OpenLocation(s())).icon(Icon::FolderOpen));
        v.push(MenuItem::new("Uninstall", Action::UninstallApp(s())).icon(Icon::Trash).danger().divider());
        v
    }
    /// Menu shown by a right click.
    pub fn context(&self, t: T, cx: &Cx) -> Vec<MenuItem> {
        match t {
            T::Pin(i) => match cx.config.start.pins.get(i) {
                Some(StartItem::App(id)) => self.app_menu(id, cx),
                Some(StartItem::Folder { apps, .. }) => {
                    let gone = Start::with_pins(cx, |p| {
                        p.remove(i);
                    });
                    vec![
                        MenuItem::new("Ungroup", Start::with_pins(cx, |p| pins::ungroup(p, i))).icon(Icon::LayoutGrid),
                        MenuItem::new(format!("Unpin {} apps", apps.len()), gone).icon(Icon::PinOff),
                    ]
                }
                None => vec![],
            },
            T::Inside(i) => self.folder_apps(cx).and_then(|a| a.get(i)).map_or(vec![], |id| self.app_menu(id, cx)),
            T::Listed(i) => self.listed(i, cx).map_or(vec![], |a| self.app_menu(&a.id, cx)),
            T::Recent(i) => self.recents(cx).get(i).map_or(vec![], |p| {
                let p = p.to_string_lossy().into_owned();
                vec![
                    MenuItem::new("Open", Action::Launch(p.clone())).icon(Icon::ExternalLink),
                    MenuItem::new("Open file location", Action::OpenLocation(p.clone())).icon(Icon::FolderOpen),
                    MenuItem::new("Copy path", Action::CopyText(p)).icon(Icon::Copy),
                ]
            }),
            T::Result(i) => match self.results.get(i) {
                Some(Row::Item(Entry { action: Action::Launch(id), .. })) if cx.state.apps.iter().any(|a| a.id == *id) => self.app_menu(id, cx),
                _ => vec![],
            },
            _ => vec![],
        }
    }
    pub fn show_menu(&mut self, items: Vec<MenuItem>, anchor: Rect) -> Vec<Action> {
        if items.is_empty() {
            return vec![];
        }
        self.menu = true;
        vec![Action::ShowMenu { items, anchor }]
    }

    fn launch(id: &str) -> Vec<Action> {
        vec![Action::CloseStart, Action::Launch(id.into())]
    }
    pub fn close_folder(&mut self, cx: &Cx) -> Vec<Action> {
        let i = self.folder.take();
        let renamed = std::mem::take(&mut self.name.focused);
        self.field.focus();
        self.sel = None;
        i.filter(|_| renamed).map_or(vec![], |i| self.rename(i, cx))
    }
    pub fn rename(&self, i: usize, cx: &Cx) -> Vec<Action> {
        let to = self.name.text.trim();
        match cx.config.start.pins.get(i) {
            Some(StartItem::Folder { name, .. }) if !to.is_empty() && name != to => vec![Start::with_pins(cx, |p| pins::rename(p, i, to))],
            _ => vec![],
        }
    }
    pub fn finish_drag(&mut self, p: Point, cx: &Cx) -> Vec<Action> {
        let spot = self.drag_spot(p, cx);
        let load = self.drag.take();
        self.spot = None;
        let (Some((load, _)), Some(spot)) = (load, spot) else { return vec![] };
        let mut pins = cx.config.start.pins.clone();
        match load {
            Load::Pin(i) => pins::drop_on(&mut pins, i, spot),
            Load::App(id) => pins::add(&mut pins, &id, spot),
        }
        if pins == cx.config.start.pins { vec![] } else { vec![Start::with_pins(cx, |p| *p = pins)] }
    }

    pub fn activate(&mut self, t: T, cx: &Cx) -> Vec<Action> {
        match t {
            T::Pin(i) => match cx.config.start.pins.get(i) {
                Some(StartItem::App(id)) => Start::launch(id),
                Some(StartItem::Folder { name, .. }) => {
                    self.folder = Some(i);
                    self.name.set(name);
                    self.sel = None;
                    vec![]
                }
                None => vec![],
            },
            T::Inside(i) => self.folder_apps(cx).and_then(|a| a.get(i)).map_or(vec![], |id| Start::launch(id)),
            T::Listed(i) => self.listed(i, cx).map_or(vec![], |a| Start::launch(&a.id)),
            T::Recent(i) => self.recents(cx).get(i).map_or(vec![], |p| Start::launch(&p.to_string_lossy())),
            T::Result(i) => match self.results.get(i) {
                Some(Row::Item(e)) => vec![Action::CloseStart, e.run(cx)],
                _ => vec![],
            },
            // The first one is the result itself.
            T::Deed(0) => self.sel.filter(|t| matches!(t, T::Result(_))).map_or(vec![], |t| self.activate(t, cx)),
            T::Deed(i) => match self.deeds(cx).into_iter().nth(i).and_then(|m| m.action) {
                // Pinning leaves the panel open, so its effect can be seen.
                Some(a @ (Action::SetConfig(_) | Action::PinApp(_) | Action::UnpinApp(_) | Action::CopyText(_))) => vec![a],
                Some(a) => vec![Action::CloseStart, a],
                None => vec![],
            },
            T::Letter(_) => {
                self.jump = true;
                vec![]
            }
            T::Jump(c) => {
                self.jump = false;
                self.layout(cx);
                if let Some(r) = self.rect_of(T::Letter(c)) {
                    let y = r.y - self.list_view(cx).y + self.list.y();
                    self.list.to(y);
                }
                vec![]
            }
            T::Settings => vec![Action::CloseStart, Action::OpenSettings(None)],
            T::Power => {
                let p = |s: &str, i, a| MenuItem::new(s, Action::Power(a)).icon(i);
                let r = self.rect_of(T::Power).unwrap_or_default();
                let items = vec![
                    p("Lock", Icon::Lock, PowerAction::Lock),
                    p("Sleep", Icon::Moon, PowerAction::Sleep),
                    p("Sign out", Icon::LogOut, PowerAction::SignOut),
                    p("Restart", Icon::RotateCw, PowerAction::Restart).divider(),
                    p("Shut down", Icon::Power, PowerAction::ShutDown).danger(),
                ];
                self.show_menu(items, r)
            }
            T::User => {
                let r = self.rect_of(T::User).unwrap_or_default();
                let items = vec![
                    MenuItem::new("Account settings", Action::Launch("ms-settings:yourinfo".into())).icon(Icon::User),
                    MenuItem::new("Lock", Action::Power(PowerAction::Lock)).icon(Icon::Lock),
                    MenuItem::new("Sign out", Action::Power(PowerAction::SignOut)).icon(Icon::LogOut),
                ];
                self.show_menu(items, r)
            }
            T::FolderName => vec![],
            T::Ungroup => {
                let Some(i) = self.folder.take() else { return vec![] };
                self.name.focused = false;
                self.field.focus();
                vec![Start::with_pins(cx, |p| pins::ungroup(p, i))]
            }
        }
    }
}
