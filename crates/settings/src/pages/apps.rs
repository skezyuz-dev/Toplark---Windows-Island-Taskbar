//! Games, Clipboard, Music, Notifications, Claude.
use super::parse;
use crate::spec::*;
use toplark_gfx::Icon;
use toplark_model::*;

pub fn games(cx: &Cx) -> Vec<Section> {
    let g = &cx.config.games;
    let show = |id, label: &str, help: &str, on, f: fn(&mut GameConfig) -> &mut bool| Row::new(id, label, help, toggle(on, move |c, v| *f(&mut c.games) = v)).words("strip overlay show");
    let mode = |m: InGames| match m {
        InGames::Strip => "Slim strip",
        InGames::Hide => "Hide",
        InGames::Stay => "Stay",
    };
    vec![
        section("", vec![Row::new("game_mode", "The ledge in games", "The strip shows the numbers chosen below and nothing else.", choice(g.mode, InGames::ALL, mode, |c, v| c.games.mode = v)).words("fullscreen overlay")]),
        section("On the strip", vec![
            show("game_fps", "Frames per second", "Windows reports each finished frame and Toplark counts them. The game is left alone.", g.show_fps, |g| &mut g.show_fps),
            show("game_graph", "Frame time graph", "Shows stutter that the average hides.", g.frametime_graph, |g| &mut g.frametime_graph),
            show("game_cpu", "CPU", "", g.show_cpu, |g| &mut g.show_cpu),
            show("game_gpu", "GPU", "", g.show_gpu, |g| &mut g.show_gpu),
            show("game_ram", "RAM", "", g.show_ram, |g| &mut g.show_ram),
            show("game_net", "Network", "", g.show_net, |g| &mut g.show_net),
            show("game_clock", "Clock", "", g.show_clock, |g| &mut g.show_clock),
        ]),
    ]
}

pub fn clipboard(cx: &Cx) -> Vec<Section> {
    let b = &cx.config.clipboard;
    vec![
        section("", vec![
            Row::new("clip_on", "Keep a history", "Text, links, pictures and files you copied. It never leaves this PC.", toggle(b.enabled, |c, v| c.clipboard.enabled = v)).words("clipboard copy paste"),
            Row::new("clip_max", "How many", "The oldest go first. Pinned ones stay.", slider(b.max_items as f32, (20., 500., 20.), |v| format!("{v:.0}"), |c, v| c.clipboard.max_items = v.round() as usize)).words("limit items size"),
            Row::new("clip_keep", "Remember after a restart", "", toggle(b.keep_after_restart, |c, v| c.clipboard.keep_after_restart = v)).words("save disk"),
            Row::new("clip_clear", "Clear the history", "Everything except what you pinned.", Control::Buttons(vec![act("Clear", Action::ClearClips).enabled(cx.state.clips.iter().any(|c| !c.pinned))])).words("delete erase"),
        ]),
        section("Never recorded", vec![Row::new("clip_ignore", "Apps", "Password managers that mark their copies as private are skipped anyway.", list(
            b.ignore_apps.clone(),
            "keeper.exe",
            |c, s, _| {
                let e = parse::exe(s)?;
                if !c.clipboard.ignore_apps.contains(&e) {
                    c.clipboard.ignore_apps.push(e);
                }
                Ok(())
            },
            |c, i| drop_at(&mut c.clipboard.ignore_apps, i),
        )).words("ignore password private exclude")]),
    ]
}

pub fn music(cx: &Cx) -> Vec<Section> {
    let c = cx.config;
    vec![
        section("Progress bar", vec![Row::new("progress", "", "", Control::Custom(Custom::Progress)).words("wave line hearts dots song")]),
        section("", vec![
            Row::new("lyrics", "Synced lyrics", "Asks lrclib.net for the words, which sends it the song's title, artist, album and length.", toggle(c.media.lyrics, |c, v| c.media.lyrics = v)).words("words text karaoke"),
            Row::new("visualizer", "Bars follow the sound", "They move to what your PC is really playing.", toggle(c.ledge.live_visualizer, |c, v| c.ledge.live_visualizer = v)).words("visualizer spectrum equalizer"),
        ]),
        section("Works with", vec![Row::new("players", "Any player Windows knows", "Spotify, browsers, and everything else that shows up in Windows' own media controls. There is nothing to connect.", Control::Plain).icon(Icon::Headphones).words("spotify youtube browser")]),
    ]
}

pub fn notifications(cx: &Cx) -> Vec<Section> {
    let n = &cx.config.notifications;
    let show = |id, label: &str, help: &str, on, f: fn(&mut NotificationConfig) -> &mut bool| Row::new(id, label, help, toggle(on, move |c, v| *f(&mut c.notifications) = v)).words("popup banner");
    vec![
        section("", vec![show("note_mirror", "Windows notifications on the ledge", "Windows may ask once whether that is allowed.", n.mirror, |n| &mut n.mirror)]),
        section("Show briefly when it happens", vec![
            show("note_volume", "Volume", "", n.volume_popup, |n| &mut n.volume_popup),
            show("note_battery", "Charging and low battery", "", n.battery_popup, |n| &mut n.battery_popup),
            show("note_device", "Headphones and other devices", "When they connect or leave.", n.device_popup, |n| &mut n.device_popup),
            show("note_download", "Downloads", "Progress of files arriving in your Downloads folder.", n.download_popup, |n| &mut n.download_popup),
        ]),
        section("Finished files", vec![Row::new("render_folder", "Watch a folder", "Tells you when a new file there is complete, such as a video export. Empty means off.", text(cx.config.render_folder.as_deref().unwrap_or(""), "D:\\Exports", |c, s| {
            c.render_folder = Some(parse::path(s)).filter(|p| !p.is_empty());
        })).words("render export video")]),
    ]
}

const HOOKS: &str = "Adds Toplark's status hooks to Claude Code's settings.json, so status is live and plan limits show. Disconnect removes only those.";
pub fn claude(cx: &Cx) -> Vec<Section> {
    let s = &cx.state.claude;
    let on = cx.config.claude.enabled;
    let placed = cx.config.widgets.iter().any(|w| w.kind == WidgetKind::Claude);
    let (label, help, button) = match (s.found, s.connected) {
        // Hooks can still be there, and removable, while watching is off.
        (_, true) => ("Connected", HOOKS, act("Disconnect", Action::ClaudeDisconnect)),
        (true, _) => ("Not connected", HOOKS, act("Connect", Action::ClaudeConnect).primary().enabled(on)),
        _ if !on => ("Not connected", HOOKS, act("Connect", Action::ClaudeConnect).enabled(false)),
        _ => ("Claude Code was not found", "Install it, start it once, and this page changes by itself.", act("Get it", Action::Launch("https://code.claude.com".into()))),
    };
    vec![
        section("", vec![
            Row::new("claude_on", "Watch Claude Code", "Shows its sessions, which wait for you, today's use and your plan's limits.", toggle(on, |c, v| c.claude.enabled = v)).words("agent sessions usage tokens"),
            Row::new("claude_hooks", label, help, Control::Buttons(vec![button])).words("hooks connect disconnect settings.json"),
            Row::new("claude_widget", "Widget", "For your desktop. There is a tab on the ledge too.", Control::Buttons(vec![act(if placed { "On your desktop" } else { "Add the widget" }, super::add(WidgetKind::Claude)).enabled(!placed)])),
        ]),
        section("", vec![Row::new("claude_privacy", "Toplark only watches", "It reads Claude Code's files on this PC and sends nothing anywhere.", Control::Plain).icon(Icon::ShieldCheck).words("privacy")]),
    ]
}
