//! Turning what people type into settings, and back.
use toplark_model::*;

/// "Tokyo, +9:00", "Mumbai +5:30", "Lima -5".
pub fn world_clock(s: &str) -> Result<WorldClock, &'static str> {
    const HOW: &str = "Write a name and the hours from UTC, such as Tokyo +9";
    let (name, off) = s.trim().rsplit_once([' ', ',']).ok_or(HOW)?;
    let off = off.trim().trim_start_matches("UTC").trim_start_matches("GMT");
    let (neg, digits) = match off.strip_prefix(['-', '\u{2212}']) {
        Some(d) => (true, d),
        None => (false, off.strip_prefix('+').unwrap_or(off)),
    };
    let (h, m) = digits.split_once(':').unwrap_or((digits, "0"));
    let (h, m): (i32, i32) = (h.parse().map_err(|_| HOW)?, m.parse().map_err(|_| HOW)?);
    let min = h.checked_mul(60).and_then(|h| h.checked_add(m)).ok_or(HOW)?;
    let label = name.trim().trim_end_matches(',').trim();
    if label.is_empty() || !(0..60).contains(&m) || !(0..=14 * 60).contains(&min) {
        return Err(HOW);
    }
    Ok(WorldClock { label: label.into(), offset_min: if neg { -min } else { min } })
}
pub fn show_clock(w: &WorldClock) -> String {
    let a = w.offset_min.unsigned_abs();
    format!("{}  UTC{}{}:{:02}", w.label, if w.offset_min < 0 { "\u{2212}" } else { "+" }, a / 60, a % 60)
}

fn has_scheme(s: &str) -> bool {
    s.starts_with("https://") || s.starts_with("http://")
}
/// "News https://example.com" or only an address.
pub fn site(s: &str) -> Result<Site, &'static str> {
    const HOW: &str = "Write a name and an address, such as News https://example.com";
    let (name, url) = s.trim().rsplit_once(' ').unwrap_or(("", s.trim()));
    let url = if has_scheme(url) { url.to_string() } else { format!("https://{url}") };
    let host = url.split("://").nth(1).unwrap_or("").split('/').next().unwrap_or("");
    if !host.contains('.') || host.starts_with('.') || host.ends_with('.') {
        return Err(HOW);
    }
    let name = if name.trim().is_empty() { host.trim_start_matches("www.") } else { name.trim() };
    Ok(Site { name: name.into(), url: url.clone() })
}
pub fn calendar(s: &str) -> Result<String, &'static str> {
    let s = s.trim();
    let web = s.strip_prefix("webcal://").map(|r| format!("https://{r}")).unwrap_or(s.into());
    if has_scheme(&web) && web.len() > 12 { Ok(web) } else { Err("Paste the calendar's iCal address; it starts with https:// or webcal://") }
}
/// "2 = D:\sea.mp4" for the second display.
pub fn monitor_source(s: &str) -> Result<(String, String), &'static str> {
    const HOW: &str = "Write the display's number and a file, such as 2 = D:\\sea.mp4";
    let (n, src) = s.split_once('=').ok_or(HOW)?;
    let n: u32 = n.trim().to_lowercase().trim_start_matches("display").trim().parse().map_err(|_| HOW)?;
    let src = path(src);
    if n == 0 || src.is_empty() { Err(HOW) } else { Ok((format!(r"\\.\DISPLAY{n}"), src)) }
}
pub fn show_monitor(m: &(String, String)) -> String {
    format!("{} = {}", m.0.trim_start_matches(r"\\.\DISPLAY"), m.1)
}
/// Explorer's "Copy as path" adds quotes.
pub fn path(s: &str) -> String {
    s.trim().trim_matches('"').trim().into()
}
/// "Keeper" and "keeper.exe" mean the same program.
pub fn exe(s: &str) -> Result<String, &'static str> {
    let s = path(s).rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    match s.as_str() {
        "" => Err("Write a program's file name, such as keeper.exe"),
        s if s.ends_with(".exe") => Ok(s.into()),
        s => Ok(format!("{s}.exe")),
    }
}
/// An installed app by its name; a unique beginning is enough.
pub fn app(s: &str, state: &State) -> Result<String, &'static str> {
    let q = s.trim().to_lowercase();
    if let Some(a) = state.apps.iter().find(|a| a.name.to_lowercase() == q) {
        return Ok(a.id.clone());
    }
    let mut m = state.apps.iter().filter(|a| a.name.to_lowercase().starts_with(&q));
    match (m.next(), m.next()) {
        (Some(a), None) => Ok(a.id.clone()),
        (Some(_), Some(_)) => Err("Several apps begin like that. Write more of the name"),
        _ => Err("No installed app has that name"),
    }
}
pub fn app_name(id: &str, state: &State) -> String {
    match state.apps.iter().find(|a| a.id == id) {
        Some(a) => a.name.clone(),
        None => id.rsplit(['\\', '/']).next().unwrap_or(id).trim_end_matches(".exe").trim_end_matches(".lnk").into(),
    }
}

/// Fills in `%USERPROFILE%` and friends; unknown names stay as they are.
pub fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((a, b)) = rest.split_once('%') {
        out.push_str(a);
        match b.split_once('%').and_then(|(n, r)| Some((std::env::var(n).ok().filter(|_| !n.is_empty())?, r))) {
            Some((v, r)) => {
                out.push_str(&v);
                rest = r;
            }
            None => {
                out.push('%');
                rest = b;
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clocks() {
        let off = |s| world_clock(s).map(|w| (w.label, w.offset_min));
        assert_eq!(off("Tokyo, +9:00"), Ok(("Tokyo".into(), 540)));
        assert_eq!(off("New York -5"), Ok(("New York".into(), -300)));
        assert_eq!(off("Mumbai UTC+5:30"), Ok(("Mumbai".into(), 330)));
        for bad in ["", "Tokyo", "Tokyo +99", "+9", "A +3:75", "A +999999999999", "é"] {
            assert!(off(bad).is_err(), "{bad}");
        }
        assert_eq!(show_clock(&world_clock("X -3:30").unwrap()), "X  UTC\u{2212}3:30");
    }
    #[test]
    fn addresses_and_files() {
        assert_eq!(site("News https://example.com/a"), Ok(Site { name: "News".into(), url: "https://example.com/a".into() }));
        assert_eq!(site("www.example.com").unwrap(), Site { name: "example.com".into(), url: "https://www.example.com".into() });
        assert!(site("hello").is_err() && site("").is_err());
        assert_eq!(calendar("webcal://a.example/x.ics"), Ok("https://a.example/x.ics".into()));
        assert!(calendar("ftp://x").is_err());
        assert_eq!(monitor_source("2 = \"D:\\sea.mp4\""), Ok((r"\\.\DISPLAY2".into(), r"D:\sea.mp4".into())));
        assert_eq!(show_monitor(&monitor_source("Display 1=x.png").unwrap()), "1 = x.png");
        assert!(monitor_source("0 = x").is_err() && monitor_source("2 =").is_err());
        assert_eq!(exe(r"C:\Apps\Keeper"), Ok("keeper.exe".into()));
        assert_eq!(expand("100% of %NOT_A_VARIABLE_X%"), "100% of %NOT_A_VARIABLE_X%");
    }
    #[test]
    fn apps_by_name() {
        let s = demo::state();
        let first = &s.apps[0];
        assert_eq!(app(&first.name.to_uppercase(), &s), Ok(first.id.clone()));
        assert!(app("no such thing", &s).is_err());
        assert_eq!(app_name(r"C:\x\Tool.exe", &State::default()), "Tool");
    }
}
