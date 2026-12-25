use super::*;
use crate::closed::cover;
use toplark_ui as ui;
use toplark_ui::fmt::clock_secs;

pub struct Music {
    lyrics: bool,
    /// Choosing a theme; takes the place of the player.
    picking: bool,
    looks: Scroll,
    /// Cover size: full while playing, smaller and dimmer while paused.
    play: Spring,
    /// Scroll position of the lyrics, in lines.
    line: Spring,
    scroll: Scroll,
    phase: f32,
    song: String,
}
impl Default for Music {
    fn default() -> Self {
        Music {
            lyrics: false,
            picking: false,
            looks: Scroll::default(),
            play: Spring::new(1., SpringCfg::GENTLE),
            line: Spring::new(0., SpringCfg::GENTLE),
            scroll: Scroll::default(),
            phase: 0.,
            song: String::new(),
        }
    }
}

const PLAIN_LINE: f32 = 24.;
const LYRIC_LINE: f32 = 31.;
/// Theme swatches per row and their row height.
const LOOKS: usize = 6;
const LOOK_H: f32 = 52.;
/// Cover, at the right.
const ART: Rect = rect(R - 130., 18., 130., 130.);
/// Right end of the words and controls beside it.
const END: f32 = ART.x - 22.;
/// Lyrics start here.
const WORDS: f32 = 162.;

fn lines<'a>(cx: &'a Cx) -> Option<&'a Lyrics> {
    let m = cx.state.media.as_ref()?;
    let l = &cx.state.lyrics;
    (!l.lines.is_empty() && l.key == format!("{}|{}", m.title, m.artist)).then_some(l)
}
fn current(l: &Lyrics, now: f64) -> usize {
    l.lines.iter().rposition(|x| x.0 <= now).unwrap_or(0)
}

impl TabView for Music {
    fn height(&self, _cx: &Cx) -> f32 {
        if self.lyrics && !self.picking { 262. } else { 168. }
    }
    fn shown(&mut self, _keys: bool, cx: &Cx) {
        self.picking = false;
        if let (Some(m), Some(l)) = (&cx.state.media, lines(cx)) {
            self.line.jump(current(l, m.now()) as f32);
        }
        self.play.jump(if cx.state.media.as_ref().is_some_and(|m| m.playing) { 1. } else { 0. });
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        let mut out = if self.looks.step(dt) { Redraw::Now } else { Redraw::Idle };
        let Some(m) = &cx.state.media else { return out };
        self.play.to(if m.playing { 1. } else { 0. });
        if self.play.step(dt) {
            out = Redraw::Now;
        }
        if self.song != m.title {
            self.song.clone_from(&m.title);
            self.scroll.reset();
        }
        if self.lyrics {
            if let Some(l) = lines(cx).filter(|l| l.synced) {
                self.line.to(current(l, m.now()) as f32);
                if self.line.step(dt) {
                    out = Redraw::Now;
                }
            }
            if self.scroll.step(dt) {
                out = Redraw::Now;
            }
        }
        if m.playing {
            self.phase += dt;
            let style = cx.config.media.progress;
            let every = if style == Progress::Line || cx.config.motion <= 0. { 250 } else { 33 };
            out = out.min(Redraw::In(std::time::Duration::from_millis(every)));
        }
        out
    }
    fn wheel(&mut self, p: Point, d: f32) -> bool {
        if self.picking {
            return self.looks.wheel(d);
        }
        self.lyrics && p.y > WORDS && self.scroll.wheel(d)
    }
    fn click(&mut self, id: Id, _p: Point, cx: &Cx, out: &mut Out) {
        match id.0 {
            "palette" => {
                self.picking = !self.picking;
                self.looks.reset();
            }
            "look" => {
                if let Some(id) = looks(cx).into_iter().nth(id.1 as usize) {
                    out.config(cx, |c| c.theme = id);
                }
            }
            "lyrics" => {
                self.lyrics = !self.lyrics;
                self.shown(false, cx);
            }
            "lyrics-on" => out.config(cx, |c| c.media.lyrics = true),
            "session" => {
                let list = &cx.state.media_sessions;
                let at = cx.state.media.as_ref().and_then(|m| list.iter().position(|s| s.0 == m.session));
                if let Some(s) = list.get(at.map_or(0, |i| (i + 1) % list.len().max(1))) {
                    out.push(Action::MediaSelectSession(s.0.clone()));
                }
            }
            _ => {}
        }
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        if self.picking {
            return self.themes(ui, h);
        }
        let Some(m) = &ui.cx.state.media else {
            ui.empty(rect(L, TOP - 4., R - L, 96.), Icon::ListMusic, "Nothing playing", "Start a song or a video in any app and its controls appear here.");
            buttons(ui, false, 126.);
            volume(ui, 126.);
            return;
        };
        self.header(ui, m);
        self.seek(ui, m);
        self.transport(ui, m);
        if self.lyrics {
            self.words(ui, m, rect(L, WORDS, R - L, h - WORDS - 6.));
        }
    }
}

