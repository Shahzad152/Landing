//! The widgets as they stand on the dock: what each shows now, how wide it is, and its drawing (widgets/*.js, tile()).
use crate::extra::Extra;
use crate::keys::LEVELS;
use crate::kit::{Icon, Tone, Ui, SEMIBOLD, SM, XS};
use crate::media;
use crate::recents::Pixels;
use crate::sense::{self, Battery, Now, Sound, CPU, GPU, RAM};
use crate::sky::{self, Ink};
use crate::win::{What, Widget};
use crate::{extra, looks, side, tray, walls, Sizes};
use smooth_compose::{Align, Bitmap, Painter};
use smooth_shapes::color::Color;
use smooth_shapes::rect;
use std::rc::Rc;
use std::sync::Arc;
use windows::Win32::Foundation::SYSTEMTIME;

/// What a widget draws; the same again needs no drawing.
#[derive(Clone, PartialEq, Debug)]
pub enum Face {
    Apps,
    Clock { hm: String, sec: String, half: &'static str, date: String },
    /// How many of five dots, too much or not, and the number, for each part.
    System([(usize, bool, Option<u32>); 3]),
    /// Its icon, whether that is dimmed (what it stands for is off), and the words beside it.
    Icon(Icon, bool, Option<(String, String)>),
    /// How many of five dots, in which colour, charging, and the number.
    Battery(usize, Level, bool, Option<u8>),
    /// The weather's code and whether it is day; and what it is, where, and how warm.
    Sky(u32, bool, Option<(String, String, String)>),
    /// Another look; how many files are new and whether some are on their way; and the button under the pointer.
    New(looks::New, usize, bool, Option<usize>),
    /// The newest files: a picture of each or its icon, how many are new, and whether some are on their way.
    Recents(Vec<(Icon, Option<Arc<Pixels>>)>, usize, bool),
    /// The tray's icons on the dock, and its arrow.
    Tray(tray::Shown),
    /// What plays, or nothing at all.
    Media(media::Tile),
    Gone,
    /// The desktop, small.
    Wall,
    Line,
    /// The plus of an empty pill.
    Plus,
    /// One on a dock at the side, and what is written under it.
    Side(Box<Face>, String),
}
impl Face {
    /// The pointer is on this button or icon of it.
    pub fn point(&mut self, key: Option<usize>) {
        match self {
            Face::Media(m) => m.hot = key,
            Face::Tray(s) => s.hot = key,
            Face::New(_, _, _, hot) => *hot = key,
            _ => {}
        }
    }
    /// What can be pressed at this place of the tile; `Some(None)`: not now.
    pub fn key(&self, z: &Sizes, wide: f32, at: (f32, f32)) -> Option<Option<usize>> {
        match self {
            Face::Media(m) => m.key(z, wide, at),
            Face::Tray(s) => s.at(z, at).map(Some),
            Face::New(n, ..) => n.key(z, wide, at),
            _ => None,
        }
    }
}
/// What the dock itself knows of its look.
#[derive(Clone)]
pub struct Own {
    pub line: Color,
    /// The apps on the dock, for its pictures in Settings; Start has none.
    pub apps: Vec<Option<Rc<Bitmap>>>,
    pub wall: Option<Rc<Bitmap>>,
    /// And three of its colours.
    pub colors: [Color; 3],
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level {
    Good,
    Warn,
    Bad,
}
impl Level {
    pub fn color(self, t: &Tone) -> Color {
        match self {
            Level::Good => t.good,
            Level::Warn => t.warn,
            Level::Bad => t.hot,
        }
    }
    /// For the thin bolt.
    pub fn ink(self, t: &Tone) -> Color {
        if self == Level::Good { t.good_ink } else { self.color(t) }
    }
}
pub fn level(b: &Battery) -> Level {
    if b.plugged || b.percent > 30 { Level::Good } else if b.percent > 15 { Level::Warn } else { Level::Bad }
}
pub fn volume_icon(s: &Sound) -> Icon {
    if s.muted || s.level <= 0.0 { Icon::Mute } else if s.level < 50.0 { Icon::Quiet } else { Icon::Loud }
}
/// "Speakers (Realtek(R) Audio)" is "Speakers", made by "Realtek(R) Audio".
pub fn device(name: &str) -> (&str, &str) {
    match name.split_once(" (") {
        Some((n, by)) if name.ends_with(')') => (n, &by[..by.len() - 1]),
        _ => (name, ""),
    }
}
/// "2h 5m", "3m 20s", "12m".
pub fn span(sec: u64) -> String {
    let (h, m, s) = (sec / 3600, sec % 3600 / 60, sec % 60);
    match (h, m) {
        (0, 0) => format!("{s}s"),
        (0, 1..=9) if s > 0 => format!("{m}m {s}s"),
        (0, _) => format!("{m}m"),
        _ => format!("{h}h {m}m"),
    }
}

pub fn face(w: &Widget, now: &Now, h24: bool, t: &SYSTEMTIME, kept: &looks::Kept) -> Face {
    if let Some(n) = looks::face(w, now, h24, t, kept) {
        let files = w.what == What::Recents;
        return Face::New(n, if files { now.recents.top().1 } else { 0 }, files && now.recents.coming() > 0, None);
    }
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"];
    match w.what {
        What::Apps | What::Open => Face::Apps,
        What::Clock => Face::Clock {
            hm: if h24 { format!("{:02}:{:02}", t.wHour, t.wMinute) } else { format!("{}:{:02}", (t.wHour + 11) % 12 + 1, t.wMinute) },
            sec: format!(":{:02}", t.wSecond),
            half: if h24 { "" } else if t.wHour < 12 { "AM" } else { "PM" },
            date: format!("{} {} {}", DAYS[t.wDayOfWeek as usize % 7], t.wDay, MONTHS[(t.wMonth as usize + 11) % 12]),
        },
        What::System => Face::System([CPU, RAM, GPU].map(|i| {
            let p = now.last(i).unwrap_or(0.0);
            // (any use at all lights the first)
            (if p > 0.0 { ((p / 20.0).round() as usize).max(1) } else { 0 }, p >= 90.0, w.num.then_some(p as u32))
        })),
        What::Volume => match &now.sound {
            Some(Some(s)) => Face::Icon(volume_icon(s), false, w.num.then(|| (if s.muted { "Muted".into() } else { format!("{}%", s.level.round()) }, device(&s.device).0.to_string()))),
            Some(None) => Face::Icon(Icon::Mute, false, w.num.then(|| (String::new(), "No output".into()))),
            None => Face::Icon(Icon::Loud, false, None),
        },
        What::Battery => match &now.battery {
            Some(Some(b)) => Face::Battery((b.percent as usize).div_ceil(20), level(b), b.plugged, w.num.then_some(b.percent)),
            Some(None) => Face::Icon(Icon::Zap, false, None),
            None => Face::Battery(0, Level::Good, false, None),
        },
        What::Keys => {
            let (level, dim) = match &now.keys {
                Some(Some(k)) => (LEVELS[k.level as usize & 3], k.level == 0),
                Some(None) => ("n/a", true),
                None => ("–", false),
            };
            Face::Icon(Icon::Keyboard, dim, w.num.then(|| (level.into(), "Keyboard light".into())))
        }
        What::Weather => {
            let s = now.weather.sky.as_deref();
            let (temp, cond, place) = s.map_or(("–°".into(), "Weather", if now.weather.failed { "Offline" } else { "" }), sky::words);
            Face::Sky(s.map_or(2, |s| s.code), s.is_none_or(|s| s.day), w.num.then(|| (cond.into(), place.into(), temp)))
        }
        What::Walls => Face::Wall,
        What::Recents => {
            let (four, new) = now.recents.top();
            Face::Recents(four, new, now.recents.coming() > 0)
        }
        What::Media => now.media.tile(w.num, w.look).map_or(Face::Gone, Face::Media),
        What::Tray => Face::Tray(tray::Shown::new(w.look, &w.tray, tray::now().as_deref())),
        What::Line => Face::Line,
        What::Pill => Face::Plus,
        What::Extra(k) => extra::face(k, w, now, h24, t),
    }
}
/// The label while the pointer rests on a widget that shows no words of its own.
pub fn tip(w: &Widget, now: &Now) -> Option<String> {
    if w.look == 0 && w.num && looks::counts(w) {
        return None;
    }
    match w.what {
        What::Apps | What::Open | What::Clock | What::Line => None,
        What::Extra(k) => extra::tip(k, w.look, now),
        What::System => {
            let l: Vec<_> = [("CPU", CPU), ("RAM", RAM), ("GPU", GPU)].iter().filter_map(|(n, i)| Some(format!("{n} {}%", now.last(*i)?))).collect();
            let mode = Some(extra::sign(Extra::Mode, now).2).filter(|_| looks::with_mode(w));
            Some(l.into_iter().chain(mode).collect::<Vec<_>>().join(" · ")).filter(|l| !l.is_empty())
        }
        What::Volume => Some(match now.sound.as_ref()? {
            Some(s) => format!("{} · {}", if s.muted { "Muted".into() } else { format!("{}%", s.level.round()) }, if s.device.is_empty() { "Sound" } else { device(&s.device).0 }),
            None => "No output".into(),
        }),
        What::Battery => Some(match now.battery.as_ref()? {
            Some(b) => format!("{}% · {}", b.percent, if b.plugged { if !b.charging && b.percent < 100 { "Plugged in".into() } else { "Charging".into() } } else if b.left > 0 { span(b.left as u64) } else { "Battery".to_string() }),
            None => "Mains power".into(),
        }),
        What::Keys => Some(now.keys.as_ref()?.as_ref().map_or("Keyboard light · not available".into(), |k| format!("Keyboard light · {}", LEVELS[k.level as usize & 3]))),
        What::Weather => match &now.weather.sky {
            Some(s) => { let (temp, cond, place) = sky::words(s); Some([temp.as_str(), cond, place].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")) }
            None => now.weather.failed.then(|| "Weather unavailable".into()),
        },
        What::Walls if w.look == 4 && walls::failed() => Some("Couldn't get a new picture".into()),
        What::Walls => Some("Wallpapers".into()),
        What::Pill => Some("Add a widget".into()),
        What::Media => Some(now.media.tip()),
        What::Tray => Some("Background apps".into()),
        What::Recents => Some(match (now.recents.coming(), now.recents.newest()) {
            (0, Some(n)) => format!("Recents · {n}"),
            (0, None) => "Recents".into(),
            (n, _) => format!("Downloading {n}…"),
        }),
    }
}

/// Text of `size` and `weight`: how wide.
pub type Measure<'a> = &'a dyn Fn(&str, f32, u16) -> f32;
const NAMES: [&str; 3] = ["CPU", "RAM", "GPU"];
/// The text sizes of the clock: hours, seconds, AM; and the date.
fn clock(z: &Sizes) -> (f32, f32, f32, f32) {
    (z.text(19.0, 23.0, 26.0), z.text(12.5, 15.0, 17.0), z.text(10.5, 10.5, 10.5), 11.0)
}
/// The System tile: how large its dots are drawn, its padding, its names' size, a column's width.
fn dots(z: &Sizes, num: bool, m: Measure) -> (f32, f32, f32, f32) {
    let (k, name) = (z.zoom(0.86, 1.0, 1.14), z.text(10.0, 10.0, 11.4));
    let number = if num { 7.0 * k + m("88", name, SEMIBOLD).ceil() } else { 4.0 * k };
    (k, 7.0 * z.pad, name, NAMES.iter().map(|n| m(n, name, SEMIBOLD).ceil()).fold(number, f32::max))
}
pub fn width(f: &Face, z: &Sizes, m: Measure) -> f32 {
    match f {
        Face::Apps => 0.0, // (its icons say)
        Face::Clock { hm, half, date, .. } => {
            let (big, mid, small, day) = clock(z);
            let half = if half.is_empty() { 0.0 } else { 5.0 + m("PM", small, 650).ceil() };
            (m(eights(hm), big, 650).ceil() + 1.0 + m(":88", mid, SEMIBOLD).ceil() + half).max(m(date, day, 400).ceil()) + 2.0 * z.clock_pad
        }
        Face::System(l) => {
            let (k, pad, _, col) = dots(z, l[0].2.is_some(), m);
            (2.0 * pad + 3.0 * col + 18.0 * k).ceil()
        }
        Face::Icon(_, _, words) => {
            let words = words.as_ref().map_or(0.0, |(v, l)| {
                let label = if z.small && !v.is_empty() { 0.0 } else { m(l, z.text(10.5, 11.0, 12.5), 400).ceil() };
                // (the widest number keeps its place, so the dock stands still)
                8.0 * z.gaps + m("100%", z.text(12.5, 14.0, 15.0), SEMIBOLD).max(m(v, z.text(12.5, 14.0, 15.0), SEMIBOLD)).ceil().max(label)
            });
            20.0 * z.pad + z.icon + words
        }
        Face::Battery(_, _, bolt, num) => 20.0 * z.pad + 51.0 + if *bolt { 16.0 } else { 0.0 } + num.map_or(0.0, |_| 6.0 + m("100%", SM, SEMIBOLD).ceil()),
        Face::Sky(_, _, None) => 20.0 * z.pad + z.zoom(24.0, 28.0, 32.0),
        Face::Sky(_, _, Some(w)) => {
            let (big, pic, words) = weather(z, w, m);
            (25.0 * z.pad + words + 18.0 * z.gaps + m(&w.2, big, 250) + pic - 3.0).ceil()
        }
        Face::Wall => 20.0 * z.pad + wall(z).0,
        Face::Recents(..) => 20.0 * z.pad + z.zoom(28.0, 34.0, 40.0),
        Face::Media(s) => media::width(s, z),
        Face::New(n, ..) => n.width(z, m),
        Face::Tray(s) => s.width(z, m),
        Face::Gone => 0.0,
        Face::Line => 13.0,
        Face::Plus => z.app,
        Face::Side(f, say) => side::tall(f, say, z), // (its length: it is as wide as the dock)
    }
}
/// The widest such time, so the seconds stand still.
fn eights(hm: &str) -> &'static str {
    if hm.len() < 5 { "8:88" } else { "88:88" }
}
/// The desktop's small picture.
pub fn wall(z: &Sizes) -> (f32, f32) {
    (z.zoom(27.0, 32.0, 37.0), z.zoom(17.0, 20.0, 23.0))
}
/// The full weather tile: the sizes of the temperature and the picture, and how wide the words are.
fn weather(z: &Sizes, w: &(String, String, String), m: Measure) -> (f32, f32, f32) {
    (z.text(21.0, 25.0, 28.0), z.zoom(24.0, 28.0, 32.0), m(&w.0, SM, SEMIBOLD).max(m(&w.1, XS, 400)).ceil().min(92.0))
}
pub fn paint(f: &Face, z: &Sizes, t: Tone, own: &Own, p: &mut Painter) {
    let a = p.area();
    let (h, shared) = (a.h, p.shared());
    let m = |s: &str, size: f32, weight: u16| shared.measure(s, size, weight, None).0;
    let mut ui = Ui { p, t, hits: vec![], hot: None, down: None, keys: false, focus: None };
    match f {
        Face::Apps => {}
        Face::Clock { hm, sec, half, date } => {
            // "9:55 :18 AM" over "Tue 20 Oct". (The two lines together sit in the middle.)
            let ((big, mid, small, day), pad) = (clock(z), z.clock_pad);
            let up = (h - big - 3.0 - day * 1.1) / 2.0;
            let base = up + big / 2.0;
            let (w, w_sec) = (m(eights(hm), big, 650).ceil(), m(":88", mid, SEMIBOLD).ceil());
            ui.text(hm, rect(pad, base, w, 0.0), big, 650, t.fg, Align::Left);
            ui.text(sec, rect(pad + w + 1.0, base + (big - mid) * 0.36, w_sec, 0.0), mid, SEMIBOLD, t.fg3, Align::Left);
            ui.text(half, rect(pad + w + 1.0 + w_sec + 5.0, base + (big - small) * 0.36, 40.0, 0.0), small, 650, t.fg, Align::Left);
            ui.text(date, rect(pad, up + big + 3.0 + day * 0.55, a.w, 0.0), day, 400, t.fg2, Align::Left);
        }
        Face::System(parts) => {
            let (k, pad, name, col) = dots(z, parts[0].2.is_some(), &m);
            let up = (h - 28.0 * k - name * 1.1) / 2.0;
            for (i, (n, hot, num)) in parts.iter().enumerate() {
                let x = pad + i as f32 * (col + 9.0 * k);
                let color = if *hot { t.hot } else { [t.live, t.good, t.warn][i] };
                let wide = if num.is_some() { 7.0 * k + m("88", name, SEMIBOLD) } else { 4.0 * k };
                let left = x + (col - wide) / 2.0 + 2.0 * k;
                for d in 0..5 {
                    ui.p.circle(left, up + (24.0 - 5.5 * d as f32) * k, 2.0 * k, if d < *n { color } else { t.track });
                }
                if let Some(v) = num {
                    ui.text(&v.to_string(), rect(left + 5.0 * k, up + 26.0 * k - name * 0.6, 40.0, 0.0), name, SEMIBOLD, t.fg, Align::Left);
                }
                ui.text(NAMES[i], rect(x - 4.0, up + 28.0 * k + name * 0.55, col + 8.0, 0.0), name, SEMIBOLD, t.fg.alpha(t.fg.a * 0.8), Align::Center);
            }
        }
        Face::Icon(icon, dim, words) => {
            let x = 10.0 * z.pad;
            ui.icon(*icon, x + z.icon / 2.0, h / 2.0, z.icon, 2.0, if *dim { t.fg.alpha(t.fg.a * 0.5) } else { t.fg });
            if let Some((v, l)) = words {
                let (x, vs, ls) = (x + z.icon + 8.0 * z.gaps, z.text(12.5, 14.0, 15.0), z.text(10.5, 11.0, 12.5));
                let one = v.is_empty() || z.small;
                ui.text(v, rect(x, h / 2.0 - if one { 0.0 } else { ls * 0.6 }, a.w, 0.0), vs, SEMIBOLD, t.fg, Align::Left);
                if v.is_empty() || !z.small {
                    ui.text(l, rect(x, h / 2.0 + if one { 0.0 } else { vs * 0.6 }, a.w, 0.0), ls, 400, t.fg2, Align::Left);
                }
            }
        }
        Face::Battery(n, level, bolt, num) => {
            let mut x = 10.0 * z.pad;
            for d in 0..5 {
                ui.p.circle(x + 3.5 + d as f32 * 11.0, h / 2.0, 3.5, if d < *n { level.color(&t) } else { t.track });
            }
            x += 57.0;
            if *bolt {
                ui.icon(Icon::Zap, x + 6.0, h / 2.0, 12.0, 2.4, level.ink(&t));
                x += 16.0;
            }
            if let Some(v) = num {
                ui.text(&format!("{v}%"), rect(x, h / 2.0, 60.0, 0.0), SM, SEMIBOLD, t.fg, Align::Left);
            }
        }
        Face::Sky(code, day, words) => {
            let r = rect(0.0, 8.0, a.w, h - 16.0);
            let radius = (z.radius - 8.0).max(6.0);
            sky::coat(ui.p, r, radius, &t, *code, *day);
            ui.p.clip(rect(r.x, r.y, r.w, radius * 0.6));
            ui.p.stroke(r, radius, 1.0, Color::WHITE.alpha(0.22));
            ui.p.unclip();
            let pic = z.zoom(24.0, 28.0, 32.0);
            let Some(w) = words else { return sky::icon(ui.p, *code, *day, ((a.w - pic) / 2.0, (h - pic) / 2.0, pic), Ink::Glossy) };
            let (big, pic, wide) = weather(z, w, &m);
            let x = 13.0 * z.pad;
            let up = if w.1.is_empty() { 0.0 } else { 7.5 };
            ui.text(&w.0, rect(x, h / 2.0 - up, wide + 1.0, 0.0), SM, SEMIBOLD, Color::WHITE, Align::Left);
            ui.text(&w.1, rect(x, h / 2.0 + 8.0, wide + 1.0, 0.0), XS, 400, Color::WHITE.alpha(0.88), Align::Left);
            let (x, temp) = (x + wide + 9.0 * z.gaps + 2.0, m(&w.2, big, 250));
            ui.text(&w.2, rect(x, h / 2.0 - 1.0, temp + 2.0, 0.0), big, 250, Color::WHITE, Align::Left);
            sky::icon(ui.p, *code, *day, (x + temp + 9.0 * z.gaps - 3.0, (h - pic) / 2.0, pic), Ink::Glossy);
        }
        Face::Wall => {
            let (w, tall) = wall(z);
            let r = a.center(w, tall);
            let radius = z.zoom(5.0, 6.0, 7.0);
            for (more, dark) in [(2.0, 0.06), (1.0, 0.1)] {
                ui.p.fill(r.inset(-more, -more).offset(0.0, 1.0), radius + more, Color::BLACK.alpha(dark));
            }
            if let Some(b) = &own.wall {
                ui.p.image(b, r, radius, 1.0);
            }
            ui.p.stroke(r, radius, 1.0, Color::WHITE.alpha(0.22));
        }
        Face::Recents(four, new, busy) => {
            let all = z.zoom(28.0, 34.0, 40.0);
            let (r, one) = (a.center(all, all), (all - 3.0) / 2.0);
            for i in 0..4 {
                let c = rect(r.x + (i % 2) as f32 * (one + 3.0), r.y + (i / 2) as f32 * (one + 3.0), one, one);
                match four.get(i) {
                    Some((_, Some(p))) => {
                        if t.black { ui.p.fill(c, 4.0, t.track) } // (a white page is seen on light glass)
                        ui.p.image(&Bitmap::new(p.0, p.1, p.2.clone()), c, 4.0, 1.0);
                    }
                    other => {
                        ui.p.fill(c, 4.0, t.track);
                        if let Some((icon, _)) = other {
                            ui.icon(*icon, c.cx(), c.cy(), 9.0, 2.4, t.fg2);
                        }
                    }
                }
            }
            badge(&mut ui, *new, *busy);
        }
        Face::New(n, new, busy, hot) => {
            n.paint(&mut ui, z, own, *hot);
            badge(&mut ui, *new, *busy);
        }
        Face::Media(s) => media::tile(&mut ui, s, z),
        Face::Tray(s) => s.paint(&mut ui, z),
        Face::Side(f, say) => side::paint(f, say, z, own, &mut ui),
        Face::Gone => {}
        Face::Plus => ui.icon(Icon::Plus, a.w / 2.0, h / 2.0, z.icon, 2.2, t.fg2),
        Face::Line => ui.p.fill(rect(6.0, (h - 36.0) / 2.0, 1.0, 36.0), 0.0, own.line),
    }
}
/// How many files are new, and whether some are on their way.
fn badge(ui: &mut Ui, new: usize, busy: bool) {
    let a = ui.p.area();
    if new > 0 {
        let say = if new > 9 { "9+".into() } else { new.to_string() };
        let w = (ui.p.measure(&say, 10.0, 700) + 7.0).max(15.0);
        let b = rect(a.w - 3.0 - w, 10.0, w, 15.0);
        ui.p.fill(b, 7.5, ui.t.fill);
        ui.text(&say, b, 10.0, 700, Color::WHITE, Align::Center);
    }
    if busy {
        let (x, y) = (a.w - 10.5, a.h - 17.5);
        ui.p.circle(x, y, 7.5, ui.t.fill);
        ui.icon(Icon::Down, x, y, 10.0, 3.0, Color::WHITE);
    }
}
/// What the open panel of this widget needs read.
pub fn more(w: What) -> sense::More {
    match w {
        What::System => sense::More::System,
        What::Battery => sense::More::Battery,
        What::Volume | What::Media => sense::More::Sound,
        What::Keys => sense::More::Keys,
        What::Extra(Extra::Quick | Extra::Output) => sense::More::Sound,
        What::Extra(k) if k.is_load() => sense::More::System,
        _ => sense::More::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_what_it_is() {
        assert_eq!((device("Speakers (Realtek(R) Audio)"), device("Beoplay")), (("Speakers", "Realtek(R) Audio"), ("Beoplay", "")));
        assert_eq!([span(7500), span(200), span(720), span(42), span(60)], ["2h 5m", "3m 20s", "12m", "42s", "1m"]);
        let b = |percent, plugged, charging, left| Some(Some(Battery { percent, plugged, charging, left }));
        let w = Widget::of;
        let mut now = Now { battery: b(80, true, false, 0), sound: Some(Some(Sound { level: 0.0, muted: false, device: "Speakers (X)".into() })), ..Default::default() };
        now.log = [vec![1.0], vec![58.0], vec![91.0]];
        let t = SYSTEMTIME::default();
        let kept = looks::Kept { events: vec![], light: Color::WHITE };
        let face = |w: &Widget, now: &Now, h24, t: &SYSTEMTIME| face(w, now, h24, t, &kept);
        assert_eq!(tip(&w(What::Battery, false), &now).as_deref(), Some("80% · Plugged in"));
        assert_eq!(face(&w(What::Battery, false), &now, false, &t), Face::Battery(4, Level::Good, true, None));
        now.battery = b(15, false, false, 3720);
        assert_eq!(tip(&w(What::Battery, false), &now).as_deref(), Some("15% · 1h 2m"));
        assert_eq!(face(&w(What::Battery, true), &now, false, &t), Face::Battery(1, Level::Bad, false, Some(15)));
        assert_eq!(face(&w(What::System, false), &now, false, &t), Face::System([(1, false, None), (3, false, None), (5, true, None)]));
        assert_eq!(tip(&w(What::System, false), &now).as_deref(), Some("CPU 1% · RAM 58% · GPU 91%"));
        now.keys = Some(Some(sense::Keys { level: 0, rgb: true }));
        assert_eq!((face(&w(What::Keys, false), &now, false, &t), tip(&w(What::Keys, false), &now).as_deref()), (Face::Icon(Icon::Keyboard, true, None), Some("Keyboard light · Off")));
        assert_eq!((face(&w(What::Weather, true), &now, false, &t), tip(&w(What::Weather, false), &now)), (Face::Sky(2, true, Some(("Weather".into(), String::new(), "–°".into()))), None));
        assert_eq!((face(&w(What::Volume, false), &now, false, &t), tip(&w(What::Volume, false), &now).as_deref()), (Face::Icon(Icon::Mute, false, None), Some("0% · Speakers")));
    }
}
