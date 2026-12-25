//! Small sums behind the system statistics.

/// Busy share of a core from kernel tick deltas. Kernel time includes idle time.
pub fn busy_percent(idle: u64, kernel: u64, user: u64) -> f32 {
    let total = kernel.saturating_add(user);
    if total == 0 {
        return 0.;
    }
    (total.saturating_sub(idle) as f64 / total as f64 * 100.).clamp(0., 100.) as f32
}

/// Since KB5058411 (May 2025) Task Manager shows plain busy time; before that, "% Processor Utility".
pub fn task_manager_uses_utility(build: u32, revision: u32) -> bool {
    build < 26100 || (build == 26100 && revision < 4061)
}

/// Turns ever-growing byte counters into rates.
#[derive(Default)]
pub struct Rate {
    last: Option<(u64, f64)>,
}
impl Rate {
    pub fn next(&mut self, total: u64, now: f64) -> f64 {
        let r = match self.last {
            // A counter that went down belongs to an adapter that was reset or unplugged.
            Some((t, at)) if total >= t && now > at => (total - t) as f64 / (now - at),
            _ => 0.,
        };
        self.last = Some((total, now));
        r
    }
}

/// Many boards report a fixed number for their thermal zone. A value is only believed once it has moved.
#[derive(Default)]
pub struct Thermal {
    first: Option<f32>,
    trusted: bool,
}
impl Thermal {
    /// `celsius` of the hottest zone.
    pub fn next(&mut self, celsius: Option<f32>) -> Option<f32> {
        let c = celsius.filter(|c| (1. ..=125.).contains(c))?;
        let first = *self.first.get_or_insert(c);
        self.trusted |= (first - c).abs() >= 0.5;
        self.trusted.then_some(c)
    }
}

/// "Intel(R) Core(TM) i7-12700K CPU @ 3.60GHz" -> "Intel Core i7-12700K".
pub fn clean_cpu_name(s: &str) -> String {
    let s = s.replace("(R)", "").replace("(TM)", "").replace("(tm)", "").replace("(r)", "");
    let s = s.split(" @ ").next().unwrap_or("");
    let words: Vec<&str> =
        s.split_whitespace().filter(|w| !matches!(*w, "CPU" | "Processor") && !w.ends_with("-Core") && !w.ends_with("th") && *w != "Gen").collect();
    words.join(" ")
}

/// Battery level steps of a game pad to percent.
pub fn pad_percent(level: u8) -> u8 {
    [5, 30, 65, 100][level.min(3) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu() {
        assert_eq!(busy_percent(50, 60, 40), 50.);
        assert_eq!(busy_percent(0, 0, 0), 0.);
        assert_eq!(busy_percent(200, 60, 40), 0.);
        assert!(task_manager_uses_utility(22631, 9999) && task_manager_uses_utility(26100, 1000));
        assert!(!task_manager_uses_utility(26100, 4061) && !task_manager_uses_utility(26200, 1));
        assert_eq!(clean_cpu_name("Intel(R) Core(TM) i7-12700K CPU @ 3.60GHz"), "Intel Core i7-12700K");
        assert_eq!(clean_cpu_name("12th Gen Intel(R) Core(TM) i5-1240P"), "Intel Core i5-1240P");
        assert_eq!(clean_cpu_name("AMD Ryzen 7 7800X3D 8-Core Processor"), "AMD Ryzen 7 7800X3D");
    }
    #[test]
    fn rates() {
        let mut r = Rate::default();
        assert_eq!(r.next(5000, 1.), 0.);
        assert_eq!(r.next(7000, 3.), 1000.);
        assert_eq!(r.next(10, 4.), 0.);
        assert_eq!(r.next(110, 5.), 100.);
        assert_eq!(r.next(210, 5.), 0.);
    }
    #[test]
    fn stuck_sensors_stay_hidden() {
        let mut t = Thermal::default();
        assert_eq!([Some(27.8), Some(27.8), None, Some(-273.)].map(|c| t.next(c)), [None; 4]);
        assert_eq!(t.next(Some(41.)), Some(41.));
        assert_eq!(t.next(Some(27.8)), Some(27.8));
    }
}
