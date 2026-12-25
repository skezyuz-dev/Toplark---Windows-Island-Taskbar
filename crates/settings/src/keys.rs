//! Shortcuts as text: "ctrl+alt+m" in the settings file, "Ctrl + Alt + M" on screen.
use toplark_model::{Key, Mods};

pub fn pretty(s: &str) -> String {
    let part = |p: &str| match p {
        "pageup" => "Page Up".into(),
        "pagedown" => "Page Down".into(),
        "printscreen" => "Print Screen".into(),
        p => {
            let mut c = p.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        }
    };
    s.split('+').map(part).collect::<Vec<String>>().join(" + ")
}

pub fn join(m: Mods, key: &str) -> String {
    let mods = [(m.ctrl, "ctrl+"), (m.alt, "alt+"), (m.shift, "shift+")];
    mods.iter().filter(|x| x.0).map(|x| x.1).collect::<String>() + key
}
pub fn key_name(k: Key) -> &'static str {
    match k {
        Key::Enter => "enter",
        Key::Escape => "esc",
        Key::Backspace => "backspace",
        Key::Delete => "delete",
        Key::Tab => "tab",
        Key::Left => "left",
        Key::Right => "right",
        Key::Up => "up",
        Key::Down => "down",
        Key::Home => "home",
        Key::End => "end",
        Key::PageUp => "pageup",
        Key::PageDown => "pagedown",
    }
}

/// Lower-cased and in a fixed order, or why this combination cannot be a shortcut. A lone letter
/// would be taken away from every other program.
pub fn check(s: &str) -> Result<String, &'static str> {
    const NEED: &str = "Add Ctrl, Alt or Win";
    let low = s.to_lowercase();
    let parts: Vec<&str> = low.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
    let is_mod = |p: &str| matches!(p, "ctrl" | "alt" | "shift" | "win");
    let keys: Vec<&str> = parts.iter().copied().filter(|p| !is_mod(p)).collect();
    let [key] = keys[..] else { return Err("Press one key together with Ctrl, Alt or Win") };
    let f_key = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=24).contains(&n));
    let has = |m| parts.contains(&m);
    if !f_key && !(has("ctrl") || has("alt") || has("win")) {
        return Err(NEED);
    }
    let mods = ["ctrl", "alt", "shift", "win"].into_iter().filter(|m| has(m));
    Ok(mods.chain([key]).collect::<Vec<_>>().join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_as_text() {
        assert_eq!(pretty("ctrl+alt+space"), "Ctrl + Alt + Space");
        assert_eq!(check("Shift+Ctrl+K"), Ok("ctrl+shift+k".into()));
        assert_eq!(check("f9"), Ok("f9".into()));
        assert!(check("k").is_err() && check("shift+k").is_err() && check("ctrl").is_err() && check("").is_err());
        assert_eq!(join(Mods { ctrl: true, shift: true, alt: false }, "x"), "ctrl+shift+x");
    }
}
