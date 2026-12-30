//! Recents (widgets/productivity.js, src/main/files.js): the newest downloads, screenshots and recordings, small on the
//! dock and as a panel. Folders open inside the panel; anything can be dragged out of it. Files are only ever copied,
//! linked, renamed, moved where they are pasted, or put in the Recycle Bin.
use crate::drag::Grab;
use crate::kit::*;
use crate::shelf::{homes, walk, File, Shelf};
use crate::start::{ago, bytes, Do};
use crate::win::{self, Widget};
use crate::{sense, test};
use smooth_compose::{Align, TextStyle};
use smooth_shapes::{rect, Rect};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::Shell::SIIGBF_RESIZETOFIT;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const SIZE: (f32, f32) = (430.0, 480.0);
const BACK: usize = 1;
const BROWSE: usize = 2;
const PASTE: usize = 3;
const OUT: usize = 5;
const FIELD: usize = 6;
const OPEN: usize = 7;
const SHOW: usize = 8;
const CHIPS: usize = 10;
const MENU: usize = 20;
const FILE: usize = 100;
const CELL: (f32, f32) = (101.0, 122.0);
const GAP: f32 = 6.0;
/// As many of each folder as are looked at, and as many as are shown together.
const EACH: usize = 40;
const MOST: usize = 48;
const NAMES: [&str; 3] = ["Downloads", "Screenshots", "Recordings"];

pub type Pixels = (u32, u32, Vec<u8>);
/// The newest first, each with where it was found; which of those places there are; how many files are on their way;
/// and pictures of the first four.
#[derive(Default, PartialEq)]
pub struct Found {
    files: Vec<(usize, File)>,
    places: Vec<(usize, PathBuf)>,
    coming: usize,
    pics: Vec<Option<Arc<Pixels>>>,
}
#[derive(Clone, Default, PartialEq)]
pub struct Recent {
    found: Option<Arc<Found>>,
    /// When the user last looked.
    seen: u64,
}
impl Recent {
    /// The four newest with their pictures, and how many are new.
    pub fn top(&self) -> (Vec<(Icon, Option<Arc<Pixels>>)>, usize) {
        self.found.as_ref().map_or_else(Default::default, |f| {
            (f.files.iter().zip(&f.pics).map(|(f, p)| (f.1.icon, p.clone())).collect(), f.files.iter().filter(|f| f.1.when > self.seen).count())
        })
    }
    /// Everything that was found, and in which of the places.
    pub fn files(&self) -> Option<&[(usize, File)]> {
        self.found.as_ref().map(|f| &f.files[..])
    }
    /// The newest: its name, icon, picture, and when it came.
    pub fn latest(&self) -> Option<(&str, Icon, Option<Arc<Pixels>>, u64)> {
        let f = self.found.as_ref()?;
        let n = &f.files.first()?.1;
        Some((&n.name, n.icon, f.pics.first().cloned().flatten(), n.when))
    }
    /// How many came in the last minutes.
    pub fn since(&self, minutes: u64) -> usize {
        let from = win::now_ms().saturating_sub(minutes * 60_000);
        self.found.as_ref().map_or(0, |f| f.files.iter().filter(|f| f.1.when >= from).count())
    }
    /// The three kinds there are most of.
    pub fn kinds(&self) -> Vec<(Icon, usize)> {
        let mut l: Vec<(Icon, usize)> = Vec::new();
        for (_, f) in self.found.iter().flat_map(|f| &f.files) {
            match l.iter_mut().find(|k| k.0 == f.icon) { Some(k) => k.1 += 1, None => l.push((f.icon, 1)) }
        }
        l.sort_by_key(|k| std::cmp::Reverse(k.1));
        l.truncate(3);
        l
    }
    /// How many came on each of the last seven days, today last; `minutes`: since midnight.
    pub fn week(&self, minutes: u64) -> [usize; 7] {
        const DAY: u64 = 86_400_000;
        let (mut l, begun) = ([0; 7], win::now_ms().saturating_sub(minutes * 60_000));
        for (_, f) in self.files().unwrap_or_default() {
            let ago = if f.when >= begun { 0 } else { 1 + (begun - f.when) / DAY };
            if ago < 7 { l[6 - ago as usize] += 1 }
        }
        l
    }
    pub fn coming(&self) -> usize {
        self.found.as_ref().map_or(0, |f| f.coming)
    }
    pub fn newest(&self) -> Option<&str> {
        self.found.as_ref()?.files.first().map(|f| f.1.name.as_str())
    }
}

static FOUND: Mutex<Option<Arc<Found>>> = Mutex::new(None);
static SEEN: AtomicU64 = AtomicU64::new(0);
/// The one that looks: each word is a second in which the dock shows the widget.
static LOOKER: Mutex<Option<Sender<()>>> = Mutex::new(None);

