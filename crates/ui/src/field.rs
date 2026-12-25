use toplark_gfx::*;
use toplark_model::{Event, Key, Theme};

/// Single-line text input: caret, selection with Shift, word keys, clipboard shortcuts.
#[derive(Clone, Debug, Default)]
pub struct TextField {
    pub text: String,
    pub placeholder: String,
    pub focused: bool,
    caret: usize,
    anchor: usize,
    scroll: std::cell::Cell<f32>,
}

/// What a key press did.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldResult {
    Ignored,
    /// Caret moved or selection changed.
    Moved,
    Changed,
    Submit,
    Cancel,
    /// Put this on the clipboard (Ctrl+C / Ctrl+X).
    Copy(String),
}

impl TextField {
    pub fn new(placeholder: &str) -> Self {
        TextField { placeholder: placeholder.into(), ..Default::default() }
    }
    pub fn set(&mut self, s: &str) {
        self.text = s.into();
        self.caret = self.text.len();
        self.anchor = self.caret;
    }
    pub fn clear(&mut self) {
        self.set("");
    }
    pub fn focus(&mut self) {
        self.focused = true;
    }
    fn sel(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }
    fn prev(&self, i: usize) -> usize {
        self.text[..i].char_indices().next_back().map_or(0, |(i, _)| i)
    }
    fn next(&self, i: usize) -> usize {
        self.text[i..].chars().next().map_or(i, |c| i + c.len_utf8())
    }
    fn word_left(&self, i: usize) -> usize {
        let s = self.text[..i].trim_end();
        s.rfind(char::is_whitespace).map_or(0, |p| self.next(p))
    }
    fn word_right(&self, i: usize) -> usize {
        let s = &self.text[i..];
        let skip = s.len() - s.trim_start().len();
        s[skip..].find(char::is_whitespace).map_or(self.text.len(), |p| i + skip + p)
    }
    fn insert(&mut self, s: &str) {
        let r = self.sel();
        self.text.replace_range(r.clone(), s);
        self.caret = r.start + s.len();
        self.anchor = self.caret;
    }
    /// Feed `Event::Key`, `Event::Shortcut` and `Event::Text` while focused.
    pub fn event(&mut self, e: &Event) -> FieldResult {
        use FieldResult::*;
        if !self.focused {
            return Ignored;
        }
        let go = |f: &mut Self, to: usize, shift: bool| {
            f.caret = to;
            if !shift {
                f.anchor = to;
            }
            Moved
        };
        match e {
            Event::Text(t) => {
                let clean: String = t.chars().filter(|c| !c.is_control()).collect();
                if clean.is_empty() {
                    return Ignored;
                }
                self.insert(&clean);
                Changed
            }
            Event::Key(k, m) => match k {
                Key::Enter => Submit,
                Key::Escape => Cancel,
                Key::Left if self.caret != self.anchor && !m.shift => { let to = self.sel().start; go(self, to, false) }
                Key::Right if self.caret != self.anchor && !m.shift => { let to = self.sel().end; go(self, to, false) }
                Key::Left => { let to = if m.ctrl { self.word_left(self.caret) } else { self.prev(self.caret) }; go(self, to, m.shift) }
                Key::Right => { let to = if m.ctrl { self.word_right(self.caret) } else { self.next(self.caret) }; go(self, to, m.shift) }
                Key::Home => go(self, 0, m.shift),
                Key::End => { let n = self.text.len(); go(self, n, m.shift) }
                Key::Backspace | Key::Delete => {
                    if self.caret == self.anchor {
                        self.anchor = match (k, m.ctrl) {
                            (Key::Backspace, true) => self.word_left(self.caret),
                            (Key::Backspace, false) => self.prev(self.caret),
                            (_, true) => self.word_right(self.caret),
                            _ => self.next(self.caret),
                        };
                    }
                    if self.caret == self.anchor {
                        return Moved;
                    }
                    self.insert("");
                    Changed
                }
                _ => Ignored,
            },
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
            // The app turns Ctrl+V into Event::Text with the clipboard's text.
            _ => Ignored,
        }
    }
    /// Places the caret from a click at `x` when the text starts at `r.x`.
    pub fn click(&mut self, x: f32, r: Rect, st: &TextStyle) {
        self.focused = true;
        let x = x - r.x + self.scroll.get();
        let mut best = (f32::MAX, 0);
        let ends = self.text.char_indices().map(|(i, _)| i).chain([self.text.len()]);
        for i in ends {
            let d = (measure(&self.text[..i], st) - x).abs();
            if d < best.0 {
                best = (d, i);
            }
        }
        self.caret = best.1;
        self.anchor = best.1;
    }
    /// Draws text, selection and a caret (`blink` true = visible) inside `r`, no background.
    pub fn draw(&self, c: &mut Canvas, r: Rect, st: &TextStyle, t: &Theme, accent: Color, blink: bool) {
        if self.text.is_empty() {
            // The caret stands before the hint, not on its first letter.
            c.text_mid(&self.placeholder, rect(r.x + 3., r.y, r.w - 3., r.h), &st.color(t.text_faint));
        }
        let at = |i: usize| measure(&self.text[..i], st);
        let cx = at(self.caret);
        let mut s = self.scroll.get();
        s = s.clamp((cx - r.w + 2.).clamp(0., cx.max(0.)), cx.max(0.));
        self.scroll.set(s);
        c.scoped(|c| {
            c.clip_rrect(r.inset_xy(-1., 0.), 0.);
            let h = (st.size * 1.35).min(r.h);
            let y = r.y + (r.h - h) / 2.;
            let sel = self.sel();
            if self.focused && !sel.is_empty() {
                let (a, b) = (at(sel.start), at(sel.end));
                c.fill_rrect(rect(r.x - s + a, y, b - a, h), 2., accent.alpha(0.35));
            }
            let lh = st.size * st.leading;
            c.text(&self.text, r.x - s, r.y + (r.h - lh) / 2., st);
            if self.focused && blink {
                c.fill_rect(rect(r.x - s + cx, y, 1.5, h), accent);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use toplark_model::Mods;
    #[test]
    fn edits_unicode_and_words() {
        let mut f = TextField::new("");
        f.focus();
        assert_eq!(f.event(&Event::Text("héllo wörld".into())), FieldResult::Changed);
        f.event(&Event::Key(Key::Backspace, Mods { ctrl: true, ..Default::default() }));
        assert_eq!(f.text, "héllo ");
        f.event(&Event::Key(Key::Home, Mods { shift: true, ..Default::default() }));
        assert_eq!(f.event(&Event::Shortcut('x', Mods { ctrl: true, ..Default::default() })), FieldResult::Copy("héllo ".into()));
        assert_eq!(f.text, "");
        f.event(&Event::Text("é".into()));
        f.event(&Event::Key(Key::Backspace, Mods::default()));
        assert_eq!(f.text, "");
    }
}
