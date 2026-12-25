//! One scene in one window: placement, frame timing and drawing.
use super::popups::POPUP_MARGIN;
use super::window::{LayeredWindow, Raw, Style};
use crate::place::{self, Monitor, Px};
use toplark_gfx::{pt, Backdrop, Canvas, Point, Rect, Size};
use toplark_ledge::Ledge;
use toplark_model::*;
use toplark_settings::Settings;
use toplark_shell::{AltTab, Menu, Palette, Preview, Start, Taskbar};
use toplark_widgets::DesktopWidget;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Faster than this gains nothing visible from a CPU-drawn surface and costs power.
const MAX_FPS: u32 = 120;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Ledge,
    /// Device name of its monitor.
    Bar(String),
    Start,
    Palette,
    Menu,
    Preview(String),
    AltTab,
    Widget(u64),
    Settings,
}
impl Kind {
    pub fn style(&self) -> Style {
        match self {
            Kind::Settings => Style { app_window: true, ..Default::default() },
            Kind::Widget(_) => Style { bottom: true, ..Default::default() },
            _ => Style { topmost: true, ..Default::default() },
        }
    }
    /// The ledge and its settings follow the main theme, everything else the shell theme.
    fn main_theme(&self) -> bool {
        matches!(self, Kind::Ledge | Kind::Settings)
    }
    pub fn takes_drops(&self) -> bool {
        matches!(self, Kind::Ledge | Kind::Bar(_) | Kind::Widget(_))
    }
}

/// Typed so the app can call what is specific to each scene.
pub enum SceneBox {
    Ledge(Box<Ledge>),
    Bar(Box<Taskbar>),
    Start(Box<Start>),
    Palette(Box<Palette>),
    Menu(Box<Menu>),
    Preview(Box<Preview>),
    AltTab(Box<AltTab>),
    Widget(Box<DesktopWidget>),
    Settings(Box<Settings>),
}
impl SceneBox {
    pub fn get(&self) -> &dyn Scene {
        match self {
            SceneBox::Ledge(s) => &**s,
            SceneBox::Bar(s) => &**s,
            SceneBox::Start(s) => &**s,
            SceneBox::Palette(s) => &**s,
            SceneBox::Menu(s) => &**s,
            SceneBox::Preview(s) => &**s,
            SceneBox::AltTab(s) => &**s,
            SceneBox::Widget(s) => &**s,
            SceneBox::Settings(s) => &**s,
        }
    }
    pub fn get_mut(&mut self) -> &mut dyn Scene {
        match self {
            SceneBox::Ledge(s) => &mut **s,
            SceneBox::Bar(s) => &mut **s,
            SceneBox::Start(s) => &mut **s,
            SceneBox::Palette(s) => &mut **s,
            SceneBox::Menu(s) => &mut **s,
            SceneBox::Preview(s) => &mut **s,
            SceneBox::AltTab(s) => &mut **s,
            SceneBox::Widget(s) => &mut **s,
            SceneBox::Settings(s) => &mut **s,
        }
    }
}

/// A captured picture and the part of the desktop it shows.
#[derive(Clone)]
pub struct Snap {
    pub picture: Backdrop,
    pub area: Px,
}

