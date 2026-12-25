//! What may be asked for from outside the UI.
use toplark_model::Action;

/// Whether an action that arrived through `Update::Run` (phone, scripts) may run at all.
///
/// Changing Claude Code's settings and bringing its terminal forward are for the person at the
/// keyboard. The services refuse these too; this is the second barrier. Names are compared so that
/// a Claude action added later is refused until somebody decides otherwise.
pub fn may_run_remotely(a: &Action) -> bool {
    match a {
        Action::FocusProcess(_) => false,
        // A menu whose entries do what is refused above would only be a detour.
        Action::ShowMenu { items, .. } => items.iter().filter_map(|i| i.action.as_ref()).all(may_run_remotely),
        a => !format!("{a:?}").starts_with("Claude"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use toplark_model::{MenuItem, Tab};

    #[test]
    fn nothing_from_outside_reaches_claude() {
        let refused = [Action::ClaudeConnect, Action::ClaudeDisconnect, Action::FocusProcess(4)];
        for a in refused {
            assert!(!may_run_remotely(&a), "{a:?}");
            let menu = Action::ShowMenu { items: vec![MenuItem::new("Play", a)], anchor: Default::default() };
            assert!(!may_run_remotely(&menu));
        }
        for a in [Action::MediaNext, Action::CopyText("Claude".into()), Action::OpenLedge(Tab::Claude)] {
            assert!(may_run_remotely(&a), "{a:?}");
        }
    }
}
