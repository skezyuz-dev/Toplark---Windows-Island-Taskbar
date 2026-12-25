//! Focus timer: work, break, work.
use crate::store;
use chrono::NaiveDate;
use toplark_model::Timer;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    focus_min: u32,
    break_min: u32,
    done: u32,
    day: Option<NaiveDate>,
}
impl Default for Saved {
    fn default() -> Self {
        Saved { focus_min: 25, break_min: 5, done: 0, day: None }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Tick {
    Nothing,
    Second,
    FocusEnded,
    BreakEnded,
}

pub struct FocusTimer {
    file: PathBuf,
    pub t: Timer,
    /// When the running stretch ends. Counting down from an instant does not drift.
    ends: Option<Instant>,
    day: Option<NaiveDate>,
}
impl FocusTimer {
    pub fn load(dir: &Path, today: NaiveDate) -> FocusTimer {
        let file = dir.join("timer.json");
        let s: Saved = store::load_json(&file).unwrap_or_default();
        let focus = s.focus_min.clamp(1, 180);
        FocusTimer {
            file,
            t: Timer {
                left: focus * 60,
                focus_min: focus,
                break_min: s.break_min.clamp(1, 60),
                done_today: if s.day == Some(today) { s.done } else { 0 },
                ..Default::default()
            },
            ends: None,
            day: s.day,
        }
    }
    pub fn save(&self) {
        let s = Saved { focus_min: self.t.focus_min, break_min: self.t.break_min, done: self.t.done_today, day: self.day };
        let _ = store::save_json(&self.file, &s);
    }
    pub fn toggle(&mut self, now: Instant) {
        if self.t.running {
            self.t.running = false;
            self.ends = None;
        } else {
            self.t.running = true;
            self.ends = Some(now + Duration::from_secs(self.t.left.max(1) as u64));
        }
    }
    pub fn reset(&mut self) {
        self.ends = None;
        self.t.running = false;
        self.t.on_break = false;
        self.t.left = self.t.focus_min * 60;
    }
    /// Changes the focus length, and the current stretch with it.
    pub fn adjust(&mut self, minutes: i32) {
        let new = (self.t.focus_min as i64 + minutes as i64).clamp(1, 180) as u32;
        let by = new as i64 - self.t.focus_min as i64;
        self.t.focus_min = new;
        if self.t.on_break {
            return;
        }
        let left = (self.t.left as i64 + by * 60).max(1) as u32;
        if let Some(e) = &mut self.ends {
            let change = Duration::from_secs(left.abs_diff(self.t.left) as u64);
            *e = if left >= self.t.left { *e + change } else { e.checked_sub(change).unwrap_or(*e) };
        }
        self.t.left = left;
    }
    pub fn tick(&mut self, now: Instant, today: NaiveDate) -> Tick {
        if self.day != Some(today) && self.t.done_today > 0 {
            self.t.done_today = 0;
        }
        let Some(ends) = self.ends else { return Tick::Nothing };
        let left = ends.saturating_duration_since(now).as_secs_f64().ceil() as u32;
        if left > 0 {
            let changed = left != self.t.left;
            self.t.left = left;
            return if changed { Tick::Second } else { Tick::Nothing };
        }
        if self.t.on_break {
            self.reset();
            return Tick::BreakEnded;
        }
        self.day = Some(today);
        self.t.done_today += 1;
        self.t.on_break = true;
        self.t.left = self.t.break_min * 60;
        self.ends = Some(now + Duration::from_secs(self.t.left as u64));
        Tick::FocusEnded
    }
    /// Until the shown number changes.
    pub fn nap(&self, now: Instant) -> Option<Duration> {
        let left = self.ends?.saturating_duration_since(now);
        let part = Duration::from_nanos(left.subsec_nanos() as u64);
        Some(if part.is_zero() { left.min(Duration::from_secs(1)) } else { part } + Duration::from_millis(2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn work_break_and_counting() {
        let dir = store::temp_dir("timer");
        let day = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let mut f = FocusTimer::load(&dir, day);
        f.adjust(-24);
        assert_eq!((f.t.focus_min, f.t.left), (1, 60));
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        f.toggle(t0);
        assert_eq!(f.tick(at(10), day), Tick::Second);
        assert_eq!((f.t.left, f.tick(at(10), day)), (50, Tick::Nothing));
        f.adjust(1);
        f.tick(at(10), day);
        assert_eq!(f.t.left, 110);
        assert_eq!(f.tick(at(120), day), Tick::FocusEnded);
        assert_eq!((f.t.on_break, f.t.left, f.t.done_today), (true, 300, 1));
        f.save();
        assert_eq!(f.tick(at(420), day), Tick::BreakEnded);
        assert!(!f.t.running && !f.t.on_break && f.nap(at(420)).is_none());
        assert_eq!(FocusTimer::load(&dir, day).t.done_today, 1);
        assert_eq!(FocusTimer::load(&dir, day.succ_opt().unwrap()).t.done_today, 0);
        f.adjust(i32::MIN);
        assert_eq!(f.t.focus_min, 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
