use crate::util::*;
use crate::{tile::Hit, Tile};
use toplark_gfx::*;
use toplark_model::*;

/// Works out sums with + − × ÷ ^ %, brackets and decimals; `None` when they make no sense.
///
/// `%` after + or − takes a share of the left side, as pocket calculators do: 200 + 10% = 220.
pub fn evaluate(s: &str) -> Option<f64> {
    let t: Vec<char> = s.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    // Long enough for any sum, short enough that nesting cannot exhaust the stack.
    if t.len() > 512 {
        return None;
    }
    let mut p = Parser { t: &t, i: 0 };
    let v = p.sum()?;
    (p.i == t.len() && v.is_finite()).then_some(v)
}
struct Parser<'a> {
    t: &'a [char],
    i: usize,
}
impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.t.get(self.i).copied()
    }
    fn sum(&mut self) -> Option<f64> {
        let mut a = self.product()?.0;
        while let Some(op @ ('+' | '-' | '−')) = self.peek() {
            self.i += 1;
            let (b, share) = self.product()?;
            let b = if share { a * b } else { b };
            a = if op == '+' { a + b } else { a - b };
        }
        Some(a)
    }
    /// Value, and whether it was a lone percentage.
    fn product(&mut self) -> Option<(f64, bool)> {
        let (mut a, mut share) = self.power()?;
        while let Some(op @ ('*' | '×' | '/' | '÷')) = self.peek() {
            self.i += 1;
            let b = self.power()?.0;
            a = if matches!(op, '*' | '×') { a * b } else { a / b };
            share = false;
        }
        Some((a, share))
    }
    fn power(&mut self) -> Option<(f64, bool)> {
        if matches!(self.peek(), Some('-' | '−')) {
            self.i += 1;
            let (v, s) = self.power()?;
            return Some((-v, s));
        }
        let (a, share) = self.atom()?;
        if self.peek() == Some('^') {
            self.i += 1;
            return Some((a.powf(self.power()?.0), false));
        }
        Some((a, share))
    }
    fn atom(&mut self) -> Option<(f64, bool)> {
        let mut v = if self.peek()? == '(' {
            self.i += 1;
            let v = self.sum()?;
            // A bracket still open at the end is closed for you.
            match self.peek() {
                Some(')') => self.i += 1,
                None => {}
                _ => return None,
            }
            v
        } else {
            let from = self.i;
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                self.i += 1;
            }
            self.t[from..self.i].iter().collect::<String>().parse().ok()?
        };
        let mut share = false;
        while self.peek() == Some('%') {
            self.i += 1;
            v /= 100.;
            share = true;
        }
        Some((v, share))
    }
}

/// Up to ten significant digits, without trailing zeros.
pub fn format_number(v: f64) -> String {
    let a = v.abs();
    if a != 0. && !(1e-6..1e12).contains(&a) {
        let s = format!("{v:.5e}");
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
        return format!("{m}e{e}");
    }
    let digits = 10 - (a.max(1.).log10().floor() as i32 + 1);
    let s = format!("{v:.*}", digits.clamp(0, 9) as usize);
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" { "0".into() } else { s }
}

/// What the keypad and keyboard edit.
#[derive(Default)]
pub(crate) struct Calc {
    pub expr: String,
    /// The last "=" result is showing; a digit starts afresh, an operator carries on from it.
    done: bool,
    pub last: String,
    pub focused: bool,
}
const OPS: &[char] = &['+', '−', '×', '÷', '^'];

