//! Settings: what the dock looks like, its widgets and their looks, and how it gets along with Windows. Everything is
//! saved at once; sliders show on the dock while they are pulled.
use crate::extra::Extra;
use crate::kit::*;
use crate::tiles::{self, Face, Own};
use crate::edge::EDGES;
use crate::shelf::Shelf;
use crate::win::{self, Settings, Tint, What, Widget};
use crate::{brand, keys, looks, sense, styles, Sizes};
use smooth_compose::Align;
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::io::Result;
use std::rc::Rc;
use windows::Win32::Foundation::SYSTEMTIME;

pub const SIZE: (f32, f32) = (640.0, 520.0);
/// Where the page is seen.
const VIEW: Rect = rect(180.0, 68.0, 444.0, 390.0);
const PAGES: [(&str, Icon, &str); 7] = [
    ("Styles", Icon::Layers, "A whole dock at once: widgets, order and pills"),
    ("Look", Icon::Sliders, "Glass, size and colours"),
    ("Dock", Icon::Pin, "Where it stands and how it behaves"),
    ("Widgets", Icon::Grid, "Drag one onto the dock, or press it. The red minus takes one away."),
    ("Windows", Icon::Monitor, "Taskbar, startup and saved settings"),
    ("Alerts", Icon::Activity, "What the dock tells you, and how"),
    ("Apps", Icon::Plus, "Switch on what stays on the dock, beside the open apps"),
];
/// The page of the apps, and in which order the pages are listed.
const APPS: usize = 6;
const ORDER: [usize; 7] = [0, 1, 2, APPS, 3, 4, 5];
const PAGE: usize = 10;
const DONE: usize = 5;
const BACK: usize = 6;
const MORE: usize = 7;
const QUIT: usize = 8;
const GLASS: usize = 20;
const BIG: usize = 21;
const SPACE: usize = 22;
const SEEN: usize = 23;
const ICONS: usize = 24;
const ROUND: usize = 25;
const LINE: usize = 30;
const SWATCH: usize = 40;
const MAGNIFY: usize = 50;
const HIDE: usize = 51;
const RESERVE: usize = 52;
const H24: usize = 53;
const PEEKS: usize = 54;
const TASKBAR: usize = 55;
const STARTS: usize = 56;
const START: usize = 57;
const NUM: usize = 58;
const CHOOSE: usize = 59;
const LOGO: usize = 60;
const UNITS: usize = 62;
const CITY: usize = 67;
pub const CITY_SET: usize = 68;
const REMOVE: usize = 69;
const SAVED: usize = 70;
const SURE: usize = 76;
const CANCEL: usize = 77;
const LOOK: usize = 700;
/// The ones that are only on or off, as the settings call them.
const FLIP: usize = 520;
const FLIPS: [&str; 10] = ["island", "notes", "sounds", "battery", "disk", "meeting", "cpu", "reduceTransparency", "reduceMotion", "focusKeys"];
const INK: usize = 535;
const TINT: usize = 540;
const MINE: usize = 545;
const STAND: usize = 555;
const KEYS: usize = 560;
const SCREEN: usize = 565;
const OUT: usize = 570;
const IN: usize = 571;
const FILES: usize = 572;
const GROUP: usize = 573;
const BADGES: usize = 574;
/// The edge of the screen it stands on.
const EDGE: usize = 575;
/// A calendar's link is typed, added, and taken away.
const LINK: usize = 580;
/// The drives, for the Storage tile.
const DRIVE: usize = 585;
pub const LINK_ADD: usize = 581;
const UNLINK: usize = 590;
/// What the widgets to add are for.
const TAB: usize = 90;
const TOWN: usize = 100;
/// The styles.
const FRESH: usize = 310;
const STYLE: usize = 400;
/// One of the user's own goes; and what a new one is called.
const DROP: usize = 450;
const FIND: usize = 97;
const NAME: usize = 95;
const KEEP: usize = 96;
/// Those that can be added.
const NEW: usize = 2000;

/// Those that can be put on the dock, as the settings call them, by what they are for.
pub const GROUPS: [(&str, &[&str]); 5] = [
    ("Taskbar", &["start", "launcher", "task-view", "apps", "tray", "quick-toggles", "notifications", "language", "show-desktop", "windows-widgets", "screenshot", "recycle-bin", "power", "divider"]),
    ("Controls", &["wifi", "device-batteries", "volume", "audio-output", "microphone", "brightness", "dark-mode", "dnd", "keep-awake", "keyboard-light", "operating-mode"]),
    ("Time", &["clock", "time", "date", "world-clocks", "progress", "stopwatch", "weather", "weather-forecast", "air-quality"]),
    ("System", &["system", "cpu", "ram", "gpu", "temperature", "storage", "network", "battery-ring", "uptime"]),
    ("Tools", &["downloads", "nowplaying", "clipboard", "calculator", "color-picker", "wallpapers", "profiles"]),
];
pub fn title(w: What) -> (&'static str, Icon) {
    match w {
        What::Apps | What::Open => ("Apps", Icon::Grid),
        What::Clock => ("Clock", Icon::Clock),
        What::System => ("System", Icon::Activity),
        What::Volume => ("Volume", Icon::Loud),
        What::Battery => ("Battery", Icon::Battery),
        What::Weather => ("Weather", Icon::Cloud),
        What::Keys => ("Keyboard light", Icon::Keyboard),
        What::Walls => ("Wallpapers", Icon::Image),
        What::Recents => ("Recents", Icon::History),
        What::Media => ("Now playing", Icon::Music),
        What::Tray => ("Tray", Icon::Up),
        What::Line => ("Separation line", Icon::Sliders),
        What::Pill => ("Empty pill", Icon::Plus),
        What::Extra(k) => k.title(),
    }
}

pub enum Do {
    Nothing,
    Again,
    Close,
    Quit,
    /// Asks for a file: to save the settings in, or to take them from.
    Ask(bool),
    /// Puts this app on the dock, or takes it off.
    Pin(win::Pin),
    /// Writes a change to the settings; the dock follows it.
    Save(Box<dyn FnOnce() -> Result<()>>),
}
pub struct Setup {
    page: usize,
    /// The widget whose own settings are open; and the pill that gets the next one (nothing: the last).
    open: Option<String>,
    adding: Option<u8>,
    pub set: Settings,
    starts: bool,
    scroll: Scroll,
    tall: Cell<f32>,
    city: Field,
    link: Field,
    find: Field,
    shelf: Rc<RefCell<Shelf>>,
    /// What the dock is to be saved as, and whether that can't be; the style that is about to go.
    name: Field,
    wrong: bool,
    gone: Option<usize>,
    /// The widgets that are shown: the open one in each of its looks, or all there are to add (as
    /// the settings call them); and how they look now.
    samples: Vec<Widget>,
    adds: Vec<&'static str>,
    shots: Vec<Face>,
    tab: usize,
    kept: looks::Kept,
    own: Own,
    z: Sizes,
    /// The docks to choose from, and what is seen on each.
    plans: Vec<styles::Plan>,
    bars: Vec<Vec<Face>>,
    saved: Vec<(String, String)>,
    /// The saved settings that are about to replace the ones now.
    sure: Option<usize>,
}

fn save(f: impl FnOnce() -> Result<()> + 'static) -> Do {
    Do::Save(Box::new(f))
}
/// From, to, and in which steps.
fn range(id: usize) -> (f32, f32, f32) {
    match id {
        BIG => (70.0, 115.0, 0.5),
        SPACE => (40.0, 150.0, 1.0),
        ICONS => (0.0, 24.0, 1.0),
        ROUND => (4.0, 39.0, 1.0),
        _ => (0.0, 100.0, 1.0),
    }
}
fn bed(y: f32) -> Rect {
    rect(VIEW.x + 14.0, y + 31.0, VIEW.w - 28.0, 20.0)
}

