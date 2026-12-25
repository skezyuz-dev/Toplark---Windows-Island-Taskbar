//! The two small servers: one for phones on the same network, open only while sharing or the remote
//! is on, and one for scripts on this PC, on the loopback address.
//!
//! Rules every request from the network has to pass: it comes from nearby, it names our address as
//! `Host` (a page on the internet that points its own name at us does not), an `Origin` must be our
//! own page, and the path starts with a secret from the QR code.
mod deck;
mod gate;
mod http;
mod net;
mod script;
mod share;
mod ws;

use crate::shared::{toast, Shared};
use http::{respond, Request, Server};
use toplark_model::*;
use std::net::{Ipv4Addr, TcpStream};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

pub enum Msg {
    Do(Action),
    ConfigChanged,
    Quit(Sender<()>),
}

/// How often to look whether the PC has moved to another network while a page is open.
const ADDRESS_CHECK: Duration = Duration::from_secs(10);
const MAX_PHONE_CONNECTIONS: usize = 48;

/// A panic in one connection must not take the feature down for the others.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What all phone connections share.
struct Phones {
    shared: Arc<Shared>,
    share: share::Share,
    deck: Arc<deck::Deck>,
}
impl Phones {
    fn new(shared: Arc<Shared>) -> Arc<Phones> {
        Arc::new(Phones { share: share::Share::default(), deck: Arc::new(deck::Deck::load(shared.clone())), shared })
    }
    fn serve(self: &Arc<Self>, s: TcpStream) {
        let (Ok(peer), Ok(own)) = (s.peer_addr(), s.local_addr()) else { return };
        if !net::nearby(peer.ip(), own.ip()) {
            return;
        }
        let host = own.to_string();
        let r = match http::read_request(s) {
            Ok(r) => r,
            Err((s, status)) => {
                if status != 0 {
                    let _ = respond(&s, status, "text/plain", &host, b"");
                }
                return;
            }
        };
        if !own_page(&r, &host) {
            let _ = respond(r.stream(), 403, "text/plain", &host, b"Refused");
            return;
        }
        let path = r.path.clone();
        let mut parts = path.trim_start_matches('/').splitn(3, '/');
        let (area, token, rest) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next());
        let done = match (area, rest) {
            // Without the last slash the page's relative addresses would lose the token.
            ("s", Some(rest)) if self.share.knows(token) => self.share.serve(&self.shared, r, rest, &host),
            ("d", Some(rest)) if self.deck.knows(token) => self.deck.clone().serve(r, rest, &host),
            _ => respond(r.stream(), 404, "text/plain; charset=utf-8", &host, "This link is no longer active. Scan the code on the PC again.".as_bytes()),
        };
        // A phone that went away in the middle is not worth a word.
        drop(done);
    }
}
/// Refuses other sites' pages (Origin) and names that merely resolve to us (Host).
fn own_page(r: &Request, host: &str) -> bool {
    r.header("host") == Some(host) && r.header("origin").is_none_or(|o| o == format!("http://{host}"))
}

pub fn run(shared: Arc<Shared>, rx: Receiver<Msg>) {
    let phones = Phones::new(shared.clone());
    let mut open: Option<(Server, Ipv4Addr)> = None;
    let mut scripts: Option<Server> = None;
    phones.deck.publish("");
    loop {
        match (shared.config().scripts_enabled, scripts.is_some()) {
            (true, false) => scripts = script::start(shared.clone(), SCRIPT_PORT).ok(),
            (false, true) => scripts = None,
            _ => {}
        }
        let m = match &open {
            Some(_) => rx.recv_timeout(ADDRESS_CHECK),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match m {
            Ok(Msg::Do(a)) => act(&shared, &phones, &mut open, a),
            Ok(Msg::ConfigChanged) => {}
            Ok(Msg::Quit(done)) => {
                shared.listen_live(None);
                phones.deck.stop();
                drop((open, scripts));
                let _ = done.send(());
                return;
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                if let (Some((_, ip)), Some(now)) = (&mut open, net::lan_address()) {
                    if *ip != now {
                        *ip = now;
                        publish(&shared, &phones, &open);
                    }
                }
            }
        }
    }
}

fn act(shared: &Arc<Shared>, phones: &Arc<Phones>, open: &mut Option<(Server, Ipv4Addr)>, a: Action) {
    match a {
        Action::ShareStart | Action::DeckStart => {
            if open.is_none() {
                *open = listen(phones);
                if open.is_none() {
                    shared.tx.send(toast("Not on a network", "Connect this PC to the same Wi-Fi as your phone and try again.", 6.));
                    return;
                }
            }
            if a == Action::ShareStart {
                phones.share.start();
            } else {
                phones.deck.start();
            }
        }
        Action::ShareStop => phones.share.stop(),
        Action::DeckStop => phones.deck.stop(),
        Action::DeckAllow(id, yes) => phones.deck.allow(&id, yes),
        Action::DeckForget(id) => phones.deck.forget(&id),
        _ => {}
    }
    if !phones.share.on() && !phones.deck.on() {
        *open = None;
    }
    publish(shared, phones, open);
}

/// The usual port, so a page kept on the phone's home screen works again; any other when it is
/// taken.
fn listen(phones: &Arc<Phones>) -> Option<(Server, Ipv4Addr)> {
    let ip = net::lan_address()?;
    [PHONE_PORT, 0].into_iter().find_map(|port| {
        let p = phones.clone();
        Server::start(Ipv4Addr::UNSPECIFIED, port, MAX_PHONE_CONNECTIONS, move |s| p.serve(s)).ok().map(|s| (s, ip))
    })
}
fn publish(shared: &Shared, phones: &Phones, open: &Option<(Server, Ipv4Addr)>) {
    let base = open.as_ref().map(|(s, ip)| format!("http://{ip}:{}", s.addr.port())).unwrap_or_default();
    shared.tx.send(Update::Share(phones.share.state(&base)));
    phones.deck.publish(&base);
}
