//! Sending the shelf to a phone, and files from the phone to the PC.
use super::http::{self, respond, Chunked, Request};
use super::{lock, net};
use crate::desk;
use crate::online::encode;
use crate::shared::Shared;
use crate::store;
use toplark_model::{Share as State, ShelfItem, Update};
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

const PAGE: &str = include_str!("share.html");
/// One file from a phone; more is a mistake or an attempt to fill the disk.
const MAX_UPLOAD: u64 = 8 << 30;

#[derive(Default)]
struct Open {
    token: String,
    downloads: u32,
    base: String,
}
#[derive(Default)]
pub struct Share(Mutex<Option<Open>>);

impl Share {
    pub fn on(&self) -> bool {
        lock(&self.0).is_some()
    }
    pub fn knows(&self, token: &str) -> bool {
        lock(&self.0).as_ref().is_some_and(|o| http::same(&o.token, token))
    }
    /// A new secret each time, so yesterday's link is dead.
    pub fn start(&self) {
        let mut o = lock(&self.0);
        if o.is_none() {
            *o = store::random_hex(12).ok().map(|token| Open { token, ..Default::default() });
        }
    }
    pub fn stop(&self) {
        *lock(&self.0) = None;
    }
    pub fn state(&self, base: &str) -> Option<State> {
        let mut o = lock(&self.0);
        let o = o.as_mut()?;
        o.base = base.to_string();
        Some(o.state())
    }

    pub fn serve(&self, shared: &Shared, r: Request, rest: &str, host: &str) -> io::Result<()> {
        let get = matches!(r.method.as_str(), "GET" | "HEAD");
        let shelf = shared.shelf.get();
        let find = |id: &str| shelf.iter().find(|i| id_of(&i.path) == id);
        let mut p = rest.splitn(3, '/');
        match (p.next().unwrap_or(""), p.next()) {
            ("", None) if get => respond(r.stream(), 200, "text/html; charset=utf-8", host, PAGE.as_bytes()),
            ("list", None) if get => respond(r.stream(), 200, "application/json", host, list(&shelf).as_bytes()),
            ("t", Some(id)) if get => match find(id).and_then(|i| i.thumb.as_ref()?.to_png()) {
                Some(png) => respond(r.stream(), 200, "image/png", host, &png),
                None => respond(r.stream(), 404, "", host, b""),
            },
            ("f", Some(id)) if get => match find(id) {
                Some(i) if i.is_dir => {
                    self.count(shared, &r);
                    send_folder(&r, &i.path, host)
                }
                Some(i) => {
                    self.count(shared, &r);
                    send_file(&r, &i.path, host)
                }
                None => respond(r.stream(), 404, "text/plain", host, b"No longer on the shelf"),
            },
            ("up", None) if r.method == "POST" => {
                let (s, status) = match receive(shared, r) {
                    Ok(s) => (s, 200),
                    Err((s, status)) => (s, status),
                };
                respond(&s, status, "text/plain", host, b"")
            }
            _ => respond(r.stream(), 404, "text/plain", host, b""),
        }
    }
    /// A browser that fetches a file in pieces still downloads it once.
    fn count(&self, shared: &Shared, r: &Request) {
        let first = r.method == "GET" && r.header("range").is_none_or(|h| h.trim().starts_with("bytes=0-"));
        if let Some(o) = lock(&self.0).as_mut().filter(|_| first) {
            o.downloads += 1;
            shared.tx.send(Update::Share(Some(o.state())));
        }
    }
}
impl Open {
    fn state(&self) -> State {
        let url = format!("{}/s/{}/", self.base, self.token);
        let (qr, qr_size) = net::qr(&url);
        State { url, qr, qr_size, downloads: self.downloads }
    }
}

fn id_of(p: &Path) -> String {
    format!("{:016x}", store::hash64(p.as_os_str().as_encoded_bytes()))
}
fn name_of(p: &Path) -> String {
    p.file_name().map_or("file".into(), |n| n.to_string_lossy().into_owned())
}
fn list(shelf: &[ShelfItem]) -> String {
    let files: Vec<_> = shelf
        .iter()
        .map(|i| {
            let name = if i.is_dir { format!("{}.zip", name_of(&i.path)) } else { name_of(&i.path) };
            let id = id_of(&i.path);
            serde_json::json!({"name": name, "size": i.size, "dir": i.is_dir, "thumb": i.thumb.is_some(), "href": format!("f/{id}/{}", encode(&name)), "id": id})
        })
        .collect();
    serde_json::json!({"pc": net::pc_name(), "files": files}).to_string()
}

