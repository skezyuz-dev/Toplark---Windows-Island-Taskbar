//! Bar geometry. Layout is written once in (u, v): `u` runs along the screen edge, `v` away from
//! it. `Geo` turns that into window coordinates for whichever side the bar is on.
use toplark_gfx::*;
use toplark_model::{BarSide, Shape};

/// Gap between a floating bar and the screen edge.
pub const GAP: f32 = 8.;
pub const LIP: f32 = 0.5;
/// Room for a tooltip above a bottom bar, and beside a side bar.
const TIP: f32 = 42.;
const TIP_SIDE: f32 = 250.;
/// Height of the strip that brings a hidden bar back.
pub const TRIGGER: f32 = 2.;

#[derive(Clone, Copy, Debug)]
pub struct Geo {
    pub side: BarSide,
    pub floating: bool,
    /// Bar thickness at rest.
    pub h: f32,
    /// App icon size at rest.
    pub icon: f32,
    /// Window extent along the edge.
    pub len: f32,
    /// Window extent away from the edge.
    pub depth: f32,
    /// Bar extent along the edge.
    pub a: f32,
    pub b: f32,
    /// Outward bulge that follows magnified icons: centre, height, reach.
    pub bulge: (f32, f32, f32),
    /// How far the bar has slid off the screen (auto-hide).
    pub slide: f32,
    /// Rounder ends, for the Soft finish.
    pub soft: bool,
}
impl Default for Geo {
    fn default() -> Self {
        Geo::new(BarSide::Bottom, Shape::Edge, 44.)
    }
}

/// Smooth bump: 1 at 0, 0 from 1 on, flat at both ends.
pub fn bump(x: f32) -> f32 {
    if x.abs() >= 1. { 0. } else { (x * std::f32::consts::FRAC_PI_2).cos().powi(2) }
}

impl Geo {
    pub fn new(side: BarSide, shape: Shape, height: f32) -> Geo {
        let h = if height.is_finite() { height.clamp(36., 72.) } else { 44. };
        let icon = (h * 0.55).round();
        Geo { side, floating: shape == Shape::Floating, h, icon, len: 0., depth: 0., a: 0., b: 0., bulge: (0., 0., 1.), slide: 0., soft: false }
    }
    pub fn vertical(&self) -> bool {
        self.side != BarSide::Bottom
    }
    pub fn gap(&self) -> f32 {
        if self.floating { GAP } else { 0. }
    }
    pub fn radius(&self) -> f32 {
        match (self.floating, self.soft) {
            (true, true) => self.h * 0.42,
            (false, true) => 16.,
            (true, false) => 9.,
            _ => 7.,
        }
    }
    /// Empty space between the bar's ends and its first and last item.
    pub fn pad(&self) -> f32 {
        if self.floating { 10. } else if self.soft { 11. } else { 8. }
    }
    /// Depth the window needs for the bar, magnified icons, and either a tooltip or a popup.
    pub fn set_depth(&mut self, zoom: f32, popup: f32) {
        let tip = if self.vertical() { TIP_SIDE } else { TIP };
        self.depth = (self.gap() + self.h + self.icon * (zoom - 1.) + tip.max(popup)).ceil();
    }
    pub fn window(&self) -> Size {
        if self.vertical() { Size::new(self.depth, self.len) } else { Size::new(self.len, self.depth) }
    }
    pub fn point(&self, u: f32, v: f32) -> Point {
        let v = v - self.slide;
        match self.side {
            BarSide::Bottom => pt(u, self.depth - v),
            BarSide::Left => pt(v, u),
            BarSide::Right => pt(self.depth - v, u),
        }
    }
    /// Inverse of [`Geo::point`], without the slide: 0 is the screen edge.
    pub fn uv(&self, p: Point) -> (f32, f32) {
        match self.side {
            BarSide::Bottom => (p.x, self.depth - p.y),
            BarSide::Left => (p.y, p.x),
            BarSide::Right => (p.y, self.depth - p.x),
        }
    }
    pub fn rect(&self, u: f32, v: f32, du: f32, dv: f32) -> Rect {
        let (p, q) = (self.point(u, v), self.point(u + du, v + dv));
        rect(p.x.min(q.x), p.y.min(q.y), (p.x - q.x).abs(), (p.y - q.y).abs())
    }
    /// A `w`x`h` box (window axes) centred on (u, v).
    pub fn centered(&self, u: f32, v: f32, w: f32, h: f32) -> Rect {
        let p = self.point(u, v);
        rect(p.x - w / 2., p.y - h / 2., w, h)
    }
    /// How far the outline stands out at `u`.
    pub fn off(&self, u: f32) -> f32 {
        let (c, h, r) = self.bulge;
        h * bump((u - c) / r.max(1.))
    }
    pub fn top(&self, u: f32) -> f32 {
        self.gap() + self.h + self.off(u)
    }
    /// Whether (u, v) is on the bar. The gap below a floating bar counts: pushing the pointer
    /// against the screen edge must reach the buttons.
    pub fn contains(&self, u: f32, v: f32) -> bool {
        u >= self.a && u < self.b && v >= -1. && v < self.top(u)
    }

