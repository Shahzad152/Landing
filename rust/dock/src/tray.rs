//! The tray: icons of apps that run in the background (helper/Tray.cs, the tray widget in widgets/system.js).
//! Apps tell about their icons by sending WM_COPYDATA to the first window of class "Shell_TrayWnd". This makes a second,
//! invisible one and keeps it in front of Explorer's. Everything it gets goes on to Explorer unchanged, so Windows' own
//! tray stays complete: when the dock ends, however it ends, apps simply talk to Explorer again.
use crate::kit::*;
use crate::recents::{two, Pixels};
use crate::win::{self, hwnd};
use crate::{bar, sense, test, Sizes};
use smooth_compose::{Align, Bitmap};
use smooth_shapes::{rect, Rect};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The icons changed while the panel is open.
pub const WM_TRAY: u32 = WM_APP + 6;
/// A program said how far something is, or put a picture on its icon.
pub const WM_STATE: u32 = WM_APP + 7;
const STOP: u32 = WM_APP + 1;
const LOOK: u32 = WM_APP + 2;
const T_TELL: usize = 1;
const T_GUARD: usize = 2;
const CLASS: PCWSTR = w!("Shell_TrayWnd");
/// Programs that never add their icon again when they are asked (they run with higher rights, or don't listen): Windows
/// keeps a picture of it, and a click opens the app itself. (The program, its name, and what can be opened.)
type Known = (&'static str, &'static str, &'static [(&'static str, &'static str)]);
const KNOWN: [Known; 5] = [
    ("nvdisplay.container", "NVIDIA", &[("NVIDIA Control Panel", "NVIDIACorp.NVIDIAControlPanel_56jybvy8sckqj!NVIDIACorp.NVIDIAControlPanel"), ("NVIDIA App", "com.nvidia.nvapp")]),
    ("armourycrate.usersessionhelper", "Armoury Crate", &[("Armoury Crate", "B9ECED6F.ArmouryCrate_qmba6cd70vzyy!App")]),
    ("phoneexperiencehost", "Phone Link", &[("Phone Link", "Microsoft.YourPhone_8wekyb3d8bbwe!App")]),
    ("rtkauduservice64", "Realtek Audio", &[("Realtek Audio Console", "RealtekSemiconductorCorp.RealtekAudioControl_dt26b99r8h8gj!App")]),
    ("securityhealthsystray", "Windows Security", &[("Windows Security", "Microsoft.SecHealthUI_8wekyb3d8bbwe!SecHealthUI")]),
];
/// Opens one of them, by its place among all.
pub fn open(n: usize) {
    if let Some((name, id)) = KNOWN.iter().flat_map(|k| k.2).nth(n) {
        if only_log() { eprintln!("tray open: {name}") } else { win::show(&format!("shell:AppsFolder\\{id}")) }
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Item {
    key: String,
    tip: String,
    pic: Option<Arc<Pixels>>,
    window: u32,
    uid: u32,
    callback: u32,
    version: u32,
    pid: u32,
    /// Its program, small letters, without ".exe".
    app: String,
    hidden: bool,
}
impl Item {
    fn known(&self) -> Option<&'static Known> {
        KNOWN.iter().find(|k| k.0 == self.app)
    }
    /// Its menu, for one that has none of its own: what can be opened, by its place among all.
    pub fn opens(&self) -> Vec<(usize, String)> {
        if self.callback != 0 {
            return vec![];
        }
        KNOWN.iter().flat_map(|k| k.2.iter().map(move |o| (k.0, o))).enumerate().filter(|(_, (app, _))| *app == self.app).map(|(i, (_, o))| (i, format!("Open {}", o.0))).collect()
    }
    pub fn name(&self) -> String {
        let tip = self.tip.split_whitespace().collect::<Vec<_>>().join(" ");
        if !tip.is_empty() { tip } else { self.known().map_or_else(|| self.app.clone(), |k| k.1.into()) }
    }
}

/// How the user sorted the icons: which stand on the dock itself, and which stay in the panel (traySplit() in system.js).
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Sort {
    /// As many as the settings say, and as many as were dragged there besides.
    pub max: usize,
    extra: usize,
    /// Apps by their program: these only in the panel; and which come first.
    hidden: Vec<String>,
    order: Vec<String>,
}
impl Sort {
    pub fn read(settings: &serde_json::Value, data: &serde_json::Value) -> Sort {
        let n = |v: &serde_json::Value| v.as_u64().unwrap_or(0).min(24) as usize;
        let list = |v: &serde_json::Value| v.as_array().into_iter().flatten().filter_map(|a| a.as_str()).map(String::from).collect();
        Sort { max: n(&settings["max"]), extra: n(&data["extra"]), hidden: list(&data["hidden"]), order: list(&data["order"]) }
    }
    pub fn keep(&self, w: &win::Widget) -> std::io::Result<()> {
        win::keep(w, &[("extra", self.extra.into()), ("hidden", self.hidden.clone().into()), ("order", self.order.clone().into())])
    }
    pub fn room(&self) -> usize {
        self.max + self.extra
    }
    /// Exactly this many from now on.
    pub fn set(&mut self, n: usize) {
        (self.max, self.extra) = (n, 0);
    }
    fn sorted(&self, all: &[Item]) -> Vec<Item> {
        let mut l = all.to_vec();
        l.sort_by_key(|i| self.order.iter().position(|o| *o == i.app).unwrap_or(self.order.len())); // (the rest as they came)
        l
    }
    /// Those on the dock, and those in the panel.
    pub fn split(&self, all: &[Item]) -> (Vec<Item>, Vec<Item>) {
        let (mut dock, mut rest) = (vec![], vec![]);
        for i in self.sorted(all) {
            if dock.len() < self.room() && !self.hidden.contains(&i.app) { dock.push(i) } else { rest.push(i) }
        }
        (dock, rest)
    }
    /// An app's icon was let go on the dock, before this one of the icons there (or at the end).
    pub fn put(&mut self, app: &str, before: Option<usize>, all: &[Item]) {
        let (dock, rest) = self.split(all);
        let before = before.and_then(|b| dock[b.min(dock.len())..].iter().find(|i| i.app != app)).map(|i| i.app.clone());
        let mut names: Vec<String> = Vec::new();
        for i in dock.iter().filter(|i| i.app != app) {
            if !names.contains(&i.app) { names.push(i.app.clone()) }
        }
        let at = before.and_then(|b| names.iter().position(|n| *n == b)).unwrap_or(names.len());
        names.insert(at, app.into());
        self.hidden.retain(|h| h != app);
        let need = all.iter().filter(|i| names.contains(&i.app)).count();
        self.extra = self.extra.max(need.saturating_sub(self.max));
        for a in rest.into_iter().map(|i| i.app).chain(std::mem::take(&mut self.order)) {
            if !names.contains(&a) { names.push(a) }
        }
        self.order = names;
    }
    /// An app's icon was let go over the panel.
    pub fn tuck(&mut self, app: &str, all: &[Item]) {
        let n = self.split(all).0.iter().filter(|i| i.app == app).count();
        if n > 0 {
            self.hidden.push(app.into());
            self.extra = self.extra.saturating_sub(n);
        }
    }
}

/// What the tray shows on the dock.
#[derive(Clone, PartialEq, Debug)]
pub struct Shown {
    pub look: usize,
    /// Those on the dock; all of them in a look of its own.
    pub icons: Vec<Item>,
    all: usize,
    /// The icon under the pointer.
    pub hot: Option<usize>,
}
impl Shown {
    pub fn new(look: usize, sort: &Sort, all: Option<&[Item]>) -> Shown {
        let all = all.unwrap_or_default();
        Shown { look, icons: if look == 0 { sort.split(all).0 } else { sort.sorted(all) }, all: all.len(), hot: None }
    }
    fn cell(z: &Sizes) -> f32 {
        z.zoom(26.0, 30.0, 34.0)
    }
    /// Where this icon stands.
    fn icon(&self, i: usize, z: &Sizes) -> Rect {
        let c = Self::cell(z);
        rect(4.0 + i as f32 * (c + 1.0), (z.bar - c) / 2.0, c, c)
    }
    /// The icon at this place of the tile.
    pub fn at(&self, z: &Sizes, (x, y): (f32, f32)) -> Option<usize> {
        (0..self.icons.len()).find(|i| self.look == 0 && self.icon(*i, z).contains(x, y))
    }
    /// Before which icon something let go here is put.
    pub fn before(&self, z: &Sizes, x: f32) -> Option<usize> {
        (0..self.icons.len()).find(|i| self.look == 0 && x < self.icon(*i, z).cx())
    }
    /// Where it is on the tile, for the app.
    pub fn place(&self, i: usize, z: &Sizes) -> Rect {
        self.icon(i, z)
    }
    pub fn width(&self, z: &Sizes, m: &dyn Fn(&str, f32, u16) -> f32) -> f32 {
        let (n, pad) = (self.icons.len(), 20.0 * z.pad);
        let small = z.zoom(14.0, 16.0, 18.0);
        match self.look {
            1 => pad + m("88", z.text(12.5, 14.0, 15.0), SEMIBOLD).ceil() + 20.0,
            2 => pad + n.clamp(1, 6).div_ceil(2) as f32 * (small + 4.0) - 4.0,
            3 => pad + n.clamp(1, 3) as f32 * 12.0 + 12.0 + if n > 3 { 4.0 + m("+88", SM, SEMIBOLD).ceil() } else { 0.0 },
            4 => pad + n.clamp(1, 4) as f32 * (small + 6.0) - 6.0,
            _ => 22.0 + 8.0 * z.pad + if n > 0 { 2.0 + n as f32 * (Self::cell(z) + 1.0) } else { 0.0 },
        }
    }
    pub fn paint(&self, ui: &mut Ui, z: &Sizes) {
        let (a, t, x) = (ui.p.area(), ui.t, 10.0 * z.pad);
        let small = z.zoom(14.0, 16.0, 18.0);
        let pic = |ui: &Ui, i: &Item, r: Rect| if let Some(p) = &i.pic { ui.p.image_fit(&seen(p, t.black), r, 1.0) };
        match self.look {
            1 => {
                let size = z.text(12.5, 14.0, 15.0);
                let w = ui.p.measure("88", size, SEMIBOLD).ceil();
                ui.text(&self.all.to_string(), rect(x, a.cy(), w, 0.0), size, SEMIBOLD, t.fg, Align::Right);
                ui.icon(Icon::Up, x + w + 12.0, a.cy(), 15.0, 2.0, t.fg);
            }
            2 => {
                let up = a.cy() - if self.icons.len() > 1 { small + 2.0 } else { small / 2.0 };
                for (i, item) in self.icons.iter().take(6).enumerate() {
                    pic(ui, item, rect(x + (i / 2) as f32 * (small + 4.0), up + (i % 2) as f32 * (small + 4.0), small, small));
                }
            }
            3 => {
                // (the first lies on top, each on a round bed so they don't run into each other)
                for (i, item) in self.icons.iter().take(3).enumerate().rev() {
                    let r = rect(x + i as f32 * 12.0, a.cy() - 12.0, 24.0, 24.0);
                    ui.p.circle(r.cx(), r.cy(), 13.0, t.over);
                    ui.p.stroke(r.inset(-1.0, -1.0), 13.0, 1.0, t.track);
                    pic(ui, item, r.center(15.0, 15.0));
                }
                if self.all > 3 {
                    ui.text(&format!("+{}", self.all - 3), rect(x + 52.0, a.cy(), 40.0, 0.0), SM, SEMIBOLD, t.fg, Align::Left);
                }
            }
            4 => {
                for (i, item) in self.icons.iter().take(4).enumerate() {
                    pic(ui, item, rect(x + i as f32 * (small + 6.0), a.cy() - small / 2.0 - 4.0, small, small));
                }
                ui.p.fill(rect(a.cx() - 11.0, a.cy() + small / 2.0 + 3.0, 22.0, 3.0), 1.5, t.fg.alpha(0.5));
            }
            _ => {
                let k = z.zoom(16.0, 18.0, 20.0);
                for (i, item) in self.icons.iter().enumerate() {
                    let r = self.icon(i, z);
                    if self.hot == Some(i) {
                        ui.p.fill(r, 9.0, t.module_hover);
                    }
                    pic(ui, item, r.center(k, k));
                }
                ui.icon(Icon::Up, a.w - (22.0 + 8.0 * z.pad) / 2.0, a.cy(), 15.0, 2.0, t.fg);
            }
        }
    }
}

/// What an app said about its icon.
#[derive(Default, Debug, PartialEq)]
struct Told {
    what: u32,
    key: String,
    guid: bool,
    window: u32,
    uid: u32,
    callback: Option<u32>,
    icon: Option<u32>,
    tip: Option<String>,
    hidden: Option<bool>,
    version: Option<u32>,
}
/// SHELLTRAYDATA: a signature, the message (0 add, 1 change, 2 delete, 4 version), then NOTIFYICONDATA with 32-bit handles,
/// the same for 32- and 64-bit apps.
fn read(d: &[u8]) -> Option<Told> {
    let num = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let n = |o: usize| num(8 + o);
    let (window, uid, flags) = (n(4)?, n(8)?, n(12)?);
    let has = |bit: u32| flags & bit != 0;
    let id = d.get(8 + 936..8 + 952).filter(|b| has(0x20) && b.iter().any(|b| *b != 0));
    let text = || {
        let t: Vec<u16> = d[32..].chunks_exact(2).take(128).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        String::from_utf16_lossy(&t)
    };
    Some(Told {
        what: num(4)?, key: id.map_or_else(|| format!("{window}:{uid}"), |b| format!("{b:02x?}")), guid: id.is_some(), window, uid,
        callback: n(16).filter(|_| has(1)), icon: n(20).filter(|_| has(2)), tip: (has(4) && d.len() > 32).then(text),
        hidden: n(280).zip(n(284)).filter(|s| has(8) && s.1 & 1 != 0).map(|s| s.0 & 1 != 0), version: n(800),
    })
}

static ICONS: Mutex<Option<HashMap<String, Item>>> = Mutex::new(None);
static SAVED: Mutex<Vec<Item>> = Mutex::new(Vec::new());
/// Where the icon that was clicked is, for apps that open their window next to it.
static PLACE: Mutex<Option<(String, RECT)>> = Mutex::new(None);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static DOCK: AtomicIsize = AtomicIsize::new(0);
/// Someone looks: the panel is open, or the dock itself shows icons.
static OPEN: AtomicBool = AtomicBool::new(false);
static SHOWN: AtomicBool = AtomicBool::new(false);
fn watched() -> bool {
    OPEN.load(Relaxed) || SHOWN.load(Relaxed)
}
/// The dock shows icons, or how many there are.
pub fn watch(dock: bool) {
    let running = WINDOW.load(Relaxed);
    if dock && !SHOWN.swap(dock, Relaxed) && running > 0 {
        unsafe { let _ = PostMessageW(Some(hwnd(running)), LOOK, WPARAM(0), LPARAM(0)); }
    }
    SHOWN.store(dock, Relaxed);
}
/// It could not be done: another program has put itself in front, or there is no Explorer.
static FAILED: AtomicBool = AtomicBool::new(false);

/// Listens while a dock has the widget.
pub fn listen(dock: HWND, on: bool) {
    DOCK.store(dock.0 as isize, Relaxed);
    let running = WINDOW.load(Relaxed);
    if on && running == 0 && (test("nofocus").is_none() || test("tray").is_some()) {
        FAILED.store(false, Relaxed);
        WINDOW.store(-1, Relaxed); // (on its way)
        std::thread::spawn(|| {
            if let Err(e) = unsafe { run() } {
                eprintln!("tray: {e}");
                FAILED.store(true, Relaxed);
            }
            WINDOW.store(0, Relaxed);
            EXPLORER.store(0, Relaxed);
            if let Ok(mut i) = ICONS.lock() {
                *i = None;
            }
        });
    } else if !on && running > 0 {
        unsafe { let _ = PostMessageW(Some(hwnd(running)), STOP, WPARAM(0), LPARAM(0)); }
    }
}
/// What programs tell the taskbar about a window: how far something is, and a small picture on its icon.
#[derive(Clone, PartialEq)]
pub struct State {
    pub window: isize,
    /// 1 busy, 2 going on, 4 went wrong, 8 paused.
    pub state: u32,
    pub part: f32,
    pub badge: Option<Arc<Pixels>>,
    pub exe: String,
}
static STATES: Mutex<Vec<State>> = Mutex::new(Vec::new());
pub fn states() -> Vec<State> {
    STATES.lock().map(|mut s| { s.retain(|t| unsafe { IsWindow(Some(hwnd(t.window))) }.as_bool()); s.clone() }).unwrap_or_default()
}
/// The dock's stand-in for the part of Explorer's taskbar that hears of it, and Explorer's own.
static BAND: AtomicIsize = AtomicIsize::new(0);
static THEIRS: AtomicIsize = AtomicIsize::new(0);
unsafe extern "system" fn bandproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg < WM_USER && msg != WM_COPYDATA {
        return DefWindowProcW(h, msg, w, l);
    }
    note(msg.wrapping_sub(WM_USER), w.0 as u32 as i32 as isize, l.0);
    let (theirs, mut answer) = (hwnd(THEIRS.load(Relaxed)), 0usize);
    if IsWindow(Some(theirs)).as_bool() {
        SendMessageTimeoutW(theirs, msg, w, l, SMTO_ABORTIFHUNG, 2000, Some(&mut answer));
    }
    LRESULT(answer as isize)
}
fn note(what: u32, window: isize, v: isize) {
    if ![64, 65, 79].contains(&what) {
        return;
    }
    let pic = if what == 79 && v != 0 { unsafe { pixels(HICON(v as _)) }.map(Arc::new) } else { None };
    let Ok(mut s) = STATES.lock() else { return };
    let i = s.iter().position(|t| t.window == window).unwrap_or_else(|| {
        s.push(State { window, state: 0, part: 0.0, badge: None, exe: win::file(&win::exe_of_pid(win::pid(hwnd(window)))).to_lowercase() });
        s.len() - 1
    });
    let t = &mut s[i];
    match what {
        65 => t.state = v as u32 & 15,
        // (how far alone means it goes on: Chrome never says the first)
        64 => {
            t.part = v.clamp(0, 65535) as f32 / 65535.0;
            if t.state == 0 { t.state = 2 }
        }
        _ => t.badge = pic,
    }
    if t.state == 0 && t.badge.is_none() {
        s.remove(i);
    }
    drop(s);
    unsafe { let _ = PostMessageW(Some(hwnd(DOCK.load(Relaxed))), WM_STATE, WPARAM(0), LPARAM(0)); }
}
static EXPLORER: AtomicIsize = AtomicIsize::new(0);
/// Explorer's own, also after it was started again.
fn explorer() -> Option<HWND> {
    let h = hwnd(EXPLORER.load(Relaxed));
    if !h.is_invalid() && unsafe { IsWindow(Some(h)) }.as_bool() {
        return Some(h);
    }
    let h = bar::explorer();
    EXPLORER.store(h.map_or(0, |h| h.0 as isize), Relaxed);
    h
}
unsafe fn run() -> Result<()> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    explorer().ok_or_else(|| Error::new(E_FAIL, "Windows' own tray isn't running"))?;
    let inst = GetModuleHandleW(None)?.into();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: CLASS, ..Default::default() }); // (an earlier one can be there still)
    let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, CLASS, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
    // (apps with few rights may talk to Explorer's: they would find this one and be turned away)
    let _ = ChangeWindowMessageFilterEx(h, WM_COPYDATA, MSGFLT_ALLOW, None);
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(bandproc), hInstance: inst, lpszClassName: w!("MSTaskSwWClass"), ..Default::default() });
    let band = CreateWindowExW(Default::default(), w!("MSTaskSwWClass"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(inst), None)?;
    for m in [64, 65, 79, 85] {
        let _ = ChangeWindowMessageFilterEx(band, WM_USER + m, MSGFLT_ALLOW, None);
    }
    BAND.store(band.0 as isize, Relaxed);
    copy_props(h);
    front(h);
    if FindWindowW(CLASS, None).ok() != Some(h) {
        let _ = DestroyWindow(h);
        return Err(Error::new(E_FAIL, "Windows didn't let the dock receive tray icons"));
    }
    if let Ok(mut i) = ICONS.lock() {
        *i = Some(HashMap::new());
    }
    WINDOW.store(h.0 as isize, Relaxed);
    SetTimer(Some(h), T_GUARD, 2000, None);
    call(h);
    look();
    tell();
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
        DispatchMessageW(&m);
    }
    Ok(())
}
unsafe fn front(h: HWND) {
    let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}
