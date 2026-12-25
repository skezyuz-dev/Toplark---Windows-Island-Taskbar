//! Pictures of what is behind glass surfaces, taken on a worker thread.
//!
//! Each region is photographed about 30 times a second while something moves there and ever less
//! often once it stands still; unchanged pictures are not even sent to the UI thread.
use super::inbox::{Inbox, Mail};
use super::surfaces::Snap;
use super::sys;
use crate::place::{Monitor, Px};
use toplark_gfx::{blur_image, Backdrop, Image, Size};
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Gdi::*;

const FAST: Duration = Duration::from_millis(33);
const SLOW: Duration = Duration::from_millis(500);
/// Logical pixels per pixel of the blurred picture.
const REDUCE: f32 = 4.;

#[derive(Default)]
struct Jobs {
    regions: HashMap<u32, (Px, f32)>,
    walls: Option<Vec<Monitor>>,
    quit: bool,
}

pub struct Backdrops {
    jobs: Arc<(Mutex<Jobs>, Condvar)>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Backdrops {
    pub fn start(inbox: Arc<Inbox>) -> Backdrops {
        let jobs = Arc::new((Mutex::new(Jobs::default()), Condvar::new()));
        let theirs = jobs.clone();
        let join = std::thread::Builder::new().name("backdrop".into()).spawn(move || worker(&theirs, &inbox)).ok();
        Backdrops { jobs, join }
    }
    fn edit(&self, f: impl FnOnce(&mut Jobs) -> bool) {
        let mut j = self.jobs.0.lock().unwrap_or_else(|e| e.into_inner());
        if f(&mut j) {
            self.jobs.1.notify_one();
        }
    }
    /// The regions to watch from now on, in desktop pixels with their scale.
    pub fn watch(&self, regions: HashMap<u32, (Px, f32)>) {
        self.edit(|j| {
            let changed = j.regions != regions;
            j.regions = regions;
            changed
        });
    }
    /// Sends a blurred copy of Windows' wallpaper for each of these monitors.
    pub fn wallpapers(&self, monitors: Vec<Monitor>) {
        self.edit(|j| {
            j.walls = Some(monitors);
            true
        });
    }
}
impl Drop for Backdrops {
    fn drop(&mut self) {
        self.edit(|j| {
            j.quit = true;
            true
        });
        if let Some(j) = self.join.take() {
            _ = j.join();
        }
    }
}

struct Watch {
    area: Px,
    next: Instant,
    every: Duration,
    seen: u64,
}

fn worker(jobs: &(Mutex<Jobs>, Condvar), inbox: &Inbox) {
    let mut watches: HashMap<u32, Watch> = HashMap::new();
    let mut grab = Grabber::default();
    loop {
        let (regions, walls) = {
            let mut j = jobs.0.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if j.quit {
                    return;
                }
                let now = Instant::now();
                let moved = j.regions.iter().any(|(id, r)| watches.get(id).is_none_or(|w| w.area != r.0));
                let due = watches.iter().filter(|(id, _)| j.regions.contains_key(id)).map(|(_, w)| w.next).min();
                if j.walls.is_some() || moved || due.is_some_and(|d| d <= now) {
                    break;
                }
                j = match due {
                    Some(d) => jobs.1.wait_timeout(j, d - now).unwrap_or_else(|e| e.into_inner()).0,
                    None => jobs.1.wait(j).unwrap_or_else(|e| e.into_inner()),
                };
            }
            (j.regions.clone(), j.walls.take())
        };
        if let Some(monitors) = walls {
            for (name, snap) in wallpapers(&monitors) {
                inbox.send(Mail::Wall(name, snap));
            }
        }
        watches.retain(|id, _| regions.contains_key(id));
        if regions.is_empty() {
            grab = Grabber::default();
        }
        for (id, (area, scale)) in regions {
            let now = Instant::now();
            let w = watches.entry(id).or_insert(Watch { area: Px::default(), next: now, every: FAST, seen: 0 });
            if w.area == area && w.next > now {
                continue;
            }
            let moved = w.area != area;
            w.area = area;
            if let Some(img) = grab.shoot(area, scale) {
                let h = fnv(img.data());
                if h != w.seen || moved {
                    w.seen = h;
                    w.every = FAST;
                    let picture = Backdrop { image: blur_image(&img, 2), size: Size::new(area.w as f32 / scale, area.h as f32 / scale) };
                    inbox.send(Mail::Snap(id, Snap { picture, area }));
                } else {
                    w.every = (w.every * 3 / 2).min(SLOW);
                }
            } else {
                w.every = SLOW;
            }
            w.next = Instant::now() + w.every;
        }
    }
}

