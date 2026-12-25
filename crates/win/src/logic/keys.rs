//! Key names used by the phone remote, as virtual-key codes.

/// "ctrl+shift+t" -> [0x11, 0x10, 0x54]. `None` when any part is unknown.
pub fn parse_combo(s: &str) -> Option<Vec<u16>> {
    let s = s.trim();
    if s == "+" {
        return Some(vec![0xBB]);
    }
    let v: Option<Vec<u16>> = s.split('+').map(|p| vk(p.trim())).collect();
    v.filter(|v| !v.is_empty() && v.len() <= 5)
}

pub fn vk(name: &str) -> Option<u16> {
    let n = name.to_ascii_lowercase();
    if let [c] = n.as_bytes() {
        if c.is_ascii_alphanumeric() {
            return Some(c.to_ascii_uppercase() as u16);
        }
    }
    if let Some(f) = n.strip_prefix('f').and_then(|f| f.parse::<u16>().ok()) {
        return (1..=24).contains(&f).then_some(0x6F + f);
    }
    Some(match n.as_str() {
        "ctrl" | "control" => 0x11,
        "shift" => 0x10,
        "alt" => 0x12,
        "win" | "super" | "meta" => 0x5B,
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "space" => 0x20,
        "tab" => 0x09,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "menu" | "apps" => 0x5D,
        "printscreen" => 0x2C,
        "capslock" => 0x14,
        "volumemute" | "mute" => 0xAD,
        "volumedown" => 0xAE,
        "volumeup" => 0xAF,
        "next" | "medianext" => 0xB0,
        "prev" | "mediaprev" => 0xB1,
        "stop" | "mediastop" => 0xB2,
        "playpause" | "mediaplaypause" => 0xB3,
        "browserback" => 0xA6,
        "browserforward" => 0xA7,
        ";" => 0xBA,
        "=" | "plus" => 0xBB,
        "," => 0xBC,
        "-" | "minus" => 0xBD,
        "." => 0xBE,
        "/" => 0xBF,
        "`" => 0xC0,
        "[" => 0xDB,
        "\\" => 0xDC,
        "]" => 0xDD,
        "'" => 0xDE,
        _ => return None,
    })
}

/// Keys that need KEYEVENTF_EXTENDEDKEY, or programs see the numeric pad instead.
pub fn is_extended(vk: u16) -> bool {
    matches!(vk, 0x21..=0x28 | 0x2C..=0x2E | 0x5B..=0x5D | 0xA3 | 0xA5..=0xB7)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combos() {
        assert_eq!(parse_combo("Ctrl+Shift+T"), Some(vec![0x11, 0x10, 0x54]));
        assert_eq!(parse_combo("f5"), Some(vec![0x74]));
        assert_eq!(parse_combo("+"), Some(vec![0xBB]));
        for bad in ["", "ctrl+", "f0", "f99", "hello", "ctrl+é", "a+b+c+d+e+f"] {
            assert_eq!(parse_combo(bad), None, "{bad}");
        }
        assert!(is_extended(0x25) && !is_extended(0x41));
    }
}
