//! Runs what scenes and services ask for: our own actions here, the rest by whoever knows how.
use super::surfaces::{Kind, SceneBox};
use super::{App, Mode};
use super::inbox::Mail;
use toplark_model::*;

impl App {
    pub(super) fn run_todo(&mut self) {
        // A bound, in case two actions ever trigger each other.
        for _ in 0..500 {
            let Some((a, from)) = self.todo.pop_front() else { break };
            self.act(a, from);
        }
    }

    fn act(&mut self, a: Action, from: Option<u32>) {
        use Action::*;
        match a {
            SetConfig(c) => self.set_config(*c),
            OpenSettings(page) => self.open_settings(page),
            CloseSettings => self.close(&Kind::Settings),
            OpenLedge(tab) => {
                if self.paused {
                    self.set_paused(false);
                }
                self.on_ledge(|i| i.open(tab));
            }
            CloseLedge => self.on_ledge(|i| i.close()),
            HoldLedge(on) => self.on_ledge(|i| i.hold(on)),
            ToggleStart => self.toggle_start(from),
            CloseStart => self.close_start(),
            TogglePalette => self.toggle_palette(),
            ClosePalette => self.close(&Kind::Palette),
            ShowMenu { items, anchor } => self.menu_for(items, anchor, from),
            CloseMenu => self.close(&Kind::Menu),
            ShowPreview { group, anchor } => self.show_preview(group, anchor, from),
            HidePreview => self.close_preview(),
            AddWidget(w) => self.add_widget(w),
            RemoveWidget(id) => {
                let mut c = self.env.config.clone();
                c.widgets.retain(|w| w.id != id);
                self.set_config(c);
            }
            DragWidget(id) => {
                if !self.env.config.widgets_locked {
                    if let Some(i) = self.find(&Kind::Widget(id)) {
                        self.drag_start(self.surfaces[i].id);
                    }
                }
            }
            DragFiles(f) => self.drag_out = Some(f).filter(|f| !f.is_empty()),
            ExportProfile(to) => {
                let r = toplark_services::export_profile(&to, &self.env.config);
                self.tell(match r {
                    Ok(()) => ("Settings exported".into(), to.display().to_string()),
                    Err(e) => ("Could not export the settings".into(), e.to_string()),
                });
            }
            ImportProfile(from) => match toplark_services::import_profile(&from) {
                Ok(c) => {
                    self.set_config(c);
                    self.tell(("Settings imported".into(), String::new()));
                }
                Err(e) => self.tell(("Could not import the settings".into(), e.to_string())),
            },
            TogglePause => self.set_paused(!self.paused),
            Quit => self.quit = true,
            Toast(t) => self.update(Update::Toast(Some(t))),
            CopyText(s) => {
                if self.mode.demo || toplark_win::set_clipboard_text(&s) {
                    self.tell(("Copied".into(), String::new()));
                }
            }
            UseClip { id, paste, plain } => self.use_clip(id, paste, plain),
            a => self.pass_on(a),
        }
    }

    fn pass_on(&mut self, a: Action) {
        let st = &self.env.state;
        let done = self.win.as_ref().is_some_and(|w| w.handle(&a, st))
            || self.svc.as_ref().is_some_and(|s| s.handle(&a, st))
            || self.claude.as_ref().is_some_and(|c| c.handle(&a));
        if !done && self.mode == Mode::default() {
            let name = format!("{a:?}");
            // Only the kind of action; its contents may be private.
            super::log(&format!("nobody handles {}", name.split(['(', ' ', '{']).next().unwrap_or("?")));
        }
    }

    fn on_ledge(&mut self, f: impl FnOnce(&mut toplark_ledge::Ledge)) {
        if let Some(s) = self.surfaces.iter_mut().find(|s| s.kind == Kind::Ledge) {
            if let SceneBox::Ledge(i) = &mut s.scene {
                f(i);
                s.refused_focus = false;
                s.mark();
            }
        }
    }

    /// A short message on the ledge.
    fn tell(&mut self, (title, body): (String, String)) {
        self.update(Update::Toast(Some(toplark_model::Toast { kind: ToastKind::Info, title, body, icon: None, secs: 2.5 })));
    }

    pub(super) fn set_paused(&mut self, on: bool) {
        self.paused = on;
        if on {
            for k in [Kind::Menu, Kind::Palette, Kind::AltTab, Kind::Settings] {
                self.close(&k);
            }
            self.close_start();
            self.close_preview();
        }
        self.config_applied(None);
        self.offer_claude();
    }

    fn add_widget(&mut self, mut w: WidgetConfig) {
        let mut c = self.env.config.clone();
        w.id = c.next_widget_id();
        // Several added in a row must not hide each other.
        if c.widgets.iter().any(|o| (o.x - w.x).abs() < 8. && (o.y - w.y).abs() < 8.) {
            (w.x, w.y) = self.spot_for(&w);
        }
        c.widgets.push(w);
        self.set_config(c);
    }

    fn use_clip(&mut self, id: u64, paste: bool, plain: bool) {
        if self.mode.demo {
            return;
        }
        let Some(clip) = self.env.state.clips.iter().find(|c| c.id == id) else { return };
        let ok = match &clip.data {
            ClipData::Text(t) | ClipData::Link(t) => toplark_win::set_clipboard_text(t),
            ClipData::Files(f) if plain => {
                toplark_win::set_clipboard_text(&f.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n"))
            }
            ClipData::Files(f) => toplark_win::set_clipboard_files(f),
            ClipData::Image { .. } => self.svc.as_ref().and_then(|s| s.clip_png(id)).is_some_and(|b| toplark_win::set_clipboard_image(&b)),
        };
        if !ok {
            return self.tell(("Could not copy that item".into(), String::new()));
        }
        if paste {
            // The keys go to whoever has the focus, which must be the user's window, not ours.
            self.on_ledge(|i| i.close());
            super::sys::focus(self.back);
            toplark_win::paste();
        }
    }

    /// The windows for Alt+Tab. Their pictures follow a moment later.
    pub(super) fn switcher_windows(&self) -> Vec<Win> {
        let w = self.env.state.windows.clone();
        if !self.mode.demo && !w.is_empty() {
            let (ids, inbox) = (w.iter().map(|w| w.hwnd).collect::<Vec<_>>(), self.inbox.clone());
            _ = std::thread::Builder::new().name("thumbs".into()).spawn(move || inbox.send(Mail::Thumbs(toplark_win::capture_thumbs(&ids))));
        }
        w
    }
}
