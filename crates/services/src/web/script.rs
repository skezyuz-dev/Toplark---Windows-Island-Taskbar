//! The endpoint for the user's own scripts, on 127.0.0.1 only. A web page cannot use it: browsers
//! add `Origin` or `Sec-Fetch-Site` to what pages send, and any request with either is refused.
//! Callers also need the token from `script-token.txt`, which only programs of this user can read.
use super::http::{self, respond, Request, Server};
use crate::shared::Shared;
use crate::store;
use crate::watch;
use toplark_model::*;
use serde::Deserialize;
use std::io::Read;
use std::net::{Ipv4Addr, TcpStream};
use std::sync::{Arc, Mutex};

const MAX_BODY: u64 = 64 << 10;
const MAX_TILES: usize = 24;

#[derive(Deserialize)]
struct Notify {
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    app: String,
}
#[derive(Deserialize)]
struct TileIn {
    id: String,
    #[serde(default)]
    title: String,
    /// Numbers are welcome too.
    #[serde(default)]
    value: serde_json::Value,
    progress: Option<f32>,
    color: Option<String>,
    #[serde(default)]
    remove: bool,
}
#[derive(Deserialize)]
struct AgentIn {
    id: String,
    #[serde(default)]
    tool: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    detail: String,
    #[serde(default)]
    project: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    remove: bool,
}
#[derive(Deserialize)]
struct LimitIn {
    name: String,
    /// Percent used; leave out to remove.
    used: Option<f32>,
}

pub fn start(shared: Arc<Shared>, port: u16) -> std::io::Result<Server> {
    let token = token(&shared)?;
    let tiles = Mutex::new(Vec::<Tile>::new());
    Server::start(Ipv4Addr::LOCALHOST, port, 16, move |s| serve(&shared, &token, &tiles, s))
}
/// Kept between starts, so scripts can store it.
fn token(shared: &Shared) -> std::io::Result<String> {
    let file = shared.dir.join("script-token.txt");
    let known = store::read(&file).and_then(|b| String::from_utf8(b).ok()).map(|s| s.trim().to_string());
    if let Some(t) = known.filter(|t| t.len() >= 32) {
        return Ok(t);
    }
    let t = store::random_hex(20)?;
    store::write_atomic(&file, t.as_bytes())?;
    Ok(t)
}

fn serve(shared: &Shared, token: &str, tiles: &Mutex<Vec<Tile>>, s: TcpStream) {
    let Ok(own) = s.local_addr() else { return };
    let host = own.to_string();
    let (stream, answer) = match http::read_request(s) {
        Ok(mut r) => {
            let a = check(&r, own.port(), token).and_then(|()| body(&mut r)).and_then(|b| act(shared, tiles, &r.path, &b));
            (r.body.into_inner(), a)
        }
        Err((_, 0)) => return,
        Err((s, status)) => (s, Err((status, "bad request".into()))),
    };
    let (status, v) = match answer {
        Ok(()) => (200, serde_json::json!({"ok": true})),
        Err((status, why)) => (status, serde_json::json!({"ok": false, "error": why})),
    };
    let _ = respond(&stream, status, "application/json", &host, v.to_string().as_bytes());
}

type Refusal = (u16, String);
fn check(r: &Request, port: u16, token: &str) -> Result<(), Refusal> {
    let host = r.header("host").unwrap_or("");
    if ![format!("127.0.0.1:{port}"), format!("localhost:{port}")].iter().any(|h| h == host) {
        return Err((403, "wrong host".into()));
    }
    if r.header("origin").is_some() || r.header("sec-fetch-site").is_some() || r.header("referer").is_some() {
        return Err((403, "web pages may not use this".into()));
    }
    if !http::same(r.header("x-toplark-token").unwrap_or("").trim(), token) {
        return Err((401, "X-Toplark-Token is missing or wrong; the token is in script-token.txt in Toplark's data folder".into()));
    }
    if r.method != "POST" {
        return Err((405, "use POST".into()));
    }
    Ok(())
}
fn body(r: &mut Request) -> Result<Vec<u8>, Refusal> {
    let n = r.length().ok_or((411, "Content-Length is missing".to_string()))?;
    if n > MAX_BODY {
        return Err((413, "at most 64 KB".into()));
    }
    let mut b = vec![0; n as usize];
    r.body.read_exact(&mut b).map_err(|_| (400, "body cut short".to_string()))?;
    Ok(b)
}

