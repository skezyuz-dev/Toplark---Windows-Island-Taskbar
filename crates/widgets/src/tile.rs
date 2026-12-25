use crate::util::*;
use crate::{calc::Calc, photos::Photos, textarea::TextArea};
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::{FieldResult, TextField};
use std::time::Duration;

/// Everything clickable inside a widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Hit {
    TodoToggle(u64),
    TodoDelete(u64),
    TodoAdd,
    Field,
    CalcKey(char),
    Note,
    PlayPause,
    Next,
    Prev,
    OpenPlayer,
    TimerToggle,
    TimerReset,
    TimerLess,
    TimerMore,
    Swap,
    Session(usize),
    OpenClaude,
    ConnectClaude,
    GetClaude,
    WeatherCredit,
    PrevMonth,
    NextMonth,
    ThisMonth,
    /// Shows a highlight or takes the wheel, but a press on it still drags the widget.
    Area,
}

/// A widget's content, drawn into any rectangle. The host paints the card behind it.
///
/// The rectangle is the whole card: the tile keeps its own padding, and widgets such as Weather
/// and Photos colour it to the edge with corners of [`Tile::radius`].
pub struct Tile {
    pub(crate) cfg: WidgetConfig,
    /// Corner radius of the host's card.
    pub radius: f32,
    /// Straight on the wallpaper: colours stop following the theme's card.
    pub(crate) on_wallpaper: bool,
    /// Extra scale the host's canvas applies, so cached pictures are made sharp.
    pub(crate) zoom: f32,
    pub(crate) hits: Hits<Hit>,
    pub(crate) hover: Hover<Hit>,
    dirty: bool,
    pressed: bool,
    pub(crate) field: TextField,
    pub(crate) area: TextArea,
    /// Where text starts, for placing the caret from a click.
    pub(crate) field_rect: Rect,
    pub(crate) calc: Calc,
    pub(crate) scroll: Spring,
    pub(crate) max_scroll: f32,
    pub(crate) photos: Photos,
    /// Seconds of animation time.
    pub(crate) phase: f32,
    /// Angle of the cassette's reels in degrees.
    pub(crate) spin: f32,
    pub(crate) bars: Vec<f32>,
    pub(crate) month: i32,
    pub(crate) swapped: bool,
    pub(crate) over: Spring,
}

