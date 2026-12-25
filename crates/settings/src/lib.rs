//! The settings window. Pages are data (`pages`, `spec`); this file turns input into actions.
mod controls;
mod custom;
mod keys;
mod pages;
mod spec;
#[cfg(test)]
mod tests;
mod view;

use controls::{segmented, ADD, OPTION};
use pages::PAGES;
use toplark_gfx::*;
use toplark_model::*;
use toplark_ui::{FieldResult, TextField};
use toplark_widgets::{step, Hover, Tile};
use spec::*;
use std::time::{Duration, Instant};

const BLINK: Duration = Duration::from_millis(530);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Hit {
    Nav(usize),
    Search,
    ClearSearch,
    Close,
    Thumb,
    /// One part of a row's control.
    Part(Id, usize),
}

pub struct Settings {
    page: usize,
    search: TextField,
    search_rect: Rect,
    /// The part the keyboard acts on; `field` holds its text when it is a text box.
    focus: Option<(Id, usize)>,
    field: TextField,
    field_rect: Rect,
    /// Focus came from the keyboard, so show where it is.
    ring: bool,
    typed: Instant,
    /// Text that was left without being saved.
    drafts: Vec<(Id, String)>,
    error: Option<(Id, &'static str)>,
    recording: Option<Id>,
    sliding: Option<Id>,
    moving: Option<Tab>,
    /// Pointer and scroll position when the scrollbar was grabbed.
    thumb: Option<(f32, f32)>,
    hits: Hits<Hit>,
    hover: Hover<Hit>,
    switches: Vec<(Id, Spring)>,
    scroll: Spring,
    max_scroll: f32,
    track: f32,
    view: Rect,
    /// Every row on the page: id, top, height.
    tops: Vec<(Id, f32, f32)>,
    drag: Rect,
    tiles: Vec<Tile>,
    /// Widget kinds on screen in the gallery.
    live: Vec<WidgetKind>,
    previews: Vec<(Theme, u32, Image)>,
    dirty: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            page: 0,
            search: TextField::new("Find a setting"),
            search_rect: Rect::default(),
            focus: None,
            field: TextField::new(""),
            field_rect: Rect::default(),
            ring: false,
            typed: Instant::now(),
            drafts: vec![],
            error: None,
            recording: None,
            sliding: None,
            moving: None,
            thumb: None,
            hits: Hits::default(),
            hover: Hover::default(),
            switches: vec![],
            scroll: Spring::new(0., SpringCfg::SNAPPY),
            max_scroll: 0.,
            track: 0.,
            view: Rect::default(),
            tops: vec![],
            drag: Rect::default(),
            tiles: vec![],
            live: vec![],
            previews: vec![],
            dirty: true,
        }
    }
}

impl Settings {
    pub fn new() -> Self {
        Self::default()
    }
    /// Page ids: general, appearance, ledge, taskbar, start, widgets, wallpaper, games, clipboard,
    /// music, weather, notifications, phone, claude, agents, shortcuts, about.
    pub fn go(&mut self, page: &str) {
        if let Some(i) = PAGES.iter().position(|p| p.id == page) {
            self.show(i);
        }
    }
    /// The part of the title bar that moves the window.
    pub fn drag_region(&self) -> Rect {
        self.drag
    }
    /// A shortcut box waits for keys: hand them to [`Settings::captured`] instead of `event`.
    pub fn capturing(&self) -> bool {
        self.recording.is_some()
    }
    /// The keys that were pressed, such as "ctrl+alt+m". "esc" cancels, "backspace" switches the shortcut off.
    pub fn captured(&mut self, hotkey: &str, cx: &Cx) -> Vec<Action> {
        let Some(id) = self.recording else { return vec![] };
        self.dirty = true;
        let new = match hotkey.trim().to_lowercase().as_str() {
            "esc" | "escape" => {
                self.recording = None;
                return vec![];
            }
            "backspace" | "delete" => String::new(),
            s => match keys::check(s) {
                Ok(s) => s,
                Err(e) => {
                    self.error = Some((id, e));
                    return vec![];
                }
            },
        };
        (self.recording, self.error) = (None, None);
        match self.find(id, cx).map(|r| r.control) {
            Some(Control::Hotkey { set, .. }) => set(new, cx),
            _ => vec![],
        }
    }

