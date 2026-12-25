//! How windows become taskbar buttons.
use toplark_model::{TaskGroup, Win};

/// What Windows tells us about a top-level window.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub visible: bool,
    pub cloaked: bool,
    pub owned: bool,
    pub tool_window: bool,
    pub app_window: bool,
    pub no_activate: bool,
    /// The app removed itself through ITaskbarList::DeleteTab.
    pub tab_deleted: bool,
    pub title_empty: bool,
    pub class: String,
}

/// The same choice Explorer makes for its own buttons.
pub fn on_taskbar(f: &Facts) -> bool {
    const SHELL: [&str; 7] = [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "Windows.UI.Core.CoreWindow",
        "XamlExplorerHostLedgeWindow",
        "Shell_InputSwitchTopLevelWindow",
    ];
    if !f.visible || f.cloaked || f.tab_deleted || SHELL.contains(&f.class.as_str()) {
        return false;
    }
    f.app_window || (!f.owned && !f.tool_window && !f.no_activate && !f.title_empty)
}

/// One name per app, however a window or shortcut spells it.
pub fn canonical_id(id: &str) -> String {
    let path_like = id.contains(":\\") || id.starts_with("\\\\");
    if path_like {
        let l = id.to_lowercase();
        return if l.ends_with("\\windows\\explorer.exe") { "Microsoft.Windows.Explorer".into() } else { l };
    }
    id.to_string()
}

/// Unread count from titles such as "(3) Inbox".
pub fn title_badge(title: &str) -> u32 {
    let Some(rest) = title.trim_start().strip_prefix('(') else { return 0 };
    let Some((n, _)) = rest.split_once(')') else { return 0 };
    let n = n.trim_end_matches('+');
    if n.is_empty() || n.len() > 5 { 0 } else { n.parse().unwrap_or(0) }
}

pub struct GroupInfo {
    pub name: String,
    pub icon: Option<toplark_gfx::Image>,
}

