//! The Text widget: the user's words, set like a title page.
use crate::util::*;
use crate::Tile;
use toplark_gfx::*;
use toplark_model::*;

/// Font size at natural scale.
const SIZE: f32 = 46.;

fn style(s: DayClockStyle, size: f32) -> TextStyle {
    let t = ui(size, Color::WHITE).leading(1.16);
    match s {
        DayClockStyle::Almanac | DayClockStyle::Stacked | DayClockStyle::Spoken => t.display(),
        DayClockStyle::Ribbon => t.label(),
        DayClockStyle::Minimal => t.medium().spacing(-0.03),
        DayClockStyle::Mono | DayClockStyle::Blocks => t.mono(),
    }
}
/// Lines to set: Stacked puts each word on its own line.
fn lines(text: &str, s: DayClockStyle) -> Vec<String> {
    let t = text.trim();
    let split: Vec<&str> = if s == DayClockStyle::Stacked { t.split_whitespace().collect() } else { t.lines().collect() };
    split.iter().take(6).map(|l| l.chars().take(80).collect()).collect()
}
fn block(lines: &[String], s: DayClockStyle, size: f32) -> Size {
    let st = style(s, size);
    let w = lines.iter().map(|l| measure(l, &st)).fold(0., f32::max);
    Size::new(w, size * st.leading * lines.len() as f32 + size * 0.2)
}

impl Tile {
    pub(crate) fn text_size(&self) -> Size {
        let l = lines(&self.cfg.text, self.cfg.style);
        if l.is_empty() {
            return Size::new(236., 92.);
        }
        let s = block(&l, self.cfg.style, SIZE);
        Size::new((s.w + 24.).clamp(80., 1400.), s.h + 24.)
    }

    pub(crate) fn words(&mut self, c: &mut Canvas, r: Rect, _cx: &Cx, k: &Ink) {
        let l = lines(&self.cfg.text, self.cfg.style);
        if l.is_empty() {
            return empty(c, r, Icon::Type, "No words yet", "Write some in Settings", k);
        }
        let b = r.inset(if self.on_wallpaper { 10. } else { pad(r) });
        let full = block(&l, self.cfg.style, SIZE);
        let size = SIZE * (b.w / full.w.max(1.)).min(b.h / full.h.max(1.)).min(if self.on_wallpaper { 10. } else { 1.2 });
        let st = style(self.cfg.style, size).color(k.text);
        let (h, step) = (block(&l, self.cfg.style, size).h, size * st.leading);
        let y = r.center().y - h / 2.;
        for (i, s) in l.iter().enumerate() {
            c.text(s, b.x, y + step * i as f32, &st);
        }
        // Underlined with the same stroke that opens every card's heading.
        c.fill_rect(rect(b.x, y + step * l.len() as f32 + size * 0.06, size * 0.9, (size * 0.055).max(1.5)), k.accent);
    }
}
