//! The weather (widgets/weather.js): asked from Open-Meteo every quarter of an hour, its little pictures, and its panel.
use crate::kit::{lines, Tone, Ui, Icon, BOLD, MD, MEDIUM, REGULAR, SEMIBOLD, SM, XS};
use crate::{sense, web, win};
use serde_json::Value;
use smooth_compose::{Align, Painter};
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const AGAIN: usize = 3;
pub const SIZE: (f32, f32) = (560.0, 280.0);

#[derive(Clone, PartialEq, Debug)]
pub struct Hour {
    /// Minutes since 1970 on the city's own clock, like every time here.
    at: i64,
    temp: f32,
    code: u32,
    rain: u32,
    day: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Day {
    at: i64,
    code: u32,
    high: f32,
    low: f32,
    rise: i64,
    set: i64,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Sky {
    pub place: String,
    pub temp: f32,
    pub code: u32,
    pub day: bool,
    feels: f32,
    humid: u32,
    f: bool,
    /// How far the city's clock is from London's, in minutes.
    pub offset: i64,
    /// How warm the last hours were, up to this one.
    past: Vec<f32>,
    hours: Vec<Hour>,
    days: Vec<Day>,
    pub air: Option<Air>,
}
/// How clean the air is: the American index, and what is in it (micrograms in a cubic metre).
#[derive(Clone, PartialEq, Debug)]
pub struct Air {
    pub index: u32,
    pub parts: [f32; 4],
}
impl Air {
    pub fn word(&self) -> &'static str {
        match self.index { 0..=50 => "Good", 51..=100 => "Moderate", 101..=150 => "Unhealthy for some", 151..=200 => "Unhealthy", 201..=300 => "Very unhealthy", _ => "Dangerous" }
    }
}
/// Whether a widget wants to know about the air.
pub static AIR: AtomicBool = AtomicBool::new(false);
/// What is known of the weather; and, when the last try failed, how old that is.
#[derive(Clone, PartialEq, Default)]
pub struct Weather {
    pub sky: Option<Arc<Sky>>,
    at: Option<Instant>,
    pub failed: bool,
    busy: bool,
    tried: Option<Instant>,
    /// The city and unit it was asked for.
    place: (String, bool),
}
static STATE: Mutex<Option<Weather>> = Mutex::new(None);

pub fn now() -> Weather {
    STATE.lock().ok().and_then(|s| s.clone()).unwrap_or_default()
}
/// Asks again when it is time to: called every second while the dock shows the weather.
pub fn keep(place: &(String, bool), dock: HWND) {
    let Ok(mut s) = STATE.lock() else { return };
    let s = s.get_or_insert_default();
    if s.busy {
        return;
    }
    if s.place != *place {
        *s = Weather { place: place.clone(), ..Default::default() };
    }
    let no_air = AIR.load(Relaxed) && s.sky.as_ref().is_some_and(|s| s.air.is_none());
    if s.tried.is_some_and(|t| t.elapsed() < Duration::from_secs(if s.failed || no_air { 120 } else { 900 })) {
        return;
    }
    (s.busy, s.tried) = (true, Some(Instant::now()));
    let (place, dock) = (place.clone(), dock.0 as isize);
    std::thread::spawn(move || {
        let got = ask(&place.0, place.1);
        if let Ok(mut s) = STATE.lock() {
            let s = s.get_or_insert_default();
            s.busy = false;
            s.failed = got.is_err();
            match got {
                Ok(sky) => (s.sky, s.at) = (Some(Arc::new(sky)), Some(Instant::now())),
                Err(e) => eprintln!("weather: {e}"),
            }
        }
        unsafe { let _ = PostMessageW(Some(win::hwnd(dock)), sense::WM_SENSE, WPARAM(0), LPARAM(0)); }
    });
}
/// Doesn't wait for the next time.
pub fn again(place: &(String, bool), dock: HWND) {
    if let Some(s) = STATE.lock().ok().as_mut().and_then(|s| s.as_mut()) {
        s.tried = None;
    }
    keep(place, dock);
}

fn ask(city: &str, f: bool) -> Result<Sky, String> {
    let web = web::Web::new()?;
    let get = |url: &str| web.get(url, 1 << 20).and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string()));
    let (at, name) = if city.is_empty() {
        let v = get("https://ipwho.is/")?;
        let name = v["city"].as_str().unwrap_or_default().to_string();
        (v, name)
    } else {
        let v = get(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&name={}", web::escape(city)))?["results"][0].take();
        let name = v["name"].as_str().unwrap_or_default().to_string();
        (v, name)
    };
    let (Some(lat), Some(lon)) = (at["latitude"].as_f64(), at["longitude"].as_f64()) else {
        return Err(if city.is_empty() { "The place couldn't be found out: set a city" } else { "There is no such city" }.into());
    };
    let v = get(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day\
        &hourly=temperature_2m,weather_code,precipitation_probability,is_day&past_hours=4&forecast_hours=24&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset&forecast_days=7&timezone=auto{}",
        if f { "&temperature_unit=fahrenheit" } else { "" }))?;
    let mut sky = read(&v, name, f).ok_or("The answer couldn't be read")?;
    if AIR.load(Relaxed) {
        // (without it there is still the weather)
        sky.air = get(&format!("https://air-quality-api.open-meteo.com/v1/air-quality?latitude={lat}&longitude={lon}&current=us_aqi,pm2_5,pm10,ozone,nitrogen_dioxide")).ok().and_then(|v| {
            let c = &v["current"];
            Some(Air { index: c["us_aqi"].as_f64()?.round() as u32, parts: ["pm2_5", "pm10", "ozone", "nitrogen_dioxide"].map(|k| c[k].as_f64().unwrap_or(0.0) as f32) })
        });
    }
    Ok(sky)
}
fn read(v: &Value, place: String, f: bool) -> Option<Sky> {
    let (c, h, d) = (&v["current"], &v["hourly"], &v["daily"]);
    let num = |v: &Value| v.as_f64().map(|n| n as f32);
    let mut hours: Vec<Hour> = h["time"].as_array()?.iter().enumerate().map_while(|(i, t)| Some(Hour {
        at: minutes(t.as_str()?)?, temp: num(&h["temperature_2m"][i])?, code: h["weather_code"][i].as_u64()? as u32, rain: h["precipitation_probability"][i].as_u64().unwrap_or(0) as u32, day: h["is_day"][i] != 0,
    })).collect();
    let days: Vec<Day> = d["time"].as_array()?.iter().enumerate().map_while(|(i, t)| Some(Day {
        at: minutes(t.as_str()?)?, code: d["weather_code"][i].as_u64()? as u32, high: num(&d["temperature_2m_max"][i])?, low: num(&d["temperature_2m_min"][i])?,
        rise: minutes(d["sunrise"][i].as_str()?)?, set: minutes(d["sunset"][i].as_str()?)?,
    })).collect();
    (!days.is_empty()).then_some(())?;
    // (the hour that is now stays the first)
    let now = minutes(c["time"].as_str().unwrap_or_default()).unwrap_or(0);
    let past = hours.extract_if(.., |h| h.at + 60 <= now).map(|h| h.temp).collect();
    Some(Sky {
        place, f, temp: num(&c["temperature_2m"])?, code: c["weather_code"].as_u64()? as u32, day: c["is_day"] != 0, feels: num(&c["apparent_temperature"])?, humid: num(&c["relative_humidity_2m"])? as u32,
        offset: v["utc_offset_seconds"].as_i64().unwrap_or(0) / 60, past, hours, days, air: None,
    })
}
/// "2026-12-26T17:03" or only the day, in minutes since 1970.
pub fn minutes(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    // (years that begin in March: the leap day is then the last one)
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    Some(days * 1440 + if s.len() > 10 { n(11, 13)? * 60 + n(14, 16)? } else { 0 })
}

