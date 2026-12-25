use super::shelf::{file_icon, file_name};
use super::*;
use chrono::Local;
use toplark_ui::fmt::ago;
use toplark_ui::FieldResult;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Filter {
    All,
    Text,
    Links,
    Images,
    Files,
    Pinned,
    Snippets,
}
const FILTERS: [(Filter, &str); 7] = [
    (Filter::All, "All"),
    (Filter::Text, "Text"),
    (Filter::Links, "Links"),
    (Filter::Images, "Images"),
    (Filter::Files, "Files"),
    (Filter::Pinned, "Pinned"),
    (Filter::Snippets, "Snippets"),
];

pub struct Clipboard {
    filter: Filter,
    search: Input,
    searching: bool,
    scroll: Scroll,
    /// Card chosen with the arrow keys.
    cursor: Option<usize>,
    /// Card that was just copied, and for how much longer it says so.
    copied: Option<(Id, f32)>,
    /// New snippet being written: name and text.
    draft: Option<(Input, Input)>,
}
impl Default for Clipboard {
    fn default() -> Self {
        Clipboard {
            filter: Filter::All,
            search: Input::new("Search what you copied"),
            searching: false,
            scroll: Scroll::default(),
            cursor: None,
            copied: None,
            draft: None,
        }
    }
}

const CW: f32 = 164.;
const CH: f32 = 128.;
const STEP: f32 = CW + 8.;

enum Card<'a> {
    Clip(&'a Clip),
    Snippet(&'a Snippet),
    NewSnippet,
}

fn matches(c: &Clip, q: &str) -> bool {
    let has = |s: &str| s.to_lowercase().contains(q);
    q.is_empty()
        || has(&c.source)
        || match &c.data {
            ClipData::Text(s) | ClipData::Link(s) => has(s),
            ClipData::Files(f) => f.iter().any(|p| has(&file_name(p))),
            ClipData::Image { .. } => "image picture".contains(q),
        }
}
/// A copied colour value such as `#ff9d6b`.
fn swatch(s: &str) -> Option<Color> {
    let s = s.trim();
    (s.starts_with('#') && matches!(s.len(), 4 | 7 | 9)).then(|| Color::parse(s)).flatten()
}
/// Fills in {date}, {time} and {clipboard}.
fn expand(s: &str, cx: &Cx) -> String {
    let now = Local::now();
    let clip = cx.state.clips.iter().find_map(|c| match &c.data {
        ClipData::Text(t) | ClipData::Link(t) => Some(t.as_str()),
        _ => None,
    });
    s.replace("{date}", &now.format("%Y-%m-%d").to_string())
        .replace("{time}", &crate::banner::clock(now, cx.config))
        .replace("{clipboard}", clip.unwrap_or(""))
}

impl Clipboard {
    fn cards<'a>(&self, s: &'a State) -> Vec<Card<'a>> {
        let q = self.search.field.text.trim().to_lowercase();
        if self.filter == Filter::Snippets {
            let hit = |x: &&Snippet| q.is_empty() || x.name.to_lowercase().contains(&q) || x.text.to_lowercase().contains(&q);
            return s.snippets.iter().filter(hit).map(Card::Snippet).chain([Card::NewSnippet]).collect();
        }
        s.clips
            .iter()
            .filter(|c| match self.filter {
                Filter::Text => matches!(c.data, ClipData::Text(_)),
                Filter::Links => matches!(c.data, ClipData::Link(_)),
                Filter::Images => matches!(c.data, ClipData::Image { .. }),
                Filter::Files => matches!(c.data, ClipData::Files(_)),
                Filter::Pinned => c.pinned,
                _ => true,
            })
            .filter(|c| matches(c, &q))
            .map(Card::Clip)
            .collect()
    }
    fn save_draft(&mut self, out: &mut Out) {
        if let Some((n, t)) = &mut self.draft {
            if let Some(text) = t.take() {
                let name = n.take().unwrap_or_else(|| text.chars().take(18).collect());
                out.push(Action::AddSnippet(name, text));
            }
        }
        self.draft = None;
    }
    /// Copies the card the keyboard points at; `paste` also types it into the window in front.
    fn choose(&mut self, i: usize, paste: bool, plain: bool, cx: &Cx, out: &mut Out) {
        match self.cards(cx.state).get(i) {
            Some(Card::Clip(c)) => {
                self.copied = Some((Id("clip", c.id), 1.2));
                out.push(Action::UseClip { id: c.id, paste, plain });
            }
            Some(Card::Snippet(s)) => {
                self.copied = Some((Id("snip", s.id), 1.2));
                out.push(Action::CopyText(expand(&s.text, cx)));
            }
            _ => {}
        }
    }
}

