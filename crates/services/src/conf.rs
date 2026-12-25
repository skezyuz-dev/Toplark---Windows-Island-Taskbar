//! Settings on disk, and settings as a file people can share.
use crate::store;
use toplark_model::Config;
use serde_json::Value;
use std::io;
use std::path::Path;

const FILE: &str = "config.json";
const BACKUP: &str = "config.json.bak";

/// Reads as much as possible: a value this version does not understand falls back to its default
/// instead of taking every other setting down with it. `None` when it is not a settings file.
fn parse(bytes: &[u8]) -> Option<Config> {
    // Editors on Windows like to add a byte order mark.
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let v: Value = serde_json::from_slice(bytes).ok()?;
    if let Ok(c) = serde_json::from_value(v.clone()) {
        return v.is_object().then_some(c);
    }
    let base = serde_json::to_value(Config::default()).ok()?;
    serde_json::from_value(salvage(base, v.as_object()?)).ok()
}

fn salvage(base: Value, file: &serde_json::Map<String, Value>) -> Value {
    let ok = |v: &Value| serde_json::from_value::<Config>(v.clone()).is_ok();
    let mut out = base;
    for (k, v) in file {
        let old = out[k.as_str()].clone();
        out[k.as_str()] = v.clone();
        if ok(&out) {
            continue;
        }
        out[k.as_str()] = old.clone();
        if let (Value::Array(_), Value::Array(list)) = (&old, v) {
            out[k.as_str()] = readable(list, |v| {
                let mut c = out.clone();
                c[k.as_str()] = v;
                ok(&c)
            });
        }
        // Groups such as "ledge" are tried one setting at a time.
        if let (Value::Object(_), Value::Object(inner)) = (&old, v) {
            for (k2, v2) in inner {
                let old2 = out[k.as_str()][k2.as_str()].clone();
                out[k.as_str()][k2.as_str()] = v2.clone();
                if ok(&out) {
                    continue;
                }
                out[k.as_str()][k2.as_str()] = old2.clone();
                if let (Value::Array(_), Value::Array(list)) = (&old2, v2) {
                    out[k.as_str()][k2.as_str()] = readable(list, |v| {
                        let mut c = out.clone();
                        c[k.as_str()][k2.as_str()] = v;
                        ok(&c)
                    });
                }
            }
        }
    }
    out
}

/// The items of a list that this version understands.
fn readable(list: &[Value], ok: impl Fn(Value) -> bool) -> Value {
    list.iter().filter(|v| ok(Value::Array(vec![(*v).clone()]))).cloned().collect()
}

/// Never fails: falls back to the backup, then to the defaults.
pub fn load_config(data_dir: &Path) -> Config {
    let main = data_dir.join(FILE);
    if let Some(b) = store::read(&main) {
        match parse(&b) {
            Some(c) => return c,
            None => store::set_aside(&main),
        }
    }
    store::read(&data_dir.join(BACKUP)).and_then(|b| parse(&b)).unwrap_or_default()
}

pub fn save_config(data_dir: &Path, cfg: &Config) -> io::Result<()> {
    let main = data_dir.join(FILE);
    let new = cfg.to_json();
    if let Some(old) = store::read(&main) {
        if old == new.as_bytes() {
            return Ok(());
        }
        if parse(&old).is_some() {
            store::write_atomic(&data_dir.join(BACKUP), &old)?;
        }
    }
    store::write_atomic(&main, new.as_bytes())
}

/// Writes the settings as one file. Nothing that identifies the person is in [`Config`] beyond what
/// they typed themselves (place, calendars, user names), so it is copied as it is.
pub fn export_profile(to: &Path, cfg: &Config) -> io::Result<()> {
    store::write_atomic(to, cfg.to_json().as_bytes())
}

pub fn import_profile(from: &Path) -> io::Result<Config> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    if std::fs::metadata(from)?.len() > 4 << 20 {
        return Err(bad("That file is too large to be a Toplark profile."));
    }
    let b = std::fs::read(from)?;
    // Any JSON object would load as "all defaults"; ask for something only a profile has.
    let v: Value = serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).unwrap_or_default();
    if !["ledge", "taskbar", "theme"].iter().any(|k| v.get(k).is_some()) {
        return Err(bad("That file is not a Toplark profile."));
    }
    let mut c = parse(&b).ok_or_else(|| bad("That file is not a Toplark profile."))?;
    c.first_run = false;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backup_is_used_when_the_file_is_damaged() {
        let d = store::temp_dir("conf");
        let mut c = Config { theme: "ember".into(), ..Default::default() };
        save_config(&d, &c).unwrap();
        c.theme = "paper".into();
        save_config(&d, &c).unwrap();
        assert_eq!(load_config(&d), c);
        std::fs::write(d.join(FILE), "{\"theme\":").unwrap();
        assert_eq!(load_config(&d).theme, "ember");
        assert!(!d.join(FILE).exists());
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn one_bad_value_does_not_reset_the_rest() {
        let c = parse(br#"{"theme":"ember","motion":"fast","ledge":{"size":1.3,"shape":"blob"},"future":1}"#).unwrap();
        assert_eq!((c.theme.as_str(), c.motion, c.ledge.size), ("ember", 1., 1.3));
        let c = parse(br#"{"widgets":[{"id":1,"kind":"todo"},{"id":2,"kind":"teleporter"}],"ledge":{"tabs":["music","warp"]}}"#).unwrap();
        assert_eq!(c.widgets.iter().map(|w| w.id).collect::<Vec<_>>(), [1]);
        assert_eq!(c.ledge.tabs.len(), 1);
        // A list where a single value belongs only loses that value.
        let c = parse(br#"{"theme":"moss","ledge":{"size":[1],"enabled":[true],"side":"left"}}"#).unwrap();
        assert_eq!((c.theme.as_str(), c.ledge.size, c.ledge.side), ("moss", 1., toplark_model::LedgeSide::Left));
        assert!(parse(b"[]").is_none());
        assert!(parse(b"nonsense").is_none());
    }
    #[test]
    fn profiles_round_trip_and_strangers_are_refused() {
        let d = store::temp_dir("profile");
        let c = Config { theme: "moss".into(), first_run: false, ..Default::default() };
        export_profile(&d.join("p.json"), &c).unwrap();
        assert_eq!(import_profile(&d.join("p.json")).unwrap(), c);
        std::fs::write(d.join("x.json"), "{\"a\":1}").unwrap();
        assert!(import_profile(&d.join("x.json")).is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
