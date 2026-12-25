//! How far away a host is, and whether a site is up, only for the widgets that ask. Uses ordinary
//! connections: real pings need administrator rights.
use super::http;
use crate::shared::Shared;
use toplark_model::{Update, WidgetKind};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PING_EVERY: Duration = Duration::from_secs(10);
const SITE_EVERY: Duration = Duration::from_secs(60);
pub const DEFAULT_HOST: &str = "1.1.1.1";

#[derive(Clone, Debug, PartialEq)]
struct Target {
    /// As typed in the widget: the key in `State::pings`.
    name: String,
    site: bool,
}
fn targets(shared: &Shared) -> Vec<Target> {
    let c = shared.config();
    let mut v: Vec<Target> = vec![];
    let ledge = c.ledge.widgets.iter().map(|k| (*k, String::new()));
    for (kind, text) in c.widgets.iter().map(|w| (w.kind, w.text.trim().to_string())).chain(ledge) {
        let t = match kind {
            WidgetKind::Ping => Target { name: if text.is_empty() { DEFAULT_HOST.into() } else { text }, site: false },
            WidgetKind::SiteCheck if !text.is_empty() => Target { name: text, site: true },
            _ => continue,
        };
        if !v.contains(&t) && v.len() < 20 {
            v.push(t);
        }
    }
    v
}

/// Any message means "the settings may have changed".
pub fn run(shared: Arc<Shared>, rx: Receiver<()>) {
    let mut last: Vec<(Target, Option<f32>, Instant)> = vec![];
    let mut shown = false;
    loop {
        let want = targets(&shared);
        last.retain(|l| want.contains(&l.0));
        let mut fresh = false;
        for t in &want {
            let every = if t.site { SITE_EVERY } else { PING_EVERY };
            if last.iter().any(|l| l.0 == *t && l.2.elapsed() + Duration::from_millis(200) < every) {
                continue;
            }
            let ms = measure(t).map(|d| d.as_secs_f32() * 1000.);
            last.retain(|l| l.0 != *t);
            last.push((t.clone(), ms, Instant::now()));
            fresh = true;
        }
        if fresh || (shown && want.is_empty()) {
            let list = want.iter().filter_map(|t| last.iter().find(|l| l.0 == *t)).map(|l| (l.0.name.clone(), l.1)).collect();
            shared.tx.send(Update::Pings(list));
            shown = !want.is_empty();
        }
        let r = if want.is_empty() { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { rx.recv_timeout(PING_EVERY) };
        if r == Err(RecvTimeoutError::Disconnected) {
            return;
        }
    }
}

fn measure(t: &Target) -> Option<Duration> {
    if t.site {
        let url = if t.name.contains("://") { t.name.clone() } else { format!("https://{}", t.name) };
        return (url.starts_with("http://") || url.starts_with("https://")).then(|| http::check(&url)).flatten();
    }
    let host = t.name.split("://").last()?.split('/').next()?;
    connect_time(host)
}
/// The time one round trip of a new connection takes. A refused connection answered just as fast.
fn connect_time(host: &str) -> Option<Duration> {
    let (name, port) = match host.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => (h, Some(p.parse::<u16>().ok()?)),
        _ => (host, None),
    };
    let ports = port.map_or(vec![443, 80, 53], |p| vec![p]);
    let ip: IpAddr = (name, 0).to_socket_addrs().ok()?.min_by_key(|a| a.is_ipv6())?.ip();
    ports.into_iter().find_map(|p| {
        let t = Instant::now();
        match TcpStream::connect_timeout(&SocketAddr::new(ip, p), Duration::from_secs(2)) {
            Ok(_) => Some(t.elapsed()),
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => Some(t.elapsed()),
            Err(_) => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connection_time_of_this_machine() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(connect_time(&l.local_addr().unwrap().to_string()).is_some());
        assert!(connect_time("127.0.0.1:x").is_none());
        assert!(connect_time("").is_none());
    }
}
