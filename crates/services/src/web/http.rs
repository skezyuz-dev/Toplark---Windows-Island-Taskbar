//! A small HTTP/1.1 server: one request per connection, hard limits on everything a stranger can
//! send, and answers that a browser will not let other pages read or frame.
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_HEAD: u64 = 16 << 10;
const HEAD_TIME: Duration = Duration::from_secs(10);

pub struct Request {
    pub method: String,
    /// Still percent-encoded, without the query.
    pub path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    /// Holds the body, or whatever follows the request.
    pub body: BufReader<TcpStream>,
}
impl Request {
    /// Any one header by its lower-case name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|h| h.0 == name).map(|h| h.1.as_str())
    }
    pub fn param(&self, name: &str) -> Option<&str> {
        self.query.iter().find(|q| q.0 == name).map(|q| q.1.as_str())
    }
    pub fn length(&self) -> Option<u64> {
        self.header("content-length")?.parse().ok()
    }
    pub fn stream(&self) -> &TcpStream {
        self.body.get_ref()
    }
}

/// `Err` holds the status to answer with; 0 means there is nobody to answer.
pub fn read_request(stream: TcpStream) -> Result<Request, (TcpStream, u16)> {
    let _ = stream.set_read_timeout(Some(HEAD_TIME));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_nodelay(true);
    let mut r = BufReader::new(stream);
    match head(&mut r) {
        Ok((method, target, headers)) => {
            let (path, query) = target.split_once('?').unwrap_or((&target, ""));
            let query = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (decode(k), decode(&v.replace('+', " ")))).collect();
            Ok(Request { method, path: path.to_string(), query, headers, body: r })
        }
        Err(status) => Err((r.into_inner(), status)),
    }
}
type Head = (String, String, Vec<(String, String)>);
fn head(r: &mut BufReader<TcpStream>) -> Result<Head, u16> {
    let start = Instant::now();
    let mut left = MAX_HEAD;
    let mut line = || -> Result<String, u16> {
        let mut b = vec![];
        // The limit covers all lines together, the clock covers a sender that dribbles.
        let n = r.by_ref().take(left).read_until(b'\n', &mut b).map_err(|_| 0u16)? as u64;
        left -= n;
        if start.elapsed() > HEAD_TIME * 2 {
            return Err(408);
        }
        if b.last() != Some(&b'\n') {
            return Err(if left == 0 { 431 } else { 0 });
        }
        String::from_utf8(b).map(|s| s.trim_end().to_string()).map_err(|_| 400)
    };
    let first = line()?;
    let mut p = first.split(' ');
    let (Some(method), Some(target), Some(v), None) = (p.next(), p.next(), p.next(), p.next()) else { return Err(400) };
    if !v.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Err(400);
    }
    let mut headers: Vec<(String, String)> = vec![];
    loop {
        let l = line()?;
        if l.is_empty() {
            break;
        }
        let (k, v) = l.split_once(':').ok_or(400u16)?;
        let k = k.to_ascii_lowercase();
        // Two answers to "which host" or "how long" is how requests get smuggled.
        if matches!(k.as_str(), "host" | "content-length" | "origin") && headers.iter().any(|h| h.0 == k) {
            return Err(400);
        }
        headers.push((k, v.trim().to_string()));
    }
    Ok((method.to_string(), target.to_string(), headers))
}

pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |i: usize| b.get(i).and_then(|c| (*c as char).to_digit(16));
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn reason(s: u16) -> &'static str {
    match s {
        101 => "Switching Protocols",
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        _ => "Error",
    }
}

/// Status line and headers. `host` lets our own page open its WebSocket and nothing else.
pub fn write_head(w: &mut impl Write, status: u16, content_type: &str, host: &str, extra: &[(&str, String)]) -> io::Result<()> {
    let mut h = format!("HTTP/1.1 {status} {}\r\nConnection: close\r\n", reason(status));
    if !content_type.is_empty() {
        h += &format!("Content-Type: {content_type}\r\n");
    }
    h += "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
          Cross-Origin-Resource-Policy: same-origin\r\n";
    h += &format!(
        "Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'self' data: blob:; \
         connect-src 'self' ws://{host}; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n"
    );
    for (k, v) in extra {
        // A name from the disk must not be able to add headers.
        h += &format!("{k}: {}\r\n", v.replace(['\r', '\n'], " "));
    }
    h += "\r\n";
    w.write_all(h.as_bytes())
}
pub fn respond(mut s: &TcpStream, status: u16, content_type: &str, host: &str, body: &[u8]) -> io::Result<()> {
    write_head(&mut s, status, content_type, host, &[("Content-Length", body.len().to_string())])?;
    s.write_all(body)?;
    finish(s);
    Ok(())
}
/// Closing with unread input makes some systems reset the connection and lose the answer.
pub fn finish(mut s: &TcpStream) {
    let _ = s.flush();
    let _ = s.shutdown(std::net::Shutdown::Write);
    let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
    let mut b = [0; 4096];
    for _ in 0..64 {
        if !matches!(s.read(&mut b), Ok(n) if n > 0) {
            break;
        }
    }
}

/// Sends what is written to it as HTTP chunks, for bodies of unknown length.
pub struct Chunked<W: Write>(W);
impl<W: Write> Chunked<W> {
    pub fn new(w: W) -> Self {
        Chunked(w)
    }
    pub fn end(mut self) -> io::Result<()> {
        self.0.write_all(b"0\r\n\r\n")?;
        self.0.flush()
    }
}
impl<W: Write> Write for Chunked<W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if !b.is_empty() {
            write!(self.0, "{:x}\r\n", b.len())?;
            self.0.write_all(b)?;
            self.0.write_all(b"\r\n")?;
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// An open port. Dropping it closes the port; connections in progress finish on their own.
pub struct Server {
    pub addr: SocketAddr,
    stop: Arc<AtomicBool>,
}
impl Server {
    pub fn start(ip: Ipv4Addr, port: u16, max: usize, handle: impl Fn(TcpStream) + Send + Sync + 'static) -> io::Result<Server> {
        let l = TcpListener::bind((ip, port))?;
        let addr = l.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let (flag, handle, open) = (stop.clone(), Arc::new(handle), Arc::new(AtomicUsize::new(0)));
        crate::spawn("toplark-listen", move || {
            for s in l.incoming() {
                if flag.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(s) = s else {
                    // Out of handles: wait instead of spinning.
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                };
                if open.load(Ordering::SeqCst) >= max {
                    continue;
                }
                let slot = Slot(open.clone());
                slot.0.fetch_add(1, Ordering::SeqCst);
                let h = handle.clone();
                crate::spawn("toplark-conn", move || {
                    let _slot = slot;
                    h(s);
                });
            }
        });
        Ok(Server { addr, stop })
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the listener so that it sees the flag.
        let ip = if self.addr.ip().is_unspecified() { Ipv4Addr::LOCALHOST.into() } else { self.addr.ip() };
        let _ = TcpStream::connect_timeout(&SocketAddr::new(ip, self.addr.port()), Duration::from_millis(500));
    }
}
/// Gives the place back even when the handler panics.
struct Slot(Arc<AtomicUsize>);
impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Compares secrets without telling, by the time it takes, how much was right.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}
