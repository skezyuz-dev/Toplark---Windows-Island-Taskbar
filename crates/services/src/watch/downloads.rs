//! Browsers download into a partial file and rename it at the end. Its growth is the speed, its
//! disappearance next to a finished file is the end. They do not say how large it will be.
use crate::shared::{toast, Shared};
use toplark_model::{Action, Download, Update};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const PARTIAL: [&str; 5] = ["crdownload", "part", "partial", "opdownload", "tmp"];
/// A partial file that has stopped growing is a paused or forgotten download.
const STALLED: Duration = Duration::from_secs(45);
const KEEP_DONE: Duration = Duration::from_secs(10 * 60);

struct Partial {
    name: String,
    size: u64,
    seen: Instant,
    grew: Option<Instant>,
    speed: f64,
}
pub struct Downloads {
    dir: PathBuf,
    changed: Option<SystemTime>,
    known: Option<HashSet<OsString>>,
    partial: HashMap<PathBuf, Partial>,
    done: Vec<(Instant, Download)>,
    sent: Vec<Download>,
}

fn size(p: &Path) -> Option<u64> {
    // Not the size in the folder listing: Windows updates that one late.
    fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len())
}
fn is_partial(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| PARTIAL.contains(&e.to_lowercase().as_str()))
}
/// What the file will be called, as far as its partial name tells.
fn title(p: &Path, others: &[PathBuf]) -> String {
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // Firefox adds random letters and keeps an empty file under the real name.
    if p.extension().is_some_and(|e| e == "part") {
        let ext = Path::new(&stem).extension().map(|e| e.to_owned());
        let real = others.iter().find(|o| !is_partial(o) && o.extension().map(|e| e.to_owned()) == ext && size(o) == Some(0));
        if let Some(n) = real.and_then(|r| r.file_name()) {
            return n.to_string_lossy().into_owned();
        }
    }
    if stem.is_empty() || stem.starts_with("Unconfirmed ") { "Download".into() } else { stem }
}

impl Downloads {
    pub fn new(dir: &Path) -> Downloads {
        Downloads { dir: dir.to_path_buf(), changed: None, known: None, partial: HashMap::new(), done: vec![], sent: vec![] }
    }
    /// Whether something is being downloaded.
    pub fn look(&mut self, shared: &Shared, popup: bool) -> bool {
        let now = Instant::now();
        let changed = fs::metadata(&self.dir).and_then(|m| m.modified()).ok();
        if changed != self.changed || self.known.is_none() {
            self.changed = changed;
            for d in self.list(now) {
                if popup {
                    shared.tx.send(toast("Download finished", d.name.clone(), 5.));
                }
                shared.notify("Downloads", "Download finished", &d.name, Some(Action::OpenLocation(d.path.to_string_lossy().into_owned())));
                self.done.push((now, d));
            }
        }
        for (path, p) in &mut self.partial {
            let Some(n) = size(path) else { continue };
            let dt = now.duration_since(p.seen).as_secs_f64();
            if n > p.size {
                p.grew = Some(now);
            }
            if dt > 0.2 {
                let v = n.saturating_sub(p.size) as f64 / dt;
                p.speed = if p.speed == 0. { v } else { p.speed * 0.6 + v * 0.4 };
                (p.size, p.seen) = (n, now);
            }
        }
        self.done.retain(|(t, d)| t.elapsed() < KEEP_DONE && d.path.exists());
        self.done.drain(..self.done.len().saturating_sub(5));
        let running = self.partial.iter().filter(|(_, p)| p.grew.is_some_and(|g| g.elapsed() < STALLED));
        let mut list: Vec<Download> = running.map(|(path, p)| Download { name: p.name.clone(), done: p.size, total: None, speed: p.speed, finished: false, path: path.clone() }).collect();
        list.sort_by(|a, b| a.path.cmp(&b.path));
        let active = !list.is_empty();
        list.extend(self.done.iter().rev().map(|(_, d)| d.clone()));
        if list != self.sent {
            shared.tx.send(Update::Downloads(list.clone()));
            self.sent = list;
        }
        active
    }
    /// Reads the folder; returns the downloads that ended since last time.
    fn list(&mut self, now: Instant) -> Vec<Download> {
        let files: Vec<PathBuf> = fs::read_dir(&self.dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        let names: HashSet<OsString> = files.iter().filter_map(|p| p.file_name().map(|n| n.to_owned())).collect();
        let first = self.known.is_none();
        let old = self.known.replace(names).unwrap_or_default();
        let is_new = |p: &Path| p.file_name().is_some_and(|n| !old.contains(n));

        let mut ended = vec![];
        let mut taken: HashSet<PathBuf> = HashSet::new();
        let gone: Vec<PathBuf> = self.partial.keys().filter(|p| !files.contains(p)).cloned().collect();
        for path in gone {
            let Some(p) = self.partial.remove(&path) else { continue };
            // Its own name without the ending, or a new file that is at least as large.
            let fits = |f: &&PathBuf| !is_partial(f) && size(f).is_some_and(|n| n > 0 && n >= p.size);
            let own = [path.with_extension(""), self.dir.join(&p.name)];
            let end = own.iter().find(fits).or_else(|| files.iter().filter(|f| is_new(f) && !taken.contains(*f)).find(fits));
            // A renamed partial file ("Unconfirmed 1" gets its name) goes on; otherwise it was cancelled.
            if let Some(f) = end {
                taken.insert(f.clone());
                let n = size(f).unwrap_or(p.size);
                let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(p.name);
                // Programs use .tmp for much else; those only count when they were seen growing.
                if p.grew.is_some() || !path.extension().is_some_and(|e| e == "tmp") {
                    ended.push(Download { name, done: n, total: Some(n), speed: 0., finished: true, path: f.clone() });
                }
            }
        }
        for f in files.iter().filter(|f| is_partial(f)) {
            let name = title(f, &files);
            let tmp = f.extension().is_some_and(|e| e == "tmp");
            let fresh = !first && !tmp;
            let p = self.partial.entry(f.clone()).or_insert_with(|| Partial { name: String::new(), size: size(f).unwrap_or(0), seen: now, grew: fresh.then_some(now), speed: 0. });
            if p.name.is_empty() || name != "Download" {
                p.name = name;
            }
        }
        ended
    }
}

/// How long a video must stop growing to count as finished.
const SETTLED: Duration = Duration::from_secs(12);
const RENDERED: [&str; 12] = ["mp4", "mov", "mkv", "avi", "webm", "mxf", "m4v", "wmv", "mp3", "wav", "flac", "gif"];

/// Tells when a video editor has finished writing into the folder the user has chosen.
#[derive(Default)]
pub struct Renders {
    dir: Option<PathBuf>,
    files: HashMap<PathBuf, (u64, Option<Instant>)>,
}
impl Renders {
    pub fn look(&mut self, shared: &Shared, dir: Option<&str>) {
        for f in self.settled(dir.filter(|d| !d.is_empty()).map(PathBuf::from), SETTLED) {
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            shared.tx.send(toast("Render finished", name.clone(), 8.));
            shared.notify("Renders", "Render finished", &name, Some(Action::OpenLocation(f.to_string_lossy().into_owned())));
        }
    }
    fn settled(&mut self, dir: Option<PathBuf>, after: Duration) -> Vec<PathBuf> {
        let first = dir != self.dir;
        if first {
            self.files.clear();
            self.dir = dir;
        }
        let Some(dir) = &self.dir else { return vec![] };
        let mut out = vec![];
        let mut present = HashSet::new();
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if !p.extension().and_then(|e| e.to_str()).is_some_and(|e| RENDERED.contains(&e.to_lowercase().as_str())) {
                continue;
            }
            present.insert(p.clone());
            let busy = self.files.get(&p).is_none_or(|f| f.1.is_some());
            let n = if busy { size(&p) } else { e.metadata().ok().map(|m| m.len()) }.unwrap_or(0);
            let new = (n, (!first).then(Instant::now));
            let f = self.files.entry(p.clone()).or_insert(new);
            if f.0 != n {
                *f = (n, Some(Instant::now()));
            } else if n > 0 && f.1.is_some_and(|t| t.elapsed() >= after) {
                f.1 = None;
                out.push(p);
            }
        }
        self.files.retain(|p, _| present.contains(p));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(d: &Path, n: &str, size: usize) {
        fs::write(d.join(n), vec![1; size]).unwrap();
    }

