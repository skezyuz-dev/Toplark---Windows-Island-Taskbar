use crate::text::{blit, with_engine};
use crate::*;
use tiny_skia as sk;

/// What a shape is filled or stroked with. Gradient points are in logical coordinates.
#[derive(Clone, Debug)]
pub enum Paint {
    Solid(Color),
    Linear { from: Point, to: Point, stops: Vec<(f32, Color)> },
    Radial { center: Point, radius: f32, stops: Vec<(f32, Color)> },
}
impl From<Color> for Paint {
    fn from(c: Color) -> Self {
        Paint::Solid(c)
    }
}
impl Paint {
    pub fn vertical(r: Rect, top: Color, bottom: Color) -> Paint {
        Paint::Linear { from: pt(r.x, r.y), to: pt(r.x, r.bottom()), stops: vec![(0., top), (1., bottom)] }
    }
    pub fn horizontal(r: Rect, left: Color, right: Color) -> Paint {
        Paint::Linear { from: pt(r.x, r.y), to: pt(r.right(), r.y), stops: vec![(0., left), (1., right)] }
    }
    fn sk(&self, alpha: f32) -> sk::Paint<'static> {
        let stops = |s: &[(f32, Color)]| {
            s.iter().map(|&(o, c)| sk::GradientStop::new(o, c.fade(alpha).sk())).collect::<Vec<_>>()
        };
        let p = |p: Point| sk::Point::from_xy(p.x, p.y);
        let last = |s: &[(f32, Color)]| sk::Shader::SolidColor(s.last().map_or(Color::CLEAR, |s| s.1.fade(alpha)).sk());
        let id = sk::Transform::identity();
        let shader = match self {
            Paint::Solid(c) => sk::Shader::SolidColor(c.fade(alpha).sk()),
            Paint::Linear { from, to, stops: s } => {
                sk::LinearGradient::new(p(*from), p(*to), stops(s), sk::SpreadMode::Pad, id).unwrap_or_else(|| last(s))
            }
            Paint::Radial { center, radius, stops: s } => {
                sk::RadialGradient::new(p(*center), 0., p(*center), radius.max(0.01), stops(s), sk::SpreadMode::Pad, id)
                    .unwrap_or_else(|| last(s))
            }
        };
        sk::Paint { shader, anti_alias: true, ..Default::default() }
    }
}

struct Saved {
    ts: sk::Transform,
    alpha: f32,
    clip_depth: usize,
}

/// A drawing surface addressed in logical pixels.
pub struct Canvas {
    pm: sk::Pixmap,
    size: Size,
    ts: sk::Transform,
    alpha: f32,
    clips: Vec<sk::Mask>,
    saved: Vec<Saved>,
    scale: f32,
    soft: bool,
}

/// Radius of a control in the Soft finish. Marks of a pixel or two, and the large corners of
/// cards, which are chosen where they are drawn, stay as they are.
fn rounder(r: f32) -> f32 {
    r.max((r * (1. + 0.7 * ((r - 1.5) / 2.5).clamp(0., 1.))).min(17.))
}

