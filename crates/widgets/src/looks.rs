//! What a desktop widget is made of: colours, card and corners for every [`Look`].
use crate::util::on;
use toplark_gfx::*;
use toplark_model::*;

pub fn look_name(l: Look) -> &'static str {
    match l {
        Look::Auto => "Automatic",
        Look::Card => "Card",
        Look::Bare => "No card",
        Look::Outline => "Outline",
        Look::Solid => "Solid colour",
        Look::Gradient => "Gradient",
        Look::Paper => "Paper",
        Look::Night => "Night",
        Look::Glass => "Glass",
        Look::Blueprint => "Blueprint",
        Look::Stamp => "Postage stamp",
    }
}
pub fn face_name(f: Face) -> &'static str {
    match f {
        Face::Mixed => "Mixed",
        Face::Serif => "Serif",
        Face::Sans => "Plain",
        Face::Mono => "Typewriter",
    }
}
pub fn corners_name(c: Corners) -> &'static str {
    match c {
        Corners::Own => "Automatic",
        Corners::Square => "Square",
        Corners::Soft => "Soft",
        Corners::Round => "Round",
    }
}

/// Kinds that stand straight on the wallpaper unless told otherwise.
pub(crate) fn stands_alone(k: WidgetKind) -> bool {
    use WidgetKind::*;
    matches!(k, DayClock | AnalogClock | PlainWeather | Text | MusicCover | SpinningRecord | Visualizer)
}
pub(crate) fn font(w: &WidgetConfig) -> Option<Font> {
    match w.face {
        Face::Mixed if w.look == Look::Blueprint => Some(Font::Mono),
        Face::Mixed => None,
        Face::Serif => Some(Font::Serif),
        Face::Sans => Some(Font::Ui),
        Face::Mono => Some(Font::Mono),
    }
}
/// Whether the widget has a filled card, so that its solidity shows.
pub fn has_card(w: &WidgetConfig) -> bool {
    !matches!(w.look, Look::Bare | Look::Outline) && !(w.look == Look::Auto && stands_alone(w.kind))
}
/// Whether the widget has an edge whose corners can change.
pub fn has_corners(w: &WidgetConfig) -> bool {
    w.look == Look::Outline || has_card(w) && w.look != Look::Stamp
}
pub(crate) fn radius(w: &WidgetConfig, soft: bool) -> f32 {
    match w.corners {
        Corners::Own if soft && !matches!(w.look, Look::Paper | Look::Blueprint | Look::Stamp) => 22.,
        Corners::Own => match w.look {
            Look::Paper | Look::Blueprint => 3.,
            Look::Glass => 18.,
            Look::Solid | Look::Gradient => 14.,
            _ => 10.,
        },
        Corners::Square => 0.,
        Corners::Soft => 16.,
        Corners::Round => 28.,
    }
}

const BLUEPRINT: Color = Color { r: 0.07, g: 0.22, b: 0.38, a: 1. };

/// Colours for the widget; `None` keeps the desktop's own theme.
pub(crate) fn theme(w: &WidgetConfig, cx: &Cx) -> Option<Theme> {
    let own = w.color.as_deref().and_then(Color::parse);
    let soft = cx.config.finish == Finish::Soft;
    // The dark looks follow the desktop's own black where it has one.
    let dark = || Theme::builtin(if cx.theme.id == "coal" { "coal" } else { "ink" });
    Some(match w.look {
        Look::Auto | Look::Card if soft && own.is_none() && w.kind == WidgetKind::Weather => {
            let x = cx.state.weather.as_ref()?;
            let white = |a: f32| Color::white(a);
            Theme {
                id: "sky".into(),
                surface: air(x.sky, x.is_day).0,
                card: white(0.14),
                card_hover: white(0.24),
                border: white(0.2),
                text: Color::WHITE,
                text_dim: white(0.82),
                text_faint: white(0.62),
                accent: Color::WHITE,
                ..Theme::builtin("coal")
            }
        }
        Look::Auto | Look::Card => return None,
        // Read on any wallpaper: chalk, with a halo behind it.
        Look::Bare | Look::Outline => Theme { decor: Decor::None, ..dark() },
        Look::Paper | Look::Stamp => Theme::builtin("paper"),
        Look::Night => dark(),
        Look::Glass => Theme::builtin("prism"),
        Look::Blueprint => {
            let chalk = Color::hex(0xe8f2ff);
            Theme { surface: BLUEPRINT, text: chalk, text_dim: chalk.alpha(0.72), text_faint: chalk.alpha(0.46), accent: own.unwrap_or(Color::hex(0xffd87a)), ..Theme::builtin("ink") }
        }
        Look::Solid | Look::Gradient => {
            let base = own.unwrap_or_else(|| toplark_ui::accent(cx));
            let ink = on(base);
            let light = base.luma() > 0.5;
            Theme {
                surface: base,
                card: ink.alpha(0.07),
                card_hover: ink.alpha(0.16),
                border: ink.alpha(0.22),
                text: ink,
                text_dim: ink.alpha(0.76),
                text_faint: ink.alpha(0.52),
                accent: ink,
                accent_text: base,
                // On a colour, states are told by their words and fill alone.
                good: ink,
                warn: ink,
                bad: ink,
                light,
                ..Theme::builtin(if light { "paper" } else { "ink" })
            }
        }
    })
}

