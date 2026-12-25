//! Rows that need more than a label and a control.
use crate::controls::{plain_pill, switch_shape, OPTION};
use crate::pages::{add, tab_name, theme_ids};
use crate::spec::*;
use crate::{Hit, Settings};
use toplark_gfx::*;
use toplark_model::*;
use toplark_widgets::{kind_name, starter, Tile};

const GAP: f32 = 12.;
const THEME: (usize, f32, f32) = (4, 86., 28.);
const TILE: (usize, f32, f32) = (3, 92., 38.);
const TAB_H: f32 = 38.;
const PHONE_H: f32 = 46.;

/// Tabs as listed: the ones in use in their order, then the rest.
pub fn tab_list(c: &Config) -> Vec<Tab> {
    let mut v: Vec<Tab> = vec![];
    for t in c.ledge.tabs.iter().chain(Tab::ALL) {
        if !v.contains(t) {
            v.push(*t);
        }
    }
    v
}
fn toggle_tab(cx: &Cx, i: usize) -> Vec<Action> {
    let Some(tab) = tab_list(cx.config).get(i).copied() else { return vec![] };
    edit(cx, |c| match c.ledge.tabs.iter().position(|t| *t == tab) {
        // A ledge without any tab could not be opened.
        Some(_) if c.ledge.tabs.len() == 1 => {}
        Some(p) => _ = c.ledge.tabs.remove(p),
        None => c.ledge.tabs.push(tab),
    })
}
/// Moves the tab listed at `from` to `to`, among those in use.
pub fn move_tab(cx: &Cx, from: usize, to: usize) -> Vec<Action> {
    edit(cx, |c| {
        let n = c.ledge.tabs.len();
        if from < n && n > 0 {
            let t = c.ledge.tabs.remove(from);
            c.ledge.tabs.insert(to.min(n - 1), t);
        }
    })
}

fn grid(r: Rect, (cols, h, foot): (usize, f32, f32), i: usize) -> Rect {
    let w = (r.w - GAP * (cols - 1) as f32) / cols as f32;
    rect(r.x + (i % cols) as f32 * (w + GAP), r.y + (i / cols) as f32 * (h + foot + GAP), w, h)
}
fn grid_height((cols, h, foot): (usize, f32, f32), n: usize) -> f32 {
    n.div_ceil(cols) as f32 * (h + foot + GAP) - GAP
}

impl Custom {
    pub fn height(self, _w: f32, cx: &Cx) -> f32 {
        match self {
            Custom::Themes => grid_height(THEME, theme_ids(cx.config).len()),
            Custom::Gallery => 26. + grid_height(TILE, WidgetKind::ALL.len()),
            Custom::LedgeTabs => 26. + Tab::ALL.len() as f32 * TAB_H,
            Custom::Progress => 78.,
            Custom::Phones => cx.state.deck.phones.len().max(1) as f32 * PHONE_H - 10.,
            Custom::PhoneCode => 150.,
            Custom::About => 64.,
        }
    }
    pub fn stops(self, cx: &Cx) -> usize {
        match self {
            Custom::Themes => theme_ids(cx.config).len(),
            Custom::Gallery => WidgetKind::ALL.len(),
            Custom::LedgeTabs => Tab::ALL.len(),
            Custom::Progress => Progress::ALL.len(),
            Custom::Phones => cx.state.deck.phones.len() * 2,
            Custom::PhoneCode => 1,
            Custom::About => 0,
        }
    }
    pub fn press(self, part: usize, cx: &Cx) -> Vec<Action> {
        match self {
            Custom::Themes => theme_ids(cx.config).get(part).map_or(vec![], |id| edit(cx, |c| c.theme = id.clone())),
            Custom::Gallery => WidgetKind::ALL.get(part).map(|k| add(*k)).into_iter().collect(),
            Custom::LedgeTabs => toggle_tab(cx, part),
            Custom::Progress => Progress::ALL.get(part).map_or(vec![], |p| edit(cx, |c| c.media.progress = *p)),
            Custom::Phones => cx.state.deck.phones.get(part / 2).map_or(vec![], |p| {
                vec![if part % 2 == 0 { Action::DeckAllow(p.id.clone(), p.allowed != Some(true)) } else { Action::DeckForget(p.id.clone()) }]
            }),
            Custom::PhoneCode => vec![Action::CopyText(cx.state.deck.url.clone())],
            Custom::About => vec![],
        }
    }
}