/// Every app adds its icons again, as Explorer asks when it is new. Many keep theirs on a message-only window, which a
/// broadcast passes by: those are asked one by one.
unsafe fn call(me: HWND) {
    let new = RegisterWindowMessageW(w!("TaskbarCreated"));
    let _ = SendNotifyMessageW(HWND_BROADCAST, new, WPARAM(0), LPARAM(0));
    let next = |after: Option<HWND>| FindWindowExW(Some(HWND_MESSAGE), after, None, None).ok();
    for h in std::iter::successors(next(None), |h| next(Some(*h))).take(4000).filter(|h| *h != me) {
        let _ = PostMessageW(Some(h), new, WPARAM(0), LPARAM(0));
    }
}
/// What Explorer keeps on its taskbar, which apps and Windows read; but not its pointers for dragging and screen readers.
unsafe fn copy_props(h: HWND) {
    unsafe extern "system" fn one(_: HWND, name: PCWSTR, data: HANDLE, out: usize) -> BOOL {
        if name.0 as usize >> 16 != 0 {
            (*(out as *mut Vec<(HSTRING, HANDLE)>)).push((name.to_hstring(), data));
        }
        true.into()
    }
    let mut all: Vec<(HSTRING, HANDLE)> = Vec::new();
    if let Some(e) = explorer() {
        EnumPropsExW(e, Some(one), LPARAM(&mut all as *mut _ as isize));
    }
    for (name, data) in all {
        let n = name.to_string();
        if n == "TaskbandHWND" {
            THEIRS.store(data.0 as isize, Relaxed);
            let _ = SetPropW(h, &name, Some(HANDLE(BAND.load(Relaxed) as _)));
        } else if !n.starts_with("Ole") && !n.starts_with("MSAA") {
            let _ = SetPropW(h, &name, Some(data));
        }
    }
}
unsafe fn forward(msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let mut answer = 0usize;
    if let Some(e) = explorer() {
        SendMessageTimeoutW(e, msg, w, l, SMTO_ABORTIFHUNG, 2000, Some(&mut answer));
    }
    LRESULT(answer as isize)
}
thread_local! {
    /// When Explorer was started again: the apps talk to it first, then they are asked once more.
    static AGAIN: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}
