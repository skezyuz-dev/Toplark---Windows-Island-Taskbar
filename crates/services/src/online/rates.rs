//! Currency rates of the European Central Bank through frankfurter.dev, only while a currency
//! widget exists.
use super::http::{self, Error};
use crate::shared::Rates;
use std::collections::BTreeMap;
use std::sync::Arc;

pub fn fetch() -> Result<Rates, Error> {
    let v = http::json("https://api.frankfurter.dev/v1/latest?base=EUR")?;
    read(&v).ok_or_else(|| Error::Failed("unexpected rates answer".into()))
}
fn read(v: &serde_json::Value) -> Option<Rates> {
    let mut m: BTreeMap<String, f64> =
        v["rates"].as_object()?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64().filter(|r| *r > 0.)?))).collect();
    if m.is_empty() {
        return None;
    }
    m.insert("EUR".into(), 1.);
    Some(Arc::new(m))
}
/// One `from` in `to`.
pub fn rate(r: &Rates, from: &str, to: &str) -> Option<f64> {
    Some(r.get(&to.to_uppercase())? / r.get(&from.to_uppercase())?)
}
/// "USD>EUR", "usd to eur", "USD/EUR" -> ("USD", "EUR").
pub fn pair(text: &str) -> Option<(String, String)> {
    let codes: Vec<String> = text.split(|c: char| !c.is_alphabetic()).filter(|w| w.len() == 3 && w.is_ascii()).map(str::to_uppercase).collect();
    match codes.as_slice() {
        [a, b, ..] if a != b => Some((a.clone(), b.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cross_rates() {
        let r = read(&serde_json::json!({"base": "EUR", "rates": {"USD": 1.25, "GBP": 0.8, "XXX": 0}})).unwrap();
        assert_eq!(rate(&r, "usd", "GBP"), Some(0.64));
        assert_eq!(rate(&r, "EUR", "USD"), Some(1.25));
        assert_eq!(rate(&r, "XXX", "USD"), None);
        assert_eq!(pair("USD>EUR"), Some(("USD".into(), "EUR".into())));
        assert_eq!(pair("usd to jpy").unwrap().1, "JPY");
        assert_eq!(pair("€"), None);
    }
}