impl Setup {
    /// `uid`: the widget to begin with.
    pub fn new(set: Settings, uid: Option<String>, own: Own, shelf: Rc<RefCell<Shelf>>) -> Setup {
        let mut s = Setup {
            page: if uid.is_some() { 3 } else { 0 }, open: None, adding: None, set, starts: win::starts(), scroll: Scroll::default(), tall: Cell::new(0.0), city: Field::default(), link: Field::default(), find: Field::default(), shelf, name: Field::default(), wrong: false, gone: None, shots: vec![], samples: vec![], adds: vec![], tab: 0,
            kept: looks::Kept { events: vec![], light: Color::WHITE }, own, z: Sizes::new(88.0, 0.9), saved: win::backups(), sure: None, plans: vec![], bars: vec![],
        };
        s.plan();
        if let Some(u) = uid {
            s.enter(u);
        }
        s
    }
    /// What is shown on this page, as it would be now.
    fn plan(&mut self) {
        self.plans = if self.page == 0 { styles::plans() } else { vec![] };
        (self.samples, self.adds) = (vec![], vec![]);
        let own = self.widget().cloned();
        if self.page == 3 {
            if let Some(w) = own {
                self.samples = (0..looks::names(w.what).len()).map(|look| Widget { look, ..w.clone() }).collect();
            } else {
                let place = self.set.widgets.iter().find(|w| w.what == What::Weather).map(|w| w.place.clone()).unwrap_or_default();
                for kind in GROUPS[self.tab].1 {
                    let read = |look: &str| Widget::read(&serde_json::json!({ "uid": "", "type": kind, "settings": { "tileLook": look, "city": place.0, "units": if place.1 { "f" } else { "c" } } }), &serde_json::Value::Null);
                    let Some(w) = read("") else { continue };
                    // (one row of apps is all a dock has)
                    if w.what == What::Apps && self.set.widgets.iter().any(|w| w.what == What::Apps) {
                        continue;
                    }
                    let l: Vec<Widget> = if looks::names(w.what).is_empty() { vec![w] } else { looks::names(w.what).iter().filter_map(|n| read(n)).collect() };
                    self.adds.extend(l.iter().map(|_| *kind));
                    self.samples.extend(l);
                }
            }
        }
        if self.page == 0 || self.page == 3 && self.open.is_none() {
            let light = self.set.widgets.iter().find(|w| w.what == What::Keys).map_or(Color::WHITE, |w| keys::Shine::of(w).color);
            self.kept = looks::Kept { events: win::events().list, light };
        }
    }
    /// Every widget that is shown.
    pub fn shown(&self) -> impl Iterator<Item = &Widget> {
        self.plans.iter().flat_map(|p| &p.widgets).chain(&self.samples)
    }
    /// The page of the widgets: on the dock each has a minus, and a press opens its settings.
    pub fn edits(&self) -> bool {
        self.page == 3
    }
    /// The widget on this card, as it would stand on the dock.
    pub fn card(&self, id: usize) -> Option<(&'static str, Widget, Face)> {
        let i = id.checked_sub(NEW).filter(|_| self.page == 3 && self.open.is_none())?;
        Some((self.adds.get(i)?, self.samples.get(i)?.clone(), self.shots.get(i)?.clone()))
    }
    /// A widget was pressed on the dock.
    pub fn show(&mut self, w: &Widget) {
        if w.what == What::Pill { self.fill(w.zone) } else { self.enter(w.uid.clone()) }
    }
    /// What can be put on this pill.
    pub fn fill(&mut self, pill: u8) {
        (self.page, self.open, self.adding, self.scroll) = (3, None, Some(pill), Scroll::default());
        self.plan();
    }
    /// Every app of this PC, to choose from.
    pub fn choose(&mut self) {
        (self.page, self.open, self.adding, self.scroll, self.find) = (APPS, None, None, Scroll::default(), Field::default());
        self.shelf.borrow_mut().load();
        self.plan();
    }
    /// Something was typed: what fits is at the top.
    pub fn typed(&mut self) {
        if self.page == APPS {
            self.scroll = Scroll::default();
        }
    }
    /// Reads the icons that were missing while it was drawn.
    pub fn fetch(&self, size: i32) {
        if self.page == APPS {
            self.shelf.borrow_mut().fetch(size);
        }
    }
    /// Whether this kind of widget is shown in every look.
    pub fn shows(&self, what: What) -> bool {
        self.page == 0 || self.samples.iter().any(|w| w.what == what)
    }
    /// One of this kind on a dock that is shown.
    pub fn any(&self, what: What) -> Option<&Widget> {
        self.shown().find(|w| w.what == what)
    }
    fn enter(&mut self, uid: String) {
        (self.open, self.scroll, self.link, self.wrong) = (Some(uid), Scroll::default(), Field::default(), false);
        let Some(w) = self.widget().cloned() else { return };
        self.kept = looks::Kept { events: if w.what == What::Clock { win::events().list } else { vec![] }, light: keys::Shine::of(&w).color };
        self.plan();
        let text: Vec<char> = w.place.0.chars().collect();
        self.city = Field { at: text.len(), text };
    }
    pub fn widget(&self) -> Option<&Widget> {
        self.set.widgets.iter().find(|w| Some(&w.uid) == self.open.as_ref())
    }
    fn change(&mut self, with: impl FnOnce(&mut Widget)) {
        if let Some(w) = self.set.widgets.iter_mut().find(|w| Some(&w.uid) == self.open.as_ref()) {
            with(w);
        }
    }
    /// The open widget in all its looks, as things are now; whether anything looks different.
    pub fn look(&mut self, now: &sense::Now, own: &Own, t: &SYSTEMTIME) -> bool {
        self.own = own.clone();
        // (Now playing is seen also when nothing plays)
        let face = |w: &Widget| tiles::face(&Widget { num: w.num || w.what == What::Media, ..w.clone() }, now, self.set.clock24, t, &self.kept);
        let bars: Vec<Vec<Face>> = self.plans.iter().map(|p| p.widgets.iter().map(face).collect()).collect();
        let shots: Vec<Face> = self.samples.iter().map(face).collect();
        if (&bars, &shots) == (&self.bars, &self.shots) {
            return false;
        }
        (self.bars, self.shots) = (bars, shots);
        true
    }
    /// The field that is typed in, on the page that has one.
    pub fn field(&mut self) -> Option<(&mut Field, usize)> {
        if self.page == APPS {
            let first = self.shelf.borrow().like(&self.find.value()).first().map_or(FIND, |i| NEW + i);
            return Some((&mut self.find, first));
        }
        if self.page == 0 { Some((&mut self.name, KEEP)) } else if self.page == 3 && self.widget().is_some_and(|w| self.has_city(w)) { Some((&mut self.city, CITY_SET)) } else if self.page == 3 && self.widget().is_some_and(has_links) { Some((&mut self.link, LINK_ADD)) } else { None }
    }
    /// Where the caret is.
    pub fn caret(&self) -> Option<usize> {
        if self.page == APPS { Some(FIND) } else if self.page == 0 { Some(NAME) } else if self.page == 3 { Some(if self.widget().is_some_and(has_links) { LINK } else { CITY }) } else { None }
    }
    /// Whether it says where its weather is from. (The small ones follow the Weather widget when there is one.)
    fn has_city(&self, w: &Widget) -> bool {
        w.what == What::Weather || matches!(w.what, What::Extra(Extra::Forecast | Extra::Air)) && self.set.widgets.iter().all(|w| w.what != What::Weather)
    }
    /// The settings changed.
    pub fn renew(&mut self, set: Settings) {
        self.set = set;
        (self.starts, self.saved) = (win::starts(), win::backups());
        if self.widget().is_none() {
            self.open = None;
        }
        self.plan();
    }
    fn most(&self) -> f32 {
        (self.tall.get() - VIEW.h).max(0.0)
    }
    pub fn wheel(&mut self, by: f32) {
        self.scroll.to = (self.scroll.to - by * 0.8).clamp(0.0, self.most());
    }
    pub fn moving(&self) -> bool {
        self.scroll.moving()
    }
    pub fn glide(&mut self) -> bool {
        self.scroll.glide()
    }
    /// What the keyboard is on has to be seen.
    pub fn reveal(&mut self, r: Rect) {
        if r.x >= VIEW.x && r.y < VIEW.y {
            self.wheel((VIEW.y - r.y + 12.0) / 0.8);
        } else if r.x >= VIEW.x && r.bottom() > VIEW.bottom() && r.y < SIZE.1 - 50.0 || r.y >= SIZE.1 {
            self.wheel((VIEW.bottom() - r.bottom() - 12.0) / 0.8);
        }
    }

