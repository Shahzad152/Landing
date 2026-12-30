//! What Windows' own taskbar and quick settings know and do: Wi-Fi, Bluetooth, dark mode, brightness, the microphone,
//! the recycle bin, drives and the rest. Read on a thread of its own, and only what a widget on show needs. (Ported from
//! Wifi.cs, BtCtl.cs, Devices.cs, System.cs and Asus.cs.)
use crate::extra::Extra;
use crate::sense::{self, Device};
use crate::win;
use std::os::windows::fs::FileExt;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TICK: Duration = Duration::from_millis(1500);
#[derive(Clone, PartialEq, Debug)]
pub struct Wifi {
    pub on: bool,
    /// The network this PC is on, how strong (of 100) and how fast (Mbit/s).
    pub name: Option<String>,
    pub signal: u8,
    pub speed: u32,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Net {
    pub name: String,
    pub signal: u8,
    pub known: bool,
    pub on: bool,
    pub safety: Safety,
    profile: String,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Safety {
    Open,
    /// A password, and what Windows calls it.
    Password(&'static str),
    /// It needs a sign-in, which only Windows' own page can do.
    Else,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Gadget {
    pub name: String,
    pub kind: Thing,
    pub on: bool,
    pub charge: Option<u8>,
    /// Its address, when it can be connected from here.
    pub at: Option<u64>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Thing { Ears, Speaker, Mouse, Keys, Phone, Computer, Other }
#[derive(Clone, PartialEq, Debug)]
pub struct Disk {
    pub letter: char,
    pub free: u64,
    pub all: u64,
}
impl Disk {
    /// How full, of 100.
    pub fn full(&self) -> u8 {
        (100.0 - self.free as f64 / self.all.max(1) as f64 * 100.0).round() as u8
    }
}
/// 0 quiet, 1 the middle, 2 fast; anything else is a mode set elsewhere.
#[derive(Clone, PartialEq, Debug)]
pub struct Mode {
    pub asus: bool,
    pub on: u8,
}
/// `None` is not known yet; `Some(None)`: this PC has none.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Hub {
    pub wifi: Option<Option<Wifi>>,
    pub nets: Option<Vec<Net>>,
    /// The network that is being joined, and what went wrong.
    pub joins: Option<(String, Option<String>)>,
    pub blue: Option<Option<bool>>,
    pub gadgets: Vec<Gadget>,
    /// The device that is being connected.
    pub links: Option<u64>,
    /// Bytes a second, down and up; and the last minute of both.
    pub flow: Option<(u64, u64)>,
    pub flows: Vec<(u64, u64)>,
    pub dark: bool,
    /// Notifications are kept quiet.
    pub quiet: bool,
    pub awake: bool,
    pub bright: Option<Option<u8>>,
    /// How loud, muted or not, and its name.
    pub mic: Option<Option<(u8, bool, String)>>,
    pub mode: Option<Option<Mode>>,
    /// How many things, and how many bytes.
    pub bin: Option<(u64, u64)>,
    pub disks: Vec<Disk>,
    /// "ENG", "US", and its whole name.
    pub tongue: Option<(String, String, String)>,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Do {
    Wifi(bool),
    Join(String, String),
    Part,
    Blue(bool),
    Link(u64, bool),
    Dark(bool),
    Quiet(bool),
    Awake(bool),
    Bright(u8),
    Mic(u8),
    Hush(bool),
    Mode(u8),
    Empty,
}
enum Ask {
    Use(Vec<Extra>),
    Show(Option<Extra>),
    Away(bool),
    Do(Do),
    Again,
}
static STATE: Mutex<Option<Hub>> = Mutex::new(None);
static ASK: OnceLock<Sender<Ask>> = OnceLock::new();

pub fn now() -> Hub {
    STATE.lock().ok().and_then(|s| s.clone()).unwrap_or_default()
}
fn tell(what: Ask) {
    if let Some(a) = ASK.get() {
        let _ = a.send(what);
    }
}
/// The widgets that are seen now, on the dock or in Settings. Nothing runs before the first one is.
pub fn keep(which: Vec<Extra>, dock: HWND) {
    if ASK.get().is_none() {
        if which.is_empty() {
            return;
        }
        let ((ask, asks), h) = (channel(), dock.0 as isize);
        if ASK.set(ask).is_ok() {
            std::thread::spawn(move || run(h, asks));
        }
    }
    tell(Ask::Use(which));
}
pub fn open(which: Option<Extra>) {
    tell(Ask::Show(which));
}
pub fn away(a: bool) {
    tell(Ask::Away(a));
}
/// Shown at once; done on another thread.
pub fn act(what: Do) {
    if let Ok(mut s) = STATE.lock() {
        done(s.get_or_insert_default(), &what);
    }
    tell(Ask::Do(what));
}
/// How things are once this is done.
fn done(h: &mut Hub, what: &Do) {
    match what {
        Do::Wifi(on) => if let Some(Some(w)) = &mut h.wifi { *w = Wifi { on: *on, name: None, signal: 0, speed: 0 } },
        Do::Join(name, _) => h.joins = Some((name.clone(), None)),
        Do::Part => if let Some(Some(w)) = &mut h.wifi { w.name = None },
        Do::Blue(on) => h.blue = Some(Some(*on)),
        Do::Link(at, _) => h.links = Some(*at),
        Do::Dark(on) => h.dark = *on,
        Do::Quiet(on) => h.quiet = *on,
        Do::Awake(on) => h.awake = *on,
        Do::Bright(v) => h.bright = Some(Some(*v)),
        Do::Mic(v) => if let Some(Some(m)) = &mut h.mic { (m.0, m.1) = (*v, *v == 0) },
        Do::Hush(on) => if let Some(Some(m)) = &mut h.mic { m.1 = *on },
        Do::Mode(v) => if let Some(Some(m)) = &mut h.mode { m.on = *v },
        Do::Empty => h.bin = Some((0, 0)),
    }
}

fn run(dock: isize, asks: std::sync::mpsc::Receiver<Ask>) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let news = || unsafe { let _ = PostMessageW(Some(win::hwnd(dock)), sense::WM_SENSE, WPARAM(0), LPARAM(0)); };
    if crate::test("nofocus").is_some() {
        // (a test sees made-up networks and devices, and changes nothing of the user's)
        if let Ok(mut s) = STATE.lock() {
            *s = Some(pretend());
        }
        news();
        for a in asks {
            if let Ask::Do(d) = a {
                eprintln!("hub: {}", if let Do::Join(n, p) = &d { format!("join {n}, {} letters", p.len()) } else { format!("{d:?}") });
                if let Ok(mut s) = STATE.lock() {
                    let s = s.get_or_insert_default();
                    match &d {
                        Do::Join(name, _) => { s.joins = None; s.wifi = Some(Some(Wifi { on: true, name: Some(name.clone()), signal: 80, speed: 400 })); s.nets.iter_mut().flatten().for_each(|n| n.on = n.name == *name); }
                        Do::Link(at, on) => { s.links = None; s.gadgets.iter_mut().filter(|g| g.at == Some(*at)).for_each(|g| g.on = *on); }
                        _ => {}
                    }
                }
                news();
            }
        }
        return;
    }
    let mut r = Reader::default();
    let (mut using, mut open, mut away, mut n, mut due) = (vec![], None, false, 0u32, Instant::now());
    loop {
        let first = match asks.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(a) => Some(a),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut tick = first.is_none();
        let (mut bright, mut mic) = (None, None);
        for a in first.into_iter().chain(asks.try_iter()) {
            match a {
                Ask::Use(u) => if u != using { (tick, n, using) = (true, 0, u) },
                Ask::Show(o) => (tick, n, open) = (tick || o.is_some(), 0, o),
                Ask::Away(a) => { tick |= away && !a; away = a; }
                Ask::Again => (tick, n) = (true, 0),
                Ask::Do(Do::Bright(v)) => bright = Some(v),
                Ask::Do(Do::Mic(v)) => mic = Some(v),
                // (this thread asks for it: Windows forgets when it ends)
                Ask::Do(Do::Awake(on)) => unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }); },
                Ask::Do(d) => {
                    if let Do::Mode(v) = d {
                        r.set = Some((v, r.seen));
                    }
                    // (joining a network or waking headphones takes seconds)
                    std::thread::spawn(move || {
                        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
                        let went = perform(&d);
                        if let Err(e) = &went {
                            // (the name of a network is nobody's business)
                            eprintln!("hub: {e}");
                        }
                        if let Ok(mut s) = STATE.lock() {
                            let s = s.get_or_insert_default();
                            match &d {
                                Do::Join(name, _) => s.joins = went.err().map(|e| (name.clone(), Some(e))),
                                Do::Link(..) => s.links = None,
                                _ => {}
                            }
                        }
                        tell(Ask::Again);
                    });
                }
            }
        }
        if let Some(v) = bright {
            brighten(v);
        }
        if let Some(v) = mic {
            log(mic_set(Some(v), Some(v == 0)));
        }
        if !tick {
            continue;
        }
        let has = |k: &[Extra]| k.iter().any(|k| using.contains(k)) || open.is_some_and(|o| k.contains(&o));
        let every = |t: u32| n % t == 0;
        let old = now();
        let mut h = old.clone();
        let quick = |k: Extra| open == Some(k);
        if has(&[Extra::Wifi, Extra::Quick]) && (every(3) || quick(Extra::Wifi)) {
            h.wifi = Some(wifi());
        }
        if quick(Extra::Wifi) && every(2) {
            if every(8) {
                let _ = with_wifi(|h, g| unsafe { WlanScan(h, g, None, None, None) });
            }
            h.nets = Some(nets());
        }
        if has(&[Extra::Blue, Extra::Quick]) && every(3) {
            h.blue = Some(radio(RadioKind::Bluetooth).and_then(|r| r.State().ok()).map(|s| s == RadioState::On));
        }
        if has(&[Extra::Blue]) && (every(6) || quick(Extra::Blue) && every(2)) {
            h.gadgets = if h.blue == Some(Some(true)) { gadgets() } else { vec![] };
        }
        if has(&[Extra::Net]) {
            if let Some(f) = r.flow() {
                h.flow = Some(f);
                h.flows.push(f);
                let over = h.flows.len().saturating_sub(40);
                h.flows.drain(..over);
            }
        }
        if has(&[Extra::Dark, Extra::Dnd, Extra::Quick]) && every(2) {
            h.dark = dword(HKEY_CURRENT_USER, THEME, w!("AppsUseLightTheme")) == Some(0);
            h.quiet = dword(HKEY_CURRENT_USER, PUSH, w!("ToastEnabled")) == Some(0);
        }
        if has(&[Extra::Bright, Extra::Quick]) && every(2) {
            h.bright = Some(brightness());
        }
        if has(&[Extra::Mic, Extra::Quick]) && every(2) {
            h.mic = Some(mic_now());
        }
        if has(&[Extra::Mode]) && every(4) {
            h.mode = Some(r.mode());
        }
        if has(&[Extra::Bin]) && every(5) {
            let mut b = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
            if unsafe { SHQueryRecycleBinW(None, &mut b) }.is_ok() {
                h.bin = Some((b.i64NumItems as u64, b.i64Size as u64));
            }
        }
        if has(&[Extra::Disk]) && every(20) {
            h.disks = disks();
        }
        if has(&[Extra::Language]) {
            h.tongue = tongue();
        }
        n = n.wrapping_add(1);
        due = Instant::now() + if away { TICK * 5 } else { TICK };
        if h != old {
            if let Ok(mut s) = STATE.lock() {
                let s = s.get_or_insert_default();
                // (what was pressed while this was read is newer)
                if *s == old {
                    *s = h;
                } else {
                    (n, due) = (0, Instant::now() + TICK / 3);
                }
            }
            news();
        }
    }
}
fn log(r: Result<()>) {
    if let Err(e) = r {
        eprintln!("hub: {e}");
    }
}
fn pretend() -> Hub {
    let net = |name: &str, signal, known, on, safety| Net { name: name.into(), signal, known, on, safety, profile: String::new() };
    let gadget = |name: &str, kind, on, charge, at| Gadget { name: name.into(), kind, on, charge, at };
    let p = Safety::Password("WPA2PSK");
    Hub {
        wifi: Some(Some(Wifi { on: true, name: Some("Home".into()), signal: 86, speed: 866 })),
        nets: Some(vec![net("Home", 86, true, true, p), net("Office", 64, true, false, p), net("Neighbour 5G", 41, false, false, p), net("Café", 30, false, false, Safety::Open), net("Campus", 22, false, false, Safety::Else)]),
        blue: Some(Some(true)),
        gadgets: vec![gadget("Earbuds", Thing::Ears, true, Some(80), Some(1)), gadget("Desk mouse", Thing::Mouse, true, Some(45), None), gadget("Speaker", Thing::Speaker, false, None, Some(2)), gadget("Phone", Thing::Phone, false, None, None)],
        flow: Some((2_400_000, 180_000)),
        flows: (0..40).map(|i| ((1.2e6 * (1.0 + (i as f64 * 0.4).sin())) as u64 + 90_000, 60_000 + i * 3000)).collect(),
        bright: Some(Some(70)), mic: Some(Some((62, false, "Microphone (Test)".into()))), mode: Some(Some(Mode { asus: true, on: 1 })), bin: Some((12, 48 << 20)),
        disks: vec![Disk { letter: 'C', free: 143 << 30, all: 476 << 30 }, Disk { letter: 'D', free: 610 << 30, all: 931 << 30 }],
        tongue: Some(("ENG".into(), "US".into(), "English (United States)".into())), dark: true,
        ..Default::default()
    }
}

fn perform(what: &Do) -> std::result::Result<(), String> {
    let e = |e: Error| e.to_string();
    let switch = |kind: RadioKind, on: bool| -> Result<()> {
        Radio::RequestAccessAsync()?.join()?;
        let r = radio(kind).ok_or(Error::from(E_FAIL))?;
        r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join().map(|_| ())
    };
    match what {
        Do::Wifi(on) => switch(RadioKind::WiFi, *on).map_err(e),
        Do::Blue(on) => switch(RadioKind::Bluetooth, *on).map_err(e),
        Do::Join(name, word) => join(name, word),
        Do::Part => { with_wifi(|h, g| unsafe { WlanDisconnect(h, g, None) }); Ok(()) }
        Do::Link(at, on) => link(*at, *on).map_err(e),
        Do::Dark(on) => {
            let v = !*on as u32;
            put(THEME, w!("AppsUseLightTheme"), v).and_then(|_| put(THEME, w!("SystemUsesLightTheme"), v)).map_err(e)?;
            let what = w!("ImmersiveColorSet");
            unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.0 as isize), SMTO_ABORTIFHUNG, 200, None); }
            Ok(())
        }
        Do::Quiet(on) => put(PUSH, w!("ToastEnabled"), !*on as u32).map_err(e),
        Do::Hush(on) => mic_set(None, Some(*on)).map_err(e),
        Do::Mode(v) => set_mode(*v),
        // (Windows asks first, as it always does)
        Do::Empty => unsafe { SHEmptyRecycleBinW(None, None, 0) }.map_err(e),
        Do::Awake(_) | Do::Bright(_) | Do::Mic(_) => Ok(()),
    }
}

