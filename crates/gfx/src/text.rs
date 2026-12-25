use cosmic_text::{
    fontdb, Attrs, Buffer, CacheKey, Ellipsize, EllipsizeHeightLimit, Family, FeatureTag, FontFeatures,
    FontSystem, Metrics, Shaping, SwashCache, SwashContent, Style as FontStyle, Weight, Wrap,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

/// Typefaces available everywhere. All are bundled and OFL-licensed; anything they lack
/// (CJK, Arabic, emoji...) falls back to the system fonts registered at start-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Font {
    /// Inter: all regular interface text.
    #[default]
    Ui,
    /// JetBrains Mono: figures, timers and code.
    Mono,
    /// Onest Bold: big figures and headings.
    Display,
    /// Onest SemiBold: labels.
    Label,
    /// Fraunces, for those who pick serif lettering.
    Serif,
    /// Fraunces italic.
    SerifItalic,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub font: Font,
    pub size: f32,
    /// 400, 500, 600 or 700.
    pub weight: u16,
    pub color: crate::Color,
    pub align: Align,
    /// Extra tracking in em.
    pub spacing: f32,
    /// Line height as a multiple of `size`.
    pub leading: f32,
    /// Lines before ellipsis; 1 = single line.
    pub max_lines: usize,
}
impl TextStyle {
    pub fn new(size: f32, color: crate::Color) -> Self {
        TextStyle {
            font: Font::Ui,
            size,
            weight: 400,
            color,
            align: Align::Left,
            spacing: 0.,
            leading: 1.3,
            max_lines: 1,
        }
    }
    pub fn weight(mut self, w: u16) -> Self {
        self.weight = w;
        self
    }
    pub fn medium(self) -> Self {
        self.weight(500)
    }
    pub fn semibold(self) -> Self {
        self.weight(600)
    }
    pub fn bold(self) -> Self {
        self.weight(700)
    }
    pub fn mono(mut self) -> Self {
        self.font = Font::Mono;
        self.weight = self.weight.max(500);
        self
    }
    /// For big figures and headings.
    pub fn display(self) -> Self {
        self.font(Font::Display)
    }
    /// For labels.
    pub fn label(self) -> Self {
        self.font(Font::Label)
    }
    pub fn font(mut self, f: Font) -> Self {
        self.font = f;
        self
    }
    pub fn center(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    pub fn right(mut self) -> Self {
        self.align = Align::Right;
        self
    }
    pub fn spacing(mut self, em: f32) -> Self {
        self.spacing = em;
        self
    }
    pub fn leading(mut self, l: f32) -> Self {
        self.leading = l;
        self
    }
    pub fn lines(mut self, n: usize) -> Self {
        self.max_lines = n.max(1);
        self
    }
    pub fn color(mut self, c: crate::Color) -> Self {
        self.color = c;
        self
    }
    pub fn size(mut self, s: f32) -> Self {
        self.size = s;
        self
    }
}

pub(crate) struct PlacedGlyph {
    pub key: CacheKey,
    pub x: i32,
    pub y: i32,
}

/// Shaped text at a particular pixel scale. Sizes are logical.
pub struct TextLayout {
    pub width: f32,
    pub height: f32,
    pub lines: usize,
    pub(crate) glyphs: Vec<PlacedGlyph>,
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    text: String,
    font: Font,
    weight: u16,
    align: Align,
    nums: [u32; 4],
    lines: usize,
}

pub(crate) struct Engine {
    pub fonts: FontSystem,
    pub swash: SwashCache,
    cache: HashMap<Key, (Rc<TextLayout>, u32)>,
    clock: u32,
}

thread_local!(static VOICE: std::cell::Cell<Option<Font>> = const { std::cell::Cell::new(None) });
/// Sets every piece of text drawn or measured inside `f` in one family: [`Font::Serif`],
/// [`Font::Ui`] or [`Font::Mono`]. `None` leaves each piece its own.
pub fn with_font<R>(font: Option<Font>, f: impl FnOnce() -> R) -> R {
    struct Back(Option<Font>);
    impl Drop for Back {
        fn drop(&mut self) {
            VOICE.set(self.0);
        }
    }
    let _back = Back(VOICE.replace(font));
    f()
}
/// The style as the current [`with_font`] wants it.
fn voiced(st: &TextStyle) -> TextStyle {
    let big = matches!(st.font, Font::Display | Font::Label);
    match VOICE.get() {
        Some(Font::Serif) => st.font(if st.font == Font::Label { Font::SerifItalic } else { Font::Serif }),
        Some(Font::Ui) if st.font != Font::Ui => st.font(Font::Ui).weight(if st.font == Font::Label { 500 } else { 600 }),
        // Its letters are wider than the ones the sizes were chosen for.
        Some(Font::Mono) if st.font != Font::Mono => st.font(Font::Mono).weight(if big { 700 } else { 500 }).size(st.size * 0.88),
        _ => *st,
    }
}

thread_local!(static ENGINE: RefCell<Engine> = RefCell::new(Engine::new()));

const FALLBACK_FILES: &[&str] = &[
    "segoeui.ttf", "seguisb.ttf", "seguiemj.ttf", "seguisym.ttf", "msyh.ttc", "msjh.ttc", "malgun.ttf",
    "YuGothM.ttc", "meiryo.ttc", "Nirmala.ttc", "Nirmala.ttf", "LeelawUI.ttf", "tahoma.ttf",
];

impl Engine {
    fn new() -> Self {
        let mut db = fontdb::Database::new();
        for f in [
            &include_bytes!("../assets/Inter-Regular.otf")[..],
            include_bytes!("../assets/Inter-Medium.otf"),
            include_bytes!("../assets/Inter-SemiBold.otf"),
            include_bytes!("../assets/Inter-Bold.otf"),
            include_bytes!("../assets/JetBrainsMono-Medium.ttf"),
            include_bytes!("../assets/JetBrainsMono-Bold.ttf"),
            include_bytes!("../assets/Onest-600.ttf"),
            include_bytes!("../assets/Onest-700.ttf"),
            include_bytes!("../assets/Fraunces-600.ttf"),
            include_bytes!("../assets/Fraunces-600-Italic.ttf"),
        ] {
            db.load_font_source(fontdb::Source::Binary(std::sync::Arc::new(f)));
        }
        // Registering a handful of known files instead of scanning the whole font folder keeps
        // start-up fast and memory low.
        if let Some(win) = std::env::var_os("WINDIR") {
            for f in FALLBACK_FILES {
                let _ = db.load_font_file(Path::new(&win).join("Fonts").join(f));
            }
        }
        db.set_sans_serif_family("Inter");
        db.set_monospace_family("JetBrains Mono");
        Engine {
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), db),
            swash: SwashCache::new(),
            cache: HashMap::new(),
            clock: 0,
        }
    }

    /// `width` is logical; `scale` converts to device pixels.
    pub fn layout(&mut self, text: &str, st: &TextStyle, width: Option<f32>, scale: f32) -> Rc<TextLayout> {
        let st = &voiced(st);
        self.clock = self.clock.wrapping_add(1);
        let key = Key {
            text: text.to_owned(),
            font: st.font,
            weight: st.weight,
            align: st.align,
            nums: [
                (st.size * scale).to_bits(),
                width.map_or(u32::MAX, |w| (w * scale).to_bits()),
                st.spacing.to_bits(),
                st.leading.to_bits(),
            ],
            lines: st.max_lines,
        };
        let clock = self.clock;
        if let Some((l, used)) = self.cache.get_mut(&key) {
            *used = clock;
            return l.clone();
        }
        if self.cache.len() > 600 {
            self.cache.retain(|_, (_, used)| clock.wrapping_sub(*used) < 1500);
            if self.cache.len() > 600 {
                self.cache.clear();
            }
        }
        if self.swash.image_cache.len() > 4000 {
            self.swash.image_cache.clear();
        }
        let px = (st.size * scale).max(1.);
        let line_h = px * st.leading;
        let mut buf = Buffer::new(&mut self.fonts, Metrics::new(px, line_h));
        let mut feats = FontFeatures::new();
        // Equal widths keep small changing figures still; large ones look gappy with them.
        if !matches!(st.font, Font::Display | Font::Label) {
            feats.enable(FeatureTag::new(b"tnum"));
        }
        let mut attrs = Attrs::new()
            .family(match st.font {
                Font::Ui => Family::Name("Inter"),
                Font::Mono => Family::Name("JetBrains Mono"),
                Font::Display | Font::Label => Family::Name("Onest"),
                Font::Serif | Font::SerifItalic => Family::Name("Fraunces"),
            })
            .style(if st.font == Font::SerifItalic { FontStyle::Italic } else { FontStyle::Normal })
            .weight(Weight(match st.font {
                Font::Display => 700,
                Font::Label | Font::Serif | Font::SerifItalic => 600,
                Font::Ui | Font::Mono => st.weight,
            }))
            .font_features(feats);
        if st.spacing != 0. {
            attrs = attrs.letter_spacing(st.spacing);
        }
        let single = st.max_lines <= 1;
        buf.set_wrap(if single { Wrap::None } else { Wrap::WordOrGlyph });
        let avail = width.map(|w| (w * scale).max(1.));
        buf.set_size(avail, None);
        if avail.is_some() {
            buf.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(st.max_lines)));
        }
        let flat;
        let text = if single && text.contains(['\n', '\r', '\t']) {
            flat = text.replace(['\n', '\r', '\t'], " ");
            &flat
        } else {
            text
        };
        buf.set_text(text, &attrs, Shaping::Advanced, None);
        buf.shape_until_scroll(&mut self.fonts, false);
        let mut out = TextLayout { width: 0., height: 0., lines: 0, glyphs: vec![] };
        for run in buf.layout_runs() {
            if out.lines >= st.max_lines {
                break;
            }
            out.lines += 1;
            let w = run.line_w;
            // Alignment is done here so it is exact and independent of paragraph direction.
            let ink = |g: &&cosmic_text::LayoutGlyph| run.text.get(g.start..g.end).is_none_or(|t| !t.trim().is_empty());
            let left = run.glyphs.iter().filter(ink).map(|g| g.x).fold(f32::INFINITY, f32::min);
            let left = if left.is_finite() { left } else { 0. };
            let dx = match (st.align, avail) {
                (Align::Center, Some(a)) => (a - w) / 2.,
                (Align::Right, Some(a)) => a - w,
                (Align::Center, None) => -w / 2.,
                (Align::Right, None) => -w,
                _ => 0.,
            } - left;
            for g in run.glyphs {
                let p = g.physical((dx, run.line_y), 1.);
                out.glyphs.push(PlacedGlyph { key: p.cache_key, x: p.x, y: p.y });
            }
            out.width = out.width.max(w / scale);
            out.height = (run.line_top + run.line_height) / scale;
        }
        if out.lines == 0 {
            out.height = line_h / scale;
        }
        let out = Rc::new(out);
        self.cache.insert(key, (out.clone(), clock));
        out
    }
}

