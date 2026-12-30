//! The smaller widgets: everything of Windows' own taskbar and of the first Nimbus that needs no drawing of its own. One
//! table says what they are called and how they can look; what they show is made of the parts in looks.rs.
use crate::hub::{self, Do, Hub, Thing};
use crate::kit::Icon;
use crate::looks::{self, half, hm, whole, Lead, New};
use crate::meters::{Meter, NEXT};
use crate::sense::{self, Now, CPU, GPU, RAM};
use crate::tiles::{self, Face};
use crate::win::{self, What, Widget};
use crate::{panels, sky, winkey};
use smooth_shapes::color::Color;
use std::sync::Mutex;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetSystemTime;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Extra {
    Start, Search, Tasks, Desktop, Bell, Language, Board, Shot, Quick, Wifi, Blue, Net, Dark, Dnd, Awake, Bright, Mic, Output, Mode, Power, Bin, Clip,
    Time, Date, World, Day, Watch, Forecast, Air, Sums, Pick, Cpu, Ram, Gpu, Heat, Disk, Up, Styles,
}
use Extra::*;
type Looks = &'static [&'static str];
const PLAIN: Looks = &["Icon", "With name"];
const SWITCH: Looks = &["Icon", "In words", "Round button", "Switch"];
const METER: Looks = &["Ring", "Last minute", "Bar", "Number"];
/// As the settings call them (Nimbus's own names, so its docks still fit), as people do, and their looks.
pub const ALL: [(Extra, &str, &str, Icon, Looks); 38] = [
    (Start, "start", "Start", Icon::Grid, &["Blue logo", "White logo"]),
    (Search, "launcher", "Search", Icon::Search, &["Icon", "Search box", "With name"]),
    (Tasks, "task-view", "Task view", Icon::Windows, PLAIN),
    (Desktop, "show-desktop", "Show desktop", Icon::Monitor, &["Icon", "Thin edge", "With name"]),
    (Bell, "notifications", "Notifications", Icon::Bell, PLAIN),
    (Language, "language", "Language", Icon::Language, &["Short", "With name"]),
    (Board, "windows-widgets", "Windows widgets", Icon::Board, PLAIN),
    (Shot, "screenshot", "Screenshot", Icon::Camera, PLAIN),
    (Quick, "quick-toggles", "Quick toggles", Icon::Sliders, &["Buttons", "Icon", "With name"]),
    (Wifi, "wifi", "Wi-Fi", Icon::Wifi, &["Icon", "In words", "Round button", "Signal"]),
    (Blue, "device-batteries", "Bluetooth", Icon::Bluetooth, SWITCH),
    (Net, "network", "Network speed", Icon::Activity, &["Down and up", "Download", "Last minute"]),
    (Dark, "dark-mode", "Dark mode", Icon::Moon, SWITCH),
    (Dnd, "dnd", "Do not disturb", Icon::NoBell, SWITCH),
    (Awake, "keep-awake", "Keep awake", Icon::Coffee, SWITCH),
    (Bright, "brightness", "Brightness", Icon::Sun, &["Icon", "Dial", "Slider", "In words", "Sun rays", "Capsule", "Minus and plus", "Big number", "Moon to sun"]),
    (Mic, "microphone", "Microphone", Icon::Mic, SWITCH),
    (Output, "audio-output", "Audio output", Icon::Headphones, PLAIN),
    (Mode, "operating-mode", "Operating mode", Icon::Gauge, &["Icon", "In words", "Buttons", "Three dots", "Slide switch", "Speedometer", "Rising bars", "Coloured pill", "Knob"]),
    (Power, "power", "Power", Icon::Power, &["Icon", "With name", "Lock and sleep", "Red button", "Time since start", "Four buttons", "Shut down", "Rocker switch"]),
    (Bin, "recycle-bin", "Recycle Bin", Icon::Trash, &["Icon", "How full"]),
    (Clip, "clipboard", "Clipboard", Icon::Paste, &["Icon", "How many", "Last copied"]),
    (Time, "time", "Time", Icon::Clock, &["Standard", "Light", "Capsule", "With seconds"]),
    (Date, "date", "Date", Icon::Calendar, &["Page", "Big number", "Week"]),
    (World, "world-clocks", "World clocks", Icon::Globe, &["Two cities", "Three cities", "One city"]),
    (Day, "progress", "Day progress", Icon::Hourglass, &["Today", "This week", "This month", "This year", "Dots"]),
    (Watch, "stopwatch", "Stopwatch", Icon::Timer, &["Buttons", "Time only"]),
    (Forecast, "weather-forecast", "Forecast", Icon::Umbrella, &["Three days", "Five days", "Tomorrow"]),
    (Air, "air-quality", "Air quality", Icon::Leaf, &["In words", "Dial"]),
    (Sums, "calculator", "Calculator", Icon::Sums, PLAIN),
    (Pick, "color-picker", "Colour picker", Icon::Pipette, &["Icon", "With name", "Last colour"]),
    (Cpu, "cpu", "CPU", Icon::Cpu, METER),
    (Ram, "ram", "Memory", Icon::Memory, METER),
    (Gpu, "gpu", "Graphics", Icon::Monitor, METER),
    (Heat, "temperature", "Temperature", Icon::Heat, &["Number", "Dial", "With load"]),
    (Disk, "storage", "Storage", Icon::Drive, &["Ring", "Free space", "Bar"]),
    (Up, "uptime", "Uptime", Icon::Power, &["In words", "Icon"]),
    (Styles, "profiles", "Dock styles", Icon::Layers, PLAIN),
];
impl Extra {
    fn row(self) -> &'static (Extra, &'static str, &'static str, Icon, Looks) {
        ALL.iter().find(|a| a.0 == self).unwrap_or(&ALL[0])
    }
    pub fn title(self) -> (&'static str, Icon) {
        (self.row().2, self.row().3)
    }
    pub fn looks(self) -> Looks {
        self.row().4
    }
    pub fn named(kind: &str) -> Option<Extra> {
        ALL.iter().find(|a| a.1 == kind).map(|a| a.0)
    }
    /// The whole dock sees this one's readings through sense.rs.
    pub fn is_load(self) -> bool {
        matches!(self, Cpu | Ram | Gpu | Heat | Up)
    }
}

