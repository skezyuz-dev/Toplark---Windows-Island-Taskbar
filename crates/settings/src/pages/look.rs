//! Appearance and Wallpaper.
use super::parse;
use crate::spec::*;
use toplark_model::*;
use std::rc::Rc;

pub const DAWN: &str = "builtin:first-light";
pub const ACCENTS: &[&str] = &["#ff9d5c", "#e8bf55", "#9fbf8f", "#5fb0a5", "#7fb0c9", "#6f86c9", "#a987bd", "#d9736a"];
const SURFACES: &[&str] = &["#100e0d", "#23211f", "#141d16", "#12202a", "#1d1a30", "#2a1418", "#2b2015", "#f6f0e4"];
const TEXTS: &[&str] = &["#f7f1e8", "#ffe6cc", "#dfe9f2", "#e4efdc", "#231e18"];

fn custom_index(c: &Config) -> Option<usize> {
    c.custom_themes.iter().position(|t| t.id == c.theme)
}
const DECORS: &[Decor] = &[Decor::None, Decor::Leaves, Decor::Embers, Decor::Stars, Decor::Glow, Decor::Snow, Decor::Streaks];

/// A copy of the current theme the user can change.
fn make_theme(cx: &Cx) -> Vec<Action> {
    edit(cx, |c| {
        let now = Theme::resolve(&c.theme, &c.custom_themes);
        let base = custom_index(c).map_or(now.id.clone(), |i| c.custom_themes[i].base.clone());
        let n = (1..).find(|n| c.custom_themes.iter().all(|t| t.id != format!("custom-{n}"))).unwrap_or(1);
        c.custom_themes.push(CustomTheme {
            id: format!("custom-{n}"),
            name: if n == 1 { "My theme".into() } else { format!("My theme {n}") },
            base,
            surface: Some(now.surface.to_hex()),
            text: Some(now.text.to_hex()),
            accent: Some(now.accent.to_hex()),
            decor: Some(now.decor),
        });
        c.theme = format!("custom-{n}");
    })
}
/// Edits the custom theme with this id; the theme in use may have changed since the field opened.
fn on_theme(cx: &Cx, id: &str, f: impl FnOnce(&mut CustomTheme)) -> Vec<Action> {
    edit(cx, |c| {
        if let Some(t) = c.custom_themes.iter_mut().find(|t| t.id == id) {
            f(t)
        }
    })
}
fn editor(t: &CustomTheme) -> Section {
    let now = Theme::resolve(&t.id, std::slice::from_ref(t));
    let color = |row, label: &str, value: String, swatches, f: fn(&mut CustomTheme, String)| {
        let id = t.id.clone();
        let run: Run = Rc::new(move |s, cx| {
            let hex = toplark_gfx::Color::parse(s.trim()).ok_or("Write a colour as #rrggbb")?.to_hex();
            Ok(on_theme(cx, &id, |t| f(t, hex)))
        });
        Row::new(row, label, "", Control::Color { value, swatches, run }).words("custom theme colour color hex")
    };
    let (a, b, d, id) = (t.id.clone(), t.id.clone(), t.id.clone(), t.id.clone());
    let mut rows = vec![
        Row::new("theme_name", "Name", "", Control::Text {
            value: t.name.clone(),
            hint: "Name".into(),
            run: Rc::new(move |s, cx| if s.trim().is_empty() { Err("A theme needs a name") } else { Ok(on_theme(cx, &a, |t| t.name = s.trim().into())) }),
        }),
        Row::new("theme_base", "Based on", "Material, and everything not set below.", Control::Choice {
            at: Theme::BUILTIN.iter().position(|b| *b == Theme::builtin(&t.base).id),
            options: Theme::BUILTIN.iter().map(|i| Theme::builtin(i).name).collect(),
            set: Rc::new(move |i, cx| Theme::BUILTIN.get(i).map_or(vec![], |n| on_theme(cx, &b, |t| t.base = n.to_string()))),
        }),
    ];
    // Glass and Spectrum bring their own material; a background colour would change nothing.
    if now.glass.is_none() && Theme::builtin(&t.base).id != "spectrum" {
        rows.push(color("theme_surface", "Background", now.surface.to_hex(), SURFACES, |t, h| t.surface = Some(h)));
    }
    rows.push(color("theme_text", "Text", now.text.to_hex(), TEXTS, |t, h| t.text = Some(h)));
    rows.push(color("theme_accent", "Accent", now.accent.to_hex(), ACCENTS, |t, h| t.accent = Some(h)));
    rows.push(Row::new("theme_decor", "Effect", "Particles drifting over the ledge.", Control::Choice {
        at: DECORS.iter().position(|x| *x == now.decor),
        options: DECORS.iter().map(|x| format!("{x:?}")).collect(),
        set: Rc::new(move |i, cx| DECORS.get(i).map_or(vec![], |v| on_theme(cx, &d, |t| t.decor = Some(*v)))),
    }));
    rows.push(Row::new("theme_delete", "Delete this theme", "Goes back to the one it is based on.", Control::Buttons(vec![button("Delete", move |cx| {
        edit(cx, |c| {
            let Some(i) = c.custom_themes.iter().position(|t| t.id == id) else { return };
            let gone = c.custom_themes.remove(i);
            if c.theme == gone.id {
                c.theme = gone.base.clone();
            }
            if c.shell_theme.as_ref() == Some(&gone.id) {
                c.shell_theme = None;
            }
        })
    })])));
    section("Your theme", rows)
}

