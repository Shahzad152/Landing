//! The panels of the smaller widgets (extra.rs), all from the parts of kit.rs.
use crate::extra::{self, along, clips, gadget_icon, lap, picked, rate, Extra, Run, DAYS};
use crate::hub::{self, Do, Hub, Net, Safety};
use crate::kit::*;
use crate::looks::{far, whole};
use crate::panels::{bytes, Act, SLIDER};
use crate::sense::Now;
use crate::tiles::{device, volume_icon};
use crate::win::{self, What, Widget};
use crate::{dock, scan, start, sum};
use smooth_compose::{Align, TextStyle};
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;

const FIRST: usize = 3;
const SECOND: usize = 4;
/// The second slider: how loud it is.
const LOUD: usize = 5;
const TOGGLE: usize = 6;
const PART: usize = 7;
const FIELD: usize = 8;
const ENTER: usize = 9;
const KEY: usize = 40;
const ROW: usize = 100;
const WIDE: f32 = 320.0;
/// The most rows a list has.
const MOST: usize = 6;
const PAGES: [(&str, Icon, &str); 4] = [("Night light", Icon::Moon, "ms-settings:nightlight"), ("Airplane", Icon::Plane, "ms-settings:network-airplanemode"), ("Screenshot", Icon::Camera, "ms-screenclip:"), ("Settings", Icon::Settings, "ms-settings:")];
const POWER: [(&str, Icon, win::Power); 5] = [("Lock", Icon::Lock, win::Power::Lock), ("Sleep", Icon::Moon, win::Power::Sleep), ("Sign out", Icon::Leave, win::Power::SignOut), ("Restart", Icon::Undo, win::Power::Restart), ("Shut down", Icon::Power, win::Power::ShutDown)];
const PAD: [&str; 20] = ["C", "(", ")", "÷", "7", "8", "9", "×", "4", "5", "6", "−", "1", "2", "3", "+", "0", ".", "%", "="];
const TOGGLES: [Extra; 6] = [Extra::Wifi, Extra::Blue, Extra::Dark, Extra::Dnd, Extra::Awake, Extra::Mic];

#[derive(Default)]
pub struct Card {
    /// Nothing: the panel is one of the large ones.
    pub kind: Option<Extra>,
    w: Option<Widget>,
    /// A password or a sum.
    field: Field,
    /// The network whose password is asked for, or the drive that is looked through; the row that asks whether it is meant.
    asks: Option<String>,
    sure: Option<usize>,
}
fn run(f: impl FnOnce() + 'static) -> Option<Act> {
    Some(Act::Do(Box::new(f)))
}
fn list_height(n: usize, one: f32) -> f32 {
    n.clamp(1, MOST) as f32 * one
}
impl Card {
    pub fn new(of: What, what: What, w: &Widget) -> Card {
        let kind = if let What::Extra(k) = of { Some(k) } else { None };
        debug_assert!(kind.is_none() || of == what);
        Card { kind, w: Some(w.clone()), ..Default::default() }
    }
    fn towns(&self) -> &[String] {
        self.w.as_ref().map_or(&[], |w| &w.towns)
    }
    /// Its size, and the largest it can get.
    pub fn size(&self, now: &Now) -> ((f32, f32), (f32, f32)) {
        let h = &now.hub;
        let foot = 14.0 + 34.0 + 16.0;
        let (a, most) = match self.kind {
            Some(Extra::Wifi) => {
                let on = matches!(&h.wifi, Some(Some(w)) if w.on);
                let more = if self.asks.is_some() { 44.0 } else { 0.0 } + if h.joins.as_ref().is_some_and(|j| j.1.is_some()) { 22.0 } else { 0.0 };
                (68.0 + if on { list_height(h.nets.as_ref().map_or(1, |n| n.len()), 46.0) + more } else { 46.0 } + foot, 68.0 + MOST as f32 * 46.0 + 66.0 + foot)
            }
            Some(Extra::Blue) => (68.0 + list_height(if h.blue == Some(Some(true)) { h.gadgets.len() } else { 1 }, 46.0) + foot, 68.0 + MOST as f32 * 46.0 + foot),
            Some(Extra::Quick) => (426.0, 426.0),
            Some(Extra::Bright | Extra::Mic) => (68.0 + 42.0 + foot, 174.0),
            Some(Extra::World) => (68.0 + self.towns().len() as f32 * 46.0 + foot, 68.0 + MOST as f32 * 46.0 + foot),
            Some(Extra::Day) => (68.0 + 4.0 * 46.0 + 16.0, 268.0),
            Some(Extra::Watch) => { let n = Run::now().laps.len().min(MOST); (192.0 + if n > 0 { 10.0 + n as f32 * 34.0 } else { 0.0 }, 192.0 + 10.0 + MOST as f32 * 34.0) }
            Some(Extra::Air) => (246.0, 246.0),
            Some(Extra::Disk) if self.asks.is_some() => (68.0 + 34.0 + MOST as f32 * 44.0 + foot, 68.0 + MOST as f32 * 58.0 + foot),
            Some(Extra::Disk) => (68.0 + list_height(h.disks.len(), 58.0) + foot, 68.0 + MOST as f32 * 58.0 + foot),
            Some(Extra::Net) => (68.0 + 62.0 + 8.0 + 96.0 + foot, 298.0),
            Some(Extra::Clip) => (68.0 + if self.record() { list_height(clips().len(), 40.0) + foot } else { 78.0 + 16.0 }, 68.0 + MOST as f32 * 40.0 + foot),
            Some(Extra::Sums) => (68.0 + 58.0 + 10.0 + 5.0 * 44.0 + 12.0, 368.0),
            Some(Extra::Pick) => (68.0 + 34.0 + 14.0 + if picked().is_empty() { 34.0 } else { picked().len().div_ceil(6) as f32 * 62.0 } + 12.0, 252.0),
            Some(Extra::Mode) => (68.0 + 86.0 + foot, 218.0),
            _ => (68.0 + POWER.len() as f32 * 42.0 + 16.0, 294.0),
        };
        ((WIDE, a), (WIDE, most.max(a)))
    }
    fn record(&self) -> bool {
        self.w.as_ref().is_some_and(|w| w.record)
    }
    /// The field that is typed in, and what Enter does.
    pub fn typed(&mut self) -> Option<(&mut Field, usize)> {
        match self.kind {
            Some(Extra::Wifi) if self.asks.is_some() => Some((&mut self.field, ENTER)),
            Some(Extra::Sums) => Some((&mut self.field, ENTER)),
            _ => None,
        }
    }
    /// What is asked for goes first, then the panel.
    pub fn back(&mut self) -> bool {
        self.asks.take().is_some() || self.sure.take().is_some()
    }
    pub fn slides(id: usize) -> bool {
        id == SLIDER || id == LOUD || id == crate::keys::SHADE
    }
    /// What this slider stands for; nothing: how loud it is.
    pub fn slider(&self, id: usize) -> Option<Extra> {
        if id == LOUD { None } else if self.kind == Some(Extra::Mic) { Some(Extra::Mic) } else { Some(Extra::Bright) }
    }

