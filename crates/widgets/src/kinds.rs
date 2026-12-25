//! What each widget is called and needs; used by menus and the gallery in Settings.
use toplark_gfx::Icon;
use toplark_model::{DayClockStyle, WidgetConfig, WidgetKind};

pub fn kind_name(k: WidgetKind) -> &'static str {
    use WidgetKind::*;
    match k {
        DayClock => "Date and time",
        AnalogClock => "Analog clock",
        WorldClock => "World clock",
        Weather => "Weather",
        PlainWeather => "Weather line",
        Todo => "To do",
        Note => "Note",
        Photo => "Photos",
        Batteries => "Batteries",
        FocusTimer => "Focus timer",
        Countdown => "Countdown",
        Calculator => "Calculator",
        Currency => "Currency",
        Ping => "Ping",
        SiteCheck => "Site watch",
        AirQuality => "Air quality",
        SunMoon => "Daylight",
        ScreenTime => "Screen time",
        DayProgress => "Day and year",
        SystemStats => "PC stats",
        Text => "Text",
        MusicCover => "Record sleeve",
        SpinningRecord => "Cassette",
        Calendar => "Calendar",
        TopProcesses => "Top processes",
        Visualizer => "Visualizer",
        Claude => "Coding sessions",
    }
}

pub fn kind_icon(k: WidgetKind) -> Icon {
    use WidgetKind::*;
    match k {
        DayClock | AnalogClock => Icon::Clock,
        WorldClock => Icon::Globe,
        Weather | PlainWeather => Icon::CloudSun,
        Todo => Icon::ListTodo,
        Note => Icon::StickyNote,
        Photo => Icon::Image,
        Batteries => Icon::Battery,
        FocusTimer => Icon::Timer,
        Countdown => Icon::Hourglass,
        Calculator => Icon::Calculator,
        Currency => Icon::Banknote,
        Ping => Icon::Activity,
        SiteCheck => Icon::Globe,
        AirQuality => Icon::Leaf,
        SunMoon => Icon::Sunrise,
        ScreenTime => Icon::Hourglass,
        DayProgress => Icon::CalendarCheck,
        SystemStats => Icon::Cpu,
        Text => Icon::Type,
        MusicCover => Icon::EighthNotes,
        SpinningRecord => Icon::ListMusic,
        Calendar => Icon::CalendarDays,
        TopProcesses => Icon::ListChecks,
        Visualizer => Icon::AudioLines,
        Claude => Icon::Terminal,
    }
}

/// Label and example for [`WidgetConfig::text`], for the kinds that use it.
pub fn text_hint(k: WidgetKind) -> Option<(&'static str, &'static str)> {
    use WidgetKind::*;
    Some(match k {
        Text => ("Words", "Kettle first"),
        Photo => ("Folder or picture", "C:\\Users\\You\\Pictures"),
        Countdown => ("Date and name", "2027-01-01 New Year"),
        Currency => ("Currencies", "USD>EUR"),
        Ping => ("Address to ping", "1.1.1.1"),
        SiteCheck => ("Website", "example.com"),
        _ => return None,
    })
}

pub fn has_styles(k: WidgetKind) -> bool {
    matches!(k, WidgetKind::DayClock | WidgetKind::Text)
}
/// The arrangements a kind comes in, for [`WidgetConfig::layout`]. One entry means no choice.
pub fn layouts(k: WidgetKind) -> &'static [&'static str] {
    use WidgetKind::*;
    match k {
        AnalogClock => &["Leaf", "Numerals", "Orbits", "One hand"],
        WorldClock => &["Day strips", "Dials"],
        Weather => &["Page", "Big figure", "Next hours"],
        Batteries => &["Rows", "Jars", "Dials"],
        SystemStats => &["Graphs", "Dials", "Rows"],
        Calendar => &["Month", "Week", "Day page"],
        MusicCover => &["Sleeve", "Wide", "Full picture"],
        Visualizer => &["Cells", "Ridge", "Beads", "Mirror"],
        DayProgress => &["Cells", "Year in dots"],
        FocusTimer => &["Line", "Dial"],
        Countdown => &["Line", "Page"],
        SunMoon => &["Strip", "Arc"],
        Todo => &["List", "Next one"],
        _ => &["Standard"],
    }
}
pub fn style_name(s: DayClockStyle) -> &'static str {
    match s {
        DayClockStyle::Almanac => "Almanac",
        DayClockStyle::Ribbon => "Ribbon",
        DayClockStyle::Minimal => "Minimal",
        DayClockStyle::Mono => "Mono",
        DayClockStyle::Stacked => "Stacked",
        DayClockStyle::Spoken => "In words",
        DayClockStyle::Blocks => "Blocks",
    }
}

/// A new widget of this kind, ready for `Action::AddWidget` once it has an id and a place.
pub fn starter(k: WidgetKind) -> WidgetConfig {
    let text = match k {
        WidgetKind::Text => "Kettle first",
        WidgetKind::Currency => "USD>EUR",
        WidgetKind::Ping => "1.1.1.1",
        _ => "",
    };
    WidgetConfig { kind: k, text: text.into(), ..Default::default() }
}
