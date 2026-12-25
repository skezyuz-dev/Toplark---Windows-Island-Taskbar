//! General, Shortcuts, About.
use crate::spec::*;
use toplark_gfx::Icon;
use toplark_model::*;
use std::path::PathBuf;
use std::rc::Rc;

fn with_path(make: fn(PathBuf) -> Action) -> Run {
    Rc::new(move |s, _| {
        let p = super::parse::expand(&super::parse::path(s));
        if p.is_empty() { Err("Write where the file is") } else { Ok(vec![make(p.into())]) }
    })
}

pub fn general(cx: &Cx) -> Vec<Section> {
    let c = cx.config;
    let file = |id, label: &str, help: &str, button, run| {
        let start = format!("%USERPROFILE%\\Documents\\{APP_NAME} settings.json");
        Row::new(id, label, help, Control::Ask { hint: "Path to a .json file".into(), start, button, run }).words("backup profile file save load")
    };
    vec![
        section("", vec![
            Row::new("login", "Open when I sign in", format!("Start {APP_NAME} together with Windows."), toggle(c.launch_at_login, |c, v| c.launch_at_login = v)).words("autostart startup boot"),
            Row::new("clock24", "24-hour clock", "18:30 instead of 6:30 PM, everywhere.", toggle(c.clock_24h, |c, v| c.clock_24h = v)).words("time format"),
        ]),
        section("Your settings as a file", vec![
            file("export", "Export", "Everything on these pages in one file, to keep or to share. Tasks, notes and clipboard are not in it.", "Export", with_path(Action::ExportProfile)),
            file("import", "Import", "Replaces your current settings with those in the file.", "Import", with_path(Action::ImportProfile)),
        ]),
        section("Pause", vec![
            Row::new("pause", format!("Hide {APP_NAME} for now"), "Puts everything away and gives Windows' own taskbar back. Undo it from the tray icon.", Control::Buttons(vec![act("Pause", Action::TogglePause)])).words("stop disable"),
            Row::new("quit", "Quit", "Closes the app and restores Windows as it was.", Control::Buttons(vec![act("Quit", Action::Quit)])).words("exit close"),
        ]),
    ]
}

type Field = fn(&mut Hotkeys) -> &mut String;
const ALL: [Field; 5] = [|h| &mut h.palette, |h| &mut h.toggle_ledge, |h| &mut h.clipboard, |h| &mut h.mute_mic, |h| &mut h.pick_color];

pub fn shortcuts(cx: &Cx) -> Vec<Section> {
    let h = &cx.config.hotkeys;
    let key = |id, label: &str, help: &str, v: &str, f: Field| {
        let set: Set<String> = Rc::new(move |v: String, cx| {
            edit(cx, |c| {
                // Two actions on one combination would leave one of them dead.
                for other in ALL {
                    let o = other(&mut c.hotkeys);
                    if !v.is_empty() && *o == v {
                        o.clear();
                    }
                }
                *f(&mut c.hotkeys) = v;
            })
        });
        Row::new(id, label, help, Control::Hotkey { value: v.into(), set }).words("hotkey keyboard keys combination")
    };
    vec![
        section("", vec![
            key("key_palette", "Quick search", "Apps, files, sums and commands.", &h.palette, ALL[0]),
            key("key_ledge", "Open or close the ledge", "", &h.toggle_ledge, ALL[1]),
            key("key_clips", "Clipboard history", "", &h.clipboard, ALL[2]),
            key("key_mic", "Mute the microphone", "In every app at once.", &h.mute_mic, ALL[3]),
            key("key_color", "Pick a colour from the screen", "", &h.pick_color, ALL[4]),
        ]),
        section("How it works", vec![
            Row::new("key_help", "Changing one", "Click a box, then press the keys. Esc keeps the old ones, Backspace switches the shortcut off. A shortcut needs Ctrl, Alt or Win, or a function key.", Control::Plain).icon(Icon::Keyboard),
            Row::new("key_reset", "Standard shortcuts", "Puts all of them back.", Control::Buttons(vec![button("Reset", |cx| edit(cx, |c| c.hotkeys = Default::default()))])),
        ]),
    ]
}

pub fn about(_cx: &Cx) -> Vec<Section> {
    let open = |id, label: &str, help: &str, url: &str| Row::new(id, label, help, Control::Buttons(vec![act("Open", Action::Launch(url.into()))]));
    vec![
        section("", vec![Row::new("about", "", "", Control::Custom(Custom::About)).words("version licence license mit")]),
        section("Privacy", vec![
            Row::new("telemetry", "Nothing is reported", "No telemetry and no account. Your settings, tasks and history stay in your user folder on this PC.", Control::Plain).icon(Icon::ShieldCheck),
            Row::new("network", "What goes online, and only when you set it up", "Weather and air quality (Open-Meteo), song words (LRCLIB), currency rates (Frankfurter), calendars, GitHub, Twitch chat, and the addresses you ask to be pinged or checked.", Control::Plain).icon(Icon::Globe),
        ]),
        section("Made with", vec![
            open("inter", "Onest, Inter, JetBrains Mono, Fraunces", "The typefaces. SIL Open Font Licence.", "https://openfontlicense.org"),
            open("rust", "Rust and its libraries", "Every library and its licence is listed in THIRD-PARTY-NOTICES.txt, which comes with the app.", "https://www.rust-lang.org"),
            open("nightlight", "nightlight-cli by Nathan Babcock", "How Windows stores the night light switch. MIT licence.", "https://github.com/nathanbabcock/nightlight-cli"),
        ]),
        section("Data from", vec![
            open("openmeteo", "Weather data by Open-Meteo.com", "CC BY 4.0, free for non-commercial use. City names from GeoNames.", "https://open-meteo.com/"),
            open("cams", "CAMS ENSEMBLE", "The air quality forecasts behind Open-Meteo's, from the Copernicus Atmosphere Monitoring Service.", "https://ads.atmosphere.copernicus.eu/"),
            open("ccby", "CC BY 4.0", "The licence of the weather and air quality data.", "https://creativecommons.org/licenses/by/4.0/"),
            open("frankfurter", "Frankfurter", "Daily reference rates published by central banks.", "https://frankfurter.dev"),
            open("lrclib", "LRCLIB", "Lyrics written down by volunteers. Off until you switch it on.", "https://lrclib.net"),
        ]),
        section("Names", vec![
            Row::new("names", "Not connected to the companies it works with", "Windows, GitHub, Twitch, Claude, Codex, Spotify and other names belong to their owners. They are used only to say what works with what.", Control::Plain).icon(Icon::Info),
        ]),
    ]
}
