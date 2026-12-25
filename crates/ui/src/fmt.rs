//! Number and time formatting.
use toplark_model::Config;

/// 83 -> "1:23", 3723 -> "1:02:03".
pub fn clock_secs(s: f64) -> String {
    let s = s.max(0.) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
/// Bytes with one decimal when small: "14 KB", "1.5 GB".
pub fn bytes(b: f64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (b.max(0.), 0);
    while v >= 1000. && i < 4 {
        v /= 1024.;
        i += 1;
    }
    if i > 1 && v < 10. { format!("{v:.1} {}", U[i]) } else { format!("{v:.0} {}", U[i]) }
}
pub fn rate(b: f64) -> String {
    format!("{}/s", bytes(b))
}
/// °C in, rounded text in the user's unit out: "18°".
pub fn temp(c: f32, cfg: &Config) -> String {
    let v = if cfg.fahrenheit { c * 9. / 5. + 32. } else { c };
    format!("{:.0}°", if v.round() == 0. { 0. } else { v })
}
/// ("11:02", "AM") or ("23:02", "").
pub fn time_parts(hour: u32, min: u32, h24: bool) -> (String, &'static str) {
    if h24 {
        (format!("{hour:02}:{min:02}"), "")
    } else {
        let h = if hour % 12 == 0 { 12 } else { hour % 12 };
        (format!("{h}:{min:02}"), if hour < 12 { "AM" } else { "PM" })
    }
}
/// "now", "5m", "3h", "2d".
pub fn ago(secs: i64) -> String {
    match secs {
        ..60 => "now".into(),
        60..3600 => format!("{}m", secs / 60),
        3600..86400 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86400),
    }
}
/// Language model tokens: "940", "205k", "2.4M".
pub fn tokens(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..999_500 => format!("{:.0}k", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(clock_secs(83.9), "1:23");
        assert_eq!(clock_secs(3723.), "1:02:03");
        assert_eq!(bytes(14_300.), "14 KB");
        assert_eq!(bytes(1.5 * 1073741824.), "1.5 GB");
        assert_eq!(time_parts(0, 5, false), ("12:05".into(), "AM"));
        assert_eq!([0, 940, 204_600, 999_700, 2_350_000].map(tokens), ["0", "940", "205k", "1.0M", "2.4M"]);
        assert_eq!(temp(-0.2, &Config::default()), "0°");
    }
}