    #[test]
    fn finished_and_cancelled() {
        let dir = crate::store::temp_dir("downloads");
        put(&dir, "old.crdownload", 5);
        let mut d = Downloads::new(&dir);
        let now = Instant::now();
        assert!(d.list(now).is_empty());
        assert!(d.partial.values().all(|p| p.grew.is_none()), "a leftover is not a download");

        put(&dir, "Unconfirmed 12.crdownload", 10);
        put(&dir, "film.mkv.crdownload", 10);
        put(&dir, "setup.exe", 0);
        put(&dir, "k3J.exe.part", 10);
        d.list(now);
        let mut names: Vec<_> = d.partial.values().filter(|p| p.grew.is_some()).map(|p| p.name.clone()).collect();
        names.sort();
        assert_eq!(names, ["Download", "film.mkv", "setup.exe"]);

        fs::remove_file(dir.join("film.mkv.crdownload")).unwrap();
        assert!(d.list(now).is_empty(), "cancelled");
        fs::rename(dir.join("Unconfirmed 12.crdownload"), dir.join("report.pdf")).unwrap();
        fs::rename(dir.join("k3J.exe.part"), dir.join("setup.exe")).unwrap();
        let mut done: Vec<_> = d.list(now).into_iter().map(|d| (d.name, d.done)).collect();
        done.sort();
        assert_eq!(done, [("report.pdf".to_string(), 10), ("setup.exe".to_string(), 10)]);
    }

    #[test]
    fn renders_that_settle() {
        let dir = crate::store::temp_dir("renders");
        put(&dir, "old.mp4", 5);
        let mut r = Renders::default();
        let some = || Some(dir.clone());
        assert!(r.settled(some(), Duration::ZERO).is_empty());
        put(&dir, "new.mp4", 5);
        put(&dir, "notes.txt", 5);
        assert!(r.settled(some(), Duration::from_secs(9)).is_empty());
        put(&dir, "new.mp4", 9);
        assert!(r.settled(some(), Duration::ZERO).is_empty(), "still growing");
        assert_eq!(r.settled(some(), Duration::ZERO), [dir.join("new.mp4")]);
        assert!(r.settled(some(), Duration::ZERO).is_empty(), "once");
        assert!(r.settled(None, Duration::ZERO).is_empty());
    }
}