impl Settings {
    pub(crate) fn draw_custom(&mut self, c: &mut Canvas, r: Rect, k: Custom, id: Id, cx: &Cx) {
        let (t, accent) = (cx.theme, toplark_ui::accent(cx));
        let st = |s, col| TextStyle::new(s, col);
        match k {
            Custom::Themes => {
                for (i, name) in theme_ids(cx.config).iter().enumerate() {
                    let q = grid(r, THEME, i);
                    let theme = Theme::resolve(name, &cx.config.custom_themes);
                    let on = *name == cx.config.theme;
                    if self.visible(q) {
                        let img = self.preview(&theme, q, c.scale(), cx);
                        c.image_cover(&img, q, 6., 1.);
                        let hv = self.hover.value(&Hit::Part(id, i));
                        c.stroke_rrect(q.inset(if on { -2.5 } else { 0.5 }), if on { 8. } else { 6. }, if on { 2. } else { 1. }, if on { accent } else { t.border.mix(t.text_faint, hv) });
                        c.text_in(&theme.name, rect(q.x + 2., q.bottom() + 7., q.w - 4., 16.), &st(14., if on { t.text } else { t.text_dim }).label());
                    }
                    self.add(rect(q.x, q.y, q.w, q.h + THEME.2), Hit::Part(id, i));
                    self.ring_around(c, id, i, q.inset(-2.), 8., accent);
                }
            }
            Custom::Gallery => {
                c.text_in("On the desktop: drag to move, right-click for size, layout, look, lettering and colour.", rect(r.x, r.y - 2., r.w, 18.), &st(12., t.text_dim));
                let r = rect(r.x, r.y + 26., r.w, r.h - 26.);
                for (i, k) in WidgetKind::ALL.iter().enumerate() {
                    let q = grid(r, TILE, i);
                    if !self.visible(rect(q.x, q.y, q.w, q.h + TILE.2)) {
                        continue;
                    }
                    let hv = self.hover.value(&Hit::Part(id, i));
                    c.fill_rrect(q, 7., t.text.fade(lerp(0.04, 0.08, hv)));
                    c.stroke_rrect(q, 7., 1., t.text.fade(lerp(0.14, 0.4, hv)));
                    c.scoped(|c| {
                        c.clip_rrect(q, 7.);
                        self.tile(*k).draw(c, q, cx);
                    });
                    self.live.push(*k);
                    c.text_mid(kind_name(*k), rect(q.x + 4., q.bottom() + 5., q.w - 70., 24.), &st(12.5, t.text_dim.mix(t.text, hv)).medium());
                    plain_pill(c, rect(q.right() - 54., q.bottom() + 6., 54., 22.), "Add", t, false, hv);
                    self.add(rect(q.x, q.y, q.w, q.h + 30.), Hit::Part(id, i));
                    self.ring_around(c, id, i, q, 7., accent);
                }
            }
            Custom::LedgeTabs => {
                c.text_in("Drag to change the order.", rect(r.x, r.y - 2., r.w, 18.), &st(12., t.text_dim));
                for (i, tab) in tab_list(cx.config).into_iter().enumerate() {
                    let on = cx.config.ledge.tabs.contains(&tab);
                    let q = rect(r.x, r.y + 26. + i as f32 * TAB_H, r.w, TAB_H - 4.);
                    let held = self.moving == Some(tab);
                    c.fill_rrect(q, 5., t.text.fade(if held { 0.14 } else { 0.045 + 0.04 * self.hover.value(&Hit::Part(id, OPTION + i)) }));
                    if on {
                        c.icon(Icon::GripVertical, rect(q.x + 8., q.center().y - 7., 14., 14.), 1.8, t.text_faint);
                        self.add(q, Hit::Part(id, OPTION + i));
                    }
                    let (name, icon) = tab_name(tab);
                    let col = if on { t.text } else { t.text_dim };
                    c.icon(icon, rect(q.x + 32., q.center().y - 8., 16., 16.), 1.8, col);
                    c.text_mid(name, rect(q.x + 58., q.y, q.w - 130., q.h), &st(13., col).medium());
                    let s = rect(q.right() - 46., q.center().y - 10., 36., 20.);
                    let v = self.switch(Id("tab", tab as u64), on);
                    switch_shape(c, s, v, t, accent);
                    self.add(s.inset(-7.), Hit::Part(id, i));
                    self.ring_around(c, id, i, s, 10., accent);
                }
            }
            Custom::Progress => {
                for (i, p) in Progress::ALL.iter().enumerate() {
                    let q = grid(r, (4, r.h, 0.), i);
                    let on = cx.config.media.progress == *p;
                    c.fill_rrect(q, 6., t.text.fade(lerp(0.05, 0.09, self.hover.value(&Hit::Part(id, i)))));
                    if on {
                        c.stroke_rrect(q, 6., 2., accent);
                    }
                    toplark_ui::progress(c, rect(q.x + 16., q.y + 16., q.w - 32., 18.), 0.55, *p, 1., 1., 0., cx, accent);
                    c.text_mid(&format!("{p:?}"), rect(q.x, q.bottom() - 30., q.w, 20.), &st(12.5, if on { t.text } else { t.text_dim }).medium().center());
                    self.add(q, Hit::Part(id, i));
                    self.ring_around(c, id, i, q, 10., accent);
                }
            }
            Custom::Phones => {
                if cx.state.deck.phones.is_empty() {
                    c.text_mid("None yet. Start the remote and scan the code with your phone.", r, &st(12.5, t.text_dim));
                }
                for (i, p) in cx.state.deck.phones.iter().enumerate() {
                    let q = rect(r.x, r.y + i as f32 * PHONE_H, r.w, PHONE_H - 10.);
                    let (status, col) = match (p.allowed, p.connected) {
                        (None, _) => ("Wants to connect", t.warn),
                        (Some(true), true) => ("Allowed, connected now", t.good),
                        (Some(true), false) => ("Allowed", t.text_dim),
                        (Some(false), _) => ("Blocked", t.bad),
                    };
                    c.icon(Icon::Smartphone, rect(q.x, q.center().y - 9., 18., 18.), 1.8, t.text_dim);
                    c.text_in(if p.name.is_empty() { "Phone" } else { &p.name }, rect(q.x + 32., q.y, q.w - 210., 18.), &st(13.5, t.text).medium());
                    c.text_in(status, rect(q.x + 32., q.y + 18., q.w - 210., 16.), &st(12., col));
                    let b = rect(q.right() - 168., q.y + 3., 80., 30.);
                    self.push_button(c, b, if p.allowed == Some(true) { "Block" } else { "Allow" }, p.allowed.is_none(), true, id, i * 2, cx);
                    self.push_button(c, b.offset(88., 0.), "Forget", false, true, id, i * 2 + 1, cx);
                }
            }
            Custom::PhoneCode => {
                let d = &cx.state.deck;
                let q = rect(r.x, r.y, 150., 150.);
                c.fill_rrect(q, 4., Color::WHITE);
                if d.qr_size > 0 && d.qr.len() >= d.qr_size * d.qr_size {
                    let s = (q.w - 20.) / d.qr_size as f32;
                    // One shape, so that neighbouring modules leave no hairlines.
                    let mut b = PathBuilder::new();
                    for (i, _) in d.qr.iter().take(d.qr_size * d.qr_size).enumerate().filter(|m| *m.1) {
                        let (x, y) = (q.x + 10. + (i % d.qr_size) as f32 * s, q.y + 10. + (i / d.qr_size) as f32 * s);
                        b.move_to(x, y).line_to(x + s, y).line_to(x + s, y + s).line_to(x, y + s).close();
                    }
                    c.fill_path(&b.build(), Color::BLACK);
                }
                let x = q.right() + 20.;
                let w = r.right() - x;
                c.text_in("Scan this with your phone's camera", rect(x, r.y + 22., w, 20.), &st(14., t.text).semibold());
                c.text_in("Or type the address into its browser:", rect(x, r.y + 46., w, 18.), &st(12.5, t.text_dim));
                c.text_in(&d.url, rect(x, r.y + 66., w, 18.), &st(12.5, t.text).mono());
                self.push_button(c, rect(x, r.y + 96., 124., 30.), "Copy address", false, true, id, 0, cx);
            }
            Custom::About => {
                let q = rect(r.x, r.y, 64., 64.);
                toplark_ui::app_mark(c, q);
                c.text_in(APP_NAME, rect(q.right() + 18., r.y + 1., 300., 34.), &st(28., t.text).display());
                let v = format!("Version {}, free and open source under the MIT licence", env!("CARGO_PKG_VERSION"));
                c.text_in(&v, rect(q.right() + 18., r.y + 41., r.w - 90., 18.), &st(12.5, t.text_dim));
            }
        }
    }

