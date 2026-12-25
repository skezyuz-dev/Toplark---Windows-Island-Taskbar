//! Search for Start and the palette. Runs on its own thread; only the newest query is answered.
mod calc;
mod files;
mod quick;
mod rank;
mod table;
#[cfg(test)]
mod tests;
mod units;

use crate::desk::clips::expand_snippet;
use crate::shared::{spawn, Shared, Slot};
use crate::store;
use files::Entry;
use toplark_gfx::Image;
use toplark_model::*;
use rank::{fold, score, Name};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum Msg {
    Query(String),
    Apps(Vec<App>),
    Recent(Vec<PathBuf>),
    Launched(String),
}

/// Walking the folders again is only worth it when someone searches and the list is old.
const FILES_AGE: Duration = Duration::from_secs(10 * 60);

struct Index {
    apps: Vec<(Name, App)>,
    recent: Vec<Entry>,
    files: Arc<Vec<Entry>>,
    places: Vec<(Name, Name, &'static table::Entry)>,
    commands: Vec<(Name, Name, &'static str, Action)>,
    /// How often each app was opened.
    uses: HashMap<String, u32>,
}

pub fn run(shared: Arc<Shared>, rx: Receiver<Msg>) {
    let mut ix = Index::new();
    let uses_file = shared.dir.join("app-uses.json");
    ix.uses = store::load_json(&uses_file).unwrap_or_default();
    let files: Arc<Slot<Arc<Vec<Entry>>>> = Arc::new(Slot::new(Default::default()));
    let mut walked = refresh_files(&shared, &files, Duration::from_secs(4));
    while let Ok(first) = rx.recv() {
        let mut query = None;
        // Take everything that is waiting: letters typed meanwhile replace the query.
        for m in std::iter::once(first).chain(std::iter::from_fn(|| rx.try_recv().ok())) {
            match m {
                Msg::Query(q) => query = Some(q),
                Msg::Apps(a) => ix.set_apps(a),
                Msg::Recent(r) => ix.recent = r.into_iter().take(200).filter_map(|p| Entry::new(p, false)).collect(),
                Msg::Launched(id) => {
                    if ix.apps.iter().any(|a| a.1.id == id) {
                        *ix.uses.entry(id).or_default() += 1;
                        let _ = store::save_json(&uses_file, &ix.uses);
                    }
                }
            }
        }
        if let Some(q) = query {
            if walked.elapsed() > FILES_AGE {
                walked = refresh_files(&shared, &files, Duration::ZERO);
            }
            ix.files = files.get();
            let items = ix.search(&q, &shared);
            shared.tx.send(Update::Search(SearchResults { query: q, items }));
        }
    }
}

fn refresh_files(shared: &Shared, slot: &Arc<Slot<Arc<Vec<Entry>>>>, delay: Duration) -> Instant {
    let f = &shared.folders;
    let roots: Vec<PathBuf> = f.desktop.iter().chain(&f.documents).chain([&f.downloads]).cloned().collect();
    let slot = slot.clone();
    spawn("toplark-files", move || {
        std::thread::sleep(delay);
        slot.set(Arc::new(files::walk(&roots)));
    });
    Instant::now()
}

fn item(kind: SearchKind, title: impl Into<String>, subtitle: impl Into<String>, icon: Option<Image>, action: Action) -> SearchItem {
    SearchItem { title: title.into(), subtitle: subtitle.into(), kind, icon, action }
}

/// The best `n`, best first. Order among equals stays as it was.
fn top<T>(mut v: Vec<(f32, T)>, n: usize) -> Vec<(f32, T)> {
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.truncate(n);
    v
}
/// The name counts fully, a keyword a little less.
fn either(q: &str, name: &Name, words: &Name) -> Option<f32> {
    let k = if q.len() >= 3 { score(q, words).filter(|s| *s > 70.).map(|s| s - 22.) } else { None };
    match (score(q, name), k) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

impl Index {
    fn new() -> Index {
        Index {
            apps: vec![],
            recent: vec![],
            files: Default::default(),
            places: table::SETTINGS.iter().chain(table::CLASSIC).map(|e| (Name::new(e.0), Name::new(e.1), e)).collect(),
            commands: quick::commands().into_iter().map(|(n, k, a)| (Name::new(n), Name::new(k), n, a)).collect(),
            uses: HashMap::new(),
        }
    }
    fn set_apps(&mut self, apps: Vec<App>) {
        self.apps = apps.into_iter().map(|a| (Name::new(&a.name), a)).collect();
    }

    fn search(&self, input: &str, shared: &Shared) -> Vec<SearchItem> {
        let typed = input.trim();
        let q = fold(typed);
        if q.is_empty() {
            return vec![];
        }
        let cfg = shared.config();
        let mut out: Vec<SearchItem> = vec![];
        if let Some(v) = calc::eval(typed) {
            out.push(item(SearchKind::Answer, calc::grouped(v), format!("{typed} ="), None, Action::CopyText(calc::plain(v))));
        } else if let Some(c) = units::convert(typed, &shared.rates.get()) {
            let copy = calc::plain(c.value);
            out.push(item(SearchKind::Answer, format!("{} {}", calc::grouped(c.value), c.unit), format!("{} =", c.from), None, Action::CopyText(copy)));
        }
        out.extend(quick::written_out(typed, cfg.clock_24h));

        let mut found: Vec<(f32, SearchItem)> = vec![];
        let apps = self.apps.iter().filter_map(|(n, a)| {
            let used = self.uses.get(&a.id).map_or(0., |n| ((*n as f32) + 1.).log2().min(6.) * 1.5);
            Some((score(&q, n)? + 6. + used, a))
        });
        found.extend(top(apps.collect(), 7).into_iter().map(|(s, a)| (s, item(SearchKind::App, &a.name, "App", a.icon.clone(), Action::Launch(a.id.clone())))));

        let places = self.places.iter().filter_map(|(n, k, e)| Some((either(&q, n, k)? - 3., *e)));
        found.extend(top(places.collect(), 4).into_iter().map(|(s, e)| {
            let sub = if e.2.starts_with("ms-settings:") { "Windows settings" } else { "Windows tool" };
            (s, item(SearchKind::Setting, e.0, sub, None, Action::Launch(e.2.into())))
        }));

        let commands = self
            .commands
            .iter()
            .filter(|c| cfg.claude.enabled || c.3 != Action::OpenLedge(Tab::Claude))
            .filter_map(|(n, k, name, a)| Some((either(&q, n, k)? - 1., (*name, a))));
        found.extend(top(commands.collect(), 3).into_iter().map(|(s, (n, a))| (s, item(SearchKind::Command, n, "Command", None, a.clone()))));

        if q.len() >= 2 {
            let recent = self.recent.iter().filter_map(|e| Some((score(&q, &e.name)? - 6., e)));
            let files = self.files.iter().filter_map(|e| Some((score(&q, &e.name)? - 12., e))).filter(|f| !self.recent.iter().any(|r| r.path == f.1.path));
            found.extend(top(recent.chain(files).collect(), 6).into_iter().map(|(s, e)| {
                let name = e.path.file_name().unwrap_or_default().to_string_lossy();
                let place = short_folder(&e.path, &shared.folders.home);
                let sub = if e.dir { format!("Folder in {place}") } else { place };
                (s, item(SearchKind::File, name, sub, None, Action::Launch(e.path.to_string_lossy().into_owned())))
            }));
        }
        if q.len() >= 3 {
            found.extend(self.texts(&q, shared));
        }
        out.extend(top(found, 14).into_iter().map(|f| f.1));
        out.push(quick::web(typed));
        out
    }

    /// Snippets by name, then copied text by what it contains.
    fn texts(&self, q: &str, shared: &Shared) -> Vec<(f32, SearchItem)> {
        let mut out = vec![];
        let clips = shared.clips.get();
        let snippets = shared.snippets.get();
        let named = snippets.iter().filter_map(|s| Some((score(q, &Name::new(&s.name))? - 8., s)));
        for (s, n) in top(named.collect(), 2) {
            let last = clips.iter().find_map(|c| match &c.data {
                ClipData::Text(t) | ClipData::Link(t) => Some(t.as_str()),
                _ => None,
            });
            let text = expand_snippet(&n.text, last.unwrap_or(""), chrono::Local::now(), shared.config().clock_24h);
            out.push((s, item(SearchKind::Clip, &n.name, format!("Snippet: {}", one_line(&n.text)), None, Action::CopyText(text))));
        }
        let copied = clips.iter().filter_map(|c| {
            let text = match &c.data {
                // The start of a long text is what people remember, and keeps this quick.
                ClipData::Text(t) | ClipData::Link(t) => t.chars().take(400).collect::<String>(),
                ClipData::Files(f) => f.first()?.file_name()?.to_string_lossy().into_owned(),
                ClipData::Image { .. } => return None,
            };
            let at = fold(&text).find(q)?;
            Some((if at == 0 { 44. } else { 40. }, (c, text)))
        });
        out.extend(top(copied.collect(), 3).into_iter().map(|(s, (c, text))| {
            let from = if c.source.is_empty() { "Copied".to_string() } else { format!("Copied from {}", c.source) };
            (s, item(SearchKind::Clip, one_line(&text), from, None, Action::UseClip { id: c.id, paste: true, plain: false }))
        }));
        out
    }
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect()
}
/// `C:\Users\ann\Documents\Tax` is "Documents\Tax" to Ann.
fn short_folder(p: &Path, home: &Path) -> String {
    let dir = p.parent().unwrap_or(p);
    let short = if home.as_os_str().is_empty() { dir } else { dir.strip_prefix(home).unwrap_or(dir) };
    if short.as_os_str().is_empty() { "Home".into() } else { short.to_string_lossy().into_owned() }
}
