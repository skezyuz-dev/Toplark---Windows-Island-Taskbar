use toplark_gfx::*;
use toplark_model::{Cx, Progress, Theme};

/// Corner of a control such as a button or a field.
pub const CORNER: f32 = 6.;

/// Outlined card on a surface: a hairline and barely any fill. `hover` is 0..=1.
pub fn card(c: &mut Canvas, r: Rect, radius: f32, t: &Theme, hover: f32) {
    c.fill_rrect(r, radius, t.card.mix(t.card_hover, hover));
    // Soft cards are told by their fill alone; on glass and paper it is too faint for that.
    if c.soft() && t.glass.is_none() && !t.light {
        return;
    }
    c.stroke_rrect(r, radius, 1., t.border.mix(t.text_faint, hover * 0.5));
}
/// Lever in a slot, 38x22 looks right: it stands on the left when off, on the right when on.
/// `on` may be an animated 0..=1.
pub fn toggle(c: &mut Canvas, r: Rect, on: f32, t: &Theme, accent: Color) {
    if c.soft() {
        c.fill_rrect(r, r.h / 2., t.text.fade(0.2).mix(accent, on));
        let o = pt(lerp(r.x + r.h / 2., r.right() - r.h / 2., on), r.center().y);
        return c.fill_circle(o, r.h / 2. - 3., if t.light { Color::WHITE } else { t.text.mix(on_accent(accent), on) });
    }
    let rad = r.h * 0.27;
    c.fill_rrect(r, rad, accent.fade(0.24 * on));
    c.stroke_rrect(r, rad, 1.3, t.text.fade(0.34).mix(accent, on));
    let w = r.w * 0.36;
    let x = lerp(r.x + 3.5, r.right() - w - 3.5, on);
    c.fill_rrect(rect(x, r.y + 3.5, w, r.h - 7.), (rad - 2.5).max(2.), t.text.fade(0.55).mix(accent, on));
}
/// Slider: a ruler line, its filled part, and an upright handle that grows with `active`
/// (0..=1). `r` is the full hit area.
pub fn slider(c: &mut Canvas, r: Rect, v: f32, active: f32, t: &Theme, fill: Color) {
    let v = v.clamp(0., 1.);
    let y = r.center().y;
    let x = r.x + r.w * v;
    if c.soft() {
        let h = lerp(5., 6., active);
        c.fill_rrect(rect(r.x, y - h / 2., r.w, h), h / 2., t.text.fade(0.18));
        c.fill_rrect(rect(r.x, y - h / 2., (x - r.x).max(h), h), h / 2., fill);
        let k = lerp(5.5, 7., active);
        return c.fill_circle(pt(x.clamp(r.x + k, (r.right() - k).max(r.x + k)), y), k, t.text);
    }
    c.fill_rect(rect(r.x, y - 0.75, r.w, 1.5), t.text.fade(0.24));
    // A mark at every quarter.
    for i in 0..=4 {
        let q = r.x + 0.75 + (r.w - 1.5) * i as f32 / 4.;
        c.fill_rect(rect(q - 0.75, y - 3.5, 1.5, 7.), t.text.fade(0.24));
    }
    c.fill_rrect(rect(r.x, y - 1.75, x - r.x, 3.5), 1., fill);
    let h = lerp(13., 17., active).min(r.h);
    let w = lerp(4.5, 6., active);
    c.fill_rrect(rect((x - w / 2.).clamp(r.x, (r.right() - w).max(r.x)), y - h / 2., w, h), 2., t.text);
}
/// Labelled button. `primary` fills it with the text colour, others are outlined.
pub fn pill(c: &mut Canvas, r: Rect, label: &str, t: &Theme, primary: bool, hover: f32) {
    let soft = c.soft();
    let rad = if soft { r.h / 2. } else { (r.h * 0.28).min(CORNER + 1.) };
    let fg = if primary {
        c.fill_rrect(r, rad, t.text.fade(lerp(0.92, 1., hover)));
        if t.light { t.surface } else { t.surface.alpha(1.) }
    } else if soft {
        c.fill_rrect(r, rad, t.text.fade(lerp(0.12, 0.2, hover)));
        t.text
    } else {
        c.fill_rrect(r, rad, t.card_hover.fade(hover));
        c.stroke_rrect(r, rad, 1., t.text.fade(lerp(0.26, 0.5, hover)));
        t.text
    };
    c.text_mid(label, r, &TextStyle::new((r.h * 0.46).min(13.), fg).medium().center());
}
/// Icon that gains a tint and an underline under the pointer.
pub fn icon_button(c: &mut Canvas, r: Rect, i: Icon, size: f32, color: Color, hover: f32, t: &Theme) {
    if hover > 0.01 && c.soft() {
        c.fill_rrect(r, r.w.min(r.h) / 2., t.card_hover.fade(hover));
    } else if hover > 0.01 {
        c.fill_rrect(r, r.w.min(r.h) * 0.2, t.card_hover.fade(hover * 0.8));
        let w = r.w * 0.5 * hover;
        c.fill_rect(rect(r.center().x - w / 2., r.bottom() - 2., w, 1.5), t.accent.fade(hover));
    }
    c.icon(i, r.centered(size, size), 1.8, color);
}

