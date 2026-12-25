use crate::util::*;
use crate::{tile::Hit, Tile};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::fmt;
use std::time::Duration;

const BARS: usize = 28;

impl Tile {
    pub(crate) fn transport(&mut self, c: &mut Canvas, mid: Point, size: f32, m: &Media, col: Color, show: f32) {
        let gap = size * 1.75;
        let play = if m.playing { Icon::Pause } else { Icon::Play };
        let list = [
            (Hit::Prev, Icon::SkipBack, -gap, 0.72, m.can_prev),
            (Hit::PlayPause, play, 0., 1., true),
            (Hit::Next, Icon::SkipForward, gap, 0.72, m.can_next),
        ];
        for (hit, icon, dx, k, on) in list {
            let q = rect(mid.x + dx - size * 0.8, mid.y - size * 0.8, size * 1.6, size * 1.6);
            let hv = self.hover.value(&hit);
            if hv > 0.01 && on {
                c.fill_rect(rect(q.x + q.w * 0.25, q.bottom() - 1., q.w * 0.5, 1.5), col.fade(hv * show));
            }
            let s = size * k;
            c.icon_solid(icon, q.centered(s, s), col.fade(show * if on { lerp(0.88, 1., hv) } else { 0.35 }));
            if on && show > 0.3 {
                self.hits.add(q, hit);
            }
        }
    }

    /// Sleeve of the song playing: picture above, and a caption strip whose words give way to
    /// the buttons while the pointer is here.
    pub(crate) fn cover(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let on_card = !self.on_wallpaper;
        let Some(m) = &cx.state.media else {
            if !on_card {
                c.fill_rrect(r, 8., cx.theme.surface.alpha(0.8));
            }
            return empty(c, r, Icon::EighthNotes, "Nothing playing", "Play a song in any app", k);
        };
        if r.w > r.h * 1.5 {
            // Wide card: words at the left, the cover filling the right end.
            let art = rect(r.right() - r.h, r.y, r.h, r.h).inset(6.);
            art_or_note(c, m, art, (self.radius - 5.).max(3.), k);
            let x = r.x + pad(r);
            let w = art.x - x - 12.;
            let mid = r.center().y;
            c.text_in(&m.title, rect(x, mid - 31., w, 20.), &fit(&m.title, display(16., k.text), w).size(16.));
            c.text_in(&m.artist, rect(x, mid - 10., w, 16.), &ui(12., k.dim));
            self.hits.add(art, Hit::OpenPlayer);
            self.transport(c, pt(x + 34., mid + 20.), 14., m, k.text, 1.);
            return;
        }
        let ink = if on_card { *k } else { Ink { text: Color::hex(0x231e18), dim: Color::hex(0x231e18).alpha(0.7), faint: Color::hex(0x231e18).alpha(0.45), accent: Color::hex(0xb4532a) } };
        let strip = (r.h * 0.23).clamp(40., 78.);
        let side = (r.w - 16.).min(r.h - strip - 12.);
        let page = if on_card { r } else { r.centered(side + 16., side + strip + 12.) };
        if !on_card {
            c.fill_rrect(page, 4., Color::hex(0xf6f0e4));
        }
        let art = rect(page.center().x - side / 2., page.y + 8., side, side);
        art_or_note(c, m, art, 2., &ink);
        self.hits.add(art, Hit::Area);
        let cap = rect(art.x, art.bottom() + 4., side, page.bottom() - art.bottom() - 6.);
        let v = self.over.value.clamp(0., 1.);
        let ts = (side * 0.088).clamp(13., 24.);
        if v < 0.98 {
            c.scoped(|c| {
                c.fade(1. - v);
                let y = cap.center().y - ts * 1.24;
                c.text_in(&m.title, rect(cap.x + 2., y, cap.w - 4., ts * 1.3), &display(ts, ink.text));
                c.text_in(&m.artist, rect(cap.x + 2., y + ts * 1.32, cap.w - 4., ts), &ui((ts * 0.66).max(10.5), ink.dim));
            });
        }
        if v > 0.02 {
            let size = (side * 0.1).clamp(13., 26.);
            self.transport(c, pt(cap.x + size * 2.2, cap.center().y), size, m, ink.text, v);
            if m.duration > 0. {
                let q = rect(cap.x + size * 5., cap.center().y - 9., cap.right() - cap.x - size * 5. - 2., 18.);
                c.text_mid(&format!("{} of {}", fmt::clock_secs(m.now()), fmt::clock_secs(m.duration)), q, &ui((ts * 0.66).max(10.5), ink.dim.fade(v)).right());
            }
        }
        // How far along the song is, as the sleeve's lower edge.
        if m.duration > 0. {
            let t = (m.now() / m.duration) as f32;
            c.fill_rect(rect(art.x, art.bottom() - 3., side * t.clamp(0., 1.), 3.), ink.accent);
        }
    }

