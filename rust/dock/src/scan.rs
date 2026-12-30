//! What fills a drive: how large each folder and file at the top of it is (src/main/diskscan.js). Only when it is asked for.
//! No file is opened: Windows tells the size with the name. Links aren't followed, and what is only in the cloud takes no room.
use crate::{sense, win};
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Clone, Default)]
pub struct Scan {
    pub drive: char,
    /// The largest first.
    pub items: Vec<(String, bool, u64)>,
    /// Everything that was counted.
    pub sum: u64,
    /// How many of the folders at its top are done, and which one it is at.
    pub done: usize,
    pub all: usize,
    pub at: String,
    pub ready: Option<Instant>,
    turn: u32,
}
static STATE: Mutex<Option<Scan>> = Mutex::new(None);

/// Where a drive begins. (A test looks through its made-up files.)
pub fn root(drive: char) -> PathBuf {
    match std::env::var_os("NIMBUS_FILES").filter(|f| !f.is_empty()) { Some(f) => f.into(), None => format!("{drive}:\\").into() }
}
/// What is known of this drive.
pub fn of(drive: char) -> Option<Scan> {
    STATE.lock().ok()?.as_ref().filter(|s| s.drive == drive).cloned()
}
/// For five minutes, then it is looked at again.
pub fn fresh(drive: char) -> bool {
    of(drive).is_some_and(|s| s.ready.is_none_or(|t| t.elapsed() < Duration::from_secs(300)))
}
/// The panel is gone: nobody waits for it any more.
pub fn stop() {
    if let Ok(mut s) = STATE.lock() {
        if s.as_ref().is_some_and(|s| s.ready.is_none()) {
            *s = None;
        }
    }
}
pub fn start(drive: char, dock: HWND) {
    let Ok(mut s) = STATE.lock() else { return };
    let turn = s.as_ref().map_or(0, |s| s.turn) + 1 + win::now_ms() as u32;
    *s = Some(Scan { drive, turn, ..Default::default() });
    let dock = dock.0 as isize;
    std::thread::spawn(move || {
        // (the disk and the processor are for everything else first)
        unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN); }
        let mut told = Instant::now();
        // tells how far it is; false: it is not wanted any more
        let mut tell = |now: &Scan, all: bool| {
            if !all && told.elapsed() < Duration::from_millis(300) {
                return true;
            }
            told = Instant::now();
            let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
            if s.as_ref().is_none_or(|s| s.turn != turn) {
                return false;
            }
            let mut now = now.clone();
            now.sum = now.items.iter().map(|i| i.2).sum();
            now.items.sort_by_key(|i| std::cmp::Reverse(i.2));
            now.items.truncate(40);
            *s = Some(now);
            unsafe { let _ = PostMessageW(Some(win::hwnd(dock)), sense::WM_SENSE, WPARAM(0), LPARAM(0)); }
            true
        };
        let mut now = Scan { drive, turn, ..Default::default() };
        let mut tops = vec![];
        look(root(drive), &mut |name, path, size| match path {
            Some(p) => tops.push((name, p)),
            None => now.items.push((name, false, size)),
        });
        now.all = tops.len();
        for (name, path) in tops {
            now.at = name.clone();
            now.items.push((name, true, 0));
            let (i, mut left) = (now.items.len() - 1, vec![path]);
            while let Some(p) = left.pop() {
                let mut sum = 0;
                look(p, &mut |_, path, size| match path { Some(p) => left.push(p), None => sum += size });
                now.items[i].2 += sum;
                if !tell(&now, false) {
                    return;
                }
            }
            now.done += 1;
        }
        now.ready = Some(Instant::now());
        tell(&now, true);
    });
}
/// Everything in a folder: its name, where it is when it is one too, and the room it takes.
fn look(dir: PathBuf, with: &mut dyn FnMut(String, Option<PathBuf>, u64)) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        let a = m.file_attributes();
        // a link; only in the cloud
        let (dir, link, cloud) = (a & 0x10 != 0, a & 0x400 != 0, a & (0x1000 | 0x40_0000) != 0);
        if !(dir && link) {
            with(e.file_name().to_string_lossy().into_owned(), dir.then(|| e.path()), if cloud { 0 } else { m.file_size() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// How long a whole drive takes. Reads names and sizes only.
    #[test]
    #[ignore]
    fn a_real_drive() {
        let t = Instant::now();
        unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN); }
        let (mut left, mut all, mut files) = (vec![PathBuf::from("C:\\")], 0, 0);
        while let Some(p) = left.pop() {
            look(p, &mut |_, p, n| { files += 1; all += n; left.extend(p); });
        }
        eprintln!("{files} things, {} GB, {:?}", all >> 30, t.elapsed());
    }
    #[test]
    fn everything_is_counted_once() {
        let d = std::env::temp_dir().join("landing-scan-test");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a\\b\\c")).unwrap();
        for (f, n) in [("a\\1", 10), ("a\\b\\2", 20), ("a\\b\\c\\3", 30), ("top", 5)] {
            std::fs::write(d.join(f), vec![0; n]).unwrap();
        }
        let (mut left, mut all, mut names) = (vec![d.clone()], 0, 0);
        while let Some(p) = left.pop() {
            look(p, &mut |_, p, n| { names += 1; all += n; left.extend(p); });
        }
        assert_eq!((all, names), (65, 7));
        std::fs::remove_dir_all(d).unwrap();
    }
}
