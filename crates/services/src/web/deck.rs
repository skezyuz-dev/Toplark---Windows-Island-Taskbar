//! The phone as a remote: one page, one WebSocket. A phone gets a secret of its own when it first
//! connects and can do nothing until the person at the PC allows it.
use super::http::{self, respond, Request};
use super::{gate, lock, net, ws};
use crate::shared::{toast, Shared};
use crate::store;
use toplark_model::{Action, Button, Deck as State, Phone, PowerAction, RemoteInput, Update};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::net::{Shutdown, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod live;

const PAGE: &str = include_str!("deck.html");
/// The page sends a sign of life every 10 seconds.
const SILENCE: Duration = Duration::from_secs(35);
/// Phones waiting for an answer at one time, and new ones per minute.
const MAX_WAITING: usize = 4;
const MAX_JOINS: usize = 8;
const MAX_TEXT: usize = 4000;

#[derive(Clone, Serialize, Deserialize)]
struct Known {
    #[serde(flatten)]
    phone: Phone,
    /// Hash of the phone's secret. The secret itself is random and long, so a plain hash is enough.
    secret: String,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    token: String,
    phones: Vec<Known>,
}
#[derive(Default)]
struct Inner {
    on: bool,
    base: String,
    saved: Saved,
    joins: Vec<Instant>,
}
pub(super) enum Out {
    Text(String),
    Frame(u8, Vec<u8>),
    /// Something about the PC may have changed.
    Live,
    Bye,
}
struct Conn {
    n: u64,
    phone: String,
    allowed: Arc<AtomicBool>,
    out: Sender<Out>,
}
pub struct Deck {
    shared: Arc<Shared>,
    file: PathBuf,
    inner: Mutex<Inner>,
    conns: Arc<Mutex<Vec<Conn>>>,
}

/// What the page sends.
#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum In {
    Hello {
        #[serde(default)]
        secret: String,
        #[serde(default)]
        name: String,
    },
    Move { x: f32, y: f32 },
    Scroll { x: f32, y: f32 },
    Button { b: String, d: bool },
    Text { s: String },
    Key { k: String },
    /// Hold or let go, for the game pad.
    Hold { k: String, d: bool },
    Do {
        a: String,
        #[serde(default)]
        v: serde_json::Value,
    },
    Alive,
}

fn digest(secret: &str) -> String {
    let mut h = sha1_smol::Sha1::new();
    h.update(secret.as_bytes());
    h.digest().to_string()
}

