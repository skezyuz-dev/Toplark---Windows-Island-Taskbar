//! Draws one face inside the silhouette.
use crate::*;

impl Ledge {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_face(&mut self, c: &mut Canvas, face: &Face, cx: &Cx, accent: Color, alpha: f32, live: bool) {
        if alpha <= 0. {
            return;
        }
        let f = self.morph.now();
        let vertical = place(cx).side != LedgeSide::Top;
        let mut size = self.size_of(face, cx);
        // Between two pills the ends ride along with the outline.
        if let (Face::Pill(_), true) = (face, matches!(self.prev, Some(Face::Pill(_)) | None)) {
            if live && !vertical {
                size.w = f.w;
            } else if live {
                size.h = f.h;
            }
        }
        let o = self.inset(size, cx);
        let (mut scratch, mut dead) = (vec![], vec![]);
        let mut hits = std::mem::take(&mut self.hits);
        c.save();
        c.translate(o.x, o.y);
        c.fade(alpha);
        let mut ui = Ui {
            c,
            cx,
            t: cx.theme,
            accent,
            touch: &self.touch,
            hits: if live { &mut hits } else { &mut scratch },
            time: self.time,
            moving: &self.moving,
            grow: 1.,
            clip: None,
        };
        match face {
            Face::Hidden => {}
            Face::Pill(p) => closed::draw(ui.c, p, size, vertical, cx, accent, &self.bars, self.time),
            Face::Banner(b) => banner::draw(&mut ui, b, size, self.level.value),
            Face::Strip => strip::draw(ui.c, size, vertical, cx),
            Face::Drop => {
                if let Some((n, p)) = self.dropping {
                    let pl = place(cx);
                    let b = f.body(pl, self.win);
                    let p = pt((p.x - b.x) / pl.k, (p.y - b.y) / pl.k);
                    card::drop_target(&mut ui, n, Some(p), o);
                }
            }
            Face::Card => {
                let from = closed::HEIGHT;
                ui.grow = if vertical { 1. } else { ((f.h - from) / (size.h - from).max(1.)).clamp(0., 1.) };
                let list = card::visible(cx);
                let ring = banner::ringing(cx.state);
                let h = size.h - tabs::DIAL - if ring.is_some() { card::RING } else { 0. };
                // The dial keeps to the edge while the card grows or changes height.
                let edge = if live { f.h - o.y } else { size.h };
                let e = self.slide.value;
                if self.index {
                    card::index(&mut ui, &list, self.tab);
                } else if let (Some(old), true) = (self.from_tab, e < 0.6) {
                    let pos = |t| list.iter().position(|x| *x == t).unwrap_or(list.len());
                    let dir = if pos(self.tab) >= pos(old) { 1. } else { -1. };
                    let live_hits = std::mem::replace(&mut ui.hits, &mut dead);
                    ui.c.save();
                    ui.c.fade(1. - e / 0.6);
                    ui.c.translate(-dir * 34. * e, 0.);
                    let old_h = self.tabs.peek(old).height(cx);
                    self.tabs.get(old).draw(&mut ui, old_h);
                    ui.c.restore();
                    ui.hits = live_hits;
                    ui.c.save();
                    ui.c.fade(((e - 0.15) / 0.7).clamp(0., 1.));
                    ui.c.translate(dir * 34. * (1. - e), 0.);
                    self.tabs.get(self.tab).draw(&mut ui, h);
                    ui.c.restore();
                } else {
                    let settling = (e - 0.15) / 0.7;
                    ui.c.save();
                    ui.c.fade(settling.clamp(0., 1.));
                    self.tabs.get(self.tab).draw(&mut ui, h);
                    ui.c.restore();
                }
                if let Some(r) = ring {
                    card::ringing(&mut ui, r, edge - tabs::DIAL);
                }
                ui.c.save();
                ui.c.fade(((ui.grow - 0.3) / 0.5).clamp(0., 1.));
                card::dial(&mut ui, &list, self.tab, self.dot.value, (self.pinned, self.index), edge - tabs::DIAL);
                ui.c.restore();
                card::tooltip(&mut ui, size.h);
            }
        }
        ui.c.restore();
        self.hits = hits;
    }
}
