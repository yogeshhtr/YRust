//! topbar: the island's weather, from Open-Meteo (free, no account). Asked only once the user has typed a place; its name and
//! position are all that is sent. After PixelPerch's src/widgets/weather.rs: NOTICES.md.
use crate::{json::Json, net, when::Day};
use std::sync::Mutex;

const FRESH_MS: u64 = 30 * 60_000;
const AGAIN_MS: u64 = 60_000; // after a failure
const DAYS: usize = 4; // with today

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Ahead {
    pub day: Day,
    pub code: i32,
    pub high: f64,
    pub low: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Report {
    pub place: String,
    pub now: f64, // °C
    pub feels: f64,
    pub code: i32,
    pub is_day: bool,
    pub fahrenheit: bool,
    pub days: Vec<Ahead>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Trouble {
    NoSuchPlace,
    Offline,
}

#[derive(Clone)]
pub(super) struct State {
    pub asked: Option<String>, // the place as typed; None: not read from the file yet
    pub report: Option<Report>,
    pub trouble: Option<Trouble>,
    at: u64,
    pub busy: bool,
}

static STATE: Mutex<State> = Mutex::new(State { asked: None, report: None, trouble: None, at: 0, busy: false });

fn file() -> std::path::PathBuf {
    super::pages::file("weather.txt")
}

pub(super) fn state() -> State {
    let mut s = STATE.lock().unwrap();
    if s.asked.is_none() {
        s.asked = Some(std::fs::read_to_string(file()).unwrap_or_default().trim().to_string());
    }
    s.clone()
}

/// The place typed. Nothing typed: no weather, and nothing is asked any more.
pub(super) fn set_place(place: &str, now: u64) {
    let _ = file().parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(file(), place);
    {
        let mut s = STATE.lock().unwrap();
        (s.asked, s.report, s.trouble, s.at) = (Some(place.to_string()), None, None, 0);
    }
    refresh(now);
}

/// Asks again when the answer is old. `now`: ms since the PC started.
pub(super) fn refresh(now: u64) {
    let asked = state().asked.unwrap_or_default();
    {
        let mut s = STATE.lock().unwrap();
        let age = now.saturating_sub(s.at);
        let old = s.at == 0 || age >= if s.trouble.is_some() { AGAIN_MS } else { FRESH_MS };
        if asked.is_empty() || s.busy || !old {
            return;
        }
        (s.busy, s.at) = (true, now.max(1));
    }
    let started = crate::shared::spawn(move || {
        let got = look_up(&asked);
        let mut s = STATE.lock().unwrap();
        s.busy = false;
        if s.asked.as_deref() != Some(&asked) {
            s.at = 0; // another place meanwhile: the next look asks for it
        } else {
            match got {
                Ok(r) => (s.report, s.trouble) = (Some(r), None),
                Err(t) => s.trouble = Some(t), // an older report stays
            }
        }
        drop(s);
        super::redraw();
    });
    if !started {
        STATE.lock().unwrap().busy = false;
    }
}

struct Place {
    name: String,
    country: String, // two letters
    whereabouts: [String; 4],
    at: (f64, f64),
}

fn places(answer: &Json) -> Vec<Place> {
    let hits = answer.get("results").map_or(&[][..], Json::list);
    hits.iter()
        .filter_map(|h| {
            let text = |k: &str| h.get(k).and_then(Json::text).unwrap_or_default().to_string();
            let country = text("country_code");
            Some(Place {
                name: h.get("name")?.text()?.to_string(),
                whereabouts: [text("admin2"), text("admin1"), text("country"), country.clone()],
                country,
                at: (h.get("latitude")?.num()?, h.get("longitude")?.num()?),
            })
        })
        .collect()
}

/// "London, Canada" is the first London with every word after the comma in its county, region or country.
fn pick(asked: &str, hits: Vec<Place>) -> Option<Place> {
    let rest = asked.split_once(',').map_or("", |s| s.1).to_lowercase();
    let is_in = |p: &Place| rest.split(',').map(str::trim).filter(|r| !r.is_empty()).all(|r| p.whereabouts.iter().any(|w| w.to_lowercase() == r));
    hits.into_iter().find(is_in)
}

fn look_up(asked: &str) -> Result<Report, Trouble> {
    let name = asked.split(',').next().unwrap_or(asked).trim();
    let found = net::json(&format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=20&language=en&format=json", net::encode(name))).ok_or(Trouble::Offline)?;
    let place = pick(asked, places(&found)).ok_or(Trouble::NoSuchPlace)?;
    let (lat, lon) = place.at;
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.2}&longitude={lon:.2}&current=temperature_2m,apparent_temperature,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days={DAYS}"
    );
    net::json(&url).and_then(|v| report(&place, &v)).ok_or(Trouble::Offline)
}

/// "2026-12-07"
fn day(s: &str) -> Option<Day> {
    let mut it = s.split('-');
    let d = Day { year: it.next()?.parse().ok()?, month: it.next()?.parse().ok()?, day: it.next()?.parse().ok()? };
    ((1..=12).contains(&d.month) && (1..=31).contains(&d.day)).then_some(d)
}

/// Where people read temperatures in °F.
const FAHRENHEIT: [&str; 8] = ["US", "PR", "BS", "KY", "LR", "PW", "FM", "MH"];

fn report(place: &Place, v: &Json) -> Option<Report> {
    let (now, daily) = (v.get("current")?, v.get("daily")?);
    let num = |k: &str| now.get(k)?.num();
    let col = |k: &str, i: usize| daily.get(k)?.list().get(i)?.num();
    let days = daily.get("time")?.list().iter().enumerate();
    let days = days.filter_map(|(i, d)| Some(Ahead { day: day(d.text()?)?, code: col("weather_code", i)? as i32, high: col("temperature_2m_max", i)?, low: col("temperature_2m_min", i)? }));
    Some(Report {
        place: place.name.clone(),
        now: num("temperature_2m")?,
        feels: num("apparent_temperature")?,
        code: num("weather_code")? as i32,
        is_day: num("is_day") != Some(0.0),
        fahrenheit: FAHRENHEIT.contains(&place.country.as_str()),
        days: days.collect(),
    })
}

/// "12°"
pub(super) fn degrees(celsius: f64, fahrenheit: bool) -> String {
    let t = if fahrenheit { celsius * 9.0 / 5.0 + 32.0 } else { celsius };
    format!("{}°", t.round() as i32) // never "-0°"
}

/// The picture and the words of a WMO weather code.
pub(super) fn describe(code: i32, is_day: bool) -> (&'static str, &'static str) {
    match code {
        0 | 1 => (if is_day { "\u{2600}" } else { "\u{1F319}" }, t!("Ясно", "Clear")),
        2 => ("\u{26C5}", t!("Переменная облачность", "Partly cloudy")),
        45 | 48 => ("\u{1F32B}", t!("Туман", "Fog")),
        51..=57 => ("\u{1F327}", t!("Морось", "Drizzle")),
        61 | 63 | 66 => ("\u{1F327}", t!("Дождь", "Rain")),
        65 | 67 => ("\u{1F327}", t!("Сильный дождь", "Heavy rain")),
        80..=82 => ("\u{1F327}", t!("Ливни", "Showers")),
        71..=77 | 85 | 86 => ("\u{2744}", t!("Снег", "Snow")),
        95..=99 => ("\u{26C8}", t!("Гроза", "Thunderstorm")),
        _ => ("\u{2601}", t!("Облачно", "Cloudy")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HITS: &str = r#"{"results":[{"name":"London","latitude":51.5,"longitude":-0.12,"country_code":"GB","admin1":"England","country":"United Kingdom"},
        {"name":"London","latitude":42.98,"longitude":-81.2,"country_code":"CA","admin1":"Ontario","country":"Canada"},{"name":"Nowhere"}]}"#;

    #[test]
    fn a_place_is_found_by_its_name_and_country() {
        let at = |asked: &str| pick(asked, places(&Json::parse(HITS).unwrap())).map(|p| p.country);
        assert_eq!((at("London").as_deref(), at("london, ontario, CANADA").as_deref(), at("London, ca").as_deref()), (Some("GB"), Some("CA"), Some("CA")));
        assert_eq!(at("London, France"), None);
        assert!(places(&Json::parse(r#"{"generationtime_ms":0.1}"#).unwrap()).is_empty());
    }

    #[test]
    fn the_answer_is_read() {
        let v = r#"{"current":{"temperature_2m":9.0,"apparent_temperature":7.1,"weather_code":3,"is_day":0},
            "daily":{"time":["2026-12-06","2026-12-07"],"weather_code":[3,61],"temperature_2m_max":[9.4,8.9],"temperature_2m_min":[8.7,-7.4]}}"#;
        let place = places(&Json::parse(HITS).unwrap()).remove(0);
        let r = report(&place, &Json::parse(v).unwrap()).unwrap();
        assert_eq!((r.place.as_str(), r.now, r.feels, r.is_day, r.fahrenheit), ("London", 9.0, 7.1, false, false));
        assert_eq!(r.days[1], Ahead { day: Day { year: 2026, month: 12, day: 7 }, code: 61, high: 8.9, low: -7.4 });
        assert_eq!(report(&place, &Json::parse(r#"{"error":true}"#).unwrap()), None);
        assert_eq!((degrees(-0.4, false), degrees(37.0, true)), ("0°".into(), "99°".into()));
    }
}