impl Canvas {
    /// `w`,`h` are logical; the pixel buffer is `ceil(size * scale)`.
    pub fn new(w: f32, h: f32, scale: f32) -> Canvas {
        let px = |v: f32| ((v * scale).ceil() as u32).clamp(1, 16384);
        Canvas {
            pm: sk::Pixmap::new(px(w), px(h)).expect("canvas size"),
            size: Size::new(w, h),
            ts: sk::Transform::from_scale(scale, scale),
            alpha: 1.,
            clips: vec![],
            saved: vec![],
            scale,
            soft: false,
        }
    }
    /// Clears everything and resets state, reusing the allocation when the size is unchanged.
    pub fn reset(&mut self, w: f32, h: f32, scale: f32) {
        let px = |v: f32| ((v * scale).ceil() as u32).clamp(1, 16384);
        if (px(w), px(h)) != (self.pm.width(), self.pm.height()) {
            *self = Canvas { soft: self.soft, ..Canvas::new(w, h, scale) };
        } else {
            self.pm.data_mut().fill(0);
            self.size = Size::new(w, h);
            self.ts = sk::Transform::from_scale(scale, scale);
            self.alpha = 1.;
            self.clips.clear();
            self.saved.clear();
            self.scale = scale;
        }
    }
    /// Whether this canvas draws in the Soft finish: rounder controls, plain bars and arcs.
    pub fn soft(&self) -> bool {
        self.soft
    }
    pub fn set_soft(&mut self, soft: bool) {
        self.soft = soft;
    }
    fn radii(&self, r: impl Into<Radii>) -> Radii {
        let Radii(a, b, c, d) = r.into();
        if self.soft { Radii(rounder(a), rounder(b), rounder(c), rounder(d)) } else { Radii(a, b, c, d) }
    }
    pub fn size(&self) -> Size {
        self.size
    }
    pub fn bounds(&self) -> Rect {
        rect(0., 0., self.size.w, self.size.h)
    }
    pub fn scale(&self) -> f32 {
        self.scale
    }
    pub fn px_width(&self) -> u32 {
        self.pm.width()
    }
    pub fn px_height(&self) -> u32 {
        self.pm.height()
    }
    /// Premultiplied RGBA8 pixels, row by row.
    pub fn pixels(&self) -> &[u8] {
        self.pm.data()
    }
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        self.pm.data_mut()
    }
    pub fn to_image(&self) -> Image {
        Image::from_premul(self.pm.width(), self.pm.height(), self.pm.data().to_vec()).expect("canvas image")
    }
    pub fn save_png(&self, p: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        self.pm.save_png(p).map_err(std::io::Error::other)
    }

    // ---- state ----

    /// Saves transform, opacity and clip; pair with [`Canvas::restore`].
    pub fn save(&mut self) {
        self.saved.push(Saved { ts: self.ts, alpha: self.alpha, clip_depth: self.clips.len() });
    }
    pub fn restore(&mut self) {
        if let Some(s) = self.saved.pop() {
            self.ts = s.ts;
            self.alpha = s.alpha;
            self.clips.truncate(s.clip_depth);
        }
    }
    /// Runs `f` between save and restore.
    pub fn scoped<R>(&mut self, f: impl FnOnce(&mut Canvas) -> R) -> R {
        self.save();
        let depth = self.saved.len();
        let r = f(self);
        while self.saved.len() > depth {
            self.restore();
        }
        self.restore();
        r
    }
    pub fn translate(&mut self, x: f32, y: f32) {
        self.ts = self.ts.pre_translate(x, y);
    }
    /// Uniform scale around a point.
    pub fn scale_about(&mut self, c: Point, k: f32) {
        self.ts = self.ts.pre_translate(c.x, c.y).pre_scale(k, k).pre_translate(-c.x, -c.y);
    }
    /// Any affine transform. Text ignores rotation/skew; draw it to an [`Image`] first if needed.
    pub fn transform(&mut self, t: Transform) {
        self.ts = self.ts.pre_concat(t);
    }
    /// Multiplies opacity for everything that follows in this scope.
    pub fn fade(&mut self, k: f32) {
        self.alpha *= k.clamp(0., 1.);
    }
    pub fn clip_path(&mut self, p: &Path) {
        let (w, h) = (self.pm.width(), self.pm.height());
        let mut m = match self.clips.last() {
            Some(m) => m.clone(),
            None => sk::Mask::new(w, h).expect("mask"),
        };
        match &p.0 {
            Some(p) if self.clips.is_empty() => m.fill_path(p, sk::FillRule::Winding, true, self.ts),
            Some(p) => m.intersect_path(p, sk::FillRule::Winding, true, self.ts),
            None => m.clear(),
        }
        self.clips.push(m);
    }
    pub fn clip_rrect(&mut self, r: Rect, radii: impl Into<Radii>) {
        self.clip_path(&Path::rrect(r, self.radii(radii)));
    }

    // ---- shapes ----

    pub fn fill_path(&mut self, p: &Path, paint: impl Into<Paint>) {
        if let Some(p) = &p.0 {
            let paint = paint.into().sk(self.alpha);
            self.pm.fill_path(p, &paint, sk::FillRule::Winding, self.ts, self.clips.last());
        }
    }
    pub fn fill_path_even_odd(&mut self, p: &Path, paint: impl Into<Paint>) {
        if let Some(p) = &p.0 {
            let paint = paint.into().sk(self.alpha);
            self.pm.fill_path(p, &paint, sk::FillRule::EvenOdd, self.ts, self.clips.last());
        }
    }
    /// Strokes with round caps and joins.
    pub fn stroke_path(&mut self, p: &Path, width: f32, paint: impl Into<Paint>) {
        self.stroke_dashed(p, width, None, paint);
    }
    pub fn stroke_dashed(&mut self, p: &Path, width: f32, dash: Option<(f32, f32)>, paint: impl Into<Paint>) {
        if let Some(p) = &p.0 {
            let paint = paint.into().sk(self.alpha);
            let s = sk::Stroke {
                width,
                line_cap: sk::LineCap::Round,
                line_join: sk::LineJoin::Round,
                dash: dash.and_then(|(a, b)| sk::StrokeDash::new(vec![a, b], 0.)),
                ..Default::default()
            };
            self.pm.stroke_path(p, &paint, &s, self.ts, self.clips.last());
        }
    }
    pub fn fill_rect(&mut self, r: Rect, paint: impl Into<Paint>) {
        self.fill_path(&Path::rect(r), paint);
    }
    pub fn fill_rrect(&mut self, r: Rect, radii: impl Into<Radii>, paint: impl Into<Paint>) {
        self.fill_path(&Path::rrect(r, self.radii(radii)), paint);
    }
    /// Stroke drawn fully inside `r`, like a CSS border.
    pub fn stroke_rrect(&mut self, r: Rect, radii: impl Into<Radii>, width: f32, paint: impl Into<Paint>) {
        let h = width / 2.;
        let Radii(a, b, c, d) = self.radii(radii);
        let q = |v: f32| (v - h).max(0.);
        self.stroke_path(&Path::rrect(r.inset(h), Radii(q(a), q(b), q(c), q(d))), width, paint);
    }
    pub fn fill_circle(&mut self, c: Point, r: f32, paint: impl Into<Paint>) {
        self.fill_path(&Path::circle(c, r), paint);
    }
    pub fn stroke_circle(&mut self, c: Point, r: f32, width: f32, paint: impl Into<Paint>) {
        self.stroke_path(&Path::circle(c, r), width, paint);
    }
    pub fn line(&mut self, a: Point, b: Point, width: f32, paint: impl Into<Paint>) {
        self.stroke_path(&PathBuilder::new().move_to(a.x, a.y).line_to(b.x, b.y).build(), width, paint);
    }
    pub fn polyline(&mut self, pts: &[Point], width: f32, paint: impl Into<Paint>) {
        let mut b = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            if i == 0 {
                b.move_to(p.x, p.y);
            } else {
                b.line_to(p.x, p.y);
            }
        }
        self.stroke_path(&b.build(), width, paint);
    }
    /// Progress as a dial of short strokes, starting at 12 o'clock; `t` is 0..=1. The last one
    /// lit fades in, so slow progress still shows. Small dials are drawn as a plain arc.
    pub fn ring(&mut self, c: Point, r: f32, width: f32, t: f32, track: Color, fill: impl Into<Paint>) {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let (t, fill) = (t.clamp(0., 1.), fill.into());
        if r < 13. || self.soft {
            self.stroke_circle(c, r, width, track);
            if t > 0. {
                let p = PathBuilder::new().arc(c, r, -FRAC_PI_2, t * TAU, false).build();
                self.stroke_path(&p, width, fill);
            }
            return;
        }
        let n = ((r * TAU / (width * 0.5 + 3.2)) / 4.).round().max(6.) as usize * 4;
        let (mut off, mut on) = (PathBuilder::new(), PathBuilder::new());
        let lit = (t * n as f32).round() as usize;
        for i in 0..n {
            let (s, k) = (i as f32 / n as f32 * TAU - FRAC_PI_2).sin_cos();
            let (a, b) = (r - width / 2., r + width / 2.);
            let p = if i < lit { &mut on } else { &mut off };
            p.move_to(c.x + k * a, c.y + s * a).line_to(c.x + k * b, c.y + s * b);
        }
        let w = (width * 0.28).clamp(1.2, 2.4);
        self.stroke_path(&off.build(), w, track);
        if lit > 0 {
            self.stroke_path(&on.build(), w, fill);
        }
    }
    /// Level as a row of cells, like the scale on an instrument. Bars under 3 px high are lines.
    pub fn bar(&mut self, r: Rect, t: f32, track: Color, fill: impl Into<Paint>) {
        let t = t.clamp(0., 1.);
        if self.soft {
            self.fill_rrect(r, r.h / 2., track);
            if t > 0. {
                self.fill_rrect(rect(r.x, r.y, (r.w * t).max(r.h).min(r.w), r.h), r.h / 2., fill);
            }
            return;
        }
        if r.h < 3. {
            self.fill_rect(r, track);
            return self.fill_rect(rect(r.x, r.y, r.w * t, r.h), fill);
        }
        let n = (r.w / 6.).round().max(1.) as usize;
        let step = r.w / n as f32;
        let w = (step - 2.).max(1.);
        let (mut off, mut on) = (PathBuilder::new(), PathBuilder::new());
        for i in 0..n {
            // How much of this cell is filled, so that small changes show.
            let part = (t * n as f32 - i as f32).clamp(0., 1.);
            let x = r.x + step * i as f32 + (step - w) * (i as f32 / (n.max(2) - 1) as f32);
            let cell = |b: &mut PathBuilder, x0: f32, x1: f32| {
                if x1 - x0 > 0.2 {
                    b.move_to(x0, r.y).line_to(x1, r.y).line_to(x1, r.bottom()).line_to(x0, r.bottom()).close();
                }
            };
            cell(&mut on, x, x + w * part);
            cell(&mut off, x + w * part, x + w);
        }
        for (mut b, p) in [(off, Paint::from(track)), (on, fill.into())] {
            let b = b.build();
            if !b.is_empty() {
                self.fill_path(&b, p);
            }
        }
    }
    /// Soft shadow of a rounded rectangle (draw before the shape). Costs O(area): use on small things.
    pub fn shadow(&mut self, r: Rect, radius: f32, blur: f32, color: Color) {
        let pad = blur * 1.5;
        let k = self.eff_scale() / 2.; // half resolution is indistinguishable once blurred
        let b = r.inset(-pad);
        let mut c = Canvas::new(b.w, b.h, k.max(0.25));
        c.soft = self.soft;
        c.fill_rrect(rect(pad, pad, r.w, r.h), radius, color);
        let (w, h) = (c.pm.width() as usize, c.pm.height() as usize);
        box_blur_premul(c.pm.data_mut(), w, h, (blur * k / 2.).max(1.) as usize);
        self.image_rect(&c.to_image(), b, 1.);
    }

    // ---- images ----

    /// Stretches `img` over `r`.
    pub fn image_rect(&mut self, img: &Image, r: Rect, opacity: f32) {
        let Some(src) = img.sk() else { return };
        let (sx, sy) = (r.w / img.width() as f32, r.h / img.height() as f32);
        if !(sx > 0. && sy > 0.) {
            return;
        }
        let ts = self.ts.pre_translate(r.x, r.y).pre_scale(sx, sy);
        // Large reductions alias badly with bilinear sampling, so step down with an area filter.
        let k = (ts.sx * ts.sx + ts.ky * ts.ky).sqrt();
        if k < 0.45 && ts.kx == 0. && ts.ky == 0. {
            let (w, h) = (((r.w * self.eff_scale()).ceil() as u32).max(1), ((r.h * self.eff_scale()).ceil() as u32).max(1));
            if let Some(small) = downscaled(img, w, h) {
                return self.image_rect(&small, r, opacity);
            }
        }
        let paint = sk::PixmapPaint {
            opacity: (opacity * self.alpha).clamp(0., 1.),
            blend_mode: sk::BlendMode::SourceOver,
            quality: if (k - 1.).abs() < 0.001 { sk::FilterQuality::Nearest } else { sk::FilterQuality::Bilinear },
        };
        self.pm.draw_pixmap(0, 0, src, &paint, ts, self.clips.last());
    }
    /// Crops to fill `r` (CSS `cover`) with rounded corners.
    pub fn image_cover(&mut self, img: &Image, r: Rect, radii: impl Into<Radii>, opacity: f32) {
        let k = (r.w / img.width() as f32).max(r.h / img.height() as f32);
        let (w, h) = (img.width() as f32 * k, img.height() as f32 * k);
        let radii = radii.into();
        self.scoped(|c| {
            if radii != Radii::default() || w > r.w + 0.5 || h > r.h + 0.5 {
                c.clip_rrect(r, radii);
            }
            c.image_rect(img, r.centered(w, h), opacity);
        });
    }
    /// Fits inside `r` (CSS `contain`).
    pub fn image_contain(&mut self, img: &Image, r: Rect, opacity: f32) {
        let k = (r.w / img.width() as f32).min(r.h / img.height() as f32);
        self.image_rect(img, r.centered(img.width() as f32 * k, img.height() as f32 * k), opacity);
    }

    // ---- text & icons ----

    fn eff_scale(&self) -> f32 {
        (self.ts.sx * self.ts.sx + self.ts.ky * self.ts.ky).sqrt()
    }
    /// Draws text with `y` as the TOP of the first line box. Returns its layout size.
    /// `Align` is relative to `x` (left edge / centre / right edge).
    pub fn text(&mut self, s: &str, x: f32, y: f32, st: &TextStyle) -> Size {
        self.text_impl(s, x, y, None, st)
    }
    /// Text aligned, wrapped and ellipsised within `r`, starting at its top.
    pub fn text_in(&mut self, s: &str, r: Rect, st: &TextStyle) -> Size {
        self.text_impl(s, r.x, r.y, Some(r.w), st)
    }
    /// Like [`Canvas::text_in`] but vertically centred in `r`. Use this for labels in buttons and rows.
    pub fn text_mid(&mut self, s: &str, r: Rect, st: &TextStyle) -> Size {
        let l = with_engine(|e| e.layout(s, st, Some(r.w), self.eff_scale()));
        self.text_impl(s, r.x, r.y + (r.h - l.height) / 2., Some(r.w), st)
    }
    fn text_impl(&mut self, s: &str, x: f32, y: f32, w: Option<f32>, st: &TextStyle) -> Size {
        let scale = self.eff_scale();
        if s.is_empty() || !scale.is_finite() || scale <= 0. {
            return Size::default();
        }
        let mut p = sk::Point::from_xy(x, y);
        self.ts.map_point(&mut p);
        let color = st.color.fade(self.alpha);
        let (dw, dh) = (self.pm.width() as i32, self.pm.height() as i32);
        with_engine(|e| {
            let l = e.layout(s, st, w, scale);
            let mask = self.clips.last().map(|m| m.data());
            blit(e, &l, self.pm.data_mut(), (dw, dh), (p.x.round() as i32, p.y.round() as i32), color, mask);
            Size::new(l.width, l.height)
        })
    }
    /// Strokes an icon scaled to fit `r`. `weight` is the stroke width on the 24px grid (2 = standard).
    pub fn icon(&mut self, i: Icon, r: Rect, weight: f32, paint: impl Into<Paint>) {
        let s = r.w.min(r.h);
        let b = r.centered(s, s);
        let paint = paint.into();
        self.scoped(|c| {
            c.transform(Transform::from_translate(b.x, b.y).pre_scale(s / 24., s / 24.));
            c.stroke_path(&icon_path(i), weight, paint);
        });
    }
    /// Icon with its closed shapes filled too: solid play/pause/heart/pin glyphs.
    pub fn icon_solid(&mut self, i: Icon, r: Rect, paint: impl Into<Paint>) {
        let s = r.w.min(r.h);
        let b = r.centered(s, s);
        let paint = paint.into();
        self.scoped(|c| {
            c.transform(Transform::from_translate(b.x, b.y).pre_scale(s / 24., s / 24.));
            let p = icon_path(i);
            c.fill_path(&p, paint.clone());
            c.stroke_path(&p, 1.6, paint);
        });
    }

    // ---- glass ----

    /// Paints what is behind the window, refracted and frosted, inside `shape`.
    /// `origin` is where this canvas' (0,0) sits inside the backdrop, in logical pixels.
    pub fn glass(&mut self, shape: &Path, bd: &Backdrop, origin: Point, g: &Glass) {
        effects::draw_glass(self, shape, bd, origin, g);
    }
    pub(crate) fn shape_mask(&self, p: &Path) -> Option<sk::Mask> {
        let mut m = sk::Mask::new(self.pm.width(), self.pm.height())?;
        m.fill_path(p.0.as_ref()?, sk::FillRule::Winding, true, self.ts);
        if let Some(c) = self.clips.last() {
            for (a, b) in m.data_mut().iter_mut().zip(c.data()) {
                *a = (*a as u32 * *b as u32 / 255) as u8;
            }
        }
        Some(m)
    }
    pub(crate) fn current_alpha(&self) -> f32 {
        self.alpha
    }
    pub(crate) fn device_origin(&self) -> (f32, f32) {
        (self.ts.tx, self.ts.ty)
    }
}

