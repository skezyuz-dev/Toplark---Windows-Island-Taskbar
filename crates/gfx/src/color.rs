/// Straight-alpha sRGB colour, components 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const WHITE: Color = Color { r: 1., g: 1., b: 1., a: 1. };
    pub const BLACK: Color = Color { r: 0., g: 0., b: 0., a: 1. };
    pub const CLEAR: Color = Color { r: 0., g: 0., b: 0., a: 0. };

    pub const fn hex(v: u32) -> Self {
        Color {
            r: ((v >> 16) & 255) as f32 / 255.,
            g: ((v >> 8) & 255) as f32 / 255.,
            b: (v & 255) as f32 / 255.,
            a: 1.,
        }
    }
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Color { r, g, b, a }
    }
    /// White at the given opacity.
    pub const fn white(a: f32) -> Self {
        Color { r: 1., g: 1., b: 1., a }
    }
    /// Black at the given opacity.
    pub const fn black(a: f32) -> Self {
        Color { r: 0., g: 0., b: 0., a }
    }
    /// Same colour with alpha replaced.
    pub const fn alpha(self, a: f32) -> Self {
        Color { a, ..self }
    }
    /// Same colour with alpha multiplied.
    pub fn fade(self, k: f32) -> Self {
        Color { a: self.a * k, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Self {
        let t = t.clamp(0., 1.);
        let l = |a: f32, b: f32| a + (b - a) * t;
        Color { r: l(self.r, o.r), g: l(self.g, o.g), b: l(self.b, o.b), a: l(self.a, o.a) }
    }
    pub fn luma(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }
    /// Mixed with just enough white to be readable as words on something dark.
    pub fn lifted(self, luma: f32) -> Self {
        let l = self.luma();
        if l < luma { self.mix(Color { a: self.a, ..Color::WHITE }, (luma - l) / (1. - l)) } else { self }
    }
    /// Parses `#rgb`, `#rrggbb` or `#rrggbbaa` (the `#` is optional).
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if !s.is_ascii() {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        match s.len() {
            3 => {
                let (r, g, b) = ((v >> 8) & 15, (v >> 4) & 15, v & 15);
                Some(Color::hex((r * 17) << 16 | (g * 17) << 8 | b * 17))
            }
            6 => Some(Color::hex(v)),
            8 => Some(Color::hex(v >> 8).alpha((v & 255) as f32 / 255.)),
            _ => None,
        }
    }
    pub fn to_hex(self) -> String {
        let q = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
        if self.a >= 0.999 {
            format!("#{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b))
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b), q(self.a))
        }
    }
    /// Hue in degrees, saturation and value in 0..=1.
    pub fn hsv(h: f32, s: f32, v: f32) -> Self {
        let h = h.rem_euclid(360.) / 60.;
        let c = v * s;
        let x = c * (1. - (h % 2. - 1.).abs());
        let (r, g, b) = match h as i32 {
            0 => (c, x, 0.),
            1 => (x, c, 0.),
            2 => (0., c, x),
            3 => (0., x, c),
            4 => (x, 0., c),
            _ => (c, 0., x),
        };
        let m = v - c;
        Color { r: r + m, g: g + m, b: b + m, a: 1. }
    }
    pub(crate) fn sk(self) -> tiny_skia::Color {
        let c = |v: f32| if v.is_finite() { v.clamp(0., 1.) } else { 0. };
        tiny_skia::Color::from_rgba(c(self.r), c(self.g), c(self.b), c(self.a))
            .unwrap_or(tiny_skia::Color::TRANSPARENT)
    }
}
