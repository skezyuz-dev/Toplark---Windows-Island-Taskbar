//! One thread that owns everything the user collects: clipboard, to-dos, note, snippets, shelf,
//! reminders and the focus timer. It sleeps until a message, a reminder or the timer needs it.
pub mod clips;
pub mod reminders;
pub mod shelf;
pub mod timer;
pub mod when;

use crate::{store, toast, Protect, Shared};
use chrono::Local;
use clips::{Clips, Pictures};
use toplark_gfx::Image;
use toplark_model::*;
use reminders::Reminders;
use shelf::Shelf;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use timer::{FocusTimer, Tick};

pub enum Msg {
    Do(Action),
    Copied(ClipData, Option<Vec<u8>>, String),
    ConfigChanged,
    /// Size and picture of a shelf file, worked out in the background.
    Detail(PathBuf, Option<u64>, Option<Image>),
    /// A phone sent this file.
    Received(PathBuf),
    /// Writes everything that is pending and answers.
    Flush(std::sync::mpsc::Sender<()>),
    Quit,
}

/// Saving waits for a pause, so typing a note does not write a file per letter.
const SAVE_DELAY: Duration = Duration::from_millis(400);
const MAX_LIST: usize = 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Clips,
    Snippets,
    Todos,
    Note,
    Reminders,
    Timer,
    Shelf,
}

struct Desk {
    shared: Arc<Shared>,
    dir: PathBuf,
    clips: Clips,
    snippets: Vec<Snippet>,
    todos: Vec<Todo>,
    note: String,
    reminders: Reminders,
    timer: FocusTimer,
    shelf: Shelf,
    dirty: Vec<Part>,
    save_at: Option<Instant>,
}

