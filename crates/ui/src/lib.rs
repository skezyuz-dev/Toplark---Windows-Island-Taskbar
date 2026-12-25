//! Pieces shared by every surface, so the ledge, taskbar, widgets and settings read as one app.
mod controls;
mod decor;
mod field;
pub mod fmt;

pub use controls::*;
pub use decor::Particles;
pub use field::{FieldResult, TextField};

use toplark_gfx::*;
use toplark_model::{AgentStatus, Cx, Theme};

/// Fills `shape` with the theme's material: glass when a backdrop is available, else the solid
/// surface. Every window background goes through here.
pub fn paint_surface(c: &mut Canvas, shape: &Path, cx: &Cx) {
    match (&cx.theme.glass, cx.backdrop) {
        (Some(g), Some(bd)) => c.glass(shape, bd, cx.backdrop_origin, g),
        (Some(_), None) => c.fill_path(shape, cx.theme.surface.alpha(0.9)),
        _ if cx.theme.id == "spectrum" => paint_spectrum(c, shape, cx.theme.surface),
        _ => {
            c.fill_path(shape, cx.theme.surface);
            if cx.theme.light {
                c.stroke_path(shape, 1., cx.theme.border);
            }
        }
    }
}

/// Ink with a thin film of colour along its foot, like oil on water.
fn paint_spectrum(c: &mut Canvas, shape: &Path, surface: Color) {
    let b = shape.bounds();
    c.fill_path(shape, surface);
    let film = [0xff8f6b, 0xf2c24b, 0x7fd08a, 0x5fb8e8, 0xa58bff, 0xff7fb0];
    c.scoped(|c| {
        c.clip_path(shape);
        let low = rect(b.x, b.bottom() - 26_f32.min(b.h * 0.6), b.w, 26_f32.min(b.h * 0.6));
        // Thin slices that grow stronger towards the foot, so the film has no upper edge.
        let n = low.h.ceil().max(1.) as usize;
        let h = low.h / n as f32;
        for i in 0..n {
            let a = 0.3 * ((i + 1) as f32 / n as f32).powi(2);
            let stops = film.iter().enumerate().map(|(i, k)| (i as f32 / (film.len() - 1) as f32, Color::hex(*k).alpha(a))).collect();
            c.fill_rect(rect(low.x, low.y + i as f32 * h, low.w, h), Paint::Linear { from: pt(b.x, 0.), to: pt(b.right(), 0.), stops });
        }
    });
    let stops = film.iter().enumerate().map(|(i, h)| (i as f32 / (film.len() - 1) as f32, Color::hex(*h).alpha(0.55))).collect();
    c.stroke_path(shape, 1.2, Paint::Linear { from: pt(b.x, 0.), to: pt(b.right(), 0.), stops });
}

/// Word and colour for an agent's status. Working has a blue of its own: the accent can be any
/// colour, and a red one would read as an error.
pub fn agent_status(s: AgentStatus, t: &Theme) -> (&'static str, Color) {
    match s {
        AgentStatus::Working => ("Working", Color::hex(if t.light { 0x2a6a9e } else { 0x7fbdf2 })),
        AgentStatus::NeedsYou => ("Waiting", t.warn),
        AgentStatus::Done => ("Done", t.good),
        AgentStatus::Failed => ("Stopped", t.bad),
    }
}

/// The accent to use now: the album cover's colour when the user wants that and a song plays.
pub fn accent(cx: &Cx) -> Color {
    if cx.config.accent_from_art && !cx.theme.light {
        if let Some(art) = cx.state.media.as_ref().and_then(|m| m.art.as_ref()) {
            return art_accent(art).unwrap_or(cx.theme.accent);
        }
    }
    cx.theme.accent
}
fn art_accent(img: &Image) -> Option<Color> {
    use std::cell::Cell;
    thread_local!(static LAST: Cell<(u64, Option<Color>)> = const { Cell::new((0, None)) });
    let (id, col) = LAST.get();
    if id == img.id() {
        return col;
    }
    let col = img.accent().map(|c| c.lifted(0.56));
    LAST.set((img.id(), col));
    col
}

/// The app's mark: the sun coming up over a ledge. `r` is its box, square.
pub fn app_mark(c: &mut Canvas, r: Rect) {
    let u = r.w / 64.;
    c.fill_rrect(r, 12. * u, Paint::Linear {
        from: pt(r.x, r.y),
        to: pt(r.x, r.bottom()),
        stops: vec![(0., Color::hex(0x33324f)), (0.5, Color::hex(0xb0696a)), (0.74, Color::hex(0xf5b77c))],
    });
    let line = r.y + 44. * u;
    dawn(c, pt(r.x + 32. * u, line), 13. * u, 3.6 * u, 1., Color::hex(0xfff0d4));
    c.fill_rrect(rect(r.x, line, r.w, r.bottom() - line), Radii(0., 0., 12. * u, 12. * u), Color::hex(0x241f2b));
    c.fill_rect(rect(r.x + 10. * u, line + 8. * u, 44. * u, 3. * u), Color::hex(0xff9d5c));
}
/// Half a sun standing on `o`, with five rays of `reach` (0..=1).
pub fn dawn(c: &mut Canvas, o: Point, radius: f32, w: f32, reach: f32, col: Color) {
    let k = radius * 0.552;
    let half = PathBuilder::new()
        .move_to(o.x - radius, o.y)
        .cubic_to(o.x - radius, o.y - k, o.x - k, o.y - radius, o.x, o.y - radius)
        .cubic_to(o.x + k, o.y - radius, o.x + radius, o.y - k, o.x + radius, o.y)
        .close()
        .build();
    c.fill_path(&half, col);
    for i in 0..5 {
        let (s, co) = (std::f32::consts::PI * (0.1 + 0.2 * i as f32)).sin_cos();
        let (a, b) = (radius + w * 1.3, radius + w * (1.9 + 1.3 * reach));
        c.line(pt(o.x - co * a, o.y - s * a), pt(o.x - co * b, o.y - s * b), w, col);
    }
}