impl Calc {
    /// Keys: digits, operators, `C` clear, `<` delete one, `=`.
    pub fn press(&mut self, k: char) {
        let k = match k {
            '*' | 'x' => '×',
            '/' | ':' => '÷',
            '-' => '−',
            ',' => '.',
            k => k,
        };
        match k {
            'C' => {
                self.expr.clear();
                self.last.clear();
                self.done = false;
            }
            '<' => {
                if self.done {
                    self.expr.clear();
                    self.done = false;
                }
                self.expr.pop();
            }
            '=' => {
                if let Some(v) = evaluate(&self.expr).filter(|_| !self.expr.is_empty()) {
                    self.last = format!("{} =", self.expr);
                    self.expr = format_number(v).replace('-', "−");
                    self.done = true;
                }
            }
            k if OPS.contains(&k) => {
                self.done = false;
                let end = self.expr.chars().next_back();
                match end {
                    // Nothing to work on yet; only a minus sign makes sense.
                    None if k != '−' => return,
                    Some('(') if k != '−' => return,
                    // A second operator replaces the first, except a sign after × or ÷.
                    Some(e) if OPS.contains(&e) && !(k == '−' && matches!(e, '×' | '÷' | '^')) => {
                        self.expr.pop();
                    }
                    _ => {}
                }
                self.expr.push(k);
            }
            '0'..='9' | '.' | '(' | ')' | '%' => {
                if self.done && k != '%' {
                    self.expr.clear();
                    self.last.clear();
                }
                self.done = false;
                if k == '.' {
                    let run = self.expr.rsplit(|c: char| !c.is_ascii_digit() && c != '.').next().unwrap_or("");
                    if run.contains('.') {
                        return;
                    }
                    if run.is_empty() {
                        self.expr.push('0');
                    }
                }
                if self.expr.len() < 120 {
                    self.expr.push(k);
                }
            }
            _ => {}
        }
    }
    /// Keyboard input. `Some("")` asks to leave, `Some(text)` to copy it.
    pub fn typed(&mut self, e: &Event) -> Option<String> {
        match e {
            Event::Text(t) => t.chars().filter(|c| c.is_ascii_digit() || "+-*/^.,()%=".contains(*c)).for_each(|c| self.press(c)),
            Event::Key(Key::Enter, _) => self.press('='),
            Event::Key(Key::Backspace, _) => self.press('<'),
            Event::Key(Key::Delete, _) => self.press('C'),
            Event::Key(Key::Escape, _) if self.expr.is_empty() => return Some(String::new()),
            Event::Key(Key::Escape, _) => self.press('C'),
            Event::Shortcut('c', m) if m.ctrl => return Some(self.result()).filter(|s| !s.is_empty()),
            _ => {}
        }
        None
    }
    fn result(&self) -> String {
        evaluate(&self.expr).map_or_else(String::new, format_number)
    }
    /// Small line and large line.
    fn lines(&self) -> (String, String) {
        if self.done || self.expr.is_empty() {
            return (self.last.clone(), if self.expr.is_empty() { "0".into() } else { self.expr.clone() });
        }
        let has_op = self.expr.chars().skip(1).any(|c| OPS.contains(&c) || c == '%');
        let preview = if has_op { self.result().replace('-', "−") } else { String::new() };
        (preview, self.expr.clone())
    }
}