/// Theme ids on offer: ours, then the user's own.
fn looks(cx: &Cx) -> Vec<String> {
    Theme::BUILTIN.iter().map(|s| s.to_string()).chain(cx.config.custom_themes.iter().map(|c| c.id.clone())).collect()
}

impl Music {
    fn themes(&self, ui: &mut Ui, h: f32) {
        let cx = ui.cx;
        let ids = looks(cx);
        let n = ids.len() + 1;
        heading(ui, "Themes", "");
        ui.icon_btn(Id("palette", 0), rect(R - 26., TOP - 3., 26., 26.), Icon::Check, 16., "Done", What::Msg);
        let view = rect(L, TOP + 36., R - L, h - TOP - 36. - 6.);
        let w = view.w / LOOKS as f32;
        ui.scrolled(view, &self.looks, n.div_ceil(LOOKS) as f32 * LOOK_H, |ui, y| {
            for i in 0..n {
                let r = rect(view.x + (i % LOOKS) as f32 * w, y + (i / LOOKS) as f32 * LOOK_H, w - 6., LOOK_H - 6.);
                if r.bottom() <= view.y || r.y >= view.bottom() {
                    continue;
                }
                // Each look is a paint chip: its surface with a stroke of its accent, the name on it.
                let label = |ui: &mut Ui, s: &str, col: Color| {
                    let st = TextStyle::new(12., col).label();
                    let s = if measure(s, &st) > r.w - 12. { s.split(' ').next_back().unwrap_or(s) } else { s };
                    ui.c.text_mid(s, rect(r.x + 7., r.bottom() - 21., r.w - 9., 17.), &st);
                };
                let Some(id) = ids.get(i) else {
                    let g = ui.hot(Id("more", 0), r, What::Act(Action::OpenSettings(Some("appearance".into()))));
                    plate(ui, r, g);
                    ui.c.icon(Icon::Plus, rect(r.x + 7., r.y + 7., 14., 14.), 1.9, ui.t.text_dim.mix(ui.t.text, g));
                    label(ui, "More", ui.t.text_dim.mix(ui.t.text, g));
                    continue;
                };
                let look = Theme::resolve(id, &cx.config.custom_themes);
                let on = *id == cx.config.theme;
                let g = ui.hot(Id("look", i as u64), r, What::Msg);
                if look.glass.is_some() {
                    let ground = if look.light { Color::hex(0xdfe5ea) } else { Color::hex(0x2a3036) };
                    ui.c.fill_rrect(r, RAD, Paint::vertical(r, ground.mix(look.accent, 0.35), ground));
                } else {
                    ui.c.fill_rrect(r, RAD, look.surface);
                }
                ui.c.fill_rect(rect(r.x + 8., r.y + 9., lerp(16., 30., g), 3.), look.accent);
                ui.c.stroke_rrect(r, RAD, if on { 2. } else { 1. }, if on { ui.accent } else { ui.t.text.fade(lerp(0.22, 0.5, g)) });
                label(ui, &look.name, look.text);
            }
        });
    }