impl Tile {
    pub fn new(cfg: WidgetConfig) -> Self {
        let mut field = TextField::new(match cfg.kind {
            WidgetKind::Currency => "1",
            _ => "Add a task",
        });
        if cfg.kind == WidgetKind::Currency {
            field.set("1");
        }
        Tile {
            cfg,
            radius: 10.,
            on_wallpaper: false,
            zoom: 1.,
            hits: Hits::default(),
            hover: Hover::default(),
            dirty: false,
            pressed: false,
            field,
            area: TextArea::new("Write something"),
            field_rect: Rect::default(),
            calc: Calc::default(),
            scroll: Spring::new(0., SpringCfg::SNAPPY),
            max_scroll: 0.,
            photos: Photos::default(),
            phase: 0.,
            spin: 0.,
            bars: vec![],
            month: 0,
            swapped: false,
            over: Spring::new(0., SpringCfg::SNAPPY),
        }
    }
    pub fn set_config(&mut self, cfg: WidgetConfig) {
        if cfg.kind != self.cfg.kind {
            let (radius, wall, zoom) = (self.radius, self.on_wallpaper, self.zoom);
            *self = Tile { radius, on_wallpaper: wall, zoom, ..Tile::new(cfg) };
        } else {
            self.cfg = cfg;
        }
        self.dirty = true;
    }
    pub fn config(&self) -> &WidgetConfig {
        &self.cfg
    }
    /// Size it likes best at scale 1.
    pub fn natural_size(&self, cx: &Cx) -> Size {
        use WidgetKind::*;
        let s = Size::new;
        let row = |n: usize, h: f32| n.clamp(1, 6) as f32 * h;
        let lay = self.cfg.layout;
        match self.cfg.kind {
            DayClock => match self.cfg.style {
                DayClockStyle::Almanac => s(400., 150.),
                DayClockStyle::Ribbon => s(460., 150.),
                DayClockStyle::Minimal => s(340., 120.),
                DayClockStyle::Mono => s(320., 120.),
                DayClockStyle::Stacked => s(290., 210.),
                DayClockStyle::Spoken => s(330., 156.),
                DayClockStyle::Blocks => s(330., 128.),
            },
            WorldClock if lay == 1 => s(32. + cx.config.world_clocks.len().clamp(1, 4) as f32 * 88. + 88., 138.),
            Weather if lay == 1 => s(236., 140.),
            Weather if lay == 2 => s(420., 148.),
            Batteries if lay > 0 => s(32. + cx.state.batteries.len().clamp(2, 6) as f32 * 62., 124.),
            SystemStats if lay == 1 => s(290., 132.),
            SystemStats if lay == 2 => s(250., 138.),
            Calendar if lay == 1 => s(340., 118.),
            Calendar if lay == 2 => s(190., 230.),
            MusicCover if lay == 1 => s(268., 96.),
            MusicCover if lay == 2 => s(230., 230.),
            DayProgress if lay == 1 => s(300., 132.),
            FocusTimer if lay == 1 => s(210., 236.),
            Countdown if lay == 1 => s(230., 170.),
            SunMoon if lay == 1 => s(270., 170.),
            Todo if lay == 1 => s(280., 104.),
            Visualizer if lay == 3 => s(300., 130.),
            AnalogClock => s(190., 190.),
            WorldClock => s(300., 56. + row(cx.config.world_clocks.len() + 1, 28.)),
            Weather => s(300., 248.),
            PlainWeather => s(230., 92.),
            Todo => s(240., 64. + row(cx.state.todos.len().max(3), 27.)),
            Note => s(240., 170.),
            Photo => s(260., 190.),
            Batteries => s(236., 60. + row(cx.state.batteries.len(), 34.)),
            FocusTimer | Countdown | Currency => s(236., 96.),
            Calculator => s(224., 304.),
            AirQuality => s(236., 104.),
            Ping | SiteCheck | DayProgress => s(236., 92.),
            SunMoon => s(290., 154.),
            ScreenTime => s(240., 96. + row(cx.state.screen_time.len().min(5), 24.)),
            SystemStats => s(284., 132.),
            Text => self.text_size(),
            MusicCover => s(210., 272.),
            SpinningRecord => s(260., 166.),
            Calendar => s(260., 316.),
            TopProcesses => s(250., 52. + row(cx.state.stats.top.len().min(5), 23.)),
            Visualizer => s(300., 100.),
            Claude => s(284., self.claude_height(cx)),
        }
    }
    /// Words or a clock face straight on the wallpaper, without a card.
    pub fn bare(&self) -> bool {
        match self.cfg.look {
            Look::Auto => crate::looks::stands_alone(self.cfg.kind),
            Look::Bare | Look::Outline => true,
            _ => false,
        }
    }
    /// True where a press does something other than grab the widget.
    pub fn interactive(&self, p: Point) -> bool {
        self.hits.at(p).is_some_and(|h| h != Hit::Area)
    }
    /// True where the wheel scrolls this widget's own list.
    pub(crate) fn scrolls_at(&self, p: Point) -> bool {
        self.max_scroll > 0.5 && self.hits.at(p).is_some()
    }

    pub(crate) fn ink(&self, cx: &Cx) -> Ink {
        let t = cx.theme;
        let own = self.cfg.color.as_deref().and_then(Color::parse);
        if self.on_wallpaper && self.bare() {
            // Inside an outline only the line and the accents take the colour.
            let c = own.filter(|_| self.cfg.look != Look::Outline).unwrap_or(Color::WHITE);
            // Dark colours are unreadable as words over a picture. One picked for bare words is kept.
            let accent = own.unwrap_or(toplark_ui::accent(cx));
            let accent = if own.is_none() || self.cfg.look == Look::Outline { accent.lifted(0.6) } else { accent };
            return Ink { text: c, dim: c.fade(0.86), faint: c.fade(0.55), accent };
        }
        // Paint, prints and drawings bring their own accent.
        if matches!(self.cfg.look, Look::Solid | Look::Gradient | Look::Blueprint) || t.id == "sky" {
            return Ink { text: t.text, dim: t.text_dim, faint: t.text_faint, accent: t.accent };
        }
        let mut k = Ink { text: t.text, dim: t.text_dim, faint: t.text_faint, accent: own.unwrap_or_else(|| toplark_ui::accent(cx)) };
        if let (true, Some(c)) = (self.bare(), own) {
            k = Ink { text: c, dim: c.fade(0.8), faint: c.fade(0.5), accent: c };
        }
        k
    }

