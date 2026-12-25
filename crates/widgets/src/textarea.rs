use toplark_gfx::*;
use toplark_model::{Event, Key, Theme};
use toplark_ui::FieldResult;

/// Multi-line plain text editor: wrapping, selection, arrows, clipboard shortcuts.
#[derive(Default)]
pub struct TextArea {
    pub text: String,
    pub placeholder: String,
    pub focused: bool,
    caret: usize,
    anchor: usize,
    /// Column kept while moving up and down.
    goal: Option<f32>,
    lines: Vec<std::ops::Range<usize>>,
    laid: Option<(String, u32, u32)>,
    rect: Rect,
    style: Option<TextStyle>,
    scroll: f32,
    follow: bool,
}

impl TextArea {
    pub fn new(placeholder: &str) -> Self {
        TextArea { placeholder: placeholder.into(), ..Default::default() }
    }
    pub fn set(&mut self, s: &str) {
        if s != self.text {
            self.text = s.replace("\r\n", "\n").replace('\t', "    ");
        }
        self.caret = self.text.len();
        self.anchor = self.caret;
    }
    fn sel(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }
    fn insert(&mut self, s: &str) {
        let r = self.sel();
        self.text.replace_range(r.clone(), s);
        self.caret = r.start + s.len();
        self.anchor = self.caret;
    }
    fn prev(&self, i: usize) -> usize {
        self.text[..i].char_indices().next_back().map_or(0, |(i, _)| i)
    }
    fn next(&self, i: usize) -> usize {
        self.text[i..].chars().next().map_or(i, |c| i + c.len_utf8())
    }
    fn word(&self, i: usize, back: bool) -> usize {
        if back {
            let s = self.text[..i].trim_end();
            s.rfind(char::is_whitespace).map_or(0, |p| self.next(p))
        } else {
            let s = &self.text[i..];
            let skip = s.len() - s.trim_start().len();
            s[skip..].find(char::is_whitespace).map_or(self.text.len(), |p| i + skip + p)
        }
    }

    /// Greedy word wrap; remembered until the text, width or size changes.
    fn layout(&mut self, w: f32, st: &TextStyle) {
        let key = (self.text.clone(), w.to_bits(), st.size.to_bits());
        if self.laid.as_ref() == Some(&key) {
            return;
        }
        self.lines.clear();
        let mut base = 0;
        for para in self.text.split('\n') {
            let mut from = 0;
            let mut end = 0;
            for word in para.split_inclusive(' ') {
                let to = end + word.len();
                if measure(para[from..to].trim_end(), st) > w {
                    if end > from {
                        self.lines.push(base + from..base + end);
                        from = end;
                    }
                    // A single word wider than the box is cut where it must be.
                    while measure(para[from..to].trim_end(), st) > w {
                        let s = &para[from..to];
                        let (mut lo, mut hi) = (1, s.chars().count());
                        while lo < hi {
                            let mid = (lo + hi).div_ceil(2);
                            let cut = s.char_indices().nth(mid).map_or(s.len(), |c| c.0);
                            if measure(&s[..cut], st) <= w { lo = mid } else { hi = mid - 1 }
                        }
                        let cut = s.char_indices().nth(lo).map_or(s.len(), |c| c.0);
                        if cut == s.len() {
                            break;
                        }
                        self.lines.push(base + from..base + from + cut);
                        from += cut;
                    }
                }
                end = to;
            }
            self.lines.push(base + from..base + para.len());
            base += para.len() + 1;
        }
        self.laid = Some(key);
    }
    fn line_of(&self, i: usize) -> usize {
        self.lines.iter().rposition(|l| l.start <= i).unwrap_or(0)
    }
    fn x_of(&self, i: usize, line: usize) -> f32 {
        let (Some(l), Some(st)) = (self.lines.get(line), &self.style) else { return 0. };
        measure(&self.text[l.start..i.clamp(l.start, l.end)], st)
    }
    fn index_at(&self, line: usize, x: f32) -> usize {
        let (Some(l), Some(st)) = (self.lines.get(line), &self.style) else { return self.text.len() };
        let s = &self.text[l.clone()];
        let mut best = (f32::MAX, l.start);
        // The end of a wrapped line is the start of the next one, so stop before its last space.
        let wrapped = self.lines.get(line + 1).is_some_and(|n| n.start == l.end);
        for i in s.char_indices().map(|c| c.0).chain((!wrapped).then_some(s.len())) {
            let d = (measure(&s[..i], st) - x).abs();
            if d < best.0 {
                best = (d, l.start + i);
            }
        }
        best.1
    }
    fn at(&self, p: Point) -> usize {
        let Some(st) = &self.style else { return 0 };
        let line = ((p.y - self.rect.y + self.scroll) / (st.size * st.leading)).max(0.) as usize;
        if line >= self.lines.len() { self.text.len() } else { self.index_at(line, p.x - self.rect.x) }
    }
    pub fn click(&mut self, p: Point) {
        self.focused = true;
        self.caret = self.at(p);
        self.anchor = self.caret;
        self.goal = None;
    }
    pub fn drag(&mut self, p: Point) {
        self.caret = self.at(p);
        self.follow = true;
    }
    pub fn wheel(&mut self, d: f32) {
        self.scroll -= d * 40.;
        self.follow = false;
    }