/// Height of bar `i` in the song outline, 0..=1. The same for every song: Windows does not give
/// the sound itself ahead of time, so this is a drawing and not a reading.
fn outline(i: usize) -> f32 {
    let x = i as f32;
    (0.5 + 0.28 * (x * 0.37).sin() + 0.2 * (x * 1.13 + 1.).sin() + 0.16 * (x * 2.9).sin()).clamp(0.16, 1.)
}

/// Song progress in the user's chosen style. `phase` advances with time while playing, `active`
/// (0..=1) is hover/drag emphasis.
#[allow(clippy::too_many_arguments)]
pub fn progress(c: &mut Canvas, r: Rect, v: f32, style: Progress, phase: f32, playing: f32, active: f32, cx: &Cx, color: Color) {
    let t = cx.theme;
    let v = v.clamp(0., 1.);
    let (y, x) = (r.y + r.h / 2., r.x + r.w * v);
    let track = t.text.fade(0.22);
    let soft = c.soft();
    match style {
        // The outline as one filled wave.
        Progress::Bars if soft => {
            let n = ((r.w / 5.) as usize).max(8);
            let h = r.h.min(lerp(13., 16., active)) / 2.;
            let at = |i: usize, up: f32| {
                let q = r.x + r.w * i as f32 / n as f32;
                let near = 1. - ((q - x).abs() / 16.).min(1.);
                let beat = 1. + 0.35 * near * playing * (phase * 7. + i as f32).sin();
                let taper = (i.min(n - i) as f32 / 3.).min(1.);
                pt(q, y + up * (h * outline(i) * beat * taper).clamp(1., h))
            };
            let top: Vec<Point> = (0..=n).map(|i| at(i, -1.)).collect();
            let low: Vec<Point> = (0..=n).rev().map(|i| at(i, 1.)).collect();
            let mut b = PathBuilder::new();
            b.move_to(top[0].x, top[0].y);
            curve(&mut b, &top);
            b.line_to(low[0].x, low[0].y);
            curve(&mut b, &low);
            let wave = b.close().build();
            c.fill_path(&wave, track);
            c.scoped(|c| {
                c.clip_rrect(rect(r.x, r.y - 2., x - r.x, r.h + 4.), 0.);
                c.fill_path(&wave, color);
            });
        }
        Progress::Line if soft => slider(c, r, v, active, t, color),
        Progress::Bars => {
            let n = ((r.w / 4.5) as usize).max(4);
            let step = r.w / n as f32;
            let h = r.h.min(lerp(13., 16., active));
            for i in 0..n {
                let q = r.x + step * i as f32;
                let near = 1. - ((q - x).abs() / 16.).min(1.);
                let beat = 1. + 0.35 * near * playing * (phase * 7. + i as f32).sin();
                let bh = (h * outline(i) * beat).clamp(2., h);
                let part = ((x - q) / step).clamp(0., 1.);
                c.fill_rect(rect(q, y - bh / 2., step - 2., bh), track.mix(color, part));
            }
        }
        Progress::Line => {
            let w = lerp(2., 3., active);
            c.fill_rect(rect(r.x, y - w / 2., r.w, w), track);
            c.fill_rect(rect(r.x, y - w / 2., x - r.x, w), color);
            let k = lerp(10., 14., active);
            c.fill_rect(rect(x - 1.25, y - k / 2., 2.5, k), t.text);
        }
        Progress::Dots => {
            let n = ((r.w / 9.) as usize).max(2);
            let step = r.w / n as f32;
            let at = ((v * n as f32) as usize).min(n - 1);
            for i in 0..n {
                let p = pt(r.x + step * (i as f32 + 0.5), y);
                let s = if i == at { lerp(3.4, 4.2, active) + 0.5 * playing * (phase * 4.).sin() } else { 1.7 };
                c.fill_circle(p, s, if i == at { t.text } else if i < at { color } else { track });
            }
        }
    }
}

