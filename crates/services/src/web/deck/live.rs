//! What the phone sees of the PC. Each part is sent when it changes, not on every tick.
use super::super::ws;
use super::{close, Out};
use crate::shared::{Live, Shared};
use toplark_gfx::Image;
use toplark_model::{App, Media, StartItem};
use serde_json::{json, Value};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

const MAX_APPS: usize = 400;
const MAX_PINS: usize = 24;

/// The only place that writes to the socket after the handshake.
pub fn write_all(mut s: TcpStream, rx: Receiver<Out>, shared: &Shared, allowed: &AtomicBool) {
    let mut seen = Seen::default();
    while let Ok(first) = rx.recv() {
        let mut live = false;
        for m in std::iter::once(first).chain(std::iter::from_fn(|| rx.try_recv().ok())) {
            let sent = match m {
                Out::Text(t) => ws::write(&mut s, 1, t.as_bytes()),
                Out::Frame(op, b) => ws::write(&mut s, op, &b),
                Out::Live => {
                    live = true;
                    Ok(())
                }
                Out::Bye => return close(s),
            };
            if sent.is_err() {
                return close(s);
            }
        }
        // A phone that is still waiting learns nothing about the PC.
        if live && allowed.load(Ordering::SeqCst) {
            for v in seen.news(shared, &shared.live_now()) {
                if ws::write(&mut s, 1, v.to_string().as_bytes()).is_err() {
                    return close(s);
                }
            }
        }
    }
    close(s)
}

#[derive(Default)]
struct Seen {
    media: Option<(Value, f64, Instant)>,
    art: Option<u64>,
    volume: Value,
    stats: Value,
    apps: Option<(Arc<Vec<App>>, Vec<String>)>,
}
impl Seen {
    fn news(&mut self, shared: &Shared, l: &Live) -> Vec<Value> {
        let mut out = vec![];
        let volume = json!({"t": "vol", "v": (l.volume * 100.).round() / 100., "m": l.muted, "mic": l.mic_muted});
        if volume != self.volume {
            out.push(volume.clone());
            self.volume = volume;
        }
        let round = |v: Option<f32>| v.map(|v| v.round() as i32);
        let [cpu, gpu, ram, temp] = l.stats.map(round);
        let stats = json!({"t": "stats", "cpu": cpu, "gpu": gpu, "ram": ram, "temp": temp});
        if stats != self.stats {
            out.push(stats.clone());
            self.stats = stats;
        }
        self.media(l.media.as_ref(), &mut out);

        let pins = pins(shared);
        if !self.apps.as_ref().is_some_and(|(a, p)| Arc::ptr_eq(a, &l.apps) && *p == pins) {
            let find = |id: &String| l.apps.iter().find(|a| a.id == *id);
            let shown: Vec<Value> = pins
                .iter()
                .filter_map(find)
                .take(MAX_PINS)
                .map(|a| json!({"id": a.id, "name": a.name, "icon": a.icon.as_ref().and_then(|i| data_url(i, 64))}))
                .collect();
            let all: Vec<Value> = l.apps.iter().take(MAX_APPS).map(|a| json!([a.id, a.name])).collect();
            out.push(json!({"t": "apps", "pins": shown, "all": all}));
            self.apps = Some((l.apps.clone(), pins));
        }
        out
    }
    fn media(&mut self, m: Option<&Media>, out: &mut Vec<Value>) {
        let Some(m) = m else {
            if self.media.take().is_some() {
                out.push(json!({"t": "media"}));
            }
            return;
        };
        let mut v = json!({
            "t": "media", "title": m.title, "artist": m.artist, "app": m.app_name, "playing": m.playing, "dur": m.duration,
            "rate": m.rate, "seek": m.can_seek, "next": m.can_next, "prev": m.can_prev, "art": m.art.as_ref().map(Image::id)
        });
        let now = m.now();
        // The phone keeps counting by itself; the position is news only after a jump.
        let same = self.media.as_ref().is_some_and(|(old, pos, at)| {
            let expected = pos + if m.playing { at.elapsed().as_secs_f64() * m.rate } else { 0. };
            *old == v && (expected - now).abs() < 1.5
        });
        if !same {
            self.media = Some((v.clone(), now, Instant::now()));
            v["pos"] = json!(now);
            out.push(v);
        }
        if let Some(a) = m.art.as_ref().filter(|a| self.art != Some(a.id())) {
            self.art = Some(a.id());
            out.push(json!({"t": "art", "id": a.id(), "src": data_url(a, 320)}));
        }
    }
}

/// The launcher first, then what is pinned in Start and on the taskbar.
fn pins(shared: &Shared) -> Vec<String> {
    let c = shared.config();
    let start = c.start.pins.iter().flat_map(|p| match p {
        StartItem::App(a) => vec![a.clone()],
        StartItem::Folder { apps, .. } => apps.clone(),
    });
    let mut v: Vec<String> = vec![];
    for id in c.launcher.iter().cloned().chain(start).chain(c.taskbar.pins.iter().cloned()) {
        if !v.contains(&id) {
            v.push(id);
        }
    }
    v
}

fn data_url(i: &Image, max: u32) -> Option<String> {
    Some(format!("data:image/png;base64,{}", ws::base64(&shrink(i, max)?.to_png()?)))
}
/// Averages blocks of pixels until neither side exceeds `max`.
fn shrink(i: &Image, max: u32) -> Option<Image> {
    let (w, h) = (i.width() as usize, i.height() as usize);
    let k = (w.max(h) as f32 / max.max(1) as f32).max(1.);
    if k == 1. {
        return Some(i.clone());
    }
    let (nw, nh) = (((w as f32 / k) as usize).max(1), ((h as f32 / k) as usize).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1).min(h));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1).min(w));
            let mut sum = [0u32; 4];
            for row in y0..y1 {
                for p in i.data()[(row * w + x0) * 4..(row * w + x1) * 4].chunks_exact(4) {
                    sum.iter_mut().zip(p).for_each(|(s, p)| *s += *p as u32);
                }
            }
            let n = ((y1 - y0) * (x1 - x0)).max(1) as u32;
            out.extend(sum.map(|s| (s / n) as u8));
        }
    }
    Image::from_premul(nw as u32, nh as u32, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shrinks_any_shape() {
        for (w, h, want) in [(100, 100, (64, 64)), (1000, 3, (64, 1)), (10, 20, (10, 20)), (1, 500, (1, 64))] {
            let i = Image::from_rgba(w, h, vec![200; (w * h * 4) as usize]).unwrap();
            let s = shrink(&i, 64).unwrap();
            assert_eq!((s.width(), s.height()), want);
            assert_eq!(s.data()[0], i.data()[0]);
        }
    }
}
