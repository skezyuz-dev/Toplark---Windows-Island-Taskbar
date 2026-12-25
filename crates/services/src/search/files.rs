//! A list of the user's own files, by name only. Built in the background and kept in memory.
use super::rank::Name;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Entry {
    pub path: PathBuf,
    pub name: Name,
    pub dir: bool,
}
impl Entry {
    pub fn new(path: PathBuf, dir: bool) -> Option<Entry> {
        let name = path.file_name()?.to_string_lossy().into_owned();
        Some(Entry { name: Name::new(&name), path, dir })
    }
}

const MAX_FILES: usize = 20_000;
const MAX_DEPTH: usize = 7;
/// A folder with more than this is a data dump; its first files stand for the rest.
const MAX_PER_FOLDER: usize = 2_000;
const MAX_TIME: Duration = Duration::from_secs(20);

fn skipped(name: &str) -> bool {
    name.starts_with(['.', '$', '~'])
        || matches!(name.to_ascii_lowercase().as_str(), "node_modules" | "target" | "appdata" | "__pycache__" | "venv" | "desktop.ini" | "thumbs.db")
}
#[cfg(windows)]
fn hidden(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // Hidden or system. Junctions count as links here: the old "My Music" ones lead in circles.
    // OneDrive files are not links, and reading a name does not download them.
    m.file_attributes() & (0x2 | 0x4) != 0 || m.file_type().is_symlink()
}
#[cfg(not(windows))]
fn hidden(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

/// Breadth first, so what lies near the top is found even when the limit is reached.
pub fn walk(roots: &[PathBuf]) -> Vec<Entry> {
    let start = Instant::now();
    let mut out = vec![];
    let mut queue: VecDeque<(PathBuf, usize)> = roots.iter().map(|r| (r.clone(), 0)).collect();
    while let Some((dir, depth)) = queue.pop_front() {
        for e in list(&dir) {
            if out.len() >= MAX_FILES || start.elapsed() > MAX_TIME {
                return out;
            }
            let Ok(m) = e.metadata() else { continue };
            if hidden(&m) || skipped(&e.file_name().to_string_lossy()) {
                continue;
            }
            if m.is_dir() && depth + 1 < MAX_DEPTH {
                queue.push_back((e.path(), depth + 1));
            }
            out.extend(Entry::new(e.path(), m.is_dir()));
        }
        // Stay out of the way of whatever else the disk is doing.
        std::thread::sleep(Duration::from_millis(1));
    }
    out
}
fn list(dir: &Path) -> impl Iterator<Item = std::fs::DirEntry> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().take(MAX_PER_FOLDER)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skips_what_nobody_searches_for() {
        let d = crate::store::temp_dir("walk");
        for p in ["a/Report.pdf", "a/node_modules/x.js", ".git/config", "b/c/d/deep.txt"] {
            let p = d.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        let mut v: Vec<String> = walk(&[d.clone(), d.join("missing")]).iter().map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned()).collect();
        v.sort();
        assert_eq!(v, ["Report.pdf", "a", "b", "c", "d", "deep.txt"]);
        let _ = std::fs::remove_dir_all(d);
    }
}