    fn show(&mut self, page: usize) {
        self.page = page;
        self.search.clear();
        self.reset_view();
    }
    fn reset_view(&mut self) {
        self.scroll.jump(0.);
        (self.focus, self.recording, self.error, self.sliding, self.moving) = (None, None, None, None, None);
        self.drafts.clear();
        self.dirty = true;
    }
    fn sections(&self, cx: &Cx) -> Vec<Section> {
        if self.search.text.trim().is_empty() { (PAGES[self.page].build)(cx) } else { spec::search(&self.search.text, cx) }
    }
    fn find(&self, id: Id, cx: &Cx) -> Option<Row> {
        self.sections(cx).into_iter().flat_map(|s| s.rows).find(|r| r.id == id)
    }
    fn draft(&self, id: Id) -> Option<&str> {
        self.drafts.iter().find(|d| d.0 == id).map(|d| d.1.as_str())
    }
    fn caret_on(&self) -> bool {
        (self.typed.elapsed().as_millis() / BLINK.as_millis()) % 2 == 0
    }
    /// Eased 0..=1 position of a switch.
    fn switch(&mut self, id: Id, on: bool) -> f32 {
        let v = if on { 1. } else { 0. };
        match self.switches.iter().find(|s| s.0 == id) {
            Some(s) => s.1.value.clamp(0., 1.),
            None => {
                self.switches.push((id, Spring::new(v, SpringCfg::SNAPPY)));
                v
            }
        }
    }

    /// Gives the keyboard to a part, loading its text when it is a text box.
    fn focus_on(&mut self, id: Id, part: usize, cx: &Cx) {
        self.focus = Some((id, part));
        self.search.focused = false;
        self.field.focused = false;
        self.typed = Instant::now();
        let text = match self.find(id, cx).map(|r| r.control) {
            Some(Control::Text { value, .. } | Control::Color { value, .. }) if part == 0 => value,
            Some(Control::Ask { start, .. }) if part == 0 => start,
            Some(Control::List { items, .. }) if part == items.len() => String::new(),
            _ => return,
        };
        let text = self.draft(id).map_or(text, String::from);
        self.field.set(&text);
        self.field.focus();
    }
    /// Takes the keyboard away from the current part. Values are saved; an example path or a half
    /// typed list entry only stays where it is.
    fn leave(&mut self, cx: &Cx) -> Vec<Action> {
        self.recording = None;
        let Some((id, _)) = self.focus.take() else { return vec![] };
        if !std::mem::take(&mut self.field.focused) {
            return vec![];
        }
        let text = self.field.text.clone();
        match self.find(id, cx).map(|r| r.control) {
            Some(Control::Text { value, run, .. } | Control::Color { value, run, .. }) => {
                if text == value {
                    self.settle(id);
                    return vec![];
                }
                self.run(id, &run, &text, cx)
            }
            Some(_) => {
                self.keep(id, text);
                vec![]
            }
            None => vec![],
        }
    }
    fn keep(&mut self, id: Id, text: String) {
        self.drafts.retain(|d| d.0 != id);
        self.drafts.push((id, text));
    }
    fn settle(&mut self, id: Id) {
        self.drafts.retain(|d| d.0 != id);
        self.error = self.error.filter(|e| e.0 != id);
    }
    fn run(&mut self, id: Id, run: &Run, text: &str, cx: &Cx) -> Vec<Action> {
        match run(text, cx) {
            Ok(a) => {
                self.settle(id);
                a
            }
            Err(e) => {
                self.keep(id, text.into());
                self.error = Some((id, e));
                vec![]
            }
        }
    }

