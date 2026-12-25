//! Small things every shell surface needs.
use toplark_gfx::*;
use toplark_model::*;

/// Transparent room around floating panels, for their shadow.
pub const MARGIN: f32 = 18.;

/// Steps a spring at the user's animation speed; with motion off it jumps. True while moving.
pub fn step(s: &mut Spring, dt: f32, cx: &Cx) -> bool {
    let m = cx.config.motion;
    if m <= 0.01 {
        s.jump(s.target);
        return false;
    }
    s.step(dt * m)
}

/// Fades in or out towards `on` and reports whether it is still moving.
pub fn approach(s: &mut Spring, on: bool, dt: f32, cx: &Cx) -> bool {
    s.to(on as u8 as f32);
    step(s, dt, cx)
}

/// Soft shadow made of thin rings: unlike a blur its cost grows with the outline, not the area,
/// so large panels can be animated.
pub fn ring_shadow(c: &mut Canvas, r: Rect, radius: f32, strength: f32) {
    const N: usize = 14;
    for i in 0..N {
        let k = 1. - i as f32 / N as f32;
        let d = i as f32 + 0.5;
        c.stroke_path(&Path::rrect(r.offset(0., 2.).inset(-d), radius + d), 1.1, Color::black(0.2 * k * k * strength));
    }
}

/// Corner of a floating panel: more than twice as round in the Soft finish.
pub fn corner(c: &Canvas, radius: f32) -> f32 {
    if c.soft() { radius * 2.2 } else { radius }
}

/// A floating panel in the ledge's material: shadow, surface, hairline.
pub fn panel(c: &mut Canvas, r: Rect, radius: f32, cx: &Cx) {
    let radius = corner(c, radius);
    ring_shadow(c, r, radius, if cx.theme.light { 0.5 } else { 1. });
    let p = Path::rrect(r, radius);
    toplark_ui::paint_surface(c, &p, cx);
    if cx.theme.glass.is_none() && !cx.theme.light {
        c.stroke_rrect(r, radius, 1., cx.theme.border);
    }
}

/// Remembers a painted background so that hovering and scrolling do not repaint it: glass over a
/// large panel is by far the most expensive thing a frame can contain.
#[derive(Default)]
pub struct PanelCache {
    key: Option<PanelKey>,
    px: Vec<u8>,
}
#[derive(Clone, PartialEq)]
struct PanelKey {
    r: Rect,
    size: (u32, u32),
    scale: f32,
    theme: Theme,
    backdrop: u64,
    origin: Point,
    soft: bool,
}
impl PanelCache {
    /// Paints a panel at `r` onto a canvas on which nothing has been drawn yet.
    pub fn paint(&mut self, c: &mut Canvas, r: Rect, radius: f32, cx: &Cx) {
        let key = PanelKey {
            r,
            size: (c.px_width(), c.px_height()),
            scale: c.scale(),
            theme: cx.theme.clone(),
            backdrop: cx.backdrop.map_or(0, |b| b.image.id()),
            origin: cx.backdrop_origin,
            soft: c.soft(),
        };
        if self.key.as_ref() != Some(&key) || self.px.len() != c.pixels().len() {
            panel(c, r, radius, cx);
            self.px = c.pixels().to_vec();
            self.key = Some(key);
        } else {
            c.pixels_mut().copy_from_slice(&self.px);
        }
    }
}

/// App picture, or its initial on a coloured tile when there is none.
pub fn app_icon(c: &mut Canvas, img: Option<&Image>, name: &str, r: Rect) {
    match img {
        Some(i) => c.image_contain(i, r, 1.),
        None => {
            let h = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
            let k = Color::hsv((h % 360) as f32, 0.5, 0.62);
            let q = r.inset(r.w * 0.05);
            c.fill_rrect(q, q.w * 0.14, k);
            let letter: String = name.trim().chars().next().unwrap_or('?').to_uppercase().collect();
            c.text_mid(&letter, q, &TextStyle::new(r.h * 0.46, Color::WHITE).display().center());
        }
    }
}

/// The Start mark: half a sun over a ledge. `r` is its box, `lift` 0..=1 lets it rise a little.
pub fn start_mark(c: &mut Canvas, r: Rect, lift: f32, color: Color) {
    let u = r.w / 20.;
    let y = r.y + 14.6 * u;
    toplark_ui::dawn(c, pt(r.x + r.w / 2., y - lift * 1.2 * u), 5. * u, 1.7 * u, 0.6 + 0.6 * lift, color);
    c.fill_rrect(rect(r.x + u, y + 2. * u, r.w - 2. * u, 2. * u), u * 0.6, color);
}

/// Glyph for a file by its extension.
pub fn file_icon(p: &std::path::Path) -> Icon {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "heic" | "svg" => Icon::FileImage,
        "zip" | "7z" | "rar" | "tar" | "gz" => Icon::FileArchive,
        "rs" | "js" | "ts" | "py" | "c" | "cpp" | "cs" | "json" | "html" | "css" | "toml" => Icon::FileCode,
        "mp4" | "mkv" | "mov" | "webm" | "avi" => Icon::Video,
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => Icon::EighthNotes,
        "" => Icon::File,
        _ => Icon::FileText,
    }
}

/// Last path component for either separator (previews run off Windows too).
pub fn file_name(p: &std::path::Path) -> String {
    let s = p.to_string_lossy();
    s.rsplit(['\\', '/']).find(|p| !p.is_empty()).unwrap_or(&s).to_string()
}
/// Name of the folder that holds the file.
pub fn folder_name(p: &std::path::Path) -> String {
    let s = p.to_string_lossy();
    s.rsplit(['\\', '/']).filter(|p| !p.is_empty()).nth(1).unwrap_or("").to_string()
}

