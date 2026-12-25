//! Weather and air quality from open-meteo.com. Sends a place name once, then coordinates rounded
//! to about a kilometre.
use super::http::{self, encode, Error};
use chrono::{DateTime, Duration, Local, NaiveDate, Timelike, Utc};
use toplark_model::{AirQuality, Sky, Weather};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

/// `Ok(None)`: there is no such place.
pub fn find(place: &str) -> Result<Option<Place>, Error> {
    // The search knows single names only: "Paris, Texas" is "Paris" with a hint.
    let mut parts = place.split(',').map(str::trim).filter(|p| !p.is_empty());
    let Some(name) = parts.next() else { return Ok(None) };
    let hints: Vec<String> = parts.map(str::to_lowercase).collect();
    let v = http::json(&format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=10&language=en&format=json", encode(name)))?;
    Ok(pick(&v, &hints))
}
fn pick(v: &Value, hints: &[String]) -> Option<Place> {
    let all = v["results"].as_array()?;
    let fits = |r: &&Value| {
        hints.iter().all(|h| {
            ["country", "admin1", "admin2", "admin3"].iter().any(|k| r[*k].as_str().is_some_and(|s| s.to_lowercase().starts_with(h)))
                || r["country_code"].as_str().is_some_and(|c| c.eq_ignore_ascii_case(h))
        })
    };
    // An unknown hint ("NYC office") should not lose the place.
    let r = all.iter().find(fits).or(all.first())?;
    Some(Place { name: r["name"].as_str()?.into(), lat: r["latitude"].as_f64()?, lon: r["longitude"].as_f64()? })
}

pub fn fetch(p: &Place) -> Result<Weather, Error> {
    let v = http::json(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,is_day,weather_code,wind_speed_10m\
         &hourly=temperature_2m,weather_code&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset\
         &timezone=auto&timeformat=unixtime&forecast_days=7",
        p.lat, p.lon
    ))?;
    read(&v, &p.name, Utc::now()).ok_or_else(|| Error::Failed("unexpected weather answer".into()))
}
pub fn fetch_air(p: &Place) -> Result<AirQuality, Error> {
    let v = http::json(&format!(
        "https://air-quality-api.open-meteo.com/v1/air-quality?latitude={:.2}&longitude={:.2}&current=european_aqi,pm2_5,pm10",
        p.lat, p.lon
    ))?;
    let c = &v["current"];
    let aqi = c["european_aqi"].as_f64().ok_or_else(|| Error::Failed("no air data".into()))?;
    Ok(AirQuality {
        aqi: aqi.round() as u16,
        pm25: c["pm2_5"].as_f64().unwrap_or(0.) as f32,
        pm10: c["pm10"].as_f64().unwrap_or(0.) as f32,
    })
}

fn read(v: &Value, name: &str, now: DateTime<Utc>) -> Option<Weather> {
    let c = &v["current"];
    let num = |v: &Value| v.as_f64().map(|x| x as f32);
    let temp = num(&c["temperature_2m"])?;
    // Hours and dates are shown as the place itself counts them.
    let offset = Duration::seconds(v["utc_offset_seconds"].as_i64().unwrap_or(0).clamp(-86_400, 86_400));
    let there = |t: i64| DateTime::<Utc>::from_timestamp(t, 0).map(|t| (t + offset).naive_utc());
    let instant = |v: &Value| Some(DateTime::<Utc>::from_timestamp(v.as_i64()?, 0)?.with_timezone(&Local));

    let h = &v["hourly"];
    let hourly = (0..h["time"].as_array().map_or(0, Vec::len))
        .filter_map(|i| Some((h["time"][i].as_i64()?, num(&h["temperature_2m"][i])?, sky(&h["weather_code"][i]))))
        .filter(|(t, ..)| *t > now.timestamp() - 3600)
        .take(24)
        .filter_map(|(t, d, s)| Some((there(t)?.hour(), d, s)))
        .collect();
    let d = &v["daily"];
    let daily: Vec<(NaiveDate, f32, f32, Sky)> = (0..d["time"].as_array().map_or(0, Vec::len))
        .filter_map(|i| {
            let (hi, lo) = (num(&d["temperature_2m_max"][i])?, num(&d["temperature_2m_min"][i])?);
            Some((there(d["time"][i].as_i64()?)?.date(), hi, lo, sky(&d["weather_code"][i])))
        })
        .collect();
    Some(Weather {
        place: name.into(),
        temp,
        feels: num(&c["apparent_temperature"]).unwrap_or(temp),
        high: daily.first().map_or(temp, |d| d.1),
        low: daily.first().map_or(temp, |d| d.2),
        sky: sky(&c["weather_code"]),
        is_day: c["is_day"].as_i64() != Some(0),
        humidity: c["relative_humidity_2m"].as_f64().unwrap_or(0.).clamp(0., 100.) as u8,
        wind_kmh: num(&c["wind_speed_10m"]).unwrap_or(0.),
        // Near the poles there may be none; noon keeps the picture sane.
        sunrise: instant(&d["sunrise"][0]).unwrap_or_else(|| now.with_timezone(&Local)),
        sunset: instant(&d["sunset"][0]).unwrap_or_else(|| now.with_timezone(&Local)),
        hourly,
        daily,
    })
}