    pub(crate) fn record_tick(&mut self, dt: f32, cx: &Cx) -> Redraw {
        let playing = cx.state.media.as_ref().is_some_and(|m| m.playing);
        if playing && cx.config.motion > 0. {
            self.spin = (self.spin + dt * 70.) % 360.;
            // Thirty steps a second look smooth at this speed and cost half as much.
            return Redraw::In(Duration::from_millis(33));
        }
        Redraw::Idle
    }

    /// A cassette: the label carries the song, and tape winds from the left reel to the right
    /// one as it plays.
    pub(crate) fn record(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let media = cx.state.media.as_ref();
        let p = if self.on_wallpaper { 2. } else { pad(r).min(9.) };
        let w = (r.w - 2. * p).min((r.h - 2. * p) * 1.6);
        let b = r.centered(w, w / 1.6);
        let u = w / 160.;
        let q = |x: f32, y: f32, w: f32, h: f32| rect(b.x + x * u, b.y + y * u, w * u, h * u);
        let accent = toplark_ui::accent(cx);
        let shell = Color::hex(0x2a2623);
        c.fill_rrect(b, 5. * u, shell);
        c.stroke_rrect(b, 5. * u, (0.8 * u).max(0.8), Color::hex(0xf7efe3).alpha(0.22));
        for (x, y) in [(5., 5.), (155., 5.), (5., 95.), (155., 95.)] {
            c.fill_circle(pt(b.x + x * u, b.y + y * u), 1.5 * u, Color::black(0.55));
        }
        // Label: paper with a band in the accent's colour.
        let label = q(11., 8., 138., 68.);
        c.fill_rrect(label, 2.5 * u, Color::hex(0xf3ead9));
        c.fill_rect(q(11., 32., 138., 34.), accent);
        c.fill_rect(q(11., 69., 138., 1.6), accent.fade(0.6));
        let dark = Color::hex(0x231e18);
        let (title, artist) = media.map_or(("Nothing playing", ""), |m| (m.title.as_str(), m.artist.as_str()));
        let st = display(12.5 * u, dark);
        let tw = measure(title, &st).min(130. * u);
        c.text_in(title, q(15., 11., 130., 17.), &st);
        let left = 130. - tw / u - 6.;
        if left > 24. {
            c.text_in(artist, rect(b.x + 145. * u - left * u, b.y + 13.5 * u, left * u, 14. * u), &ui(8. * u, dark.fade(0.7)).right());
        }
        // Window with the two reels.
        let win = q(38., 36., 84., 26.);
        c.fill_rrect(win, 4. * u, Color::hex(0x14110f));
        let t = media.filter(|m| m.duration > 0.).map_or(0.3, |m| (m.now() / m.duration) as f32).clamp(0., 1.);
        let spin = self.spin;
        for (x, full) in [(56., 1. - t), (104., t)] {
            let o = pt(b.x + x * u, b.y + 49. * u);
            c.scoped(|c| {
                c.clip_rrect(win, 4. * u);
                c.fill_circle(o, (9. + 13. * full.sqrt()) * u, Color::hex(0x4a3428));
            });
            c.fill_circle(o, 8.4 * u, Color::hex(0xf3ead9));
            c.fill_circle(o, 5.6 * u, Color::hex(0x14110f));
            for i in 0..6 {
                let (s, k) = (spin + i as f32 * 60.).to_radians().sin_cos();
                c.line(pt(o.x + k * 5.8 * u, o.y + s * 5.8 * u), pt(o.x + k * 3.4 * u, o.y + s * 3.4 * u), 1.7 * u, Color::hex(0xf3ead9));
            }
        }
        // Foot of the shell, where the buttons are.
        let foot = PathBuilder::new().move_to(b.x + 30. * u, b.bottom()).line_to(b.x + 36. * u, b.y + 80. * u).line_to(b.x + 124. * u, b.y + 80. * u).line_to(b.x + 130. * u, b.bottom()).close().build();
        c.fill_path(&foot, Color::hex(0x3a3430));
        self.hits.add(b, Hit::Area);
        if let Some(m) = media {
            self.transport(c, pt(b.center().x, b.y + 90. * u), (10.5 * u).max(9.), m, Color::hex(0xf7efe3), 1.);
        } else {
            for x in [58., 102.] {
                c.fill_circle(pt(b.x + x * u, b.y + 90. * u), 2.4 * u, Color::black(0.5));
            }
        }
        let _ = k;
    }