impl TabView for Clipboard {
    fn height(&self, _cx: &Cx) -> f32 {
        TOP + 36. + CH + FOOT - 2.
    }
    fn shown(&mut self, keys: bool, _cx: &Cx) {
        self.scroll.reset();
        self.cursor = keys.then_some(0);
        self.searching = keys;
        self.search.field.focused = keys;
        self.search.field.clear();
        self.draft = None;
        self.filter = Filter::All;
    }
    fn update(&mut self, dt: f32, _cx: &Cx) -> Redraw {
        let mut r = if self.scroll.step(dt) { Redraw::Now } else { Redraw::In(std::time::Duration::from_secs(30)) };
        if let Some(c) = &mut self.copied {
            c.1 -= dt;
            r = Redraw::Now;
            if c.1 <= 0. {
                self.copied = None;
            }
        }
        r
    }
    fn wheel(&mut self, p: Point, d: f32) -> bool {
        p.y > TOP + 32. && self.scroll.wheel(d * 1.6)
    }
    fn typing(&self) -> bool {
        self.search.field.focused || self.draft.as_ref().is_some_and(|d| d.0.field.focused || d.1.field.focused)
    }
    fn blur(&mut self) {
        self.search.field.focused = false;
        self.cursor = None;
        if self.search.field.text.is_empty() {
            self.searching = false;
        }
        if let Some(d) = &mut self.draft {
            d.0.field.focused = false;
            d.1.field.focused = false;
        }
    }
    fn click(&mut self, id: Id, p: Point, cx: &Cx, out: &mut Out) {
        match id.0 {
            "filter" => {
                if let Some(f) = FILTERS.get(id.1 as usize) {
                    self.filter = f.0;
                    self.scroll.reset();
                    self.draft = None;
                }
            }
            "search-open" => {
                self.searching = true;
                self.search.field.focus();
            }
            "search" => self.search.click(p),
            "search-close" => {
                self.search.field.clear();
                self.search.field.focused = false;
                self.searching = false;
            }
            "clip" | "snip" => {
                let at = self.cards(cx.state).iter().position(|c| match c {
                    Card::Clip(c) => id == Id("clip", c.id),
                    Card::Snippet(s) => id == Id("snip", s.id),
                    Card::NewSnippet => false,
                });
                if let Some(i) = at {
                    self.choose(i, false, false, cx, out);
                }
            }
            "new" => {
                let mut name = Input::new("Name");
                name.field.focus();
                self.draft = Some((name, Input::new("Text to keep")));
            }
            "draft-name" | "draft-text" => {
                if let Some((n, t)) = &mut self.draft {
                    let first = id.0 == "draft-name";
                    n.field.focused = false;
                    t.field.focused = false;
                    if first { n.click(p) } else { t.click(p) }
                }
            }
            "draft-ok" => self.save_draft(out),
            _ => {}
        }
    }
    fn key(&mut self, e: &Event, cx: &Cx, out: &mut Out) -> bool {
        if let Some((n, t)) = &mut self.draft {
            if matches!(e, Event::Key(Key::Tab, _)) || (n.field.focused && matches!(e, Event::Key(Key::Enter, _))) {
                let to_text = n.field.focused;
                n.field.focused = !to_text;
                t.field.focused = to_text;
                return true;
            }
            let f = if n.field.focused { n } else { t };
            match f.key(e, out) {
                Some(FieldResult::Submit) => self.save_draft(out),
                Some(FieldResult::Cancel) => self.draft = None,
                r => return r.is_some(),
            }
            return true;
        }
        if !self.search.field.focused {
            return false;
        }
        let count = self.cards(cx.state).len();
        let at = self.cursor.unwrap_or(0);
        let step = match e {
            Event::Key(Key::Down | Key::Right, _) if self.search.field.text.is_empty() || matches!(e, Event::Key(Key::Down, _)) => 1,
            Event::Key(Key::Up | Key::Left, _) if self.search.field.text.is_empty() || matches!(e, Event::Key(Key::Up, _)) => -1,
            Event::Key(Key::Enter, m) => {
                self.choose(at, true, m.shift, cx, out);
                return true;
            }
            _ => 0,
        };
        if step != 0 {
            let i = (at as i64 + step).clamp(0, count.max(1) as i64 - 1) as usize;
            self.cursor = Some(i);
            self.scroll.reveal(i as f32 * STEP, i as f32 * STEP + CW, R - L);
            return true;
        }
        match self.search.key(e, out) {
            Some(FieldResult::Cancel) if !self.search.field.text.is_empty() => self.search.field.clear(),
            // Escape in an empty box closes the ledge.
            Some(FieldResult::Cancel) => return false,
            Some(FieldResult::Changed) => {
                self.scroll.reset();
                self.cursor = Some(0);
            }
            r => return r.is_some(),
        }
        true
    }
    fn draw(&mut self, ui: &mut Ui, _h: f32) {
        let s = ui.cx.state;
        if self.searching {
            self.search.draw(ui, Id("search", 0), rect(L, TOP - 4., R - L - 34., 28.), Some(Icon::Search));
            ui.close_x(Id("search-close", 0), pt(R - 13., TOP + 10.), 1., "Close search", What::Msg);
        } else {
            // Words on a rule; the chosen one is underlined.
            ui.c.fill_rect(rect(L, TOP + 25., R - L, 1.), ui.t.text.fade(0.16));
            let mut x = L;
            for (i, (f, name)) in FILTERS.iter().enumerate() {
                let on = *f == self.filter;
                let st = ui.st(13.).medium();
                let w = measure(name, &st);
                let g = ui.hot(Id("filter", i as u64), rect(x - 7., TOP - 4., w + 14., 29.), What::Msg);
                ui.c.text_mid(name, rect(x, TOP - 2., w + 2., 24.), &st.color(ui.t.text_dim.mix(ui.t.text, if on { 1. } else { g })));
                let k = if on { 1. } else { g * 0.5 };
                ui.c.fill_rect(rect(x, TOP + 24.5, w * k, 2.), if on { ui.accent } else { ui.t.text_dim });
                x += w + 18.;
            }
            ui.icon_btn(Id("search-open", 0), rect(R - 58., TOP - 4., 27., 27.), Icon::Search, 15., "Search", What::Msg);
            ui.icon_btn(Id("clear", 0), rect(R - 27., TOP - 4., 27., 27.), Icon::Trash, 15., "Clear unpinned", What::Act(Action::ClearClips));
        }
        let cards = self.cards(s);
        let view = rect(L, TOP + 36., R - L, CH + 1.);
        if cards.is_empty() {
            let (a, b) = if !ui.cx.config.clipboard.enabled {
                ("Clipboard history is off", "Turn it on in Settings to keep what you copy.")
            } else if s.clips.is_empty() {
                ("Nothing copied yet", "Text, links, pictures and files you copy line up here.")
            } else {
                ("Nothing here", "No copied item fits this filter.")
            };
            return ui.empty(view, Icon::Clipboard, a, b);
        }
        let draft = self.draft.is_some();
        let n = cards.len() as f32 + if draft { 1. } else { 0. };
        ui.scrolled_x(view, &self.scroll, n * STEP - 8., |ui, x| {
            for (i, c) in cards.iter().enumerate() {
                let r = rect(x + i as f32 * STEP, view.y, CW, CH);
                if r.right() < view.x || r.x > view.right() {
                    continue;
                }
                let chosen = self.cursor == Some(i) && self.search.field.focused;
                match c {
                    Card::Clip(c) => clip_card(ui, c, r, chosen, self.copied),
                    Card::Snippet(s) => snippet_card(ui, s, r, chosen, self.copied),
                    Card::NewSnippet => match &self.draft {
                        Some((name, text)) => {
                            let r = rect(r.x, r.y, CW * 2. + 8., CH);
                            plate(ui, r, 0.);
                            ui.c.text_mid("New snippet", rect(r.x + 12., r.y + 5., 150., 20.), &ui.st(14.).label());
                            name.draw(ui, Id("draft-name", 0), rect(r.x + 10., r.y + 28., r.w - 20., 28.), None);
                            text.draw(ui, Id("draft-text", 0), rect(r.x + 10., r.y + 60., r.w - 20., 28.), None);
                            ui.pill(Id("draft-ok", 0), rect(r.right() - 72., r.y + 95., 62., 25.), "Save", true, What::Msg);
                            ui.c.text_mid("{date} {time} {clipboard}", rect(r.x + 12., r.y + 95., 190., 25.), &ui.dim(10.5).mono());
                        }
                        None => {
                            let g = ui.hot(Id("new", 0), r, What::Msg);
                            ui.c.fill_rrect(r, RAD, ui.t.card.fade(g));
                            ui.c.stroke_dashed(&Path::rrect(r.inset(0.8), RAD), 1.2, Some((4., 5.)), ui.t.text_faint);
                            ui.c.icon(Icon::Plus, rect(r.x + 12., r.y + 12., 18., 18.), 2., ui.t.text_dim);
                            ui.c.text_mid("New snippet", rect(r.x + 12., r.bottom() - 30., CW, 20.), &ui.dim(14.5).label());
                        }
                    },
                }
            }
        });
    }
}