    /// Enter in a text box, or its button.
    fn submit(&mut self, id: Id, cx: &Cx) -> Vec<Action> {
        let typing = self.field.focused && self.focus.is_some_and(|f| f.0 == id);
        let typed = if typing { Some(self.field.text.clone()) } else { self.draft(id).map(String::from) };
        match self.find(id, cx).map(|r| r.control) {
            Some(Control::Text { value, run, .. } | Control::Color { value, run, .. }) => {
                let out = self.run(id, &run, &typed.unwrap_or(value), cx);
                if typing && self.error.is_none() {
                    // Saving may tidy the text up; show the result.
                    self.field.focused = false;
                    self.focus = None;
                }
                out
            }
            Some(Control::Ask { start, run, .. }) => {
                let text = typed.unwrap_or(start);
                let out = self.run(id, &run, &text, cx);
                self.keep(id, text);
                out
            }
            Some(Control::List { add, .. }) => {
                let out = self.run(id, &add, &typed.unwrap_or_default(), cx);
                if typing && self.error.is_none() {
                    self.field.clear();
                    // The new entry moves the text box down one part.
                    self.focus = self.focus.map(|(i, p)| (i, if out.is_empty() { p } else { p + 1 }));
                }
                out
            }
            _ => vec![],
        }
    }

    /// A click on a part, or Space/Enter with the focus on it.
    fn activate(&mut self, id: Id, part: usize, cx: &Cx) -> Vec<Action> {
        let Some(row) = self.find(id, cx) else { return vec![] };
        match row.control {
            Control::Toggle { on, set } => set(!on, cx),
            Control::Choice { set, .. } if part >= OPTION => set(part - OPTION, cx),
            Control::Choice { at, options, set } if segmented(&options) => set(at.map_or(0, |i| (i + 1) % options.len().max(1)), cx),
            Control::Choice { at, options, set } => {
                let item = |(i, o): (usize, String)| {
                    // Choosing the current one again only closes the menu.
                    let a = set(i, cx).pop().unwrap_or(Action::CloseMenu);
                    MenuItem::new(o, a).checked(at == Some(i))
                };
                let anchor = self.hits.rect_of(&Hit::Part(id, 0)).unwrap_or_default();
                vec![Action::ShowMenu { items: options.into_iter().enumerate().map(item).collect(), anchor }]
            }
            Control::Ask { .. } if part == 1 => self.submit(id, cx),
            Control::List { .. } if part == ADD => self.submit(id, cx),
            Control::List { items, remove, .. } if part < items.len() => remove(part, cx),
            Control::Color { swatches, run, .. } if part > 0 => match swatches.get(part - 1) {
                Some(s) => self.run(id, &run, s, cx),
                None => vec![],
            },
            Control::Hotkey { .. } => {
                self.recording = Some(id);
                self.error = None;
                vec![]
            }
            Control::Buttons(b) => b.get(part).and_then(|b| b.press.as_ref()).map_or(vec![], |p| p(cx)),
            Control::Code(s) => vec![Action::CopyText(s)],
            Control::Custom(c) if part < OPTION => c.press(part, cx),
            _ => vec![],
        }
    }
    /// Left/right (or up/down) on the focused part.
    fn nudge(&mut self, id: Id, part: usize, by: i32, cx: &Cx) -> Vec<Action> {
        match self.find(id, cx).map(|r| r.control) {
            Some(Control::Slider { v, min, max, step, set, .. }) => set(snap(v + step * by as f32, min, max, step), cx),
            Some(Control::Choice { at, options, set }) if !options.is_empty() => {
                set((at.unwrap_or(0) as i32 + by).clamp(0, options.len() as i32 - 1) as usize, cx)
            }
            Some(Control::Custom(Custom::LedgeTabs)) if part < cx.config.ledge.tabs.len() => {
                let to = (part as i32 + by).clamp(0, cx.config.ledge.tabs.len() as i32 - 1) as usize;
                self.focus = Some((id, to));
                custom::move_tab(cx, part, to)
            }
            _ => vec![],
        }
    }
    fn slide(&self, id: Id, x: f32, cx: &Cx) -> Vec<Action> {
        let (Some(r), Some(Control::Slider { min, max, step, set, .. })) = (self.hits.rect_of(&Hit::Part(id, 0)), self.find(id, cx).map(|r| r.control)) else {
            return vec![];
        };
        let k = ((x - r.x) / r.w.max(1.)).clamp(0., 1.);
        set(snap(min + (max - min) * k, min, max, step), cx)
    }
    fn scroll_to(&mut self, y: f32) {
        self.scroll.to(y.clamp(0., self.max_scroll));
        self.dirty = true;
    }
    /// Tab and Shift+Tab.
    fn advance(&mut self, back: bool, cx: &Cx) {
        let stops: Vec<(Id, usize)> = self.sections(cx).iter().flat_map(|s| &s.rows).flat_map(|r| (0..r.stops(cx)).map(|p| (r.id, p))).collect();
        let at = self.focus.and_then(|f| stops.iter().position(|s| *s == f));
        let next = match (at, back) {
            (Some(i), false) => i + 1,
            (Some(i), true) => i.wrapping_sub(1),
            (None, false) => 0,
            (None, true) => stops.len().wrapping_sub(1),
        };
        self.ring = true;
        let Some(&(id, part)) = stops.get(next) else {
            self.focus = None;
            self.search.focus();
            return;
        };
        self.focus_on(id, part, cx);
        if let Some(&(_, top, h)) = self.tops.iter().find(|t| t.0 == id) {
            // Tall rows hold many parts; go down them in proportion.
            let n = stops.iter().filter(|s| s.0 == id).count().max(1) as f32;
            let y = top + if h > self.view.h * 0.6 { h * part as f32 / n } else { 0. };
            let h = h.min(160.);
            if y < self.scroll.target + 10. {
                self.scroll_to(y - 40.);
            } else if y + h > self.scroll.target + self.view.h {
                self.scroll_to(y + h - self.view.h + 40.);
            }
        }
    }

