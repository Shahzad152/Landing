//! What goes on right now, for the island (src/main/native/helper/Live.cs, core/alerts.js): files that are being downloaded, who
//! uses the camera or the microphone, how fast the battery fills after the charger was plugged in, a drive that is almost
//! full, a program that keeps the processor busy. Read on a thread of its own while the island is on.
use crate::downloads::{Looker, Moving};
use crate::{sense, win};
use std::collections::HashMap;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Live {
    pub files: Vec<Moving>,
    /// Whether it is the camera (else the microphone), and which program.
    pub uses: Vec<(bool, String)>,
    /// What the battery told after the charger changed; the number counts the times.
    pub cells: Option<(u32, Option<sense::Cells>)>,
    /// Drives with hardly any room, and how much that is.
    pub full: Vec<(char, u64)>,
    /// The program that keeps the processor busy, and how much of it (counted, too).
    pub busy: Option<(u32, String, f32)>,
}
static LIVE: Mutex<Option<Arc<Live>>> = Mutex::new(None);
static ASK: Mutex<Option<Sender<bool>>> = Mutex::new(None);
pub fn now() -> Arc<Live> {
    LIVE.lock().ok().and_then(|l| l.clone()).unwrap_or_default()
}
/// It looks until this is let go of.
pub fn watch(on: bool, dock: HWND) {
    let Ok(mut a) = ASK.lock() else { return };
    if !on {
        *a = None;
    } else if a.is_none() {
        let (tx, rx) = channel();
        let dock = dock.0 as isize;
        std::thread::spawn(move || run(rx, dock));
        *a = Some(tx);
    }
}
/// The charger was plugged in or pulled out: how fast it fills is read once that has settled.
pub fn plugged() {
    if let Some(a) = ASK.lock().ok().as_ref().and_then(|a| a.as_ref()) {
        let _ = a.send(true);
    }
}
fn run(asks: std::sync::mpsc::Receiver<bool>, dock: isize) {
    let (mut l, mut look, mut n) = (Live::default(), Looker::default(), 0u32);
    let (mut cells, mut busy, mut times): (Option<Instant>, Option<Instant>, Option<(u64, u64)>) = (None, None, None);
    let test = crate::test("nofocus").is_some();
    loop {
        match asks.recv_timeout(Duration::from_millis(1500)) {
            Ok(_) => cells = Some(Instant::now()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                if let Ok(mut s) = LIVE.lock() { *s = None }
                return;
            }
        }
        if test {
            continue; // (a test makes up what goes on)
        }
        let mut new = l.clone();
        if n % 2 == 0 || !l.files.is_empty() {
            new.files = look.look();
        }
        new.uses = uses();
        if cells.is_some_and(|t| t.elapsed() > Duration::from_millis(2000)) {
            cells = None;
            new.cells = Some((l.cells.as_ref().map_or(1, |c| c.0 + 1), sense::cells()));
        }
        if n % 40 == 0 {
            new.full = full();
        }
        // (above 85 % for two minutes; then quiet for a quarter of an hour)
        let load = load(&mut times).unwrap_or(0.0);
        if load < 85.0 {
            if busy.is_none_or(|b| b <= Instant::now()) { busy = None }
        } else if busy.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(120) {
            busy = Some(Instant::now() + Duration::from_secs(900));
            if let Some((name, part)) = busiest() {
                new.busy = Some((l.busy.as_ref().map_or(1, |b| b.0 + 1), name, part));
            }
        }
        n = n.wrapping_add(1);
        if new != l {
            l = new;
            if let Ok(mut s) = LIVE.lock() {
                *s = Some(Arc::new(l.clone()));
            }
            unsafe { let _ = PostMessageW(Some(win::hwnd(dock)), sense::WM_SENSE, WPARAM(0), LPARAM(0)); }
        }
    }
}
fn load(old: &mut Option<(u64, u64)>) -> Option<f32> {
    let (mut idle, mut kernel, mut user) = Default::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    let new = (n(idle), n(kernel) + n(user));
    let was = old.replace(new)?;
    (new.1 > was.1).then(|| (1.0 - (new.0 - was.0) as f32 / (new.1 - was.1) as f32) * 100.0)
}
/// Which program works most, over a second.
fn busiest() -> Option<(String, f32)> {
    let old: HashMap<u32, u64> = sense::processes()?.into_iter().map(|p| (p.0, p.2)).collect();
    let at = Instant::now();
    std::thread::sleep(Duration::from_secs(1));
    let mut by: HashMap<String, u64> = HashMap::new();
    for (pid, name, time, _) in sense::processes()? {
        *by.entry(name).or_default() += old.get(&pid).map_or(0, |o| time.saturating_sub(*o));
    }
    let all = at.elapsed().as_secs_f64() * 1e7 * std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    by.into_iter().max_by_key(|b| b.1).map(|(n, t)| (crate::panels::app(&n), (t as f64 / all * 100.0) as f32))
}
/// Fixed drives with less than 5 GB or a twentieth of their room.
fn full() -> Vec<(char, u64)> {
    let there = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| there >> i & 1 == 1).filter_map(|i| unsafe {
        let letter = (b'A' + i) as char;
        let root = HSTRING::from(format!("{letter}:\\"));
        (GetDriveTypeW(&root) == 3).then_some(())?;
        let (mut free, mut all) = (0u64, 0u64);
        GetDiskFreeSpaceExW(&root, None, Some(&mut all), Some(&mut free)).ok()?;
        // (a small one, like for recovery, is full by design)
        (all > 32 << 30 && (free < 5 << 30 || free < all / 20)).then_some((letter, free))
    }).collect()
}
/// Windows notes for each program when it begins and ends to use them; no end: it does now.
fn uses() -> Vec<(bool, String)> {
    const STORE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\";
    let mut out = vec![];
    for (camera, what) in [(true, "webcam"), (false, "microphone")] {
        for desktop in [false, true] {
            let path = HSTRING::from(format!("{STORE}{what}{}", if desktop { "\\NonPackaged" } else { "" }));
            unsafe {
                let mut key = HKEY::default();
                if RegOpenKeyExW(HKEY_CURRENT_USER, &path, None, KEY_READ, &mut key) != ERROR_SUCCESS {
                    continue;
                }
                for i in 0.. {
                    let (mut b, mut n) = ([0u16; 512], 512);
                    if RegEnumKeyExW(key, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) != ERROR_SUCCESS {
                        break;
                    }
                    let time = |name: PCWSTR| {
                        let (mut v, mut n) = (0u64, 8u32);
                        (RegGetValueW(key, PCWSTR(b.as_ptr()), name, RRF_RT_REG_QWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) == ERROR_SUCCESS).then_some(v)
                    };
                    if time(w!("LastUsedTimeStart")).is_some_and(|t| t > 0) && time(w!("LastUsedTimeStop")) == Some(0) {
                        let app = who(&String::from_utf16_lossy(&b[..n as usize]), desktop);
                        if !out.contains(&(camera, app.clone())) {
                            out.push((camera, app));
                        }
                    }
                }
                let _ = RegCloseKey(key);
            }
        }
    }
    out
}
/// "C:#Program Files#Zoom#bin#Zoom.exe", or the name of a package.
fn who(key: &str, desktop: bool) -> String {
    if desktop {
        let f = key.rsplit('#').next().unwrap_or(key);
        return crate::panels::app(f.strip_suffix(".exe").unwrap_or(f));
    }
    let n = key.split('_').next().unwrap_or(key);
    n.rsplit('.').next().unwrap_or(n).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_uses_it() {
        assert_eq!([who("C:#Program Files#Zoom#bin#Zoom.exe", true), who("Microsoft.WindowsCamera_8wekyb3d8bbwe", false)], ["Zoom", "WindowsCamera"]);
        println!("in use: {}, almost full: {}, moving: {}", uses().len(), full().len(), Looker::default().look().len());
    }
}
