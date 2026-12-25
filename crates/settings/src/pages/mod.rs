//! The pages, in the order of the navigation.
mod apps;
mod look;
mod online;
mod parse;
mod surfaces;
mod system;

use crate::spec::Section;
use toplark_gfx::Icon;
use toplark_model::Cx;

pub use look::theme_ids;
pub use surfaces::{add, tab_name};

pub struct Page {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: Icon,
    pub build: fn(&Cx) -> Vec<Section>,
}
const fn page(id: &'static str, title: &'static str, icon: Icon, build: fn(&Cx) -> Vec<Section>) -> Page {
    Page { id, title, icon, build }
}
pub const PAGES: &[Page] = &[
    page("general", "General", Icon::Settings, system::general),
    page("appearance", "Appearance", Icon::Palette, look::appearance),
    page("ledge", "Ledge", Icon::PanelTop, surfaces::ledge),
    page("taskbar", "Taskbar", Icon::PanelBottom, surfaces::taskbar),
    page("start", "Start", Icon::Grid2x2, surfaces::start),
    page("widgets", "Widgets", Icon::LayoutDashboard, surfaces::widgets),
    page("wallpaper", "Wallpaper", Icon::Image, look::wallpaper),
    page("games", "Games", Icon::Gamepad2, apps::games),
    page("clipboard", "Clipboard", Icon::Clipboard, apps::clipboard),
    page("music", "Music", Icon::EighthNotes, apps::music),
    page("weather", "Weather", Icon::CloudSun, online::weather),
    page("notifications", "Notifications", Icon::Bell, apps::notifications),
    page("phone", "Phone", Icon::Smartphone, online::phone),
    page("claude", "Coding sessions", Icon::Code, apps::claude),
    page("agents", "Agents & scripts", Icon::Terminal, online::agents),
    page("shortcuts", "Shortcuts", Icon::Keyboard, system::shortcuts),
    page("about", "About", Icon::Info, system::about),
];
