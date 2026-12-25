//! Clipboard history.
//!
//! What reaches the disk:
//! * with a [`Protect`] (Windows: DPAPI), the whole history and its pictures, sealed;
//! * without one, only what the user pinned, in the clear. Everything else lives in memory. Pictures
//!   are too large for that, so unpinned ones sit in a folder that is emptied on exit and on start.
//!
//! `keep_after_restart = false` limits both cases to pinned items.
use crate::store;
use crate::Protect;
use chrono::{DateTime, Local};
use toplark_gfx::Image;
use toplark_model::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const THUMB: u32 = 320;
/// A copied novel is history; a copied database dump is not.
const MAX_TEXT: usize = 4 << 20;
const MAX_IMAGE: usize = 64 << 20;
/// Unpinned pictures together; the oldest go first.
const IMAGE_BUDGET: u64 = 384 << 20;

/// The pictures of the history. Shared with the UI thread, which reads one when it is pasted.
pub struct Pictures {
    dir: PathBuf,
    protect: Option<Arc<dyn Protect + Send + Sync>>,
}
impl Pictures {
    pub fn new(data_dir: &Path, protect: Option<Arc<dyn Protect + Send + Sync>>) -> Pictures {
        Pictures { dir: data_dir.join("clips"), protect }
    }
    fn path(&self, id: u64, thumb: bool, sealed: bool) -> PathBuf {
        self.dir.join(format!("{id}{}.{}", if thumb { "-small" } else { "" }, if sealed { "bin" } else { "png" }))
    }
    fn save(&self, id: u64, thumb: bool, png: &[u8]) -> bool {
        let (body, sealed) = match &self.protect {
            Some(p) => match p.seal(png) {
                Some(b) => (std::borrow::Cow::Owned(b), true),
                None => return false,
            },
            None => (png.into(), false),
        };
        store::write_atomic(&self.path(id, thumb, sealed), &body).is_ok()
    }
    fn read(&self, id: u64, thumb: bool) -> Option<Vec<u8>> {
        if let Some(p) = &self.protect {
            if let Some(b) = std::fs::read(self.path(id, thumb, true)).ok().and_then(|b| p.open(&b)) {
                return Some(b);
            }
        }
        std::fs::read(self.path(id, thumb, false)).ok()
    }
    pub fn png(&self, id: u64) -> Option<Vec<u8>> {
        self.read(id, false)
    }
    fn remove(&self, id: u64) {
        for (t, s) in [(false, false), (false, true), (true, false), (true, true)] {
            let _ = std::fs::remove_file(self.path(id, t, s));
        }
    }
    /// Deletes pictures that belong to no item in `keep`.
    fn sweep(&self, keep: &[u64]) {
        for e in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let digits = name.find(|c: char| !c.is_ascii_digit()).unwrap_or(name.len());
            if !name[..digits].parse().is_ok_and(|id: u64| keep.contains(&id)) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Text(String),
    Link(String),
    Image { w: u32, h: u32 },
    Files(Vec<PathBuf>),
}
#[derive(Serialize, Deserialize)]
struct Record {
    id: u64,
    data: Kind,
    pinned: bool,
    time: DateTime<Local>,
    source: String,
    #[serde(default)]
    hash: u64,
    #[serde(default)]
    bytes: u64,
}

struct Item {
    clip: Clip,
    /// Of the picture, to recognise it when it is copied again.
    hash: u64,
    bytes: u64,
}

pub struct Clips {
    dir: PathBuf,
    pub cfg: ClipboardConfig,
    protect: Option<Arc<dyn Protect + Send + Sync>>,
    pictures: Arc<Pictures>,
    items: Vec<Item>,
    next: u64,
}

pub fn classify(text: String) -> ClipData {
    let t = text.trim();
    let low = t.get(..8).unwrap_or(t).to_ascii_lowercase();
    let link = (low.starts_with("http://") || low.starts_with("https://") || low.starts_with("www."))
        && t.len() < 4096
        && t.contains('.')
        && !t.contains(char::is_whitespace);
    if link { ClipData::Link(t.to_string()) } else { ClipData::Text(text) }
}

/// "C:\Apps\KeePass.EXE", "KeePass" and "keepass.exe" are the same program.
fn program(s: &str) -> String {
    let s = s.rsplit(['\\', '/']).next().unwrap_or(s).trim().to_lowercase();
    s.strip_suffix(".exe").map(String::from).unwrap_or(s)
}

impl Clips {
    pub fn load(dir: &Path, cfg: ClipboardConfig, protect: Option<Arc<dyn Protect + Send + Sync>>, pictures: Arc<Pictures>) -> Clips {
        let mut c = Clips { dir: dir.into(), cfg, protect, pictures, items: vec![], next: 1 };
        let mut records: Vec<Record> = vec![];
        if let Some(p) = &c.protect {
            let path = c.sealed();
            if let Some(b) = store::read(&path) {
                match p.open(&b).and_then(|b| serde_json::from_slice(&b).ok()) {
                    Some(r) => records = r,
                    None => store::set_aside(&path),
                }
            }
        }
        // Also read with protection on: pins saved before protection was available.
        for r in store::load_json::<Vec<Record>>(&c.plain()).unwrap_or_default() {
            if !records.iter().any(|x| x.id == r.id) {
                records.push(r);
            }
        }
        for r in records {
            let data = match r.data {
                Kind::Text(t) => ClipData::Text(t),
                Kind::Link(t) => ClipData::Link(t),
                Kind::Files(f) => ClipData::Files(f),
                Kind::Image { w, h } => match c.pictures.read(r.id, true).and_then(|b| Image::decode(&b, THUMB)) {
                    Some(thumb) => ClipData::Image { thumb, w, h },
                    None => continue,
                },
            };
            c.next = c.next.max(r.id + 1);
            c.items.push(Item { clip: Clip { id: r.id, data, pinned: r.pinned, time: r.time, source: r.source }, hash: r.hash, bytes: r.bytes });
        }
        c.items.sort_by_key(|i| std::cmp::Reverse(i.clip.time));
        c.pictures.sweep(&c.items.iter().map(|i| i.clip.id).collect::<Vec<_>>());
        c
    }
    fn sealed(&self) -> PathBuf {
        self.dir.join("clips.dat")
    }
    fn plain(&self) -> PathBuf {
        self.dir.join("clips.json")
    }

