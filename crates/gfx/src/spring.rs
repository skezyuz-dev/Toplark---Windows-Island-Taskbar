/// Stiffness/damping of a spring (unit mass).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringCfg {
    pub stiffness: f32,
    pub damping: f32,
}
impl SpringCfg {
    /// Ledge open/close: quick with a touch of overshoot.
    pub const LEDGE: SpringCfg = SpringCfg { stiffness: 320., damping: 27. };
    /// Hover states and small moves: no overshoot.
    pub const SNAPPY: SpringCfg = SpringCfg { stiffness: 520., damping: 44. };
    /// Large, calm movement.
    pub const GENTLE: SpringCfg = SpringCfg { stiffness: 170., damping: 26. };
    /// Playful overshoot.
    pub const BOUNCY: SpringCfg = SpringCfg { stiffness: 380., damping: 20. };
}

/// A value that chases `target` with real spring physics, so it can be retargeted mid-flight.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub cfg: SpringCfg,
}
impl Spring {
    pub fn new(v: f32, cfg: SpringCfg) -> Self {
        Spring { value: v, velocity: 0., target: v, cfg }
    }
    pub fn to(&mut self, target: f32) {
        self.target = target;
    }
    pub fn jump(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.;
    }
    /// Advances by `dt` seconds; returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.settled() {
            self.value = self.target;
            self.velocity = 0.;
            return false;
        }
        let mut left = dt.clamp(0., 0.1);
        while left > 0. {
            let h = left.min(1. / 240.);
            let a = (self.target - self.value) * self.cfg.stiffness - self.velocity * self.cfg.damping;
            self.velocity += a * h;
            self.value += self.velocity * h;
            left -= h;
        }
        true
    }
    pub fn settled(&self) -> bool {
        let eps = 0.0005 * self.target.abs().max(1.);
        (self.target - self.value).abs() < eps && self.velocity.abs() < eps * 20.
    }
}

/// Fixed-duration 0..1 progress.
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    pub t: f32,
    pub duration: f32,
}
impl Tween {
    pub fn new(duration: f32) -> Self {
        Tween { t: 0., duration }
    }
    pub fn step(&mut self, dt: f32) -> bool {
        self.t = (self.t + dt / self.duration.max(0.001)).min(1.);
        self.t < 1.
    }
    pub fn done(&self) -> bool {
        self.t >= 1.
    }
}
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
pub fn ease_out(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
