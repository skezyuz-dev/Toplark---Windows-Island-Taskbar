//! What is playing, from Windows' own media sessions. Purely event-driven.
use crate::ctx::Ctx;
use crate::logic::rules;
use crate::util::*;
use crate::{icons, input, process, shellwin};
use toplark_gfx::Image;
use toplark_model::{Media, Update};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{Buffer, DataReader, IRandomAccessStreamReference, InputStreamOptions};

pub enum Msg {
    Sessions,
    /// Track, playback state, or position of the player with this id changed.
    Track(String),
    Playback(String),
    Timeline(String),
    PlayPause,
    Next,
    Prev,
    Seek(f64),
    Select(String),
    OpenApp,
    Quit,
}

/// A session with its event subscriptions.
struct Player {
    id: String,
    s: Session,
    tokens: [Option<i64>; 3],
}
impl Player {
    fn new(s: Session, tx: &Sender<Msg>) -> Option<Player> {
        let id = s.SourceAppUserModelId().ok()?.to_string();
        let send = |make: fn(String) -> Msg| {
            let (tx, id) = (tx.clone(), id.clone());
            move || {
                let _ = tx.send(make(id.clone()));
            }
        };
        let (a, b, c) = (send(Msg::Track), send(Msg::Playback), send(Msg::Timeline));
        let tokens = [
            s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                a();
                Ok(())
            }))
            .ok(),
            s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                b();
                Ok(())
            }))
            .ok(),
            s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                c();
                Ok(())
            }))
            .ok(),
        ];
        Some(Player { id, s, tokens })
    }
    fn playing(&self) -> bool {
        self.s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.tokens[0].map(|t| self.s.RemoveMediaPropertiesChanged(t));
        let _ = self.tokens[1].map(|t| self.s.RemovePlaybackInfoChanged(t));
        let _ = self.tokens[2].map(|t| self.s.RemoveTimelinePropertiesChanged(t));
    }
}

#[derive(Default, Clone)]
struct Track {
    title: String,
    artist: String,
    album: String,
    art: Option<Image>,
    art_hash: u64,
}

struct Service {
    ctx: Arc<Ctx>,
    tx: Sender<Msg>,
    manager: Option<Manager>,
    players: Vec<Player>,
    chosen: Option<String>,
    current: String,
    track: Track,
    sent: Option<Media>,
    sent_list: Vec<(String, String)>,
}

