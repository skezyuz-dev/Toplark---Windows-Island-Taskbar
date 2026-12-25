//! Public events per day from GitHub's own API. No token, no sign-in.
use super::http::{self, encode, Error};
use chrono::{DateTime, Local, NaiveDate};
use serde_json::Value;
use toplark_model::GitHub;

/// GitHub keeps about a month of events, at most 300 of them.
const DAYS: usize = 30;
const PER_PAGE: usize = 100;
const PAGES: usize = 3;

pub fn fetch(user: &str) -> Result<GitHub, Error> {
    let mut when = vec![];
    for page in 1..=PAGES {
        let url = format!("https://api.github.com/users/{}/events/public?per_page={PER_PAGE}&page={page}", encode(user));
        let v = http::json(&url).map_err(|e| match e {
            // Too many requests from this address, which passes within the hour.
            Error::Refused(403) => Error::Failed("GitHub asked to wait".into()),
            e => e,
        })?;
        let list = v.as_array().ok_or_else(|| Error::Failed("unexpected answer from GitHub".into()))?;
        when.extend(list.iter().filter_map(day));
        if list.len() < PER_PAGE {
            break;
        }
    }
    let days = count(&when, Local::now().date_naive());
    Ok(GitHub { user: user.into(), today: days.last().copied().unwrap_or(0), days })
}
pub fn valid_user(s: &str) -> bool {
    !s.is_empty() && s.len() <= 39 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The user's own calendar day on which an event happened.
fn day(e: &Value) -> Option<NaiveDate> {
    let t = DateTime::parse_from_rfc3339(e["created_at"].as_str()?).ok()?;
    Some(t.with_timezone(&Local).date_naive())
}
/// Counts, oldest day first, ending with `today`.
fn count(when: &[NaiveDate], today: NaiveDate) -> Vec<u32> {
    let mut days = vec![0; DAYS];
    for d in when {
        let ago = (today - *d).num_days();
        if (0..DAYS as i64).contains(&ago) {
            days[DAYS - 1 - ago as usize] += 1;
        }
    }
    days
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_in_date_order() {
        let d = |n| NaiveDate::from_ymd_opt(2026, 12, n).unwrap();
        let v = count(&[d(22), d(21), d(22), d(1), NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(), d(23)], d(22));
        assert_eq!(v.len(), DAYS);
        assert_eq!(v[DAYS - 2..], [1, 2]);
        assert_eq!(v.iter().sum::<u32>(), 4, "days outside the window are left out");
        assert!(day(&serde_json::json!({ "created_at": "2026-12-22T10:00:00Z" })).is_some());
        assert!(day(&serde_json::json!({ "created_at": 5 })).is_none() && day(&Value::Null).is_none());
        assert!(valid_user("some-one") && !valid_user("a/../b"));
    }
}