/// Everything scenes may look at, apart from themselves.
pub struct Env {
    pub state: State,
    pub config: Config,
    pub theme: Theme,
    pub shell_theme: Theme,
    pub monitors: Vec<Monitor>,
    /// Live captures by surface id.
    pub snaps: HashMap<u32, Snap>,
    /// Blurred wallpaper by monitor name: for widgets, and whenever no capture is available.
    pub walls: HashMap<String, Snap>,
    /// The desktop is in front, no app is in use.
    pub desk_front: bool,
}
impl Env {
    pub fn new(state: State, config: Config, monitors: Vec<Monitor>) -> Env {
        let mut e = Env {
            state,
            theme: Theme::builtin("ink"),
            shell_theme: Theme::builtin("ink"),
            config,
            monitors,
            snaps: HashMap::new(),
            walls: HashMap::new(),
            desk_front: super::desk::desktop_in_front(),
        };
        e.resolve_themes();
        e
    }
    pub fn resolve_themes(&mut self) {
        let c = &self.config;
        self.theme = Theme::resolve(&c.theme, &c.custom_themes);
        self.shell_theme = c.shell_theme.as_ref().map_or_else(|| self.theme.clone(), |id| Theme::resolve(id, &c.custom_themes));
    }
    pub fn theme_for(&self, k: &Kind) -> &Theme {
        if k.main_theme() { &self.theme } else { &self.shell_theme }
    }
    /// Whether what lies behind the surface shows in it, by its theme or by the widget's own look.
    pub fn sees_through(&self, k: &Kind) -> bool {
        self.theme_for(k).glass.is_some() || matches!(k, Kind::Widget(id) if self.config.widgets.iter().any(|w| w.id == *id && w.look == Look::Glass))
    }
    pub fn monitor(&self, i: usize) -> &Monitor {
        // `monitors` is never empty; an index can go stale when a screen is unplugged.
        self.monitors.get(i).unwrap_or(&self.monitors[0])
    }
    pub fn monitor_named(&self, name: &str) -> usize {
        self.monitors.iter().position(|m| m.name == name).unwrap_or(0)
    }
    pub fn cx(&self, id: u32, kind: &Kind, monitor: usize, pos: (i32, i32)) -> Cx<'_> {
        let (m, theme) = (self.monitor(monitor), self.theme_for(kind));
        let snap = self.sees_through(kind).then_some(()).and_then(|_| self.snaps.get(&id).or_else(|| self.walls.get(&m.name)));
        Cx {
            state: &self.state,
            config: &self.config,
            theme,
            backdrop: snap.map(|s| &s.picture),
            backdrop_origin: snap.map_or(Point::default(), |s| pt((pos.0 - s.area.x) as f32 / m.scale, (pos.1 - s.area.y) as f32 / m.scale)),
            monitor: Size::new(m.rect.w as f32 / m.scale, m.rect.h as f32 / m.scale),
        }
    }
}

pub struct Surface {
    pub id: u32,
    pub kind: Kind,
    pub scene: SceneBox,
    pub win: LayeredWindow,
    /// Index into [`Env::monitors`].
    pub monitor: usize,
    /// What a popup points at, in desktop pixels.
    pub anchor: Px,
    /// Position chosen by the user (widgets, Settings).
    pub fixed: Option<(i32, i32)>,
    /// Surface that opened this one.
    pub parent: Option<u32>,
    pub hidden: bool,
    /// Fading out since; removed when done.
    pub dying: Option<Instant>,
    pub hovered: bool,
    /// Mouse button held on this surface: moves are delivered even outside it.
    pub pressed: bool,
    pub focused: bool,
    /// The user clicked away; do not grab the keyboard back until this surface is used again.
    pub refused_focus: bool,
    /// Windows leaves this window out of captures, so its glass can be live.
    pub sees_behind: bool,
    canvas: Canvas,
    dirty: bool,
    next: Option<Instant>,
    last: Instant,
    last_redraw: Redraw,
    /// Some scenes learn their layout while drawing, so the first frame is drawn twice.
    warm: bool,
    /// How far a widget has gone quiet behind an app, 0 to 1.
    fade: f32,
}

