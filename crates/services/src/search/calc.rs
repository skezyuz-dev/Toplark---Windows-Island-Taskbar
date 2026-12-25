//! Sums typed into search: `12*(3+4)`, `15% of 80`, `200 + 10%`, `sqrt(2)`, `2pi`, `0xff`.

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok<'a> {
    Num(f64),
    Word(&'a str),
    Op(char),
}

/// Only letters, digits and operators that make a sum; `None` for anything that is just words, a
/// lone number or a date.
pub fn eval(s: &str) -> Option<f64> {
    if s.len() > 300 || is_date(s) {
        return None;
    }
    let toks = lex(s)?;
    let sum = toks.iter().enumerate().any(|(i, t)| matches!(t, Tok::Op(c) if *c != '(' && *c != ')') && (i > 0 || toks.len() > 2));
    let call = toks.windows(2).any(|w| matches!(w, [Tok::Word(_), Tok::Op('(')]));
    // "2pi" has no sign in it, yet nobody types it for anything else.
    let constant = toks.windows(2).any(|w| matches!(w, [Tok::Num(_), Tok::Word(c)] if c.eq_ignore_ascii_case("pi") || c.eq_ignore_ascii_case("tau")));
    if !(sum || call || constant) {
        return None;
    }
    let mut p = Parser { t: &toks, i: 0, depth: 0 };
    let v = p.sum()?;
    (p.i == toks.len() && v.is_finite()).then_some(v)
}

fn is_date(s: &str) -> bool {
    let p: Vec<&str> = s.trim().split(['-', '/', '.']).collect();
    p.len() == 3 && p.iter().all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit())) && (p[0].len() == 4 || p[2].len() == 4)
}

fn lex(s: &str) -> Option<Vec<Tok<'_>>> {
    let mut out: Vec<Tok> = vec![];
    // Bracket kinds: true where a comma separates arguments.
    let mut calls: Vec<bool> = vec![];
    let mut i = 0;
    while let Some(c) = s[i..].chars().next() {
        let rest = &s[i..];
        if c.is_whitespace() {
            i += c.len_utf8();
        } else if c.is_ascii_digit() || (c == '.' && rest[1..].starts_with(|d: char| d.is_ascii_digit())) {
            let (v, n) = number(rest, calls.last() == Some(&true))?;
            out.push(Tok::Num(v));
            i += n;
        } else if c.is_alphabetic() {
            let n = rest.find(|c: char| !c.is_alphabetic()).unwrap_or(rest.len());
            let n = if rest.starts_with("log2") { 4 } else { n };
            let operand = matches!(out.last(), Some(Tok::Num(_) | Tok::Op(')')));
            // "3x4" and "3 x 4" are products.
            if operand && matches!(&rest[..n], "x" | "X") {
                out.push(Tok::Op('*'));
            } else {
                out.push(Tok::Word(&rest[..n]));
            }
            i += n;
        } else {
            let c2 = match c {
                '×' | '·' | '∙' => '*',
                '÷' | ':' => '/',
                '−' | '–' => '-',
                '√' => {
                    out.push(Tok::Word("sqrt"));
                    i += c.len_utf8();
                    continue;
                }
                'π' => 'π',
                '+' | '-' | '*' | '/' | '^' | '%' | '(' | ')' | '!' | ',' | ';' | '°' => c,
                _ => return None,
            };
            if c == '*' && rest.starts_with("**") {
                out.push(Tok::Op('^'));
                i += 2;
                continue;
            }
            match c2 {
                '(' => calls.push(matches!(out.last(), Some(Tok::Word(_)))),
                ')' => drop(calls.pop()),
                _ => {}
            }
            out.push(Tok::Op(c2));
            i += c.len_utf8();
        }
    }
    Some(out)
}

/// Reads one number and how many bytes it took. "1,234" is a thousand, "1,5" is one and a half.
fn number(s: &str, in_call: bool) -> Option<(f64, usize)> {
    let b = s.as_bytes();
    for (p, radix) in [("0x", 16), ("0b", 2)] {
        if s.len() > 2 && s.is_char_boundary(2) && s[..2].eq_ignore_ascii_case(p) {
            let n = s[2..].find(|c: char| !c.is_digit(radix)).unwrap_or(s.len() - 2);
            if n > 0 {
                return Some((u64::from_str_radix(&s[2..2 + n], radix).ok()? as f64, n + 2));
            }
        }
    }
    let mut text = String::new();
    let (mut i, mut point) = (0, false);
    while i < b.len() {
        match b[i] {
            d @ b'0'..=b'9' => text.push(d as char),
            b'.' if !point => {
                point = true;
                text.push('.');
            }
            b',' if !in_call && !point => {
                let run = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
                match run {
                    0 => break,
                    3 if text.len() <= 3 || text.len() % 3 == 0 || i > 3 => {}
                    _ => {
                        point = true;
                        text.push('.');
                    }
                }
            }
            b'e' | b'E' => {
                let sign = matches!(b.get(i + 1), Some(b'+' | b'-')) as usize;
                let digits = b.get(i + 1 + sign..).map_or(0, |r| r.iter().take_while(|c| c.is_ascii_digit()).count());
                if digits == 0 || digits > 3 {
                    break;
                }
                text.push_str(&s[i..i + 1 + sign + digits]);
                i += 1 + sign + digits;
                break;
            }
            _ => break,
        }
        i += 1;
    }
    Some((text.parse().ok()?, i))
}

