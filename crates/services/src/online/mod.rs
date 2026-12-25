//! What comes from the internet. Every source is off until the user sets it up, runs on its own
//! timetable, and waits longer after each failure.
mod github;
mod http;
pub use http::encode;
mod ics;
pub mod lyrics;
mod ping;
pub mod rates;
mod rrule;
mod twitch;
mod weather;
mod zones;

use crate::shared::{spawn, toast, Shared};
use crate::store;
use chrono::Utc;
use http::Error;
use toplark_model::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use weather::Place;

pub enum Msg {
    ConfigChanged,
    RefreshWeather,
}

const MINUTE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Weather,
    Calendar,
    Rates,
    GitHub,
}
/// One source and when to ask it next.
struct Job {
    kind: Kind,
    every: Duration,
    /// The settings it depends on; empty = off.
    key: String,
    next: Option<Instant>,
    fails: u32,
}
impl Job {
    fn new(kind: Kind, minutes: u32) -> Job {
        Job { kind, every: MINUTE * minutes, key: String::new(), next: None, fails: 0 }
    }
}

/// 30 s, 1 min, 2 min... up to an hour.
fn back_off(fails: u32) -> Duration {
    Duration::from_secs(30 << fails.min(7)).min(MINUTE * 60)
}

fn key(kind: Kind, c: &Config) -> String {
    let has = |k: WidgetKind| c.ledge.widgets.contains(&k) || c.widgets.iter().any(|w| w.kind == k);
    match kind {
        Kind::Weather if c.weather.place.trim().is_empty() => String::new(),
        Kind::Weather => format!("{}|{}|{}", c.weather.place.trim(), c.weather.lat, c.weather.lon),
        Kind::Calendar => c.calendars.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"),
        Kind::Rates if has(WidgetKind::Currency) => pairs(c).join(","),
        Kind::Rates => String::new(),
        Kind::GitHub => Some(c.github_user.trim()).filter(|u| github::valid_user(u)).unwrap_or_default().into(),
    }
}
/// What the currency widgets show.
fn pairs(c: &Config) -> Vec<String> {
    let typed = c.widgets.iter().filter(|w| w.kind == WidgetKind::Currency).filter_map(|w| rates::pair(&w.text));
    let mut v: Vec<String> = typed.map(|(a, b)| format!("{a}>{b}")).collect();
    // For widgets without a pair of their own.
    v.push("USD>EUR".into());
    v.sort();
    v.dedup();
    v
}