    pub fn list(&self) -> Vec<Clip> {
        self.items.iter().map(|i| i.clip.clone()).collect()
    }

    /// Files a new copy. Returns whether the list changed.
    pub fn add(&mut self, data: ClipData, png: Option<Vec<u8>>, source: String, now: DateTime<Local>) -> bool {
        let from = program(&source);
        if !self.cfg.enabled || (!from.is_empty() && self.cfg.ignore_apps.iter().any(|a| program(a) == from)) {
            return false;
        }
        let data = match data {
            ClipData::Text(t) if t.trim().is_empty() || t.len() > MAX_TEXT => return false,
            ClipData::Text(t) | ClipData::Link(t) => classify(t),
            ClipData::Files(f) if f.is_empty() => return false,
            d => d,
        };
        let (hash, bytes) = png.as_ref().map_or((0, 0), |p| (store::hash64(p), p.len() as u64));
        let same = |i: &Item| match (&i.clip.data, &data) {
            (ClipData::Text(a) | ClipData::Link(a), ClipData::Text(b) | ClipData::Link(b)) => a == b,
            (ClipData::Files(a), ClipData::Files(b)) => a == b,
            (ClipData::Image { w, h, .. }, ClipData::Image { w: w2, h: h2, .. }) => hash != 0 && (i.hash, w, h) == (hash, w2, h2),
            _ => false,
        };
        if let Some(i) = self.items.iter().position(same) {
            let mut item = self.items.remove(i);
            item.clip.time = now;
            item.clip.source = source;
            self.items.insert(0, item);
            return true;
        }
        let id = self.next;
        let data = match (data, png) {
            (ClipData::Image { w, h, .. }, Some(png)) => {
                // The bytes, not the sender, decide what the picture looks like.
                if png.len() > MAX_IMAGE {
                    return false;
                }
                let Some(thumb) = Image::decode(&png, THUMB) else { return false };
                let small = thumb.to_png().unwrap_or_default();
                if !self.pictures.save(id, false, &png) || !self.pictures.save(id, true, &small) {
                    self.pictures.remove(id);
                    return false;
                }
                ClipData::Image { thumb, w, h }
            }
            (ClipData::Image { .. }, None) => return false,
            (d, _) => d,
        };
        self.next += 1;
        self.items.insert(0, Item { clip: Clip { id, data, pinned: false, time: now, source }, hash, bytes });
        self.trim();
        true
    }