/// How well `query` (lower-case) matches `text`; `None` = not at all.
pub fn score(query: &str, text: &str) -> Option<i32> {
    let t = text.to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    if t == query {
        return Some(1000);
    }
    if t.starts_with(query) {
        return Some(900 - t.len().min(200) as i32);
    }
    if t.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(query)) {
        return Some(600 - t.len().min(200) as i32);
    }
    if t.contains(query) {
        return Some(350 - t.len().min(200) as i32);
    }
    // Every typed word somewhere: "th mo" finds "Theme: Moss".
    if query.contains(' ') && query.split_whitespace().all(|w| t.contains(w)) {
        return Some(100);
    }
    // Initials: "vsc" finds "Visual Studio Code".
    let initials: String = t.split_whitespace().filter_map(|w| w.chars().next()).collect();
    (query.chars().count() > 1 && initials.starts_with(query)).then_some(80)
}

/// Wheel or keyboard driven scrolling with a spring behind it.
pub struct Scroll {
    pub pos: Spring,
    max: f32,
}
impl Default for Scroll {
    fn default() -> Self {
        Scroll { pos: Spring::new(0., SpringCfg::SNAPPY), max: 0. }
    }
}
impl Scroll {
    pub fn y(&self) -> f32 {
        self.pos.value
    }
    /// Tells the scroller how much there is; keeps the position valid.
    pub fn extent(&mut self, content: f32, view: f32) {
        self.max = (content - view).max(0.);
        self.pos.target = self.pos.target.clamp(0., self.max);
    }
    pub fn wheel(&mut self, d: f32) {
        self.to(self.pos.target - d * 72.);
    }
    pub fn to(&mut self, y: f32) {
        self.pos.to(y.clamp(0., self.max));
    }
    pub fn reset(&mut self) {
        self.pos.jump(0.);
    }
    /// Moves just enough to show `a..b` in a view `h` high.
    pub fn show(&mut self, a: f32, b: f32, h: f32) {
        let y = self.pos.target;
        self.to(if a < y { a } else if b > y + h { b - h } else { y });
    }
    pub fn update(&mut self, dt: f32, cx: &Cx) -> bool {
        step(&mut self.pos, dt, cx)
    }
    /// Thin thumb at the right edge of `view`, only when there is something to scroll.
    pub fn bar(&self, c: &mut Canvas, view: Rect, t: &Theme) {
        if self.max < 1. {
            return;
        }
        let h = (view.h * view.h / (view.h + self.max)).max(28.);
        let y = view.y + (view.h - h) * (self.pos.value / self.max).clamp(0., 1.);
        c.fill_rrect(rect(view.right() - 3., y, 3., h), 1.5, t.text.fade(0.18));
    }
}

/// Pin helpers shared by the Start panel and the search result card.
pub fn is_pinned(items: &[StartItem], id: &str) -> bool {
    items.iter().any(|i| match i {
        StartItem::App(a) => a == id,
        StartItem::Folder { apps, .. } => apps.iter().any(|a| a == id),
    })
}

#[cfg(test)]
pub mod test {
    use super::*;
    /// Everything a test needs to build a [`Cx`].
    pub struct Env {
        pub state: State,
        pub config: Config,
        pub theme: Theme,
        pub monitor: Size,
    }
    impl Default for Env {
        fn default() -> Self {
            Env { state: demo::state(), config: Config::default(), theme: Theme::builtin("ink"), monitor: Size::new(1920., 1080.) }
        }
    }
    impl Env {
        pub fn cx(&self) -> Cx<'_> {
            Cx { state: &self.state, config: &self.config, theme: &self.theme, backdrop: None, backdrop_origin: pt(0., 0.), monitor: self.monitor }
        }
        /// Runs until nothing moves; panics when it never settles.
        pub fn settle(&self, s: &mut dyn Scene) -> Redraw {
            for _ in 0..600 {
                let r = s.update(1. / 60., &self.cx());
                if r != Redraw::Now {
                    return r;
                }
            }
            panic!("scene keeps animating");
        }
        pub fn draw(&self, s: &mut dyn Scene) -> Canvas {
            let z = s.window(&self.cx());
            let mut c = Canvas::new(z.w, z.h, 1.);
            s.draw(&mut c, &self.cx());
            c
        }
        /// Press and release.
        pub fn click(&self, s: &mut dyn Scene, p: Point, b: Button) -> Vec<Action> {
            let mut v = s.event(&Event::Move(p), &self.cx());
            v.extend(s.event(&Event::Down(p, b), &self.cx()));
            v.extend(s.event(&Event::Up(p, b), &self.cx()));
            v
        }
        pub fn key(&self, s: &mut dyn Scene, k: Key) -> Vec<Action> {
            s.event(&Event::Key(k, Mods::default()), &self.cx())
        }
    }

    #[test]
    fn scores_prefer_the_start_of_words() {
        assert!(score("cal", "Calendar") > score("cal", "Local files"));
        assert!(score("cal", "My calendar") > score("cal", "Local files"));
        assert!(score("vsc", "Visual Studio Code").is_some());
        assert_eq!(score("zzz", "Calendar"), None);
    }
    #[test]
    fn file_names_split_on_windows_paths() {
        let p = std::path::Path::new("C:\\Users\\You\\Trip.docx");
        assert_eq!((file_name(p).as_str(), folder_name(p).as_str()), ("Trip.docx", "You"));
        assert_eq!(file_name(std::path::Path::new("")), "");
    }
}
