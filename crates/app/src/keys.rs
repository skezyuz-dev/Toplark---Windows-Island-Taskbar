//! Keyboard logic without Windows calls: hotkey text, and the state machine behind the low-level
//! hook that adds the Win key, Win+digits and Alt+Tab.

pub const VK_BACK: u32 = 0x08;
pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0d;
pub const VK_ESCAPE: u32 = 0x1b;
pub const VK_LWIN: u32 = 0x5b;
pub const VK_RWIN: u32 = 0x5c;

pub const MOD_ALT: u32 = 1;
pub const MOD_CTRL: u32 = 2;
pub const MOD_SHIFT: u32 = 4;
pub const MOD_WIN: u32 = 8;

/// Parses "ctrl+alt+m" into RegisterHotKey's modifier bits and a virtual key.
/// A lone letter or digit is refused: registering it would take the key away from every app.
pub fn parse_hotkey(s: &str) -> Option<(u32, u32)> {
    let (mut mods, mut key) = (0, None);
    for part in s.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        match part.as_str() {
            "ctrl" | "control" => mods |= MOD_CTRL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "super" => mods |= MOD_WIN,
            p if key.is_none() => key = Some(vk_from_name(p)?),
            _ => return None,
        }
    }
    let key = key?;
    let function_key = (0x70..=0x87).contains(&key);
    (mods & (MOD_CTRL | MOD_ALT | MOD_WIN) != 0 || function_key).then_some((mods, key))
}

pub fn vk_from_name(p: &str) -> Option<u32> {
    let b = p.as_bytes();
    if let [c] = b {
        return match c {
            b'a'..=b'z' => Some((c - 32) as u32),
            b'0'..=b'9' => Some(*c as u32),
            b',' => Some(0xbc),
            b'-' => Some(0xbd),
            b'.' => Some(0xbe),
            b'=' => Some(0xbb),
            b';' => Some(0xba),
            b'/' => Some(0xbf),
            b'`' => Some(0xc0),
            b'[' => Some(0xdb),
            b'\\' => Some(0xdc),
            b']' => Some(0xdd),
            b'\'' => Some(0xde),
            _ => None,
        };
    }
    if let Some(n) = p.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then_some(0x6f + n);
    }
    Some(match p {
        "space" => 0x20,
        "enter" | "return" => VK_RETURN,
        "tab" => VK_TAB,
        "esc" | "escape" => VK_ESCAPE,
        "backspace" => VK_BACK,
        "delete" | "del" => 0x2e,
        "insert" | "ins" => 0x2d,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "pause" => 0x13,
        "printscreen" | "prtsc" => 0x2c,
        _ => return None,
    })
}

/// The opposite of [`vk_from_name`]; `None` for keys a shortcut cannot use, such as a lone Ctrl.
pub fn name_from_vk(vk: u32) -> Option<String> {
    const NAMED: [&str; 28] = [
        "space", "enter", "tab", "esc", "backspace", "delete", "insert", "home", "end", "pageup", "pagedown", "left", "up", "right",
        "down", "pause", "printscreen", ",", "-", ".", "=", ";", "/", "`", "[", "\\", "]", "'",
    ];
    match vk {
        0x30..=0x39 | 0x41..=0x5a => Some((vk as u8 as char).to_ascii_lowercase().to_string()),
        0x70..=0x87 => Some(format!("f{}", vk - 0x6f)),
        _ => NAMED.iter().find(|n| vk_from_name(n) == Some(vk)).map(|n| n.to_string()),
    }
}
/// Text for a pressed combination, in the form [`parse_hotkey`] reads.
pub fn hotkey_text(mods: u32, vk: u32) -> Option<String> {
    let names = [(MOD_CTRL, "ctrl+"), (MOD_WIN, "win+"), (MOD_ALT, "alt+"), (MOD_SHIFT, "shift+")];
    let front: String = names.iter().filter(|(m, _)| mods & m != 0).map(|(_, n)| *n).collect();
    Some(front + &name_from_vk(vk)?)
}