    fn press(&mut self, p: Point, cx: &Cx) -> Vec<Action> {
        self.ring = false;
        let hit = self.hits.at(p);
        // Clicking inside the box being typed in only moves the caret.
        if let (Some(Hit::Part(id, part)), true) = (&hit, self.field.focused) {
            if self.focus == Some((*id, *part)) {
                self.field.click(p.x, self.field_rect, &TextStyle::new(12.5, Color::WHITE));
                return vec![];
            }
        }
        // A list's or path's own button uses what is being typed.
        if let Some(Hit::Part(id, part)) = &hit {
            let typing_here = self.field.focused && self.focus.is_some_and(|f| f.0 == *id);
            let ask = typing_here && matches!(self.find(*id, cx).map(|r| r.control), Some(Control::Ask { .. }));
            if ask || (typing_here && *part == ADD) {
                return self.submit(*id, cx);
            }
        }
        let mut out = self.leave(cx);
        // What follows has to build on what was just saved.
        let saved = out.iter().rev().find_map(|a| if let Action::SetConfig(c) = a { Some(c.clone()) } else { None });
        let cx = &Cx { config: saved.as_deref().unwrap_or(cx.config), ..*cx };
        self.search.focused = false;
        match hit {
            Some(Hit::Close) => out.push(Action::CloseSettings),
            Some(Hit::Nav(i)) => self.show(i),
            Some(Hit::Search) => {
                self.search.click(p.x, self.search_rect, &TextStyle::new(12.5, Color::WHITE));
                self.typed = Instant::now();
            }
            Some(Hit::ClearSearch) => {
                self.search.clear();
                self.reset_view();
            }
            Some(Hit::Thumb) => self.thumb = Some((p.y, self.scroll.value)),
            Some(Hit::Part(id, part)) => match self.find(id, cx).map(|r| r.control) {
                Some(Control::Slider { .. }) => {
                    self.sliding = Some(id);
                    out.extend(self.slide(id, p.x, cx));
                }
                Some(Control::Custom(Custom::LedgeTabs)) if part >= OPTION => {
                    self.moving = custom::tab_list(cx.config).get(part - OPTION).copied();
                }
                _ => {
                    self.focus_on(id, part, cx);
                    if !self.field.focused {
                        out.extend(self.activate(id, part, cx));
                    }
                }
            },
            None => {}
        }
        out
    }
    fn drag_to(&mut self, p: Point, cx: &Cx) -> Vec<Action> {
        if let Some((y, from)) = self.thumb {
            self.scroll.jump((from + (p.y - y) * self.max_scroll / self.track.max(1.)).clamp(0., self.max_scroll));
        } else if let Some(id) = self.sliding {
            return self.slide(id, p.x, cx);
        } else if let Some(tab) = self.moving {
            let from = cx.config.ledge.tabs.iter().position(|t| *t == tab);
            let over = (0..cx.config.ledge.tabs.len()).find(|i| {
                self.hits.rect_of(&Hit::Part("tabs".into(), OPTION + i)).is_some_and(|r| (r.y..r.bottom()).contains(&p.y))
            });
            if let (Some(a), Some(b)) = (from, over) {
                return custom::move_tab(cx, a, b);
            }
        }
        vec![]
    }