// ---- the registry ----
const THEME: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const PUSH: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications");
fn dword(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(root, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }.ok().ok().map(|_| v)
}
fn put(key: PCWSTR, name: PCWSTR, v: u32) -> Result<()> {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_DWORD.0, Some(&v as *const _ as _), 4) }.ok()
}

// ---- Wi-Fi ----
/// Does this with the first Wi-Fi adapter; nothing when there is none.
fn with_wifi<T>(f: impl FnOnce(HANDLE, &GUID) -> T) -> Option<T> {
    unsafe {
        let (mut v, mut h, mut l) = (0, HANDLE::default(), std::ptr::null_mut::<WLAN_INTERFACE_INFO_LIST>());
        if WlanOpenHandle(2, None, &mut v, &mut h) != 0 {
            return None;
        }
        let mut out = None;
        if WlanEnumInterfaces(h, None, &mut l) == 0 {
            if (*l).dwNumberOfItems > 0 {
                let g = (*l).InterfaceInfo[0].InterfaceGuid;
                out = Some(f(h, &g));
            }
            WlanFreeMemory(l as _);
        }
        WlanCloseHandle(h, None);
        out
    }
}
fn name_of(s: &DOT11_SSID) -> String {
    String::from_utf8_lossy(&s.ucSSID[..(s.uSSIDLength as usize).min(32)]).into_owned()
}
fn radio(kind: RadioKind) -> Option<Radio> {
    Radio::GetRadiosAsync().ok()?.join().ok()?.into_iter().find(|r| r.Kind() == Ok(kind))
}
fn wifi() -> Option<Wifi> {
    let on = radio(RadioKind::WiFi).and_then(|r| r.State().ok()).map(|s| s == RadioState::On);
    with_wifi(|h, g| unsafe {
        let (mut n, mut p) = (0, std::ptr::null_mut());
        let mut w = Wifi { on: on.unwrap_or(true), name: None, signal: 0, speed: 0 };
        if WlanQueryInterface(h, g, wlan_intf_opcode_current_connection, None, &mut n, &mut p, None) == 0 {
            let c = &*(p as *const WLAN_CONNECTION_ATTRIBUTES);
            if c.isState == wlan_interface_state_connected {
                let a = &c.wlanAssociationAttributes;
                w = Wifi { on: true, name: Some(name_of(&a.dot11Ssid)), signal: a.wlanSignalQuality.min(100) as u8, speed: a.ulRxRate / 1000 };
            }
            WlanFreeMemory(p);
        }
        w
    })
}
/// The networks around, strongest first.
fn nets() -> Vec<Net> {
    let mut l = with_wifi(|h, g| unsafe {
        let (mut p, mut out) = (std::ptr::null_mut::<WLAN_AVAILABLE_NETWORK_LIST>(), Vec::<Net>::new());
        if WlanGetAvailableNetworkList(h, g, 0, None, &mut p) != 0 {
            return out;
        }
        let list = std::slice::from_raw_parts(std::ptr::addr_of!((*p).Network) as *const WLAN_AVAILABLE_NETWORK, (*p).dwNumberOfItems as usize);
        for n in list {
            let name = name_of(&n.dot11Ssid);
            if name.is_empty() {
                continue; // (a hidden one)
            }
            let i = out.iter().position(|o| o.name == name).unwrap_or_else(|| {
                out.push(Net { name, signal: 0, known: false, on: false, safety: safety(n.bSecurityEnabled.as_bool(), n.dot11DefaultAuthAlgorithm.0), profile: String::new() });
                out.len() - 1
            });
            let (o, profile) = (&mut out[i], String::from_utf16_lossy(&n.strProfileName).split('\0').next().unwrap_or_default().to_string());
            o.signal = o.signal.max(n.wlanSignalQuality.min(100) as u8);
            if n.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0 && !profile.is_empty() {
                (o.known, o.profile) = (true, profile);
            }
            o.on |= n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0;
        }
        WlanFreeMemory(p as _);
        out
    }).unwrap_or_default();
    l.sort_by_key(|n| (!n.on, !n.known, std::cmp::Reverse(n.signal)));
    l
}
fn safety(secured: bool, how: i32) -> Safety {
    match how {
        _ if !secured => Safety::Open,
        4 => Safety::Password("WPAPSK"),
        7 => Safety::Password("WPA2PSK"),
        9 => Safety::Password("WPA3SAE"),
        _ => Safety::Else,
    }
}
fn plain(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}
fn profile(name: &str, how: Safety, word: &str) -> String {
    let safe = if let Safety::Password(auth) = how {
        format!("<authEncryption><authentication>{auth}</authentication><encryption>AES</encryption><useOneX>false</useOneX></authEncryption><sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", plain(word))
    } else {
        "<authEncryption><authentication>open</authentication><encryption>none</encryption><useOneX>false</useOneX></authEncryption>".into()
    };
    let hex: String = name.bytes().map(|b| format!("{b:02X}")).collect();
    format!("<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{0}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{0}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security>{safe}</security></MSM></WLANProfile>", plain(name))
}
/// Onto this network: with what Windows remembers of it, or with this password.
fn join(name: &str, word: &str) -> std::result::Result<(), String> {
    let net = nets().into_iter().find(|n| n.name == name).ok_or("It isn't in range any more")?;
    let new = !net.known || !word.is_empty();
    with_wifi(|h, g| unsafe {
        if new {
            match net.safety {
                Safety::Else => return Err("Join this one from Windows' Wi-Fi settings".to_string()),
                Safety::Password(_) if word.is_empty() => return Err("It needs a password".into()),
                _ => {}
            }
            let mut why = 0;
            if WlanSetProfile(h, g, WLAN_PROFILE_USER, &HSTRING::from(profile(name, net.safety, word)), None, true, None, &mut why) != 0 {
                return Err("That can't be its password".into());
            }
        }
        let at = HSTRING::from(if new { name } else { &net.profile });
        let c = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(at.as_ptr()), dot11BssType: dot11_BSS_type_infrastructure, ..Default::default() };
        if WlanConnect(h, g, &c, None) == 0 { Ok(()) } else { Err("Windows couldn't begin to connect".into()) }
    }).unwrap_or(Err("There is no Wi-Fi here".into()))?;
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(500));
        if wifi().is_some_and(|w| w.name.as_deref() == Some(name)) {
            return Ok(());
        }
    }
    // (kept, a mistyped password would count as known and never be asked for again)
    if !net.known {
        with_wifi(|h, g| unsafe { WlanDeleteProfile(h, g, &HSTRING::from(name), None) });
    }
    Err(if new && net.safety != Safety::Open { "Couldn't connect: check the password" } else { "Couldn't connect" }.into())
}

