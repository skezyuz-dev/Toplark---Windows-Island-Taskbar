//! Perspective picture blit: the one thing the affine canvas cannot do.
use toplark_gfx::*;

/// 3x3 matrix, row by row.
type M = [f32; 9];

/// Maps the unit square onto `q` (top-left, top-right, bottom-right, bottom-left).
fn square_to_quad(q: &[Point; 4]) -> M {
    let [a, b, c, d] = *q;
    let (dx3, dy3) = (a.x - b.x + c.x - d.x, a.y - b.y + c.y - d.y);
    let (dx1, dy1, dx2, dy2) = (b.x - c.x, b.y - c.y, d.x - c.x, d.y - c.y);
    let det = dx1 * dy2 - dx2 * dy1;
    let (g, h) = if det.abs() < 1e-6 { (0., 0.) } else { ((dx3 * dy2 - dx2 * dy3) / det, (dx1 * dy3 - dx3 * dy1) / det) };
    [b.x - a.x + g * b.x, d.x - a.x + h * d.x, a.x, b.y - a.y + g * b.y, d.y - a.y + h * d.y, a.y, g, h, 1.]
}
fn invert(m: &M) -> Option<M> {
    let [a, b, c, d, e, f, g, h, i] = *m;
    let (x, y, z) = (e * i - f * h, f * g - d * i, d * h - e * g);
    let det = a * x + b * y + c * z;
    if !det.is_finite() || det.abs() < 1e-9 {
        return None;
    }
    let k = 1. / det;
    Some([x * k, (c * h - b * i) * k, (b * f - c * e) * k, y * k, (a * i - c * g) * k, (c * d - a * f) * k, z * k, (b * g - a * h) * k, (a * e - b * d) * k])
}

/// Whether `p` lies inside a convex quad.
pub fn inside(q: &[Point; 4], p: Point) -> bool {
    let side = |a: Point, b: Point| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let s: [f32; 4] = std::array::from_fn(|i| side(q[i], q[(i + 1) % 4]));
    s.iter().all(|v| *v >= 0.) || s.iter().all(|v| *v <= 0.)
}

/// The part of a drawn card that is surely opaque, for `hidden` in [`blit`]: the quad without the
/// band in which its corners (`corner`, as a share of width and height) are rounded.
pub fn core(q: &[Point; 4], corner: (f32, f32)) -> [Point; 4] {
    let m = square_to_quad(q);
    // A rounded corner of radius r stays inside an inset of 0.3 r.
    let (x, y) = (corner.0 * 0.3 + 0.004, corner.1 * 0.3 + 0.004);
    [(x, y), (1. - x, y), (1. - x, 1. - y), (x, 1. - y)].map(|(u, v)| {
        let z = 1. / (m[6] * u + m[7] * v + m[8]);
        pt((m[0] * u + m[1] * v + m[2]) * z, (m[3] * u + m[4] * v + m[5]) * z)
    })
}
/// Signed distance to each edge, positive inside, as linear functions of x and y.
fn edges(q: &[Point; 4]) -> [[f32; 3]; 4] {
    let mid = pt((q[0].x + q[2].x) / 2., (q[0].y + q[2].y) / 2.);
    std::array::from_fn(|i| {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let (nx, ny) = (a.y - b.y, b.x - a.x);
        let len = (nx * nx + ny * ny).sqrt().max(1e-3);
        let k = if nx * (mid.x - a.x) + ny * (mid.y - a.y) < 0. { -1. / len } else { 1. / len };
        [nx * k, ny * k, -(nx * a.x + ny * a.y) * k]
    })
}
/// Where on row `py` every edge is at least `d` away, inwards. Empty when start >= end.
fn span(edges: &[[f32; 3]; 4], py: f32, d: f32) -> (f32, f32) {
    let (mut a, mut b) = (f32::MIN, f32::MAX);
    for e in edges {
        let k = e[1] * py + e[2] - d;
        if e[0].abs() < 1e-6 {
            if k < 0. {
                return (0., 0.);
            }
        } else if e[0] > 0. {
            a = a.max(-k / e[0]);
        } else {
            b = b.min(-k / e[0]);
        }
    }
    (a, b)
}

