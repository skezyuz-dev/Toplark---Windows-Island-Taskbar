//! WebSocket framing (RFC 6455), server side, small messages only.
use std::io::{self, Read, Write};

/// The page never sends more than a paste of text.
const MAX: usize = 32 << 10;

pub fn accept_key(key: &str) -> String {
    let mut h = sha1_smol::Sha1::new();
    h.update(key.as_bytes());
    h.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64(&h.digest().bytes())
}

pub fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

#[derive(Debug, PartialEq)]
pub enum In {
    Text(String),
    Ping(Vec<u8>),
    /// Something we have no use for (pong, binary).
    Other,
    Close,
}

/// Reads one whole message, joining fragments.
pub fn read(r: &mut impl Read) -> io::Result<In> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    let mut text: Option<Vec<u8>> = None;
    loop {
        let mut h = [0; 2];
        r.read_exact(&mut h)?;
        let (fin, op) = (h[0] & 0x80 != 0, h[0] & 0x0f);
        if h[0] & 0x70 != 0 || h[1] & 0x80 == 0 {
            // Browsers always mask; anything else is not a browser.
            return Err(bad("frame"));
        }
        let len = match h[1] & 0x7f {
            126 => {
                let mut b = [0; 2];
                r.read_exact(&mut b)?;
                u16::from_be_bytes(b) as usize
            }
            127 => return Err(bad("too long")),
            n => n as usize,
        };
        if len + text.as_ref().map_or(0, Vec::len) > MAX || (op >= 8 && (len > 125 || !fin)) {
            return Err(bad("too long"));
        }
        let mut mask = [0; 4];
        r.read_exact(&mut mask)?;
        let mut body = vec![0; len];
        r.read_exact(&mut body)?;
        body.iter_mut().enumerate().for_each(|(i, b)| *b ^= mask[i % 4]);
        match (op, text.as_mut()) {
            (8, _) => return Ok(In::Close),
            (9, _) => return Ok(In::Ping(body)),
            (10, _) => return Ok(In::Other),
            (1, None) => text = Some(body),
            (0, Some(t)) => t.extend(body),
            (2, None) if fin => return Ok(In::Other),
            _ => return Err(bad("order")),
        }
        if fin {
            return String::from_utf8(text.unwrap_or_default()).map(In::Text).map_err(|_| bad("text"));
        }
    }
}

pub fn write(w: &mut impl Write, op: u8, body: &[u8]) -> io::Result<()> {
    let mut f = Vec::with_capacity(body.len() + 10);
    f.push(0x80 | op);
    match body.len() {
        n @ 0..=125 => f.push(n as u8),
        n @ 126..=0xffff => {
            f.push(126);
            f.extend((n as u16).to_be_bytes());
        }
        n => {
            f.push(127);
            f.extend((n as u64).to_be_bytes());
        }
    }
    f.extend(body);
    w.write_all(&f)
}

/// What a browser would send.
#[cfg(test)]
pub fn client_frame(op: u8, body: &[u8]) -> Vec<u8> {
    let mut f = vec![];
    write(&mut f, op, body).unwrap();
    let head = f.len() - body.len();
    f[1] |= 0x80;
    let mask = [9, 8, 7, 6];
    let mut out = f[..head].to_vec();
    out.extend(mask);
    out.extend(body.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_example_from_the_standard() {
        assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        assert_eq!([&b"a"[..], b"ab", b"abc"].map(base64), ["YQ==", "YWI=", "YWJj"]);
    }
    #[test]
    fn frames() {
        let long = "é".repeat(500);
        for t in ["", "hi", &long] {
            assert_eq!(read(&mut client_frame(1, t.as_bytes()).as_slice()).unwrap(), In::Text(t.into()));
        }
        let mut split = client_frame(1, b"he");
        split[0] = 1;
        split.extend(client_frame(0, b"y"));
        assert_eq!(read(&mut split.as_slice()).unwrap(), In::Text("hey".into()));
        assert_eq!(read(&mut client_frame(8, b"").as_slice()).unwrap(), In::Close);
        assert!(read(&mut [0x81, 0x01, b'x'].as_slice()).is_err(), "unmasked");
        assert!(read(&mut client_frame(1, &vec![b'x'; MAX + 1]).as_slice()).is_err());
        assert!(read(&mut client_frame(0, b"x").as_slice()).is_err());
        assert!(read(&mut [0xff; 20].as_slice()).is_err());
    }
}