    fn trim(&mut self) {
        let max = self.cfg.max_items.clamp(5, 2000);
        let (mut n, mut bytes) = (0, 0);
        let pictures = self.pictures.clone();
        self.items.retain(|i| {
            if i.clip.pinned {
                return true;
            }
            let picture = matches!(i.clip.data, ClipData::Image { .. });
            bytes += i.bytes;
            let keep = n < max && !(picture && bytes > IMAGE_BUDGET);
            if keep {
                n += 1;
            } else {
                pictures.remove(i.clip.id);
            }
            keep
        });
    }
    pub fn set_config(&mut self, cfg: ClipboardConfig) -> bool {
        self.cfg = cfg;
        let n = self.items.len();
        self.trim();
        n != self.items.len()
    }
    pub fn pin(&mut self, id: u64, on: bool) {
        if let Some(i) = self.items.iter_mut().find(|i| i.clip.id == id) {
            i.clip.pinned = on;
        }
        self.trim();
    }
    pub fn delete(&mut self, id: u64) {
        self.items.retain(|i| i.clip.id != id);
        self.pictures.remove(id);
    }
    pub fn clear(&mut self) {
        let pictures = self.pictures.clone();
        self.items.retain(|i| {
            if !i.clip.pinned {
                pictures.remove(i.clip.id);
            }
            i.clip.pinned
        });
    }

    fn lasting(&self, i: &Item) -> bool {
        i.clip.pinned || (self.protect.is_some() && self.cfg.keep_after_restart)
    }
    pub fn save(&self) {
        let records: Vec<Record> = self
            .items
            .iter()
            .filter(|i| self.lasting(i))
            .map(|i| Record {
                id: i.clip.id,
                data: match &i.clip.data {
                    ClipData::Text(t) => Kind::Text(t.clone()),
                    ClipData::Link(t) => Kind::Link(t.clone()),
                    ClipData::Files(f) => Kind::Files(f.clone()),
                    ClipData::Image { w, h, .. } => Kind::Image { w: *w, h: *h },
                },
                pinned: i.clip.pinned,
                time: i.clip.time,
                source: i.clip.source.clone(),
                hash: i.hash,
                bytes: i.bytes,
            })
            .collect();
        match &self.protect {
            Some(p) => {
                let Some(b) = serde_json::to_vec(&records).ok().and_then(|j| p.seal(&j)) else { return };
                if store::write_atomic(&self.sealed(), &b).is_ok() {
                    let _ = std::fs::remove_file(self.plain());
                }
            }
            None => {
                let _ = store::save_json(&self.plain(), &records);
            }
        }
    }
    /// On exit: nothing that will not come back stays on the disk.
    pub fn close(&self) {
        self.save();
        self.pictures.sweep(&self.items.iter().filter(|i| self.lasting(i)).map(|i| i.clip.id).collect::<Vec<_>>());
    }
}

/// Fills in `{date}`, `{time}` and `{clipboard}`. What it inserts is not expanded again.
pub fn expand_snippet(text: &str, clipboard: &str, now: DateTime<Local>, h24: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(r) = rest.strip_prefix("{date}") {
            out.push_str(&now.format("%Y-%m-%d").to_string());
            rest = r;
        } else if let Some(r) = rest.strip_prefix("{time}") {
            out.push_str(&super::when::clock_text(now.naive_local(), h24));
            rest = r;
        } else if let Some(r) = rest.strip_prefix("{clipboard}") {
            out.push_str(clipboard);
            rest = r;
        } else {
            out.push('{');
            rest = &rest[1..];
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    /// Not encryption, but enough to see whether plain bytes reach the disk.
    struct Flip;
    impl Protect for Flip {
        fn seal(&self, b: &[u8]) -> Option<Vec<u8>> {
            Some(std::iter::once(7).chain(b.iter().map(|b| b ^ 0x55)).collect())
        }
        fn open(&self, b: &[u8]) -> Option<Vec<u8>> {
            b.strip_prefix(&[7]).map(|b| b.iter().map(|b| b ^ 0x55).collect())
        }
    }
    fn open(dir: &Path, sealed: bool) -> Clips {
        let p: Option<Arc<dyn Protect + Send + Sync>> = sealed.then(|| Arc::new(Flip) as _);
        Clips::load(dir, ClipboardConfig { max_items: 5, ..Default::default() }, p.clone(), Arc::new(Pictures::new(dir, p)))
    }
    fn text(c: &mut Clips, t: &str) -> bool {
        c.add(ClipData::Text(t.into()), None, "notepad.exe".into(), Local::now())
    }
    fn words(c: &Clips) -> Vec<String> {
        c.list()
            .iter()
            .map(|c| match &c.data {
                ClipData::Text(t) => t.clone(),
                ClipData::Link(t) => format!("<{t}>"),
                ClipData::Image { w, h, .. } => format!("{w}x{h}"),
                ClipData::Files(f) => format!("{} files", f.len()),
            })
            .collect()
    }
    fn picture(seed: u8) -> (ClipData, Option<Vec<u8>>) {
        let img = Image::from_rgba(8, 4, (0..8 * 4 * 4).map(|i| if i % 4 == 3 { 255 } else { i as u8 ^ seed }).collect()).unwrap();
        let png = img.to_png();
        (ClipData::Image { thumb: img, w: 8, h: 4 }, png)
    }
    fn leaks(dir: &Path, needle: &str) -> bool {
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                if e.path().is_dir() {
                    stack.push(e.path());
                } else if std::fs::read(e.path()).unwrap().windows(needle.len()).any(|w| w == needle.as_bytes()) {
                    return true;
                }
            }
        }
        false
    }

