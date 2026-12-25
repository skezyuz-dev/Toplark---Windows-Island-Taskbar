//! Shows when OBS records or streams.
use crate::ctx::Ctx;
use crate::logic::obs::ObsState;
use crate::record;
use toplark_model::{Recording, Update};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Default)]
pub struct Obs {
    log: Option<PathBuf>,
    read: u64,
    state: ObsState,
    since: Option<Instant>,
}
impl Obs {
    /// Called with every process listing.
    pub fn tick(&mut self, running: bool, ctx: &Ctx) {
        let before = self.state;
        if running {
            self.follow();
        } else {
            *self = Obs { since: self.since, ..Default::default() };
        }
        if self.state == before || record::active() {
            return;
        }
        let on = self.state.recording || self.state.live;
        self.since = on.then(|| self.since.unwrap_or_else(Instant::now));
        ctx.tx.send(Update::Recording(self.since.map(|since| Recording { since, source: "OBS".into(), live: self.state.live })));
    }
    fn follow(&mut self) {
        if self.log.is_none() {
            let dir = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("obs-studio\\logs"));
            self.log = dir.and_then(|d| std::fs::read_dir(d).ok()).and_then(|d| {
                d.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).max().map(|e| e.1)
            });
            self.read = 0;
        }
        let Some(mut f) = self.log.as_ref().and_then(|l| std::fs::File::open(l).ok()) else { return };
        let mut b = vec![];
        if f.seek(SeekFrom::Start(self.read)).is_err() || f.take(8 << 20).read_to_end(&mut b).is_err() {
            return;
        }
        // Leave a half-written line for the next round.
        let end = b.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
        self.read += end as u64;
        self.state.read(&String::from_utf8_lossy(&b[..end]));
    }
}