/// What the hook is allowed to take over right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grab {
    pub start: bool,
    pub digits: bool,
    pub alt_tab: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookEvent {
    Start,
    /// 0-based button for Win+1..Win+0.
    Digit(u8),
    AltTab(i32),
    AltTabCommit,
    AltTabCancel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pass {
    /// Let the key through unchanged.
    #[default]
    Through,
    Swallow,
    /// Swallow, and tap an unused key so releasing the held Win/Alt does not open Start or a menu bar.
    SwallowMasked,
    /// Replace the Win release by "unused key, then Win release": Windows then sees a combination
    /// and leaves its own Start closed.
    ReplaceWinUp,
}

#[derive(Debug, Default)]
pub struct KeyMachine {
    win: bool,
    /// Another key was pressed while Win was held.
    win_used: bool,
    alt: bool,
    ctrl: bool,
    shift: bool,
    switching: bool,
    swallowed_digits: u16,
}

impl KeyMachine {
    /// The hook can miss releases (lock screen, elevated windows); the caller reports what is
    /// really held before each key. A switcher whose Alt is long up must end, or it would go on
    /// taking Escape, Tab and the arrow keys away from every program.
    pub fn resync(&mut self, win: bool, alt: bool) -> Option<HookEvent> {
        if !win {
            self.win = false;
        }
        if !alt {
            self.alt = false;
            return std::mem::take(&mut self.switching).then_some(HookEvent::AltTabCancel);
        }
        None
    }

    #[cfg(test)]
    fn is_switching(&self) -> bool {
        self.switching
    }

    pub fn key(&mut self, vk: u32, down: bool, g: Grab) -> (Pass, Option<HookEvent>) {
        use Pass::*;
        match vk {
            VK_LWIN | VK_RWIN => {
                if down {
                    // Auto-repeat must not forget that a combination was used.
                    if !self.win {
                        self.win = true;
                        self.win_used = self.ctrl || self.alt || self.shift;
                    }
                    return (Through, None);
                }
                let alone = self.win && !self.win_used;
                self.win = false;
                if alone && g.start {
                    return (ReplaceWinUp, Some(HookEvent::Start));
                }
                return (Through, None);
            }
            0x12 | 0xa4 | 0xa5 => {
                self.alt = down;
                if self.win && down {
                    self.win_used = true;
                }
                if !down && std::mem::take(&mut self.switching) {
                    return (Through, Some(HookEvent::AltTabCommit));
                }
                return (Through, None);
            }
            0x11 | 0xa2 | 0xa3 => self.ctrl = down,
            0x10 | 0xa0 | 0xa1 => self.shift = down,
            _ => {}
        }
        if self.win && down {
            self.win_used = true;
        }
        if self.switching {
            let step = match vk {
                VK_TAB => Some(if self.shift { -1 } else { 1 }),
                0x25 | 0x26 => Some(-1),
                0x27 | 0x28 => Some(1),
                VK_ESCAPE => {
                    if down {
                        self.switching = false;
                        return (Swallow, Some(HookEvent::AltTabCancel));
                    }
                    None
                }
                _ => return (Through, None),
            };
            return (Swallow, step.filter(|_| down).map(HookEvent::AltTab));
        }
        if vk == VK_TAB && down && self.alt && !self.ctrl && !self.win && g.alt_tab {
            self.switching = true;
            return (SwallowMasked, Some(HookEvent::AltTab(if self.shift { -1 } else { 1 })));
        }
        if let d @ 0x30..=0x39 = vk {
            let bit = 1 << (d - 0x30);
            if down && self.win && !self.ctrl && !self.alt && !self.shift && g.digits {
                let repeat = self.swallowed_digits & bit != 0;
                self.swallowed_digits |= bit;
                let n = if d == 0x30 { 9 } else { (d - 0x31) as u8 };
                return (SwallowMasked, (!repeat).then_some(HookEvent::Digit(n)));
            }
            if !down && self.swallowed_digits & bit != 0 {
                self.swallowed_digits &= !bit;
                return (Swallow, None);
            }
        }
        (Through, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recorded_shortcuts_parse_back() {
        assert_eq!(hotkey_text(MOD_CTRL | MOD_ALT, 0x4d).as_deref(), Some("ctrl+alt+m"));
        assert_eq!(hotkey_text(MOD_WIN | MOD_SHIFT, 0x4b).as_deref(), Some("win+shift+k"));
        assert_eq!(hotkey_text(0, 0x78).as_deref(), Some("f9"));
        assert_eq!(hotkey_text(MOD_CTRL, 0x11), None);
        for vk in 0..256 {
            if let Some(t) = hotkey_text(MOD_CTRL | MOD_SHIFT, vk) {
                assert_eq!(parse_hotkey(&t), Some((MOD_CTRL | MOD_SHIFT, vk)), "{t}");
            }
        }
    }
    const ALL: Grab = Grab { start: true, digits: true, alt_tab: true };

    #[test]
    fn hotkeys_parse() {
        assert_eq!(parse_hotkey("ctrl+alt+m"), Some((MOD_CTRL | MOD_ALT, 0x4d)));
        assert_eq!(parse_hotkey("Ctrl + Alt + Space"), Some((MOD_CTRL | MOD_ALT, 0x20)));
        assert_eq!(parse_hotkey("f9"), Some((0, 0x78)));
        for bad in ["", "m", "shift+m", "ctrl+alt", "ctrl+a+b", "ctrl+wat", "ctrl++"] {
            assert_eq!(parse_hotkey(bad), None, "{bad}");
        }
    }

    #[test]
    fn win_alone_opens_start_and_combinations_do_not() {
        let mut k = KeyMachine::default();
        assert_eq!(k.key(VK_LWIN, true, ALL), (Pass::Through, None));
        assert_eq!(k.key(VK_LWIN, true, ALL), (Pass::Through, None));
        assert_eq!(k.key(VK_LWIN, false, ALL), (Pass::ReplaceWinUp, Some(HookEvent::Start)));
        k.key(VK_LWIN, true, ALL);
        assert_eq!(k.key(0x45, true, ALL), (Pass::Through, None)); // Win+E
        k.key(VK_LWIN, true, ALL); // auto-repeat
        k.key(0x45, false, ALL);
        assert_eq!(k.key(VK_LWIN, false, ALL), (Pass::Through, None));
        k.key(VK_LWIN, true, ALL);
        assert_eq!(k.key(VK_LWIN, false, Grab::default()), (Pass::Through, None));
    }

    #[test]
    fn digits() {
        let mut k = KeyMachine::default();
        k.key(VK_LWIN, true, ALL);
        assert_eq!(k.key(0x31, true, ALL), (Pass::SwallowMasked, Some(HookEvent::Digit(0))));
        assert_eq!(k.key(0x31, true, ALL).1, None);
        assert_eq!(k.key(0x31, false, ALL), (Pass::Swallow, None));
        assert_eq!(k.key(0x30, true, ALL).1, Some(HookEvent::Digit(9)));
        k.key(0x30, false, ALL);
        assert_eq!(k.key(VK_LWIN, false, ALL), (Pass::Through, None));
        assert_eq!(k.key(0x31, true, ALL), (Pass::Through, None));
    }

    #[test]
    fn alt_tab_session() {
        let mut k = KeyMachine::default();
        k.key(0xa4, true, ALL);
        assert_eq!(k.key(VK_TAB, true, ALL), (Pass::SwallowMasked, Some(HookEvent::AltTab(1))));
        assert_eq!(k.key(VK_TAB, false, ALL), (Pass::Swallow, None));
        k.key(0xa0, true, ALL);
        assert_eq!(k.key(VK_TAB, true, ALL), (Pass::Swallow, Some(HookEvent::AltTab(-1))));
        k.key(0xa0, false, ALL);
        assert_eq!(k.key(0xa4, false, ALL), (Pass::Through, Some(HookEvent::AltTabCommit)));
        assert!(!k.is_switching());
        k.key(0xa4, true, ALL);
        assert_eq!(k.key(VK_TAB, true, Grab::default()), (Pass::Through, None));
        k.key(VK_TAB, true, ALL);
        assert_eq!(k.key(VK_ESCAPE, true, ALL), (Pass::Swallow, Some(HookEvent::AltTabCancel)));
        assert_eq!(k.key(0xa4, false, ALL), (Pass::Through, None));
    }

    #[test]
    fn missed_releases_are_forgotten() {
        let mut k = KeyMachine::default();
        k.key(VK_LWIN, true, ALL);
        k.resync(false, false);
        assert_eq!(k.key(0x31, true, ALL), (Pass::Through, None));

        k.key(0xa4, true, ALL);
        k.key(VK_TAB, true, ALL);
        assert_eq!(k.resync(false, true), None);
        assert_eq!(k.resync(false, false), Some(HookEvent::AltTabCancel));
        // Ctrl+Shift+Esc must reach Windows, which opens Task Manager for it.
        k.key(0xa2, true, ALL);
        k.key(0xa0, true, ALL);
        assert_eq!(k.key(VK_ESCAPE, true, ALL), (Pass::Through, None));
    }
}