pub fn run(shared: Arc<Shared>, rx: Receiver<Msg>, protect: Option<Arc<dyn Protect + Send + Sync>>, pictures: Arc<Pictures>) {
    let dir = shared.dir.clone();
    let mut d = Desk {
        clips: Clips::load(&dir, shared.config().clipboard.clone(), protect, pictures),
        snippets: store::load_json(&dir.join("snippets.json")).unwrap_or_default(),
        todos: store::load_json(&dir.join("todos.json")).unwrap_or_default(),
        note: store::load_json(&dir.join("note.json")).unwrap_or_default(),
        reminders: Reminders::load(&dir),
        timer: FocusTimer::load(&dir, Local::now().date_naive()),
        shelf: Shelf::load(&dir),
        dirty: vec![],
        save_at: None,
        shared,
        dir,
    };
    for p in [Part::Clips, Part::Snippets, Part::Todos, Part::Note, Part::Timer, Part::Shelf, Part::Reminders] {
        d.publish(p);
    }
    let paths = d.shelf.items.iter().map(|i| i.path.clone()).collect();
    d.inspect(paths);
    loop {
        d.tick();
        let msg = match d.nap() {
            Some(t) => rx.recv_timeout(t),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match msg {
            Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(m) => d.message(m),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    d.save();
    d.clips.close();
}

impl Desk {
    fn publish(&self, p: Part) {
        let tx = &self.shared.tx;
        match p {
            Part::Clips => {
                let list = self.clips.list();
                self.shared.clips.set(Arc::new(list.clone()));
                tx.send(Update::Clips(list));
            }
            Part::Snippets => {
                self.shared.snippets.set(Arc::new(self.snippets.clone()));
                tx.send(Update::Snippets(self.snippets.clone()));
            }
            Part::Todos => tx.send(Update::Todos(self.todos.clone())),
            Part::Note => tx.send(Update::Note(self.note.clone())),
            Part::Reminders => tx.send(Update::Reminders(self.reminders.list())),
            Part::Timer => tx.send(Update::Timer(self.timer.t.clone())),
            Part::Shelf => {
                self.shared.shelf.set(Arc::new(self.shelf.items.clone()));
                tx.send(Update::Shelf(self.shelf.items.clone()));
            }
        }
    }
    fn changed(&mut self, p: Part) {
        self.publish(p);
        if !self.dirty.contains(&p) {
            self.dirty.push(p);
        }
        self.save_at = Some(Instant::now() + SAVE_DELAY);
    }
    fn save(&mut self) {
        self.save_at = None;
        for p in std::mem::take(&mut self.dirty) {
            match p {
                Part::Clips => self.clips.save(),
                Part::Snippets => drop(store::save_json(&self.dir.join("snippets.json"), &self.snippets)),
                Part::Todos => drop(store::save_json(&self.dir.join("todos.json"), &self.todos)),
                Part::Note => drop(store::save_json(&self.dir.join("note.json"), &self.note)),
                Part::Reminders => self.reminders.save(),
                Part::Timer => self.timer.save(),
                Part::Shelf => self.shelf.save(),
            }
        }
    }
    fn nap(&self) -> Option<Duration> {
        let now = Instant::now();
        let save = self.save_at.map(|t| t.saturating_duration_since(now));
        [save, self.timer.nap(now), self.reminders.nap(Local::now())].into_iter().flatten().min()
    }
    fn tick(&mut self) {
        let (now, clock) = (Instant::now(), Local::now());
        if self.save_at.is_some_and(|t| t <= now) {
            self.save();
        }
        if self.reminders.tick(clock) {
            self.publish(Part::Reminders);
        }
        match self.timer.tick(now, clock.date_naive()) {
            Tick::Nothing => {}
            Tick::Second => self.publish(Part::Timer),
            Tick::FocusEnded => {
                self.changed(Part::Timer);
                let b = self.timer.t.break_min;
                self.shared.tx.send(toast("Time for a break", format!("{b} {}. Well done.", if b == 1 { "minute" } else { "minutes" }), 8.));
            }
            Tick::BreakEnded => {
                self.changed(Part::Timer);
                self.shared.tx.send(toast("Break is over", "Start the next round when you are ready.", 8.));
            }
        }
    }

    fn message(&mut self, m: Msg) {
        match m {
            Msg::Do(a) => self.act(a),
            Msg::Copied(data, png, source) => {
                if self.clips.add(data, png, source, Local::now()) {
                    self.changed(Part::Clips);
                }
            }
            Msg::ConfigChanged => {
                let c = self.shared.config().clipboard.clone();
                if c != self.clips.cfg {
                    let keep = c.keep_after_restart != self.clips.cfg.keep_after_restart;
                    if self.clips.set_config(c) || keep {
                        self.changed(Part::Clips);
                    }
                }
            }
            Msg::Detail(path, size, thumb) => {
                self.shelf.details(&path, size, thumb);
                self.publish(Part::Shelf);
            }
            Msg::Received(path) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
                self.shelf_add(vec![path]);
                self.shared.notify("Toplark", "File from your phone", &name, Some(Action::Launch(folder.to_string_lossy().into_owned())));
            }
            Msg::Flush(done) => {
                self.save();
                let _ = done.send(());
            }
            Msg::Quit => {}
        }
    }

    fn act(&mut self, a: Action) {
        let now = Local::now();
        match a {
            Action::PinClip(id, on) => {
                self.clips.pin(id, on);
                self.changed(Part::Clips);
            }
            Action::DeleteClip(id) => {
                self.clips.delete(id);
                self.changed(Part::Clips);
            }
            Action::ClearClips => {
                self.clips.clear();
                self.changed(Part::Clips);
            }
            Action::AddSnippet(name, text) if !text.trim().is_empty() && self.snippets.len() < MAX_LIST => {
                let id = self.snippets.iter().map(|s| s.id).max().unwrap_or(0) + 1;
                let name = match name.trim() {
                    "" => text.trim().lines().next().unwrap_or("").chars().take(40).collect(),
                    n => n.to_string(),
                };
                self.snippets.push(Snippet { id, name, text });
                self.changed(Part::Snippets);
            }
            Action::DeleteSnippet(id) => {
                self.snippets.retain(|s| s.id != id);
                self.changed(Part::Snippets);
            }
            Action::AddTodo(t) if !t.trim().is_empty() && self.todos.len() < MAX_LIST => {
                let id = self.todos.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                self.todos.push(Todo { id, text: t.trim().chars().take(500).collect(), done: false });
                self.changed(Part::Todos);
            }
            Action::ToggleTodo(id) => {
                if let Some(t) = self.todos.iter_mut().find(|t| t.id == id) {
                    t.done = !t.done;
                    self.changed(Part::Todos);
                }
            }
            Action::DeleteTodo(id) => {
                self.todos.retain(|t| t.id != id);
                self.changed(Part::Todos);
            }
            Action::SetNote(n) if n != self.note => {
                self.note = n;
                self.changed(Part::Note);
            }
            Action::AddReminder(t) if !t.trim().is_empty() => {
                let h24 = self.shared.config().clock_24h;
                let (r, guessed) = self.reminders.add(&t, now, h24);
                self.changed(Part::Reminders);
                let when = describe(&r, now, h24);
                let body = if guessed { format!("{when}. Add a time, such as \"at 5pm\", to change that.") } else { when };
                self.shared.tx.send(toast(&r.text, body, if guessed { 6. } else { 3.5 }));
            }
            Action::SnoozeReminder(id, min) => {
                self.reminders.snooze(id, min, now);
                self.changed(Part::Reminders);
            }
            Action::DoneReminder(id) => {
                self.reminders.done(id, now);
                self.changed(Part::Reminders);
            }
            Action::DeleteReminder(id) => {
                self.reminders.delete(id);
                self.changed(Part::Reminders);
            }
            Action::TimerToggle => {
                self.timer.toggle(Instant::now());
                self.changed(Part::Timer);
            }
            Action::TimerReset => {
                self.timer.reset();
                self.changed(Part::Timer);
            }
            Action::TimerAdjust(m) => {
                self.timer.adjust(m);
                self.changed(Part::Timer);
            }
            Action::ShelfAdd(paths) => self.shelf_add(paths),
            Action::ShelfRemove(p) => {
                self.shelf.items.retain(|i| i.path != p);
                self.changed(Part::Shelf);
            }
            Action::ShelfClear => {
                self.shelf.items.clear();
                self.changed(Part::Shelf);
            }
            _ => {}
        }
    }

    fn shelf_add(&mut self, paths: Vec<PathBuf>) {
        let new = self.shelf.add(paths);
        if !new.is_empty() {
            self.changed(Part::Shelf);
            self.inspect(new);
        }
    }
    /// One short-lived thread per batch: decoding photos must not hold up a ringing reminder.
    fn inspect(&self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let desk = self.shared.desk.clone();
        crate::spawn("toplark-thumbs", move || {
            for p in paths {
                let (size, thumb) = shelf::inspect(&p);
                if (size.is_some() || thumb.is_some()) && desk.send(Msg::Detail(p, size, thumb)).is_err() {
                    return;
                }
            }
        });
    }
}

/// "Tomorrow, 9:30 am, weekdays".
fn describe(r: &Reminder, now: chrono::DateTime<Local>, h24: bool) -> String {
    let days = (r.due.date_naive() - now.date_naive()).num_days();
    let day = match days {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        2..=6 => r.due.format("%A").to_string(),
        _ => r.due.format("%-d %B").to_string(),
    };
    let repeat = match r.repeat {
        Repeat::Never => "",
        Repeat::Daily => ", then every day",
        Repeat::Weekdays => ", then on weekdays",
        Repeat::Weekly => ", then every week",
    };
    format!("{day}, {}{repeat}", when::clock_text(r.due.naive_local(), h24))
}
