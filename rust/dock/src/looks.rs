//! The other looks of the widgets: four more for each, chosen in its settings. (Those of the tray and of Now playing are drawn there.)
use crate::keys::LEVELS;
use crate::kit::{Icon, Ui, SEMIBOLD};
use crate::meters::{Form, Meter};
use crate::strips::Strip;
use crate::recents::Pixels;
use crate::sense::{Now, CPU, GPU, RAM};
use crate::sky::{self, Ink};
use crate::tiles::{device, level, volume_icon, Level, Measure, Own};
use crate::win::{self, Event, What, Widget};
use crate::{panels, start, walls, Sizes};
use smooth_compose::{Align, Bitmap};
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::Arc;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetSystemTime;
use windows::Win32::System::Time::*;

/// The looks of a widget by name, which is also how the settings keep them. The first is the one it always had.
pub fn names(w: What) -> &'static [&'static str] {
    match w {
        What::Weather => &["Sky", "Next change", "What to take", "Twelve hours", "Sun path"],
        What::System => &["Dots", "In words", "One circle", "Cores", "Last minute", "Busiest first", "Rows of dots", "Icons in rings", "Busiest first and power mode", "Rows of dots and power mode", "Icons in rings and power mode"],
        What::Recents => &["Gallery", "Latest", "Fan", "Pocket", "By kind", "Film strip", "Large picture", "Big to small", "Two names", "This week", "Pile"],
        What::Media => &["Artwork", "Record", "Underline", "Buttons", "Time left", "Classic", "Play button", "Sound wave", "Cover and buttons", "Cassette", "Vinyl", "Progress pill"],
        What::Volume => &["Icon", "Dial", "Slider", "Steps", "Where it plays", "Sound wave", "Big number", "Capsule", "Minus and plus", "Knob"],
        What::Battery => &["Dots", "Lasts until", "Upright", "Care mark", "Last hours"],
        What::Tray => &["Arrow", "How many", "Two rows", "Pile", "Drawer"],
        What::Clock => &["Classic", "Round the edge", "Next up", "Day line", "Two places"],
        What::Keys => &["Icon", "Key", "Three steps", "Row of keys", "Colour"],
        What::Walls => &["Desktop", "Screen", "Next one behind", "Its colours", "New picture"],
        What::Extra(k) => k.looks(),
        What::Apps | What::Open | What::Line | What::Pill => &[],
    }
}
pub fn by_name(w: What, name: &str) -> usize {
    names(w).iter().position(|n| *n == name).unwrap_or(0)
}
/// System with the operating mode beside it.
pub fn with_mode(w: &Widget) -> bool {
    w.what == What::System && w.look > 7
}
/// Whether this look can do without its number (or words).
pub fn counts(w: &Widget) -> bool {
    if win::SIDE.load(Relaxed) {
        return crate::side::counts(w.what);
    }
    match w.what {
        What::System => matches!(w.look, 0 | 7 | 10),
        What::Weather => w.look == 0,
        What::Volume => matches!(w.look, 0 | 1 | 3 | 5 | 9),
        What::Battery => matches!(w.look, 0 | 2),
        What::Keys => w.look < 4,
        What::Extra(crate::extra::Extra::Bright) => w.look == 4,
        _ => false,
    }
}
/// The other place of the clock, and what Windows calls its time.
pub const CITIES: [(&str, &str); 26] = [
    ("London", "GMT Standard Time"), ("Paris", "Romance Standard Time"), ("Berlin", "W. Europe Standard Time"), ("Istanbul", "Turkey Standard Time"), ("Moscow", "Russian Standard Time"), ("Cairo", "Egypt Standard Time"),
    ("Lagos", "W. Central Africa Standard Time"), ("Johannesburg", "South Africa Standard Time"), ("Nairobi", "E. Africa Standard Time"), ("Riyadh", "Arab Standard Time"), ("Dubai", "Arabian Standard Time"), ("Karachi", "Pakistan Standard Time"),
    ("Delhi", "India Standard Time"), ("Dhaka", "Bangladesh Standard Time"), ("Bangkok", "SE Asia Standard Time"), ("Singapore", "Singapore Standard Time"), ("Hong Kong", "China Standard Time"), ("Tokyo", "Tokyo Standard Time"),
    ("Seoul", "Korea Standard Time"), ("Sydney", "AUS Eastern Standard Time"), ("Auckland", "New Zealand Standard Time"), ("São Paulo", "E. South America Standard Time"), ("New York", "Eastern Standard Time"), ("Toronto", "Eastern Standard Time"),
    ("Chicago", "Central Standard Time"), ("Los Angeles", "Pacific Standard Time"),
];
/// The time in that city, summer time and all.
pub fn far(city: &str, utc: &SYSTEMTIME) -> Option<SYSTEMTIME> {
    thread_local!(static ZONES: RefCell<Vec<(String, DYNAMIC_TIME_ZONE_INFORMATION)>> = const { RefCell::new(vec![]) });
    ZONES.with_borrow_mut(|l| unsafe {
        if l.iter().all(|z| z.0 != city) {
            let key = CITIES.iter().find(|c| c.0 == city)?.1;
            let zone = crate::tz::zone(key)?;
            l.push((city.into(), zone));
        }
        let mut out = SYSTEMTIME::default();
        SystemTimeToTzSpecificLocalTimeEx(Some(&l.iter().find(|z| z.0 == city)?.1), utc, &mut out).ok()?;
        Some(out)
    })
}

