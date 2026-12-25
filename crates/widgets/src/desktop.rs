use crate::{corners_name, face_name, has_styles, layouts, look_name, looks, step, style_name, Tile};
use toplark_gfx::*;
use toplark_model::*;

/// Transparent space around the card for its shadow, in screen pixels.
const MARGIN: f32 = 12.;
pub(crate) const SCALES: std::ops::RangeInclusive<f32> = 0.6..=2.5;

const COLORS: &[(&str, &str)] = &[
    ("White", "#ffffff"),
    ("Black", "#101012"),
    ("Red", "#ff4d4d"),
    ("Orange", "#ff9d5c"),
    ("Yellow", "#ffd84d"),
    ("Green", "#5fe08a"),
    ("Blue", "#5bb8ff"),
    ("Purple", "#b79bff"),
    ("Pink", "#ff8ad4"),
];

/// Margin around free-standing content that was given a card.
const INSET: f32 = 10.;

/// A widget in its own desktop window: card, drag, right-click menu.
pub struct DesktopWidget {
    tile: Tile,
    scale: Spring,
    /// Where the left button went down on a part that does nothing else.
    grab: Option<Point>,
    placed: bool,
}

impl DesktopWidget {
    pub fn new(cfg: WidgetConfig) -> Self {
        let scale = Spring::new(clamp_scale(cfg.scale), SpringCfg::SNAPPY);
        let mut tile = Tile::new(cfg);
        tile.on_wallpaper = tile.bare();
        DesktopWidget { tile, scale, grab: None, placed: false }
    }
    pub fn set_config(&mut self, cfg: WidgetConfig) {
        self.scale.to(clamp_scale(cfg.scale));
        if !self.placed {
            self.scale.jump(self.scale.target);
        }
        self.tile.set_config(cfg);
        self.tile.on_wallpaper = self.tile.bare();
    }
    pub fn id(&self) -> u64 {
        self.tile.cfg.id
    }
    /// The card in tile coordinates.
    fn card(&self, cx: &Cx) -> Rect {
        let s = self.tile.natural_size(cx);
        // What usually stands free gets a margin once it is given a card, or a line around it.
        let boxed = looks::stands_alone(self.tile.cfg.kind) && !matches!(self.tile.cfg.look, Look::Auto | Look::Bare);
        let m = if boxed { 2. * INSET } else { 0. };
        rect(0., 0., s.w + m, s.h + m)
    }
    /// Where the content goes inside the card.
    fn inner(&self, card: Rect) -> Rect {
        let boxed = looks::stands_alone(self.tile.cfg.kind) && !matches!(self.tile.cfg.look, Look::Auto | Look::Bare);
        if boxed { card.inset(INSET) } else { card }
    }
    fn local(&self, p: Point) -> Point {
        pt((p.x - MARGIN) / self.scale.value, (p.y - MARGIN) / self.scale.value)
    }
    /// The whole config with this widget changed, or nothing if it is gone.
    fn edit(&self, cx: &Cx, f: impl FnOnce(&mut WidgetConfig)) -> Option<Action> {
        let mut c = cx.config.clone();
        f(c.widgets.iter_mut().find(|w| w.id == self.tile.cfg.id)?);
        Some(Action::SetConfig(Box::new(c)))
    }