    fn value(&self, id: usize) -> f32 {
        match id {
            GLASS => self.set.glass,
            BIG => self.set.size,
            ROUND => self.set.radius.unwrap_or(Sizes::new(self.set.size, 1.0).radius).round(),
            SPACE => (self.set.spacing * 100.0).round(),
            SEEN => (self.set.line.seen * 100.0).round(),
            _ => self.widget().map_or(0.0, |w| w.tray.room() as f32),
        }
    }
    fn put(&mut self, id: usize, v: f32) -> bool {
        let (lo, hi, step) = range(id);
        let v = ((v / step).round() * step).clamp(lo, hi);
        if v == self.value(id) {
            return false;
        }
        match id {
            GLASS => self.set.glass = v,
            BIG => self.set.size = v,
            ROUND => self.set.radius = Some(v),
            SPACE => self.set.spacing = v / 100.0,
            SEEN => self.set.line.seen = v / 100.0,
            _ => self.change(|w| w.tray.set(v as usize)),
        }
        true
    }
    pub fn is_slider(id: usize) -> bool {
        (GLASS..=ROUND).contains(&id)
    }
    /// The slider is held here; whether that changed it.
    pub fn slide(&mut self, id: usize, x: f32) -> bool {
        let ((lo, hi, _), b) = (range(id), bed(0.0));
        self.put(id, lo + (x - b.x) / b.w * (hi - lo))
    }
    pub fn step(&mut self, id: usize, by: f32) -> bool {
        self.put(id, self.value(id) + by * range(id).2)
    }
    /// It was let go.
    pub fn slid(&self, id: usize) -> Do {
        let v = self.value(id);
        match id {
            GLASS => save(move || win::put("glass", v.into())),
            BIG => save(move || win::put("size", v.into())),
            ROUND => save(move || win::put("radius", v.into())),
            SPACE => save(move || win::put("spacing", v.into())),
            SEEN => self.line(),
            _ => self.widget().cloned().map_or(Do::Nothing, |w| save(move || {
                win::set(&w, "max", w.tray.max.into())?;
                w.tray.keep(&w)
            })),
        }
    }
    fn line(&self) -> Do {
        let l = self.set.line;
        let mut v = serde_json::json!({ "color": match l.color { None => "auto", Some(None) => "accent", Some(Some(_)) => "custom" }, "opacity": (l.seen * 100.0).round() });
        if let Some(Some(c)) = l.color {
            v["custom"] = c.hex().into();
        }
        save(move || win::put("dividerLook", v))
    }

    /// Does what was pressed.
    pub fn act(&mut self, id: usize) -> Do {
        let flip = |k: &'static str, v: bool| save(move || win::put(k, v.into()));
        let own = self.widget().cloned();
        // (a setting of the open widget)
        let of = |k: &'static str, v: serde_json::Value| own.clone().map_or(Do::Nothing, |w| save(move || win::set(&w, k, v)));
        if id != SURE {
            self.sure = None;
        }
        let gone = self.gone.take();
        self.wrong = false;
        match id {
            DONE => return Do::Close,
            QUIT => return Do::Quit,
            BACK => { (self.open, self.scroll) = (None, Scroll::default()); self.plan(); }
            i if (TAB..TAB + GROUPS.len()).contains(&i) => { (self.tab, self.scroll) = (i - TAB, Scroll::default()); self.plan(); }
            MORE => { let n = styles::pills(&self.set.widgets) as u8; self.fill(n); return save(move || win::add_widget("pill", "", n)); }
            MAGNIFY => return flip("magnify", !self.set.magnify),
            HIDE => return flip("autoHide", !self.set.auto_hide),
            RESERVE => return flip("reserveSpace", !self.set.reserve),
            H24 => return flip("clock24", !self.set.clock24),
            TASKBAR => return flip("hideTaskbar", !self.set.hide_taskbar),
            STARTS => {
                let on = !self.starts;
                return save(move || win::start_with_windows(on).and_then(|_| win::put("launchAtStartup", on.into())));
            }
            GROUP => return of("group", (!self.set.group).into()),
            BADGES => return of("badges", (!self.set.badges).into()),
            PEEKS => return of("previews", (!self.set.previews).into()),
            START => return of("showStart", (!self.set.start).into()),
            NUM => return match own.as_ref() {
                Some(w) if w.what == What::Extra(Extra::Clip) => of("record", (!w.record).into()),
                Some(w) if w.what == What::Media => of("onlyWhenPlaying", w.num.into()),
                Some(w) => of("barNum", (!w.num).into()),
                None => Do::Nothing,
            },
            LINK_ADD => {
                let Some(l) = crate::ics::link(&self.link.value()) else {
                    self.wrong = true;
                    return Do::Again;
                };
                let mut all = self.set.calendars.clone();
                all.retain(|a| *a != l);
                all.push(l);
                self.link = Field::default();
                return save(move || win::put("calendars", all.into()));
            }
            i if (UNLINK..UNLINK + self.set.calendars.len()).contains(&i) => {
                let mut all = self.set.calendars.clone();
                all.remove(i - UNLINK);
                return save(move || win::put("calendars", all.into()));
            }
            i if (DRIVE..DRIVE + drives().len()).contains(&i) => return of("drive", format!("{}:\\", drives()[i - DRIVE]).into()),
            CITY_SET => return of("city", self.city.value().into()),
            REMOVE => {
                (self.open, self.scroll) = (None, Scroll::default());
                return own.map_or(Do::Nothing, |w| save(move || win::remove_widget(&w.uid)));
            }
            CANCEL => {}
            SURE => return self.sure.take().and_then(|i| self.saved.get(i)).map(|s| s.0.clone()).map_or(Do::Nothing, |f| save(move || win::restore(&f))),
            CHOOSE | 16 => self.choose(),
            i if (PAGE..PAGE + PAGES.len()).contains(&i) => {
                (self.page, self.open, self.adding, self.scroll) = (i - PAGE, None, None, Scroll::default());
                self.plan();
            }
            i if (STYLE..STYLE + self.plans.len()).contains(&i) => { let n = self.plans[i - STYLE].name.clone(); return save(move || styles::choose(&n, false)); }
            KEEP => {
                let n = self.name.value();
                if !styles::free(&n) {
                    self.wrong = true;
                    return Do::Again;
                }
                (self.name, self.scroll) = (Field::default(), Scroll::default());
                return save(move || styles::save(&n));
            }
            i if (DROP..DROP + self.plans.len()).contains(&i) => {
                if gone != Some(i - DROP) {
                    self.gone = Some(i - DROP);
                    return Do::Again;
                }
                let n = self.plans[i - DROP].name.clone();
                return save(move || styles::forget(&n));
            }
            FRESH => return self.plans.iter().find(|p| p.on).map_or(Do::Nothing, |p| { let n = p.name.clone(); save(move || styles::choose(&n, true)) }),
            i if (LINE..LINE + 3).contains(&i) => {
                self.set.line.color = match i - LINE { 0 => None, 1 => Some(None), _ => Some(Some(rgb(keys::COLORS[0]))) };
                return self.line();
            }
            i if (SWATCH..SWATCH + keys::COLORS.len()).contains(&i) => {
                self.set.line.color = Some(Some(rgb(keys::COLORS[i - SWATCH])));
                return self.line();
            }
            i if (FLIP..FLIP + FLIPS.len()).contains(&i) => {
                let (k, on) = (FLIPS[i - FLIP], !self.flipped(i - FLIP));
                return save(move || match k {
                    "battery" | "disk" | "meeting" | "cpu" => win::change(|all| {
                        if !all.get("alerts").is_some_and(|a| a.is_object()) {
                            all.insert("alerts".into(), serde_json::json!({}));
                        }
                        all["alerts"][k] = on.into();
                    }),
                    "reduceTransparency" | "reduceMotion" => win::put(k, if on { "on" } else { "auto" }.into()),
                    _ => win::put(k, on.into()),
                });
            }
            i if (INK..INK + 3).contains(&i) => return save(move || win::put("ink", ["auto", "dark", "light"][i - INK].into())),
            i if (TINT..TINT + 3).contains(&i) => return save(move || win::put("tint", ["blue", "wallpaper", "windows"][i - TINT].into())),
            i if i == TINT + 3 => return save(|| win::put("tint", rgb(keys::COLORS[1]).hex().into())),
            i if (MINE..MINE + keys::COLORS.len()).contains(&i) => return save(move || win::put("tint", rgb(keys::COLORS[i - MINE]).hex().into())),
            i if (STAND..STAND + 5).contains(&i) => return save(move || win::put("stand", win::STANDS[i - STAND].0.into())),
            i if (KEYS..KEYS + 4).contains(&i) => return save(move || win::put("searchKeys", win::SEARCH_KEYS[i - KEYS].0.into())),
            i if (EDGE..EDGE + 4).contains(&i) => return save(move || win::put("edge", EDGES[i - EDGE].0.into())),
            i if (SCREEN..SCREEN + 4).contains(&i) => return save(move || win::put("display", (i - SCREEN).into())),
            OUT | IN => return Do::Ask(id == OUT),
            FILES => return save(|| { win::show(&win::config_dir().to_string_lossy()); Ok(()) }),
            LOGO | 61 => return of("startLogo", if id == LOGO { "blue" } else { "white" }.into()),
            UNITS | 63 => return of("units", if id == UNITS { "c" } else { "f" }.into()),
            i if (SAVED..SAVED + 5).contains(&i) => self.sure = Some(i - SAVED),
            i if (LOOK..LOOK + 20).contains(&i) => return own.as_ref().and_then(|w| looks::names(w.what).get(i - LOOK)).map_or(Do::Nothing, |n| of("tileLook", (*n).into())),
            i if (TOWN..TOWN + looks::CITIES.len()).contains(&i) && own.as_ref().is_some_and(|w| w.what == What::Extra(Extra::World)) => {
                let (mut l, name) = (own.as_ref().map_or(vec![], |w| w.towns.clone()), looks::CITIES[i - TOWN].0);
                match l.iter().position(|t| t == name) {
                    Some(_) if l.len() == 1 => return Do::Nothing,
                    Some(at) => { l.remove(at); }
                    None => { l.truncate(5); l.push(name.into()); }
                }
                return of("zones", l.join(", ").into());
            }
            i if (TOWN..TOWN + looks::CITIES.len()).contains(&i) => return of("there", looks::CITIES[i - TOWN].0.into()),
            i if self.page == APPS && i >= NEW && i != NOTE => return self.shelf.borrow().apps.get(i - NEW).map_or(Do::Nothing, |a| Do::Pin(a.pin())),
            i if i >= NEW && i != NOTE => {
                let Some((kind, look)) = self.adds.get(i - NEW).zip(self.samples.get(i - NEW)).map(|(k, w)| (*k, looks::names(w.what).get(w.look).copied().unwrap_or_default())) else { return Do::Nothing };
                // (on the pill that was asked for, or at the end of the dock)
                let last = styles::pills(&self.set.widgets).max(1) as u8 - 1;
                let on = self.adding.unwrap_or(last).min(last);
                return save(move || win::add_widget(kind, look, on));
            }
            _ => return Do::Nothing,
        }
        Do::Again
    }

