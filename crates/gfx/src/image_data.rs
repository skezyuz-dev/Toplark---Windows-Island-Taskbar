use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT: AtomicU64 = AtomicU64::new(1);

/// A cheaply clonable premultiplied RGBA8 image.
#[derive(Clone)]
pub struct Image(Arc<Inner>);
struct Inner {
    id: u64,
    w: u32,
    h: u32,
    data: Vec<u8>,
}
impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Image#{}({}x{})", self.0.id, self.0.w, self.0.h)
    }
}
impl PartialEq for Image {
    fn eq(&self, o: &Self) -> bool {
        self.0.id == o.0.id
    }
}
impl Image {
    /// `data` must be `w*h*4` premultiplied RGBA bytes.
    pub fn from_premul(w: u32, h: u32, data: Vec<u8>) -> Option<Image> {
        (w > 0 && h > 0 && data.len() == w as usize * h as usize * 4)
            .then(|| Image(Arc::new(Inner { id: NEXT.fetch_add(1, Ordering::Relaxed), w, h, data })))
    }
    /// Straight-alpha RGBA bytes.
    pub fn from_rgba(w: u32, h: u32, mut data: Vec<u8>) -> Option<Image> {
        for p in data.chunks_exact_mut(4) {
            let a = p[3] as u32;
            if a < 255 {
                for c in &mut p[..3] {
                    *c = ((*c as u32 * a + 127) / 255) as u8;
                }
            }
        }
        Image::from_premul(w, h, data)
    }
    /// Decodes PNG/JPEG/WebP/GIF/BMP/ICO, shrinking so neither side exceeds `max` pixels.
    pub fn decode(bytes: &[u8], max: u32) -> Option<Image> {
        let img = image::load_from_memory(bytes).ok()?;
        let img = if img.width().max(img.height()) > max { img.thumbnail(max, max) } else { img };
        let img = img.into_rgba8();
        Image::from_rgba(img.width(), img.height(), img.into_raw())
    }
    pub fn id(&self) -> u64 {
        self.0.id
    }
    pub fn width(&self) -> u32 {
        self.0.w
    }
    pub fn height(&self) -> u32 {
        self.0.h
    }
    pub fn data(&self) -> &[u8] {
        &self.0.data
    }
    pub fn to_png(&self) -> Option<Vec<u8>> {
        self.sk()?.encode_png().ok()
    }
    pub(crate) fn sk(&self) -> Option<tiny_skia::PixmapRef<'_>> {
        tiny_skia::PixmapRef::from_bytes(&self.0.data, self.0.w, self.0.h)
    }
    /// The most vivid common colour, for tinting UI from album art.
    pub fn accent(&self) -> Option<crate::Color> {
        let mut bins = [[0f32; 4]; 24];
        let step = (self.0.data.len() / 4 / 4096).max(1);
        for p in self.0.data.chunks_exact(4).step_by(step) {
            if p[3] < 200 {
                continue;
            }
            let (r, g, b) = (p[0] as f32 / 255., p[1] as f32 / 255., p[2] as f32 / 255.);
            let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
            let (d, s) = (mx - mn, if mx > 0. { (mx - mn) / mx } else { 0. });
            if s < 0.25 || mx < 0.25 {
                continue;
            }
            let h = if mx == r { ((g - b) / d).rem_euclid(6.) } else if mx == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
            let w = s * mx;
            let bin = &mut bins[((h / 6. * 24.) as usize).min(23)];
            for (a, v) in bin.iter_mut().zip([r, g, b, 1.]) {
                *a += v * w;
            }
        }
        let b = bins.iter().max_by(|a, b| a[3].total_cmp(&b[3]))?;
        if b[3] <= 0. {
            return None;
        }
        let c = crate::Color::rgba(b[0] / b[3], b[1] / b[3], b[2] / b[3], 1.);
        // Lift dark accents so they stay readable on black.
        let l = c.luma();
        Some(if l < 0.45 { c.mix(crate::Color::WHITE, (0.45 - l) * 0.9) } else { c })
    }
}