pub fn run(shared: Arc<Shared>, rx: Receiver<Msg>) {
    let (ping, ping_rx) = channel();
    let s = shared.clone();
    spawn("toplark-ping", move || ping::run(s, ping_rx));
    let mut chat: Option<(String, Arc<AtomicBool>)> = None;
    let mut jobs = [Job::new(Kind::Weather, 20), Job::new(Kind::Calendar, 30), Job::new(Kind::Rates, 360), Job::new(Kind::GitHub, 60)];
    loop {
        let cfg = shared.config();
        for j in &mut jobs {
            let k = key(j.kind, &cfg);
            if k != j.key {
                if !j.key.is_empty() {
                    clear(&shared, j.kind);
                }
                j.next = (!k.is_empty()).then(Instant::now);
                j.key = k;
                j.fails = 0;
            }
        }
        let channel = twitch::valid_channel(&cfg.twitch_channel);
        if chat.as_ref().map(|c| &c.0) != channel.as_ref() {
            if let Some((_, stop)) = chat.take() {
                stop.store(true, Ordering::Relaxed);
            }
            chat = channel.map(|c| {
                let stop = Arc::new(AtomicBool::new(false));
                let (s, name, flag) = (shared.clone(), c.clone(), stop.clone());
                spawn("toplark-chat", move || twitch::run(s, name, flag));
                (c, stop)
            });
        }

        let next = jobs.iter().filter_map(|j| j.next).min();
        let m = match next {
            Some(t) => rx.recv_timeout(t.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match m {
            Ok(Msg::ConfigChanged) => {
                let _ = ping.send(());
            }
            Ok(Msg::RefreshWeather) => {
                let j = &mut jobs[0];
                j.next = (!j.key.is_empty()).then(Instant::now);
            }
            Err(RecvTimeoutError::Timeout) => {
                let now = Instant::now();
                if let Some(j) = jobs.iter_mut().find(|j| j.next.is_some_and(|t| t <= now)) {
                    j.next = match refresh(&shared, j.kind) {
                        Ok(()) => {
                            j.fails = 0;
                            Some(now + j.every)
                        }
                        Err(Error::Failed(_)) => {
                            j.fails += 1;
                            Some(now + back_off(j.fails - 1))
                        }
                        // Asking again will not change a "no"; the user has to change the setting.
                        Err(Error::Refused(_)) => None,
                    };
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                if let Some((_, stop)) = chat {
                    stop.store(true, Ordering::Relaxed);
                }
                return;
            }
        }
    }
}

fn clear(shared: &Shared, k: Kind) {
    match k {
        Kind::Weather => {
            shared.tx.send(Update::Weather(None));
            shared.tx.send(Update::Air(None));
        }
        Kind::Calendar => shared.tx.send(Update::Events(vec![])),
        Kind::Rates => {
            shared.rates.set(Default::default());
            shared.tx.send(Update::Rates(vec![]));
        }
        Kind::GitHub => shared.tx.send(Update::GitHub(None)),
    }
}

fn refresh(shared: &Shared, k: Kind) -> Result<(), Error> {
    let cfg = shared.config();
    match k {
        Kind::Weather => {
            let Some(p) = place(shared, &cfg.weather)? else {
                shared.tx.send(toast("Place not found", format!("No weather for \"{}\". Try a larger town nearby.", cfg.weather.place.trim()), 6.));
                return Err(Error::Refused(404));
            };
            shared.tx.send(Update::Weather(Some(weather::fetch(&p)?)));
            // Air data is missing for some places; the weather is still good.
            shared.tx.send(Update::Air(weather::fetch_air(&p).ok()));
        }
        Kind::Calendar => {
            let (from, mut events, mut failed) = (Utc::now(), vec![], None);
            for c in cfg.calendars.iter().map(|c| c.trim()).filter(|c| !c.is_empty()) {
                match calendar(c) {
                    Ok(text) => events.extend(ics::events(&text, from, from + chrono::Duration::days(14))),
                    Err(e) => failed = Some(e),
                }
            }
            // One broken address does not hide the others, but is tried again sooner.
            if !events.is_empty() || failed.is_none() {
                events.sort_by_key(|e| e.start);
                shared.tx.send(Update::Events(events));
            }
            if let Some(e) = failed {
                return Err(Error::Failed(format!("{e:?}")));
            }
        }
        Kind::Rates => {
            let r = rates::fetch()?;
            shared.rates.set(r.clone());
            let list = pairs(&cfg).into_iter().filter_map(|p| rates::pair(&p).and_then(|(a, b)| rates::rate(&r, &a, &b)).map(|x| (p, x)));
            shared.tx.send(Update::Rates(list.collect()));
        }
        Kind::GitHub => shared.tx.send(Update::GitHub(Some(github::fetch(cfg.github_user.trim())?))),
    }
    Ok(())
}

/// Coordinates for the configured place; looked up once, then remembered.
fn place(shared: &Shared, w: &WeatherConfig) -> Result<Option<Place>, Error> {
    let name = w.place.trim().to_string();
    if w.lat != 0. || w.lon != 0. {
        return Ok(Some(Place { name, lat: w.lat, lon: w.lon }));
    }
    let file = shared.dir.join("place.json");
    if let Some((asked, p)) = store::load_json::<(String, Place)>(&file) {
        if asked == name {
            return Ok(Some(p));
        }
    }
    let p = weather::find(&name)?;
    if let Some(p) = &p {
        let _ = store::save_json(&file, &(&name, p));
    }
    Ok(p)
}

/// A web address, `webcal:` link or file.
fn calendar(at: &str) -> Result<String, Error> {
    let low = at.to_lowercase();
    let bytes = if low.starts_with("webcal://") || low.starts_with("webcals://") {
        http::get(&format!("https://{}", at.split_once("://").map_or("", |x| x.1)), 16 << 20)?
    } else if low.starts_with("http://") || low.starts_with("https://") {
        http::get(at, 16 << 20)?
    } else {
        std::fs::read(at.trim_start_matches("file:///")).map_err(|e| Error::Failed(e.to_string()))?
    };
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_is_fetched_by_default() {
        let c = Config::default();
        for k in [Kind::Weather, Kind::Calendar, Kind::Rates, Kind::GitHub] {
            assert!(key(k, &c).is_empty());
        }
        assert!(twitch::valid_channel(&c.twitch_channel).is_none() && !c.media.lyrics);
    }
    #[test]
    fn widgets_switch_rates_on() {
        let mut c = Config::default();
        c.widgets.push(WidgetConfig { kind: WidgetKind::Currency, text: "gbp>jpy".into(), ..Default::default() });
        assert_eq!(key(Kind::Rates, &c), "GBP>JPY,USD>EUR");
    }
    #[test]
    fn waits_longer_each_time() {
        assert_eq!([0, 1, 3, 40].map(|n| back_off(n).as_secs()), [30, 60, 240, 3600]);
    }
}
