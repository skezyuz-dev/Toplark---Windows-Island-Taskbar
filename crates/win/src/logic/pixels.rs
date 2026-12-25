//! Pixel formats Windows hands out.
use toplark_gfx::Image;

/// GDI's BGRA to an [`Image`]. Old icons and window captures carry no alpha at all; those become opaque.
pub fn from_bgra(w: u32, h: u32, mut px: Vec<u8>, premultiplied: bool) -> Option<Image> {
    if px.len() != w as usize * h as usize * 4 {
        return None;
    }
    let blank = px.chunks_exact(4).all(|p| p[3] == 0);
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2);
        if blank {
            p[3] = 255;
        } else if premultiplied {
            // A colour above its alpha would overflow later blends.
            for c in 0..3 {
                p[c] = p[c].min(p[3]);
            }
        }
    }
    if premultiplied || blank { Image::from_premul(w, h, px) } else { Image::from_rgba(w, h, px) }
}

/// An [`Image`] as straight-alpha BGRA, bottom row first, as CF_DIBV5 wants it.
pub fn to_bottom_up_bgra(img: &Image) -> Vec<u8> {
    let row = img.width() as usize * 4;
    let mut out = Vec::with_capacity(img.data().len());
    for r in img.data().chunks_exact(row).rev() {
        for p in r.chunks_exact(4) {
            let a = p[3] as u32;
            let un = |c: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a / 2) / a).min(255) as u8 };
            out.extend([un(p[2]), un(p[1]), un(p[0]), p[3]]);
        }
    }
    out
}

/// Box-shrinks so neither side exceeds `max`.
pub fn shrink(img: &Image, max: u32) -> Image {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let s = max.max(1) as f32 / w.max(h) as f32;
    if s >= 1. {
        return img.clone();
    }
    let (nw, nh) = (((w as f32 * s) as usize).max(1), ((h as f32 * s) as usize).max(1));
    let src = img.data();
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            // Four samples a side are enough for a preview and keep 4K captures quick.
            let (sy, sx) = (((y1 - y0) / 4).max(1), ((x1 - x0) / 4).max(1));
            let (mut sum, mut n) = ([0u32; 4], 0);
            for yy in (y0..y1).step_by(sy) {
                for xx in (x0..x1).step_by(sx) {
                    let i = (yy * w + xx) * 4;
                    for c in 0..4 {
                        sum[c] += src[i + c] as u32;
                    }
                    n += 1;
                }
            }
            out.extend(sum.map(|s| (s / n) as u8));
        }
    }
    Image::from_premul(nw as u32, nh as u32, out).unwrap_or_else(|| img.clone())
}

/// Clipboard DIB bytes (a BMP without its file header) to a complete BMP file.
pub fn dib_to_bmp(dib: &[u8]) -> Option<Vec<u8>> {
    let u32_at = |i: usize| Some(u32::from_le_bytes(dib.get(i..i + 4)?.try_into().ok()?));
    let size = u32_at(0)?;
    if !(40..=200).contains(&size) || dib.len() <= size as usize {
        return None;
    }
    let bpp = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?);
    let (compression, used) = (u32_at(16)?, u32_at(32)?);
    let palette = if bpp <= 8 { if used == 0 { 1u32 << bpp } else { used.min(256) } } else { 0 };
    let masks = match (size, compression) {
        (40, 3) => 12,
        (40, 6) => 16,
        _ => 0,
    };
    let offset = 14 + size + palette * 4 + masks;
    let mut v = Vec::with_capacity(dib.len() + 14);
    v.extend(b"BM");
    v.extend((dib.len() as u32 + 14).to_le_bytes());
    v.extend([0; 4]);
    v.extend(offset.to_le_bytes());
    v.extend(dib);
    Some(v)
}

/// BITMAPV5HEADER + pixels for CF_DIBV5.
pub fn image_to_dibv5(img: &Image) -> Vec<u8> {
    let px = to_bottom_up_bgra(img);
    let mut h = vec![0u8; 124];
    let mut put = |i: usize, v: u32| h[i..i + 4].copy_from_slice(&v.to_le_bytes());
    put(0, 124);
    put(4, img.width());
    put(8, img.height());
    put(12, 1 | 32 << 16);
    put(16, 3); // BI_BITFIELDS
    put(20, px.len() as u32);
    put(40, 0x00ff_0000);
    put(44, 0x0000_ff00);
    put(48, 0x0000_00ff);
    put(52, 0xff00_0000);
    put(56, 0x7352_4742); // LCS_sRGB
    put(108, 4); // LCS_GM_IMAGES
    h.extend(px);
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_alpha_becomes_opaque() {
        let i = from_bgra(1, 1, vec![1, 2, 3, 0], false).unwrap();
        assert_eq!(i.data(), [3, 2, 1, 255]);
        assert_eq!(from_bgra(2, 1, vec![0; 4], true), None);
        assert_eq!(from_bgra(1, 1, vec![200, 0, 0, 100], true).unwrap().data(), [0, 0, 100, 100]);
    }
    #[test]
    fn dib_round_trip() {
        let img = Image::from_rgba(2, 2, vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 9, 9, 255]).unwrap();
        let bmp = dib_to_bmp(&image_to_dibv5(&img)).unwrap();
        assert_eq!(Image::decode(&bmp, 100).unwrap().data(), img.data());
        for bad in [&[][..], &[40, 0, 0, 0], &[255; 60]] {
            assert_eq!(dib_to_bmp(bad), None);
        }
    }
    #[test]
    fn shrinks_to_fit() {
        let i = Image::from_premul(100, 50, vec![128; 100 * 50 * 4]).unwrap();
        let s = shrink(&i, 10);
        assert_eq!((s.width(), s.height()), (10, 5));
        assert!(s.data().iter().all(|&b| b == 128));
        assert_eq!(shrink(&i, 200), i);
        assert_eq!(shrink(&Image::from_premul(1000, 1, vec![0; 4000]).unwrap(), 10).height(), 1);
    }
}
