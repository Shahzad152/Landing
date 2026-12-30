//! Nimbus Dock in Rust: the liquid glass, Start, pinned and open apps, the widgets; auto-hide and the hidden taskbar.
//! It follows Nimbus's settings and writes only what is changed on the dock itself. `--quit` closes a running one, `--restore-taskbar` also
//! brings the Windows taskbar back whatever happened.
#![windows_subsystem = "windows"]
mod bar;
mod brand;
mod bring;
mod downloads;
mod isle;
mod live;
mod notes;
mod sounds;
mod calendar;
mod carry;
mod drag;
mod edge;
mod side;
mod film;
mod float;
mod grab;
mod ics;
mod keys;
mod kit;
mod liquid;
mod looks;
mod media;
mod meters;
mod strips;
mod panels;
mod recents;
mod scan;
mod sense;
mod setup;
mod shelf;
mod sky;
mod start;
mod styles;
mod sum;
mod tiles;
mod tray;
mod tz;
mod walls;
mod web;
mod win;
mod words;
mod winkey;
mod extra;
mod hub;
mod cards;

use edge::Edge;
use liquid::{Look, Mould, Wall, REACH};
use smooth_compose::glass::fade;
use smooth_compose::{Align, Backdrop, Bitmap, Gfx, Glass, GlassStyle, Layer, Painter, Shape, TextStyle};
use smooth_shapes::color::{rgb, Color, Palette};
use smooth_shapes::{rect, Rect};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::System::Console::*;
use windows::Win32::UI::Shell::ABN_POSCHANGED;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{ContainerVisual, Visual};
use windows_numerics::{Vector2, Vector3};

use extra::Extra;
use float::{animate, Float, Kind};
use kit::Tone;
use win::{Pin, Stand, Tint, What, Widget};

const CLASS: PCWSTR = w!("NimbusRust");
// timers and messages
const T_REFRESH: usize = 1;
const T_SECOND: usize = 2;
const T_TUCK: usize = 3;
const T_GONE: usize = 4;
const T_EXPLORER: usize = 5;
const T_HOVER: usize = 6;
const T_LEFT: usize = 7;
const T_REBUILD: usize = 8;
const T_ISLE: usize = 9;
const T_NOTES: usize = 10;
const T_HOLD: usize = 11;
const WM_REBUILD: u32 = WM_APP + 1;
// the icons' zoom, as in src/renderer/widgets/apps.js
const MAX: f32 = 1.6;
const RANGE: f32 = 3.2;
const SPRING_W: f32 = 16.0;
const SPRING_Z: f32 = 0.75;
const FROST: Duration = Duration::from_millis(200);
const MARGIN: f32 = 8.0;
/// The dock at its largest size.
const TALLEST: f32 = 78.0;
/// How much higher something stands while it is moved.
const LIFT: f32 = 4.0;