impl Deck {
    pub fn load(shared: Arc<Shared>) -> Deck {
        let file = shared.dir.join("phones.json");
        let saved: Saved = store::load_json(&file).unwrap_or_default();
        Deck { shared, file, inner: Mutex::new(Inner { saved, ..Default::default() }), conns: Default::default() }
    }
    fn save(&self, i: &Inner) {
        let phones = i.saved.phones.iter().filter(|p| p.phone.allowed.is_some()).cloned().collect();
        let _ = store::save_json(&self.file, &Saved { token: i.saved.token.clone(), phones });
    }
    pub fn on(&self) -> bool {
        lock(&self.inner).on
    }
    pub fn knows(&self, token: &str) -> bool {
        let i = lock(&self.inner);
        i.on && !i.saved.token.is_empty() && http::same(&i.saved.token, token)
    }
    /// The address stays the same, so the page can live on the phone's home screen. Knowing it is
    /// not enough: every phone has to be allowed.
    pub fn start(&self) {
        let mut i = lock(&self.inner);
        if i.saved.token.is_empty() {
            i.saved.token = store::random_hex(12).unwrap_or_default();
            self.save(&i);
        }
        i.on = !i.saved.token.is_empty();
        let conns = self.conns.clone();
        self.shared.listen_live(Some(Box::new(move || {
            for c in lock(&conns).iter() {
                let _ = c.out.send(Out::Live);
            }
        })));
    }
    pub fn stop(&self) {
        self.shared.listen_live(None);
        let mut i = lock(&self.inner);
        i.on = false;
        i.saved.phones.retain(|p| p.phone.allowed.is_some());
        drop(i);
        for c in lock(&self.conns).drain(..) {
            c.allowed.store(false, Ordering::SeqCst);
            let _ = c.out.send(Out::Bye);
        }
    }
    pub fn allow(&self, id: &str, yes: bool) {
        let mut i = lock(&self.inner);
        if let Some(p) = i.saved.phones.iter_mut().find(|p| p.phone.id == id) {
            p.phone.allowed = Some(yes);
        }
        self.save(&i);
        drop(i);
        for c in lock(&self.conns).iter().filter(|c| c.phone == id) {
            c.allowed.store(yes, Ordering::SeqCst);
            let _ = c.out.send(Out::Text(if yes { hello_ok() } else { r#"{"t":"no"}"#.into() }));
            let _ = c.out.send(if yes { Out::Live } else { Out::Bye });
        }
    }
    pub fn forget(&self, id: &str) {
        let mut i = lock(&self.inner);
        i.saved.phones.retain(|p| p.phone.id != id);
        self.save(&i);
        drop(i);
        for c in lock(&self.conns).iter().filter(|c| c.phone == id) {
            c.allowed.store(false, Ordering::SeqCst);
            let _ = c.out.send(Out::Text(r#"{"t":"forgotten"}"#.into()));
            let _ = c.out.send(Out::Bye);
        }
    }
    pub fn publish(&self, base: &str) {
        lock(&self.inner).base = base.to_string();
        self.publish_again();
    }
    fn publish_again(&self) {
        let online: Vec<String> = lock(&self.conns).iter().map(|c| c.phone.clone()).collect();
        let i = lock(&self.inner);
        let url = if i.on { format!("{}/d/{}/", i.base, i.saved.token) } else { String::new() };
        let (qr, qr_size) = if i.on { net::qr(&url) } else { Default::default() };
        let phones = i.saved.phones.iter().map(|k| Phone { connected: online.contains(&k.phone.id), ..k.phone.clone() }).collect();
        self.shared.tx.send(Update::Deck(State { on: i.on, url, qr, qr_size, phones }));
    }

    pub fn serve(self: Arc<Self>, r: Request, rest: &str, host: &str) -> io::Result<()> {
        match (r.method.as_str(), rest) {
            ("GET", "") => respond(r.stream(), 200, "text/html; charset=utf-8", host, PAGE.as_bytes()),
            ("GET", "ws") => self.connect(r, host),
            _ => respond(r.stream(), 404, "text/plain", host, b""),
        }
    }

    fn connect(self: Arc<Self>, r: Request, host: &str) -> io::Result<()> {
        let upgrade = r.header("upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
        // Browsers always say where a WebSocket comes from, so here a missing Origin is refused too.
        let (Some(key), true, Some(_)) = (r.header("sec-websocket-key"), upgrade, r.header("origin")) else {
            return respond(r.stream(), 400, "text/plain", host, b"");
        };
        let accept = ws::accept_key(key);
        let mut s = r.stream().try_clone()?;
        write!(s, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n")?;
        s.set_read_timeout(Some(SILENCE))?;
        let mut body = r.body;
        let ws::In::Text(first) = ws::read(&mut body)? else { return Ok(()) };
        let Ok(In::Hello { secret, name }) = serde_json::from_str(&first) else { return Ok(()) };
        let Some((phone, fresh)) = self.admit(&secret, &name) else {
            ws::write(&mut s, 1, br#"{"t":"busy"}"#)?;
            return ws::write(&mut s, 8, &[]);
        };
        if phone.allowed == Some(false) {
            ws::write(&mut s, 1, br#"{"t":"no"}"#)?;
            return ws::write(&mut s, 8, &[]);
        }

        static NEXT: AtomicU64 = AtomicU64::new(1);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let (out, rx) = channel();
        let allowed = Arc::new(AtomicBool::new(phone.allowed == Some(true)));
        if let Some(secret) = fresh {
            let _ = out.send(Out::Text(serde_json::json!({"t": "new", "secret": secret}).to_string()));
        }
        let greeting = if phone.allowed == Some(true) { hello_ok() } else { serde_json::json!({"t": "wait", "name": phone.name}).to_string() };
        let _ = out.send(Out::Text(greeting));
        let _ = out.send(Out::Live);
        lock(&self.conns).push(Conn { n, phone: phone.id.clone(), allowed: allowed.clone(), out: out.clone() });
        // An answer given between admitting the phone and listing the connection must not be lost.
        match lock(&self.inner).saved.phones.iter().find(|p| p.phone.id == phone.id).map(|p| p.phone.allowed) {
            Some(Some(true)) if phone.allowed.is_none() => {
                allowed.store(true, Ordering::SeqCst);
                let _ = out.send(Out::Text(hello_ok()));
            }
            Some(Some(true)) | Some(None) => {}
            _ => drop(out.send(Out::Bye)),
        }
        self.publish_again();
        if phone.allowed.is_none() {
            self.shared.tx.send(toast(format!("{} wants to be a remote", phone.name), "If it is yours, allow it under Phone remote.", 8.));
        }
        let (shared, ok) = (self.shared.clone(), allowed.clone());
        crate::spawn("toplark-deck-out", move || live::write_all(s, rx, &shared, &ok));

        let mut hands = Hands { shared: self.shared.clone(), buttons: vec![], keys: vec![], budget: Budget::new() };
        while let Ok(m) = ws::read(&mut body) {
            match m {
                ws::In::Text(t) => {
                    if allowed.load(Ordering::SeqCst) {
                        if let Ok(m) = serde_json::from_str(&t) {
                            hands.take(m);
                        }
                    }
                }
                ws::In::Ping(p) => drop(out.send(Out::Frame(10, p))),
                ws::In::Other => {}
                ws::In::Close => break,
            }
        }
        hands.let_go();
        let _ = out.send(Out::Bye);
        let _ = body.get_ref().shutdown(Shutdown::Both);
        lock(&self.conns).retain(|c| c.n != n);
        self.publish_again();
        Ok(())
    }

    /// The phone behind a secret; without a known one, a new phone and its secret.
    fn admit(&self, secret: &str, name: &str) -> Option<(Phone, Option<String>)> {
        let hash = digest(secret);
        let online: Vec<String> = lock(&self.conns).iter().map(|c| c.phone.clone()).collect();
        let mut i = lock(&self.inner);
        if !i.on {
            return None;
        }
        if let Some(p) = i.saved.phones.iter().find(|p| http::same(&p.secret, &hash)) {
            // Several tabs are fine, a flood of them is not.
            return (online.iter().filter(|o| **o == p.phone.id).count() < 4).then(|| (p.phone.clone(), None));
        }
        i.joins.retain(|t| t.elapsed() < Duration::from_secs(60));
        if i.joins.len() >= MAX_JOINS {
            return None;
        }
        let waiting = |p: &Known| p.phone.allowed.is_none();
        if i.saved.phones.iter().filter(|p| waiting(p)).count() >= MAX_WAITING {
            // One that gave up makes room for the next.
            let gone = i.saved.phones.iter().position(|p| waiting(p) && !online.contains(&p.phone.id))?;
            i.saved.phones.remove(gone);
        }
        i.joins.push(Instant::now());
        let (id, secret) = (store::random_hex(6).ok()?, store::random_hex(20).ok()?);
        // The number is on the phone's screen too, so a stranger's phone is not allowed by mistake.
        let code = 1000 + store::hash64(id.as_bytes()) % 9000;
        let name: String = name.chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(24).collect();
        let name = format!("{} {code}", if name.trim().is_empty() { "Phone" } else { name.trim() });
        let phone = Phone { id, name, allowed: None, connected: false };
        i.saved.phones.push(Known { phone: phone.clone(), secret: digest(&secret) });
        Some((phone, Some(secret)))
    }
}
fn hello_ok() -> String {
    serde_json::json!({"t": "ok", "pc": net::pc_name()}).to_string()
}

/// Allows bursts, stops floods.
struct Budget {
    left: f32,
    at: Instant,
}
impl Budget {
    const RATE: f32 = 250.;
    const BURST: f32 = 400.;
    fn new() -> Budget {
        Budget { left: Budget::BURST, at: Instant::now() }
    }
    fn spend(&mut self) -> bool {
        self.left = (self.left + self.at.elapsed().as_secs_f32() * Budget::RATE).min(Budget::BURST);
        self.at = Instant::now();
        self.left -= 1.;
        if self.left < 0. {
            self.left = 0.;
            return false;
        }
        true
    }
}

/// Turns one phone's messages into actions and remembers what it holds down.
struct Hands {
    shared: Arc<Shared>,
    buttons: Vec<Button>,
    keys: Vec<String>,
    budget: Budget,
}
impl Hands {
    fn input(&self, i: RemoteInput) {
        gate::run(&self.shared, Action::Remote(i));
    }
    fn take(&mut self, m: In) {
        // Letting go is always heard, or a flood would leave a button pressed.
        let release = matches!(m, In::Button { d: false, .. } | In::Hold { d: false, .. });
        if !self.budget.spend() && !release {
            return;
        }
        let c = |v: f32| v.clamp(-3000., 3000.);
        match m {
            In::Move { x, y } => self.input(RemoteInput::MouseMove(c(x), c(y))),
            In::Scroll { x, y } => self.input(RemoteInput::Scroll(c(x), c(y))),
            In::Button { b, d } => {
                let b = match b.as_str() {
                    "l" => Button::Left,
                    "r" => Button::Right,
                    "m" => Button::Middle,
                    _ => return,
                };
                self.buttons.retain(|x| *x != b);
                if d {
                    self.buttons.push(b);
                }
                self.input(RemoteInput::MouseButton(b, d));
            }
            In::Text { s } => {
                let s: String = s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(MAX_TEXT).collect();
                if !s.is_empty() {
                    self.input(RemoteInput::Text(s));
                }
            }
            In::Key { k } => self.input(RemoteInput::Key(k)),
            In::Hold { k, d } => {
                if !gate::valid_key(&k) || (d && self.keys.len() > 12) {
                    return;
                }
                self.keys.retain(|x| *x != k);
                if d {
                    self.keys.push(k.clone());
                }
                self.input(RemoteInput::KeyState(k, d));
            }
            In::Do { a, v } => {
                if let Some(a) = self.named(&a, &v) {
                    gate::run(&self.shared, a);
                }
            }
            In::Hello { .. } | In::Alive => {}
        }
    }
    fn named(&self, a: &str, v: &serde_json::Value) -> Option<Action> {
        let num = || v.as_f64().filter(|n| n.is_finite());
        Some(match a {
            "playpause" => Action::MediaPlayPause,
            "next" => Action::MediaNext,
            "prev" => Action::MediaPrev,
            "seek" => Action::MediaSeek(num()?.clamp(0., 360_000.)),
            "vol" => Action::SetVolume(num()?.clamp(0., 1.) as f32),
            "mute" => Action::ToggleMute,
            "mic" => Action::ToggleMic,
            "shot" => Action::Screenshot,
            "rec" => Action::ToggleRecording,
            "desktop" => Action::ShowDesktop,
            "lock" => Action::Power(PowerAction::Lock),
            "sleep" => Action::Power(PowerAction::Sleep),
            "restart" => Action::Power(PowerAction::Restart),
            "shutdown" => Action::Power(PowerAction::ShutDown),
            // Only what is in the PC's own list of apps, never a path of the phone's choosing.
            "open" => {
                let id = v.as_str()?;
                Action::Launch(self.shared.live_now().apps.iter().find(|x| x.id == id)?.id.clone())
            }
            _ => return None,
        })
    }
    fn let_go(&mut self) {
        for b in std::mem::take(&mut self.buttons) {
            self.input(RemoteInput::MouseButton(b, false));
        }
        for k in std::mem::take(&mut self.keys) {
            self.input(RemoteInput::KeyState(k, false));
        }
    }
}
/// The connection may end by a panic as well; nothing stays pressed even then.
impl Drop for Hands {
    fn drop(&mut self) {
        self.let_go();
    }
}

fn close(mut s: TcpStream) {
    let _ = ws::write(&mut s, 8, &[]);
    let _ = s.shutdown(Shutdown::Both);
}