unsafe extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COPYDATA if l.0 != 0 => {
            let c = &*(l.0 as *const COPYDATASTRUCT);
            let data = if c.lpData.is_null() { &[][..] } else { std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize) };
            if let Some(at) = place(data).filter(|_| c.dwData == 3) {
                return LRESULT(at);
            }
            let mine = c.dwData == 1 && read(data).is_some_and(|t| take(h, t));
            let answer = forward(msg, w, l);
            return if mine { LRESULT(1) } else { answer };
        }
        STOP => { let _ = DestroyWindow(h); }
        WM_DESTROY => {
            let _ = DestroyWindow(hwnd(BAND.swap(0, Relaxed)));
            if let Ok(mut s) = STATES.lock() { s.clear() }
            PostQuitMessage(0);
        }
        LOOK => {
            look();
            tell();
        }
        WM_TIMER if w.0 == T_TELL => {
            let _ = KillTimer(Some(h), T_TELL);
            tell();
        }
        WM_TIMER => {
            // stay the one apps find; follow a new Explorer; drop what apps left behind when they ended
            let old = EXPLORER.load(Relaxed);
            if explorer().is_some_and(|e| e.0 as isize != old) {
                AGAIN.set(Some(Instant::now() + Duration::from_secs(2)));
            }
            if FindWindowW(CLASS, None).ok() != Some(h) {
                front(h);
            }
            copy_props(h);
            if AGAIN.get().is_some_and(|t| t <= Instant::now()) {
                AGAIN.set(None);
                call(h);
            }
            let gone = ICONS.lock().ok().and_then(|mut i| i.as_mut().map(|i| {
                let n = i.len();
                i.retain(|_, i| i.window == 0 || IsWindow(Some(window(i.window))).as_bool());
                i.len() < n
            }));
            if gone == Some(true) {
                tell();
            }
        }
        // (sent to the taskbar itself: Explorer's to answer. What is broadcast it gets by itself.)
        WM_USER..=0x7fff | WM_COMMAND => return forward(msg, w, l),
        _ => return DefWindowProcW(h, msg, w, l),
    }
    LRESULT(0)
}
/// Windows writes handles in 32 bits.
fn window(h: u32) -> HWND {
    hwnd(h as i32 as isize)
}
fn tell() {
    if watched() {
        unsafe { let _ = PostMessageW(Some(hwnd(DOCK.load(Relaxed))), WM_TRAY, WPARAM(0), LPARAM(0)); }
    }
}
/// An app asks where its icon is: top left, or (2) bottom right.
fn place(d: &[u8]) -> Option<isize> {
    let num = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let id = d.get(24..40)?;
    let key = if id.iter().any(|b| *b != 0) { format!("{id:02x?}") } else { format!("{}:{}", num(16)?, num(20)?) };
    let r = PLACE.lock().ok()?.as_ref().filter(|p| p.0 == key)?.1;
    let (x, y) = if num(4)? == 2 { (r.right, r.bottom) } else { (r.left, r.top) };
    Some(((y << 16) | (x & 0xffff)) as isize)
}
/// Notes what an app said; whether it was about an icon.
fn take(h: HWND, t: Told) -> bool {
    // (before the lock, and right away: the app may throw its picture away after this)
    let pic = t.icon.map(|i| unsafe { pixels(HICON(i as i32 as isize as _)) }.map(Arc::new));
    let owner = Some(window(t.window)).filter(|w| t.window != 0 && unsafe { IsWindow(Some(*w)) }.as_bool()).map(win::pid);
    let Ok(mut all) = ICONS.lock() else { return false };
    let Some(all) = all.as_mut() else { return false };
    match t.what {
        2 => { all.remove(&t.key); }
        4 => if let (Some(i), Some(v)) = (all.get_mut(&t.key), t.version) {
            i.version = v;
            return true;
        },
        // (a change of an icon that isn't known yet adds it: Windows Security comes back that way)
        0 | 1 if t.what == 0 || t.icon.is_some() || all.contains_key(&t.key) => {
            let i = all.entry(t.key.clone()).or_default();
            i.key = t.key;
            // (later ones can come without their window)
            if let Some(pid) = owner {
                if i.pid != pid {
                    (i.pid, i.app) = (pid, name(&win::exe_of_pid(pid)));
                }
                i.window = t.window;
            }
            if !t.guid || t.uid != 0 {
                i.uid = t.uid;
            }
            i.callback = t.callback.unwrap_or(i.callback);
            i.pic = pic.unwrap_or(i.pic.take());
            i.tip = t.tip.unwrap_or(std::mem::take(&mut i.tip));
            i.hidden = t.hidden.unwrap_or(i.hidden);
        }
        _ => return false,
    }
    // (some apps move their icon: at most four times a second)
    if watched() {
        unsafe { SetTimer(Some(h), T_TELL, 250, None); }
    }
    true
}
fn name(exe: &str) -> String {
    let n = win::file(exe).to_lowercase();
    n.strip_suffix(".exe").unwrap_or(&n).into()
}
/// An icon's picture, as the painter wants it.
unsafe fn pixels(icon: HICON) -> Option<Pixels> {
    let mut i = ICONINFO::default();
    GetIconInfo(icon, &mut i).ok()?;
    let dc = GetDC(None);
    let all = |b: HBITMAP| {
        let mut m = BITMAP::default();
        if b.is_invalid() || GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _)) == 0 {
            return None;
        }
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        if !(1..=256).contains(&w) || !(1..=512).contains(&h) {
            return None;
        }
        let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u8; (w * h * 4) as usize];
        (GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS) != 0).then_some((w as u32, h as u32, px))
    };
    let (color, mask) = (all(i.hbmColor), all(i.hbmMask));
    ReleaseDC(None, dc);
    for b in [i.hbmColor, i.hbmMask] {
        let _ = DeleteObject(b.into());
    }
    match (color, mask) {
        (Some((w, h, px)), mask) => Some((w, h, solid(px, mask.map(|m| m.2).as_deref()))),
        // (black and white: the mask, and the picture under it)
        (None, Some((w, h, mut px))) => {
            let below = px.split_off(px.len() / 2);
            Some((w, h / 2, solid(below, Some(&px))))
        }
        _ => None,
    }
}
/// Its own see-through parts, or for an old picture without any those of its mask; colours come out times that.
fn solid(mut px: Vec<u8>, mask: Option<&[u8]>) -> Vec<u8> {
    let own = px.chunks_exact(4).any(|p| p[3] != 0);
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        if !own {
            p[3] = if mask.and_then(|m| m.get(i * 4)).is_some_and(|m| *m != 0) { 0 } else { 255 };
        }
        let a = p[3] as u16;
        p[..3].iter_mut().for_each(|c| *c = (*c as u16 * a / 255) as u8);
    }
    px
}
/// Apps pick white or black icons for Windows' own taskbar: a plain one that can't be seen here is turned round.
fn seen(p: &Pixels, black_ink: bool) -> Rc<Bitmap> {
    let (mut n, mut luma, mut color) = (0.0f32, 0.0, 0.0);
    for p in p.2.chunks_exact(4).filter(|p| p[3] >= 80) {
        let of = |c: u8| (c as f32 / p[3] as f32).min(1.0);
        let (b, g, r) = (of(p[0]), of(p[1]), of(p[2]));
        let (top, low) = (r.max(g).max(b), r.min(g).min(b));
        n += 1.0;
        luma += 0.299 * r + 0.587 * g + 0.114 * b;
        color += if top > 0.0 { (top - low) / top } else { 0.0 };
    }
    let turn = n > 8.0 && color / n < 0.18 && if black_ink { luma / n > 0.62 } else { luma / n < 0.3 };
    let mut px = p.2.clone();
    if turn {
        px.chunks_exact_mut(4).for_each(|p| (0..3).for_each(|i| p[i] = p[3].saturating_sub(p[i])));
    }
    Bitmap::new(p.0, p.1, px)
}