/// WMO weather codes.
fn sky(v: &Value) -> Sky {
    match v.as_f64().unwrap_or(0.) as u32 {
        0 | 1 => Sky::Clear,
        2 => Sky::PartlyCloudy,
        3 => Sky::Cloudy,
        45..=48 => Sky::Fog,
        51..=57 => Sky::Drizzle,
        61..=67 | 80..=82 => Sky::Rain,
        71..=77 | 85 | 86 => Sky::Snow,
        95..=99 => Sky::Storm,
        _ => Sky::Cloudy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reads_an_answer_in_the_places_own_time() {
        let t0 = 1_798_000_000i64 / 3600 * 3600;
        let v = json!({
            "utc_offset_seconds": 32400,
            "current": {"temperature_2m": 7.4, "apparent_temperature": 4.1, "relative_humidity_2m": 61, "is_day": 0, "weather_code": 63, "wind_speed_10m": 14.2},
            "hourly": {"time": (0..48).map(|i| t0 - 7200 + i * 3600).collect::<Vec<_>>(), "temperature_2m": vec![5.0; 48], "weather_code": vec![3; 48]},
            "daily": {"time": [t0, t0 + 86400], "weather_code": [71, null], "temperature_2m_max": [9.0, 8.0], "temperature_2m_min": [1.0, null],
                      "sunrise": [t0], "sunset": [t0 + 30000]}
        });
        let w = read(&v, "Tokyo", DateTime::from_timestamp(t0 + 60, 0).unwrap()).unwrap();
        assert_eq!((w.sky, w.is_day, w.high, w.humidity), (Sky::Rain, false, 9., 61));
        assert_eq!(w.daily.len(), 1, "days with holes are skipped");
        assert_eq!(w.daily[0].3, Sky::Snow);
        assert_eq!(w.hourly.len(), 24);
        let here = (t0 / 3600 + 9).rem_euclid(24) as u32;
        assert_eq!(w.hourly[0].0, here);
        assert!(read(&json!({"error": true}), "x", Utc::now()).is_none());
    }
    #[test]
    fn hints_choose_between_places_of_one_name() {
        let v = json!({"results": [
            {"name": "Paris", "latitude": 48.85, "longitude": 2.35, "country": "France", "country_code": "FR"},
            {"name": "Paris", "latitude": 33.66, "longitude": -95.55, "country": "United States", "country_code": "US", "admin1": "Texas"}]});
        assert_eq!(pick(&v, &[]).unwrap().lat, 48.85);
        assert_eq!(pick(&v, &["texas".into()]).unwrap().lat, 33.66);
        assert_eq!(pick(&v, &["us".into()]).unwrap().lat, 33.66);
        assert_eq!(pick(&v, &["narnia".into()]).unwrap().lat, 48.85);
        assert_eq!(pick(&json!({}), &[]), None);
    }
}