/// A movement of styles.css: how long, and its curve (cubic-bezier).
type Move = (f32, [f32; 4]);
const SPRING_IN: Move = (0.45, [0.2, 1.18, 0.35, 1.0]);
const SLIDE_OUT: Move = (0.32, [0.45, 0.0, 0.8, 0.35]);
const EASE: Move = (0.2, [0.25, 0.1, 0.25, 1.0]);
const EASE_OUT: Move = (0.2, [0.0, 0.0, 0.58, 1.0]);
const EASE_IN: Move = (0.2, [0.42, 0.0, 1.0, 1.0]);
const SLOT_IN: Move = (0.45, [0.2, 0.8, 0.3, 1.0]);
const SLOT_OUT: Move = (0.32, [0.4, 0.0, 0.2, 1.0]);
const APP_OUT: Move = (0.2, STRONG);
/// --ease-out-strong
const STRONG: [f32; 4] = [0.23, 1.0, 0.32, 1.0];
/// How far a movement is after `t` seconds, 0 to 1.
fn along((time, [x1, y1, x2, y2]): Move, t: f32) -> f32 {
    let x = (t / time).clamp(0.0, 1.0);
    let at = |a: f32, b: f32, t: f32| 3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..18 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < x { lo = mid } else { hi = mid }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

/// Sizes of the dock in units (pixels at 100 %): the sums of styles.css and applySize() in dock.js.
struct Sizes {
    bar: f32,
    app: f32,
    gap: f32,
    radius: f32,
    clock_pad: f32,
    /// Of the widgets: how much wider or tighter their padding and gaps are, their icons, and whether they are small.
    pad: f32,
    gaps: f32,
    icon: f32,
    small: bool,
    /// How large panels are drawn (--cz).
    panel: f32,
    /// A length by its Small, Medium and Large value, for the Size slider's place between them.
    sz: Box<dyn Fn(f32, f32, f32) -> f32>,
}
impl Sizes {
    fn new(size: f32, spacing: f32) -> Sizes {
        let k = (size - 100.0) / 15.0;
        let (ks, kl) = ((-k).max(0.0), k.max(0.0));
        let sz = move |s: f32, m: f32, l: f32| (m + (s - m) * ks.min(1.0) + (l - m) * kl) * (1.0 - 0.17 * (ks - 1.0).max(0.0));
        let bar = (68.0 + 10.0 * k).round();
        let pad = sz(1.0, 1.0, 1.4) * spacing;
        Sizes { bar, app: bar - 20.0, gap: 4.0 * spacing, radius: sz(17.0, 20.0, 23.0), clock_pad: 14.0 * pad, pad, gaps: sz(0.75, 1.0, 1.25) * spacing, icon: sz(16.0, 18.0, 22.0), small: k <= -0.5, panel: 1.0 - 0.18 * ks.min(1.0) + 0.08 * kl, sz: Box::new(sz) }
    }
    /// With corners as round as this.
    fn round(self, radius: Option<f32>) -> Sizes {
        Sizes { radius: radius.map_or(self.radius, |r| r.min(self.bar / 2.0)), ..self }
    }
    /// Text, never below its smallest readable size.
    fn text(&self, s: f32, m: f32, l: f32) -> f32 {
        (self.sz)(s, m, l).max(s.min(10.0))
    }
    fn zoom(&self, s: f32, m: f32, l: f32) -> f32 {
        (self.sz)(s, m, l)
    }
}

struct App {
    /// What it is known by: its target, and with an icon for each window that window too.
    id: String,
    target: String,
    exe: String,
    name: String,
    start: bool,
    /// Its place among the pinned apps; and whether it stands with the open ones all the same.
    pin: Option<usize>,
    beside: bool,
    windows: Vec<isize>,
    icon: Option<Rc<Bitmap>>,
    layer: Layer,
    dot: Layer,
    /// 0 closed, 1 open, 2 in front.
    lit: u8,
    /// How far it is zoomed, how fast that changes, and where it is.
    s: f32,
    v: f32,
    x: f32,
    /// A new app pops in and its place opens; a closed one shrinks away. Place 0 to 1, size, how solid.
    born: Option<Instant>,
    dying: Option<Instant>,
    life: (f32, f32, f32),
    /// How far it is seen from its place, while it glides there.
    off: f32,
    /// How small it is while it is pressed; and since when it hops, for it was just started.
    push: f32,
    hop: Option<Instant>,
    mark: Mark,
}
/// What a program says about itself on its icon: something goes on (as tray.rs says) and how far of 100, and a small picture.
#[derive(Clone, Default, PartialEq)]
struct Mark {
    state: u32,
    part: u8,
    badge: Option<std::sync::Arc<recents::Pixels>>,
}
impl App {
    /// Start, pinned, open: a thin line stands between them.
    fn rank(&self) -> usize {
        if self.start { 0 } else if self.pin.is_some() && !self.beside { 1 } else { 2 }
    }
    fn grow(&mut self, now: Instant) {
        let since = |t: Instant| (now - t).as_secs_f32();
        self.life = (1.0, 1.0, 1.0);
        if let Some(t) = self.born.map(since) {
            let (time, curve) = SPRING_IN;
            let (a, b) = (along((time * 0.6, curve), t), along((time * 0.4, curve), t - time * 0.6));
            self.life = (along(SLOT_IN, t), if t < time * 0.6 { 0.6 + 0.46 * a } else { 1.06 - 0.06 * b }, a.min(1.0));
            if t >= time {
                (self.born, self.life) = (None, (1.0, 1.0, 1.0));
            }
        }
        if let Some(t) = self.dying.map(since) {
            let k = along(APP_OUT, t);
            self.life = (1.0 - along(SLOT_OUT, t), 1.0 - 0.4 * k, 1.0 - k);
        }
    }
    /// How high it is on its two hops.
    fn height(&self, now: Instant) -> Option<f32> {
        let t = (now - self.hop?).as_secs_f32();
        let arc = |t: f32, time: f32, high: f32| high * 4.0 * (t / time) * (1.0 - t / time);
        if t < 0.34 { Some(arc(t, 0.34, 12.0)) } else if t < 0.58 { Some(arc(t - 0.34, 0.24, 4.0)) } else { None }
    }
    fn gone(&self, now: Instant) -> bool {
        self.dying.is_some_and(|t| (now - t).as_secs_f32() >= SLOT_OUT.0)
    }
}

/// One piece of glass: the liquid picture, and the frosted look for when a window is behind it.
struct Pill {
    frost: Glass,
    liquid: Layer,
    frosted: Option<bool>,
    drawn: Option<(Rect, Look)>,
}

/// A widget on the dock. (The apps are one too: their icons are `Dock::apps`.)
struct Tile {
    w: Widget,
    /// Its piece of glass, how wide it is and where it begins, in units from the screen's corner.
    pill: usize,
    wide: f32,
    x: f32,
    /// How far it is seen from its place, while it glides there.
    off: f32,
    layer: Layer,
    /// The light behind it, and how lit it is: 0, 1 pointed at, 2 its panel is open.
    glow: Layer,
    lit: u8,
    face: Option<tiles::Face>,
    /// The red minus that takes it away, and whether that is seen: while Settings shows the widgets.
    minus: Layer,
    marked: bool,
}
/// Where its middle lies from the tile's corner.
const MINUS: (f32, f32) = (6.0, 9.0);
impl Tile {
    fn new(w: &Widget, pill: usize, gfx: &Rc<Gfx>, stage: &ContainerVisual) -> Result<Tile> {
        let (layer, glow, minus) = (gfx.layer()?, gfx.layer()?, gfx.layer()?);
        glow.visual.SetOpacity(0.0)?;
        minus.visual.SetOpacity(0.0)?;
        // (the light lies on the sky, and behind everything else)
        let (low, high) = if w.what == What::Weather { (&layer, &glow) } else { (&glow, &layer) };
        stage.Children()?.InsertAtTop(&low.visual)?;
        stage.Children()?.InsertAtTop(&high.visual)?;
        stage.Children()?.InsertAtTop(&minus.visual)?;
        Ok(Tile { w: w.clone(), pill, wide: 0.0, x: 0.0, off: 0.0, layer, glow, lit: 0, face: None, minus, marked: false })
    }
}
fn line_color(l: win::Line, black: bool) -> Color {
    let t = Tone::new(black);
    let c = l.color.map_or(t.sep, |c| c.unwrap_or(t.accent));
    c.alpha(c.a * l.seen)
}
/// What the pointer rests on.
#[derive(Clone, PartialEq)]
enum Over {
    /// An app with windows, for their previews.
    App(String),
    /// An app without windows, for its name.
    Name(String),
    /// A widget that has something to say.
    Tile(usize),
}

/// An icon of the tray that is held, and follows the pointer once it is moved.
struct Pull {
    item: tray::Item,
    from: POINT,
    /// It was taken from the dock, not from the panel.
    dock: bool,
    moved: bool,
    cursor: Option<HCURSOR>,
}
impl Drop for Pull {
    fn drop(&mut self) {
        if let Some(c) = self.cursor {
            unsafe {
                SetCursor(LoadCursorW(None, IDC_ARROW).ok());
                let _ = DestroyCursor(c);
            }
        }
    }
}

struct Dock {
    input: HWND,
    show: HWND,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    /// Everything that slides away together.
    stage: ContainerVisual,
    screen: RECT,
    scale: f32,
    /// Top of the pills, and of the showing window, in units from the screen's corner.
    y: f32,
    top: f32,
    set: win::Settings,
    z: Sizes,
    wall: Wall,
    mould: Mould,
    /// The desktop picture, while Settings changes the glass.
    desk: Option<Vec<u8>>,
    stamp: (Option<SystemTime>, String),
    config: Option<SystemTime>,
    black_ink: bool,
    style: GlassStyle,
    pills: Vec<Pill>,
    tiles: Vec<Tile>,
    /// What the widgets show; and when the sound was last changed here (what is read just after may still be older).
    now: sense::Now,
    loud: Option<Instant>,
    /// When the wheel last changed the keyboard's light.
    dimmed: Option<Instant>,
    own: tiles::Own,
    kept: looks::Kept,
    /// Which news of the calendar links is shown.
    meets: u32,
    /// The slider on a tile that is held: which tile, where it was taken, and whether it moved yet.
    slide: Option<(usize, i32, bool)>,
    /// What opens now was open before: it is just there.
    still: bool,
    apps: Vec<App>,
    lines: [Layer; 2],
    /// The app in front (never the dock itself, Start or Search).
    front: isize,
    /// Out of the way: hidden by itself, for Start, for a full-screen app; and whether it has slid away for one of them.
    tucked: bool,
    start_open: bool,
    away: bool,
    /// What floats above the dock: it stays while that is open. And what is just fading out.
    float: Option<Float>,
    leaving: Vec<(Instant, Float)>,
    /// What Start can open.
    shelf: Rc<RefCell<shelf::Shelf>>,
    over: Option<Over>,
    /// The widget the pointer is on.
    under: Option<usize>,
    /// The button or the tray's icon under the pointer, and its tile.
    key: Option<(usize, usize)>,
    /// The tray's icon that is held, and the one clicked last.
    pull: Option<Pull>,
    /// The widget or the app that is held, to stand somewhere else.
    carry: Option<carry::Carry>,
    /// Where the keyboard is on the dock, and who had it before.
    stop: Option<usize>,
    back: HWND,
    /// What goes on now (isle.rs), and cards for files that came (notes.rs).
    acts: isle::Acts,
    notes: notes::Notes,
    /// A widget on its way from Settings.
    fresh: Option<bring::Fresh>,
    /// The widget that lies over the others, until it is in its place.
    on_top: Option<usize>,
    clicked: Option<(Instant, tray::Item)>,
    /// The pointer over the apps, itself and smoothed; and how far the docks are pushed aside for the icon under it.
    mouse: Option<f32>,
    smooth: Option<f32>,
    shift: f32,
    moving: bool,
    wide: bool,
    last: Option<Instant>,
    hidden: bool,
    ticks: u32,
}

thread_local!(static DOCK: RefCell<Option<Dock>> = const { RefCell::new(None) });
/// Runs `f` on the dock; not while it is already busy (Windows can call back in the middle of a call).
fn dock<R>(f: impl FnOnce(&mut Dock) -> R) -> Option<R> {
    DOCK.with(|d| d.try_borrow_mut().ok().and_then(|mut d| d.as_mut().map(f)))
}
/// For pictures and timing: NIMBUS_TEST="clear hover=960" never frosts and holds a pointer at that place;
/// "black" is dark text, "nofocus" leaves the keyboard where it is.
fn test(what: &str) -> Option<f32> {
    let v = std::env::var("NIMBUS_TEST").ok()?;
    v.split(' ').find_map(|p| p.strip_prefix(what)).map(|n| n.trim_start_matches('=').parse().unwrap_or(1.0))
}
fn log(what: &str, r: Result<()>) {
    if let Err(e) = r {
        eprintln!("{what}: {e}");
    }
}

impl Pill {
    fn new(gfx: &Rc<Gfx>, style: &GlassStyle, size: (f32, f32), coat: Color, ink: bool, root: &ContainerVisual) -> Result<Pill> {
        let frost = Glass::new(gfx, size)?;
        // a coat of colour over the blur, and the lit rim
        let mut p = Palette::new(!ink, rgb(0x0a84ff), 0.74);
        p.tint = (coat, coat);
        p.rim = Color::WHITE.alpha(if ink { 1.0 } else { 0.5 });
        frost.style(style, &p)?;
        frost.show()?;
        fade(&frost.root, None, 0.0, Duration::ZERO, Duration::ZERO)?;
        let liquid = gfx.layer()?;
        liquid.visual.SetOpacity(0.0)?;
        // (under everything, also when it comes later)
        root.Children()?.InsertAtBottom(&liquid.visual)?;
        root.Children()?.InsertAtBottom(&frost.root)?;
        Ok(Pill { frost, liquid, frosted: None, drawn: None })
    }
    fn set_frosted(&mut self, on: bool) -> Result<()> {
        if self.frosted == Some(on) {
            return Ok(());
        }
        let time = if self.frosted.is_none() { Duration::ZERO } else { FROST };
        self.frosted = Some(on);
        fade(&self.frost.root, None, on as u8 as f32, time, Duration::ZERO)?;
        fade(&self.liquid.visual, None, !on as u8 as f32, time, Duration::ZERO)
    }
    /// Draws it at `r`, in units from the screen's corner; its window begins at `from`.
    fn draw(&mut self, r: Rect, from: (f32, f32), look: Look, k: f32, wall: &Wall, mould: &mut Mould) -> Result<()> {
        if self.drawn == Some((r, look)) {
            return Ok(());
        }
        let (w, h, px) = wall.draw(r, &look, k, mould);
        self.liquid.paint(w as f32, h as f32, 1.0, |p| p.raw(w, h, &px))?;
        self.liquid.visual.SetOffset(Vector3 { X: (r.x - from.0 - REACH) * k, Y: (r.y - from.1 - REACH) * k, Z: 0.0 })?;
        self.drawn = Some((r, look));
        self.shape(r, from, look.radius, k)
    }
    fn shape(&self, r: Rect, from: (f32, f32), radius: f32, k: f32) -> Result<()> {
        self.frost.move_to(Shape { rect: r.offset(-from.0, -from.1).scale(k), radius: radius * k }, None)
    }
}

/// The colour over the blur, as .dockbar.frost with its --glass-panel.
fn coat(black: bool) -> Color {
    kit::covered(if black { rgb(0xfafafc).alpha(0.72) } else { rgb(0x1e1e20).alpha(0.74) })
}

impl Dock {
    fn new(show: HWND, input: HWND) -> Result<Dock> {
        unsafe {
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let set = win::settings();
            let all = win::screens();
            let mon = all.get(set.display).or(all.first()).copied().unwrap_or(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY));
            GetMonitorInfoW(mon, &mut mi).ok()?;
            let (mut dx, mut dy) = (96, 96);
            GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy)?;
            let (scale, screen) = (dx as f32 / 96.0, mi.rcMonitor);
            win::STILL.store(set.still, std::sync::atomic::Ordering::Relaxed);
            let z = Sizes::new(set.size, set.spacing).round(set.radius);
            let (w, h) = (screen.right - screen.left, screen.bottom - screen.top);
            // (all sums are made as if it was at the bottom: edge.rs)
            let (edge, room) = (set.edge, (w as f32 / scale, h as f32 / scale));
            let (long, bottom) = edge.turn(room);
            let y = bottom - MARGIN - z.bar;
            let top = bottom - MARGIN - TALLEST - 70.0; // (the same for every size, so that can change while it runs)
            let place = edge.real(rect(0.0, top, long, bottom - top), room).scale(scale);
            let size = ((place.w - 0.01).ceil(), (place.h - 0.01).ceil());
            SetWindowPos(show, Some(HWND_TOPMOST), screen.left + place.x as i32, screen.top + place.y as i32, size.0 as i32, size.1 as i32, SWP_NOACTIVATE)?;

            brand::renew();
            let gfx = Gfx::new()?;
            let target = gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(show, true)?;
            let root = gfx.compositor.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            let stage = gfx.compositor.CreateContainerVisual()?;
            root.Children()?.InsertAtTop(&stage)?;

            // (looked at first: a picture that comes while this one is read is noticed; one still being written is read again)
            let stamp = if win::picture_busy() { Default::default() } else { win::desktop_stamp() };
            let picture = win::desktop(w, h);
            let look = Look::new(set.glass, z.radius, z.bar / 2.0, false);
            let wall = Wall::new(&picture, w, h, edge.band(y, y + z.bar, room, scale), scale, look.blur);
            let has = |what| set.widgets.iter().any(|w| w.what == what);
            // (twice as large as it is drawn, for a sharp picture)
            let small = has(What::Walls).then(|| win::smaller(&picture, w as usize, h as usize, (h as f32 / (tiles::wall(&z).1 * scale * 3.0)) as usize));
            let dye = match set.tint {
                Tint::Blue => None,
                Tint::Windows => win::accent(),
                Tint::Own(c) => Some(c),
                Tint::Wallpaper => looks::tint(&win::smaller(&picture, w as usize, h as usize, (h as usize / 60).max(1))),
            };
            kit::dress(dye, set.solid);
            drop(picture);
            let black_ink = set.ink.unwrap_or_else(|| test("black").is_some() || wall.wants_black(edge.real(rect(long * 0.3, y, long * 0.4, z.bar), room).scale(scale)));
            let line = line_color(set.line, black_ink);
            let style = GlassStyle::new(&gfx, Backdrop::Live, scale, 0.5)?;
            let pills = (0..styles::pills(&set.widgets)).map(|_| Pill::new(&gfx, &style, size, coat(black_ink), black_ink, &stage)).collect::<Result<Vec<_>>>()?;
            let mut row = Vec::new();
            for w in &set.widgets {
                row.push(Tile::new(w, w.zone as usize, &gfx, &stage)?);
            }
            let has_apps = has(What::Apps);
            let kept = remember(&set.widgets);
            tray::listen(input, true);
            let lines = [gfx.layer()?, gfx.layer()?];
            for l in &lines {
                stage.Children()?.InsertAtTop(&l.visual)?;
                let (w, h) = edge.turn((1.0, 36.0));
                l.paint(w, h, scale, |p| p.fill(p.area(), 0.0, line))?;
                l.visual.SetOpacity(0.0)?;
            }
            let mut d = Dock {
                input, show, gfx, _target: target, stage, screen, scale, y, top, set, z, wall, mould: Mould::default(), desk: None, stamp, config: win::config_stamp(), black_ink, style, pills, tiles: row, now: sense::now(), loud: None, dimmed: None, own: tiles::Own { line, apps: vec![], colors: small.as_deref().map_or([Color::BLACK; 3], looks::colors), wall: small }, kept, slide: None, still: false, float: None, leaving: Vec::new(), shelf: Rc::new(RefCell::new(shelf::Shelf::new(input))), over: None, under: None, key: None, pull: None, carry: None, fresh: None, stop: None, back: HWND::default(), acts: Default::default(), notes: Default::default(), meets: 0, on_top: None, clicked: None,
                apps: Vec::new(), lines, front: 0, tucked: false, start_open: false, away: false, mouse: None, smooth: None, shift: 0.0, moving: false, wide: false,
                last: None, hidden: false, ticks: 0,
            };
            d.ask_use();
            d.watch_live();
            d.ask_sky();
            d.ask_recents();
            d.ask_media();
            d.tell()?;
            if d.set.start && has_apps {
                d.add("", "", "Start", true)?;
            }
            d.set_pins()?;
            d.refresh()?;
            for a in &mut d.apps {
                a.born = None; // (they were there already)
                a.life = (1.0, 1.0, 1.0);
            }
            d.place()?;
            if d.set.hide_taskbar { bar::hide(screen) } else { bar::restore() }
            d.hold_room();
            d.shortcuts();
            SetTimer(Some(input), T_TUCK, 1500, None);
            if let Some(x) = test("hover") {
                d.point(Some((x, d.y + 20.0)));
            }
            d.gfx.trim();
            if !d.hidden {
                let _ = ShowWindow(show, SW_SHOWNOACTIVATE);
            }
            Ok(d)
        }
    }

    /// The keys that work everywhere: they open Start's search, or bring the keyboard to the dock.
    fn shortcuts(&self) {
        TAKEN.set((test("taken").is_some(), test("taken").is_some()));
        if test("nofocus").is_some() {
            return;
        }
        let search = match win::SEARCH_KEYS[self.set.search].0 { "ctrl-alt" => MOD_CONTROL | MOD_ALT, "alt" => MOD_ALT, "ctrl-shift" => MOD_CONTROL | MOD_SHIFT, _ => MOD_NOREPEAT };
        for (id, on, keys, key) in [(1, search != MOD_NOREPEAT, search, VK_SPACE), (2, self.set.keys, MOD_ALT | MOD_SHIFT, VK_D)] {
            unsafe {
                let _ = UnregisterHotKey(Some(self.input), id);
                if on {
                    let taken = RegisterHotKey(Some(self.input), id, keys | MOD_NOREPEAT, key.0 as u32).is_err();
                    TAKEN.set(if id == 1 { (taken, TAKEN.get().1) } else { (TAKEN.get().0, taken) });
                }
            }
        }
    }
    /// The places the keyboard goes to on the dock, from left to right: each app and each widget.
    fn stops(&self) -> Vec<f32> {
        let mut l: Vec<f32> = self.apps.iter().filter(|a| a.dying.is_none()).map(|a| a.x + a.s * self.z.app / 2.0).collect();
        l.extend(self.tiles.iter().filter(|t| t.wide > 0.0 && !t.w.what.icons() && t.w.what != What::Line).map(|t| t.x + t.wide / 2.0));
        l.sort_by(f32::total_cmp);
        l
    }
    /// The keyboard came to the dock: the first place answers as if the pointer was on it.
    fn keyboard(&mut self) {
        (self.tucked, self.stop) = (false, Some(0));
        log("keyboard", self.settle());
        unsafe {
            self.back = GetForegroundWindow();
            let _ = SetForegroundWindow(self.input);
        }
        self.stop_at(0);
    }
    fn stop_at(&mut self, by: i32) {
        let (all, y) = (self.stops(), self.y + self.z.bar / 2.0);
        if let Some(s) = self.stop.filter(|_| !all.is_empty()) {
            let s = (s as i32 + by).rem_euclid(all.len() as i32) as usize;
            self.stop = Some(s);
            self.point(Some((all[s], y)));
        }
    }
    /// A key while it is there; and where on the screen is pressed with it.
    fn typed(&mut self, key: VIRTUAL_KEY) -> Option<POINT> {
        let s = self.stop?;
        match key {
            VK_LEFT | VK_UP => self.stop_at(-1),
            VK_RIGHT | VK_DOWN => self.stop_at(1),
            VK_HOME => self.stop_at(-(s as i32)),
            VK_END => self.stop_at(-1 - s as i32),
            VK_TAB => self.stop_at(if unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0 { -1 } else { 1 }),
            VK_ESCAPE => self.key_gone(true),
            VK_RETURN | VK_SPACE | VK_APPS => {
                let x = *self.stops().get(s)?;
                self.key_gone(false);
                return Some(self.pixel((x, self.y + self.z.bar / 2.0)));
            }
            _ => {}
        }
        None
    }
    fn key_gone(&mut self, back: bool) {
        if self.stop.take().is_some() {
            self.point(None);
            unsafe {
                if back { let _ = SetForegroundWindow(self.back); }
                SetTimer(Some(self.input), T_TUCK, 700, None);
            }
        }
    }
    /// Keeps windows clear of the dock, or lets them.
    fn hold_room(&self) {
        let (e, s, deep) = (self.set.edge, self.screen, ((self.z.bar + 2.0 * MARGIN) * self.scale).round() as i32);
        let r = match e {
            Edge::Bottom => RECT { top: s.bottom - deep, ..s },
            Edge::Top => RECT { bottom: s.top + deep, ..s },
            Edge::Left => RECT { right: s.left + deep, ..s },
            Edge::Right => RECT { left: s.right - deep, ..s },
        };
        bar::reserve(self.input, (self.set.reserve && !self.set.auto_hide).then_some((e, r)));
    }
    /// Has read what the widgets show; Settings shows System in all its looks.
    fn ask_use(&self) {
        let has = |what| self.wanted(what).is_some();
        let setup = self.float.as_ref().and_then(|f| f.settings());
        let all = setup.is_some_and(|s| s.shows(What::System));
        // (the small ones, on the dock and in Settings)
        let mut small: Vec<Extra> = self.set.widgets.iter().chain(setup.into_iter().flat_map(|s| s.shown())).filter_map(|w| if let What::Extra(k) = w.what { Some(k) } else { None }).collect();
        // (System shows the operating mode in some of its looks)
        if all || self.set.widgets.iter().any(|w| looks::with_mode(w)) {
            small.push(Extra::Mode);
        }
        small.dedup();
        let load = small.iter().any(|k| k.is_load());
        sky::AIR.store(small.contains(&Extra::Air), std::sync::atomic::Ordering::Relaxed);
        let look = |look| all || self.set.widgets.iter().any(|w| w.what == What::System && w.look == look);
        self.watch_tray();
        sense::ask(sense::Ask::Use([has(What::System) || load, has(What::Battery) || self.set.island, has(What::Volume) || small.contains(&Extra::Output), has(What::Keys), look(1), look(3), small.contains(&Extra::Heat)]));
        hub::keep(small, self.input);
    }
    /// The first widget of this kind, on the dock or on one that Settings shows.
    fn wanted(&self, what: What) -> Option<&Widget> {
        self.set.widgets.iter().find(|w| w.what == what).or_else(|| self.float.as_ref()?.settings()?.any(what))
    }
    /// One more pill, seen once it has its place.
    fn new_pill(&self) -> Result<Pill> {
        let (w, h) = self.span();
        let (w, h) = self.set.edge.turn((w * self.scale, (h - self.top) * self.scale));
        Pill::new(&self.gfx, &self.style, (w.ceil(), h.ceil()), coat(self.black_ink), self.black_ink, &self.stage)
    }
    /// Each pill is frosted while a window is behind it.
    fn frost(&mut self, list: &[win::Win]) -> Result<()> {
        for (i, r) in self.boxes().into_iter().enumerate() {
            let on = self.behind(list, self.real(r));
            self.pills[i].set_frosted(on)?;
        }
        Ok(())
    }
    /// Takes other settings while it runs: only what is different is drawn anew. Whether that could be done; pins or a
    /// Start button need a new dock.
    fn change(&mut self, new: win::Settings) -> Result<bool> {
        let has = |s: &win::Settings, what| s.widgets.iter().any(|w| w.what == what);
        let dress = |s: &win::Settings| (s.ink, s.tint, s.solid, s.display, s.edge);
        if dress(&new) != dress(&self.set) || (new.start, &new.pins) != (self.set.start, &self.set.pins) || has(&new, What::Apps) != has(&self.set, What::Apps) {
            return Ok(false);
        }
        let old = std::mem::replace(&mut self.set, new);
        let mut was: Vec<(String, f32)> = vec![];
        let (size, walls) = ((old.size, old.spacing, old.radius) != (self.set.size, self.set.spacing, self.set.radius), has(&self.set, What::Walls) && self.own.wall.is_none());
        // (a pill that was emptied by dragging is still there)
        if old.widgets != self.set.widgets || self.pills.len() != styles::pills(&self.set.widgets) {
            was = self.tiles.iter().map(|t| t.w.uid.clone()).zip(self.layout().1).collect();
            let mut l = std::mem::take(&mut self.tiles);
            for w in &self.set.widgets {
                let pill = w.zone as usize;
                self.tiles.push(match l.iter().position(|t| t.w.uid == w.uid && t.w.what == w.what) {
                    Some(i) => Tile { w: w.clone(), pill, ..l.swap_remove(i) },
                    None => Tile::new(w, pill, &self.gfx, &self.stage)?,
                });
            }
            for t in l {
                self.stage.Children()?.Remove(&t.layer.visual)?;
                self.stage.Children()?.Remove(&t.glow.visual)?;
                self.stage.Children()?.Remove(&t.minus.visual)?;
            }
            let n = styles::pills(&self.set.widgets);
            while self.pills.len() < n {
                self.pills.push(self.new_pill()?);
            }
            for p in self.pills.drain(n..) {
                self.stage.Children()?.Remove(&p.liquid.visual)?;
                self.stage.Children()?.Remove(&p.frost.root)?;
            }
            // (what lay under the one that was held is seen again)
            if self.on_top.is_some() {
                self.tiles.iter().filter(|t| t.wide > 0.0).try_for_each(|t| t.layer.visual.SetOpacity(1.0))?;
            }
            // (they are counted otherwise now)
            (self.key, self.under, self.over, self.slide, self.pull, self.carry, self.on_top) = (None, None, None, None, None, None, None);
            self.kept = remember(&self.set.widgets);
            tray::listen(self.input, true);
            self.ask_use();
            self.ask_sky();
            self.ask_recents();
            self.ask_media();
        }
        if size || walls || old.glass != self.set.glass {
            let (w, h) = (self.screen.right - self.screen.left, self.screen.bottom - self.screen.top);
            self.z = Sizes::new(self.set.size, self.set.spacing).round(self.set.radius);
            let (e, room, low) = (self.set.edge, self.room(), self.span().1 - MARGIN);
            self.y = low - self.z.bar;
            let look = Look::new(self.set.glass, self.z.radius, self.z.bar / 2.0, false);
            // (room for the largest dock, so the slider for its size needs nothing new)
            let cut = !self.wall.holds(e.band(self.y, low, room, self.scale), self.scale, look.blur);
            if cut || walls {
                self.desk.get_or_insert_with(|| win::desktop(w, h));
            }
            let picture = self.desk.take().unwrap_or_default();
            if cut {
                self.wall.cut(&picture, h, e.band(low - TALLEST, low, room, self.scale), self.scale, look.blur);
            }
            if walls {
                let small = win::smaller(&picture, w as usize, h as usize, (h as f32 / (tiles::wall(&self.z).1 * self.scale * 3.0)) as usize);
                (self.own.colors, self.own.wall) = (looks::colors(&small), Some(small));
            }
            self.desk = Some(picture).filter(|p| !p.is_empty() && self.float.as_ref().is_some_and(|f| f.settings().is_some()));
            self.mould = Mould::default();
            self.pills.iter_mut().for_each(|p| p.drawn = None);
        }
        if size {
            self.tiles.iter_mut().for_each(|t| (t.face, t.wide) = (None, 0.0));
            (0..self.apps.len()).try_for_each(|i| self.paint_icon(i))?;
        }
        if old.line != self.set.line {
            let line = line_color(self.set.line, self.black_ink);
            self.own.line = line;
            let (w, h) = self.set.edge.turn((1.0, 36.0));
            for l in &self.lines {
                l.paint(w, h, self.scale, |p| p.fill(p.area(), 0.0, line))?;
            }
            self.tiles.iter_mut().filter(|t| t.w.what == What::Line).for_each(|t| t.face = None);
        }
        if old.start_white != self.set.start_white {
            self.apps.iter().position(|a| a.start).map_or(Ok(()), |i| self.paint_icon(i))?;
        }
        win::STILL.store(self.set.still, std::sync::atomic::Ordering::Relaxed);
        if (old.search, old.keys) != (self.set.search, self.set.keys) {
            self.shortcuts();
        }
        if (old.island, old.notes) != (self.set.island, self.set.notes) {
            self.ask_use();
            self.watch_live();
        }
        if old.hide_taskbar != self.set.hide_taskbar {
            if self.set.hide_taskbar { bar::hide(self.screen) } else { bar::restore() }
        }
        if old.auto_hide && !self.set.auto_hide {
            self.tucked = false;
            self.settle()?;
        }
        self.tell()?;
        if !was.is_empty() {
            // (each glides from where it stood)
            let new = self.layout().1;
            for (t, x) in self.tiles.iter_mut().zip(new) {
                t.off += was.iter().find(|w| w.0 == t.w.uid).map_or(0.0, |w| w.1 - x);
            }
            self.moving = true;
            self.frost(&win::windows())?;
        }
        self.mark()?;
        self.place()?;
        self.light()?;
        Ok(true)
    }

    /// Draws every widget that has something new to say.
    fn tell(&mut self) -> Result<()> {
        let (t, tone, bar) = (unsafe { GetLocalTime() }, Tone::new(self.black_ink), self.z.bar);
        let gfx = self.gfx.clone();
        let measure = |s: &str, size: f32, weight: u16| gfx.shared.measure(s, size, weight, None).0;
        let mut moved = false;
        let edge = self.set.edge;
        for (i, a) in self.tiles.iter_mut().enumerate() {
            let always = a.marked && a.w.what == What::Media && !a.w.num;
            let mut face = if edge.side() {
                let w = Widget { num: a.w.num || always, ..a.w.clone() };
                side::face(&w, &self.now, self.set.clock24, &t, &self.kept, &self.z, &measure)
            } else if always { tiles::face(&Widget { num: true, ..a.w.clone() }, &self.now, self.set.clock24, &t, &self.kept) } else { tiles::face(&a.w, &self.now, self.set.clock24, &t, &self.kept) };
            face.point(self.key.filter(|k| k.0 == i).map(|k| k.1));
            if a.w.what.icons() || a.face.as_ref() == Some(&face) {
                continue;
            }
            let wide = tiles::width(&face, &self.z, &measure);
            if wide > 0.0 {
                let (w, h) = edge.turn((wide, bar));
                a.layer.paint(w, h, self.scale, |p| tiles::paint(&face, &self.z, tone, &self.own, p))?;
            }
            if wide != a.wide {
                if wide == 0.0 || a.wide == 0.0 && a.face.is_some() {
                    fade(&a.layer.visual, None, if wide > 0.0 { 1.0 } else { 0.0 }, Duration::from_millis(200), Duration::ZERO)?;
                }
                // (its own corners: the dock's, less the gap round it)
                let (w, h) = edge.turn((wide.max(1.0), bar - 16.0));
                a.glow.paint(w, h, self.scale, |p| p.fill(p.area(), (self.z.radius - 8.0).max(6.0), Color::WHITE))?;
                (a.wide, moved) = (wide, true);
            }
            a.face = Some(face);
        }
        if moved && self.last.is_none() && !(self.has_apps() && self.apps.is_empty()) {
            self.place()?;
        }
        Ok(())
    }

    /// A new icon at the end of the row, its place still closed.
    fn add(&mut self, target: &str, exe: &str, name: &str, start: bool) -> Result<usize> {
        let size = (self.z.app * self.scale * MAX).ceil() as i32;
        let icon = if start { None } else { win::icon(target, size).or_else(|_| win::icon(exe, size)).ok() };
        let (layer, dot) = (self.gfx.layer()?, self.gfx.layer()?);
        let kids = self.stage.Children()?;
        kids.InsertAtTop(&dot.visual)?;
        kids.InsertAtTop(&layer.visual)?;
        self.apps.push(App {
            id: target.into(), target: target.into(), exe: exe.into(), name: name.into(), start, pin: None, beside: false, windows: vec![], icon, layer, dot, lit: 0, s: 1.0, v: 0.0, x: 0.0,
            born: Some(Instant::now()), dying: None, life: (0.0, 0.6, 0.0), off: 0.0, push: 1.0, hop: None, mark: Mark::default(),
        });
        self.moving = true;
        self.paint_icon(self.apps.len() - 1)?;
        Ok(self.apps.len() - 1)
    }

    /// Gives the pinned apps their places, from the settings.
    fn set_pins(&mut self) -> Result<()> {
        if !self.has_apps() {
            return Ok(());
        }
        let old: Vec<_> = self.apps.iter_mut().map(|a| a.pin.take()).collect();
        for (i, p) in self.set.pins.clone().iter().enumerate() {
            let at = match self.apps.iter().position(|a| !a.start && p.is(&a.target, &a.exe)) {
                Some(at) => at,
                None => self.add(&p.target, &p.exe, &p.name, false)?,
            };
            (self.apps[at].pin, self.apps[at].beside, self.apps[at].dying) = (Some(i), p.open, None);
        }
        for (a, old) in self.apps.iter_mut().zip(old) {
            if a.pin.is_none() && a.windows.is_empty() && !a.start {
                a.pin = old; // (it shrinks away where it stood)
                a.dying = a.dying.or(Some(Instant::now()));
                self.moving = true;
            }
        }
        self.sort();
        Ok(())
    }
    fn has_apps(&self) -> bool {
        self.tiles.iter().any(|t| t.w.what == What::Apps)
    }
    fn sort(&mut self) {
        // (the open ones stay as they are: in the order they were opened in or moved to)
        self.apps.sort_by_key(|a| (a.rank(), if a.rank() == 1 { a.pin } else { None }));
    }

    /// Open windows, what is in front, what is behind the glass.
    fn refresh(&mut self) -> Result<()> {
        let list = win::windows();
        let front = unsafe { GetForegroundWindow() };
        let shell = win::is_shell(front);
        if !win::ours(front) && !shell {
            self.front = front.0 as isize;
        }
        for a in &mut self.apps {
            a.windows.retain(|h| list.iter().any(|w| w.hwnd == *h));
        }
        let all = if self.has_apps() { &list[..] } else { &[] };
        for w in all.iter().rev() {
            let group = self.set.group;
            let own = self.apps.iter().position(|a| a.windows.contains(&w.hwnd));
            let i = match own.or_else(|| self.apps.iter().position(|a| !a.start && (group || a.windows.is_empty()) && (a.exe.eq_ignore_ascii_case(&w.exe) || a.target.eq_ignore_ascii_case(&w.target)))) {
                Some(i) => i,
                None => {
                    let i = self.add(&w.target, &w.exe, &win::name(&w.target), false)?;
                    if !group {
                        self.apps[i].id = format!("{}|{}", w.target, w.hwnd);
                    }
                    i
                }
            };
            self.apps[i].dying = None;
            if !self.apps[i].windows.contains(&w.hwnd) {
                self.apps[i].windows.push(w.hwnd);
            }
        }
        let accent = Tone::new(self.black_ink).live;
        for a in &mut self.apps {
            if a.windows.is_empty() && a.pin.is_none() && !a.start && a.dying.is_none() {
                a.dying = Some(Instant::now());
                self.moving = true;
            }
            let lit = if a.windows.is_empty() { 0 } else if a.windows.contains(&self.front) { 2 } else { 1 };
            if a.lit != lit {
                if lit > 0 {
                    let (w, h) = self.set.edge.turn((10.0, 4.0));
                    a.dot.paint(w, h, self.scale, |p| if lit == 2 { p.fill(p.area(), 2.0, accent) } else { p.fill(p.area().center(4.0, 4.0), 2.0, accent.alpha(0.72)) })?;
                }
                if (a.lit == 0) != (lit == 0) {
                    fade(&a.dot.visual, Some((a.lit > 0) as u8 as f32), (lit > 0) as u8 as f32, Duration::from_millis(320), Duration::ZERO)?;
                }
                a.lit = lit;
            }
        }
        self.sort();

        self.hidden = win::fullscreen(self.screen);
        self.start(shell)?;
        if !self.moving {
            self.place()?;
        }
        self.frost(&list)?;
        self.refresh_float(&list)
    }
    /// Whether a window is behind this place.
    fn behind(&self, list: &[win::Win], r: Rect) -> bool {
        let (l, t) = (self.screen.left as f32 + r.x * self.scale, self.screen.top as f32 + r.y * self.scale);
        let (rr, b) = (l + r.w * self.scale, t + r.h * self.scale);
        test("clear").is_none() && list.iter().filter_map(|w| win::seen(w.hwnd)).any(|w| (w.left as f32) < rr - 2.0 && w.right as f32 > l + 2.0 && (w.top as f32) < b - 2.0 && w.bottom as f32 > t + 2.0)
    }

    /// Start or Search opened or closed: the dock makes room for them.
    fn start(&mut self, open: bool) -> Result<()> {
        self.start_open = open;
        self.settle()
    }

    /// Slides the dock away or back, as things are now.
    fn settle(&mut self) -> Result<()> {
        let away = self.tucked || self.start_open || self.hidden;
        if away != self.away {
            self.away = away;
            sense::ask(sense::Ask::Away(away));
            hub::away(away);
            let rest = if self.set.auto_hide { (SPRING_IN, EASE_OUT) } else { (EASE, EASE) };
            let (slide, dim) = if self.hidden || (self.tucked && !self.start_open) { (SLIDE_OUT, EASE_IN) } else { rest };
            let down = if away { (self.z.bar + MARGIN + 6.0) * self.scale } else { 0.0 };
            let (what, way) = self.set.edge.out();
            animate(&self.stage, what, None, down * way, slide)?;
            animate(&self.stage, h!("Opacity"), None, !away as u8 as f32, dim)?;
            if away {
                self.close_float(false)?;
            }
            unsafe {
                if away {
                    (self.mouse, self.moving) = (None, true);
                    SetTimer(Some(self.input), T_GONE, 480, None);
                } else {
                    let _ = KillTimer(Some(self.input), T_GONE);
                    let _ = ShowWindow(self.show, SW_SHOWNOACTIVATE);
                    self.tell()?;
                    SetTimer(Some(self.input), T_TUCK, 700, None);
                }
            }
            self.nudge_island();
        }
        self.catch()
    }
    /// The dock hides by itself when nothing holds it.
    fn tuck(&mut self) -> Result<()> {
        if !self.set.auto_hide || self.tucked || test("hover").is_some() {
            return Ok(());
        }
        let mut p = POINT::default();
        let mut r = RECT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = GetWindowRect(self.input, &mut r);
        }
        if self.float.is_some() || self.carry.is_some() || (!self.away && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom) {
            unsafe { SetTimer(Some(self.input), T_TUCK, 700, None); }
            return Ok(());
        }
        self.tucked = true;
        self.settle()
    }

    /// Puts the window that takes the clicks where they count: the docks, and room for them to grow while the pointer
    /// is there; hidden by itself, only a thin strip along the screen's edge.
    fn catch(&self) -> Result<()> {
        let k = self.scale;
        if self.start_open || self.hidden {
            unsafe { let _ = ShowWindow(self.input, SW_HIDE); }
            return Ok(());
        }
        let (long, low) = self.span();
        let r = if self.tucked {
            let h = (3.0 * k).round() / k;
            rect(0.0, low - h, long, h)
        } else {
            let b = self.boxes();
            let grow = if self.wide { 160.0 } else { 0.0 };
            let (l, r) = (b[0].x - grow, b[b.len() - 1].right() + grow);
            // (whole pixels, or it would lie one beside the glass)
            let t = (self.y * k).floor() / k;
            // (with auto-hide, resting on the edge below the dock keeps it up)
            rect(l, t, r - l, if self.set.auto_hide { low - t } else { self.z.bar })
        };
        let r = self.real(r).scale(k);
        let (l, t) = (self.screen.left + r.x.round() as i32, self.screen.top + r.y.round() as i32);
        // (what floats stays above it: a menu reaches over the dock)
        let above = self.float.as_ref().map_or(HWND_TOPMOST, |f| f.show());
        unsafe { SetWindowPos(self.input, Some(above), l, t, r.w.round() as i32, r.h.round() as i32, SWP_NOACTIVATE | SWP_SHOWWINDOW) }
    }

    fn paint_icon(&self, i: usize) -> Result<()> {
        let (a, app, k) = (&self.apps[i], self.z.app, self.scale);
        let name = a.name.chars().next().unwrap_or('?').to_uppercase().to_string();
        let fg = Tone::new(self.black_ink).fg;
        a.layer.paint(app, app, k * MAX, |p: &mut Painter| {
            let r = rect(0.0, 0.0, app, app).center(app * 0.76, app * 0.76);
            match &a.icon {
                None if a.start && !self.set.start_white => {
                    // Windows' own logo: four panes, lighter towards the top
                    let (side, light, mid, deep) = (11.4, rgb(0x5fd0fb), rgb(0x2aa5ec), rgb(0x0078d4));
                    for (x, y, top, low) in [(-12.0, -12.0, light, mid), (0.6, -12.0, light, mid), (-12.0, 0.6, mid, deep), (0.6, 0.6, mid, deep)] {
                        p.fill_gradient(rect(app / 2.0 + x, app / 2.0 + y, side, side), 1.0, &[(0.0, top), (1.0, low)], false);
                    }
                }
                None if a.start => {
                    // the "layout-grid" icon, 22 units wide on its 24 grid
                    let u = 22.0 / 24.0;
                    for (x, y) in [(3.0, 3.0), (14.0, 3.0), (14.0, 14.0), (3.0, 14.0)] {
                        p.stroke(rect(app / 2.0 + (x - 12.0) * u, app / 2.0 + (y - 12.0) * u, 7.0 * u, 7.0 * u), u, 1.8 * u, fg);
                    }
                }
                Some(b) => p.image_fit(b, r, 1.0),
                None => {
                    p.fill(r, 8.0, fg.alpha(0.16));
                    p.text(&name, r, TextStyle { size: 13.5, weight: 700, align: Align::Center, color: fg, wrap: false });
                }
            }
            if a.mark.state > 0 {
                let b = rect(r.x + 1.0, r.bottom() - 5.0, r.w - 2.0, 4.5);
                let ink = match a.mark.state { s if s & 4 != 0 => rgb(0xff453a), s if s & 8 != 0 => rgb(0xffd60a), _ => rgb(0x0a84ff) };
                p.fill(b.inset(-1.0, -1.0), 3.2, Color::BLACK.alpha(0.55));
                p.fill(b, 2.2, Color::WHITE.alpha(0.3));
                // (busy: nobody knows how far)
                let (from, wide) = if a.mark.state & 1 != 0 { (b.w * 0.25, b.w * 0.5) } else { (0.0, (b.w * a.mark.part as f32 / 100.0).max(b.h)) };
                p.fill(rect(b.x + from, b.y, wide, b.h), 2.2, ink);
            }
            if let Some(m) = &a.mark.badge {
                let b = rect(r.right() - 13.0, r.y - 3.0, 17.0, 17.0);
                p.image_fit(&Bitmap::new(m.0, m.1, m.2.clone()), b, 1.0);
            }
        })?;
        a.layer.stretch()?;
        a.layer.visual.SetSize(Vector2 { X: app * k, Y: app * k })?;
        a.layer.visual.SetCenterPoint(Vector3 { X: app * k / 2.0, Y: app * k / 2.0, Z: 0.0 })
    }

    /// Where each app and line stands, from the pill's left edge, and how wide the pill is.
    /// The tile of the pinned apps, or of the open ones.
    fn group(&self, open: usize) -> Option<usize> {
        self.tiles.iter().position(|t| t.w.what == [What::Apps, What::Open][open])
    }
    /// Where the icons stand in their group and where the lines are, and how wide each group is.
    fn flow(&self) -> (Vec<f32>, [Option<f32>; 2], [f32; 2]) {
        let (app, gap) = (self.z.app, self.z.gap);
        let (mut x, mut lines, mut last) = ([10.0; 2], [None; 2], None);
        // (a line stands between the groups while they are neighbours)
        let near = |a: Option<usize>, b: Option<usize>| a.zip(b).is_some_and(|(a, b)| a < b && self.tiles[a].pill == self.tiles[b].pill && self.tiles[a + 1..b].iter().all(|t| t.wide == 0.0));
        let (pinned, open) = (self.group(0), self.group(1));
        let both = self.apps.first().is_some_and(|a| a.rank() < 2) && self.apps.last().is_some_and(|a| a.rank() == 2);
        if both && near(pinned, open) {
            (lines[1], x[1]) = (Some(16.0), 23.0 + gap);
        }
        let at = self.apps.iter().map(|a| {
            let x = &mut x[a.rank() / 2];
            if last == Some(0) && a.rank() == 1 {
                lines[0] = Some(*x + 6.0);
                *x += 13.0 + gap;
            }
            last = Some(a.rank());
            let slot = a.life.0;
            let here = *x - (1.0 - slot) * gap / 2.0;
            *x += (a.s * app + gap) * slot;
            here
        }).collect();
        if both && near(open, pinned) {
            lines[1] = Some(x[1] + 6.0);
            x[1] += 13.0 + gap;
        }
        // (a group without icons isn't there)
        let wide = [0, 1].map(|n| if self.apps.iter().any(|a| a.rank() / 2 == n) { x[n] - gap - 6.0 } else { 0.0 });
        (at, lines, wide)
    }
    /// The glass and where each widget on it begins, as things are now, in units from the screen's corner.
    fn layout(&self) -> (Vec<Rect>, Vec<f32>) {
        let (gap, mut wide) = (self.z.gap, vec![16.0 - self.z.gap; self.pills.len()]);
        let groups = self.flow().2;
        // (what isn't there now has no gap either)
        let of = |t: &Tile| match match t.w.what { What::Apps => groups[0], What::Open => groups[1], _ => t.wide } { w if w > 0.0 => w + gap, _ => 0.0 };
        self.tiles.iter().for_each(|t| wide[t.pill] += of(t));
        // (nor has a pill where nothing is seen now, unless there is no other)
        let mut here: Vec<bool> = (0..wide.len()).map(|p| self.tiles.iter().any(|t| t.pill == p && of(t) > 0.0)).collect();
        if !here.contains(&true) {
            here[0] = true;
        }
        let n = here.iter().filter(|h| **h).count() as f32;
        let sum = wide.iter().zip(&here).filter(|w| *w.1).map(|w| *w.0).sum::<f32>();
        let (screen, stand) = (self.span().0, self.set.stand);
        let room = screen - 2.0 * MARGIN - sum;
        // (from edge to edge: the pills apart, or as wide as that)
        let apart = if stand == Stand::Edges && n > 1.0 { (room / (n - 1.0)).max(12.0) } else { 12.0 };
        let more = if stand == Stand::Full { ((room - 12.0 * (n - 1.0)) / n).max(0.0) } else { 0.0 };
        let all = sum + apart * (n - 1.0) + more * n;
        let mut x = match stand { Stand::Left => MARGIN, Stand::Right => screen - MARGIN - all, _ => (screen - all) / 2.0 } + self.shift;
        let boxes: Vec<Rect> = wide.iter().zip(here).map(|(w, here)| {
            let r = rect(x, self.y, w + more, self.z.bar);
            if !here {
                return r.offset(0.0, 500.0); // (below the screen)
            }
            x += w + more + apart;
            r
        }).collect();
        let mut next: Vec<f32> = boxes.iter().map(|b| b.x + 8.0 + more / 2.0).collect();
        let at = self.tiles.iter().map(|t| {
            let x = next[t.pill];
            next[t.pill] += of(t);
            x + t.off
        }).collect();
        (boxes, at)
    }
    fn boxes(&self) -> Vec<Rect> {
        self.layout().0
    }
    /// Where the groups of apps begin, as `flow` counts.
    fn rows(&self) -> [f32; 2] {
        let at = self.layout().1;
        [0, 1].map(|n| self.group(n).map_or(0.0, |i| at[i] - 8.0))
    }
    /// Where every icon belongs, in units from the screen's corner.
    fn spots(&self) -> Vec<f32> {
        let rows = self.rows();
        self.apps.iter().zip(self.flow().0).map(|(a, x)| rows[a.rank() / 2] + x).collect()
    }
    /// The widget at this place.
    fn tile_at(&self, (x, y): (f32, f32)) -> Option<usize> {
        // (the apps reach to the end of the glass, or halfway to what stands beside them)
        let b = self.boxes();
        self.tiles.iter().position(|t| t.wide > 0.0 && y >= self.y && y < self.y + self.z.bar && x >= t.x - self.z.gap / 2.0 && x < t.x + t.wide + self.z.gap / 2.0)
            .or_else(|| b.iter().position(|b| b.contains(x, y)).and_then(|p| {
                let far = |t: &Tile| (t.x - x).max(x - t.x - t.wide);
                self.tiles.iter().enumerate().filter(|t| t.1.pill == p && t.1.wide > 0.0 && t.1.w.what.icons()).min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|t| t.0)
            }))
    }

    /// Whether the widgets are being changed: Settings shows them.
    fn edits(&self) -> bool {
        self.float.as_ref().and_then(|f| f.settings()).is_some_and(|s| s.edits())
    }
    fn minus_at(&self, (x, y): (f32, f32)) -> Option<usize> {
        self.tiles.iter().position(|t| t.marked && t.wide > 0.0 && (x - t.x - MINUS.0.min(t.wide / 2.0)).abs() <= 11.0 && (y - self.y - MINUS.1).abs() <= 11.0)
    }
    /// Every widget gets its minus, or loses it.
    fn mark(&mut self) -> Result<()> {
        let (on, k, kids) = (self.edits(), self.scale, self.stage.Children()?);
        for t in &mut self.tiles {
            if on {
                // (over the icons of the apps too)
                kids.Remove(&t.minus.visual)?;
                kids.InsertAtTop(&t.minus.visual)?;
            }
            let on = on && t.w.what != What::Open; // (it goes with the pinned ones)
            if t.marked == on {
                continue;
            }
            if on {
                t.minus.paint(20.0, 20.0, k, |p| {
                    p.circle(10.0, 10.5, 9.6, Color::BLACK.alpha(0.22));
                    p.circle(10.0, 10.0, 8.6, rgb(0xff3b30));
                    p.fill(rect(5.8, 9.0, 8.4, 2.0), 1.0, Color::WHITE);
                })?;
            }
            t.marked = on;
            fade(&t.minus.visual, None, if on { 1.0 } else { 0.0 }, Duration::from_millis(160), Duration::ZERO)?;
        }
        // (Now playing is there too while nothing plays)
        self.tell()
    }
    /// A press on the dock while the widgets are being changed: on its minus one goes, else its settings open.
    fn edited(&mut self, at: (f32, f32)) {
        if let Some(i) = self.minus_at(at) {
            if let Err(e) = win::remove_widget(&self.tiles[i].w.uid) {
                eprintln!("remove: {e}");
            }
            self.adopt();
        } else if let Some(w) = self.tile_at(at).map(|i| if self.tiles[i].w.what == What::Open { self.group(0).unwrap_or(i) } else { i }).map(|i| self.tiles[i].w.clone()) {
            if let Some(s) = self.float.as_mut().and_then(|f| f.set_up()) {
                s.show(&w);
            }
            log("settings", self.settle_setup(setup::Do::Again).map(|_| ()));
        }
    }
    /// Puts everything where the icons' sizes say, and draws the glass there.
    fn place(&mut self) -> Result<()> {
        self.follow();
        let (k, app, bar) = (self.scale, self.z.app, self.z.bar);
        // (what is held stands a little higher)
        let up = |on: bool| if on { LIFT } else { 0.0 };
        let groups = [self.group(0), self.group(1)];
        let (tile, held) = (self.held_tile(), self.held_app());
        let (b, begin) = self.layout();
        let (at, lines, wide) = self.flow();
        let (rows, now) = (self.rows(), Instant::now());
        // (what lies under it is faint, so two texts never mix)
        let top = self.on_top.map(|i| (begin[i], self.tiles[i].wide));
        let seen = |x: f32, w: f32| top.map_or(1.0, |(l, wide)| 1.0 - 0.85 * (((x + w).min(l + wide) - x.max(l)) / w.min(wide).max(1.0) * 2.0).clamp(0.0, 1.0));
        let (oy, edge, room, corner) = (self.y, self.set.edge, self.room(), self.corner());
        // (where on the window something of the sums is)
        let put = |x: f32, y: f32, w: f32, h: f32| { let r = edge.real(rect(x, y, w, h), room); ((r.x - corner.0) * k, (r.y - corner.1) * k) };
        let whole = |(x, y): (f32, f32)| Vector3 { X: x.round(), Y: y.round(), Z: 0.0 };
        for (i, (a, x)) in self.apps.iter_mut().zip(at).enumerate() {
            let (slot, pop, solid) = a.life;
            a.x = rows[a.rank() / 2] + x + a.off;
            let (w, size) = (app * a.s * slot, a.s * pop * a.push);
            let up = oy + (bar - app) / 2.0 + (1.0 - a.s) * app * 0.42 - up(held == Some(i)) - a.height(now).unwrap_or(0.0);
            let v: Visual = a.layer.visual.cast()?;
            let (x, y) = put(a.x + (w - app) / 2.0, up, app, app);
            v.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            v.SetScale(Vector3 { X: size, Y: size, Z: 1.0 })?;
            v.SetOpacity(if self.on_top.is_some() && self.on_top == groups[a.rank() / 2] { solid } else { solid * seen(a.x, w) })?;
            a.dot.visual.SetOffset(whole(put(a.x + w / 2.0 - 5.0, oy + (bar + app) / 2.0 - 1.0, 10.0, 4.0)))?;
        }
        for ((l, x), row) in self.lines.iter().zip(lines).zip(rows) {
            l.visual.SetOpacity(x.is_some() as u8 as f32)?;
            if let Some(x) = x {
                l.visual.SetOffset(whole(put(row + x, oy + (bar - 36.0) / 2.0, 1.0, 36.0)))?;
            }
        }
        for (i, (t, x)) in self.tiles.iter_mut().zip(begin).enumerate() {
            t.x = x;
            let oy = oy - up(tile == Some(i));
            if top.is_some() && self.on_top != Some(i) && t.wide > 0.0 && !t.w.what.icons() {
                t.layer.visual.SetOpacity(seen(x, t.wide))?;
            }
            t.minus.visual.SetOffset(whole(put(x + MINUS.0.min(t.wide / 2.0) - 10.0, oy + MINUS.1 - 10.0, 20.0, 20.0)))?;
            if t.w.what.icons() {
                t.wide = wide[(t.w.what == What::Open) as usize];
            } else {
                t.layer.visual.SetOffset(whole(put(x, oy, t.wide, bar)))?;
                t.glow.visual.SetOffset(whole(put(x, oy + 8.0, t.wide, bar - 16.0)))?;
            }
        }
        if tile.is_none() && self.tiles.iter().all(|t| t.off == 0.0) {
            self.on_top = None;
        }
        for (p, r) in self.pills.iter_mut().zip(b) {
            // whole pixels, so the edge never shimmers
            let r = rect((r.x * k).round() / k, r.y, (r.w * k).round() / k, r.h);
            let look = Look::new(self.set.glass, self.z.radius, r.h / 2.0, self.black_ink);
            p.draw(edge.real(r, room), corner, look, k, &self.wall, &mut self.mould)?;
        }
        self.catch()
    }

    /// One frame of the zoom: the sums of step() in apps.js.
    fn step(&mut self) -> Result<()> {
        let now = Instant::now();
        let dt = self.last.map_or(1.0 / 60.0, |t| (now - t).as_secs_f32().clamp(0.001, 0.05));
        self.last = Some(now);
        let on = self.mouse.filter(|_| self.set.magnify && !self.edits());
        let mut moving = false;
        self.smooth = on.map(|to| {
            let s = self.smooth.map_or(to, |s| s + (to - s) * (1.0 - 0.7f32.powf(dt * 60.0)));
            if (to - s).abs() > 0.15 { moving = true; s } else { to }
        });
        let app = self.z.app;
        // which icon is under the pointer, and where on it, before the sizes change
        let hold = self.smooth.and_then(|m| self.apps.iter().position(|a| m >= a.x && m <= a.x + app * a.s).map(|i| (i, (m - self.apps[i].x) / (app * self.apps[i].s), m)));
        let pressed = self.carry.as_ref().and_then(|c| c.icon());
        for a in &mut self.apps {
            a.grow(now);
            let push = if pressed == Some(&a.id) { 0.9 } else { 1.0 };
            a.push += (push - a.push) * (1.0 - 0.6f32.powf(dt * 60.0));
            if (push - a.push).abs() < 0.004 { a.push = push }
            a.hop = a.hop.filter(|_| a.height(now).is_some());
            moving |= a.born.is_some() || a.dying.is_some() || a.push != push || a.hop.is_some();
            let far = self.smooth.map(|m| (m - (a.x + app * a.s / 2.0)).abs() / app).filter(|d| *d < RANGE);
            let to = far.map_or(1.0, |d| 1.0 + (MAX - 1.0) * ((std::f32::consts::PI * d / RANGE).cos() + 1.0) / 2.0);
            let n = (dt * 240.0).ceil().max(1.0);
            for _ in 0..n as u32 {
                a.v += (SPRING_W * SPRING_W * (to - a.s) - 2.0 * SPRING_Z * SPRING_W * a.v) * dt / n;
                a.s += a.v * dt / n;
            }
            if (to - a.s).abs() < 0.002 && a.v.abs() < 0.02 {
                (a.s, a.v) = (to, 0.0);
            } else {
                a.s = a.s.max(0.9);
                moving = true;
            }
        }
        for a in self.apps.extract_if(.., |a| a.gone(now)) {
            self.stage.Children()?.Remove(&a.layer.visual)?;
            self.stage.Children()?.Remove(&a.dot.visual)?;
        }
        if let Some((i, at, m)) = hold.filter(|h| h.0 < self.apps.len()) {
            // the docks grow from their middle; push them so the icon under the pointer stays there
            let x = self.spots()[i] + self.apps[i].off;
            self.shift += m - (x + at * app * self.apps[i].s);
        } else if self.smooth.is_none() {
            self.shift *= 0.8f32.powf(dt * 60.0);
            if self.shift.abs() < 0.2 { self.shift = 0.0 } else { moving = true }
        }
        self.moving = moving | self.glide_home(dt);
        if !self.moving {
            self.last = None;
            self.wide = self.mouse.is_some();
        }
        self.place()
    }

    /// A place of the screen, in units from its corner.
    /// The button or the tray's icon at this place, and its tile: `None` as the button can't be pressed now.
    fn key_at(&self, (x, y): (f32, f32)) -> Option<(usize, Option<usize>)> {
        if self.edits() {
            return None;
        }
        let i = self.tile_at((x, y))?;
        let t = &self.tiles[i];
        t.face.as_ref()?.key(&self.z, t.wide, self.within(i, (x, y))).map(|k| (i, k))
    }
    /// This place on the widget itself, from its own upper left. (At the top edge the sums count from below.)
    fn within(&self, i: usize, (x, y): (f32, f32)) -> (f32, f32) {
        (x - self.tiles[i].x, if self.set.edge == Edge::Top { self.y + self.z.bar - y } else { y - self.y })
    }
    /// The tray's icon at this place of the dock, and where that is on the screen.
    fn icon_at(&self, at: (f32, f32)) -> Option<(tray::Item, RECT)> {
        let (i, key) = self.key_at(at)?;
        let (t, key) = (&self.tiles[i], key?);
        let Some(tiles::Face::Tray(s)) = &t.face else { return None };
        Some((s.icons.get(key)?.clone(), tray::on_screen(s.place(key, &self.z), (t.x, self.real(rect(t.x, self.y, t.wide, self.z.bar)).y), 1.0, self.scale, self.screen)))
    }
    /// The slider of a tile that is at this place.
    fn slider_at(&self, at: (f32, f32)) -> Option<usize> {
        let i = self.tile_at(at).filter(|_| !self.edits() && !self.set.edge.side())?;
        let Some(tiles::Face::New(n, ..)) = &self.tiles[i].face else { return None };
        let (x, y) = self.within(i, at);
        n.slider(&self.z).filter(|r| r.contains(x, y)).map(|_| i)
    }
    /// A held slider follows the pointer once it is more than a click (that opens the panel).
    fn slid_to(&mut self, p: POINT) -> bool {
        let Some((i, from, moved)) = self.slide else { return false };
        if !moved && (p.x - from).abs() < 3 {
            return false;
        }
        self.slide = Some((i, from, true));
        let x = self.units(p).0 - self.tiles[i].x;
        if let Some(tiles::Face::New(n, ..)) = &self.tiles[i].face {
            if let Some(r) = n.slider(&self.z) {
                let to = ((x - r.x) / r.w * 100.0).round();
                log("slider", if self.tiles[i].w.what == What::Extra(Extra::Bright) { self.small(Extra::Bright, to) } else { self.sound(Some(to)) });
            }
        }
        true
    }
    /// A held icon follows the pointer once it is more than a click.
    fn pulled(&mut self, p: POINT) -> bool {
        let Some(l) = &mut self.pull else { return false };
        unsafe {
            if !l.moved && ((p.x - l.from.x).abs() > GetSystemMetrics(SM_CXDRAG) || (p.y - l.from.y).abs() > GetSystemMetrics(SM_CYDRAG)) {
                (l.moved, l.cursor) = (true, l.item.cursor());
            }
            if l.moved {
                SetCursor(l.cursor.or(LoadCursorW(None, IDC_HAND).ok()));
            }
        }
        l.moved
    }
    /// A held icon is let go: on the dock it stays there, on the arrow or over the panel it goes in. Whether it was moved at all.
    fn let_go(&mut self, p: POINT) -> bool {
        let Some(l) = self.pull.take().filter(|l| l.moved) else { return false };
        let at = self.units(p);
        let on = self.tile_at(at).filter(|i| self.tiles[*i].w.what == What::Tray);
        let over = self.float.as_ref().and_then(|f| f.over_icons(self.spot(p)));
        let Some(i) = on.or(over) else { return true };
        let (Some(all), app) = (tray::now(), l.item.app()) else { return true };
        let before = match &self.tiles[i].face {
            Some(tiles::Face::Tray(s)) if on.is_some() => {
                let x = at.0 - self.tiles[i].x;
                let end = s.icons.len().checked_sub(1).map_or(0.0, |n| s.place(n, &self.z).right());
                if l.dock && x > end { None } else { Some(s.before(&self.z, x)) }
            }
            _ => None,
        };
        let sort = &mut self.set.widgets[i].tray;
        match before {
            Some(b) => sort.put(app, b, &all),
            None => sort.tuck(app, &all),
        }
        self.sorted(i).unwrap_or_else(|e| eprintln!("tray: {e}"));
        true
    }
    /// The tray's icons stand somewhere else: that is saved and shown.
    fn sorted(&mut self, i: usize) -> std::io::Result<()> {
        let w = &self.set.widgets[i];
        let saved = w.tray.keep(w);
        self.tiles[i].w.tray = w.tray.clone();
        self.config = win::config_stamp();
        self.watch_tray();
        self.trayed()?;
        saved
    }
    fn watch_tray(&self) {
        // (Settings shows all its looks)
        let all = self.float.as_ref().and_then(|f| f.settings()).is_some_and(|s| s.shows(What::Tray));
        tray::watch(all || self.tiles.iter().any(|t| t.w.what == What::Tray && (t.w.look > 0 || t.w.tray.room() > 0)));
    }
    /// What the label of this widget says; at the side it says what isn't written there.
    fn tip_of(&self, i: usize) -> Option<String> {
        let w = &self.tiles[i].w;
        if self.set.edge.side() { tiles::tip(&side::plain(w), &self.now) } else { tiles::tip(w, &self.now) }
    }
    /// The pointer, in units from the screen's corner; `None` when it left.
    fn point(&mut self, at: Option<(f32, f32)>) {
        let on = at.and_then(|p| self.tile_at(p));
        let to = at.filter(|_| on.is_some_and(|i| self.tiles[i].w.what.icons())).map(|p| p.0);
        let over = match to {
            Some(x) => self.app_at(x).map(|a| if self.set.previews && !a.windows.is_empty() { Over::App(a.id.clone()) } else { Over::Name(a.id.clone()) }),
            None => on.filter(|i| self.tip_of(*i).is_some()).map(Over::Tile),
        };
        if over != self.over {
            let (open, tip) = self.float.as_ref().map_or((false, false), |f| (f.is_previews(), f.is_tip()));
            // (the next label comes at once)
            let wait = match over {
                Some(Over::App(_)) => if open { 60 } else { 400 },
                Some(_) if tip => 40,
                Some(_) if !open => 500,
                _ => 280,
            };
            unsafe { SetTimer(Some(self.input), T_HOVER, wait, None); }
            self.over = over;
            if self.float.as_ref().is_some_and(|f| f.is_tip()) {
                log("label", self.close_float(false));
            }
        }
        self.under = on;
        let key = at.and_then(|p| self.key_at(p)).and_then(|(i, k)| Some((i, k?)));
        if key != self.key {
            self.key = key;
            log("button", self.tell());
        }
        log("light", self.light());
        if to != self.mouse {
            self.mouse = to;
            self.moving = true;
            self.wide = true;
        }
    }

    /// The widgets answer to the pointer, and one stays lit while its panel is open.
    fn light(&mut self) -> Result<()> {
        let (open, held) = (self.float.as_ref().and_then(|f| f.of()), self.carry.as_ref().and_then(|c| c.tile()));
        for (i, t) in self.tiles.iter_mut().enumerate().filter(|t| !matches!(t.1.w.what, What::Apps | What::Open | What::Line)) {
            let lit = if open == Some(i) || held == Some(i) { 2 } else { (self.under == Some(i)) as u8 };
            if lit != t.lit {
                t.lit = lit;
                let how = if t.w.what == What::Weather { [0.0, 0.1, 0.16] } else if self.black_ink { [0.0, 0.4, 0.55] } else { [0.0, 0.12, 0.18] };
                fade(&t.glow.visual, None, how[lit as usize], Duration::from_millis(if lit == 2 { 80 } else { 200 }), Duration::ZERO)?;
            }
        }
        Ok(())
    }

    /// New readings came.
    fn sensed(&mut self) -> Result<()> {
        let sound = self.now.sound.take();
        let was = std::mem::replace(&mut self.now, sense::now());
        if self.loud.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
            self.now.sound = sound;
        }
        let plugged = |n: &sense::Now| n.battery.as_ref().and_then(|b| b.as_ref()).map(|b| b.plugged);
        let flash = plugged(&was).is_some() && plugged(&was) != plugged(&self.now);
        let came = was.recents.newest().is_some() && self.now.recents.top().1 > was.recents.top().1;
        self.show_now()?;
        self.feed_island();
        self.feed_notes();
        self.mark_icons()?;
        // (plugged in or pulled out, or a file came: its tile lights up for a moment)
        for t in self.tiles.iter().filter(|t| t.lit == 0 && ((flash && t.w.what == What::Battery) || (came && t.w.what == What::Recents))) {
            fade(&t.glow.visual, Some(0.3), 0.0, Duration::from_millis(900), Duration::ZERO)?;
        }
        Ok(())
    }
    pub fn sound_of(&self, k: sounds::Kind) {
        if self.set.sounds {
            sounds::play(k);
        }
    }
    /// The icons show what their programs say: how far a download is, a count of what is unread.
    fn mark_icons(&mut self) -> Result<()> {
        let (states, live) = (tray::states(), live::now());
        for i in 0..self.apps.len() {
            let a = &self.apps[i];
            let exe = win::file(&a.exe).to_lowercase();
            let own: Vec<_> = states.iter().filter(|s| self.set.badges && (a.windows.contains(&s.window) || !exe.is_empty() && s.exe == exe && exe != "explorer.exe")).collect();
            let state = own.iter().fold(0, |n, s| n | s.state);
            let mut new = Mark { state, part: (own.iter().map(|s| s.part).fold(0.0, f32::max) * 100.0) as u8, badge: own.iter().find_map(|s| s.badge.clone()) };
            // (a browser that says nothing: its unfinished file does)
            if state == 0 && self.set.badges && live.files.iter().any(|f| f.by == "browser" && downloads::of(&exe, f)) {
                new.state = 1;
            }
            if new != self.apps[i].mark {
                self.apps[i].mark = new;
                self.paint_icon(i)?;
            }
        }
        Ok(())
    }
    /// Programs said something about their windows: the island and the icons show it.
    fn stated(&mut self) {
        self.feed_island();
        log("icons", self.mark_icons());
    }
    /// A small widget did something: that is seen at once, also when it was written to the settings.
    fn did(&mut self) {
        if self.config != win::config_stamp() {
            self.adopt();
        }
        log("tile", self.sensed());
    }
    /// Everything that shows a reading shows the ones there are now.
    fn show_now(&mut self) -> Result<()> {
        if !self.away {
            self.tell()?;
        }
        self.float_now()
    }
    /// Changes how loud it is, which also ends a mute; `None` mutes, or ends that.
    fn sound(&mut self, to: Option<f32>) -> Result<()> {
        let Some(Some(s)) = &mut self.now.sound else { return Ok(()) };
        let muted = to.is_none() && !s.muted;
        if muted != s.muted {
            s.muted = muted;
            sense::ask(sense::Ask::Mute(muted));
        }
        if let Some(v) = to.map(|v| v.clamp(0.0, 100.0)).filter(|v| *v != s.level) {
            s.level = v;
            sense::ask(sense::Ask::Level(v));
        }
        self.loud = Some(Instant::now());
        self.show_now()
    }
    /// How bright the screen is, or how well the microphone hears.
    fn small(&mut self, k: Extra, to: f32) -> Result<()> {
        let v = to.clamp(if k == Extra::Bright { 1.0 } else { 0.0 }, 100.0) as u8;
        hub::act(if k == Extra::Bright { hub::Do::Bright(v) } else { hub::Do::Mic(v) });
        self.sensed()
    }
    /// How bright the keyboard is, 0 to 3.
    fn lamp(&mut self, to: u8) -> Result<()> {
        let Some(Some(k)) = &mut self.now.keys else { return Ok(()) };
        if k.level != to {
            k.level = to;
            sense::ask(sense::Ask::Light(to));
        }
        self.show_now()
    }
    /// Asks for the weather when it is time to.
    // shortcut: one place for every Weather widget, when someone wants two cities
    fn ask_sky(&self) {
        let place = self.wanted(What::Weather).or_else(|| [Extra::Forecast, Extra::Air].into_iter().find_map(|k| self.wanted(What::Extra(k)))).map(|w| &w.place);
        if let Some(p) = place {
            sky::keep(p, self.input);
        }
    }
    /// The Wallpapers widget that shows the next picture wants one.
    fn ask_walls(&self) {
        if let Some(w) = self.set.widgets.iter().find(|w| w.what == What::Walls && w.look == 2) {
            if walls::next().is_none() {
                walls::shuffle(win::kept(w)["cat"].as_str().unwrap_or_default().into(), self.input, false);
            }
        }
    }
    /// The Clipboard keeps what is copied, when it is told to.
    fn ask_clips(&self) {
        if let Some(w) = self.wanted(What::Extra(Extra::Clip)) {
            extra::copied(w.record);
        }
    }
    /// What came from the calendar links; and says when something is about to begin.
    fn meet(&mut self) -> Result<()> {
        if self.meets != ics::stamp() {
            self.meets = ics::stamp();
            self.kept = remember(&self.set.widgets);
            self.renew_calendar()?;
        }
        if self.ticks % 20 != 5 || !self.set.alerts.meeting {
            return Ok(());
        }
        let now = tz::whole(&unsafe { GetLocalTime() });
        for e in win::events().list {
            let n = |s: &str, at: usize| s.split(['-', ':']).nth(at).and_then(|n| n.parse::<i64>().ok());
            let Some(at) = (|| Some(tz::days(n(&e.date, 0)?, n(&e.date, 1)?, n(&e.date, 2)?) * 86_400 + n(&e.time, 0)? * 3600 + n(&e.time, 1)? * 60))() else { continue };
            let id = format!("{at}{}", e.title);
            if (1..=600).contains(&(at - now)) && !SAID.with_borrow(|s| s.contains(&id)) {
                SAID.with_borrow_mut(|s| s.push(id));
                self.island_event(&e.title, (at - now + 59) / 60, &calendar::show_time(&e.time, self.set.clock24));
            }
        }
        Ok(())
    }
    fn ask_media(&self) {
        if self.wanted(What::Media).is_some() {
            media::keep(self.input);
        }
    }
    fn ask_recents(&self) {
        // shortcut: one memory of what was seen for every Recents widget, when someone wants two
        if let Some(w) = self.wanted(What::Recents) {
            recents::keep(w, self.input);
        } else if self.set.notes {
            recents::keep(&Widget::of(What::Recents, false), self.input);
        }
    }
    /// The wheel over the dock: on Volume it is louder or quieter, on the keyboard brighter or darker; and it says how much.
    fn wheel(&mut self, at: (f32, f32), by: i16) -> Result<()> {
        let Some(i) = self.tile_at(at) else { return Ok(()) };
        match (self.tiles[i].w.what, &self.now.sound, &self.now.keys) {
            (What::Volume, Some(Some(s)), _) => {
                let to = (s.level + by as f32 / 120.0 * 2.0).round();
                self.sound(Some(to))?;
            }
            (What::Extra(k @ (Extra::Bright | Extra::Mic)), ..) => {
                let v = if k == Extra::Bright { self.now.hub.bright.flatten() } else { self.now.hub.mic.as_ref().and_then(|m| m.as_ref()).map(|m| m.0) };
                let Some(v) = v else { return Ok(()) };
                self.small(k, (v as f32 + by as f32 / 120.0 * 5.0).round())?;
            }
            (What::Keys, _, Some(Some(k))) if self.dimmed.is_none_or(|t| t.elapsed() > Duration::from_millis(180)) => {
                let to = (k.level as i16 + by.signum()).clamp(0, 3) as u8;
                self.dimmed = Some(Instant::now());
                self.lamp(to)?;
            }
            _ => return Ok(()),
        }
        if self.float.is_none() && self.over == Some(Over::Tile(i)) {
            self.hovered()?;
        }
        Ok(())
    }

    /// What pressing a button or an icon here does; nothing inside when it can't be used now.
    fn key(&mut self, at: (f32, f32)) -> Option<Option<Box<dyn FnOnce()>>> {
        let (i, key) = self.key_at(at)?;
        if let Some((item, r)) = self.icon_at(at) {
            let quick = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
            let twice = self.clicked.take().is_some_and(|(t, c)| t.elapsed() < quick && c.same(&item));
            if !twice {
                self.clicked = Some((Instant::now(), item.clone()));
            }
            log("close", self.close_float(false));
            return Some(Some(item.press(if twice { tray::Press::Twice } else { tray::Press::Left }, r)));
        }
        let (w, h) = (&self.tiles[i].w, self.input);
        if let (What::Extra(e), Some(k)) = (w.what, key) {
            let then = extra::key(e, k)?;
            return Some(Some(Box::new(move || {
                then();
                dock(|d| d.did());
            })));
        }
        if let (What::Volume, Some(k)) = (w.what, key) {
            let to = self.now.sound.as_ref()?.as_ref()?.level + if k == 0 { -5.0 } else { 5.0 };
            return Some(Some(Box::new(move || { dock(|d| log("sound", d.sound(Some(to.round())))); })));
        }
        if let (What::System, Some(k)) = (w.what, key) {
            let then = extra::key(Extra::Mode, k)?;
            return Some(Some(Box::new(move || {
                then();
                dock(|d| d.did());
            })));
        }
        Some(key.map(|k| -> Box<dyn FnOnce()> {
            if w.what == What::Walls {
                let cat = win::kept(w)["cat"].as_str().unwrap_or_default().to_string();
                return Box::new(move || {
                    walls::shuffle(cat, h, true);
                    dock(|d| log("wallpaper", d.tell()));
                });
            }
            Box::new(move || media::act(media::KEYS[k]))
        }))
    }

    /// It was started: it hops until its window comes.
    fn hop(&mut self, target: &str) {
        if let Some(a) = self.apps.iter_mut().find(|a| a.target == target && !win::calm()) {
            (a.hop, self.moving) = (Some(Instant::now()), true);
        }
    }
    /// The top of the dock at this place, or of the icon that is zoomed there.
    fn roof(&self, x: f32) -> f32 {
        let zoomed = self.set.magnify && self.tile_at((x, self.y + 1.0)).is_some_and(|i| self.tiles[i].w.what.icons());
        self.y - if zoomed { ((MAX - 1.0) * self.z.app * 0.92 - (self.z.bar - self.z.app) / 2.0).max(0.0) } else { 0.0 }
    }
    fn app_at(&self, x: f32) -> Option<&App> {
        self.apps.iter().find(|a| a.dying.is_none() && x >= a.x - self.z.gap / 2.0 && x < a.x + a.s * self.z.app + self.z.gap / 2.0)
    }

    fn second(&mut self) -> Result<()> {
        self.ticks += 1;
        bar::keep();
        if !self.away {
            self.ask_sky();
            self.ask_recents();
            self.ask_media();
            self.ask_walls();
            self.ask_clips();
            ics::keep(&self.set.calendars, self.input);
            self.meet()?;
            self.tell()?;
        }
        // (Start then opens with all its pictures there)
        if self.ticks == 2 {
            self.shelf.borrow_mut().warm(start::Start::icons(self.z.panel * self.scale));
        }
        self.tick_float()?;
        let mut changed = self.stamp != win::desktop_stamp();
        if self.ticks % 4 == 0 {
            // (Windows tells about most changes; this catches the rest, like a page going full screen)
            self.refresh()?;
            // (while something is moved the order here is newer than the saved one)
            let config = if self.carry.is_some() { self.config } else { win::config_stamp() };
            if config != self.config {
                changed |= win::settings() != self.set;
                self.kept = remember(&self.set.widgets);
            }
            self.config = config;
        }
        if changed {
            unsafe { PostMessageW(Some(self.input), WM_REBUILD, WPARAM(0), LPARAM(0))? };
        }
        Ok(())
    }
}

