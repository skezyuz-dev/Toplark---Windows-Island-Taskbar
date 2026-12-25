//! Listens on 127.0.0.1 for Claude Code's hooks and for our own status line.
//!
//! It only ever listens. Every accepted report is answered with an empty 200, which to Claude Code
//! means "no opinion": Toplark never decides, delays or changes anything.
use crate::report::{Hook, Report, Status};
use serde_json::Value;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const MAX_HEAD: usize = 16 << 10;
/// A permission request carries the tool's whole input, which can be a large file.
const MAX_BODY: usize = 8 << 20;
const MAX_CONNECTIONS: usize = 32;
/// For the whole request, however slowly it trickles in.
const READ_TIME: Duration = Duration::from_secs(3);

pub struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

struct Shared {
    port: u16,
    token: String,
    sink: Box<dyn Fn(Report) + Send + Sync>,
    open: AtomicUsize,
}

impl Server {
    pub fn start(port: u16, token: String, sink: impl Fn(Report) + Send + Sync + 'static) -> io::Result<Server> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared { port: addr.port(), token, sink: Box::new(sink), open: AtomicUsize::new(0) });
        let stopped = stop.clone();
        let thread = std::thread::Builder::new().name("claude-hooks".into()).spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(stream) = stream else {
                    // Out of sockets, for example: do not spin.
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                let s = shared.clone();
                if s.open.fetch_add(1, Ordering::Relaxed) >= MAX_CONNECTIONS {
                    s.open.fetch_sub(1, Ordering::Relaxed);
                    continue;
                }
                let job = std::thread::Builder::new().name("claude-hook".into()).stack_size(256 << 10).spawn(move || {
                    serve(stream, &s);
                    s.open.fetch_sub(1, Ordering::Relaxed);
                });
                if job.is_err() {
                    shared.open.fetch_sub(1, Ordering::Relaxed);
                }
            }
        })?;
        Ok(Server { addr, stop, thread: Some(thread) })
    }

    #[cfg(test)]
    pub fn port(&self) -> u16 {
        self.addr.port()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wakes the thread out of `accept`; joined so that the port is free again afterwards.
        if TcpStream::connect_timeout(&self.addr, Duration::from_millis(500)).is_ok() {
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }
}

enum Refused {
    /// Nobody we know. Says nothing about the reason.
    Forbidden,
    TooLarge,
    /// Broken, too slow or gone; there may be nobody left to answer.
    Broken,
}
impl From<io::Error> for Refused {
    fn from(_: io::Error) -> Self {
        Refused::Broken
    }
}

fn serve(mut stream: TcpStream, s: &Shared) {
    let deadline = Instant::now() + READ_TIME;
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    match request(&mut stream, s, deadline) {
        Ok((status, body)) => {
            // While the connection is open the other end still has an entry in the TCP table.
            let pid = if status { None } else { stream.peer_addr().ok().and_then(|p| crate::pid::of_peer(p, s.port)) };
            answer(&mut stream, "200 OK");
            drop(stream);
            // The body can hold a tool's input or a prompt. Only a few fields leave this scope.
            let Ok(v) = serde_json::from_slice::<Value>(&body) else { return };
            let report = if status { Status::parse(&v).map(Report::Status) } else { Hook::parse(&v, pid).map(Report::Hook) };
            if let Some(r) = report {
                (s.sink)(r);
            }
        }
        Err(e) => {
            answer(&mut stream, match e {
                Refused::Forbidden => "403 Forbidden",
                Refused::TooLarge => "413 Content Too Large",
                Refused::Broken => "400 Bad Request",
            });
            // Closing with unread input resets the connection, and the client may never see the answer.
            let _ = stream.shutdown(Shutdown::Write);
            let end = Instant::now() + Duration::from_millis(300);
            let mut sink = [0; 16 << 10];
            while matches!(read_some(&mut stream, &mut sink, end), Ok(n) if n > 0) {}
        }
    }
}

/// The only place that writes to a connection. No answer ever has a body.
fn answer(stream: &mut TcpStream, status: &str) {
    let _ = stream.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
}