/// "0:05", "1:02:09"; with tenths "0:05.3".
pub fn lap(ms: u64, tenths: bool) -> String {
    let s = ms / 1000;
    let t = if tenths { format!(".{}", ms / 100 % 10) } else { String::new() };
    if s < 3600 { format!("{}:{:02}{t}", s / 60, s % 60) } else { format!("{}:{:02}:{:02}{t}", s / 3600, s / 60 % 60, s % 60) }
}
/// The stopwatch: since when it runs (0: it doesn't), what it had before, and its laps, the newest first.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Run {
    pub start: u64,
    pub had: u64,
    pub laps: Vec<u64>,
}
// shortcut: one stopwatch and one row of picked colours for the whole dock, when someone wants two
static RUN: Mutex<Option<Run>> = Mutex::new(None);
static PICKED: Mutex<Vec<Color>> = Mutex::new(Vec::new());
impl Run {
    pub fn now() -> Run {
        RUN.lock().ok().and_then(|r| r.clone()).unwrap_or_default()
    }
    pub fn ms(&self) -> u64 {
        self.had + if self.start > 0 { win::now_ms().saturating_sub(self.start) } else { 0 }
    }
    /// 0 starts or stops it, 1 sets it back, 2 is a lap.
    pub fn act(what: usize) {
        let mut r = Run::now();
        let ms = r.ms();
        match what {
            0 if r.start > 0 => (r.had, r.start) = (ms, 0),
            0 => r.start = win::now_ms(),
            1 => r = Run::default(),
            _ if r.start > 0 => { r.laps.insert(0, ms); r.laps.truncate(50); }
            _ => {}
        }
        if let Ok(mut s) = RUN.lock() {
            *s = Some(r.clone());
        }
        keep(Watch, "sw", serde_json::json!({ "start": r.start, "acc": r.had, "laps": r.laps }));
    }
}
thread_local!(static DRIVE: std::cell::Cell<char> = const { std::cell::Cell::new('C') });
/// The drive on the tile, or the first when that one is gone.
pub fn drive(h: &Hub) -> Option<&hub::Disk> {
    h.disks.iter().find(|d| d.letter == DRIVE.get()).or(h.disks.first())
}
pub fn picked() -> Vec<Color> {
    PICKED.lock().map(|p| p.clone()).unwrap_or_default()
}
pub fn pick(c: Color) {
    let l = PICKED.lock().map(|mut p| { p.retain(|o| o.hex() != c.hex()); p.insert(0, c); p.truncate(12); p.clone() }).unwrap_or_default();
    keep(Pick, "colors", l.iter().map(|c| c.hex()).collect());
}
/// Kept with the first widget of its kind.
fn keep(k: Extra, key: &str, v: serde_json::Value) {
    if let Some(w) = win::settings().widgets.iter().find(|w| w.what == What::Extra(k)) {
        if let Err(e) = win::keep(w, &[(key, v)]) {
            eprintln!("keep: {e}");
        }
    }
}
/// What was kept, read when the dock starts or its settings changed.
pub fn remember(l: &[Widget]) {
    // shortcut: one drive for every Storage tile, when someone wants two
    DRIVE.set(l.iter().find(|w| w.what == What::Extra(Disk)).map_or('C', |w| w.drive));
    let of = |k| l.iter().find(|w| w.what == What::Extra(k)).map(win::kept);
    if let (Some(v), Ok(mut r)) = (of(Watch), RUN.lock()) {
        let (v, n) = (&v["sw"], |v: &serde_json::Value| v.as_f64().unwrap_or(0.0).max(0.0) as u64);
        *r = Some(Run { start: n(&v["start"]), had: n(&v["acc"]), laps: v["laps"].as_array().into_iter().flatten().map(n).collect() });
    }
    if let (Some(v), Ok(mut p)) = (of(Pick), PICKED.lock()) {
        *p = v["colors"].as_array().into_iter().flatten().filter_map(|c| Color::parse(c.as_str()?)).collect();
    }
}