pub fn run(ctx: Arc<Ctx>, tx: Sender<Msg>, rx: Receiver<Msg>) {
    let _com = Com::mta();
    let mut s = Service {
        ctx,
        tx,
        manager: None,
        players: vec![],
        chosen: None,
        current: String::new(),
        track: Track::default(),
        sent: None,
        sent_list: vec![],
    };
    // Right after sign-in the media service may not be up yet.
    let mut tries = 0;
    let mut wait_for = Duration::ZERO;
    loop {
        let m = if s.manager.is_none() && tries < 6 { rx.recv_timeout(wait_for) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match m {
            Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(m) => s.handle(m),
            Err(RecvTimeoutError::Timeout) => {
                tries += 1;
                wait_for = Duration::from_secs(5 * tries);
                s.connect();
            }
        }
    }
}

impl Service {
    fn connect(&mut self) {
        let Some(m) = wait(Manager::RequestAsync(), 5.) else { return };
        for current in [true, false] {
            let tx = self.tx.clone();
            let ping = move || {
                let _ = tx.send(Msg::Sessions);
            };
            // The handlers live as long as the manager, which we keep until the thread ends.
            let _ = if current {
                m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                    ping();
                    Ok(())
                }))
            } else {
                m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
                    ping();
                    Ok(())
                }))
            };
        }
        self.manager = Some(m);
        self.sessions();
    }

    fn handle(&mut self, m: Msg) {
        match m {
            Msg::Sessions => self.sessions(),
            Msg::Track(id) if id == self.current => {
                self.read_track();
                self.publish(true);
            }
            Msg::Playback(id) => {
                let before = self.current.clone();
                self.choose();
                if self.current != before {
                    self.read_track();
                }
                if self.current != before || id == self.current {
                    self.publish(true);
                }
            }
            Msg::Timeline(id) if id == self.current => self.publish(false),
            Msg::Track(_) | Msg::Timeline(_) | Msg::Quit => {}
            Msg::Select(id) => {
                self.chosen = Some(id);
                self.sessions();
            }
            Msg::OpenApp => {
                if !self.current.is_empty() {
                    self.ctx.to.shell.send(shellwin::Msg::FocusApp(self.current.clone()));
                }
            }
            Msg::PlayPause => match self.player().map(|p| p.s.clone()) {
                Some(s) => {
                    wait(s.TryTogglePlayPauseAsync(), 1.);
                }
                // Players without a session still listen to the keyboard's media keys.
                None => input::tap(0xB3),
            },
            Msg::Next => match self.player().map(|p| p.s.clone()) {
                Some(s) => {
                    wait(s.TrySkipNextAsync(), 1.);
                }
                None => input::tap(0xB0),
            },
            Msg::Prev => match self.player().map(|p| p.s.clone()) {
                Some(s) => {
                    wait(s.TrySkipPreviousAsync(), 1.);
                }
                None => input::tap(0xB1),
            },
            Msg::Seek(t) => {
                if let Some(s) = self.player().map(|p| p.s.clone()) {
                    wait(s.TryChangePlaybackPositionAsync((t.max(0.) * 1e7) as i64), 1.);
                }
            }
        }
    }

    fn player(&self) -> Option<&Player> {
        self.players.iter().find(|p| p.id == self.current)
    }

    fn sessions(&mut self) {
        let Some(m) = &self.manager else { return };
        let mut fresh = vec![];
        if let Ok(v) = m.GetSessions() {
            for s in v {
                let known = self.players.iter().position(|p| p.s == s);
                fresh.extend(match known {
                    Some(i) => Some(self.players.swap_remove(i)),
                    None => Player::new(s, &self.tx),
                });
            }
        }
        self.players = fresh;
        self.choose();
        self.read_track();
        self.publish(true);
        let mut list: Vec<(String, String)> = self.players.iter().map(|p| (p.id.clone(), app_name(&p.id))).collect();
        list.dedup();
        if list != self.sent_list {
            self.sent_list = list.clone();
            self.ctx.tx.send(Update::MediaSessions(list));
        }
    }

    /// The user's pick, else Windows' choice, unless that is paused while another one plays.
    fn choose(&mut self) {
        if let Some(c) = &self.chosen {
            if self.players.iter().any(|p| p.id == *c) {
                self.current = c.clone();
                return;
            }
        }
        let windows = self.manager.as_ref().and_then(|m| m.GetCurrentSession().ok()).and_then(|s| s.SourceAppUserModelId().ok());
        let windows = windows.map(|s| s.to_string()).unwrap_or_default();
        let is_playing = |id: &str| self.players.iter().any(|p| p.id == id && p.playing());
        self.current = if is_playing(&windows) {
            windows
        } else if is_playing(&self.current) {
            return;
        } else if let Some(p) = self.players.iter().find(|p| p.playing()) {
            p.id.clone()
        } else if self.players.iter().any(|p| p.id == self.current) {
            return;
        } else {
            windows
        };
    }

    fn read_track(&mut self) {
        let Some(p) = self.player() else {
            self.track = Track::default();
            return;
        };
        // Some players answer with an error between two songs; keep the old text until the next event.
        let Some(m) = wait(p.s.TryGetMediaPropertiesAsync(), 2.) else { return };
        let text = |r: windows::core::Result<windows::core::HSTRING>| r.map(|s| s.to_string().trim().to_string()).unwrap_or_default();
        let mut t = Track { title: text(m.Title()), artist: text(m.Artist()), album: text(m.AlbumTitle()), ..Default::default() };
        if t.artist.is_empty() {
            t.artist = text(m.AlbumArtist());
        }
        if let Some(bytes) = m.Thumbnail().ok().and_then(|s| read_stream(&s)) {
            let mut h = DefaultHasher::new();
            bytes.hash(&mut h);
            t.art_hash = h.finish();
            // Same picture, same image id: the UI can skip blurring and tinting again.
            t.art = if t.art_hash == self.track.art_hash { self.track.art.clone() } else { Image::decode(&bytes, 512) };
        }
        self.track = t;
    }

    fn publish(&mut self, force: bool) {
        let m = self.build();
        self.ctx.playing.store(m.as_ref().is_some_and(|m| m.playing), Relaxed);
        self.ctx.spectrum.notify();
        let same = match (&self.sent, &m) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                // Position reports only matter when they disagree with what the UI already extrapolates.
                (a.now() - b.now()).abs() < if force { 0.25 } else { 1. }
                    && a.duration == b.duration
                    && (a.playing, a.rate, a.can_next, a.can_prev, a.can_seek) == (b.playing, b.rate, b.can_next, b.can_prev, b.can_seek)
                    && (&a.session, &a.title, &a.artist, &a.album, &a.art) == (&b.session, &b.title, &b.artist, &b.album, &b.art)
            }
            _ => false,
        };
        if !same {
            self.sent = m.clone();
            self.ctx.tx.send(Update::Media(m));
        }
    }

    fn build(&self) -> Option<Media> {
        let p = self.player()?;
        let info = p.s.GetPlaybackInfo().ok()?;
        let status = info.PlaybackStatus().ok()?;
        if self.track.title.is_empty() || status == Status::Closed {
            return None;
        }
        let playing = status == Status::Playing;
        let rate = info.PlaybackRate().and_then(|r| r.Value()).ok().filter(|r| r.is_finite() && (0.1..=16.).contains(r)).unwrap_or(1.);
        let c = info.Controls().ok();
        let can = |f: fn(&windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackControls) -> windows::core::Result<bool>| {
            c.as_ref().is_some_and(|c| f(c).unwrap_or(false))
        };
        let (mut position, mut duration) = (0., 0.);
        if let Ok(t) = p.s.GetTimelineProperties() {
            let secs = |r: windows::core::Result<windows::Foundation::TimeSpan>| r.map(|t| t.Duration as f64 / 1e7).unwrap_or(0.);
            let start = secs(t.StartTime());
            duration = (secs(t.EndTime()) - start).max(0.);
            position = (secs(t.Position()) - start).max(0.);
            // Live streams report absurd ends.
            if duration > 7. * 86400. {
                duration = 0.;
            }
            if playing {
                let age = t.LastUpdatedTime().map(|d| age_secs(d.UniversalTime)).unwrap_or(0.);
                // Players that never set the time stamp give an age of centuries.
                if (0. ..12. * 3600.).contains(&age) {
                    position += age * rate;
                }
            }
            if duration > 0. {
                position = position.min(duration);
            }
        }
        Some(Media {
            session: p.id.clone(),
            app_name: app_name(&p.id),
            app_icon: app_icon(&p.id),
            title: self.track.title.clone(),
            artist: self.track.artist.clone(),
            album: self.track.album.clone(),
            art: self.track.art.clone(),
            playing,
            position,
            duration,
            at: Instant::now(),
            rate,
            can_next: can(|c| c.IsNextEnabled()),
            can_prev: can(|c| c.IsPreviousEnabled()),
            can_seek: duration > 0. && can(|c| c.IsPlaybackPositionEnabled()),
        })
    }
}