/// Ids of every theme: built in, then the user's.
pub fn theme_ids(c: &Config) -> Vec<String> {
    Theme::BUILTIN.iter().map(|s| s.to_string()).chain(c.custom_themes.iter().map(|t| t.id.clone())).collect()
}

pub fn appearance(cx: &Cx) -> Vec<Section> {
    let c = cx.config;
    let mut out = vec![section("", vec![
        Row::new("finish", "Finish", "Soft has filled cards and round ends. Crisp has thin lines and small corners.", choice(c.finish, Finish::ALL, |f| if f == Finish::Soft { "Soft" } else { "Crisp" }, |c, v| c.finish = v)).words("look style shape rounded corners buttons"),
    ]), section("Theme", vec![Row::new("themes", "", "", Control::Custom(Custom::Themes)).words("theme colour color dark light glass background")])];
    if let Some(i) = custom_index(c) {
        out.push(editor(&c.custom_themes[i]));
    }
    let ids = theme_ids(c);
    let names = ids.iter().map(|i| Theme::resolve(i, &c.custom_themes).name);
    out.push(section("", vec![
        Row::new("new_theme", "Make your own theme", "Starts as a copy of the current one.", Control::Buttons(vec![button("New theme", make_theme)])).words("custom create editor"),
        Row::new("shell_theme", "Taskbar, Start and widgets", "They can wear a different theme than the ledge.", Control::Choice {
            at: c.shell_theme.as_ref().map_or(Some(0), |s| ids.iter().position(|i| i == s).map(|i| i + 1)),
            options: std::iter::once("Same as the ledge".to_string()).chain(names).collect(),
            set: Rc::new(move |i, cx| edit(cx, |c| c.shell_theme = i.checked_sub(1).and_then(|i| ids.get(i).cloned()))),
        }).words("theme"),
        Row::new("accent_art", "Accent from the album cover", "While music plays, highlights take the cover's colour. Not used on light themes.", toggle(c.accent_from_art, |c, v| c.accent_from_art = v)).words("colour color music"),
        Row::new("motion", "Animation speed", "All the way left switches movement off.", slider(c.motion, (0., 2., 0.1), |v| if v <= 0. { "Off".into() } else { format!("{v:.1}\u{d7}") }, |c, v| c.motion = v)).words("motion reduce animations"),
    ]));
    out
}

pub fn wallpaper(cx: &Cx) -> Vec<Section> {
    let w = &cx.config.wallpaper;
    let source = w.source.clone().unwrap_or_default();
    let builtin = source == DAWN;
    let pct: fn(f32) -> String = |v| format!("{:.0}%", v * 100.);
    vec![
        section("", vec![
            Row::new("wall_source", "Video or picture", "Paste a path, or drop a file on this window.", Control::Text {
                value: if builtin { String::new() } else { source },
                hint: if builtin { "First Light is showing" } else { "C:\\Videos\\waves.mp4" }.into(),
                run: Rc::new(move |s, cx| {
                    let p = parse::path(s);
                    // Leaving the empty field must not switch the built-in one off.
                    if p.is_empty() && builtin { Ok(vec![]) } else { Ok(edit(cx, |c| c.wallpaper.source = Some(p).filter(|p| !p.is_empty()))) }
                }),
            }).words("animated live background desktop image mp4 gif jpg png"),
            Row::new("wall_builtin", "First Light", "Hills in moving mist before sunrise. It comes with the app.", Control::Buttons(vec![
                button(if builtin { "Showing" } else { "Use it" }, |cx| edit(cx, |c| c.wallpaper.source = Some(DAWN.into()))).enabled(!builtin),
                button("Wallpaper off", |cx| edit(cx, |c| c.wallpaper.source = None)).enabled(w.source.is_some()),
            ])).words("animated live built-in stop"),
            Row::new("wall_battery", "Pause on battery", "Shows a still picture until you plug in.", toggle(w.pause_on_battery, |c, v| c.wallpaper.pause_on_battery = v)).words("power"),
        ]),
        section("Colours", vec![
            Row::new("wall_hue", "Hue", "", slider(w.hue, (-180., 180., 5.), |v| format!("{v:.0}\u{b0}"), |c, v| c.wallpaper.hue = v)),
            Row::new("wall_sat", "Saturation", "", slider(w.saturation, (0., 2., 0.05), pct, |c, v| c.wallpaper.saturation = v)),
            Row::new("wall_bright", "Brightness", "", slider(w.brightness, (0.2, 1.5, 0.05), pct, |c, v| c.wallpaper.brightness = v)),
            Row::new("wall_contrast", "Contrast", "", slider(w.contrast, (0.5, 1.5, 0.05), pct, |c, v| c.wallpaper.contrast = v)),
            Row::new("wall_reset", "As it was made", "Undoes the four sliders.", Control::Buttons(vec![button("Reset", |cx| {
                edit(cx, |c| {
                    let d = WallpaperConfig::default();
                    let w = &mut c.wallpaper;
                    (w.hue, w.saturation, w.brightness, w.contrast) = (d.hue, d.saturation, d.brightness, d.contrast);
                })
            })])),
        ]),
        section("Per display", vec![Row::new("wall_displays", "A different one per display", "Displays not listed show the one above. Windows' display settings show the numbers.", list(
            w.per_monitor.iter().map(parse::show_monitor).collect(),
            "2 = D:\\sea.mp4",
            |c, s, _| {
                let m = parse::monitor_source(s)?;
                c.wallpaper.per_monitor.retain(|o| o.0 != m.0);
                c.wallpaper.per_monitor.push(m);
                Ok(())
            },
            |c, i| drop_at(&mut c.wallpaper.per_monitor, i),
        )).words("monitor screen")]),
    ]
}