fn content_type(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "txt" | "log" | "md" => "text/plain; charset=utf-8",
        "csv" => "text/csv",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "epub" => "application/epub+zip",
        "apk" => "application/vnd.android.package-archive",
        _ => "application/octet-stream",
    }
}
/// Always a download, never a page of ours; the plain name is for browsers that miss the second.
fn disposition(name: &str) -> String {
    let ascii: String = name.chars().map(|c| if c.is_ascii_graphic() && !matches!(c, '"' | '\\' | '%') || c == ' ' { c } else { '_' }).collect();
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{}", encode(name))
}

/// `Ok(None)`: send everything. `Err`: a range outside the file.
fn range(h: Option<&str>, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(spec) = h.and_then(|h| h.trim().strip_prefix("bytes=")).filter(|s| !s.contains(',')) else { return Ok(None) };
    let Some((a, b)) = spec.split_once('-') else { return Ok(None) };
    let (from, to) = match (a.trim().parse::<u64>(), b.trim().parse::<u64>()) {
        (Ok(a), Ok(b)) if a <= b => (a, b.min(size.saturating_sub(1))),
        (Ok(a), Err(_)) if b.trim().is_empty() => (a, size.saturating_sub(1)),
        (Err(_), Ok(n)) if a.trim().is_empty() && n > 0 => (size.saturating_sub(n), size.saturating_sub(1)),
        _ => return Ok(None),
    };
    if from >= size { Err(()) } else { Ok(Some((from, to))) }
}

fn send_file(r: &Request, path: &Path, host: &str) -> io::Result<()> {
    let mut s = r.stream();
    let opened = File::open(path).and_then(|f| Ok((f.metadata()?.len(), f)));
    let Ok((size, mut f)) = opened else { return respond(s, 404, "text/plain", host, b"The file has moved") };
    let name = name_of(path);
    let (status, from, len) = match range(r.header("range"), size) {
        Ok(None) => (200, 0, size),
        Ok(Some((a, b))) => (206, a, b - a + 1),
        Err(()) => {
            http::write_head(&mut s, 416, "", host, &[("Content-Range", format!("bytes */{size}")), ("Content-Length", "0".into())])?;
            return Ok(());
        }
    };
    let mut extra = vec![("Content-Length", len.to_string()), ("Accept-Ranges", "bytes".into()), ("Content-Disposition", disposition(&name))];
    if status == 206 {
        extra.push(("Content-Range", format!("bytes {from}-{}/{size}", from + len - 1)));
    }
    http::write_head(&mut s, status, content_type(&name), host, &extra)?;
    if r.method == "GET" {
        f.seek(SeekFrom::Start(from))?;
        io::copy(&mut io::BufReader::with_capacity(256 << 10, f.take(len)), &mut s)?;
    }
    http::finish(s);
    Ok(())
}

fn send_folder(r: &Request, path: &Path, host: &str) -> io::Result<()> {
    let mut s = r.stream();
    let name = format!("{}.zip", name_of(path));
    http::write_head(&mut s, 200, "application/zip", host, &[("Transfer-Encoding", "chunked".into()), ("Content-Disposition", disposition(&name))])?;
    if r.method == "GET" {
        let mut out = BufWriter::with_capacity(128 << 10, Chunked::new(s));
        // An error half way must look like one: without the last chunk the phone reports a failed
        // download instead of keeping a broken zip.
        zip_folder(path, &mut out)?;
        out.into_inner().map_err(|e| e.into_error())?.end()?;
    }
    http::finish(s);
    Ok(())
}
fn zip_folder(root: &Path, out: impl Write) -> io::Result<()> {
    let mut z = zip::ZipWriter::new_stream(out);
    let top = name_of(root);
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
            let inner = p.strip_prefix(root).unwrap_or(&p).components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            let inner = format!("{top}/{inner}");
            let options = zip::write::SimpleFileOptions::default().large_file(m.len() >= u32::MAX as u64);
            if m.is_dir() {
                z.add_directory(inner, options)?;
                stack.push(p);
            } else if m.is_file() {
                // A file another program has locked is left out; the rest still arrives.
                let Ok(mut f) = File::open(&p) else { continue };
                z.start_file(inner, options)?;
                io::copy(&mut f, &mut z)?;
            }
        }
    }
    z.finish()?;
    Ok(())
}