    /// `Submit` never comes out: Enter starts a new line.
    pub fn event(&mut self, e: &Event) -> FieldResult {
        use FieldResult::*;
        if !self.focused {
            return Ignored;
        }
        self.follow = true;
        let goal = self.goal.take();
        match e {
            Event::Text(t) => {
                let clean: String = t.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || !c.is_control()).collect();
                if clean.is_empty() || self.text.len() + clean.len() > 100_000 {
                    return Ignored;
                }
                self.insert(&clean);
                Changed
            }
            Event::Key(k, m) => {
                let to = match k {
                    Key::Escape => return Cancel,
                    Key::Enter => {
                        self.insert("\n");
                        return Changed;
                    }
                    Key::Backspace | Key::Delete => {
                        if self.sel().is_empty() {
                            self.anchor = match (k, m.ctrl) {
                                (Key::Backspace, true) => self.word(self.caret, true),
                                (Key::Backspace, false) => self.prev(self.caret),
                                (_, true) => self.word(self.caret, false),
                                _ => self.next(self.caret),
                            };
                        }
                        if self.sel().is_empty() {
                            return Moved;
                        }
                        self.insert("");
                        return Changed;
                    }
                    Key::Left if !self.sel().is_empty() && !m.shift => self.sel().start,
                    Key::Right if !self.sel().is_empty() && !m.shift => self.sel().end,
                    Key::Left if m.ctrl => self.word(self.caret, true),
                    Key::Right if m.ctrl => self.word(self.caret, false),
                    Key::Left => self.prev(self.caret),
                    Key::Right => self.next(self.caret),
                    Key::Home if m.ctrl => 0,
                    Key::End if m.ctrl => self.text.len(),
                    Key::Home => self.lines.get(self.line_of(self.caret)).map_or(0, |l| l.start),
                    Key::End => self.index_at(self.line_of(self.caret), f32::MAX / 4.),
                    Key::Up | Key::Down => {
                        let l = self.line_of(self.caret);
                        let x = goal.unwrap_or_else(|| self.x_of(self.caret, l));
                        self.goal = Some(x);
                        match k {
                            Key::Up if l == 0 => 0,
                            Key::Up => self.index_at(l - 1, x),
                            _ if l + 1 >= self.lines.len() => self.text.len(),
                            _ => self.index_at(l + 1, x),
                        }
                    }
                    _ => return Ignored,
                };
                self.caret = to;
                if !m.shift {
                    self.anchor = to;
                }
                Moved
            }
            Event::Shortcut('a', m) if m.ctrl => {
                self.anchor = 0;
                self.caret = self.text.len();
                Moved
            }
            Event::Shortcut(ch @ ('c' | 'x'), m) if m.ctrl && !self.sel().is_empty() => {
                let s = self.text[self.sel()].to_string();
                if *ch == 'x' {
                    self.insert("");
                }
                Copy(s)
            }
            _ => Ignored,
        }
    }

    pub fn draw(&mut self, c: &mut Canvas, r: Rect, st: &TextStyle, t: &Theme, accent: Color, blink: bool) {
        self.rect = r;
        self.style = Some(*st);
        self.layout(r.w - 2., st);
        let lh = st.size * st.leading;
        if self.text.is_empty() {
            c.text_in(&self.placeholder, r, &st.color(t.text_faint));
        }
        let caret_line = self.line_of(self.caret);
        if self.follow && self.focused {
            let y = caret_line as f32 * lh;
            self.scroll = self.scroll.clamp((y + lh - r.h).max(0.), y);
        }
        self.scroll = self.scroll.clamp(0., (self.lines.len() as f32 * lh - r.h).max(0.));
        let sel = self.sel();
        c.scoped(|c| {
            c.clip_rrect(r.inset_xy(-2., 0.), 0.);
            for (i, l) in self.lines.iter().enumerate() {
                let y = r.y - self.scroll + i as f32 * lh;
                if y > r.bottom() || y + lh < r.y {
                    continue;
                }
                if self.focused && !sel.is_empty() && sel.start <= l.end && sel.end >= l.start {
                    let (a, b) = (self.x_of(sel.start, i), self.x_of(sel.end, i));
                    c.fill_rrect(rect(r.x + a, y, (b - a).max(3.), lh), 2., accent.alpha(0.35));
                }
                c.text(&self.text[l.clone()], r.x, y, st);
                if self.focused && blink && i == caret_line {
                    c.fill_rect(rect(r.x + self.x_of(self.caret, i), y + lh * 0.08, 1.5, lh * 0.84), accent);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use toplark_model::Mods;
    #[test]
    fn wraps_moves_and_edits() {
        let st = TextStyle::new(14., Color::WHITE);
        let mut a = TextArea::new("");
        a.set("one two three four\nfive");
        a.focused = true;
        a.style = Some(st);
        a.layout(60., &st);
        let got: Vec<&str> = a.lines.iter().map(|l| &a.text[l.clone()]).collect();
        assert_eq!(got.concat(), "one two three fourfive");
        assert!(got.len() >= 3 && got.last() == Some(&"five"), "{got:?}");
        a.event(&Event::Key(Key::Up, Mods::default()));
        a.event(&Event::Key(Key::Home, Mods::default()));
        a.event(&Event::Text("é".into()));
        assert!(a.text.contains("éfour"), "{}", a.text);
        a.event(&Event::Key(Key::Enter, Mods::default()));
        a.event(&Event::Shortcut('a', Mods { ctrl: true, ..Default::default() }));
        a.event(&Event::Key(Key::Backspace, Mods::default()));
        assert_eq!(a.text, "");
        a.layout(60., &st);
        assert_eq!(a.lines.len(), 1);
        a.set(&"w".repeat(300));
        a.layout(60., &st);
        assert!(a.lines.len() > 20);
    }
}
