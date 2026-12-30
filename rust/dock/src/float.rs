//! What floats above the dock: right-click menus, window previews and panels. One at a time, one piece of glass each,
//! in its own pair of windows like the dock: one shows, one takes the clicks (exactly as large as the glass).
use super::*;
use crate::calendar::{Calendar, ADD, DAY, NAME, NEW, TIME};
use crate::panels::{Act, Panel, SLIDER};
use crate::cards;
use crate::film::Film;
use crate::media;
use crate::recents::{self, Recents};
use crate::tray;
use crate::setup::{self, Setup};
use crate::walls::{self, Walls};
use crate::kit::{menu_size, Edit, Field, Icon, Ui, MEDIUM, REGULAR, SM, XS};
use crate::start::{self, Do, Start, OUT, SEARCH};
use smooth_compose::glass::span;
use smooth_compose::thumbs::Thumbs;

pub const CLASS: PCWSTR = w!("NimbusRustFloat");
/// Room between the dock and what floats above it.
const ABOVE: f32 = 20.0;
const CARD: f32 = 200.0;
const FADE_IN: Move = (0.15, [0.2, 1.18, 0.35, 1.0]);
const PEEK: Move = (0.12, STRONG);
/// The spring panels open with (--spring-panel in styles.css), in even steps over 0.53 s.
const SPRING: [f32; 33] = [
    0.0, 0.032, 0.11, 0.212, 0.323, 0.432, 0.534, 0.626, 0.705, 0.773, 0.828, 0.873, 0.908, 0.936, 0.957, 0.973, 0.984, 0.992, 0.998, 1.001, 1.003, 1.005, 1.005, 1.005, 1.005, 1.004, 1.004, 1.003,
    1.003, 1.002, 1.002, 1.001, 1.0,
];

pub struct Card {
    hwnd: isize,
    title: String,
    /// Minimized: Windows has no live picture of it.
    // shortcut: its icon instead of the last picture, as Nimbus keeps one; when previews of minimized windows are missed
    small: bool,
}
pub enum Kind {
    Menu { items: Vec<(usize, String)>, app: Option<Picked> },
    Previews { target: String, icon: Option<Rc<Bitmap>>, cards: Vec<Card> },
    Calendar(Calendar),
    Start(Start),
    Panel(Panel),
    Walls(Walls),
    Recents(Recents),
    Tray(tray::Icons),
    Setup(Box<Setup>),
    /// A label: what a widget without words shows.
    Tip(String),
}
pub struct Float {
    pub input: HWND,
    show: HWND,
    window: DesktopWindowTarget,
    stage: ContainerVisual,
    pill: Pill,
    content: Layer,
    thumbs: Option<Thumbs>,
    /// The film in Recents' quick look.
    film: Option<Film>,
    kind: Kind,
    tone: Tone,
    /// The widget it belongs to.
    tile: Option<usize>,
    /// What it stands over: the pointer for a menu, else the middle of the tile. The glass, and the window's corner; all in
    /// units from the screen's corner. And how large its contents are drawn.
    at: (f32, f32),
    r: Rect,
    from: (f32, f32),
    zoom: f32,
    hits: Vec<(Rect, usize)>,
    hot: Option<usize>,
    pub down: Option<usize>,
    /// Where the button went down, and on what: moved from there it is dragged.
    grab: Option<(LPARAM, usize)>,
    keys: bool,
    /// The text field that is typed in, wherever the pointer is.
    field: Option<usize>,
    inside: bool,
    /// Ctrl and Shift, as the button went down.
    with: (bool, bool),
    mouse: LPARAM,
    /// The first half of a character that comes in two.
    half: Option<u16>,
    /// The window that had the keyboard before.
    back: HWND,
}

/// The window lets the blurred screen through.
pub fn see_through(h: HWND) -> Result<()> {
    let on = TRUE;
    unsafe {
        SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA)?;
        DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4)
    }
}
pub fn animate(v: &ContainerVisual, what: &HSTRING, from: Option<f32>, to: f32, (time, c): Move) -> Result<()> {
    let k = v.Compositor()?;
    let a = k.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &k.CreateCubicBezierEasingFunction(Vector2 { X: c[0], Y: c[1] }, Vector2 { X: c[2], Y: c[3] })?)?;
    a.SetDuration(span(Duration::from_secs_f32(if win::calm() { 0.001 } else { time })))?;
    v.StartAnimation(what, &a)
}
pub fn spring(v: &ContainerVisual, what: &HSTRING, from: f32, to: f32) -> Result<()> {
    let k = v.Compositor()?;
    let (a, line) = (k.CreateScalarKeyFrameAnimation()?, k.CreateLinearEasingFunction()?);
    for (i, s) in SPRING.iter().enumerate() {
        a.InsertKeyFrameWithEasingFunction(i as f32 / 32.0, from + (to - from) * s, &line)?;
    }
    a.SetDuration(span(Duration::from_millis(530)))?;
    v.StartAnimation(what, &a)
}

impl Kind {
    /// Its size in its own units, and the largest it can get.
    fn size(&self, gfx: &Gfx, now: &SYSTEMTIME) -> ((f32, f32), (f32, f32)) {
        let s = match self {
            Kind::Menu { items, .. } => menu_size(items, |s| gfx.shared.measure(s, SM, MEDIUM, None).0),
            Kind::Previews { cards, .. } => (8.0 + cards.len() as f32 * (CARD + 8.0), 170.0),
            Kind::Calendar(c) => return ((calendar::WIDTH, c.height(now)), (calendar::WIDTH, calendar::TALLEST)),
            Kind::Start(_) => (start::WIDTH, start::HEIGHT),
            Kind::Panel(p) => return p.size(&gfx.shared),
            Kind::Walls(_) => walls::SIZE,
            Kind::Recents(_) => recents::SIZE,
            Kind::Tray(t) => return t.size(),
            Kind::Setup(_) => setup::SIZE,
            Kind::Tip(s) => return ((gfx.shared.measure(s, SM, REGULAR, None).0.ceil() + 18.0, 26.0), (320.0, 26.0)),
        };
        (s, s)
    }
    fn paint(&self, ui: &mut Ui, now: &SYSTEMTIME) {
        let t = ui.t;
        match self {
            Kind::Calendar(c) => c.paint(ui, now),
            Kind::Start(s) => s.paint(ui),
            Kind::Panel(p) => p.paint(ui),
            Kind::Walls(w) => w.paint(ui),
            Kind::Recents(r) => r.paint(ui),
            Kind::Tray(t) => t.paint(ui),
            Kind::Setup(s) => s.paint(ui),
            Kind::Tip(s) => { let r = ui.p.area(); ui.text(s, r, SM, REGULAR, t.fg, Align::Center) }
            Kind::Menu { items, .. } => { let r = ui.p.area(); ui.menu(r, items) }
            Kind::Previews { icon, cards, .. } => {
                for (i, c) in cards.iter().enumerate() {
                    let r = rect(8.0 + i as f32 * (CARD + 8.0), 8.0, CARD, 154.0);
                    let (card, close) = (1 + i * 2, 2 + i * 2);
                    if ui.is_hot(card) || ui.is_hot(close) {
                        ui.p.fill(r, 12.0, t.module_hover);
                    }
                    ui.hit(card, r);
                    ui.text(&c.title, rect(r.x + 6.0, r.y + 6.0, 158.0, 24.0), XS, REGULAR, t.fg, Align::Left);
                    let b = rect(r.x + 170.0, r.y + 6.0, 24.0, 24.0);
                    if ui.is_hot(close) {
                        ui.p.fill(b, 12.0, rgb(if t.black { 0xff3b30 } else { 0xff453a }));
                    }
                    ui.icon(Icon::Close, b.cx(), b.cy(), 12.0, 2.0, if ui.is_hot(close) { Color::WHITE } else { t.fg.alpha(0.7) });
                    ui.hit(close, b);
                    let p = picture(i);
                    if c.small {
                        ui.p.fill(p, 8.0, t.module);
                        if let Some(b) = icon {
                            ui.p.image_fit(b, rect(p.cx() - 22.0, p.y + 20.0, 44.0, 44.0), 1.0);
                        }
                        ui.text("Minimized", rect(p.x, p.y + 80.0, p.w, 0.0), SM, REGULAR, t.fg2, Align::Center);
                    } else {
                        ui.p.fill(p, 8.0, Color::BLACK.alpha(0.25));
                    }
                }
            }
        }
    }
}
/// Where the picture of this preview goes.
fn picture(i: usize) -> Rect {
    rect(14.0 + i as f32 * (CARD + 8.0), 44.0, 188.0, 112.0)
}
fn time() -> SYSTEMTIME {
    unsafe { GetLocalTime() }
}

