//! Synced lyrics from lrclib.net, only while the user has them switched on. The request holds the
//! song's title, artist, album and length, nothing else.
use super::http::{self, encode, Error};
use crate::shared::Shared;
use crate::store;
use toplark_model::{Lyrics, Media, Update};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Skipping through a playlist should not ask for every song on the way.
const SETTLE: Duration = Duration::from_millis(800);
const MAX_CACHED: usize = 600;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    title: String,
    artist: String,
    album: String,
    secs: f64,
}
impl Song {
    pub fn of(m: &Media) -> Song {
        Song { title: m.title.clone(), artist: m.artist.clone(), album: m.album.clone(), secs: m.duration }
    }
    /// The form `Lyrics::key` uses.
    fn key(&self) -> String {
        format!("{}|{}", self.title, self.artist)
    }
}
pub enum Msg {
    Song(Option<Song>),
    ConfigChanged,
}

#[derive(Serialize, Deserialize)]
struct Cached {
    key: String,
    synced: bool,
    lines: Vec<(f64, String)>,
}

pub fn run(shared: Arc<Shared>, rx: Receiver<Msg>) {
    let mut song: Option<Song> = None;
    let mut shown = String::new();
    let mut fetch_at: Option<Instant> = None;
    let mut tries = 0;
    loop {
        let m = match fetch_at {
            Some(t) => rx.recv_timeout(t.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match m {
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                fetch_at = None;
                let Some(s) = &song else { continue };
                match lookup(&shared, s) {
                    Ok(l) => shared.tx.send(Update::Lyrics(l)),
                    // Offline: try this song twice more, then leave it.
                    Err(_) if tries < 2 => {
                        tries += 1;
                        fetch_at = Some(Instant::now() + Duration::from_secs(20 * tries));
                    }
                    Err(_) => {}
                }
            }
            Ok(m) => {
                if let Msg::Song(s) = m {
                    song = s.filter(|s| !s.title.trim().is_empty());
                }
                let want = match &song {
                    Some(s) if shared.config().media.lyrics => s.key(),
                    _ => String::new(),
                };
                if want != shown {
                    // The old song's words go at once; the new ones follow.
                    shared.tx.send(Update::Lyrics(Lyrics { key: want.clone(), ..Default::default() }));
                    tries = 0;
                    fetch_at = (!want.is_empty()).then(|| Instant::now() + SETTLE);
                    shown = want;
                }
            }
        }
    }
}

fn cache_file(shared: &Shared, key: &str) -> PathBuf {
    shared.dir.join("lyrics").join(format!("{:016x}.json", store::hash64(key.as_bytes())))
}

fn lookup(shared: &Shared, s: &Song) -> Result<Lyrics, Error> {
    let key = s.key();
    let file = cache_file(shared, &key);
    if let Some(c) = store::load_json::<Cached>(&file).filter(|c| c.key == key) {
        return Ok(Lyrics { key: c.key, synced: c.synced, lines: c.lines });
    }
    let (synced, lines) = fetch(s)?;
    if !lines.is_empty() {
        prune(shared);
        let _ = store::save_json(&file, &Cached { key: key.clone(), synced, lines: lines.clone() });
    }
    Ok(Lyrics { key, synced, lines })
}
/// Oldest files go once there are too many.
fn prune(shared: &Shared) {
    let mut files: Vec<_> = std::fs::read_dir(shared.dir.join("lyrics"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if files.len() >= MAX_CACHED {
        files.sort();
        for (_, p) in &files[..files.len() - MAX_CACHED * 3 / 4] {
            let _ = std::fs::remove_file(p);
        }
    }
}

type Lines = (bool, Vec<(f64, String)>);

fn fetch(s: &Song) -> Result<Lines, Error> {
    let (title, artist) = clean(&s.title, &s.artist);
    let mut url = format!("https://lrclib.net/api/get?track_name={}&artist_name={}", encode(&title), encode(&artist));
    if !s.album.is_empty() {
        url += &format!("&album_name={}", encode(&s.album));
    }
    if s.secs > 1. {
        url += &format!("&duration={}", s.secs.round() as u64);
    }
    if !artist.is_empty() {
        match http::json(&url) {
            Ok(v) if has_words(&v) => return Ok(read(&v)),
            Ok(_) | Err(Error::Refused(_)) => {}
            Err(e) => return Err(e),
        }
    }
    let v = http::json(&format!("https://lrclib.net/api/search?track_name={}&artist_name={}", encode(&title), encode(&artist)))?;
    Ok(best(&v, s.secs).map(read).unwrap_or_default())
}
fn has_words(v: &Value) -> bool {
    ["syncedLyrics", "plainLyrics"].iter().any(|k| v[*k].as_str().is_some_and(|s| !s.trim().is_empty()))
}
/// The search result closest in length, synced ones first. A different length is another recording
/// whose times would be off.
fn best(v: &Value, secs: f64) -> Option<&Value> {
    let off = |r: &Value| if secs > 1. { (r["duration"].as_f64().unwrap_or(0.) - secs).abs() } else { 0. };
    let synced = |r: &Value| r["syncedLyrics"].as_str().is_some_and(|s| !s.is_empty());
    v.as_array()?
        .iter()
        .filter(|r| has_words(r) && off(r) <= 6.)
        .min_by(|a, b| synced(b).cmp(&synced(a)).then(off(a).total_cmp(&off(b))))
}
fn read(v: &Value) -> Lines {
    if let Some(l) = v["syncedLyrics"].as_str().map(parse_lrc).filter(|l| !l.is_empty()) {
        return (true, l);
    }
    let plain = v["plainLyrics"].as_str().unwrap_or("");
    (false, plain.trim().lines().take(2000).map(|l| (0., l.trim().to_string())).collect())
}

/// Browser players put the artist and "(Official Video)" into the title.
fn clean(title: &str, artist: &str) -> (String, String) {
    let mut t = title.trim().to_string();
    let mut a = artist.trim().trim_end_matches(" - Topic").trim_end_matches("VEVO").trim().to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut from = 0;
        while let Some(i) = t[from..].find(open).map(|i| i + from) {
            let Some(j) = t[i..].find(close).map(|j| i + j) else { break };
            let inside = t[i + 1..j].to_lowercase();
            let noise = ["official", "video", "lyric", "audio", "visualizer", "remaster", "hd", "4k", "mv"];
            if inside.split(|c: char| !c.is_alphanumeric()).any(|x| noise.iter().any(|w| x == *w || (w.len() > 3 && x.starts_with(w)))) {
                t.replace_range(i..=j, "");
                from = i;
            } else {
                from = j;
            }
        }
    }
    if let Some((x, y)) = t.split_once(" - ") {
        if a.is_empty() || x.trim().eq_ignore_ascii_case(&a) {
            let (x, y) = (x.trim().to_string(), y.trim().to_string());
            if a.is_empty() {
                a = x;
            }
            t = y;
        } else if y.to_lowercase().contains("remaster") {
            t = x.to_string();
        }
    }
    (t.trim().to_string(), a)
}

/// LRC: `[mm:ss.xx]words`, several stamps per line, `[offset:ms]`, word times ignored.
fn parse_lrc(s: &str) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = vec![];
    let mut offset = 0.;
    for line in s.lines().take(5000) {
        let mut rest = line.trim();
        let mut times = vec![];
        while let Some((tag, r)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(t) = stamp(tag) {
                times.push(t);
            } else if let Some(ms) = tag.to_lowercase().strip_prefix("offset:").and_then(|o| o.trim().parse::<f64>().ok()) {
                // Positive means the words should come earlier.
                offset = -ms / 1000.;
            } else {
                break;
            }
            rest = r.trim_start();
        }
        let mut words = String::new();
        let mut inside = false;
        for c in rest.chars() {
            match c {
                '<' => inside = true,
                '>' if inside => inside = false,
                c if !inside => words.push(c),
                _ => {}
            }
        }
        // "<3" is a heart, not a word time.
        let words = if inside { rest.to_string() } else { words.split_whitespace().collect::<Vec<_>>().join(" ") };
        out.extend(times.into_iter().map(|t| (t, words.clone())));
    }
    for l in &mut out {
        l.0 = (l.0 + offset).max(0.);
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}
fn stamp(tag: &str) -> Option<f64> {
    let (m, s) = tag.split_once(':')?;
    let (m, s): (u32, f64) = (m.trim().parse().ok()?, s.trim().replace(':', ".").parse().ok()?);
    (0. ..60.5).contains(&s).then_some(m as f64 * 60. + s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn lrc() {
        let l = parse_lrc("[ar:X]\n[offset:+500]\n[00:12.50]Hello  there\n[01:02.00][00:20]again\n[00:30.1]<00:30.10>word <00:30.60>times\n[00:40.00]\nno stamp\n[xx:1]bad\n[00:50.00]I <3 you");
        assert_eq!(
            l,
            [(12., "Hello there"), (19.5, "again"), (29.6, "word times"), (39.5, ""), (49.5, "I <3 you"), (61.5, "again")].map(|(t, s)| (t, s.to_string()))
        );
        assert!(parse_lrc("[[[[]]]]\n[").is_empty());
    }
    #[test]
    fn titles_from_browsers() {
        assert_eq!(clean("Nova - Low Tide (Official Video) [4K]", ""), ("Low Tide".into(), "Nova".into()));
        assert_eq!(clean("Low Tide (feat. Ada)", "Nova - Topic"), ("Low Tide (feat. Ada)".into(), "Nova".into()));
        assert_eq!(clean("Low Tide - 2011 Remaster", "Nova"), ("Low Tide".into(), "Nova".into()));
        assert_eq!(clean("Ünï (", "Ä"), ("Ünï (".into(), "Ä".into()));
    }
    #[test]
    fn the_right_recording_and_plain_fallback() {
        let v = json!([
            {"duration": 300, "syncedLyrics": "[00:01.00]long"},
            {"duration": 181, "plainLyrics": "a\nb"},
            {"duration": 183, "syncedLyrics": "[00:01.00]right"}]);
        assert_eq!(read(best(&v, 180.).unwrap()), (true, vec![(1., "right".into())]));
        assert!(best(&v, 90.).is_none());
        assert_eq!(read(&v[1]), (false, vec![(0., "a".into()), (0., "b".into())]));
    }
}