    pub fn cursor(&self, p: Point, _cx: &Cx) -> Cursor {
        match self.hits.at(p) {
            Some(Hit::Field | Hit::Note) => Cursor::Text,
            Some(Hit::Area) | None => Cursor::Arrow,
            _ => Cursor::Hand,
        }
    }
    pub fn wants_keyboard(&self) -> bool {
        self.field.focused || self.area.focused || self.calc.focused
    }

    pub fn event(&mut self, e: &Event, r: Rect, cx: &Cx) -> Vec<Action> {
        match e {
            Event::Move(p) => {
                if self.pressed && self.area.focused {
                    self.area.drag(*p);
                    self.dirty = true;
                }
                self.over.to(if r.contains(*p) { 1. } else { 0. });
                self.dirty |= self.hover.set(self.hits.at(*p));
                vec![]
            }
            Event::Leave => {
                self.over.to(0.);
                self.dirty |= self.hover.set(None);
                vec![]
            }
            Event::Down(p, Button::Left) => {
                self.pressed = true;
                self.press(*p, cx)
            }
            // Some hosts send Down and DoubleClick for the second press, some only DoubleClick.
            Event::DoubleClick(p) if !self.pressed => {
                self.pressed = true;
                self.press(*p, cx)
            }
            Event::Up(..) => {
                self.pressed = false;
                vec![]
            }
            Event::Wheel(p, d) if self.scrolls_at(*p) => {
                let to = (self.scroll.target - d * 40.).clamp(0., self.max_scroll);
                self.scroll.to(to);
                self.dirty = true;
                vec![]
            }
            Event::Blur => self.defocus(true),
            Event::Key(..) | Event::Text(_) | Event::Shortcut(..) => self.typed(e),
            _ => vec![],
        }
    }

    fn press(&mut self, p: Point, cx: &Cx) -> Vec<Action> {
        let hit = self.hits.at(p);
        let mut out = vec![];
        self.dirty = true;
        if !matches!(hit, Some(Hit::Field | Hit::Note | Hit::CalcKey(_) | Hit::TodoAdd)) && self.wants_keyboard() {
            out = self.defocus(true);
        }
        let Some(hit) = hit else { return out };
        match hit {
            Hit::TodoToggle(id) => out.push(Action::ToggleTodo(id)),
            Hit::TodoDelete(id) => out.push(Action::DeleteTodo(id)),
            Hit::TodoAdd if self.field.focused => out.extend(self.defocus(true)),
            Hit::TodoAdd => {
                self.field.clear();
                self.field.focus();
                self.scroll.to(0.);
                out.push(Action::HoldLedge(true));
            }
            Hit::Field => {
                let st = self.field_style();
                let r = self.field_rect;
                if !self.field.focused {
                    out.push(Action::HoldLedge(true));
                }
                self.field.click(p.x, r, &st);
            }
            Hit::Note => {
                if !self.area.focused {
                    self.area.set(&cx.state.note);
                    out.push(Action::HoldLedge(true));
                }
                self.area.click(p);
            }
            Hit::CalcKey(k) => {
                if !self.calc.focused {
                    self.calc.focused = true;
                    out.push(Action::HoldLedge(true));
                }
                self.calc.press(k);
            }
            Hit::PlayPause => out.push(Action::MediaPlayPause),
            Hit::Next => out.push(Action::MediaNext),
            Hit::Prev => out.push(Action::MediaPrev),
            Hit::OpenPlayer => out.push(Action::MediaOpenApp),
            Hit::TimerToggle => out.push(Action::TimerToggle),
            Hit::TimerReset => out.push(Action::TimerReset),
            Hit::TimerLess => out.push(Action::TimerAdjust(-5)),
            Hit::TimerMore => out.push(Action::TimerAdjust(5)),
            Hit::Swap => self.swapped = !self.swapped,
            Hit::Session(i) => out.extend(self.claude_session(i, cx)),
            Hit::ConnectClaude => out.push(Action::OpenSettings(Some("claude".into()))),
            Hit::GetClaude => out.push(Action::Launch(crate::claude::HOME.into())),
            Hit::WeatherCredit => out.push(Action::Launch("https://open-meteo.com/".into())),
            Hit::OpenClaude => out.push(Action::OpenLedge(Tab::Claude)),
            Hit::PrevMonth => self.month -= 1,
            Hit::NextMonth => self.month += 1,
            Hit::ThisMonth => self.month = 0,
            Hit::Area => {}
        }
        out
    }