fn read_some(stream: &mut TcpStream, buf: &mut [u8], deadline: Instant) -> io::Result<usize> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(io::ErrorKind::TimedOut.into());
    }
    stream.set_read_timeout(Some(left))?;
    stream.read(buf)
}

/// Reads one request. True for the status line's path.
fn request(stream: &mut TcpStream, s: &Shared, deadline: Instant) -> Result<(bool, Vec<u8>), Refused> {
    let mut data = Vec::with_capacity(4096);
    let mut buf = [0; 16 << 10];
    let mut more = |data: &mut Vec<u8>| match read_some(stream, &mut buf, deadline)? {
        0 => Err(Refused::Broken),
        n => {
            data.extend_from_slice(&buf[..n]);
            Ok(())
        }
    };
    let head_end = loop {
        if let Some(i) = memchr::memmem::find(&data, b"\r\n\r\n") {
            break i;
        }
        if data.len() > MAX_HEAD {
            return Err(Refused::TooLarge);
        }
        more(&mut data)?;
    };
    if head_end > MAX_HEAD {
        return Err(Refused::TooLarge);
    }
    let mut body = data.split_off(head_end + 4);
    let head = std::str::from_utf8(&data[..head_end]).map_err(|_| Refused::Forbidden)?;
    let (status, length) = check(head, s)?;
    match length {
        Length::Known(n) => {
            if n > MAX_BODY {
                return Err(Refused::TooLarge);
            }
            while body.len() < n {
                more(&mut body)?;
            }
            body.truncate(n);
        }
        Length::Chunked => {
            let mut out = vec![];
            let mut at = 0;
            loop {
                let line = loop {
                    match memchr::memmem::find(&body[at..], b"\r\n") {
                        Some(i) => break &body[at..at + i],
                        None if body.len() - at > 1024 => return Err(Refused::Broken),
                        None => more(&mut body)?,
                    }
                };
                let size = std::str::from_utf8(line).ok().and_then(|l| usize::from_str_radix(l.split(';').next()?.trim(), 16).ok()).ok_or(Refused::Broken)?;
                let start = at + line.len() + 2;
                if size == 0 {
                    break;
                }
                if size > MAX_BODY - out.len() {
                    return Err(Refused::TooLarge);
                }
                while body.len() < start + size + 2 {
                    more(&mut body)?;
                }
                out.extend_from_slice(&body[start..start + size]);
                at = start + size + 2;
            }
            body = out;
        }
    }
    Ok((status, body))
}

enum Length {
    Known(usize),
    Chunked,
}

/// Lets nobody through but a program that knows the token. A web page would send an Origin, and one
/// that points its own name at 127.0.0.1 would send that name as Host.
fn check(head: &str, s: &Shared) -> Result<(bool, Length), Refused> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let post = first.next() == Some("POST");
    let status = match first.next() {
        Some("/hook") => false,
        Some("/status") => true,
        _ => return Err(Refused::Forbidden),
    };
    let headers: Vec<(&str, &str)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim(), v.trim())).collect();
    let all = |name: &str| headers.iter().filter(|h| h.0.eq_ignore_ascii_case(name)).map(|h| h.1).collect::<Vec<_>>();
    let hosts = [format!("127.0.0.1:{}", s.port), format!("localhost:{}", s.port)];
    let host = matches!(all("host")[..], [h] if hosts.iter().any(|x| x.eq_ignore_ascii_case(h)));
    let token = matches!(all("authorization")[..], [a] if a.strip_prefix("Bearer ").is_some_and(|t| same(t, &s.token)));
    if !(post && host && token && all("origin").is_empty()) {
        return Err(Refused::Forbidden);
    }
    let length = match (&all("content-length")[..], &all("transfer-encoding")[..]) {
        ([n], []) => Length::Known(n.parse().map_err(|_| Refused::Broken)?),
        ([], [t]) if t.eq_ignore_ascii_case("chunked") => Length::Chunked,
        _ => return Err(Refused::Broken),
    };
    Ok((status, length))
}

/// Takes the same time wherever the first difference is.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && std::hint::black_box(a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y))) == 0
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