/// What is read from the settings now and then, for the looks that need it.
pub struct Kept {
    pub events: Vec<Event>,
    /// The keyboard's colour.
    pub light: Color,
}
/// What stands before the words, or alone.
#[derive(Clone, PartialEq, Debug)]
pub enum Lead {
    Icon(Icon),
    Sky(u32, bool),
    /// Day or night, how far along (of 100), and the temperature.
    Sun(bool, u8, String),
    /// A ring of three, each filled to its part.
    Thirds([u8; 3]),
    Cores(Vec<u8>),
    Line(Vec<u8>, Option<Level>),
    File(Icon, Option<Arc<Pixels>>),
    Fan(Vec<(Icon, Option<Arc<Pixels>>)>),
    Pocket(Vec<Option<Arc<Pixels>>>),
    Dial(Icon, u8),
    Slider(Icon, u8),
    Steps(u8),
    Upright(u8, Level),
    /// The time, and the seconds round it.
    Edge(String, u8),
    Key(u8, Color),
    Lamps(u8),
    Rows(u8, Color),
    Swatch(Color, bool),
    Screen,
    Behind(Option<Arc<Pixels>>),
    Colours,
    Shuffle(bool),
    /// A round button that is on or off; and a switch beside the icon.
    Round(Icon, bool),
    Toggle(Icon, bool),
    /// Windows' logo, white or blue.
    Logo(bool),
    Sliver,
    /// A page of a calendar: which day of the week, and of the month.
    Page(String, u8),
    /// Three dots, one of them on.
    Lights(u8),
    /// One of those in meters.rs.
    Own(Meter),
    /// One of those in strips.rs.
    Strip(Strip),
}
#[derive(Clone, PartialEq, Debug)]
pub enum New {
    /// Two lines beside it, at least so wide.
    Pair(Lead, Option<(String, String)>, f32),
    Word(Lead, String),
    /// How warm the hours are, from cool to warm (of 20), and which is now.
    Hours(String, Vec<u8>, usize),
    /// Words over a line, filled so far.
    Under(Icon, String, u8),
    /// How full, on the charger, and where charging stops.
    Care(u8, bool, Option<u8>, Level),
    Kinds(Vec<(Icon, usize)>),
    Next(String, (String, String)),
    Day(String, &'static str, u8),
    Places(Vec<(String, String)>),
    /// Words, and round buttons after them.
    Keys(Option<(String, String)>, Vec<(Icon, bool)>),
    /// Large, with something small after it; how heavy; and in a capsule.
    Big(String, String, u16, bool),
    Week(Vec<(char, u8)>, usize),
    /// The weather of the coming days: its code, the day and how warm.
    Days(Vec<(u32, String, String)>),
    /// Words over so many cells, some of them full; or dots.
    Cells(String, u8, u8, bool),
    Field(String),
    /// Down or up, and how much.
    Rates(Vec<(bool, String)>),
}

pub fn hm(t: &SYSTEMTIME, h24: bool) -> String {
    if h24 { format!("{:02}:{:02}", t.wHour, t.wMinute) } else { format!("{}:{:02}", (t.wHour + 11) % 12 + 1, t.wMinute) }
}
pub fn half(t: &SYSTEMTIME, h24: bool) -> &'static str {
    if h24 { "" } else if t.wHour < 12 { "AM" } else { "PM" }
}
pub fn whole(t: &SYSTEMTIME, h24: bool) -> String {
    format!("{} {}", hm(t, h24), half(t, h24)).trim_end().into()
}
/// Minutes since 1970 on this clock.
fn minutes(t: &SYSTEMTIME) -> i64 {
    sky::minutes(&format!("{:04}-{:02}-{:02}T{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)).unwrap_or(0)
}
/// What comes next in the calendar, and when.
fn next(events: &[Event], t: &SYSTEMTIME) -> (String, String) {
    let now = minutes(t);
    let next = events.iter().filter_map(|e| {
        let day = sky::minutes(&e.date)?;
        // (one without a time is there all day)
        let at = if e.time.is_empty() { day.max(now) } else { sky::minutes(&format!("{}T{}", e.date, e.time))? };
        (at >= now && day + 1440 > now).then_some((at, e))
    }).min_by_key(|n| n.0);
    let Some((at, e)) = next else { return ("Nothing next".into(), "calendar".into()) };
    let (m, days) = (at - now, at / 1440 - now / 1440);
    let when = match (m, days) {
        (_, 0) if e.time.is_empty() => "today".into(),
        (0, _) => "now".into(),
        (1..=59, _) => format!("in {m} min"),
        (_, 0) => format!("in {} h", (m + 30) / 60),
        (_, 1) => "tomorrow".into(),
        _ => format!("in {days} days"),
    };
    (e.title.clone(), when)
}
/// Where charging stopped last, with battery care.
static STOP: AtomicU8 = AtomicU8::new(0);

/// What a widget shows in one of these looks; nothing while that isn't known yet (then it is the first look).
pub fn face(w: &Widget, now: &Now, h24: bool, t: &SYSTEMTIME, kept: &Kept) -> Option<New> {
    let percent = |v: f32| format!("{}%", v.round());
    let pair = |l: Lead, a: &str, b: &str| New::Pair(l, Some((a.into(), b.into())), 0.0);
    let alone = |l: Lead| New::Pair(l, None, 0.0);
    Some(match (w.what, w.look) {
        (_, 0) => return None,
        (What::Weather, look) => {
            let s = now.weather.sky.as_deref()?;
            let (temp, at) = (sky::words(s).0, (win::now_ms() / 60_000) as i64 + s.offset);
            match look {
                1 => pair(Lead::Sky(s.code, s.day), &temp, &s.change(at, h24)),
                2 => { let (icon, a, b) = s.take(at, h24); pair(Lead::Icon(icon), a, &b) }
                3 => { let (hours, on) = s.warmth(at); New::Hours(temp, hours, on) }
                _ => { let (day, part, _, _) = sky::way(s, at); alone(Lead::Sun(day, (part * 100.0) as u8, temp)) }
            }
        }
        (What::System, look) if look > 4 => {
            let form = [Form::Top, Form::Rows, Form::Icons(w.num)][(look - 5) % 3];
            let mode = with_mode(w).then(|| now.hub.mode.as_ref().and_then(|m| m.as_ref()).map_or(9, |m| m.on));
            alone(Lead::Own(Meter::Load(form, [CPU, GPU, RAM].map(|i| now.last(i).map(|v| v as u8)), mode)))
        }
        (What::System, look) => {
            let (cpu, ram) = (now.last(CPU)?, now.last(RAM).unwrap_or(0.0));
            match look {
                1 => {
                    let word = match cpu { v if v < 25.0 => "Quiet", v if v < 70.0 => "Busy", _ => "Very busy" };
                    let top = now.procs.first().map_or("–".into(), |p| format!("{} · {}%", panels::app(&p.name), p.cpu.round()));
                    New::Pair(Lead::Icon(Icon::Activity), Some((word.into(), top)), 104.0)
                }
                2 => pair(Lead::Thirds([cpu, ram, now.last(GPU).unwrap_or(0.0)].map(|v| v as u8)), &percent(cpu), &format!("RAM {}", percent(ram))),
                3 => alone(Lead::Cores(now.cores.clone())),
                _ => pair(Lead::Line(now.log[CPU].iter().rev().take(40).rev().map(|v| *v as u8).collect(), None), &percent(cpu), "CPU"),
            }
        }
        (What::Recents, look) => match look {
            1 => match now.recents.latest() {
                Some((name, icon, pic, when)) => {
                    let ago = start::ago(when);
                    New::Pair(Lead::File(icon, pic), Some((name.into(), if ago.ends_with("min") || ago.ends_with('h') { ago + " ago" } else { ago })), 84.0)
                }
                None => New::Pair(Lead::File(Icon::History, None), Some(("No files yet".into(), "Recents".into())), 84.0),
            },
            2 => alone(Lead::Fan(now.recents.top().0.into_iter().take(3).collect())),
            3 => pair(Lead::Pocket(now.recents.top().0.into_iter().take(2).map(|f| f.1).collect()), &format!("{} new", now.recents.top().1), &format!("{} today", now.recents.since(minutes(t).rem_euclid(1440) as u64))),
            4 => New::Kinds(now.recents.kinds()),
            _ => {
                let (top, all) = (now.recents.top().0, now.recents.files().unwrap_or_default());
                alone(Lead::Strip(match look {
                    5 => Strip::Film(top),
                    6 => Strip::Large(top),
                    7 => Strip::Sizes(top),
                    8 => Strip::Names(all.iter().take(2).map(|f| (f.1.icon, f.1.name.clone())).collect()),
                    9 => Strip::Week(now.recents.week(minutes(t).rem_euclid(1440) as u64), t.wDayOfWeek as usize),
                    _ => Strip::Pile(top, all.len().saturating_sub(4)),
                }))
            }
        },
        (What::Volume, look) => {
            let s = now.sound.as_ref()?.as_ref()?;
            let (icon, v) = (volume_icon(s), if s.muted { 0 } else { s.level.round() as u8 });
            let say = if s.muted { "Muted".into() } else { percent(s.level) };
            let name = device(&s.device).0;
            match look {
                1 => New::Pair(Lead::Dial(icon, v), w.num.then(|| (say, name.into())), 0.0),
                2 => alone(Lead::Slider(icon, v)),
                3 if w.num => New::Word(Lead::Steps(v), say),
                3 => alone(Lead::Steps(v)),
                5 if w.num => New::Word(Lead::Own(Meter::Wave(v)), say),
                5 => alone(Lead::Own(Meter::Wave(v))),
                6 => alone(Lead::Own(Meter::Figure(icon, v.to_string(), v))),
                7 => alone(Lead::Own(Meter::Capsule(icon, say, v))),
                8 => alone(Lead::Own(Meter::Stepper(icon, say))),
                9 if w.num => New::Word(Lead::Own(Meter::Knob(v)), say),
                9 => alone(Lead::Own(Meter::Knob(v))),
                _ => New::Under(if ["head", "buds", "airpods", "ear"].iter().any(|h| s.device.to_lowercase().contains(h)) { Icon::Headphones } else { Icon::Speaker }, name.into(), v),
            }
        }
        (What::Battery, look) => {
            let b = now.battery.as_ref()?.as_ref()?;
            let idle = b.plugged && !b.charging && (55..100).contains(&b.percent);
            if idle {
                STOP.store(b.percent, Relaxed);
            }
            let state = if b.charging { "Charging" } else if b.plugged { "Plugged in" } else { "Battery" };
            let left = !b.plugged && b.left > 0;
            match look {
                1 => {
                    let icon = if b.plugged { Icon::Charging } else if b.percent <= 15 { Icon::BatteryLow } else { Icon::Battery };
                    if left {
                        let at = (t.wHour as u32 * 60 + t.wMinute as u32 + b.left / 60) % 1440;
                        pair(Lead::Icon(icon), &whole(&SYSTEMTIME { wHour: (at / 60) as u16, wMinute: (at % 60) as u16, ..Default::default() }, h24), "lasts until")
                    } else {
                        pair(Lead::Icon(icon), &format!("{}%", b.percent), state)
                    }
                }
                2 if w.num => New::Word(Lead::Upright(b.percent, level(b)), b.percent.to_string()),
                2 => alone(Lead::Upright(b.percent, level(b))),
                3 => New::Care(b.percent, b.plugged, Some(STOP.load(Relaxed)).filter(|s| *s > 0), level(b)),
                _ => {
                    let m = b.left / 60;
                    pair(Lead::Line(now.charge.clone(), Some(level(b))), &format!("{}%", b.percent), &if left { format!("{} h {:02} m", m / 60, m % 60) } else { state.into() })
                }
            }
        }
        (What::Clock, look) => match look {
            1 => alone(Lead::Edge(hm(t, h24), t.wSecond as u8)),
            2 => New::Next(hm(t, h24), next(&kept.events, t)),
            3 => New::Day(hm(t, h24), half(t, h24), t.wHour as u8),
            _ => New::Places(vec![(whole(t, h24), "Here".into()), (far(&w.there, &unsafe { GetSystemTime() }).map_or("–".into(), |t| whole(&t, h24)), w.there.clone())]),
        },
        (What::Keys, look) => {
            let l = now.keys.as_ref()?.as_ref()?.level.min(3);
            let words = Some((LEVELS[l as usize].into(), "Keyboard light".into()));
            let lead = match look { 1 => Lead::Key(l, kept.light), 2 => Lead::Lamps(l), 3 => Lead::Rows(l, kept.light), _ => return Some(New::Pair(Lead::Swatch(kept.light, l > 0), words, 0.0)) };
            New::Pair(lead, words.filter(|_| w.num), 0.0)
        }
        (What::Walls, look) => alone(match look { 1 => Lead::Screen, 2 => Lead::Behind(walls::next()), 3 => Lead::Colours, _ => Lead::Shuffle(walls::busy()) }),
        _ => return None,
    })
}

/// Lengths of these drawings, for the dock's size.
fn unit(z: &Sizes) -> f32 {
    z.zoom(0.85, 1.0, 1.17)
}
/// Every digit as wide as the widest: the dock stands still while numbers change.
fn still(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_digit() { '8' } else { c }).collect()
}
fn pad(z: &Sizes) -> f32 {
    12.0 * z.pad
}
impl Lead {
    fn width(&self, z: &Sizes) -> f32 {
        let u = unit(z);
        match self {
            Lead::Icon(_) => z.icon,
            Lead::Sky(..) => 28.0 * u,
            Lead::Sun(..) => 50.0 * u,
            Lead::Thirds(_) => 34.0 * u,
            Lead::Cores(c) => (c.len().div_ceil(2).max(1) as f32 * 8.5 - 1.5) * u,
            Lead::Line(..) => 74.0 * u,
            Lead::File(..) => 36.0 * u,
            Lead::Fan(_) => 70.0 * u,
            Lead::Pocket(_) => 44.0 * u,
            Lead::Dial(..) => 38.0 * u,
            Lead::Slider(..) => 106.0 * u,
            Lead::Steps(_) => 46.0 * u,
            Lead::Upright(..) => 20.0 * u,
            Lead::Edge(..) => 92.0 * u,
            Lead::Key(..) => 34.0 * u,
            Lead::Lamps(_) => 24.0 * u,
            Lead::Rows(..) => 60.0 * u,
            Lead::Swatch(..) => 24.0 * u,
            Lead::Screen => 48.0 * u,
            Lead::Behind(_) => 60.0 * u,
            Lead::Colours => 63.0 * u,
            Lead::Shuffle(_) => 82.0 * u,
            Lead::Round(..) => 36.0 * u,
            Lead::Toggle(..) => z.icon + 46.0 * u,
            Lead::Logo(_) => 23.4 * u,
            Lead::Sliver => 3.0 * u,
            Lead::Page(..) => 40.0 * u,
            Lead::Lights(_) => 34.0 * u,
            Lead::Own(m) => m.width() * u,
            Lead::Strip(s) => s.width() * u,
        }
    }
    /// What can be pressed in it.
    fn button(&self, r: Rect, u: f32) -> Option<Rect> {
        match self {
            Lead::Shuffle(_) => Some(rect(r.right() - 28.0 * u, r.cy() - 14.0 * u, 28.0 * u, 28.0 * u)),
            Lead::Round(..) => Some(r.center(r.w, r.w)),
            Lead::Toggle(..) => Some(rect(r.right() - 38.0 * u, r.cy() - 14.0 * u, 38.0 * u, 28.0 * u)),
            Lead::Behind(Some(_)) => Some(rect(r.right() - 12.0 * u, r.cy() - 15.0 * u, 12.0 * u, 30.0 * u)),
            _ => None,
        }
    }
    fn paint(&self, ui: &mut Ui, r: Rect, u: f32, own: &Own, hot: bool) {
        let (t, cy) = (ui.t, r.cy());
        let desktop = |ui: &mut Ui, c: Rect, radius: f32| if let Some(b) = &own.wall { ui.p.image(b, c, radius, 1.0) } else { ui.p.fill(c, radius, t.track) };
        match self {
            Lead::Icon(i) => ui.icon(*i, r.cx(), cy, r.w, 2.0, t.fg),
            Lead::Sky(code, day) => sky::icon(ui.p, *code, *day, (r.x, cy - r.w / 2.0, r.w), Ink::Glossy),
            Lead::Sun(day, part, temp) => {
                // (from the left edge over the top to the right one)
                let (y, radius, part, ink) = (cy + 10.0 * u, 22.0 * u, *part as f32 / 100.0, if *day { rgb(0xffc83d) } else { rgb(0x9db4ff) });
                ui.p.arc(r.cx(), y, radius, 2.5 * u, 0.75, 1.25, t.track);
                ui.p.arc(r.cx(), y, radius, 2.5 * u, 0.75, 0.75 + part / 2.0, ink);
                let (s, c) = (std::f32::consts::PI * part).sin_cos();
                ui.p.circle(r.cx() - radius * c, y - radius * s, 4.5 * u, ink);
                ui.text(temp, rect(r.x, cy + 6.0 * u, r.w, 0.0), 13.0 * u.max(0.85), SEMIBOLD, t.fg, Align::Center);
            }
            Lead::Thirds(v) => {
                let (radius, w) = (r.w / 2.0 - 2.0 * u, 3.5 * u);
                for (i, (v, ink)) in v.iter().zip([t.live, t.good, t.warn]).enumerate() {
                    let from = i as f32 / 3.0 + 0.03;
                    let all = 1.0 / 3.0 - 0.06;
                    ui.p.arc(r.cx(), cy, radius, w, from, from + all, t.track);
                    ui.p.arc(r.cx(), cy, radius, w, from, from + all * *v as f32 / 100.0, if *v >= 90 { t.hot } else { ink });
                }
            }
            Lead::Cores(c) => {
                let (cols, one) = (c.len().div_ceil(2).max(1), 7.0 * u);
                for (i, v) in c.iter().enumerate() {
                    let at = rect(r.x + (i % cols) as f32 * 8.5 * u, cy - 14.0 * u + (i / cols) as f32 * 15.0 * u, one, 13.0 * u);
                    ui.p.fill(at, 2.0 * u, t.track);
                    if *v > 0 {
                        ui.p.fill(at, 2.0 * u, t.live.alpha((0.25 + *v as f32 / 100.0 * 0.75).min(1.0)));
                    }
                }
            }
            Lead::Line(v, kind) => {
                let ink = kind.map_or(t.live, |k| k.color(&t));
                let mut l: Vec<f32> = v.iter().map(|v| *v as f32 / 100.0).collect();
                if l.len() < 2 {
                    l = vec![l.first().copied().unwrap_or(0.0); 2]; // (it has only just begun)
                }
                let c = rect(r.x, cy - 14.0 * u, r.w - 3.0 * u, 26.0 * u);
                ui.p.chart(c, &l, 2.0 * u, ink, true);
                ui.p.circle(c.right(), c.bottom() - c.h * l[l.len() - 1].clamp(0.0, 1.0), 3.0 * u, t.fg);
            }
            Lead::File(icon, pic) => file(ui, r.center(r.w, r.w), *icon, pic, 8.0 * u),
            Lead::Fan(l) => {
                let one = 32.0 * u;
                // (the newest in the middle and on top)
                for (i, turn, dx) in [(1, -0.21, -17.0), (2, 0.21, 17.0), (0, 0.0, 0.0)] {
                    let (x, y) = (r.cx() + dx * u, cy + if i > 0 { 2.0 * u } else { 0.0 });
                    let c = rect(x - one / 2.0, y - one / 2.0, one, one);
                    let f = l.get(i).cloned().unwrap_or((Icon::File, None));
                    ui.p.turned((x, y), turn, |p| {
                        let mut ui = Ui { p, t, hits: vec![], hot: None, down: None, keys: false, focus: None };
                        ui.p.fill(c.inset(-1.5 * u, -1.5 * u), 6.5 * u, Color::WHITE);
                        file(&mut ui, c, f.0, &f.1, 5.0 * u);
                    });
                }
            }
            Lead::Pocket(l) => {
                for i in 0..2 {
                    let c = rect(r.x + (4.0 + 17.0 * i as f32) * u, cy - (19.0 - 2.0 * i as f32) * u, 20.0 * u, 20.0 * u);
                    match l.get(i) {
                        Some(Some(p)) => ui.p.image(&bitmap(p), c, 3.0 * u, 1.0),
                        Some(None) => ui.p.fill(c, 3.0 * u, Color::WHITE.alpha(0.9)),
                        None => {}
                    }
                }
                ui.p.fill_gradient(rect(r.x, cy - 5.0 * u, r.w, 24.0 * u), 9.0 * u, &[(0.0, rgb(0xa5b6e2)), (1.0, rgb(0x8296cc))], false);
                ui.p.line(&[(r.x + 9.0 * u, cy - 4.4 * u), (r.right() - 9.0 * u, cy - 4.4 * u)], 0.9, Color::WHITE.alpha(0.5));
            }
            Lead::Dial(icon, v) => {
                let radius = r.w / 2.0 - 2.0 * u;
                ui.p.arc(r.cx(), cy + 1.0 * u, radius, 3.5 * u, 0.625, 1.375, t.track);
                ui.p.arc(r.cx(), cy + 1.0 * u, radius, 3.5 * u, 0.625, 0.625 + 0.75 * *v as f32 / 100.0, t.fg);
                ui.icon(*icon, r.cx(), cy, 15.0 * u, 2.2, t.fg);
            }
            Lead::Slider(icon, v) => {
                let c = r.center(r.w, 30.0 * u);
                ui.p.fill(c, c.h / 2.0, t.well);
                ui.p.fill(c, c.h / 2.0, t.track.alpha(t.track.a * 0.4));
                ui.p.clip(rect(c.x, c.y, c.w * *v as f32 / 100.0, c.h));
                ui.p.fill(c, c.h / 2.0, t.light);
                ui.p.unclip();
                ui.icon(*icon, c.x + 17.0 * u, cy, 16.0 * u, 2.1, t.fg);
            }
            Lead::Steps(v) => {
                for i in 0..8 {
                    let h = (4.0 + 3.1 * i as f32) * u;
                    let on = *v as f32 > i as f32 * 12.5;
                    ui.p.fill(rect(r.x + i as f32 * 6.0 * u, cy + 13.0 * u - h, 4.0 * u, h), 2.0 * u, if on { t.fg } else { t.track });
                }
            }
            Lead::Upright(v, level) => {
                let c = rect(r.x, cy - 15.0 * u, r.w, 34.0 * u);
                ui.p.fill(rect(r.cx() - 4.0 * u, c.y - 3.5 * u, 8.0 * u, 3.0 * u), 1.0 * u, t.fg.alpha(0.55));
                ui.p.stroke(c, 5.5 * u, 1.6 * u, t.fg.alpha(0.75));
                let i = c.inset(3.4 * u, 3.4 * u);
                let h = (i.h * *v as f32 / 100.0).max(3.0 * u);
                ui.p.fill(rect(i.x, i.bottom() - h, i.w, h), 2.6 * u, level.color(&t));
            }
            Lead::Edge(time, sec) => {
                let c = r.center(r.w - 4.0 * u, 40.0 * u);
                ui.p.line(&edge(c, 1.0), 2.4 * u, t.track);
                if *sec > 0 {
                    ui.p.line(&edge(c, *sec as f32 / 60.0), 2.6 * u, t.fg);
                }
                ui.text(time, c, 18.0 * u, 650, t.fg, Align::Center);
            }
            Lead::Key(level, light) => {
                let c = r.center(r.w, r.w * 0.94);
                for i in 0..*level as usize * 2 {
                    let m = 1.0 + i as f32 * 1.3;
                    ui.p.fill(c.inset(-m, -m).offset(0.0, 1.5), 9.0 * u + m, light.alpha(0.09));
                }
                ui.p.fill(c, 9.0 * u, if t.black { rgb(0xf4f6fa) } else { rgb(0x3b4658) });
                ui.p.stroke(c, 9.0 * u, 1.0, Color::WHITE.alpha(0.22));
                // (on a dark key the letter is in the light's colour, on a bright one that couldn't be read)
                ui.text("N", c, 15.0 * u, 650, if *level > 0 && !t.black { *light } else { t.fg }, Align::Center);
            }
            Lead::Lamps(level) => {
                ui.icon(Icon::Keyboard, r.cx(), cy - 5.0 * u, 20.0 * u, 2.0, t.fg);
                for i in 0..3 {
                    ui.p.circle(r.cx() + (i as f32 - 1.0) * 9.0 * u, cy + 13.0 * u, 2.5 * u, if i < *level { t.fg } else { t.track });
                }
            }
            Lead::Rows(level, light) => {
                let (one, step) = (10.0 * u, 12.5 * u);
                let ink = if *level == 0 { t.track } else { light.alpha([0.0, 0.5, 0.75, 1.0][*level as usize & 3]) };
                let key = |x: f32, y: f32, w: f32| {
                    let c = rect(r.x + x, y, w, one);
                    ui.p.fill(c, 2.6 * u, ink);
                    ui.p.stroke(c, 2.6 * u, 0.75, t.track); // (also a white light on a bright glass is seen)
                };
                (0..5).for_each(|i| key(i as f32 * step, cy - 11.5 * u, one));
                key(0.0, cy + 1.5 * u, one);
                key(step, cy + 1.5 * u, 2.0 * step + one);
                key(4.0 * step, cy + 1.5 * u, one);
            }
            Lead::Swatch(light, on) => {
                ui.p.circle(r.cx(), cy, 11.0 * u, light.alpha(if *on { 1.0 } else { 0.3 }));
                ui.p.arc(r.cx(), cy, 11.0 * u, 1.5 * u, 0.0, 1.0, if t.black { t.fg.alpha(0.35) } else { Color::WHITE.alpha(0.8) });
            }
            Lead::Screen => {
                let c = rect(r.x, cy - 18.0 * u, r.w, 30.0 * u);
                ui.p.fill(c, 5.0 * u, if t.black { t.fg2 } else { rgb(0xdfe6f2) });
                desktop(ui, c.inset(2.0 * u, 2.0 * u), 3.2 * u);
                ui.p.fill(rect(r.cx() - 8.0 * u, c.bottom() + 3.0 * u, 16.0 * u, 3.0 * u), 1.5 * u, if t.black { t.fg2 } else { rgb(0xdfe6f2) });
            }
            Lead::Behind(next) => {
                let back = rect(r.right() - 34.0 * u, cy - 14.0 * u, 34.0 * u, 28.0 * u);
                match next {
                    Some(p) => ui.p.image(&bitmap(p), back, 6.0 * u, if hot { 1.0 } else { 0.85 }),
                    None => ui.p.fill(back, 6.0 * u, t.track),
                }
                ui.p.stroke(back, 6.0 * u, 1.0, Color::WHITE.alpha(if hot { 0.8 } else { 0.3 }));
                let c = rect(r.x, cy - 18.0 * u, 48.0 * u, 36.0 * u);
                ui.p.fill(c, 7.0 * u, Color::WHITE);
                desktop(ui, c.inset(1.6 * u, 1.6 * u), 5.6 * u);
            }
            Lead::Colours => {
                for (i, c) in own.colors.iter().enumerate() {
                    let x = r.x + (15.0 + 16.5 * i as f32) * u;
                    ui.p.circle(x, cy, 15.0 * u, Color::WHITE.alpha(0.92));
                    ui.p.circle(x, cy, 13.6 * u, *c);
                }
            }
            Lead::Round(icon, on) => {
                round(ui, r.cx(), cy, r.w, *icon, *on, hot);
            }
            Lead::Toggle(icon, on) => {
                let size = r.w - 46.0 * u;
                ui.icon(*icon, r.x + size / 2.0, cy, size, 2.0, if *on { t.fg } else { t.fg.alpha(t.fg.a * 0.6) });
                let b = rect(r.right() - 36.0 * u, cy - 10.5 * u, 36.0 * u, 21.0 * u);
                ui.p.fill(b, b.h / 2.0, if *on { t.fill } else { t.track });
                ui.p.circle(if *on { b.right() - b.h / 2.0 } else { b.x + b.h / 2.0 }, cy, 8.2 * u, Color::WHITE);
            }
            Lead::Logo(white) => for (dx, dy) in [(-11.7, -11.7), (0.6, -11.7), (-11.7, 0.6), (0.6, 0.6)] {
                ui.p.fill(rect(r.cx() + dx * u, cy + dy * u, 11.1 * u, 11.1 * u), 1.2 * u, if *white { t.fg } else { rgb(0x2aa5ec) });
            },
            Lead::Sliver => ui.p.fill(r.center(r.w, 30.0 * u), r.w / 2.0, if t.black { t.fg.alpha(0.55) } else { t.fg.alpha(0.7) }),
            Lead::Page(day, n) => {
                let c = r.center(r.w, 42.0 * u);
                ui.p.fill(c, 9.0 * u, Color::WHITE);
                ui.text(day, rect(c.x, c.y + 10.0 * u, c.w, 0.0), 9.5 * u, 700, rgb(0x0067c0), Align::Center);
                ui.text(&n.to_string(), rect(c.x, c.y + 26.5 * u, c.w, 0.0), 20.0 * u, 650, rgb(0x1c1c1e), Align::Center);
            }
            Lead::Lights(on) => for i in 0..3 {
                let here = i == *on;
                ui.p.circle(r.x + (5.0 + 12.0 * i as f32) * u, cy, if here { 5.0 } else { 3.5 } * u, if here { t.fg } else { t.track });
            },
            Lead::Own(m) => m.paint(ui, r, u, None),
            Lead::Strip(s) => s.paint(ui, r, u),
            Lead::Shuffle(busy) => {
                let c = rect(r.x, cy - 15.0 * u, 46.0 * u, 30.0 * u);
                desktop(ui, c, 6.0 * u);
                ui.p.stroke(c, 6.0 * u, 1.0, Color::WHITE.alpha(0.3));
                if let Some(b) = self.button(r, u) {
                    ui.p.fill(b, b.w / 2.0, if hot { t.module_hover.alpha(t.module_hover.a + 0.12) } else { t.module_hover });
                    ui.icon(if *busy { Icon::Download } else { Icon::Shuffle }, b.cx(), b.cy(), 14.0 * u, 2.2, t.fg);
                }
            }
        }
    }
}
/// The outline of a pill from its top middle clockwise, as far as `part` of it.
fn edge(r: Rect, part: f32) -> Vec<(f32, f32)> {
    let (rad, flat) = (r.h / 2.0, r.w - r.h);
    let bow = std::f32::consts::PI * rad;
    let all = 2.0 * (flat + bow);
    let at = |d: f32| {
        let round = |cx: f32, from: f32, d: f32| { let (s, c) = (from + d / rad).sin_cos(); (cx + rad * s, r.cy() - rad * c) };
        let (l, rr) = (r.x + rad, r.right() - rad);
        match d {
            d if d < flat / 2.0 => (r.cx() + d, r.y),
            d if d < flat / 2.0 + bow => round(rr, 0.0, d - flat / 2.0),
            d if d < flat * 1.5 + bow => (rr - (d - flat / 2.0 - bow), r.bottom()),
            d if d < flat * 1.5 + 2.0 * bow => round(l, std::f32::consts::PI, d - flat * 1.5 - bow),
            d => (l + d - flat * 1.5 - 2.0 * bow, r.y),
        }
    };
    let n = (all * part / 1.5).ceil().max(1.0) as usize;
    (0..=n).map(|i| at((all * part * i as f32 / n as f32).min(all - 0.001))).collect()
}

/// The sizes of the two lines.
fn lines(z: &Sizes) -> (f32, f32) {
    (z.text(12.5, 14.0, 15.0), z.text(10.5, 11.0, 12.5))
}
/// How wide two lines are.
fn words((a, b): &(String, String), z: &Sizes, m: Measure) -> f32 {
    let (v, l) = lines(z);
    m(&still(a), v, SEMIBOLD).max(m(&still(b), l, 400)).ceil()
}
fn put(ui: &Ui, (a, b): &(String, String), x: f32, w: f32, z: &Sizes) {
    let (v, l) = lines(z);
    let cy = ui.p.area().cy();
    ui.text(a, rect(x, cy - l * 0.62, w + 1.0, 0.0), v, SEMIBOLD, ui.t.fg, Align::Left);
    ui.text(b, rect(x, cy + v * 0.6, w + 1.0, 0.0), l, 400, ui.t.fg2, Align::Left);
}
const MOST: f32 = 130.0;
impl New {
    pub fn width(&self, z: &Sizes, m: Measure) -> f32 {
        let (u, gap, (v, _)) = (unit(z), 9.0 * z.gaps, lines(z));
        (2.0 * pad(z) + match self {
            New::Pair(l, None, _) => l.width(z),
            New::Pair(l, Some(w), fixed) => l.width(z) + gap + if *fixed > 0.0 { fixed * u } else { words(w, z, m).min(MOST) },
            New::Word(l, w) => l.width(z) + gap + m(if w.ends_with('%') || w == "Muted" { "100%" } else { "100" }, v, SEMIBOLD).max(m(w, v, SEMIBOLD)).ceil(),
            New::Hours(temp, l, _) => m(&still(temp), 17.0 * u, SEMIBOLD).ceil() + gap + l.len() as f32 * 7.5 * u + 7.0 * u,
            New::Under(_, w, _) => z.icon + gap + m(w, v, SEMIBOLD).ceil().clamp(84.0 * u, MOST),
            New::Care(..) => 86.0 * u,
            New::Kinds(l) => l.len().max(1) as f32 * 30.0 * u - 8.0 * u,
            New::Next(t, w) => m(&still(t), 22.0 * u, 650).ceil() + 19.0 * z.gaps + words(w, z, m).min(MOST),
            New::Day(..) => 24.0 * 4.0 * u,
            New::Places(l) => l.iter().map(|w| words(w, z, m)).sum::<f32>() + 19.0 * z.gaps * l.len().saturating_sub(1) as f32,
            New::Keys(w, l) => w.as_ref().map_or(0.0, |w| words(w, z, m).max(m("88:88", v, SEMIBOLD)) + gap) + l.len() as f32 * KEY * u - 4.0 * u,
            New::Big(a, b, weight, capsule) => m(&still(a), 24.0 * u, *weight).ceil() + if b.is_empty() { 0.0 } else { 5.0 * u + m("PM", 11.0 * u, 650).ceil() } + if *capsule { 20.0 * u } else { 0.0 },
            New::Week(l, _) => l.len() as f32 * 21.0 * u,
            New::Days(l) => l.len() as f32 * 44.0 * u,
            New::Cells(w, n, _, dots) => (*n as f32 * if *dots { 6.0 } else { 9.0 } * u).max(m(&still(w), v, SEMIBOLD).ceil()),
            New::Field(_) => 148.0 * u,
            New::Rates(_) => 14.0 * u + m("888.8 MB/s", z.text(11.0, 12.0, 13.5), SEMIBOLD).ceil(),
        }).ceil()
    }
    fn lead(&self, z: &Sizes, h: f32) -> Option<(&Lead, Rect)> {
        match self {
            New::Pair(l, ..) | New::Word(l, _) => Some((l, rect(pad(z), 0.0, l.width(z), h))),
            _ => None,
        }
    }
    /// Whether this place of the tile is on something to press.
    pub fn key(&self, z: &Sizes, wide: f32, (x, y): (f32, f32)) -> Option<Option<usize>> {
        if let New::Keys(_, l) = self {
            let (u, from) = (unit(z), keys_from(wide, z, l.len()));
            return (0..l.len()).find(|i| (x - from - *i as f32 * KEY * u - 17.0 * u).abs() < KEY * u / 2.0 && (y - z.bar / 2.0).abs() < 20.0 * u).map(Some);
        }
        let (l, r) = self.lead(z, z.bar)?;
        if let Lead::Own(m) = l {
            return m.keys(r, unit(z)).into_iter().find(|k| k.0.contains(x, y)).map(|k| Some(k.1));
        }
        l.button(r, unit(z)).filter(|b| b.contains(x, y)).map(|_| Some(0).filter(|_| *l != Lead::Shuffle(true)))
    }
    /// The slider on the tile, for a finger that pulls it.
    pub fn slider(&self, z: &Sizes) -> Option<Rect> {
        match self.lead(z, z.bar)? {
            (Lead::Slider(..), r) => Some(r),
            (Lead::Own(m), r) => m.slide(r, unit(z)),
            _ => None,
        }
    }
    pub fn paint(&self, ui: &mut Ui, z: &Sizes, own: &Own, hot: Option<usize>) {
        let (a, t, u, gap, x, (v, _)) = (ui.p.area(), ui.t, unit(z), 9.0 * z.gaps, pad(z), lines(z));
        let cy = a.cy();
        let shared = ui.p.shared();
        let m = |s: &str, size: f32, weight: u16| shared.measure(s, size, weight, None).0;
        if let Some((l, r)) = self.lead(z, a.h) {
            if let Lead::Own(m) = l { m.paint(ui, r, u, hot) } else { l.paint(ui, r, u, own, hot.is_some()) }
        }
        let rule = |ui: &Ui, x: f32| ui.p.fill(rect(x, cy - 15.0 * u, 1.0, 30.0 * u), 0.0, t.sep.alpha(t.sep.a * 1.4));
        match self {
            New::Pair(_, None, _) => {}
            New::Pair(l, Some(w), _) => {
                let x = x + l.width(z) + gap;
                put(ui, w, x, a.w - x - pad(z), z);
            }
            New::Word(l, w) => ui.text(w, rect(x + l.width(z) + gap, cy, a.w, 0.0), v, SEMIBOLD, t.fg, Align::Left),
            New::Hours(temp, l, on) => {
                let w = m(&still(temp), 17.0 * u, SEMIBOLD).ceil();
                ui.text(temp, rect(x, cy, w + 1.0, 0.0), 17.0 * u, SEMIBOLD, t.fg, Align::Left);
                let mut x = x + w + gap + 3.0 * u;
                for (i, warm) in l.iter().enumerate() {
                    let k = *warm as f32 / 20.0;
                    let (cool, mild, hot) = (rgb(0x7ab8f5), rgb(0xc9b88a), rgb(0xff9f2e));
                    let c = if k < 0.5 { mix(cool, mild, k * 2.0) } else { mix(mild, hot, k * 2.0 - 1.0) };
                    if i == *on {
                        x += 3.5 * u;
                        ui.p.circle(x, cy, 7.0 * u, t.fg);
                        ui.p.circle(x, cy, 5.4 * u, if t.black { Color::WHITE } else { rgb(0x20283c) });
                        ui.p.circle(x, cy, 4.4 * u, c);
                        x += 3.5 * u;
                    } else {
                        ui.p.circle(x, cy, 2.7 * u, c);
                    }
                    x += 7.5 * u;
                }
            }
            New::Under(icon, w, part) => {
                ui.icon(*icon, x + z.icon / 2.0, cy, z.icon, 2.0, t.fg);
                let x = x + z.icon + gap;
                under(ui, w, rect(x, 0.0, a.w - x - pad(z), a.h), *part as f32 / 100.0, v, u);
            }
            New::Care(p, plugged, stop, level) => {
                let w = a.w - 2.0 * x;
                let say = format!("{p}%");
                ui.text(&say, rect(x, cy - 8.0 * u, w, 0.0), v, SEMIBOLD, t.fg, Align::Left);
                if *plugged {
                    ui.icon(Icon::Zap, x + m(&say, v, SEMIBOLD) + 11.0 * u, cy - 8.0 * u, 12.0 * u, 2.4, level.ink(&t));
                }
                let bar = rect(x, cy + 6.0 * u, w, 6.0 * u);
                ui.p.fill(bar, 3.0 * u, t.track);
                ui.p.fill(rect(bar.x, bar.y, (w * *p as f32 / 100.0).max(bar.h), bar.h), 3.0 * u, level.color(&t));
                if let Some(s) = stop {
                    ui.p.fill(rect(x + w * *s as f32 / 100.0 - 1.2 * u, bar.y - 3.0 * u, 2.4 * u, 12.0 * u), 1.2 * u, t.fg);
                }
            }
            New::Kinds(l) => {
                if l.is_empty() {
                    ui.icon(Icon::History, a.cx(), cy, z.icon, 2.0, t.fg);
                }
                for (i, (icon, n)) in l.iter().enumerate() {
                    let c = x + (11.0 + 30.0 * i as f32) * u;
                    ui.icon(*icon, c, cy - 8.0 * u, 17.0 * u, 2.0, t.fg);
                    ui.text(&if *n > 99 { "99+".into() } else { n.to_string() }, rect(c - 15.0 * u, cy + 11.0 * u, 30.0 * u, 0.0), z.text(10.5, 11.0, 12.5), SEMIBOLD, t.fg, Align::Center);
                }
            }
            New::Next(time, w) => {
                let wide = m(&still(time), 22.0 * u, 650).ceil();
                ui.text(time, rect(x, cy, wide + 1.0, 0.0), 22.0 * u, 650, t.fg, Align::Left);
                rule(ui, x + wide + 9.0 * z.gaps);
                let x = x + wide + 19.0 * z.gaps;
                put(ui, w, x, a.w - x - pad(z), z);
            }
            New::Day(time, half, hour) => {
                let (big, small) = (17.0 * u, z.text(10.5, 10.5, 11.0));
                ui.text(time, rect(x, cy - 8.0 * u, a.w, 0.0), big, 650, t.fg, Align::Left);
                ui.text(half, rect(x + m(time, big, 650) + 4.0 * u, cy - 8.0 * u + (big - small) * 0.36, 40.0, 0.0), small, 650, t.fg, Align::Left);
                for i in 0..24 {
                    let on = i == *hour;
                    let (w, h) = if on { (2.4, 12.0) } else { (1.8, 6.0) };
                    ui.p.fill(rect(x + (i as f32 * 4.0 + 2.0 - w / 2.0) * u, cy + (12.0 - h / 2.0) * u, w * u, h * u), w * u / 2.0, if on { t.fg } else { t.fg.alpha(if i < *hour { 0.62 } else { 0.28 }) });
                }
            }
            New::Places(l) => {
                let mut x = x;
                for (i, one) in l.iter().enumerate() {
                    if i > 0 {
                        rule(ui, x - 10.0 * z.gaps);
                    }
                    let w = words(one, z, &m);
                    put(ui, one, x, w, z);
                    x += w + 19.0 * z.gaps;
                }
            }
            New::Keys(w, l) => {
                if let Some(w) = w {
                    put(ui, w, x, a.w - 2.0 * x, z);
                }
                let from = keys_from(a.w, z, l.len());
                for (i, (icon, on)) in l.iter().enumerate() {
                    round(ui, from + (i as f32 * KEY + 17.0) * u, cy, 34.0 * u, *icon, *on, hot == Some(i));
                }
            }
            New::Big(big, small, weight, capsule) => {
                let (w, x) = (m(&still(big), 24.0 * u, *weight).ceil(), x + if *capsule { 10.0 * u } else { 0.0 });
                if *capsule {
                    let c = rect(pad(z), cy - 18.0 * u, a.w - 2.0 * pad(z), 36.0 * u);
                    ui.p.fill(c, 18.0 * u, t.module_hover);
                }
                ui.text(big, rect(x, cy, w + 1.0, 0.0), 24.0 * u, *weight, t.fg, Align::Left);
                ui.text(small, rect(x + w + 5.0 * u, cy + 4.6 * u, 40.0, 0.0), 11.0 * u, 650, t.fg, Align::Left);
            }
            New::Week(l, on) => for (i, (day, n)) in l.iter().enumerate() {
                let c = x + (i as f32 * 21.0 + 10.5) * u;
                if i == *on {
                    ui.p.circle(c, cy + 7.5 * u, 10.5 * u, t.fill);
                }
                ui.text(&day.to_string(), rect(c - 10.0 * u, cy - 12.0 * u, 20.0 * u, 0.0), 10.0 * u, SEMIBOLD, t.fg2, Align::Center);
                ui.text(&n.to_string(), rect(c - 12.0 * u, cy + 7.5 * u, 24.0 * u, 0.0), 12.0 * u, if i == *on { 700 } else { 500 }, if i == *on { Color::WHITE } else { t.fg }, Align::Center);
            },
            New::Days(l) => for (i, (code, day, warm)) in l.iter().enumerate() {
                let c = rect(x + i as f32 * 44.0 * u, 0.0, 44.0 * u, a.h);
                ui.text(day, rect(c.x, cy - 17.0 * u, c.w, 0.0), 10.5 * u, SEMIBOLD, t.fg2, Align::Center);
                sky::icon(ui.p, *code, true, (c.cx() - 10.0 * u, cy - 10.0 * u, 20.0 * u), Ink::Glossy);
                ui.text(warm, rect(c.x, cy + 18.0 * u, c.w, 0.0), 11.5 * u, SEMIBOLD, t.fg, Align::Center);
            },
            New::Cells(w, n, full, dots) => {
                ui.text(w, rect(x, cy - 8.0 * u, a.w, 0.0), v, SEMIBOLD, t.fg, Align::Left);
                for i in 0..*n {
                    let ink = if i < *full { t.fg } else { t.track };
                    if *dots {
                        ui.p.circle(x + (i as f32 * 6.0 + 2.2) * u, cy + 10.0 * u, 2.1 * u, ink);
                    } else {
                        ui.p.fill(rect(x + i as f32 * 9.0 * u, cy + 6.0 * u, 7.0 * u, 7.0 * u), 2.0 * u, ink);
                    }
                }
            }
            New::Field(say) => {
                let c = rect(x, cy - 17.0 * u, a.w - 2.0 * x, 34.0 * u);
                ui.p.fill(c, c.h / 2.0, t.module_hover);
                ui.p.stroke(c, c.h / 2.0, 0.75, Color::WHITE.alpha(if t.black { 0.5 } else { 0.2 }));
                ui.icon(Icon::Search, c.x + 18.0 * u, cy, 15.0 * u, 2.2, t.fg);
                ui.text(say, rect(c.x + 33.0 * u, cy, c.w, 0.0), v, 400, t.fg2, Align::Left);
            }
            New::Rates(l) => {
                let size = z.text(11.0, 12.0, 13.5);
                for (i, (down, say)) in l.iter().enumerate() {
                    let y = cy + (i as f32 - (l.len() - 1) as f32 / 2.0) * 17.0 * u;
                    ui.icon(if *down { Icon::Down } else { Icon::Upward }, x + 5.0 * u, y, 11.0 * u, 2.8, if *down { t.live } else { t.good_ink });
                    ui.text(say, rect(x + 14.0 * u, y, a.w - 2.0 * x - 14.0 * u, 0.0), size, SEMIBOLD, t.fg, Align::Left);
                }
            }
        }
    }
}
/// From one round button to the next.
const KEY: f32 = 38.0;
/// Where the first of them stands on a tile this wide.
fn keys_from(wide: f32, z: &Sizes, n: usize) -> f32 {
    wide - pad(z) - (n as f32 * KEY - 4.0) * unit(z)
}
/// A round button: lit while what it stands for is on.
fn round(ui: &Ui, x: f32, y: f32, size: f32, icon: Icon, on: bool, hot: bool) {
    let t = ui.t;
    ui.p.circle(x, y, size / 2.0, if on { t.fill } else { t.module_hover });
    if hot {
        ui.p.circle(x, y, size / 2.0, Color::WHITE.alpha(0.14));
    }
    ui.icon(icon, x, y, size * 0.48, 2.1, if on { Color::WHITE } else { t.fg });
}
pub fn bitmap(p: &Pixels) -> std::rc::Rc<Bitmap> {
    Bitmap::new(p.0, p.1, p.2.clone())
}
/// The picture of a file, or its icon on a plain square.
pub fn file(ui: &mut Ui, c: Rect, icon: Icon, pic: &Option<Arc<Pixels>>, radius: f32) {
    let t = ui.t;
    match pic {
        Some(p) => ui.p.image(&bitmap(p), c, radius, 1.0),
        None => {
            ui.p.fill(c, radius, t.over);
            ui.p.fill(c, radius, t.track);
            ui.icon(icon, c.cx(), c.cy(), c.w * 0.5, 2.0, t.fg);
        }
    }
}
/// Words over a line that is filled so far.
pub fn under(ui: &Ui, w: &str, r: Rect, part: f32, size: f32, u: f32) {
    ui.text(w, rect(r.x, r.cy() - 5.0 * u, r.w, 0.0), size, SEMIBOLD, ui.t.fg, Align::Left);
    let bar = rect(r.x, r.cy() + 9.0 * u, r.w, 3.0 * u);
    ui.p.fill(bar, 1.5 * u, ui.t.track);
    if part > 0.0 {
        ui.p.fill(rect(bar.x, bar.y, (bar.w * part.min(1.0)).max(bar.h), bar.h), 1.5 * u, ui.t.fg);
    }
}
fn mix(a: Color, b: Color, k: f32) -> Color {
    let c = |a: f32, b: f32| a + (b - a) * k;
    Color { r: c(a.r, b.r), g: c(a.g, b.g), b: c(a.b, b.b), a: 1.0 }
}
/// Three colours a picture is made of: those with most of it, each clearly another one.
/// The colour a picture is remembered by, soft enough for buttons; nothing for a grey one (main/accent.js).
pub fn tint(b: &Bitmap) -> Option<Color> {
    let (mut bins, mut n) = ([(0.0f32, 0.0f32); 24], 0);
    for p in b.bgra.chunks_exact(4) {
        let (h, s, l) = crate::kit::hsl_of(rgb((p[2] as u32) << 16 | (p[1] as u32) << 8 | p[0] as u32));
        let w = s * (1.0 - (l - 0.5).abs() * 1.4);
        if (0.12..=0.92).contains(&l) && s >= 0.18 && w > 0.0 {
            let b = &mut bins[(h * 4.0) as usize % 24];
            (b.0, b.1, n) = (b.0 + w, b.1 + s * w, n + 1);
        }
    }
    if n * 100 < b.bgra.len() {
        return None; // (under 4 in 100)
    }
    let near = |k: usize| bins[(k + 23) % 24].0 * 0.5 + bins[k].0 + bins[(k + 1) % 24].0 * 0.5;
    let k = (0..24).max_by(|a, b| near(*a).total_cmp(&near(*b)))?;
    Some(crate::kit::hsl((k as f32 + 0.5) / 4.0, (bins[k].1 / bins[k].0.max(0.001)).clamp(0.32, 0.62), 0.55))
}
pub fn colors(b: &Bitmap) -> [Color; 3] {
    let mut bins = vec![[0u32; 4]; 512];
    for p in b.bgra.chunks_exact(4) {
        let n = &mut bins[(p[2] as usize >> 5) << 6 | (p[1] as usize >> 5) << 3 | p[0] as usize >> 5];
        for (n, v) in n.iter_mut().zip([p[2] as u32, p[1] as u32, p[0] as u32, 1]) {
            *n += v;
        }
    }
    bins.sort_by_key(|n| std::cmp::Reverse(n[3]));
    let all: Vec<Color> = bins.iter().filter(|n| n[3] > 0).map(|n| Color { r: (n[0] / n[3]) as f32 / 255.0, g: (n[1] / n[3]) as f32 / 255.0, b: (n[2] / n[3]) as f32 / 255.0, a: 1.0 }).collect();
    let far = |a: &Color, b: &Color| (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs();
    let mut out: Vec<Color> = Vec::new();
    for apart in [0.45, 0.2, 0.0] {
        for c in &all {
            if out.len() < 3 && out.iter().all(|o| far(o, c) > apart) {
                out.push(*c);
            }
        }
    }
    out.resize(3, all.first().copied().unwrap_or(Color::BLACK));
    [out[0], out[1], out[2]]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_comes_next() {
        let t = |d, h, m| SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: d, wHour: h, wMinute: m, ..Default::default() };
        let e = |title: &str, date: &str, time: &str| Event { id: serde_json::Value::Null, title: title.into(), date: date.into(), time: time.into(), cal: String::new() };
        let l = [e("Trip", "2026-12-30", ""), e("Dentist", "2026-12-26", "10:20"), e("Old", "2026-12-26", "08:00"), e("Party", "2026-12-27", "20:00")];
        let say = |l: &[Event], t: &SYSTEMTIME| { let (a, b) = next(l, t); format!("{a} {b}") };
        assert_eq!(say(&l, &t(26, 9, 55)), "Dentist in 25 min");
        assert_eq!(say(&l, &t(26, 7, 0)), "Old in 1 h");
        assert_eq!(say(&l, &t(26, 10, 20)), "Dentist now");
        assert_eq!(say(&l, &t(26, 11, 0)), "Party tomorrow");
        assert_eq!(say(&l, &t(28, 11, 0)), "Trip in 2 days");
        assert_eq!(say(&l, &t(30, 11, 0)), "Trip today");
        assert_eq!(say(&l, &t(31, 11, 0)), "Nothing next calendar");
    }
    #[test]
    fn far_away() {
        // (half past eight in the evening in London in summer is 1:00 the next day in Delhi)
        let utc = |m| SYSTEMTIME { wYear: 2026, wMonth: m, wDay: 15, wHour: 19, wMinute: 30, ..Default::default() };
        let at = |c, m| far(c, &utc(m)).map(|t| (t.wDay, t.wHour, t.wMinute));
        assert_eq!([at("London", 7), at("London", 1), at("Delhi", 7), at("Atlantis", 7)], [Some((15, 20, 30)), Some((15, 19, 30)), Some((16, 1, 0)), None]);
        assert!(CITIES.iter().all(|c| far(c.0, &utc(3)).is_some()));
    }
    #[test]
    fn round_the_edge() {
        let r = rect(10.0, 10.0, 90.0, 40.0);
        let near = |a: Option<&(f32, f32)>, b: (f32, f32)| a.is_some_and(|a| (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1);
        assert!(near(edge(r, 0.5).first(), (55.0, 10.0)) && near(edge(r, 0.5).last(), (55.0, 50.0)));
        assert!(near(edge(r, 0.25).last(), (100.0, 30.0)) && near(edge(r, 1.0).last(), (55.0, 10.0)));
        assert!(edge(r, 1.0).iter().all(|p| p.0 >= 9.99 && p.0 <= 100.01 && p.1 >= 9.99 && p.1 <= 50.01));
    }
    #[test]
    fn three_colours() {
        let px = |n: usize, c: [u8; 4]| c.repeat(n);
        let b = Bitmap::new(10, 10, [px(60, [200, 40, 30, 255]), px(5, [205, 45, 35, 255]), px(25, [20, 120, 240, 255]), px(10, [20, 20, 20, 255])].concat());
        let c = colors(&b);
        assert!(c[0].b > 0.7 && c[1].r > 0.9 && c[2].r < 0.1, "{c:?}");
        assert_eq!(colors(&Bitmap::new(1, 1, vec![0, 0, 255, 255]))[2].r, 1.0);
    }
}