/// The pictures Windows keeps of the `KNOWN` programs that run now.
fn look() {
    let running: Vec<String> = sense::processes().unwrap_or_default().into_iter().map(|p| p.1.to_lowercase()).collect();
    let mut found: HashMap<String, (Item, Vec<u8>)> = HashMap::new();
    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Control Panel\\NotifyIconSettings"), None, KEY_READ, &mut root) != ERROR_SUCCESS {
            return;
        }
        let value = |key: PCWSTR, name: PCWSTR, kind: REG_ROUTINE_FLAGS| {
            let mut n = 0;
            (RegGetValueW(root, key, name, kind, None, None, Some(&mut n)) == ERROR_SUCCESS).then_some(())?;
            let mut b = vec![0u8; n as usize];
            (RegGetValueW(root, key, name, kind, None, Some(b.as_mut_ptr() as _), Some(&mut n)) == ERROR_SUCCESS).then_some(())?;
            b.truncate(n as usize);
            Some(b)
        };
        let text = |b: Vec<u8>| String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>());
        for i in 0.. {
            let (mut key, mut n) = ([0u16; 256], 256);
            if RegEnumKeyExW(root, i, Some(PWSTR(key.as_mut_ptr())), &mut n, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            let key = PCWSTR(key.as_ptr());
            let Some(app) = value(key, w!("ExecutablePath"), RRF_RT_REG_SZ).map(|b| name(&text(b))) else { continue };
            if !running.contains(&app) || !KNOWN.iter().any(|k| k.0 == app) {
                continue;
            }
            let Some(png) = value(key, w!("IconSnapshot"), RRF_RT_REG_BINARY) else { continue };
            let tip = value(key, w!("InitialTooltip"), RRF_RT_REG_SZ).map(text).unwrap_or_default();
            // (one with a name, then the larger picture)
            if found.get(&app).is_none_or(|(o, p)| (o.tip.is_empty(), png.len()) > (tip.is_empty(), p.len())) {
                found.insert(app.clone(), (Item { key: format!("saved:{app}"), tip, app, ..Default::default() }, png));
            }
        }
        let _ = RegCloseKey(root);
    }
    let mut l: Vec<Item> = found.into_values().filter_map(|(i, png)| Some(Item { pic: Some(Arc::new(win::decode(&png, 32, 32).ok()?)), ..i })).collect();
    l.sort_by(|a, b| a.app.cmp(&b.app));
    if let Ok(mut s) = SAVED.lock() {
        *s = l;
    }
}
/// Every icon there is, for a dock or a panel that shows them; `None`: still coming, or nobody looks.
pub fn now() -> Option<Vec<Item>> {
    if watched() { list() } else { None }
}
fn list() -> Option<Vec<Item>> {
    if test("nofocus").is_some() && test("tray").is_none() {
        return Some(pretend());
    }
    let me = std::process::id();
    // (Explorer's own are Windows' sound, network and battery: the dock has those)
    let mut l: Vec<Item> = ICONS.lock().ok()?.as_ref()?.values().filter(|i| !i.hidden && i.pic.is_some() && i.pid != me && i.app != "explorer").cloned().collect();
    l.sort_by(|a, b| (a.pid, &a.key).cmp(&(b.pid, &b.key)));
    let more: Vec<Item> = SAVED.lock().ok()?.iter().filter(|s| l.iter().all(|i| i.app != s.app)).cloned().collect();
    l.extend(more);
    if test("tray").is_some() {
        eprintln!("tray: {} icons", l.len());
        l.retain(|i| i.tip.starts_with("Landing test")); // (a test never shows what the user runs)
    }
    Some(l)
}
/// A test clicks no real icon (with `tray` only its own are shown).
fn only_log() -> bool {
    test("nofocus").is_some() && test("tray").is_none()
}
fn pretend() -> Vec<Item> {
    let n = test("icons").unwrap_or(7.0) as usize;
    (0..n).map(|i| {
        let (c, tip) = [([0, 0, 255], "Mail"), ([255, 255, 255], "White mark: 3 new messages in two places"), ([0, 0, 0], "Black mark"), ([80, 200, 0], "Sync\nEverything is up to date")][i % 4];
        let px = (0..256).flat_map(|p: i32| if (p % 16 - 8).pow(2) + (p / 16 - 8).pow(2) < 40 { [c[0], c[1], c[2], 255] } else { [0; 4] }).collect();
        let app = if i == 4 { KNOWN[0].0.into() } else { format!("app{i}") };
        Item { key: i.to_string(), tip: tip.into(), pic: Some(Arc::new((16, 16, px))), callback: (i != 4) as u32, app, ..Default::default() }
    }).collect()
}

