//! Small files that survive power cuts and bad data.
use serde::{de::DeserializeOwned, Serialize};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut n: OsString = path.file_name().unwrap_or_default().to_owned();
    n.push(suffix);
    path.with_file_name(n)
}

/// Virus scanners and sync clients hold files open for a moment on Windows; a few short retries
/// turn those into successes.
fn retry<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut wait = 10;
    loop {
        match f() {
            Err(e) if e.kind() != io::ErrorKind::NotFound && wait <= 80 => {
                std::thread::sleep(Duration::from_millis(wait));
                wait *= 2;
            }
            r => return r,
        }
    }
}

/// Readers see either the old file or the new one, never half of it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = with_suffix(path, ".tmp");
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        retry(|| std::fs::rename(&tmp, path))
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

pub fn read(path: &Path) -> Option<Vec<u8>> {
    retry(|| std::fs::read(path)).ok()
}

/// Keeps a file we cannot read so its owner can still rescue it, and gets it out of the way.
pub fn set_aside(path: &Path) {
    let stamp = chrono::Local::now().format(".corrupt-%Y%m%d-%H%M%S").to_string();
    let _ = std::fs::rename(path, with_suffix(path, &stamp));
}

pub fn load_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    match serde_json::from_slice(&read(path)?) {
        Ok(v) => Some(v),
        Err(_) => {
            set_aside(path);
            None
        }
    }
}

pub fn save_json<T: Serialize>(path: &Path, v: &T) -> io::Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(v)?)
}

/// Random bytes as lower-case hex, for tokens nobody can guess.
pub fn random_hex(bytes: usize) -> io::Result<String> {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

/// Stable 64-bit FNV-1a: for file names and spotting duplicates, not for security.
pub fn hash64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3))
}

/// A folder of its own for one test.
#[cfg(test)]
pub fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("toplark-test-{name}-{}", random_hex(6).unwrap()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corrupt_files_are_kept_but_out_of_the_way() {
        let d = temp_dir("store");
        let p = d.join("a.json");
        save_json(&p, &vec![1, 2]).unwrap();
        assert_eq!(load_json::<Vec<i32>>(&p), Some(vec![1, 2]));
        std::fs::write(&p, b"[1, 2").unwrap();
        assert_eq!(load_json::<Vec<i32>>(&p), None);
        assert!(!p.exists());
        let names: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        assert!(names.len() == 1 && names[0].starts_with("a.json.corrupt-"), "{names:?}");
        let _ = std::fs::remove_dir_all(d);
    }
}