impl Surface {
    pub fn new(id: u32, kind: Kind, scene: SceneBox, monitor: usize) -> windows::core::Result<Surface> {
        let title = match &kind {
            Kind::Settings => format!("{APP_NAME} settings"),
            k => format!("{APP_NAME} {k:?}"),
        };
        let win = LayeredWindow::new(&title, kind.style())?;
        Ok(Surface {
            id,
            kind,
            scene,
            win,
            monitor,
            anchor: Px::default(),
            fixed: None,
            parent: None,
            hidden: false,
            dying: None,
            hovered: false,
            pressed: false,
            focused: false,
            refused_focus: false,
            sees_behind: false,
            canvas: Canvas::new(1., 1., 1.),
            dirty: true,
            next: None,
            last: Instant::now() - Duration::from_secs(1),
            last_redraw: Redraw::Idle,
            warm: false,
            fade: 0.,
        })
    }

    pub fn mark(&mut self) {
        self.dirty = true;
    }

    fn interval(&self, env: &Env) -> Duration {
        Duration::from_secs_f64(1. / env.monitor(self.monitor).hz.clamp(30, MAX_FPS) as f64)
    }

    /// When this surface needs attention next; `None` = not until something happens.
    pub fn due(&self, env: &Env) -> Option<Instant> {
        if self.hidden && self.dying.is_none() {
            return None;
        }
        // Never faster than the display, however many events arrive.
        let earliest = self.last + self.interval(env);
        if self.dirty || self.dying.is_some() {
            return Some(earliest);
        }
        self.next.map(|t| t.max(earliest))
    }

    /// Logical seconds since the last frame, as the scene should experience them.
    fn step(&self, now: Instant, env: &Env) -> f32 {
        let real = now.duration_since(self.last).as_secs_f32();
        match self.last_redraw {
            // After a pause the first frame of an animation starts now, not back then.
            Redraw::Idle => real.min(self.interval(env).as_secs_f32()),
            Redraw::Now => real.min(0.1),
            Redraw::In(d) => real.min(d.as_secs_f32() + 0.1),
        }
    }

    /// Skips drawing but keeps the pace.
    pub fn wait_frame(&mut self, now: Instant) {
        self.last = now;
    }

    pub fn frame(&mut self, now: Instant, env: &Env) {
        let dt = self.step(now, env);
        self.last = now;
        self.dirty = false;
        let (id, mon) = (self.id, self.monitor);
        let r = self.scene.get_mut().update(dt, &env.cx(id, &self.kind, mon, self.win.pos()));
        let r = if self.step_fade(dt, env) { Redraw::Now } else { r };
        self.draw(env);
        self.last_redraw = r;
        self.next = match r {
            Redraw::Idle => None,
            Redraw::Now => Some(now),
            Redraw::In(d) => Some(now + d),
        };
        if !self.warm {
            self.warm = true;
            self.dirty = true;
        }
    }

    /// True while the change is still running.
    fn step_fade(&mut self, dt: f32, env: &Env) -> bool {
        let quiet = matches!(self.kind, Kind::Widget(_)) && env.config.widgets_fade && !env.desk_front && !self.hovered && !self.focused;
        let to = quiet as u8 as f32;
        let by = if env.config.motion > 0. { dt / 0.25 } else { 1. };
        self.fade = if self.fade < to { (self.fade + by).min(to) } else { (self.fade - by).max(to) };
        self.fade != to
    }

    fn draw(&mut self, env: &Env) {
        let m = env.monitor(self.monitor);
        let size = self.scene.get().window(&env.cx(self.id, &self.kind, self.monitor, self.win.pos()));
        if !(size.w >= 0.5 && size.h >= 0.5) {
            self.win.set_visible(false);
            return;
        }
        self.canvas.reset(size.w.min(m.rect.w as f32 / m.scale * 2.), size.h.min(m.rect.h as f32 / m.scale * 2.), m.scale);
        let pos = self.place(env, self.canvas.px_width() as i32, self.canvas.px_height() as i32);
        // Placed first: glass needs to know where on the desktop it is drawn.
        self.canvas.set_soft(env.config.finish == Finish::Soft);
        self.scene.get_mut().draw(&mut self.canvas, &env.cx(self.id, &self.kind, self.monitor, pos));
        if self.fade > 0. {
            crate::place::quieten(self.canvas.pixels_mut(), self.fade);
        }
        self.win.present(pos, &self.canvas);
        self.win.set_visible(!self.hidden);
    }