    fn key(&mut self, k: Key, m: Mods, e: &Event, cx: &Cx) -> Vec<Action> {
        if k == Key::Tab {
            // `leave` forgets the place, and Tab goes on from there.
            let at = self.focus;
            let out = self.leave(cx);
            self.focus = at;
            self.search.focused = false;
            self.advance(m.shift, cx);
            return out;
        }
        if self.field.focused {
            return self.type_into_field(e, cx);
        }
        if self.search.focused {
            return self.type_into_search(e);
        }
        if let Some((id, part)) = self.focus {
            match k {
                Key::Enter => return self.activate(id, part, cx),
                Key::Left | Key::Up | Key::Right | Key::Down if self.ring => {
                    let out = self.nudge(id, part, if matches!(k, Key::Left | Key::Up) { -1 } else { 1 }, cx);
                    if !out.is_empty() || matches!(k, Key::Left | Key::Right) {
                        return out;
                    }
                }
                Key::Escape => {
                    self.focus = None;
                    return vec![];
                }
                _ => {}
            }
        }
        let (now, page) = (self.scroll.target, self.view.h * 0.85);
        match k {
            Key::Escape if !self.search.text.is_empty() => {
                self.search.clear();
                self.reset_view();
            }
            Key::Up => self.scroll_to(now - 60.),
            Key::Down => self.scroll_to(now + 60.),
            Key::PageUp => self.scroll_to(now - page),
            Key::PageDown => self.scroll_to(now + page),
            Key::Home => self.scroll_to(0.),
            Key::End => self.scroll_to(self.max_scroll),
            _ => {}
        }
        vec![]
    }
    fn type_into_field(&mut self, e: &Event, cx: &Cx) -> Vec<Action> {
        self.typed = Instant::now();
        let Some((id, _)) = self.focus else { return vec![] };
        match self.field.event(e) {
            FieldResult::Submit => self.submit(id, cx),
            FieldResult::Cancel => {
                self.settle(id);
                self.field.focused = false;
                self.focus = None;
                vec![]
            }
            FieldResult::Copy(s) => vec![Action::CopyText(s)],
            FieldResult::Changed => {
                self.error = self.error.filter(|e| e.0 != id);
                vec![]
            }
            _ => vec![],
        }
    }
    fn type_into_search(&mut self, e: &Event) -> Vec<Action> {
        self.typed = Instant::now();
        match self.search.event(e) {
            FieldResult::Changed => self.reset_view(),
            FieldResult::Cancel => {
                self.search.clear();
                self.search.focused = false;
                self.reset_view();
            }
            FieldResult::Copy(s) => return vec![Action::CopyText(s)],
            _ => {}
        }
        vec![]
    }
}

/// Nearest step, without the crumbs of adding 0.05 many times.
fn snap(v: f32, min: f32, max: f32, step: f32) -> f32 {
    let v = min + ((v - min) / step).round() * step;
    ((v * 1000.).round() / 1000.).clamp(min, max)
}

