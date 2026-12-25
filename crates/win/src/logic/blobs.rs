//! Undocumented registry data. Everything here answers `None` rather than guess.
//!
//! What the night light bytes mean was worked out by Nathan Babcock for nightlight-cli (MIT,
//! <https://github.com/nathanbabcock/nightlight-cli>); see THIRD-PARTY-NOTICES.txt.

const MAGIC: [u8; 4] = [0x43, 0x42, 0x01, 0x00];

/// The change time (Unix seconds as a five-byte varint) sits at byte 10 of every CloudStore blob;
/// Windows ignores blobs that are not newer than the one it knows.
fn stamp(b: &mut [u8], unix: u64) -> Option<()> {
    let t = b.get_mut(10..15)?;
    if t[..4].iter().any(|b| b & 0x80 == 0) || t[4] & 0x80 != 0 {
        return None;
    }
    for (i, b) in t.iter_mut().enumerate() {
        *b = (unix >> (7 * i)) as u8 & 0x7f | if i < 4 { 0x80 } else { 0 };
    }
    Some(())
}

/// `None` when the blob is not the shape we know.
pub fn night_light_on(b: &[u8]) -> Option<bool> {
    if b.len() < 27 || b[..4] != MAGIC || b[19..23] != MAGIC || !(0x10..0x80).contains(&b[18]) {
        return None;
    }
    Some(b[23] == 0x10 && b[24] == 0)
}
/// The blob for the opposite state. The "on" marker is two extra bytes counted in the length at 18.
pub fn toggle_night_light(b: &[u8], unix: u64) -> Option<Vec<u8>> {
    let on = night_light_on(b)?;
    let mut v = b.to_vec();
    if on {
        v.drain(23..25);
        v[18] -= 2;
    } else {
        v.splice(23..23, [0x10, 0x00]);
        v[18] += 2;
    }
    stamp(&mut v, unix)?;
    Some(v)
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}
fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() { None } else { hay.windows(needle.len()).position(|w| w == needle) }
}

const PROFILE: &str = "Microsoft.QuietHoursProfile.";
// Both names have twelve letters, so swapping them keeps every length in the blob right.
const QUIET_OFF: &str = "Unrestricted";
const QUIET_ON: &str = "PriorityOnly";

/// Do-not-disturb settings with the profile set to on or off.
pub fn set_quiet_hours(b: &[u8], on: bool, unix: u64) -> Option<Vec<u8>> {
    if b.get(..4)? != MAGIC {
        return None;
    }
    let (from, to) = if on { (QUIET_OFF, QUIET_ON) } else { (QUIET_ON, QUIET_OFF) };
    let old = utf16(&format!("{PROFILE}{from}"));
    let at = find(b, &old)?;
    let mut v = b.to_vec();
    v[at..at + old.len()].copy_from_slice(&utf16(&format!("{PROFILE}{to}")));
    stamp(&mut v, unix)?;
    Some(v)
}

/// Puts the shortcut files of the taskbar's pin folder in the order the taskbar shows them.
/// `favorites` is the raw list Explorer keeps; names it does not mention go last.
pub fn order_pins(favorites: &[u8], files: &[String]) -> Vec<String> {
    let mut v: Vec<(usize, &String)> = files.iter().map(|f| (position(favorites, f), f)).collect();
    v.sort_by_key(|(at, _)| *at);
    v.into_iter().map(|(_, f)| f.clone()).collect()
}

pub fn position(favorites: &[u8], file: &str) -> usize {
    find(favorites, &utf16(file)).unwrap_or(usize::MAX)
}

