//! Wallpapers (widgets/wallpapers.js, src/main/wallpapers.js): pictures from wallhaven.cc, only those marked safe for
//! work and at least 1920 × 1080. The one picked is kept in the settings folder and becomes the desktop.
use crate::kit::*;
use crate::{web, win};
use smooth_compose::{Align, Bitmap};
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Something was loaded.
pub const WM_WALLS: u32 = WM_APP + 5;
/// What is searched for, the button that clears it, and what Enter does.
const QUERY: usize = 3;
const CLEAR: usize = 4;
pub const FIND: usize = 5;
const SITE: usize = 1;
const AGAIN: usize = 2;
const CATS: usize = 10;
const PICTURE: usize = 100;
/// The heart on each picture.
const HEART: usize = 1_000_000;
pub const SIZE: (f32, f32) = (640.0, 508.0);
/// Where the pictures are seen, and one with the gap beside it.
const VIEW: Rect = rect(16.0, 108.0, 608.0, 338.0);
const CELL: (f32, f32) = (205.3, 131.0);
const GAP: f32 = 8.0;
/// So far from what is seen pictures are fetched, and let go again: the list has no end, the memory has.
const NEAR: f32 = 1.5 * VIEW.h;
const FAR: f32 = 5.0 * VIEW.h;
const MOST: usize = 40 << 20;

/// What people pick, what Nimbus calls it in its settings, and what is asked for it.
const LIST: [(&str, &str, &str); 13] = [
    ("Popular", "popular", "categories=110&sorting=toplist&topRange=1y"),
    ("New", "new", "categories=110&sorting=date_added"),
    ("Nature", "nature", "categories=100&q=nature&sorting=favorites"),
    ("Cozy", "cozy", "categories=110&q=cabin&sorting=favorites"),
    ("Dark", "dark", "categories=100&q=dark&sorting=favorites"),
    ("Gradient", "gradient", "categories=100&q=gradient&sorting=relevance"),
    ("Minimal", "minimal", "categories=100&q=minimalism&sorting=favorites"),
    ("Space", "space", "categories=100&q=space&sorting=favorites"),
    ("City", "city", "categories=100&q=city&sorting=favorites"),
    ("Cars", "cars", "categories=100&q=car&sorting=favorites"),
    ("Anime", "anime", "categories=010&sorting=favorites"),
    ("Art", "art", "categories=100&q=digital%20art&sorting=favorites"),
    // (the user's own: they are in the settings)
    ("", FAVOURITES, ""),
];
const FAVOURITES: &str = "favourites";
fn address(what: &str, page: usize) -> String {
    format!("https://wallhaven.cc/api/v1/search?purity=100&atleast=1920x1080&ratios=landscape&page={page}&{what}")
}

