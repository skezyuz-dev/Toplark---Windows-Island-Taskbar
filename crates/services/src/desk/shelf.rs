//! The file shelf: paths only, the files stay where they are.
use crate::store;
use toplark_gfx::Image;
use toplark_model::ShelfItem;
use std::path::{Path, PathBuf};

const THUMB: u32 = 256;
const MAX_ITEMS: usize = 200;

pub struct Shelf {
    file: PathBuf,
    pub items: Vec<ShelfItem>,
}
impl Shelf {
    pub fn load(dir: &Path) -> Shelf {
        let file = dir.join("shelf.json");
        let paths: Vec<PathBuf> = store::load_json(&file).unwrap_or_default();
        let mut s = Shelf { file, items: vec![] };
        s.add(paths);
        s
    }
    pub fn save(&self) {
        let _ = store::save_json(&self.file, &self.items.iter().map(|i| &i.path).collect::<Vec<_>>());
    }
    /// Returns the paths that were new; files that do not exist are skipped.
    pub fn add(&mut self, paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut new = vec![];
        for path in paths {
            if self.items.len() >= MAX_ITEMS || self.items.iter().any(|i| i.path == path) {
                continue;
            }
            let Ok(m) = std::fs::metadata(&path) else { continue };
            self.items.push(ShelfItem { path: path.clone(), is_dir: m.is_dir(), size: if m.is_dir() { 0 } else { m.len() }, thumb: None });
            new.push(path);
        }
        new
    }
    pub fn details(&mut self, path: &Path, size: Option<u64>, thumb: Option<Image>) {
        if let Some(i) = self.items.iter_mut().find(|i| i.path == path) {
            i.size = size.unwrap_or(i.size);
            i.thumb = thumb.or(i.thumb.take());
        }
    }
}

/// The slow part of adding a file, for a background thread: folder size, small picture.
pub fn inspect(path: &Path) -> (Option<u64>, Option<Image>) {
    if path.is_dir() {
        return (Some(folder_size(path)), None);
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let picture = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico");
    let small = std::fs::metadata(path).is_ok_and(|m| m.len() < 64 << 20);
    let thumb = (picture && small).then(|| std::fs::read(path).ok().and_then(|b| Image::decode(&b, THUMB))).flatten();
    (None, thumb)
}
/// Stops counting after 20 000 entries: a rough number now beats an exact one in a minute.
fn folder_size(path: &Path) -> u64 {
    let (mut stack, mut total, mut left) = (vec![path.to_path_buf()], 0u64, 20_000);
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            left -= 1;
            if left == 0 {
                return total;
            }
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => total += m.len(),
                Err(_) => {}
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_what_still_exists() {
        let d = store::temp_dir("shelf");
        let (a, b) = (d.join("a.txt"), d.join("sub"));
        std::fs::write(&a, "12345").unwrap();
        std::fs::create_dir(&b).unwrap();
        std::fs::write(b.join("x"), "123").unwrap();
        let mut s = Shelf::load(&d);
        assert_eq!(s.add(vec![a.clone(), b.clone(), a.clone(), d.join("nope")]).len(), 2);
        assert_eq!((s.items[0].size, inspect(&b).0), (5, Some(3)));
        s.save();
        std::fs::remove_file(&a).unwrap();
        assert_eq!(Shelf::load(&d).items.iter().map(|i| &i.path).collect::<Vec<_>>(), [&b]);
        let _ = std::fs::remove_dir_all(d);
    }
}