    pub fn paint(&self, ui: &mut Ui) {
        let (w, h) = SIZE;
        ui.p.clip(VIEW);
        let y = VIEW.y - self.scroll.at;
        let end = match (self.page, self.widget()) {
            (0, _) => self.styles(ui, y),
            (1, _) => self.looks(ui, y),
            (2, _) => self.dock(ui, y),
            (3, Some(w)) => self.one(ui, y, w),
            (3, None) => self.kinds(ui, y),
            (5, _) => self.alerts(ui, y),
            (APPS, _) => self.apps(ui, y),
            _ => self.windows(ui, y),
        };
        ui.p.unclip();
        self.tall.set(end - y);
        ui.thumb(rect(VIEW.x, VIEW.y, VIEW.w + 12.0, VIEW.h), end - y, self.scroll.at);
        // (what has moved out of sight can't be pressed)
        ui.hit(NOTE, rect(0.0, 0.0, w, VIEW.y));
        ui.hit(NOTE, rect(0.0, VIEW.bottom(), w, h - VIEW.bottom()));
        // (whose settings these are, and beside it what the page is for)
        brand::logo(ui.p, rect(14.0, 11.0, 46.0, 46.0));
        ui.text("Landing", rect(70.0, 13.0, 106.0, 22.0), XL, BOLD, ui.t.fg, Align::Left);
        ui.text(&format!("Version {}", env!("CARGO_PKG_VERSION")), rect(70.0, 35.0, 106.0, 16.0), XS, REGULAR, ui.t.fg2, Align::Left);
        ui.text(PAGES[self.page].0, rect(VIEW.x + 2.0, 15.0, VIEW.w, 20.0), LG, BOLD, ui.t.fg, Align::Left);
        ui.text(PAGES[self.page].2, rect(VIEW.x + 2.0, 36.0, VIEW.w, 17.0), SM, REGULAR, ui.t.fg2, Align::Left);
        for (row, i) in ORDER.into_iter().enumerate() {
            let (name, icon, _) = PAGES[i];
            let (r, id, on) = (rect(16.0, VIEW.y + row as f32 * 38.0, 148.0, 34.0), PAGE + i, self.page == i);
            if on || ui.is_hot(id) {
                ui.p.fill(r, 10.0, if on { ui.t.module_hover } else { ui.t.module });
            }
            ui.icon(icon, r.x + 18.0, r.cy(), 16.0, 2.0, if on { ui.t.accent } else { ui.t.fg2 });
            ui.text(name, rect(r.x + 36.0, r.y, 110.0, r.h), MD, if on { SEMIBOLD } else { MEDIUM }, ui.t.fg, Align::Left);
            ui.ring(id, r, 10.0);
            ui.hit(id, r);
        }
        ui.action(DONE, rect(w - 16.0 - 104.0, h - 50.0, 104.0, 34.0), Icon::Check, "Done");
    }
    /// Every dock there is to choose from, drawn small with what the widgets say now.
    fn styles(&self, ui: &mut Ui, mut y: f32) -> f32 {
        let (z, t, shared) = (Sizes::new(self.set.size, self.set.spacing).round(self.set.radius), ui.t, ui.p.shared());
        let measure = |s: &str, size: f32, weight: u16| shared.measure(s, size, weight, None).0;
        let n = self.own.apps.len() as f32;
        // (the sums of `Dock::layout`)
        let wide = |f: &Face| if *f == Face::Apps { n * (z.app + z.gap) - z.gap + 4.0 } else { tiles::width(f, &z, &measure) };
        let docks: Vec<Vec<f32>> = self.plans.iter().zip(&self.bars).map(|(p, b)| {
            let mut pills = vec![16.0 - z.gap; styles::pills(&p.widgets)];
            p.widgets.iter().zip(b).map(|(w, f)| (w.zone as usize, wide(f))).filter(|w| w.1 > 0.0).for_each(|(p, w)| pills[p] += w + z.gap);
            pills
        }).collect();
        let all = |d: &Vec<f32>| d.iter().sum::<f32>() + 12.0 * (d.len() - 1) as f32;
        let k = docks.iter().map(all).fold((VIEW.w - 28.0) / 0.46, f32::max).recip() * (VIEW.w - 28.0);
        let tall = 44.0 + z.bar * k + 14.0;
        // the dock as it is now, under a name of its own
        ui.group(rect(VIEW.x, y, VIEW.w, 52.0));
        ui.text("Save this dock as", rect(VIEW.x + 14.0, y, 130.0, 52.0), MD, MEDIUM, t.fg, Align::Left);
        ui.field(NAME, rect(VIEW.x + 142.0, y + 10.0, 200.0, 32.0), &self.name, if self.wrong { "It needs a name" } else { "A name for it" }, self.wrong);
        ui.action(KEEP, rect(VIEW.right() - 12.0 - 80.0, y + 10.0, 80.0, 32.0), Icon::Check, "Save");
        y += 60.0;
        for (i, ((p, d), faces)) in self.plans.iter().zip(&docks).zip(&self.bars).enumerate() {
            let (r, id) = (rect(VIEW.x, y, VIEW.w, tall), STYLE + i);
            y += tall + 8.0;
            if r.bottom() < VIEW.y || r.y > VIEW.bottom() {
                continue;
            }
            ui.group(r);
            if ui.is_hot(id) && !p.on {
                ui.p.fill(r, 16.0, t.module);
            }
            if p.on {
                ui.p.stroke(r.inset(1.0, 1.0), 15.0, 2.0, t.accent);
            }
            ui.text(&p.name, rect(r.x + 14.0, r.y + 7.0, 200.0, 17.0), MD, SEMIBOLD, t.fg, Align::Left);
            ui.text(p.say, rect(r.x + 14.0, r.y + 23.0, 300.0, 15.0), XS, REGULAR, t.fg2, Align::Left);
            ui.ring(id, r, 16.0);
            ui.hit(id, r);
            let mut right = r.right() - 6.0;
            if p.own {
                let say = if self.gone == Some(i) { "Delete? Press again" } else { "Delete" };
                ui.link(DROP + i, right, r.y + 15.5, say, None);
                right -= ui.p.measure(say, XS, SEMIBOLD) + 22.0;
            }
            if p.on && p.changed {
                ui.link(FRESH, right, r.y + 15.5, if p.own { "Put back as saved" } else { "Put back as it came" }, None);
            } else {
                ui.text(&styles::count(&p.widgets), rect(right - 168.0, r.y + 7.0, 160.0, 17.0), XS, REGULAR, t.fg2, Align::Right);
            }
            let (own, white) = (&self.own, self.set.start_white);
            ui.p.scaled((r.cx() - all(d) * k / 2.0, r.y + 44.0), k, |g| {
                let (mut left, mut next) = (0.0, vec![]);
                for w in d {
                    let b = rect(left, 0.0, *w, z.bar);
                    g.fill(b, z.radius, if t.black { Color::WHITE.alpha(0.5) } else { Color::BLACK.alpha(0.34) });
                    g.stroke(b, z.radius, 1.5, Color::WHITE.alpha(if t.black { 0.9 } else { 0.3 }));
                    next.push(left + 8.0);
                    left += w + 12.0;
                }
                for (w, f) in p.widgets.iter().zip(faces) {
                    let (x, wide) = (next[w.zone as usize], wide(f));
                    if wide <= 0.0 {
                        continue;
                    }
                    next[w.zone as usize] += wide + z.gap;
                    if *f == Face::Apps {
                        row_of_apps(g, &own.apps, x + 2.0, 0.0, &z, if white { t.fg } else { rgb(0x2aa5ec) });
                    } else {
                        g.inner(rect(x, 0.0, wide, z.bar), |g| tiles::paint(f, &z, t, own, g));
                    }
                }
            });
        }
        y
    }
    /// Whether one of FLIPS is on.
    /// Every app of this PC with a switch: on, it stays on the dock.
    fn apps(&self, ui: &mut Ui, y: f32) -> f32 {
        let s = self.shelf.borrow();
        let list = s.like(&self.find.value());
        ui.field(FIND, rect(VIEW.x, y, VIEW.w, 34.0), &self.find, "Search your apps", false);
        let y = y + 46.0;
        let none = if self.set.widgets.iter().all(|w| w.what != What::Apps) { "The dock has no Apps widget to show them: add it under Widgets." } else if list.is_empty() { if s.loaded { "No app is called that" } else { "Reading your apps\u{2026}" } } else { "" };
        if !none.is_empty() {
            ui.text(none, rect(VIEW.x, y, VIEW.w, 60.0), SM, REGULAR, ui.t.fg2, Align::Center);
            return y + 60.0;
        }
        ui.group(rect(VIEW.x, y, VIEW.w, list.len() as f32 * 46.0));
        for (n, i) in list.iter().enumerate() {
            let r = rect(VIEW.x, y + n as f32 * 46.0, VIEW.w, 46.0);
            if r.bottom() < VIEW.y || r.y > VIEW.bottom() {
                continue;
            }
            let (a, at) = (&s.apps[*i], rect(r.x + 14.0, r.y + 9.0, 28.0, 28.0));
            row(ui, NEW + i, r, n > 0);
            match s.icon(&a.id) {
                Some(Some(b)) => ui.p.image_small(&b, at),
                _ => ui.p.fill(at, 7.0, ui.t.module), // (being read, or it has none)
            }
            ui.text(&a.name, rect(at.right() + 12.0, r.y, r.w - 120.0, r.h), MD, MEDIUM, ui.t.fg, Align::Left);
            let p = a.pin();
            ui.toggle(r.right() - 14.0, r.cy(), self.set.pins.iter().any(|q| q.is(&p.target, &p.exe)));
        }
        y + list.len() as f32 * 46.0 + 8.0
    }
    fn flipped(&self, i: usize) -> bool {
        let (s, a) = (&self.set, self.set.alerts);
        [s.island, s.notes, s.sounds, a.battery, a.disk, a.meeting, a.cpu, s.solid, s.still, s.keys][i]
    }
    fn flips(&self, ui: &mut Ui, y: f32, first: usize, all: &[(&str, &str)]) -> f32 {
        ui.group(rect(VIEW.x, y, VIEW.w, all.len() as f32 * 48.0));
        for (i, (say, help)) in all.iter().enumerate() {
            switch(ui, FLIP + first + i, y + i as f32 * 48.0, say, help, self.flipped(first + i));
        }
        y + all.len() as f32 * 48.0 + 16.0
    }
    fn alerts(&self, ui: &mut Ui, y: f32) -> f32 {
        let y = self.flips(ui, y, 0, &[("Live Island", "Downloads, charging, camera and microphone, above the dock"), ("Cards for new files", "Screenshots, recordings and finished downloads"), ("Sounds", "Quiet ones, for clicks and finished downloads")]);
        section(ui, y, "Speak up when");
        self.flips(ui, y + 24.0, 3, &[("The battery is low", "At 20 %, and again at 10 %"), ("A drive is almost full", ""), ("A meeting is near", "Ten minutes before it begins"), ("The processor stays busy", "And which app keeps it busy")])
    }
    fn looks(&self, ui: &mut Ui, y: f32) -> f32 {
        let own = matches!(self.set.tint, Tint::Own(_));
        ui.group(rect(VIEW.x, y, VIEW.w, if own { 140.0 } else { 96.0 }));
        ui.text("Theme", rect(VIEW.x + 14.0, y, 80.0, 48.0), MD, MEDIUM, ui.t.fg, Align::Left);
        ui.choices(INK, rect(VIEW.right() - 14.0 - 264.0, y + 10.0, 264.0, 28.0), &["Automatic", "Dark", "Light"], match self.set.ink { None => 0, Some(false) => 1, _ => 2 });
        ui.text("Accent", rect(VIEW.x + 14.0, y + 48.0, 80.0, 48.0), MD, MEDIUM, ui.t.fg, Align::Left);
        ui.choices(TINT, rect(VIEW.right() - 14.0 - 320.0, y + 58.0, 320.0, 28.0), &["Blue", "Wallpaper", "Windows", "My colour"], match self.set.tint { Tint::Blue => 0, Tint::Wallpaper => 1, Tint::Windows => 2, _ => 3 });
        if own {
            swatches(ui, MINE, y + 94.0, if let Tint::Own(c) = self.set.tint { Some(c) } else { None });
        }
        let y = self.flips(ui, y + if own { 156.0 } else { 112.0 }, 7, &[("Reduce transparency", "Almost solid panels and dock"), ("Reduce motion", "Things appear without moving")]);
        ui.group(rect(VIEW.x, y, VIEW.w, 248.0));
        self.slider(ui, GLASS, y, "Glass", "Soft, then clear, then the strongest bend", "%");
        self.slider(ui, BIG, y + 62.0, "Size", "", "%");
        self.slider(ui, ROUND, y + 124.0, "Corners", "How round the pills are, up to half circles", " px");
        self.slider(ui, SPACE, y + 186.0, "Spacing", "Room inside and between tiles and apps", "%");
        let (y, l) = (y + 264.0, self.set.line);
        section(ui, y, "Separation line");
        let (y, own) = (y + 24.0, matches!(l.color, Some(Some(_))));
        ui.group(rect(VIEW.x, y, VIEW.w, if own { 154.0 } else { 110.0 }));
        ui.choices(LINE, rect(VIEW.x + 14.0, y + 12.0, VIEW.w - 28.0, 28.0), &["Like the dock", "Accent", "My colour"], match l.color { None => 0, Some(None) => 1, _ => 2 });
        let mut y = y + 48.0;
        if own {
            swatches(ui, SWATCH, y, l.color.flatten());
            y += 44.0;
        }
        self.slider(ui, SEEN, y, "Strength", "", "%");
        y + 70.0
    }
    /// A small screen for each edge, with the dock on it.
    fn edges(&self, ui: &mut Ui, y: f32) -> f32 {
        let (t, all) = (ui.t, (VIEW.w - 28.0 - 24.0) / 4.0);
        ui.group(rect(VIEW.x, y, VIEW.w, 120.0));
        label(ui, y, 34.0, "Screen edge", "");
        for (i, (name, (_, edge))) in ["Bottom", "Top", "Left", "Right"].iter().zip(EDGES).enumerate() {
            let (on, id) = (self.set.edge == edge, EDGE + i);
            let r = rect(VIEW.x + 14.0 + i as f32 * (all + 8.0), y + 34.0, all, 50.0);
            ui.p.fill(r, 8.0, if ui.is_hot(id) { t.module_hover } else { t.over });
            // (two pills, five from the edge)
            let room = (r.w, r.h);
            let (long, deep) = edge.turn(room);
            let all = (long * 0.6).min(60.0);
            for (from, part) in [(0.0, 0.4), (0.46, 0.54)] {
                let b = edge.real(rect((long - all) / 2.0 + from * all, deep - 11.0, part * all, 6.0), room);
                ui.p.fill(b.offset(r.x, r.y), 2.5, if on { t.accent } else { t.fg2 });
            }
            if on {
                ui.p.stroke(r.inset(1.0, 1.0), 7.0, 2.0, t.accent);
            }
            ui.text(name, rect(r.x, r.bottom() + 14.0, r.w, 0.0), XS, if on { SEMIBOLD } else { MEDIUM }, if on { t.fg } else { t.fg2 }, Align::Center);
            ui.ring(id, r, 8.0);
            ui.hit(id, r);
        }
        y + 136.0
    }
    fn dock(&self, ui: &mut Ui, y: f32) -> f32 {
        let s = &self.set;
        let screens = win::screens().len().min(4);
        let (upright, y) = (s.edge.side(), self.edges(ui, y));
        ui.group(rect(VIEW.x, y, VIEW.w, if screens > 1 { 122.0 } else { 74.0 }));
        label(ui, y, 34.0, "Place", "");
        ui.choices(STAND, rect(VIEW.x + 14.0, y + 34.0, VIEW.w - 28.0, 28.0), &if upright { ["Centre", "Top", "Bottom", "Apart", "Full height"] } else { ["Centre", "Left", "Right", "Apart", "Full width"] }, win::STANDS.iter().position(|n| n.1 == s.stand).unwrap_or(0));
        if screens > 1 {
            pick(ui, SCREEN, y + 72.0, "Screen", &["Main", "2", "3", "4"][..screens], s.display.min(screens - 1));
        }
        let y = y + if screens > 1 { 138.0 } else { 90.0 };
        section(ui, y, "Keys");
        let y = y + 24.0;
        ui.group(rect(VIEW.x, y, VIEW.w, 122.0));
        label(ui, y, 34.0, "Open search", "");
        let taken = crate::TAKEN.get();
        if taken.0 {
            ui.text("Another app has this one, choose another", rect(VIEW.x + 110.0, y + 1.0, VIEW.w - 124.0, 34.0), XS, REGULAR, ui.t.fg2, Align::Right);
        }
        ui.choices(KEYS, rect(VIEW.x + 14.0, y + 34.0, VIEW.w - 28.0, 28.0), &win::SEARCH_KEYS.map(|k| k.1), s.search);
        switch(ui, FLIP + 9, y + 72.0, "Alt Shift D goes to the dock", if taken.1 { "Another app has this shortcut" } else { "Then arrows, Enter and Esc" }, s.keys);
        let y = y + 138.0;
        ui.group(rect(VIEW.x, y, VIEW.w, 192.0));
        switch(ui, MAGNIFY, y, "Magnify apps on hover", "", s.magnify);
        switch(ui, HIDE, y + 48.0, "Auto-hide the dock", "It comes back at its edge of the screen", s.auto_hide);
        switch(ui, RESERVE, y + 96.0, "Keep windows clear of the dock", if s.auto_hide { "Not while the dock hides by itself" } else { "Large windows end beside it" }, s.reserve);
        switch(ui, H24, y + 144.0, "24-hour clock", "", s.clock24);
        y + 200.0
    }
    /// Room for a card so wide in rows from `VIEW.x`; the next one stands beside it or below.
    fn place(&self, at: &mut (f32, f32), wide: f32) -> Rect {
        if at.0 > VIEW.x && at.0 + wide > VIEW.right() {
            *at = (VIEW.x, at.1 + self.z.bar + 32.0);
        }
        let r = rect(at.0, at.1, wide, self.z.bar + 24.0);
        at.0 += wide + 8.0;
        r
    }
    /// A tile as it stands on the dock, with its name under it. `on`: it is chosen; `add`: it can be added.
    fn shot(&self, ui: &mut Ui, at: &mut (f32, f32), id: usize, face: &Face, name: &str, on: bool, add: bool) {
        let (shared, bar, t) = (ui.p.shared(), self.z.bar, ui.t);
        let measure = |s: &str, size: f32, weight: u16| shared.measure(s, size, weight, None).0;
        let apps = &self.own.apps[..self.own.apps.len().min(6)];
        let wide = if *face == Face::Apps { apps.len() as f32 * (self.z.app + self.z.gap) + 8.0 } else { tiles::width(face, &self.z, &measure) };
        let all = wide.max(measure(name, XS, SEMIBOLD) + 16.0).clamp(78.0, VIEW.w);
        let r = self.place(at, all);
        if r.bottom() < VIEW.y || r.y > VIEW.bottom() {
            return;
        }
        ui.p.fill(r, 14.0, if on || ui.is_hot(id) { t.module_hover } else { t.module });
        if on {
            ui.p.stroke(r.inset(1.0, 1.0), 13.0, 2.0, t.accent);
        }
        let tile = rect(r.x + (all - wide) / 2.0, r.y + 2.0, wide, bar);
        if *face == Face::Apps {
            row_of_apps(ui.p, apps, tile.x + 6.0, tile.y, &self.z, if self.set.start_white { t.fg } else { rgb(0x2aa5ec) });
        } else {
            ui.p.inner(tile, |p| tiles::paint(face, &self.z, t, &self.own, p));
        }
        ui.text(name, rect(r.x, r.y + bar + 7.0, all, 0.0), XS, if on { SEMIBOLD } else { MEDIUM }, if on || ui.is_hot(id) { t.fg } else { t.fg2 }, Align::Center);
        if add && ui.is_hot(id) {
            ui.p.circle(r.right() - 10.0, r.y + 10.0, 9.0, t.fill);
            ui.icon(Icon::Plus, r.right() - 10.0, r.y + 10.0, 12.0, 3.0, Color::WHITE);
        }
        ui.ring(id, r, 14.0);
        ui.hit(id, r);
    }
    /// Everything there is in every look, as it would stand on the dock now: a press adds just that one.
    fn kinds(&self, ui: &mut Ui, y: f32) -> f32 {
        // (one empty pill is enough: the next widget goes there)
        let more = styles::pills(&self.set.widgets) < win::MOST_PILLS && self.set.widgets.iter().all(|w| w.what != What::Pill);
        ui.choices(TAB, rect(VIEW.x, y, VIEW.w - if more { 82.0 } else { 0.0 }, 28.0), &GROUPS.map(|g| g.0), self.tab);
        if more {
            ui.link(MORE, VIEW.right(), y + 14.0, "Add pill", Some(Icon::Plus));
        }
        let mut at = (VIEW.x, y + 4.0);
        let mut last = "";
        for (i, ((kind, w), f)) in self.adds.iter().zip(&self.samples).zip(&self.shots).enumerate() {
            if *kind != last {
                last = kind;
                at = (VIEW.x, at.1 + if i == 0 { 38.0 } else { self.z.bar + 38.0 });
                let (name, icon) = title(w.what);
                if at.1 < VIEW.bottom() && at.1 > VIEW.y - 24.0 {
                    ui.icon(icon, VIEW.x + 9.0, at.1 + 8.0, 14.0, 2.2, ui.t.fg2);
                    ui.text(name, rect(VIEW.x + 23.0, at.1, 300.0, 16.0), SM, SEMIBOLD, ui.t.fg, Align::Left);
                }
                at.1 += 22.0;
            }
            self.shot(ui, &mut at, NEW + i, f, looks::names(w.what).get(w.look).copied().unwrap_or(title(w.what).0), false, true);
        }
        at.1 + self.z.bar + 32.0
    }
    /// One widget: its looks, drawn as they would stand on the dock, and what else it can do.
    fn one(&self, ui: &mut Ui, y: f32, w: &Widget) -> f32 {
        back(ui, y, title(w.what).0);
        let mut y = y + 34.0;
        let names = looks::names(w.what);
        if !names.is_empty() && self.set.edge.side() {
            ui.text("At the side of the screen it keeps its smallest look.", rect(VIEW.x + 2.0, y, VIEW.w, 20.0), SM, REGULAR, ui.t.fg2, Align::Left);
            y += 32.0;
        } else if !names.is_empty() {
            let mut at = (VIEW.x, y);
            for (i, (face, name)) in self.shots.iter().zip(names).enumerate() {
                self.shot(ui, &mut at, LOOK + i, face, name, w.look == i, false);
            }
            y = at.1 + self.z.bar + 38.0;
        }
        // (the group is drawn first, so its rows are counted before)
        let there = w.what == What::Clock && w.look == 4;
        let num = looks::counts(w) || w.what == What::Media;
        let tall = match w.what { What::Apps => 288.0, What::Open => 48.0, _ if self.has_city(w) => 100.0, What::Tray => 66.0, What::Clock if there => 48.0 + 194.0, What::Clock | What::Extra(Extra::Time | Extra::Clip) => 48.0, What::Extra(Extra::World) => 242.0, What::Extra(Extra::Disk) if drives().len() > 1 => 48.0, _ => 0.0 } + if num { 48.0 } else { 0.0 };
        if tall > 0.0 {
            ui.group(rect(VIEW.x, y, VIEW.w, tall));
        }
        if num {
            let (say, help) = match w.what {
                What::Media => ("Stay when nothing plays", ""),
                _ if self.set.edge.side() => (if w.what == What::Clock { "Show date" } else { "Show number" }, "Under the picture"),
                What::Weather | What::Keys => ("Show words", "Beside the picture"),
                _ => ("Show number", "Also beside the picture"),
            };
            switch(ui, NUM, y, say, help, w.num);
            y += 48.0;
        }
        match w.what {
            What::Apps => {
                switch(ui, PEEKS, y, "Window previews on hover", "", self.set.previews);
                switch(ui, GROUP, y + 48.0, "One icon for each app", "Off: one for each window", self.set.group);
                switch(ui, BADGES, y + 96.0, "Badges and progress", "Unread messages, how far a copy is", self.set.badges);
                y += 96.0;
                switch(ui, START, y + 48.0, "Start button", "Opens Landing's own Start", self.set.start);
                pick(ui, LOGO, y + 96.0, "Start logo", &["Blue", "White"], self.set.start_white as usize);
                y += 192.0;
                choose(ui, y);
                y += 48.0;
            }
            What::Open => {
                choose(ui, y);
                y += 48.0;
            }
            _ if self.has_city(w) => {
                label(ui, y, 52.0, "City", "");
                ui.field(CITY, rect(VIEW.x + 110.0, y + 10.0, 236.0, 32.0), &self.city, "Where this PC is", false);
                ui.action(CITY_SET, rect(VIEW.right() - 12.0 - 78.0, y + 10.0, 78.0, 32.0), Icon::Check, "Set");
                pick(ui, UNITS, y + 52.0, "Degrees", &["Celsius", "Fahrenheit"], w.place.1 as usize);
                y += 100.0;
            }
            What::Tray => {
                self.slider(ui, ICONS, y, "Icons on the dock", "The rest stays behind the arrow", "");
                y += 66.0;
            }
            What::Clock => {
                switch(ui, H24, y, "24-hour clock", "", self.set.clock24);
                y += 48.0;
                if there {
                    label(ui, y, 30.0, "The other place", "");
                    cities(ui, y, |c| w.there == c);
                    y += 194.0;
                }
            }
            What::Extra(Extra::World) => {
                label(ui, y, 30.0, "Cities", "");
                ui.text("Up to six; the first ones stand on the dock", rect(VIEW.x + 70.0, y + 1.0, 340.0, 30.0), XS, REGULAR, ui.t.fg2, Align::Left);
                cities(ui, y, |c| w.towns.iter().any(|t| t == c));
                switch(ui, H24, y + 194.0, "24-hour clock", "", self.set.clock24);
                y += 242.0;
            }
            What::Extra(Extra::Time) => {
                switch(ui, H24, y, "24-hour clock", "", self.set.clock24);
                y += 48.0;
            }
            What::Extra(Extra::Disk) if drives().len() > 1 => {
                let l = drives();
                let names: Vec<String> = l.iter().map(|d| format!("{d}:")).collect();
                pick(ui, DRIVE, y, "Drive on the tile", &names.iter().map(|n| n.as_str()).collect::<Vec<_>>(), l.iter().position(|d| *d == w.drive).unwrap_or(0));
                y += 48.0;
            }
            What::Extra(Extra::Clip) => {
                switch(ui, NUM, y, "Remember what I copy", "In memory only, never on the disk", w.record);
                y += 48.0;
            }
            _ => {}
        }
        if has_links(w) {
            y = self.links(ui, y + if tall > 0.0 { 14.0 } else { 0.0 });
        }
        y += 12.0;
        let wide = ui.p.measure("Remove from the dock", SM, SEMIBOLD) + 24.0;
        let r = rect(VIEW.x, y, wide, 30.0);
        if ui.is_hot(REMOVE) {
            ui.p.fill(r, 15.0, ui.t.module_hover);
        }
        ui.text("Remove from the dock", r, SM, SEMIBOLD, ui.t.bad, Align::Center);
        ui.ring(REMOVE, r, 15.0);
        ui.hit(REMOVE, r);
        y + 38.0
    }
    /// The links to calendars that are elsewhere. (Of a link only the place is shown: the rest is a secret.)
    fn links(&self, ui: &mut Ui, y: f32) -> f32 {
        let (l, names) = (&self.set.calendars, crate::ics::names());
        section(ui, y, "Calendars from a link");
        let mut y = y + 24.0;
        ui.group(rect(VIEW.x, y, VIEW.w, l.len() as f32 * 40.0 + 86.0));
        for (i, u) in l.iter().enumerate() {
            let place = u.split('/').nth(2).unwrap_or_default();
            let (name, bad) = match names.get(i) { Some(Some(n)) => (n.as_str(), false), Some(None) => ("Couldn't be read", true), None => ("Reading", false) };
            ui.icon(Icon::Calendar, VIEW.x + 24.0, y + 20.0, 15.0, 2.0, ui.t.fg2);
            ui.text(name, rect(VIEW.x + 42.0, y, 180.0, 40.0), SM, MEDIUM, if bad { ui.t.bad } else { ui.t.fg }, Align::Left);
            ui.text(place, rect(VIEW.x + 230.0, y, VIEW.w - 276.0, 40.0), XS, REGULAR, ui.t.fg2, Align::Right);
            ui.button(UNLINK + i, rect(VIEW.right() - 38.0, y + 8.0, 24.0, 24.0), Icon::Close, 12.0);
            y += 40.0;
        }
        ui.field(LINK, rect(VIEW.x + 14.0, y + 12.0, VIEW.w - 116.0, 32.0), &self.link, "Paste a calendar's link", self.wrong);
        ui.action(LINK_ADD, rect(VIEW.right() - 12.0 - 80.0, y + 12.0, 80.0, 32.0), Icon::Plus, "Add");
        let (say, color) = if self.wrong { ("A calendar's link begins with https:// or webcal://", ui.t.bad) } else { ("Google: Secret address in iCal format. Outlook: Publish. iCloud: Public.", ui.t.fg2) };
        ui.text(say, rect(VIEW.x + 14.0, y + 52.0, VIEW.w - 28.0, 20.0), XS, REGULAR, color, Align::Left);
        y + 86.0
    }
    fn windows(&self, ui: &mut Ui, y: f32) -> f32 {
        ui.group(rect(VIEW.x, y, VIEW.w, 96.0));
        switch(ui, TASKBAR, y, "Hide the Windows taskbar", "It comes back when Landing closes", self.set.hide_taskbar);
        switch(ui, STARTS, y + 48.0, "Start with Windows", "", self.starts);
        let y = y + 112.0;
        section(ui, y, "Previous settings");
        let (y, n) = (y + 24.0, self.saved.len());
        ui.group(rect(VIEW.x, y, VIEW.w, if n == 0 { 48.0 } else { n as f32 * 40.0 }));
        if n == 0 {
            label(ui, y, 48.0, "Nothing saved yet", "One copy is made each time Landing starts, if something changed");
        }
        for (i, (_, say)) in self.saved.iter().enumerate() {
            let r = rect(VIEW.x, y + i as f32 * 40.0, VIEW.w, 40.0);
            if self.sure == Some(i) {
                if i > 0 {
                    ui.line(r.x + 14.0, r.y, r.w - 28.0);
                }
                ui.text("Use these? Those from now are kept.", rect(r.x + 14.0, r.y, 250.0, r.h), SM, MEDIUM, ui.t.fg, Align::Left);
                ui.link(SURE, r.right() - 8.0, r.cy(), "Restore", None);
                ui.link(CANCEL, r.right() - 72.0, r.cy(), "Cancel", None);
                continue;
            }
            row(ui, SAVED + i, r, i > 0);
            ui.icon(Icon::History, r.x + 24.0, r.cy(), 15.0, 2.0, ui.t.fg2);
            ui.text(say, rect(r.x + 44.0, r.y, 320.0, r.h), MD, MEDIUM, ui.t.fg, Align::Left);
        }
        let y = y + if n == 0 { 48.0 } else { n as f32 * 40.0 } + 14.0;
        let w = (VIEW.w - 16.0) / 3.0;
        ui.action(OUT, rect(VIEW.x, y, w, 34.0), Icon::Copy, "Save a copy");
        ui.action(IN, rect(VIEW.x + w + 8.0, y, w, 34.0), Icon::Open, "Use a copy");
        ui.action(FILES, rect(VIEW.x + 2.0 * (w + 8.0), y, w, 34.0), Icon::Folder, "Show files");
        ui.action(QUIT, rect(VIEW.x, y + 48.0, 140.0, 34.0), Icon::Power, "Close Landing");
        y + 90.0
    }
    fn slider(&self, ui: &mut Ui, id: usize, y: f32, say: &str, help: &str, unit: &str) {
        let ((lo, hi, _), v) = (range(id), self.value(id));
        label(ui, y, 30.0, say, "");
        let x = VIEW.x + 14.0 + ui.p.measure(say, MD, MEDIUM) + 10.0;
        ui.text(help, rect(x, y + 1.0, VIEW.right() - 70.0 - x, 30.0), XS, REGULAR, ui.t.fg2, Align::Left);
        ui.text(&format!("{v}{unit}"), rect(VIEW.right() - 74.0, y, 60.0, 30.0), SM, SEMIBOLD, ui.t.fg, Align::Right);
        ui.slider(id, bed(y), (v - lo) / (hi - lo), ui.t.light);
    }
}