/// What some looks show of what the widgets keep.
fn remember(l: &[Widget]) -> looks::Kept {
    extra::remember(l);
    looks::Kept {
        events: if l.iter().any(|w| w.what == What::Clock && w.look == 2) { win::events().list } else { vec![] },
        light: l.iter().find(|w| w.what == What::Keys && w.look > 0).map_or(Color::WHITE, |w| keys::Shine::of(w).color),
    }
}
/// Bring an app forward; from the front put it away; with several windows go to the next.
fn open(windows: Vec<isize>, front: isize) {
    if let Some(at) = windows.iter().position(|h| *h == front && !unsafe { IsIconic(win::hwnd(front)) }.as_bool()) {
        if windows.len() == 1 {
            unsafe { let _ = ShowWindowAsync(win::hwnd(front), SW_MINIMIZE); }
        } else {
            win::activate(win::hwnd(windows[(at + 1) % windows.len()]));
        }
    } else if let Some(w) = win::windows().iter().find(|w| windows.contains(&w.hwnd)) {
        win::activate(win::hwnd(w.hwnd)); // (the one used last)
    }
}

/// What the menus need to know of an app.
struct Picked {
    target: String,
    exe: String,
    name: String,
    start: bool,
    pin: Option<usize>,
    windows: Vec<isize>,
    front: isize,
}
fn picked(p: POINT) -> Option<Picked> {
    dock(|d| {
        d.app_at(d.units(p).0).map(|a| Picked { target: a.target.clone(), exe: a.exe.clone(), name: a.name.clone(), start: a.start, pin: a.pin, windows: a.windows.clone(), front: d.front })
    }).flatten()
}
fn click(p: POINT, new: bool) {
    if dock(|d| d.edits().then(|| d.edited(d.units(p))).is_some()) == Some(true) {
        return;
    }
    // (the tray's icons and the buttons on Now playing open nothing)
    if let Some(what) = dock(|d| d.float.as_ref().is_none_or(|f| !f.is_menu()).then(|| d.key(d.units(p))).flatten()).flatten() {
        return what.into_iter().filter(|_| !new).for_each(|then| then());
    }
    open_at(p, new);
}
/// What stands here opens, whatever buttons are on it.
fn open_at(p: POINT, new: bool) {
    // a click beside a menu only closes it; one on a widget closes its panel
    let (was, on) = dock(|d| {
        unsafe { let _ = KillTimer(Some(d.input), T_HOVER); }
        let was = d.float.as_ref().map(|f| (f.is_menu(), f.of(), f.is_start()));
        let on = d.tile_at(d.units(p)).map(|i| (i, d.tiles[i].w.what));
        log("close", d.close_float(true));
        (was, on)
    }).unwrap_or_default();
    if was.is_some_and(|w| w.0) {
        return;
    }
    if let Some((i, what)) = on.filter(|o| !o.1.icons()) {
        if !new && what != What::Line && !was.is_some_and(|w| w.1 == Some(i)) {
            // (some do a thing of their own, or show what another one does)
            let mut of = what;
            if let What::Extra(k) = what {
                match extra::press(k) {
                    extra::Press::Panel => {}
                    extra::Press::Calendar => of = What::Clock,
                    extra::Press::Of(w) => of = w,
                    extra::Press::Start => {
                        if !was.is_some_and(|w| w.2) {
                            dock(|d| log("start", d.toggle_start()));
                        }
                        return;
                    }
                    extra::Press::Styles => { dock(|d| log("settings", d.open_setup(None))); return; }
                    extra::Press::Run(then) => {
                        then();
                        dock(|d| d.did());
                        return;
                    }
                }
            }
            dock(|d| {
                if what == What::Pill {
                    return log("settings", d.open_setup(Some(i)));
                }
                let kind = match of {
                    What::Clock => Kind::Calendar(calendar::Calendar::new(d.set.clock24, &unsafe { GetLocalTime() })),
                    What::Recents => {
                        recents::saw(&d.tiles[i].w);
                        d.config = win::config_stamp();
                        log("widgets", d.sensed());
                        Kind::Recents(recents::Recents::new(d.shelf.clone(), d.now.recents.clone(), d.scale * d.z.panel))
                    }
                    What::Tray => Kind::Tray(tray::Icons::new(d.black_ink, &d.tiles[i].w.tray)),
                    What::Walls => {
                        let cat = win::kept(&d.tiles[i].w)["cat"].as_str().unwrap_or_default().to_string();
                        Kind::Walls(walls::Walls::new(d.input, &cat, d.scale * d.z.panel))
                    }
                    of => Kind::Panel(panels::Panel::new(of, d.now.clone(), d.set.clock24, keys::Shine::of(&d.tiles[i].w), d.scale * d.z.panel).with(cards::Card::new(of, what, &d.tiles[i].w))),
                };
                sense::ask(sense::Ask::Show(tiles::more(what)));
                hub::open(if let What::Extra(k) = what { Some(k) } else { None });
                let t = &d.tiles[i];
                log("panel", d.open_float(kind, Some(i), t.x + t.wide / 2.0, 0.0));
            });
        }
        return;
    }
    let Some(a) = picked(p) else { return };
    if a.start {
        if !was.is_some_and(|w| w.2) {
            dock(|d| log("start", d.toggle_start()));
        }
    } else if new || a.windows.is_empty() {
        dock(|d| d.hop(&a.target));
        win::launch(&a.target);
    } else {
        open(a.windows, a.front);
    }
}