const ROWS: usize = 8;
const CELL: f32 = 40.0;
const FIRST: usize = 1;
pub struct Icons {
    /// The ones that aren't on the dock, and how many are.
    list: Option<Vec<Item>>,
    dock: usize,
    pics: Vec<Rc<Bitmap>>,
    black: bool,
    /// Five side by side, or ten when there are more than forty.
    cols: usize,
}
impl Icons {
    pub fn new(black: bool, sort: &Sort) -> Icons {
        OPEN.store(true, Relaxed);
        let running = WINDOW.load(Relaxed);
        if running > 0 {
            unsafe { let _ = PostMessageW(Some(hwnd(running)), LOOK, WPARAM(0), LPARAM(0)); }
        }
        let all = now();
        // (it keeps its width while it is open)
        let many = all.as_ref().is_some_and(|a| sort.split(a).1.len() > 5 * ROWS);
        let mut i = Icons { list: None, dock: 0, pics: vec![], black, cols: if many { 10 } else { 5 } };
        i.update(sort, all.as_deref());
        i
    }
    fn w(&self) -> f32 {
        12.0 + self.cols as f32 * CELL
    }
    pub fn close() {
        OPEN.store(false, Relaxed);
    }
    pub fn update(&mut self, sort: &Sort, all: Option<&[Item]>) -> bool {
        let (dock, new) = all.map(|a| sort.split(a)).map_or((0, None), |(d, mut r)| {
            // shortcut: as many as fit, when someone has more than eighty
            r.truncate(self.cols * ROWS);
            (d.len(), Some(r))
        });
        if new == self.list && dock == self.dock {
            return false;
        }
        self.pics = new.iter().flatten().filter_map(|i| i.pic.as_ref()).map(|p| seen(p, self.black)).collect();
        (self.list, self.dock) = (new, dock);
        true
    }
    pub fn size(&self) -> ((f32, f32), (f32, f32)) {
        let h = |rows: usize| 8.0 + rows.max(1) as f32 * CELL + 42.0;
        ((self.w(), h(self.pics.len().div_ceil(self.cols).min(ROWS))), (self.w(), h(ROWS)))
    }
    pub fn item(&self, id: usize) -> Option<&Item> {
        self.list.as_ref()?.get(id.checked_sub(FIRST)?)
    }
    pub fn paint(&self, ui: &mut Ui) {
        let (t, cols) = (ui.t, self.cols);
        let n = self.pics.len();
        let (all, h) = self.size().0;
        let note = match &self.list {
            _ if FAILED.load(Relaxed) => "Tray icons aren't available right now",
            None => "Looking…",
            Some(l) if l.is_empty() && self.dock > 0 => "Drag icons here to tuck them away",
            Some(l) if l.is_empty() => "Nothing runs in the background",
            _ => "",
        };
        if !note.is_empty() {
            return ui.text(note, rect(8.0, 0.0, all - 16.0, h), SM, REGULAR, t.fg2, Align::Center);
        }
        for (i, b) in self.pics.iter().enumerate() {
            let (id, r) = (FIRST + i, rect(8.0 + (i % cols) as f32 * CELL, 8.0 + (i / cols) as f32 * CELL, 36.0, 36.0));
            if ui.is_hot(id) {
                ui.p.fill(r, 10.0, t.module_hover);
            }
            let k = if ui.down == Some(id) { 18.0 } else { 20.0 };
            ui.p.image_fit(b, r.center(k, k), 1.0);
            ui.ring(id, r, 10.0);
            ui.hit(id, r);
        }
        // what it is, for the one that is pointed at
        let y = h - 38.0;
        ui.line(16.0, y - 2.0, all - 32.0);
        let hot = ui.hot.and_then(|h| self.item(h));
        let w = all - 24.0;
        let (one, rest) = hot.map_or_else(|| (if n == 1 { "1 app in the background".into() } else { format!("{n} apps in the background") }, String::new()), |i| two(&i.name(), w, |s| ui.p.measure(s, XS, MEDIUM)));
        let mid = y + 16.0;
        let col = if hot.is_some() { t.fg } else { t.fg2 };
        ui.text(&one, rect(12.0, mid - if rest.is_empty() { 0.0 } else { 7.0 }, w, 0.0), XS, MEDIUM, col, Align::Center);
        ui.text(&rest, rect(12.0, mid + 7.0, w, 0.0), XS, MEDIUM, col, Align::Center);
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Left,
    Right,
    /// The second of two quick ones.
    Twice,
}
impl Item {
    pub fn app(&self) -> &str {
        &self.app
    }
    pub fn same(&self, o: &Item) -> bool {
        self.key == o.key
    }
    /// A click on it, as the taskbar would tell its app. `at`: where the icon is on the screen.
    pub fn press(&self, how: Press, at: RECT) -> Box<dyn FnOnce()> {
        // (so its menu or window can come to the front; asked while the dock was the last to be clicked)
        if !only_log() {
            unsafe { let _ = AllowSetForegroundWindow(self.pid); }
        }
        let i = self.clone();
        Box::new(move || i.click(how, at))
    }
    /// It under the pointer, while it is dragged.
    pub fn cursor(&self) -> Option<HCURSOR> {
        let (w, h, px) = &**self.pic.as_ref()?;
        // (Windows wants the colours as they are, not times how solid they are)
        let px: Vec<u8> = px.chunks_exact(4).flat_map(|p| { let a = p[3].max(1) as u16; [p[0], p[1], p[2]].map(|c| (c as u16 * 255 / a).min(255) as u8).into_iter().chain([p[3]]) }).collect();
        let mask = vec![0u8; (w.div_ceil(16) * 2 * h) as usize];
        unsafe {
            let (color, mask) = (CreateBitmap(*w as i32, *h as i32, 1, 32, Some(px.as_ptr() as _)), CreateBitmap(*w as i32, *h as i32, 1, 1, Some(mask.as_ptr() as _)));
            let c = CreateIconIndirect(&ICONINFO { fIcon: false.into(), xHotspot: w / 2, yHotspot: h / 2, hbmMask: mask, hbmColor: color });
            let _ = (DeleteObject(color.into()), DeleteObject(mask.into()));
            c.ok().map(|c| HCURSOR(c.0))
        }
    }
    fn click(&self, how: Press, at: RECT) {
        if only_log() {
            return eprintln!("tray click: {} {how:?}", self.name());
        }
        if self.callback == 0 {
            return match self.opens().first() {
                Some(o) if how != Press::Twice => open(o.0), // (the first of the two did it)
                Some(_) => {}
                None => eprintln!("tray: {} has nothing to click", self.app),
            };
        }
        if let Ok(mut p) = PLACE.lock() {
            *p = Some((self.key.clone(), at));
        }
        let (x, y) = ((at.left + at.right) / 2, (at.top + at.bottom) / 2);
        for m in messages(how, self.version) {
            let (w, l) = said(self.version, self.uid, (x, y), m);
            if let Err(e) = unsafe { PostMessageW(Some(window(self.window)), self.callback, w, l) } {
                eprintln!("tray: {e}");
            }
        }
    }
}
/// Down and up, and since version 3 also what is meant by it.
fn messages(how: Press, version: u32) -> Vec<u32> {
    let mut m = match how { Press::Right => vec![WM_RBUTTONDOWN, WM_RBUTTONUP], Press::Left => vec![WM_LBUTTONDOWN, WM_LBUTTONUP], Press::Twice => vec![WM_LBUTTONDBLCLK, WM_LBUTTONUP] };
    if version >= 3 && how != Press::Twice {
        m.push(if how == Press::Right { WM_CONTEXTMENU } else { WM_USER });
    }
    m
}
/// Since version 4 the place comes first, and the message with the icon's number; before, the number and the message.
fn said(version: u32, uid: u32, (x, y): (i32, i32), m: u32) -> (WPARAM, LPARAM) {
    if version >= 4 {
        (WPARAM((((y & 0xffff) << 16) | (x & 0xffff)) as u32 as usize), LPARAM((((uid & 0xffff) << 16) | m) as i32 as isize))
    } else {
        (WPARAM(uid as usize), LPARAM(m as isize))
    }
}
/// Where a place in the panel is on the screen.
pub fn on_screen(r: Rect, from: (f32, f32), zoom: f32, k: f32, screen: RECT) -> RECT {
    let q = |v: f32| (v * k).round() as i32;
    let r = r.scale(zoom).offset(from.0, from.1);
    RECT { left: screen.left + q(r.x), top: screen.top + q(r.y), right: screen.left + q(r.right()), bottom: screen.top + q(r.bottom()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn message(what: u32, flags: u32, tip: &str) -> Vec<u8> {
        let mut d = vec![0u8; 8 + 956];
        let mut put = |o: usize, v: u32| d[o..o + 4].copy_from_slice(&v.to_le_bytes());
        [(4, what), (8, 956), (12, 77), (16, 5), (20, flags), (24, 0x8001), (28, 99), (288, 1), (292, 1), (808, 4)].iter().for_each(|p| put(p.0, p.1));
        tip.encode_utf16().enumerate().for_each(|(i, c)| d[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes()));
        d
    }
    #[test]
    fn what_apps_say() {
        let t = read(&message(0, 1 | 2 | 4, "Mail")).unwrap();
        assert_eq!((t.key.as_str(), t.callback, t.icon, t.tip.as_deref(), t.hidden, t.version), ("77:5", Some(0x8001), Some(99), Some("Mail"), None, Some(4)));
        let t = read(&message(1, 8, "")).unwrap();
        assert_eq!((t.callback, t.icon, t.tip, t.hidden), (None, None, None, Some(true)));
        // (its own number instead of its window; and cut short in every way)
        let mut d = message(0, 0x20, "");
        d[944] = 7;
        assert!(read(&d).unwrap().guid && read(&d).unwrap().key != "77:5");
        for n in 0..d.len() {
            let _ = (read(&d[..n]), place(&d[..n]));
        }
        assert_eq!(read(&d[..12]), None);
    }
    #[test]
    fn clicks() {
        assert_eq!(said(4, 5, (100, 1000), 0x7b), (WPARAM(1000 << 16 | 100), LPARAM(5 << 16 | 0x7b)));
        assert_eq!(said(0, 5, (100, 1000), 0x201), (WPARAM(5), LPARAM(0x201)));
        assert_eq!((messages(Press::Right, 0).len(), messages(Press::Left, 3), messages(Press::Twice, 4)), (2, vec![0x201, 0x202, 0x400], vec![0x203, 0x202]));
        let nvidia = Item { app: "nvdisplay.container".into(), ..Default::default() };
        assert_eq!((nvidia.opens().len(), nvidia.opens()[1].clone(), Item { callback: 1, ..nvidia }.opens().len()), (2, (1, "Open NVIDIA App".into()), 0));
    }
    #[test]
    fn sorted_by_hand() {
        let all: Vec<Item> = ["a", "b", "b", "c", "d"].iter().enumerate().map(|(i, a)| Item { app: a.to_string(), key: i.to_string(), ..Default::default() }).collect();
        let see = |s: &Sort| { let (d, r) = s.split(&all); [d, r].map(|l| l.iter().map(|i| i.app.as_str()).collect::<String>()) };
        let mut s = Sort::default();
        assert_eq!(see(&s), ["", "abbcd"]);
        s.put("c", None, &all);
        assert_eq!(see(&s), ["c", "abbd"]);
        // (an app with two icons brings both, before the one it was let go on; and moves among them)
        s.put("b", Some(0), &all);
        assert_eq!((see(&s), s.room()), (["bbc".into(), "ad".to_string()], 3));
        s.put("b", None, &all);
        assert_eq!((see(&s), s.room()), (["cbb".into(), "ad".to_string()], 3));
        s.put("c", Some(0), &all);
        assert_eq!(see(&s), ["cbb", "ad"]);
        s.tuck("b", &all);
        assert_eq!((see(&s), s.room()), (["c".into(), "bbad".to_string()], 1));
        s.tuck("a", &all); // (it was there already)
        assert_eq!(see(&s), ["c", "bbad"]);
        // (with room in the settings the next one moves up)
        s.set(2);
        assert_eq!(see(&s), ["ca", "bbd"]);
        assert_eq!(see(&Sort::read(&serde_json::json!({ "max": 1 }), &serde_json::json!({ "extra": 1, "hidden": ["a"], "order": ["d", "gone"] }))), ["db", "abc"]);
    }
    #[test]
    fn see_through() {
        assert_eq!(solid(vec![200, 100, 50, 0, 10, 20, 30, 0], Some(&[255, 255, 255, 0, 0, 0, 0, 0])), [0, 0, 0, 0, 10, 20, 30, 255]);
        assert_eq!(solid(vec![200, 100, 50, 128], None), [100, 50, 25, 128]);
        let white = (4, 4, vec![255u8; 64]);
        assert_eq!((seen(&white, true).bgra[0], seen(&white, false).bgra[0]), (0, 255));
    }
}