/// Continues a path through `p` with rounded bends.
pub fn curve(b: &mut PathBuilder, p: &[Point]) {
    for w in p.windows(2) {
        let m = (w[0].x + w[1].x) / 2.;
        b.cubic_to(m, w[0].y, m, w[1].y, w[1].x, w[1].y);
    }
}
fn on_accent(accent: Color) -> Color {
    if accent.luma() > 0.5 { Color::hex(0x14110e) } else { Color::WHITE }
}

/// Little history chart in columns; values are scaled by `max` (or by the data when `None`).
/// With `fill` the columns stand on a tinted ground, without it only their tops are drawn.
pub fn sparkline(c: &mut Canvas, r: Rect, vals: impl ExactSizeIterator<Item = f32> + Clone, max: Option<f32>, color: Color, fill: bool) {
    let n = vals.len();
    if c.soft() {
        let m = max.unwrap_or_else(|| vals.clone().fold(0., f32::max)).max(1e-3);
        let y = |v: f32| r.bottom() - 1. - (r.h - 2.5) * (v / m).clamp(0., 1.);
        // No more points than there is room for, each the mean of its share.
        let list: Vec<f32> = vals.collect();
        let k = ((r.w / 5.) as usize).clamp(2, n.max(2));
        let mut p: Vec<Point> = (0..k.min(n))
            .map(|i| {
                let part = &list[i * n / k..((i + 1) * n / k).max(i * n / k + 1).min(n)];
                pt(r.x + r.w * i as f32 / (k - 1) as f32, y(part.iter().sum::<f32>() / part.len() as f32))
            })
            .collect();
        if p.len() < 2 {
            p = vec![pt(r.x, r.bottom() - 1.), pt(r.right(), r.bottom() - 1.)];
        }
        let mut line = PathBuilder::new();
        line.move_to(p[0].x, p[0].y);
        curve(&mut line, &p);
        if fill {
            let mut b = PathBuilder::new();
            b.move_to(p[0].x, p[0].y);
            curve(&mut b, &p);
            b.line_to(p[p.len() - 1].x, r.bottom()).line_to(p[0].x, r.bottom());
            c.fill_path(&b.close().build(), Paint::vertical(r, color.fade(0.34), color.fade(0.)));
        }
        return c.stroke_path(&line.build(), 1.6, color);
    }
    c.fill_rect(rect(r.x, r.bottom() - 1., r.w, 1.), color.fade(0.4));
    if n < 2 || r.w < 4. {
        return;
    }
    let m = max.unwrap_or_else(|| vals.clone().fold(0., f32::max)).max(1e-3);
    let cols = ((r.w / 4.) as usize).clamp(1, n);
    let step = r.w / cols as f32;
    let (mut tops, mut body) = (PathBuilder::new(), PathBuilder::new());
    let list: Vec<f32> = vals.collect();
    for i in 0..cols {
        // The highest reading in each column, so short peaks are not lost.
        let (a, b) = (i * n / cols, ((i + 1) * n / cols).max(i * n / cols + 1));
        let v = list[a..b.min(n)].iter().copied().fold(0., f32::max);
        let h = ((r.h - 1.) * (v / m).clamp(0., 1.)).max(1.2);
        let (x, y, w) = (r.x + step * i as f32, r.bottom() - h, step - 1.2);
        body.move_to(x, y).line_to(x + w, y).line_to(x + w, r.bottom()).line_to(x, r.bottom()).close();
        tops.move_to(x, y).line_to(x + w, y).line_to(x + w, y + 1.6).line_to(x, y + 1.6).close();
    }
    c.fill_path(&body.build(), color.fade(if fill { 0.3 } else { 0.14 }));
    c.fill_path(&tops.build(), color);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn soft_graphs_take_any_number_of_readings() {
        for soft in [false, true] {
            for n in [0, 1, 2, 3, 500] {
                let mut c = Canvas::new(60., 20., 1.);
                c.set_soft(soft);
                sparkline(&mut c, rect(2., 2., 56., 16.), (0..n).map(|i| i as f32), None, Color::WHITE, true);
                assert!(c.pixels().iter().any(|p| *p > 0), "nothing drawn for {n}");
            }
        }
    }
    #[test]
    fn soft_bars_have_round_ends() {
        let corner = |soft| {
            let mut c = Canvas::new(40., 12., 1.);
            c.set_soft(soft);
            c.bar(rect(0., 0., 40., 12.), 1., Color::BLACK, Color::WHITE);
            c.pixels()[3]
        };
        assert!(corner(true) < 60 && corner(false) == 255);
    }
}