    pub(crate) fn bars_tick(&mut self, dt: f32, cx: &Cx) -> Redraw {
        let s = &cx.state.spectrum;
        let playing = cx.state.media.as_ref().is_none_or(|m| m.playing);
        self.bars.resize(BARS, 0.);
        let mut moving = false;
        for (i, b) in self.bars.iter_mut().enumerate() {
            let want = if s.is_empty() || !playing {
                0.
            } else {
                let x = i as f32 / (BARS - 1) as f32 * (s.len() - 1) as f32;
                let (j, f) = (x as usize, x.fract());
                lerp(s[j], s[(j + 1).min(s.len() - 1)], f).clamp(0., 1.)
            };
            // Quick up, slow down, like a level meter.
            let k = if want > *b { 24. } else { 9. };
            let d = want - *b;
            if d.abs() > 0.004 {
                *b += d * (1. - (-dt * k).exp());
                moving = true;
            } else {
                *b = want;
            }
        }
        if moving { Redraw::Now } else { Redraw::Idle }
    }

    pub(crate) fn visualizer(&mut self, c: &mut Canvas, r: Rect, k: &Ink) {
        // Columns of cells rising from a ground line, like a level meter.
        let b = r.inset(if self.on_wallpaper { 6. } else { pad(r) });
        let n = ((b.w / 11.) as usize).clamp(6, BARS);
        let step = b.w / n as f32;
        let rows = ((b.h / 6.) as usize).clamp(3, 24);
        let ch = b.h / rows as f32;
        for i in 0..n {
            let j = i * (BARS - 1) / (n - 1);
            let v = self.bars.get(j).copied().unwrap_or(0.);
            let lit = (v * rows as f32).round() as usize;
            for y in 0..rows {
                let q = rect(b.x + step * i as f32, b.bottom() - ch * (y + 1) as f32, step - 2.5, ch - 2.);
                let top = y + 1 == lit;
                let col = if top { k.text } else if y < lit { k.accent } else { k.text.fade(if y == 0 { 0.4 } else { 0.07 }) };
                c.fill_rect(q, col);
            }
        }
    }
}

pub(crate) fn art_or_note(c: &mut Canvas, m: &Media, r: Rect, rad: f32, k: &Ink) {
    match &m.art {
        Some(a) => c.image_cover(a, r, rad, 1.),
        None => {
            c.fill_rrect(r, rad, Paint::vertical(r, k.accent.mix(Color::BLACK, 0.3), k.accent.mix(Color::BLACK, 0.65)));
            let s = r.w * 0.36;
            c.icon(Icon::EighthNotes, r.centered(s, s), 1.8, Color::white(0.85));
        }
    }
}
