//! Where each card stands in space for the three styles.
use toplark_gfx::*;
use toplark_model::AltTabStyle;
use std::f32::consts::TAU;

/// A card's place: offset from the middle of the screen (logical pixels, +z away from the
/// viewer), rotation about its vertical axis and in the plane, light and opacity.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub ry: f32,
    pub rz: f32,
    pub scale: f32,
    pub shade: f32,
    pub alpha: f32,
}

impl Pose {
    /// Projects a card of `size` to the screen `m`; `zoom` scales the whole scene.
    pub fn quad(&self, size: Size, m: Size, zoom: f32) -> [Point; 4] {
        let eye = m.w * 1.15;
        let (sy, cy) = self.ry.sin_cos();
        let (sz, cz) = self.rz.sin_cos();
        let (w, h) = (size.w / 2. * self.scale, size.h / 2. * self.scale);
        [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| {
            let (x, y) = (x * cz - y * sz, x * sz + y * cz);
            let (x, z) = (x * cy, x * sy);
            let k = eye / (eye + self.z + z).max(eye * 0.2) * zoom;
            pt(m.w / 2. + (self.x + x) * k, m.h * 0.45 + (self.y + y) * k)
        })
    }
}

/// Largest card a style shows at the front.
pub fn room(style: AltTabStyle, m: Size) -> Size {
    let (w, h) = match style {
        AltTabStyle::Ring => (0.46, 0.52),
        AltTabStyle::Fan => (0.42, 0.5),
        AltTabStyle::Flip3d => (0.5, 0.54),
    };
    Size::new(m.w * w, m.h * h)
}

/// Offset of card `i` from the current position on a loop of `n`, and its opacity. The loop's
/// seam lies half-way between two resting places, where a card fades out and in again.
fn around(i: usize, pos: f32, n: usize) -> (f32, f32) {
    let lo = -(((n - 1) / 2) as f32) - 0.5;
    let rel = (i as f32 - pos - lo).rem_euclid(n as f32) + lo;
    (rel, ((rel - lo).min(lo + n as f32 - rel) * 4.).clamp(0., 1.))
}

/// Cards to draw (a card may appear twice while it travels from the front to the back of the
/// Flip stack).
pub fn poses(style: AltTabStyle, n: usize, pos: f32, room: Size, m: Size) -> Vec<(usize, Pose)> {
    let mut v = vec![];
    for i in 0..n {
        let (rel, seam) = around(i, pos, n);
        match style {
            AltTabStyle::Ring => {
                // A few windows make an open arc, many close the circle.
                let turn = (TAU / n as f32).min(0.92);
                let a = rel * turn;
                let r = room.w * 0.78 / turn.sin().max(0.12);
                let depth = (1. - a.cos()) / 2.;
                v.push((i, Pose {
                    x: r * a.sin(),
                    y: -depth * r * 0.16,
                    z: 2. * r * depth,
                    ry: a.sin() * 0.95,
                    rz: 0.,
                    scale: 1.,
                    shade: 1. - 0.62 * depth.sqrt(),
                    // A closed circle has no seam.
                    alpha: if n as f32 * turn > TAU - 0.01 { 1. } else { seam },
                }));
            }
            AltTabStyle::Fan => {
                let d = rel.abs();
                let rz = rel * 0.15;
                let arm = room.h * 1.9;
                let near = (1. - d).clamp(0., 1.);
                let near = near * near * (3. - 2. * near);
                v.push((i, Pose {
                    x: arm * rz.sin() * 1.25,
                    y: arm * (1. - rz.cos()) + room.h * 0.09 * (1. - near),
                    z: d * m.w * 0.02,
                    ry: 0.,
                    rz,
                    scale: lerp(0.84, 1., near),
                    shade: 1. - 0.13 * d.min(4.),
                    alpha: (5.5 - d).clamp(0., 1.) * seam,
                }));
            }
            AltTabStyle::Flip3d => {
                let back = (i as f32 - pos).rem_euclid(n as f32);
                let place = |d: f32, alpha: f32| Pose {
                    x: m.w * (0.13 - 0.085 * d),
                    y: m.h * (0.07 - 0.06 * d),
                    z: m.w * 0.17 * d,
                    ry: -0.62,
                    rz: 0.,
                    scale: 1.,
                    shade: 1. - 0.08 * d.clamp(0., 7.),
                    alpha: alpha * (7.5 - d).clamp(0., 1.),
                };
                let over = back - (n as f32 - 1.);
                if over > 0. && n > 1 {
                    // Between the back and the front: leaving towards the viewer, arriving behind.
                    v.push((i, place(over - 1., over * over)));
                    v.push((i, place(back, 1. - over)));
                } else {
                    v.push((i, place(back, 1.)));
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_chosen_card_is_nearest() {
        for s in AltTabStyle::ALL {
            for n in 1..12 {
                let m = Size::new(1920., 1080.);
                let v = poses(*s, n, 0., room(*s, m), m);
                let front = v.iter().filter(|p| p.1.alpha > 0.5).min_by(|a, b| a.1.z.total_cmp(&b.1.z)).unwrap();
                assert_eq!(front.0, 0, "{s:?} {n}");
            }
        }
    }
}