// ---- what was copied: in memory only, and only while the widget is told to ----
static CLIPS: Mutex<(u32, Vec<(String, u64)>)> = Mutex::new((0, Vec::new()));
pub fn clips() -> Vec<(String, u64)> {
    CLIPS.lock().map(|c| c.1.clone()).unwrap_or_default()
}
/// Looks whether something new was copied; `on`: whether it is kept.
pub fn copied(on: bool) {
    let Ok(mut c) = CLIPS.lock() else { return };
    if !on {
        return *c = (0, vec![]);
    }
    let seq = win::copy_number();
    if seq == c.0 {
        return;
    }
    let first = c.0 == 0;
    c.0 = seq;
    if crate::test("nofocus").is_some() {
        // (a test doesn't look at the user's)
        if first {
            c.1 = [("https://landing.example/look", 2), ("Milk, bread, and two lemons", 14), ("1 240.50", 75), ("A longer piece of text that somebody copied from a page and that doesn't fit in one line", 200)].map(|(s, m)| (s.into(), win::now_ms() - m * 60_000)).into();
        }
        return;
    }
    let s = win::copied_for_keeps();
    if s.trim().is_empty() || s.len() > 20_000 {
        return;
    }
    c.1.retain(|o| o.0 != s);
    c.1.insert(0, (s, win::now_ms()));
    c.1.truncate(25);
}
pub fn forget() {
    if let Ok(mut c) = CLIPS.lock() {
        c.1.clear();
    }
}

