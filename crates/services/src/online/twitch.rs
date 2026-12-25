//! Reads a Twitch channel's chat the way anyone may: anonymously, over TLS, never sending a line.
use super::http::init_tls;
use crate::shared::Shared;
use toplark_model::{ChatMessage, Update};
use rustls::pki_types::ServerName;
use rustls_platform_verifier::ConfigVerifierExt;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const HOST: &str = "irc.chat.twitch.tv";

pub fn valid_channel(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches('#').rsplit('/').next()?.to_lowercase();
    ((3..=25).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(s)
}

/// Follows one channel until `stop` is set.
pub fn run(shared: Arc<Shared>, channel: String, stop: Arc<AtomicBool>) {
    let mut wait = 5;
    while !stop.load(Ordering::Relaxed) {
        let started = std::time::Instant::now();
        let _ = follow(&shared, &channel, &stop);
        if started.elapsed() > Duration::from_secs(60) {
            wait = 5;
        }
        for _ in 0..wait {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        wait = (wait * 2).min(300);
    }
}

fn follow(shared: &Shared, channel: &str, stop: &AtomicBool) -> io::Result<()> {
    init_tls();
    let other = |e: rustls::Error| io::Error::other(e.to_string());
    let config = rustls::ClientConfig::with_platform_verifier().map_err(other)?;
    let addr = (HOST, 6697).to_socket_addrs()?.next().ok_or_else(|| io::Error::other("no address"))?;
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(10))?;
    // Twitch pings every five minutes; more silence than that is a dead connection. The short
    // timeout lets `stop` be noticed.
    tcp.set_read_timeout(Some(Duration::from_secs(5)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(10)))?;
    let name = ServerName::try_from(HOST).map_err(|e| io::Error::other(e.to_string()))?;
    let mut tls = rustls::StreamOwned::new(rustls::ClientConnection::new(Arc::new(config), name).map_err(other)?, tcp);
    let nick = 10_000 + store_seed() % 80_000;
    write!(tls, "CAP REQ :twitch.tv/tags\r\nNICK justinfan{nick}\r\nJOIN #{channel}\r\n")?;
    tls.flush()?;
    let mut r = BufReader::new(tls);
    let (mut line, mut quiet) = (Vec::new(), 0);
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        match r.read_until(b'\n', &mut line) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            // What was read so far stays in `line`.
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                quiet += 1;
                if quiet > 80 || line.len() > 64 << 10 {
                    return Err(e);
                }
                continue;
            }
            Err(e) => return Err(e),
        }
        quiet = 0;
        let text = String::from_utf8_lossy(&line).trim_end().to_string();
        line.clear();
        if let Some(p) = text.strip_prefix("PING") {
            write!(r.get_mut(), "PONG{p}\r\n")?;
            r.get_mut().flush()?;
        } else if let Some(m) = message(&text) {
            shared.tx.send(Update::Chat(m));
        }
    }
}
fn store_seed() -> u64 {
    crate::store::random_hex(4).map_or(0, |h| crate::store::hash64(h.as_bytes()))
}

/// `@color=#FF0000;display-name=Ann :ann!ann@... PRIVMSG #chan :hello`
fn message(line: &str) -> Option<ChatMessage> {
    let (tags, rest) = match line.strip_prefix('@') {
        Some(l) => l.split_once(' ')?,
        None => ("", line),
    };
    let (from, rest) = rest.trim_start().strip_prefix(':')?.split_once(' ')?;
    let (_, text) = rest.strip_prefix("PRIVMSG ")?.split_once(" :")?;
    let tag = |k: &str| tags.split(';').filter_map(|t| t.split_once('=')).find(|t| t.0 == k).map(|t| t.1).filter(|v| !v.is_empty());
    let login = from.split('!').next()?;
    // "/me waves" arrives wrapped in \x01ACTION ... \x01.
    let text = text.trim_matches('\u{1}');
    let text = text.strip_prefix("ACTION ").unwrap_or(text);
    let hex = |c: &&str| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit());
    // People who never picked a colour get a steady one.
    const COLORS: [&str; 8] = ["#ff7f7f", "#ffb86b", "#ffe066", "#8ce99a", "#66d9e8", "#74c0fc", "#b197fc", "#f783ac"];
    let own = COLORS[(crate::store::hash64(login.as_bytes()) % 8) as usize];
    Some(ChatMessage {
        user: tag("display-name").unwrap_or(login).replace("\\s", " "),
        color: tag("color").filter(hex).unwrap_or(own).to_string(),
        text: text.chars().filter(|c| !c.is_control()).take(500).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chat_lines() {
        let m = message("@badge-info=;color=#1E90FF;display-name=Ann :ann!ann@ann.tmi.twitch.tv PRIVMSG #chan :hi :) there").unwrap();
        assert_eq!((m.user.as_str(), m.color.as_str(), m.text.as_str()), ("Ann", "#1E90FF", "hi :) there"));
        let m = message(":bo!bo@x PRIVMSG #chan :\u{1}ACTION waves\u{1}").unwrap();
        assert_eq!((m.user.as_str(), m.text.as_str(), m.color.len()), ("bo", "waves", 7));
        for l in ["", "@", ":", "@a :b", ":tmi.twitch.tv 001 justinfan1 :Welcome, GLHF!", ":x JOIN #chan"] {
            assert!(message(l).is_none(), "{l}");
        }
        assert_eq!(valid_channel(" https://twitch.tv/Some_One ").as_deref(), Some("some_one"));
        assert_eq!(valid_channel("a b\r\nJOIN #x"), None);
    }
}