// ---- Bluetooth ----
fn thing(class: Option<(u32, u32)>, name: &str) -> Thing {
    let n = name.to_lowercase();
    let is = |l: &[&str]| l.iter().any(|w| n.contains(w));
    match class {
        Some((4, 5 | 7)) => Thing::Speaker,
        Some((4, 1 | 2 | 6)) => Thing::Ears,
        Some((5, m)) if m & 0x10 != 0 => Thing::Keys,
        Some((5, m)) if m & 0x20 != 0 => Thing::Mouse,
        Some((2, _)) => Thing::Phone,
        Some((1, _)) => Thing::Computer,
        _ if is(&["bud", "pod", "head", "ear", "wh-", "wf-"]) => Thing::Ears,
        _ if is(&["speaker", "soundbar", "boom"]) => Thing::Speaker,
        _ if is(&["mouse", "mx "]) => Thing::Mouse,
        _ if is(&["keyboard", "keys"]) => Thing::Keys,
        _ if is(&["phone", "galaxy", "pixel"]) => Thing::Phone,
        _ => Thing::Other,
    }
}
/// Every paired device: those that are connected first.
fn gadgets() -> Vec<Gadget> {
    let power = charges();
    let ids = |s: Result<HSTRING>| s.and_then(|s| DeviceInformation::FindAllAsyncAqsFilter(&s)?.join()).map(|l| l.into_iter().filter_map(|d| d.Id().ok()).collect::<Vec<_>>()).unwrap_or_default();
    let mut l: Vec<Gadget> = Vec::new();
    let mut add = |name: HSTRING, class, on, at| {
        let name = name.to_string();
        if !name.is_empty() && l.iter().all(|g| g.name != name) {
            let charge = power.iter().find(|p| p.0 == name).map(|p| p.1).filter(|_| on);
            let kind = thing(class, &name);
            l.push(Gadget { kind, on, charge, at: Some(at).filter(|_| class.is_some_and(|c: (u32, u32)| c.0 == 4)), name });
        }
    };
    for id in ids(BluetoothDevice::GetDeviceSelectorFromPairingState(true)) {
        if let Ok(d) = BluetoothDevice::FromIdAsync(&id).and_then(|d| d.join()) {
            let class = d.ClassOfDevice().and_then(|c| c.RawValue()).ok().map(|c| (c >> 8 & 31, c >> 2 & 63));
            add(d.Name().unwrap_or_default(), class, d.ConnectionStatus() == Ok(BluetoothConnectionStatus::Connected), d.BluetoothAddress().unwrap_or(0));
        }
    }
    for id in ids(BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)) {
        if let Ok(d) = BluetoothLEDevice::FromIdAsync(&id).and_then(|d| d.join()) {
            add(d.Name().unwrap_or_default(), None, d.ConnectionStatus() == Ok(BluetoothConnectionStatus::Connected), 0);
        }
    }
    l.sort_by_key(|g| !g.on);
    l
}
/// How full the batteries of Bluetooth devices are, by name.
fn charges() -> Vec<(String, u8)> {
    let class = GUID::from_u128(0xe0cbf06c_cd8b_4647_bb8a_263b43f0f974);
    let charge = DEVPROPKEY { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };
    let name = DEVPROPKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    unsafe {
        let Ok(set) = SetupDiGetClassDevsW(Some(&class), None, None, DIGCF_PRESENT) else { return vec![] };
        let l = (0..256).map_while(|i| {
            let mut d = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            SetupDiEnumDeviceInfo(set, i, &mut d).ok().map(|_| d)
        }).filter_map(|d| {
            let read = |key: &DEVPROPKEY| {
                let (mut b, mut n, mut t) = (vec![0u8; 512], 0, Default::default());
                SetupDiGetDevicePropertyW(set, &d, key, &mut t, Some(&mut b), Some(&mut n), 0).ok()?;
                b.truncate(n as usize);
                Some(b)
            };
            let v = *read(&charge)?.first()?;
            let n: Vec<u16> = read(&name)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            Some((String::from_utf16_lossy(&n).trim_end_matches('\0').to_string(), v.min(100)))
        }).collect();
        let _ = SetupDiDestroyDeviceInfoList(set);
        l
    }
}
/// Connects headphones or a speaker, or lets them go: its sound services are switched off, and on again.
fn link(at: u64, on: bool) -> Result<()> {
    unsafe {
        let mut radio = HANDLE::default();
        let find = BluetoothFindFirstRadio(&BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 }, &mut radio)?;
        let _ = BluetoothFindRadioClose(find);
        let mut d = BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
        d.Address.Anonymous.ullLong = at;
        BluetoothGetDeviceInfo(Some(radio), &mut d);
        let mut ok = false;
        for s in [0x110Bu128, 0x110E, 0x110C, 0x111E, 0x1108] {
            let s = GUID::from_u128(s << 96 | 0x0000_1000_8000_00805F9B34FB);
            let off = BluetoothSetServiceState(Some(radio), &d, &s, BLUETOOTH_SERVICE_DISABLE) == 0;
            ok |= if on { BluetoothSetServiceState(Some(radio), &d, &s, BLUETOOTH_SERVICE_ENABLE) == 0 } else { off };
        }
        let _ = CloseHandle(radio);
        if ok { Ok(()) } else { Err(Error::new(E_FAIL, "the device didn't answer")) }
    }
}