#[derive(Clone, Debug, PartialEq)]
struct Found {
    id: String,
    thumb: String,
    full: String,
    color: Color,
}
struct Picture {
    it: Found,
    seen: Option<Rc<Bitmap>>,
    /// It is on its way.
    asked: bool,
}
enum News {
    List(usize, Result<(Vec<Found>, bool), String>),
    Thumb(String, (u32, u32, Vec<u8>)),
    Set(String, Result<(), String>),
}
pub enum Do {
    Again,
    /// Another category: it is remembered.
    Keep(&'static str),
    Site,
}
pub struct Walls {
    cat: usize,
    page: usize,
    more: bool,
    busy: bool,
    trouble: String,
    /// When loading more failed: it is tried again a little later.
    failed: Option<Instant>,
    /// What is typed, and what is searched for (nothing: a category is shown).
    query: Field,
    find: String,
    favs: Vec<Found>,
    list: Vec<Picture>,
    /// The one on the desktop, and the one on its way there.
    on: String,
    setting: String,
    note: String,
    scroll: Scroll,
    /// Which question the answers have to be for; and how large pictures are drawn.
    turn: Arc<AtomicUsize>,
    size: (u32, u32),
    dock: isize,
    tx: Sender<News>,
    rx: Receiver<News>,
}

/// The picture's id, when this is one of Wallhaven's own files.
fn id_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://w.wallhaven.cc/full/")?;
    let (dir, name) = rest.split_once("/wallhaven-")?;
    let (id, kind) = name.split_once('.')?;
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    (dir.len() == 2 && plain(dir) && plain(id) && ["jpg", "png"].contains(&kind)).then_some(id)
}
fn read(v: &serde_json::Value) -> (Vec<Found>, bool) {
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    let list = v["data"].as_array().into_iter().flatten().filter(|x| x["purity"] == "sfw").filter_map(|x| {
        let (thumb, full) = (text(&x["thumbs"]["large"]), text(&x["path"]));
        let id = id_of(&full).filter(|_| thumb.starts_with("https://th.wallhaven.cc/"))?.to_string();
        Some(Found { id, thumb, full, color: x["colors"][0].as_str().and_then(Color::parse).unwrap_or(Color::BLACK.alpha(0.25)) })
    }).collect();
    (list, v["meta"]["current_page"].as_u64() < v["meta"]["last_page"].as_u64())
}
/// The favourites, as they were kept; only Wallhaven's own files.
fn favourites(v: &serde_json::Value) -> Vec<Found> {
    v.as_array().into_iter().flatten().filter_map(|f| {
        let (thumb, full) = (f["thumb"].as_str()?, f["full"].as_str()?);
        let id = id_of(full).filter(|_| thumb.starts_with("https://th.wallhaven.cc/"))?;
        Some(Found { id: id.into(), thumb: thumb.into(), full: full.into(), color: f["color"].as_str().and_then(Color::parse).unwrap_or(Color::BLACK.alpha(0.25)) })
    }).collect()
}
fn keep(l: &[Found]) -> std::io::Result<()> {
    win::put("wallFavourites", l.iter().map(|f| serde_json::json!({ "thumb": f.thumb, "full": f.full, "color": f.color.hex() })).collect())
}
/// The one on the desktop, when it came from here.
fn current() -> String {
    let mut b = [0u16; 520];
    unsafe { let _ = SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr() as _), Default::default()); }
    let s = String::from_utf16_lossy(&b);
    win::file(s.trim_end_matches('\0')).strip_prefix("wallhaven-").and_then(|f| f.split('.').next()).unwrap_or_default().into()
}
fn folder() -> PathBuf {
    win::config_dir().join("wallpapers")
}
/// Fetches the picture and makes it the desktop.
fn put(it: &Found) -> Result<(), String> {
    let id = id_of(&it.full).ok_or("Not a Wallhaven picture")?;
    if crate::test("nofocus").is_some() {
        eprintln!("wallpaper: {id}"); // (a test leaves the user's desktop alone)
        return Ok(());
    }
    let say = |e: std::io::Error| e.to_string();
    let file = folder().join(format!("wallhaven-{id}.{}", it.full.rsplit('.').next().unwrap_or("jpg")));
    if file.exists() {
        // (used again: it is the newest)
        std::fs::File::options().append(true).open(&file).and_then(|f| f.set_modified(std::time::SystemTime::now())).map_err(say)?;
    } else {
        std::fs::create_dir_all(folder()).map_err(say)?;
        let (part, bytes) = (file.with_extension("part"), web::Web::new()?.get(&it.full, MOST)?);
        std::fs::write(&part, bytes).and_then(|_| std::fs::rename(&part, &file)).map_err(say)?;
    }
    let mut path: Vec<u16> = file.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(path.as_mut_ptr() as _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) }.map_err(|_| "Windows did not take the picture")?;
    tidy();
    Ok(())
}
/// Only the twelve used last are kept.
fn tidy() {
    let mut l: Vec<_> = std::fs::read_dir(folder()).into_iter().flatten().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("wallhaven-"))
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    l.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, f) in l.iter().skip(12) {
        let _ = std::fs::remove_file(f);
    }
}

