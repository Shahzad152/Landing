//! The Live Island (core/island.js): a small pill above the dock that shows what goes on right now, and opens to show
//! more. Lasting: downloads and copies with how far they are, the camera or microphone in use, a very low battery. For a
//! moment: the charger in or out, a low battery, a full drive, a busy processor. What waits stands beside it as bubbles.
use super::*;
use crate::downloads::{self, Moving};
use crate::kit::{Icon, Ui, BOLD, HEAVY, MD, MEDIUM, REGULAR, SEMIBOLD, SM, XS};
use crate::live::{self, Live};
use smooth_motion::Spring;
use std::sync::Arc;

pub const CLASS: PCWSTR = w!("LandingIsland");
const AREA: (f32, f32) = (560.0, 400.0);
/// Room for the shadow below.
const LOW: f32 = 34.0;
const SMALL: f32 = 32.0;
const BLUE: Color = rgb(0x0a84ff);
const GREEN: Color = rgb(0x30d158);
const ORANGE: Color = rgb(0xff9f0a);
const RED: Color = rgb(0xff453a);
/// Its buttons begin here; the bubbles; and the pill itself.
const BUTTON: usize = 10;
const BUBBLE: usize = 20;
const PILL: usize = 1;

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// A window, or the program's first one.
    Show(isize),
    App(String),
    Recents,
    Open(&'static str),
    Stop,
}
#[derive(Clone)]
enum Lead {
    Icon(Icon),
    Battery(f32, bool),
    /// The camera, the microphone.
    Uses(bool, bool),
    App(Rc<Bitmap>),
}
#[derive(Clone)]
struct Act {
    id: String,
    prio: i32,
    lead: Lead,
    color: Color,
    title: String,
    short: String,
    sub: String,
    /// Large at its end.
    value: String,
    /// How far it is; below 0: it goes on, nobody knows how far.
    part: Option<f32>,
    files: Vec<Moving>,
    buttons: Vec<(Icon, &'static str, Do)>,
    until: Option<Instant>,
}
impl Default for Act {
    fn default() -> Act {
        Act { id: String::new(), prio: 50, lead: Lead::Icon(Icon::Zap), color: BLUE, title: String::new(), short: String::new(), sub: String::new(), value: String::new(), part: None, files: vec![], buttons: vec![], until: None }
    }
}
/// Everything that goes on, and what was known before.
#[derive(Default)]
pub struct Acts {
    list: Vec<Act>,
    focus: Option<String>,
    open: Option<Instant>,
    hovered: bool,
    pinned: bool,
    plugged: Option<bool>,
    percent: Option<u8>,
    cells: u32,
    busy: u32,
    told: Vec<char>,
    isle: Option<Isle>,
    /// It fades away since then.
    gone: Option<Instant>,
}
struct Bubble {
    id: String,
    pill: Pill,
    face: Layer,
}
struct Isle {
    show: HWND,
    input: HWND,
    window: DesktopWindowTarget,
    stage: ContainerVisual,
    pill: Pill,
    face: Layer,
    old: Option<Layer>,
    bubbles: Vec<Bubble>,
    /// What is drawn, and where the pill lies in the window and on the screen.
    shape: String,
    r: Rect,
    at: (f32, f32),
    hits: Vec<(Rect, usize)>,
    hot: Option<usize>,
    /// Its glass stands still from then on.
    still: Instant,
    turn: f32,
}
impl Drop for Isle {
    fn drop(&mut self) {
        let _ = self.window.Close();
        unsafe {
            let _ = DestroyWindow(self.input);
            let _ = DestroyWindow(self.show);
        }
    }
}
impl Acts {
    fn set(&mut self, a: Act) {
        match self.list.iter_mut().find(|o| o.id == a.id) { Some(o) => *o = a, None => self.list.push(a) }
    }
    fn clear(&mut self, id: &str) {
        self.list.retain(|a| a.id != id);
    }
    /// Shown open for so many milliseconds, then gone.
    fn moment(&mut self, mut a: Act, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        a.until = Some(until);
        (self.focus, self.open) = (Some(a.id.clone()), Some(until));
        self.set(a);
    }
    fn first(&self) -> Option<&Act> {
        self.focus.as_ref().and_then(|f| self.list.iter().find(|a| a.id == *f)).or_else(|| self.list.iter().reduce(|a, b| if b.prio > a.prio { b } else { a }))
    }
    /// Those that wait, three at most.
    fn rest(&self) -> Vec<Act> {
        let first = self.first().map(|a| a.id.clone());
        let mut l: Vec<Act> = self.list.iter().filter(|a| Some(&a.id) != first.as_ref() && a.until.is_none()).cloned().collect();
        l.sort_by_key(|a| -a.prio);
        l.truncate(3);
        l
    }
    /// What only stays for a moment is over; whether anything was.
    fn expire(&mut self) -> bool {
        let (now, n) = (Instant::now(), self.list.len());
        let hovered = self.hovered.then(|| self.first().map(|a| a.id.clone())).flatten();
        self.list.retain(|a| a.until.is_none_or(|u| u > now) || Some(&a.id) == hovered.as_ref());
        let shut = self.open.is_some_and(|o| o <= now) && !self.hovered;
        if shut {
            self.open = None;
        }
        shut || n != self.list.len()
    }
    pub fn calls(&self) -> bool {
        self.list.iter().any(|a| a.id == "privacy")
    }
}
fn hours(min: u64) -> String {
    if min < 60 { format!("{min} min") } else if min % 60 == 0 { format!("{} h", min / 60) } else { format!("{} h {} min", min / 60, min % 60) }
}
/// The name people know the program by.
fn known(exe: &str) -> String {
    match exe {
        "idman.exe" | "idm.exe" => "IDM".into(),
        "epicgameslauncher.exe" => "Epic Games".into(),
        "qbittorrent.exe" => "qBittorrent".into(),
        "fdm.exe" => "Free Download Manager".into(),
        e if e.starts_with("jdownloader") => "JDownloader 2".into(),
        e => panels::app(e.strip_suffix(".exe").unwrap_or(e)),
    }
}
fn percent(p: f32) -> String {
    format!("{}%", (p * 100.0).floor())
}
/// "JDownloader 2 · 2 files · 7.3 MB/s"
fn about(name: &str, l: &[Moving]) -> String {
    let speed: u64 = l.iter().map(|m| m.speed).sum();
    let mut out = name.to_string();
    if l.len() > 1 { out += &format!(" · {} files", l.len()) }
    if speed > 1024 { out += &format!(" · {}", extra::rate(speed)) }
    out
}
fn verb(l: &[Moving], or: &'static str) -> &'static str {
    if l.is_empty() || l.iter().any(|m| m.by != "blip") { return or }
    match (l.iter().any(|m| m.out), l.iter().any(|m| !m.out)) { (true, true) => "Transferring", (true, _) => "Sending", _ => "Receiving" }
}
/// What stands under a file's bar: "12 MB of 80 MB · 3 MB/s · 2 min left"
fn details(m: &Moving) -> String {
    let b = |n: u64| panels::bytes(n, 1);
    let size = match (m.here, m.all) { (Some(h), Some(a)) => format!("{} of {}", b(h), b(a)), (Some(h), _) => b(h), (_, Some(a)) => format!("{}{}", if m.out { "Sending · " } else { "" }, b(a)), _ => String::new() };
    let left = m.left().map(|s| if s < 60 { "under a min left".into() } else { format!("{} left", hours(s / 60)) });
    [size, if m.speed > 1024 { extra::rate(m.speed) } else { String::new() }, left.unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

impl Dock {
    fn island(&self) -> bool {
        self.set.island && (test("nofocus").is_none() || test("live").is_some())
    }
    /// Listens to what goes on, or no longer.
    pub fn watch_live(&mut self) {
        live::watch(self.island() || self.set.notes, self.input);
        if !self.island() {
            self.acts = Acts::default();
        }
    }
    /// Something was read: what it means for the island.
    pub fn feed_island(&mut self) {
        if !self.island() {
            return;
        }
        let l = if test("live").is_some() { pretend(&mut self.acts, &mut self.now) } else { live::now() };
        self.feed_power(&l);
        self.feed_uses(&l);
        self.feed_downloads(&l);
        let a = &mut self.acts;
        for (letter, free) in &l.full {
            if self.set.alerts.disk && !a.told.contains(letter) {
                a.told.push(*letter); // (once until the dock starts again)
                a.moment(Act { id: format!("disk{letter}"), prio: 85, lead: Lead::Icon(Icon::Drive), color: ORANGE, title: format!("Drive {letter}: is almost full"), short: format!("{letter}: full"), sub: format!("{} free", panels::bytes(*free, 1)), buttons: vec![(Icon::Trash, "Free up space", Do::Open("ms-settings:storagesense"))], ..Default::default() }, 9000);
            }
        }
        if let Some((n, name, part)) = l.busy.as_ref().filter(|b| b.0 != a.busy && self.set.alerts.cpu) {
            a.busy = *n;
            a.moment(Act { id: "busy".into(), prio: 85, lead: Lead::Icon(Icon::Cpu), color: ORANGE, title: "Your PC is working hard".into(), short: "Busy".into(), sub: format!("{name} uses {part:.0}% of the processor"), buttons: vec![(Icon::Activity, "Task Manager", Do::Open("taskmgr"))], ..Default::default() }, 9000);
        }
        self.feed_grab();
        self.draw_island();
    }
    fn feed_power(&mut self, l: &Live) {
        let Some(Some(b)) = &self.now.battery else { return };
        let a = &mut self.acts;
        let was = a.plugged.replace(b.plugged);
        if was.is_some_and(|w| w != b.plugged) {
            live::plugged();
            self.sound_of(sounds::Kind::Open);
        }
        let a = &mut self.acts;
        let p = b.percent;
        let say = |n: u64| hours(n);
        if let Some((_, c)) = l.cells.as_ref().filter(|c| c.0 != a.cells) {
            a.cells = l.cells.as_ref().map_or(0, |c| c.0);
            let c = c.as_ref();
            if b.plugged {
                let rate = c.map_or(0, |c| c.rate).max(0) as u64;
                let full = c.filter(|_| rate > 0).map_or(0, |c| c.full.saturating_sub(c.now) as u64 * 60 / rate);
                // (battery care stops at 60 or 80 %)
                let held = !b.charging && (55..100).contains(&p);
                let title = if p >= 100 { "Fully charged" } else if held { "Plugged in" } else { "Charging" };
                let sub = if p >= 100 { "On the charger".into() } else if held { "Battery care holds it here".to_string() } else {
                    let l: Vec<String> = [(rate > 500).then(|| format!("{} W", (rate + 500) / 1000)), (full > 0).then(|| format!("{} to full", say(full)))].into_iter().flatten().collect();
                    if l.is_empty() { "On the charger".into() } else { l.join(" · ") }
                };
                a.moment(Act { id: "power".into(), prio: 80, lead: Lead::Battery(p as f32 / 100.0, !held && p < 100), color: GREEN, title: title.into(), short: format!("{p}%"), value: format!("{p}%"), sub, ..Default::default() }, 4500);
            } else {
                let left = if b.left > 0 { b.left as u64 / 60 } else { c.filter(|c| c.rate < 0).map_or(0, |c| c.now as u64 * 60 / -c.rate as u64) };
                a.moment(Act { id: "power".into(), prio: 80, lead: Lead::Battery(p as f32 / 100.0, false), color: if p <= 20 { ORANGE } else { Color::WHITE }, title: "On battery".into(), short: format!("{p}%"), value: format!("{p}%"), sub: if left > 0 { format!("About {} left", say(left)) } else { "Running on battery".into() }, ..Default::default() }, 4000);
            }
        }
        let was = a.percent.replace(p);
        let ink = if p <= 10 { RED } else { ORANGE };
        let act = |title: &str, sub: &str| Act { lead: Lead::Battery(p as f32 / 100.0, false), color: ink, title: title.into(), short: format!("{p}%"), value: format!("{p}%"), sub: sub.into(), ..Default::default() };
        if self.set.alerts.battery && !b.plugged && was.is_some_and(|w| (w > 20 && p <= 20) || (w > 10 && p <= 10)) {
            a.moment(Act { id: "low".into(), prio: 85, buttons: vec![(Icon::Leaf, "Battery saver", Do::Open("ms-settings:batterysaver"))], ..act("Battery low", "Plug in soon") }, 9000);
        }
        if !b.plugged && p <= 10 {
            a.set(Act { id: "battery".into(), prio: 30, ..act("Battery very low", "Plug in to charge") });
        } else {
            a.clear("battery");
        }
    }
    fn feed_uses(&mut self, l: &Live) {
        let (camera, mic) = (l.uses.iter().any(|u| u.0), l.uses.iter().any(|u| !u.0));
        if !camera && !mic {
            return self.acts.clear("privacy");
        }
        let mut apps: Vec<&str> = vec![];
        for u in &l.uses {
            if !apps.contains(&u.1.as_str()) { apps.push(&u.1) }
        }
        let title = if camera && mic { "Camera and mic on" } else if camera { "Camera on" } else { "Microphone on" };
        self.acts.set(Act { id: "privacy".into(), prio: 100, lead: Lead::Uses(camera, mic), color: if camera { GREEN } else { ORANGE }, title: title.into(), short: apps[0].into(), sub: format!("Used by {}", apps.join(", ")),
            buttons: vec![(Icon::Shield, "Privacy settings", Do::Open(if camera { "ms-settings:privacy-webcam" } else { "ms-settings:privacy-microphone" }))], ..Default::default() });
    }
    fn icon_of(&self, exe: &str) -> Option<Rc<Bitmap>> {
        self.apps.iter().find(|a| win::file(&a.exe).eq_ignore_ascii_case(exe)).and_then(|a| a.icon.clone())
    }
    /// How far programs say they are on the taskbar, and under it each file.
    fn feed_downloads(&mut self, l: &Live) {
        let states = if test("live").is_some() { vec![] } else { tray::states() };
        let (mut there, mut used): (Vec<String>, Vec<usize>) = (vec![], vec![]);
        let mut exes: Vec<&str> = vec![];
        for s in states.iter().filter(|s| s.state > 0) {
            if !exes.contains(&s.exe.as_str()) { exes.push(&s.exe) }
        }
        for exe in exes {
            let own: Vec<_> = states.iter().filter(|s| s.state > 0 && s.exe == exe).collect();
            let copies = exe == "explorer.exe";
            let files: Vec<Moving> = l.files.iter().enumerate().filter(|f| !copies && downloads::of(exe, f.1)).map(|f| { used.push(f.0); f.1.clone() }).collect();
            let any = |bit: u32| own.iter().any(|s| s.state & bit != 0);
            let part = if any(1) { -1.0 } else { own.iter().map(|s| s.part).fold(0.0, f32::max) };
            let say = if any(4) { "Problem" } else if any(8) { "Paused" } else if copies { "Copying" } else { verb(&files, "Downloading") };
            let color = if any(4) { RED } else if any(8) { rgb(0xffd60a) } else { BLUE };
            let id = format!("dl:{exe}");
            there.push(id.clone());
            self.acts.set(Act { id, prio: 60, lead: self.icon_of(exe).map_or(Lead::Icon(if copies { Icon::Copy } else { Icon::Down }), Lead::App), color, title: say.into(), short: if part >= 0.0 { percent(part) } else { say.into() }, sub: about(&known(exe), &files), part: Some(part), files,
                buttons: if copies { vec![] } else { vec![(Icon::Windows, "Open it", Do::Show(own[0].window))] }, ..Default::default() });
        }
        // (files whose program says nothing on its button)
        for (by, exe) in [("jdownloader", "jdownloader2.exe"), ("blip", "blip.exe"), ("browser", "")] {
            let files: Vec<Moving> = l.files.iter().enumerate().filter(|f| f.1.by == by && !used.contains(&f.0)).map(|f| f.1.clone()).collect();
            let id = format!("dl:{exe}");
            if files.is_empty() || there.contains(&id) {
                continue;
            }
            there.push(id.clone());
            let part = if files.iter().all(|f| f.part().is_some()) {
                let sum = |f: fn(&Moving) -> Option<u64>| files.iter().filter_map(f).sum::<u64>() as f64;
                (sum(|m| m.here) / sum(|m| m.all).max(1.0)) as f32
            } else { -1.0 };
            let say = verb(&files, "Downloading");
            let icon = if say == "Sending" { Icon::Upward } else { Icon::Down };
            self.acts.set(Act { id, prio: 58, lead: self.icon_of(exe).map_or(Lead::Icon(icon), Lead::App), title: say.into(), short: if part >= 0.0 { percent(part) } else { say.into() }, sub: about(&if exe.is_empty() { "Downloads folder".into() } else { known(exe) }, &files), part: Some(part),
                buttons: vec![if exe.is_empty() { (Icon::Open, "Downloads", Do::Recents) } else { (Icon::Windows, "Open it", Do::App(exe.into())) }], files, ..Default::default() });
        }
        self.acts.list.retain(|a| !a.id.starts_with("dl:") || there.contains(&a.id));
    }
    /// The dock's own downloads from Now playing.
    fn feed_grab(&mut self) {
        match grab::going() {
            Some((text, part, more)) => self.acts.set(Act { id: "grab".into(), prio: 62, lead: Lead::Icon(Icon::Download), title: text.clone(), short: if part >= 0.0 { percent(part) } else { text }, sub: more, part: Some(part), buttons: vec![(Icon::Close, "Cancel", Do::Stop)], ..Default::default() }),
            None => self.acts.clear("grab"),
        }
    }
    /// A meeting begins soon.
    pub fn island_event(&mut self, title: &str, min: i64, at: &str) {
        if self.island() {
            self.acts.moment(Act { id: "meeting".into(), prio: 88, lead: Lead::Icon(Icon::Calendar), title: title.into(), short: format!("{min} min"), value: format!("{min} min"), sub: at.into(), ..Default::default() }, 12_000);
            self.draw_island();
        }
    }

    fn new_isle(&self) -> Result<Isle> {
        unsafe {
            let k = self.scale;
            let inst = GetModuleHandleW(None)?.into();
            let base = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let (w, h) = ((AREA.0 * k).ceil(), (AREA.1 * k).ceil());
            let show = CreateWindowExW(base | WS_EX_TRANSPARENT | WS_EX_LAYERED, w!("NimbusRustShow"), None, WS_POPUP, 0, 0, w as i32, h as i32, None, None, Some(inst), None)?;
            float::see_through(show)?;
            let input = CreateWindowExW(base, CLASS, None, WS_POPUP, 0, 0, 1, 1, None, None, Some(inst), None)?;
            let window = self.gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(show, false)?;
            let root = self.gfx.compositor.CreateContainerVisual()?;
            window.SetRoot(&root)?;
            let stage = self.gfx.compositor.CreateContainerVisual()?;
            let edge = self.set.edge;
            let (long, deep) = edge.turn(AREA);
            let middle = edge.real(rect(long / 2.0, deep - LOW - SMALL / 2.0, 0.0, 0.0), AREA);
            stage.SetCenterPoint(Vector3 { X: middle.x * k, Y: middle.y * k, Z: 0.0 })?;
            root.Children()?.InsertAtTop(&stage)?;
            let pill = Pill::new(&self.gfx, &self.style, (w, h), Tone::new(self.black_ink).coat, self.black_ink, &stage)?;
            let face = self.gfx.layer()?;
            stage.Children()?.InsertAtTop(&face.visual)?;
            Ok(Isle { show, input, window, stage, pill, face, old: None, bubbles: vec![], shape: String::new(), r: rect(0.0, 0.0, 0.0, 0.0), at: (0.0, 0.0), hits: vec![], hot: None, still: Instant::now(), turn: 0.0 })
        }
    }
    /// How near to the dock it may come (as edge.rs counts); nothing: it isn't seen now.
    fn island_low(&self) -> Option<f32> {
        let a = self.acts.first()?;
        if self.hidden || self.start_open || self.float.as_ref().is_some_and(|f| f.is_start()) {
            return None;
        }
        if let Some(f) = &self.float {
            if f.is_tip() {
                return Some(if self.set.edge.side() { self.sums(f.rect()).y - 6.0 } else { self.y - 10.0 - 34.0 });
            }
            // (who listens or looks is never hidden: it waits just above the panel)
            return (a.prio >= 100).then(|| self.sums(f.rect()).y - 10.0);
        }
        Some(if self.tucked { self.span().1 - MARGIN } else { self.y - 10.0 - if self.mouse.is_some() && self.set.magnify { 26.0 } else { 0.0 } })
    }
    /// The dock moved, or something else opened: the island makes room.
    pub fn nudge_island(&mut self) {
        if self.acts.first().is_some() || self.acts.isle.is_some() {
            self.draw_island();
        }
        log("notes", self.stack_notes());
    }
    pub fn draw_island(&mut self) {
        log("island", self.island_now());
    }
    fn island_now(&mut self) -> Result<()> {
        let k = self.scale;
        let Some(low) = self.island_low() else {
            if self.acts.isle.is_some() && self.acts.gone.is_none() {
                self.acts.gone = Some(Instant::now());
                if let Some(i) = &self.acts.isle {
                    fade(&i.stage, None, 0.0, Duration::from_millis(160), Duration::ZERO)?;
                    unsafe { let _ = ShowWindow(i.input, SW_HIDE); }
                }
            }
            self.island_timer();
            return Ok(());
        };
        let new = self.acts.isle.is_none();
        if new {
            self.acts.isle = Some(self.new_isle()?);
        }
        let back = self.acts.gone.take().is_some();
        let Some(act) = self.acts.first().cloned() else { return Ok(()) };
        let rest = self.acts.rest();
        let floats = self.float.as_ref().is_some_and(|f| !f.is_tip());
        let open = !floats && (self.acts.hovered || !self.tucked && (self.acts.pinned || self.acts.open.is_some()));
        let shared = self.gfx.shared.clone();
        let m = |s: &str, size: f32, weight: u16| shared.measure(s, size, weight, None).0;
        let size = if open { large(&act, &m) } else { (small(&act, &m), SMALL) };
        let beside = rest.len() as f32 * (SMALL + 6.0);
        let q = |v: f32| (v * k).round() / k;
        let edge = self.set.edge;
        let (long, deep) = edge.turn(AREA);
        let from = self.real(rect((self.span().0 - long) / 2.0, low + LOW - deep, long, deep));
        let from = (q(from.x), q(from.y));
        let (w, h) = edge.turn((size.0 + beside, size.1));
        let all = edge.real(rect((long - w) / 2.0, deep - LOW - h, w, h), AREA);
        let r = rect(q(all.x), q(all.y), q(size.0), q(size.1));
        let radius = if open { 22.0 } else { SMALL / 2.0 };
        let (tone, behind) = (Tone::new(self.black_ink), { let l = win::windows(); self.behind(&l, rect(from.0 + r.x, from.1 + r.y, r.w, r.h)) });
        let shape = format!("{}{open}", act.id);
        let glass = self.set.glass;
        let calm = win::calm();
        let Some(i) = &mut self.acts.isle else { return Ok(()) };
        let morph = i.shape != shape || (i.r.w - r.w).abs() > 0.5 || (i.r.h - r.h).abs() > 0.5 || i.r.x != r.x;
        let spring = Some(if size.0 * size.1 >= i.r.w * i.r.h { Spring::new(17.0, 0.78) } else { Spring::new(21.0, 0.95) }).filter(|_| !new && !calm);
        if i.at != from {
            i.at = from;
            unsafe {
                let _ = SetWindowPos(i.show, Some(HWND_TOPMOST), self.screen.left + (from.0 * k).round() as i32, self.screen.top + (from.1 * k).round() as i32, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        if morph {
            i.pill.set_frosted(true)?;
            i.pill.frost.move_to(Shape { rect: r.scale(k), radius: radius * k }, spring)?;
            i.still = Instant::now() + Duration::from_millis(if spring.is_some() { 520 } else { 0 });
        }
        if i.shape != shape {
            // (what was there leaves at once, what comes follows the glass)
            let face = self.gfx.layer()?;
            face.visual.SetOpacity(0.0)?;
            i.stage.Children()?.InsertAtTop(&face.visual)?;
            let old = std::mem::replace(&mut i.face, face);
            if let Some(o) = i.old.replace(old) {
                i.stage.Children()?.Remove(&o.visual)?;
            }
            if let Some(o) = &i.old {
                fade(&o.visual, None, 0.0, Duration::from_millis(if new { 0 } else { 90 }), Duration::ZERO)?;
            }
            fade(&i.face.visual, Some(0.0), 1.0, Duration::from_millis(200), Duration::from_millis(if spring.is_some() { 90 } else { 0 }))?;
            (i.shape, i.hot) = (shape, None);
        }
        i.r = r;
        let mut hits = vec![];
        let (hot, turn) = (i.hot, i.turn);
        i.face.paint(r.w, r.h, k, |p| {
            let mut ui = Ui { p, t: tone, hits: vec![], hot, down: None, keys: false, focus: None };
            ui.hit(PILL, rect(0.0, 0.0, r.w, r.h));
            if open { paint_large(&mut ui, &act, turn) } else { paint_small(&mut ui, &act, turn) }
            hits = ui.hits;
        })?;
        i.face.visual.SetOffset(Vector3 { X: (r.x * k).round(), Y: (r.y * k).round(), Z: 0.0 })?;
        // the others, each a drop of glass
        i.bubbles.retain(|b| {
            let stay = rest.iter().any(|a| a.id == b.id);
            if !stay {
                let _ = i.stage.Children().and_then(|c| { c.Remove(&b.face.visual)?; c.Remove(&b.pill.frost.root)?; c.Remove(&b.pill.liquid.visual) });
            }
            stay
        });
        for (n, a) in rest.iter().enumerate() {
            let at = rect(q(r.right() + 6.0 + n as f32 * (SMALL + 6.0)), q(match edge { Edge::Bottom => r.bottom() - SMALL, Edge::Top => r.y, _ => r.cy() - SMALL / 2.0 }), SMALL, SMALL);
            let old = i.bubbles.iter().position(|b| b.id == a.id);
            let n = match old {
                Some(n) => n,
                None => {
                    let pill = Pill::new(&self.gfx, &self.style, ((AREA.0 * k).ceil(), (AREA.1 * k).ceil()), tone.coat, self.black_ink, &i.stage)?;
                    let face = self.gfx.layer()?;
                    i.stage.Children()?.InsertAtTop(&face.visual)?;
                    i.bubbles.push(Bubble { id: a.id.clone(), pill, face });
                    i.bubbles.len() - 1
                }
            };
            let b = &mut i.bubbles[n];
            b.pill.set_frosted(true)?;
            b.pill.frost.move_to(Shape { rect: at.scale(k), radius: SMALL / 2.0 * k }, spring.filter(|_| old.is_some()))?;
            b.face.paint(SMALL, SMALL, k, |p| {
                let mut ui = Ui { p, t: tone, hits: vec![], hot: None, down: None, keys: false, focus: None };
                if let Some(v) = a.part { ring(&ui, SMALL / 2.0, SMALL / 2.0, 14.0, 2.2, v, a.color, turn) }
                lead(&mut ui, a, SMALL / 2.0, SMALL / 2.0, if matches!(a.lead, Lead::Uses(true, true) | Lead::Battery(..)) { 13.0 } else { 20.0 });
            })?;
            b.face.visual.SetOffset(Vector3 { X: (at.x * k).round(), Y: (at.y * k).round(), Z: 0.0 })?;
            hits.push((at.offset(-r.x, -r.y), BUBBLE + n));
        }
        i.hits = hits;
        // (over the bare desktop it is as clear as the dock, once it stands still)
        if i.still <= Instant::now() {
            if behind { i.pill.set_frosted(true)? } else {
                let look = Look::panel(glass, radius, r.h / 2.0, self.black_ink);
                i.pill.draw(r.offset(from.0, from.1), from, look, k, &self.wall, &mut Mould::default())?;
                i.pill.set_frosted(false)?;
            }
        }
        if new || back {
            if !calm {
                for s in [h!("Scale.X"), h!("Scale.Y")] {
                    float::animate(&i.stage, s, Some(0.86), 1.0, (0.36, [0.2, 1.3, 0.35, 1.0]))?;
                }
            }
            fade(&i.stage, Some(0.0), 1.0, Duration::from_millis(180), Duration::ZERO)?;
            unsafe { let _ = ShowWindow(i.show, SW_SHOWNOACTIVATE); }
        }
        unsafe {
            let (x, y) = (self.screen.left as f32 + (from.0 + r.x) * k, self.screen.top as f32 + (from.1 + r.y) * k);
            let _ = SetWindowPos(i.input, Some(HWND_TOPMOST), x as i32, y as i32, ((r.w + beside) * k) as i32, (r.h * k) as i32, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        self.island_timer();
        Ok(())
    }
    /// It ticks only while something on it moves or is about to go.
    fn island_timer(&self) {
        let a = &self.acts;
        let turns = a.isle.is_some() && a.gone.is_none() && a.list.iter().any(|x| x.part.is_some_and(|p| p < 0.0) || x.files.iter().any(|f| f.part().is_none()));
        let waits = a.open.is_some() || a.gone.is_some() || a.list.iter().any(|x| x.until.is_some()) || a.isle.as_ref().is_some_and(|i| i.still > Instant::now());
        unsafe {
            if turns && !win::calm() { SetTimer(Some(self.input), T_ISLE, 66, None); } else if waits { SetTimer(Some(self.input), T_ISLE, 300, None); } else { let _ = KillTimer(Some(self.input), T_ISLE); }
        }
    }
    pub fn tick_island(&mut self) {
        if self.acts.gone.is_some_and(|g| g.elapsed() > Duration::from_millis(250)) {
            (self.acts.isle, self.acts.gone) = (None, None);
            self.gfx.trim();
        }
        self.acts.expire();
        if let Some(i) = &mut self.acts.isle {
            i.turn = (i.turn + 0.066) % 1.0;
        }
        self.draw_island();
    }
    fn island_point(&mut self, at: Option<(f32, f32)>) {
        let hot = at.and_then(|(x, y)| self.acts.isle.as_ref()?.hits.iter().rev().find(|h| h.0.contains(x, y)).map(|h| h.1));
        let a = &mut self.acts;
        let was = std::mem::replace(&mut a.hovered, at.is_some());
        if was && at.is_none() {
            // (a moment longer after it was looked at)
            let more = Instant::now() + Duration::from_millis(1500);
            let first = a.first().map(|f| f.id.clone());
            for x in a.list.iter_mut().filter(|x| Some(&x.id) == first.as_ref()) {
                x.until = x.until.map(|u| u.max(more));
            }
            a.open = a.open.map(|u| u.max(more));
        }
        let new = a.isle.as_mut().is_some_and(|i| std::mem::replace(&mut i.hot, hot) != hot);
        if new || was != at.is_some() {
            self.draw_island();
        }
    }
    fn island_press(&mut self) -> Option<Box<dyn FnOnce()>> {
        let hot = self.acts.isle.as_ref()?.hot?;
        if hot == PILL {
            self.acts.pinned = !self.acts.pinned;
            self.draw_island();
            return None;
        }
        if hot >= BUBBLE {
            self.acts.focus = self.acts.rest().get(hot - BUBBLE).map(|a| a.id.clone());
            self.draw_island();
            return None;
        }
        let what = self.acts.first()?.buttons.get(hot - BUTTON)?.2.clone();
        Some(match what {
            Do::Show(w) => Box::new(move || win::activate(win::hwnd(w))),
            Do::App(exe) => {
                let w = self.apps.iter().find(|a| win::file(&a.exe).eq_ignore_ascii_case(&exe)).and_then(|a| a.windows.first().copied())?;
                Box::new(move || win::activate(win::hwnd(w)))
            }
            Do::Recents => {
                if let Some(i) = self.tiles.iter().position(|t| t.w.what == What::Recents) {
                    let kind = Kind::Recents(recents::Recents::new(self.shelf.clone(), self.now.recents.clone(), self.scale * self.z.panel));
                    log("recents", self.open_float(kind, Some(i), self.tiles[i].x + self.tiles[i].wide / 2.0, 0.0));
                    return None;
                }
                Box::new(|| extra::ask("shell:Downloads"))
            }
            Do::Open("taskmgr") => { let h = self.input; Box::new(move || chosen(h, 2, None)) }
            Do::Open(w) => Box::new(move || extra::ask(w)),
            Do::Stop => Box::new(grab::stop),
        })
    }
}
/// How wide the small one is; and how large the open one.
fn small(a: &Act, m: &dyn Fn(&str, f32, u16) -> f32) -> f32 {
    let lead = match a.lead { Lead::Battery(..) => 30.0, Lead::Uses(true, true) => 47.0, _ => 22.0 };
    let end = if a.part.is_some() { 26.0 } else { 0.0 };
    (4.0 + lead + 8.0 + m(&tidy(&a.short), SM, SEMIBOLD).min(190.0) + end + 13.0).ceil()
}
/// Digits all as wide as the widest, so it doesn't twitch while it counts.
fn tidy(s: &str) -> String {
    if s.ends_with('%') { s.chars().map(|c| if c.is_ascii_digit() { '8' } else { c }).collect() } else { s.into() }
}
fn large(a: &Act, m: &dyn Fn(&str, f32, u16) -> f32) -> (f32, f32) {
    let end = if !a.value.is_empty() { m(&a.value, 22.0, HEAVY) + 16.0 } else if a.part.is_some_and(|p| p >= 0.0) { m("100%", 17.0, BOLD) + 12.0 + 32.0 } else if a.part.is_some() { 34.0 } else { 0.0 };
    let lead = if matches!(a.lead, Lead::Battery(..)) { 48.0 } else if matches!(a.lead, Lead::Uses(true, true)) { 78.0 } else { 42.0 };
    let text = m(&a.title, MD, BOLD).max(m(&a.sub, XS, REGULAR)).min(300.0);
    let files = a.files.len().min(4) as f32 * 52.0 + if a.files.len() > 4 { 20.0 } else { 0.0 };
    let bar = if a.files.is_empty() && a.part.is_some() { 14.0 } else { 0.0 };
    let w = (14.0 + lead + 12.0 + text + end + 18.0).ceil().clamp(280.0, 440.0).max(if a.files.is_empty() { 0.0 } else { 360.0 });
    (w, 12.0 + 42.0 + files + bar + if a.buttons.is_empty() { 0.0 } else { 40.0 } + 12.0)
}
fn ring(ui: &Ui, x: f32, y: f32, radius: f32, width: f32, v: f32, col: Color, turn: f32) {
    ui.p.arc(x, y, radius, width, 0.0, 0.9999, ui.t.track);
    if v < 0.0 { ui.p.arc(x, y, radius, width, turn, turn + 0.28, col) } else if v > 0.0 { ui.p.arc(x, y, radius, width, 0.0, v.min(0.9999), col) }
}
/// Its picture, in the middle of (x, y).
fn lead(ui: &mut Ui, a: &Act, x: f32, y: f32, size: f32) {
    let white = |c: Color| if c == Color::WHITE { ui.t.fg } else { c };
    match &a.lead {
        Lead::App(b) => ui.p.image_fit(b, rect(x - size / 2.0, y - size / 2.0, size, size), 1.0),
        Lead::Icon(i) => {
            ui.p.circle(x, y, size / 2.0, a.color.alpha(0.18));
            ui.icon(*i, x, y, size * 0.52, 2.3, a.color);
        }
        Lead::Uses(c, m) => {
            let l: Vec<_> = [(*c, Icon::Camera, GREEN), (*m, Icon::Mic, ORANGE)].into_iter().filter(|u| u.0).collect();
            let n = l.len() as f32;
            for (i, (_, icon, col)) in l.into_iter().enumerate() {
                let x = x + (i as f32 - (n - 1.0) / 2.0) * (size + 3.0);
                ui.p.circle(x, y, size / 2.0, col.alpha(0.2));
                ui.icon(icon, x, y, size * 0.52, 2.3, col);
            }
        }
        Lead::Battery(v, bolt) => {
            // (drawn to its level)
            let k = size / 22.0;
            let b = rect(x - 12.5 * k, y - 6.0 * k, 23.0 * k, 12.0 * k);
            ui.p.stroke(b, 4.0 * k, 1.3 * k, ui.t.fg.alpha(0.42));
            ui.p.fill(rect(b.right() + 1.2 * k, y - 2.0 * k, 1.8 * k, 4.0 * k), 0.9 * k, ui.t.fg.alpha(0.42));
            let inner = b.inset(2.2 * k, 2.2 * k);
            ui.p.fill(rect(inner.x, inner.y, (inner.w * v).max(2.0 * k), inner.h), 2.0 * k, white(a.color));
            if *bolt {
                ui.solid(Icon::Zap, b.cx(), y, 9.5 * k, if ui.t.black { Color::BLACK } else { Color::WHITE });
            }
        }
    }
}
fn paint_small(ui: &mut Ui, a: &Act, turn: f32) {
    let (w, y) = (ui.p.area().w, SMALL / 2.0);
    let wide = match a.lead { Lead::Battery(..) => 30.0, Lead::Uses(true, true) => 47.0, _ => 22.0 };
    lead(ui, a, 5.0 + wide / 2.0, y, 22.0);
    let x = 4.0 + wide + 8.0;
    ui.text(&a.short, rect(x, 0.0, w - x - if a.part.is_some() { 35.0 } else { 11.0 }, SMALL), SM, SEMIBOLD, ui.t.fg, Align::Left);
    if let Some(v) = a.part {
        ring(ui, w - 20.0, y, 7.6, 2.4, v, a.color, turn);
    }
}
fn paint_large(ui: &mut Ui, a: &Act, turn: f32) {
    let (t, w) = (ui.t, ui.p.area().w);
    let wide = if matches!(a.lead, Lead::Battery(..)) { 48.0 } else if matches!(a.lead, Lead::Uses(true, true)) { 78.0 } else { 42.0 };
    lead(ui, a, 14.0 + wide / 2.0, 33.0, if matches!(a.lead, Lead::App(_)) { 38.0 } else { 36.0 });
    let x = 14.0 + wide + 12.0;
    let mut right = w - 18.0;
    if !a.value.is_empty() {
        let v = ui.p.measure(&a.value, 22.0, HEAVY).ceil();
        ui.text(&a.value, rect(right - v - 2.0, 12.0, v + 4.0, 42.0), 22.0, HEAVY, t.fg, Align::Right);
        right -= v + 14.0;
    } else if let Some(v) = a.part {
        ring(ui, right - 11.0, 33.0, 10.0, 3.0, v, a.color, turn);
        right -= 32.0;
        if v >= 0.0 {
            let s = percent(v);
            let n = ui.p.measure("100%", 17.0, BOLD).ceil();
            ui.text(&s, rect(right - n, 12.0, n, 42.0), 17.0, BOLD, t.fg, Align::Right);
            right -= n + 8.0;
        }
    }
    ui.text(&a.title, rect(x, 15.0, right - x, 20.0), MD, BOLD, t.fg, Align::Left);
    ui.text(&a.sub, rect(x, 34.0, right - x, 16.0), XS, REGULAR, t.fg2, Align::Left);
    let mut y = 54.0;
    let bar = |ui: &Ui, r: Rect, v: Option<f32>| {
        ui.p.fill(r, r.h / 2.0, t.track);
        match v.filter(|v| *v >= 0.0) {
            Some(v) => ui.p.fill(rect(r.x, r.y, (r.w * v).max(r.h), r.h), r.h / 2.0, a.color),
            // (nobody knows how far: a light runs through)
            None => {
                let from = r.x + r.w * (turn * 1.3 - 0.3);
                let (l, e) = (from.max(r.x), (from + r.w * 0.3).min(r.right()));
                if e > l { ui.p.fill(rect(l, r.y, e - l, r.h), r.h / 2.0, a.color) }
            }
        }
    };
    if a.files.is_empty() && a.part.is_some() {
        bar(ui, rect(16.0, y + 8.0, w - 32.0, 4.0), a.part);
        y += 14.0;
    }
    for f in a.files.iter().take(4) {
        let (part, n) = (f.part(), if f.part().is_some() { 40.0 } else { 0.0 });
        ui.text(&f.name, rect(16.0, y + 8.0, w - 32.0 - n, 17.0), SM, SEMIBOLD, t.fg, Align::Left);
        if let Some(p) = part {
            ui.text(&percent(p), rect(w - 60.0, y + 8.0, 44.0, 17.0), XS, SEMIBOLD, t.fg2, Align::Right);
        }
        bar(ui, rect(16.0, y + 28.0, w - 32.0, 4.0), part);
        ui.text(&details(f), rect(16.0, y + 34.0, w - 32.0, 15.0), XS, REGULAR, t.fg2, Align::Left);
        y += 52.0;
    }
    if a.files.len() > 4 {
        ui.text(&format!("+{} more", a.files.len() - 4), rect(16.0, y + 4.0, 200.0, 15.0), XS, REGULAR, t.fg2, Align::Left);
        y += 20.0;
    }
    let n = a.buttons.len() as f32;
    for (i, (icon, say, _)) in a.buttons.iter().enumerate() {
        let one = (w - 32.0 - (n - 1.0) * 6.0) / n;
        let (r, id) = (rect(16.0 + i as f32 * (one + 6.0), y + 10.0, one, 30.0), BUTTON + i);
        ui.p.fill(r, 15.0, if ui.is_hot(id) { t.module_hover } else { t.module });
        ui.bead(r, 15.0);
        let s = ui.p.measure(say, SM, MEDIUM);
        let x = r.cx() - (s + 19.0) / 2.0;
        ui.icon(*icon, x + 7.0, r.cy(), 14.0, 2.2, t.fg);
        ui.text(say, rect(x + 19.0, r.y, s + 2.0, r.h), SM, MEDIUM, t.fg, Align::Left);
        ui.hit(id, r);
    }
}

pub extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            dock(|d| { let k = d.scale; d.island_point(Some(((l.0 as i16) as f32 / k, ((l.0 >> 16) as i16) as f32 / k))) });
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            if test("hover").is_none() {
                unsafe { let _ = TrackMouseEvent(&mut t); }
            }
        }
        WM_MOUSELEAVE => { dock(|d| d.island_point(None)); }
        WM_LBUTTONUP => if let Some(then) = dock(|d| d.island_press()).flatten() { then() },
        _ => return unsafe { DefWindowProcW(h, msg, w, l) },
    }
    LRESULT(0)
}
/// What a test makes up: 1 downloads, 2 the charger in, 3 out, 4 camera and microphone, 5 a low battery, 6 all together.
fn pretend(a: &mut Acts, now: &mut sense::Now) -> Arc<Live> {
    let n = test("live").unwrap_or(1.0) as u32;
    let file = |name: &str, by, here: u64, all: Option<u64>, speed| Moving { name: name.into(), by, ending: "crdownload".into(), here: Some(here << 20), all: all.map(|a| a << 20), speed, out: false };
    let files = vec![file("Holiday film 4K.mkv", "jdownloader", 1840, Some(4100), 9_400_000), file("Music album with a long name.zip", "jdownloader", 60, Some(190), 1_200_000), file("Report.pdf", "browser", 3, None, 400_000)];
    let mut b = sense::Battery { percent: 64, plugged: n == 2 || n == 6, charging: true, left: 7200 };
    if n == 5 {
        b.percent = if a.percent.is_none() { 21 } else { 9 };
    }
    let cells = if matches!(n, 2 | 3 | 6) { Some((1, Some(sense::Cells { rate: if n == 3 { -14_000 } else { 62_000 }, now: 40_000, full: 62_000, new: 90_000, cycles: 100 }))) } else { None };
    now.battery = Some(Some(b));
    Arc::new(Live { files: if matches!(n, 1 | 6) { files } else { vec![] }, uses: if matches!(n, 4 | 6) { vec![(true, "Zoom".into()), (false, "Zoom".into())] } else { vec![] }, cells, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_is_first() {
        let mut a = Acts::default();
        let act = |id: &str, prio| Act { id: id.into(), prio, ..Default::default() };
        a.set(act("dl", 60));
        a.set(act("privacy", 100));
        assert_eq!((a.first().unwrap().id.as_str(), a.rest().len()), ("privacy", 1));
        a.moment(act("power", 80), 0);
        assert_eq!((a.first().unwrap().id.as_str(), a.rest().len(), a.calls()), ("power", 2, true));
        std::thread::sleep(Duration::from_millis(5));
        assert!(a.expire() && a.list.len() == 2 && a.open.is_none());
        assert_eq!(a.first().unwrap().id, "privacy");
    }
    #[test]
    fn what_it_says() {
        let m = Moving { name: "a".into(), by: "blip", ending: String::new(), here: Some(12 << 20), all: Some(80 << 20), speed: 1 << 20, out: false };
        assert_eq!(details(&m), "12.0 MB of 80.0 MB · 1.0 MB/s · 1 min left");
        assert_eq!((verb(&[m.clone()], "x"), verb(&[], "x"), about("Blip", &[m.clone(), m])), ("Receiving", "x", "Blip · 2 files · 2.0 MB/s".to_string()));
        assert_eq!([hours(59), hours(60), hours(135)], ["59 min", "1 h", "2 h 15 min"]);
    }
}