/// Draws `img` onto the quad `q` (logical pixels, clockwise from the top-left corner). `shade`
/// darkens it, `alpha` fades it. Edges are antialiased; clips and transforms are ignored.
/// Pixels under the `hidden` quads are skipped: something opaque is drawn over them afterwards.
pub fn blit(c: &mut Canvas, img: &Image, q: &[Point; 4], shade: f32, alpha: f32, hidden: &[[Point; 4]]) {
    let s = c.scale();
    let q = q.map(|p| pt(p.x * s, p.y * s));
    if q.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) || alpha <= 0.004 {
        return;
    }
    let Some(inv) = invert(&square_to_quad(&q)) else { return };
    let (w, h) = (c.px_width() as usize, c.px_height() as usize);
    let lo = |f: fn(&Point) -> f32| q.iter().map(f).fold(f32::MAX, f32::min);
    let hi = |f: fn(&Point) -> f32| q.iter().map(f).fold(f32::MIN, f32::max);
    let (y0, y1) = ((lo(|p| p.y) - 1.).max(0.) as usize, (hi(|p| p.y) + 2.).clamp(0., h as f32) as usize);
    let (x0, x1) = ((lo(|p| p.x) - 1.).max(0.) as usize, (hi(|p| p.x) + 2.).clamp(0., w as f32) as usize);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let outline = edges(&q);
    let hidden: Vec<_> = hidden.iter().map(|h| edges(&h.map(|p| pt(p.x * s, p.y * s)))).collect();
    let (iw, ih) = (img.width() as usize, img.height() as usize);
    let src = img.data();
    let shade = (shade.clamp(0., 1.) * 256.) as u32;
    let row = |y: usize, out: &mut [u8]| {
        let py = y as f32 + 0.5;
        // Clip the row to the quad first so that empty pixels cost nothing.
        let (a, b) = span(&outline, py, -0.5);
        let end = (b + 1.).clamp(0., x1 as f32) as usize;
        let mut x = a.max(x0 as f32) as usize;
        // From here to there the pixel is wholly inside.
        let full = span(&outline, py, 0.5);
        let mut stop = 0;
        while x < end {
            if x >= stop {
                // Jump over what a nearer card covers, and note where the next one starts.
                stop = end;
                let mut to = x;
                for h in &hidden {
                    let (a, b) = span(h, py, 0.5);
                    let (a, b) = (a.max(0.).ceil() as usize, b.clamp(0., end as f32) as usize);
                    if a <= x && x < b {
                        to = to.max(b);
                    } else if a > x && a < b {
                        stop = stop.min(a);
                    }
                }
                if to > x {
                    (x, stop) = (to, 0);
                    continue;
                }
            }
            let px = x as f32 + 0.5;
            let at_x = x;
            x += 1;
            let cov = if px >= full.0 && px <= full.1 {
                alpha
            } else {
                let d = outline.iter().map(|e| e[0] * px + e[1] * py + e[2]).fold(f32::MAX, f32::min);
                (d + 0.5).clamp(0., 1.) * alpha
            };
            if cov <= 0.002 {
                continue;
            }
            let z = 1. / (inv[6] * px + inv[7] * py + inv[8]);
            let u = ((inv[0] * px + inv[1] * py + inv[2]) * z * iw as f32 - 0.5).clamp(0., (iw - 1) as f32);
            let v = ((inv[3] * px + inv[4] * py + inv[5]) * z * ih as f32 - 0.5).clamp(0., (ih - 1) as f32);
            let (ux, vy) = (u as usize, v as usize);
            let (fx, fy) = (((u - ux as f32) * 256.) as u32, ((v - vy as f32) * 256.) as u32);
            let i00 = (vy * iw + ux) * 4;
            let i10 = if ux + 1 < iw { i00 + 4 } else { i00 };
            let down = if vy + 1 < ih { iw * 4 } else { 0 };
            let k = (cov * 256.) as u32;
            // Two channels at a time in one integer, 8 bits apart.
            let get = |i: usize| {
                let p = u32::from_le_bytes([src[i], src[i + 1], src[i + 2], src[i + 3]]);
                (p & 0xff00ff, (p >> 8) & 0xff00ff)
            };
            let mix = |a: (u32, u32), b: (u32, u32), t: u32| {
                let one = |a: u32, b: u32| ((a * (256 - t) + b * t) >> 8) & 0xff00ff;
                (one(a.0, b.0), one(a.1, b.1))
            };
            let (rb, ga) = mix(mix(get(i00), get(i10), fx), mix(get(i00 + down), get(i10 + down), fx), fy);
            let (r, g, b, a) = (rb & 0xff, ga & 0xff, rb >> 16, ga >> 16);
            let o = &mut out[(at_x - x0) * 4..(at_x - x0) * 4 + 4];
            let ks = k * shade;
            if a * k == 255 * 256 {
                o.copy_from_slice(&[((r * shade) >> 8) as u8, ((g * shade) >> 8) as u8, ((b * shade) >> 8) as u8, 255]);
                continue;
            }
            // 8.8 fixed point from here on.
            let sa = a * k;
            let left = 65280 - sa.min(65280);
            for (s, d) in [r, g, b].into_iter().zip(o.iter_mut()) {
                *d = ((((s * ks) >> 8) + *d as u32 * left / 255 + 128) >> 8).min(255) as u8;
            }
            o[3] = ((sa + o[3] as u32 * left / 255 + 128) >> 8).min(255) as u8;
        }
    };
    let (row, stride) = (&row, w * 4);
    let area = &mut c.pixels_mut()[y0 * stride..y1 * stride];
    let rows = y1 - y0;
    // Full-screen pictures on a 4K monitor are worth splitting between cores.
    let jobs = if rows * (x1 - x0) > 250_000 { std::thread::available_parallelism().map_or(1, |n| n.get().min(4)) } else { 1 };
    let per = rows.div_ceil(jobs);
    std::thread::scope(|sc| {
        for (j, band) in area.chunks_mut(per * stride).enumerate() {
            let mut work = move || {
                for (i, line) in band.chunks_exact_mut(stride).enumerate() {
                    row(y0 + j * per + i, &mut line[x0 * 4..x1 * 4]);
                }
            };
            if jobs == 1 { work() } else { drop(sc.spawn(work)) }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn solid(w: u32, h: u32) -> Image {
        Image::from_rgba(w, h, [200, 100, 50, 255].repeat((w * h) as usize)).unwrap()
    }
    #[test]
    fn fills_the_quad_and_nothing_else() {
        let mut c = Canvas::new(100., 100., 1.);
        let q = [pt(20., 20.), pt(80., 30.), pt(80., 70.), pt(20., 80.)];
        blit(&mut c, &solid(8, 8), &q, 1., 1., &[]);
        let at = |c: &Canvas, x: usize, y: usize| c.pixels()[(y * 100 + x) * 4..][..4].to_vec();
        assert_eq!(at(&c, 50, 50), [200, 100, 50, 255]);
        assert_eq!(at(&c, 75, 22), [0, 0, 0, 0]);
        assert!(inside(&q, pt(50., 50.)) && !inside(&q, pt(75., 22.)));
        blit(&mut c, &solid(8, 8), &q, 0.5, 1., &[]);
        assert_eq!(at(&c, 50, 50)[0], 100);
        // Under a nearer card nothing changes; beside it the picture is drawn.
        blit(&mut c, &solid(8, 8), &q, 1., 1., &[core(&[pt(40., 0.), pt(60., 0.), pt(60., 99.), pt(40., 99.)], (0.1, 0.1))]);
        assert_eq!([at(&c, 50, 50)[0], at(&c, 35, 50)[0], at(&c, 70, 50)[0]], [100, 200, 200]);
    }
    #[test]
    fn odd_quads_do_not_panic() {
        let mut c = Canvas::new(40., 40., 2.);
        let i = solid(3, 5);
        for q in [
            [pt(0., 0.); 4],
            [pt(f32::NAN, 0.); 4],
            [pt(-900., -900.), pt(900., -900.), pt(900., 900.), pt(-900., 900.)],
            [pt(500., 500.), pt(600., 500.), pt(600., 600.), pt(500., 600.)],
        ] {
            blit(&mut c, &i, &q, 1., 1., &[]);
        }
    }
}
