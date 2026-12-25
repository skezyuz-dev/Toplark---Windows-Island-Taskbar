use toplark_gfx::{Color, Glass};
use serde::{Deserialize, Serialize};

/// Colours and material of a surface. Every scene takes its colours from here.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub surface: Color,
    /// Cards and chips on the surface.
    pub card: Color,
    pub card_hover: Color,
    pub border: Color,
    pub text: Color,
    pub text_dim: Color,
    /// Third-level text and idle icons.
    pub text_faint: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
    pub glass: Option<Glass>,
    pub decor: Decor,
    pub light: bool,
}

/// Particles drifting over the ledge and widgets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decor {
    #[default]
    None,
    Leaves,
    Embers,
    Stars,
    Glow,
    Snow,
    /// Slow streaks crossing sideways.
    Streaks,
}

/// User-made theme file; missing fields come from `base`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub base: String,
    pub surface: Option<String>,
    pub text: Option<String>,
    pub accent: Option<String>,
    pub decor: Option<Decor>,
}

impl Theme {
    pub const BUILTIN: &'static [&'static str] = &[
        "coal", "ink", "slate", "paper", "prism", "mist", "cobalt", "spectrum", "eclipse", "ember", "dusk", "dune", "moss",
        "lagoon", "harbor", "alpine",
    ];

    fn dark(id: &str, name: &str, surface: u32, accent: u32) -> Theme {
        // Warm paper-white rather than pure white, so text and hairlines sit on the ink.
        let chalk = |a: f32| Color::hex(0xf7efe3).alpha(a);
        Theme {
            id: id.into(),
            name: name.into(),
            surface: Color::hex(surface),
            card: chalk(0.05),
            card_hover: chalk(0.12),
            border: chalk(0.16),
            text: Color::hex(0xf7f1e8),
            text_dim: chalk(0.66),
            text_faint: chalk(0.42),
            accent: Color::hex(accent),
            accent_text: Color::hex(0x14110e),
            good: Color::hex(0x86c98a),
            warn: Color::hex(0xf0c24b),
            bad: Color::hex(0xf0525c),
            glass: None,
            decor: Decor::None,
            light: false,
        }
    }

    /// Falls back to Ink for unknown ids.
    pub fn builtin(id: &str) -> Theme {
        let d = Theme::dark;
        let with = |t: Theme, decor| Theme { decor, ..t };
        match id {
            // Neutral near-black: white lettering and plain grey cards.
            "coal" => {
                let white = |a: f32| Color::white(a);
                Theme {
                    card: white(0.075),
                    card_hover: white(0.15),
                    border: white(0.1),
                    text: Color::hex(0xf6f7f9),
                    text_dim: white(0.64),
                    text_faint: white(0.4),
                    ..d("coal", "Coal", 0x08090b, 0x6db8f5)
                }
            }
            "slate" => d("slate", "Slate", 0x1f2326, 0xe8b07a),
            "prism" => Theme {
                glass: Some(Glass::CLEAR),
                card: Color::rgba(0.04, 0.035, 0.03, 0.3),
                card_hover: Color::rgba(0.16, 0.14, 0.12, 0.45),
                border: Color::white(0.24),
                text_dim: Color::white(0.76),
                text_faint: Color::white(0.57),
                ..d("prism", "Clear Prism", 0x14110f, 0xffb387)
            },
            "mist" => Theme {
                glass: Some(Glass::MIST),
                text_faint: Color::white(0.52),
                ..d("mist", "Morning Mist", 0x171513, 0xffc79a)
            },
            "cobalt" => Theme {
                glass: Some(Glass { tint: Color::rgba(0.05, 0.12, 0.38, 0.55), saturation: 1.3, ..Glass::CLEAR }),
                card: Color::rgba(0.0, 0.03, 0.14, 0.3),
                card_hover: Color::rgba(0.12, 0.2, 0.42, 0.45),
                border: Color::white(0.24),
                text_dim: Color::white(0.78),
                text_faint: Color::white(0.6),
                ..d("cobalt", "Cobalt Glass", 0x0c1a44, 0x8fb4ff)
            },
            "paper" => Theme {
                card: Color::hex(0x3a2c18).alpha(0.045),
                card_hover: Color::hex(0x3a2c18).alpha(0.11),
                border: Color::hex(0x3a2c18).alpha(0.2),
                text: Color::hex(0x231e18),
                text_dim: Color::hex(0x231e18).alpha(0.68),
                text_faint: Color::hex(0x231e18).alpha(0.48),
                accent_text: Color::WHITE,
                good: Color::hex(0x33804a),
                warn: Color::hex(0x9a6a00),
                bad: Color::hex(0xc22f3a),
                light: true,
                ..d("paper", "Field Paper", 0xf6f0e4, 0xb4532a)
            },
            "spectrum" => d("spectrum", "Spectrum", 0x0f0e10, 0xd9cfff),
            "eclipse" => with(d("eclipse", "Eclipse", 0x0c0603, 0xff9d5c), Decor::Streaks),
            "ember" => with(d("ember", "Ember", 0x210c0c, 0xff7a5e), Decor::Embers),
            "dusk" => with(d("dusk", "Dusk", 0x14162e, 0x8fa2ff), Decor::Stars),
            "dune" => with(d("dune", "Dune", 0x261d10, 0xe8b964), Decor::Glow),
            "moss" => with(d("moss", "Moss", 0x141f0f, 0xa6d86b), Decor::Leaves),
            "lagoon" => d("lagoon", "Lagoon", 0x07201f, 0x4fe0cf),
            "harbor" => d("harbor", "Harbor", 0x0a1c30, 0x7fbdf2),
            "alpine" => with(d("alpine", "Alpine", 0x101b28, 0xcfe6f5), Decor::Snow),
            _ => d("ink", "Ink", 0x100e0d, 0xffa777),
        }
    }

    /// Resolves a theme id against the built-ins and the user's own.
    pub fn resolve(id: &str, custom: &[CustomTheme]) -> Theme {
        let Some(c) = custom.iter().find(|c| c.id == id) else { return Theme::builtin(id) };
        let mut t = Theme::builtin(&c.base);
        t.id = c.id.clone();
        t.name = c.name.clone();
        let p = |s: &Option<String>| s.as_deref().and_then(Color::parse);
        if let Some(s) = p(&c.surface) {
            t.surface = s;
        }
        if let Some(x) = p(&c.text) {
            t.text = x;
            t.text_dim = x.fade(0.62);
            t.text_faint = x.fade(0.4);
        }
        if let Some(a) = p(&c.accent) {
            t.accent = a;
            t.accent_text = if a.luma() > 0.5 { Color::hex(0x14110e) } else { Color::WHITE };
        }
        if let Some(d) = c.decor {
            t.decor = d;
        }
        t
    }
}