    pub fn act(&mut self, id: usize, now: &Now) -> Option<Act> {
        let (k, h) = (self.kind?, &now.hub);
        let open = |p: &'static str| Some(Act::Open(p));
        let was = self.sure.take();
        match (k, id) {
            (Extra::Wifi | Extra::Blue, TOGGLE) => { self.asks = None; run(move || extra::flip(k)) }
            (Extra::Wifi, PART) => run(|| hub::act(Do::Part)),
            (Extra::Wifi, FIRST) => open("ms-settings:network-wifi"),
            (Extra::Wifi, ENTER) => {
                let (name, word) = (self.asks.clone()?, self.field.text.iter().collect::<String>());
                (word.chars().count() >= 8).then_some(())?; // (Windows takes no shorter ones)
                (self.asks, self.field) = (None, Field::default());
                run(move || hub::act(Do::Join(name, word)))
            }
            (Extra::Wifi, i) if i >= ROW => {
                let n = h.nets.as_ref()?.get(i - ROW)?;
                match n.safety {
                    _ if n.on => return None,
                    _ if n.known => {}
                    Safety::Open => {}
                    Safety::Password(_) => {
                        (self.asks, self.field) = (Some(n.name.clone()).filter(|n| self.asks.as_ref() != Some(n)), Field::default());
                        return Some(Act::Again);
                    }
                    Safety::Else => return open("ms-settings:network-wifi"),
                }
                let name = n.name.clone();
                self.asks = None;
                run(move || hub::act(Do::Join(name, String::new())))
            }
            (Extra::Blue, FIRST) => open("ms-settings:bluetooth"),
            (Extra::Blue, i) if i >= ROW => {
                let g = h.gadgets.get(i - ROW)?;
                let (at, on) = (g.at?, !g.on);
                run(move || hub::act(Do::Link(at, on)))
            }
            (Extra::Quick, i) if (KEY..KEY + PAGES.len()).contains(&i) => open(PAGES[i - KEY].2),
            (Extra::Quick, i) if (ROW..ROW + TOGGLES.len()).contains(&i) => run(move || extra::flip(TOGGLES[i - ROW])),
            (Extra::Quick, PART) => Some(Act::Mute),
            (Extra::Bright, FIRST) => open("ms-settings:display"),
            (Extra::Bright, SECOND) => open("ms-settings:nightlight"),
            (Extra::Mic, PART) => run(|| extra::flip(Extra::Mic)),
            (Extra::Mic, FIRST) => open("ms-settings:sound"),
            (Extra::Mic, SECOND) => open("ms-settings:privacy-microphone"),
            (Extra::World, FIRST) => Some(Act::Setup),
            (Extra::Watch, i @ 40..=42) => run(move || Run::act(i - KEY)),
            (Extra::Disk, TOGGLE) => { self.asks = None; scan::stop(); Some(Act::Again) }
            (Extra::Disk, SECOND) => {
                let d = self.drive()?;
                run(move || { dock(|k| scan::start(d, k.input)); })
            }
            (Extra::Disk, FIRST) if self.asks.is_some() => {
                let d = self.drive()?;
                Some(Act::Close(Box::new(move || extra::ask(&format!("{d}:\\")))))
            }
            (Extra::Disk, i) if i >= ROW && self.asks.is_some() => {
                let d = self.drive()?;
                let (name, dir, _) = scan::of(d)?.items.get(i - ROW)?.clone();
                let p = scan::root(d).join(name).to_string_lossy().into_owned();
                Some(Act::Close(Box::new(move || if dir { extra::ask(&p) } else { win::show(&p) })))
            }
            (Extra::Disk, FIRST) => open("ms-settings:storagesense"),
            (Extra::Disk, i) if i >= ROW => {
                let letter = h.disks.get(i - ROW)?.letter;
                self.asks = Some(letter.into());
                if scan::fresh(letter) { Some(Act::Again) } else { run(move || { dock(|k| scan::start(letter, k.input)); }) }
            }
            (Extra::Net, FIRST) => open("ms-settings:network-status"),
            (Extra::Net, SECOND) => open("ms-settings:datausage"),
            (Extra::Clip, TOGGLE) => {
                let w = self.w.as_mut()?;
                w.record = !w.record;
                let w = w.clone();
                run(move || {
                    extra::copied(w.record);
                    if let Err(e) = win::set(&w, "record", w.record.into()) {
                        eprintln!("clipboard: {e}");
                    }
                })
            }
            (Extra::Clip, FIRST) => { extra::forget(); Some(Act::Again) }
            (Extra::Clip, i) if i >= ROW => {
                let s = clips().get(i - ROW)?.0.clone();
                Some(Act::Close(Box::new(move || { if let Err(e) = win::copy_text(&s) { eprintln!("copy: {e}") } })))
            }
            (Extra::Sums, ENTER) => self.key("="),
            (Extra::Sums, PART) => { let s = self.result()?; run(move || { if let Err(e) = win::copy_text(&s) { eprintln!("copy: {e}") } }) }
            (Extra::Sums, i) if (KEY..KEY + PAD.len()).contains(&i) => self.key(PAD[i - KEY]),
            (Extra::Pick, FIRST) => Some(Act::Close(Box::new(pick))),
            (Extra::Pick, i) if i >= ROW => { let s = picked().get(i - ROW)?.hex(); self.sure = Some(i - ROW); run(move || { if let Err(e) = win::copy_text(&s) { eprintln!("copy: {e}") } }) }
            (Extra::Mode, FIRST) => open("ms-settings:powersleep"),
            (Extra::Mode, i) if (ROW..ROW + 3).contains(&i) => run(move || hub::act(Do::Mode((i - ROW) as u8))),
            (Extra::Power, i) if (ROW..ROW + POWER.len()).contains(&i) => {
                let i = i - ROW;
                // (what closes programs asks first)
                if i > 1 && was != Some(i) {
                    self.sure = Some(i);
                    return Some(Act::Again);
                }
                Some(Act::Close(Box::new(move || win::power(POWER[i].2))))
            }
            _ => None,
        }
    }
    /// The drive that is looked through.
    fn drive(&self) -> Option<char> {
        self.asks.as_ref()?.chars().next()
    }
    fn result(&self) -> Option<String> {
        sum::answer(&self.field.value()).map(|v| sum::text(v, ""))
    }
    fn key(&mut self, k: &str) -> Option<Act> {
        match k {
            "C" => self.field = Field::default(),
            "=" => {
                let text: Vec<char> = self.result()?.chars().collect();
                self.field = Field { at: text.len(), text };
            }
            k => k.chars().for_each(|c| self.field.edit(Edit::Type(c))),
        }
        Some(Act::Again)
    }