/// Pins first and in their order, then running apps in the order they first appeared.
/// `order` remembers that order between calls.
pub fn build_groups(
    windows: &[Win],
    pins: &[String],
    order: &mut Vec<String>,
    active: isize,
    attention: &[isize],
    mut info: impl FnMut(&str) -> GroupInfo,
) -> Vec<TaskGroup> {
    order.retain(|id| windows.iter().any(|w| same(&w.group, id)));
    for w in windows {
        if !order.iter().any(|id| same(id, &w.group)) {
            order.push(w.group.clone());
        }
    }
    let mut ids: Vec<(String, bool)> = vec![];
    for (id, pinned) in pins.iter().map(|p| (canonical_id(p), true)).chain(order.iter().map(|o| (o.clone(), false))) {
        if !id.is_empty() && !ids.iter().any(|(i, _)| same(i, &id)) {
            ids.push((id, pinned));
        }
    }
    ids.into_iter()
        .map(|(id, pinned)| {
            // Oldest first, so buttons of one app keep their places while focus moves around.
            let mut wins: Vec<Win> = windows.iter().filter(|w| same(&w.group, &id)).cloned().collect();
            wins.sort_by_key(|w| w.hwnd);
            let i = info(&id);
            TaskGroup {
                active: wins.iter().any(|w| w.hwnd == active),
                attention: wins.iter().any(|w| attention.contains(&w.hwnd)),
                badge: wins.iter().map(|w| title_badge(&w.title)).max().unwrap_or(0),
                progress: None,
                name: i.name,
                icon: i.icon,
                id,
                pinned,
                windows: wins,
            }
        })
        .collect()
}
pub fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// What a click on a taskbar button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Launch,
    Focus(isize),
    Minimize(isize),
}
/// `mru` is every window, most recent first.
pub fn click(windows: &[isize], active: isize, mru: &[isize]) -> Click {
    let mut mine: Vec<isize> = mru.iter().copied().filter(|h| windows.contains(h)).collect();
    mine.extend(windows.iter().filter(|h| !mru.contains(h)));
    match (mine.as_slice(), windows.contains(&active)) {
        ([], _) => Click::Launch,
        ([one], true) => Click::Minimize(*one),
        // Several windows: walk through them, least recently used first.
        ([.., last], true) => Click::Focus(*last),
        ([first, ..], false) => Click::Focus(*first),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct R {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}
impl R {
    fn covers(&self, o: &R) -> bool {
        self.l <= o.l && self.t <= o.t && self.r >= o.r && self.b >= o.b && o.r > o.l && o.b > o.t
    }
}
/// (maximized, fullscreen) for the window in front.
pub fn coverage(window: R, monitor: R, zoomed: bool, has_caption: bool, is_desktop: bool) -> (bool, bool) {
    if is_desktop {
        return (false, false);
    }
    let full = window.covers(&monitor) && !(zoomed && has_caption);
    (zoomed || full, full)
}

/// Fullscreen programs that are not games.
pub fn is_not_a_game(exe: &str) -> bool {
    const NOT: [&str; 34] = [
        "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe", "zen.exe", "librewolf.exe",
        "vlc.exe", "mpv.exe", "mpc-hc64.exe", "mpc-be64.exe", "potplayermini64.exe", "wmplayer.exe", "spotify.exe", "netflix.exe",
        "explorer.exe", "powerpnt.exe", "winword.exe", "excel.exe", "acrobat.exe", "photos.exe", "video.ui.exe",
        "microsoft.media.player.exe", "applicationframehost.exe", "code.exe", "devenv.exe", "windowsterminal.exe", "obs64.exe",
        "lockapp.exe", "mstsc.exe", "teams.exe", "ms-teams.exe",
    ];
    NOT.iter().any(|n| n.eq_ignore_ascii_case(exe))
}

/// Killing one of these takes Windows (or the session) down.
pub fn is_vital_process(pid: u32, exe: &str) -> bool {
    const VITAL: [&str; 17] = [
        "system", "registry", "memory compression", "secure system", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe",
        "services.exe", "lsass.exe", "lsaiso.exe", "svchost.exe", "dwm.exe", "fontdrvhost.exe", "explorer.exe", "sihost.exe",
        "logonui.exe",
    ];
    pid <= 4 || exe.is_empty() || VITAL.iter().any(|n| n.eq_ignore_ascii_case(exe))
}

/// Start menu entries that are documents or uninstallers rather than apps.
pub fn is_app_entry(name: &str, target: Option<&str>) -> bool {
    let n = name.trim().to_lowercase();
    if n.is_empty() || n.starts_with("uninstall") || n.starts_with("ms-resource:") {
        return false;
    }
    let Some(ext) = target.and_then(|t| t.rsplit('\\').next()).and_then(|f| f.rsplit_once('.')).map(|e| e.1.to_lowercase()) else {
        return true;
    };
    !matches!(ext.as_str(), "txt" | "chm" | "htm" | "html" | "url" | "pdf" | "rtf" | "hlp" | "md" | "ini" | "log")
}

/// A bare file name of something Windows itself opens: "taskmgr.exe", "devmgmt.msc", "main.cpl".
pub fn is_system_tool(id: &str) -> bool {
    let l = id.to_ascii_lowercase();
    !l.contains(['\\', '/', ':', '"', '!']) && [".exe", ".msc", ".cpl"].iter().any(|e| l.len() > e.len() && l.ends_with(e))
}
/// "Spotify.exe" / "C:\x\Spotify.exe" -> "Spotify".
pub fn exe_stem(path: &str) -> String {
    let f = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let cut = f.len().saturating_sub(4);
    if f.is_char_boundary(cut) && f[cut..].eq_ignore_ascii_case(".exe") { f[..cut].to_string() } else { f.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn normal() -> Facts {
        Facts { visible: true, class: "Notepad".into(), ..Default::default() }
    }
    fn win(hwnd: isize, group: &str) -> Win {
        Win { hwnd, group: group.into(), title: format!("({hwnd}) x"), ..Default::default() }
    }
    fn info(_: &str) -> GroupInfo {
        GroupInfo { name: "n".into(), icon: None }
    }

    #[test]
    fn filter_like_explorer() {
        assert!(on_taskbar(&normal()));
        assert!(!on_taskbar(&Facts { visible: false, ..normal() }));
        assert!(!on_taskbar(&Facts { cloaked: true, ..normal() }));
        assert!(!on_taskbar(&Facts { owned: true, ..normal() }));
        assert!(on_taskbar(&Facts { owned: true, app_window: true, ..normal() }));
        assert!(!on_taskbar(&Facts { tool_window: true, ..normal() }));
        assert!(!on_taskbar(&Facts { no_activate: true, ..normal() }));
        assert!(!on_taskbar(&Facts { tab_deleted: true, ..normal() }));
        assert!(!on_taskbar(&Facts { class: "Progman".into(), app_window: true, ..normal() }));
    }
    #[test]
    fn groups_keep_pin_order_then_first_seen() {
        let mut order = vec![];
        let ws = [win(5, "b"), win(3, "c"), win(9, "b")];
        let g = build_groups(&ws, &["a".into(), "C".into(), "a".into()], &mut order, 9, &[3], info);
        assert_eq!(g.iter().map(|g| (g.id.as_str(), g.pinned, g.windows.len())).collect::<Vec<_>>(), [("a", true, 0), ("C", true, 1), ("b", false, 2)]);
        assert!(g[2].active && !g[1].active && g[1].attention);
        assert_eq!(g[2].windows[0].hwnd, 5);
        assert_eq!(g[2].badge, 9);
        // MRU changes must not move buttons.
        let g = build_groups(&[win(3, "c"), win(7, "d"), win(9, "b")], &[], &mut order, 3, &[], info);
        assert_eq!(g.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["b", "c", "d"]);
    }
    #[test]
    fn clicks() {
        assert_eq!(click(&[], 1, &[1]), Click::Launch);
        assert_eq!(click(&[1], 1, &[1, 2]), Click::Minimize(1));
        assert_eq!(click(&[1, 3], 2, &[2, 3, 1]), Click::Focus(3));
        assert_eq!(click(&[1, 3], 3, &[3, 2, 1]), Click::Focus(1));
        assert_eq!(click(&[8], 2, &[2]), Click::Focus(8));
    }
    #[test]
    fn badges() {
        assert_eq!(title_badge("(12) Inbox"), 12);
        assert_eq!(title_badge("(99+) Chat"), 99);
        for t in ["", "(", "()", "(copy) a", "Inbox (3)", "(123456789) x", "(-1)"] {
            assert_eq!(title_badge(t), 0, "{t}");
        }
    }
    #[test]
    fn ids() {
        assert_eq!(canonical_id("C:\\Windows\\Explorer.EXE"), "Microsoft.Windows.Explorer");
        assert_eq!(canonical_id("C:\\Program Files\\A.exe"), "c:\\program files\\a.exe");
        assert_eq!(canonical_id("Chrome.UserData.Profile1"), "Chrome.UserData.Profile1");
        assert_eq!(exe_stem("C:\\x\\Spotify.EXE"), "Spotify");
        assert_eq!(exe_stem("é"), "é");
        assert_eq!(exe_stem(""), "");
    }
    #[test]
    fn foreground() {
        let m = R { l: 0, t: 0, r: 1920, b: 1080 };
        let max = R { l: -8, t: -8, r: 1928, b: 1040 };
        assert_eq!(coverage(max, m, true, true, false), (true, false));
        // Auto-hidden taskbar: a maximised window covers the screen but is no fullscreen app.
        assert_eq!(coverage(R { l: -8, t: -8, r: 1928, b: 1088 }, m, true, true, false), (true, false));
        assert_eq!(coverage(m, m, false, false, false), (true, true));
        assert_eq!(coverage(m, m, false, false, true), (false, false));
        assert_eq!(coverage(R { l: 5, t: 5, r: 90, b: 90 }, m, false, true, false), (false, false));
    }
    #[test]
    fn processes_and_entries() {
        assert!(is_system_tool("taskmgr.exe") && is_system_tool("devmgmt.msc") && is_system_tool("Main.cpl"));
        assert!(!is_system_tool("..\\a.exe") && !is_system_tool("ms-settings:") && !is_system_tool("Contoso.App") && !is_system_tool(".exe"));
        assert!(is_vital_process(4, "x.exe") && is_vital_process(900, "LSASS.exe") && !is_vital_process(900, "notepad.exe"));
        assert!(is_app_entry("Paint", None) && is_app_entry("Git", Some("C:\\git\\git-bash.exe")));
        assert!(!is_app_entry("Uninstall Git", None) && !is_app_entry("Manual", Some("C:\\a\\b.CHM")));
    }
}
