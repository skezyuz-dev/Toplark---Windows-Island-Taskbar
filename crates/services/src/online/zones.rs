//! Time zone names found in calendars.
use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    Named(Tz),
    Fixed(FixedOffset),
    /// "Floating" times mean the reader's own clock.
    Local,
}
impl Zone {
    pub fn instant(&self, t: NaiveDateTime) -> DateTime<Utc> {
        match self {
            Zone::Named(z) => crate::desk::when::resolve(z, t).with_timezone(&Utc),
            Zone::Fixed(o) => crate::desk::when::resolve(o, t).with_timezone(&Utc),
            Zone::Local => crate::desk::when::resolve(&chrono::Local, t).with_timezone(&Utc),
        }
    }
    pub fn wall(&self, t: DateTime<Utc>) -> NaiveDateTime {
        match self {
            Zone::Named(z) => z.from_utc_datetime(&t.naive_utc()).naive_local(),
            Zone::Fixed(o) => o.from_utc_datetime(&t.naive_utc()).naive_local(),
            Zone::Local => t.with_timezone(&chrono::Local).naive_local(),
        }
    }
}

/// `offsets`: what the calendar's own VTIMEZONE blocks say, for names nobody else knows.
pub fn find(tzid: &str, offsets: &[(String, i32)]) -> Zone {
    let id = tzid.trim().trim_matches('"');
    if matches!(id, "UTC" | "Z" | "GMT" | "Etc/UTC") {
        return Zone::Named(Tz::UTC);
    }
    // Some programs prefix a path: "/citadel.org/20210210_1/Europe/Paris".
    let mut tail = id.trim_start_matches('/');
    loop {
        if let Ok(z) = tail.parse::<Tz>() {
            return Zone::Named(z);
        }
        match tail.split_once('/') {
            Some((_, t)) => tail = t,
            None => break,
        }
    }
    if let Some(z) = WINDOWS.iter().find(|w| w.0.eq_ignore_ascii_case(id)).and_then(|w| w.1.parse().ok()) {
        return Zone::Named(z);
    }
    offsets.iter().find(|o| o.0 == id).and_then(|o| FixedOffset::east_opt(o.1)).map_or(Zone::Local, Zone::Fixed)
}

/// Outlook writes Windows' names.
const WINDOWS: [(&str, &str); 62] = [
    ("Dateline Standard Time", "Etc/GMT+12"),
    ("Hawaiian Standard Time", "Pacific/Honolulu"),
    ("Alaskan Standard Time", "America/Anchorage"),
    ("Pacific Standard Time", "America/Los_Angeles"),
    ("Pacific Standard Time (Mexico)", "America/Tijuana"),
    ("US Mountain Standard Time", "America/Phoenix"),
    ("Mountain Standard Time", "America/Denver"),
    ("Central Standard Time", "America/Chicago"),
    ("Central Standard Time (Mexico)", "America/Mexico_City"),
    ("Central America Standard Time", "America/Guatemala"),
    ("Canada Central Standard Time", "America/Regina"),
    ("SA Pacific Standard Time", "America/Bogota"),
    ("Eastern Standard Time", "America/New_York"),
    ("US Eastern Standard Time", "America/Indianapolis"),
    ("Venezuela Standard Time", "America/Caracas"),
    ("Atlantic Standard Time", "America/Halifax"),
    ("SA Western Standard Time", "America/La_Paz"),
    ("Pacific SA Standard Time", "America/Santiago"),
    ("Newfoundland Standard Time", "America/St_Johns"),
    ("E. South America Standard Time", "America/Sao_Paulo"),
    ("Argentina Standard Time", "America/Buenos_Aires"),
    ("SA Eastern Standard Time", "America/Cayenne"),
    ("Azores Standard Time", "Atlantic/Azores"),
    ("GMT Standard Time", "Europe/London"),
    ("Greenwich Standard Time", "Atlantic/Reykjavik"),
    ("Morocco Standard Time", "Africa/Casablanca"),
    ("W. Europe Standard Time", "Europe/Berlin"),
    ("Central Europe Standard Time", "Europe/Budapest"),
    ("Romance Standard Time", "Europe/Paris"),
    ("Central European Standard Time", "Europe/Warsaw"),
    ("W. Central Africa Standard Time", "Africa/Lagos"),
    ("GTB Standard Time", "Europe/Bucharest"),
    ("E. Europe Standard Time", "Europe/Chisinau"),
    ("FLE Standard Time", "Europe/Kiev"),
    ("Egypt Standard Time", "Africa/Cairo"),
    ("South Africa Standard Time", "Africa/Johannesburg"),
    ("Israel Standard Time", "Asia/Jerusalem"),
    ("Turkey Standard Time", "Europe/Istanbul"),
    ("Arabic Standard Time", "Asia/Baghdad"),
    ("Arab Standard Time", "Asia/Riyadh"),
    ("Russian Standard Time", "Europe/Moscow"),
    ("E. Africa Standard Time", "Africa/Nairobi"),
    ("Iran Standard Time", "Asia/Tehran"),
    ("Arabian Standard Time", "Asia/Dubai"),
    ("Pakistan Standard Time", "Asia/Karachi"),
    ("West Asia Standard Time", "Asia/Tashkent"),
    ("India Standard Time", "Asia/Kolkata"),
    ("Sri Lanka Standard Time", "Asia/Colombo"),
    ("Nepal Standard Time", "Asia/Kathmandu"),
    ("Bangladesh Standard Time", "Asia/Dhaka"),
    ("Myanmar Standard Time", "Asia/Yangon"),
    ("SE Asia Standard Time", "Asia/Bangkok"),
    ("China Standard Time", "Asia/Shanghai"),
    ("Singapore Standard Time", "Asia/Singapore"),
    ("Taipei Standard Time", "Asia/Taipei"),
    ("W. Australia Standard Time", "Australia/Perth"),
    ("Tokyo Standard Time", "Asia/Tokyo"),
    ("Korea Standard Time", "Asia/Seoul"),
    ("Cen. Australia Standard Time", "Australia/Adelaide"),
    ("AUS Eastern Standard Time", "Australia/Sydney"),
    ("E. Australia Standard Time", "Australia/Brisbane"),
    ("New Zealand Standard Time", "Pacific/Auckland"),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_listed_zone_exists() {
        for (w, iana) in WINDOWS {
            assert!(iana.parse::<Tz>().is_ok(), "{w} -> {iana}");
        }
    }
    #[test]
    fn names_in_the_wild() {
        assert_eq!(find("/citadel.org/20210210_1/Europe/Paris", &[]), Zone::Named(Tz::Europe__Paris));
        assert_eq!(find("romance standard time", &[]), Zone::Named(Tz::Europe__Paris));
        assert_eq!(find("My Zone", &[("My Zone".into(), 3600)]), Zone::Fixed(FixedOffset::east_opt(3600).unwrap()));
        assert_eq!(find("Nowhere", &[]), Zone::Local);
    }
}
