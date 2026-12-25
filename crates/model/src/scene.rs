use crate::{Action, Config, State, Theme};
use toplark_gfx::{Backdrop, Canvas, Point, Rect, Size};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Escape,
    Backspace,
    Delete,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}
/// Input, in the scene's own logical coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Move(Point),
    /// The pointer left the surface.
    Leave,
    Down(Point, Button),
    Up(Point, Button),
    DoubleClick(Point),
    /// Positive = away from the user (up).
    Wheel(Point, f32),
    Key(Key, Mods),
    /// Ctrl+letter etc., lower-case.
    Shortcut(char, Mods),
    /// Typed text.
    Text(String),
    DragOver(Point, usize),
    DragLeave,
    Drop(Point, Vec<PathBuf>),
    /// The window lost keyboard focus.
    Blur,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    Text,
    Move,
    SizeNwse,
}

/// When the scene needs its next frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Redraw {
    /// Nothing moves: do not wake up until an event or a state change.
    #[default]
    Idle,
    /// Animating: next display frame.
    Now,
    /// Something changes at a known time (a clock tick).
    In(Duration),
}
impl Redraw {
    pub fn min(self, o: Redraw) -> Redraw {
        use Redraw::*;
        match (self, o) {
            (Now, _) | (_, Now) => Now,
            (In(a), In(b)) => In(a.min(b)),
            (In(a), Idle) | (Idle, In(a)) => In(a),
            _ => Idle,
        }
    }
}

/// Read-only context handed to scenes.
#[derive(Clone, Copy)]
pub struct Cx<'a> {
    pub state: &'a State,
    pub config: &'a Config,
    /// Already resolved for this surface.
    pub theme: &'a Theme,
    /// What is behind this window; `None` when the theme is not glass or it is not available yet,
    /// in which case scenes draw `theme.surface` instead.
    pub backdrop: Option<&'a Backdrop>,
    /// Where the surface's (0,0) is inside `backdrop`.
    pub backdrop_origin: Point,
    /// Logical size of the monitor the surface is on.
    pub monitor: Size,
}

/// One drawable, interactive surface.
///
/// The app calls `event` for input, then `update` once per frame, then `draw`. A scene reports the
/// size of window it wants through `window`; it may be larger than what is visible (transparent
/// margins), which is why `hit` exists.
pub trait Scene {
    /// Desired window size in logical pixels.
    fn window(&self, cx: &Cx) -> Size;
    /// Whether the point is on something solid; elsewhere clicks fall through to what is below.
    fn hit(&self, p: Point, cx: &Cx) -> bool;
    fn event(&mut self, e: &Event, cx: &Cx) -> Vec<Action>;
    /// Advances animation by `dt` seconds.
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw;
    /// Actions that became due without input, such as a preview after a hover delay. The app calls
    /// this after every `update`.
    fn poll(&mut self) -> Vec<Action> {
        vec![]
    }
    fn draw(&mut self, c: &mut Canvas, cx: &Cx);
    fn cursor(&self, _p: Point, _cx: &Cx) -> Cursor {
        Cursor::Arrow
    }
    /// True while a text field is focused, so the app gives the window keyboard focus.
    fn wants_keyboard(&self) -> bool {
        false
    }
}

/// Records clickable areas while drawing, so layout is written once.
///
/// `begin` at the top of `draw`, `add` next to each control you paint, `at` in `event`.
#[derive(Clone, Debug)]
pub struct Hits<T> {
    items: Vec<(Rect, T)>,
}
impl<T> Default for Hits<T> {
    fn default() -> Self {
        Hits { items: vec![] }
    }
}
impl<T: Clone + PartialEq> Hits<T> {
    pub fn begin(&mut self) {
        self.items.clear();
    }
    pub fn add(&mut self, r: Rect, t: T) {
        self.items.push((r, t));
    }
    /// Topmost (last added) hit.
    pub fn at(&self, p: Point) -> Option<T> {
        self.items.iter().rev().find(|(r, _)| r.contains(p)).map(|(_, t)| t.clone())
    }
    pub fn rect_of(&self, t: &T) -> Option<Rect> {
        self.items.iter().rev().find(|(_, x)| x == t).map(|(r, _)| *r)
    }
}
