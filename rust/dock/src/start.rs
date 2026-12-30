//! Nimbus's own Start: every app on the left, pinned apps and the newest files on the right, and one search for all of it.
use crate::kit::*;
use crate::shelf::{fold, Shelf, What, PAGES};
use crate::drag::Grab;
use crate::{sum, words};
use crate::win::{self, Pin, Power};
use smooth_compose::Align;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub const WIDTH: f32 = 656.0;
pub const HEIGHT: f32 = 530.0;
pub const SEARCH: usize = 1;
const SETTINGS: usize = 2;
const LOCK: usize = 3;
const POWER: usize = 4;
/// Beside the open menu.
pub const OUT: usize = 5;
/// The answer in the search bar.
const SUM: usize = 6;
const PIN: usize = 100;
const RECENT: usize = 200;
const MENU: usize = 300;
const LIST: usize = 1_000;
/// What can be done with the chosen thing, beside what was found.
const SIDE: usize = 90_000;
const FOUND: usize = 100_000;

/// Where the list, or what was found, is seen.
const LEFT: Rect = Rect { x: 16.0, y: 70.0, w: 236.0, h: 400.0 };
const WHOLE: Rect = Rect { x: 16.0, y: 70.0, w: 624.0, h: 400.0 };
const RIGHT: Rect = Rect { x: 268.0, y: 70.0, w: 372.0, h: 400.0 };
const ROW: f32 = 38.0;
const HEAD: f32 = 27.0;
const BIG: f32 = 16.0;
/// The apps that were found, in one row; and what is beside the rest.
const CELLS: f32 = 92.0;
const BESIDE: f32 = 224.0;
const PICTURE: f32 = 126.0;
const CELL: f32 = 84.0;
/// Three rows of four.
const FULL: usize = 12;

struct Menu {
    /// Its corner; `up`: it stands on this point instead of hanging from it, its right side here.
    at: (f32, f32),
    up: bool,
    items: Vec<(usize, String)>,
    /// The app it is about, and what in the panel stays lit for it.
    app: Option<usize>,
    from: usize,
    ask: Option<Power>,
    since: Instant,
}
/// What a press leads to.
pub enum Do {
    Nothing,
    Again,
    Stay(Box<dyn FnOnce()>),
    Close(Box<dyn FnOnce()>),
    /// Pin this to the dock, or take it off.
    Dock(Pin),
}
pub struct Start {
    shelf: Rc<RefCell<Shelf>>,
    pub query: Field,
    /// Apps first (`row` of them), then the rest. `chosen` is what Enter opens, `first` was chosen by the search itself.
    found: Vec<What>,
    row: usize,
    chosen: usize,
    first: usize,
    /// What the pointer has just come to: it is chosen when it stays there.
    wait: Option<(usize, Instant)>,
    /// The answer to a sum or a question, as it is read and as it is copied.
    sum: Option<(String, String)>,
    said: Vec<words::Say>,
    copied: bool,
    /// The dock's own pins.
    pub docked: Vec<Pin>,
    scale: f32,
    scroll: Scroll,
    menu: Option<Menu>,
    icons: i32,
}