/// The picture that comes next: found and seen before it is asked for.
static NEXT: Mutex<Option<(Found, Arc<(u32, u32, Vec<u8>)>)>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);
static TRIED: AtomicU64 = AtomicU64::new(0);
pub fn next() -> Option<Arc<(u32, u32, Vec<u8>)>> {
    NEXT.lock().ok()?.as_ref().map(|n| n.1.clone())
}
pub fn busy() -> bool {
    BUSY.load(Ordering::Relaxed)
}
pub fn failed() -> bool {
    FAILED.load(Ordering::Relaxed)
}
/// Any picture of this category but the one on the desktop.
fn any(cat: &str) -> Result<(Found, Arc<(u32, u32, Vec<u8>)>), String> {
    let what = LIST.iter().find(|c| c.1 == cat).unwrap_or(&LIST[0]).2;
    let (luck, web) = (win::now_ms() as usize, web::Web::new()?);
    let mut l = if what.is_empty() { favourites(&win::all()["wallFavourites"]) } else {
        read(&serde_json::from_slice(&web.get(&address(what, luck % 10 + 1), 4 << 20)?).map_err(|e| e.to_string())?).0
    };
    let on = current();
    l.retain(|f| f.id != on);
    let it = l.get(luck / 7 % l.len().max(1)).cloned().ok_or("There was no picture")?;
    let px = web.get(&it.thumb, 4 << 20).and_then(|b| win::decode(&b, 128, 96).map_err(|e| e.to_string()))?;
    Ok((it, Arc::new(px)))
}
/// Finds the next picture, or (`now`) makes it the desktop and finds another; the dock hears of it.
pub fn shuffle(cat: String, dock: HWND, now: bool) {
    let at = win::now_ms();
    if (!now && (next().is_some() || at < TRIED.load(Ordering::Relaxed) + 120_000)) || BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    TRIED.store(at, Ordering::Relaxed);
    let dock = dock.0 as isize;
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let ready = NEXT.lock().ok().and_then(|mut n| if now { n.take() } else { None });
        let done = ready.map_or_else(|| any(&cat), Ok).and_then(|n| {
            let n = if now { put(&n.0)?; any(&cat).ok() } else { Some(n) };
            if let Ok(mut next) = NEXT.lock() { *next = n; }
            Ok(())
        });
        FAILED.store(done.is_err(), Ordering::Relaxed);
        if let Err(e) = done { eprintln!("next wallpaper: {e}"); }
        BUSY.store(false, Ordering::Relaxed);
        unsafe {
            let _ = PostMessageW(Some(win::hwnd(dock)), WM_WALLS, WPARAM(0), LPARAM(0));
            CoUninitialize();
        }
    });
}

