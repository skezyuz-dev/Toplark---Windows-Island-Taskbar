//! Weather pictures and the moon, drawn from shapes.
use chrono::{DateTime, Utc};
use toplark_gfx::*;
use toplark_model::Sky;
use std::f32::consts::{PI, TAU};

pub(crate) fn sky_name(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "Sunny",
        Sky::Clear => "Clear",
        Sky::PartlyCloudy => "Partly cloudy",
        Sky::Cloudy => "Cloudy",
        Sky::Fog => "Fog",
        Sky::Drizzle => "Drizzle",
        Sky::Rain => "Rain",
        Sky::Snow => "Snow",
        Sky::Storm => "Thunderstorm",
    }
}

/// Weather picture. With `mono` everything is drawn in one colour, for text-only widgets.
pub(crate) fn sky_art(c: &mut Canvas, r: Rect, sky: Sky, day: bool, mono: Option<Color>) {
    let s = r.w.min(r.h);
    let b = r.centered(s, s);
    let u = s / 24.;
    let at = |x: f32, y: f32| pt(b.x + x * u, b.y + y * u);
    let sun_col = mono.unwrap_or(Color::hex(0xffc65c));
    let moon_col = mono.unwrap_or(Color::hex(0xf0e6d0));
    let cloud_col = mono.unwrap_or(Color::hex(0xf5ecdd));
    let drop_col = mono.unwrap_or(Color::hex(0x8fc0dd));
    let light = |c: &mut Canvas, p: Point, k: f32| {
        if day {
            sun(c, p, k * u, sun_col);
        } else {
            crescent(c, p, k * 1.5 * u, moon_col);
        }
    };
    let cloud = |c: &mut Canvas, dx: f32, dy: f32, k: f32| {
        let p = cloud_path(at(dx, dy), k * u);
        // In one colour the cloud would merge with the sun behind it: cut a gap first.
        let bottom = cloud_col.mix(Color::hex(0xc9bda9), if mono.is_some() { 0. } else { 1. });
        c.fill_path(&p, Paint::vertical(p.bounds(), cloud_col, bottom));
    };
    match sky {
        Sky::Clear => light(c, at(12., 12.), 5.2),
        Sky::PartlyCloudy if mono.is_some() => {
            c.scoped(|c| {
                // Keep the light out of the cloud's surroundings.
                let hole = cloud_path(at(-0.6, 8.0), 1.12 * u);
                let clip = PathBuilder::new().move_to(b.x - s, b.y - s).line_to(b.right() + s, b.y - s).line_to(b.right() + s, hole.bounds().y + 6. * u).line_to(b.x - s, hole.bounds().y + 2.4 * u).close().build();
                c.clip_path(&clip);
                light(c, at(15.2, 7.6), 3.9);
            });
            cloud(c, 1., 9.4, 0.86);
        }
        Sky::PartlyCloudy => {
            light(c, at(15., 8.2), 4.1);
            cloud(c, 1., 8.6, 0.9);
        }
        Sky::Cloudy => {
            if mono.is_none() {
                let p = cloud_path(at(8.4, 3.2), 0.62 * u);
                c.fill_path(&p, Color::hex(0xa89c8a));
            }
            cloud(c, 1.4, 6., 0.92);
        }
        Sky::Fog => {
            cloud(c, 2.6, 1.6, 0.8);
            for (i, (x0, x1)) in [(3., 19.), (6., 21.5), (4., 17.)].iter().enumerate() {
                let y = 17.4 + i as f32 * 2.7;
                c.line(at(*x0, y), at(*x1, y), 1.3 * u, cloud_col.fade(0.85 - 0.2 * i as f32));
            }
        }
        Sky::Drizzle | Sky::Rain => {
            cloud(c, 1.8, 2., 0.88);
            let heavy = sky == Sky::Rain;
            let len = if heavy { 3.6 } else { 1.4 };
            let xs: &[f32] = if heavy { &[7., 11.2, 15.4, 19.] } else { &[8., 12.5, 17.] };
            for (i, x) in xs.iter().enumerate() {
                let y = 18. + (i % 2) as f32 * 1.6;
                c.line(at(*x, y), at(x - len * 0.35, y + len), 1.4 * u, drop_col);
            }
        }
        Sky::Snow => {
            cloud(c, 1.8, 2., 0.88);
            for (x, y) in [(7.4, 18.6), (12.4, 20.), (17.2, 18.4), (9.8, 22.4), (15., 23.)] {
                c.fill_circle(at(x, y), 1.05 * u, mono.unwrap_or(Color::WHITE));
            }
        }
        Sky::Storm => {
            cloud(c, 1.8, 2., 0.88);
            let bolt = PathBuilder::new()
                .move_to(at(13.4, 14.6).x, at(13.4, 14.6).y)
                .line_to(at(9.4, 20.).x, at(9.4, 20.).y)
                .line_to(at(12.1, 20.).x, at(12.1, 20.).y)
                .line_to(at(10.9, 24.).x, at(10.9, 24.).y)
                .line_to(at(15.8, 18.2).x, at(15.8, 18.2).y)
                .line_to(at(12.9, 18.2).x, at(12.9, 18.2).y)
                .close()
                .build();
            c.fill_path(&bolt, sun_col);
        }
    }
}

