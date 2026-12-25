//! Reminders: storage, ringing, snoozing and repeating.
use super::when::{self, When};
use crate::store;
use chrono::{DateTime, Local, NaiveDateTime};
use toplark_model::{Reminder, Repeat};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Also the longest a change of the computer's clock can go unnoticed.
const LONGEST_NAP: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    #[serde(flatten)]
    r: Reminder,
    /// Wall-clock time this repetition belongs to. Snoozing moves `due`, not this, so a daily 9:30
    /// stays at 9:30.
    base: NaiveDateTime,
    #[serde(default)]
    snoozed: bool,
}

pub struct Reminders {
    file: PathBuf,
    items: Vec<Entry>,
}
impl Reminders {
    pub fn load(dir: &Path) -> Reminders {
        let file = dir.join("reminders.json");
        let mut items: Vec<Entry> = store::load_json(&file).unwrap_or_default();
        for e in &mut items {
            // After a flight, "every day at 9:30" means 9:30 here.
            if e.r.repeat != Repeat::Never && !e.snoozed {
                e.r.due = when::resolve(&Local, e.base);
            }
        }
        Reminders { file, items }
    }
    pub fn save(&self) {
        let _ = store::save_json(&self.file, &self.items);
    }
    /// Soonest first.
    pub fn list(&self) -> Vec<Reminder> {
        let mut v: Vec<Reminder> = self.items.iter().map(|e| e.r.clone()).collect();
        v.sort_by_key(|r| r.due);
        v
    }
    /// Returns what was understood, for the confirmation message.
    pub fn add(&mut self, input: &str, now: DateTime<Local>, h24: bool) -> (Reminder, bool) {
        let p = when::parse(input, now.naive_local(), h24);
        let due = match p.when {
            When::After(d) => now + d,
            When::At(t) => when::resolve(&Local, t),
        };
        let id = self.items.iter().map(|e| e.r.id).max().unwrap_or(0) + 1;
        let r = Reminder { id, text: p.text, due, repeat: p.repeat, ringing: false };
        self.items.push(Entry { base: due.naive_local(), r: r.clone(), snoozed: false });
        (r, p.guessed)
    }
    pub fn snooze(&mut self, id: u64, minutes: u32, now: DateTime<Local>) {
        if let Some(e) = self.items.iter_mut().find(|e| e.r.id == id) {
            e.r.due = now + chrono::Duration::minutes(minutes.clamp(1, 60 * 24 * 30) as i64);
            e.r.ringing = false;
            e.snoozed = true;
        }
    }
    /// Finished for now: repeating ones move to their next time, others go away.
    pub fn done(&mut self, id: u64, now: DateTime<Local>) {
        let Some(i) = self.items.iter().position(|e| e.r.id == id) else { return };
        let e = &mut self.items[i];
        match when::next_after(e.base, e.r.repeat, now.naive_local()) {
            Some(t) => {
                e.base = t;
                e.r.due = when::resolve(&Local, t);
                e.r.ringing = false;
                e.snoozed = false;
            }
            None => {
                self.items.remove(i);
            }
        }
    }
    pub fn delete(&mut self, id: u64) {
        self.items.retain(|e| e.r.id != id);
    }
    /// Returns whether anything started or stopped ringing. Compares with the clock each time, so
    /// one that was set wrong and then corrected also silences what rang by mistake.
    pub fn tick(&mut self, now: DateTime<Local>) -> bool {
        let mut changed = false;
        for e in &mut self.items {
            let ring = e.r.due <= now;
            changed |= ring != e.r.ringing;
            e.r.ringing = ring;
        }
        changed
    }
    /// How long nothing can happen. `None` without reminders.
    pub fn nap(&self, now: DateTime<Local>) -> Option<Duration> {
        let next = self.items.iter().filter(|e| !e.r.ringing).map(|e| e.r.due).min()?;
        Some((next - now).to_std().unwrap_or_default().min(LONGEST_NAP))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration as D, TimeZone};

    fn t(h: u32, m: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 22, h, m, 0).unwrap()
    }
    #[test]
    fn ring_snooze_done_and_restart() {
        let dir = store::temp_dir("rem");
        let mut r = Reminders::load(&dir);
        let (a, _) = r.add("standup 9:30 every day", t(9, 0), false);
        assert_eq!(a.due, t(9, 30));
        assert!(!r.tick(t(9, 29)) && r.tick(t(9, 30)) && !r.tick(t(9, 31)));
        assert!(r.list()[0].ringing);
        r.snooze(a.id, 10, t(9, 31));
        assert_eq!(r.list()[0].due, t(9, 41));
        r.save();
        // Off during the snooze: it rings at the next start.
        let mut r = Reminders::load(&dir);
        assert_eq!(r.list()[0].due, t(9, 41));
        assert!(r.tick(t(12, 0)));
        r.done(a.id, t(12, 0));
        assert_eq!(r.list()[0].due, t(9, 30) + D::days(1));
        r.delete(a.id);
        assert!(r.list().is_empty() && r.nap(t(9, 0)).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn over_midnight_and_clock_changes() {
        let dir = store::temp_dir("rem");
        let mut r = Reminders::load(&dir);
        let (a, _) = r.add("in 20 min", t(23, 50), false);
        assert_eq!(a.due, t(23, 50) + D::minutes(20));
        assert!(!r.tick(t(23, 59)));
        assert_eq!(r.nap(a.due - D::seconds(5)), Some(Duration::from_secs(5)));
        assert_eq!(r.nap(t(1, 0)), Some(LONGEST_NAP));
        // The clock jumps a year ahead and is then put right.
        assert!(r.tick(t(0, 0) + D::days(365)));
        assert!(r.tick(t(23, 59)) && !r.list()[0].ringing);
        assert!(r.tick(a.due));
        r.done(a.id, a.due);
        assert!(r.list().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