/// Presses this widget, as if it was clicked.
fn press(uid: &str) {
    let at = dock(|d| d.tiles.iter().find(|t| t.w.uid == uid && t.wide > 0.0).map(|t| d.pixel((t.x + t.wide / 2.0, d.y + d.z.bar / 2.0)))).flatten();
    if let Some(p) = at {
        open_at(p, false);
    }
}
/// The settings were changed: the dock follows at once.
fn reread() {
    dock(|d| unsafe { let _ = PostMessageW(Some(d.input), WM_REBUILD, WPARAM(0), LPARAM(0)); });
}
fn say(h: HWND, text: &str) {
    unsafe { MessageBoxW(Some(h), &HSTRING::from(text), w!("Landing"), MB_OK | MB_ICONINFORMATION); }
}
const MENU_LOGO: usize = 4;
const MENU_SETUP: usize = 5;
const MENU_BIN: usize = 6;
const MENU_APPS: usize = 8;
/// The settings of one widget.
const MENU_OWN: usize = 1000;
/// How bright the keyboard is.
const MENU_LIGHT: usize = 50;
/// Its number on or off, for each widget.
const MENU_NUMBER: usize = 100;
/// A widget gets a pill of its own; a pill goes.
const MENU_SPLIT: usize = 2000;
const MENU_GONE: usize = 3000;
/// Opens an app that keeps an icon but has no menu.
const MENU_OPEN: usize = 60;
/// The menu of an icon of the tray: its app's own, or what can be opened.
fn icon_menu(p: POINT, (item, r): (tray::Item, RECT)) {
    let items: Vec<_> = item.opens().into_iter().map(|(i, l)| (MENU_OPEN + i, l)).collect();
    if items.is_empty() {
        dock(|d| log("close", d.close_float(false)));
        return item.press(tray::Press::Right, r)();
    }
    dock(|d| {
        let (x, y) = d.units(p);
        log("menu", d.open_float(Kind::Menu { items, app: None }, None, x, y));
    });
}
/// The right-click menu at this place of the screen.
fn menu(p: POINT) {
    if let Some(i) = dock(|d| d.icon_at(d.units(p))).flatten() {
        return icon_menu(p, i);
    }
    // (a widget has a menu of its own)
    let on = dock(|d| d.tile_at(d.units(p)).filter(|i| !d.tiles[*i].w.what.icons())).flatten();
    let app = picked(p).filter(|_| on.is_none());
    let start = app.as_ref().is_some_and(|a| a.start);
    let app = app.filter(|a| !a.start);
    let items = app.as_ref().map_or_else(|| {
        let mut items = vec![(2, "Task Manager".to_string()), (0, String::new()), (MENU_APPS, "Add apps\u{2026}".into()), (MENU_SETUP, "Settings\u{2026}".into()), (3, "Close Landing".into())];
        if let Some(i) = on {
            let (what, own, n) = dock(|d| (d.tiles[i].w.what, d.tiles.iter().filter(|t| t.pill == d.tiles[i].pill).count() == 1, d.pills.len())).unwrap_or((What::Line, true, 0));
            items.insert(2, if what == What::Pill { (MENU_GONE + i, "Remove this pill".into()) } else { (MENU_OWN + i, "Widget settings\u{2026}".into()) });
            if !own && n < win::MOST_PILLS {
                items.insert(3, (MENU_SPLIT + i, "Give it its own pill".into()));
            }
        }
        if bar::hidden() {
            items.insert(1, (1, "Show Windows taskbar".into()));
        }
        if start {
            let white = dock(|d| d.set.start_white).unwrap_or(false);
            items.splice(0..0, [(MENU_LOGO, if white { "Blue Windows logo" } else { "White logo" }.to_string()), (0, String::new())]);
        }
        if let Some((i, num)) = on.and_then(|i| dock(|d| Some(&d.tiles[i].w).filter(|w| looks::counts(w)).map(|w| (i, w.num))).flatten()) {
            items.splice(0..0, [(MENU_NUMBER + i, format!("{} {}", if num { "Hide" } else { "Show" }, if dock(|d| d.tiles[i].w.what) == Some(What::Clock) { "date" } else { "number" })), (0, String::new())]);
        }
        if on.and_then(|i| dock(|d| d.tiles[i].w.what == What::Extra(Extra::Bin) && d.now.hub.bin.is_some_and(|b| b.0 > 0))) == Some(true) {
            items.splice(0..0, [(MENU_BIN, "Empty Recycle Bin".into()), (0, String::new())]);
        }
        if on.and_then(|i| dock(|d| d.tiles[i].w.what == What::Keys && matches!(d.now.keys, Some(Some(_))))) == Some(true) {
            items.splice(0..0, keys::LEVELS.iter().enumerate().map(|(i, l)| (MENU_LIGHT + i, format!("Light: {l}"))).chain([(0, String::new())]));
        }
        items
    }, app_items);
    dock(|d| {
        let (x, y) = d.units(p);
        log("menu", d.open_float(Kind::Menu { items, app }, None, x, y));
    });
}
fn location(a: &Picked) -> Option<&String> {
    [&a.exe, &a.target].into_iter().find(|p| p.get(1..3) == Some(":\\"))
}
fn app_items(a: &Picked) -> Vec<(usize, String)> {
    let close = if a.windows.len() > 1 { format!("Close {} windows", a.windows.len()) } else { "Close window".into() };
    let mut items = vec![(1, "Open new window")];
    if a.pin.is_some() {
        items.extend([(2, "Unpin from dock")]);
    } else {
        items.push((2, "Pin to dock"));
    }
    if location(a).is_some() {
        items.push((5, "Open file location"));
    }
    if !a.windows.is_empty() {
        items.extend([(0, ""), (6, close.as_str()), (7, "End task")]);
    }
    items.extend([(0, ""), (MENU_APPS, "Add apps\u{2026}")]);
    items.into_iter().map(|(id, l)| (id, l.to_string())).collect()
}
/// An item of a menu was picked.
/// Says so when something could not be copied.
fn copied(done: Result<()>) {
    if let Err(e) = done {
        say(Default::default(), &format!("Couldn't copy it: {e}"));
    }
}
/// Changes the dock's pins, and saves them. `at`: where on the screen the last of them was let go.
fn keep_pins(h: HWND, at: Option<POINT>, change: impl FnOnce(&mut Vec<Pin>)) {
    let saved = dock(|d| {
        change(&mut d.set.pins);
        d.set_pins()?;
        if let Some(p) = at {
            d.land(d.units(p).0);
        }
        d.count_pins();
        win::save_pins(&d.set.pins)?;
        d.config = win::config_stamp();
        Ok(d.refresh()?)
    });
    if let Some(Err(e)) = saved as Option<std::io::Result<()>> {
        say(h, &format!("Couldn't save the pinned apps: {e}"));
    }
}
fn chosen(h: HWND, what: usize, app: Option<Picked>) {
    let Some(a) = app else {
        match what {
            1 => bar::peek(),
            2 => win::launch(&format!("{}\\System32\\taskmgr.exe", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()))),
            3 => unsafe { let _ = DestroyWindow(h); },
            MENU_LOGO => {
                let saved = dock(|d| {
                    win::save_start_logo(!d.set.start_white)?;
                    (d.set.start_white, d.config) = (!d.set.start_white, win::config_stamp());
                    d.apps.iter().position(|a| a.start).map_or(Ok(()), |i| d.paint_icon(i))?;
                    Ok(())
                });
                if let Some(Err(e)) = saved as Option<std::io::Result<()>> {
                    say(h, &format!("Couldn't save the logo: {e}"));
                }
            }
            MENU_BIN => {
                hub::act(hub::Do::Empty);
                dock(|d| d.did());
            }
            MENU_SETUP => { dock(|d| log("settings", d.open_setup(None))); }
            MENU_APPS => { dock(|d| log("apps", d.choose_apps())); }
            i if i >= MENU_SPLIT => {
                let done = dock(|d| {
                    let w = d.set.widgets.get(if i >= MENU_GONE { i - MENU_GONE } else { i - MENU_SPLIT }).cloned()?;
                    let done = if i >= MENU_GONE { win::remove_pill(w.zone) } else { win::set_zone(&w.uid, d.pills.len() as u8) };
                    d.adopt();
                    Some(done)
                });
                if let Some(Some(Err(e))) = done {
                    say(h, &format!("Couldn't save it: {e}"));
                }
            }
            i if i >= MENU_OWN => { dock(|d| if i - MENU_OWN < d.tiles.len() { log("settings", d.open_setup(Some(i - MENU_OWN))) }); }
            i if (MENU_OPEN..MENU_NUMBER).contains(&i) => tray::open(i - MENU_OPEN),
            i if (MENU_LIGHT..MENU_LIGHT + 4).contains(&i) => { dock(|d| log("light", d.lamp((i - MENU_LIGHT) as u8))); }
            i if i >= MENU_NUMBER => {
                let saved = dock(|d| {
                    let (num, w) = (!d.set.widgets[i - MENU_NUMBER].num, &mut d.set.widgets[i - MENU_NUMBER]);
                    win::save_num(w, num)?;
                    w.num = num;
                    (d.tiles[i - MENU_NUMBER].w.num, d.config) = (num, win::config_stamp());
                    Ok(d.tell()?)
                });
                if let Some(Err(e)) = saved as Option<std::io::Result<()>> {
                    say(h, &format!("Couldn't save it: {e}"));
                }
            }
            _ => {}
        }
        return;
    };
    match what {
        1 => win::launch(&a.target),
        MENU_APPS => { dock(|d| log("apps", d.choose_apps())); }
        2 => {
            keep_pins(h, None, |pins| match a.pin {
                Some(i) => { pins.remove(i); }
                None => pins.push(Pin { name: a.name.clone(), target: a.target.clone(), exe: a.exe.clone(), open: true }),
            });
        }
        5 => location(&a).into_iter().for_each(|p| win::reveal(p)),
        6 => a.windows.iter().for_each(|w| unsafe { let _ = PostMessageW(Some(win::hwnd(*w)), WM_CLOSE, WPARAM(0), LPARAM(0)); }),
        7 => {
            if let Some(text) = win::end_task(&a.windows, &a.name) {
                say(h, &text);
            }
        }
        _ => {}
    }
}