const LOVED: Color = rgb(0xff375f);
impl Walls {
    /// `scale`: how many pixels a unit of the panel is.
    pub fn new(dock: HWND, cat: &str, scale: f32) -> Walls {
        let (tx, rx) = channel();
        let mut w = Walls {
            cat: LIST.iter().position(|c| c.1 == cat).unwrap_or(0), page: 0, more: false, busy: false, trouble: String::new(), failed: None, query: Field::default(), find: String::new(), favs: favourites(&win::all()["wallFavourites"]), list: vec![], on: current(), setting: String::new(), note: String::new(), scroll: Scroll::default(),
            turn: Arc::default(), size: (((CELL.0 - GAP) * scale).ceil() as u32, ((CELL.1 - GAP) * scale).ceil() as u32), dock: dock.0 as isize, tx, rx,
        };
        w.load(1);
        w
    }
    /// The same for a dock that was built anew (another desktop picture): what was drawn belongs to the old one.
    pub fn moved(mut self) -> Walls {
        for b in self.list.iter_mut().filter_map(|p| p.seen.as_mut()) {
            *b = Bitmap::new(b.w, b.h, b.bgra.clone());
        }
        self
    }
    pub fn field(&mut self) -> &mut Field {
        &mut self.query
    }
    /// Leaves the search; whether there was one.
    pub fn back(&mut self) -> bool {
        let was = !self.query.text.is_empty() || !self.find.is_empty();
        self.query = Field::default();
        if !std::mem::take(&mut self.find).is_empty() {
            self.load(1);
        }
        was
    }
    fn load(&mut self, page: usize) {
        if page == 1 {
            (self.list, self.scroll) = (vec![], Scroll::default());
        }
        (self.page, self.busy, self.failed) = (page, true, None);
        self.trouble.clear();
        // (what still comes for an older question is not for this one)
        let mine = if page == 1 { self.turn.fetch_add(1, Ordering::SeqCst) + 1 } else { self.turn.load(Ordering::SeqCst) };
        if self.find.is_empty() && LIST[self.cat].1 == FAVOURITES {
            (self.busy, self.more) = (false, false);
            self.list = self.favs.iter().map(|f| Picture { it: f.clone(), seen: None, asked: false }).collect();
            return self.fetch();
        }
        let what = if self.find.is_empty() { LIST[self.cat].2.to_string() } else { format!("categories=110&sorting=relevance&q={}", web::escape(&self.find)) };
        let (tx, dock) = (self.tx.clone(), self.dock);
        std::thread::spawn(move || {
            let say = |n: News| if tx.send(n).is_ok() { unsafe { let _ = PostMessageW(Some(win::hwnd(dock)), WM_WALLS, WPARAM(0), LPARAM(0)); } };
            let got = web::Web::new().and_then(|w| w.get(&address(&what, page), 4 << 20)).and_then(|b| Ok(read(&serde_json::from_slice(&b).map_err(|e| e.to_string())?)));
            say(News::List(mine, got));
        });
    }
    /// Fetches the pictures near what is seen, and lets go of those far away.
    fn fetch(&mut self) {
        let (from, to) = (self.scroll.to, self.scroll.to + VIEW.h);
        let mut l = vec![];
        for (i, p) in self.list.iter_mut().enumerate() {
            let y = (i / 3) as f32 * CELL.1;
            let away = (from - y - CELL.1).max(y - to);
            if away > FAR {
                (p.seen, p.asked) = (None, false);
            } else if away < NEAR && p.seen.is_none() && !p.asked {
                p.asked = true;
                l.push((p.it.id.clone(), p.it.thumb.clone()));
            }
        }
        if l.is_empty() {
            return;
        }
        let (tx, dock, size, turn, mine) = (self.tx.clone(), self.dock, self.size, self.turn.clone(), self.turn.load(Ordering::SeqCst));
        std::thread::spawn(move || {
            let (Ok(web), next) = (web::Web::new(), AtomicUsize::new(0)) else { return };
            std::thread::scope(|s| for _ in 0..4 {
                let tx = tx.clone(); // (a sender for each)
                let (web, l, next, turn) = (&web, &l, &next, &turn);
                s.spawn(move || {
                    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
                    while let Some(x) = l.get(next.fetch_add(1, Ordering::SeqCst)).filter(|_| turn.load(Ordering::SeqCst) == mine) {
                        let px = web.get(&x.1, 4 << 20).and_then(|b| win::decode(&b, size.0, size.1).map_err(|e| e.to_string()));
                        if px.is_ok_and(|px| tx.send(News::Thumb(x.0.clone(), px)).is_ok()) {
                            unsafe { let _ = PostMessageW(Some(win::hwnd(dock)), WM_WALLS, WPARAM(0), LPARAM(0)); }
                        }
                    }
                    unsafe { CoUninitialize(); }
                });
            });
        });
    }
    /// Takes what was loaded; whether there was anything.
    pub fn news(&mut self) -> bool {
        let (all, mine): (Vec<News>, _) = (self.rx.try_iter().collect(), self.turn.load(Ordering::SeqCst));
        for n in &all {
            match n {
                News::List(t, got) if *t == mine => {
                    self.busy = false;
                    match got {
                        Ok((l, more)) => {
                            self.more = *more;
                            // (new ones came in between: the same picture can be on two pages)
                            let new: Vec<_> = l.iter().filter(|f| self.list.iter().all(|p| p.it.id != f.id)).map(|f| Picture { it: f.clone(), seen: None, asked: false }).collect();
                            self.list.extend(new);
                        }
                        Err(e) => {
                            self.trouble = e.clone();
                            if self.page > 1 {
                                (self.page, self.failed) = (self.page - 1, Some(Instant::now()));
                                self.note = format!("Couldn't load more pictures: {e}");
                            }
                        }
                    }
                }
                News::Thumb(id, (w, h, px)) => {
                    if let Some(p) = self.list.iter_mut().find(|p| p.it.id == *id && p.seen.is_none()) {
                        p.seen = Some(Bitmap::new(*w, *h, px.clone()));
                    }
                }
                News::Set(id, done) => {
                    self.setting.clear();
                    match done {
                        Ok(()) => self.on = id.clone(),
                        Err(e) => self.note = format!("Couldn't set the wallpaper: {e}"),
                    }
                }
                _ => {}
            }
        }
        if all.iter().any(|n| matches!(n, News::List(..))) {
            self.fetch();
        }
        !all.is_empty()
    }
    fn limit(&mut self) {
        let rows = self.list.len().div_ceil(3) as f32;
        self.scroll.to = self.scroll.to.clamp(0.0, (rows * CELL.1 - GAP - VIEW.h).max(0.0));
        // (two screens ahead, so it seems never to end)
        if self.more && !self.busy && self.scroll.to + 3.0 * VIEW.h > rows * CELL.1 && self.failed.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.load(self.page + 1);
        }
        self.fetch();
    }
    pub fn wheel(&mut self, by: f32) {
        self.scroll.to -= by;
        self.limit();
    }
    /// The picture the keyboard goes to from this one; it comes into view.
    pub fn go(&mut self, id: usize, by: i32) -> Option<usize> {
        let i = id.checked_sub(PICTURE)? as i32 + by;
        let i = (0..self.list.len() as i32).contains(&i).then_some(i as usize)?;
        let y = (i / 3) as f32 * CELL.1;
        self.scroll.to = self.scroll.to.clamp(y + CELL.1 - GAP - VIEW.h, y);
        self.limit();
        Some(PICTURE + i)
    }
    pub fn turn_page(&mut self, down: bool) {
        self.wheel(if down { -2.0 } else { 2.0 } * CELL.1);
    }
    pub fn moving(&self) -> bool {
        self.scroll.moving()
    }
    /// One step of the list's movement; whether it moved.
    pub fn glide(&mut self) -> bool {
        self.scroll.glide()
    }
    pub fn act(&mut self, id: usize) -> Option<Do> {
        self.note.clear();
        match id {
            SITE => return Some(Do::Site),
            AGAIN => self.load(1),
            CLEAR => { self.back(); }
            FIND => {
                let q = self.query.value();
                if q == self.find || q.is_empty() {
                    return Some(Do::Again);
                }
                self.find = q;
                self.load(1);
            }
            i if i >= HEART && i != NOTE => {
                let it = self.list.get(i - HEART)?.it.clone();
                match self.favs.iter().position(|f| f.id == it.id) {
                    Some(at) => { self.favs.remove(at); }
                    None => self.favs.insert(0, it),
                }
                if let Err(e) = keep(&self.favs) {
                    self.note = format!("Couldn't keep it: {e}");
                }
            }
            i if (CATS..CATS + LIST.len()).contains(&i) && (i - CATS != self.cat || !self.find.is_empty()) => {
                self.find.clear();
                self.query = Field::default();
                self.cat = i - CATS;
                self.load(1);
                return Some(Do::Keep(LIST[self.cat].1));
            }
            i if i >= PICTURE && self.setting.is_empty() => {
                let it = self.list.get(i - PICTURE)?.it.clone();
                if it.id == self.on {
                    return None;
                }
                self.setting = it.id.clone();
                let (tx, dock) = (self.tx.clone(), self.dock);
                std::thread::spawn(move || {
                    let done = put(&it);
                    let _ = tx.send(News::Set(it.id, done));
                    unsafe { let _ = PostMessageW(Some(win::hwnd(dock)), WM_WALLS, WPARAM(0), LPARAM(0)); }
                });
            }
            _ => return None,
        }
        Some(Do::Again)
    }

    pub fn paint(&self, ui: &mut Ui) {
        let t = ui.t;
        ui.head(SIZE.0 - 270.0, Icon::Image, "Wallpapers", "Click one to put it on your desktop");
        let q = rect(VIEW.right() - 262.0, 19.0, 262.0, 32.0);
        ui.p.fill(q, 16.0, t.well);
        ui.p.stroke(q, 16.0, 0.75, if self.query.text.is_empty() { t.track } else { t.accent });
        ui.icon(Icon::Search, q.x + 17.0, q.cy(), 14.0, 2.2, t.fg2);
        ui.focus = Some(QUERY);
        ui.typed(QUERY, rect(q.x + 31.0, q.y, q.w - 62.0, q.h), &self.query, "Search pictures, then Enter", SM);
        if !self.query.text.is_empty() || !self.find.is_empty() {
            let b = rect(q.right() - 28.0, q.y + 4.0, 24.0, 24.0);
            if ui.is_hot(CLEAR) {
                ui.p.fill(b, 12.0, t.module_hover);
            }
            ui.icon(Icon::Close, b.cx(), b.cy(), 12.0, 2.4, t.fg);
            ui.ring(CLEAR, b, 12.0);
            ui.hit(CLEAR, b);
        }
        // the categories share the width by the length of their names; the heart is the user's own
        let wide: Vec<f32> = LIST.iter().map(|c| if c.0.is_empty() { 14.0 } else { ui.p.measure(c.0, XS, SEMIBOLD).ceil() }).collect();
        let pad = (VIEW.w - wide.iter().sum::<f32>()) / LIST.len() as f32;
        let mut x = VIEW.x;
        ui.p.fill(rect(x, 68.0, VIEW.w, 28.0), 14.0, t.well);
        let last = LIST.len() - 1;
        for i in std::iter::once(last).chain(0..last) {
            let (r, id, on) = (rect(x, 68.0, wide[i] + pad, 28.0), CATS + i, i == self.cat && self.find.is_empty());
            if on {
                ui.p.fill(r, 14.0, t.module_hover);
                ui.bead(r, 14.0);
            }
            if i == last {
                ui.solid(Icon::Heart, r.cx(), r.cy(), 13.0, if on || ui.is_hot(id) || !self.favs.is_empty() { LOVED } else { t.fg2 });
            }
            ui.text(LIST[i].0, r, XS, if on { SEMIBOLD } else { MEDIUM }, if on || ui.is_hot(id) { t.fg } else { t.fg2 }, Align::Center);
            ui.ring(id, r, 14.0);
            ui.hit(id, r);
            x += r.w;
        }

        if self.list.is_empty() && !self.busy {
            let own = self.find.is_empty() && self.cat == last;
            let (icon, title, sub) = if !self.trouble.is_empty() { (Icon::Offline, "Couldn't load pictures", self.trouble.as_str()) } else if own { (Icon::Heart, "No favourites yet", "Press the heart on a picture and it is kept here.") } else { (Icon::Image, "No pictures found", "Try another word, or one of the categories.") };
            ui.p.circle(320.0, 214.0, 23.0, t.module_hover);
            ui.icon(icon, 320.0, 214.0, 22.0, 2.0, t.fg2);
            ui.text(title, rect(16.0, 258.0, 608.0, 0.0), MD, BOLD, t.fg, Align::Center);
            ui.text(sub, rect(16.0, 280.0, 608.0, 0.0), SM, REGULAR, t.fg2, Align::Center);
            if !self.trouble.is_empty() {
                ui.action(AGAIN, rect(255.0, 304.0, 130.0, 34.0), Icon::Globe, "Try again");
            }
        }
        ui.p.clip(VIEW.inset(-3.0, 0.0));
        // (places for the ones that are coming)
        let coming = if self.busy { if self.list.is_empty() { 9 } else { 3 } } else { 0 };
        for i in 0..self.list.len() + coming {
            let r = rect(VIEW.x + (i % 3) as f32 * CELL.0, VIEW.y + (i / 3) as f32 * CELL.1 - self.scroll.at, CELL.0 - GAP, CELL.1 - GAP);
            let (top, low) = (r.y.max(VIEW.y), r.bottom().min(VIEW.bottom()));
            if low <= top {
                continue;
            }
            let Some(p) = self.list.get(i) else {
                ui.p.fill(r, 10.0, t.module);
                continue;
            };
            let id = PICTURE + i;
            ui.p.fill(r, 10.0, p.it.color);
            if let Some(b) = &p.seen {
                ui.p.image(b, r, 10.0, 1.0);
            }
            if ui.down == Some(id) {
                ui.p.fill(r, 10.0, Color::BLACK.alpha(0.18));
            } else if ui.is_hot(id) {
                ui.p.fill(r, 10.0, Color::WHITE.alpha(0.14));
            }
            let (heart, loved) = (HEART + i, self.favs.iter().any(|f| f.id == p.it.id));
            let h = rect(r.right() - 32.0, r.bottom() - 32.0, 26.0, 26.0);
            let shown = (loved || ui.is_hot(id) || ui.is_hot(heart)) && h.y >= VIEW.y && h.bottom() <= VIEW.bottom();
            if shown {
                ui.p.circle(h.cx(), h.cy(), 13.0, Color::BLACK.alpha(if ui.is_hot(heart) { 0.7 } else { 0.45 }));
                if loved { ui.solid(Icon::Heart, h.cx(), h.cy() + 0.5, 13.0, LOVED) } else { ui.icon(Icon::Heart, h.cx(), h.cy() + 0.5, 13.0, 2.4, Color::WHITE) }
            }
            if p.it.id == self.setting {
                ui.p.fill(r, 10.0, Color::BLACK.alpha(0.55));
                ui.text("Setting…", r, SM, SEMIBOLD, Color::WHITE, Align::Center);
            }
            if p.it.id == self.on {
                ui.p.stroke(r.inset(-2.0, -2.0), 12.0, 2.0, t.accent);
                ui.p.circle(r.right() - 16.0, r.y + 16.0, 10.0, t.fill);
                ui.icon(Icon::Check, r.right() - 16.0, r.y + 16.0, 12.0, 3.0, Color::WHITE);
            }
            ui.ring(id, r.inset(2.0, 2.0), 8.0);
            ui.hit(id, rect(r.x, top, r.w, low - top));
            // (there before it is seen, so the first touch finds it; the keyboard stops only at those it shows)
            if shown || !ui.keys && h.y >= VIEW.y && h.bottom() <= VIEW.bottom() {
                ui.ring(heart, h, 13.0);
                ui.hit(heart, h);
            }
        }
        ui.p.unclip();

        let (note, col) = if self.note.is_empty() { ("Pictures from wallhaven.cc", t.fg2) } else { (self.note.as_str(), t.bad) };
        ui.text(note, rect(18.0, 475.0, 440.0, 0.0), XS, REGULAR, col, Align::Left);
        ui.action(SITE, rect(474.0, 458.0, 150.0, 34.0), Icon::Globe, "Open Wallhaven");
    }
}
/// Its page in the browser.
pub fn site() {
    win::show("https://wallhaven.cc/");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_wallhavens_own_safe_pictures() {
        assert_eq!(id_of("https://w.wallhaven.cc/full/ab/wallhaven-abc123.jpg"), Some("abc123"));
        for bad in ["http://w.wallhaven.cc/full/ab/wallhaven-abc123.jpg", "https://w.wallhaven.cc.evil.com/full/ab/wallhaven-a.jpg", "https://w.wallhaven.cc/full/ab/wallhaven-..\\a.jpg", "https://w.wallhaven.cc/full/ab/wallhaven-a.exe", "https://w.wallhaven.cc/full/ab/wallhaven-a.jpg.exe", ""] {
            assert_eq!(id_of(bad), None, "{bad}");
        }
        let one = |purity: &str, thumb: &str| serde_json::json!({ "purity": purity, "path": "https://w.wallhaven.cc/full/ab/wallhaven-abc123.png", "thumbs": { "large": thumb }, "colors": ["#112233"] });
        let good = "https://th.wallhaven.cc/lg/ab/abc123.jpg";
        let (l, more) = read(&serde_json::json!({ "data": [one("sfw", good), one("sketchy", good), one("sfw", "https://x.y/z.jpg"), {}], "meta": { "current_page": 1, "last_page": 9 } }));
        assert_eq!((l.len(), l[0].id.as_str(), l[0].color.hex().as_str(), more), (1, "abc123", "#112233", true));
        assert_eq!(read(&serde_json::json!({ "error": "x" })), (vec![], false));
        // (what is kept is looked at just as closely)
        let kept = favourites(&serde_json::json!([{ "thumb": good, "full": "https://w.wallhaven.cc/full/ab/wallhaven-abc123.png", "color": "#112233" }, { "thumb": good, "full": "https://x.y/a.png" }, { "thumb": "file:///c:/x", "full": "https://w.wallhaven.cc/full/ab/wallhaven-abc123.png" }, 5]));
        assert_eq!(kept, l);
    }
}