// ---- the screen and the microphone ----
/// DISPLAY_BRIGHTNESS: for mains (1), battery (2) or both, and how bright on each.
fn brightness() -> Option<u8> {
    let v: [u8; 3] = Device::open(w!("\\\\.\\LCD"))?.ask(0x230498, &0u8)?;
    Some(if v[0] == 2 { v[2] } else { v[1] }.min(100))
}
fn brighten(v: u8) {
    let v = v.clamp(1, 100);
    if Device::open(w!("\\\\.\\LCD")).and_then(|d| d.ask::<_, [u8; 0]>(0x23049C, &[3u8, v, v])).is_none() {
        eprintln!("hub: this screen's brightness can't be changed from here");
    }
}
fn mic() -> Result<(IMMDevice, IAudioEndpointVolume)> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let d = all.GetDefaultAudioEndpoint(eCapture, eCommunications)?;
        let v = d.Activate(CLSCTX_ALL, None)?;
        Ok((d, v))
    }
}
fn mic_now() -> Option<(u8, bool, String)> {
    let (d, v) = mic().ok()?;
    unsafe { Some(((v.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as u8, v.GetMute().ok()?.as_bool(), sense::name_of(&d).unwrap_or_default())) }
}
fn mic_set(level: Option<u8>, mute: Option<bool>) -> Result<()> {
    let v = mic()?.1;
    unsafe {
        if let Some(l) = level {
            v.SetMasterVolumeLevelScalar(l.min(100) as f32 / 100.0, std::ptr::null())?;
        }
        mute.map_or(Ok(()), |m| v.SetMute(m, std::ptr::null()))
    }
}

// ---- how fast the PC works ----
const PERF: u32 = 0x00120075;
const OVERLAYS: [GUID; 3] = [GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a), GUID::from_u128(0), GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238)];
/// Something of Windows' power library that its headers don't name.
unsafe fn powrprof(name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    GetProcAddress(LoadLibraryW(w!("powrprof.dll")).ok()?, name)
}
fn set_mode(v: u8) -> std::result::Result<(), String> {
    if sense::asus(PERF).is_some_and(|s| s & 0x10000 != 0) {
        let to = [2u32, 0, 1][v as usize % 3];
        return if sense::tell_keys("mode", &to.to_le_bytes(), &[PERF]) { Ok(()) } else { Err("the laptop didn't take the mode".into()) };
    }
    unsafe {
        let f = powrprof(s!("PowerSetActiveOverlayScheme")).ok_or("Windows has no power modes")?;
        let f: unsafe extern "system" fn(GUID) -> u32 = std::mem::transmute(f);
        if f(OVERLAYS[v as usize % 3]) == 0 { Ok(()) } else { Err("Windows didn't take the power mode".into()) }
    }
}