fn rebuild(show: HWND, input: HWND) {
    DOCK.with(|d| {
        if let Ok(mut d) = d.try_borrow_mut() {
            // (a wallpaper picked in the panel is what brings us here: the panel stays)
            let walls = d.as_mut().and_then(|d| d.float.as_mut()).and_then(|f| f.walls());
            let setup = d.as_mut().and_then(|d| d.float.as_mut()).and_then(|f| f.setup());
            *d = None; // (the old picture lets go of the window first)
            match Dock::new(show, input) {
                Ok(mut n) => {
                    if let Some((w, i, x)) = walls.filter(|w| n.tiles.get(w.1).is_some_and(|t| t.w.what == What::Walls)) {
                        n.still = true;
                        log("pictures", n.open_float(Kind::Walls(w.moved()), Some(i), x, 0.0));
                        n.still = false;
                    }
                    if let Some((mut s, _)) = setup {
                        let x = n.middle(); // (it may stand at another edge now)
                        s.renew(n.set.clone());
                        s.look(&n.now, &n.own, &unsafe { GetLocalTime() });
                        n.still = true;
                        log("settings", n.open_float(Kind::Setup(s), None, x, 0.0));
                        log("marks", n.mark());
                        n.still = false;
                    }
                    *d = Some(n);
                }
                Err(e) => eprintln!("start: {e}"),
            }
        }
    });
}

extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || {
        let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
        unsafe { let _ = ClientToScreen(h, &mut p); }
        p
    };
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            let p = at();
            if w.0 & 1 != 0 && dock(|d| d.pulled(p) || d.slid_to(p) || d.carried(p)) == Some(true) {
                return LRESULT(0);
            }
            dock(|d| {
                if d.tucked {
                    d.tucked = false;
                    log("reveal", d.settle());
                }
            });
            dock(|d| d.point(Some(d.units(p))));
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            unsafe { let _ = TrackMouseEvent(&mut t); }
        }
        WM_MOUSELEAVE => {
            if test("hover").is_none() {
                dock(|d| d.point(None));
            }
            unsafe { SetTimer(Some(h), T_TUCK, 700, None); }
        }
        WM_LBUTTONDOWN => {
            let p = at();
            let held = dock(|d| {
                d.pull = d.icon_at(d.units(p)).map(|i| Pull { item: i.0, from: p, dock: true, moved: false, cursor: None });
                d.slide = d.slider_at(d.units(p)).map(|i| (i, p.x, false));
                d.carry = if d.pull.is_some() || d.slide.is_some() || d.minus_at(d.units(p)).is_some() { None } else { d.take_up(p) };
                (d.under, d.moving) = (d.tile_at(d.units(p)), true);
                log("light", d.light());
                d.pull.is_some() || d.slide.is_some() || d.carry.is_some()
            });
            if held == Some(true) {
                unsafe { SetCapture(h); }
            }
        }
        WM_LBUTTONUP => {
            let p = at();
            let moved = dock(|d| d.let_go(p) || d.slide.take().is_some_and(|s| s.2) || d.put_down());
            unsafe { let _ = ReleaseCapture(); }
            if moved != Some(true) {
                click(p, false);
            }
        }
        WM_CAPTURECHANGED => { dock(|d| { (d.pull, d.slide) = (None, None); d.put_down(); }); }
        WM_MBUTTONUP => click(at(), true),
        WM_RBUTTONUP => menu(at()),
        WM_TIMER if matches!(w.0, T_TUCK | T_GONE | T_EXPLORER | T_HOVER | T_LEFT) => {
            unsafe { let _ = KillTimer(Some(h), w.0); }
            dock(|d| match w.0 {
                T_TUCK => log("hide", d.tuck()),
                T_HOVER => log("preview", d.hovered()),
                T_LEFT => {
                    d.leaving.retain(|l| l.0.elapsed() < Duration::from_millis(170));
                    d.gfx.trim();
                    if d.float.is_none() {
                        win::give_back();
                    }
                }
                T_GONE if d.away => unsafe { let _ = ShowWindow(d.show, SW_HIDE); },
                T_EXPLORER => {
                    bar::again();
                    bar::reserve_again(h, true);
                }
                _ => {}
            });
        }
        bar::WM_BAR if w.0 as u32 == ABN_POSCHANGED => bar::reserve_again(h, false),
        WM_ENDSESSION if w.0 != 0 => bar::restore(), // (signing out: there is no time for more)
        WM_TIMER if w.0 == T_REBUILD => unsafe {
            let _ = KillTimer(Some(h), T_REBUILD);
            let _ = PostMessageW(Some(h), WM_REBUILD, WPARAM(0), LPARAM(0));
        },
        WM_TIMER if w.0 == T_REFRESH => {
            unsafe { let _ = KillTimer(Some(h), T_REFRESH); }
            dock(|d| log("refresh", d.refresh()));
        }
        WM_HOTKEY if w.0 == 1 => { dock(|d| log("start", d.toggle_start())); }
        WM_HOTKEY => { dock(|d| if d.stop.is_some() { d.key_gone(true) } else { d.keyboard() }); }
        WM_KEYDOWN => {
            let key = VIRTUAL_KEY(w.0 as u16);
            if let Some(p) = dock(|d| d.typed(key)).flatten() {
                if key == VK_APPS { menu(p) } else { click(p, false) }
            }
        }
        WM_KILLFOCUS => { dock(|d| d.key_gone(false)); }
        tray::WM_STATE => { dock(|d| d.stated()); }
        WM_TIMER if w.0 == T_ISLE => { dock(|d| d.tick_island()); }
        WM_TIMER if w.0 == T_HOLD => {
            unsafe { let _ = KillTimer(Some(h), T_HOLD); }
            dock(|d| log("hold", d.held()));
        }
        WM_TIMER if w.0 == T_NOTES => { dock(|d| d.tick_notes()); }
        tray::WM_TRAY => { dock(|d| log("tray", d.trayed())); }
        shelf::WM_NEWS => { dock(|d| log("news", d.news())); }
        winkey::WM_START => { dock(|d| log("start", d.toggle_start())); }
        walls::WM_WALLS => { dock(|d| log("pictures", d.pictures().and_then(|_| d.tell()))); }
        sense::WM_SENSE => { dock(|d| log("widgets", d.sensed())); }
        WM_MOUSEWHEEL => {
            // (here the place is one of the screen already)
            let p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            dock(|d| log("wheel", d.wheel(d.units(p), (w.0 >> 16) as i16)));
        }
        WM_TIMER => { dock(|d| log("clock", d.second())); }
        // (the free part of the screen changed: the dock doesn't stand on it)
        WM_SETTINGCHANGE if w.0 as u32 == SPI_SETWORKAREA.0 => {}
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => unsafe { let _ = PostMessageW(Some(h), WM_REBUILD, WPARAM(0), LPARAM(0)); },
        WM_REBUILD => {
            // (several come at once: one rebuild for all)
            let mut m = MSG::default();
            unsafe { while PeekMessageW(&mut m, Some(h), WM_REBUILD, WM_REBUILD, PM_REMOVE).as_bool() {} }
            // (Windows says so while it still writes the new wallpaper: the glass stays as it is until that can be read; and
            // what is being moved is let go first)
            if win::picture_busy() || dock(|d| d.carry.is_some()) == Some(true) {
                unsafe { SetTimer(Some(h), T_REBUILD, 150, None); }
            } else if let Some(show) = dock(|d| d.show) {
                rebuild(show, h);
            }
        }
        WM_DESTROY => {
            bar::restore(); // first of all
            brand::renew(); // (while there is still something that knows its pictures)
            bar::reserve(h, None);
            grab::stop();
            unsafe {
                let _ = windows::Win32::System::Ole::RevokeDragDrop(h);
                PostQuitMessage(0)
            }
        }
        m if m != 0 && m == EXPLORER.with(|e| e.get()) => unsafe { SetTimer(Some(h), T_EXPLORER, 1500, None); },
        _ => return unsafe { DefWindowProcW(h, msg, w, l) },
    }
    LRESULT(0)
}