pub(crate) fn with_engine<R>(f: impl FnOnce(&mut Engine) -> R) -> R {
    ENGINE.with(|e| f(&mut e.borrow_mut()))
}

/// Shapes `text`; with a `width` it is ellipsised/wrapped to fit.
pub fn layout_text(text: &str, style: &TextStyle, width: Option<f32>, scale: f32) -> Rc<TextLayout> {
    with_engine(|e| e.layout(text, style, width, scale))
}
/// Natural single-line width in logical pixels.
pub fn measure(text: &str, style: &TextStyle) -> f32 {
    layout_text(text, style, None, 1.).width
}
/// Adds a font file (used for user-chosen fonts and tests).
pub fn register_font_file(p: &Path) -> bool {
    with_engine(|e| {
        e.cache.clear();
        e.fonts.db_mut().load_font_file(p).is_ok()
    })
}

/// Blends one shaped layout into a premultiplied RGBA buffer at device position (ox, oy).
pub(crate) fn blit(
    e: &mut Engine,
    l: &TextLayout,
    dst: &mut [u8],
    (dw, dh): (i32, i32),
    (ox, oy): (i32, i32),
    color: crate::Color,
    mask: Option<&[u8]>,
) {
    let c = [color.r, color.g, color.b].map(|v| (v.clamp(0., 1.) * 255.).round() as u32);
    let alpha = (color.a.clamp(0., 1.) * 255.).round() as u32;
    if alpha == 0 {
        return;
    }
    for g in &l.glyphs {
        let Some(img) = e.swash.get_image(&mut e.fonts, g.key).as_ref() else { continue };
        let (gw, gh) = (img.placement.width as i32, img.placement.height as i32);
        let x0 = ox + g.x + img.placement.left;
        let y0 = oy + g.y - img.placement.top;
        for y in y0.max(0)..(y0 + gh).min(dh) {
            for x in x0.max(0)..(x0 + gw).min(dw) {
                let si = ((y - y0) * gw + (x - x0)) as usize;
                let di = (y * dw + x) as usize;
                let m = mask.map_or(255, |m| m[di] as u32);
                if m == 0 {
                    continue;
                }
                let (src, sa) = match img.content {
                    SwashContent::Color => {
                        let p = &img.data[si * 4..si * 4 + 4];
                        let k = alpha * m / 255;
                        let a = p[3] as u32 * k / 255;
                        ([p[0], p[1], p[2]].map(|v| v as u32 * a / 255), a)
                    }
                    _ => {
                        let cov = img.data[si] as u32;
                        if cov == 0 {
                            continue;
                        }
                        let a = cov * alpha / 255 * m / 255;
                        (c.map(|v| (v * a + 127) / 255), a)
                    }
                };
                let d = &mut dst[di * 4..di * 4 + 4];
                let inv = 255 - sa;
                for i in 0..3 {
                    d[i] = (src[i] + (d[i] as u32 * inv + 127) / 255).min(255) as u8;
                }
                d[3] = (sa + (d[3] as u32 * inv + 127) / 255).min(255) as u8;
            }
        }
    }
}
