//! Seconds in front per app and day.
use chrono::NaiveDate;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenTime {
    day: Option<NaiveDate>,
    apps: HashMap<String, f64>,
}
impl ScreenTime {
    pub fn add(&mut self, day: NaiveDate, app: &str, secs: f64) {
        if self.day != Some(day) {
            self.day = Some(day);
            self.apps.clear();
        }
        // A long step means the PC slept in between.
        if app.is_empty() || !(0. ..120.).contains(&secs) {
            return;
        }
        *self.apps.entry(app.to_string()).or_default() += secs;
    }
    /// Largest first; apps under half a minute are noise.
    pub fn list(&self) -> Vec<(String, u32)> {
        let mut v: Vec<_> = self.apps.iter().filter(|a| *a.1 >= 30.).map(|(n, s)| (n.clone(), *s as u32)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }
    pub fn to_json(&self) -> String {
        serde_json::json!({ "day": self.day.map(|d| d.to_string()), "apps": self.apps }).to_string()
    }
    pub fn from_json(s: &str) -> Option<ScreenTime> {
        let v: serde_json::Value = serde_json::from_str(s).ok()?;
        let apps = v["apps"].as_object()?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect();
        Some(ScreenTime { day: v["day"].as_str()?.parse().ok(), apps })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_and_starts_over_at_midnight() {
        let d = |n| NaiveDate::from_ymd_opt(2026, 1, n).unwrap();
        let mut s = ScreenTime::default();
        for _ in 0..10 {
            s.add(d(1), "Editor", 15.);
            s.add(d(1), "Mail", 5.);
        }
        s.add(d(1), "Slept", 9000.);
        s.add(d(1), "Blink", 2.);
        assert_eq!(s.list(), [("Editor".to_string(), 150), ("Mail".to_string(), 50)]);
        assert_eq!(ScreenTime::from_json(&s.to_json()), Some(s.clone()));
        s.add(d(2), "Mail", 40.);
        assert_eq!(s.list(), [("Mail".to_string(), 40)]);
        assert_eq!(ScreenTime::from_json("[]"), None);
    }
}
