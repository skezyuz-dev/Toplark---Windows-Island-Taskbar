use crate::*;

/// A snapshot of the screen behind a window, used by glass themes.
#[derive(Clone, Debug)]
pub struct Backdrop {
    /// Pre-blurred (and usually reduced) picture.
    pub image: Image,
    /// Logical size the picture covers.
    pub size: Size,
}

/// How a glass surface bends and tints its backdrop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    /// How far (logical px) the rim bends the picture inwards.
    pub refraction: f32,
    /// Width of the bending rim.
    pub rim: f32,
    /// Tint laid over the picture.
    pub tint: Color,
    pub saturation: f32,
    /// Strength of the bright edge line, 0..=1.
    pub highlight: f32,
}
impl Glass {
    pub const CLEAR: Glass =
        Glass { refraction: 14., rim: 12., tint: Color::rgba(0.07, 0.055, 0.045, 0.5), saturation: 1.2, highlight: 0.4 };
    pub const MIST: Glass =
        Glass { refraction: 0., rim: 1., tint: Color::rgba(0.08, 0.07, 0.065, 0.7), saturation: 1.2, highlight: 0.2 };
}

/// Three box passes, a close Gaussian approximation; `r` in pixels.
pub fn box_blur_premul(data: &mut [u8], w: usize, h: usize, r: usize) {
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0u8; data.len()];
    for _ in 0..3 {
        blur_rows(data, &mut tmp, w, h, r);
        blur_cols(&tmp, data, w, h, r);
    }
}
fn blur_rows(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let n = (2 * r + 1) as u32;
    for y in 0..h {
        let row = &src[y * w * 4..(y + 1) * w * 4];
        let out = &mut dst[y * w * 4..(y + 1) * w * 4];
        for c in 0..4 {
            let at = |x: isize| row[x.clamp(0, w as isize - 1) as usize * 4 + c] as u32;
            let mut sum: u32 = (-(r as isize)..=r as isize).map(at).sum();
            for x in 0..w {
                out[x * 4 + c] = ((sum + n / 2) / n) as u8;
                sum = sum + at((x + r + 1) as isize) - at(x as isize - r as isize);
            }
        }
    }
}
fn blur_cols(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let n = (2 * r + 1) as u32;
    let stride = w * 4;
    let row = |y: isize| {
        let y = y.clamp(0, h as isize - 1) as usize;
        &src[y * stride..(y + 1) * stride]
    };
    let mut sums = vec![0u32; stride];
    for y in -(r as isize)..=r as isize {
        for (s, v) in sums.iter_mut().zip(row(y)) {
            *s += *v as u32;
        }
    }
    for y in 0..h {
        for (d, s) in dst[y * stride..(y + 1) * stride].iter_mut().zip(&sums) {
            *d = ((*s + n / 2) / n) as u8;
        }
        let (add, sub) = (row((y + r + 1) as isize), row(y as isize - r as isize));
        for ((s, a), b) in sums.iter_mut().zip(add).zip(sub) {
            *s = *s + *a as u32 - *b as u32;
        }
    }
}
pub fn blur_image(img: &Image, r: usize) -> Image {
    let mut d = img.data().to_vec();
    box_blur_premul(&mut d, img.width() as usize, img.height() as usize, r);
    Image::from_premul(img.width(), img.height(), d).expect("same size")
}

/// Single-channel triple box blur in place.
fn blur_gray(data: &mut [f32], w: usize, h: usize, r: usize) {
    let k = 1. / (2 * r + 1) as f32;
    let mut line = vec![0f32; w.max(h)];
    let mut pass = |start: usize, step: usize, len: usize, data: &mut [f32]| {
        for (i, v) in line[..len].iter_mut().enumerate() {
            *v = data[start + i * step];
        }
        // Outside the picture counts as empty so shapes touching the border still get a rim.
        let at = |i: isize| if i < 0 || i >= len as isize { 0. } else { line[i as usize] };
        let mut sum: f32 = (0..=r as isize).map(at).sum();
        for i in 0..len {
            data[start + i * step] = sum * k;
            sum += at((i + r + 1) as isize) - at(i as isize - r as isize);
        }
    };
    for _ in 0..3 {
        (0..h).for_each(|y| pass(y * w, 1, w, data));
        (0..w).for_each(|x| pass(x, w, h, data));
    }
}

