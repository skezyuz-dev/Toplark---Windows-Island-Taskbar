//! "5 km in miles", "72f in c", "3 gb to mb", "100 usd in eur".
use super::calc;
use crate::online::rates::rate;
use crate::shared::Rates;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dim {
    Length,
    Mass,
    Volume,
    Area,
    Speed,
    Time,
    Data,
    DataRate,
    Energy,
    Power,
    Pressure,
    Angle,
}
use Dim::*;

/// Dimension, size in the base unit, name to show, what people type.
type Unit = (Dim, f64, &'static str, &'static [&'static str]);
const UNITS: &[Unit] = &[
    (Length, 1e-9, "nm", &["nanometer", "nanometre"]),
    (Length, 1e-6, "µm", &["um", "micron", "micrometer", "micrometre"]),
    (Length, 1e-3, "mm", &["millimeter", "millimetre"]),
    (Length, 0.01, "cm", &["centimeter", "centimetre"]),
    (Length, 1., "m", &["meter", "metre"]),
    (Length, 1000., "km", &["kilometer", "kilometre", "kms"]),
    (Length, 0.0254, "in", &["inch", "inches", "\"", "″"]),
    (Length, 0.3048, "ft", &["foot", "feet", "'", "′"]),
    (Length, 0.9144, "yd", &["yard"]),
    (Length, 1609.344, "mi", &["mile"]),
    (Length, 1852., "nmi", &["nautical mile"]),
    (Length, 9.4607304725808e15, "ly", &["light year", "lightyear"]),
    (Mass, 1e-6, "mg", &["milligram"]),
    (Mass, 1e-3, "g", &["gram", "gr"]),
    (Mass, 1., "kg", &["kilo", "kilogram", "kgs"]),
    (Mass, 1000., "t", &["tonne", "ton", "metric ton"]),
    (Mass, 0.028349523125, "oz", &["ounce"]),
    (Mass, 0.45359237, "lb", &["lbs", "pound"]),
    (Mass, 6.35029318, "st", &["stone"]),
    (Volume, 1e-3, "ml", &["milliliter", "millilitre", "cc"]),
    (Volume, 0.01, "cl", &["centiliter", "centilitre"]),
    (Volume, 0.1, "dl", &["deciliter", "decilitre"]),
    (Volume, 1., "l", &["liter", "litre"]),
    (Volume, 1000., "m³", &["m3", "cubic meter", "cubic metre"]),
    (Volume, 3.785411784, "gal", &["gallon", "us gallon"]),
    (Volume, 0.946352946, "qt", &["quart"]),
    (Volume, 0.473176473, "pt", &["pint"]),
    (Volume, 0.2365882365, "cups", &["cup"]),
    (Volume, 0.0295735295625, "fl oz", &["floz", "fluid ounce"]),
    (Volume, 0.01478676478125, "tbsp", &["tablespoon"]),
    (Volume, 0.00492892159375, "tsp", &["teaspoon"]),
    (Area, 1e-4, "cm²", &["cm2", "sq cm"]),
    (Area, 1., "m²", &["m2", "sqm", "sq m", "square meter", "square metre"]),
    (Area, 1e4, "ha", &["hectare"]),
    (Area, 1e6, "km²", &["km2", "sq km", "square kilometer", "square kilometre"]),
    (Area, 0.09290304, "ft²", &["ft2", "sqft", "sq ft", "square foot", "square feet"]),
    (Area, 4046.8564224, "acres", &["acre"]),
    (Area, 2589988.110336, "mi²", &["mi2", "sq mi", "square mile"]),
    (Speed, 1., "m/s", &["mps"]),
    (Speed, 1. / 3.6, "km/h", &["kmh", "kph", "kmph"]),
    (Speed, 0.44704, "mph", &["mi/h"]),
    (Speed, 1852. / 3600., "kn", &["knot", "kt"]),
    (Speed, 0.3048, "ft/s", &["fps"]),
    (Time, 1e-3, "ms", &["millisecond"]),
    (Time, 1., "s", &["sec", "second", "secs"]),
    (Time, 60., "min", &["minute", "mins"]),
    (Time, 3600., "h", &["hr", "hour", "hrs"]),
    (Time, 86400., "days", &["d", "day"]),
    (Time, 604800., "weeks", &["wk", "week"]),
    (Time, 2629746., "months", &["month"]),
    (Time, 31556952., "years", &["yr", "year"]),
    (Data, 0.125, "bit", &["bits"]),
    (Data, 1., "B", &["byte"]),
    (Data, 1e3, "KB", &["kilobyte"]),
    (Data, 1e6, "MB", &["megabyte"]),
    (Data, 1e9, "GB", &["gigabyte"]),
    (Data, 1e12, "TB", &["terabyte"]),
    (Data, 1e15, "PB", &["petabyte"]),
    (Data, 1024., "KiB", &["kibibyte"]),
    (Data, 1048576., "MiB", &["mebibyte"]),
    (Data, 1073741824., "GiB", &["gibibyte"]),
    (Data, 1099511627776., "TiB", &["tebibyte"]),
    (DataRate, 1e3, "kbps", &["kbit/s"]),
    (DataRate, 1e6, "Mbps", &["mbit/s", "mbit"]),
    (DataRate, 1e9, "Gbps", &["gbit/s", "gbit"]),
    (DataRate, 8e3, "KB/s", &["kbytes/s"]),
    (DataRate, 8e6, "MB/s", &["mbytes/s"]),
    (DataRate, 8e9, "GB/s", &["gbytes/s"]),
    (Energy, 1., "J", &["joule"]),
    (Energy, 1e3, "kJ", &["kilojoule"]),
    (Energy, 4.184, "cal", &["calorie"]),
    (Energy, 4184., "kcal", &["kilocalorie"]),
    (Energy, 3600., "Wh", &["watt hour"]),
    (Energy, 3.6e6, "kWh", &["kilowatt hour"]),
    (Power, 1., "W", &["watt"]),
    (Power, 1e3, "kW", &["kilowatt"]),
    (Power, 745.6998715822702, "hp", &["horsepower"]),
    (Pressure, 100., "hPa", &["mbar"]),
    (Pressure, 1e3, "kPa", &["kilopascal"]),
    (Pressure, 1e5, "bar", &["bars"]),
    (Pressure, 101325., "atm", &["atmosphere"]),
    (Pressure, 6894.757293168, "psi", &[]),
    (Angle, 1., "rad", &["radian"]),
    (Angle, std::f64::consts::PI / 180., "°", &["deg", "degree"]),
];

fn unit(s: &str) -> Option<&'static Unit> {
    let low = s.to_lowercase();
    let one = low.strip_suffix('s').filter(|o| o.len() > 2).unwrap_or(&low);
    // Exact case first: it is the only difference between Mb... and MB.
    UNITS
        .iter()
        .find(|u| u.2 == s)
        .or_else(|| UNITS.iter().find(|u| u.2.to_lowercase() == low || u.3.contains(&low.as_str()) || u.3.contains(&one)))
}
fn celsius(v: f64, u: &str) -> Option<f64> {
    Some(match scale(u)? {
        "°C" => v,
        "°F" => (v - 32.) / 1.8,
        _ => v - 273.15,
    })
}
fn scale(u: &str) -> Option<&'static str> {
    match u.trim_start_matches(['°', 'º']).trim_start_matches("degrees ").trim() {
        "c" | "celsius" | "centigrade" => Some("°C"),
        "f" | "fahrenheit" => Some("°F"),
        "k" | "kelvin" => Some("K"),
        _ => None,
    }
}
fn money(u: &str) -> &str {
    match u {
        "$" | "dollar" | "dollars" | "us$" => "usd",
        "€" | "euro" | "euros" => "eur",
        "£" | "pound sterling" | "quid" => "gbp",
        "¥" | "yen" => "jpy",
        "₹" | "rupee" | "rupees" => "inr",
        u => u,
    }
}

