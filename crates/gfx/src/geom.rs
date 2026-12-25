#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub w: f32,
    pub h: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Size {
    pub const fn new(w: f32, h: f32) -> Self {
        Size { w, h }
    }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn center(&self) -> Point {
        pt(self.x + self.w / 2., self.y + self.h / 2.)
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.right() && p.y < self.bottom()
    }
    /// Shrinks by `d` on every side (negative grows).
    pub fn inset(&self, d: f32) -> Rect {
        self.inset_xy(d, d)
    }
    pub fn inset_xy(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, (self.w - 2. * dx).max(0.), (self.h - 2. * dy).max(0.))
    }
    pub fn offset(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, self.w, self.h)
    }
    /// A `w`x`h` rectangle centred in this one.
    pub fn centered(&self, w: f32, h: f32) -> Rect {
        rect(self.x + (self.w - w) / 2., self.y + (self.h - h) / 2., w, h)
    }
    /// Cuts `w` off the left; returns (cut, rest).
    pub fn split_left(&self, w: f32) -> (Rect, Rect) {
        let w = w.min(self.w);
        (rect(self.x, self.y, w, self.h), rect(self.x + w, self.y, self.w - w, self.h))
    }
    /// Cuts `h` off the top; returns (cut, rest).
    pub fn split_top(&self, h: f32) -> (Rect, Rect) {
        let h = h.min(self.h);
        (rect(self.x, self.y, self.w, h), rect(self.x, self.y + h, self.w, self.h - h))
    }
    pub fn lerp(&self, o: &Rect, t: f32) -> Rect {
        let l = |a: f32, b: f32| a + (b - a) * t;
        rect(l(self.x, o.x), l(self.y, o.y), l(self.w, o.w), l(self.h, o.h))
    }
}

/// Corner radii: top-left, top-right, bottom-right, bottom-left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radii(pub f32, pub f32, pub f32, pub f32);
impl From<f32> for Radii {
    fn from(r: f32) -> Self {
        Radii(r, r, r, r)
    }
}

/// An immutable vector path in logical coordinates.
#[derive(Clone, Debug)]
pub struct Path(pub(crate) Option<tiny_skia::Path>);

#[derive(Default)]
pub struct PathBuilder(tiny_skia::PathBuilder);

/// Bezier circle constant.
const K: f32 = 0.552_284_8;

impl PathBuilder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn move_to(&mut self, x: f32, y: f32) -> &mut Self {
        self.0.move_to(x, y);
        self
    }
    pub fn line_to(&mut self, x: f32, y: f32) -> &mut Self {
        self.0.line_to(x, y);
        self
    }
    pub fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) -> &mut Self {
        self.0.quad_to(x1, y1, x, y);
        self
    }
    pub fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) -> &mut Self {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
        self
    }
    pub fn close(&mut self) -> &mut Self {
        self.0.close();
        self
    }
    /// Arc around `c`, angles in radians, 0 = 3 o'clock, clockwise positive. Starts a new
    /// contour when `connect` is false, otherwise lines to the arc's start.
    pub fn arc(&mut self, c: Point, r: f32, start: f32, sweep: f32, connect: bool) -> &mut Self {
        let n = (sweep.abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.) as i32;
        let d = sweep / n as f32;
        let k = 4. / 3. * (d / 4.).tan() * r;
        let p = |a: f32| (c.x + r * a.cos(), c.y + r * a.sin());
        let (x, y) = p(start);
        if connect {
            self.0.line_to(x, y);
        } else {
            self.0.move_to(x, y);
        }
        for i in 0..n {
            let a = start + d * i as f32;
            let b = a + d;
            let ((ax, ay), (bx, by)) = (p(a), p(b));
            self.0.cubic_to(
                ax - k * a.sin(),
                ay + k * a.cos(),
                bx + k * b.sin(),
                by - k * b.cos(),
                bx,
                by,
            );
        }
        self
    }
    pub fn build(&mut self) -> Path {
        Path(std::mem::take(&mut self.0).finish())
    }
}

impl Path {
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }
    pub fn rect(r: Rect) -> Path {
        Path::rrect(r, 0.)
    }
    pub fn circle(c: Point, r: f32) -> Path {
        Path::rrect(rect(c.x - r, c.y - r, r * 2., r * 2.), r)
    }
    pub fn rrect(b: Rect, radii: impl Into<Radii>) -> Path {
        let mut p = PathBuilder::new();
        if b.w <= 0. || b.h <= 0. {
            return Path(None);
        }
        let m = b.w.min(b.h) / 2.;
        let Radii(tl, tr, br, bl) = radii.into();
        let c = |r: f32| r.clamp(0., m);
        let (tl, tr, br, bl) = (c(tl), c(tr), c(br), c(bl));
        let (l, t, r, bo) = (b.x, b.y, b.right(), b.bottom());
        let q = 1. - K;
        p.move_to(l + tl, t).line_to(r - tr, t);
        if tr > 0. {
            p.cubic_to(r - tr * q, t, r, t + tr * q, r, t + tr);
        }
        p.line_to(r, bo - br);
        if br > 0. {
            p.cubic_to(r, bo - br * q, r - br * q, bo, r - br, bo);
        }
        p.line_to(l + bl, bo);
        if bl > 0. {
            p.cubic_to(l + bl * q, bo, l, bo - bl * q, l, bo - bl);
        }
        p.line_to(l, t + tl);
        if tl > 0. {
            p.cubic_to(l, t + tl * q, l + tl * q, t, l + tl, t);
        }
        p.close().build()
    }
    /// The ledge silhouette: `body` hangs from the edge at its top. Its two top corners curve
    /// *outwards* by `flare` into the screen's edge, the far corners are round.
    pub fn ledge(body: Rect, flare: f32, radius: f32) -> Path {
        let f = flare.min(body.h);
        let r = radius.min(body.w / 2.).min((body.h - f).max(0.));
        let (l, t, rt, b) = (body.x, body.y, body.right(), body.bottom());
        let q = 1. - K;
        PathBuilder::new()
            .move_to(l - f, t)
            .line_to(rt + f, t)
            .cubic_to(rt + f * q, t, rt, t + f * q, rt, t + f)
            .line_to(rt, b - r)
            .cubic_to(rt, b - r * q, rt - r * q, b, rt - r, b)
            .line_to(l + r, b)
            .cubic_to(l + r * q, b, l, b - r * q, l, b - r)
            .line_to(l, t + f)
            .cubic_to(l, t + f * q, l - f * q, t, l - f, t)
            .close()
            .build()
    }
    pub fn transformed(&self, t: tiny_skia::Transform) -> Path {
        Path(self.0.clone().and_then(|p| p.transform(t)))
    }
    pub fn bounds(&self) -> Rect {
        self.0.as_ref().map_or(Rect::default(), |p| {
            let b = p.bounds();
            rect(b.x(), b.y(), b.width(), b.height())
        })
    }
}
impl From<Rect> for Size {
    fn from(r: Rect) -> Size {
        Size::new(r.w, r.h)
    }
}
