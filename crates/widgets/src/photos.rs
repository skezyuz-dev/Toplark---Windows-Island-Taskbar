//! Photo widget. Pictures are read and decoded on a short-lived thread, never while drawing.
use crate::util::*;
use crate::{tile::Hit, Tile};
use toplark_gfx::*;
use toplark_model::Redraw;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

/// Seconds each picture stays.
const STAY: f32 = 15.;
const FADE: f32 = 1.2;
/// Longest side kept in memory; enough for the largest widget on a 200% display.
const MAX_PX: u32 = 1280;

type Loaded = Option<(PathBuf, Image)>;

#[derive(Default)]
pub(crate) struct Photos {
    source: String,
    current: Option<(PathBuf, Image)>,
    next: Option<(PathBuf, Image)>,
    loading: Option<Receiver<Loaded>>,
    /// Seconds the current picture has been up.
    shown: f32,
    fade: f32,
    failed: bool,
    alone: bool,
}

/// The picture after `after` by name, wrapping round; unreadable files are skipped.
fn pick(source: &Path, after: Option<&Path>) -> Loaded {
    let load = |p: &Path| Some((p.to_path_buf(), Image::decode(&std::fs::read(p).ok()?, MAX_PX)?));
    if source.is_file() {
        return load(source);
    }
    let ok = |p: &PathBuf| p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["jpg", "jpeg", "png", "webp", "bmp", "gif"].contains(&e.to_ascii_lowercase().as_str()));
    let mut files: Vec<PathBuf> = std::fs::read_dir(source).ok()?.flatten().map(|e| e.path()).filter(ok).collect();
    files.sort();
    let from = after.and_then(|a| files.iter().position(|f| f == a)).map_or(0, |i| i + 1);
    (0..files.len().min(20)).find_map(|i| load(&files[(from + i) % files.len()]))
}

impl Photos {
    fn load(&mut self) {
        let (tx, rx) = channel();
        let source = PathBuf::from(self.source.trim());
        let after = self.current.as_ref().map(|c| c.0.clone());
        let run = move || {
            let _ = tx.send(pick(&source, after.as_deref()));
        };
        if std::thread::Builder::new().name("photo".into()).spawn(run).is_ok() {
            self.loading = Some(rx);
        }
    }
    pub fn update(&mut self, dt: f32, source: &str, motion: f32) -> Redraw {
        if source != self.source {
            *self = Photos { source: source.into(), ..Default::default() };
            if !source.trim().is_empty() {
                self.load();
            }
        }
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return Redraw::In(Duration::from_millis(60)),
                got => {
                    self.loading = None;
                    match got.ok().flatten() {
                        Some(p) if self.current.as_ref().is_some_and(|c| c.0 == p.0) => self.alone = true,
                        Some(p) if self.current.is_none() => {
                            self.current = Some(p);
                            self.shown = 0.;
                            return Redraw::Now;
                        }
                        Some(p) => {
                            self.next = Some(p);
                            self.fade = 0.;
                        }
                        None => self.failed = self.current.is_none(),
                    }
                    self.shown = 0.;
                }
            }
        }
        if self.next.is_some() {
            self.fade += if motion > 0. { dt / FADE } else { 1. };
            if self.fade >= 1. {
                self.current = self.next.take();
                self.shown = 0.;
            }
            return Redraw::Now;
        }
        if self.current.is_none() || self.alone {
            return Redraw::Idle;
        }
        self.shown += dt;
        if self.shown >= STAY {
            self.load();
            return Redraw::In(Duration::from_millis(60));
        }
        Redraw::In(Duration::from_secs_f32(STAY - self.shown))
    }
}

impl Tile {
    pub(crate) fn photo(&mut self, c: &mut Canvas, r: Rect, k: &Ink) {
        let p = &self.photos;
        let Some((_, img)) = &p.current else {
            let (a, b) = if self.cfg.text.trim().is_empty() {
                ("No photos yet", "Choose a folder in Settings")
            } else if p.failed {
                ("No pictures there", "Check the folder in Settings")
            } else {
                ("Opening your photos", "")
            };
            return empty(c, r, Icon::Image, a, b, k);
        };
        // Mounted like a print: a pale border with the picture square inside it.
        c.fill_rrect(r, self.radius * 0.6, Color::hex(0xf6f0e4));
        let (q, rad) = (r.inset((r.w.min(r.h) * 0.045).clamp(4., 12.)), 1.);
        c.image_cover(img, q, rad, 1.);
        if let Some((_, n)) = &p.next {
            c.image_cover(n, q, rad, ease_in_out(p.fade));
        }
        self.hits.add(r, Hit::Area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walks_a_folder_and_survives_bad_files() {
        let dir = std::env::temp_dir().join(format!("toplark-photos-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut c = Canvas::new(8., 8., 1.);
        c.fill_rect(c.bounds(), Color::WHITE);
        c.save_png(dir.join("a.png")).unwrap();
        std::fs::write(dir.join("b.png"), b"not a picture").unwrap();
        c.save_png(dir.join("c.png")).unwrap();
        let a = pick(&dir, None).unwrap().0;
        assert!(a.ends_with("a.png"));
        let next = pick(&dir, Some(&a)).unwrap().0;
        assert!(next.ends_with("c.png"));
        assert!(pick(&dir, Some(&next)).unwrap().0.ends_with("a.png"));
        assert!(pick(&dir.join("missing"), None).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn idle_without_a_folder() {
        let mut p = Photos::default();
        assert_eq!(p.update(0.1, "", 1.), Redraw::Idle);
    }
}