struct Parser<'a> {
    t: &'a [Tok<'a>],
    i: usize,
    depth: u32,
}
/// A value, and whether it was written as a percentage.
type Part = (f64, bool);

impl Parser<'_> {
    fn op(&mut self, c: char) -> bool {
        let hit = self.t.get(self.i) == Some(&Tok::Op(c));
        self.i += hit as usize;
        hit
    }
    fn sum(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 60 {
            return None;
        }
        let mut v = self.product()?.0;
        loop {
            let sign = if self.op('+') {
                1.
            } else if self.op('-') {
                -1.
            } else {
                break;
            };
            let (b, percent) = self.product()?;
            // As on a pocket calculator: 200 + 10% = 220.
            v += sign * if percent { v * b } else { b };
        }
        self.depth -= 1;
        Some(v)
    }
    fn product(&mut self) -> Option<Part> {
        let (mut v, mut percent) = self.sign()?;
        loop {
            if self.op('*') {
                v *= self.sign()?.0;
            } else if self.op('/') {
                v /= self.sign()?.0;
            } else if self.t.get(self.i) == Some(&Tok::Op('%')) {
                self.i += 1;
                v %= self.sign()?.0;
            } else if percent && self.t.get(self.i) == Some(&Tok::Word("of")) {
                self.i += 1;
                v *= self.sign()?.0;
            } else if self.operand_next() {
                // 2pi, 2(3+4)
                v *= self.power()?.0;
            } else {
                return Some((v, percent));
            }
            percent = false;
        }
    }
    fn operand_next(&self) -> bool {
        match self.t.get(self.i) {
            Some(Tok::Op('(' | 'π')) => true,
            Some(Tok::Word(w)) => *w != "of" && *w != "mod",
            _ => false,
        }
    }
    fn sign(&mut self) -> Option<Part> {
        self.depth += 1;
        if self.depth > 60 {
            return None;
        }
        let r = if self.op('-') {
            self.sign().map(|(v, p)| (-v, p))
        } else if self.op('+') {
            self.sign()
        } else {
            self.power()
        };
        self.depth -= 1;
        r
    }
    fn power(&mut self) -> Option<Part> {
        let mut v = self.atom()?;
        let mut percent = false;
        loop {
            if self.op('!') {
                if v < 0. || v.fract() != 0. || v > 170. {
                    return None;
                }
                v = (1..=v as u32).map(f64::from).product();
            } else if self.op('°') {
                v = v.to_radians();
            } else if self.t.get(self.i) == Some(&Tok::Op('%')) && !self.modulo() {
                self.i += 1;
                v /= 100.;
                percent = true;
            } else {
                break;
            }
        }
        if self.op('^') {
            v = v.powf(self.sign()?.0);
        }
        Some((v, percent))
    }
    /// `10 % 3` divides, `10%` is a tenth.
    fn modulo(&self) -> bool {
        match self.t.get(self.i + 1) {
            Some(Tok::Num(_) | Tok::Op('(' | 'π')) => true,
            Some(Tok::Word(w)) => *w != "of",
            _ => false,
        }
    }
    fn atom(&mut self) -> Option<f64> {
        let t = *self.t.get(self.i)?;
        self.i += 1;
        match t {
            Tok::Num(n) => Some(n),
            Tok::Op('π') => Some(std::f64::consts::PI),
            Tok::Op('(') => {
                let v = self.sum()?;
                self.op(')').then_some(v)
            }
            Tok::Word(w) => {
                let w = w.to_lowercase();
                match w.as_str() {
                    "pi" => return Some(std::f64::consts::PI),
                    "e" => return Some(std::f64::consts::E),
                    "tau" => return Some(std::f64::consts::TAU),
                    _ => {}
                }
                let mut args = vec![];
                if self.op('(') {
                    loop {
                        args.push(self.sum()?);
                        if self.op(')') {
                            break;
                        }
                        if !(self.op(',') || self.op(';')) {
                            return None;
                        }
                    }
                } else if w == "sqrt" {
                    // √2
                    args.push(self.power()?.0);
                }
                call(&w, &args)
            }
            Tok::Op(_) => None,
        }
    }
}
fn call(f: &str, a: &[f64]) -> Option<f64> {
    Some(match (f, a) {
        ("sqrt", [x]) => x.sqrt(),
        ("cbrt", [x]) => x.cbrt(),
        ("abs", [x]) => x.abs(),
        ("round", [x]) => x.round(),
        ("round", [x, n]) => {
            let k = 10f64.powi(n.clamp(-12., 12.) as i32);
            (x * k).round() / k
        }
        ("floor", [x]) => x.floor(),
        ("ceil", [x]) => x.ceil(),
        ("sin", [x]) => x.sin(),
        ("cos", [x]) => x.cos(),
        ("tan", [x]) => x.tan(),
        ("asin", [x]) => x.asin(),
        ("acos", [x]) => x.acos(),
        ("atan", [x]) => x.atan(),
        ("ln", [x]) => x.ln(),
        ("log", [x]) => x.log10(),
        ("log", [x, b]) => x.log(*b),
        ("log2", [x]) => x.log2(),
        ("exp", [x]) => x.exp(),
        ("pow", [x, y]) => x.powf(*y),
        ("mod", [x, y]) => x.rem_euclid(*y),
        ("min", [_, ..]) => a.iter().copied().fold(f64::INFINITY, f64::min),
        ("max", [_, ..]) => a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ("avg", [_, ..]) => a.iter().sum::<f64>() / a.len() as f64,
        ("sum", [_, ..]) => a.iter().sum(),
        _ => return None,
    })
}

