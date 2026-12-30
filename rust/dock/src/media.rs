//! Now playing (npArtTile and npCard in widgets/controls.js, Media in helper/Devices.cs): the song or video that plays in
//! any app, on its own artwork, and its panel. Windows says what plays; the dock asks once a second while it shows it.
use crate::grab;
use crate::kit::*;
use crate::panels::{Act, SLIDER};
use crate::recents::Pixels;
use crate::sense::{self, Output};
use crate::tiles::device;
use crate::{looks, test, win, Sizes};
use smooth_compose::{Align, Bitmap};
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use std::rc::Rc;
use std::sync::mpsc::{channel, Sender};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Mode;
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{E_ABORT, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// A paused song stays on the dock this long.
const STAY: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq)]
pub struct Cover {
    file: Vec<u8>,
    /// Small, blurred and deep enough for white words on it.
    soft: Pixels,
    /// Small and sharp, for the looks that show it beside the words.
    small: Pixels,
}
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Can {
    seek: bool,
    shuffle: bool,
    repeat: bool,
    back: bool,
    forward: bool,
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Song {
    app: String,
    title: String,
    by: String,
    pub playing: bool,
    /// Where it was (seconds) at this time (0: the player didn't say when), and how long it is (0: not known).
    at: f64,
    when: u64,
    long: f64,
    /// How fast it plays, less the usual (so 0 is as usual).
    fast: f64,
    can: Can,
    shuffle: bool,
    /// 0 no, 1 all, 2 this one.
    repeat: u8,
    cover: Option<Arc<Cover>>,
}
impl Song {
    fn position(&self, now: u64) -> f64 {
        let gone = if self.playing && self.when > 0 { now.saturating_sub(self.when) as f64 / 1000.0 * (1.0 + self.fast) } else { 0.0 };
        let p = (self.at + gone).max(0.0);
        if self.long > 0.0 { p.min(self.long) } else { p }
    }
    fn line(&self) -> String {
        let title = if self.title.is_empty() { "Unknown" } else { &self.title };
        if self.by.is_empty() { title.into() } else { format!("{title} · {}", self.by) }
    }
    /// It looks done at once: players take a moment to answer.
    fn expect(&mut self, what: &Do, now: u64) {
        let at = self.position(now);
        match what {
            Do::Toggle => (self.at, self.when, self.playing) = (at, now, !self.playing),
            Do::Seek(s) => (self.at, self.when) = (*s, now),
            Do::Shuffle => self.shuffle = !self.shuffle,
            Do::Repeat => self.repeat = (self.repeat + 1) % 3,
            Do::Look | Do::Back | Do::Forward => {}
        }
    }
}
#[derive(Clone, Default, PartialEq)]
pub struct Playing {
    song: Option<Arc<Song>>,
    /// When it last really played.
    heard: Option<Instant>,
}
impl Playing {
    /// What the dock shows: nothing when there was silence for a while (unless `always`).
    pub fn tile(&self, always: bool, look: usize) -> Option<Tile> {
        let s = self.song.as_deref();
        if !always && !s.is_some_and(|s| s.playing || self.heard.is_some_and(|h| h.elapsed() < STAY)) {
            return None;
        }
        let Some(s) = s else { return Some(Tile { look, line: "Nothing playing".into(), title: "Nothing playing".into(), by: "Now playing".into(), ..Default::default() }) };
        let at = s.position(win::now_ms());
        // (only what this look shows: the same again needs no drawing)
        let part = if matches!(look, 1 | 2 | 6 | 7 | 9..) { (at / s.long.max(1.0) * 200.0) as u8 } else { 0 };
        let left = if look != 4 { String::new() } else if s.long > 0.0 { format!("\u{2212}{}", clock(s.long - at)) } else { clock(at) };
        Some(Tile { look, line: s.line(), title: if s.title.is_empty() { "Unknown".into() } else { s.title.clone() }, by: s.by.clone(), part: if s.long > 0.0 { part } else { 0 }, left, playing: s.playing, can: [s.can.back, true, s.can.forward], cover: s.cover.clone(), hot: None })
    }
    pub fn tip(&self) -> String {
        self.song.as_ref().map_or("Nothing playing".into(), |s| s.line() + if s.playing { "" } else { " · paused" })
    }
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Tile {
    /// `looks::names`.
    look: usize,
    title: String,
    by: String,
    /// How far it is, of 200; and how long it still goes on.
    part: u8,
    left: String,
    line: String,
    playing: bool,
    can: [bool; 3],
    cover: Option<Arc<Cover>>,
    /// The button under the pointer.
    pub hot: Option<usize>,
}
impl Tile {
    /// The button at this place of the tile; one that can't be used now is `Some(None)`.
    pub fn key(&self, z: &Sizes, w: f32, (x, y): (f32, f32)) -> Option<Option<usize>> {
        self.buttons(z, w, z.bar).into_iter().find(|b| b.0.contains(x, y)).map(|b| Some(b.1).filter(|i| self.can[*i]))
    }
}
impl Tile {
    /// What can be pressed on it.
    fn buttons(&self, z: &Sizes, w: f32, h: f32) -> Vec<(Rect, usize)> {
        let (u, pad) = (z.zoom(0.85, 1.0, 1.17), 12.0 * z.pad);
        let at = |x: f32, one: f32| rect(x, (h - one * u) / 2.0, one * u, one * u);
        match self.look {
            0 | 3 => self.keys(z, w, h).into_iter().zip(0..).collect(),
            6 => vec![(at(pad, 44.0), 1)],
            8 => vec![(at(w - pad - 62.0 * u, 30.0), 1), (at(w - pad - 30.0 * u, 30.0), 2)],
            11 => vec![(at(w - pad - 33.0 * u, 30.0), 1)],
            _ => vec![],
        }
    }
    /// Previous, play and next on the tile: beside the cover, or under the words.
    fn keys(&self, z: &Sizes, w: f32, h: f32) -> [Rect; 3] {
        if self.look == 3 {
            let u = z.zoom(0.85, 1.0, 1.17);
            let x = 12.0 * z.pad + 44.0 * u;
            return [0.0, 1.0, 2.0].map(|i| rect(x + i * 33.0 * u, h / 2.0 - 15.0 * u, 30.0 * u, 30.0 * u));
        }
        keys(z, w, h)
    }
}
fn keys(z: &Sizes, w: f32, h: f32) -> [Rect; 3] {
    let tall = if z.small { 18.0 } else { 22.0 };
    [0.0, 1.0, 2.0].map(|i| rect(w / 2.0 - 50.0 + i * 36.0, (h - 17.0 - tall) / 2.0 + 17.0, 28.0, tall))
}
pub const KEYS: [Do; 3] = [Do::Back, Do::Toggle, Do::Forward];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Do {
    Look,
    Toggle,
    Back,
    Forward,
    Seek(f64),
    Shuffle,
    Repeat,
}
static NOW: Mutex<Playing> = Mutex::new(Playing { song: None, heard: None });
static ASK: Mutex<Option<Sender<Do>>> = Mutex::new(None);
static DOCK: AtomicIsize = AtomicIsize::new(0);
/// A song and its sharp cover, once that was found.
type Sharp = ((String, String), Option<Arc<Cover>>);
static SHARP: Mutex<Option<Sharp>> = Mutex::new(None);
/// Something about what plays is new: the dock looks.
pub fn nudge() {
    unsafe { let _ = PostMessageW(Some(win::hwnd(DOCK.load(Relaxed))), sense::WM_SENSE, WPARAM(0), LPARAM(0)); }
}
/// Looks for a sharper cover, once for every song; only its open panel shows one that large.
fn sharpen(s: &Song) {
    let of = (s.title.clone(), s.by.clone());
    let Ok(mut now) = SHARP.lock() else { return };
    if of.0.is_empty() || test("nofocus").is_some() || now.as_ref().is_some_and(|n| n.0 == of) {
        return;
    }
    *now = Some((of.clone(), None));
    let app = s.app.clone();
    std::thread::spawn(move || {
        let found = grab::cover(&of.0, &of.1, &app).and_then(cover);
        if let Some(n) = SHARP.lock().ok().as_mut().and_then(|n| n.as_mut()).filter(|n| n.0 == of) {
            n.1 = found;
        }
    });
}
fn sharp(s: &Song) -> Option<Arc<Cover>> {
    SHARP.lock().ok()?.as_ref().filter(|n| n.0 .0 == s.title && n.0 .1 == s.by)?.1.clone()
}
pub fn now() -> Playing {
    NOW.lock().map(|n| n.clone()).unwrap_or_default()
}
/// Called every second while the dock shows it.
pub fn keep(dock: HWND) {
    DOCK.store(dock.0 as isize, Relaxed);
    let Ok(mut a) = ASK.lock() else { return };
    let send = a.get_or_insert_with(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            let (mut r, mut hold) = (Reader::default(), None::<Instant>);
            let tell = |song: Option<Song>| {
                let Ok(mut n) = NOW.lock() else { return };
                if song.as_ref().is_some_and(|s| s.playing) {
                    n.heard = Some(Instant::now());
                }
                if n.song.as_deref() != song.as_ref() {
                    n.song = song.map(Arc::new);
                    nudge();
                }
            };
            while let Ok(first) = rx.recv() {
                for what in std::iter::once(first).chain(rx.try_iter()).filter(|w| *w != Do::Look) {
                    let Some(mut s) = now().song.map(|s| (*s).clone()) else { continue };
                    s.expect(&what, win::now_ms());
                    let after = s.clone();
                    tell(Some(s));
                    // (until the player has caught up its own word isn't taken)
                    hold = (!matches!(what, Do::Back | Do::Forward)).then(Instant::now);
                    if test("nofocus").is_some() {
                        eprintln!("media: {what:?}");
                    } else if let Err(e) = r.act(what, &after) {
                        eprintln!("media: {e}");
                    }
                }
                if hold.is_some_and(|h| h.elapsed() < Duration::from_millis(1200)) {
                    continue;
                }
                if test("nofocus").is_none() {
                    // (a player that closes in the middle of an answer: nothing plays)
                    tell(r.read().unwrap_or(None).map(|s| Song { cover: sharp(&s).or(s.cover.clone()), ..s }));
                } else if test("song").is_some() && now().song.is_none() {
                    tell(Some(pretend())); // (a test never looks at what the user plays)
                }
            }
        });
        tx
    });
    let _ = send.send(Do::Look);
}
pub fn act(what: Do) {
    if let Some(a) = ASK.lock().ok().as_ref().and_then(|a| a.as_ref()) {
        let _ = a.send(what);
    }
}
/// A made-up song for tests, with the picture they put beside the settings.
fn pretend() -> Song {
    Song {
        title: "A song with quite a long name".into(), by: "Somebody".into(), playing: true, at: 61.0, when: win::now_ms(), long: 215.0,
        can: Can { seek: true, shuffle: true, repeat: true, back: false, forward: true }, cover: std::fs::read(win::config_dir().join("cover.jpg")).ok().and_then(cover), ..Default::default()
    }
}

