use crate::calc::format_number;
use crate::util::*;
use crate::{tile::Hit, Tile};
use toplark_gfx::*;
use toplark_model::*;

pub(crate) fn amount_style(c: Color) -> TextStyle {
    TextStyle::new(24., c).display()
}

/// "usd > eur", "USD/EUR" or "USD EUR" as two codes.
pub(crate) fn pair(s: &str) -> Option<(String, String)> {
    let mut it = s.split(|c: char| !c.is_ascii_alphabetic()).filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case("to"));
    let (a, b) = (it.next()?, it.next()?);
    (a.len() == 3 && b.len() == 3).then(|| (a.to_ascii_uppercase(), b.to_ascii_uppercase()))
}
/// Rate from one to the other, using the opposite pair when that is the one we have.
pub(crate) fn rate(rates: &[(String, f64)], a: &str, b: &str) -> Option<f64> {
    let get = |k: String| rates.iter().find(|r| r.0.eq_ignore_ascii_case(&k)).map(|r| r.1).filter(|v| *v > 0. && v.is_finite());
    if a == b {
        return Some(1.);
    }
    get(format!("{a}>{b}")).or_else(|| get(format!("{b}>{a}")).map(|v| 1. / v))
}
fn money(v: f64) -> String {
    if v.abs() >= 1000. || v == 0. {
        let s = format!("{v:.0}");
        let digits = s.trim_start_matches('-').len();
        let mut out = String::new();
        for (i, ch) in s.trim_start_matches('-').chars().enumerate() {
            if i > 0 && (digits - i) % 3 == 0 {
                out.push(',');
            }
            out.push(ch);
        }
        if v < 0. { format!("-{out}") } else { out }
    } else if v.abs() >= 0.1 {
        format!("{v:.2}")
    } else {
        format_number((v * 1e6).round() / 1e6)
    }
}

impl Tile {
    pub(crate) fn currency(&mut self, c: &mut Canvas, r: Rect, cx: &Cx, k: &Ink) {
        let Some((a, b)) = pair(&self.cfg.text) else {
            return empty(c, r, Icon::Banknote, "Which currencies?", "Set them in Settings, such as USD>EUR", k);
        };
        let (a, b_code) = if self.swapped { (b, a) } else { (a, b) };
        let Some(rate) = rate(&cx.state.rates, &a, &b_code) else {
            return empty(c, r, Icon::Banknote, &format!("{a} to {b_code}"), "Waiting for today's rate", k);
        };
        let b = r.inset(pad(r));
        let area = if r.h > 130. { heading(c, b, "Exchange", "", k) } else { b };
        // Two columns with the arrow between them; the left figure can be typed over.
        let bs = 22.;
        let w = (area.w - bs - 20.) / 2.;
        let mid = area.y + area.h.min(80.) / 2.;
        let (left, right) = (rect(area.x, mid - 27., w, 54.), rect(area.right() - w, mid - 27., w, 54.));
        let amount = crate::evaluate(&self.field.text).unwrap_or(0.);
        for (q, code) in [(left, &a), (right, &b_code)] {
            c.text_in(code, rect(q.x, q.y, q.w, 16.), &ui(11.5, k.dim).medium().spacing(0.06));
            c.fill_rect(rect(q.x, q.bottom() - 2., q.w, 1.), k.text.fade(0.24));
        }
        let f = rect(left.x, left.y + 17., w, 33.);
        let hot = if self.field.focused { 1. } else { self.hover.value(&Hit::Field) * 0.5 };
        c.fill_rect(rect(left.x, left.bottom() - 2.5, w, 2.), k.accent.fade(hot));
        let blink = self.blink();
        self.field.draw(c, f, &amount_style(k.text), cx.theme, k.accent, blink);
        self.field_rect = f;
        let v = money(amount * rate);
        c.text_mid(&v, rect(right.x, f.y, w, f.h), &fit(&v, amount_style(k.accent), w));
        self.hits.add(left, Hit::Field);
        let swap = rect(area.center().x - bs / 2., mid - bs / 2., bs, bs);
        round_button(c, swap, Icon::Repeat, 12., k, self.hover.value(&Hit::Swap));
        self.hits.add(swap, Hit::Swap);
        if r.h > 130. {
            let s = format!("1 {a} is {} {b_code}", format_number((rate * 1e4).round() / 1e4));
            c.text_mid(&s, rect(area.x, mid + 34., area.w, 16.), &ui(12., k.dim));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pairs_and_rates() {
        assert_eq!(pair("usd to eur"), Some(("USD".into(), "EUR".into())));
        assert_eq!(pair("GBP>JPY"), Some(("GBP".into(), "JPY".into())));
        assert_eq!(pair("dollars"), None);
        let r = vec![("USD>EUR".to_string(), 0.8)];
        assert_eq!(rate(&r, "USD", "EUR"), Some(0.8));
        assert_eq!(rate(&r, "EUR", "USD"), Some(1.25));
        assert_eq!(rate(&r, "EUR", "GBP"), None);
        assert_eq!((money(1234567.), money(0.92), money(-1500.)), ("1,234,567".into(), "0.92".into(), "-1,500".into()));
    }
}
