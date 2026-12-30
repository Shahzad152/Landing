//! What this PC is doing: processor, memory, graphics, battery and sound. Read on a thread of its own, once for all
//! widgets, slower while the dock is out of the way; the dock gets a message when something is new.
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation, SystemProcessorPerformanceInformation};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Something was read; the dock looks.
pub const WM_SENSE: u32 = WM_APP + 4;
const TICK: Duration = Duration::from_millis(1500);
/// How many readings the charts show.
const KEEP: usize = 60;
pub const CPU: usize = 0;
pub const RAM: usize = 1;
pub const GPU: usize = 2;

#[derive(Clone, PartialEq, Debug)]
pub struct Sound {
    pub level: f32,
    pub muted: bool,
    pub device: String,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub on: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Proc {
    /// Its program, without ".exe".
    pub name: String,
    /// Of the whole processor, 0 to 100.
    pub cpu: f32,
    pub mem: u64,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Battery {
    pub percent: u8,
    /// On the charger; and really charging, which battery care can stop.
    pub plugged: bool,
    pub charging: bool,
    /// Seconds, 0 when Windows doesn't know.
    pub left: u32,
}
/// In mW and mWh. `rate` is negative while it is used.
#[derive(Clone, PartialEq, Debug)]
pub struct Cells {
    pub rate: i32,
    pub now: u32,
    pub full: u32,
    pub new: u32,
    pub cycles: u32,
}
/// The keyboard's light: how bright, 0 to 3, and whether it has colours.
#[derive(Clone, PartialEq, Debug)]
pub struct Keys {
    pub level: u8,
    pub rgb: bool,
}
#[derive(Clone, PartialEq, Default)]
pub struct Now {
    /// Percent of processor, memory and graphics: the last one is now.
    pub log: [Vec<f32>; 3],
    /// Used and all of it, in bytes.
    pub mem: (u64, u64),
    pub heat: Option<u32>,
    pub procs: Vec<Proc>,
    /// How busy each part of the processor is, sixteen at most, in steps of 20.
    pub cores: Vec<u8>,
    /// How full the battery was, every five minutes of the last hours.
    pub charge: Vec<u8>,
    /// Asked and not there: `Some(None)`.
    pub battery: Option<Option<Battery>>,
    pub cells: Option<Cells>,
    /// `Some(None)`: there is nothing to play on.
    pub sound: Option<Option<Sound>>,
    pub outputs: Option<Vec<Output>>,
    pub keys: Option<Option<Keys>>,
    /// (recents.rs and sky.rs ask for these)
    pub recents: crate::recents::Recent,
    pub media: crate::media::Playing,
    pub weather: crate::sky::Weather,
    pub hub: crate::hub::Hub,
}
impl Now {
    pub fn last(&self, part: usize) -> Option<f32> {
        self.log[part].last().copied()
    }
}

/// Which panel is open: it needs more than the tiles do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum More {
    Nothing,
    System,
    Battery,
    Sound,
    Keys,
}
pub enum Ask {
    /// The widgets on the dock: system, battery, sound, keyboard light; and whether apps, cores and how hot it is are shown there too.
    Use([bool; 7]),
    Show(More),
    Away(bool),
    Level(f32),
    Mute(bool),
    Output(String),
    /// The keyboard's light, and its colour as it wants to be told.
    Light(u8),
    Color([u8; 6]),
}
struct Sense {
    now: Arc<Mutex<Now>>,
    ask: Sender<Ask>,
}
static SENSE: OnceLock<Sense> = OnceLock::new();
pub fn start(h: HWND) {
    let (ask, asks) = channel();
    let now = Arc::new(Mutex::new(Now::default()));
    let (out, h) = (now.clone(), h.0 as isize);
    if SENSE.set(Sense { now, ask }).is_ok() {
        std::thread::spawn(move || run(h, asks, out));
    }
}
pub fn ask(what: Ask) {
    if let Some(s) = SENSE.get() {
        let _ = s.ask.send(what);
    }
}
pub fn now() -> Now {
    SENSE.get().and_then(|s| s.now.lock().ok().map(|n| Now { weather: crate::sky::now(), hub: crate::hub::now(), recents: crate::recents::now(), media: crate::media::now(), ..n.clone() })).unwrap_or_default()
}

fn run(h: isize, asks: Receiver<Ask>, out: Arc<Mutex<Now>>) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let mut r = Reader::default();
    let (mut now, mut using, mut more, mut away) = (Now::default(), [false; 7], More::Nothing, false);
    let (mut n, mut due) = (0u32, Instant::now() + TICK);
    loop {
        let first = match asks.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(a) => Some(a),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let (mut tick, mut level, mut mute, mut heard) = (first.is_none(), None, None, false);
        let (mut light, mut color) = (None, None);
        for a in first.into_iter().chain(asks.try_iter()) {
            match a {
                Ask::Use(u) => {
                    if u != using {
                        (tick, n) = (true, 0);
                    }
                    using = u;
                }
                Ask::Show(m) => {
                    (tick, n) = (tick || m != More::Nothing, 0);
                    more = m;
                    if m != More::System && !using[4] {
                        r.procs = None; // (the next look begins afresh)
                        now.procs.clear();
                    }
                }
                Ask::Away(a) => { tick |= away && !a; away = a; }
                Ask::Level(v) => level = Some(v),
                Ask::Mute(m) => mute = Some(m),
                Ask::Light(l) => light = Some(l),
                Ask::Color(c) => color = Some(c),
                Ask::Output(id) => { heard = true; log("output", r.output(&id)); }
            }
        }
        if level.is_some() || mute.is_some() {
            heard = true;
            log("sound", r.set(level, mute));
        }
        if heard {
            now.sound = Some(r.sound());
            if more == More::Sound {
                now.outputs = Some(r.outputs());
            }
        }
        if let Some(c) = color {
            tell_keys("colour", &c, &[0x00100056, 0x0010005a]);
        }
        if let Some(l) = light.filter(|l| tell_keys("light", &(0x80 | *l as u32).to_le_bytes(), &[KEYS])) {
            r.light = Some(l);
            if let Some(Some(k)) = &mut now.keys {
                k.level = l;
            }
        }
        if tick {
            if using[0] || more == More::System {
                r.system(&mut now, n, more == More::System, using[4], using[6]);
                if using[5] {
                    r.cores(&mut now);
                }
            }
            if using[1] || more == More::Battery {
                now.battery = Some(battery());
                // shortcut: it begins when the dock does, when someone wants to see further back
                if let Some(Some(b)) = now.battery.as_ref().filter(|_| r.charged.is_none_or(|t| t.elapsed() > Duration::from_secs(300))) {
                    r.charged = Some(Instant::now());
                    now.charge.push(b.percent);
                    let over = now.charge.len().saturating_sub(72);
                    now.charge.drain(..over);
                }
                if more == More::Battery && n % 4 == 0 {
                    now.cells = cells();
                }
            }
            if using[2] || more == More::Sound {
                now.sound = Some(r.sound());
                if more == More::Sound && n % 2 == 0 {
                    now.outputs = Some(r.outputs());
                }
            }
            // (Fn and F2 change it too)
            if (using[3] && n % 3 == 0) || more == More::Keys {
                now.keys = Some(keys(r.light));
            }
            // (how busy apps are is a difference: the second look comes soon)
            let soon = more == More::System && n == 0;
            due = Instant::now() + if soon { TICK / 3 } else if away { TICK * 5 } else { TICK };
            n = n.wrapping_add(1);
        }
        if let Ok(mut o) = out.lock() {
            if *o != now {
                *o = now.clone();
                unsafe { let _ = PostMessageW(Some(crate::win::hwnd(h)), WM_SENSE, WPARAM(0), LPARAM(0)); }
            }
        }
    }
}
fn log(what: &str, r: Result<()>) {
    if let Err(e) = r {
        eprintln!("{what}: {e}");
    }
}