pub fn now() -> Recent {
    Recent { found: FOUND.lock().ok().and_then(|f| f.clone()), seen: SEEN.load(Relaxed) }
}
/// Everything there is now has been seen.
pub fn saw(w: &Widget) {
    let now = win::now_ms();
    SEEN.store(now, Relaxed);
    win::keep(w, &[("seenAt", now.into())]).unwrap_or_else(|e| eprintln!("recents: {e}"));
}
/// Called every second while the dock shows it: looks whether anything changed.
pub fn keep(w: &Widget, dock: HWND) {
    let Ok(mut l) = LOOKER.lock() else { return };
    let send = l.get_or_insert_with(|| {
        // (new is what comes from the first time on)
        match win::kept(w)["seenAt"].as_f64() { Some(t) => SEEN.store(t as u64, Relaxed), None => saw(w) }
        let (tx, rx) = channel();
        let dock = dock.0 as isize;
        std::thread::spawn(move || {
            let (mut stamps, mut last): (Vec<Option<SystemTime>>, Option<Instant>) = (vec![], None);
            while rx.recv().is_ok() {
                rx.try_iter().for_each(drop);
                let places = homes();
                let now: Vec<_> = places.iter().map(|p| std::fs::metadata(&p.1).and_then(|m| m.modified()).ok()).collect();
                let old = FOUND.lock().ok().and_then(|f| f.clone());
                // (a folder says when something in it came, went or was renamed; the rest is found once a minute)
                let wait = if old.as_ref().is_some_and(|o| o.coming > 0) { 3 } else { 60 };
                if now == stamps && last.is_some_and(|l| l.elapsed() < Duration::from_secs(wait)) {
                    continue;
                }
                (stamps, last) = (now, Some(Instant::now()));
                let new = look(places, old.as_deref());
                if old.as_deref() != Some(&new) {
                    if let Ok(mut f) = FOUND.lock() {
                        *f = Some(Arc::new(new));
                    }
                    unsafe { let _ = PostMessageW(Some(win::hwnd(dock)), sense::WM_SENSE, WPARAM(0), LPARAM(0)); }
                }
            }
        });
        tx
    });
    let _ = send.send(());
}
fn look(places: Vec<(usize, PathBuf)>, old: Option<&Found>) -> Found {
    let mut files = Vec::new();
    for (n, dir) in &places {
        let mut l = Vec::new();
        walk(dir, 0, &mut l);
        l.sort_by_key(|f| std::cmp::Reverse(f.when));
        files.extend(l.into_iter().take(EACH).map(|f| (*n, f)));
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.1.when));
    let known = |f: &File| old.and_then(|o| o.files.iter().zip(&o.pics).find(|(g, p)| g.1.path == f.path && g.1.when == f.when && p.is_some()).and_then(|g| g.1.clone()));
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    let pics = files.iter().take(4).map(|f| known(&f.1).or_else(|| win::pixels(&f.1.path.to_string_lossy(), 48, SIIGBF_RESIZETOFIT).ok().map(Arc::new))).collect();
    unsafe { CoUninitialize(); }
    let coming = places.iter().filter(|p| p.0 == 0).map(|p| coming(&p.1)).sum();
    Found { files, places, coming, pics }
}
/// How many downloads are moving: one that was given up can leave its unfinished file behind.
fn coming(dir: &Path) -> usize {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| {
        let name = e.file_name().to_string_lossy().to_lowercase();
        [".crdownload", ".part", ".partial", ".opdownload"].iter().any(|x| name.ends_with(x))
            // (asked of the file itself: the folder's own list is behind while it is written)
            && std::fs::metadata(e.path()).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(45))
    }).count()
}

struct Menu {
    at: (f32, f32),
    items: Vec<(usize, String)>,
    files: Vec<File>,
    from: usize,
}
/// A name that is being changed: whose, what is typed, and how much of it the next letter replaces.
struct Rename {
    path: PathBuf,
    field: Field,
    fresh: usize,
}
/// Files being picked by pulling a frame round them: where it began, where it is, and what was picked before.
struct Band {
    from: (f32, f32),
    to: (f32, f32),
    kept: Vec<PathBuf>,
}
pub struct Recents {
    shelf: Rc<RefCell<Shelf>>,
    now: Recent,
    /// Only what was found here; the folders that were opened, one in the other.
    only: Option<usize>,
    inside: Vec<PathBuf>,
    list: Vec<File>,
    /// The ones that are picked; the one the keyboard is on, where picking up to another begins; and when that was clicked.
    on: Vec<PathBuf>,
    last: Option<PathBuf>,
    anchor: Option<PathBuf>,
    clicked: Option<Instant>,
    band: Option<Band>,
    menu: Option<Menu>,
    name: Option<Rename>,
    /// The file that is looked at, large.
    see: Option<File>,
    /// Only while the button is held.
    held: bool,
    said: Option<(String, Instant)>,
    scale: f32,
    scroll: Scroll,
    icons: i32,
}