    fn header(&self, ui: &mut Ui, m: &Media) {
        let (t, accent) = (ui.t, ui.accent);
        let k = lerp(0.93, 1., self.play.value);
        let mut art = ART.centered(ART.w * k, ART.h * k);
        let mut round = 8.;
        if ui.grow < 1. && crate::closed::music_shown(ui.cx.state) && ui.cx.config.ledge.side == LedgeSide::Top {
            // The closed ledge's small cover grows into this one.
            art = rect((W + crate::closed::MUSIC_W) / 2. - 30., 5.5, 23., 23.).lerp(&art, ui.grow);
            round = lerp(11.5, 8., ui.grow);
        }
        let g = ui.hot_tip(Id("art", 0), ART, What::Act(Action::MediaOpenApp), "Open player");
        cover(ui.c, art, round, ui.cx, accent);
        if self.play.value < 0.99 {
            ui.c.fill_rrect(art, round, Color::black(0.4 * (1. - self.play.value.clamp(0., 1.))));
        }
        ui.c.stroke_rrect(art, round, 1., t.text.fade(lerp(0.16, 0.5, g)));

        // The player's name leads; with several players it is a switch.
        let many = ui.cx.state.media_sessions.len() > 1;
        let label = if m.app_name.is_empty() { "Player" } else { &m.app_name };
        let st = ui.dim(12.).medium();
        let mut x = L;
        if let Some(i) = &m.app_icon {
            ui.c.image_contain(i, rect(x, 19., 15., 15.), 1.);
            x += 21.;
        }
        let w = measure(label, &st).min(200.);
        let r = rect(L, 16., x - L + w + 22., 21.);
        let g = if many { ui.hot_tip(Id("session", 0), r, What::Msg, "Switch player") } else { 0. };
        ui.c.text_mid(label, rect(x, 16., w + 1., 21.), &st.color(t.text_dim.mix(t.text, g)));
        if many {
            ui.c.icon(Icon::ChevronDown, rect(x + w + 5., 20.5, 12., 12.), 2., t.text_dim.mix(t.text, g));
        }
        let title = if m.title.is_empty() { &m.app_name } else { &m.title };
        ui.marquee(title, rect(L, 38., END - L, 32.), &ui.st(25.).display());
        ui.marquee(&m.artist, rect(L, 70., END - L, 21.), &TextStyle::new(15.5, accent).label());
    }

    fn transport(&self, ui: &mut Ui, m: &Media) {
        let t = ui.t;
        let y = 126.;
        let btn = |ui: &mut Ui, name, r: Rect, icon, can: bool, a, tip| {
            let g = if can { ui.hot_tip(Id(name, 0), r, What::Act(a), tip) } else { 0. };
            if ui.c.soft() {
                ui.c.fill_rrect(r, r.h / 2., t.text.fade(lerp(0.12, 0.22, g)));
            } else {
                ui.c.stroke_rrect(r, 6., 1., t.text.fade(lerp(0.24, 0.6, g)));
            }
            ui.c.icon_solid(icon, r.centered(14., 14.), t.text.fade(if can { lerp(0.8, 1., g) } else { 0.3 }));
        };
        btn(ui, "prev", rect(L, y, 32., 28.), Icon::SkipBack, m.can_prev, Action::MediaPrev, "Previous");
        let r = rect(L + 37., y, 54., 28.);
        let g = ui.hot(Id("play", 0), r, What::Act(Action::MediaPlayPause));
        let r = if ui.touch.is_pressed(Id("play", 0)) { r.inset(1.) } else { r };
        ui.c.fill_rrect(r, if ui.c.soft() { r.h / 2. } else { 6. }, ui.accent.mix(t.text, g * 0.18));
        ui.c.icon_solid(if m.playing { Icon::Pause } else { Icon::Play }, r.centered(15., 15.), on(ui.accent));
        btn(ui, "next", rect(L + 96., y, 32., 28.), Icon::SkipForward, m.can_next, Action::MediaNext, "Next");
        buttons(ui, self.lyrics, y);
        volume(ui, y);
    }

    fn words(&mut self, ui: &mut Ui, m: &Media, r: Rect) {
        let t = ui.t;
        let Some(l) = lines(ui.cx) else {
            let (a, b) = if ui.cx.config.media.lyrics {
                ("No lyrics for this one", "They come from lrclib.net, which anyone can add to.")
            } else {
                ("Lyrics are off", "Turning them on sends song details to lrclib.net.")
            };
            let y = r.y + (r.h - if ui.cx.config.media.lyrics { 40. } else { 76. }) / 2.;
            ui.c.text_mid(a, rect(r.x, y, r.w, 22.), &ui.st(16.).label());
            ui.c.text_mid(b, rect(r.x, y + 22., r.w, 18.), &ui.dim(12.5));
            if !ui.cx.config.media.lyrics {
                ui.pill(Id("lyrics-on", 0), rect(r.x, y + 48., 82., 26.), "Turn on", true, What::Msg);
            }
            return;
        };
        if !l.synced {
            let content = l.lines.len() as f32 * PLAIN_LINE;
            ui.scrolled(r, &self.scroll, content, |ui, y| {
                for (i, (_, s)) in l.lines.iter().enumerate() {
                    let q = rect(r.x, y + i as f32 * PLAIN_LINE, r.w, PLAIN_LINE);
                    if q.bottom() > r.y && q.y < r.bottom() {
                        ui.c.text_mid(s, q, &ui.st(14.));
                    }
                }
            });
            return;
        }
        let clip = ui.clip.replace(r);
        ui.c.save();
        ui.c.clip_rrect(r, 0.);
        for (i, (at, s)) in l.lines.iter().enumerate() {
            let d = i as f32 - self.line.value;
            let q = rect(r.x, r.y + r.h / 2. - LYRIC_LINE / 2. + d * LYRIC_LINE, r.w, LYRIC_LINE);
            if q.bottom() < r.y || q.y > r.bottom() {
                continue;
            }
            let near = (1. - d.abs()).clamp(0., 1.);
            let g = if m.can_seek { ui.hot(Id("line", i as u64), q, What::Act(Action::MediaSeek(*at))) } else { 0. };
            let col = t.text_faint.mix(t.text, near.max(g * 0.6)).fade(1. - (d.abs() - 1.).clamp(0., 1.) * 0.5);
            let s = if s.trim().is_empty() { "(music)" } else { s };
            if near > 0.5 {
                ui.c.fill_rect(rect(q.x, q.y + 8., 3., q.h - 16.), ui.accent.fade(near * 2. - 1.));
            }
            ui.c.text_mid(s, rect(q.x + 14., q.y, q.w - 14., q.h), &TextStyle::new(18., col).display());
        }
        ui.c.restore();
        ui.clip = clip;
    }

