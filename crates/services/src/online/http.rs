//! The one way Toplark talks to the internet: small GETs with a size limit and nothing personal in
//! the headers.
use std::sync::OnceLock;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The server answered, and will answer the same next time (4xx).
    Refused(u16),
    /// Offline, busy or broken; worth trying again later.
    Failed(String),
}

/// TLS from `ring`; certificates are judged by the operating system.
pub fn init_tls() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        // Fails only when something else in the process installed one first, which is fine too.
        #[allow(deprecated)] // `aws-lc` needs more build tools than most people have.
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        init_tls();
        ureq::Agent::config_builder()
            .user_agent("Toplark")
            .timeout_global(Some(Duration::from_secs(20)))
            .timeout_connect(Some(Duration::from_secs(8)))
            .max_idle_connections(2)
            .max_redirects(5)
            .http_status_as_error(false)
            .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
            .build()
            .new_agent()
    })
}

pub fn get(url: &str, max_bytes: u64) -> Result<Vec<u8>, Error> {
    let r = agent().get(url).call().map_err(|e| Error::Failed(e.to_string()))?;
    match r.status().as_u16() {
        200..=299 => r.into_body().into_with_config().limit(max_bytes).read_to_vec().map_err(|e| Error::Failed(e.to_string())),
        s @ (408 | 429 | 500..) => Err(Error::Failed(format!("status {s}"))),
        s => Err(Error::Refused(s)),
    }
}
/// Whether a site answers at all, and how fast. Any answer short of a server error counts as up.
pub fn check(url: &str) -> Option<Duration> {
    let t = std::time::Instant::now();
    let r = agent().get(url).config().timeout_global(Some(Duration::from_secs(10))).build().call().ok()?;
    (r.status().as_u16() < 500).then(|| t.elapsed())
}
pub fn json(url: &str) -> Result<serde_json::Value, Error> {
    serde_json::from_slice(&get(url, 4 << 20)?).map_err(|e| Error::Failed(e.to_string()))
}

/// Percent-encodes one query value or path segment.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
