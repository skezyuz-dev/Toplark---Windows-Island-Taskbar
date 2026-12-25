//! Frame-rate maths from present timestamps.
use std::collections::{HashMap, VecDeque};

/// Longest gap still counted as one frame; anything longer is a loading screen or a pause.
const MAX_GAP: f64 = 1.0;
/// Seconds of history behind the 1% low.
const LOW_WINDOW: f64 = 30.;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FpsReading {
    pub fps: f32,
    pub low_1pct: Option<f32>,
    /// ms, oldest first.
    pub frametimes: Vec<f32>,
}

/// Presents of one process, kept per swap chain because overlays present too.
#[derive(Default)]
pub struct FrameLog {
    chains: HashMap<u64, VecDeque<f64>>,
}
impl FrameLog {
    /// `t` in seconds, any epoch.
    pub fn push(&mut self, chain: u64, t: f64) {
        let q = self.chains.entry(chain).or_default();
        // Events from different CPUs may arrive slightly out of order.
        if q.back().is_some_and(|&l| t < l) {
            let i = q.iter().rposition(|&x| x <= t).map_or(0, |i| i + 1);
            q.insert(i, t);
        } else {
            q.push_back(t);
        }
        while q.front().is_some_and(|&f| t - f > LOW_WINDOW) {
            q.pop_front();
        }
    }
    pub fn clear(&mut self) {
        self.chains.clear();
    }
    /// Reading at time `now` for the busiest swap chain; `None` when nothing was shown lately.
    pub fn read(&mut self, now: f64) -> Option<FpsReading> {
        self.chains.retain(|_, q| q.back().is_some_and(|&l| now - l < LOW_WINDOW));
        let recent = |q: &VecDeque<f64>| q.iter().rev().take_while(|&&t| now - t <= 1.).count();
        let q = self.chains.values().max_by_key(|q| recent(q))?;
        let last: Vec<f64> = q.iter().rev().take_while(|&&t| now - t <= 1.).copied().collect();
        if last.len() < 2 {
            return None;
        }
        let span = last[0] - last[last.len() - 1];
        if span <= 0. {
            return None;
        }
        let fps = ((last.len() - 1) as f64 / span) as f32;
        let mut all: Vec<f32> =
            q.iter().zip(q.iter().skip(1)).map(|(a, b)| b - a).filter(|d| *d < MAX_GAP).map(|d| (d * 1000.) as f32).collect();
        let frametimes = all[all.len().saturating_sub(120)..].to_vec();
        Some(FpsReading { fps, low_1pct: low_1pct(&mut all), frametimes })
    }
}

/// Average rate over the slowest 1% of frames. Needs 100 frames to mean anything.
pub fn low_1pct(ms: &mut [f32]) -> Option<f32> {
    if ms.len() < 100 {
        return None;
    }
    ms.sort_by(|a, b| b.total_cmp(a));
    let n = (ms.len() / 100).max(1);
    let avg = ms[..n].iter().sum::<f32>() / n as f32;
    (avg > 0.).then(|| 1000. / avg)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steady_sixty() {
        let mut l = FrameLog::default();
        for i in 0..600 {
            l.push(1, i as f64 / 60.);
        }
        let r = l.read(599. / 60.).unwrap();
        assert!((r.fps - 60.).abs() < 0.2, "{}", r.fps);
        assert!((r.low_1pct.unwrap() - 60.).abs() < 0.5);
        assert_eq!(r.frametimes.len(), 120);
    }
    #[test]
    fn stutter_shows_in_the_low() {
        let mut l = FrameLog::default();
        let mut t = 0.;
        for i in 0..1000 {
            t += if i % 100 == 50 { 0.05 } else { 0.01 };
            l.push(1, t);
        }
        let r = l.read(t).unwrap();
        assert!(r.fps > 90.);
        assert!((r.low_1pct.unwrap() - 20.).abs() < 1., "{:?}", r.low_1pct);
    }
    #[test]
    fn busiest_chain_wins_and_quiet_means_none() {
        let mut l = FrameLog::default();
        for i in 0..100 {
            l.push(1, i as f64 * 0.01);
            if i % 10 == 0 {
                l.push(2, i as f64 * 0.01);
            }
        }
        assert!((l.read(1.).unwrap().fps - 100.).abs() < 1.);
        assert_eq!(l.read(5.), None);
        assert_eq!(l.read(500.), None);
        assert_eq!(FrameLog::default().read(0.), None);
    }
    #[test]
    fn out_of_order_events_are_sorted() {
        let mut l = FrameLog::default();
        for t in [0., 0.02, 0.01, 0.04, 0.03] {
            l.push(1, t);
        }
        assert!(l.read(0.05).unwrap().frametimes.iter().all(|f| (f - 10.).abs() < 0.01));
    }
}