/// Those that Windows can look into by itself.
const PACKS: [&str; 8] = ["zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz"];
fn is_pack(f: &File) -> bool {
    f.size.is_some() && f.name.rsplit_once('.').is_some_and(|n| PACKS.contains(&n.1.to_lowercase().as_str()))
}
const ARCHIVES: [&str; 13] = ["zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "cab", "iso", "arj", "lzh", "z"];
/// "holiday" of "holiday.jpg".
fn stem(f: &File) -> &str {
    match f.name.rfind('.') { Some(i) if i > 0 && f.size.is_some() => &f.name[..i], _ => &f.name }
}
fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
/// A name on two lines, broken where it can be; what is too long for them ends in "…".
pub fn two(name: &str, w: f32, measure: impl Fn(&str) -> f32) -> (String, String) {
    if measure(name) <= w {
        return (name.into(), String::new());
    }
    let ends: Vec<usize> = name.char_indices().map(|c| c.0).skip(1).collect();
    let fits = ends.partition_point(|i| measure(&name[..*i]) <= w).max(1);
    let at = ends[..fits].iter().rev().take(fits / 2).find(|i| name[..**i].ends_with([' ', '-', '_', '.', ','])).unwrap_or(&ends[fits - 1]);
    (name[..*at].trim_end().into(), name[*at..].trim_start().into())
}

impl Recents {
    /// `scale`: how many pixels a unit of the panel is.
    pub fn new(shelf: Rc<RefCell<Shelf>>, now: Recent, scale: f32) -> Recents {
        let need = (52.0 * scale).ceil() as i32;
        let mut r = Recents { shelf, now, only: None, inside: vec![], list: vec![], on: vec![], last: None, anchor: None, clicked: None, band: None, menu: None, name: None, see: None, held: false, said: None, scale, scroll: Scroll::default(), icons: [48, 64, 96].into_iter().find(|s| *s >= need).unwrap_or(128) };
        r.renew();
        r
    }
    fn view(&self) -> Rect {
        let top = if self.inside.is_empty() { 108.0 } else { 68.0 };
        rect(16.0, top, 398.0, SIZE.1 - top - 8.0)
    }
    /// What was found changed; whether there is anything new to draw.
    pub fn update(&mut self, now: Recent) -> bool {
        let new = now != self.now;
        self.now = now;
        new && self.renew()
    }
    pub fn renew(&mut self) -> bool {
        self.list = match self.inside.last() {
            Some(p) => match self.shelf.borrow().folder.as_ref().filter(|f| f.path == *p) { Some(f) => f.files.clone().unwrap_or_default(), None => vec![] },
            None => self.now.found.iter().flat_map(|f| &f.files).filter(|f| self.only.is_none_or(|o| o == f.0)).take(MOST).map(|f| f.1.clone()).collect(),
        };
        self.limit();
        true
    }
    /// Every second: the open folder is looked at again. Whether what was said has been there long enough.
    pub fn tick(&mut self) -> bool {
        if let Some(p) = self.inside.last() {
            self.shelf.borrow_mut().open(p.clone());
        }
        self.said.take_if(|s| s.1.elapsed() > Duration::from_secs(4)).is_some()
    }
    fn say(&mut self, what: impl Into<String>) {
        self.said = Some((what.into(), Instant::now()));
    }
    pub fn fetch(&self) {
        self.shelf.borrow_mut().fetch(self.icons);
    }
    fn limit(&mut self) {
        let most = (self.list.len().div_ceil(4) as f32 * CELL.1 - GAP - self.view().h).max(0.0);
        self.scroll.to = self.scroll.to.clamp(0.0, most);
    }
    pub fn wheel(&mut self, by: f32) {
        if self.see.is_some() {
            return;
        }
        self.menu = None;
        self.scroll.to -= by;
        self.limit();
    }
    pub fn turn_page(&mut self, down: bool) {
        self.wheel(if down { -2.0 } else { 2.0 } * CELL.1);
    }
    pub fn moving(&self) -> bool {
        self.scroll.moving()
    }
    pub fn glide(&mut self) -> bool {
        self.scroll.glide()
    }
    /// The file the keyboard goes to from this one; it comes into view.
    pub fn go(&mut self, id: usize, by: i32, up_to: bool) -> Option<usize> {
        let i = id.checked_sub(FILE)? as i32 + by;
        let i = (0..self.list.len() as i32).contains(&i).then_some(i as usize)?;
        let y = (i / 4) as f32 * CELL.1;
        self.scroll.to = self.scroll.to.clamp(y + CELL.1 - GAP - self.view().h, y);
        self.pick(i, false, up_to);
        self.limit();
        Some(FILE + i)
    }
    /// Picks this one; `add`: too, or not any more; `up_to`: with all from the one before.
    fn pick(&mut self, i: usize, add: bool, up_to: bool) {
        let path = self.list[i].path.clone();
        self.last = Some(path.clone());
        let from = self.anchor.as_ref().and_then(|p| self.list.iter().position(|f| f.path == *p));
        if let (true, Some(from)) = (up_to, from) {
            if !add {
                self.on.clear();
            }
            for f in &self.list[from.min(i)..=from.max(i)] {
                if !self.on.contains(&f.path) {
                    self.on.push(f.path.clone());
                }
            }
            return;
        }
        self.anchor = Some(path.clone());
        match self.on.iter().position(|p| *p == path) {
            Some(at) if add => { self.on.remove(at); }
            None if add => self.on.push(path),
            _ => self.on = vec![path],
        }
    }
    fn picked(&self) -> Vec<File> {
        match &self.see { Some(f) => vec![f.clone()], None => self.list.iter().filter(|f| self.on.contains(&f.path)).cloned().collect() }
    }
    fn none(&mut self) {
        self.on.clear();
        (self.last, self.anchor) = (None, None);
    }
    /// Lets go of several files that are picked; whether there were.
    pub fn unpick(&mut self) -> bool {
        let many = self.on.len() > 1;
        if many {
            self.none();
        }
        many
    }
    /// Where this one stands in the list.
    fn cell(&self, i: usize) -> Rect {
        let v = self.view();
        rect(v.x + (i % 4) as f32 * CELL.0, v.y + (i / 4) as f32 * CELL.1, CELL.0 - GAP, CELL.1 - GAP)
    }
    /// The button went down beside the files: a frame begins there.
    pub fn begin(&mut self, (x, y): (f32, f32), add: bool) -> bool {
        if self.menu.is_some() || self.see.is_some() || !self.view().contains(x, y) {
            return false;
        }
        self.finish(true);
        if !add {
            self.none();
        }
        let at = (x, y + self.scroll.at);
        self.band = Some(Band { from: at, to: at, kept: self.on.clone() });
        true
    }
    pub fn stretch(&mut self, (x, y): (f32, f32)) -> bool {
        let at = self.scroll.at;
        let Some(b) = &mut self.band else { return false };
        b.to = (x, y + at);
        let (r, mut on) = (frame(b), b.kept.clone());
        for (i, f) in self.list.iter().enumerate() {
            let c = self.cell(i);
            if c.x < r.right() && c.right() > r.x && c.y < r.bottom() && c.bottom() > r.y && !on.contains(&f.path) {
                on.push(f.path.clone());
            }
        }
        self.on = on;
        true
    }
    pub fn let_go(&mut self) -> bool {
        self.band.take().is_some()
    }
    pub fn typing(&self) -> bool {
        self.name.is_some()
    }
    pub fn typed(&mut self, what: Edit) {
        let Some(n) = &mut self.name else { return };
        let fresh = std::mem::take(&mut n.fresh);
        if fresh > 0 && matches!(what, Edit::Type(_) | Edit::Back | Edit::Delete) && !matches!(what, Edit::Type(c) if c.is_control()) {
            n.field.text.drain(..fresh);
            n.field.at = 0;
            if !matches!(what, Edit::Type(_)) {
                return;
            }
        }
        n.field.edit(what);
    }
    /// The new name is kept, or not.
    pub fn finish(&mut self, keep: bool) {
        let Some(n) = self.name.take().filter(|_| keep) else { return };
        let name = n.field.value();
        if name.is_empty() || n.path.file_name().is_some_and(|o| o.to_string_lossy() == name) {
            return;
        }
        match win::rename(&n.path, &name) {
            Ok(to) => {
                self.on = vec![to.clone()];
                (self.last, self.anchor) = (Some(to.clone()), Some(to));
                self.say("Renamed");
                self.tick();
            }
            Err(e) => self.say(e),
        }
    }
    /// Space: this file large, or the list again. Whether it did anything.
    pub fn glance(&mut self, id: Option<usize>) -> bool {
        if self.see.take().is_some() {
            return true;
        }
        let Some(i) = id.and_then(|i| i.checked_sub(FILE)).filter(|i| *i < self.list.len() && self.menu.is_none() && self.pack().is_none()) else { return false };
        self.pick(i, false, false);
        self.look(i)
    }
    pub fn seeing(&self) -> bool {
        self.see.is_some()
    }
    /// The archive that is looked into.
    fn pack(&self) -> Option<&Path> {
        self.inside.last().and_then(|p| win::archive(p))
    }
    /// The button is held on it: into a folder or an archive; a picture or a film is large until it is let go. Whether it did anything.
    pub fn hold(&mut self, id: usize) -> bool {
        let Some(f) = self.file(id).filter(|_| self.menu.is_none() && self.name.is_none() && self.see.is_none()).cloned() else { return false };
        if f.size.is_none() || (is_pack(&f) && self.pack().is_none()) {
            self.enter(f.path);
            return true;
        }
        self.held = matches!(f.icon, Icon::Image | Icon::Video) && self.glance(Some(id));
        self.held
    }
    pub fn unhold(&mut self) -> bool {
        std::mem::take(&mut self.held) && self.see.take().is_some()
    }
    fn enter(&mut self, dir: PathBuf) {
        self.inside.push(dir);
        self.none();
        self.scroll = Scroll::default();
        self.tick();
        self.renew();
    }
    /// The film that is looked at, and where; once its first picture is there.
    pub fn film(&self) -> Option<(PathBuf, Rect)> {
        let f = self.see.as_ref().filter(|f| f.icon == Icon::Video)?;
        Some((f.path.clone(), self.large()?))
    }
    /// Where the large picture is.
    fn large(&self) -> Option<Rect> {
        let shelf = self.shelf.borrow();
        let b = shelf.look.as_ref()?.picture.as_ref()?;
        let r = rect(16.0, 68.0, SIZE.0 - 32.0, SIZE.1 - 68.0 - 62.0);
        let k = (r.w / b.w as f32).min(r.h / b.h as f32);
        Some(r.center(b.w as f32 * k, b.h as f32 * k))
    }
    /// Copies this out of the archive, beside it; everything goes into a folder of its own.
    fn take_out(&mut self, all: Vec<String>, whole: bool) -> Do {
        let Some(pack) = self.pack().map(Path::to_path_buf) else { return Do::Nothing };
        let mut to = pack.parent().map(Path::to_path_buf).unwrap_or_default();
        if whole {
            to.push(pack.file_stem().unwrap_or_default());
        }
        self.say(format!("Taking {} out to “{}”…", if whole { "everything".into() } else { things(all.len()) }, to.file_name().unwrap_or_default().to_string_lossy()));
        Do::Stay(Box::new(move || { std::thread::spawn(move || match std::fs::create_dir_all(&to).map_err(Into::into).and_then(|_| win::paste(&text(&to), &all, false)) {
            Ok(()) => {}
            Err(e) => crate::say(Default::default(), &format!("Couldn't take it out: {e}")),
        }); }))
    }
    fn look(&mut self, i: usize) -> bool {
        let f = self.list[i].clone();
        self.shelf.borrow_mut().look_at(&f, (398.0 * self.scale).ceil() as i32, true);
        self.see = Some(f);
        true
    }
    /// The file before or after the one that is looked at.
    pub fn beside(&mut self, by: i32) -> Option<usize> {
        let i = self.list.iter().position(|f| self.see.as_ref().is_some_and(|s| s.path == f.path))? as i32 + by;
        let i = Some(i as usize).filter(|_| (0..self.list.len() as i32).contains(&i))?;
        self.look(i);
        self.go(FILE + i, 0, false)
    }
    /// Where files are pasted: this folder, else Downloads.
    fn here(&self) -> Option<PathBuf> {
        self.inside.last().or_else(|| self.now.found.as_ref()?.places.iter().find(|p| p.0 == self.only.unwrap_or(0)).map(|p| &p.1)).cloned()
    }
    fn paste(&mut self) -> Do {
        let (all, cut) = win::copied_files();
        let Some(dir) = self.here() else { return Do::Nothing };
        // (what was cut here stays; and never a whole Downloads folder)
        let (dir, homes) = (text(&dir), homes());
        let all: Vec<String> = all.into_iter().filter(|p| !cut || (Path::new(p).parent() != Some(Path::new(&dir)) && !homes.iter().any(|h| h.1 == Path::new(p)))).collect();
        if all.is_empty() {
            self.say("Nothing to paste");
            return Do::Again;
        }
        self.say(format!("{} {}…", if cut { "Moving" } else { "Pasting" }, things(all.len())));
        Do::Stay(Box::new(move || { std::thread::spawn(move || match win::paste(&dir, &all, cut) {
            Ok(()) if cut => { let _ = win::copy_nothing(); }
            Ok(()) => {}
            Err(e) => crate::say(Default::default(), &format!("Couldn't paste it: {e}")),
        }); }))
    }
    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }
    /// Closes the menu, whose thing the keyboard goes back to.
    pub fn close_menu(&mut self) -> Option<usize> {
        self.menu.take().map(|m| m.from)
    }
    fn file(&self, id: usize) -> Option<&File> {
        self.list.get(id.checked_sub(FILE)?)
    }
    pub fn grab(&self, id: usize) -> Option<Grab> {
        // (one of several that are picked takes the others along)
        let f = self.file(id).filter(|_| self.menu.is_none() && self.name.is_none() && self.see.is_none())?;
        let all = if self.on.contains(&f.path) { self.picked() } else { vec![f.clone()] };
        Some(Grab { paths: all.iter().map(|f| text(&f.path)).collect(), app: false, pin: None })
    }
    /// The menu of this file, or of all that are picked with it, or of the folder; what is first in it.
    pub fn open_menu(&mut self, id: Option<usize>, at: (f32, f32)) -> Option<usize> {
        self.menu = None;
        self.finish(true);
        if self.see.is_some() {
            return None;
        }
        let Some(file) = id.and_then(|i| self.file(i)).cloned() else {
            if id.is_some() || !self.view().contains(at.0, at.1) {
                return None;
            }
            let items: Vec<_> = [(9, "Paste"), (10, "Select all")].into_iter().filter(|i| i.0 == 10 || self.pack().is_none()).map(|(i, s)| (MENU + i, s.to_string())).collect();
            let first = items.first().map(|i| i.0);
            self.menu = Some(Menu { at, items, files: vec![], from: 0 });
            return first;
        };
        if !self.on.contains(&file.path) {
            self.pick(id? - FILE, false, false);
        }
        let files = self.picked();
        let n = files.len();
        let packed = self.pack().is_some();
        let mut items: Vec<(usize, String)> = if packed {
            if n > 1 { vec![(16, format!("Take {n} items out"))] } else { vec![(1, "Open".into()), (16, "Take out".into())] }
        } else if n > 1 {
            vec![(7, format!("Cut {n} items")), (3, format!("Copy {n} items")), (5, format!("Move {n} items to Recycle Bin"))]
        } else {
            [(1, "Open"), (17, "Look inside"), (2, "Open with…"), (11, "Quick look"), (0, ""), (7, "Cut"), (3, "Copy"), (8, "Rename"), (4, "Show in folder"), (5, "Move to Recycle Bin"), (0, ""), (6, "Properties")]
                .into_iter().filter(|i| (file.size.is_some() || (i.0 != 2 && i.0 != 11)) && (i.0 != 17 || is_pack(&file))).map(|(i, s)| (i, s.to_string())).collect()
        };
        if n == 1 && !packed && win::winrar().is_some() {
            let ending = file.name.rsplit_once('.').map(|n| n.1.to_lowercase()).unwrap_or_default();
            let base: String = stem(&file).chars().take(24).collect();
            let rar = if file.size.is_some() && ARCHIVES.contains(&ending.as_str()) { [(12, "Extract here".into()), (13, format!("Extract to “{base}”"))] } else { [(14, format!("Add to “{base}.rar”")), (15, format!("Add to “{base}.zip”"))] };
            let at = items.len() - 2;
            items.splice(at..at, [(0, String::new())].into_iter().chain(rar));
        }
        items.iter_mut().filter(|i| i.0 > 0).for_each(|i| i.0 += MENU);
        let first = items.first().map(|i| i.0);
        self.menu = Some(Menu { at, items, files, from: id? });
        first
    }
    /// A key, for all that are picked.
    pub fn key(&mut self, what: usize) -> Do {
        if self.menu.is_some() || (self.see.is_some() && what >= 8) {
            return Do::Nothing;
        }
        let files = self.picked();
        if files.is_empty() && what < 9 { Do::Nothing } else { self.on_files(files, what) }
    }
    /// Out of this folder, to where it was opened.
    pub fn back(&mut self) -> bool {
        if self.see.take().is_some() {
            return true;
        }
        let Some(was) = self.inside.pop() else { return false };
        (self.on, self.last, self.anchor) = (vec![was.clone()], Some(was.clone()), Some(was));
        (self.menu, self.scroll) = (None, Scroll::default());
        self.tick();
        self.renew()
    }
    /// 9 and 10 are for the folder, all else for these files.
    fn on_files(&mut self, files: Vec<File>, what: usize) -> Do {
        let all: Vec<String> = files.iter().map(|f| text(&f.path)).collect();
        let many = if all.len() > 1 { format!(" {}", all.len()) } else { String::new() };
        if self.pack().is_some() && !matches!(what, 1 | 10 | 16) {
            self.say("Take it out of the archive first");
            return Do::Again;
        }
        match what {
            16 => return self.take_out(all, false),
            3 | 7 => {
                self.say(if what == 7 { "Cut" } else { "Copied" }.to_string() + &many);
                return Do::Stay(Box::new(move || crate::copied(win::copy_files(&all, what == 7))));
            }
            5 => {
                self.say(format!("Moved{many} to the Recycle Bin"));
                self.see = None;
                if test("nofocus").is_some() {
                    eprintln!("bin: {}", all.join(" | ")); // (a test deletes nothing)
                    return Do::Again;
                }
                return Do::Stay(Box::new(move || { std::thread::spawn(move || if let Err(e) = win::bin(&all) { crate::say(Default::default(), &format!("Couldn't move it to the Recycle Bin: {e}")) }); }));
            }
            9 => return self.paste(),
            10 => {
                self.on = self.list.iter().map(|f| f.path.clone()).collect();
                return Do::Again;
            }
            _ => {}
        }
        // the rest is for one: the one the keyboard is on
        let Some(f) = files.iter().find(|f| Some(&f.path) == self.last.as_ref()).or(files.first()).cloned() else { return Do::Nothing };
        let path = text(&f.path);
        match what {
            1 | 17 if f.size.is_none() || what == 17 => {
                self.enter(f.path);
                Do::Again
            }
            1 => Do::Close(Box::new(move || win::show(&path))),
            2 => Do::Close(Box::new(move || win::open_with(&path))),
            4 => Do::Close(Box::new(move || win::reveal(&path))),
            6 => Do::Close(Box::new(move || win::properties(&path))),
            8 => {
                let (name, fresh): (Vec<char>, _) = (f.name.chars().collect(), stem(&f).chars().count());
                self.name = Some(Rename { path: f.path, field: Field { text: name, at: fresh }, fresh });
                Do::Again
            }
            11 => {
                if let Some(i) = self.list.iter().position(|g| g.path == f.path) {
                    self.look(i);
                }
                Do::Again
            }
            12..=15 => {
                let (dir, base, name) = (f.path.parent().map(Path::to_path_buf).unwrap_or_default(), stem(&f).to_string(), f.name.clone());
                let root = format!("{}\\", text(&dir).trim_end_matches('\\'));
                Do::Close(Box::new(move || match what {
                    12 => win::pack(&["x", "--", &name, &root], &dir),
                    13 => win::pack(&["x", "--", &name, &format!("{root}{base}\\")], &dir),
                    14 => win::pack(&["a", "-r", "-ep1", "--", &format!("{base}.rar"), &name], &dir),
                    _ => win::pack(&["a", "-afzip", "-r", "-ep1", "--", &format!("{base}.zip"), &name], &dir),
                }))
            }
            _ => Do::Nothing,
        }
    }
    /// `key`: from the keyboard, which needs no second click; `with`: Ctrl and Shift are held.
    pub fn act(&mut self, id: usize, key: bool, with: (bool, bool)) -> Do {
        if self.name.is_some() {
            if id == FIELD {
                return Do::Nothing;
            }
            self.finish(true);
            return Do::Again;
        }
        self.said = None;
        if let Some(m) = self.menu.take() {
            return if id > MENU && id < FILE { self.on_files(m.files, id - MENU) } else { Do::Again };
        }
        match id {
            PASTE if self.pack().is_some() => {
                let top = self.inside.iter().find(|p| p.is_file()).cloned();
                let all = top.filter(|t| self.inside.last() == Some(t)).map_or(vec![], |_| self.list.iter().map(|f| text(&f.path)).collect());
                self.take_out(all, true)
            }
            PASTE => self.paste(),
            OPEN | SHOW => { let f = self.picked(); self.on_files(f, if id == OPEN { 1 } else { 4 }) }
            BACK => { self.back(); Do::Again }
            BROWSE => {
                self.here().map_or(Do::Nothing, |p| Do::Close(Box::new(move || win::show(&text(&p)))))
            }
            i if (CHIPS..CHIPS + 4).contains(&i) => {
                self.only = (i - CHIPS).checked_sub(1).and_then(|i| self.kinds().get(i).copied());
                self.none();
                self.scroll = Scroll::default();
                self.renew();
                Do::Again
            }
            i => {
                let Some(f) = self.file(i).cloned() else { return Do::Nothing };
                let plain = with == (false, false);
                let again = plain && self.last.as_ref() == Some(&f.path) && self.clicked.is_some_and(|t| t.elapsed().as_millis() < unsafe { GetDoubleClickTime() } as u128);
                self.pick(i - FILE, with.0, with.1);
                self.clicked = Some(Instant::now()).filter(|_| !again && plain);
                if again || key { self.on_files(vec![f], 1) } else { Do::Again }
            }
        }
    }
    /// The kinds of places there are.
    fn kinds(&self) -> Vec<usize> {
        let mut k: Vec<usize> = self.now.found.iter().flat_map(|f| &f.places).map(|p| p.0).collect();
        k.dedup();
        k
    }

    pub fn paint(&self, ui: &mut Ui) {
        if let Some(f) = &self.see {
            return self.paint_large(ui, f);
        }
        let (t, view) = (ui.t, self.view());
        let n = self.list.len();
        let (loading, broken, more) = match self.inside.last() {
            Some(p) => self.shelf.borrow().folder.as_ref().filter(|f| f.path == *p).map_or((true, false, 0), |f| (false, f.files.is_none(), f.more)),
            None => (self.now.found.is_none(), false, 0),
        };
        let coming = self.now.coming();
        let many = self.on.len();
        let sub = if let Some(s) = &self.said { s.0.clone() } else if many > 1 { format!("{many} selected") } else if loading || broken { String::new() } else if coming > 0 && self.inside.is_empty() { format!("Downloading {coming}…") } else if more > 0 { format!("The first {n} of {}", things(n + more)) } else { things(n) };
        match self.inside.last() {
            None => ui.head(SIZE.0 - 84.0, Icon::History, "Recents", &sub),
            Some(p) => {
                let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into());
                ui.button(BACK, rect(16.0, 18.0, 34.0, 34.0), Icon::Left, 17.0);
                ui.text(&name, rect(62.0, 16.0, SIZE.0 - 162.0, 20.0), LG, BOLD, t.fg, Align::Left);
                ui.text(&sub, rect(62.0, 37.0, SIZE.0 - 162.0, 17.0), SM, REGULAR, t.fg2, Align::Left);
            }
        }
        // (of an archive: everything out of it, where all of it is seen)
        let packed = self.pack().is_some();
        if !packed || (self.inside.last().is_some_and(|p| p.is_file()) && n > 0 && more == 0) {
            ui.button(PASTE, rect(SIZE.0 - 86.0, 19.0, 32.0, 32.0), if packed { Icon::Download } else { Icon::Paste }, 15.0);
        }
        ui.button(BROWSE, rect(SIZE.0 - 48.0, 19.0, 32.0, 32.0), Icon::Open, 15.0);
        if self.inside.is_empty() {
            let kinds = self.kinds();
            let names: Vec<&str> = ["All"].into_iter().chain(kinds.iter().map(|k| NAMES[*k])).collect();
            ui.choices(CHIPS, rect(16.0, 68.0, 398.0, 28.0), &names, self.only.and_then(|o| kinds.iter().position(|k| *k == o)).map_or(0, |i| i + 1));
        }
        if n == 0 && !loading {
            let y = view.y + 110.0;
            let (icon, title, sub) = if broken { (Icon::Lock, "This folder can't be opened", "It is gone, or Windows doesn't allow it.") } else if self.inside.is_empty() { (Icon::History, "Nothing here yet", "New downloads and screenshots show up here.") } else { (Icon::Folder, "This folder is empty", "") };
            ui.p.circle(SIZE.0 / 2.0, y, 23.0, t.module_hover);
            ui.icon(icon, SIZE.0 / 2.0, y, 22.0, 2.0, t.fg2);
            ui.text(title, rect(16.0, y + 44.0, 398.0, 0.0), MD, BOLD, t.fg, Align::Center);
            ui.text(sub, rect(16.0, y + 66.0, 398.0, 0.0), SM, REGULAR, t.fg2, Align::Center);
        }
        ui.p.clip(view.inset(-3.0, 0.0));
        for (i, f) in self.list.iter().enumerate() {
            let r = self.cell(i).offset(0.0, -self.scroll.at);
            let (top, low) = (r.y.max(view.y), r.bottom().min(view.bottom()));
            if low <= top {
                continue;
            }
            let (id, on) = (FILE + i, self.on.contains(&f.path));
            if on || ui.is_hot(id) {
                ui.p.fill(r, 12.0, if on { t.accent.alpha(0.17) } else { t.module_hover });
            }
            if on {
                ui.p.stroke(r.inset(0.75, 0.75), 11.25, 1.5, t.accent);
            }
            let at = rect(r.cx() - 26.0, r.y + 8.0, 52.0, 52.0);
            match self.shelf.borrow().icon(&f.seen()) {
                Some(Some(b)) => {
                    let k = (at.w / b.w as f32).min(at.h / b.h as f32);
                    ui.p.image(&b, at.center(b.w as f32 * k, b.h as f32 * k), 6.0, 1.0);
                }
                // (being read, or there is none)
                _ => {
                    ui.p.fill(at.inset(4.0, 4.0), 10.0, t.module);
                    ui.icon(f.icon, at.cx(), at.cy(), 20.0, 2.0, t.fg2);
                }
            }
            if let Some(n) = self.name.as_ref().filter(|n| n.path == f.path) {
                let b = rect(r.x + 3.0, at.bottom() + 8.0, r.w - 6.0, 26.0);
                ui.focus = Some(FIELD);
                ui.p.fill(b, 8.0, t.over);
                ui.p.stroke(b, 8.0, 1.5, t.accent);
                let line = b.inset(6.0, 0.0);
                if n.fresh > 0 {
                    // (what the next letter replaces; the text stands as `typed` puts it)
                    let w = ui.p.measure(&n.field.text[..n.fresh].iter().collect::<String>(), XS, REGULAR);
                    ui.p.fill(rect(line.x, b.y + 5.0, w.min(line.w), 16.0), 3.0, t.accent.alpha(0.3));
                }
                ui.typed(FIELD, line, &n.field, "", XS);
                ui.hit(FIELD, b);
                continue;
            }
            let (one, rest) = two(&f.name, r.w - 10.0, |s| ui.p.measure(s, XS, MEDIUM));
            let mut y = at.bottom() + 13.0;
            for line in [one, rest].iter().filter(|l| !l.is_empty()) {
                ui.text(line, rect(r.x + 5.0, y, r.w - 10.0, 0.0), XS, MEDIUM, t.fg, Align::Center);
                y += 14.0;
            }
            // (a folder in a ZIP has no date)
            let meta = f.size.map_or(if f.when < 86_400_000 { "Folder".into() } else { ago(f.when) }, |s| format!("{} · {}", bytes(s), ago(f.when)));
            ui.text(&meta, rect(r.x + 2.0, y, r.w - 4.0, 0.0), 10.0, REGULAR, t.fg2, Align::Center);
            if !on {
                ui.ring(id, r.inset(2.0, 2.0), 10.0);
            }
            ui.hit(id, rect(r.x, top, r.w, low - top));
        }
        if let Some(b) = &self.band {
            let r = frame(b).offset(0.0, -self.scroll.at);
            ui.p.fill(r, 4.0, t.accent.alpha(0.14));
            ui.p.stroke(r, 4.0, 1.0, t.accent.alpha(0.7));
        }
        ui.p.unclip();
        ui.thumb(rect(view.x, view.y, SIZE.0 - view.x, view.h), n.div_ceil(4) as f32 * CELL.1 - GAP, self.scroll.at);
        if let Some(m) = &self.menu {
            ui.popup(m.at, false, &m.items, OUT);
        }
    }
    /// One file large, with what can be done with it.
    // shortcut: a PDF is its first page and a text its beginning, when they should scroll here
    fn paint_large(&self, ui: &mut Ui, f: &File) {
        let (t, w) = (ui.t, SIZE.0);
        ui.button(BACK, rect(16.0, 18.0, 34.0, 34.0), Icon::Left, 17.0);
        ui.text(&f.name, rect(62.0, 16.0, w - 78.0, 20.0), LG, BOLD, t.fg, Align::Left);
        ui.text(&f.size.map_or(ago(f.when), |s| format!("{} · {}", bytes(s), ago(f.when))), rect(62.0, 37.0, w - 78.0, 17.0), SM, REGULAR, t.fg2, Align::Left);
        let r = rect(16.0, 68.0, w - 32.0, SIZE.1 - 68.0 - 62.0);
        let shelf = self.shelf.borrow();
        let look = shelf.look.as_ref();
        if let Some(b) = look.and_then(|l| l.picture.as_ref()) {
            let at = self.large().unwrap_or(r);
            ui.p.image(b, at, 10.0, 1.0);
            ui.p.stroke(at, 10.0, 0.75, smooth_shapes::color::Color::WHITE.alpha(0.14));
        } else if let Some(s) = look.and_then(|l| l.words.as_ref()) {
            ui.group(r);
            let at = r.inset(14.0, 12.0);
            ui.p.clip(at);
            ui.p.text(s, at, TextStyle { size: SM, weight: REGULAR, align: Align::Left, color: t.fg, wrap: true });
            ui.p.unclip();
        } else {
            ui.group(r);
            ui.icon(f.icon, r.cx(), r.cy() - 14.0, 44.0, 1.5, t.fg2);
            if look.is_some_and(|l| l.done) {
                ui.text("This kind of file opens in its own app", rect(r.x, r.cy() + 34.0, r.w, 0.0), SM, REGULAR, t.fg2, Align::Center);
            }
        }
        let half = (r.w - 8.0) / 2.0;
        ui.action(OPEN, rect(r.x, SIZE.1 - 50.0, half, 34.0), Icon::Open, "Open");
        ui.action(SHOW, rect(r.x + half + 8.0, SIZE.1 - 50.0, half, 34.0), Icon::Folder, "Show in folder");
    }
}
fn frame(b: &Band) -> Rect {
    rect(b.from.0.min(b.to.0), b.from.1.min(b.to.1), (b.from.0 - b.to.0).abs(), (b.from.1 - b.to.1).abs())
}
fn things(n: usize) -> String {
    if n == 1 { "1 item".into() } else { format!("{n} items") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_on_two_lines() {
        let w = |s: &str| s.chars().count() as f32;
        let two = |s: &str| two(s, 10.0, w);
        assert_eq!(two("short.txt"), ("short.txt".into(), "".into()));
        assert_eq!(two("Notes for Monday.txt"), ("Notes for".into(), "Monday.txt".into()));
        assert_eq!(two("abcdefghijklmnop"), ("abcdefghij".into(), "klmnop".into()));
        assert_eq!(two("éééééééééééé"), ("éééééééééé".into(), "éé".into()));
    }
    #[test]
    fn many_are_picked() {
        let d = std::env::temp_dir().join("landing-picked");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..6 { std::fs::write(d.join(format!("{i}.txt")), "x").unwrap(); }
        let shelf = Rc::new(RefCell::new(Shelf::new(HWND::default())));
        let mut r = Recents::new(shelf, Recent { found: Some(Arc::new(look(vec![(0, d.clone())], None))), seen: 0 }, 1.0);
        r.list.sort_by(|a, b| a.name.cmp(&b.name));
        let on = |r: &Recents| r.picked().iter().map(|f| f.name[..1].to_string()).collect::<String>();
        let (ctrl, shift) = ((true, false), (false, true));
        r.act(FILE + 1, false, (false, false));
        r.act(FILE + 3, false, shift);
        assert_eq!(on(&r), "123");
        r.act(FILE + 2, false, ctrl);
        r.act(FILE + 5, false, ctrl);
        assert_eq!(on(&r), "135");
        // dragging one of them takes all along, another only itself; its menu is for all
        assert_eq!((r.grab(FILE + 3).unwrap().paths.len(), r.grab(FILE).unwrap().paths.len()), (3, 1));
        r.open_menu(Some(FILE + 1), (0.0, 0.0));
        assert_eq!((r.menu.as_ref().unwrap().files.len(), r.menu.as_ref().unwrap().items.len()), (3, 3));
        r.close_menu();
        r.go(FILE + 4, 1, false);
        r.go(FILE + 5, -1, true);
        assert_eq!(on(&r), "45");
        r.key(10);
        assert_eq!(on(&r), "012345");
        // a frame round the first two in the second row
        let (a, b) = (r.cell(4), r.cell(5));
        assert!(r.begin((a.x + 1.0, a.bottom() + 8.0), false) && r.stretch((b.x + 2.0, a.bottom() - 9.0)) && r.let_go());
        assert_eq!(on(&r), "45");
        // a new name: the first letter takes the place of the old one, its ending stays
        r.act(FILE + 1, false, (false, false));
        r.key(8);
        "new".chars().for_each(|c| r.typed(Edit::Type(c)));
        r.finish(true);
        assert!(d.join("new.txt").exists() && !d.join("1.txt").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn what_is_new() {
        let d = std::env::temp_dir().join("landing-recents");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("folder")).unwrap();
        std::fs::write(d.join("a.txt"), "hello").unwrap();
        std::fs::write(d.join("b.crdownload"), "h").unwrap();
        let f = look(vec![(0, d.clone())], None);
        assert_eq!((f.files.len(), f.coming, f.pics.len()), (2, 1, 2));
        assert_eq!(f.files.iter().find(|f| f.1.name == "a.txt").unwrap().1.size, Some(5));
        let r = |seen| Recent { found: Some(Arc::new(look(vec![(0, d.clone())], Some(&f)))), seen }.top().1;
        assert_eq!((r(0), r(win::now_ms() + 1000)), (2, 0));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
