//! The ledge's silhouette: where it sits in the window, its outline and its hit test.
use toplark_gfx::*;
use toplark_model::{LedgeSide, Shape};

/// Transparent space around the body: room for the shadow and for spring overshoot.
pub const MARGIN: f32 = 28.;

/// How the ledge is placed. `k` is the user's size setting.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub side: LedgeSide,
    pub shape: Shape,
    pub k: f32,
}

/// Body size and outline before scaling by the user's size setting.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub flare: f32,
    /// Distance from the screen edge; negative when tucked away behind it.
    pub off: f32,
}

impl Frame {
    /// Window that fits this frame, rounded so small changes do not resize it.
    pub fn window(&self, p: Place) -> Size {
        let up = |v: f32| (v / 8.).ceil() * 8.;
        let (w, h, off) = (self.w * p.k, self.h * p.k, self.off.max(0.) * p.k);
        // At large sizes the curves reach further than the margin.
        let side = MARGIN.max(self.flare * p.k + 13.);
        match p.side {
            LedgeSide::Top => Size::new(up(w + 2. * side), up(h + off + MARGIN)),
            _ => Size::new(up(w + off + MARGIN), up(h + 2. * side)),
        }
    }
    /// The body in window coordinates.
    pub fn body(&self, p: Place, win: Size) -> Rect {
        let (w, h, off) = (self.w * p.k, self.h * p.k, self.off * p.k);
        match p.side {
            LedgeSide::Top => rect((win.w - w) / 2., off, w, h),
            LedgeSide::Left => rect(off, (win.h - h) / 2., w, h),
            LedgeSide::Right => rect(win.w - off - w, (win.h - h) / 2., w, h),
        }
    }
    pub fn path(&self, p: Place, win: Size) -> Path {
        let b = self.body(p, win);
        let r = self.radius * p.k;
        if p.shape == Shape::Floating {
            return Path::rrect(b, r);
        }
        let f = self.flare * p.k;
        match p.side {
            LedgeSide::Top => Path::ledge(b, f, r),
            // The outline is written for the top edge, so lay it on its side.
            LedgeSide::Left => {
                Path::ledge(rect(b.y, b.x, b.h, b.w), f, r).transformed(Transform::from_row(0., 1., 1., 0., 0., 0.))
            }
            LedgeSide::Right => Path::ledge(rect(b.y, win.w - b.right(), b.h, b.w), f, r)
                .transformed(Transform::from_row(0., 1., -1., 0., win.w, 0.)),
        }
    }
    /// Whether a window point is on the painted body: the curves at the edge and the round corners included.
    pub fn contains(&self, p: Place, win: Size, q: Point) -> bool {
        if q.x < 0. || q.y < 0. || q.x >= win.w || q.y >= win.h {
            return false;
        }
        let b = self.body(p, win);
        // Along the screen's edge, and away from it.
        let (u, v, len, depth) = match p.side {
            LedgeSide::Top => (q.x - b.x, q.y - b.y, b.w, b.h),
            LedgeSide::Left => (q.y - b.y, q.x - b.x, b.h, b.w),
            LedgeSide::Right => (q.y - b.y, b.right() - q.x, b.h, b.w),
        };
        let attached = p.shape == Shape::Edge;
        let f = (self.flare * p.k).min(depth);
        let r = (self.radius * p.k).min(len / 2.).min(if attached { (depth - f).max(0.) } else { depth / 2. });
        let lean = if attached && v < f { f - (f * f - (f - v) * (f - v)).max(0.).sqrt() } else { 0. };
        let side = u.min(len - u) + lean;
        let end = if attached { depth - v } else { v.min(depth - v) };
        if v < 0. || v >= depth || side < 0. {
            return false;
        }
        side >= r || end >= r || (r - side).powi(2) + (r - end).powi(2) <= r * r
    }
}

/// Soft shadow made of a few wide translucent strokes: far cheaper than blurring the whole card.
pub fn shadow(c: &mut Canvas, path: &Path, light: bool, strength: f32) {
    let a = if light { 0.022 } else { 0.05 } * strength;
    for w in [26., 17., 10., 4.] {
        c.stroke_path(path, w, Color::black(a));
    }
}

/// A frame whose every measure chases a target.
pub struct Morph([Spring; 5]);
impl Morph {
    pub fn new(f: Frame) -> Self {
        Morph(Self::parts(f).map(|v| Spring::new(v, SpringCfg::LEDGE)))
    }
    fn parts(f: Frame) -> [f32; 5] {
        [f.w, f.h, f.radius, f.flare, f.off]
    }
    fn frame(v: [f32; 5]) -> Frame {
        Frame { w: v[0].max(1.), h: v[1].max(1.), radius: v[2].max(0.), flare: v[3].max(0.), off: v[4] }
    }
    pub fn to(&mut self, f: Frame, cfg: SpringCfg) {
        for (s, v) in self.0.iter_mut().zip(Self::parts(f)) {
            s.to(v);
            s.cfg = cfg;
        }
    }
    pub fn finish(&mut self) {
        self.0.iter_mut().for_each(|s| s.jump(s.target));
    }
    /// Advances; true while moving.
    pub fn step(&mut self, dt: f32) -> bool {
        self.0.iter_mut().fold(false, |m, s| s.step(dt) | m)
    }
    pub fn now(&self) -> Frame {
        Self::frame(self.0.each_ref().map(|s| s.value))
    }
    pub fn target(&self) -> Frame {
        Self::frame(self.0.each_ref().map(|s| s.target))
    }
}