/// A name that is safe on Windows and stays inside the folder it is put in.
pub fn safe_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let s: String = last.chars().map(|c| if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c }).collect();
    // Direction marks can make "gpj.exe" read as "exe.jpg".
    let s: String = s.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    let s = s.trim().trim_matches(|c: char| c == '.' || c.is_whitespace());
    let (stem, ext) = match s.rsplit_once('.') {
        Some((a, b)) if !a.is_empty() && b.chars().count() <= 12 => (a, Some(b)),
        _ => (s, None),
    };
    let mut stem: String = stem.trim_end().chars().take(120).collect();
    let device = stem.split('.').next().unwrap_or("").trim().to_uppercase();
    let numbered = |p: &str| device.strip_prefix(p).is_some_and(|n| n.chars().count() == 1);
    if matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT") {
        stem.insert(0, '_');
    }
    if stem.is_empty() {
        stem = "file".into();
    }
    match ext {
        Some(e) => format!("{stem}.{e}"),
        None => stem,
    }
}
/// "photo.jpg", then "photo (2).jpg".
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').map_or((name, String::new()), |(a, b)| (a, format!(".{b}")));
    (1..10_000)
        .map(|i| dir.join(if i == 1 { name.to_string() } else { format!("{stem} ({i}){ext}") }))
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{stem}-{}{ext}", store::random_hex(4).unwrap_or_default())))
}

fn receive(shared: &Shared, mut r: Request) -> Result<TcpStream, (TcpStream, u16)> {
    let name = safe_name(r.param("name").unwrap_or(""));
    let size = r.length();
    let status = match size {
        None => 411,
        Some(n) if n > MAX_UPLOAD => 413,
        _ => 0,
    };
    if status != 0 {
        return Err((r.body.into_inner(), status));
    }
    let _ = r.stream().set_read_timeout(Some(Duration::from_secs(60)));
    let done = store_upload(&shared.folders.downloads.join("Toplark"), &name, &mut r.body, size.unwrap_or(0));
    match done {
        Ok(path) => {
            let _ = shared.desk.send(desk::Msg::Received(path));
            Ok(r.body.into_inner())
        }
        Err(_) => Err((r.body.into_inner(), 500)),
    }
}
/// Under a temporary name until it is complete, so a lost connection leaves nothing behind.
fn store_upload(dir: &Path, name: &str, body: &mut impl Read, size: u64) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.part", store::random_hex(8)?));
    let r = (|| {
        let mut f = File::create(&tmp)?;
        if io::copy(&mut body.take(size), &mut f)? != size {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        drop(f);
        let path = free_path(dir, name);
        std::fs::rename(&tmp, &path)?;
        Ok(path)
    })();
    match &r {
        Err(_) => drop(std::fs::remove_file(&tmp)),
        // Tells Windows it came from another device, so programs in it are checked before they run.
        #[cfg(windows)]
        Ok(p) => {
            let mut mark = p.as_os_str().to_owned();
            mark.push(":Zone.Identifier");
            let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
        }
        #[cfg(not(windows))]
        Ok(_) => {}
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_from_strangers() {
        for (raw, want) in [
            ("photo.jpg", "photo.jpg"),
            ("../../Windows/System32/evil.dll", "evil.dll"),
            (r"C:\Users\x\a.txt", "a.txt"),
            ("Ünïcode 日本.pdf", "Ünïcode 日本.pdf"),
            ("a:b*c?.txt", "a_b_c_.txt"),
            ("CON", "_CON"),
            ("nul.txt", "_nul.txt"),
            ("com1.tar.gz", "_com1.tar.gz"),
            ("...", "file"),
            ("", "file"),
            ("name. . ", "name"),
            ("cute\u{202e}gpj.exe", "cutegpj.exe"),
            ("a\0b\n.txt", "a_b_.txt"),
        ] {
            assert_eq!(safe_name(raw), want, "{raw:?}");
        }
        assert!(safe_name(&"x".repeat(5000)).len() <= 140);
    }
    #[test]
    fn ranges() {
        assert_eq!(range(None, 10), Ok(None));
        assert_eq!(range(Some("bytes=2-4"), 10), Ok(Some((2, 4))));
        assert_eq!(range(Some("bytes=2-"), 10), Ok(Some((2, 9))));
        assert_eq!(range(Some("bytes=-3"), 10), Ok(Some((7, 9))));
        assert_eq!(range(Some("bytes=2-999"), 10), Ok(Some((2, 9))));
        assert_eq!(range(Some("bytes=10-"), 10), Err(()));
        assert_eq!(range(Some("bytes=0-0"), 0), Err(()));
        for odd in ["bytes=5-2", "bytes=1-2,4-5", "lines=1-2", "bytes=x"] {
            assert_eq!(range(Some(odd), 10), Ok(None));
        }
    }
    #[test]
    fn headers_from_file_names() {
        assert_eq!(disposition("Zürich \"1\".pdf"), "attachment; filename=\"Z_rich _1_.pdf\"; filename*=UTF-8''Z%C3%BCrich%20%221%22.pdf");
    }
}