/// Seconds since a FILETIME-style stamp.
fn age_secs(stamp: i64) -> f64 {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.);
    unix + 11_644_473_600. - stamp as f64 / 1e7
}

/// Session ids are app ids, or for older programs just "Spotify.exe".
fn exe_of(id: &str) -> Option<String> {
    let l = id.to_lowercase();
    if !l.ends_with(".exe") {
        return None;
    }
    if l.contains(":\\") {
        return Some(id.to_string());
    }
    process::list(&mut vec![]).into_iter().filter(|p| p.name.eq_ignore_ascii_case(id)).find_map(|p| process::path(p.pid))
}
fn app_name(id: &str) -> String {
    icons::app_name(id).or_else(|| exe_of(id).map(|p| process::friendly_name(&p))).unwrap_or_else(|| {
        // "Vendor.App_hash!App" at least gives us "App".
        let s = id.split(['_', '!']).next().unwrap_or(id);
        rules::exe_stem(s.rsplit_once('.').filter(|(_, e)| !e.eq_ignore_ascii_case("exe")).map_or(s, |x| x.1))
    })
}
fn app_icon(id: &str) -> Option<Image> {
    icons::of_app(id).or_else(|| icons::of_path(&exe_of(id)?))
}

/// Reads a small in-memory stream such as cover art.
pub fn read_stream(r: &IRandomAccessStreamReference) -> Option<Vec<u8>> {
    let s = wait(r.OpenReadAsync(), 2.)?;
    let n = s.Size().ok().filter(|n| (1..=32 << 20).contains(n))? as u32;
    let buf = Buffer::Create(n).ok()?;
    let op = s.ReadAsync(&buf, n, InputStreamOptions::None).ok()?;
    let (tx, rx) = mpsc::channel();
    // As in `util::wait`: the result stays on this thread.
    op.SetCompleted(&windows_future::AsyncOperationWithProgressCompletedHandler::new(move |_, _| {
        let _ = tx.send(());
        Ok(())
    }))
    .ok()?;
    rx.recv_timeout(Duration::from_secs(3)).ok()?;
    let got = op.GetResults().ok()?;
    let mut v = vec![0; got.Length().ok()? as usize];
    DataReader::FromBuffer(&got).ok()?.ReadBytes(&mut v).ok()?;
    let _ = s.Close();
    Some(v)
}