/// The card and its foot: what kind of thing it is in its colour, a note at the right. Returns
/// the area above the foot.
#[allow(clippy::too_many_arguments)]
fn shell(ui: &mut Ui, r: Rect, g: f32, chosen: bool, col: Color, icon: Icon, name: &str, note: &str) -> Rect {
    let t = ui.t;
    plate(ui, r, g);
    let y = r.bottom() - FOOT_H;
    let ink = if t.light { col.mix(Color::BLACK, 0.35) } else { col.mix(Color::WHITE, 0.15) };
    ui.c.fill_rect(rect(r.x + 11., y, r.w - 22., 1.), t.text.fade(0.13));
    ui.c.icon(icon, rect(r.x + 11., y + 6.5, 12., 12.), 2., ink);
    let st = TextStyle::new(13., ink).label();
    let w = measure(name, &st).min(r.w - 60.);
    ui.c.text_mid(name, rect(r.x + 28., y + 1., w + 1., 23.), &st);
    let x = r.x + 36. + w;
    ui.c.text_mid(note, rect(x, y + 1., r.right() - 11. - x, 23.), &ui.dim(11.).right());
    if chosen {
        ui.c.stroke_rrect(r, RAD, 2., ui.accent);
    }
    rect(r.x, r.y, r.w, r.h - FOOT_H)
}
const FOOT_H: f32 = 27.;
fn tick(ui: &mut Ui, r: Rect, id: Id, copied: Option<(Id, f32)>) {
    if let Some((_, left)) = copied.filter(|c| c.0 == id) {
        let k = (left * 4.).min(1.);
        ui.c.fill_rrect(r, RAD, ui.accent.fade(0.96 * k));
        let ink = on(ui.accent).fade(k);
        ui.c.icon(Icon::Check, rect(r.x + 12., r.y + 12., 24., 24.), 2.2, ink);
        ui.c.text_mid("Copied", rect(r.x + 12., r.bottom() - 34., r.w, 24.), &TextStyle::new(20., ink).label());
    }
}