impl Float {
    pub fn show(&self) -> HWND {
        self.show
    }
    pub fn is_menu(&self) -> bool {
        matches!(self.kind, Kind::Menu { .. })
    }
    /// The widget whose panel this is.
    pub fn of(&self) -> Option<usize> {
        self.tile.filter(|_| !self.is_tip())
    }
    fn files(&mut self) -> Option<&mut Recents> {
        if let Kind::Recents(r) = &mut self.kind { Some(r) } else { None }
    }
    /// The text field that is on now, and what Enter in it does.
    fn writes(&mut self) -> Option<(&mut Field, usize)> {
        match &mut self.kind {
            Kind::Panel(p) => p.field(),
            Kind::Setup(s) => s.field(),
            Kind::Walls(w) => Some((w.field(), walls::FIND)),
            _ => None,
        }
    }
    /// Where it is on the screen.
    pub fn rect(&self) -> Rect {
        self.r
    }
    pub fn is_tip(&self) -> bool {
        matches!(self.kind, Kind::Tip(_))
    }
    /// The tray whose panel is at this place of the screen.
    pub fn over_icons(&self, at: (f32, f32)) -> Option<usize> {
        self.tile.filter(|_| matches!(self.kind, Kind::Tray(_)) && self.r.contains(at.0, at.1))
    }
    fn is_calendar(&self) -> bool {
        matches!(self.kind, Kind::Calendar(_))
    }
    pub fn is_start(&self) -> bool {
        matches!(self.kind, Kind::Start(_))
    }
    pub fn is_previews(&self) -> bool {
        matches!(self.kind, Kind::Previews { .. })
    }
    /// Its wallpapers, to be shown again; with the widget and the place they belong to.
    pub fn walls(&mut self) -> Option<(Walls, usize, f32)> {
        let i = self.tile.filter(|_| matches!(self.kind, Kind::Walls(_)))?;
        match std::mem::replace(&mut self.kind, Kind::Tip(String::new())) { Kind::Walls(w) => Some((w, i, self.at.0)), _ => None }
    }
    pub fn settings(&self) -> Option<&Setup> {
        if let Kind::Setup(s) = &self.kind { Some(s) } else { None }
    }
    pub fn set_up(&mut self) -> Option<&mut Setup> {
        if let Kind::Setup(s) = &mut self.kind { Some(s) } else { None }
    }
    /// Settings, to be shown again; and where.
    pub fn setup(&mut self) -> Option<(Box<Setup>, f32)> {
        if !matches!(self.kind, Kind::Setup(_)) {
            return None;
        }
        match std::mem::replace(&mut self.kind, Kind::Tip(String::new())) { Kind::Setup(s) => Some((s, self.at.0)), _ => None }
    }
    fn paint(&mut self, k: f32) -> Result<()> {
        let mut hits = Vec::new();
        let (w, h) = (self.r.w / self.zoom, self.r.h / self.zoom);
        self.content.paint(w, h, k * self.zoom, |p| {
            let mut ui = Ui { p, t: self.tone, hits: vec![], hot: self.hot, down: self.down, keys: self.keys, focus: self.field };
            self.kind.paint(&mut ui, &time());
            hits = ui.hits;
        })?;
        self.hits = hits;
        match &self.kind {
            Kind::Start(s) => s.fetch(),
            Kind::Setup(s) => s.fetch(Start::icons(k * self.zoom)),
            Kind::Recents(r) => {
                r.fetch();
                let film = r.film();
                if film.as_ref().map(|f| &f.0) != self.film.as_ref().map(|f| &f.path) {
                    self.film = None;
                    if let Some((path, r)) = film {
                        let (k, o) = (k * self.zoom, self.content.visual.Offset()?);
                        // (one that Windows can't play stays the picture it was)
                        self.film = Film::play(&path, rect(o.X + r.x * k, o.Y + r.y * k, r.w * k, r.h * k), 10.0 * k, &self.stage.Compositor()?, &self.stage).inspect_err(|e| eprintln!("film: {e}")).ok();
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// A place in the window, in the units of what is drawn; and what is there.
    fn place(&self, l: LPARAM, k: f32) -> (f32, f32) {
        ((l.0 as i16) as f32 / (k * self.zoom), ((l.0 >> 16) as i16) as f32 / (k * self.zoom))
    }
    fn under(&self, l: LPARAM, k: f32) -> Option<usize> {
        let (x, y) = self.place(l, k);
        self.hits.iter().rev().find(|h| h.0.contains(x, y)).map(|h| h.1)
    }
    /// The next thing the keyboard can be on.
    fn step(&mut self, by: i32) {
        let mut ids: Vec<usize> = self.hits.iter().map(|h| h.1).filter(|i| *i != kit::NOTE).collect();
        let on = if self.is_start() { self.hot.filter(|_| self.keys).or(Some(SEARCH)) } else { self.field.or(self.hot) };
        if let Kind::Calendar(c) = &self.kind {
            // (the days are one stop; the arrows move between them)
            let day = on.filter(|d| is_day(*d)).unwrap_or(c.day(&time()));
            ids.retain(|i| !is_day(*i) || *i == day);
        }
        if self.is_start() {
            // (so are the list, the pinned apps and the files; a menu is walked through)
            let (mut seen, here) = (vec![], on.map(start::group));
            let menu = self.hits.first().is_some_and(|h| h.1 == OUT);
            let best = if let Kind::Start(s) = &self.kind { s.best() } else { None };
            ids.retain(|i| {
                let g = start::group(*i);
                let keep = *i != OUT && (menu || if here == Some(g) { on == Some(*i) } else if best.map(start::group) == Some(g) { best == Some(*i) } else { !seen.contains(&g) });
                seen.push(g);
                keep
            });
        }
        if ids.is_empty() {
            return;
        }
        let n = ids.len() as i32;
        let at = on.and_then(|h| ids.iter().position(|i| *i == h));
        self.put(ids[at.map_or(if by > 0 { 0 } else { n - 1 }, |i| (i as i32 + by).rem_euclid(n)) as usize]);
    }
    fn put(&mut self, id: usize) {
        (self.hot, self.keys) = (Some(id), true);
        if let (Kind::Setup(s), Some(h)) = (&mut self.kind, self.hits.iter().find(|h| h.1 == id)) {
            s.reveal(h.0);
        }
        if !self.is_start() {
            self.field = Some(id).filter(|i| self.is_calendar() && (*i == NAME || *i == TIME));
        }
    }
}
impl Drop for Float {
    fn drop(&mut self) {
        self.thumbs = None;
        let _ = self.window.Close();
        unsafe {
            let _ = windows::Win32::System::Ole::RevokeDragDrop(self.input);
            let _ = DestroyWindow(self.input);
            let _ = DestroyWindow(self.show);
        }
    }
}
fn is_day(id: usize) -> bool {
    id > DAY && id <= DAY + 31
}

impl Dock {
    pub fn open_float(&mut self, kind: Kind, tile: Option<usize>, x: f32, y: f32) -> Result<()> {
        unsafe {
            let k = self.scale;
            let ((sw, sh), edge) = (self.span(), self.set.edge);
            // (who had the keyboard, also when one takes over from another)
            let front = GetForegroundWindow();
            let back = self.float.as_ref().filter(|f| f.input == front).map_or(if win::is_shell(front) { win::hwnd(self.front) } else { front }, |f| f.back);
            self.close_float(false)?;
            // (as the sums see it: `size.1` is how far it reaches from the dock)
            let (size, most) = kind.size(&self.gfx, &time());
            let (size, most) = (edge.turn(size), edge.turn(most));
            let fits = ((sw - 20.0) / most.0).min(1.0);
            let menu = matches!(kind, Kind::Menu { .. });
            let tip = matches!(kind, Kind::Tip(_));
            let zoom = match kind {
                Kind::Setup(_) => fits.min((self.y - 40.0) / most.1),
                Kind::Calendar(_) | Kind::Start(_) | Kind::Panel(_) | Kind::Walls(_) | Kind::Recents(_) | Kind::Tray(_) => self.z.panel.min(fits).min((self.y - 24.0) / most.1),
                _ => ((sw - 20.0) / size.0).min(1.0).min((self.y - 20.0) / size.1),
            };
            // (a menu of the dock stands over it, not on it)
            let bottom = if menu { (if y >= self.y { self.roof(x) - 6.0 } else { y - 2.0 }).clamp(size.1 + 8.0, sh - 8.0) } else if tip { self.roof(x) - 4.0 } else if matches!(kind, Kind::Setup(_)) { sh - TALLEST - ABOVE } else { sh - self.z.bar - ABOVE }; // (Settings stays clear of any size)
            let r = self.real(float_rect(x, bottom, size, zoom, sw, menu));
            // (its window has room for all it can become)
            let all = self.real(float_rect(x, bottom, most, zoom, sw, menu));
            let from = (((all.x.min(r.x) - REACH) * k).floor() / k, ((all.y - REACH) * k).floor() / k);
            let (w, h) = (((all.w.max(r.w) + 2.0 * REACH + 1.0) * k).ceil(), ((all.h + 2.0 * REACH + 1.0) * k).ceil());

            let inst = GetModuleHandleW(None)?.into();
            let base = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let (l, t) = (self.screen.left + (from.0 * k).round() as i32, self.screen.top + (from.1 * k).round() as i32);
            let show = CreateWindowExW(base | WS_EX_TRANSPARENT | WS_EX_LAYERED, w!("NimbusRustShow"), None, WS_POPUP, l, t, w as i32, h as i32, None, None, Some(inst), None)?;
            see_through(show)?;
            let input = CreateWindowExW(base, CLASS, None, WS_POPUP, 0, 0, 1, 1, None, None, Some(inst), None)?;
            let window = self.gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(show, false)?;
            let root = self.gfx.compositor.CreateContainerVisual()?;
            window.SetRoot(&root)?;
            let stage = self.gfx.compositor.CreateContainerVisual()?;
            root.Children()?.InsertAtTop(&stage)?;
            let tone = Tone::new(self.black_ink);
            let pill = Pill::new(&self.gfx, &self.style, (w, h), if menu || tip { tone.over } else { tone.coat }, self.black_ink, &stage)?;
            let content = self.gfx.layer()?;
            stage.Children()?.InsertAtTop(&content.visual)?;
            let thumbs = matches!(kind, Kind::Previews { .. }).then(|| Thumbs::new(show.0 as isize));
            let start = matches!(kind, Kind::Start(_));
            let field = start.then_some(SEARCH);
            self.float = Some(Float { input, show, window, stage, pill, content, thumbs, film: None, kind, tone, tile, at: (x, bottom), r, from, zoom, hits: vec![], hot: None, down: None, grab: None, keys: false, field, inside: false, with: (false, false), mouse: LPARAM(-1), half: None, back });
            if start || matches!(self.float, Some(Float { kind: Kind::Recents(_), .. })) {
                log("drop", drag::accept(input, false));
            }
            self.fit()?;
            self.refresh_float(&win::windows())?;

            let Some(f) = &self.float else { return Ok(()) };
            let s = &f.stage;
            let middle = self.real(rect(x, bottom, 0.0, 0.0));
            s.SetCenterPoint(Vector3 { X: (middle.x - from.0) * k, Y: (middle.y - from.1) * k, Z: 0.0 })?;
            let (away, way) = edge.out();
            match f.kind {
                _ if self.still => {}
                Kind::Menu { .. } => animate(s, h!("Opacity"), Some(0.0), 1.0, FADE_IN)?,
                Kind::Previews { .. } | Kind::Tip(_) => {
                    animate(s, h!("Opacity"), Some(0.0), 1.0, PEEK)?;
                    animate(s, away, Some(6.0 * k * way), 0.0, PEEK)?;
                }
                Kind::Calendar(_) | Kind::Start(_) | Kind::Panel(_) | Kind::Walls(_) | Kind::Recents(_) | Kind::Tray(_) | Kind::Setup(_) => {
                    animate(s, h!("Opacity"), Some(0.0), 1.0, (0.16, STRONG))?;
                    if !win::calm() {
                        spring(s, away, 14.0 * k * way, 0.0)?;
                        spring(s, h!("Scale.X"), 0.985, 1.0)?;
                        spring(s, h!("Scale.Y"), 0.985, 1.0)?;
                    }
                }
            }
            let _ = ShowWindow(show, SW_SHOWNOACTIVATE);
            self.nudge_island();
            let Some(f) = &self.float else { return Ok(()) };
            if tip {
                return Ok(()); // (nothing to press on it)
            }
            let _ = ShowWindow(input, SW_SHOWNOACTIVATE);
            if !f.is_previews() && test("nofocus").is_none() {
                win::focus(input);
            }
            self.light()
        }
    }

    /// Gives it the size its contents need now, and draws it all.
    fn fit(&mut self) -> Result<()> {
        let (k, edge, room) = (self.scale, self.set.edge, self.room());
        let Some(f) = &mut self.float else { return Ok(()) };
        let size = edge.turn(f.kind.size(&self.gfx, &time()).0);
        f.r = edge.real(float_rect(f.at.0, f.at.1, size, f.zoom, edge.turn(room).0, f.is_menu()), room);
        // whole pixels, so text and edges are sharp
        let q = |v: f32| (v * k).round() / k;
        let (r, b) = (q(f.r.right()), q(f.r.bottom()));
        f.r = rect(q(f.r.x), q(f.r.y), r - q(f.r.x), b - q(f.r.y));
        let r = f.r;
        if f.is_menu() || f.is_tip() {
            f.pill.shape(r, f.from, if f.is_tip() { 8.0 } else { 12.0 }, k)?;
            f.pill.set_frosted(true)?;
        } else {
            let look = Look::panel(self.set.glass, 18.0 * f.zoom, r.h.min(r.w) / 2.0, self.black_ink);
            f.pill.draw(r, f.from, look, k, &self.wall, &mut Mould::default())?;
        }
        f.content.visual.SetOffset(Vector3 { X: ((r.x - f.from.0) * k).round(), Y: ((r.y - f.from.1) * k).round(), Z: 0.0 })?;
        f.paint(k)?;
        if let (Kind::Previews { cards, .. }, Some(t)) = (&f.kind, &mut f.thumbs) {
            let list: Vec<_> = cards.iter().enumerate().filter(|c| !c.1.small).map(|(i, c)| (c.hwnd, picture(i).scale(f.zoom).offset(r.x - f.from.0, r.y - f.from.1).scale(k))).collect();
            t.show(&list, 8.0 * f.zoom * k);
        }
        unsafe {
            SetWindowPos(f.input, Some(HWND_TOPMOST), self.screen.left + (r.x * k).round() as i32, self.screen.top + (r.y * k).round() as i32, (r.w * k).round() as i32, (r.h * k).round() as i32, SWP_NOACTIVATE)
        }
    }

    /// Fades it out; `focus` gives the keyboard back to where it was.
    pub fn close_float(&mut self, focus: bool) -> Result<()> {
        let Some(mut f) = self.float.take() else { return Ok(()) };
        let k = self.scale;
        unsafe {
            if focus && GetForegroundWindow() == f.input {
                let _ = SetForegroundWindow(f.back);
            }
            let _ = ShowWindow(f.input, SW_HIDE);
            SetTimer(Some(self.input), T_LEFT, 180, None);
            SetTimer(Some(self.input), T_TUCK, 700, None);
        }
        (f.thumbs, f.film) = (None, None);
        if f.is_start() || matches!(f.kind, Kind::Recents(_) | Kind::Setup(_)) {
            self.shelf.borrow_mut().rest();
        }
        if matches!(f.kind, Kind::Panel(_)) {
            crate::scan::stop();
        }
        if matches!(f.kind, Kind::Tray(_)) {
            tray::Icons::close();
        }
        if matches!(f.kind, Kind::Setup(_)) {
            self.desk = None;
            self.ask_use();
            self.mark()?;
        }
        let (time, small, down) = match f.kind {
            Kind::Menu { .. } => (0.11, 0.98, 0.0),
            Kind::Previews { .. } | Kind::Tip(_) => (0.12, 1.0, 6.0),
            Kind::Calendar(_) | Kind::Start(_) | Kind::Panel(_) | Kind::Walls(_) | Kind::Recents(_) | Kind::Tray(_) | Kind::Setup(_) => (0.15, 0.985, 10.0),
        };
        animate(&f.stage, h!("Opacity"), None, 0.0, (time, STRONG))?;
        let (away, way) = self.set.edge.out();
        animate(&f.stage, away, None, down * k * way, (time, STRONG))?;
        animate(&f.stage, h!("Scale.X"), None, small, (time, STRONG))?;
        animate(&f.stage, h!("Scale.Y"), None, small, (time, STRONG))?;
        if matches!(f.kind, Kind::Panel(_)) {
            sense::ask(sense::Ask::Show(sense::More::Nothing));
            hub::open(None);
        }
        self.leaving.push((Instant::now(), f));
        self.nudge_island();
        self.light()
    }

    /// Windows changed: the glass frosts or clears, previews follow their windows.
    pub fn refresh_float(&mut self, list: &[win::Win]) -> Result<()> {
        let Some(r) = self.float.as_ref().map(|f| f.r) else { return Ok(()) };
        let behind = self.behind(list, r);
        let Some(f) = &mut self.float else { return Ok(()) };
        if !f.is_menu() && !f.is_tip() {
            f.pill.set_frosted(behind)?;
        }
        if let Kind::Previews { target, cards, .. } = &mut f.kind {
            let now = self.apps.iter().find(|a| a.id == *target).map_or(vec![], |a| cards_of(&a.windows));
            if now.is_empty() {
                return self.close_float(false);
            }
            if now.len() != cards.len() || now.iter().zip(cards.iter()).any(|(a, b)| (a.hwnd, a.small, &a.title) != (b.hwnd, b.small, &b.title)) {
                if now.len() > cards.len() {
                    self.close_float(false)?; // (it needs a larger window)
                    return self.hovered();
                }
                (*cards, f.hot) = (now, None);
                return self.fit();
            }
        }
        Ok(())
    }
    /// An open panel or label shows what is known now.
    pub fn float_now(&mut self) -> Result<()> {
        let now = &self.now;
        let Some(f) = &mut self.float else { return Ok(()) };
        if let (Kind::Recents(r), Some(i)) = (&mut f.kind, f.tile) {
            if !r.update(now.recents.clone()) {
                return Ok(());
            }
            // (what comes while it is open is seen)
            if now.recents.top().1 > 0 {
                recents::saw(&self.tiles[i].w);
                self.config = win::config_stamp();
            }
            return f.paint(self.scale);
        }
        if let Kind::Setup(s) = &mut f.kind {
            return if s.look(now, &self.own, &time()) { f.paint(self.scale) } else { Ok(()) };
        }
        match (&mut f.kind, f.tile) {
            (Kind::Panel(p), _) => p.update(now),
            (Kind::Tip(s), Some(i)) => {
                let say = tiles::tip(&self.tiles[i].w, now).unwrap_or_default();
                if *s == say {
                    return Ok(());
                }
                *s = say;
            }
            _ => return Ok(()),
        }
        self.fit()
    }
    /// The slider under the finger: how loud it is, or the keyboard's colour.
    fn float_slide(&mut self, h: HWND, l: LPARAM) -> Result<bool> {
        let k = self.scale;
        if let Some(f) = self.float.as_mut().filter(|f| f.input == h) {
            let x = f.place(l, k).0;
            if let (Kind::Setup(s), Some((_, id))) = (&mut f.kind, f.grab) {
                if s.slide(id, x) {
                    let new = s.set.clone();
                    f.paint(k)?;
                    self.change(new)?;
                }
                return Ok(true);
            }
        }
        let Some(f) = self.float.as_mut().filter(|f| f.input == h && matches!(f.grab, Some((_, i)) if cards::Card::slides(i)) && matches!(f.kind, Kind::Panel(_))) else { return Ok(false) };
        let (x, y) = f.place(l, k);
        if let (Kind::Panel(Panel { what: What::Extra(_), card, .. }), Some((_, id))) = (&f.kind, f.grab) {
            if let Some(e) = card.slider(id) {
                return self.small(e, Panel::slide(x)).map(|_| true);
            }
        }
        if let Kind::Panel(p @ Panel { what: What::Keys, .. }) = &mut f.kind {
            p.shine.slide(f.grab.map_or(keys::HUE, |g| g.1), (x, y));
            f.paint(k)?;
            self.shine(false)?;
            return Ok(true);
        }
        let to = Panel::slide(x);
        if let Kind::Panel(p @ Panel { what: What::Media, .. }) = &mut f.kind {
            p.player.pull = Some(to / 100.0);
            f.paint(k)?;
            return Ok(true);
        }
        self.sound(Some(to))?;
        Ok(true)
    }
    /// Settings opens, for one widget or as a whole.
    /// The calendar that is open shows what came from its links.
    pub fn renew_calendar(&mut self) -> Result<()> {
        let k = self.scale;
        match &mut self.float {
            Some(f) => { if let Kind::Calendar(c) = &mut f.kind { c.renew(); return f.paint(k); } Ok(()) }
            None => Ok(()),
        }
    }
    pub fn open_setup(&mut self, i: Option<usize>) -> Result<()> {
        let x = self.middle();
        let w = i.map(|i| self.tiles[i].w.clone());
        // (Start has no picture of its own)
        self.own.apps = self.apps.iter().filter(|a| a.start || a.icon.is_some()).map(|a| a.icon.clone()).collect();
        let empty = w.as_ref().filter(|w| w.what == What::Pill).map(|w| w.zone);
        let mut s = Setup::new(self.set.clone(), w.filter(|_| empty.is_none()).map(|w| w.uid), self.own.clone(), self.shelf.clone());
        if let Some(z) = empty {
            s.fill(z);
        }
        s.look(&self.now, &self.own, &time());
        self.open_float(Kind::Setup(s.into()), None, x, 0.0)?;
        self.write_setup();
        self.ask_use();
        self.mark()
    }
    /// The page with a text field has the keyboard in it.
    fn write_setup(&mut self) {
        if let Some(f) = &mut self.float {
            if let Kind::Setup(s) = &mut f.kind {
                f.field = s.caret();
            }
        }
    }
    /// Does what was changed in Settings: it is written, and the dock follows.
    pub fn settle_setup(&mut self, what: setup::Do) -> Result<Option<Box<dyn FnOnce()>>> {
        let h = self.input;
        match what {
            setup::Do::Nothing => return Ok(None),
            setup::Do::Again => {}
            setup::Do::Pin(p) => return Ok(Some(self.pin(p))),
            setup::Do::Close => { self.close_float(true)?; return Ok(None); }
            setup::Do::Quit => { self.close_float(false)?; return Ok(Some(Box::new(move || chosen(h, 3, None)))); }
            setup::Do::Ask(out) => {
                let over = self.float.as_ref().map(|f| f.input);
                return Ok(over.map(|over| Box::new(move || if let Err(e) = win::carry_settings(over, out) { say(h, &format!("Couldn't do it: {e}")) }) as Box<dyn FnOnce()>));
            }
            setup::Do::Save(save) => {
                let done = save();
                self.config = win::config_stamp();
                let new = win::settings();
                if let Some(Float { kind: Kind::Setup(s), .. }) = &mut self.float {
                    s.renew(new.clone());
                }
                if self.change(new)? { self.hold_room() } else { unsafe { PostMessageW(Some(h), WM_REBUILD, WPARAM(0), LPARAM(0))? } }
                if let Err(e) = done {
                    self.fit()?;
                    return Ok(Some(Box::new(move || say(h, &format!("Couldn't save it: {e}")))));
                }
            }
        }
        self.write_setup();
        self.ask_use();
        self.mark()?;
        let Some(f) = &mut self.float else { return Ok(None) };
        if let Kind::Setup(s) = &mut f.kind {
            s.look(&self.now, &self.own, &time());
        }
        self.fit()?;
        // (another page: what is under the pointer is another thing)
        let k = self.scale;
        if let Some(f) = self.float.as_mut() {
            let hot = if f.keys { f.hot.filter(|h| f.hits.iter().any(|i| i.1 == *h)) } else { f.under(f.mouse, k) };
            if hot != f.hot {
                f.hot = hot;
                f.paint(k)?;
            }
        }
        Ok(None)
    }
    /// Gives the keyboard the colour in its panel, and remembers it once it is chosen.
    fn shine(&mut self, chosen: bool) -> Result<()> {
        let Some(Float { kind: Kind::Panel(p), tile: Some(i), .. }) = &self.float else { return Ok(()) };
        sense::ask(sense::Ask::Color(p.shine.bytes()));
        // (its tile follows too)
        self.kept.light = p.shine.color;
        if chosen {
            p.shine.keep(&self.tiles[*i].w).unwrap_or_else(|e| eprintln!("colour: {e}"));
            self.kept = remember(&self.set.widgets);
        }
        // (a colour picked with the light off turns it on)
        if matches!(&self.now.keys, Some(Some(k)) if k.level == 0) { self.lamp(2) } else { self.tell() }
    }
    /// The slider was let go.
    fn slid(&mut self, h: HWND) -> Result<()> {
        let grab = self.float.as_mut().filter(|f| f.input == h).and_then(|f| f.grab.take());
        if let (Some(Float { kind: Kind::Setup(s), .. }), Some((_, id))) = (&self.float, grab) {
            let what = s.slid(id);
            if let Some(f) = &mut self.float {
                f.down = None; // (that was all of it)
            }
            return self.settle_setup(what).map(|then| if let Some(then) = then { then() });
        }
        let done = grab.is_some_and(|g| matches!(g.1, SLIDER | keys::SHADE));
        if let Some(Float { kind: Kind::Panel(p @ Panel { what: What::Media, .. }), .. }) = self.float.as_mut().filter(|_| done) {
            p.player.slid().into_iter().for_each(media::act);
            return Ok(());
        }
        if done && matches!(&self.float, Some(Float { kind: Kind::Panel(Panel { what: What::Keys, .. }), .. })) { self.shine(true) } else { Ok(()) }
    }
    /// Something was moved on the dock: Settings lists it there too.
    pub fn tell_setup(&mut self) -> Result<()> {
        let Some(Float { kind: Kind::Setup(s), .. }) = &mut self.float else { return Ok(()) };
        s.renew(self.set.clone());
        self.fit()
    }
    /// The icons in the tray changed.
    pub fn trayed(&mut self) -> Result<()> {
        if !self.away {
            self.tell()?;
        }
        match &mut self.float {
            Some(Float { kind: Kind::Tray(t), tile: Some(i), .. }) => if t.update(&self.tiles[*i].w.tray, tray::now().as_deref()) { self.fit() } else { Ok(()) },
            Some(Float { kind: Kind::Setup(_), .. }) => self.float_now(),
            _ => Ok(()),
        }
    }
    /// The tray's icon under the pointer or the keyboard is clicked: the panel goes, then its app is told.
    fn tray_click(&mut self, right: bool) -> Option<Box<dyn FnOnce()>> {
        let f = self.float.as_ref()?;
        let (Kind::Tray(t), Some(id)) = (&f.kind, f.hot) else { return None };
        let r = f.hits.iter().find(|h| h.1 == id)?.0;
        let (item, r) = (t.item(id)?.clone(), tray::on_screen(r, (f.r.x, f.r.y), f.zoom, self.scale, self.screen));
        if right {
            return Some(Box::new(move || icon_menu(POINT { x: (r.left + r.right) / 2, y: r.top }, (item, r))));
        }
        let then = item.press(tray::Press::Left, r);
        log("close", self.close_float(false));
        Some(then)
    }
    /// Wallpapers came.
    pub fn pictures(&mut self) -> Result<()> {
        let k = self.scale;
        let Some(f) = &mut self.float else { return Ok(()) };
        let Kind::Walls(w) = &mut f.kind else { return Ok(()) };
        if w.news() { f.paint(k) } else { Ok(()) }
    }
    pub fn tick_float(&mut self) -> Result<()> {
        let k = self.scale;
        if let Some(f) = &mut self.float {
            if let Kind::Recents(r) = &mut f.kind {
                return if r.tick() { f.paint(k) } else { Ok(()) };
            }
        }
        // (the ones that tell the time)
        if matches!(&self.float, Some(Float { kind: Kind::Setup(_), .. })) {
            return self.float_now();
        }
        self.float.as_mut().filter(|f| f.is_calendar() || matches!(f.kind, Kind::Panel(Panel { what: What::Weather | What::Media | What::Extra(_), .. }))).map_or(Ok(()), |f| f.paint(k))
    }

    /// Start opens over the middle of the docks, or closes.
    pub fn toggle_start(&mut self) -> Result<()> {
        if self.float.as_ref().is_some_and(|f| f.is_start()) {
            return self.close_float(true);
        }
        if self.tucked {
            self.tucked = false;
            self.settle()?; // (the dock comes along)
        }
        let start = Start::new(self.shelf.clone(), self.z.panel * self.scale, self.set.pins.clone());
        self.open_float(Kind::Start(start), None, self.middle(), 0.0)
    }
    /// Apps, files or icons were read.
    pub fn news(&mut self) -> Result<()> {
        let (new, k) = (self.shelf.borrow_mut().news(), self.scale);
        let Some(f) = self.float.as_mut().filter(|_| new) else { return Ok(()) };
        match &mut f.kind {
            Kind::Start(s) => { s.search(); }
            Kind::Recents(r) => { r.renew(); }
            Kind::Setup(_) => {}
            _ => return Ok(()),
        }
        f.paint(k)
    }
    /// The dock's pins changed while Start is open.
    fn docked(&mut self) -> Result<()> {
        let k = self.scale;
        let Some(f) = &mut self.float else { return Ok(()) };
        let Kind::Start(s) = &mut f.kind else { return self.tell_setup() };
        s.docked = self.set.pins.clone();
        f.paint(k)
    }
    /// Pins this app, or takes it off the dock.
    fn pin(&self, p: Pin) -> Box<dyn FnOnce()> {
        let pin = self.set.pins.iter().position(|q| q.is(&p.target, &p.exe));
        let (input, app) = (self.input, Picked { target: p.target, exe: p.exe, name: p.name, start: false, pin, windows: vec![], front: 0 });
        Box::new(move || {
            chosen(input, 2, Some(app));
            dock(|d| log("pins", d.docked()));
        })
    }
    /// The list of apps to choose from.
    pub fn choose_apps(&mut self) -> Result<()> {
        self.open_setup(None)?;
        self.float.as_mut().and_then(|f| f.set_up()).into_iter().for_each(|s| s.choose());
        self.write_setup();
        self.fit()
    }
    pub fn gliding(&self) -> bool {
        self.float.as_ref().is_some_and(|f| match &f.kind { Kind::Start(s) => s.moving(), Kind::Walls(w) => w.moving(), Kind::Recents(r) => r.moving(), Kind::Setup(s) => s.moving(), _ => false })
    }
    /// The list in Start or the wallpapers move on; what is under a still pointer changes with it.
    pub fn glide(&mut self) -> Result<()> {
        let k = self.scale;
        let Some(f) = &mut self.float else { return Ok(()) };
        let moved = match &mut f.kind { Kind::Start(s) => s.glide(), Kind::Walls(w) => w.glide(), Kind::Recents(r) => r.glide(), Kind::Setup(s) => s.glide(), _ => false };
        if !moved {
            return Ok(());
        }
        f.paint(k)?;
        if f.inside && !f.keys {
            let hot = f.under(f.mouse, k);
            if hot != f.hot {
                f.hot = hot;
                return f.paint(k);
            }
        }
        Ok(())
    }
    fn float_wheel(&mut self, h: HWND, by: i16) {
        if let Some(Float { kind: Kind::Start(s), .. }) = self.float.as_mut().filter(|f| f.input == h) {
            s.wheel(by as f32 / 120.0 * 3.0);
        } else if let Some(Float { kind: Kind::Walls(w), .. }) = self.float.as_mut().filter(|f| f.input == h) {
            w.wheel(by as f32);
        } else if let Some(Float { kind: Kind::Recents(r), .. }) = self.float.as_mut().filter(|f| f.input == h) {
            r.wheel(by as f32);
        } else if let Some(Float { kind: Kind::Setup(s), .. }) = self.float.as_mut().filter(|f| f.input == h) {
            s.wheel(by as f32);
        } else if self.float.as_ref().is_some_and(|f| f.input == h && matches!(&f.kind, Kind::Panel(p) if p.what == What::Volume)) {
            if let Some(Some(s)) = &self.now.sound {
                let to = (s.level + by as f32 / 120.0 * 2.0).round();
                log("sound", self.sound(Some(to)));
            }
        }
    }
    /// The menu of what is chosen in Start or Recents.
    fn start_menu(&mut self, h: HWND) -> Result<()> {
        let k = self.scale;
        let Some(f) = self.float.as_mut().filter(|f| f.input == h) else { return Ok(()) };
        let at = f.place(f.mouse, k);
        if let (Kind::Recents(r), None) = (&mut f.kind, f.hot) {
            r.open_menu(None, at);
            return f.paint(k);
        }
        let Some(id) = f.hot else { return Ok(()) };
        // (from the keyboard it opens at the thing itself)
        let at = if f.keys { f.hits.iter().find(|h| h.1 == id).map_or(at, |h| (h.0.x + 40.0, h.0.cy())) } else { at };
        let first = match &mut f.kind {
            Kind::Start(s) => s.open_menu(id, at, &self.set.pins),
            Kind::Recents(r) => r.open_menu(Some(id), at),
            _ => return Ok(()),
        };
        if f.keys {
            f.hot = first.or(f.hot);
        }
        f.paint(k)
    }
    fn start_key(&mut self, key: VIRTUAL_KEY) -> Result<()> {
        let k = self.scale;
        let Some(f) = &mut self.float else { return Ok(()) };
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let on = f.hot.filter(|_| f.keys || matches!(&f.kind, Kind::Start(s) if !s.query.text.is_empty()));
        let Kind::Start(s) = &mut f.kind else { return Ok(()) };
        let words = !s.query.text.is_empty();
        let edit = match key {
            VK_BACK => Some(Edit::Back),
            VK_DELETE => Some(Edit::Delete),
            VK_LEFT if words && !s.aside(on, false) => Some(Edit::Left),
            VK_RIGHT if words && !s.aside(on, true) => Some(Edit::Right),
            VK_HOME if words => Some(Edit::Home),
            VK_END if words => Some(Edit::End),
            _ => None,
        };
        let to = match key {
            VK_ESCAPE => {
                if !s.back() {
                    return self.close_float(true);
                }
                (f.hot, f.keys) = (None, false);
                return f.paint(k);
            }
            VK_TAB => {
                f.step(if shift { -1 } else { 1 });
                if let (Kind::Start(s), Some(id)) = (&mut f.kind, f.hot) {
                    s.reveal(id);
                }
                return f.paint(k);
            }
            VK_UP | VK_DOWN if s.has_menu() => {
                f.step(if key == VK_UP { -1 } else { 1 });
                return f.paint(k);
            }
            VK_APPS | VK_F10 if key == VK_APPS || shift => {
                f.keys = f.hot.is_some();
                let h = f.input;
                return self.start_menu(h);
            }
            _ if s.has_menu() => return Ok(()),
            _ if edit.is_some() => {
                f.hot = edit.and_then(|e| s.typed(e));
                f.keys = false;
                return f.paint(k);
            }
            VK_UP => s.next(on, (0, -1), &f.hits),
            VK_DOWN => s.next(on, (0, 1), &f.hits),
            VK_LEFT => s.next(on, (-1, 0), &f.hits),
            VK_RIGHT => s.next(on, (1, 0), &f.hits),
            VK_PRIOR | VK_NEXT if on.is_some_and(|o| start::group(o) == start::group(s.ends(false))) => s.next(on, (0, if key == VK_PRIOR { -9 } else { 9 }), &f.hits),
            VK_HOME | VK_END => Some(s.ends(key == VK_END)),
            _ => return Ok(()),
        };
        if let Some(id) = to {
            s.reveal(id);
            f.put(id);
        }
        f.paint(k)
    }

    /// The pointer has rested on an app, or has left it.
    pub fn hovered(&mut self) -> Result<()> {
        let open = self.float.as_ref().map(|f| match &f.kind { Kind::Previews { target, .. } => Some((target.clone(), f.inside)), _ => None });
        let (over, open) = match (self.over.clone(), open) {
            (_, Some(None)) => return Ok(()), // (a menu or a panel stays)
            (over, open) => (over, open.flatten()),
        };
        match (over, open) {
            (Some(Over::App(t)), open) if !self.away && open.as_ref().is_none_or(|o| o.0 != t) => {
                let Some(a) = self.apps.iter().find(|a| a.id == t && !a.windows.is_empty()) else { return Ok(()) };
                let kind = Kind::Previews { target: t, icon: a.icon.clone(), cards: cards_of(&a.windows) };
                let x = a.x + self.z.app * a.s / 2.0;
                self.open_float(kind, None, x, 0.0)
            }
            (Some(Over::Tile(i)), open) if !self.away && open.as_ref().is_none_or(|o| !o.1) => {
                let t = &self.tiles[i];
                let Some(say) = self.tip_of(i) else { return Ok(()) };
                self.open_float(Kind::Tip(say), Some(i), t.x + t.wide / 2.0, 0.0)
            }
            (Some(Over::Name(t)), open) if !self.away && open.as_ref().is_none_or(|o| !o.1) => {
                let Some(a) = self.apps.iter().find(|a| a.id == t) else { return Ok(()) };
                self.open_float(Kind::Tip(a.name.clone()), None, a.x + self.z.app * a.s / 2.0, 0.0)
            }
            (None, Some((_, false))) => self.close_float(false),
            _ => Ok(()),
        }
    }

    fn float_point(&mut self, h: HWND, at: Option<LPARAM>) -> Result<()> {
        let k = self.scale;
        let Some(f) = self.float.as_mut().filter(|f| f.input == h) else { return Ok(()) };
        f.inside = at.is_some();
        if f.is_previews() {
            unsafe { if at.is_some() { let _ = KillTimer(Some(self.input), T_HOVER); } else { SetTimer(Some(self.input), T_HOVER, 280, None); } }
        }
        if let Some(l) = at {
            if l == f.mouse {
                return Ok(()); // (Windows repeats it when something opens under a still pointer)
            }
            f.mouse = l;
            let to = f.place(l, k);
            if f.files().is_some_and(|r| r.stretch(to)) {
                return f.paint(k);
            }
        }
        let hot = at.and_then(|l| f.under(l, k));
        if (hot, false) != (f.hot, f.keys) {
            (f.hot, f.keys, f.down) = (hot, false, None);
            if let Kind::Start(s) = &mut f.kind {
                s.point(hot);
            }
            f.paint(k)?;
        }
        Ok(())
    }
    fn float_press(&mut self, h: HWND, l: LPARAM, with: (bool, bool)) -> Result<()> {
        let k = self.scale;
        self.float.as_mut().filter(|f| f.input == h).map_or(Ok(()), |f| {
            (f.down, f.with) = (f.hot, with);
            if let (Kind::Tray(t), Some(item)) = (&f.kind, f.hot) {
                let mut from = POINT { x: xy(l).0, y: xy(l).1 };
                unsafe {
                    let _ = ClientToScreen(h, &mut from);
                    SetCapture(h);
                }
                self.pull = t.item(item).map(|i| Pull { item: i.clone(), from, dock: false, moved: false, cursor: None });
            }
            let at = f.place(l, k);
            if f.hot.is_none() && f.files().is_some_and(|r| r.begin(at, with.0)) {
                unsafe { SetCapture(h); }
            }
            f.grab = f.down.filter(|i| f.is_start() || (matches!(f.kind, Kind::Setup(_)) && Setup::is_slider(*i)) || matches!(f.kind, Kind::Recents(_)) || (cards::Card::slides(*i) && matches!(f.kind, Kind::Panel(_)))).map(|i| (l, i));
            if f.grab.is_some() {
                unsafe { SetCapture(h); } // (a quick hand is outside before the next message)
                if matches!(f.kind, Kind::Recents(_)) && with == (false, false) {
                    unsafe { SetTimer(Some(self.input), T_HOLD, 420, None); }
                }
            }
            f.paint(k)
        })?;
        let mut p = POINT { x: xy(l).0, y: xy(l).1 };
        unsafe { let _ = ClientToScreen(h, &mut p); }
        self.hold_card(h, p);
        self.float_slide(h, l).map(|_| ())
    }
    /// The button has been held on a file of Recents, without moving.
    pub fn held(&mut self) -> Result<()> {
        let k = self.scale;
        let Some(f) = &mut self.float else { return Ok(()) };
        let (Some((_, id)), Kind::Recents(r)) = (f.grab.filter(|g| f.down == Some(g.1)), &mut f.kind) else { return Ok(()) };
        if r.hold(id) {
            (f.grab, f.down, f.hot) = (None, None, None);
            f.paint(k)?;
        }
        Ok(())
    }
    /// The app or file that is being pulled away, once it is more than a click.
    fn float_pull(&mut self, h: HWND, l: LPARAM) -> Option<drag::Grab> {
        let k = self.scale;
        let f = self.float.as_mut().filter(|f| f.input == h)?;
        let ((x, y), (from, id)) = (xy(l), f.grab.filter(|_| f.is_start() || matches!(f.kind, Kind::Recents(_)))?);
        let (x0, y0) = xy(from);
        if unsafe { (x - x0).abs() <= GetSystemMetrics(SM_CXDRAG) && (y - y0).abs() <= GetSystemMetrics(SM_CYDRAG) } {
            return None;
        }
        f.grab = None;
        let what = match &f.kind { Kind::Start(s) => s.grab(id), Kind::Recents(r) => r.grab(id), _ => None }?;
        f.down = None;
        log("pull", f.paint(k));
        Some(what)
    }
    fn float_key(&mut self, key: VIRTUAL_KEY) -> Result<()> {
        if self.float.as_ref().is_some_and(|f| f.is_start()) {
            return self.start_key(key);
        }
        let k = self.scale;
        let Some(f) = &mut self.float else { return Ok(()) };
        let by: i32 = match key {
            VK_LEFT => -1,
            VK_RIGHT => 1,
            VK_UP => -7,
            VK_DOWN => 7,
            _ => 0,
        };
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        if let Kind::Recents(r) = &mut f.kind {
            if r.typing() {
                match key {
                    VK_ESCAPE => r.finish(false),
                    VK_BACK => r.typed(Edit::Back),
                    VK_DELETE => r.typed(Edit::Delete),
                    VK_LEFT => r.typed(Edit::Left),
                    VK_RIGHT => r.typed(Edit::Right),
                    VK_HOME | VK_UP => r.typed(Edit::Home),
                    VK_END | VK_DOWN => r.typed(Edit::End),
                    VK_TAB => r.finish(true),
                    _ => return Ok(()),
                }
                return f.paint(k);
            }
            if r.has_menu() {
                match key {
                    VK_ESCAPE => f.hot = r.close_menu().filter(|_| f.keys),
                    VK_UP | VK_DOWN | VK_TAB => f.step(if key == VK_UP { -1 } else { 1 }),
                    _ => return Ok(()),
                }
                return f.paint(k);
            }
            match key {
                VK_ESCAPE if r.seeing() || r.unpick() => { r.glance(None); return f.paint(k); }
                VK_LEFT | VK_RIGHT if r.seeing() => {
                    if let Some(id) = r.beside(by) {
                        (f.hot, f.keys) = (Some(id), true);
                    }
                    return f.paint(k);
                }
                VK_BACK => { r.back(); f.hot = None; return f.paint(k); }
                VK_APPS | VK_F10 if f.hot.is_some() && (key == VK_APPS || shift) => {
                    f.keys = true;
                    let h = f.input;
                    return self.start_menu(h);
                }
                _ => {}
            }
        }
        if let (Kind::Walls(w), VK_ESCAPE) = (&mut f.kind, key) {
            if w.back() {
                return f.paint(k);
            }
        }
        if let (Kind::Panel(p), VK_ESCAPE) = (&mut f.kind, key) {
            if p.player.load.take().is_some() || p.card.back() {
                return self.fit();
            }
        }
        // (with the arrows among the pictures, they are not for the search)
        let among = f.keys && matches!(f.kind, Kind::Walls(_)) && key != VK_V;
        if let Some((field, _)) = f.writes().filter(|w| !among && (!w.0.text.is_empty() || key == VK_V)) {
            let edit = match key {
                VK_BACK => Edit::Back,
                VK_DELETE => Edit::Delete,
                VK_LEFT => Edit::Left,
                VK_RIGHT => Edit::Right,
                VK_HOME => Edit::Home,
                VK_END => Edit::End,
                VK_V if unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 => {
                    win::copied_text().trim().chars().for_each(|c| field.edit(Edit::Type(c)));
                    return f.paint(k);
                }
                _ => Edit::Type('\0'),
            };
            if edit != Edit::Type('\0') {
                field.edit(edit);
                f.keys = false;
                f.set_up().into_iter().for_each(|s| s.typed());
                return f.paint(k);
            }
        }
        if key == VK_ESCAPE {
            // (first the form, then the panel)
            if let Kind::Calendar(c) = &mut f.kind {
                if c.close_form() {
                    f.put(NEW); // (what Enter would do next)
                    return self.fit();
                }
            }
            return self.close_float(true);
        }
        if key == VK_TAB {
            f.step(if unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0 { -1 } else { 1 });
            return f.paint(k);
        }
        if let Kind::Walls(w) = &mut f.kind {
            let to = f.hot.filter(|_| f.keys).and_then(|h| w.go(h, match key { VK_UP => -3, VK_DOWN => 3, _ => by }));
            match (key, to) {
                (VK_PRIOR | VK_NEXT, _) => w.turn_page(key == VK_NEXT),
                (_, Some(id)) => f.put(id),
                _ if by != 0 => f.step(by.signum()),
                _ => return Ok(()),
            }
            return f.paint(k);
        }
        if let Kind::Recents(r) = &mut f.kind {
            let to = f.hot.filter(|_| f.keys).and_then(|h| r.go(h, match key { VK_UP => -4, VK_DOWN => 4, _ => by }, shift));
            match (key, to) {
                (VK_PRIOR | VK_NEXT, _) => r.turn_page(key == VK_NEXT),
                (_, Some(id)) => f.put(id),
                _ if by != 0 => f.step(by.signum()),
                _ => return Ok(()),
            }
            return f.paint(k);
        }
        if let (Kind::Setup(s), Some(id), VK_LEFT | VK_RIGHT) = (&mut f.kind, f.hot.filter(|i| f.keys && Setup::is_slider(*i)), key) {
            if s.step(id, by as f32) {
                let what = s.slid(id);
                self.settle_setup(what)?;
            }
            return Ok(());
        }
        if let (Kind::Panel(Panel { what: What::Extra(_), card, .. }), Some(id), VK_LEFT | VK_RIGHT) = (&f.kind, f.hot.filter(|i| f.keys && cards::Card::slides(*i)), key) {
            let hub = &self.now.hub;
            let (e, sound) = (card.slider(id), self.now.sound.as_ref().and_then(|s| s.as_ref()).map(|s| s.level));
            return match e {
                Some(Extra::Mic) => hub.mic.as_ref().and_then(|m| m.as_ref()).map(|m| m.0).map_or(Ok(()), |v| self.small(Extra::Mic, v as f32 + 5.0 * by as f32)),
                Some(e) => hub.bright.flatten().map_or(Ok(()), |v| self.small(e, v as f32 + 5.0 * by as f32)),
                None => sound.map_or(Ok(()), |v| self.sound(Some(v + 2.0 * by as f32))),
            };
        }
        if let (Kind::Panel(p @ Panel { what: What::Keys, .. }), Some(id @ (SLIDER | keys::SHADE)), VK_LEFT | VK_RIGHT) = (&mut f.kind, f.hot.filter(|_| f.keys), key) {
            p.shine.step(id, by as f32);
            f.paint(k)?;
            return self.shine(true);
        }
        if let (Kind::Panel(p @ Panel { what: What::Media, .. }), Some(SLIDER), VK_LEFT | VK_RIGHT) = (&f.kind, f.hot.filter(|_| f.keys), key) {
            p.player.step(5.0 * by as f64).into_iter().for_each(media::act);
            return Ok(());
        }
        let Kind::Calendar(c) = &mut f.kind else {
            if let (Kind::Panel(_), Some(SLIDER), VK_LEFT | VK_RIGHT, Some(Some(s))) = (&f.kind, f.hot.filter(|_| f.keys), key, &self.now.sound) {
                let to = s.level + 2.0 * by as f32;
                return self.sound(Some(to));
            }
            if by != 0 {
                f.step(by.signum());
            }
            return f.paint(k);
        };
        if let Some(field) = f.field {
            let what = match key {
                VK_BACK => Edit::Back,
                VK_DELETE => Edit::Delete,
                VK_LEFT => Edit::Left,
                VK_RIGHT => Edit::Right,
                VK_HOME => Edit::Home,
                VK_END => Edit::End,
                VK_UP | VK_DOWN => { f.step(by.signum()); return f.paint(k); }
                _ => return Ok(()),
            };
            c.edit(field, what);
            return f.paint(k);
        }
        if by != 0 {
            let day = match f.hot.filter(|h| is_day(*h)) {
                Some(h) => c.go(h, by),
                None => c.day(&time()),
            };
            f.put(day);
        } else if key == VK_PRIOR || key == VK_NEXT {
            c.turn(if key == VK_PRIOR { -1 } else { 1 });
        } else {
            return Ok(());
        }
        self.fit() // (another month can have more weeks)
    }
    /// Del, F2 and the keys with Ctrl in Recents: what to do when the dock is free again.
    fn file_key(&mut self, key: VIRTUAL_KEY) -> Option<Box<dyn FnOnce()>> {
        let k = self.scale;
        let f = self.float.as_mut()?;
        let Kind::Recents(r) = &mut f.kind else { return None };
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        let what = match key {
            _ if r.typing() => return None,
            VK_DELETE => r.key(5),
            VK_F2 => r.key(8),
            VK_C if ctrl => r.key(3),
            VK_X if ctrl => r.key(7),
            VK_V if ctrl => r.key(9),
            VK_A if ctrl => r.key(10),
            _ => return None,
        };
        log("file", f.paint(k));
        if let Do::Stay(then) = what { Some(then) } else { None }
    }
    fn float_type(&mut self, unit: u16) -> Result<bool> {
        let k = self.scale;
        let Some(f) = &mut self.float else { return Ok(false) };
        let c = match (f.half.take(), unit) {
            (_, 0xd800..=0xdbff) => { f.half = Some(unit); return Ok(false); }
            (Some(a), b) => char::decode_utf16([a, b]).next().and_then(|c| c.ok()),
            (None, b) => char::from_u32(b as u32),
        };
        let Some(c) = c else { return Ok(false) };
        if let Kind::Start(s) = &mut f.kind {
            let (menu, words) = (s.has_menu(), !s.query.text.is_empty());
            if c == '\r' || (c == ' ' && (menu || !words)) {
                return Ok(c == '\r' || menu || f.keys);
            }
            if !c.is_control() && !menu {
                (f.hot, f.keys) = (s.typed(Edit::Type(c)), false);
                f.paint(k)?;
            }
            return Ok(false);
        }
        if let Kind::Recents(r) = &mut f.kind {
            let done = match c {
                '\r' if r.typing() => { r.finish(true); true }
                _ if r.typing() => { r.typed(Edit::Type(c)); true }
                ' ' => r.glance(f.hot),
                _ => false,
            };
            if done {
                return f.paint(k).map(|_| false);
            }
        }
        let keys = f.keys;
        if let Some((field, enter)) = f.writes().filter(|_| !keys || c > ' ') {
            if c == '\r' && (enter == setup::CITY_SET || !field.text.is_empty()) {
                f.hot = Some(enter);
                return Ok(true);
            }
            if c >= ' ' && c != '\u{7f}' {
                field.edit(Edit::Type(c));
                f.keys = false;
                f.set_up().into_iter().for_each(|s| s.typed());
                return f.paint(k).map(|_| false);
            }
        }
        if c == '\r' || (c == ' ' && f.field.is_none()) {
            return Ok(true);
        }
        match (&mut f.kind, f.field) {
            (Kind::Calendar(cal), Some(field)) if !c.is_control() => cal.edit(field, Edit::Type(c)),
            (Kind::Menu { items, .. }, _) if !c.is_control() => {
                // its first letter; the same letter again goes to the next one
                let ids: Vec<usize> = items.iter().filter(|i| i.0 != 0 && i.1.to_lowercase().starts_with(&c.to_lowercase().to_string())).map(|i| i.0).collect();
                let at = f.hot.and_then(|h| ids.iter().position(|i| *i == h)).map_or(0, |i| i + 1);
                if !ids.is_empty() {
                    f.put(ids[at % ids.len()]);
                }
            }
            _ => return Ok(false),
        }
        f.paint(k)?;
        Ok(false)
    }

    /// Does what was pressed. What reaches outside the dock comes back, to be done when the dock is free again.
    fn float_act(&mut self, key: bool) -> Result<Option<Box<dyn FnOnce()>>> {
        let Some(f) = &mut self.float else { return Ok(None) };
        f.down = None;
        if let Kind::Start(s) = &mut f.kind {
            // (Enter while searching opens the chosen result, wherever the pointer is)
            let first = s.best().filter(|_| key && !f.keys && !s.has_menu());
            let Some(id) = first.or(f.hot) else { return Ok(None) };
            let from = s.menu_of();
            let what = s.act(id);
            // (the keyboard goes into a menu that opened, and back to where that came from)
            f.hot = if f.keys { s.first().or(from).or(f.hot) } else { f.hot };
            return Ok(match what {
                Do::Nothing => None,
                Do::Again => { f.paint(self.scale)?; None }
                Do::Stay(then) => { f.paint(self.scale)?; Some(then) }
                Do::Close(then) => { self.close_float(false)?; Some(then) }
                Do::Dock(p) => {
                    f.paint(self.scale)?;
                    Some(self.pin(p))
                }
            });
        }
        if let (Kind::Setup(s), Some(id)) = (&mut f.kind, f.hot) {
            let what = s.act(id);
            return self.settle_setup(what);
        }
        // (Enter in a text field adds what is written, wherever the pointer is)
        let Some(id) = f.field.filter(|_| key).map(|_| ADD).or(f.hot) else { return Ok(None) };
        match &mut f.kind {
            Kind::Menu { app, .. } => {
                let (app, input) = (app.take(), self.input);
                self.close_float(true)?;
                Ok(Some(Box::new(move || chosen(input, id, app))))
            }
            Kind::Previews { cards, .. } => {
                let Some(w) = cards.get((id - 1) / 2).map(|c| c.hwnd) else { return Ok(None) };
                if id % 2 == 0 {
                    unsafe { let _ = PostMessageW(Some(win::hwnd(w)), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                    return Ok(None); // (its card goes when the window has gone: it may ask to save first)
                }
                self.close_float(false)?;
                Ok(Some(Box::new(move || win::activate(win::hwnd(w)))))
            }
            Kind::Start(_) | Kind::Tip(_) | Kind::Setup(_) => Ok(None),
            Kind::Recents(r) => {
                let what = r.act(id, key, if key { (false, false) } else { f.with });
                f.paint(self.scale)?;
                // (another folder or filter: what is there now has another number)
                let hot = if f.keys { f.hot.filter(|h| f.hits.iter().any(|i| i.1 == *h)) } else { f.under(f.mouse, self.scale) };
                if hot != f.hot {
                    f.hot = hot;
                    f.paint(self.scale)?;
                }
                Ok(match what {
                    Do::Stay(then) => Some(then),
                    Do::Close(then) => { self.close_float(false)?; Some(then) }
                    _ => None,
                })
            }
            Kind::Tray(_) => Ok(self.tray_click(false)),
            Kind::Panel(p) => {
                let what = p.act(id);
                if p.what == What::Media || p.card.kind.is_some() {
                    self.fit()?; // (its pages aren't equally tall)
                } else {
                    f.paint(self.scale)?;
                }
                Ok(match what {
                    None | Some(Act::Again) => None,
                    Some(Act::Light(l)) => { self.lamp(l)?; None }
                    Some(Act::Shine) => { self.shine(true)?; self.fit()?; None }
                    Some(Act::Weather) => {
                        if let Some(w) = self.set.widgets.iter().find(|w| w.what == What::Weather) {
                            sky::again(&w.place, self.input);
                        }
                        self.sensed()?;
                        None
                    }
                    Some(Act::Do(then)) => Some(Box::new(move || {
                        then();
                        dock(|d| d.did());
                    })),
                    Some(Act::Setup) => { let i = self.float.as_ref().and_then(|f| f.tile); self.open_setup(i)?; None }
                    Some(Act::Close(then)) => { self.close_float(false)?; Some(then) }
                    Some(Act::Media(m)) => { media::act(m); None }
                    Some(Act::Mute) => { self.sound(None)?; None }
                    Some(Act::Output(id)) => { sense::ask(sense::Ask::Output(id)); self.loud = None; None }
                    Some(Act::Open(page)) => { self.close_float(false)?; Some(Box::new(move || win::show(page))) }
                    Some(Act::TaskManager) => { self.close_float(false)?; let h = self.input; Some(Box::new(move || chosen(h, 2, None))) }
                })
            }
            Kind::Walls(w) => {
                let (what, i) = (w.act(id), f.tile);
                f.paint(self.scale)?;
                match (what, i) {
                    (Some(walls::Do::Site), _) => { self.close_float(false)?; return Ok(Some(Box::new(walls::site))); }
                    (Some(walls::Do::Keep(cat)), Some(i)) => win::keep(&self.tiles[i].w, &[("cat", cat.into())]).unwrap_or_else(|e| eprintln!("category: {e}")),
                    _ => {}
                }
                Ok(None)
            }
            Kind::Calendar(c) => {
                let next = c.act(id, &time());
                let typing = c.typing();
                f.field = next.filter(|n| *n == NAME || *n == TIME).or(f.field.filter(|_| typing));
                if f.keys && next.is_some() {
                    f.hot = next;
                }
                self.fit()?;
                Ok(None)
            }
        }
    }
}

fn cards_of(windows: &[isize]) -> Vec<Card> {
    windows.iter().map(|h| Card { hwnd: *h, title: win::title(*h), small: win::seen(*h).is_none() }).collect()
}
/// A menu begins at the pointer, everything else stands over the middle of its tile.
fn float_rect(x: f32, bottom: f32, size: (f32, f32), zoom: f32, screen: f32, menu: bool) -> Rect {
    let (w, h) = (size.0 * zoom, size.1 * zoom);
    let (x, edge) = if menu { (x, 8.0) } else { (x - w / 2.0, 10.0) };
    rect(x.min(screen - edge - w).max(edge), bottom - h, w, h)
}

fn act(key: bool) {
    let then = dock(|d| d.float_act(key).unwrap_or_else(|e| { eprintln!("act: {e}"); None })).flatten();
    if let Some(then) = then {
        then();
    }
}
/// The place in a mouse message.
fn xy(l: LPARAM) -> (i32, i32) {
    (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32)
}
pub extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            if let Some(what) = Some(()).filter(|_| w.0 & 1 != 0).and_then(|_| dock(|d| d.float_pull(h, l))).flatten() {
                drag::out(h, what);
                dock(|d| log("leave", d.float_point(h, None)));
                return LRESULT(0);
            }
            let mut p = POINT { x: xy(l).0, y: xy(l).1 };
            unsafe { let _ = ClientToScreen(h, &mut p); }
            if w.0 & 1 != 0 && dock(|d| d.brought(p) || d.pulled(p)) == Some(true) {
                return LRESULT(0);
            }
            if w.0 & 1 != 0 && dock(|d| d.float_slide(h, l).unwrap_or(false)) == Some(true) {
                return LRESULT(0);
            }
            dock(|d| log("point", d.float_point(h, Some(l))));
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            if test("hover").is_none() {
                unsafe { let _ = TrackMouseEvent(&mut t); }
            }
        }
        WM_MOUSELEAVE => { dock(|d| log("leave", d.float_point(h, None))); }
        WM_LBUTTONDOWN => { dock(|d| log("press", d.float_press(h, l, (w.0 & 8 != 0, w.0 & 4 != 0)))); } // (MK_CONTROL, MK_SHIFT)
        WM_CAPTURECHANGED => { dock(|d| {
            d.pull = None;
            d.drop_card();
            let k = d.scale;
            if let Some(f) = d.float.as_mut().filter(|f| f.input == h) {
                if f.files().is_some_and(|r| r.unhold()) {
                    log("unhold", f.paint(k));
                }
            }
        }); }
        WM_LBUTTONUP => {
            let mut p = POINT { x: xy(l).0, y: xy(l).1 };
            unsafe { let _ = ClientToScreen(h, &mut p); }
            let moved = dock(|d| d.let_in() || d.let_go(p));
            unsafe { let _ = ReleaseCapture(); }
            if moved == Some(true) {
                return LRESULT(0);
            }
            let framed = dock(|d| {
                let k = d.scale;
                d.float.as_mut().filter(|f| f.input == h).is_some_and(|f| f.files().is_some_and(|r| r.unhold() || r.let_go()) && { log("frame", f.paint(k)); true })
            });
            if framed == Some(true) {
                return LRESULT(0);
            }
            dock(|d| log("slide", d.slid(h)));
            if dock(|d| d.float.as_ref().is_some_and(|f| f.input == h && f.down.is_some() && f.down == f.hot)) == Some(true) {
                act(false);
            }
        }
        WM_RBUTTONUP => match dock(|d| d.tray_click(true)).flatten() {
            Some(then) => then(),
            None => { dock(|d| log("menu", d.start_menu(h))); }
        },
        WM_MOUSEWHEEL => { dock(|d| d.float_wheel(h, (w.0 >> 16) as i16)); }
        WM_SYSKEYDOWN if w.0 == VK_F10.0 as usize => { dock(|d| log("key", d.float_key(VK_F10))); }
        WM_KEYDOWN => {
            let key = VIRTUAL_KEY(w.0 as u16);
            let menu = key == VK_APPS || key == VK_F10; // (F10 comes here with Shift only)
            match dock(|d| if menu { d.tray_click(true) } else { d.file_key(key) }).flatten() {
                Some(then) => then(),
                None => { dock(|d| log("key", d.float_key(key))); }
            }
        }
        WM_CHAR => {
            if dock(|d| d.float_type(w.0 as u16).unwrap_or(false)) == Some(true) {
                act(true);
            }
        }
        // the user went somewhere else
        WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => { dock(|d| if d.float.as_ref().is_some_and(|f| f.input == h) { log("close", d.close_float(false)) }); }
        _ => return unsafe { DefWindowProcW(h, msg, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stays_on_the_screen() {
        // over its tile, or pushed in from the edge; a menu to the right of the pointer, or left of the edge
        assert_eq!(float_rect(960.0, 980.0, (300.0, 200.0), 0.5, 1920.0, false), rect(885.0, 880.0, 150.0, 100.0));
        assert_eq!(float_rect(1900.0, 980.0, (300.0, 200.0), 1.0, 1920.0, false).right(), 1910.0);
        assert_eq!(float_rect(3.0, 980.0, (300.0, 200.0), 1.0, 1920.0, false).x, 10.0);
        assert_eq!((float_rect(500.0, 980.0, (190.0, 200.0), 1.0, 1920.0, true).x, float_rect(1900.0, 980.0, (190.0, 200.0), 1.0, 1920.0, true).right()), (500.0, 1912.0));
    }
}
