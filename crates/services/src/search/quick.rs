//! Results that are not in any list: commands, things written out in words, and the web.
use super::item;
use crate::desk::when::{self, When};
use toplark_model::*;

/// Name, words people also use, action.
pub fn commands() -> Vec<(&'static str, &'static str, Action)> {
    use Action::*;
    vec![
        ("Take a screenshot", "capture screen", Screenshot),
        ("Snip part of the screen", "screenshot region crop", Snip),
        ("Record the screen", "video capture stop recording", ToggleRecording),
        ("Pick a colour", "colour eyedropper hex", PickColor),
        ("Mute sound", "volume unmute silence", ToggleMute),
        ("Mute microphone", "mic unmute", ToggleMic),
        ("Turn Wi-Fi on or off", "wifi wireless", ToggleWifi),
        ("Turn Bluetooth on or off", "", ToggleBluetooth),
        ("Turn night light on or off", "blue light", ToggleNightLight),
        ("Do not disturb", "focus assist quiet", ToggleFocusAssist),
        ("Show desktop", "minimize all windows", ShowDesktop),
        ("Play or pause music", "media song", MediaPlayPause),
        ("Next song", "skip track", MediaNext),
        ("Previous song", "back track", MediaPrev),
        ("Start or pause focus timer", "pomodoro", TimerToggle),
        ("Clear clipboard history", "delete copied", ClearClips),
        ("Clear the shelf", "files", ShelfClear),
        ("Send shelf to phone", "share qr transfer", ShareStart),
        ("Use phone as remote", "deck trackpad", DeckStart),
        ("Coding sessions", "claude code agents usage", OpenLedge(Tab::Claude)),
        ("Toplark settings", "preferences options theme", OpenSettings(None)),
        ("Lock", "screen", Power(PowerAction::Lock)),
        ("Sleep", "suspend", Power(PowerAction::Sleep)),
        ("Hibernate", "", Power(PowerAction::Hibernate)),
        ("Restart", "reboot", Power(PowerAction::Restart)),
        ("Shut down", "power off turn off", Power(PowerAction::ShutDown)),
        ("Sign out", "log off", Power(PowerAction::SignOut)),
        ("Quit Toplark", "exit close", Quit),
    ]
}

/// "remind me ..." and "todo ..." become what they say.
pub fn written_out(typed: &str, h24: bool) -> Option<SearchItem> {
    let low = typed.to_lowercase();
    // Lower-casing can change lengths outside ASCII, so cut the original only after an ASCII prefix.
    let after = |all: &[&str]| {
        all.iter().filter(|p| low.starts_with(*p)).find_map(|p| typed.get(p.len()..)).map(str::trim).filter(|r| !r.is_empty())
    };
    if let Some(rest) = after(&["remind me to ", "remind me ", "remind ", "reminder "]) {
        let now = chrono::Local::now().naive_local();
        let p = when::parse(rest, now, h24);
        let t = match p.when {
            When::After(d) => now + d,
            When::At(t) => t,
        };
        let day = if t.date() == now.date() { "Today".to_string() } else { t.format("%A %-d %B").to_string() };
        let sub = format!("{day}, {}", when::clock_text(t, h24));
        return Some(item(SearchKind::Command, format!("Remind me: {}", p.text), sub, None, Action::AddReminder(rest.into())));
    }
    let rest = after(&["todo ", "to-do ", "add todo "])?;
    Some(item(SearchKind::Command, format!("Add to-do: {rest}"), "To-do list", None, Action::AddTodo(rest.into())))
}

/// An address opens, everything else is searched for. Nothing is sent until it is chosen.
pub fn web(typed: &str) -> SearchItem {
    let host = typed.split("://").last().unwrap_or("").split(['/', '?', ':']).next().unwrap_or("");
    let tld = host.rsplit('.').next().unwrap_or("");
    let known = matches!(tld, "com" | "org" | "net" | "io" | "dev" | "app" | "gov" | "edu" | "tv" | "me" | "ai" | "gg" | "info" | "xyz")
        || host.starts_with("www.");
    let scheme = typed.starts_with("https://") || typed.starts_with("http://");
    if !typed.contains(char::is_whitespace) && host.contains('.') && (known || scheme) {
        let url = if scheme { typed.to_string() } else { format!("https://{typed}") };
        return item(SearchKind::Web, format!("Open {typed}"), "Website", None, Action::Launch(url));
    }
    let url = format!("https://www.google.com/search?q={}", crate::online::encode(typed));
    item(SearchKind::Web, format!("Search the web for \"{typed}\""), "Opens your browser", None, Action::Launch(url))
}