pub(crate) fn draw_glass(c: &mut Canvas, shape: &Path, bd: &Backdrop, origin: Point, g: &Glass) {
    let Some(mask) = c.shape_mask(shape) else { return };
    let (w, h) = (c.px_width() as usize, c.px_height() as usize);
    let scale = c.scale();
    let (ox, oy) = c.device_origin();
    let b = shape.bounds();
    let clampi = |v: f32, hi: usize| (v.max(0.) as usize).min(hi);
    let (x_lo, x_hi) = (clampi((b.x * scale + ox).floor(), w), clampi((b.right() * scale + ox).ceil(), w));
    let (y_lo, y_hi) = (clampi((b.y * scale + oy).floor(), h), clampi((b.bottom() * scale + oy).ceil(), h));
    if x_lo >= x_hi || y_lo >= y_hi {
        return;
    }
    // The picture is frosted, so it is computed on a coarser grid (about 1 cell per logical
    // pixel) and interpolated; only the coverage mask is applied at full resolution.
    let cell = (scale.round() as usize).max(1);
    let (gw, gh) = ((x_hi - x_lo) / cell + 2, (y_hi - y_lo) / cell + 2);
    let md = mask.data();
    let mut field = vec![0f32; gw * gh];
    if g.refraction > 0. {
        for y in 0..gh {
            for x in 0..gw {
                let (px, py) = (x_lo + x * cell, y_lo + y * cell);
                if px < w && py < h {
                    field[y * gw + x] = md[py * w + px] as f32 / 255.;
                }
            }
        }
        let r = ((g.rim * scale / cell as f32 / 2.5) as usize).max(1);
        // Blurring the coverage gives a cheap distance-to-edge field; its gradient is the
        // direction in which the rim bends light.
        blur_gray(&mut field, gw, gh, r);
    }
    let img = &bd.image;
    let (iw, ih) = (img.width() as usize, img.height() as usize);
    let (kx, ky) = (iw as f32 / bd.size.w.max(1.), ih as f32 / bd.size.h.max(1.));
    let data = img.data();
    let mut grid = vec![[0f32; 3]; gw * gh];
    for y in 0..gh {
        for x in 0..gw {
            let (mut lx, mut ly) = (
                origin.x + (x_lo + x * cell) as f32 / scale,
                origin.y + (y_lo + y * cell) as f32 / scale,
            );
            let mut lift = 0.;
            if g.refraction > 0. {
                let f = |x: usize, y: usize| field[y.min(gh - 1) * gw + x.min(gw - 1)];
                let edge = ((1. - f(x, y)) * 2.).clamp(0., 1.);
                if edge > 0.02 {
                    let gx = f(x + 1, y) - f(x.saturating_sub(1), y);
                    let gy = f(x, y + 1) - f(x, y.saturating_sub(1));
                    let len = (gx * gx + gy * gy).sqrt().max(1e-4);
                    lx += gx / len * edge * edge * g.refraction;
                    ly += gy / len * edge * edge * g.refraction;
                    lift = edge * edge * edge * g.highlight * 0.2;
                }
            }
            let sx = (lx * kx - 0.5).clamp(0., (iw - 1) as f32);
            let sy = (ly * ky - 0.5).clamp(0., (ih - 1) as f32);
            let (x0, y0) = (sx as usize, sy as usize);
            let (x1, y1) = ((x0 + 1).min(iw - 1), (y0 + 1).min(ih - 1));
            let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
            let p = |x: usize, y: usize, i: usize| data[(y * iw + x) * 4 + i] as f32;
            let s: [f32; 3] = std::array::from_fn(|i| {
                let a = p(x0, y0, i) * (1. - fx) + p(x1, y0, i) * fx;
                let b = p(x0, y1, i) * (1. - fx) + p(x1, y1, i) * fx;
                (a * (1. - fy) + b * fy) / 255.
            });
            let l = 0.2126 * s[0] + 0.7152 * s[1] + 0.0722 * s[2];
            let t = [g.tint.r, g.tint.g, g.tint.b];
            grid[y * gw + x] = std::array::from_fn(|i| {
                let v = l + (s[i] - l) * g.saturation;
                ((v * (1. - g.tint.a) + t[i] * g.tint.a + lift) * 255.).clamp(0., 255.)
            });
        }
    }
    let alpha = c.current_alpha() / 255.;
    let inv = 1. / cell as f32;
    let px = c.pixels_mut();
    for y in y_lo..y_hi {
        let (gy, fy) = ((y - y_lo) / cell, ((y - y_lo) % cell) as f32 * inv);
        let (r0, r1) = (&grid[gy * gw..(gy + 1) * gw], &grid[(gy + 1) * gw..(gy + 2) * gw]);
        for x in x_lo..x_hi {
            let m = md[y * w + x];
            if m == 0 {
                continue;
            }
            let (gx, fx) = ((x - x_lo) / cell, ((x - x_lo) % cell) as f32 * inv);
            let a = m as f32 * alpha;
            let d = &mut px[(y * w + x) * 4..(y * w + x) * 4 + 4];
            for i in 0..3 {
                let t = r0[gx][i] + (r0[gx + 1][i] - r0[gx][i]) * fx;
                let u = r1[gx][i] + (r1[gx + 1][i] - r1[gx][i]) * fx;
                d[i] = ((t + (u - t) * fy) * a + d[i] as f32 * (1. - a) + 0.5) as u8;
            }
            d[3] = (255. * a + d[3] as f32 * (1. - a) + 0.5) as u8;
        }
    }
    if g.highlight > 0. {
        let k = g.highlight;
        c.stroke_path(shape, 1., Paint::Linear {
            from: pt(b.x, b.y),
            to: pt(b.right(), b.bottom()),
            stops: vec![(0., Color::white(0.5 * k)), (0.45, Color::white(0.08 * k)), (1., Color::white(0.42 * k))],
        });
    }
}