/// What has to be remembered between two looks.
#[derive(Default)]
struct Reader {
    /// The network card, its bytes, and when.
    bytes: Option<(u32, u64, u64, Instant)>,
    /// The mode set here, and what was read when that was done: until something else is read, it is the newest.
    set: Option<(u8, Option<u8>)>,
    seen: Option<u8>,
    /// How long Armoury Crate's log was, and the modes in it for mains and battery.
    log: (u64, [Option<u8>; 2]),
}
impl Reader {
    fn flow(&mut self) -> Option<(u64, u64)> {
        unsafe {
            let (mut i, mut row) = (0, MIB_IF_ROW2::default());
            // (the card that leads to the internet: 8.8.8.8, nothing is sent there)
            GetBestInterface(0x08080808, &mut i);
            row.InterfaceIndex = i;
            if i == 0 || GetIfEntry2(&mut row).is_err() {
                self.bytes = None;
                return Some((0, 0));
            }
            let old = self.bytes.replace((i, row.InOctets, row.OutOctets, Instant::now()))?;
            let t = old.3.elapsed().as_secs_f64();
            (old.0 == i && t > 0.2).then(|| ((row.InOctets.saturating_sub(old.1) as f64 / t) as u64, (row.OutOctets.saturating_sub(old.2) as f64 / t) as u64))
        }
    }
    fn mode(&mut self) -> Option<Mode> {
        let asus = sense::asus(PERF).is_some_and(|s| s & 0x10000 != 0);
        let seen = if asus { self.armoury() } else {
            unsafe {
                let f: unsafe extern "system" fn(*mut GUID) -> u32 = std::mem::transmute(powrprof(s!("PowerGetEffectiveOverlayScheme"))?);
                let mut g = GUID::default();
                (f(&mut g) == 0).then_some(())?;
                Some(OVERLAYS.iter().position(|o| *o == g).unwrap_or(1) as u8)
            }
        };
        if self.set.is_some_and(|s| s.1 != seen) {
            self.set = None;
        }
        self.seen = seen;
        Some(Mode { asus, on: self.set.map(|s| s.0).or(seen).unwrap_or(9) })
    }
    /// The firmware can't be asked: Armoury Crate writes down what it set.
    fn armoury(&mut self) -> Option<u8> {
        let mut s = SYSTEM_POWER_STATUS::default();
        unsafe { let _ = GetSystemPowerStatus(&mut s); }
        let dc = (s.ACLineStatus == 0) as usize;
        let key = w!("SOFTWARE\\ASUS\\Armoury Crate Service\\ThrottlePlugin\\ROG ATKStatus");
        let old = dword(HKEY_LOCAL_MACHINE, key, if dc == 1 { w!("ThrottleModeOnDC") } else { w!("ThrottleModeOnAC") });
        let files = std::fs::read_dir("C:\\ProgramData\\ASUS\\ARMOURY CRATE Diagnosis\\AppLog").into_iter().flatten().flatten();
        let newest = files.filter(|f| f.file_name().to_string_lossy().starts_with("ArmouryCrate.Service_")).max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok());
        if let Some(f) = newest.and_then(|f| std::fs::File::open(f.path()).ok()) {
            let len = f.metadata().map_or(0, |m| m.len());
            if len != self.log.0 {
                let from = if len > self.log.0 { self.log.0.max(len.saturating_sub(1 << 20)) } else { len.saturating_sub(1 << 20) };
                let mut b = vec![0; (len - from) as usize];
                if let Ok(n) = f.seek_read(&mut b, from) {
                    for l in String::from_utf8_lossy(&b[..n]).lines() {
                        if let Some((dc, m)) = logged(l) {
                            self.log.1[dc as usize] = Some(m);
                        }
                    }
                    self.log.0 = len;
                }
            }
        }
        // (0 Windows, 1 Silent, 2 Performance, 3 Turbo, 4 Manual)
        self.log.1[dc].or(old.map(|v| v as u8)).map(|v| if (1..=3).contains(&v) { v - 1 } else { 9 })
    }
}
/// A line of Armoury Crate's log that names a mode: on battery or not, and which.
fn logged(l: &str) -> Option<(bool, u8)> {
    if let Some((_, r)) = l.split_once("UpdateMode, ") {
        return Some((r.starts_with("DC"), r.split_once(" to ")?.1.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?));
    }
    let r = l.split_once("SetThermalPolicy(ThermalPolicy[")?.1;
    let (a, b) = r.split_once("][")?;
    Some((a == "1", b.split(']').next()?.parse().ok()?))
}