/// Year, month and day, so many days after 1970 began.
pub fn date(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let e = z.rem_euclid(146_097);
    let y = (e - e / 1460 + e / 36_524 - e / 146_096) / 365;
    let d = e - (365 * y + y / 4 - y / 100);
    let m = (5 * d + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    (y + z.div_euclid(146_097) * 400 + (month < 3) as i64, month as u32, (d - (153 * m + 2) / 5 + 1) as u32)
}
fn say(code: u32) -> &'static str {
    match code {
        0 => "Clear", 1 => "Mostly clear", 2 => "Partly cloudy", 3 => "Cloudy", 45 | 48 => "Fog",
        51 => "Light drizzle", 53 => "Drizzle", 55 => "Heavy drizzle", 56 | 57 => "Freezing drizzle",
        61 => "Light rain", 63 => "Rain", 65 => "Heavy rain", 66 | 67 => "Freezing rain",
        71 => "Light snow", 73 => "Snow", 75 => "Heavy snow", 77 => "Snow grains",
        80 | 81 => "Showers", 82 => "Heavy showers", 85 | 86 => "Snow showers", 95.. => "Thunderstorm", _ => "–",
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Clear, Partly, Cloudy, Fog, Drizzle, Rain, Snow, Thunder }
fn kind(code: u32) -> Kind {
    match code {
        0 => Kind::Clear, 1 | 2 => Kind::Partly, 45 | 48 => Kind::Fog, 51..=57 => Kind::Drizzle, 61..=67 | 80..=82 => Kind::Rain,
        71..=77 | 85 | 86 => Kind::Snow, 95.. => Kind::Thunder, _ => Kind::Cloudy,
    }
}
/// The colour of the sky now, from the top down.
pub fn colors(code: u32, day: bool) -> (Color, Color) {
    let (a, b) = match kind(code) {
        _ if !day => (0x3f4996, 0x1b1f52),
        Kind::Clear => (0x5cb0ff, 0x2a6fe0),
        Kind::Partly => (0x7ab9f6, 0x3d7fd8),
        Kind::Cloudy => (0x8a9bb3, 0x5a6b86),
        Kind::Fog => (0xa3adbc, 0x707b8f),
        Kind::Snow => (0xa9c6e6, 0x6d8fbb),
        Kind::Thunder => (0x6a5e95, 0x322a5c),
        Kind::Drizzle | Kind::Rain => (0x6a7f9d, 0x3b4d69),
    };
    (rgb(a), rgb(b))
}
/// What falls from the sky.
#[derive(Clone, Copy, PartialEq)]
enum Falls { Nothing, Rain, Snow, Storm }
fn falls(code: u32) -> Falls {
    match kind(code) { Kind::Drizzle | Kind::Rain => Falls::Rain, Kind::Snow => Falls::Snow, Kind::Thunder => Falls::Storm, _ => Falls::Nothing }
}
impl Sky {
    fn next(&self, now: i64) -> impl Iterator<Item = &Hour> {
        self.hours.iter().filter(move |h| h.at + 60 > now)
    }
    /// What comes next: "Rain at 4 PM", "Dry at 18:00", "Dry all day".
    pub fn change(&self, now: i64, h24: bool) -> String {
        let is = falls(self.code);
        let at = |h: &Hour| { let h = h.at.rem_euclid(1440) / 60; if h24 { format!("{h:02}:00") } else { format!("{} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }) } };
        let word = |f: Falls| match f { Falls::Nothing => "Dry", Falls::Rain => "Rain", Falls::Snow => "Snow", Falls::Storm => "Storm" };
        match self.next(now).skip(1).find(|h| falls(h.code) != is) {
            Some(h) => format!("{} at {}", word(falls(h.code)), at(h)),
            None => format!("{} all day", word(is)),
        }
    }
    /// The coming days: the weather's code, the day, and how warm and cold.
    pub fn ahead(&self) -> Vec<(u32, String, String, String)> {
        self.days.iter().enumerate().map(|(i, d)| {
            let day = (d.at / 1440 + 4).rem_euclid(7) as usize; // (1970 began on a Thursday)
            (d.code, if i == 0 { "Today".into() } else { crate::extra::DAYS[day][..3].into() }, degrees(d.high), degrees(d.low))
        }).collect()
    }
    /// What to take along for the next twelve hours, and why.
    pub fn take(&self, now: i64, h24: bool) -> (Icon, &'static str, String) {
        let soon = || self.next(now).take(12);
        let cold = if self.f { 50.0 } else { 10.0 };
        if falls(self.code) == Falls::Rain || falls(self.code) == Falls::Storm || soon().any(|h| matches!(falls(h.code), Falls::Rain | Falls::Storm)) {
            (Icon::Umbrella, "Umbrella", self.change(now, h24))
        } else if falls(self.code) == Falls::Snow || self.feels < cold || soon().any(|h| falls(h.code) == Falls::Snow) {
            (Icon::Coat, "Warm coat", format!("Feels like {}", degrees(self.feels)))
        } else {
            (Icon::Check, "Nothing", self.change(now, h24))
        }
    }
    /// Twelve hours from cool to warm (0 to 20), and which of them is now.
    pub fn warmth(&self, now: i64) -> (Vec<u8>, usize) {
        let l: Vec<f32> = self.past.iter().copied().chain(self.next(now).map(|h| h.temp)).take(12).collect();
        let (low, high) = l.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        (l.iter().map(|v| if high - low < 0.5 { 10 } else { ((v - low) / (high - low) * 20.0).round() as u8 }).collect(), self.past.len())
    }
}
/// 19°, Partly cloudy, the place.
pub fn words(s: &Sky) -> (String, &'static str, &str) {
    (degrees(s.temp), say(s.code), &s.place)
}
fn degrees(t: f32) -> String {
    format!("{}°", t.round() as i32) // (no "-0")
}

/// How a picture is coloured: glossy on the tile, white on the blue card, or in colours of its own.
#[derive(Clone, Copy, PartialEq)]
pub enum Ink { Glossy, White, Own }
/// A little picture of this weather, in a square at (x, y).
pub fn icon(p: &Painter, code: u32, day: bool, (x, y, size): (f32, f32, f32), ink: Ink) {
    const CLOUD: &str = "M25.2 11c3.62 0 6.79 1.92 8.55 4.8l.25-.01c4.2 0 7.6 3.4 7.6 7.6l-.04.77A6 6 0 0 1 38 35H10a6 6 0 0 1-2.8-11.31A6.8 6.8 0 0 1 14 17c.67 0 1.31.1 1.92.28A10.2 10.2 0 0 1 25.2 11z";
    const HIGH: &str = "M25.14 6c3.44 0 6.45 1.83 8.12 4.57l.24-.01c3.99 0 7.22 3.23 7.22 7.22l-.04.73a5.7 5.7 0 0 1-3.38 10.29H10.7a5.7 5.7 0 0 1-2.66-10.74 6.46 6.46 0 0 1 8.28-6.1A9.7 9.7 0 0 1 25.14 6z";
    const SMALL: &str = "M21.02 18c3.08 0 5.77 1.64 7.26 4.09l.22-.01c3.57 0 6.46 2.89 6.46 6.46l-.03.66A5.1 5.1 0 0 1 31.9 38.4H8.1a5.1 5.1 0 0 1-2.38-9.61 5.78 5.78 0 0 1 7.41-5.45A8.6 8.6 0 0 1 21.02 18z";
    const RAYS: &str = "M38.96 24h4.4M34.58 34.58l3.11 3.11M24 38.96v4.4M13.42 34.58l-3.11 3.11M9.04 24h-4.4M13.42 13.42l-3.11-3.11M24 9.04v-4.4M34.58 13.42l3.11-3.11";
    const FEW_RAYS: &str = "M41.56 17h3.4M38.17 25.17l2.41 2.41M30 28.56v3.4M21.83 25.17l-2.41 2.41M18.44 17h-3.4M21.83 8.83l-2.41-2.41M30 5.44v-3.4M38.17 8.83l2.41-2.41";
    const MOON: &str = "M27 7.5a16.5 16.5 0 1 0 14.2 24.9A13.5 13.5 0 0 1 27 7.5z";
    let u = size / 48.0;
    // (moved and made smaller on the 48 grid first)
    let shape = |d: &str, (dx, dy, k): (f32, f32, f32), (top, low): (f32, f32), (a, b): (u32, u32)| {
        let l: Vec<_> = lines(d)[0].iter().map(|q| (x + (dx + q.0 * k) * u, y + (dy + q.1 * k) * u)).collect();
        p.shape(&l, (y + top * u, y + low * u), &[(0.0, rgb(a)), (1.0, rgb(b))]);
    };
    let stroke = |d: &str, width: f32, col: Color| lines(d).iter().for_each(|l| p.line(&l.iter().map(|q| (x + q.0 * u, y + q.1 * u)).collect::<Vec<_>>(), width * u, col));
    let still = (0.0, 0.0, 1.0);
    let cloud = match ink { Ink::Glossy => (0xffffff, 0xd5deec), Ink::White => (0xffffff, 0xd3ddff), Ink::Own => (0xcbd2ff, 0x7380f0) };
    let drops = rgb(match ink { Ink::Glossy => 0xcfe6ff, Ink::White => 0xffffff, Ink::Own => 0x6f7cf2 });
    let soft = |own: u32| if ink == Ink::Own { rgb(own) } else { Color::WHITE };
    let sun = |cx: f32, cy: f32, r: f32, rays: &str, width: f32| {
        let (a, b) = if ink == Ink::Glossy { (0xffe36e, 0xffa31a) } else { (0xffc8a2, 0xff8db0) };
        if ink == Ink::Glossy {
            p.circle(x + cx * u, y + cy * u, (r + 3.0) * u, rgb(0xffd54a).alpha(0.22));
        } else {
            stroke(rays, width, rgb(0xffa0b9));
        }
        p.fill_gradient(rect(x + (cx - r) * u, y + (cy - r) * u, 2.0 * r * u, 2.0 * r * u), r * u, &[(0.0, rgb(a)), (1.0, rgb(b))], false);
    };
    let moon = (0xfff3d6, 0xffc9a8);
    match kind(code) {
        Kind::Clear if day => sun(24.0, 24.0, 11.0, RAYS, 1.98),
        Kind::Clear => shape(MOON, still, (7.0, 41.0), moon),
        Kind::Partly => {
            if day { sun(30.0, 17.0, 8.5, FEW_RAYS, 1.53) } else { shape(MOON, (16.0, -1.0, 0.62), (4.0, 26.0), moon) }
            shape(SMALL, still, (18.0, 38.4), cloud);
        }
        Kind::Cloudy => shape(CLOUD, still, (11.0, 35.0), cloud),
        other => {
            shape(HIGH, still, (6.0, 28.8), cloud);
            match other {
                Kind::Fog => stroke("M9 35h30M14 41h20", 2.6, soft(0x9aa3f5)),
                Kind::Drizzle => stroke("M18.5 34l-2.28 6.08M27 34l-2.28 6.08", 2.66, drops),
                Kind::Rain => stroke("M14.5 34l-2.28 6.08M22.86 34l-2.28 6.08M31.22 34l-2.28 6.08", 2.66, drops),
                Kind::Snow => [(14.0, 36.0), (24.0, 40.0), (34.0, 36.0)].iter().for_each(|(a, b)| p.circle(x + a * u, y + b * u, 2.6 * u, soft(0xa9b4ff))),
                _ => shape("M26 26l-7 11h5l-3 9 9-13h-5l3-7z", still, (26.0, 46.0), (0xffb6c9, 0xff7fa6)),
            }
        }
    }
}

fn clock(at: i64, h24: bool) -> String {
    let (h, m) = (at.rem_euclid(1440) / 60, at.rem_euclid(60));
    if h24 { format!("{h:02}:{m:02}") } else { format!("{}:{m:02}{}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" }) }
}
fn hour(at: i64, h24: bool) -> String {
    let h = at.rem_euclid(1440) / 60;
    if h24 { format!("{h:02}") } else { format!("{}{}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" }) }
}
/// The sun on its way from rise to set, or the moon until the sun is back: whether it is day, how far along, and when what comes next.
pub fn way(s: &Sky, now: i64) -> (bool, f32, String, i64) {
    let d = &s.days[0];
    let (day, from, to) = if now < d.rise { (false, d.set - 1440, d.rise) } else if now <= d.set { (true, d.rise, d.set) } else { (false, d.set, s.days.get(1).map_or(d.rise + 1440, |d| d.rise)) };
    ((day), ((now - from) as f32 / (to - from).max(1) as f32).clamp(0.0, 1.0), if day { "Sunset" } else { "Sunrise" }.into(), to)
}
fn until(m: i64) -> String {
    let m = m.max(0);
    if m >= 60 { format!("in {} h {} min", m / 60, m % 60) } else { format!("in {m} min") }
}
fn ago(t: Instant) -> String {
    match t.elapsed().as_secs() / 60 { 0 => "just now".into(), m @ 1..=59 => format!("{m} min ago"), m => format!("{} h ago", m / 60) }
}

fn card(ui: &mut Ui, r: Rect) {
    ui.p.fill(r, 12.0, ui.t.module);
    ui.bead(r, 12.0);
}
pub fn paint(ui: &mut Ui, w: &Weather, h24: bool) {
    let t = ui.t;
    let Some(s) = &w.sky else {
        if !w.failed {
            return ui.text("Loading weather…", ui.p.area(), SM, REGULAR, t.fg2, Align::Center);
        }
        ui.p.circle(280.0, 84.0, 23.0, t.module_hover);
        ui.icon(Icon::Offline, 280.0, 84.0, 22.0, 2.0, t.fg2);
        ui.text("Can't reach the weather service", rect(16.0, 128.0, 528.0, 0.0), MD, BOLD, t.fg, Align::Center);
        ui.text("Check the internet connection, then try again.", rect(16.0, 150.0, 528.0, 0.0), SM, REGULAR, t.fg2, Align::Center);
        return ui.action(AGAIN, rect(215.0, 178.0, 130.0, 34.0), Icon::Globe, if w.busy { "Trying…" } else { "Try again" });
    };
    let now = (win::now_ms() / 60_000) as i64 + s.offset;
    blue(ui, s, now, h24);

    // the next hours, every second one
    let r = rect(288.0, 8.0, 264.0, 106.0);
    card(ui, r);
    let wide = (r.w - 12.0 - 8.0) / 5.0;
    let first = s.hours.iter().position(|h| h.at + 60 > now).unwrap_or(0);
    for (i, h) in s.hours.iter().skip(first).step_by(2).take(5).enumerate() {
        let c = rect(r.x + 6.0 + i as f32 * (wide + 2.0), r.y + 5.0, wide, r.h - 10.0);
        if i == 0 {
            ui.p.fill(c, 8.0, t.module_hover);
            ui.bead(c, 8.0);
        }
        let at = |y: f32| rect(c.x, c.y + y, c.w, 0.0);
        ui.text(&if i == 0 { "Now".into() } else { hour(h.at, h24) }, at(14.0), XS, MEDIUM, if i == 0 { t.fg } else { t.fg2 }, Align::Center);
        icon(ui.p, h.code, h.day, (c.cx() - 12.0, c.y + 25.0, 24.0), Ink::Own);
        ui.text(&degrees(h.temp), at(63.0), 14.0, SEMIBOLD, t.fg, Align::Center);
        if h.rain >= 20 {
            ui.text(&format!("{}%", h.rain), at(82.0), XS, SEMIBOLD, if i == 0 { t.fg } else { t.accent }, Align::Center);
        }
    }

    let r = rect(288.0, 122.0, 264.0, 150.0);
    card(ui, r);
    for (i, d) in s.days.iter().take(4).enumerate() {
        const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"]; // (1970 began on a Thursday)
        let y = r.y + 17.0 + i as f32 * 31.0;
        ui.text(if i == 0 { "Today" } else { DAYS[(d.at / 1440).rem_euclid(7) as usize] }, rect(r.x + 14.0, y, 60.0, 0.0), 13.0, MEDIUM, t.fg, Align::Left);
        icon(ui.p, d.code, true, (r.x + 74.0, y - 12.0, 24.0), Ink::Own);
        ui.text(&degrees(d.high), rect(r.right() - 94.0, y, 44.0, 0.0), 13.0, SEMIBOLD, t.fg, Align::Right);
        ui.text(&degrees(d.low), rect(r.right() - 50.0, y, 36.0, 0.0), 13.0, REGULAR, t.fg2, Align::Right);
        if i > 0 {
            ui.line(r.x + 14.0, y - 15.5, r.w - 28.0);
        }
    }
    let y = r.bottom() - 12.0;
    if let Some(at) = w.at.filter(|_| w.failed) {
        ui.link(AGAIN, r.right() - 6.0, y - 1.0, if w.busy { "Trying…" } else { "Try again" }, None);
        ui.text(&format!("Updated {} · offline", ago(at)), rect(r.x + 14.0, y, 170.0, 0.0), XS, REGULAR, t.fg2, Align::Left);
    } else {
        ui.text("Weather data by Open-Meteo.com", rect(r.x + 14.0, y, r.w - 28.0, 0.0), XS, REGULAR, t.fg2, Align::Right);
    }
}
/// The blue card: how it is now, and the sun's path as a dial, with a tick for every part of the light.
fn blue(ui: &mut Ui, s: &Sky, now: i64, h24: bool) {
    let r = rect(8.0, 8.0, 272.0, 264.0);
    let (top, low) = match (ui.t.black, s.day) {
        (true, _) => (rgb(0x145ad2).alpha(0.86), rgb(0x1e64dc).alpha(0.76)),
        (_, true) => (rgb(0x5aaaff).alpha(0.3), rgb(0x3c78e6).alpha(0.1)),
        _ => (rgb(0x7882eb).alpha(0.3), rgb(0x4646aa).alpha(0.12)),
    };
    ui.p.fill_gradient(r, 12.0, &[(0.0, top), (1.0, low)], false);
    ui.bead(r, 12.0);
    let (day, along, next, at) = way(s, now);
    let white = |a: f32| Color::WHITE.alpha(a);

    // (drawn on a card of 344 × 338)
    let u = r.h / 338.0;
    let on = |deg: f32, far: f32| { let (s, c) = deg.to_radians().sin_cos(); (r.cx() + far * s * u, r.y + (442.0 - far * c) * u) };
    let (cx, cy) = on(0.0, 0.0);
    ui.p.clip(r.inset(1.0, 1.0));
    let dome = rect(cx - 300.0 * u, cy - 300.0 * u, 600.0 * u, 600.0 * u);
    ui.p.fill_gradient(dome, 300.0 * u, &[(0.0, white(0.2)), (0.25, white(0.09)), (1.0, white(0.04))], false);
    ui.p.arc(cx, cy, 300.0 * u, 1.0, -0.25, 0.25, white(0.35));
    ui.p.arc(cx, cy, 270.0 * u, 44.0 * u, -0.25, 0.25, white(0.1));
    let sun = -40.0 + along * 80.0;
    for i in 0..15 {
        let a = -40.0 + i as f32 * 80.0 / 14.0;
        ui.p.line(&[on(a, 255.0), on(a, 285.0)], 1.6, white(if a < sun { 0.65 } else { 0.3 }));
    }
    let ((x, y), size) = (on(sun, 270.0), if day { 13.5 } else { 11.0 });
    for (more, a) in [(9.0, 0.07), (6.0, 0.1), (3.0, 0.16)] {
        ui.p.circle(x, y, size + more, white(a));
    }
    ui.p.fill_gradient(rect(x - size, y - size, 2.0 * size, 2.0 * size), size, &[(0.0, Color::WHITE), (0.5, rgb(if day { 0xf2f7ff } else { 0xeef1ff })), (1.0, rgb(if day { 0xbfd0ff } else { 0xa9b6e8 }))], false);
    ui.p.unclip();

    let big = s.temp.round() as i32;
    ui.text(&big.to_string(), rect(r.x + 16.0, r.y + 42.0, 160.0, 0.0), 56.0, 300, Color::WHITE, Align::Left);
    let wide = ui.p.measure(&big.to_string(), 56.0, 300);
    ui.text(if s.f { "°F" } else { "°C" }, rect(r.x + 19.0 + wide, r.y + 29.0, 40.0, 0.0), 18.0, MEDIUM, Color::WHITE, Align::Left);
    let b = rect(r.right() - 46.0, r.y + 14.0, 34.0, 34.0);
    ui.p.fill(b, 17.0, white(0.18));
    ui.p.stroke(b, 17.0, 1.0, white(0.35));
    icon(ui.p, s.code, s.day, (b.x + 5.0, b.y + 5.0, 24.0), Ink::White);
    let place: Vec<&str> = [s.place.as_str(), say(s.code)].into_iter().filter(|p| !p.is_empty()).collect();
    ui.text(&format!("{} · {}", place.join(" · "), clock(now, h24)), rect(r.x + 18.0, r.y + 84.0, r.w - 36.0, 0.0), 13.0, MEDIUM, Color::WHITE, Align::Left);

    let line = format!("{next} {} · {}", clock(at, h24), until(at - now));
    let w = ui.p.measure(&line, 12.0, MEDIUM) + 36.0;
    let pill = rect(r.cx() - w / 2.0, r.y + 180.0, w, 26.0);
    ui.p.fill(pill, 13.0, white(0.16));
    ui.p.stroke(pill, 13.0, 1.0, white(0.28));
    let (a, b) = if day { (0xffc8a2, 0xff8db0) } else { (0xfff3d6, 0xc9d2ff) };
    ui.p.fill_gradient(rect(pill.x + 10.0, pill.cy() - 4.0, 8.0, 8.0), 4.0, &[(0.0, rgb(a)), (1.0, rgb(b))], false);
    ui.text(&line, rect(pill.x + 24.0, pill.y, w, pill.h), 12.0, MEDIUM, Color::WHITE, Align::Left);
    for (i, (v, name)) in [(degrees(s.days[0].high), "High"), (format!("{}%", s.humid), "Humidity"), (degrees(s.feels), "Feels like"), (degrees(s.days[0].low), "Low")].iter().enumerate() {
        let c = rect(r.x + 10.0 + i as f32 * 63.0, r.bottom() - 37.0, 63.0, 0.0);
        ui.text(v, c, 14.0, SEMIBOLD, Color::WHITE, Align::Center);
        ui.text(name, c.offset(0.0, 17.0), XS, MEDIUM, white(0.94), Align::Center);
    }
}

/// The tile: a piece of that sky. (Text on it is white on every wallpaper.)
pub fn coat(p: &Painter, r: Rect, radius: f32, t: &Tone, code: u32, day: bool) {
    let (a, b) = colors(code, day);
    let (k, l) = if t.black { (1.0, 1.0) } else { (0.55, 0.4) };
    p.fill_gradient(r, radius, &[(0.0, a.alpha(k)), (1.0, b.alpha(l))], false);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times() {
        assert_eq!([minutes("1970-01-01"), minutes("2000-02-29T00:01"), minutes("2026-12-26T17:03"), minutes("soon")], [Some(0), Some(11_016 * 1440 + 1), Some(20_813 * 1440 + 1023), None]);
        assert_eq!([clock(1023, false), clock(5, false), clock(1023, true), hour(720, false), hour(60, true)], ["5:03pm", "12:05am", "17:03", "12pm", "01"]);
        assert_eq!([until(125), until(9), until(-3)], ["in 2 h 5 min", "in 9 min", "in 0 min"]);
        assert_eq!([degrees(-0.3), degrees(19.5), degrees(-4.6)], ["0°", "20°", "-5°"]);
    }
    #[test]
    fn an_answer() {
        let v: Value = serde_json::from_str(r#"{"utc_offset_seconds":3600,"current":{"temperature_2m":18.6,"apparent_temperature":17,"relative_humidity_2m":60,"weather_code":2,"is_day":1},
            "hourly":{"time":["2026-12-26T12:00","2026-12-26T13:00"],"temperature_2m":[18,null],"weather_code":[2,3],"precipitation_probability":[null,20],"is_day":[1,1]},
            "daily":{"time":["2026-12-26"],"weather_code":[61],"temperature_2m_max":[20.1],"temperature_2m_min":[9],"sunrise":["2026-12-26T07:00"],"sunset":["2026-12-26T17:00"]}}"#).unwrap();
        let s = read(&v, "Town".into(), false).unwrap();
        assert_eq!((words(&s), s.hours.len(), s.offset), (("19°".into(), "Partly cloudy", "Town"), 1, 60)); // (an hour with a hole in it ends the list)
        let at = |h: &str| { let (d, k, n, t) = way(&s, minutes(h).unwrap()); (d, (k * 100.0).round(), n, clock(t, true)) };
        assert_eq!(at("2026-12-26T12:00"), (true, 50.0, "Sunset".into(), "17:00".into()));
        assert_eq!(at("2026-12-26T00:00"), (false, 50.0, "Sunrise".into(), "07:00".into()));
        assert_eq!(at("2026-12-26T23:59"), (false, 50.0, "Sunrise".into(), "07:00".into()));
        assert!(read(&serde_json::json!({ "error": true }), String::new(), false).is_none());
    }
}