/// Waits for Windows, but not for ever: a player can hang.
fn wait(busy: impl Fn() -> Result<bool>) -> Result<()> {
    let begun = Instant::now();
    while busy()? {
        if begun.elapsed() > Duration::from_secs(3) {
            return Err(E_ABORT.into());
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    Ok(())
}
/// What Windows answers. (A macro: the type of these promises is in a crate of its own. 0: still busy.)
macro_rules! done {
    ($op:expr) => {{
        let op = $op;
        wait(|| Ok(op.Status()?.0 == 0))?;
        op.GetResults()?
    }};
}
#[derive(Default)]
struct Reader {
    from: Option<Manager>,
    /// The song its cover is of, since when, and when and how often that was read.
    of: (String, String),
    since: Option<Instant>,
    looked: Option<Instant>,
    tries: u32,
    cover: Option<Arc<Cover>>,
}
impl Reader {
    fn session(&mut self) -> Result<Session> {
        if self.from.is_none() {
            self.from = Some(done!(Manager::RequestAsync()?));
        }
        self.from.as_ref().map_or(Err(E_ABORT.into()), |m| m.GetCurrentSession())
    }
    fn act(&mut self, what: Do, after: &Song) -> Result<()> {
        let s = self.session()?;
        done!(match what {
            Do::Look => return Ok(()),
            Do::Toggle => s.TryTogglePlayPauseAsync()?,
            Do::Back => s.TrySkipPreviousAsync()?,
            Do::Forward => s.TrySkipNextAsync()?,
            Do::Seek(to) => s.TryChangePlaybackPositionAsync((to * 1e7) as i64)?,
            Do::Shuffle => s.TryChangeShuffleActiveAsync(after.shuffle)?,
            Do::Repeat => s.TryChangeAutoRepeatModeAsync([Mode::None, Mode::List, Mode::Track][after.repeat as usize % 3])?,
        });
        Ok(())
    }
    fn read(&mut self) -> Result<Option<Song>> {
        let Ok(s) = self.session() else { return Ok(None) };
        let (p, info, time) = (done!(s.TryGetMediaPropertiesAsync()?), s.GetPlaybackInfo()?, s.GetTimelineProperties()?);
        let text = |t: Result<HSTRING>| t.map(|t| t.to_string()).unwrap_or_default();
        let of = (text(p.Title()), text(p.Artist()));
        if of != self.of {
            *self = Reader { from: self.from.take(), of: of.clone(), since: Some(Instant::now()), ..Default::default() };
        }
        // (browsers send the picture after the title, and first their own icon: often in the beginning, then now and then)
        let past = |t: Option<Instant>, s| t.is_none_or(|t| t.elapsed() > Duration::from_secs(s));
        if past(self.looked, 15) || if self.cover.is_some() { !past(self.since, 20) } else { self.tries < 8 } {
            (self.tries, self.looked) = (self.tries + 1, Some(Instant::now()));
            if let Some(file) = p.Thumbnail().and_then(|t| picture(&t)).ok().filter(|f| self.cover.as_ref().is_none_or(|c| c.file != *f)) {
                self.cover = cover(file).or(self.cover.take());
            }
        }
        let c = info.Controls()?;
        let yes = |b: Result<bool>| b.unwrap_or(false);
        let sec = |t: Result<windows::Foundation::TimeSpan>| t.map_or(0.0, |t| t.Duration as f64 / 1e7);
        let by = if of.1.is_empty() { text(p.AlbumTitle()) } else { of.1 };
        Ok(Some(Song {
            app: text(s.SourceAppUserModelId()), title: of.0, by, playing: info.PlaybackStatus()? == Status::Playing,
            // (Windows counts from 1601)
            at: sec(time.Position()), when: time.LastUpdatedTime().map_or(0, |t| (t.UniversalTime / 10_000 - 11_644_473_600_000).max(0) as u64), long: sec(time.EndTime()),
            can: Can { seek: yes(c.IsPlaybackPositionEnabled()), shuffle: yes(c.IsShuffleEnabled()), repeat: yes(c.IsRepeatEnabled()), back: yes(c.IsPreviousEnabled()), forward: yes(c.IsNextEnabled()) },
            fast: info.PlaybackRate().and_then(|r| r.Value()).ok().filter(|r| *r > 0.0).map_or(0.0, |r| r - 1.0),
            shuffle: yes(info.IsShuffleActive().and_then(|b| b.Value())),
            repeat: match info.AutoRepeatMode().and_then(|m| m.Value()) { Ok(Mode::List) => 1, Ok(Mode::Track) => 2, _ => 0 },
            cover: self.cover.clone(),
        }))
    }
}
fn picture(from: &windows::Storage::Streams::IRandomAccessStreamReference) -> Result<Vec<u8>> {
    let s = done!(from.OpenReadAsync()?);
    let r = DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?;
    let mut file = vec![0; done!(r.LoadAsync(s.Size()?.min(8 << 20) as u32)?) as usize];
    r.ReadBytes(&mut file)?;
    Ok(file)
}
fn cover(file: Vec<u8>) -> Option<Arc<Cover>> {
    let (w, h, px) = win::decode(&file, 32, 32).ok()?;
    let soft = (w, h, soften(px, w as usize, h as usize));
    let small = win::decode(&file, 96, 96).ok()?;
    Some(Arc::new(Cover { file, soft, small }))
}
/// Blurred, richer, and dark enough that white words on it can be read.
fn soften(mut px: Vec<u8>, w: usize, h: usize) -> Vec<u8> {
    for i in 0..8 {
        let from = px.clone();
        let (dx, dy) = if i % 2 == 0 { (1, 0) } else { (0, 1) };
        for y in 0..h {
            for x in 0..w {
                let at = |x: usize, y: usize| (y.min(h - 1) * w + x.min(w - 1)) * 4;
                let (a, b, c) = (at(x.saturating_sub(dx), y.saturating_sub(dy)), at(x, y), at(x + dx, y + dy));
                for k in 0..3 {
                    px[b + k] = ((from[a + k] as u16 + from[b + k] as u16 + from[c + k] as u16) / 3) as u8;
                }
            }
        }
    }
    let luma = |p: &[u8]| 0.0722 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.2126 * p[2] as f32;
    for p in px.chunks_exact_mut(4) {
        let l = luma(p);
        p[..3].iter_mut().for_each(|c| *c = (l + (*c as f32 - l) * 1.5).clamp(0.0, 255.0) as u8);
        p[3] = 255;
    }
    let dim = (118.0 / px.chunks_exact(4).map(luma).fold(1.0, f32::max)).min(0.78);
    px.chunks_exact_mut(4).for_each(|p| p[..3].iter_mut().for_each(|c| *c = (*c as f32 * dim) as u8));
    px
}
fn bitmap(p: &Pixels) -> Rc<Bitmap> {
    Bitmap::new(p.0, p.1, p.2.clone())
}

pub fn width(s: &Tile, z: &Sizes) -> f32 {
    let (u, gap, pad) = (z.zoom(0.85, 1.0, 1.17), 9.0 * z.gaps, 24.0 * z.pad);
    (match s.look {
        0 => return z.zoom(184.0, 210.0, 230.0),
        1 => pad + gap + (40.0 + 100.0) * u,
        2 => pad + gap + z.icon + 114.0 * u,
        3 => pad + (44.0 + 96.0) * u,
        4 => pad + gap + (36.0 + 84.0) * u,
        6 => pad + 44.0 * u,
        7 => pad + gap + (36.0 + BARS as f32 * 4.4) * u,
        8 => pad + gap + (36.0 + 90.0 + 68.0) * u,
        9 => pad + 88.0 * u,
        10 => pad + gap + (60.0 + 96.0) * u,
        11 => pad + 176.0 * u,
        _ => pad + gap + (36.0 + 100.0) * u,
    }).ceil()
}
/// As many bars as the sound wave has.
const BARS: usize = 22;
/// The looks that stand on the dock's own glass.
fn beside(ui: &mut Ui, s: &Tile, z: &Sizes) {
    let (a, t, u, gap) = (ui.p.area(), ui.t, z.zoom(0.85, 1.0, 1.17), 9.0 * z.gaps);
    let (x, cy) = (12.0 * z.pad, a.cy());
    let part = s.part as f32 / 200.0;
    let picture = |ui: &mut Ui, r: Rect, radius: f32| {
        match &s.cover {
            Some(c) => ui.p.image(&bitmap(&c.small), r, radius, if s.playing { 1.0 } else { 0.7 }),
            None => {
                ui.p.fill_gradient(r, radius, &[(0.0, t.fill), (1.0, rgb(0x0b3e76))], false);
                ui.icon(Icon::Music, r.cx(), r.cy(), r.w * 0.45, 2.1, Color::WHITE);
            }
        }
        ui.p.stroke(r, radius, 1.0, Color::WHITE.alpha(0.18));
    };
    if s.look == 2 {
        ui.icon(Icon::Music, x + z.icon / 2.0, cy, z.icon, 2.0, t.fg);
        let x = x + z.icon + gap;
        return looks::under(ui, &s.title, rect(x, 0.0, a.w - x - 12.0 * z.pad, a.h), part, z.text(12.5, 14.0, 15.0), u);
    }
    let press = |ui: &Ui, i: usize, ink: Color, bed: Color| for (r, _) in s.buttons(z, a.w, a.h).iter().filter(|b| b.1 == i) {
        ui.p.fill(*r, r.w / 2.0, bed);
        if s.hot == Some(i) {
            ui.p.fill(*r, r.w / 2.0, Color::WHITE.alpha(0.18));
        }
        let icon = if i == 2 { Icon::Forward } else if s.playing { Icon::Pause } else { Icon::Play };
        if s.can[i] { ui.solid(icon, r.cx(), r.cy(), 15.0 * u, ink) } else { ui.icon(icon, r.cx(), r.cy(), 15.0 * u, 2.1, ink.alpha(0.4)) }
    };
    match s.look {
        6 => {
            let c = rect(x, cy - 22.0 * u, 44.0 * u, 44.0 * u);
            ui.p.ring(c.cx(), cy, 20.5 * u, 3.0 * u, part, t.fg, t.track);
            picture(ui, c.inset(5.0 * u, 5.0 * u), 17.0 * u);
            ui.p.fill(c.inset(5.0 * u, 5.0 * u), 17.0 * u, Color::BLACK.alpha(0.38));
            return press(ui, 1, Color::WHITE, Color::WHITE.alpha(0.0));
        }
        7 => {
            picture(ui, rect(x, cy - 18.0 * u, 36.0 * u, 36.0 * u), 8.0 * u);
            let from = x + 36.0 * u + gap;
            // (a song always has the same wave)
            let mut seed = s.title.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
            for i in 0..BARS {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let h = (7.0 + (seed >> 16) as f32 % 24.0) * u;
                ui.p.fill(rect(from + i as f32 * 4.4 * u, cy - h / 2.0, 2.8 * u, h), 1.4 * u, if (i as f32 + 0.5) / BARS as f32 <= part { t.fg } else { t.fg.alpha(0.3) });
            }
            return;
        }
        9 => {
            let c = rect(x, cy - 23.0 * u, 88.0 * u, 46.0 * u);
            ui.p.fill_gradient(c, 5.0 * u, &[(0.0, rgb(0x4a5265)), (1.0, rgb(0x2b3140))], false);
            ui.p.stroke(c, 5.0 * u, 1.0, Color::WHITE.alpha(0.16));
            let label = rect(c.x + 6.0 * u, c.y + 5.0 * u, c.w - 12.0 * u, 15.0 * u);
            ui.p.fill(label, 2.5 * u, rgb(0xf3ead7));
            ui.p.fill(rect(label.x, label.bottom() - 2.5 * u, label.w, 2.5 * u), 0.0, rgb(0xd9552b));
            ui.text(&s.title, rect(label.x + 4.0 * u, label.y + 6.4 * u, label.w - 8.0 * u, 0.0), 10.0 * u, SEMIBOLD, rgb(0x2a2520), Align::Left);
            let y = c.y + 32.5 * u;
            ui.p.fill(rect(c.x + 14.0 * u, y - 9.5 * u, c.w - 28.0 * u, 19.0 * u), 9.5 * u, rgb(0x12151b));
            // (the tape goes from the left reel to the right one)
            for (x, full) in [(c.x + 26.0 * u, 1.0 - part), (c.right() - 26.0 * u, part)] {
                ui.p.circle(x, y, (4.6 + 4.4 * full) * u, rgb(0x6e4a34));
                ui.p.circle(x, y, 4.2 * u, rgb(0xf4f5f7));
                for k in 0..3 {
                    let (sin, cos) = ((k as f32 / 3.0 + part * 8.0) * std::f32::consts::TAU).sin_cos();
                    ui.p.line(&[(x + sin * 1.9 * u, y - cos * 1.9 * u), (x + sin * 3.9 * u, y - cos * 3.9 * u)], 1.3 * u, rgb(0x12151b));
                }
            }
            return;
        }
        11 => {
            let (c, words) = (rect(x, cy - 18.0 * u, 176.0 * u, 36.0 * u), rect(x + 40.0 * u, cy, 100.0 * u, 0.0));
            ui.p.fill(c, c.h / 2.0, t.module_hover);
            let full = 36.0 * u + (c.w - 36.0 * u) * part;
            let half = |ui: &mut Ui, r: Rect, ink: Color, bed: bool| {
                ui.p.clip(r);
                if bed {
                    match &s.cover { Some(p) => ui.p.image(&bitmap(&p.soft), c, c.h / 2.0, 1.0), None => ui.p.fill(c, c.h / 2.0, t.fill) }
                }
                ui.text(&s.title, words, 13.0 * u, SEMIBOLD, ink, Align::Left);
                ui.p.unclip();
            };
            half(ui, rect(c.x, c.y, full, c.h), Color::WHITE, true);
            half(ui, rect(c.x + full, c.y, c.w - full, c.h), t.fg, false);
            picture(ui, rect(c.x + 4.0 * u, cy - 14.0 * u, 28.0 * u, 28.0 * u), 14.0 * u);
            return press(ui, 1, if full > 158.0 * u { Color::WHITE } else { t.fg }, Color::WHITE.alpha(0.0));
        }
        10 => {
            let (dx, turn) = (x + 40.0 * u, part * 4.0);
            ui.p.circle(dx, cy, 19.0 * u, rgb(0x14161b));
            for g in [16.0, 13.0, 10.0] {
                ui.p.arc(dx, cy, g * u, 0.7, 0.0, 1.0, Color::WHITE.alpha(0.14));
                ui.p.arc(dx, cy, g * u, 1.2, turn, turn + 0.09, Color::WHITE.alpha(0.5));
            }
            ui.p.circle(dx, cy, 6.0 * u, rgb(0xd9552b));
            ui.p.circle(dx, cy, 1.5 * u, Color::WHITE);
        }
        _ => {}
    }
    let wide = match s.look { 1 | 10 => 40.0, _ => 36.0 } * u;
    let r = rect(x, cy - wide / 2.0, wide, wide);
    if s.look == 1 {
        ui.p.ring(r.cx(), cy, wide / 2.0 - 1.5 * u, 3.0 * u, part, t.fg, t.track);
        picture(ui, r.inset(5.0 * u, 5.0 * u), 15.0 * u);
    } else {
        picture(ui, r, 8.0 * u);
    }
    if s.look == 3 {
        for (i, (r, icon)) in s.keys(z, a.w, a.h).iter().zip([Icon::Back, if s.playing { Icon::Pause } else { Icon::Play }, Icon::Forward]).enumerate() {
            if i == 1 || s.hot == Some(i) {
                ui.p.fill(*r, r.w / 2.0, if s.hot == Some(i) { t.module_hover } else { t.module });
            }
            ui.icon(icon, r.cx(), r.cy(), 15.0 * u, 2.1, if s.can[i] { t.fg } else { t.fg.alpha(0.4) });
        }
        return;
    }
    let wide = if s.look == 10 { 60.0 * u } else { wide };
    let (big, low) = if s.look == 4 { (&s.left, &s.title) } else { (&s.title, &s.by) };
    let (x, v, l) = (x + wide + gap, z.text(12.5, 14.0, 15.0), z.text(10.5, 11.0, 12.5));
    let w = a.w - x - 12.0 * z.pad - if s.look == 8 { 68.0 * u } else { 0.0 };
    if s.look == 8 {
        press(ui, 1, t.fg, t.module_hover);
        press(ui, 2, t.fg, Color::WHITE.alpha(0.0));
    }
    let one = big.is_empty() || low.is_empty();
    ui.text(if big.is_empty() { low } else { big }, rect(x, cy - if one { 0.0 } else { l * 0.62 }, w, 0.0), v, SEMIBOLD, t.fg, Align::Left);
    if !one {
        ui.text(low, rect(x, cy + v * 0.6, w, 0.0), l, REGULAR, t.fg2, Align::Left);
    }
}
/// Only the cover, for a dock at the side.
pub fn art(ui: &mut Ui, s: &Tile, r: Rect, radius: f32) {
    match &s.cover {
        Some(c) => ui.p.image(&bitmap(&c.soft), r, radius, if s.playing { 1.0 } else { 0.7 }),
        None => {
            ui.p.fill_gradient(r, radius, &[(0.0, ui.t.fill), (1.0, rgb(0x0b3e76))], false);
            ui.icon(Icon::Music, r.cx(), r.cy(), 20.0, 2.0, Color::WHITE);
        }
    }
    ui.p.stroke(r, radius, 1.0, Color::WHITE.alpha(0.14));
}
pub fn tile(ui: &mut Ui, s: &Tile, z: &Sizes) {
    if s.look > 0 {
        return beside(ui, s, z);
    }
    let a = ui.p.area();
    let (r, radius) = (rect(0.0, 8.0, a.w, a.h - 16.0), (z.radius - 8.0).max(6.0));
    match &s.cover {
        Some(c) => ui.p.image(&bitmap(&c.soft), r, radius, 1.0),
        None => ui.p.fill_gradient(r, radius, &[(0.0, ui.t.fill), (1.0, rgb(0x0b3e76))], false),
    }
    ui.p.fill_gradient(r, radius, &[(0.0, Color::BLACK.alpha(0.08)), (1.0, Color::BLACK.alpha(0.3))], false);
    ui.p.stroke(r, radius, 1.0, Color::WHITE.alpha(0.08));
    let (k, pad) = (keys(z, a.w, a.h), 12.0 * z.pad);
    ui.text(&s.line, rect(pad, k[0].y - 17.0, a.w - 2.0 * pad, 15.0), SM, SEMIBOLD, Color::WHITE.alpha(if s.playing || s.cover.is_none() { 1.0 } else { 0.86 }), Align::Center);
    for (i, (r, icon)) in k.iter().zip([Icon::Back, if s.playing { Icon::Pause } else { Icon::Play }, Icon::Forward]).enumerate() {
        if s.hot == Some(i) {
            ui.p.fill(*r, 8.0, Color::WHITE.alpha(0.18));
        }
        if s.can[i] { ui.solid(icon, r.cx(), r.cy(), 15.0, Color::WHITE) } else { ui.icon(icon, r.cx(), r.cy(), 15.0, 2.1, Color::WHITE.alpha(0.4)) }
    }
}

const OUT: usize = 2;
const BESIDE: usize = 3;
const SHUFFLE: usize = 4;
const REPEAT: usize = 8;
const LIST: usize = 20;
const LOAD: usize = 29;
/// The panel, as wide as its picture and 16 on each side.
const W: f32 = 288.0;
#[derive(Default)]
pub struct Player {
    now: Playing,
    /// The cover, sharp and soft, and the icon of the app.
    art: Option<(Rc<Bitmap>, Rc<Bitmap>)>,
    app: Option<Rc<Bitmap>>,
    /// The list of speakers is open; and the part of the song the finger is at.
    list: bool,
    pub pull: Option<f32>,
    scale: f32,
    /// The download page, while that is open.
    pub load: Option<grab::View>,
}
/// "3:05", "1:02:07".
pub fn clock(s: f64) -> String {
    let s = s as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
impl Player {
    pub fn new(now: &Playing, scale: f32) -> Player {
        let mut p = Player { scale, ..Default::default() };
        p.update(now);
        p
    }
    pub fn update(&mut self, now: &Playing) {
        if let Some(v) = &mut self.load {
            v.update();
        }
        if let Some(s) = &now.song {
            sharpen(s);
        }
        let was = std::mem::replace(&mut self.now, now.clone());
        let of = |n: &Playing| n.song.as_ref().and_then(|s| s.cover.clone());
        let new = of(now);
        if new != of(&was) {
            // (no taller than wide: `image` cuts the rest)
            self.art = new.and_then(|c| Some((bitmap(&win::decode(&c.file, (W * self.scale).ceil() as u32, 1).ok()?), bitmap(&c.soft))));
        }
        let app = |n: &Playing| n.song.as_ref().map(|s| s.app.clone()).unwrap_or_default();
        if app(now) != app(&was) {
            self.app = Some(app(now)).filter(|a| !a.is_empty()).and_then(|a| win::icon(&format!("shell:AppsFolder\\{a}"), (16.0 * self.scale).ceil() as i32).ok());
        }
    }
    fn art_height(&self) -> f32 {
        self.art.as_ref().map_or(150.0, |a| (W * a.0.h as f32 / a.0.w as f32).clamp(90.0, W))
    }
    pub fn size(&self) -> ((f32, f32), (f32, f32)) {
        ((W + 32.0, if let Some(v) = &self.load { v.height() } else if self.now.song.is_some() { self.art_height() + 174.0 } else { 212.0 }), (W + 32.0, W + 174.0))
    }
    /// Seconds from here, for the arrow keys.
    pub fn step(&self, by: f64) -> Option<Do> {
        let s = self.now.song.as_ref()?;
        Some(Do::Seek((s.position(win::now_ms()) + by).clamp(0.0, s.long)))
    }
    /// The finger let go of the line.
    pub fn slid(&mut self) -> Option<Do> {
        Some(Do::Seek(self.pull.take()? as f64 * self.now.song.as_ref()?.long))
    }
    pub fn act(&mut self, id: usize, outputs: &[Output]) -> Option<Act> {
        if let Some(v) = &mut self.load {
            let what = v.act(id);
            if what.is_none() {
                self.load = None;
            }
            return Some(what.unwrap_or(Act::Again));
        }
        if std::mem::take(&mut self.list) {
            return Some(outputs.get(id.wrapping_sub(LIST)).filter(|o| !o.on).map_or(Act::Again, |o| Act::Output(o.id.clone())));
        }
        Some(match id {
            OUT => { self.list = !outputs.is_empty(); Act::Again }
            LOAD => { self.load = self.now.song.as_ref().map(|s| grab::View::new((s.title.clone(), s.by.clone(), s.app.clone()))); Act::Again }
            SHUFFLE => Act::Media(Do::Shuffle),
            REPEAT => Act::Media(Do::Repeat),
            i => Act::Media(*KEYS.get(i.checked_sub(SHUFFLE + 1)?)?),
        })
    }
    pub fn paint(&self, ui: &mut Ui, outputs: &[Output]) {
        let (t, all) = (ui.t, ui.p.area());
        if let Some(v) = &self.load {
            return v.paint(ui);
        }
        let Some(s) = self.now.song.as_deref() else {
            let x = all.w / 2.0;
            ui.p.circle(x, 62.0, 23.0, t.module_hover);
            ui.icon(Icon::Music, x, 62.0, 22.0, 2.0, t.fg2);
            ui.text("Nothing playing", rect(16.0, 108.0, W, 0.0), MD, BOLD, t.fg, Align::Center);
            for (i, l) in ["Play music or a video in any app", "(Spotify, YouTube, Media Player…)", "and it shows up here."].iter().enumerate() {
                ui.text(l, rect(16.0, 132.0 + i as f32 * 17.0, W, 0.0), SM, REGULAR, t.fg2, Align::Center);
            }
            return;
        };
        // the picture itself, far out of focus, behind everything
        if let Some((_, soft)) = &self.art {
            let r = all.inset(1.0, 1.0);
            ui.p.image(soft, r, 17.0, 1.0);
            ui.p.fill(r, 17.0, if t.black { Color::WHITE.alpha(0.8) } else { Color::BLACK.alpha(0.33) });
        }
        let whole = rect(16.0, 16.0, W, self.art_height());
        let k = if s.playing { 1.0 } else { 0.94 };
        let r = whole.center(whole.w * k, whole.h * k);
        for (more, dark) in [(6.0, 0.05), (4.0, 0.07), (2.0, 0.09)] {
            ui.p.fill(r.inset(-more, -more).offset(0.0, 4.0), 12.0 + more, Color::BLACK.alpha(dark));
        }
        match &self.art {
            Some((art, _)) => ui.p.image(art, r, 12.0, 1.0),
            None => {
                ui.p.fill(r, 12.0, t.module_hover);
                ui.icon(Icon::Music, r.cx(), r.cy(), 34.0, 1.6, t.fg2);
            }
        }
        ui.p.stroke(r, 12.0, 0.75, Color::WHITE.alpha(0.14));

        let y = whole.bottom() + 14.0;
        let words = W - 72.0;
        ui.text(if s.title.is_empty() { "Unknown" } else { &s.title }, rect(16.0, y, words, 18.0), MD, SEMIBOLD, t.fg, Align::Left);
        let x = self.app.as_ref().map_or(0.0, |b| {
            ui.p.image_fit(b, rect(16.0, y + 21.0, 14.0, 14.0), 1.0);
            20.0
        });
        ui.text(&s.by, rect(16.0 + x, y + 20.0, words - x, 16.0), SM, REGULAR, t.fg2, Align::Left);
        let on = outputs.iter().find(|o| o.on).map_or("", |o| o.name.as_str()).to_lowercase();
        let out = rect(16.0 + W - 28.0, y + 4.0, 28.0, 28.0);
        ui.button(LOAD, out.offset(-34.0, 0.0), Icon::Download, 14.0);
        ui.button(OUT, out, if ["headphone", "headset", "buds", "airpods"].iter().any(|w| on.contains(w)) { Icon::Headphones } else { Icon::Speaker }, 14.0);

        // where it is: thicker with a knob while it can be pulled
        let y = y + 48.0;
        let bed = rect(16.0, y, W, 14.0);
        let seek = s.can.seek && s.long > 0.0;
        let hot = seek && (ui.is_hot(SLIDER) || self.pull.is_some());
        let at = self.pull.map_or_else(|| s.position(win::now_ms()), |p| p as f64 * s.long);
        let part = if s.long > 0.0 { (at / s.long) as f32 } else { 0.0 };
        let line = bed.center(W, if hot { 6.0 } else { 4.0 });
        ui.p.fill(line, line.h / 2.0, t.fg.alpha(0.2));
        ui.p.clip(rect(line.x, line.y, line.w * part, line.h));
        ui.p.fill(line, line.h / 2.0, t.fg.alpha(0.9));
        ui.p.unclip();
        if hot {
            ui.p.circle((bed.x + W * part).clamp(bed.x + 6.0, bed.right() - 6.0), bed.cy(), 6.0, t.fg);
        }
        if seek {
            ui.ring(SLIDER, bed, 7.0);
            ui.hit(SLIDER, bed);
        }
        if s.long > 0.0 {
            ui.text(&clock(at), rect(16.0, y + 16.0, 100.0, 13.0), XS, REGULAR, t.fg2, Align::Left);
            ui.text(&format!("−{}", clock(s.long - at)), rect(16.0 + W - 100.0, y + 16.0, 100.0, 13.0), XS, REGULAR, t.fg2, Align::Right);
        }

        let cy = y + 57.0;
        let play = if s.playing { Icon::Pause } else { Icon::Play };
        for (id, x, wide, icon, can, lit) in [
            (SHUFFLE, 36.0, 32.0, Icon::Shuffle, s.can.shuffle, s.shuffle), (SHUFFLE + 1, 96.0, 40.0, Icon::Back, s.can.back, false), (SHUFFLE + 2, 160.0, 48.0, play, true, false),
            (SHUFFLE + 3, 224.0, 40.0, Icon::Forward, s.can.forward, false), (REPEAT, 284.0, 32.0, Icon::Repeat, s.can.repeat, s.repeat > 0),
        ] {
            let small = wide == 32.0;
            if small && !can {
                continue; // (this player has none)
            }
            let k = if ui.down == Some(id) { 0.9 } else { 1.0 };
            let r = rect(x, cy, 0.0, 0.0).inset(-wide / 2.0, -wide / 2.0);
            if ui.is_hot(id) {
                ui.p.fill(r, wide / 2.0, t.fg.alpha(0.1));
            }
            let size = k * if small { 16.0 } else if wide == 48.0 { 26.0 } else { 20.0 };
            match (small, can) {
                (true, _) => ui.icon(icon, x, cy, size, 2.1, if lit { t.accent } else { t.fg2 }),
                (_, true) => ui.solid(icon, x, cy, size, t.fg),
                _ => ui.icon(icon, x, cy, size, 2.1, t.fg.alpha(0.35)),
            }
            if id == REPEAT && s.repeat == 2 {
                ui.text("1", rect(x + 5.0, cy + 8.0, 8.0, 0.0), 10.0, HEAVY, t.accent, Align::Center);
            }
            if can {
                ui.ring(id, r, wide / 2.0);
                ui.hit(id, r);
            }
        }
        if self.list {
            let items: Vec<_> = outputs.iter().enumerate().map(|(i, o)| (LIST + i, if o.on { format!("{}  ✓", device(&o.name).0) } else { device(&o.name).0.to_string() })).collect();
            ui.popup((out.right(), out.bottom() + 6.0), false, &items, BESIDE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_song_goes_on() {
        let mut s = Song { playing: true, at: 10.0, when: 1000, long: 60.0, ..Default::default() };
        assert_eq!((s.position(4000), s.position(900_000), s.position(0)), (13.0, 60.0, 10.0));
        s.expect(&Do::Toggle, 4000);
        assert_eq!((s.playing, s.position(9000)), (false, 13.0));
        s.expect(&Do::Seek(30.0), 9000);
        s.expect(&Do::Toggle, 9000);
        assert_eq!(s.position(11_000), 32.0);
        assert_eq!((clock(65.9), clock(3727.0)), ("1:05".into(), "1:02:07".into()));
    }
    #[test]
    fn only_while_it_plays() {
        let now = |playing, heard| Playing { song: Some(Arc::new(Song { title: "T".into(), by: "A".into(), playing, ..Default::default() })), heard };
        assert_eq!(now(true, None).tile(false, 0).unwrap().line, "T · A");
        assert!(now(false, None).tile(false, 0).is_none() && now(false, Some(Instant::now())).tile(false, 0).is_some());
        assert_eq!(Playing::default().tile(true, 0).unwrap().line, "Nothing playing");
        assert_eq!(now(false, None).tip(), "T · A · paused");
    }
    #[test]
    fn white_words_on_a_white_cover() {
        let px = soften(vec![255; 32 * 32 * 4], 32, 32);
        assert!(px.chunks_exact(4).all(|p| p[1] <= 118 && p[3] == 255));
        // (a dark one stays as it is, less a little)
        assert!(soften([40, 40, 40, 255].repeat(64), 8, 8)[0] >= 30);
    }
}