    #[test]
    fn order_duplicates_limit_and_ignored_apps() {
        let d = store::temp_dir("clips");
        let mut c = open(&d, false);
        for t in ["one", "two", " https://example.com/a?b=1 ", "one"] {
            assert!(text(&mut c, t));
        }
        assert_eq!(words(&c), ["one", "<https://example.com/a?b=1>", "two"]);
        assert!(!c.add(ClipData::Text("hunter2".into()), None, r"C:\Apps\KeePass.EXE".into(), Local::now()));
        assert!(!text(&mut c, "  \n"));
        c.pin(1, true);
        for i in 0..9 {
            text(&mut c, &format!("n{i}"));
        }
        assert_eq!(words(&c), ["n8", "n7", "n6", "n5", "n4", "one"]);
        c.clear();
        assert_eq!(words(&c), ["one"]);
        c.cfg.enabled = false;
        assert!(!text(&mut c, "x"));
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn protected_history_comes_back_and_is_never_in_the_clear() {
        let d = store::temp_dir("clips");
        let mut c = open(&d, true);
        text(&mut c, "secret words");
        let (i, png) = picture(0);
        assert!(c.add(i, png.clone(), "paint.exe".into(), Local::now()));
        let (i, _) = picture(0);
        assert!(c.add(i, png.clone(), "paint.exe".into(), Local::now()), "the same picture moves up");
        c.close();
        assert!(!leaks(&d, "secret words") && !leaks(&d, "PNG"));
        let c = open(&d, true);
        assert_eq!(words(&c), ["8x4", "secret words"]);
        assert_eq!(c.pictures.png(c.list()[0].id), png);
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn without_protection_only_pins_are_kept() {
        let d = store::temp_dir("clips");
        let mut c = open(&d, false);
        text(&mut c, "private thing");
        text(&mut c, "address");
        for s in [1, 2] {
            let (i, png) = picture(s);
            c.add(i, png, "paint.exe".into(), Local::now());
        }
        c.pin(2, true);
        c.pin(3, true);
        assert!(c.pictures.png(4).is_some());
        c.close();
        assert!(!leaks(&d, "private thing"));
        let c = open(&d, true);
        assert_eq!(words(&c), ["8x4", "address"]);
        assert!(c.pictures.png(3).is_some() && c.pictures.png(4).is_none());
        // From now on it is sealed, and the readable file is gone.
        c.save();
        assert!(!leaks(&d, "address"));
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn damaged_history_does_not_stop_the_start() {
        let d = store::temp_dir("clips");
        std::fs::write(d.join("clips.dat"), b"garbage").unwrap();
        std::fs::write(d.join("clips.json"), b"[{]").unwrap();
        assert!(open(&d, true).list().is_empty());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "both kept aside");
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn snippets_expand_once() {
        let t = Local.with_ymd_and_hms(2026, 3, 4, 17, 5, 0).unwrap();
        assert_eq!(expand_snippet("{date} {time} {x} {clipboard}{", "{date}", t, false), "2026-03-04 5:05 pm {x} {date}{");
    }
}