/// One line without control characters, at most `n` letters.
fn line(s: &str, n: usize) -> String {
    s.split(char::is_whitespace).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(n).collect()
}
fn parse<'a, T: Deserialize<'a>>(b: &'a [u8]) -> Result<T, Refusal> {
    serde_json::from_slice(b).map_err(|e| (400, format!("not understood: {e}")))
}

fn act(shared: &Shared, tiles: &Mutex<Vec<Tile>>, path: &str, b: &[u8]) -> Result<(), Refusal> {
    match path.trim_end_matches('/') {
        "/notify" => {
            let n: Notify = parse(b)?;
            let (title, body) = (line(&n.title, 120), line(&n.body, 500));
            if title.is_empty() {
                return Err((400, "title is empty".into()));
            }
            let app = line(&n.app, 40);
            shared.notify(if app.is_empty() { "Script" } else { &app }, &title, &body, None);
            shared.tx.send(Update::Toast(Some(Toast { kind: ToastKind::Notification, title, body, icon: None, secs: 5. })));
        }
        "/tile" => {
            let t: TileIn = parse(b)?;
            let id = line(&t.id, 60);
            if id.is_empty() {
                return Err((400, "id is empty".into()));
            }
            let mut list = super::lock(tiles);
            if t.remove {
                list.retain(|x| x.id != id);
            } else {
                let value = match &t.value {
                    serde_json::Value::Null => String::new(),
                    serde_json::Value::String(s) => line(s, 60),
                    v => line(&v.to_string(), 60),
                };
                let color = t.color.filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()));
                let progress = t.progress.filter(|p| p.is_finite()).map(|p| p.clamp(0., 1.));
                let tile = Tile { title: line(&t.title, 60), value, progress, color, id };
                match list.iter().position(|x| x.id == tile.id) {
                    Some(i) => list[i] = tile,
                    None if list.len() >= MAX_TILES => return Err((429, format!("at most {MAX_TILES} tiles"))),
                    None => list.push(tile),
                }
            }
            shared.tx.send(Update::Tiles(list.clone()));
        }
        "/agent" => {
            let a: AgentIn = parse(b)?;
            let id = line(&a.id, 100);
            if id.is_empty() {
                return Err((400, "id is empty".into()));
            }
            let status = match a.status.to_lowercase().replace(['-', '_', ' '], "").as_str() {
                "" | "working" | "running" => AgentStatus::Working,
                "needsyou" | "waiting" | "blocked" => AgentStatus::NeedsYou,
                "done" | "finished" | "idle" => AgentStatus::Done,
                "failed" | "error" => AgentStatus::Failed,
                s => return Err((400, format!("unknown status {s:?}: use working, needs_you, done or failed"))),
            };
            let tool = line(&a.tool, 40);
            let agent = (!a.remove).then(|| Agent {
                // A prefix of our own: a script cannot pass for a source with its own reader.
                id: format!("script:{id}"),
                tool: if tool.is_empty() { "Agent".into() } else { tool },
                title: line(&a.title, 100),
                detail: line(&a.detail, 160),
                project: line(&a.project, 60),
                status,
                since: chrono::Local::now(),
            });
            tell(shared, watch::Msg::Reported(format!("script:{id}"), agent));
        }
        "/limit" => {
            let l: LimitIn = parse(b)?;
            let name = line(&l.name, 40);
            // The names of the Claude limits belong to the crate that reads them.
            if name.is_empty() || name.starts_with("Claude") {
                return Err((400, "name is empty or taken".into()));
            }
            tell(shared, watch::Msg::Limit(name, l.used.filter(|u| u.is_finite()).map(|u| (u / 100.).clamp(0., 1.))));
        }
        _ => return Err((404, "try /notify, /tile, /agent or /limit".into())),
    }
    Ok(())
}
fn tell(shared: &Shared, m: watch::Msg) {
    if let Some(tx) = shared.agents.get() {
        let _ = tx.send(m);
    }
}