fn sun(c: &mut Canvas, o: Point, r: f32, col: Color) {
    c.fill_circle(o, r, col);
    for i in 0..8 {
        let (s, k) = (i as f32 * PI / 4.).sin_cos();
        c.line(pt(o.x + k * r * 1.45, o.y + s * r * 1.45), pt(o.x + k * r * 1.95, o.y + s * r * 1.95), r * 0.3, col);
    }
}
fn crescent(c: &mut Canvas, o: Point, r: f32, col: Color) {
    // Outer limb one way, inner limb back; the inner circle sits up and to the right.
    let (a0, a1) = (-1.92f32, 0.36f32);
    let e = pt(o.x + a1.cos() * r, o.y + a1.sin() * r);
    let mut b = PathBuilder::new();
    b.arc(o, r, a1, TAU - (a1 - a0), false);
    let inner = pt(o.x + r * 0.42, o.y - r * 0.42);
    b.quad_to(inner.x - r * 0.75, inner.y + r * 0.75, e.x, e.y);
    c.fill_path(&b.close().build(), col);
}
/// Flat-bottomed cloud on a 22x15 box whose corner is `o`.
fn cloud_path(o: Point, u: f32) -> Path {
    let mut b = PathBuilder::new();
    let mut lobe = |x: f32, y: f32, r: f32| {
        b.arc(pt(o.x + x * u, o.y + y * u), r * u, 0., TAU, false).close();
    };
    lobe(5., 9.8, 4.6);
    lobe(10.6, 6.6, 6.2);
    lobe(16.6, 9.6, 4.8);
    let (l, t, r, bo) = (o.x + 5. * u, o.y + 8. * u, o.x + 16.6 * u, o.y + 14.4 * u);
    b.move_to(l, t).line_to(r, t).line_to(r, bo).line_to(l, bo).close();
    b.build()
}

/// Where the moon is in its cycle: 0 new, 0.25 first quarter, 0.5 full, 0.75 last quarter.
///
/// Truncated lunar theory (Meeus ch. 48); within about half a degree, or an hour of the real phase.
pub fn moon_phase(at: DateTime<Utc>) -> f32 {
    let jd = at.timestamp() as f64 / 86400. + 2440587.5;
    let t = (jd - 2451545.) / 36525.;
    let rad = |d: f64| d.rem_euclid(360.).to_radians();
    let d_deg = 297.8501921 + 445267.1114034 * t - 0.0018819 * t * t;
    let d = rad(d_deg);
    let sun = rad(357.5291092 + 35999.0502909 * t);
    let moon = rad(134.9633964 + 477198.8675055 * t + 0.0087414 * t * t);
    let elongation = d_deg + 6.289 * moon.sin() - 2.1 * sun.sin() + 1.274 * (2. * d - moon).sin() + 0.658 * (2. * d).sin() + 0.214 * (2. * moon).sin() + 0.11 * d.sin();
    (elongation.rem_euclid(360.) / 360.) as f32
}
pub fn moon_name(p: f32) -> &'static str {
    const N: [&str; 8] = ["New moon", "Waxing crescent", "First quarter", "Waxing gibbous", "Full moon", "Waning gibbous", "Last quarter", "Waning crescent"];
    // The four named moments last about a day and a half each; the rest is in between.
    let q = (p.rem_euclid(1.) * 4.).rem_euclid(4.);
    let near = q.round();
    let i = if (q - near).abs() < 0.11 { near as usize * 2 } else { q.floor() as usize * 2 + 1 };
    N[i % 8]
}
/// The moon as seen from the northern half of the world.
pub(crate) fn moon(c: &mut Canvas, o: Point, r: f32, phase: f32, lit: Color) {
    c.fill_circle(o, r, lit.fade(0.16));
    let waxing = phase < 0.5;
    let p = if waxing { phase } else { 1. - phase };
    let side = if waxing { 1. } else { -1. };
    let k = (p * TAU).cos();
    let mut pts = vec![];
    for i in 0..=24 {
        let a = -PI / 2. + PI * i as f32 / 24.;
        pts.push(pt(o.x + side * a.cos() * r, o.y + a.sin() * r));
    }
    for i in 0..=24 {
        let a = PI / 2. - PI * i as f32 / 24.;
        pts.push(pt(o.x + side * k * a.cos() * r, o.y + a.sin() * r));
    }
    let mut b = PathBuilder::new();
    b.move_to(pts[0].x, pts[0].y);
    pts[1..].iter().for_each(|p| {
        b.line_to(p.x, p.y);
    });
    let shape = b.close().build();
    c.fill_path(&shape, lit);
    // A few seas, only where it is lit.
    c.scoped(|c| {
        c.clip_path(&shape);
        for (x, y, s) in [(-0.3, -0.35, 0.26), (0.25, -0.2, 0.2), (-0.05, 0.3, 0.3), (0.45, 0.35, 0.13)] {
            c.fill_circle(pt(o.x + x * r, o.y + y * r), s * r, Color::black(0.09));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    #[test]
    fn moon_matches_almanac() {
        // UTC times from published phase tables.
        for (y, m, d, h, mi, want) in [
            (2024, 12, 15, 9, 2, 0.5),
            (2024, 12, 30, 22, 27, 0.0),
            (2025, 3, 6, 16, 32, 0.25),
            (2025, 3, 22, 11, 29, 0.75),
            (2025, 10, 7, 3, 47, 0.5),
            (2000, 1, 6, 18, 14, 0.0),
        ] {
            let p = moon_phase(Utc.with_ymd_and_hms(y, m, d, h, mi, 0).unwrap());
            let off = (p - want + 0.5).rem_euclid(1.) - 0.5;
            assert!(off.abs() < 0.004, "{y}-{m}-{d}: {p} wanted {want}");
        }
        assert_eq!((moon_name(0.99), moon_name(0.12), moon_name(0.5), moon_name(0.6)), ("New moon", "Waxing crescent", "Full moon", "Waning gibbous"));
    }
}