    fn place(&self, env: &Env, w: i32, h: i32) -> (i32, i32) {
        let (m, c) = (env.monitor(self.monitor), &env.config);
        if let Some(p) = self.fixed {
            return p;
        }
        match &self.kind {
            Kind::Ledge => place::ledge(m, w, h, c.ledge.side),
            Kind::Bar(_) => place::bar(m, w, h, c.taskbar.side),
            Kind::Start => {
                let bar = if c.taskbar.enabled { c.taskbar.height } else { 0. };
                place::start(m, w, h, c.taskbar.side, m.px(bar))
            }
            Kind::Palette => place::palette(m, w, h),
            Kind::Menu => place::menu(m, self.anchor, w, h, m.px(POPUP_MARGIN)),
            Kind::Preview(_) => place::preview(m, self.anchor, w, h, c.taskbar.side, m.px(10. - POPUP_MARGIN)),
            Kind::AltTab => (m.rect.x, m.rect.y),
            Kind::Widget(_) | Kind::Settings => place::centered(m, w, h),
        }
    }

    pub fn point(&self, x: i32, y: i32, env: &Env) -> Point {
        let k = env.monitor(self.monitor).scale;
        pt(x as f32 / k, y as f32 / k)
    }
    /// A rectangle of the scene in desktop pixels.
    pub fn to_desktop(&self, r: Rect, env: &Env) -> Px {
        let (k, p) = (env.monitor(self.monitor).scale, self.win.pos());
        let q = |v: f32| (v * k).round() as i32;
        Px::new(p.0 + q(r.x), p.1 + q(r.y), q(r.w), q(r.h))
    }
    pub fn hit(&self, x: i32, y: i32, env: &Env) -> bool {
        self.dying.is_none() && self.scene.get().hit(self.point(x, y, env), &env.cx(self.id, &self.kind, self.monitor, self.win.pos()))
    }

    /// Translates raw input; `None` when the scene does not need to hear about it.
    pub fn translate(&mut self, r: Raw, env: &Env) -> Option<Event> {
        let p = |x, y| self.point(x, y, env);
        Some(match r {
            Raw::Move(x, y) => {
                if !self.pressed && !self.hit(x, y, env) {
                    return std::mem::take(&mut self.hovered).then_some(Event::Leave);
                }
                let e = Event::Move(p(x, y));
                self.hovered = true;
                e
            }
            Raw::Leave => {
                // Capture keeps the pointer ours until the button is released.
                if self.pressed || !std::mem::take(&mut self.hovered) {
                    return None;
                }
                Event::Leave
            }
            Raw::Down(x, y, b) => {
                let e = Event::Down(p(x, y), b);
                self.pressed = true;
                e
            }
            Raw::Up(x, y, b) => {
                let e = Event::Up(p(x, y), b);
                self.pressed = false;
                e
            }
            Raw::Double(x, y) => Event::DoubleClick(p(x, y)),
            Raw::Wheel(x, y, d) => Event::Wheel(p(x, y), d),
            Raw::Key(k, m) => Event::Key(k, m),
            Raw::Shortcut(c, m) => Event::Shortcut(c, m),
            Raw::Char(s) => Event::Text(s),
            Raw::DragOver(x, y, n) => Event::DragOver(p(x, y), n),
            Raw::DragLeave => Event::DragLeave,
            Raw::Drop(x, y, f) => Event::Drop(p(x, y), f),
            Raw::Blur => Event::Blur,
            Raw::Paste | Raw::Combo(_) | Raw::Close | Raw::Gone | Raw::Display | Raw::Foreground | Raw::Restack | Raw::Host(..) => return None,
        })
    }