/// Area-averaged reduction with a tiny per-thread cache (icons and covers are redrawn every frame).
fn downscaled(img: &Image, w: u32, h: u32) -> Option<Image> {
    use std::cell::RefCell;
    thread_local!(static CACHE: RefCell<Vec<((u64, u32, u32), Image)>> = const { RefCell::new(vec![]) });
    let key = (img.id(), w, h);
    if let Some(i) = CACHE.with(|c| c.borrow().iter().find(|e| e.0 == key).map(|e| e.1.clone())) {
        return Some(i);
    }
    let src = image::RgbaImage::from_raw(img.width(), img.height(), img.data().to_vec())?;
    let out = image::imageops::thumbnail(&src, w, h);
    let out = Image::from_premul(w, h, out.into_raw())?;
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= 96 {
            c.drain(..32);
        }
        c.push((key, out.clone()));
    });
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_restores_state_and_clip() {
        let mut c = Canvas::new(20., 20., 1.);
        c.scoped(|c| {
            c.translate(5., 5.);
            c.fade(0.5);
            c.clip_rrect(rect(0., 0., 4., 4.), 0.);
            c.fill_rect(rect(-10., -10., 40., 40.), Color::WHITE);
        });
        assert_eq!(c.pixels()[(6 * 20 + 6) * 4 + 3], 128);
        assert_eq!(c.pixels()[(12 * 20 + 12) * 4 + 3], 0);
        c.fill_rect(rect(12., 12., 1., 1.), Color::WHITE);
        assert_eq!(c.pixels()[(12 * 20 + 12) * 4 + 3], 255);
    }
    #[test]
    fn text_ellipsises_and_aligns() {
        let st = TextStyle::new(14., Color::WHITE);
        let full = measure("A fairly long line of text", &st);
        let l = layout_text("A fairly long line of text", &st, Some(60.), 1.);
        assert!(full > 100. && l.width <= 60.5, "{full} {}", l.width);
        assert!(layout_text("one two three four five six", &st.lines(3), Some(50.), 1.).lines <= 3);
    }
}