    pub fn paint(&self, ui: &mut Ui, now: &Now, h24: bool) {
        let Some(k) = self.kind else { return };
        let (h, (name, icon)) = (&now.hub, k.title());
        match k {
            Extra::Wifi => self.wifi(ui, h),
            Extra::Blue => blue(ui, h),
            Extra::Quick => quick(ui, now),
            Extra::Bright => {
                let v = h.bright.flatten();
                ui.head(WIDE, icon, name, if h.bright == Some(None) { "This screen can't be dimmed from here" } else { "The screen of this PC" });
                level(ui, SLIDER, 68.0, None, icon, v.map(|v| v as f32), false);
                two(ui, 124.0, (Icon::Monitor, "Display settings"), (Icon::Moon, "Night light"));
            }
            Extra::Mic => {
                let m = h.mic.as_ref().and_then(|m| m.as_ref());
                ui.head(WIDE, icon, name, m.map_or("No microphone", |m| device(&m.2).0));
                level(ui, SLIDER, 68.0, Some(PART), if m.is_none_or(|m| m.1) { Icon::NoMic } else { Icon::Mic }, m.map(|m| m.0 as f32), m.is_some_and(|m| m.1));
                two(ui, 124.0, (Icon::Settings, "Sound settings"), (Icon::Shield, "Who may listen"));
            }
            Extra::World => {
                let (here, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
                ui.head(WIDE, icon, name, &format!("Here it is {}", whole(&here, h24)));
                let n = self.towns().len();
                ui.group(rect(16.0, 68.0, 288.0, n as f32 * 46.0));
                for (i, c) in self.towns().iter().enumerate() {
                    let r = line_of(ui, 68.0, i, 46.0);
                    let Some(t) = far(c, &utc) else { continue };
                    let day = if t.wDayOfWeek == here.wDayOfWeek { "Today" } else if t.wDayOfWeek == (here.wDayOfWeek + 1) % 7 { "Tomorrow" } else { "Yesterday" };
                    let light = (6..18).contains(&t.wHour);
                    two_lines(ui, r, if light { Icon::Sun } else { Icon::Moon }, light, c, day);
                    ui.text(&whole(&t, h24), rect(r.x, r.y, r.w - 14.0, r.h), LG, SEMIBOLD, ui.t.fg, Align::Right);
                }
                ui.action(FIRST, rect(16.0, 68.0 + n as f32 * 46.0 + 14.0, 288.0, 34.0), Icon::Settings, "Choose cities");
            }
            Extra::Day => {
                let t = unsafe { GetLocalTime() };
                ui.head(WIDE, icon, "Progress", &format!("{} {}", DAYS[t.wDayOfWeek as usize % 7], t.wDay));
                ui.group(rect(16.0, 68.0, 288.0, 184.0));
                for (i, (v, left)) in along(&t).into_iter().enumerate() {
                    let r = line_of(ui, 68.0, i, 46.0);
                    ui.text(["Today", "This week", "This month", "This year"][i], rect(r.x + 14.0, r.y + 7.0, 100.0, 18.0), SM, SEMIBOLD, ui.t.fg, Align::Left);
                    ui.text(&format!("{v}% · {left}"), rect(r.x + 14.0, r.y + 7.0, r.w - 28.0, 18.0), XS, REGULAR, ui.t.fg2, Align::Right);
                    bar(ui, rect(r.x + 14.0, r.y + 31.0, r.w - 28.0, 5.0), v, ui.t.live);
                }
            }
            Extra::Watch => {
                let r = Run::now();
                let (ms, on) = (r.ms(), r.start > 0);
                ui.head(WIDE, icon, name, if on { "Running" } else if ms > 0 { "Paused" } else { "Ready" });
                ui.text(&lap(ms, !on), rect(16.0, 68.0, 288.0, 54.0), 40.0, 300, ui.t.fg, Align::Center);
                let w = (288.0 - 16.0) / 3.0;
                for (i, (id, icon, say)) in [(1, Icon::Undo, "Reset"), (2, Icon::Flag, "Lap"), (0, if on { Icon::Pause } else { Icon::Play }, if on { "Pause" } else if ms > 0 { "Go on" } else { "Start" })].into_iter().enumerate() {
                    ui.action(KEY + id, rect(16.0 + i as f32 * (w + 8.0), 136.0, w, 36.0), icon, say);
                }
                let n = r.laps.len().min(MOST);
                if n > 0 {
                    ui.group(rect(16.0, 186.0, 288.0, n as f32 * 34.0));
                }
                for (i, l) in r.laps.iter().take(n).enumerate() {
                    let row = line_of(ui, 186.0, i, 34.0);
                    let row = row.inset(14.0, 0.0);
                    ui.text(&format!("Lap {}", r.laps.len() - i), row, SM, SEMIBOLD, ui.t.fg, Align::Left);
                    ui.text(&format!("+{}", lap(l - r.laps.get(i + 1).unwrap_or(&0), true)), row, SM, REGULAR, ui.t.fg2, Align::Center);
                    ui.text(&lap(*l, true), row, SM, SEMIBOLD, ui.t.fg, Align::Right);
                }
            }
            Extra::Air => {
                let sky = now.weather.sky.as_deref();
                let q = sky.and_then(|s| s.air.as_ref());
                ui.head(WIDE, icon, name, sky.map_or("", |s| &s.place));
                ui.group(rect(16.0, 68.0, 288.0, 80.0));
                let v = q.map_or(0, |q| q.index);
                let ink = if v <= 50 { ui.t.good } else if v <= 100 { ui.t.warn } else { ui.t.hot };
                ui.text(&q.map_or("–".into(), |q| q.index.to_string()), rect(32.0, 76.0, 90.0, 44.0), 32.0, HEAVY, ui.t.fg, Align::Left);
                ui.text(q.map_or(if now.weather.failed { "Couldn't be read" } else { "Asking…" }, |q| q.word()), rect(110.0, 80.0, 180.0, 20.0), MD, SEMIBOLD, ui.t.fg, Align::Left);
                ui.text("Air quality index (US)", rect(110.0, 99.0, 180.0, 16.0), XS, REGULAR, ui.t.fg2, Align::Left);
                bar(ui, rect(32.0, 128.0, 256.0, 6.0), (v / 3).min(100) as u8, ink);
                let w = (288.0 - 24.0) / 4.0;
                for (i, name) in ["PM2.5", "PM10", "Ozone", "NO₂"].into_iter().enumerate() {
                    let r = rect(16.0 + i as f32 * (w + 8.0), 156.0, w, 56.0);
                    ui.group(r);
                    ui.text(&q.map_or("–".into(), |q| format!("{:.0}", q.parts[i])), rect(r.x, r.y + 8.0, r.w, 24.0), LG, BOLD, ui.t.fg, Align::Center);
                    ui.text(name, rect(r.x, r.y + 32.0, r.w, 16.0), XS, REGULAR, ui.t.fg2, Align::Center);
                }
                ui.text("Micrograms in a cubic metre of air", rect(16.0, 218.0, 288.0, 16.0), XS, REGULAR, ui.t.fg2, Align::Center);
            }
            Extra::Disk if self.asks.is_some() => {
                let Some((c, d)) = self.drive().and_then(|c| Some((c, h.disks.iter().find(|d| d.letter == c)?))) else { return };
                let (used, s) = (d.all - d.free, scan::of(c).unwrap_or_default());
                let busy = s.ready.is_none();
                ui.head(WIDE, icon, &format!("Drive {c}:"), &format!("{} used, {} free", bytes(used, 0), bytes(d.free, 0)));
                ui.button(TOGGLE, rect(WIDE - 16.0 - 30.0, 20.0, 30.0, 30.0), Icon::Left, 15.0);
                bar(ui, rect(16.0, 70.0, 288.0, 6.0), d.full(), if d.full() >= 95 { ui.t.hot } else { ui.t.live });
                let say = if !busy && used.saturating_sub(s.sum) > used / 50 { format!("Windows keeps {} more out of reach", bytes(used - s.sum, 0)) } else if !busy { "What takes the most room".into() } else if s.all == 0 { "Looking…".into() } else { format!("{} of {} folders, now {}", s.done, s.all, s.at) };
                ui.text(&say, rect(18.0, 80.0, 284.0, 18.0), XS, REGULAR, ui.t.fg2, Align::Left);
                ui.group(rect(16.0, 102.0, 288.0, MOST as f32 * 44.0));
                for (i, (name, dir, size)) in s.items.iter().filter(|i| i.2 > 0).take(MOST).enumerate() {
                    let r = line_of(ui, 102.0, i, 44.0);
                    press(ui, ROW + i, r);
                    ui.icon(if *dir { Icon::Folder } else { Icon::File }, r.x + 22.0, r.y + 18.0, 15.0, 2.0, ui.t.fg2);
                    ui.text(name, rect(r.x + 40.0, r.y + 8.0, 160.0, 18.0), SM, MEDIUM, ui.t.fg, Align::Left);
                    ui.text(&bytes(*size, 1), rect(r.right() - 94.0, r.y + 8.0, 80.0, 18.0), SM, REGULAR, ui.t.fg2, Align::Right);
                    bar(ui, rect(r.x + 40.0, r.y + 31.0, r.w - 54.0, 3.0), (*size as f64 / used.max(1) as f64 * 100.0).min(100.0) as u8, ui.t.live);
                }
                let y = 102.0 + MOST as f32 * 44.0 + 14.0;
                ui.action(SECOND, rect(16.0, y, 140.0, 34.0), Icon::Undo, "Look again");
                ui.action(FIRST, rect(164.0, y, 140.0, 34.0), Icon::Open, "Open");
            }
            Extra::Disk => {
                ui.head(WIDE, icon, name, &format!("{} free", bytes(h.disks.iter().map(|d| d.free).sum(), 0)));
                let g = list_height(h.disks.len(), 58.0);
                ui.group(rect(16.0, 68.0, 288.0, g));
                for (i, d) in h.disks.iter().take(MOST).enumerate() {
                    let r = line_of(ui, 68.0, i, 58.0);
                    press(ui, ROW + i, r);
                    ui.text(&format!("Drive {}:", d.letter), rect(r.x + 14.0, r.y + 8.0, 120.0, 18.0), SM, SEMIBOLD, ui.t.fg, Align::Left);
                    ui.text(&format!("{} free of {}", bytes(d.free, 0), bytes(d.all, 0)), rect(r.x + 14.0, r.y + 8.0, r.w - 28.0, 18.0), XS, REGULAR, ui.t.fg2, Align::Right);
                    let v = d.full();
                    bar(ui, rect(r.x + 14.0, r.y + 36.0, r.w - 28.0, 6.0), v, if v >= 95 { ui.t.hot } else if v >= 85 { ui.t.warn } else { ui.t.live });
                }
                ui.action(FIRST, rect(16.0, 68.0 + g + 14.0, 288.0, 34.0), Icon::Trash, "Free up space");
            }
            Extra::Net => {
                let f = h.flow.unwrap_or_default();
                ui.head(WIDE, icon, name, h.wifi.as_ref().and_then(|w| w.as_ref()).and_then(|w| w.name.as_deref()).unwrap_or("The last minute"));
                for (i, (say, v, icon, ink)) in [("Download", f.0, Icon::Down, ui.t.live), ("Upload", f.1, Icon::Upward, ui.t.good_ink)].into_iter().enumerate() {
                    let r = rect(16.0 + i as f32 * 148.0, 68.0, 140.0, 62.0);
                    ui.group(r);
                    ui.icon(icon, r.x + 20.0, r.y + 18.0, 13.0, 2.6, ink);
                    ui.text(say, rect(r.x + 32.0, r.y + 9.0, 100.0, 18.0), XS, REGULAR, ui.t.fg2, Align::Left);
                    ui.text(&rate(v), rect(r.x + 13.0, r.y + 30.0, 124.0, 22.0), LG, BOLD, ui.t.fg, Align::Left);
                }
                let r = rect(16.0, 138.0, 288.0, 96.0);
                ui.group(r);
                if h.flows.len() < 2 {
                    ui.text("Collecting…", r, SM, REGULAR, ui.t.fg2, Align::Center);
                } else {
                    let top = h.flows.iter().map(|f| f.0.max(f.1)).max().unwrap_or(1).max(50_000) as f32 * 1.1;
                    let c = r.inset(10.0, 10.0);
                    ui.p.chart(c, &h.flows.iter().map(|f| f.0 as f32 / top).collect::<Vec<_>>(), 2.0, ui.t.live, true);
                    ui.p.chart(c, &h.flows.iter().map(|f| f.1 as f32 / top).collect::<Vec<_>>(), 2.0, ui.t.good, false);
                }
                two(ui, 248.0, (Icon::Settings, "Network settings"), (Icon::Activity, "Data usage"));
            }
            Extra::Clip => self.clip(ui),
            Extra::Sums => self.sums(ui),
            Extra::Pick => {
                let l = picked();
                ui.head(WIDE, icon, name, self.sure.map_or("A click copies its code".into(), |i| l.get(i).map_or(String::new(), |c| format!("{} copied", c.hex()))).as_str());
                ui.action(FIRST, rect(16.0, 68.0, 288.0, 34.0), Icon::Pipette, "Pick a colour on the screen");
                if l.is_empty() {
                    ui.text("The last twelve are kept here", rect(16.0, 116.0, 288.0, 34.0), SM, REGULAR, ui.t.fg2, Align::Center);
                }
                for (i, c) in l.iter().enumerate() {
                    let r = rect(16.0 + (i % 6) as f32 * 49.0, 116.0 + (i / 6) as f32 * 62.0, 43.0, 56.0);
                    let id = ROW + i;
                    if ui.is_hot(id) {
                        ui.p.fill(r.inset(-2.0, -2.0), 10.0, ui.t.module_hover);
                    }
                    let s = rect(r.x + 4.0, r.y + 2.0, 35.0, 35.0);
                    ui.p.fill(s, 9.0, *c);
                    ui.p.stroke(s, 9.0, 0.75, ui.t.track);
                    ui.text(c.hex().trim_start_matches('#'), rect(r.x - 4.0, r.y + 39.0, r.w + 8.0, 15.0), 9.5, MEDIUM, ui.t.fg2, Align::Center);
                    ui.ring(id, r, 9.0);
                    ui.hit(id, r);
                }
            }
            Extra::Mode => {
                let m = h.mode.as_ref().and_then(|m| m.as_ref());
                let asus = m.is_some_and(|m| m.asus);
                ui.head(WIDE, icon, name, if m.is_none() { "Not available" } else if asus { "The same switch as Fn+F5" } else { "Windows' power mode" });
                let w = (288.0 - 16.0) / 3.0;
                let l = if asus { ["Silent", "Performance", "Turbo"] } else { ["Efficiency", "Balanced", "Performance"] };
                for (i, (icon, say)) in [Icon::Leaf, Icon::Gauge, Icon::Turbo].into_iter().zip(l).enumerate() {
                    choice(ui, ROW + i, rect(16.0 + i as f32 * (w + 8.0), 68.0, w, 86.0), icon, say, m.is_some_and(|m| m.on as usize == i));
                }
                ui.action(FIRST, rect(16.0, 168.0, 288.0, 34.0), Icon::Settings, "Power settings");
            }
            _ => {
                ui.head(WIDE, icon, name, &format!("On for {}", crate::tiles::span(crate::sense::up() / 60 * 60)));
                ui.group(rect(16.0, 68.0, 288.0, POWER.len() as f32 * 42.0));
                for (i, (say, icon, _)) in POWER.into_iter().enumerate() {
                    let r = line_of(ui, 68.0, i, 42.0);
                    press(ui, ROW + i, r);
                    let sure = self.sure == Some(i);
                    ui.icon(icon, r.x + 24.0, r.cy(), 16.0, 2.1, if sure { ui.t.bad } else { ui.t.fg });
                    let say = if sure { format!("{say}? Press once more") } else { say.into() };
                    ui.text(&say, rect(r.x + 46.0, r.y, 230.0, r.h), MD, if sure { SEMIBOLD } else { MEDIUM }, if sure { ui.t.bad } else { ui.t.fg }, Align::Left);
                }
            }
        }
    }
    fn wifi(&self, ui: &mut Ui, h: &Hub) {
        let w = h.wifi.as_ref().and_then(|w| w.as_ref());
        let on = w.is_some_and(|w| w.on);
        ui.head(WIDE - 50.0, if on { Icon::Wifi } else { Icon::Offline }, "Wi-Fi", w.map_or("No adapter", |w| w.name.as_deref().unwrap_or(if w.on { "Not connected" } else { "Off" })));
        switch(ui, on, w.is_some());
        let mut y = 68.0;
        let none: Vec<Net> = vec![];
        let l = h.nets.as_ref().filter(|_| on).unwrap_or(&none);
        let tall = self.size_of_list(h, l.len());
        ui.group(rect(16.0, y, 288.0, tall));
        if l.is_empty() {
            ui.text(if !on { "Wi-Fi is off" } else if h.nets.is_some() { "No networks around" } else { "Looking…" }, rect(16.0, y, 288.0, 46.0), SM, REGULAR, ui.t.fg2, Align::Center);
        }
        for (i, n) in l.iter().take(MOST).enumerate() {
            let r = rect(16.0, y, 288.0, 46.0);
            if i > 0 {
                ui.line(r.x + 46.0, r.y, r.w - 60.0);
            }
            if !n.on {
                press(ui, ROW + i, r);
            }
            let joins = h.joins.as_ref().filter(|j| j.0 == n.name);
            let sub = match joins {
                Some((_, None)) => "Connecting…".into(),
                _ if n.on => w.filter(|w| w.speed > 0).map_or("Connected".into(), |w| format!("Connected · {} Mbit/s", w.speed)),
                _ if n.known => "Saved".into(),
                _ => match n.safety { Safety::Open => "Open to everyone", Safety::Password(_) => "With a password", Safety::Else => "With a sign-in" }.to_string(),
            };
            two_lines(ui, r, Icon::Wifi, n.on, &n.name, &sub);
            if n.on {
                ui.link(PART, r.right() - 6.0, r.cy(), "Disconnect", None);
            } else {
                // (four bars say how strong it is)
                for b in 0..4 {
                    let tall = 4.0 + 3.0 * b as f32;
                    ui.p.fill(rect(r.right() - 34.0 + 5.0 * b as f32, r.cy() + 7.0 - tall, 3.0, tall), 1.0, if n.signal as usize > b * 25 { ui.t.fg } else { ui.t.track });
                }
                if !n.known && n.safety != Safety::Open {
                    ui.icon(Icon::Lock, r.right() - 48.0, r.cy(), 11.0, 2.4, ui.t.fg2);
                }
            }
            y += 46.0;
            if self.asks.as_ref() == Some(&n.name) {
                // (what is typed is not shown to those who look over the shoulder)
                let dots = Field { text: vec!['•'; self.field.text.len()], at: self.field.at };
                ui.focus = Some(FIELD);
                ui.field(FIELD, rect(r.x + 14.0, y, 176.0, 32.0), &dots, "Password", false);
                ui.action(ENTER, rect(r.right() - 12.0 - 80.0, y, 80.0, 32.0), Icon::Check, "Join");
                y += 44.0;
            }
            if let Some((_, Some(why))) = joins {
                ui.text(why, rect(r.x + 46.0, y - 4.0, r.w - 56.0, 18.0), XS, MEDIUM, ui.t.bad, Align::Left);
                y += 22.0;
            }
        }
        ui.action(FIRST, rect(16.0, 68.0 + tall + 14.0, 288.0, 34.0), Icon::Settings, "Wi-Fi settings");
    }
    fn size_of_list(&self, h: &Hub, n: usize) -> f32 {
        list_height(n, 46.0) + if self.asks.is_some() && n > 0 { 44.0 } else { 0.0 } + if n > 0 && h.joins.as_ref().is_some_and(|j| j.1.is_some()) { 22.0 } else { 0.0 }
    }
    fn clip(&self, ui: &mut Ui) {
        let (on, l) = (self.record(), clips());
        ui.head(WIDE - 50.0, Icon::Paste, "Clipboard", if on { "A click copies it again" } else { "Nothing is kept" });
        switch(ui, on, true);
        if !on {
            let r = rect(16.0, 68.0, 288.0, 78.0);
            ui.group(r);
            ui.p.text("Turned on, the last 25 texts you copy are kept here: in memory only, never on the disk. What password managers copy is left out.", r.inset(14.0, 13.0), TextStyle { size: SM, weight: REGULAR, align: Align::Left, color: ui.t.fg2, wrap: true });
            return;
        }
        let g = list_height(l.len(), 40.0);
        ui.group(rect(16.0, 68.0, 288.0, g));
        if l.is_empty() {
            ui.text("Copy some text and it shows up here", rect(16.0, 68.0, 288.0, 40.0), SM, REGULAR, ui.t.fg2, Align::Center);
        }
        for (i, (s, at)) in l.iter().take(MOST).enumerate() {
            let r = line_of(ui, 68.0, i, 40.0);
            press(ui, ROW + i, r);
            let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
            let icon = if s.trim().starts_with("http") { Icon::Link } else { Icon::Text };
            ui.icon(icon, r.x + 23.0, r.cy(), 14.0, 2.1, ui.t.fg2);
            ui.text(&one, rect(r.x + 42.0, r.y, r.w - 104.0, r.h), SM, MEDIUM, ui.t.fg, Align::Left);
            ui.text(&start::ago(*at), rect(r.right() - 62.0, r.y, 48.0, r.h), XS, REGULAR, ui.t.fg2, Align::Right);
        }
        ui.action(FIRST, rect(16.0, 68.0 + g + 14.0, 288.0, 34.0), Icon::Trash, "Forget them all");
    }
    fn sums(&self, ui: &mut Ui) {
        ui.head(WIDE, Icon::Sums, "Calculator", "Type, or press the keys");
        let r = rect(16.0, 68.0, 288.0, 58.0);
        ui.p.fill(r, 16.0, ui.t.well);
        ui.focus = Some(FIELD);
        ui.typed(FIELD, rect(r.x + 14.0, r.y + 5.0, r.w - 28.0, 26.0), &self.field, "0", LG);
        let is = sum::answer(&self.field.value()).map(|v| sum::text(v, " "));
        if let Some(is) = is {
            ui.link(PART, r.right() - 4.0, r.bottom() - 15.0, "Copy", None);
            ui.text(&format!("= {is}"), rect(r.x + 14.0, r.y + 31.0, r.w - 70.0, 22.0), LG, BOLD, ui.t.fg, Align::Left);
        }
        let w = (288.0 - 18.0) / 4.0;
        for (i, k) in PAD.into_iter().enumerate() {
            let (c, id) = (rect(16.0 + (i % 4) as f32 * (w + 6.0), 136.0 + (i / 4) as f32 * 44.0, w, 38.0), KEY + i);
            let sign = i % 4 == 3;
            let at = if ui.down == Some(id) { c.center(c.w * 0.96, c.h * 0.96) } else { c };
            ui.p.fill(at, 12.0, if i == 19 { ui.t.fill } else if ui.is_hot(id) || sign { ui.t.module_hover } else { ui.t.module });
            if ui.is_hot(id) && (sign || i == 19) {
                ui.p.fill(at, 12.0, Color::WHITE.alpha(0.12));
            }
            ui.text(k, c, LG, if sign || i < 4 { SEMIBOLD } else { MEDIUM }, if i == 19 { Color::WHITE } else { ui.t.fg }, Align::Center);
            ui.ring(id, c, 12.0);
            ui.hit(id, c);
        }
    }
}
/// The row number `i` of a group, with the line over it.
fn line_of(ui: &Ui, y: f32, i: usize, tall: f32) -> Rect {
    let r = rect(16.0, y + i as f32 * tall, 288.0, tall);
    if i > 0 {
        ui.line(r.x + 14.0, r.y, r.w - 28.0);
    }
    r
}
fn press(ui: &mut Ui, id: usize, r: Rect) {
    let in_ = r.inset(4.0, 3.0);
    if ui.is_hot(id) {
        ui.p.fill(in_, 12.0, ui.t.module_hover);
    }
    ui.ring(id, in_, 12.0);
    ui.hit(id, r);
}
fn two_lines(ui: &Ui, r: Rect, icon: Icon, on: bool, a: &str, b: &str) {
    let c = rect(r.x + 12.0, r.cy() - 12.0, 24.0, 24.0);
    ui.p.fill(c, 8.0, if on { ui.t.accent.alpha(0.16) } else { ui.t.module_hover });
    ui.icon(icon, c.cx(), c.cy(), 14.0, 2.1, if on { ui.t.accent } else { ui.t.fg2 });
    ui.text(a, rect(r.x + 46.0, r.y + 6.0, r.w - 130.0, 18.0), SM, if on { SEMIBOLD } else { MEDIUM }, ui.t.fg, Align::Left);
    ui.text(b, rect(r.x + 46.0, r.y + 23.0, r.w - 130.0, 16.0), XS, REGULAR, ui.t.fg2, Align::Left);
}
fn bar(ui: &Ui, r: Rect, v: u8, ink: Color) {
    ui.p.fill(r, r.h / 2.0, ui.t.track);
    ui.p.fill(rect(r.x, r.y, (r.w * v as f32 / 100.0).max(r.h), r.h), r.h / 2.0, ink);
}
/// The switch in the head of a panel.
fn switch(ui: &mut Ui, on: bool, can: bool) {
    let r = rect(WIDE - 16.0 - 42.0, 20.0, 46.0, 30.0);
    ui.toggle(WIDE - 16.0, 35.0, on);
    ui.ring(TOGGLE, r, 13.0);
    if can {
        ui.hit(TOGGLE, r);
    }
}
fn two(ui: &mut Ui, y: f32, a: (Icon, &str), b: (Icon, &str)) {
    ui.action(FIRST, rect(16.0, y, 140.0, 34.0), a.0, a.1);
    ui.action(SECOND, rect(164.0, y, 140.0, 34.0), b.0, b.1);
}
/// A slider with its icon in it, which can be a button of its own.
fn level(ui: &mut Ui, id: usize, y: f32, press: Option<usize>, icon: Icon, v: Option<f32>, off: bool) {
    let r = rect(16.0, y, 288.0, 42.0);
    ui.slider(id, r, v.unwrap_or(0.0) / 100.0, if off { ui.t.fg.alpha(0.28) } else { ui.t.light });
    let b = rect(r.x + 6.0, r.y + 6.0, 30.0, 30.0);
    if let Some(p) = press {
        if ui.is_hot(p) {
            ui.p.fill(b, 15.0, Color::WHITE.alpha(0.22));
        }
        ui.ring(p, b, 15.0);
        ui.hit(p, b);
    }
    ui.icon(icon, b.cx(), b.cy(), 17.0, 2.2, ui.t.fg);
    ui.text(&v.map_or("–".into(), |v| if off { "Muted".into() } else { format!("{}%", v.round()) }), rect(r.x, r.y, r.w - 14.0, r.h), SM, SEMIBOLD, ui.t.fg, Align::Right);
}
/// One of a few large buttons, one of them on.
fn choice(ui: &mut Ui, id: usize, r: Rect, icon: Icon, say: &str, on: bool) {
    ui.group(r);
    if ui.is_hot(id) && !on {
        ui.p.fill(r, 16.0, ui.t.module);
    }
    ui.p.circle(r.cx(), r.y + 33.0, 19.0, if on { ui.t.fill } else { ui.t.module_hover });
    ui.icon(icon, r.cx(), r.y + 33.0, 18.0, 2.1, if on { Color::WHITE } else { ui.t.fg });
    ui.text(say, rect(r.x, r.y + 58.0, r.w, 18.0), XS, if on { SEMIBOLD } else { MEDIUM }, if on { ui.t.fg } else { ui.t.fg2 }, Align::Center);
    ui.ring(id, r, 16.0);
    ui.hit(id, r);
}
fn blue(ui: &mut Ui, h: &Hub) {
    let on = h.blue == Some(Some(true));
    let n = h.gadgets.iter().filter(|g| g.on).count();
    ui.head(WIDE - 50.0, if on { Icon::Bluetooth } else { Icon::NoBluetooth }, "Bluetooth", &if h.blue == Some(None) { "No adapter".into() } else if !on { "Off".to_string() } else if n == 0 { "Nothing connected".into() } else { format!("{n} connected") });
    switch(ui, on, h.blue != Some(None));
    let l = if on { &h.gadgets[..] } else { &[] };
    let tall = list_height(l.len(), 46.0);
    ui.group(rect(16.0, 68.0, 288.0, tall));
    if l.is_empty() {
        ui.text(if on { "No devices paired yet" } else { "Bluetooth is off" }, rect(16.0, 68.0, 288.0, 46.0), SM, REGULAR, ui.t.fg2, Align::Center);
    }
    for (i, g) in l.iter().take(MOST).enumerate() {
        let r = rect(16.0, 68.0 + i as f32 * 46.0, 288.0, 46.0);
        if i > 0 {
            ui.line(r.x + 46.0, r.y, r.w - 60.0);
        }
        let busy = g.at.is_some() && h.links == g.at;
        two_lines(ui, r, gadget_icon(g.kind), g.on, &g.name, &if busy { "One moment…".into() } else { match (g.on, g.charge) { (true, Some(c)) => format!("Connected · {c}% left"), (true, None) => "Connected".into(), _ => "Not connected".into() } });
        // (a mouse or a phone connects by itself)
        if g.at.is_some() && !busy {
            ui.link(ROW + i, r.right() - 6.0, r.cy(), if g.on { "Disconnect" } else { "Connect" }, None);
        }
    }
    ui.action(FIRST, rect(16.0, 68.0 + tall + 14.0, 288.0, 34.0), Icon::Plus, "Add a device");
}
fn quick(ui: &mut Ui, now: &Now) {
    let h = &now.hub;
    ui.head(WIDE, Icon::Sliders, "Quick toggles", "What is on, and what isn't");
    for (i, k) in TOGGLES.into_iter().enumerate() {
        let (r, id) = (rect(16.0 + (i % 2) as f32 * 148.0, 68.0 + (i / 2) as f32 * 60.0, 140.0, 52.0), ROW + i);
        let (icon, on, say) = extra::sign(k, now);
        ui.group(r);
        if ui.is_hot(id) {
            ui.p.fill(r, 16.0, ui.t.module);
        }
        ui.p.circle(r.x + 26.0, r.cy(), 16.0, if on { ui.t.fill } else { ui.t.module_hover });
        ui.icon(icon, r.x + 26.0, r.cy(), 16.0, 2.1, if on { Color::WHITE } else { ui.t.fg });
        ui.text(k.title().0, rect(r.x + 49.0, r.y + 9.0, 88.0, 18.0), SM, SEMIBOLD, ui.t.fg, Align::Left);
        ui.text(&say, rect(r.x + 49.0, r.y + 26.0, 84.0, 16.0), XS, REGULAR, ui.t.fg2, Align::Left);
        ui.ring(id, r, 16.0);
        ui.hit(id, r);
    }
    level(ui, SLIDER, 252.0, None, Icon::Sun, h.bright.flatten().map(|v| v as f32), false);
    let s = now.sound.as_ref().and_then(|s| s.as_ref());
    level(ui, LOUD, 300.0, Some(PART), s.map_or(Icon::Mute, volume_icon), s.map(|s| s.level), s.is_some_and(|s| s.muted));
    for (i, (say, icon, _)) in PAGES.into_iter().enumerate() {
        let r = rect(16.0 + i as f32 * 72.0, 354.0, 72.0, 56.0);
        ui.button(KEY + i, rect(r.cx() - 18.0, r.y, 36.0, 36.0), icon, 16.0);
        ui.text(say, rect(r.x, r.y + 40.0, r.w, 15.0), 10.5, REGULAR, ui.t.fg2, Align::Center);
    }
}

// ---- a colour of the screen: only the one point that is clicked is read ----
fn pick() {
    if crate::test("nofocus").is_some() {
        eprintln!("pick a colour");
        return extra::pick(rgb(0x2aa5ec));
    }
    unsafe {
        let Ok(me) = GetModuleHandleW(None) else { return };
        let c = WNDCLASSW { lpfnWndProc: Some(picking), hInstance: me.into(), hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(), lpszClassName: w!("LandingPick"), ..Default::default() };
        RegisterClassW(&c); // (the second time it is there already)
        let at = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| GetSystemMetrics(m));
        // (hardly there at all: it only takes the click)
        if let Ok(h) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("LandingPick"), None, WS_POPUP, at[0], at[1], at[2], at[3], None, None, Some(me.into()), None) {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            SetTimer(Some(h), 1, 60, None);
        }
    }
}
unsafe extern "system" fn picking(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONDOWN => {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = ShowWindow(h, SW_HIDE);
            let _ = DwmFlush();
            let dc = GetDC(None);
            let c = GetPixel(dc, p.x, p.y).0;
            ReleaseDC(None, dc);
            let _ = DestroyWindow(h);
            if c != u32::MAX {
                let c = rgb((c & 0xff) << 16 | (c & 0xff00) | (c >> 16 & 0xff));
                extra::pick(c);
                if let Err(e) = win::copy_text(&c.hex()) {
                    eprintln!("copy: {e}");
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => { let _ = DestroyWindow(h); LRESULT(0) }
        WM_TIMER if GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0 => { let _ = DestroyWindow(h); LRESULT(0) }
        _ => DefWindowProcW(h, m, w, l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calculator_keys() {
        let mut c = Card { kind: Some(Extra::Sums), ..Default::default() };
        for k in ["1", "2", "×", "(", "3", "+", "4", ")"] {
            c.key(k);
        }
        assert_eq!(c.result().as_deref(), Some("84"));
        c.key("=");
        assert!(c.field.value() == "84" && c.key("=").is_none()); // (a number alone stays)
        c.key("C");
        assert_eq!(c.field.value(), "");
    }
    #[test]
    fn a_password_is_long_enough() {
        let now = Now { hub: Hub { nets: Some(vec![]), ..Default::default() }, ..Default::default() };
        let mut c = Card { kind: Some(Extra::Wifi), asks: Some("x".into()), ..Default::default() };
        "short".chars().for_each(|k| c.field.edit(Edit::Type(k)));
        assert!(c.act(ENTER, &now).is_none() && c.asks.is_some());
        "er one".chars().for_each(|k| c.field.edit(Edit::Type(k)));
        assert!(matches!(c.act(ENTER, &now), Some(Act::Do(_))) && c.asks.is_none());
    }
    #[test]
    fn shutting_down_asks_first() {
        let mut c = Card { kind: Some(Extra::Power), ..Default::default() };
        assert!(matches!(c.act(ROW + 4, &Now::default()), Some(Act::Again)) && matches!(c.act(ROW + 4, &Now::default()), Some(Act::Close(_))));
        assert!(matches!(c.act(ROW + 3, &Now::default()), Some(Act::Again)) && matches!(c.act(ROW + 4, &Now::default()), Some(Act::Again)));
    }
}