impl Scene for Settings {
    fn window(&self, cx: &Cx) -> Size {
        let f = view::frame(cx);
        Size::new(f.w + 2. * view::MARGIN, f.h + 2. * view::MARGIN)
    }
    fn hit(&self, p: Point, cx: &Cx) -> bool {
        view::frame(cx).contains(p)
    }
    fn event(&mut self, e: &Event, cx: &Cx) -> Vec<Action> {
        if self.recording.is_some() {
            match e {
                Event::Key(k, m) => return self.captured(&keys::join(*m, keys::key_name(*k)), cx),
                Event::Shortcut(c, m) => return self.captured(&keys::join(*m, &c.to_string()), cx),
                // The letters of the combination being pressed.
                Event::Text(_) => return vec![],
                _ => {}
            }
        }
        match e {
            Event::Move(p) => {
                if self.thumb.is_some() || self.sliding.is_some() || self.moving.is_some() {
                    self.dirty = true;
                    return self.drag_to(*p, cx);
                }
                self.dirty |= self.hover.set(self.hits.at(*p));
                return vec![];
            }
            Event::Leave => {
                self.dirty |= self.hover.set(None);
                return vec![];
            }
            _ => self.dirty = true,
        }
        match e {
            Event::Down(p, Button::Left) => self.press(*p, cx),
            Event::Up(_, Button::Left) => {
                (self.thumb, self.sliding, self.moving) = (None, None, None);
                vec![]
            }
            Event::Wheel(_, d) if d.is_finite() => {
                self.scroll_to(self.scroll.target - d * 90.);
                vec![]
            }
            Event::Key(k, m) => self.key(*k, *m, e, cx),
            Event::Shortcut('f', m) if m.ctrl => {
                let out = self.leave(cx);
                self.search.focus();
                out
            }
            Event::Text(_) | Event::Shortcut(..) if self.field.focused => self.type_into_field(e, cx),
            Event::Text(s) if s == " " && !self.search.focused => match self.focus {
                Some((id, part)) => self.activate(id, part, cx),
                None => vec![],
            },
            // Typing anywhere else searches.
            Event::Text(_) => {
                self.focus = None;
                self.search.focus();
                self.type_into_search(e)
            }
            Event::Shortcut(..) if self.search.focused => self.type_into_search(e),
            Event::Drop(p, files) => {
                let Some(f) = files.first().and_then(|f| f.to_str()) else { return vec![] };
                let under = match self.hits.at(*p) {
                    Some(Hit::Part(id, 0)) => Some(id),
                    _ => None,
                };
                for id in under.into_iter().chain(["wall_source".into()]) {
                    if let Some(Control::Text { run, .. }) = self.find(id, cx).map(|r| r.control) {
                        return self.run(id, &run, f, cx);
                    }
                }
                vec![]
            }
            Event::Blur => {
                (self.thumb, self.sliding, self.moving) = (None, None, None);
                self.search.focused = false;
                self.leave(cx)
            }
            _ => vec![],
        }
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        let motion = cx.config.motion;
        let mut moving = std::mem::take(&mut self.dirty);
        moving |= self.hover.update(dt, motion);
        moving |= step(&mut self.scroll, dt, motion);
        if !self.switches.is_empty() {
            let mut now: Vec<(Id, bool)> = Tab::ALL.iter().map(|t| (Id("tab", *t as u64), cx.config.ledge.tabs.contains(t))).collect();
            now.extend(self.sections(cx).into_iter().flat_map(|s| s.rows).filter_map(|r| match r.control {
                Control::Toggle { on, .. } => Some((r.id, on)),
                _ => None,
            }));
            self.switches.retain_mut(|(id, s)| {
                let Some((_, on)) = now.iter().find(|n| n.0 == *id) else { return false };
                s.to(if *on { 1. } else { 0. });
                moving |= step(s, dt, motion);
                true
            });
        }
        let mut r = if moving { Redraw::Now } else { Redraw::Idle };
        for k in self.live.clone() {
            r = r.min(self.tile(k).update(dt, cx));
        }
        if self.field.focused || self.search.focused {
            let past = self.typed.elapsed().as_millis() as u64 % BLINK.as_millis() as u64;
            r = r.min(Redraw::In(BLINK - Duration::from_millis(past) + Duration::from_millis(2)));
        }
        r
    }
    fn draw(&mut self, c: &mut Canvas, cx: &Cx) {
        let sections = self.sections(cx);
        self.draw_window(c, &sections, cx);
    }
    fn cursor(&self, p: Point, cx: &Cx) -> Cursor {
        match self.hits.at(p) {
            Some(Hit::Search) => Cursor::Text,
            Some(Hit::Thumb) | None => Cursor::Arrow,
            Some(Hit::Part(id, part)) => match self.find(id, cx).map(|r| r.control) {
                Some(Control::Text { .. }) => Cursor::Text,
                Some(Control::Ask { .. } | Control::Color { .. }) if part == 0 => Cursor::Text,
                Some(Control::List { items, .. }) if part == items.len() => Cursor::Text,
                _ => Cursor::Hand,
            },
            Some(_) => Cursor::Hand,
        }
    }
    fn wants_keyboard(&self) -> bool {
        self.field.focused || self.search.focused || self.recording.is_some()
    }
}