fn wifi_icon(h: &Hub) -> (Icon, bool) {
    match &h.wifi {
        Some(Some(w)) if !w.on => (Icon::Offline, true),
        Some(Some(w)) => (Icon::Wifi, w.name.is_none()),
        Some(None) => (Icon::Offline, true),
        None => (Icon::Wifi, false),
    }
}
/// Its icon, whether what it stands for is on, and what there is to say: the thing itself, and its name.
fn state(k: Extra, now: &Now) -> (Icon, bool, String, String) {
    let (h, (name, icon)) = (&now.hub, k.title());
    let flag = |on: bool, yes: &str, no: &str, icon| (icon, on, if on { yes } else { no }.to_string(), name.to_string());
    match k {
        Wifi => {
            let (icon, dim) = wifi_icon(h);
            let (a, b) = match &h.wifi {
                Some(Some(w)) if !w.on => ("Off".into(), name.into()),
                Some(Some(w)) => w.name.clone().map_or(("Not connected".into(), name.into()), |n| (n, format!("{name} · {}%", w.signal))),
                Some(None) => ("No adapter".into(), name.into()),
                None => ("–".into(), name.into()),
            };
            (icon, !dim, a, b)
        }
        Blue => {
            let on = matches!(h.blue, Some(Some(true)));
            let l: Vec<_> = h.gadgets.iter().filter(|g| g.on).collect();
            let (a, b) = match (h.blue, &l[..]) {
                (Some(None), _) => ("No adapter".into(), name.into()),
                (Some(Some(false)), _) => ("Off".into(), name.into()),
                (_, [g]) => (g.name.clone(), g.charge.map_or("connected".into(), |c| format!("{c}% left"))),
                (_, []) => (if on { "On" } else { "–" }.into(), name.into()),
                (_, l) => (format!("{} connected", l.len()), l.iter().filter_map(|g| g.charge).min().map_or(name.into(), |c| format!("lowest {c}%"))),
            };
            (if on || h.blue.is_none() { Icon::Bluetooth } else { Icon::NoBluetooth }, on, a, b)
        }
        Dark => flag(h.dark, "Dark", "Light", if h.dark { Icon::Moon } else { Icon::Sun }),
        Dnd => flag(h.quiet, "Quiet", "Allowed", if h.quiet { Icon::NoBell } else { Icon::Bell }),
        Awake => flag(h.awake, "Awake", "Off", Icon::Coffee),
        Mic => match &h.mic {
            Some(Some(m)) => flag(!m.1, &format!("{}%", m.0), "Muted", if m.1 { Icon::NoMic } else { Icon::Mic }),
            Some(None) => flag(false, "", "None", Icon::NoMic),
            None => flag(true, "–", "", Icon::Mic),
        },
        Bright => match h.bright {
            Some(Some(v)) => flag(true, &format!("{v}%"), "", icon),
            Some(None) => flag(false, "", "n/a", icon),
            None => flag(true, "–", "", icon),
        },
        Mode => match &h.mode {
            Some(Some(m)) => {
                let i = m.on as usize;
                let words = if m.asus { ["Silent", "Performance", "Turbo"] } else { ["Efficiency", "Balanced", "Performance"] };
                ([Icon::Leaf, Icon::Gauge, Icon::Turbo].get(i).copied().unwrap_or(icon), true, words.get(i).unwrap_or(&"Own").to_string(), name.into())
            }
            Some(None) => flag(false, "", "n/a", icon),
            None => flag(true, "–", "", icon),
        },
        Bin => match h.bin {
            Some((0, _)) => flag(false, "", "Empty", icon),
            Some((n, size)) => (icon, true, format!("{n} {}", if n == 1 { "item" } else { "items" }), panels::bytes(size, 1)),
            None => flag(true, "–", "", icon),
        },
        Output => match &now.sound {
            Some(Some(s)) => { let (a, b) = tiles::device(&s.device); (ears(&s.device), true, a.into(), if b.is_empty() { name } else { b }.into()) }
            _ => flag(false, "", "No output", icon),
        },
        Language => { let (a, b, c) = h.tongue.clone().unwrap_or(("–".into(), String::new(), String::new())); (icon, true, a, if c.is_empty() { b } else { c }) }
        Clip => { let n = clips().len(); (icon, true, if n == 0 { "Nothing yet".into() } else { format!("{n} copied") }, name.into()) }
        Heat => now.heat.map_or(flag(false, "", "–", icon), |c| flag(true, &format!("{c}°C"), "", icon)),
        Disk => drive(h).map_or(flag(true, "–", "", icon), |d| (icon, true, panels::bytes(d.free, 0), format!("free on {}:", d.letter))),
        Up => (icon, true, tiles::span(sense::up() / 60 * 60), "since it started".into()),
        Net => h.flow.map_or(flag(true, "–", "", icon), |f| (icon, true, format!("↓ {}", rate(f.0)), format!("↑ {}", rate(f.1)))),
        Air => now.weather.sky.as_ref().and_then(|s| s.air.as_ref()).map_or(flag(true, "–", "", icon), |a| (icon, true, format!("{} · {}", a.index, a.word()), name.into())),
        Watch => (icon, true, lap(Run::now().ms(), false), name.into()),
        _ => (icon, true, name.into(), String::new()),
    }
}
/// For the Quick toggles: its icon, whether it is on, and how it is.
/// As short as it has to be under its icon.
pub fn brief(k: Extra, now: &Now) -> Option<String> {
    let h = &now.hub;
    Some(match k {
        Wifi => h.wifi.as_ref()?.as_ref().filter(|w| w.on && w.name.is_some()).map_or("Off".into(), |w| format!("{}%", w.signal)),
        Cpu | Ram | Gpu => now.last(match k { Cpu => CPU, Ram => RAM, _ => GPU }).map_or(String::new(), |v| format!("{}%", v.round())),
        Net => format!("\u{2193} {}", rate(h.flow?.0)),
        Bin => h.bin?.0.to_string(),
        Clip => clips().len().to_string(),
        _ => return None,
    })
}
pub fn sign(k: Extra, now: &Now) -> (Icon, bool, String) {
    let (icon, on, say, name) = state(k, now);
    let on = if k == Wifi { matches!(&now.hub.wifi, Some(Some(w)) if w.on) } else { on };
    (icon, on, if say.is_empty() { name } else { say })
}
fn ears(name: &str) -> Icon {
    let low = name.to_lowercase();
    if ["head", "buds", "airpods", "ear"].iter().any(|w| low.contains(w)) { Icon::Headphones } else { Icon::Speaker }
}
pub fn gadget_icon(t: Thing) -> Icon {
    match t { Thing::Ears => Icon::Headphones, Thing::Speaker => Icon::Speaker, Thing::Mouse => Icon::Now, Thing::Keys => Icon::Keyboard, Thing::Phone | Thing::Computer => Icon::Monitor, Thing::Other => Icon::Bluetooth }
}
/// "1.2 MB/s"
pub fn rate(b: u64) -> String {
    // (below a kilobyte it is only the PC keeping in touch)
    if b < 1024 { "0 KB/s".into() } else { panels::bytes(b, 1) + "/s" }
}
/// How far the day, week (from Monday), month and year are, of 100; and what is left.
pub fn along(t: &SYSTEMTIME) -> [(u8, String); 4] {
    let min = t.wHour as f64 * 60.0 + t.wMinute as f64;
    let (y, m) = (t.wYear as u32, t.wMonth.clamp(1, 12) as usize);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let part = |gone: f64, all: f64| ((gone + min / 1440.0) / all * 100.0) as u8;
    let left = |n: i32| match n { 0 => "the last day".to_string(), 1 => "1 day left".into(), n => format!("{n} days left") };
    let (week, day) = ((t.wDayOfWeek as i32 + 6) % 7, t.wDay as i32 - 1);
    let of_year = days[..m - 1].iter().sum::<i32>() + day;
    let (month, year) = (days[m - 1], days.iter().sum::<i32>());
    let rest = 1440 - min as u32;
    [(part(0.0, 1.0), format!("{} left", tiles::span(rest as u64 * 60))), (part(week as f64, 7.0), left(6 - week)), (part(day as f64, month as f64), left(month - 1 - day)), (part(of_year as f64, year as f64), left(year - 1 - of_year))]
}

