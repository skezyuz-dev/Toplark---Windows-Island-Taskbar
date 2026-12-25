//! Everything a phone or a script can make this PC do passes through [`run`]. It lets through what
//! is listed here and nothing else, so a new [`Action`] is out of reach until someone adds it on
//! purpose. In particular nothing about Claude and no `FocusProcess`.
use crate::shared::Shared;
use toplark_model::{Action, PowerAction, RemoteInput, Update};

fn allowed(a: &Action) -> bool {
    use Action::*;
    match a {
        MediaPlayPause | MediaNext | MediaPrev | MediaSeek(_) | SetVolume(_) | ToggleMute | ToggleMic => true,
        Screenshot | ToggleRecording | ShowDesktop => true,
        Power(p) => matches!(p, PowerAction::Lock | PowerAction::Sleep | PowerAction::Restart | PowerAction::ShutDown),
        // The caller has checked that it is the id of an app Windows lists.
        Launch(_) => true,
        Remote(i) => match i {
            RemoteInput::MouseMove(x, y) | RemoteInput::Scroll(x, y) => x.is_finite() && y.is_finite(),
            RemoteInput::MouseButton(..) | RemoteInput::Text(_) => true,
            RemoteInput::Key(k) | RemoteInput::KeyState(k, _) => valid_key(k),
        },
        _ => false,
    }
}

/// Returns whether it was passed on.
pub fn run(shared: &Shared, a: Action) -> bool {
    let ok = allowed(&a);
    if ok {
        shared.tx.send(Update::Run(a));
    }
    ok
}

/// "ctrl+shift+t", "f5", "a".
pub fn valid_key(k: &str) -> bool {
    const NAMED: [&str; 28] = [
        "enter", "esc", "space", "tab", "backspace", "delete", "insert", "home", "end", "pageup", "pagedown", "left", "right", "up", "down", "plus",
        "minus", "printscreen", "win", "ctrl", "shift", "alt", "volumeup", "volumedown", "volumemute", "playpause", "next", "prev",
    ];
    let mut parts: Vec<&str> = k.split('+').collect();
    let Some(key) = parts.pop() else { return false };
    let f = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=24).contains(&n));
    let one = key.len() == 1 && key.bytes().all(|b| b.is_ascii_graphic() && !b.is_ascii_uppercase());
    parts.len() <= 3 && parts.iter().all(|m| matches!(*m, "ctrl" | "shift" | "alt" | "win")) && (f || one || NAMED.contains(&key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use toplark_model::{MenuItem, Tab};
    #[test]
    fn only_listed_actions_pass() {
        let menu = Action::ShowMenu { items: vec![MenuItem::new("x", Action::ClaudeConnect)], anchor: Default::default() };
        let refused = [
            Action::ClaudeConnect,
            Action::ClaudeDisconnect,
            Action::FocusProcess(1),
            Action::OpenLedge(Tab::Claude),
            Action::Quit,
            Action::EndProcess(1),
            Action::LaunchAdmin("cmd".into()),
            Action::Power(PowerAction::SignOut),
            Action::Remote(RemoteInput::Key("rm -rf".into())),
            Action::Remote(RemoteInput::MouseMove(f32::NAN, 0.)),
            menu,
        ];
        for a in refused {
            assert!(!allowed(&a), "{a:?}");
        }
        assert!(allowed(&Action::MediaNext) && allowed(&Action::Power(PowerAction::Lock)));
    }
    #[test]
    fn keys() {
        for k in ["enter", "ctrl+shift+t", "f5", "f24", "win+g", "alt+tab", "a", "."] {
            assert!(valid_key(k), "{k}");
        }
        for k in ["", "+", "f0", "f25", "ctrl+", "ctrl++", "A", "é", "ctrl+alt+shift+win+x", "enter+a", "ab"] {
            assert!(!valid_key(k), "{k}");
        }
    }
}
