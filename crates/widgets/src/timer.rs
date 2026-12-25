use crate::util::*;
use crate::{tile::Hit, Tile};
use toplark_gfx::*;
use toplark_model::*;

impl Tile {
    pub(crate) fn focus(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let t = &cx.state.timer;
        let full = (if t.on_break { t.break_min } else { t.focus_min }).max(1) * 60;
        let done = 1. - (t.left as f32 / full as f32).clamp(0., 1.);
        let time = toplark_ui::fmt::clock_secs(t.left as f64);
        let title = if t.on_break { "Break" } else { "Focus" };
        let col = if t.on_break { cx.theme.good } else { k.accent };
        let sub = match t.done_today {
            0 => "None done today".into(),
            n => format!("{n} done today"),
        };
        let icon = if t.running { Icon::Pause } else { Icon::Play };
        let toggle = self.hover.value(&Hit::TimerToggle);
        let btn = |tile: &mut Tile, c: &mut Canvas, q: Rect, i: Icon, h: Hit| {
            round_button(c, q, i, q.w * 0.5, k, tile.hover.value(&h));
            tile.hits.add(q.inset(-2.), h);
        };
        let b = r.inset(pad(r));
        let col = if t.running { col } else { col.fade(0.55) };
        if r.h > 150. {
            let area = heading(c, b, title, &sub, k);
            let d = (area.h - 40.).min(area.w - 30.);
            let o = pt(r.center().x, area.y + d / 2. - 2.);
            c.ring(o, d / 2. - 6., 11., done, k.text.fade(0.2), col);
            let big = d * 0.27;
            let w = measure(&time, &display(big, k.text));
            on_line(c, &time, o.x - w / 2., o.y + big * 0.32, display(big, k.text));
            let y = b.bottom() - 28.;
            btn(self, c, rect(b.x, y, 28., 28.), Icon::Minus, Hit::TimerLess);
            let play = rect(b.x + 36., y, b.w - 72., 28.);
            c.fill_rrect(play, if c.soft() { play.h / 2. } else { 6. }, k.accent.fade(lerp(0.88, 1., toggle)));
            c.icon_solid(icon, play.centered(13., 13.), on(k.accent));
            self.hits.add(play, Hit::TimerToggle);
            btn(self, c, rect(b.right() - 28., y, 28., 28.), Icon::Plus, Hit::TimerMore);
            return;
        }
        // Time and words at the left, keys at the right, and the session as cells along the foot.
        let bs = 24.;
        let foot = 6.;
        let mid = b.y + (b.h - foot - 8.) / 2.;
        let play = rect(b.right() - 34., mid - 17., 34., 34.);
        c.fill_rrect(play, if c.soft() { play.h / 2. } else { 6. }, k.accent.fade(lerp(0.88, 1., toggle)));
        c.icon_solid(icon, play.centered(14., 14.), on(k.accent));
        self.hits.add(play, Hit::TimerToggle);
        let more = rect(play.x - bs - 6., mid - bs / 2., bs, bs);
        let less = more.offset(-bs - 4., 0.);
        btn(self, c, more, Icon::Plus, Hit::TimerMore);
        btn(self, c, less, Icon::Minus, Hit::TimerLess);
        let mut w = less.x - b.x - 6.;
        if !t.running && done > 0. && w > 100. {
            w -= bs + 4.;
            btn(self, c, less.offset(-bs - 4., 0.), Icon::RotateCcw, Hit::TimerReset);
        }
        let big = ((b.h - foot) * 0.52).clamp(20., 36.);
        c.text_in(&time, rect(b.x, mid - big * 0.98, w, big * 1.3), &fit(&time, display(big, k.text), w));
        let words = if t.done_today > 0 { format!("{title}, {} done", t.done_today) } else { title.into() };
        c.text_in(&words, rect(b.x, mid + big * 0.3, w, 16.), &fit(&words, ui(12., k.dim).medium(), w));
        // One cell for every minute of the session, while they stay wide enough to see.
        let n = (full / 60) as usize;
        cells(c, rect(b.x, b.bottom() - foot, b.w, foot), if b.w / n as f32 > 3. { n } else { 40 }, done, k.text.fade(0.16), col);
    }
}