fn fnv(d: &[u8]) -> u64 {
    d.chunks_exact(8).fold(0xcbf2_9ce4_8422_2325, |h, c| {
        (h ^ u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]])).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Reusable screen-to-memory copy.
#[derive(Default)]
struct Grabber {
    dc: Option<MemDc>,
}
struct MemDc {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *const u8,
    cap: (i32, i32),
}
impl Drop for MemDc {
    fn drop(&mut self) {
        // SAFETY: created together in `ensure`, freed once.
        unsafe {
            SelectObject(self.dc, self.old);
            _ = DeleteObject(self.bmp.into());
            _ = DeleteDC(self.dc);
        }
    }
}
impl Grabber {
    fn ensure(&mut self, w: i32, h: i32) -> Option<&MemDc> {
        if self.dc.as_ref().is_none_or(|d| d.cap.0 < w || d.cap.1 < h) {
            let cap = ((w + 63) & !63, (h + 63) & !63);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: cap.0,
                    biHeight: -cap.1,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            // SAFETY: DC and bitmap live and die together in `MemDc`.
            unsafe {
                let mut bits = std::ptr::null_mut();
                let bmp = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
                let dc = CreateCompatibleDC(None);
                let old = SelectObject(dc, bmp.into());
                self.dc = Some(MemDc { dc, bmp, old, bits: bits.cast(), cap });
            }
        }
        self.dc.as_ref()
    }

    /// The screen area, averaged down to about one pixel per `REDUCE` logical pixels.
    fn shoot(&mut self, a: Px, scale: f32) -> Option<Image> {
        if a.is_empty() || a.w > 16384 || a.h > 16384 {
            return None;
        }
        let d = self.ensure(a.w, a.h)?;
        // SAFETY: the bitmap is at least a.w x a.h; GdiFlush completes drawing before we read it.
        let src = unsafe {
            let screen = GetDC(None);
            let ok = BitBlt(d.dc, 0, 0, a.w, a.h, Some(screen), a.x, a.y, SRCCOPY).is_ok();
            ReleaseDC(None, screen);
            _ = GdiFlush();
            if !ok {
                return None;
            }
            std::slice::from_raw_parts(d.bits, d.cap.0 as usize * a.h as usize * 4)
        };
        let f = ((REDUCE * scale).round() as usize).max(1);
        reduce(src, d.cap.0 as usize, a.w as usize, a.h as usize, f)
    }
}

/// Box-averages BGRX pixels by `f` into opaque RGBA.
fn reduce(src: &[u8], stride: usize, w: usize, h: usize, f: usize) -> Option<Image> {
    let (nw, nh) = (w.div_ceil(f), h.div_ceil(f));
    let mut out = Vec::with_capacity(nw * nh * 4);
    // Every other pixel is plenty for something that gets blurred.
    let step = if f >= 4 { 2 } else { 1 };
    for y in 0..nh {
        for x in 0..nw {
            let (mut s, mut n) = ([0u32; 3], 0);
            for yy in (y * f..((y + 1) * f).min(h)).step_by(step) {
                for xx in (x * f..((x + 1) * f).min(w)).step_by(step) {
                    let p = &src[(yy * stride + xx) * 4..][..3];
                    s[0] += p[2] as u32;
                    s[1] += p[1] as u32;
                    s[2] += p[0] as u32;
                    n += 1;
                }
            }
            let n = n.max(1);
            out.extend([(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8, 255]);
        }
    }
    Image::from_premul(nw as u32, nh as u32, out)
}

fn wallpapers(monitors: &[Monitor]) -> Vec<(String, Snap)> {
    let img = sys::wallpaper_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| Image::decode(&b, 1024));
    monitors
        .iter()
        .map(|m| {
            let size = Size::new(m.rect.w as f32 / m.scale, m.rect.h as f32 / m.scale);
            // The same reduction as live captures, so both blur alike.
            let mut c = toplark_gfx::Canvas::new(size.w / REDUCE, size.h / REDUCE, 1.);
            let b = c.bounds();
            // SAFETY: no pointers.
            let bg = unsafe { GetSysColor(COLOR_DESKTOP) };
            c.fill_rect(b, toplark_gfx::Color::hex((bg & 0xff) << 16 | (bg & 0xff00) | (bg >> 16 & 0xff)));
            if let Some(i) = &img {
                c.image_cover(i, b, 0., 1.);
            }
            let picture = Backdrop { image: blur_image(&c.to_image(), 2), size };
            (m.name.clone(), Snap { picture, area: m.rect })
        })
        .collect()
}