unsafe extern "system" fn changed(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if event == EVENT_SYSTEM_FOREGROUND {
        let shell = win::is_shell(h);
        if shell && winkey::missed(h) {
            dock(|d| log("start", d.toggle_start()));
        } else {
            dock(|d| log("start", d.start(shell)));
        }
    }
    if object == 0 && child == 0 && !h.is_invalid() && GetAncestor(h, GA_ROOT) == h || h.is_invalid() {
        // (a burst of changes is one refresh, a moment after the first of them)
        if let Some(input) = dock(|d| d.input) {
            PENDING.with(|p| {
                let now = Instant::now();
                if p.get().is_none_or(|t: Instant| now - t > Duration::from_millis(120)) {
                    p.set(Some(now));
                    SetTimer(Some(input), T_REFRESH, 120, None);
                }
            });
        }
    }
}
// (the number of the message Explorer sends when it starts)
thread_local!(static EXPLORER: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
// (which of the two shortcuts another app has: Start's, the dock's)
thread_local!(pub static TAKEN: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) });
// (what was said to begin soon: a new dock doesn't say it again)
thread_local!(static SAID: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) });
thread_local!(static PENDING: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) });

fn main() -> Result<()> {
    unsafe {
        let args: Vec<String> = std::env::args().collect();
        if let [_, what, pid] = &args[..] {
            if what == "--guard" {
                bar::watch(pid.parse().unwrap_or(0));
                return Ok(());
            }
        }
        // (started by itself it has nobody to tell what went wrong: that is written beside the settings)
        if GetStdHandle(STD_ERROR_HANDLE).is_ok_and(|h| h.is_invalid() || h.0.is_null()) {
            let file = win::config_dir().join("landing.log");
            let long = std::fs::metadata(&file).is_ok_and(|m| m.len() > 256 * 1024);
            let open = std::fs::OpenOptions::new().create(true).write(true).append(!long).truncate(long).open(file);
            if let Ok(f) = open {
                let _ = SetStdHandle(STD_ERROR_HANDLE, HANDLE(std::os::windows::io::IntoRawHandle::into_raw_handle(f)));
            }
        }
        let running = FindWindowW(CLASS, w!("Nimbus Rust"));
        if args.iter().any(|a| a == "--quit" || a == "--restore-taskbar") {
            let asked = running.and_then(|h| PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)));
            if args.iter().any(|a| a == "--restore-taskbar") {
                std::thread::sleep(Duration::from_millis(if asked.is_ok() { 1500 } else { 0 }));
                bar::rescue();
            }
            return Ok(());
        }
        if running.is_ok() {
            return Ok(());
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        windows::Win32::System::Ole::OleInitialize(None)?; // (for dragging)
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE })?;
        let inst = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: inst, lpszClassName: w!("NimbusRustShow"), ..Default::default() });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(isle::wndproc), hInstance: inst, lpszClassName: isle::CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(notes::wndproc), hInstance: inst, lpszClassName: notes::CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(float::wndproc), hInstance: inst, lpszClassName: float::CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        // One window shows and lets every click through; one over the docks draws nothing and takes them.
        let base = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let show = CreateWindowExW(base | WS_EX_TRANSPARENT | WS_EX_LAYERED, w!("NimbusRustShow"), None, WS_POPUP, 0, 0, 1, 1, None, None, Some(inst), None)?;
        float::see_through(show)?;
        let input = CreateWindowExW(base, CLASS, w!("Nimbus Rust"), WS_POPUP, 0, 0, 1, 1, None, None, Some(inst), None)?;
        log("drop", drag::accept(input, true));
        let new = win::prepare().unwrap_or_else(|e| { eprintln!("settings: {e}"); false });
        win::keep_starting();
        sense::start(input);
        let first = Dock::new(show, input)?;
        DOCK.with(|d| *d.borrow_mut() = Some(first));
        // (someone new chooses a style first)
        if new && test("nofocus").is_none() {
            dock(|d| log("welcome", d.open_setup(None)));
        }
        // in front; moved or minimized; made, closed, shown, hidden; put on another desktop
        for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)] {
            SetWinEventHook(a, b, None, Some(changed), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        if test("nofocus").is_none() {
            winkey::listen(input);
        }
        SetTimer(Some(input), T_SECOND, 1000, None);
        EXPLORER.with(|e| e.set(RegisterWindowMessageW(w!("TaskbarCreated"))));

        run();
        // Everything drawn is let go here: left to the very end of the program, Windows counts it as a crash.
        let last = DOCK.with(|d| d.borrow_mut().take());
        drop(last);
        Ok(())
    }
}

fn run() {
    unsafe {
        let mut m = MSG::default();
        loop {
            if dock(|d| d.moving || d.gliding()).unwrap_or(false) {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        return;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                let t = Instant::now();
                dock(|d| {
                    if d.moving {
                        log("zoom", d.step());
                    }
                    log("list", d.glide());
                });
                if test("hover").is_some() {
                    eprintln!("frame {:.1} ms", t.elapsed().as_secs_f32() * 1000.0);
                }
                let _ = DwmFlush(); // (one step for each frame of the screen)
            } else if GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            } else {
                return;
            }
        }
    }
}