/// What has to be remembered between two looks.
/// Every process there is: its number, its name without ".exe", its time and its memory.
#[allow(clippy::type_complexity)]
pub fn processes() -> Option<Vec<(u32, String, u64, u64)>> {
    let mut buf = vec![0u64; 64 * 1024];
    unsafe {
        loop {
            let mut need = 0;
            let s = NtQuerySystemInformation(SystemProcessInformation, buf.as_mut_ptr() as _, (buf.len() * 8) as u32, &mut need);
            if s.is_ok() {
                break;
            } else if s != STATUS_INFO_LENGTH_MISMATCH {
                return None;
            }
            buf = vec![0; need as usize / 8 + 8 * 1024];
        }
    }
    {
        let mut list = Vec::new();
        // SYSTEM_PROCESS_INFORMATION: Windows' headers leave most of it unnamed, its places have not changed since 2007
        let base = buf.as_ptr() as *const u8;
        let mut from = 0usize;
        loop {
            let p = unsafe { base.add(from) };
            let num = |o: usize| unsafe { (p.add(o) as *const u64).read_unaligned() };
            let (next, pid, time, mem) = (num(0) as u32 as usize, num(80) as u32, num(40) + num(48), num(144));
            let len = num(56) as u16 as usize / 2;
            let name = if len == 0 { String::new() } else { unsafe { String::from_utf16_lossy(std::slice::from_raw_parts(num(64) as *const u16, len)) } };
            let name = name.strip_suffix(".exe").or(name.strip_suffix(".EXE")).unwrap_or(&name).to_string();
            if pid != 0 && !["System", "Memory Compression", "Registry", "Secure System", ""].contains(&name.as_str()) {
                list.push((pid, name, time, mem));
            }
            if next == 0 {
                break;
            }
            from += next;
        }
        Some(list)
    }
}
#[derive(Default)]
struct Reader {
    times: Option<(Instant, u64, u64)>,
    gpu: Option<Counter>,
    zone: Option<Counter>,
    procs: Option<(Instant, HashMap<u32, u64>)>,
    /// Sound in tests: nothing real is changed.
    pretend: (Option<f32>, Option<bool>),
    light: Option<u8>,
    charged: Option<Instant>,
    /// For each core: how long it did nothing, and all its time.
    core: Vec<(i64, i64)>,
}
impl Reader {
    fn cores(&mut self, now: &mut Now) {
        // SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION: idle, kernel (idle too), user, two more times and a count
        let mut b = vec![[0i64; 6]; 256];
        let mut got = 0;
        if unsafe { NtQuerySystemInformation(SystemProcessorPerformanceInformation, b.as_mut_ptr() as _, (b.len() * 48) as u32, &mut got) }.is_err() {
            return;
        }
        let new: Vec<(i64, i64)> = b[..got as usize / 48].iter().map(|c| (c[0], c[1] + c[2])).collect();
        if self.core.len() == new.len() {
            let busy: Vec<f32> = new.iter().zip(&self.core).map(|(n, o)| 1.0 - (n.0 - o.0) as f32 / (n.1 - o.1).max(1) as f32).collect();
            now.cores = busy.chunks(busy.len().div_ceil(16).max(1)).map(|c| ((c.iter().sum::<f32>() / c.len() as f32).clamp(0.0, 1.0) * 5.0).round() as u8 * 20).collect();
        }
        self.core = new;
    }
    fn system(&mut self, now: &mut Now, n: u32, open: bool, apps: bool, heat: bool) {
        let mut put = |part: usize, v: f32| {
            now.log[part].push(v.clamp(0.0, 100.0).round());
            let over = now.log[part].len().saturating_sub(KEEP);
            now.log[part].drain(..over);
        };
        if let Some(v) = self.cpu() {
            put(CPU, v);
        }
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
            let used = m.ullTotalPhys - m.ullAvailPhys;
            put(RAM, used as f32 / m.ullTotalPhys as f32 * 100.0);
            now.mem = (used, m.ullTotalPhys);
        }
        if n % 2 == 0 {
            let c = self.gpu.get_or_insert_with(|| Counter::new(w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage")));
            if let Some(v) = c.read() {
                put(GPU, v.iter().sum::<f64>() as f32);
            }
        }
        if (open || heat) && n % 3 == 0 {
            now.heat = asus_heat().or_else(|| {
                let c = self.zone.get_or_insert_with(|| Counter::new(w!("\\Thermal Zone Information(*)\\Temperature")));
                c.read()?.into_iter().map(|k| k - 273.0).filter(|c| (5.0..=115.0).contains(c)).reduce(f64::max).map(|c| c as u32)
            });
        }
        // (every process there is: seldom, only for a name on the dock)
        if (open || apps) && (n < 2 || n % if open { 2 } else { 4 } == 0) {
            if let Some(p) = self.procs() {
                now.procs = p;
            }
        }
    }
    fn cpu(&mut self) -> Option<f32> {
        let (mut idle, mut kernel, mut user) = Default::default();
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
        let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        let (at, idle, all) = (Instant::now(), n(idle), n(kernel) + n(user)); // (idle time counts as the kernel's)
        if self.times.is_some_and(|t| (at - t.0).as_millis() < 400) {
            return None; // (too short a time to say anything)
        }
        let was = self.times.replace((at, idle, all))?;
        (all > was.2).then(|| (1.0 - (idle - was.1) as f32 / (all - was.2) as f32) * 100.0)
    }
    /// Every app with all its processes together, once there is something to compare with.
    fn procs(&mut self) -> Option<Vec<Proc>> {
        let list = processes()?;
        let at = Instant::now();
        let times: HashMap<u32, u64> = list.iter().map(|p| (p.0, p.2)).collect();
        let (was_at, was) = self.procs.replace((at, times))?;
        let all = (at - was_at).as_secs_f64() * 1e7 * std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let mut apps: HashMap<String, Proc> = HashMap::new();
        for (pid, name, time, mem) in list {
            let a = apps.entry(name.to_lowercase()).or_insert(Proc { name, cpu: 0.0, mem: 0 });
            a.cpu += was.get(&pid).map_or(0.0, |w| time.saturating_sub(*w) as f64 / all * 100.0) as f32;
            a.mem += mem;
        }
        let mut l: Vec<_> = apps.into_values().map(|p| Proc { cpu: (p.cpu * 10.0).round() / 10.0, ..p }).collect();
        l.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.mem.cmp(&a.mem)));
        l.truncate(4);
        Some(l)
    }

    fn sound(&self) -> Option<Sound> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let d = all.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
            let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None).ok()?;
            Some(Sound {
                level: self.pretend.0.unwrap_or((v.GetMasterVolumeLevelScalar().ok()? * 100.0).round()),
                muted: self.pretend.1.unwrap_or(v.GetMute().ok()?.as_bool()),
                device: name_of(&d).unwrap_or_default(),
            })
        }
    }
    fn set(&mut self, level: Option<f32>, mute: Option<bool>) -> Result<()> {
        if crate::test("nofocus").is_some() {
            eprintln!("sound: {level:?} {mute:?}"); // (a test leaves the user's sound alone)
            self.pretend = (level.or(self.pretend.0), mute.or(self.pretend.1));
            return Ok(());
        }
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let v: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
            if let Some(l) = level {
                v.SetMasterVolumeLevelScalar(l.clamp(0.0, 100.0) / 100.0, std::ptr::null())?;
            }
            mute.map_or(Ok(()), |m| v.SetMute(m, std::ptr::null()))
        }
    }
    fn outputs(&self) -> Vec<Output> {
        let list = || -> Result<Vec<Output>> {
            unsafe {
                let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let on = all.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| id_of(&d)).unwrap_or_default();
                let l = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
                (0..l.GetCount()?).map(|i| {
                    let d = l.Item(i)?;
                    let id = id_of(&d)?;
                    Ok(Output { on: id == on, name: name_of(&d)?, id })
                }).collect()
            }
        };
        list().unwrap_or_default()
    }
    /// Plays everything on this device from now on.
    fn output(&self, id: &str) -> Result<()> {
        if crate::test("nofocus").is_some() {
            eprintln!("output: another one"); // (a test leaves the user's sound alone)
            return Ok(());
        }
        unsafe {
            let p: IPolicyConfig = CoCreateInstance(&GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9), None, CLSCTX_ALL)?;
            let id = HSTRING::from(id);
            for role in [eConsole, eMultimedia, eCommunications] {
                p.set_default(PCWSTR(id.as_ptr()), role).ok()?;
            }
            Ok(())
        }
    }
}
unsafe fn taken(s: PWSTR) -> String {
    let out = s.to_string().unwrap_or_default();
    CoTaskMemFree(Some(s.0 as _));
    out
}
unsafe fn id_of(d: &IMMDevice) -> Result<String> {
    Ok(taken(d.GetId()?))
}
pub fn name_of(d: &IMMDevice) -> Result<String> {
    let friendly = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    unsafe { Ok(d.OpenPropertyStore(STGM_READ)?.GetValue(&friendly)?.to_string()) }
}
/// What Windows' own sound settings use to change the default device; it is not in the documentation.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn a(&self) -> HRESULT;
    fn b(&self) -> HRESULT;
    fn c(&self) -> HRESULT;
    fn d(&self) -> HRESULT;
    fn e(&self) -> HRESULT;
    fn f(&self) -> HRESULT;
    fn g(&self) -> HRESULT;
    fn h(&self) -> HRESULT;
    fn i(&self) -> HRESULT;
    fn j(&self) -> HRESULT;
    fn set_default(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

/// One of Windows' performance counters, with everything its `*` stands for.
struct Counter(PDH_HQUERY, PDH_HCOUNTER);
impl Counter {
    fn new(path: PCWSTR) -> Counter {
        let mut c = Counter(Default::default(), Default::default());
        unsafe {
            if PdhOpenQueryW(None, 0, &mut c.0) == 0 {
                PdhAddEnglishCounterW(c.0, path, 0, &mut c.1);
                PdhCollectQueryData(c.0);
            }
        }
        c
    }
    fn read(&self) -> Option<Vec<f64>> {
        unsafe {
            if self.1.is_invalid() || PdhCollectQueryData(self.0) != 0 {
                return None;
            }
            let (mut size, mut n) = (0, 0);
            PdhGetFormattedCounterArrayW(self.1, PDH_FMT_DOUBLE, &mut size, &mut n, None);
            let mut buf = vec![0u64; size as usize / 8 + 1];
            if size == 0 || PdhGetFormattedCounterArrayW(self.1, PDH_FMT_DOUBLE, &mut size, &mut n, Some(buf.as_mut_ptr() as _)) != 0 {
                return None;
            }
            let l = std::slice::from_raw_parts(buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, n as usize);
            Some(l.iter().filter(|i| i.FmtValue.CStatus <= 1).map(|i| i.FmtValue.Anonymous.doubleValue).collect())
        }
    }
}

/// A file or device, closed again when it is let go.
pub struct Device(HANDLE);
impl Device {
    pub fn open(path: PCWSTR) -> Option<Device> {
        unsafe { CreateFileW(path, (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None).ok().map(Device) }
    }
    pub fn ask<I, O: Default>(&self, code: u32, what: &I) -> Option<O> {
        self.send(code, unsafe { std::slice::from_raw_parts(what as *const I as *const u8, size_of::<I>()) })
    }
    fn send<O: Default>(&self, code: u32, what: &[u8]) -> Option<O> {
        let (mut out, mut n) = (O::default(), 0);
        unsafe { DeviceIoControl(self.0, code, Some(what.as_ptr() as _), what.len() as u32, Some(&mut out as *mut O as _), size_of::<O>() as u32, Some(&mut n), None).ok()? };
        Some(out)
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.0); }
    }
}
/// Asks an ASUS laptop's own chip for one of its values: those it has carry a mark.
pub fn asus(what: u32) -> Option<u32> {
    let v: [u32; 4] = Device::open(w!("\\\\.\\ATKACPI"))?.ask(0x0022240C, &[0x53545344u32, 8, what, 0])?;
    Some(v[0])
}
const KEYS: u32 = 0x00050021;
fn keys(pretend: Option<u8>) -> Option<Keys> {
    let level = asus(KEYS).filter(|v| v & 0x10000 != 0)? & 3;
    Some(Keys { level: pretend.filter(|_| crate::test("nofocus").is_some()).unwrap_or(level as u8), rgb: asus(0x00100056).is_some_and(|v| v & 0x10000 != 0) })
}
/// Tells the keyboard, by the first of these numbers it knows; whether it listened.
pub fn tell_keys(what: &str, say: &[u8], to: &[u32]) -> bool {
    if crate::test("nofocus").is_some() {
        eprintln!("keyboard {what}: {say:02x?}"); // (a test leaves the user's keyboard alone)
        return true;
    }
    let done = to.iter().any(|id| {
        let mut b = [0u8; 18];
        let head = [0x53564544u32, 4 + say.len() as u32, *id];
        head.iter().flat_map(|v| v.to_le_bytes()).chain(say.iter().copied()).zip(&mut b).for_each(|(v, b)| *b = v);
        let out: Option<[u32; 4]> = Device::open(w!("\\\\.\\ATKACPI")).and_then(|d| d.send(0x0022240C, &b[..12 + say.len()]));
        out.is_some_and(|v| v[0] == 1)
    });
    if !done {
        eprintln!("keyboard {what}: it didn't listen");
    }
    done
}
/// The processor's own sensor on ASUS laptops, as thermal.js asks for it.
fn asus_heat() -> Option<u32> {
    asus(0x00120094).filter(|v| v & 0x10000 != 0).map(|v| v & 0xffff).filter(|c| (5..=115).contains(c))
}

fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    // (128: there is none; 255: not known)
    (s.BatteryFlag != 128 && s.BatteryFlag != 255).then(|| Battery {
        percent: s.BatteryLifePercent.min(100), plugged: s.ACLineStatus == 1, charging: s.BatteryFlag & 8 != 0, left: if s.BatteryLifeTime == u32::MAX { 0 } else { s.BatteryLifeTime },
    })
}
/// What the battery itself tells: how fast it fills or empties, what it holds and held when new.
pub fn cells() -> Option<Cells> {
    let mut len = 0;
    let mut list = Vec::new();
    unsafe {
        CM_Get_Device_Interface_List_SizeW(&mut len, &GUID_DEVICE_BATTERY, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
        list.resize(len.max(1) as usize, 0u16);
        CM_Get_Device_Interface_ListW(&GUID_DEVICE_BATTERY, None, &mut list, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
    }
    // shortcut: the first battery only, when a laptop with two of them turns up
    list.split(|c| *c == 0).filter(|p| !p.is_empty()).find_map(|p| {
        let d = Device::open(PCWSTR(HSTRING::from_wide(p).as_ptr()))?;
        let tag: u32 = d.ask(IOCTL_BATTERY_QUERY_TAG, &0u32).filter(|t| *t != 0)?;
        let i: BATTERY_INFORMATION = d.ask(IOCTL_BATTERY_QUERY_INFORMATION, &BATTERY_QUERY_INFORMATION { BatteryTag: tag, ..Default::default() })?;
        let s: BATTERY_STATUS = d.ask(IOCTL_BATTERY_QUERY_STATUS, &BATTERY_WAIT_STATUS { BatteryTag: tag, ..Default::default() })?;
        let known = |v: u32| if v == u32::MAX { 0 } else { v };
        // (some report only shares of the whole: those are no mWh)
        (i.Capabilities & 0x4000_0000 == 0).then(|| Cells {
            rate: if s.Rate == i32::MIN { 0 } else { s.Rate }, now: known(s.Capacity), full: known(i.FullChargedCapacity), new: known(i.DesignedCapacity), cycles: i.CycleCount,
        })
    })
}

/// The PC itself: its processor's name, threads and speed in GHz.
pub fn pc() -> &'static (String, usize, f32) {
    static PC: OnceLock<(String, usize, f32)> = OnceLock::new();
    PC.get_or_init(|| {
        let key = w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
        let (mut name, mut n) = ([0u16; 128], 256u32);
        let (mut mhz, mut m) = (0u32, 4u32);
        unsafe {
            let _ = RegGetValueW(HKEY_LOCAL_MACHINE, key, w!("ProcessorNameString"), RRF_RT_REG_SZ, None, Some(name.as_mut_ptr() as _), Some(&mut n));
            let _ = RegGetValueW(HKEY_LOCAL_MACHINE, key, w!("~MHz"), RRF_RT_REG_DWORD, None, Some(&mut mhz as *mut _ as _), Some(&mut m));
        }
        let name = String::from_utf16_lossy(&name).trim_end_matches('\0').to_string();
        (short(&name), std::thread::available_parallelism().map_or(1, |n| n.get()), mhz as f32 / 1000.0)
    })
}
/// "13th Gen Intel(R) Core(TM) i7-13620H CPU @ 2.40GHz" is "Intel Core i7-13620H".
fn short(cpu: &str) -> String {
    let s = cpu.replace("(R)", "").replace("(TM)", "");
    let s = s.split(" CPU").next().unwrap_or_default();
    let mut words: Vec<&str> = s.split_whitespace().collect();
    if words.get(1) == Some(&"Gen") {
        words.drain(..2);
    }
    words.join(" ")
}
/// Seconds since the PC was started.
pub fn up() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(short("13th Gen Intel(R) Core(TM) i7-13620H CPU @ 2.40GHz"), "Intel Core i7-13620H");
        assert_eq!(short("AMD Ryzen 7 5800H with Radeon Graphics         "), "AMD Ryzen 7 5800H with Radeon Graphics");
    }
    /// Asks this PC: every number has to be one that can be.
    #[test]
    fn readings() {
        let (mut r, mut now) = (Reader::default(), Now::default());
        r.system(&mut now, 0, true, false, false);
        std::thread::sleep(Duration::from_millis(500));
        r.system(&mut now, 0, true, false, false);
        assert!(now.last(CPU).is_some_and(|v| (0.0..=100.0).contains(&v)), "{:?}", now.log);
        assert!(now.mem.0 > 1 << 30 && now.mem.0 < now.mem.1 && now.last(RAM).is_some_and(|v| v > 1.0));
        assert!(!now.procs.is_empty() && now.procs.iter().all(|p| !p.name.is_empty() && p.mem > 1 << 20 && p.mem < now.mem.1 && (0.0..=100.0).contains(&p.cpu)), "{:?}", now.procs);
        assert!(now.heat.is_none_or(|h| (5..=115).contains(&h)));
        assert!(pc().1 > 0 && pc().2 > 0.5 && up() > 0);
        if let Some(c) = cells() {
            assert!(c.full > 1000 && c.new > 1000 && c.now <= c.full + 5000, "{c:?}");
        }
    }
}