impl Tile {
    pub(crate) fn calculator(&mut self, c: &mut Canvas, r: Rect, _cx: &Cx, k: &Ink) {
        let wide = r.h < 150.;
        let p = if wide { 8. } else { 14. };
        let b = r.inset(p);
        let (small, big) = self.calc.lines();
        const TALL: [&[char]; 5] = [&['C', '(', ')', '÷'], &['7', '8', '9', '×'], &['4', '5', '6', '−'], &['1', '2', '3', '+'], &['0', '.', '<', '=']];
        const WIDE: [&[char]; 3] = [&['7', '8', '9', '÷', '(', ')', 'C'], &['4', '5', '6', '×', '%', '^', '<'], &['1', '2', '3', '−', '0', '.', '=']];
        let (keys, head): (&[&[char]], f32) = if wide { (&WIDE, (b.h * 0.28).max(17.)) } else { (&TALL, b.h * 0.22) };
        let screen = rect(b.x + 4., b.y, b.w - 8., head);
        // Long sums show their end, where you are typing.
        let tail = |s: &str, st: &TextStyle, w: f32| {
            let mut s = s.to_string();
            while measure(&s, st) > w && s.chars().count() > 1 {
                s.remove(0);
            }
            s
        };
        if wide {
            let st = ui(head * 0.78, k.text).semibold().right();
            c.text_mid(&tail(&big, &st, screen.w * 0.7), screen, &st);
            c.text_mid(&small, rect(screen.x, screen.y, screen.w * 0.4, screen.h), &ui(11.5, k.dim));
        } else {
            let st = fit(&big, display(head * 0.62, k.text).right(), screen.w * 2.2);
            let st = if st.size < head * 0.3 { st.size(head * 0.3) } else { st };
            c.text_mid(&small, rect(screen.x, screen.y, screen.w, head * 0.34), &ui(12.5, k.dim).right());
            c.text_mid(&tail(&big, &st, screen.w), rect(screen.x, screen.y + head * 0.32, screen.w, head * 0.62), &st);
        }
        let gap = if wide { 4. } else { 6. };
        let top = b.y + head + gap;
        let kh = (b.bottom() - top - gap * (keys.len() - 1) as f32) / keys.len() as f32;
        for (j, row) in keys.iter().enumerate() {
            let kw = (b.w - gap * (row.len() - 1) as f32) / row.len() as f32;
            for (i, key) in row.iter().enumerate() {
                let q = rect(b.x + i as f32 * (kw + gap), top + j as f32 * (kh + gap), kw, kh);
                let hv = self.hover.value(&Hit::CalcKey(*key));
                let op = "÷×−+=".contains(*key);
                let quiet = "C()%^<".contains(*key);
                // Printed keys: hairline boxes, with the sums in the accent and = filled in.
                let soft = c.soft();
                let rad = if soft { (kh * 0.32).min(12.) } else { (kh * 0.2).min(5.) };
                let fg = match (key, op) {
                    ('=', _) => {
                        c.fill_rrect(q, rad, k.accent.fade(lerp(0.9, 1., hv)));
                        on(k.accent)
                    }
                    _ => {
                        if soft {
                            c.fill_rrect(q, rad, k.text.fade(lerp(if quiet { 0.05 } else { 0.11 }, 0.2, hv)));
                        } else {
                            c.fill_rrect(q, rad, k.text.fade(0.13 * hv));
                            c.stroke_rrect(q, rad, 1., k.text.fade(if quiet { 0.12 } else { 0.24 }));
                        }
                        if op { k.accent } else if quiet { k.dim } else { k.text }
                    }
                };
                let size = (kh * 0.42).clamp(10., 20.);
                if *key == '<' {
                    c.icon(Icon::ArrowLeft, q.centered(size, size), 2., fg);
                } else {
                    c.text_mid(&key.to_string(), q, &if key.is_ascii_digit() { display(size * 1.08, fg) } else { ui(size, fg).medium() }.center());
                }
                self.hits.add(q.inset(-gap / 2.), Hit::CalcKey(*key));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ev(s: &str) -> String {
        evaluate(s).map_or("-".into(), format_number)
    }
    #[test]
    fn sums() {
        for (s, want) in [
            ("1+2×3", "7"),
            ("(1+2)*3", "9"),
            ("0.1+0.2", "0.3"),
            ("2^3^2", "512"),
            ("-2^2", "-4"),
            ("8÷4÷2", "1"),
            ("200+10%", "220"),
            ("200-10%", "180"),
            ("50%×80", "40"),
            ("3×−2", "-6"),
            ("(2+3", "5"),
            ("10/3", "3.333333333"),
            ("1/0", "-"),
            ("2+", "-"),
            ("", "-"),
            ("1.2.3", "-"),
            ("999999999999*10", "1e13"),
        ] {
            assert_eq!(ev(s), want, "{s}");
        }
        assert!(evaluate(&"(".repeat(5000)).is_none());
    }
    #[test]
    fn keypad() {
        let run = |keys: &str| {
            let mut c = Calc::default();
            keys.chars().for_each(|k| c.press(k));
            c.expr
        };
        assert_eq!(run("12+30="), "42");
        assert_eq!(run("12+30=+1="), "43");
        assert_eq!(run("12+30=7"), "7");
        assert_eq!(run("5++×2="), "10");
        assert_eq!(run("1..5"), "1.5");
        assert_eq!(run(".5+1<<"), "0.5");
        assert_eq!(run("+9C"), "");
        assert_eq!(run("3-5="), "−2");
        assert_eq!(run("3-5=×2="), "−4");
    }
}