    fn menu(&self, p: Point, cx: &Cx) -> Action {
        let cfg = cx.config.widgets.iter().find(|w| w.id == self.tile.cfg.id).unwrap_or(&self.tile.cfg);
        let anchor = rect(p.x, p.y, 1., 1.);
        let item = |label: &str, a: Option<Action>, on: bool| {
            let mut m = MenuItem::new(label, Action::CloseMenu).checked(on);
            m.action = a;
            m
        };
        let sizes = [("Small", 0.8), ("Medium", 1.), ("Large", 1.4), ("Extra large", 2.)];
        let mut items: Vec<MenuItem> = sizes.iter().map(|(n, s)| item(n, self.edit(cx, |w| w.scale = *s), (cfg.scale - s).abs() < 0.02)).collect();
        let mut colour = vec![item("From the theme", self.edit(cx, |w| w.color = None), cfg.color.is_none())];
        colour.extend(COLORS.iter().map(|(n, h)| item(n, self.edit(cx, |w| w.color = Some(h.to_string())), cfg.color.as_deref() == Some(h))));
        let sub = |items| Action::ShowMenu { items, anchor };
        items.push(MenuItem::new("Colour", sub(colour)).icon(Icon::Palette).divider());
        if has_styles(cfg.kind) {
            let styles = DayClockStyle::ALL.iter().map(|s| item(style_name(*s), self.edit(cx, |w| w.style = *s), cfg.style == *s)).collect();
            items.push(MenuItem::new("Style", sub(styles)).icon(Icon::Type));
        }
        let names = layouts(cfg.kind);
        if names.len() > 1 {
            let v = names.iter().enumerate().map(|(i, n)| item(n, self.edit(cx, |w| w.layout = i as u8), cfg.layout as usize == i)).collect();
            items.push(MenuItem::new("Layout", sub(v)).icon(Icon::LayoutGrid));
        }
        let v = Look::ALL.iter().map(|l| item(look_name(*l), self.edit(cx, |w| w.look = *l), cfg.look == *l)).collect();
        items.push(MenuItem::new("Look", sub(v)).icon(Icon::Image));
        let v = Face::ALL.iter().map(|f| item(face_name(*f), self.edit(cx, |w| w.face = *f), cfg.face == *f)).collect();
        items.push(MenuItem::new("Lettering", sub(v)).icon(Icon::Type));
        if crate::has_corners(cfg) {
            let v = Corners::ALL.iter().map(|k| item(corners_name(*k), self.edit(cx, |w| w.corners = *k), cfg.corners == *k)).collect();
            items.push(MenuItem::new("Corners", sub(v)).icon(Icon::Square));
        }
        if crate::has_card(cfg) {
            let v = [1., 0.85, 0.65, 0.45].iter().map(|o| item(&format!("{:.0}%", o * 100.), self.edit(cx, |w| w.opacity = *o), (cfg.opacity - o).abs() < 0.03)).collect();
            items.push(MenuItem::new("How solid", sub(v)).icon(Icon::SlidersHorizontal));
        }
        let mut c = cx.config.clone();
        c.widgets_locked = !c.widgets_locked;
        items.push(MenuItem::new("Lock all widgets", Action::SetConfig(Box::new(c))).icon(Icon::Lock).checked(cx.config.widgets_locked).divider());
        items.push(MenuItem::new("Edit widgets", Action::OpenSettings(Some("widgets".into()))).icon(Icon::Settings));
        items.push(MenuItem::new("Remove widget", Action::RemoveWidget(self.tile.cfg.id)).icon(Icon::Trash).divider().danger());
        Action::ShowMenu { items, anchor }
    }
}
fn clamp_scale(s: f32) -> f32 {
    if s.is_finite() { s.clamp(*SCALES.start(), *SCALES.end()) } else { 1. }
}