pub const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub fn face(k: Extra, w: &Widget, now: &Now, h24: bool, t: &SYSTEMTIME) -> Face {
    let (icon, on, a, b) = state(k, now);
    let new = |n: New| Face::New(n, 0, false, None);
    let alone = |l: Lead| new(New::Pair(l, None, 0.0));
    let pair = |l: Lead, a: &str, b: &str| new(New::Pair(l, Some((a.into(), b.into())), 0.0));
    let words = |a: &str, b: &str| Face::Icon(icon, !on, Some((a.into(), b.into())));
    let name = k.title().0;
    let look = w.look;
    match (k, look) {
        (Start, _) => alone(Lead::Logo(look == 1)),
        (Search, 1) => new(New::Field("Search".into())),
        (Desktop, 1) => alone(Lead::Sliver),
        (Tasks | Bell | Board | Shot | Sums | Styles | Power | Pick, 1) | (Search | Desktop | Quick, 2) => words("", name),
        (Language, 0) => new(New::Big(a, String::new(), 650, false)),
        (Language, _) => new(New::Next(a, (b.split(" (").next().unwrap_or_default().into(), now.hub.tongue.as_ref().map_or("–".into(), |t| t.1.clone())))),
        (Quick, 0) => {
            let h = &now.hub;
            new(New::Keys(None, vec![(wifi_icon(h).0, matches!(&h.wifi, Some(Some(w)) if w.on)), (state(Blue, now).0, h.blue == Some(Some(true))), (Icon::Moon, h.dark), (Icon::Up, false)]))
        }
        (Wifi, 3) => { let v = now.hub.wifi.as_ref().and_then(|w| w.as_ref()).map_or(0, |w| w.signal); new(New::Word(Lead::Steps(v), format!("{v}%"))) }
        (Wifi | Blue | Dark | Dnd | Awake | Mic, 2) => alone(Lead::Round(icon, on)),
        (Blue | Dark | Dnd | Awake | Mic, 3) => alone(Lead::Toggle(icon, on)),
        (Bright, 1 | 2) => {
            let v = now.hub.bright.flatten().unwrap_or(0);
            if look == 1 { pair(Lead::Dial(icon, v), &a, name) } else { alone(Lead::Slider(icon, v)) }
        }
        (Bright, 4..) => {
            let v = now.hub.bright.flatten().unwrap_or(0);
            match look {
                4 if w.num => new(New::Word(Lead::Own(Meter::Rays(v)), a)),
                4 => alone(Lead::Own(Meter::Rays(v))),
                5 => alone(Lead::Own(Meter::Capsule(icon, a, v))),
                6 => alone(Lead::Own(Meter::Stepper(icon, a))),
                7 => alone(Lead::Own(Meter::Figure(icon, a.trim_end_matches('%').into(), v))),
                _ => alone(Lead::Own(Meter::Dusk(v))),
            }
        }
        (Mode, 4..) => {
            let on = now.hub.mode.as_ref().and_then(|m| m.as_ref()).map_or(9, |m| m.on);
            match look {
                4 => alone(Lead::Own(Meter::Switch(on))),
                5 => pair(Lead::Own(Meter::Speed(on)), &a, name),
                6 => pair(Lead::Own(Meter::Rise(on)), &a, name),
                7 => alone(Lead::Own(Meter::Pill(icon, a, on))),
                _ => pair(Lead::Own(Meter::Turn(on)), &a, name),
            }
        }
        (Power, 3) => alone(Lead::Own(Meter::Red)),
        // (the ring is one day)
        (Power, 4) => { let up = sense::up() / 60 * 60; pair(Lead::Own(Meter::Ring(icon, (up / 864).min(100) as u8)), &tiles::span(up), "since start") }
        (Power, 5) => new(New::Keys(None, vec![(Icon::Lock, false), (Icon::Moon, false), (Icon::Undo, false), (Icon::Power, false)])),
        (Power, 6) => alone(Lead::Own(Meter::Off)),
        (Power, 7) => alone(Lead::Own(Meter::Rocker)),
        (Mode, 2 | 3) => {
            let on = now.hub.mode.as_ref().and_then(|m| m.as_ref()).map_or(9, |m| m.on);
            if look == 3 { return pair(Lead::Lights(on), &a, name) }
            new(New::Keys(None, [Icon::Leaf, Icon::Gauge, Icon::Turbo].into_iter().enumerate().map(|(i, c)| (c, i == on as usize)).collect()))
        }
        (Power, 2) => new(New::Keys(None, vec![(Icon::Lock, false), (Icon::Moon, false), (Icon::Power, false)])),
        (Clip, 2) => clips().first().map_or_else(|| words("Nothing yet", name), |c| {
            let s: String = c.0.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
            new(New::Pair(Lead::Icon(icon), Some((s, name.into())), 104.0))
        }),
        (Time, _) => {
            let time = if look == 3 { format!("{}:{:02}", hm(t, h24), t.wSecond) } else { hm(t, h24) };
            new(New::Big(time, half(t, h24).into(), if look == 1 { 300 } else { 650 }, look == 2))
        }
        (Date, _) => {
            let (day, month) = (DAYS[t.wDayOfWeek as usize % 7], MONTHS[(t.wMonth as usize + 11) % 12]);
            match look {
                0 => alone(Lead::Page(day[..3].to_uppercase(), t.wDay as u8)),
                1 => new(New::Next(t.wDay.to_string(), (day.into(), month.into()))),
                _ => {
                    let first = calendar_day(t, 0);
                    new(New::Week((0..7).map(|i| (DAYS[(i + 1) % 7].chars().next().unwrap_or(' '), calendar_day(t, i as i64 - first.1).0)).collect(), first.1 as usize))
                }
            }
        }
        (World, _) => {
            let utc = unsafe { GetSystemTime() };
            let n = [2, 3, 1][look.min(2)];
            new(New::Places(w.towns.iter().take(n).map(|c| (looks::far(c, &utc).map_or("–".into(), |t| whole(&t, h24)), c.clone())).collect()))
        }
        (Day, _) => {
            let l = along(t);
            let (v, name) = (l[look % 4].0, ["Today", "This week", "This month", "This year"][look % 4]);
            if look == 4 { new(New::Cells(format!("{}%", l[0].0), 24, t.wHour as u8, true)) } else { new(New::Cells(format!("{name} {v}%"), 12, (v as f32 * 0.12).round() as u8, false)) }
        }
        (Watch, 1) => pair(Lead::Icon(icon), &a, name),
        (Watch, _) => {
            let r = Run::now();
            new(New::Keys(Some((a, name.into())), vec![(if r.start > 0 { Icon::Pause } else { Icon::Play }, r.start > 0), (Icon::Undo, false)]))
        }
        (Forecast, _) => {
            let Some(s) = now.weather.sky.as_deref() else { return words("–", name) };
            let l = s.ahead();
            if look == 2 { return l.get(1).map_or_else(|| words("–", name), |d| pair(Lead::Sky(d.0, true), &format!("{} / {}", d.2, d.3), "Tomorrow")) }
            new(New::Days(l.into_iter().take(if look == 0 { 3 } else { 5 }).map(|d| (d.0, d.1, d.2)).collect()))
        }
        (Air, _) => match now.weather.sky.as_ref().and_then(|s| s.air.as_ref()) {
            Some(q) if look == 1 => pair(Lead::Dial(icon, (q.index / 2).min(100) as u8), &q.index.to_string(), q.word()),
            Some(q) => words(&q.index.to_string(), q.word()),
            None => words("–", name),
        },
        (Pick, 2) => alone(Lead::Swatch(picked().first().copied().unwrap_or(Color::WHITE), !picked().is_empty())),
        (Cpu | Ram | Gpu, _) => {
            let (i, name) = match k { Cpu => (CPU, "CPU"), Ram => (RAM, "RAM"), _ => (GPU, "GPU") };
            let v = now.last(i);
            let (p, say) = (v.unwrap_or(0.0) as u8, v.map_or("–".into(), |v| format!("{v}%")));
            match look {
                0 => pair(Lead::Dial(icon, p), &say, name),
                1 => pair(Lead::Line(now.log[i].iter().rev().take(40).rev().map(|v| *v as u8).collect(), None), &say, name),
                2 => new(New::Under(icon, format!("{name} {say}"), p)),
                _ => words(&say, name),
            }
        }
        (Heat, 1) => pair(Lead::Dial(icon, now.heat.unwrap_or(0).min(100) as u8), &a, match now.heat { Some(0..60) => "Cool", Some(60..80) => "Warm", Some(_) => "Hot", None => "Temperature" }),
        (Heat, 2) => pair(Lead::Icon(icon), &a, &now.last(CPU).map_or("CPU".into(), |v| format!("CPU {v}%"))),
        (Heat, _) => words(&a, "Processor"),
        (Disk, 0 | 2) => {
            let v = drive(&now.hub).map_or(0, |d| d.full());
            if look == 0 { pair(Lead::Dial(icon, v), &a, &b) } else { new(New::Under(icon, format!("{a} free"), v)) }
        }
        (Net, 0) => new(New::Rates(vec![(true, rate(now.hub.flow.unwrap_or_default().0)), (false, rate(now.hub.flow.unwrap_or_default().1))])),
        (Net, 1) => new(New::Rates(vec![(true, rate(now.hub.flow.unwrap_or_default().0))])),
        (Net, _) => {
            let l: Vec<u64> = now.hub.flows.iter().map(|f| f.0).collect();
            let top = l.iter().copied().max().unwrap_or(0).max(50_000);
            pair(Lead::Line(l.iter().map(|v| (v * 100 / top) as u8).collect(), None), &rate(now.hub.flow.unwrap_or_default().0), "Download")
        }
        (Up, 0) | (Disk | Output | Bin | Clip | Wifi | Blue | Dark | Dnd | Awake | Mic | Mode, 1) | (Bright, 3) => words(&a, &b),
        _ => Face::Icon(icon, !on, None),
    }
}
/// The day of the month so many days from now, and which of the week (from Monday) today is.
fn calendar_day(t: &SYSTEMTIME, by: i64) -> (u8, i64) {
    let day = sky::minutes(&format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)).unwrap_or(0) / 1440;
    (sky::date(day + by).2 as u8, (t.wDayOfWeek as i64 + 6) % 7)
}
pub fn tip(k: Extra, look: usize, now: &Now) -> Option<String> {
    let (_, _, a, b) = state(k, now);
    let name = k.title().0;
    match k {
        Time | World | Day | Watch | Forecast => None,
        Date => None,
        Net if look == 0 => None,
        Net => Some(format!("{a} · {b}")),
        Cpu | Ram | Gpu => Some(format!("{name} {}%", now.last(match k { Cpu => CPU, Ram => RAM, _ => GPU })?)),
        Desktop | Tasks | Search | Start | Bell | Board | Shot | Sums | Pick | Styles | Power | Quick => Some(name.into()),
        Bin | Disk => Some(format!("{name} · {a} · {b}").trim_end_matches(" · Recycle Bin").into()),
        Language => Some(b),
        _ => Some(format!("{name} · {a}")),
    }
}