// ---- drives and the language ----
fn disks() -> Vec<Disk> {
    let there = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| there >> i & 1 == 1).filter_map(|i| unsafe {
        let letter = (b'A' + i) as char;
        let root = HSTRING::from(format!("{letter}:\\"));
        // (fixed ones: asking an empty card reader can take seconds)
        let (mut free, mut all) = (0, 0);
        (GetDriveTypeW(&root) == 3).then_some(())?;
        GetDiskFreeSpaceExW(&root, None, Some(&mut all), Some(&mut free)).ok()?;
        (all > 0).then_some(Disk { letter, free, all })
    }).collect()
}
/// What is typed in the window in front.
fn tongue() -> Option<(String, String, String)> {
    unsafe {
        let k = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)).0 as usize as u32 & 0xffff;
        let mut name = [0u16; 85];
        (LCIDToLocaleName(k, Some(&mut name), 0) > 0).then_some(())?;
        let info = |what: u32| {
            let mut b = [0u16; 128];
            let n = GetLocaleInfoEx(PCWSTR(name.as_ptr()), what, Some(&mut b));
            String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)])
        };
        Some((info(LOCALE_SISO639LANGNAME2).to_uppercase(), info(LOCALE_SISO3166CTRYNAME), info(LOCALE_SLOCALIZEDDISPLAYNAME)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_armoury_crate_wrote() {
        assert_eq!(logged("2026-10-11 09:12:13.123;x;UpdateMode, DCMode from 1 to 2"), Some((true, 2)));
        assert_eq!(logged("2026-10-11 09:12:13.123;x;SetThermalPolicy(ThermalPolicy[0][3]: 0)"), Some((false, 3)));
        assert_eq!(logged("2026-10-11 09:12:13.123;something else"), None);
    }
    #[test]
    fn a_network_with_odd_letters() {
        let p = profile("A&B <x>", Safety::Password("WPA2PSK"), "\"pass'&\"");
        assert!(p.contains("<hex>4126423C") == false && p.contains("<hex>412642203C783E</hex>") && p.contains("<name>A&amp;B &lt;x&gt;</name>") && p.contains("<keyMaterial>&quot;pass&apos;&amp;&quot;</keyMaterial>"));
        assert_eq!([safety(false, 7), safety(true, 6), safety(true, 9)], [Safety::Open, Safety::Else, Safety::Password("WPA3SAE")]);
    }
    #[test]
    fn kinds_of_things() {
        assert_eq!([thing(Some((4, 6)), "x"), thing(Some((5, 0x20)), "x"), thing(None, "My Buds"), thing(Some((31, 0)), "x")], [Thing::Ears, Thing::Mouse, Thing::Ears, Thing::Other]);
    }
    /// Really switches the operating mode, and looks what the fans do; puts it back. By hand only.
    #[test]
    #[ignore]
    fn modes_for_real() {
        let was = Reader::default().mode().unwrap().on;
        assert!(was < 3, "a mode of its own is set: it could not be put back");
        struct Back(u8);
        impl Drop for Back { fn drop(&mut self) { println!("put back to {}: {:?}", self.0, set_mode(self.0)); } }
        let _back = Back(was);
        println!("was {was}, chip says {:x?}", sense::asus(PERF));
        // (fast and quiet twice, with nothing to do: only the mode moves the fans then)
        for m in [2, 0, 2, 0] {
            let took = set_mode(m);
            let fan = |id| sense::asus(id).map_or(0, |v| (v & 0xffff) * 100);
            let seen: Vec<_> = (0..4).map(|_| { std::thread::sleep(Duration::from_secs(5)); (fan(0x00110013), fan(0x00110014)) }).collect();
            println!("mode {m}: {took:?}, fans {seen:?} rpm, {:?} C", sense::asus(0x00120094).map(|v| v & 0xffff));
        }
    }
    /// Asks this PC, and prints no names.
    #[test]
    fn readings() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let w = wifi();
        println!("wifi {:?}, {} networks", w.as_ref().map(|w| (w.on, w.name.is_some(), w.signal, w.speed)), nets().len());
        println!("bluetooth {:?}, {:?}", radio(RadioKind::Bluetooth).and_then(|r| r.State().ok()), gadgets().iter().map(|g| (g.kind, g.on, g.charge)).collect::<Vec<_>>());
        println!("brightness {:?}, mic {:?}, mode {:?}, language {:?}", brightness(), mic_now().map(|m| (m.0, m.1)), Reader::default().mode(), tongue().map(|t| t.0));
        let d = disks();
        assert!(!d.is_empty() && d.iter().all(|d| d.free <= d.all && d.full() <= 100), "{d:?}");
        let mut r = Reader::default();
        r.flow();
        std::thread::sleep(Duration::from_millis(400));
        assert!(r.flow().is_some());
    }
}