impl Scene for DesktopWidget {
    fn window(&self, cx: &Cx) -> Size {
        let c = self.card(cx);
        let k = self.scale.value;
        Size::new((c.w * k + 2. * MARGIN).ceil(), (c.h * k + 2. * MARGIN).ceil())
    }
    fn hit(&self, p: Point, cx: &Cx) -> bool {
        self.card(cx).contains(self.local(p))
    }
    fn event(&mut self, e: &Event, cx: &Cx) -> Vec<Action> {
        let card = self.card(cx);
        let inner = |p: &Point| self.local(*p);
        let local = match e {
            Event::Move(p) => Event::Move(inner(p)),
            Event::Down(p, b) => Event::Down(inner(p), *b),
            Event::Up(p, b) => Event::Up(inner(p), *b),
            Event::DoubleClick(p) => Event::DoubleClick(inner(p)),
            Event::Wheel(p, d) => Event::Wheel(inner(p), *d),
            e => e.clone(),
        };
        match (e, &local) {
            (Event::Down(p, Button::Right), _) => return vec![self.menu(*p, cx)],
            (Event::Down(p, Button::Left), Event::Down(q, _)) => {
                self.grab = (!cx.config.widgets_locked && !self.tile.interactive(*q)).then_some(*p);
            }
            (Event::Move(p), _) => {
                if self.grab.is_some_and(|g| (g.x - p.x).hypot(g.y - p.y) > 4.) {
                    self.grab = None;
                    return vec![Action::DragWidget(self.tile.cfg.id)];
                }
            }
            (Event::Up(..) | Event::Leave | Event::Blur, _) => self.grab = None,
            _ => {}
        }
        let mut out = self.tile.event(&local, self.inner(card), cx);
        // Typing here has nothing to do with the ledge staying open.
        out.retain(|a| !matches!(a, Action::HoldLedge(_)));
        out
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        self.placed = true;
        let moving = step(&mut self.scale, dt, cx.config.motion);
        let r = self.tile.update(dt, cx);
        if moving { Redraw::Now } else { r }
    }
    fn draw(&mut self, c: &mut Canvas, cx: &Cx) {
        let card = self.card(cx);
        let own = looks::theme(&self.tile.cfg, cx);
        let cx = &Cx { theme: own.as_ref().unwrap_or(cx.theme), ..*cx };
        let k = self.scale.value;
        self.tile.zoom = k;
        let inner = self.inner(card);
        let content = |tile: &mut Tile, c: &mut Canvas| {
            c.scoped(|c| {
                c.translate(MARGIN, MARGIN);
                c.scale_about(pt(0., 0.), k);
                tile.draw(c, inner, cx);
            });
        };
        let q = rect(MARGIN, MARGIN, card.w * k, card.h * k);
        self.tile.radius = looks::radius(&self.tile.cfg, c.soft());
        if self.tile.bare() {
            if self.tile.cfg.look == Look::Outline {
                looks::frame(c, q, k, &self.tile.cfg, cx);
            }
            // Words on a picture need a soft dark halo to stay readable anywhere.
            let size = c.size();
            let mut layer = Canvas::new(size.w, size.h, c.scale());
            layer.set_soft(c.soft());
            content(&mut self.tile, &mut layer);
            let shade = halo(&layer, self.tile.ink(cx).text.luma() < 0.4, 3.5 * k.sqrt());
            let full = rect(0., 0., layer.px_width() as f32 / c.scale(), layer.px_height() as f32 / c.scale());
            c.image_rect(&shade, full.offset(0., k.min(1.5)), 1.);
            c.image_rect(&layer.to_image(), full, 1.);
            return;
        }
        let solid = if self.tile.cfg.opacity.is_finite() { self.tile.cfg.opacity.clamp(0.2, 1.) } else { 1. };
        c.scoped(|c| {
            c.fade(solid);
            looks::frame(c, q, k, &self.tile.cfg, cx);
        });
        content(&mut self.tile, c);
    }
    fn cursor(&self, p: Point, cx: &Cx) -> Cursor {
        self.tile.cursor(self.local(p), cx)
    }
    fn wants_keyboard(&self) -> bool {
        self.tile.wants_keyboard()
    }
}

/// Blurred silhouette of what is on `c`, black (or white behind dark lettering).
fn halo(c: &Canvas, dark_text: bool, blur: f32) -> Image {
    let (w, h) = (c.px_width() as usize, c.px_height() as usize);
    let mut d = c.pixels().to_vec();
    let strength = if dark_text { 0.4 } else { 0.62 };
    for p in d.chunks_exact_mut(4) {
        let a = (p[3] as f32 * strength) as u8;
        let v = if dark_text { a } else { 0 };
        p.copy_from_slice(&[v, v, v, a]);
    }
    box_blur_premul(&mut d, w, h, (blur * c.scale() / 1.6).max(1.) as usize);
    Image::from_premul(c.px_width(), c.px_height(), d).unwrap_or_else(|| c.to_image())
}