    /// Leaves text entry; with `keep`, a half-typed task is saved rather than lost.
    fn defocus(&mut self, keep: bool) -> Vec<Action> {
        if !self.wants_keyboard() {
            return vec![];
        }
        self.dirty = true;
        let mut out = vec![];
        if self.cfg.kind == WidgetKind::Todo {
            let t = self.field.text.trim().to_string();
            if keep && !t.is_empty() {
                out.push(Action::AddTodo(t));
            }
            self.field.clear();
        }
        self.field.focused = false;
        self.area.focused = false;
        self.calc.focused = false;
        out.push(Action::HoldLedge(false));
        out
    }

    fn typed(&mut self, e: &Event) -> Vec<Action> {
        if !self.wants_keyboard() {
            return vec![];
        }
        self.dirty = true;
        self.phase = 0.;
        if self.calc.focused {
            return match self.calc.typed(e) {
                None => vec![],
                Some(r) if r.is_empty() => self.defocus(false),
                Some(copy) => vec![Action::CopyText(copy)],
            };
        }
        let r = if self.area.focused { self.area.event(e) } else { self.field.event(e) };
        match r {
            FieldResult::Copy(s) => {
                let mut out = vec![Action::CopyText(s)];
                // Ctrl+X also changed the text.
                if self.area.focused && matches!(e, Event::Shortcut('x', _)) {
                    out.push(Action::SetNote(self.area.text.clone()));
                }
                out
            }
            FieldResult::Changed if self.area.focused => vec![Action::SetNote(self.area.text.clone())],
            FieldResult::Cancel => self.defocus(false),
            FieldResult::Submit if self.cfg.kind == WidgetKind::Todo => {
                let t = self.field.text.trim().to_string();
                self.field.clear();
                // Stays open for the next task; an empty Enter closes it.
                if t.is_empty() { self.defocus(false) } else { vec![Action::AddTodo(t)] }
            }
            FieldResult::Submit => self.defocus(false),
            _ => vec![],
        }
    }