    fn seek(&self, ui: &mut Ui, m: &Media) {
        let t = ui.t;
        let y = 99.;
        let id = Id("seek", 0);
        let num = ui.dim(11.5).medium();
        if m.duration <= 0. {
            ui.c.fill_rect(rect(L, y + 6., 7., 7.), t.bad);
            ui.c.text_mid("Live", rect(L + 13., y, 60., 19.), &ui.st(12.5).medium());
            ui.c.fill_rect(rect(L + 48., y + 9., END - L - 48., 1.), t.text.fade(0.2));
            return;
        }
        let d = m.duration;
        let (a, b) = (measure(&clock_secs(d), &num) + 10., measure(&clock_secs(d), &num) + 10.);
        let r = rect(L + a, y, END - L - a - b, 19.);
        let mut v = (m.now() / d) as f32;
        let mut g = 0.;
        if m.can_seek {
            g = ui.hot(id, r, What::Slide { v, live: false, f: std::rc::Rc::new(move |f| Action::MediaSeek(f as f64 * d)) });
        }
        let drag = ui.touch.sliding(id);
        v = drag.unwrap_or(v);
        let active = if ui.touch.is_pressed(id) { 1. } else { g };
        ui::progress(ui.c, r, v, ui.cx.config.media.progress, self.phase, self.play.value.clamp(0., 1.), active, ui.cx, ui.accent);
        // While hovering, the time on the left is the one under the pointer.
        let ghost = ui.touch.pointer.filter(|_| g > 0.3).map(|p| ((p.x - r.x) / r.w).clamp(0., 1.));
        let at = drag.filter(|_| ui.touch.is_pressed(id)).or(ghost);
        let left = clock_secs(at.unwrap_or(v) as f64 * d);
        ui.c.text_mid(&left, rect(L, y, a, 19.), &num.color(if at.is_some() { ui.accent } else { t.text }));
        ui.c.text_mid(&clock_secs(d), rect(END - b, y, b, 19.), &num.right());
        if let Some(f) = at {
            ui.c.fill_rect(rect(r.x + f * r.w - 0.75, y, 1.5, 19.), t.text.fade(0.7));
        }
    }
}

/// Lyrics and themes, to the right of the transport.
fn buttons(ui: &mut Ui, lyrics: bool, y: f32) {
    if ui.cx.state.media.is_some() {
        let r = rect(L + 142., y, 28., 28.);
        ui.icon_btn(Id("lyrics", 0), r, Icon::Captions, 16., if lyrics { "Hide lyrics" } else { "Lyrics" }, What::Msg);
        if lyrics {
            ui.c.fill_rrect(rect(r.x + 7., r.bottom() - 2., 14., 2.), 1., ui.accent);
        }
    }
    ui.icon_btn(Id("palette", 0), rect(L + 172., y, 28., 28.), Icon::Palette, 16., "Themes", What::Msg);
}

/// Speaker button and slider at the end of the row that starts at `y`.
fn volume(ui: &mut Ui, y: f32) {
    let a = &ui.cx.state.audio;
    let icon = if a.muted { Icon::VolumeX } else if a.volume < 0.5 { Icon::Volume1 } else { Icon::Volume2 };
    ui.icon_btn(Id("mute", 0), rect(END - 132., y, 28., 28.), icon, 16., if a.muted { "Unmute" } else { "Mute" }, What::Act(Action::ToggleMute));
    let fill = if a.muted { ui.t.text_faint } else { ui.t.text };
    ui.slider(Id("volume", 0), rect(END - 98., y + 4., 98., 20.), a.volume, fill, true, Action::SetVolume);
}