/// What stops together for the Tab key: the list, the pinned apps, the files, what was found.
pub fn group(id: usize) -> usize {
    [FOUND, SIDE, LIST, MENU, RECENT, PIN].into_iter().find(|g| id >= *g).unwrap_or(id)
}
pub fn bytes(n: u64) -> String {
    let (mut v, mut unit) = (n as f64, 0);
    while v >= 999.5 && unit < 4 {
        (v, unit) = (v / 1024.0, unit + 1);
    }
    format!("{v:.*} {}", (unit > 0 && v < 9.95) as usize, ["bytes", "KB", "MB", "GB", "TB"][unit])
}
pub fn ago(then: u64) -> String {
    let m = win::now_ms().saturating_sub(then) / 60_000;
    let many = |n: u64, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    match m {
        0 => "Now".into(),
        1..=59 => format!("{m} min"),
        60..=1439 => format!("{} h", m / 60),
        1440..=2879 => "Yesterday".into(),
        2880..=20_159 => many(m / 1440, "day"),
        20_160..=86_399 => many(m / 10_080, "week"),
        86_400..=525_599 => many(m / 43_200, "month"),
        _ => many(m / 525_600, "year"),
    }
}
/// The nearest thing in this direction: straight on counts more than aside.
fn beside(hits: &[(Rect, usize)], from: Rect, (dx, dy): (f32, f32)) -> Option<usize> {
    let gap = |a0: f32, a1: f32, b0: f32, b1: f32| (b0 - a1).max(a0 - b1).max(0.0);
    hits.iter()
        .filter_map(|(r, id)| {
            let along = (r.cx() - from.cx()) * dx + (r.cy() - from.cy()) * dy;
            let clear = if dx != 0.0 { gap(from.x, from.right(), r.x, r.right()) } else { gap(from.y, from.bottom(), r.y, r.bottom()) };
            let aside = if dx != 0.0 { gap(from.y, from.bottom(), r.y, r.bottom()) } else { gap(from.x, from.right(), r.x, r.right()) };
            let off = if dx != 0.0 { (r.cy() - from.cy()).abs() } else { (r.cx() - from.cx()).abs() };
            (along > 1.0 && *id != OUT && *r != from).then_some((clear + aside * 3.0 + off * 0.2, *id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|b| b.1)
}

impl Start {
    /// `scale`: how many pixels one of its units is.
    pub fn new(shelf: Rc<RefCell<Shelf>>, scale: f32, docked: Vec<Pin>) -> Start {
        shelf.borrow_mut().load();
        Start { shelf, query: Field::default(), found: vec![], row: 0, chosen: 0, first: 0, wait: None, sum: None, said: vec![], copied: false, docked, scale, scroll: Scroll::default(), menu: None, icons: Start::icons(scale) }
    }
    /// How large the pictures of apps are read.
    pub fn icons(scale: f32) -> i32 {
        [32, 48, 64, 96].into_iter().find(|s| *s as f32 >= 38.0 * scale).unwrap_or(128)
    }
    pub fn fetch(&self) {
        self.shelf.borrow_mut().fetch(self.icons);
    }
    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }
    /// What the open menu belongs to.
    pub fn menu_of(&self) -> Option<usize> {
        self.menu.as_ref().map(|m| m.from)
    }
    fn searching(&self) -> bool {
        !self.found.is_empty()
    }
    /// The words or the things changed. Returns what is chosen now.
    pub fn search(&mut self) -> Option<usize> {
        let (words, moved) = (self.query.value(), self.chosen != self.first);
        let (mut found, mut first) = self.shelf.borrow_mut().find(&words);
        self.sum = sum::answer(&words).map(|v| (sum::text(v, ","), sum::text(v, ""))).or_else(|| self.answer(&words));
        self.said = if self.sum.is_some() || words.trim().is_empty() { vec![] } else { words::asked(&words, &win::settings()) };
        // (after the apps; a clear request is what Enter does)
        let apps = found.iter().filter(|f| matches!(f, What::App(_))).count();
        found.splice(apps..apps, (0..self.said.len()).map(What::Say));
        if self.said.first().is_some_and(|s| s.what.first() || found.len() == apps + self.said.len() + 1 && apps == 0) {
            first = apps;
        } else if first >= apps && apps > 0 || first > 0 {
            first += self.said.len();
        }
        while found.len() - apps > 8 {
            found.remove(found.len() - 2);
        }
        // (a sum is answered in the bar, and the rest of Start stays as it is)
        if (found == [What::Web] && sum::begun(&words)) || (self.sum.is_some() && sum::answer(&words).is_none()) {
            found.clear();
        }
        self.row = found.iter().filter(|f| matches!(f, What::App(_))).count();
        (self.found, self.first) = (found, first);
        self.choose(if moved { self.chosen.min(self.found.len().max(1) - 1) } else { first });
        self.limit();
        self.best()
    }
    /// What isn't a sum but has an answer: units, money, the time somewhere.
    fn answer(&self, typed: &str) -> Option<(String, String)> {
        if let Some(a) = words::convert(typed).or_else(|| words::time(typed, win::settings().clock24)) {
            return Some(a);
        }
        let (n, from, to) = words::money(typed)?;
        Some(match self.shelf.borrow_mut().rate(&from, &to) {
            Some(Some(r)) => { let v = (n * r * 100.0).round() / 100.0; (format!("{} {to}", sum::text(v, ",")), sum::text(v, "")) }
            Some(None) => ("no rate now".into(), String::new()),
            None => ("…".into(), String::new()),
        })
    }
    fn choose(&mut self, i: usize) {
        if i != self.chosen {
            self.copied = false;
        }
        (self.chosen, self.wait) = (i, None);
        if let Some(What::File(f)) = self.found.get(i) {
            let mut s = self.shelf.borrow_mut();
            let Some(file) = s.files().get(*f).cloned() else { return };
            s.look_at(&file, (BESIDE * self.scale).ceil() as i32, false);
        }
    }
    /// What Enter does when nothing else is chosen.
    pub fn best(&self) -> Option<usize> {
        if self.searching() { Some(FOUND + self.chosen) } else { self.sum.as_ref().map(|_| SUM) }
    }
    /// The pointer is on this now. (On its way to the actions it crosses other things: those don't count.)
    pub fn point(&mut self, on: Option<usize>) {
        self.wait = on.filter(|i| group(*i) == FOUND && i - FOUND != self.chosen).map(|i| (i - FOUND, Instant::now()));
    }
    pub fn typed(&mut self, what: Edit) -> Option<usize> {
        self.menu = None;
        let before = self.query.value();
        self.query.edit(what);
        if self.query.value() != before {
            (self.scroll.at, self.scroll.to, self.copied) = (0.0, 0.0, false);
            (self.chosen, self.first) = (0, 0);
        }
        self.search()
    }

    /// Every row of the list: where it begins, its app, or the letter above the next ones.
    fn rows(&self) -> (Vec<(f32, std::result::Result<usize, char>)>, f32) {
        let (mut out, mut y, mut under) = (vec![], 4.0, None);
        for (i, a) in self.shelf.borrow().apps.iter().enumerate() {
            let c = a.letter();
            if under != Some(c) {
                under = Some(c);
                out.push((y, Err(c)));
                y += 26.0;
            }
            out.push((y, Ok(i)));
            y += ROW;
        }
        (out, y + 6.0)
    }
    /// Where each thing found is: apps in a row, the rest under each other with some space between its kinds.
    fn places(&self) -> Vec<Rect> {
        let w = WHOLE.w / 5.0;
        let mut y = if self.row > 0 { WHOLE.y + 2.0 + CELLS + 12.0 } else { WHOLE.y + 2.0 };
        self.found.iter().enumerate().map(|(i, f)| {
            if i < self.row {
                return rect(WHOLE.x + i as f32 * w, WHOLE.y + 2.0, w, CELLS);
            }
            if i > self.row && std::mem::discriminant(f) != std::mem::discriminant(&self.found[i - 1]) {
                y += 10.0;
            }
            y += ROW;
            rect(WHOLE.x, y - ROW, WHOLE.w - BESIDE - 16.0, ROW)
        }).collect()
    }
    fn limit(&mut self) {
        let most = if self.searching() { 0.0 } else { (self.rows().1 - LEFT.h).max(0.0) };
        (self.scroll.to, self.scroll.at) = (self.scroll.to.clamp(0.0, most), self.scroll.at.clamp(0.0, most));
    }
    pub fn wheel(&mut self, rows: f32) {
        self.menu = None;
        self.scroll.to -= rows * ROW;
        self.limit();
    }
    /// One step of the list's movement; whether it moved.
    pub fn glide(&mut self) -> bool {
        if let Some((i, _)) = self.wait.filter(|w| w.1.elapsed() > Duration::from_millis(110)) {
            self.choose(i);
            return true;
        }
        self.scroll.glide()
    }
    pub fn moving(&self) -> bool {
        self.scroll.moving() || self.wait.is_some()
    }
    /// Moves the list so that this is seen.
    pub fn reveal(&mut self, id: usize) {
        let (top, h) = match group(id) {
            LIST => match self.rows().0.iter().find(|r| r.1 == Ok(id - LIST)) { Some(r) => (r.0 - 26.0, ROW + 32.0), None => return },
            FOUND => return self.choose(id - FOUND),
            _ => return,
        };
        self.scroll.to = self.scroll.to.max(top + h - LEFT.h).min(top);
        self.limit();
    }
    /// Where the arrows go from `on`.
    pub fn next(&self, on: Option<usize>, (dx, dy): (i32, i32), hits: &[(Rect, usize)]) -> Option<usize> {
        let last = self.shelf.borrow().apps.len().saturating_sub(1);
        let step = |base: usize, last: usize, i: usize| base + (i as i32 - base as i32 + dy).clamp(0, last as i32) as usize;
        match on {
            Some(i) if group(i) == LIST && dx == 0 && !self.has_menu() => Some(step(LIST, last, i)),
            Some(i) if group(i) == SIDE && !self.has_menu() => Some(if dx < 0 { FOUND + self.chosen } else { step(SIDE, self.actions().len().max(1) - 1, i) }),
            _ if self.searching() && !self.has_menu() => {
                let (i, last) = (on.filter(|i| group(*i) == FOUND).map_or(self.chosen, |i| i - FOUND), self.found.len() - 1);
                Some(match (dx, dy) {
                    (1.., _) if i + 1 >= self.row => SIDE,
                    (1.., _) => FOUND + i + 1,
                    (..=-1, _) => FOUND + if i < self.row { i.saturating_sub(1) } else { i },
                    (_, 1..) => FOUND + if i < self.row { self.row } else { (i + dy as usize).min(last) },
                    // (from the list to the first of the apps, which is above it)
                    _ => FOUND + if i < self.row { i } else if i == self.row { 0 } else { (i as i32 + dy).max(self.row as i32) as usize },
                })
            }
            _ => {
                let from = on.filter(|i| *i != SUM).or(Some(SEARCH)).and_then(|i| hits.iter().find(|h| h.1 == i)).map(|h| h.0)?;
                beside(hits, from, (dx.signum() as f32, dy.signum() as f32)).or(on)
            }
        }
    }
    /// Whether an arrow to the side goes to another thing, instead of along the words.
    pub fn aside(&self, on: Option<usize>, right: bool) -> bool {
        let i = on.filter(|i| group(*i) == FOUND).map_or(self.chosen, |i| i - FOUND);
        self.searching() && if right { self.query.at == self.query.text.len() } else { on.is_some_and(|i| group(i) == SIDE) || (1..self.row).contains(&i) }
    }
    pub fn ends(&self, end: bool) -> usize {
        LIST + if end { self.shelf.borrow().apps.len().saturating_sub(1) } else { 0 }
    }

    fn app_of(&self, id: usize) -> Option<usize> {
        match group(id) {
            PIN => self.shelf.borrow().pinned().get(id - PIN).copied(),
            LIST => Some(id - LIST),
            FOUND => match self.found.get(id - FOUND)? { What::App(i) => Some(*i), _ => None },
            _ => None,
        }
    }
    /// The menu of the app under this; what is chosen in it.
    pub fn open_menu(&mut self, id: usize, at: (f32, f32), docked: &[Pin]) -> Option<usize> {
        self.menu = None;
        let app = self.app_of(id)?;
        let s = self.shelf.borrow();
        let a = s.apps.get(app)?;
        let pinned = s.pinned().iter().position(|p| *p == app);
        let mut items: Vec<(usize, String)> = Vec::new();
        let mut add = |n: usize, what: &str| items.push((if n == 0 { 0 } else if n == NOTE { NOTE } else { MENU + n }, what.into()));
        match pinned {
            Some(at) => {
                add(1, "Unpin from Start");
                if at > 0 {
                    add(2, "Move left");
                }
                if at + 1 < s.pinned().len() {
                    add(3, "Move right");
                }
            }
            None if s.pinned().len() >= FULL => add(NOTE, "Start is full: unpin an app first"),
            None => add(1, "Pin to Start"),
        }
        let pin = a.pin();
        if win::can_launch(&pin.target) {
            add(4, if docked.iter().any(|p| p.is(&pin.target, &pin.exe)) { "Unpin from dock" } else { "Pin to dock" });
        }
        add(0, "");
        let program = a.exe.to_lowercase().ends_with(".exe") && win::can_launch(&a.exe);
        if program {
            add(5, "Run as administrator");
            add(6, "Open file location");
        }
        add(7, "Uninstall in Settings");
        drop(s);
        self.menu = Some(Menu { at, up: false, items, app: Some(app), from: id, ask: None, since: Instant::now() });
        self.first()
    }
    /// What the keyboard begins with in the menu: for a question, the answer that does nothing.
    pub fn first(&self) -> Option<usize> {
        let m = self.menu.as_ref()?;
        m.items.iter().filter(|i| i.0 != 0 && i.0 != NOTE).map(|i| i.0).nth(m.ask.is_some() as usize)
    }
    /// Esc: closes the menu, or forgets the words. Whether there was one of them.
    pub fn back(&mut self) -> bool {
        if self.menu.take().is_some() {
            return true;
        }
        let was = !self.query.text.is_empty();
        self.query = Field::default();
        (self.scroll.at, self.scroll.to, self.chosen, self.first, self.copied) = (0.0, 0.0, 0, 0, false);
        self.search();
        was
    }

    /// What can be done with the chosen thing. The numbers are those of `on_app`; from 30 they are about files.
    fn actions(&self) -> Vec<(usize, Icon, &'static str)> {
        let s = self.shelf.borrow();
        let first = match self.found.get(self.chosen) {
            Some(What::Say(i)) => match self.said[*i].what { words::Order::Add(_) => "Add to the dock", words::Order::Press(_) | words::Order::Setup => "Open", _ => "Do it" },
            _ => "Open",
        };
        let mut out = vec![(0, Icon::Enter, first)];
        match self.found.get(self.chosen) {
            Some(What::App(i)) => {
                let a = &s.apps[*i];
                let (on, pin) = (s.pinned().contains(i), a.pin());
                if on || s.pinned().len() < FULL {
                    out.push((1, Icon::Pin, if on { "Unpin from Start" } else { "Pin to Start" }));
                }
                if win::can_launch(&pin.target) {
                    out.push((4, Icon::Pin, if self.docked.iter().any(|p| p.is(&pin.target, &pin.exe)) { "Unpin from dock" } else { "Pin to dock" }));
                }
                if a.exe.to_lowercase().ends_with(".exe") && win::can_launch(&a.exe) {
                    out.extend([(5, Icon::Shield, "Run as administrator"), (6, Icon::Open, "Open file location")]);
                }
            }
            Some(What::File(_)) => out.extend([(30, Icon::Open, "Show in folder"), if self.copied { (31, Icon::Check, "Copied") } else { (31, Icon::Copy, "Copy") }]),
            _ => {}
        }
        out
    }
    /// The app or file under this, to be dragged away.
    pub fn grab(&self, id: usize) -> Option<Grab> {
        let s = self.shelf.borrow();
        if let Some(a) = self.app_of(id).and_then(|i| s.apps.get(i)) {
            let pin = Some(a.pin()).filter(|p| win::can_launch(&p.target) && !self.docked.iter().any(|d| d.is(&p.target, &p.exe)));
            return Some(Grab { paths: vec![a.target()], app: true, pin });
        }
        let file = match group(id) {
            RECENT => s.recent.get(id - RECENT),
            FOUND => match self.found.get(id - FOUND)? { What::File(i) => s.files().get(*i), _ => None },
            _ => None,
        }?;
        Some(Grab { paths: vec![file.path.to_string_lossy().into()], app: false, pin: None })
    }
    pub fn act(&mut self, id: usize) -> Do {
        let open = |what: String| Do::Close(Box::new(move || win::show(&what)));
        match group(id) {
            OUT => {
                self.menu = None;
                Do::Again
            }
            SETTINGS => open("ms-settings:".into()),
            LOCK => Do::Close(Box::new(|| win::power(Power::Lock))),
            POWER => {
                let items = [(11, "Sleep"), (12, "Restart"), (13, "Shut down"), (14, "Sign out")].map(|i| (MENU + i.0, i.1.to_string())).into();
                self.menu = Some(Menu { at: (WHOLE.right(), 476.0), up: true, items, app: None, from: POWER, ask: None, since: Instant::now() });
                Do::Again
            }
            MENU => self.chosen(id - MENU),
            RECENT => self.shelf.borrow().recent.get(id - RECENT).map_or(Do::Nothing, |f| open(f.path.to_string_lossy().into())),
            SUM => {
                let Some(v) = self.sum.as_ref().map(|s| s.1.clone()).filter(|s| !s.is_empty()) else { return Do::Nothing };
                self.copied = true;
                Do::Stay(Box::new(move || crate::copied(win::copy_text(&v))))
            }
            SIDE => {
                let (Some(what), Some(chosen)) = (self.actions().get(id - SIDE).map(|a| a.0), self.found.get(self.chosen).copied()) else { return Do::Nothing };
                match (what, chosen) {
                    (0, _) => self.act(FOUND + self.chosen),
                    (_, What::App(i)) => self.on_app(i, what),
                    (_, What::File(i)) => {
                        let path = self.shelf.borrow().files()[i].path.to_string_lossy().into_owned();
                        if what == 30 {
                            return Do::Close(Box::new(move || win::reveal(&path)));
                        }
                        self.copied = true;
                        Do::Stay(Box::new(move || crate::copied(win::copy_files(&[path], false))))
                    }
                    _ => Do::Nothing,
                }
            }
            FOUND => {
                let s = self.shelf.borrow();
                match self.found.get(id - FOUND).copied() {
                    Some(What::App(i)) => open(s.apps[i].target()),
                    Some(What::Page(i)) => open(format!("ms-settings:{}", PAGES[i].1)),
                    Some(What::File(i)) => open(s.files()[i].path.to_string_lossy().into()),
                    Some(What::Say(i)) => { let what = self.said[i].what.clone(); Do::Close(Box::new(move || what.run())) }
                    Some(What::Web) => open(format!("https://www.google.com/search?q={}", encoded(&self.query.value()))),
                    None => Do::Nothing,
                }
            }
            PIN | LIST => self.app_of(id).and_then(|i| self.shelf.borrow().apps.get(i).map(|a| a.target())).map_or(Do::Nothing, open),
            _ => Do::Nothing,
        }
    }
    fn chosen(&mut self, what: usize) -> Do {
        let ask = |p: Power, words: &str| Some((p, vec![(MENU + 20, words.to_string()), (MENU + 21, "Cancel".into()), (0, String::new()), (NOTE, "Unsaved work in open apps may be lost".into())]));
        let asked = match what {
            12 => ask(Power::Restart, "Restart now"),
            13 => ask(Power::ShutDown, "Shut down now"),
            14 => ask(Power::SignOut, "Sign out now"),
            _ => None,
        };
        let Some(m) = &mut self.menu else { return Do::Nothing };
        if let Some((p, items)) = asked {
            (m.ask, m.items, m.since) = (Some(p), items, Instant::now());
            return Do::Again;
        }
        if what == 20 {
            // (the second half of a double click isn't an answer)
            return match m.ask {
                Some(p) if m.since.elapsed() > Duration::from_millis(500) => Do::Close(Box::new(move || win::power(p))),
                _ => Do::Nothing,
            };
        }
        let app = m.app;
        self.menu = None;
        if what == 11 {
            return Do::Close(Box::new(|| win::power(Power::Sleep)));
        }
        app.map_or(Do::Again, |i| self.on_app(i, what))
    }
    fn on_app(&mut self, app: usize, what: usize) -> Do {
        let mut s = self.shelf.borrow_mut();
        let Some(a) = s.apps.get(app) else { return Do::Again };
        let (id, exe, args) = (a.id.clone(), a.exe.clone(), a.args.clone());
        match what {
            1..=3 => {
                // (those of apps that have gone are kept: they may come back)
                let mut pins = s.pins.clone();
                let seen: Vec<String> = s.pinned().iter().map(|i| s.apps[*i].id.clone()).collect();
                let at = |id: &String| pins.iter().position(|p| p == id);
                match (what, at(&id)) {
                    (1, Some(i)) => { pins.remove(i); }
                    (1, None) => pins.push(id),
                    (_, Some(i)) => {
                        let j = seen.iter().position(|p| *p == id).and_then(|j| if what == 2 { j.checked_sub(1) } else { Some(j + 1) }).and_then(|j| at(seen.get(j)?));
                        if let Some(j) = j {
                            pins.swap(i, j);
                        }
                    }
                    _ => {}
                }
                if let Err(e) = win::save_start_pins(&pins) {
                    return Do::Stay(Box::new(move || crate::say(Default::default(), &format!("Couldn't save the pinned apps: {e}"))));
                }
                s.pins = pins;
                Do::Again
            }
            4 => Do::Dock(a.pin()),
            5 => Do::Close(Box::new(move || win::as_admin(&exe, &args))),
            6 => Do::Close(Box::new(move || win::reveal(&exe))),
            7 => Do::Close(Box::new(|| win::show("ms-settings:appsfeatures"))),
            _ => Do::Again,
        }
    }

    pub fn paint(&self, ui: &mut Ui) {
        let t = ui.t;
        let r = rect(WHOLE.x, 14.0, WHOLE.w, 44.0);
        ui.icon(Icon::Search, r.x + 26.0, r.cy(), 18.0, 2.0, t.fg2);
        let at = rect(r.x + 48.0, r.y, r.w - 62.0, r.h);
        let sum = self.sum.as_ref().filter(|_| !self.searching());
        // the answer, or what Enter opens, goes on where the words end
        let (after, bold) = match sum {
            Some(v) => (" = ".to_string(), v.0.clone()),
            None => (self.rest(), String::new()),
        };
        let words: String = self.query.text.iter().collect();
        let x = at.x + ui.p.measure(&words, BIG, REGULAR) + 3.0;
        let sum = sum.filter(|s| !s.1.is_empty());
        let room = at.right() - x - if sum.is_some() { 84.0 } else { 0.0 };
        if self.query.at == self.query.text.len() && room > 40.0 {
            ui.text(&after, rect(x, r.y, room, r.h), BIG, REGULAR, t.fg.alpha(0.62), Align::Left);
            let w = if bold.is_empty() { 0.0 } else { ui.p.measure("= ", BIG, REGULAR).max(ui.p.measure("=", BIG, REGULAR) + 5.0) + 4.0 };
            ui.text(&bold, rect(x + w, r.y, room - w, r.h), BIG, SEMIBOLD, t.fg, Align::Left);
        }
        ui.typed(SEARCH, at, &self.query, "Search, sums, “5 km to miles”, “volume 30”", BIG);
        ui.ring(SEARCH, r.inset(2.0, 4.0), 12.0);
        ui.hit(SEARCH, r);
        if sum.is_some() {
            let (word, icon) = if self.copied { ("Copied", Icon::Check) } else { ("Copy", Icon::Enter) };
            let b = rect(r.right() - 82.0, r.cy() - 14.0, 82.0, 28.0);
            if ui.is_hot(SUM) && !ui.keys {
                ui.p.fill(b, 10.0, t.module_hover);
            }
            ui.icon(icon, b.right() - 18.0, b.cy(), 14.0, 2.0, t.fg2);
            ui.text(word, rect(b.x, b.y, b.w - 32.0, b.h), SM, REGULAR, t.fg2, Align::Right);
            ui.hit(SUM, b);
        }
        ui.line(WHOLE.x, 62.0, WHOLE.w);
        if self.searching() {
            self.paint_found(ui);
        } else {
            self.paint_list(ui);
            self.paint_right(ui);
            self.paint_foot(ui);
        }
        if let Some(m) = &self.menu {
            ui.popup(m.at, m.up, &m.items, OUT);
        }
    }
    fn lit(&self, ui: &Ui, id: usize) -> bool {
        ui.is_hot(id) || self.menu.as_ref().is_some_and(|m| m.from == id)
    }
    fn head(&self, ui: &Ui, words: &str, x: f32, y: f32) {
        ui.spaced(&words.to_uppercase(), x + 4.0, y + 11.0, XS, BOLD, ui.t.fg2, 0.66);
    }
    fn picture(&self, ui: &Ui, app: usize, r: Rect) {
        let s = self.shelf.borrow();
        match s.icon(&s.apps[app].id) {
            Some(Some(b)) => ui.p.image_small(&b, r),
            _ => ui.p.fill(r, r.w * 0.24, ui.t.module), // (being read, or it has none)
        }
    }
    /// A row that can be pressed, in a group; only what is seen of it counts.
    fn row(&self, ui: &mut Ui, id: usize, r: Rect, seen: Rect) {
        let inner = r.inset(6.0, 0.0);
        if self.lit(ui, id) {
            ui.p.fill(inner, 10.0, ui.t.module_hover);
        }
        ui.ring(id, inner.inset(2.0, 2.0), 8.0);
        let (top, end) = (r.y.max(seen.y), r.bottom().min(seen.bottom()));
        if end - top > 4.0 {
            ui.hit(id, rect(r.x, top, r.w, end - top));
        }
    }

    fn paint_list(&self, ui: &mut Ui) {
        ui.group(LEFT);
        let (rows, tall) = self.rows();
        if rows.is_empty() {
            ui.text(if self.shelf.borrow().loaded { "Windows gave no list of apps" } else { "Reading your apps…" }, LEFT.inset(12.0, 0.0), SM, REGULAR, ui.t.fg2, Align::Center);
            return;
        }
        let seen = LEFT.inset(0.0, 1.0);
        ui.p.clip(seen);
        for (y, what) in rows {
            let y = LEFT.y + y - self.scroll.at;
            if y + ROW < seen.y || y > seen.bottom() {
                continue;
            }
            match what {
                Err(c) => ui.text(&c.to_string(), rect(LEFT.x + 14.0, y + 3.0, 40.0, 22.0), XS, BOLD, ui.t.fg2, Align::Left),
                Ok(i) => {
                    let r = rect(LEFT.x, y, LEFT.w, ROW);
                    self.row(ui, LIST + i, r, seen);
                    self.picture(ui, i, rect(r.x + 14.0, r.y + 7.0, 24.0, 24.0));
                    ui.text(&self.shelf.borrow().apps[i].name, rect(r.x + 48.0, r.y, r.w - 62.0, r.h), SM, REGULAR, ui.t.fg, Align::Left);
                }
            }
        }
        ui.thumb(seen, tall, self.scroll.at);
        ui.p.unclip();
    }
    fn paint_right(&self, ui: &mut Ui) {
        let (t, s) = (ui.t, self.shelf.borrow());
        let (pins, x) = (s.pinned(), RIGHT.x);
        self.head(ui, "Pinned", x, RIGHT.y);
        let mut y = RIGHT.y + HEAD;
        let w = (RIGHT.w - 6.0) / 4.0;
        for (i, app) in pins.iter().take(FULL).enumerate() {
            let r = rect(x + (i % 4) as f32 * (w + 2.0), y + (i / 4) as f32 * (CELL + 2.0), w, CELL);
            if self.lit(ui, PIN + i) {
                ui.p.fill(r, 12.0, t.module_hover);
            }
            let k = if ui.down == Some(PIN + i) { 0.94 } else { 1.0 };
            self.picture(ui, *app, rect(r.cx() - 19.0, r.y + 11.0, 38.0, 38.0).center(38.0 * k, 38.0 * k));
            ui.text(&s.apps[*app].name, rect(r.x + 4.0, r.y + 58.0, r.w - 8.0, 14.0), XS, REGULAR, t.fg, Align::Center);
            ui.ring(PIN + i, r.inset(2.0, 2.0), 10.0);
            ui.hit(PIN + i, r);
        }
        if pins.is_empty() && s.loaded {
            ui.text("Right-click an app to pin it here", rect(x, y, RIGHT.w, CELL), SM, REGULAR, t.fg2, Align::Center);
        }
        let lines = pins.len().min(FULL).div_ceil(4).max(1) as f32;
        y += lines * (CELL + 2.0) - 2.0 + 14.0;
        self.head(ui, "Recent", x, y);
        y += HEAD;
        let n = s.recent.len().min(((RIGHT.bottom() - y) / ROW) as usize);
        let g = rect(x, y, RIGHT.w, if n == 0 { 56.0 } else { n as f32 * ROW });
        ui.group(g);
        if n == 0 {
            ui.text("New downloads and screenshots show up here", g, SM, REGULAR, t.fg2, Align::Center);
        }
        for (i, f) in s.recent.iter().take(n).enumerate() {
            let r = rect(x, y + i as f32 * ROW, RIGHT.w, ROW);
            self.row(ui, RECENT + i, r, r);
            self.file(ui, r, f.icon, &f.name, &ago(f.when));
        }
    }
    /// A row with a small icon, a name, and a word on the right.
    fn file(&self, ui: &Ui, r: Rect, icon: Icon, name: &str, more: &str) {
        ui.tile(rect(r.x + 14.0, r.cy() - 12.0, 24.0, 24.0), icon);
        self.words(ui, r, name, more);
    }
    fn words(&self, ui: &Ui, r: Rect, name: &str, more: &str) {
        let w = ui.p.measure(more, XS, REGULAR).ceil().min(r.w * 0.4);
        ui.text(name, rect(r.x + 48.0, r.y, r.w - 48.0 - 14.0 - w - 12.0, r.h), SM, REGULAR, ui.t.fg, Align::Left);
        ui.text(more, rect(r.right() - 14.0 - w, r.y, w + 1.0, r.h), XS, REGULAR, ui.t.fg2, Align::Right);
    }

    fn name(&self, what: What) -> String {
        let s = self.shelf.borrow();
        match what {
            What::App(i) => s.apps[i].name.clone(),
            What::Page(i) => PAGES[i].0.into(),
            What::File(i) => s.files()[i].name.clone(),
            What::Say(i) => self.said[i].name.clone(),
            What::Web => format!("Search the web for “{}”", self.query.value()),
        }
    }
    /// What stands behind the typed words: the end of the chosen name, or the whole of it.
    fn rest(&self) -> String {
        let Some(what) = self.found.get(self.chosen).filter(|w| **w != What::Web) else { return String::new() };
        let (name, typed) = (self.name(*what), self.query.value());
        let begins: String = name.chars().take(typed.chars().count()).collect();
        if fold(&begins) == fold(&typed) && self.query.text.last().is_some_and(|c| *c != ' ') { name.chars().skip(typed.chars().count()).collect() } else { format!(" – {name}") }
    }
    fn paint_found(&self, ui: &mut Ui) {
        let t = ui.t;
        let places = self.places();
        for (i, (r, what)) in places.iter().zip(&self.found).enumerate() {
            let (id, on) = (FOUND + i, i == self.chosen);
            if on || self.lit(ui, id) {
                ui.p.fill(*r, 12.0, if on { t.module_hover } else { t.module });
            }
            ui.hit(id, *r);
            let name = self.name(*what);
            if let What::App(a) = what {
                let k = if ui.down == Some(id) { 0.94 } else { 1.0 };
                self.picture(ui, *a, rect(r.cx() - 18.0, r.y + 14.0, 36.0, 36.0).center(36.0 * k, 36.0 * k));
                ui.text(&name, rect(r.x + 6.0, r.y + 60.0, r.w - 12.0, 18.0), SM, REGULAR, t.fg, Align::Center);
                continue;
            }
            let (icon, more) = match what {
                What::File(f) => { let s = self.shelf.borrow(); let f = &s.files()[*f]; (f.icon, ago(f.when)) }
                What::Say(i) => (self.said[*i].icon, self.said[*i].more.into()),
                What::Web => (Icon::Globe, String::new()),
                _ => (Icon::Settings, String::new()),
            };
            ui.icon(icon, r.x + 26.0, r.cy(), 18.0, 1.8, t.fg2);
            self.words(ui, *r, &name, &more);
        }
        self.paint_beside(ui, places.get(self.row).map_or(WHOLE.y, |r| r.y));
    }
    /// The chosen thing: what it is, and what can be done with it.
    fn paint_beside(&self, ui: &mut Ui, top: f32) {
        let (t, x) = (ui.t, WHOLE.right() - BESIDE);
        let Some(what) = self.found.get(self.chosen) else { return };
        let mut y = top;
        let more = match what {
            What::App(_) => "App".to_string(),
            What::Page(_) => "Windows settings".into(),
            What::Say(i) => self.said[*i].more.into(),
            What::Web => "Opens in your browser".into(),
            What::File(i) => {
                let s = self.shelf.borrow();
                let f = &s.files()[*i];
                let look = s.look.as_ref();
                // (its room is kept while it is read, so nothing jumps)
                if matches!(f.icon, Icon::Image | Icon::Video) && look.is_none_or(|l| !l.done || l.picture.is_some()) {
                    let r = rect(x, y, BESIDE, PICTURE);
                    ui.p.fill(r, 12.0, t.module);
                    if let Some(b) = look.and_then(|l| l.picture.as_ref()) {
                        ui.p.image(b, r, 12.0, 1.0);
                    }
                    ui.bead(r, 12.0);
                    y += PICTURE + 8.0;
                }
                let folder = f.path.parent().and_then(|p| p.file_name()).map_or(String::new(), |p| p.to_string_lossy().into());
                match look.and_then(|l| l.size) {
                    Some(n) => format!("{folder}, {}", bytes(n)),
                    None => folder,
                }
            }
        };
        let name = if *what == What::Web { "Web".into() } else { self.name(*what) };
        ui.text(&name, rect(x + 12.0, y + 5.0, BESIDE - 24.0, 20.0), MD, SEMIBOLD, t.fg, Align::Left);
        ui.text(&more, rect(x + 12.0, y + 24.0, BESIDE - 24.0, 18.0), XS, REGULAR, t.fg2, Align::Left);
        y += 50.0;
        for (i, (_, icon, word)) in self.actions().into_iter().enumerate() {
            let (id, r) = (SIDE + i, rect(x, y + i as f32 * 32.0, BESIDE, 32.0));
            if ui.is_hot(id) {
                ui.p.fill(r, 10.0, t.module_hover);
            }
            ui.icon(icon, r.x + 20.0, r.cy(), 15.0, 2.0, t.fg2);
            ui.text(word, rect(r.x + 38.0, r.y, r.w - 50.0, r.h), SM, REGULAR, t.fg, Align::Left);
            ui.ring(id, r.inset(2.0, 2.0), 8.0);
            ui.hit(id, r);
        }
    }
    fn paint_foot(&self, ui: &mut Ui) {
        let (t, y) = (ui.t, HEIGHT - 16.0 - 32.0);
        let user = self.shelf.borrow().user.clone();
        ui.p.fill(rect(16.0, y + 2.0, 28.0, 28.0), 14.0, t.fill);
        ui.text(&user.chars().next().map_or(String::new(), |c| c.to_uppercase().collect()), rect(16.0, y + 2.0, 28.0, 28.0), SM, HEAVY, Color::WHITE, Align::Center);
        ui.text(&user, rect(54.0, y, 300.0, 32.0), SM, SEMIBOLD, t.fg, Align::Left);
        for (i, (id, icon, name)) in [(POWER, Icon::Power, "Power"), (LOCK, Icon::Lock, "Lock"), (SETTINGS, Icon::Settings, "Windows settings")].into_iter().enumerate() {
            ui.button(id, rect(WHOLE.right() - 32.0 - i as f32 * 40.0, y, 32.0, 32.0), icon, 15.0);
            // (what the button does, beside the three of them)
            if ui.is_hot(id) {
                ui.text(name, rect(WHOLE.right() - 280.0, y, 156.0, 32.0), XS, MEDIUM, t.fg2, Align::Right);
            }
        }
    }
}
fn encoded(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arrows_go_to_what_is_seen_there() {
        let hits = [(rect(16.0, 16.0, 624.0, 42.0), SEARCH), (rect(16.0, 100.0, 236.0, 38.0), LIST), (rect(268.0, 97.0, 91.0, 84.0), PIN), (rect(361.0, 97.0, 91.0, 84.0), PIN + 1), (rect(268.0, 183.0, 91.0, 84.0), PIN + 4)];
        let go = |from: usize, d| beside(&hits, hits[from].0, d).map(|id| hits.iter().position(|h| h.1 == id).unwrap());
        assert_eq!(go(1, (1.0, 0.0)), Some(2));
        assert_eq!(go(2, (1.0, 0.0)), Some(3));
        assert_eq!(go(2, (0.0, 1.0)), Some(4));
        assert_eq!(go(4, (0.0, -1.0)), Some(2));
        assert_eq!(go(2, (-1.0, 0.0)), Some(1));
        assert_eq!(go(3, (1.0, 0.0)), None);
        assert!(go(0, (0.0, 1.0)).is_some_and(|i| i > 0));
    }
    #[test]
    fn arrows_among_what_was_found() {
        let shelf = Rc::new(RefCell::new(Shelf::new(Default::default())));
        let mut s = Start::new(shelf, 1.0, vec![]);
        // three apps, a page, two files, the web
        (s.found, s.row) = (vec![What::App(0), What::App(1), What::App(2), What::Page(0), What::Page(1), What::Page(2), What::Web], 3);
        let go = |s: &Start, from: usize, d| s.next(Some(from), d, &[]).unwrap();
        let f = |i: usize| FOUND + i;
        for (from, d, to) in [(f(0), (1, 0), f(1)), (f(2), (1, 0), SIDE), (f(0), (-1, 0), f(0)), (f(1), (0, 1), f(3)), (f(1), (0, -1), f(1)), (f(3), (0, -1), f(0)), (f(4), (0, -1), f(3)), (f(6), (0, 1), f(6)), (f(4), (1, 0), SIDE), (SIDE, (-1, 0), f(0))] {
            assert_eq!(go(&s, from, d), to, "{from} {d:?}");
        }
        s.row = 0;
        assert_eq!((go(&s, f(0), (0, 1)), go(&s, f(0), (0, -1))), (f(1), f(0)));
        // nothing overlaps, and all of it fits
        let p = s.places();
        assert!(p.windows(2).all(|w| w[1].y >= w[0].bottom()) && p[6].bottom() < HEIGHT - 8.0);
        assert_eq!([bytes(12), bytes(1000), bytes(2_516_582), bytes(45_000_000)], ["12 bytes", "1.0 KB", "2.4 MB", "43 MB"]);
    }
    #[test]
    fn words() {
        assert_eq!(encoded("a b&c=é"), "a%20b%26c%3D%C3%A9");
        let m = 60_000;
        for (min, said) in [(0, "Now"), (5, "5 min"), (125, "2 h"), (1500, "Yesterday"), (4400, "3 days"), (20_200, "2 weeks"), (90_000, "2 months"), (530_000, "1 year")] {
            assert_eq!(ago(win::now_ms() - min * m), said);
        }
    }
}
