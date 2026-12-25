use super::*;
use toplark_widgets::Tile;

/// Four live widgets laid like bricks, wide beside narrow. Pulling one off the card puts it on the desktop.
#[derive(Default)]
pub struct Widgets {
    tiles: Vec<(WidgetConfig, Tile)>,
    drag: Option<Drag>,
}
struct Drag {
    i: usize,
    from: Point,
    at: Point,
    /// Past the threshold: the widget follows the pointer.
    lifted: bool,
}
const GAP: f32 = 8.;
const WIDE: f32 = 280.;
const TH: f32 = 86.;

fn spot(i: usize) -> Rect {
    let slim = R - L - GAP - WIDE;
    let y = TOP - 2. + (i / 2) as f32 * (TH + GAP);
    match i % 4 {
        0 => rect(L, y, WIDE, TH),
        1 => rect(L + WIDE + GAP, y, slim, TH),
        2 => rect(L, y, slim, TH),
        _ => rect(L + slim + GAP, y, WIDE, TH),
    }
}
impl Widgets {
    fn sync(&mut self, cx: &Cx) {
        let kinds = &cx.config.ledge.widgets;
        self.tiles.truncate(kinds.len().min(4));
        for (i, k) in kinds.iter().take(4).enumerate() {
            // The desktop copy of a widget knows more (a city, a colour); borrow that when there is one.
            let mut c = cx.config.widgets.iter().find(|w| w.kind == *k).cloned().unwrap_or(WidgetConfig { kind: *k, ..Default::default() });
            // The ledge has its own cards; looks made for the desktop stay there.
            (c.look, c.layout) = (Look::Auto, 0);
            c.id = i as u64;
            c.scale = 1.;
            match self.tiles.get_mut(i) {
                Some(t) if t.0 == c => {}
                Some(t) if t.0.kind == c.kind => {
                    t.1.set_config(c.clone());
                    t.0 = c;
                }
                Some(t) => *t = (c.clone(), Tile::new(c)),
                None => self.tiles.push((c.clone(), Tile::new(c))),
            }
        }
    }
}

impl TabView for Widgets {
    fn height(&self, _cx: &Cx) -> f32 {
        TOP + 2. * TH + GAP + FOOT - 2.
    }
    fn update(&mut self, dt: f32, cx: &Cx) -> Redraw {
        self.sync(cx);
        self.tiles.iter_mut().fold(Redraw::Idle, |r, t| r.min(t.1.update(dt, cx)))
    }
    fn typing(&self) -> bool {
        self.tiles.iter().any(|t| t.1.wants_keyboard())
    }
    fn blur(&mut self) {
        // Tiles learn it from the event itself; see `key`.
    }
    fn wheel(&mut self, _p: Point, _d: f32) -> bool {
        false
    }
    fn key(&mut self, e: &Event, cx: &Cx, out: &mut Out) -> bool {
        let mut used = false;
        for (i, t) in self.tiles.iter_mut().enumerate() {
            if t.1.wants_keyboard() || matches!(e, Event::Blur) {
                out.actions.extend(t.1.event(e, spot(i), cx));
                used = true;
            }
        }
        used
    }
    fn raw(&mut self, e: &Event, g: &Geo, cx: &Cx, out: &mut Out) -> bool {
        self.sync(cx);
        if let Some(d) = &mut self.drag {
            match e {
                Event::Move(p) => {
                    d.at = *p;
                    d.lifted |= (p.x - d.from.x).hypot(p.y - d.from.y) > 12. && p.y - d.from.y > 8.;
                    if d.lifted && p.y > g.bottom + 6. {
                        let i = d.i;
                        let grab = pt(d.from.x - spot(i).x, d.from.y - spot(i).y);
                        let at = pt(g.origin.x + (p.x - grab.x) * g.k, g.origin.y + (p.y - grab.y) * g.k);
                        self.drag = None;
                        if let Some((c, _)) = self.tiles.get(i) {
                            let id = cx.config.next_widget_id();
                            out.push(Action::AddWidget(WidgetConfig { id, x: at.x, y: at.y, ..c.clone() }));
                            // Keep it in the hand: the desktop widget takes over the drag.
                            out.push(Action::DragWidget(id));
                        }
                    }
                    if self.drag.as_ref().is_some_and(|d| d.lifted) {
                        return true;
                    }
                }
                Event::Up(..) | Event::Leave => {
                    if self.drag.take().is_some_and(|d| d.lifted) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        let p = match e {
            Event::Move(p) | Event::Down(p, _) | Event::Up(p, _) | Event::DoubleClick(p) | Event::Wheel(p, _) => *p,
            _ => return false,
        };
        let over = |i: usize| spot(i).contains(p);
        if let Event::Down(_, Button::Left) = e {
            // Presses on something inside the widget stay with it.
            self.drag = (0..self.tiles.len()).find(|i| over(*i) && !self.tiles[*i].1.interactive(p)).map(|i| Drag { i, from: p, at: p, lifted: false });
        }
        let mut used = false;
        for (i, t) in self.tiles.iter_mut().enumerate() {
            // Moves and releases go to all of them, so hover states and presses end properly.
            if over(i) || matches!(e, Event::Move(_) | Event::Up(..)) {
                out.actions.extend(t.1.event(e, spot(i), cx));
                used |= over(i);
            }
        }
        used && !matches!(e, Event::Move(_))
    }
    fn draw(&mut self, ui: &mut Ui, _h: f32) {
        self.sync(ui.cx);
        let t = ui.t;
        if self.tiles.is_empty() {
            return ui.empty(rect(L, TOP, R - L, 2. * TH), Icon::LayoutGrid, "No widgets chosen", "Pick up to four in Settings.");
        }
        let lifted = self.drag.as_ref().filter(|d| d.lifted).map(|d| (d.i, pt(d.at.x - d.from.x, d.at.y - d.from.y)));
        for (i, (_, tile)) in self.tiles.iter_mut().enumerate() {
            let r = spot(i);
            if lifted.is_some_and(|l| l.0 == i) {
                ui.c.stroke_dashed(&Path::rrect(r.inset(1.), 9.), 1.2, Some((4., 5.)), t.text_faint.fade(0.6));
                continue;
            }
            toplark_ui::card(ui.c, r, 10., t, 0.);
            tile.draw(ui.c, r, ui.cx);
        }
        if let Some((i, by)) = lifted {
            let r = spot(i).offset(by.x, by.y);
            let solid = if t.light { Color::hex(0xf4f0e8) } else { Color::hex(0x26231f) };
            ui.c.fill_rrect(r, 10., solid.alpha(0.96));
            ui.c.stroke_rrect(r, 10., 1., t.text.fade(0.25));
            if let Some(tile) = self.tiles.get_mut(i) {
                tile.1.draw(ui.c, r, ui.cx);
            }
        }
    }
}