    pub fn outline(&self) -> Path {
        let mut pb = PathBuilder::new();
        let r = self.radius();
        let (a, b, g) = (self.a, self.b, self.gap());
        let q = 1. - 0.552_284_8;
        let p = |u: f32, v: f32| self.point(u, v);
        let cubic = |pb: &mut PathBuilder, c1: Point, c2: Point, e: Point| {
            pb.cubic_to(c1.x, c1.y, c2.x, c2.y, e.x, e.y);
        };
        if self.floating {
            let s = p(a + r, g);
            pb.move_to(s.x, s.y);
            cubic(&mut pb, p(a + r * q, g), p(a, g + r * q), p(a, g + r));
        } else {
            // Starts below the screen edge so that no border shows along it.
            let (s, e) = (p(a - LIP, -3. + self.slide.min(0.)), p(a - LIP, 0.));
            pb.move_to(s.x, s.y).line_to(e.x, e.y);
            cubic(&mut pb, p(a - LIP * q, 0.), p(a, LIP * q), p(a, LIP));
        }
        let ta = self.top(a + r);
        let e = p(a, ta - r);
        pb.line_to(e.x, e.y);
        cubic(&mut pb, p(a, ta - r * q), p(a + r * q, ta), p(a + r, ta));
        if self.bulge.1 > 0.05 {
            let mut u = a + r;
            while u < b - r {
                let e = p(u, self.top(u));
                pb.line_to(e.x, e.y);
                u += 3.;
            }
        }
        let tb = self.top(b - r);
        let e = p(b - r, tb);
        pb.line_to(e.x, e.y);
        cubic(&mut pb, p(b - r * q, tb), p(b, tb - r * q), p(b, tb - r));
        if self.floating {
            let e = p(b, g + r);
            pb.line_to(e.x, e.y);
            cubic(&mut pb, p(b, g + r * q), p(b - r * q, g), p(b - r, g));
        } else {
            let e = p(b, LIP);
            pb.line_to(e.x, e.y);
            cubic(&mut pb, p(b, LIP * q), p(b + LIP * q, 0.), p(b + LIP, 0.));
            let e = p(b + LIP, -3.);
            pb.line_to(e.x, e.y);
        }
        pb.close();
        pb.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sides_round_trip() {
        for side in [BarSide::Bottom, BarSide::Left, BarSide::Right] {
            let mut g = Geo::new(side, Shape::Floating, 44.);
            g.set_depth(1.3, 0.);
            g.len = 600.;
            (g.a, g.b) = (50., 550.);
            let p = g.point(120., 20.);
            assert_eq!(g.uv(p), (120., 20.));
            assert!(g.contains(120., 20.) && !g.contains(40., 20.) && !g.contains(120., 70.));
            let r = g.rect(100., 10., 40., 20.);
            assert!(r.contains(p) && r.w * r.h == 800.);
            assert!(!g.outline().is_empty());
        }
    }
}
