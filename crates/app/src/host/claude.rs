//! Offering the Claude widget, once.
use super::surfaces::Kind;
use super::App;
use crate::place::{free_spot, Px};
use toplark_model::*;

impl App {
    /// Puts the Claude widget on the desktop the first time Claude Code is found. `widget_offered`
    /// is saved with it, so a widget the user removed never comes back.
    pub(super) fn offer_claude(&mut self) {
        let c = &self.env.config;
        let ready = self.env.state.claude.found && c.claude.enabled && !c.claude.widget_offered;
        // During the first run the welcome comes first; nothing is shown in the reduced modes.
        if !ready || c.first_run || self.welcoming || self.paused || self.mode != Default::default() {
            return;
        }
        let mut new = c.clone();
        new.claude.widget_offered = true;
        let added = !new.widgets.iter().any(|w| w.kind == WidgetKind::Claude);
        if added {
            let mut w = WidgetConfig { id: new.next_widget_id(), kind: WidgetKind::Claude, ..Default::default() };
            (w.x, w.y) = self.spot_for(&w);
            new.widgets.push(w);
        }
        self.set_config(new);
        // Not left to the delayed save: this must be remembered even if we are killed next.
        self.store.flush(&self.env.config);
        if added {
            self.update(Update::Toast(Some(Toast {
                kind: ToastKind::Info,
                title: "Claude Code found".into(),
                body: "Its widget is on your desktop. Right-click it to remove.".into(),
                icon: None,
                secs: 7.,
            })));
        }
    }

    /// A free position on the primary screen, in the config's logical coordinates.
    pub(super) fn spot_for(&self, w: &WidgetConfig) -> (f32, f32) {
        let m = self.env.monitor(0);
        let size = |w: &WidgetConfig| {
            let s = toplark_widgets::DesktopWidget::new(w.clone()).window(&self.env.cx(0, &Kind::Widget(w.id), 0, (0, 0)));
            (m.px(s.w), m.px(s.h))
        };
        let taken: Vec<Px> = self
            .env
            .config
            .widgets
            .iter()
            .map(|o| {
                let ((x, y), (w, h)) = (self.widget_px(o), size(o));
                Px::new(x, y, w, h)
            })
            .collect();
        let (bw, bh) = size(w);
        let (x, y) = free_spot(&m.work, bw, bh, &taken, m.px(24.));
        (x as f32 / m.scale, y as f32 / m.scale)
    }
}