/// Store apps pinned to the taskbar, which have no shortcut file: (position, app id).
pub fn packaged_pins(favorites: &[u8]) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = vec![];
    // Strings may start at odd offsets inside the item lists.
    for odd in 0..2 {
        let units: Vec<u16> = favorites.get(odd..).unwrap_or(&[]).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let ok = |u: u16| u < 128 && (u as u8).is_ascii_graphic() && u != b'\\' as u16;
        let mut i = 0;
        while i < units.len() {
            let n = units[i..].iter().take_while(|&&u| ok(u)).count();
            let s: String = units[i..i + n].iter().map(|&u| u as u8 as char).collect();
            if is_packaged_id(&s) && !out.iter().any(|(_, o)| *o == s) {
                out.push((odd + i * 2, s));
            }
            i += n.max(1);
        }
    }
    out.sort();
    out
}
/// "Microsoft.WindowsStore_8wekyb3d8bbwe!App"
pub fn is_packaged_id(s: &str) -> bool {
    let Some((family, app)) = s.split_once('!') else { return false };
    let Some((name, hash)) = family.rsplit_once('_') else { return false };
    let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
    plain(name) && plain(app) && hash.len() == 13 && hash.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Whether a path stored as "{known folder id}\rest" can be the given full path.
pub fn stored_path_matches(stored: &str, full: &str) -> bool {
    let (s, f) = (stored.to_lowercase(), full.to_lowercase());
    match s.strip_prefix('{').and_then(|s| s.split_once('}')) {
        Some((_, rest)) => rest.len() > 1 && f.ends_with(rest),
        None => s == f,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn off() -> Vec<u8> {
        let mut v = vec![0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 6, 0xa1, 0xb2, 0xc3, 0xd4, 0x06, 0x2a, 0x2b, 0x0e, 0x13];
        v.extend([0x43, 0x42, 1, 0, 0xd0, 0x0a, 2, 0xc6, 0x14, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 0, 0, 0]);
        v
    }
    #[test]
    fn night_light_round_trip() {
        let v = off();
        assert_eq!((v.len(), night_light_on(&v)), (41, Some(false)));
        let on = toggle_night_light(&v, 1_800_000_000).unwrap();
        assert_eq!((on.len(), on[18], &on[23..25], night_light_on(&on)), (43, 0x15, &[0x10, 0][..], Some(true)));
        let unix = on[10..15].iter().enumerate().fold(0u64, |a, (i, b)| a | (*b as u64 & 0x7f) << (7 * i));
        assert_eq!(unix, 1_800_000_000);
        let back = toggle_night_light(&on, 1_800_000_001).unwrap();
        assert_eq!((back.len(), back[18], &back[23..]), (41, 0x13, &v[23..]));
    }
    #[test]
    fn unknown_blobs_are_left_alone() {
        assert_eq!(toggle_night_light(&[], 1), None);
        assert_eq!(toggle_night_light(&[0; 43], 1), None);
        let mut v = off();
        v[10] = 1;
        assert_eq!(toggle_night_light(&v, 1), None);
        assert_eq!(set_quiet_hours(&off(), true, 1), None);
    }
    #[test]
    fn quiet_hours_swap() {
        let mut v = off();
        v.extend(utf16("Microsoft.QuietHoursProfile.Unrestricted"));
        let on = set_quiet_hours(&v, true, 1_800_000_000).unwrap();
        assert_eq!(on.len(), v.len());
        assert!(find(&on, &utf16("PriorityOnly")).is_some());
        assert_eq!(set_quiet_hours(&on, true, 1), None);
        assert_eq!(set_quiet_hours(&on, false, 1_800_000_000).unwrap()[19..], v[19..]);
    }
    #[test]
    fn pins_from_the_taskband() {
        let mut f = vec![1u8, 2, 3];
        f.extend(utf16("Zed.lnk"));
        f.extend([0, 0, 9]);
        f.extend(utf16("Microsoft.WindowsStore_8wekyb3d8bbwe!App"));
        f.extend([0, 0]);
        f.extend(utf16("Files.lnk"));
        let files = ["Files.lnk", "New.lnk", "Zed.lnk"].map(String::from);
        assert_eq!(order_pins(&f, &files), ["Zed.lnk", "Files.lnk", "New.lnk"]);
        let p = packaged_pins(&f);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].1, "Microsoft.WindowsStore_8wekyb3d8bbwe!App");
        assert!(packaged_pins(&[]).is_empty());
    }
    #[test]
    fn stored_paths() {
        assert!(stored_path_matches("{6D809377-6AF0-444B-8957-A3773F02200E}\\App\\a.exe", "C:\\Program Files\\App\\A.exe"));
        assert!(stored_path_matches("C:\\a.exe", "c:\\A.EXE"));
        assert!(!stored_path_matches("{x}\\b.exe", "C:\\a.exe") && !stored_path_matches("{x}", "C:\\a.exe"));
    }
}
