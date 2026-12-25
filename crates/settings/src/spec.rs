//! What a page consists of. Pages are plain data built from the current config; drawing, input,
//! search and keyboard use are written once for all of them.
use toplark_gfx::Icon;
use toplark_model::*;
use std::rc::Rc;

/// Identifies a row: a name, and a number for rows that repeat (one per placed widget...).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Id(pub &'static str, pub u64);
impl From<&'static str> for Id {
    fn from(s: &'static str) -> Id {
        Id(s, 0)
    }
}

/// What a control does, or why the value cannot be used.
pub type Outcome = Result<Vec<Action>, &'static str>;
pub type Set<T> = Rc<dyn Fn(T, &Cx) -> Vec<Action>>;
pub type Run = Rc<dyn Fn(&str, &Cx) -> Outcome>;
pub type Press = Rc<dyn Fn(&Cx) -> Vec<Action>>;

pub enum Control {
    /// Words only.
    Plain,
    Toggle { on: bool, set: Set<bool> },
    Slider { v: f32, min: f32, max: f32, step: f32, show: fn(f32) -> String, set: Set<f32> },
    /// Side by side when it fits, else a menu.
    Choice { at: Option<usize>, options: Vec<String>, set: Set<usize> },
    /// Saved with Enter or on leaving the field.
    Text { value: String, hint: String, run: Run },
    /// Text that is only used when asked: the button (or Enter) runs it.
    Ask { hint: String, start: String, button: &'static str, run: Run },
    /// Entries with a remove button, then a field to add one.
    List { items: Vec<String>, hint: String, add: Run, remove: Set<usize> },
    Color { value: String, swatches: &'static [&'static str], run: Run },
    Hotkey { value: String, set: Set<String> },
    Buttons(Vec<PushButton>),
    /// Fixed-width text with a copy button.
    Code(String),
    Custom(Custom),
}
pub struct PushButton {
    pub label: String,
    pub primary: bool,
    pub press: Option<Press>,
}

/// Rows with a drawing of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Custom {
    Themes,
    LedgeTabs,
    Progress,
    Gallery,
    Phones,
    PhoneCode,
    About,
}

pub struct Row {
    pub id: Id,
    pub label: String,
    pub help: String,
    /// Other words people search for.
    pub words: &'static str,
    pub icon: Option<Icon>,
    pub control: Control,
}
impl Row {
    pub fn new(id: impl Into<Id>, label: impl Into<String>, help: impl Into<String>, control: Control) -> Row {
        Row { id: id.into(), label: label.into(), help: help.into(), words: "", icon: None, control }
    }
    pub fn words(mut self, w: &'static str) -> Row {
        self.words = w;
        self
    }
    pub fn icon(mut self, i: Icon) -> Row {
        self.icon = Some(i);
        self
    }
    /// Number of places the keyboard can go to.
    pub fn stops(&self, cx: &Cx) -> usize {
        match &self.control {
            Control::Plain => 0,
            Control::List { items, .. } => items.len() + 1,
            Control::Ask { .. } => 2,
            Control::Color { swatches, .. } => 1 + swatches.len(),
            Control::Buttons(b) => b.len(),
            Control::Custom(c) => c.stops(cx),
            _ => 1,
        }
    }
    fn matches(&self, page: &str, section: &str, words: &[&str]) -> bool {
        let hay = format!("{page} {section} {} {} {}", self.label, self.help, self.words).to_lowercase();
        words.iter().all(|w| hay.contains(w))
    }
}
pub struct Section {
    pub title: String,
    pub rows: Vec<Row>,
}
pub fn section(title: impl Into<String>, rows: Vec<Row>) -> Section {
    Section { title: title.into(), rows }
}

/// Sections holding only the rows that match every word of `query`.
pub fn search(query: &str, cx: &Cx) -> Vec<Section> {
    let q = query.to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    for p in crate::pages::PAGES {
        for s in (p.build)(cx) {
            let title = if s.title.is_empty() { p.title.to_string() } else { format!("{}  ·  {}", p.title, s.title) };
            let rows: Vec<Row> = s.rows.into_iter().filter(|r| r.matches(p.title, &s.title, &words)).collect();
            if !rows.is_empty() {
                out.push(Section { title, rows });
            }
        }
    }
    out
}

/// Wraps a change to the settings into the action that saves it.
pub fn edit(cx: &Cx, f: impl FnOnce(&mut Config)) -> Vec<Action> {
    let mut c = cx.config.clone();
    f(&mut c);
    if c == *cx.config { vec![] } else { vec![Action::SetConfig(Box::new(c))] }
}
pub fn toggle(on: bool, f: impl Fn(&mut Config, bool) + 'static) -> Control {
    Control::Toggle { on, set: Rc::new(move |v, cx| edit(cx, |c| f(c, v))) }
}
pub fn slider(v: f32, (min, max, step): (f32, f32, f32), show: fn(f32) -> String, f: impl Fn(&mut Config, f32) + 'static) -> Control {
    let v = if v.is_finite() { v.clamp(min, max) } else { min };
    Control::Slider { v, min, max, step, show, set: Rc::new(move |v, cx| edit(cx, |c| f(c, v))) }
}
/// One of an enum's values.
pub fn choice<T: Copy + PartialEq + 'static>(now: T, all: &'static [T], name: fn(T) -> &'static str, f: impl Fn(&mut Config, T) + 'static) -> Control {
    Control::Choice {
        at: all.iter().position(|x| *x == now),
        options: all.iter().map(|x| name(*x).to_string()).collect(),
        set: Rc::new(move |i, cx| all.get(i).map_or(vec![], |v| edit(cx, |c| f(c, *v)))),
    }
}
pub fn text(value: &str, hint: &str, f: impl Fn(&mut Config, &str) + 'static) -> Control {
    Control::Text { value: value.into(), hint: hint.into(), run: Rc::new(move |s, cx| Ok(edit(cx, |c| f(c, s.trim())))) }
}
/// A list kept in the settings; `add` refuses entries it does not understand.
pub fn list(items: Vec<String>, hint: &str, add: impl Fn(&mut Config, &str, &State) -> Result<(), &'static str> + 'static, remove: impl Fn(&mut Config, usize) + 'static) -> Control {
    Control::List {
        items,
        hint: hint.into(),
        add: Rc::new(move |s, cx| {
            let s = s.trim();
            if s.is_empty() {
                return Ok(vec![]);
            }
            let mut c = cx.config.clone();
            add(&mut c, s, cx.state)?;
            Ok(if c == *cx.config { vec![] } else { vec![Action::SetConfig(Box::new(c))] })
        }),
        remove: Rc::new(move |i, cx| edit(cx, |c| remove(c, i))),
    }
}
pub fn button(label: impl Into<String>, press: impl Fn(&Cx) -> Vec<Action> + 'static) -> PushButton {
    PushButton { label: label.into(), primary: false, press: Some(Rc::new(press)) }
}
pub fn act(label: impl Into<String>, a: Action) -> PushButton {
    button(label, move |_| vec![a.clone()])
}
impl PushButton {
    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }
    /// Greyed out when `on` is false.
    pub fn enabled(mut self, on: bool) -> Self {
        if !on {
            self.press = None;
        }
        self
    }
}

/// Removes entry `i` if there is one.
pub fn drop_at<T>(v: &mut Vec<T>, i: usize) {
    if i < v.len() {
        v.remove(i);
    }
}