fn clip_card(ui: &mut Ui, c: &Clip, r: Rect, chosen: bool, copied: Option<(Id, f32)>) {
    let t = ui.t;
    let id = Id("clip", c.id);
    let mut g = ui.hot(id, r, What::Msg);
    for n in ["pin", "paste", "del"] {
        g = g.max(ui.touch.glow(Id(n, c.id)));
    }
    let (col, icon, name) = match &c.data {
        ClipData::Text(s) if swatch(s).is_some() => (0xe08aa8, Icon::Pipette, "Colour"),
        ClipData::Text(_) => (0xb8ad9c, Icon::Type, "Text"),
        ClipData::Link(_) => (0x7fb0c9, Icon::Link, "Link"),
        ClipData::Image { .. } => (0x9cb384, Icon::Image, "Image"),
        ClipData::Files(f) if f.len() > 1 => (0xe0b25c, Icon::Files, "Files"),
        ClipData::Files(_) => (0xe0b25c, Icon::File, "File"),
    };
    let when = ago((Local::now() - c.time).num_seconds());
    let note = if c.source.is_empty() { when } else { format!("{}, {when}", c.source) };
    let b = shell(ui, r, g, chosen, Color::hex(col), icon, name, &note);
    let inner = rect(b.x + 11., b.y + 10., b.w - 22., b.h - 14.);
    match &c.data {
        ClipData::Text(s) => match swatch(s) {
            Some(k) => {
                ui.c.fill_rrect(b, Radii(RAD, RAD, 0., 0.), k);
                ui.c.text_mid(s.trim(), rect(inner.x, b.bottom() - 30., inner.w, 24.), &TextStyle::new(17., on(k)).display());
            }
            // Only what fits is shaped, however long the copy is.
            None => {
                let head: String = s.trim().chars().take(260).collect();
                ui.c.text_in(&head, inner, &ui.st(12.5).leading(1.35).lines(5));
            }
        },
        ClipData::Link(s) => {
            let u = s.split("://").last().unwrap_or(s);
            let (host, path) = u.split_once('/').unwrap_or((u, ""));
            ui.c.text_mid(host.trim_start_matches("www."), rect(inner.x, inner.y, inner.w, 20.), &ui.st(16.).display());
            let path: String = path.chars().take(160).collect();
            ui.c.text_in(&format!("/{path}"), rect(inner.x, inner.y + 21., inner.w, 60.), &ui.dim(12.).lines(3));
        }
        ClipData::Image { thumb, w, h } => {
            ui.c.image_cover(thumb, rect(b.x + 1., b.y + 1., b.w - 2., b.h - 1.), Radii(RAD - 1., RAD - 1., 0., 0.), 1.);
            let size = format!("{w} by {h}");
            let st = TextStyle::new(11., Color::WHITE).medium().center();
            let q = rect(b.x + 8., b.bottom() - 25., measure(&size, &st) + 12., 18.);
            ui.c.fill_rrect(q, 3., Color::black(0.6));
            ui.c.text_mid(&size, q, &st);
        }
        ClipData::Files(f) => {
            for (i, p) in f.iter().take(3).enumerate().rev() {
                let n = file_name(p);
                // No dot in the name: most likely a folder.
                file_icon(ui.c, rect(inner.x + i as f32 * 20., inner.y, 36., 36.), &n, !n.contains('.'));
            }
            let st = ui.st(13.).medium();
            let first = f.first().map(|p| file_name(p)).unwrap_or_default();
            if f.len() > 1 {
                ui.c.text_mid(&format!("{} files", f.len()), rect(inner.x, inner.y + 41., inner.w, 18.), &st);
                ui.c.text_mid(&middle(&first, &ui.dim(12.), inner.w), rect(inner.x, inner.y + 58., inner.w, 16.), &ui.dim(12.));
            } else {
                ui.c.text_in(&first, rect(inner.x, inner.y + 42., inner.w, 36.), &st.lines(2).leading(1.25));
            }
        }
    }
    if c.pinned {
        // A pinned card has its corner folded over.
        let p = PathBuilder::new().move_to(r.right() - 20., r.y).line_to(r.right() - RAD, r.y).quad_to(r.right(), r.y, r.right(), r.y + RAD).line_to(r.right(), r.y + 20.).close().build();
        ui.c.fill_path(&p, ui.accent);
    }
    if g > 0.02 {
        // The tools take the foot's place.
        let bar = rect(b.x + 1., b.bottom(), b.w - 2., FOOT_H - 1.);
        let solid = if t.light { Color::hex(0xefe9dd) } else { Color::hex(0x2c2823) };
        ui.c.fill_rrect(bar, Radii(0., 0., RAD - 1., RAD - 1.), solid.fade(g));
        let w = bar.w / 3.;
        let tools: [(&'static str, Icon, &'static str, Action); 3] = [
            ("paste", Icon::ClipboardPaste, "Paste now", Action::UseClip { id: c.id, paste: true, plain: false }),
            ("pin", if c.pinned { Icon::PinOff } else { Icon::Pin }, if c.pinned { "Unpin" } else { "Pin" }, Action::PinClip(c.id, !c.pinned)),
            ("del", Icon::Trash, "Delete", Action::DeleteClip(c.id)),
        ];
        for (i, (n, icon, tip, a)) in tools.into_iter().enumerate() {
            let q = rect(bar.x + i as f32 * w, bar.y, w, bar.h);
            let k = ui.hot_tip(Id(n, c.id), q, What::Act(a), tip);
            ui.c.icon(icon, q.centered(14., 14.), 2., t.text_dim.mix(if n == "del" { t.bad } else { t.text }, k).fade(g));
        }
    }
    tick(ui, r, id, copied);
}

fn snippet_card(ui: &mut Ui, s: &Snippet, r: Rect, chosen: bool, copied: Option<(Id, f32)>) {
    let id = Id("snip", s.id);
    let del = Id("snip-del", s.id);
    let g = ui.hot(id, r, What::Msg).max(ui.touch.glow(del));
    let b = shell(ui, r, g, chosen, Color::hex(0xc79a7b), Icon::Bookmark, &s.name, "");
    let text: String = s.text.chars().take(260).collect();
    ui.c.text_in(&text, rect(b.x + 11., b.y + 10., b.w - 22., b.h - 14.), &ui.st(12.5).leading(1.35).lines(5));
    ui.close_x(del, pt(r.right() - 14., r.y + 14.), g, "Delete", What::Act(Action::DeleteSnippet(s.id)));
    tick(ui, r, id, copied);
}
