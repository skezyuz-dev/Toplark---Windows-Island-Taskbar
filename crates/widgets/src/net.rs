use crate::util::*;
use crate::Tile;
use toplark_gfx::*;
use toplark_model::*;

/// "https://www.example.com/x" -> "www.example.com": how an address is recognised in `State::pings`.
fn host(s: &str) -> &str {
    let s = s.trim();
    let s = s.split_once("://").map_or(s, |x| x.1);
    s.split(['/', '?', '#']).next().unwrap_or(s)
}

impl Tile {
    /// The reading for this widget's address: outer `None` while none has come in.
    fn reading(&self, cx: &Cx) -> Option<Option<f32>> {
        let p = &cx.state.pings;
        let want = self.cfg.text.trim();
        p.iter().find(|x| x.0 == want).or_else(|| p.iter().find(|x| host(&x.0).eq_ignore_ascii_case(host(want)))).map(|x| x.1)
    }

    pub(crate) fn ping(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        if self.cfg.text.trim().is_empty() {
            // The ledge's copy has no address of its own, so it shows the first one measured.
            match cx.state.pings.first() {
                Some((h, ms)) => return ping_card(c, r, h, Some(*ms), cx, k),
                None => return empty(c, r, Icon::Activity, "No address yet", "Set one in Settings", k),
            }
        }
        ping_card(c, r, host(&self.cfg.text), self.reading(cx), cx, k);
    }

    pub(crate) fn site(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let h = host(&self.cfg.text);
        if h.is_empty() {
            return empty(c, r, Icon::Globe, "No website yet", "Set one in Settings", k);
        }
        let b = r.inset(pad(r));
        let (word, col, ms) = match self.reading(cx) {
            Some(Some(ms)) => ("Answering", cx.theme.good, format!("{ms:.0} ms")),
            Some(None) => ("Not answering", cx.theme.bad, String::new()),
            None => ("Checking", k.dim, String::new()),
        };
        // A coloured edge says it at a glance, the word says it for certain.
        c.fill_rect(rect(b.x, b.y, 4., b.h), col);
        let q = rect(b.x + 16., b.y, b.w - 16., b.h);
        let size = (r.h * 0.27).clamp(18., 30.);
        c.text_in(word, rect(q.x, q.center().y - size * 1.12, q.w, size * 1.3), &fit(word, display(size, k.text), q.w));
        let line = rect(q.x, q.center().y + size * 0.3, q.w, 18.);
        let w = c.text_mid(&ms, line, &ui(12.5, k.text).medium().right()).w;
        c.text_mid(h, rect(line.x, line.y, line.w - w - 10., line.h), &ui(12.5, k.dim));
    }
}

fn ping_card(c: &mut Canvas, r: Rect, h: &str, ms: Option<Option<f32>>, cx: &Cx, k: &Ink) {
    let b = r.inset(pad(r));
    let t = cx.theme;
    let (big, col) = match ms {
        Some(Some(v)) => (format!("{v:.0}"), if v < 90. { t.good } else if v < 180. { t.warn } else { t.bad }),
        Some(None) => ("No answer".into(), t.bad),
        None => ("...".into(), k.dim),
    };
    let unit = matches!(ms, Some(Some(_)));
    let size = (r.h * 0.36).clamp(24., 44.) * if unit { 1. } else { 0.7 };
    let base = b.y + size * 0.72;
    let w = on_line(c, &big, b.x, base, display(size, k.text));
    if unit {
        on_line(c, "ms", b.x + w + 5., base, label((size * 0.46).max(12.), k.dim));
    }
    c.text_in(h, rect(b.x + w + 40., b.y - 1., b.w - w - 40., 17.), &ui(12.5, k.dim).medium().right());
    // A ruler from 0 to 200 ms with a pin at the answer.
    let y = b.bottom() - 13.;
    for i in 0..=40 {
        let len = if i % 10 == 0 { 8. } else { 4. };
        c.fill_rect(rect(b.x + (b.w - 1.) * i as f32 / 40., y - len, 1., len), k.text.fade(if i % 10 == 0 { 0.5 } else { 0.24 }));
    }
    let st = ui(9.5, k.dim);
    c.text("0", b.x, y + 1., &st);
    c.text_in("100", rect(b.center().x - 20., y + 1., 40., 13.), &st.center());
    c.text_in("200 ms", rect(b.right() - 60., y + 1., 60., 13.), &st.right());
    if let Some(Some(v)) = ms {
        let x = b.x + b.w * (v / 200.).clamp(0., 1.);
        c.fill_rect(rect(b.x, y - 2., x - b.x, 2.), col);
        c.fill_rrect(rect((x - 1.5).min(b.right() - 3.), y - 11., 3., 12.), 1., col);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hosts() {
        assert_eq!(super::host(" https://www.example.com/a?b "), "www.example.com");
        assert_eq!(super::host("1.1.1.1"), "1.1.1.1");
        assert_eq!(super::host(""), "");
    }
}