    pub fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        let m = cx.config.motion;
        let mut moving = std::mem::take(&mut self.dirty);
        moving |= self.hover.update(dt, m);
        moving |= step(&mut self.scroll, dt, m);
        moving |= step(&mut self.over, dt, m);
        self.phase += dt;
        let mut r = if moving { Redraw::Now } else { Redraw::Idle };
        if self.wants_keyboard() {
            // Caret blink.
            r = r.min(Redraw::In(Duration::from_millis(500)));
        }
        use WidgetKind::*;
        r.min(match self.cfg.kind {
            DayClock | WorldClock | SunMoon | DayProgress | Calendar => until_minute(),
            AnalogClock => until_second(),
            // The first hour shown moves on.
            Weather if cx.state.weather.is_some() => until_hour(),
            // Ages and reset times.
            Claude if cx.state.claude.found => until_minute(),
            Countdown => self.countdown_tick(),
            Photo => self.photos.update(dt, &self.cfg.text, m),
            SpinningRecord => self.record_tick(dt, cx),
            MusicCover if self.over.target > 0. && cx.state.media.as_ref().is_some_and(|m| m.playing) => until_second(),
            Visualizer => self.bars_tick(dt, cx),
            _ => Redraw::Idle,
        })
    }

    pub(crate) fn blink(&self) -> bool {
        self.phase % 1. < 0.55
    }

    pub fn draw(&mut self, c: &mut Canvas, r: Rect, cx: &Cx) {
        self.hits.begin();
        if r.w < 8. || r.h < 8. {
            return;
        }
        toplark_gfx::with_font(crate::looks::font(&self.cfg), || {
            let r = self.credit(c, r, cx);
            self.paint(c, r, cx)
        });
    }
    /// Open-Meteo's licence asks for a link next to its data. Returns the room left above it.
    fn credit(&mut self, c: &mut Canvas, r: Rect, cx: &Cx) -> Rect {
        use WidgetKind::*;
        let words: &[&str] = match self.cfg.kind {
            Weather | PlainWeather if cx.state.weather.is_some() => &["Weather data by Open-Meteo.com", "Open-Meteo.com"],
            SunMoon if cx.state.weather.is_some() => &["Sun times by Open-Meteo.com", "Open-Meteo.com"],
            AirQuality if cx.state.air.is_some() => &["CAMS ENSEMBLE data by Open-Meteo.com", "CAMS, Open-Meteo.com"],
            _ => return r,
        };
        let k = self.ink(cx);
        let hot = self.hover.hot() == Some(&Hit::WeatherCredit);
        let st = crate::util::ui(9., if hot { k.accent } else { k.dim });
        let x = r.x + if self.on_wallpaper { 6. } else { pad(r) };
        let room = r.right() - x - 6.;
        let s = words.iter().find(|s| measure(s, &st) <= room).unwrap_or(&words[words.len() - 1]);
        let q = rect(x, r.bottom() - 18., measure(s, &st).min(room) + 1., 12.);
        c.text_mid(s, q, &st);
        self.hits.add(q, Hit::WeatherCredit);
        rect(r.x, r.y, r.w, (r.h - 12.).max(1.))
    }
    fn paint(&mut self, c: &mut Canvas, r: Rect, cx: &Cx) {
        let k = self.ink(cx);
        use WidgetKind::*;
        match (self.cfg.kind, self.cfg.layout) {
            (Weather, l @ 1..) if cx.state.weather.is_some() => return crate::layouts::weather(c, r, l, cx, &k),
            (Batteries, l @ 1..) if !cx.state.batteries.is_empty() => return crate::layouts::batteries(c, r, l, cx, &k),
            (SystemStats, l @ 1..) if cx.state.stats.ram_total > 0 => return crate::layouts::stats(c, r, l, cx, &k),
            (Calendar, l @ 1..) => return crate::layouts::calendar(c, r, l, cx, &k),
            (DayProgress, 1..) => return crate::layouts::year_dots(c, r, &k),
            (SunMoon, 1..) if cx.state.weather.is_some() => return crate::layouts::sun_arc(c, r, cx, &k),
            (Visualizer, l @ 1..) => return crate::layouts::sound(c, r, l, &self.bars, &k),
            (Todo, 1..) if !self.field.focused => return self.todo_next(c, r, cx, &k),
            (MusicCover, 2..) if cx.state.media.is_some() => return self.cover_full(c, r, cx),
            _ => {}
        }
        match self.cfg.kind {
            DayClock => self.day_clock(c, r, cx, &k),
            AnalogClock => self.analog(c, r, &k),
            WorldClock => self.world(c, r, cx, &k),
            Weather => self.weather(c, r, cx, &k),
            PlainWeather => self.plain_weather(c, r, cx, &k),
            Todo => self.todo(c, r, cx, &k),
            Note => self.note(c, r, cx, &k),
            Photo => self.photo(c, r, &k),
            Batteries => self.batteries(c, r, cx, &k),
            FocusTimer => self.focus(c, r, cx, &k),
            Countdown => self.countdown(c, r, &k),
            Calculator => self.calculator(c, r, cx, &k),
            Currency => self.currency(c, r, cx, &k),
            Ping => self.ping(c, r, cx, &k),
            SiteCheck => self.site(c, r, cx, &k),
            AirQuality => self.air(c, r, cx, &k),
            SunMoon => self.sun_moon(c, r, cx, &k),
            ScreenTime => self.screen_time(c, r, cx, &k),
            DayProgress => self.day_progress(c, r, &k),
            SystemStats => self.stats(c, r, cx, &k),
            Text => self.words(c, r, cx, &k),
            MusicCover => self.cover(c, r, cx, &k),
            SpinningRecord => self.record(c, r, cx, &k),
            Calendar => self.calendar(c, r, cx, &k),
            TopProcesses => self.processes(c, r, cx, &k),
            Visualizer => self.visualizer(c, r, &k),
            Claude => self.claude(c, r, cx, &k),
        }
    }
}
