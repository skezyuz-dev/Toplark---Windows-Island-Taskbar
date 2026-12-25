//! Command palette: one box for apps, files, settings and everything Toplark itself can do.
use crate::common::*;
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::{FieldResult, TextField};
use std::time::Duration;

const W: f32 = 640.;
const HEAD: f32 = 66.;
const ROW: f32 = 44.;
const GROUP: f32 = 32.;
const FOOT: f32 = 34.;
const LIST_MAX: f32 = 400.;
const RADIUS: f32 = 9.;

/// Ctrl+Alt+Space command palette.
pub struct Palette {
    field: TextField,
    rows: Vec<Row>,
    sel: usize,
    hover_ok: bool,
    scroll: Scroll,
    height: Spring,
    glow: Spring,
    intro: Spring,
    blink: f32,
    /// What `rows` was built from.
    built: Option<(String, u64)>,
    cache: PanelCache,
}

#[derive(Clone)]
pub enum Row {
    Group(&'static str),
    Item(Entry),
}
#[derive(Clone)]
pub struct Entry {
    pub title: String,
    pub note: String,
    pub glyph: Glyph,
    pub action: Action,
}
#[derive(Clone)]
pub enum Glyph {
    Icon(Icon),
    Image(Image),
    /// Initial on a coloured tile.
    Letter,
}
impl Entry {
    /// What choosing it does.
    pub fn run(&self, cx: &Cx) -> Action {
        match &self.action {
            // Theme entries were made from the settings of that moment: take over only the theme.
            Action::SetConfig(c) => {
                let mut now = cx.config.clone();
                now.theme = c.theme.clone();
                Action::SetConfig(Box::new(now))
            }
            a => a.clone(),
        }
    }
}
impl Row {
    pub fn h(&self) -> f32 {
        if matches!(self, Row::Group(_)) { GROUP } else { ROW }
    }
}

/// Everything Toplark can do, as (group, title, extra search words, icon, action).
fn commands(cx: &Cx) -> Vec<(&'static str, Entry)> {
    let mut v = vec![];
    let mut add = |g, title: &str, note: &str, i, action| {
        v.push((g, Entry { title: title.into(), note: note.into(), glyph: Glyph::Icon(i), action }));
    };
    let s = cx.state;
    let open = |id: &str| Action::OpenSettings(Some(id.into()));
    const DO: &str = "Commands";
    add(DO, "Take a screenshot", "Capture the screen", Icon::Camera, Action::Screenshot);
    add(DO, "Snip part of the screen", "Capture an area", Icon::Crop, Action::Snip);
    add(DO, if s.recording.is_some() { "Stop recording" } else { "Record the screen" }, "Capture video", Icon::Video, Action::ToggleRecording);
    add(DO, "Pick a colour", "Copy any pixel's colour", Icon::Pipette, Action::PickColor);
    let muted = s.audio.mic_muted;
    add(DO, if muted { "Unmute the microphone" } else { "Mute the microphone" }, "Mic for every app", if muted { Icon::Mic } else { Icon::MicOff }, Action::ToggleMic);
    add(DO, if s.audio.muted { "Unmute sound" } else { "Mute sound" }, "Volume", Icon::VolumeX, Action::ToggleMute);
    if let Some(m) = &s.media {
        add(DO, if m.playing { "Pause the music" } else { "Play the music" }, &format!("{} – {}", m.title, m.artist), if m.playing { Icon::Pause } else { Icon::Play }, Action::MediaPlayPause);
        add(DO, "Next song", "Skip track", Icon::SkipForward, Action::MediaNext);
        add(DO, "Previous song", "Last track", Icon::SkipBack, Action::MediaPrev);
    }
    add(DO, if s.timer.running { "Pause the focus timer" } else { "Start the focus timer" }, &format!("{} left", toplark_ui::fmt::clock_secs(s.timer.left as f64)), Icon::Timer, Action::TimerToggle);
    add(DO, "Reset the focus timer", "Start over", Icon::TimerReset, Action::TimerReset);
    add(DO, "Show the desktop", "Minimise every window", Icon::Monitor, Action::ShowDesktop);
    add(DO, "Send files to a phone", "Share the shelf over Wi-Fi", Icon::QrCode, Action::ShareStart);
    if !s.notifications.is_empty() {
        add(DO, "Clear notifications", "Dismiss all", Icon::Trash, Action::ClearNotifications);
    }
    let c = &s.controls;
    if c.wifi.is_some() {
        add(DO, if c.wifi == Some(true) { "Turn Wi-Fi off" } else { "Turn Wi-Fi on" }, "Network", Icon::Wifi, Action::ToggleWifi);
    }
    if c.bluetooth.is_some() {
        add(DO, if c.bluetooth == Some(true) { "Turn Bluetooth off" } else { "Turn Bluetooth on" }, "Devices", Icon::Bluetooth, Action::ToggleBluetooth);
    }
    if c.night_light.is_some() {
        add(DO, if c.night_light == Some(true) { "Turn night light off" } else { "Turn night light on" }, "Warm screen colours", Icon::MoonStar, Action::ToggleNightLight);
    }
    if c.focus_assist.is_some() {
        add(DO, if c.focus_assist == Some(true) { "Allow notifications" } else { "Do not disturb" }, "Focus, quiet", Icon::Bell, Action::ToggleFocusAssist);
    }
    if s.claude.found {
        add(DO, "Coding sessions", "What Claude Code is doing", Icon::Code, Action::OpenLedge(Tab::Claude));
    }
    const PC: &str = "This PC";
    add(PC, "Lock", "Lock the PC", Icon::Lock, Action::Power(PowerAction::Lock));
    add(PC, "Sleep", "Suspend", Icon::Moon, Action::Power(PowerAction::Sleep));
    add(PC, "Restart", "Reboot the PC", Icon::RotateCw, Action::Power(PowerAction::Restart));
    add(PC, "Shut down", "Turn the PC off", Icon::Power, Action::Power(PowerAction::ShutDown));
    add(PC, "Sign out", "Log off", Icon::LogOut, Action::Power(PowerAction::SignOut));
    const SET: &str = "Toplark settings";
    for (id, name, note, i) in [
        ("general", "General", "Start with Windows, language, updates", Icon::Settings),
        ("appearance", "Appearance", "Themes, accent, motion", Icon::Palette),
        ("ledge", "Ledge", "Shape, size, tabs", Icon::PanelTop),
        ("taskbar", "Taskbar", "Dock effect, widgets, Start, Alt+Tab", Icon::Dock),
        ("widgets", "Widgets", "Desktop widgets", Icon::LayoutDashboard),
        ("wallpaper", "Wallpaper", "Live wallpaper", Icon::Image),
    ] {
        add(SET, name, note, i, open(id));
    }
    const LOOK: &str = "Themes";
    let custom = cx.config.custom_themes.iter().map(|t| (t.id.clone(), t.name.clone()));
    for (id, name) in Theme::BUILTIN.iter().map(|id| (id.to_string(), Theme::builtin(id).name)).chain(custom) {
        if id != cx.config.theme {
            let mut cfg = cx.config.clone();
            cfg.theme = id;
            add(LOOK, &format!("Theme: {name}"), "Look, colour", Icon::Paintbrush, Action::SetConfig(Box::new(cfg)));
        }
    }
    v
}

/// Commands offered before anything is typed.
const SUGGESTED: usize = 6;

/// Search results as palette rows, best first, one entry per action.
pub fn build(query: &str, cx: &Cx) -> Vec<Row> {
    let q = query.trim().to_lowercase();
    let cmds = commands(cx);
    let mut rows = vec![];
    if q.is_empty() {
        let mut last = "";
        let mut shown = 0;
        for (g, e) in cmds {
            // The full list of commands is long; the rest is a word away.
            if g == "Commands" {
                shown += 1;
                if shown > SUGGESTED {
                    continue;
                }
            }
            if g != last {
                rows.push(Row::Group(g));
                last = g;
            }
            rows.push(Row::Item(e));
        }
        return rows;
    }
    // One bucket per heading, in the order they are shown.
    const NAMES: [&str; 7] = ["Answer", "Apps", "Commands", "Windows settings", "Files", "Clipboard", "Web"];
    let mut buckets: [Vec<(i32, Entry)>; 7] = Default::default();
    for a in &cx.state.apps {
        if let Some(s) = score(&q, &a.name) {
            let glyph = a.icon.clone().map_or(Glyph::Letter, Glyph::Image);
            buckets[1].push((s, Entry { title: a.name.clone(), note: String::new(), glyph, action: Action::Launch(a.id.clone()) }));
        }
    }
    for (_, e) in cmds {
        if let Some(s) = score(&q, &e.title).or_else(|| score(&q, &e.note).map(|s| s / 3)) {
            buckets[2].push((s, e));
        }
    }
    // The search service answers a moment later; until then its last results are for other words.
    if cx.state.search.query.trim().to_lowercase() == q {
        for (n, i) in cx.state.search.items.iter().enumerate() {
            let (b, icon) = match i.kind {
                SearchKind::Answer => (0, Icon::Calculator),
                SearchKind::App => (1, Icon::AppWindow),
                SearchKind::Command => (2, Icon::Terminal),
                SearchKind::Setting => (3, Icon::Settings2),
                SearchKind::File => (4, Icon::File),
                SearchKind::Clip => (5, Icon::Clipboard),
                SearchKind::Web => (6, Icon::Globe),
            };
            if buckets[b].iter().any(|(_, e)| e.action == i.action || (b == 1 && e.title == i.title)) {
                continue;
            }
            let glyph = match &i.icon {
                Some(p) => Glyph::Image(p.clone()),
                None if b == 4 => Glyph::Icon(file_icon(std::path::Path::new(&i.title))),
                None => Glyph::Icon(icon),
            };
            buckets[b].push((-(n as i32), Entry { title: i.title.clone(), note: i.subtitle.clone(), glyph, action: i.action.clone() }));
        }
    }
    for (i, mut b) in buckets.into_iter().enumerate() {
        if b.is_empty() {
            continue;
        }
        b.sort_by_key(|x| -x.0);
        rows.push(Row::Group(NAMES[i]));
        rows.extend(b.into_iter().take(8).map(|x| Row::Item(x.1)));
    }
    rows
}

/// Changes whenever [`build`] would give something else: the words, and a cheap digest of the state
/// that commands and results come from.
pub fn fingerprint(query: &str, cx: &Cx) -> (String, u64) {
    let (s, k) = (cx.state, &cx.state.controls);
    let mut h = s.search.items.len() as u64 + s.apps.len() as u64 * 977;
    for b in s.search.query.bytes().chain(cx.config.theme.bytes()) {
        h = h.wrapping_mul(31).wrapping_add(b as u64);
    }
    let flags = [
        s.recording.is_some(),
        s.audio.mic_muted,
        s.audio.muted,
        s.media.is_some(),
        s.media.as_ref().is_some_and(|m| m.playing),
        s.timer.running,
        s.notifications.is_empty(),
        s.claude.found,
        k.wifi == Some(true),
        k.bluetooth == Some(true),
        k.night_light == Some(true),
        k.focus_assist == Some(true),
    ];
    for b in flags {
        h = h.wrapping_mul(3).wrapping_add(b as u64);
    }
    (query.to_string(), h)
}

impl Default for Palette {
    fn default() -> Self {
        Palette::new()
    }
}

impl Palette {
    pub fn new() -> Self {
        let mut field = TextField::new("Search apps, files, settings and commands");
        field.focus();
        let mut intro = Spring::new(0., SpringCfg::SNAPPY);
        intro.to(1.);
        Palette {
            field,
            rows: vec![],
            sel: 0,
            hover_ok: false,
            scroll: Default::default(),
            height: Spring::new(0., SpringCfg::LEDGE),
            glow: Spring::new(0., SpringCfg::SNAPPY),
            intro,
            blink: 0.,
            built: None,
            cache: Default::default(),
        }
    }
    /// Rebuilds the list when the words or anything it is made from changed.
    fn refresh(&mut self, cx: &Cx) {
        let key = fingerprint(&self.field.text, cx);
        if self.built.as_ref() == Some(&key) {
            return;
        }
        let same_words = self.built.as_ref().is_some_and(|b| b.0 == key.0);
        self.rows = build(&self.field.text, cx);
        self.built = Some(key);
        if !same_words || !matches!(self.rows.get(self.sel), Some(Row::Item(_))) {
            self.sel = self.rows.iter().position(|r| matches!(r, Row::Item(_))).unwrap_or(0);
            self.scroll.reset();
        }
        let total = self.total();
        self.scroll.extent(total, self.list_h(cx));
        self.height.to(self.goal(cx));
    }
    fn total(&self) -> f32 {
        self.rows.iter().map(Row::h).sum::<f32>()
    }
    fn list_h(&self, cx: &Cx) -> f32 {
        let max = LIST_MAX.min(cx.monitor.h - HEAD - FOOT - 2. * MARGIN - 40.).max(ROW);
        if self.rows.is_empty() { 64. } else { self.total().min(max) }
    }
    fn goal(&self, cx: &Cx) -> f32 {
        HEAD + self.list_h(cx) + 12. + FOOT
    }
    fn width(cx: &Cx) -> f32 {
        W.min(cx.monitor.w - 2. * MARGIN).max(240.)
    }
    fn panel(&self, cx: &Cx) -> Rect {
        rect(MARGIN, MARGIN, Palette::width(cx), self.height.value.max(HEAD))
    }
    fn view(&self, cx: &Cx) -> Rect {
        let r = self.panel(cx);
        rect(r.x + 8., r.y + HEAD + 6., r.w - 16., (r.h - HEAD - FOOT - 12.).max(0.))
    }
    fn top_of(&self, i: usize) -> f32 {
        self.rows[..i.min(self.rows.len())].iter().map(Row::h).sum()
    }
    fn row_at(&self, p: Point, cx: &Cx) -> Option<usize> {
        let v = self.view(cx);
        if !v.contains(p) {
            return None;
        }
        let mut y = v.y - self.scroll.y();
        for (i, r) in self.rows.iter().enumerate() {
            if p.y >= y && p.y < y + r.h() {
                return matches!(r, Row::Item(_)).then_some(i);
            }
            y += r.h();
        }
        None
    }
    fn go(&mut self, dir: i32, cx: &Cx) {
        let n = self.rows.len() as i32;
        if let Some(i) = (1..=n).map(|k| (self.sel as i32 + dir * k).rem_euclid(n) as usize).find(|i| matches!(self.rows[*i], Row::Item(_))) {
            self.sel = i;
            self.hover_ok = false;
            // Show the heading too when stepping onto the first row of a group.
            let head = if i > 0 && matches!(self.rows[i - 1], Row::Group(_)) { GROUP } else { 0. };
            let y = self.top_of(i);
            let h = self.list_h(cx);
            self.scroll.show(y - head, y + ROW, h);
            self.glow.jump(self.top_of(i));
        }
    }
    fn run(&self, i: usize, cx: &Cx) -> Vec<Action> {
        match self.rows.get(i) {
            Some(Row::Item(e)) => vec![Action::ClosePalette, e.run(cx)],
            _ => vec![],
        }
    }
}

impl Scene for Palette {
    /// Always as tall as the longest list, so typing never resizes the window.
    fn window(&self, cx: &Cx) -> Size {
        let list = LIST_MAX.min(cx.monitor.h - HEAD - FOOT - 2. * MARGIN - 40.).max(ROW);
        Size::new(Palette::width(cx) + 2. * MARGIN, HEAD + list + 12. + FOOT + 2. * MARGIN + 8.)
    }
    fn hit(&self, p: Point, cx: &Cx) -> bool {
        self.panel(cx).contains(p)
    }
    fn event(&mut self, e: &Event, cx: &Cx) -> Vec<Action> {
        self.refresh(cx);
        match e {
            Event::Move(p) => {
                self.hover_ok = true;
                if let Some(i) = self.row_at(*p, cx) {
                    self.sel = i;
                }
            }
            Event::Up(p, Button::Left) => {
                if let Some(i) = self.row_at(*p, cx) {
                    return self.run(i, cx);
                }
            }
            Event::Down(p, Button::Left) => {
                let r = self.panel(cx);
                if p.y < r.y + HEAD {
                    self.field.click(p.x, rect(r.x + 54., r.y, r.w - 70., HEAD), &TextStyle::new(22., Color::WHITE).display());
                }
            }
            Event::Wheel(_, d) => self.scroll.wheel(*d),
            Event::Key(Key::Down, _) => self.go(1, cx),
            Event::Key(Key::Up, _) => self.go(-1, cx),
            Event::Key(Key::Tab, m) => self.go(if m.shift { -1 } else { 1 }, cx),
            Event::Key(Key::PageDown, _) => (0..6).for_each(|_| self.go(1, cx)),
            Event::Key(Key::PageUp, _) => (0..6).for_each(|_| self.go(-1, cx)),
            Event::Blur => return vec![Action::ClosePalette],
            e => match self.field.event(e) {
                FieldResult::Changed => {
                    self.blink = 0.;
                    self.refresh(cx);
                    return vec![Action::Search(self.field.text.clone())];
                }
                FieldResult::Moved => self.blink = 0.,
                FieldResult::Submit => return self.run(self.sel, cx),
                FieldResult::Cancel => return vec![Action::ClosePalette],
                FieldResult::Copy(s) => return vec![Action::CopyText(s)],
                FieldResult::Ignored => {}
            },
        }
        vec![]
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        self.refresh(cx);
        let goal = self.goal(cx);
        if self.height.value == 0. {
            self.height.jump(goal);
        }
        self.height.to(goal);
        self.glow.to(self.top_of(self.sel));
        self.blink = (self.blink + dt) % 1.06;
        let moving = step(&mut self.intro, dt, cx) | step(&mut self.height, dt, cx) | step(&mut self.glow, dt * 1.6, cx) | self.scroll.update(dt, cx);
        if moving {
            return Redraw::Now;
        }
        let half = 0.53;
        let left = if self.blink < half { half - self.blink } else { 1.06 - self.blink };
        Redraw::In(Duration::from_secs_f32(left.max(0.01) + 0.005))
    }
    fn draw(&mut self, c: &mut Canvas, cx: &Cx) {
        let t = cx.theme;
        let r = self.panel(cx);
        let k = self.intro.value.clamp(0., 1.);
        if k > 0.995 && self.height.settled() {
            self.cache.paint(c, r, RADIUS, cx);
        } else {
            c.fade(k);
            c.scale_about(pt(r.x + r.w / 2., r.y), lerp(0.97, 1., k));
            panel(c, r, RADIUS, cx);
        }
        let accent = t.accent;
        c.icon(Icon::Search, rect(r.x + 21., r.y + (HEAD - 19.) / 2., 19., 19.), 2., t.text_dim);
        self.field.draw(c, rect(r.x + 54., r.y, r.w - 74., HEAD), &TextStyle::new(22., t.text).display(), t, accent, self.blink < 0.53);
        c.fill_rect(rect(r.x + 21., r.y + HEAD - 6., r.w - 42., 1.), t.text.fade(if c.soft() { 0.1 } else { 0.22 }));
        if !c.soft() {
            c.fill_rect(rect(r.x + 21., r.y + HEAD - 6.5, 28., 2.), accent);
        }

        let v = self.view(cx);
        c.scoped(|c| {
            c.clip_rrect(rect(r.x, v.y - 5., r.w, v.h + 10.), 0.);
            if self.rows.is_empty() {
                c.text_mid("Nothing found", rect(v.x, v.y, v.w, v.h.min(64.)), &TextStyle::new(14., t.text_dim).center());
                return;
            }
            let y0 = v.y - self.scroll.y();
            let sel = rect(v.x, y0 + self.glow.value, v.w, ROW);
            c.fill_rrect(sel.inset_xy(0., 2.), 4., t.card_hover.fade(0.8));
            if !c.soft() {
                c.fill_rect(rect(sel.x, sel.y + 8., 3., sel.h - 16.), accent);
            }
            let mut y = y0;
            for (i, row) in self.rows.iter().enumerate() {
                let q = rect(v.x, y, v.w, row.h());
                y += row.h();
                if q.bottom() < v.y - 5. || q.y > v.bottom() + 5. {
                    continue;
                }
                match row {
                    Row::Group(g) => {
                        c.text_mid(g, rect(q.x + 14., q.y + 4., q.w - 28., q.h - 4.), &TextStyle::new(14., t.text_dim).label());
                    }
                    Row::Item(e) => draw_entry(c, q, e, i == self.sel, t),
                }
            }
        });
        self.scroll.bar(c, rect(v.x, v.y, v.w + 4., v.h), t);

        let f = rect(r.x, r.bottom() - FOOT, r.w, FOOT);
        c.fill_rect(rect(f.x + 1., f.y, f.w - 2., 1.), t.border);
        let st = TextStyle::new(11.5, t.text_dim);
        let mut x = f.x + 20.;
        for (key, what) in [("Enter", "open"), ("Up / Down", "choose"), ("Esc", "close")] {
            x += c.text_mid(key, rect(x, f.y, 90., f.h), &st.color(t.text).medium()).w + 5.;
            x += c.text_mid(what, rect(x, f.y, 90., f.h), &st).w + 16.;
        }
    }
    fn cursor(&self, p: Point, cx: &Cx) -> Cursor {
        if self.row_at(p, cx).is_some() {
            Cursor::Hand
        } else if p.y < self.panel(cx).y + HEAD {
            Cursor::Text
        } else {
            Cursor::Arrow
        }
    }
    fn wants_keyboard(&self) -> bool {
        true
    }
}

/// One result line; also used by Start's search.
pub fn draw_entry(c: &mut Canvas, q: Rect, e: &Entry, sel: bool, t: &Theme) {
    let i = rect(q.x + 12., q.y + (q.h - 24.) / 2., 24., 24.);
    match &e.glyph {
        Glyph::Icon(g) => c.icon(*g, i.centered(18., 18.), 1.9, if sel { t.text } else { t.text_dim }),
        Glyph::Image(p) => app_icon(c, Some(p), &e.title, i),
        Glyph::Letter => app_icon(c, None, &e.title, i),
    }
    let st = TextStyle::new(13.5, t.text).medium();
    let ns = TextStyle::new(13., t.text_dim).label();
    let x = i.right() + 13.;
    let room = q.right() - x - 14.;
    let nw = measure(&e.note, &ns).min(room * 0.5).ceil();
    c.text_mid(&e.title, rect(x, q.y, (room - nw - 12.).max(40.), q.h), &st);
    if nw > 0. {
        c.text_mid(&e.note, rect(q.right() - 14. - nw - 1., q.y, nw + 1., q.h), &ns.right());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::test::Env;

    fn type_in(p: &mut Palette, env: &Env, s: &str) -> Vec<Action> {
        p.event(&Event::Text(s.into()), &env.cx())
    }
    #[test]
    fn typing_searches_and_enter_runs_the_best_hit() {
        let mut env = Env::default();
        let mut p = Palette::new();
        assert_eq!(type_in(&mut p, &env, "calen"), vec![Action::Search("calen".into())]);
        assert_eq!(env.key(&mut p, Key::Enter), vec![Action::ClosePalette, Action::Launch("calendar".into())]);
        // Results of the search service join in once they are for the same words.
        let item = |title: &str, kind| SearchItem { title: title.into(), subtitle: String::new(), kind, icon: None, action: Action::CopyText(title.into()) };
        env.state.search = SearchResults { query: "calen".into(), items: vec![item("42", SearchKind::Answer), item("calendar.txt", SearchKind::File)] };
        p.update(0.01, &env.cx());
        assert!(matches!(&p.rows[0], Row::Group("Answer")));
        assert!(p.rows.iter().any(|r| matches!(r, Row::Item(e) if e.title == "calendar.txt")));
        assert_eq!(env.key(&mut p, Key::Escape), vec![Action::ClosePalette]);
    }
    #[test]
    fn empty_palette_offers_commands_and_themes() {
        let env = Env::default();
        let mut p = Palette::new();
        assert!(matches!(env.settle(&mut p), Redraw::In(_)));
        assert_eq!(env.key(&mut p, Key::Enter)[1], Action::Screenshot);
        env.key(&mut p, Key::Up);
        assert!(matches!(env.key(&mut p, Key::Enter)[1], Action::SetConfig(_)), "wraps to the last theme");
        type_in(&mut p, &env, "moss");
        match &env.key(&mut p, Key::Enter)[1] {
            Action::SetConfig(c) => assert_eq!(c.theme, "moss"),
            a => panic!("{a:?}"),
        }
    }
    #[test]
    fn claude_sessions_only_where_claude_code_is() {
        let mut env = Env::default();
        let has = |env: &Env| build("claude", &env.cx()).iter().any(|r| matches!(r, Row::Item(e) if e.action == Action::OpenLedge(Tab::Claude)));
        env.state.claude.found = true;
        assert!(has(&env));
        env.state.claude.found = false;
        assert!(!has(&env));
    }
    #[test]
    fn clicking_a_row_runs_it() {
        let env = Env::default();
        let mut p = Palette::new();
        env.settle(&mut p);
        let v = p.view(&env.cx());
        let at = pt(v.x + 50., v.y + p.top_of(2) + 10.);
        assert!(p.hit(at, &env.cx()));
        assert_eq!(env.click(&mut p, at, Button::Left)[1], Action::Snip);
        type_in(&mut p, &env, "zzzzqq");
        env.settle(&mut p);
        env.draw(&mut p);
        assert!(env.key(&mut p, Key::Enter).is_empty());
        assert!(!p.hit(pt(v.x + 50., v.y + 380.), &env.cx()), "below the shrunken panel");
    }
}