/// A row of colours, the chosen one with a ring.
fn swatches(ui: &mut Ui, first: usize, y: f32, on: Option<Color>) {
    for (i, c) in keys::COLORS.into_iter().map(rgb).enumerate() {
        let (x, cy, id) = (VIEW.x + 32.0 + i as f32 * 47.5, y + 18.0, first + i);
        let r = rect(x - 13.0, cy - 13.0, 26.0, 26.0);
        ui.p.circle(x, cy, 11.0, c);
        ui.p.stroke(r.inset(2.0, 2.0), 11.0, 0.75, ui.t.track);
        if on == Some(c) || ui.is_hot(id) {
            ui.p.stroke(r.inset(-1.0, -1.0), 14.0, 2.0, if on == Some(c) { ui.t.accent } else { ui.t.track });
        }
        ui.ring(id, r, 13.0);
        ui.hit(id, r);
    }
}
/// The small heading over a group of the page.
fn section(ui: &Ui, y: f32, say: &str) {
    ui.spaced(&say.to_uppercase(), VIEW.x + 2.0, y + 7.5, XS, BOLD, ui.t.fg2, 0.66);
}
fn label(ui: &Ui, y: f32, h: f32, say: &str, help: &str) {
    let r = rect(VIEW.x + 14.0, y, VIEW.w - 90.0, h);
    ui.text(say, if help.is_empty() { r } else { rect(r.x, r.y + 8.0, r.w, 16.0) }, MD, MEDIUM, ui.t.fg, Align::Left);
    ui.text(help, rect(r.x, r.y + 25.0, r.w, 15.0), XS, REGULAR, ui.t.fg2, Align::Left);
}
/// The first four, as the buttons have room.
fn drives() -> Vec<char> {
    crate::hub::now().disks.iter().take(4).map(|d| d.letter).collect()
}
/// Whether it opens the calendar.
fn has_links(w: &Widget) -> bool {
    matches!(w.what, What::Clock | What::Extra(Extra::Time | Extra::Date))
}
/// The apps of the dock; Start has no picture of its own.
fn row_of_apps(p: &smooth_compose::Painter, apps: &[Option<std::rc::Rc<smooth_compose::Bitmap>>], x: f32, y: f32, z: &Sizes, logo: Color) {
    for (i, a) in apps.iter().enumerate() {
        let r = rect(x + i as f32 * (z.app + z.gap), y + (z.bar - z.app) / 2.0, z.app, z.app);
        match a {
            Some(a) => p.image_fit(a, r.center(z.app * 0.76, z.app * 0.76), 1.0),
            None => for (dx, dy) in [(-12.0, -12.0), (0.6, -12.0), (-12.0, 0.6), (0.6, 0.6)] {
                p.fill(rect(r.cx() + dx, r.cy() + dy, 11.4, 11.4), 1.0, logo);
            },
        }
    }
}
/// The cities to choose from, those that are on lit.
fn cities(ui: &mut Ui, y: f32, on: impl Fn(&str) -> bool) {
    for (i, (name, _)) in looks::CITIES.iter().enumerate() {
        let (r, id) = (rect(VIEW.x + 12.0 + (i % 5) as f32 * 84.8, y + 30.0 + (i / 5) as f32 * 26.0, 80.0, 23.0), TOWN + i);
        let on = on(name);
        if on || ui.is_hot(id) {
            ui.p.fill(r, 11.5, if on { ui.t.fill } else { ui.t.module_hover });
        }
        ui.text(name, r, XS, if on { SEMIBOLD } else { MEDIUM }, if on { Color::WHITE } else { ui.t.fg }, Align::Center);
        ui.ring(id, r, 11.5);
        ui.hit(id, r);
    }
}
/// The light under a row that can be pressed, and the line above it.
fn row(ui: &mut Ui, id: usize, r: Rect, line: bool) {
    if line {
        ui.line(r.x + 14.0, r.y, r.w - 28.0);
    }
    if ui.is_hot(id) {
        ui.p.fill(r.inset(4.0, 3.0), 12.0, ui.t.module_hover);
    }
    ui.ring(id, r.inset(4.0, 3.0), 12.0);
    ui.hit(id, r);
}
fn switch(ui: &mut Ui, id: usize, y: f32, say: &str, help: &str, on: bool) {
    row(ui, id, rect(VIEW.x, y, VIEW.w, 48.0), false);
    label(ui, y, 48.0, say, help);
    ui.toggle(VIEW.right() - 14.0, y + 24.0, on);
}
fn choose(ui: &mut Ui, y: f32) {
    row(ui, CHOOSE, rect(VIEW.x, y, VIEW.w, 48.0), false);
    label(ui, y, 48.0, "Add or remove apps", "");
    ui.icon(Icon::Right, VIEW.right() - 24.0, y + 24.0, 16.0, 2.0, ui.t.fg2);
}
fn pick(ui: &mut Ui, first: usize, y: f32, say: &str, names: &[&str], on: usize) {
    label(ui, y, 48.0, say, "");
    let w = names.len() as f32 * 88.0;
    ui.choices(first, rect(VIEW.right() - 14.0 - w, y + 10.0, w, 28.0), names, on);
}
fn back(ui: &mut Ui, y: f32, say: &str) {
    let r = rect(VIEW.x, y, 26.0, 26.0);
    ui.button(BACK, r, Icon::Left, 14.0);
    ui.text(say, rect(r.right() + 10.0, y, 300.0, 26.0), LG, SEMIBOLD, ui.t.fg, Align::Left);
}