/// The air behind the weather in the Soft finish, top and bottom.
fn air(s: Sky, day: bool) -> (Color, Color) {
    let (a, b) = match (s, day) {
        (Sky::Clear, true) => (0x2b7fb8, 0x5aa9a6),
        (Sky::Clear, false) => (0x1b2147, 0x44386e),
        (Sky::PartlyCloudy, true) => (0x2d6c96, 0xa66a50),
        (Sky::PartlyCloudy, false) => (0x222a48, 0x4b4a68),
        (Sky::Cloudy | Sky::Fog, true) => (0x4d6272, 0x75808a),
        (Sky::Cloudy | Sky::Fog, false) => (0x2a333e, 0x454e5b),
        (Sky::Drizzle | Sky::Rain, _) => (0x26475c, 0x3f7078),
        (Sky::Snow, _) => (0x4f7296, 0x8397ae),
        (Sky::Storm, _) => (0x2a2744, 0x5d4a72),
    };
    (Color::hex(a), Color::hex(b))
}

/// A sheet with bites along every side, like a stamp torn from its block.
fn perforated(r: Rect, bite: f32) -> Path {
    let mut b = PathBuilder::new();
    b.move_to(r.x, r.y);
    let mut side = |x0: f32, y0: f32, dx: f32, dy: f32, len: f32| {
        // Half circles that go inwards, with even teeth between them.
        let n = (len / (bite * 3.2)).round().max(2.) as i32;
        let step = len / n as f32;
        let (ix, iy) = (-dy, dx);
        let k = bite * 1.33;
        for i in 0..n {
            let a = step * (i as f32 + 0.5) - bite;
            let p = |along: f32, inward: f32| (x0 + dx * along + ix * inward, y0 + dy * along + iy * inward);
            let (s, c1, c2, e) = (p(a, 0.), p(a, k), p(a + 2. * bite, k), p(a + 2. * bite, 0.));
            b.line_to(s.0, s.1);
            b.cubic_to(c1.0, c1.1, c2.0, c2.1, e.0, e.1);
        }
        b.line_to(x0 + dx * len, y0 + dy * len);
    };
    side(r.x, r.y, 1., 0., r.w);
    side(r.right(), r.y, 0., 1., r.h);
    side(r.right(), r.bottom(), -1., 0., r.w);
    side(r.x, r.bottom(), 0., -1., r.h);
    b.close();
    b.build()
}

/// Paints the card at `q`, magnified `k` times. `cx` already has the widget's own theme.
pub(crate) fn frame(c: &mut Canvas, q: Rect, k: f32, w: &WidgetConfig, cx: &Cx) {
    let t = cx.theme;
    let rad = (radius(w, c.soft()) * k).min(q.w.min(q.h) / 2.);
    let own = w.color.as_deref().and_then(Color::parse);
    let shape = if w.look == Look::Stamp { perforated(q, 3.4 * k) } else { Path::rrect(q, rad) };
    if w.look == Look::Outline {
        let col = own.unwrap_or(Color::WHITE);
        c.fill_path(&shape, Color::black(0.12));
        c.stroke_rrect(q.inset(k * 0.8), (rad - k * 0.8).max(0.), 1.6 * k, col);
        return;
    }
    if w.look != Look::Stamp {
        c.shadow(q.offset(0., 2.), rad, 10., Color::black(if t.light { 0.2 } else { 0.42 }));
    } else {
        c.shadow(q.inset(3. * k).offset(0., 2.), 2., 9., Color::black(0.4));
    }
    match w.look {
        Look::Solid => c.fill_path(&shape, t.surface),
        Look::Gradient => {
            let far = if t.light { t.surface.mix(Color::hex(0xff7a59), 0.42) } else { t.surface.mix(Color::hex(0x251a4a), 0.62) };
            c.fill_path(&shape, Paint::Linear { from: pt(q.x, q.y), to: pt(q.right(), q.bottom()), stops: vec![(0., t.surface), (1., far)] });
        }
        Look::Blueprint => {
            c.fill_path(&shape, t.surface);
            c.scoped(|c| {
                c.clip_path(&shape);
                let step = 12. * k;
                for (n, long) in [(q.w / step, false), (q.h / step, true)] {
                    for i in 1..=n as i32 {
                        let col = t.text.fade(if i % 5 == 0 { 0.13 } else { 0.055 });
                        let d = i as f32 * step;
                        c.fill_rect(if long { rect(q.x, q.y + d, q.w, 1.) } else { rect(q.x + d, q.y, 1., q.h) }, col);
                    }
                }
            });
            c.stroke_rrect(q.inset(5. * k), (rad - 4. * k).max(0.), k, t.text.fade(0.5));
        }
        Look::Stamp => {
            c.fill_path(&shape, t.surface);
            c.stroke_rrect(q.inset(7.5 * k), 1., k, own.unwrap_or(t.accent).fade(0.7));
        }
        Look::Auto | Look::Card if c.soft() && own.is_none() && w.kind == WidgetKind::Weather && cx.state.weather.is_some() => {
            let (a, b) = cx.state.weather.as_ref().map_or((t.surface, t.surface), |x| air(x.sky, x.is_day));
            c.fill_path(&shape, Paint::Linear { from: pt(q.x, q.y), to: pt(q.x + q.w * 0.35, q.bottom()), stops: vec![(0., a), (1., b)] });
        }
        _ => {
            toplark_ui::paint_surface(c, &shape, cx);
            if t.glass.is_none() && !t.light {
                c.stroke_rrect(q, rad, 1., t.border);
            }
            if let Some(own) = own {
                c.fill_path(&shape, own.alpha(0.09));
            }
            if w.look != Look::Glass && !c.soft() {
                // A second hairline inside the edge, like the border of an almanac page.
                c.stroke_rrect(q.inset(4. * k), (rad - 3.).max(2.), 0.8, t.text.fade(0.09));
            }
        }
    }
}