    pub fn send(&mut self, e: &Event, env: &Env) -> Vec<Action> {
        self.dirty = true;
        let cx = env.cx(self.id, &self.kind, self.monitor, self.win.pos());
        let acts = self.scene.get_mut().event(e, &cx);
        if let Event::Move(p) | Event::Down(p, _) | Event::Up(p, _) = e {
            super::window::set_cursor(self.scene.get().cursor(*p, &cx));
        }
        acts
    }

    /// Whether a state change can alter what this surface shows. Keeps the once-a-second stats and
    /// the 30-a-second spectrum from waking surfaces that do not show them.
    pub fn cares(&self, u: &Update, env: &Env) -> bool {
        use Update::*;
        use WidgetKind as W;
        let c = &env.config;
        match &self.scene {
            SceneBox::Ledge(i) => match u {
                Stats(_) | Game(_) => i.is_open() || env.state.fullscreen,
                Taskbar(_) | Tray(_) | Apps(_) | RecentFiles(_) | Search(_) | Windows(_) => i.is_open(),
                Clips(_) | Snippets(_) | ScreenTime(_) | Pings(_) | Rates(_) | Air(_) | Tiles(_) | Controls(_) => i.is_open(),
                Copied(..) | Run(_) => false,
                _ => true,
            },
            SceneBox::Bar(_) => match u {
                Stats(_) => c.taskbar.widgets.iter().any(|w| matches!(w, TaskbarWidget::SystemStats | TaskbarWidget::NetSpeed)),
                Spectrum(_) | Media(_) => c.taskbar.show_music || c.taskbar.widgets.contains(&TaskbarWidget::Music),
                Copied(..) | Run(_) | Apps(_) | RecentFiles(_) | Search(_) | Clips(_) | Snippets(_) | Shelf(_) | Lyrics(_) => false,
                Share(_) | Deck(_) | Todos(_) | Note(_) | Chat(_) | Rates(_) | Pings(_) | ScreenTime(_) | Tiles(_) | Air(_) => false,
                Game(_) | Toast(_) | Downloads(_) => false,
                _ => true,
            },
            SceneBox::Start(_) => matches!(u, Apps(_) | RecentFiles(_) | Search(_) | Events(_) | Weather(_)),
            SceneBox::Palette(_) => matches!(u, Apps(_) | Search(_) | Clips(_)),
            SceneBox::Menu(_) => false,
            SceneBox::Preview(_) | SceneBox::AltTab(_) => matches!(u, Taskbar(_) | Windows(_) | Media(_)),
            SceneBox::Settings(_) => !matches!(u, Spectrum(_) | Stats(_) | Lyrics(_) | Copied(..) | Run(_) | Windows(_) | Taskbar(_)),
            SceneBox::Widget(_) => {
                let Kind::Widget(id) = self.kind else { return false };
                let Some(w) = c.widgets.iter().find(|w| w.id == id) else { return false };
                match u {
                    Media(_) => matches!(w.kind, W::MusicCover | W::SpinningRecord | W::Visualizer) || c.accent_from_art,
                    Spectrum(_) => matches!(w.kind, W::MusicCover | W::SpinningRecord | W::Visualizer),
                    Stats(_) => matches!(w.kind, W::SystemStats | W::TopProcesses),
                    Weather(_) | Air(_) => matches!(w.kind, W::Weather | W::PlainWeather | W::AirQuality | W::SunMoon | W::DayClock),
                    Todos(_) => w.kind == W::Todo,
                    Note(_) => w.kind == W::Note,
                    Batteries(_) => w.kind == W::Batteries,
                    Timer(_) => w.kind == W::FocusTimer,
                    Events(_) => w.kind == W::Calendar,
                    Rates(_) => w.kind == W::Currency,
                    Pings(_) => matches!(w.kind, W::Ping | W::SiteCheck),
                    ScreenTime(_) => w.kind == W::ScreenTime,
                    Claude(_) => w.kind == W::Claude,
                    _ => false,
                }
            }
        }
    }
}
