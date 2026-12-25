//! The contract between Toplark's parts.
//!
//! * [`State`] is everything the UI can show. Only the app thread owns it; services never touch it,
//!   they send [`Update`]s which `State::apply` folds in.
//! * [`Config`] is what the user can change, saved as JSON.
//! * [`Action`] is everything the UI can ask for. Scenes return actions; the app routes them.
//! * [`Scene`] is one drawable surface (ledge, taskbar, a widget, settings...).
mod action;
mod config;
pub mod demo;
mod scene;
mod state;
mod theme;

pub use action::*;
pub use config::*;
pub use scene::*;
pub use state::*;
pub use theme::*;

/// The one place the product name lives.
pub const APP_NAME: &str = "Toplark";
/// Loopback port Claude Code's hooks report to; open only while connected.
pub const CLAUDE_PORT: u16 = 47313;
/// Loopback port for scripts (`/notify`, `/tile`, `/agent`).
pub const SCRIPT_PORT: u16 = 47311;
/// LAN port for phone transfer and the phone remote (only open while in use).
pub const PHONE_PORT: u16 = 47312;