/// The value, its unit to show, and a line that repeats the question.
pub struct Converted {
    pub value: f64,
    pub unit: String,
    pub from: String,
}

/// Every " in ", " to "... is tried, because "in" is also an inch.
pub fn convert(q: &str, rates: &Rates) -> Option<Converted> {
    let q = q.trim();
    if q.len() > 80 {
        return None;
    }
    [" in ", " to ", " as ", " into ", " = ", " -> ", ">"].iter().find_map(|sep| {
        // Not `match_indices`: in "10 in in cm" the two share a space.
        let mut places = q.char_indices().map(|(i, _)| i).filter(|i| q[*i..].starts_with(sep));
        places.find_map(|i| pair(q[..i].trim(), q[i + sep.len()..].trim().trim_end_matches('?').trim(), rates))
    })
}
fn pair(left: &str, to: &str, rates: &Rates) -> Option<Converted> {
    let (amount, from) = split(left)?;
    let (f, t) = (from.to_lowercase(), to.to_lowercase());
    let shown = |v: f64, u: &str| format!("{} {u}", calc::grouped(v));
    if let (Some(a), Some(b)) = (scale(&f), scale(&t)) {
        let c = celsius(amount, &f)?;
        let v = match b {
            "°C" => c,
            "°F" => c * 1.8 + 32.,
            _ => c + 273.15,
        };
        return Some(Converted { value: round(v, 2), unit: b.into(), from: shown(amount, a) });
    }
    if let (Some(a), Some(b)) = (unit(from), unit(to)) {
        // "10 Mbps in MB/s" works because rates have units of their own.
        if a.0 == b.0 && !std::ptr::eq(a, b) {
            return Some(Converted { value: significant(amount * a.1 / b.1), unit: b.2.into(), from: shown(amount, a.2) });
        }
    }
    let (a, b) = (money(&f).to_uppercase(), money(&t).to_uppercase());
    let r = rate(rates, &a, &b)?;
    Some(Converted { value: round(amount * r, 2), unit: b, from: shown(amount, &a) })
}
/// "5.5km" -> 5.5, "km"; "$20" -> 20, "$"; "mile" -> 1, "mile". The amount may be a sum.
fn split(s: &str) -> Option<(f64, &str)> {
    if let Some(rest) = s.strip_prefix(['$', '€', '£', '¥', '₹']) {
        return Some((value(rest.trim())?, &s[..s.len() - rest.len()]));
    }
    let end = s.char_indices().rev().find(|(_, c)| c.is_ascii_digit() || *c == ')').map_or(0, |(i, _)| i + 1);
    // "5 m2": the digit belongs to the unit.
    let end = if end == s.len() && end > 0 { s.rfind(' ')? } else { end };
    let (n, u) = (s[..end].trim(), s[end..].trim());
    let n = n.trim_start_matches("how many").trim();
    if u.is_empty() {
        return None;
    }
    Some((if n.is_empty() || n == "a" { 1. } else { value(n)? }, u))
}
fn value(s: &str) -> Option<f64> {
    calc::eval(&format!("0+{s}"))
}
fn round(v: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (v * k).round() / k
}
/// Seven digits are plenty for a conversion.
fn significant(v: f64) -> f64 {
    if v == 0. || !v.is_finite() {
        return v;
    }
    let places = 6 - v.abs().log10().floor() as i32;
    if places <= 0 { v.round() } else { round(v, places.min(300)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[track_caller]
    fn is(q: &str, want: &str) {
        let rates: Rates = Arc::new([("EUR".to_string(), 1.), ("USD".into(), 1.25), ("GBP".into(), 0.8)].into());
        let got = convert(q, &rates).map(|c| format!("{} {}", calc::plain(c.value), c.unit));
        assert_eq!(got.as_deref(), (!want.is_empty()).then_some(want), "{q}");
    }
    #[test]
    fn everyday_questions() {
        is("5 km in miles", "3.106856 mi");
        is("5km to mi", "3.106856 mi");
        is("72f in c", "22.22 °C");
        is("-40 °F to celsius", "-40 °C");
        is("20 c in f", "68 °F");
        is("10 in in cm", "25.4 cm");
        is("30 cm in in", "11.81102 in");
        is("6 feet in cm", "182.88 cm");
        is("3 gb to mb", "3000 MB");
        is("1 GiB in MiB", "1024 MiB");
        is("100 Mbps in MB/s", "12.5 MB/s");
        is("90 min in hours", "1.5 h");
        is("2+3 kg in lbs", "11.02311 lb");
        is("mile in km", "1.609344 km");
        is("50 m2 in sq ft", "538.1955 ft²");
        is("1,000 ml in l", "1 l");
    }
    #[test]
    fn money_with_known_rates() {
        is("100 usd in eur", "80 EUR");
        is("$20 to gbp", "12.8 GBP");
        is("50 euros in dollars", "62.5 USD");
        is("5 pounds in kg", "2.267962 kg");
        assert!(convert("100 usd in eur", &Default::default()).is_none());
    }
    #[test]
    fn everything_else_is_left_alone() {
        for q in ["", " in ", "log in to mail", "5 km in kg", "km", "5 in", "1/0 km in m", "é in ü", "how to", "5 > 3", "in in in"] {
            is(q, "");
        }
    }
    #[test]
    fn names_are_unique() {
        for u in UNITS {
            for n in u.3.iter().chain([&u.2]) {
                assert!(unit(n).is_some_and(|x| x.0 == u.0 && x.1 == u.1), "{n}");
            }
        }
    }
}
