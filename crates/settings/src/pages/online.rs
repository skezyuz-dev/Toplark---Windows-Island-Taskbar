//! Weather, Phone, Agents and scripts.
use crate::spec::*;
use toplark_gfx::Icon;
use toplark_model::*;

pub fn weather(cx: &Cx) -> Vec<Section> {
    let w = &cx.config.weather;
    let now = match &cx.state.weather {
        _ if w.place.is_empty() => "Weather is off, and nothing is fetched.".to_string(),
        Some(s) => format!("{} in {}.", toplark_ui::fmt::temp(s.temp, cx.config), s.place),
        None => "Waiting for the first report.".into(),
    };
    vec![
        section("", vec![
            Row::new("city", "City", "Empty means off.", text(&w.place, "Bergen", |c, s| {
                // Zero coordinates tell the weather service to look the new name up.
                if c.weather.place != s {
                    c.weather = WeatherConfig { place: s.into(), lat: 0., lon: 0. };
                }
            })).words("place location town"),
            Row::new("weather_now", "Right now", now, Control::Buttons(vec![act("Refresh", Action::RefreshWeather).enabled(!w.place.is_empty())])).words("update"),
            Row::new("fahrenheit", "Fahrenheit", "For the weather and for your PC's temperatures.", toggle(cx.config.fahrenheit, |c, v| c.fahrenheit = v)).words("celsius temperature units degrees"),
        ]),
        section("Where it comes from", vec![Row::new("weather_source", "Open-Meteo", "Free and without an account. It is sent the city's name once, then coordinates rounded to about a kilometre. Your PC's location is never used. The service is free for non-commercial use.", Control::Buttons(vec![act("Weather data by Open-Meteo.com", Action::Launch("https://open-meteo.com/".into()))])).icon(Icon::CloudSun).words("privacy licence")]),
    ]
}

pub fn phone(cx: &Cx) -> Vec<Section> {
    let d = &cx.state.deck;
    let switch = if d.on { act("Stop", Action::DeckStop) } else { act("Start", Action::DeckStart).primary() };
    let mut first = vec![Row::new("remote", "Phone remote", "Move the pointer, type, and control music from your phone. This PC serves the page over your own network; nothing is installed on the phone.", Control::Buttons(vec![switch])).words("deck trackpad mouse keyboard control")];
    if d.on {
        first.push(Row::new("remote_code", "", "", Control::Custom(Custom::PhoneCode)).words("qr code"));
    }
    vec![
        section("", first),
        section("Phones", vec![Row::new("phones", "", "", Control::Custom(Custom::Phones)).words("allow forget block devices")]),
        section("Good to know", vec![
            Row::new("remote_safe", "You decide who gets in", "A new phone can do nothing until you allow it here. Forget one and it has to ask again.", Control::Plain).icon(Icon::ShieldCheck).words("privacy security"),
            Row::new("remote_wifi", "Same Wi-Fi", "Phone and PC must share a network. Only switch this on where you trust everyone connected.", Control::Plain).icon(Icon::Wifi).words("network firewall"),
            Row::new("remote_files", "Sending files", "To move files to a phone, put them on the ledge's File shelf and share them from there.", Control::Plain).icon(Icon::Share2).words("transfer shelf share"),
        ]),
    ]
}

/// Work when pasted as they are: one quotes for Command Prompt, the other for PowerShell.
fn curl(path: &str, body: &str) -> String {
    format!("curl http://127.0.0.1:{SCRIPT_PORT}/{path} -H \"X-Toplark-Token: TOKEN\" -H \"Content-Type: application/json\" -d \"{}\"", body.replace('"', "\\\""))
}
fn powershell(path: &str, body: &str) -> String {
    format!("Invoke-RestMethod http://127.0.0.1:{SCRIPT_PORT}/{path} -Method Post -Headers @{{\"X-Toplark-Token\"=\"TOKEN\"}} -ContentType \"application/json\" -Body '{body}'")
}
pub fn agents(cx: &Cx) -> Vec<Section> {
    let code = |id, label: &str, help: &str, s: String| Row::new(id, label, help, Control::Code(s)).words("api http json curl powershell example");
    vec![
        section("", vec![
            Row::new("scripts", "Listen to scripts", format!("Programs on this PC can post to 127.0.0.1:{SCRIPT_PORT}. Other computers and web pages are refused. In the examples, put the text from script-token.txt in %APPDATA%\\Toplark in place of TOKEN."), toggle(cx.config.scripts_enabled, |c, v| c.scripts_enabled = v)).words("api port local http"),
            Row::new("watch_codex", "List Codex sessions", "Reads the session files Codex keeps on this PC. Nothing is sent anywhere.", toggle(cx.config.watch_codex, |c, v| c.watch_codex = v)).words("openai agent privacy"),
            Row::new("agents_clear", "Coding agents", "Forgets the agents listed on the ledge.", Control::Buttons(vec![act("Clear the list", Action::ClearAgents).enabled(!cx.state.agents.is_empty())])).words("codex cursor"),
        ]),
        section("Command Prompt", vec![code("api_curl", "Show a message", "", curl("notify", r#"{"title":"Build","body":"All tests passed"}"#))]),
        section("PowerShell", vec![
            code("api_notify", "Show a message", "", powershell("notify", r#"{"title":"Build","body":"All tests passed"}"#)),
            code("api_tile", "Pin a live tile", "Post the same id again to change it, or with \"remove\":true to take it away. progress goes from 0 to 1.", powershell("tile", r#"{"id":"backup","title":"Backup","value":"64%","progress":0.64}"#)),
            code("api_agent", "Report a coding agent", "status is working, needs_you, done or failed.", powershell("agent", r#"{"id":"1","tool":"My agent","title":"Fix the login page","status":"working"}"#)),
        ]),
    ]
}