/// What pressing one of these does.
pub enum Press {
    /// Its panel; or that of another widget which says the same.
    Panel,
    Of(What),
    Calendar,
    Start,
    Styles,
    Run(Box<dyn FnOnce()>),
}
pub fn press(k: Extra) -> Press {
    let run = |f: fn()| Press::Run(Box::new(f));
    let keys = |k: &'static [VIRTUAL_KEY]| Press::Run(Box::new(move || winkey::press(k)));
    match k {
        Start | Search => Press::Start,
        Styles => Press::Styles,
        Tasks => keys(&[VK_LWIN, VK_TAB]),
        Desktop => keys(&[VK_LWIN, VK_D]),
        Bell => keys(&[VK_LWIN, VK_N]),
        Board => keys(&[VK_LWIN, VK_W]),
        Language => keys(&[VK_LWIN, VK_SPACE]),
        Shot => run(|| ask("ms-screenclip:")),
        Bin => run(|| ask("shell:RecycleBinFolder")),
        Dark | Dnd | Awake => Press::Run(Box::new(move || flip(k))),
        Time | Date => Press::Calendar,
        Forecast => Press::Of(What::Weather),
        Output => Press::Of(What::Volume),
        Cpu | Ram | Gpu | Heat | Up => Press::Of(What::System),
        _ => Press::Panel,
    }
}
/// Opens a part of Windows.
pub fn ask(what: &str) {
    if crate::test("nofocus").is_some() {
        return eprintln!("open {what}");
    }
    win::show(what);
}
/// The other way round.
pub fn flip(k: Extra) {
    let h = hub::now();
    hub::act(match k {
        Wifi => Do::Wifi(!matches!(&h.wifi, Some(Some(w)) if w.on)),
        Blue => Do::Blue(h.blue != Some(Some(true))),
        Dark => Do::Dark(!h.dark),
        Dnd => Do::Quiet(!h.quiet),
        Awake => Do::Awake(!h.awake),
        Mic => Do::Hush(!matches!(&h.mic, Some(Some(m)) if m.1)),
        _ => return,
    });
}
/// A button on its tile; nothing: its panel opens instead.
pub fn key(k: Extra, i: usize) -> Option<Box<dyn FnOnce()>> {
    Some(match (k, i) {
        (Quick, 0..=2) => Box::new(move || flip([Wifi, Blue, Dark][i])),
        (Mode, NEXT) => { let m = hub::now().mode??.on; Box::new(move || hub::act(Do::Mode(if m < 2 { m + 1 } else { 0 }))) }
        (Mode, _) => Box::new(move || hub::act(Do::Mode(i as u8))),
        (Bright, _) => { let v = hub::now().bright??; Box::new(move || hub::act(Do::Bright(if i == 0 { v.saturating_sub(10).max(1) } else { (v + 10).min(100) }))) }
        (Power, 0) => Box::new(|| win::power(win::Power::Lock)),
        (Power, 1) => Box::new(|| win::power(win::Power::Sleep)),
        (Watch, _) => Box::new(move || Run::act(i)),
        (Wifi | Blue | Dark | Dnd | Awake | Mic, _) => Box::new(move || flip(k)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table() {
        for (i, a) in ALL.iter().enumerate() {
            assert!(a.4.len() > 1 && ALL[..i].iter().all(|b| b.0 != a.0 && b.1 != a.1), "{:?}", a.0);
        }
    }
    #[test]
    fn how_far() {
        let t = SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 26, wDayOfWeek: 6, wHour: 12, ..Default::default() };
        let l = along(&t);
        assert_eq!(l.each_ref().map(|l| l.0), [50, 78, 82, 98]);
        assert_eq!([&l[0].1, &l[1].1, &l[2].1], ["12h 0m left", "1 day left", "5 days left"]);
        assert_eq!(along(&SYSTEMTIME { wYear: 2028, wMonth: 3, wDay: 1, ..t })[3].0, 16); // (60 of 366 days, and a half)
        assert_eq!((calendar_day(&t, 0), calendar_day(&t, 6).0, calendar_day(&t, -26).0), ((26, 5), 1, 30));
    }
    #[test]
    fn stopwatch() {
        assert_eq!([lap(5_340, true), lap(65_000, false), lap(3_729_000, false)], ["0:05.3", "1:05", "1:02:09"]);
    }
}
