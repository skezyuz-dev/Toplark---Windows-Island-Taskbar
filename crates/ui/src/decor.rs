use toplark_gfx::*;
use toplark_model::{Decor, Theme};

/// Theme particles (leaves, embers, snow...). Deterministic, allocation-free per frame.
#[derive(Default)]
pub struct Particles {
    t: f32,
}
fn hash(i: u32, k: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B1) ^ k.wrapping_mul(0x85EB_CA77);
    x ^= x >> 15;
    x = x.wrapping_mul(0xC2B2_AE3D);
    x ^= x >> 13;
    (x & 0xffff) as f32 / 65535.
}
impl Particles {
    /// Returns true if the decor moves and wants frames.
    pub fn update(&mut self, dt: f32, theme: &Theme) -> bool {
        self.t += dt;
        theme.decor != Decor::None
    }
    /// Draws inside `r`; clip to the surface shape first.
    pub fn draw(&self, c: &mut Canvas, r: Rect, theme: &Theme) {
        let n = ((r.w * r.h) / 7000.).clamp(3., 40.) as u32;
        let a = theme.accent;
        for i in 0..n {
            let (h1, h2, h3, h4) = (hash(i, 1), hash(i, 2), hash(i, 3), hash(i, 4));
            let fall = |speed: f32| {
                let y = (h2 + self.t * speed * (0.6 + h3 * 0.8)).fract();
                pt(r.x + h1 * r.w + (self.t * 0.9 + h4 * 6.3).sin() * 9., r.y - 8. + y * (r.h + 16.))
            };
            match theme.decor {
                Decor::None => return,
                Decor::Leaves => {
                    let p = fall(0.04);
                    let s = 4. + h3 * 3.;
                    c.scoped(|c| {
                        c.transform(Transform::from_rotate_at((self.t * 22. * (h4 - 0.5) + h1 * 360.) % 360., p.x, p.y));
                        let leaf = PathBuilder::new().move_to(p.x - s, p.y).quad_to(p.x, p.y - s * 0.95, p.x + s, p.y).quad_to(p.x, p.y + s * 0.95, p.x - s, p.y).close().build();
                        c.fill_path(&leaf, a.alpha(0.3));
                        c.line(pt(p.x - s * 1.35, p.y), pt(p.x + s * 0.6, p.y), 0.7, a.alpha(0.5));
                    });
                }
                Decor::Snow => {
                    let p = fall(0.07);
                    c.fill_circle(p, 0.8 + h3 * 1.5, Color::white(0.35 + h4 * 0.4));
                }
                Decor::Embers => {
                    let y = (h2 + self.t * 0.05 * (0.5 + h3)).fract();
                    let p = pt(r.x + h1 * r.w + (self.t * 1.3 + h4 * 6. + y * 5.).sin() * 7., r.bottom() - y * r.h);
                    let s = (0.8 + h3 * 1.5) * (1. - y * 0.6);
                    c.fill_circle(p, s * 2.6, a.alpha(0.1 * (1. - y)));
                    c.fill_circle(p, s, a.mix(Color::hex(0xffd27a), h4 * 0.6).alpha(0.85 * (1. - y)));
                }
                Decor::Stars => {
                    let p = pt(r.x + h1 * r.w, r.y + h2 * r.h);
                    let k = ((self.t * (0.7 + h3) + h4 * 6.3).sin() * 0.5 + 0.5).powi(2);
                    let s = (2. + h3 * 3.) * (0.4 + k * 0.6);
                    let path = PathBuilder::new()
                        .move_to(p.x, p.y - s)
                        .quad_to(p.x, p.y, p.x + s, p.y)
                        .quad_to(p.x, p.y, p.x, p.y + s)
                        .quad_to(p.x, p.y, p.x - s, p.y)
                        .quad_to(p.x, p.y, p.x, p.y - s)
                        .close()
                        .build();
                    c.fill_path(&path, a.alpha(0.15 + 0.6 * k));
                }
                Decor::Glow => {
                    if i >= 5 {
                        return;
                    }
                    let p = pt(
                        r.x + r.w * (0.5 + 0.45 * (self.t * 0.12 * (0.5 + h1) + h2 * 6.3).sin()),
                        r.y + r.h * (0.5 + 0.45 * (self.t * 0.1 * (0.5 + h3) + h4 * 6.3).cos()),
                    );
                    let rad = 28. + 26. * h3;
                    c.fill_circle(p, rad, Paint::Radial { center: p, radius: rad, stops: vec![(0., a.alpha(0.2)), (1., a.alpha(0.))] });
                }
                Decor::Streaks => {
                    let x = (h1 + self.t * 0.035 * (0.4 + h3)).fract();
                    let len = 14. + h4 * 46.;
                    let y = r.y + h2 * r.h;
                    let px = r.x - len + x * (r.w + len);
                    c.fill_rrect(
                        rect(px, y, len, 0.8 + h3 * 0.8),
                        1.,
                        Paint::horizontal(rect(px, y, len, 1.), a.alpha(0.), a.alpha(0.12 + 0.35 * h3)),
                    );
                }
            }
        }
    }
}