/// Rounded to 12 digits, which hides 0.1 + 0.2 = 0.30000000000000004.
pub fn plain(v: f64) -> String {
    if v == 0. {
        return "0".into();
    }
    let mag = v.abs().log10().floor() as i32;
    if !(-7..15).contains(&mag) {
        let s = format!("{v:.8e}");
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
        return format!("{m}e{e}");
    }
    let s = format!("{v:.*}", (11 - mag).clamp(0, 18) as usize);
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { s.into() }
}
/// The same with thousands separators, for reading.
pub fn grouped(v: f64) -> String {
    let s = plain(v);
    if s.contains('e') {
        return s;
    }
    let (sign, s) = s.strip_prefix('-').map_or(("", s.as_str()), |r| ("-", r));
    let (int, frac) = s.split_once('.').map_or((s, None), |(a, b)| (a, Some(b)));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{sign}{out}{}", frac.map(|f| format!(".{f}")).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[track_caller]
    fn is(s: &str, want: &str) {
        assert_eq!(eval(s).map(plain).as_deref(), Some(want), "{s}");
    }
    #[test]
    fn arithmetic() {
        is("1+2*3", "7");
        is("(1+2)*3", "9");
        is("2^3^2", "512");
        is("-2^2", "-4");
        is("2^-1", "0.5");
        is("0.1+0.2", "0.3");
        is("7/2", "3.5");
        is("10 % 3", "1");
        is("3 x 4", "12");
        is("3x4", "12");
        is("12 × 3 ÷ 4 − 1", "8");
        is("1,234 + 1", "1235");
        is("1,5 * 2", "3");
        is("5!", "120");
        is("2**10", "1024");
        is("0xff + 1", "256");
        is("1e3 + 1", "1001");
        is("1/3", "0.333333333333");
        is("9999999999999999*10", "1e17");
    }
    #[test]
    fn percent() {
        is("15% of 80", "12");
        is("200 + 10%", "220");
        is("200 - 10%", "180");
        is("50 * 10%", "5");
        is("(100+100) + 5% ", "210");
    }
    #[test]
    fn functions() {
        is("sqrt(16)", "4");
        is("√16 + 1", "5");
        is("max(1, 5,3)", "5");
        is("round(3.14159, 2)", "3.14");
        is("2pi", "6.28318530718");
        is("2(3+4)", "14");
        is("sin(30°)", "0.5");
        is("log(1000)", "3");
        is("log2(8)", "3");
    }
    #[test]
    fn not_a_sum() {
        for s in ["", "42", "pi", "word", "c++", "7-zip", "2026-12-22", "22/12/2026", "1/0", "(", "1+", ")(", "1 2", "a*b", "foo(2)", "200!", "-5", "%", "1..2+", "3d paint", "é+1", "sqrt()", "0x"] {
            assert_eq!(eval(s), None, "{s}");
        }
        let deep = "(".repeat(140) + "1" + &")".repeat(140) + "+1";
        assert_eq!(eval(&deep), None);
        assert_eq!(eval(&("-".repeat(250) + "1")), None);
    }
    #[test]
    fn reading_and_copying() {
        assert_eq!((grouped(-1234567.25), plain(-1234567.25)), ("-1,234,567.25".into(), "-1234567.25".into()));
        assert_eq!(grouped(123.), "123");
        assert_eq!(plain(1e-9), "1e-9");
    }
}