    pub(crate) fn tile(&mut self, k: WidgetKind) -> &mut Tile {
        let i = self.tiles.iter().position(|t| t.config().kind == k).unwrap_or_else(|| {
            let mut t = Tile::new(starter(k));
            t.radius = 7.;
            self.tiles.push(t);
            self.tiles.len() - 1
        });
        &mut self.tiles[i]
    }

    /// A small ledge over a small desktop. Kept, because the glass ones are costly to draw.
    fn preview(&mut self, theme: &Theme, r: Rect, scale: f32, cx: &Cx) -> Image {
        let px = (r.w * scale).round() as u32;
        if let Some(p) = self.previews.iter().find(|p| p.1 == px && p.0 == *theme) {
            return p.2.clone();
        }
        // Editing colours makes a new entry per change.
        if self.previews.len() > 40 {
            self.previews.clear();
        }
        let img = render_preview(theme, r.w, r.h, scale, cx);
        self.previews.push((theme.clone(), px, img.clone()));
        img
    }
}

fn render_preview(theme: &Theme, w: f32, h: f32, scale: f32, cx: &Cx) -> Image {
    let mut c = Canvas::new(w, h, scale);
    c.set_soft(cx.config.finish == Finish::Soft);
    let all = c.bounds();
    c.image_rect(&demo::wallpaper(w, h, scale), all, 1.);
    let bd = Backdrop { image: blur_image(&c.to_image(), 3), size: Size::new(w, h) };
    let cx = Cx { state: cx.state, config: cx.config, theme, backdrop: theme.glass.is_some().then_some(&bd), backdrop_origin: pt(0., 0.), monitor: Size::new(w, h) };
    // A page out of the theme: a heading, its rule, a line of words and a level.
    let b = rect(w * 0.12, h * 0.16, w * 0.62, h + 8.);
    let page = Path::rrect(b, if c.soft() { 12. } else { 6. });
    toplark_ui::paint_surface(&mut c, &page, &cx);
    c.text("Aa", b.x + 11., b.y + 4., &TextStyle::new(25., theme.text).display());
    c.text("Aa", b.x + 50., b.y + 13., &TextStyle::new(14., theme.text_dim).label());
    if !c.soft() {
        c.fill_rect(rect(b.x + 11., b.y + 39., b.w - 22., 1.), theme.text.fade(0.2));
        c.fill_rect(rect(b.x + 11., b.y + 38.5, 16., 2.), theme.accent);
    }
    c.bar(rect(b.x + 11., b.y + 48., b.w - 22., 6.), 0.6, theme.text.fade(0.18), theme.accent);
    c.to_image()
}
