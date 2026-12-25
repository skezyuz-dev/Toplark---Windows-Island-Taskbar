//! Where windows go. Pure arithmetic in physical pixels, so it can be tested anywhere.
use toplark_model::{BarSide, LedgeSide};

/// A rectangle in physical pixels on the virtual desktop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Px {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Px {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Px {
        Px { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn grow(&self, d: i32) -> Px {
        Px::new(self.x - d, self.y - d, self.w + 2 * d, self.h + 2 * d)
    }
    pub fn intersect(&self, o: &Px) -> Px {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Px::new(x, y, (self.right().min(o.right()) - x).max(0), (self.bottom().min(o.bottom()) - y).max(0))
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    /// `\\.\DISPLAY1`
    pub name: String,
    pub rect: Px,
    /// Without taskbars.
    pub work: Px,
    pub scale: f32,
    pub hz: u32,
    pub primary: bool,
}
impl Monitor {
    pub fn px(&self, logical: f32) -> i32 {
        (logical * self.scale).round() as i32
    }
}

/// Index of the monitor that contains the point, else the nearest one.
pub fn monitor_at(mons: &[Monitor], x: i32, y: i32) -> usize {
    let dist = |r: &Px| {
        let dx = (r.x - x).max(x - r.right() + 1).max(0) as i64;
        let dy = (r.y - y).max(y - r.bottom() + 1).max(0) as i64;
        dx * dx + dy * dy
    };
    mons.iter().enumerate().min_by_key(|(_, m)| dist(&m.rect)).map_or(0, |(i, _)| i)
}

pub fn ledge(m: &Monitor, w: i32, h: i32, side: LedgeSide) -> (i32, i32) {
    let r = &m.rect;
    match side {
        LedgeSide::Top => (r.x + (r.w - w) / 2, r.y),
        LedgeSide::Left => (r.x, r.y + (r.h - h) / 2),
        LedgeSide::Right => (r.right() - w, r.y + (r.h - h) / 2),
    }
}

pub fn bar(m: &Monitor, w: i32, h: i32, side: BarSide) -> (i32, i32) {
    let r = &m.rect;
    match side {
        BarSide::Bottom => (r.x + (r.w - w) / 2, r.bottom() - h),
        BarSide::Left => (r.x, r.y + (r.h - h) / 2),
        BarSide::Right => (r.right() - w, r.y + (r.h - h) / 2),
    }
}

/// Start sits next to the bar, `inset` in from the bar's edge of the screen.
pub fn start(m: &Monitor, w: i32, h: i32, side: BarSide, inset: i32) -> (i32, i32) {
    let r = &m.rect;
    let (x, y) = match side {
        BarSide::Bottom => (r.x + (r.w - w) / 2, r.bottom() - inset - h),
        BarSide::Left => (r.x + inset, r.y + (r.h - h) / 2),
        BarSide::Right => (r.right() - inset - w, r.y + (r.h - h) / 2),
    };
    clamp(r, x, y, w, h)
}

pub fn palette(m: &Monitor, w: i32, h: i32) -> (i32, i32) {
    let r = &m.rect;
    clamp(r, r.x + (r.w - w) / 2, r.y + r.h * 18 / 100, w, h)
}

pub fn centered(m: &Monitor, w: i32, h: i32) -> (i32, i32) {
    clamp(&m.work, m.work.x + (m.work.w - w) / 2, m.work.y + (m.work.h - h) / 2, w, h)
}

/// Keeps a `w`x`h` box inside `r`; the top-left corner wins when it does not fit.
pub fn clamp(r: &Px, x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
    (x.min(r.right() - w).max(r.x), y.min(r.bottom() - h).max(r.y))
}

/// Popup menus: below the anchor when there is room, else above; left edges aligned.
/// `pad` is the transparent margin the scene keeps for its shadow.
pub fn menu(m: &Monitor, anchor: Px, w: i32, h: i32, pad: i32) -> (i32, i32) {
    let r = &m.rect;
    let below = anchor.bottom() - pad;
    let above = anchor.y - h + pad;
    let room_below = below + h - pad <= r.bottom();
    let y = if room_below || (anchor.y - r.y) < (r.bottom() - anchor.bottom()) { below } else { above };
    clamp(&r.grow(pad), anchor.x - pad, y, w, h)
}

/// Previews are centred on the button, on the side away from the bar.
pub fn preview(m: &Monitor, anchor: Px, w: i32, h: i32, side: BarSide, gap: i32) -> (i32, i32) {
    let (x, y) = match side {
        BarSide::Bottom => (anchor.x + (anchor.w - w) / 2, anchor.y - gap - h),
        BarSide::Left => (anchor.right() + gap, anchor.y + (anchor.h - h) / 2),
        BarSide::Right => (anchor.x - gap - w, anchor.y + (anchor.h - h) / 2),
    };
    clamp(&m.rect, x, y, w, h)
}

/// Pulls a dragged box to screen edges (with `margin`) and to its neighbours (edge to edge with
/// `margin`, or aligned) when it comes within `reach`.
pub fn snap(b: Px, area: &Px, others: &[Px], margin: i32, reach: i32) -> (i32, i32) {
    let mut xs = vec![area.x + margin, area.right() - margin - b.w, area.x + (area.w - b.w) / 2];
    let mut ys = vec![area.y + margin, area.bottom() - margin - b.h, area.y + (area.h - b.h) / 2];
    for o in others {
        // Only neighbours that are close on the other axis matter; far ones would feel random.
        if b.y < o.bottom() + 4 * reach && o.y < b.bottom() + 4 * reach {
            xs.extend([o.x, o.right() - b.w, o.right() + margin, o.x - margin - b.w]);
        }
        if b.x < o.right() + 4 * reach && o.x < b.right() + 4 * reach {
            ys.extend([o.y, o.bottom() - b.h, o.bottom() + margin, o.y - margin - b.h]);
        }
    }
    let pull = |v: i32, c: &[i32]| {
        c.iter().copied().filter(|t| (t - v).abs() <= reach).min_by_key(|t| (t - v).abs()).unwrap_or(v)
    };
    (pull(b.x, &xs), pull(b.y, &ys))
}

/// Takes colour and some strength out of premultiplied RGBA pixels; `f` from 0 (nothing) to 1.
pub fn quieten(px: &mut [u8], f: f32) {
    let (mix, keep) = ((f * 256.) as u32, ((1. - 0.22 * f) * 256.) as u32);
    for p in px.chunks_exact_mut(4).filter(|p| p[3] != 0) {
        let grey = (p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) >> 8;
        for c in &mut p[..3] {
            *c = (((*c as u32 * (256 - mix) + grey * mix) >> 8) * keep >> 8) as u8;
        }
        p[3] = (p[3] as u32 * keep >> 8) as u8;
    }
}

/// `b` itself when it covers none of `taken`, else the closest place inside `area` that is free.
/// Windows may touch: `slack` is how much of their transparent margins may overlap.
pub fn nearest_free(b: Px, area: &Px, taken: &[Px], slack: i32) -> (i32, i32) {
    let free = |x: i32, y: i32| {
        taken.iter().all(|t| x + b.w - slack <= t.x || t.right() - slack <= x || y + b.h - slack <= t.y || t.bottom() - slack <= y)
    };
    if free(b.x, b.y) {
        return (b.x, b.y);
    }
    let (mut xs, mut ys) = (vec![b.x], vec![b.y]);
    for t in taken {
        xs.extend([t.x - b.w + slack, t.right() - slack]);
        ys.extend([t.y - b.h + slack, t.bottom() - slack]);
    }
    let inside = |x: i32, y: i32| x >= area.x - slack && y >= area.y - slack && x + b.w <= area.right() + slack && y + b.h <= area.bottom() + slack;
    let all = xs.iter().flat_map(|x| ys.iter().map(move |y| (*x, *y)));
    all.filter(|p| inside(p.0, p.1) && free(p.0, p.1))
        .min_by_key(|p| (p.0 - b.x).unsigned_abs() + (p.1 - b.y).unsigned_abs())
        .unwrap_or((b.x, b.y))
}

/// A place for a new `w`x`h` widget: top right, else further down, else further left. Falls back to
/// the top-right corner when the screen is full.
pub fn free_spot(area: &Px, w: i32, h: i32, taken: &[Px], margin: i32) -> (i32, i32) {
    let step = margin.max(8);
    let (right, top) = (area.right() - margin - w, area.y + margin);
    let mut x = right;
    while x >= area.x + margin {
        let mut y = top;
        while y + h + margin <= area.bottom() {
            let b = Px::new(x, y, w, h).grow(margin / 2);
            match taken.iter().filter(|t| !b.intersect(t).is_empty()).map(|t| t.bottom()).max() {
                None => return (x, y),
                // Straight to below what is in the way.
                Some(bottom) => y = (bottom + margin).max(y + 1),
            }
        }
        x -= step;
    }
    clamp(area, right, top, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_widgets_make_room() {
        let area = Px::new(0, 0, 1000, 800);
        let taken = [Px::new(100, 100, 200, 100)];
        assert_eq!(nearest_free(Px::new(500, 500, 200, 100), &area, &taken, 0), (500, 500));
        assert_eq!(nearest_free(Px::new(120, 180, 200, 100), &area, &taken, 0), (120, 200));
        assert_eq!(nearest_free(Px::new(280, 100, 200, 100), &area, &taken, 24), (280, 100));
        // No room at all: stay where the user put it.
        assert_eq!(nearest_free(Px::new(5, 5, 200, 100), &area, &[area], 0), (5, 5));
    }

    fn mon() -> Monitor {
        Monitor {
            name: "A".into(),
            rect: Px::new(0, 0, 1920, 1080),
            work: Px::new(0, 0, 1920, 1036),
            scale: 1.,
            hz: 60,
            primary: true,
        }
    }

    #[test]
    fn finds_nearest_monitor() {
        let a = mon();
        let b = Monitor { rect: Px::new(1920, 200, 1280, 720), primary: false, ..mon() };
        let m = [a, b];
        assert_eq!(monitor_at(&m, 10, 10), 0);
        assert_eq!(monitor_at(&m, 2000, 300), 1);
        assert_eq!(monitor_at(&m, 2100, 150), 1);
        assert_eq!(monitor_at(&m, -500, 2000), 0);
        assert_eq!(monitor_at(&[], 0, 0), 0);
    }

    #[test]
    fn menus_stay_on_screen_and_flip() {
        let m = mon();
        let (x, y) = menu(&m, Px::new(100, 100, 30, 30), 200, 300, 0);
        assert_eq!((x, y), (100, 130));
        let (x, y) = menu(&m, Px::new(1900, 1050, 20, 20), 200, 300, 0);
        assert_eq!((x, y), (1720, 750));
        // Taller than the screen: the top stays visible.
        assert_eq!(menu(&m, Px::new(0, 500, 1, 1), 200, 2000, 0).1, 0);
    }

    #[test]
    fn snapping_prefers_the_nearest_line() {
        let area = Px::new(0, 0, 1920, 1080);
        assert_eq!(snap(Px::new(20, 600, 200, 100), &area, &[], 16, 10), (16, 600));
        let other = Px::new(300, 100, 200, 100);
        assert_eq!(snap(Px::new(520, 106, 200, 100), &area, &[other], 16, 10), (516, 100));
        assert_eq!(snap(Px::new(700, 700, 200, 100), &area, &[other], 16, 10), (700, 700));
    }

    #[test]
    fn new_widgets_avoid_others() {
        let area = Px::new(0, 0, 1000, 800);
        assert_eq!(free_spot(&area, 200, 100, &[], 20), (780, 20));
        let a = Px::new(700, 0, 300, 150);
        assert_eq!(free_spot(&area, 200, 100, &[a], 20), (780, 170));
        // The right-hand side is full from top to bottom.
        let (x, y) = free_spot(&area, 200, 100, &[Px::new(700, 0, 300, 800)], 20);
        assert!(x + 200 < 700 && y == 20, "{x} {y}");
        assert_eq!(free_spot(&area, 200, 100, &[area], 20), (780, 20));
        assert_eq!(free_spot(&area, 2000, 100, &[], 20), (0, 20));
    }

    #[test]
    fn sides() {
        let m = mon();
        assert_eq!(ledge(&m, 200, 40, LedgeSide::Top), (860, 0));
        assert_eq!(ledge(&m, 40, 200, LedgeSide::Right), (1880, 440));
        assert_eq!(bar(&m, 1920, 44, BarSide::Bottom), (0, 1036));
        assert_eq!(start(&m, 600, 700, BarSide::Bottom, 56), (660, 324));
    }
}
