//! Hides the Windows taskbar while the dock runs and gives it back, by the rules of src/main/taskbar.js; and keeps
//! windows clear of the dock. The marker file is Nimbus's own, so its "Restore Windows taskbar" shortcut works here too.
use crate::edge::Edge;
use crate::win::{config_dir, exe, exe_of_pid, ours};
use std::cell::Cell;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What Windows sends the dock's window about reserved space.
pub const WM_BAR: u32 = WM_APP + 0x51;

#[derive(Clone, Copy)]
struct Hidden {
    /// The taskbar's own setting from before (1 = auto-hide).
    prev: u32,
    screen: RECT,
    /// Shown for a moment on request.
    peek: Option<Instant>,
}
thread_local! {
    static HIDDEN: Cell<Option<Hidden>> = const { Cell::new(None) };
    static RESERVED: Cell<Option<(Edge, RECT)>> = const { Cell::new(None) };
}

fn next(after: Option<HWND>, class: PCWSTR) -> Option<HWND> {
    unsafe { FindWindowExW(None, after, class, None).ok() }
}
/// Explorer's own taskbar (other programs can have a window of this class too).
pub fn explorer() -> Option<HWND> {
    let all = std::iter::successors(next(None, w!("Shell_TrayWnd")), |h| next(Some(*h), w!("Shell_TrayWnd"))).take(8).filter(|h| !ours(*h)).collect::<Vec<_>>();
    all.iter().find(|h| exe(**h).to_lowercase().ends_with("\\explorer.exe")).or(all.first()).copied()
}
fn taskbars() -> Vec<HWND> {
    let more = std::iter::successors(next(None, w!("Shell_SecondaryTrayWnd")), |h| next(Some(*h), w!("Shell_SecondaryTrayWnd"))).take(8);
    explorer().into_iter().chain(more).collect()
}
/// On this screen. (Not by where its middle is: an auto-hide taskbar has slid almost all the way off.)
fn on(h: HWND, s: RECT) -> bool {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() && mi.rcMonitor == s }
}

fn ask(msg: u32, d: &mut APPBARDATA) -> usize {
    d.cbSize = size_of::<APPBARDATA>() as u32;
    unsafe { SHAppBarMessage(msg, d) }
}
fn state() -> u32 {
    ask(ABM_GETSTATE, &mut APPBARDATA { hWnd: explorer().unwrap_or_default(), ..Default::default() }) as u32
}
fn set_state(to: u32) {
    ask(ABM_SETSTATE, &mut APPBARDATA { hWnd: explorer().unwrap_or_default(), lParam: LPARAM(to as isize), ..Default::default() });
}

/// An auto-hide taskbar pops up at the screen's edge, where the dock comes up. With nothing to draw it can't be seen or clicked.
fn blank(h: HWND, yes: bool) {
    unsafe {
        if !yes {
            SetWindowRgn(h, None, true);
            return;
        }
        let empty = CreateRectRgn(0, 0, 0, 0);
        if GetWindowRgn(h, empty) == NULLREGION || SetWindowRgn(h, Some(empty), true) == 0 {
            let _ = DeleteObject(empty.into()); // (Windows keeps it only when it took it)
        }
    }
}

fn marker_file() -> PathBuf {
    config_dir().join("taskbar-state.json")
}
/// The taskbar's setting from before, and the dock that hid it.
fn marker() -> Option<(u32, u32)> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(marker_file()).ok()?).ok()?;
    Some((v["prevState"].as_u64()? as u32, v["pid"].as_u64().unwrap_or(0) as u32))
}
/// Another dock that is running has hidden the taskbar and will bring it back.
fn others(m: Option<(u32, u32)>) -> bool {
    m.is_some_and(|(_, pid)| {
        let exe = exe_of_pid(pid).to_lowercase();
        pid != std::process::id() && (exe.contains("nimbus") || exe.ends_with("\\electron.exe"))
    })
}

pub fn hide(screen: RECT) {
    if let Some(h) = HIDDEN.get() {
        HIDDEN.set(Some(Hidden { screen, ..h }));
        return apply(true);
    }
    let old = marker();
    if others(old) {
        return;
    }
    let prev = old.map_or_else(state, |m| m.0);
    // (without the marker, or without the guard, nothing could bring the taskbar back after a crash: leave it)
    let ready = std::fs::write(marker_file(), format!("{{\"prevState\":{prev},\"pid\":{}}}", std::process::id())).and_then(|_| guard());
    if let Err(e) = ready {
        let _ = std::fs::remove_file(marker_file());
        return eprintln!("taskbar left visible: {e}");
    }
    if prev & ABS_AUTOHIDE == 0 {
        set_state(prev | ABS_AUTOHIDE);
    }
    HIDDEN.set(Some(Hidden { prev, screen, peek: None }));
    apply(true);
}
fn apply(all: bool) {
    let Some(h) = HIDDEN.get() else { return };
    for t in taskbars() {
        unsafe {
            if on(t, h.screen) {
                if IsWindowVisible(t).as_bool() {
                    let _ = ShowWindow(t, SW_HIDE);
                }
                blank(t, true);
            } else if all {
                blank(t, false);
                let _ = ShowWindow(t, SW_SHOWNA);
            }
        }
    }
}
/// Every second: Windows shows it again now and then.
pub fn keep() {
    if let Some(h) = HIDDEN.get() {
        if h.peek.is_some_and(|t| t > Instant::now()) {
            return;
        }
        HIDDEN.set(Some(Hidden { peek: None, ..h }));
        apply(false);
    }
}
/// The taskbar itself for ten seconds.
pub fn peek() {
    if let Some(h) = HIDDEN.get() {
        HIDDEN.set(Some(Hidden { peek: Some(Instant::now() + Duration::from_secs(10)), ..h }));
        show();
        if let Some(t) = explorer() {
            unsafe { let _ = SetForegroundWindow(t); }
        }
    }
}
pub fn hidden() -> bool {
    HIDDEN.get().is_some()
}
/// Explorer was started again: its new taskbar knows nothing of this.
pub fn again() {
    if let Some(h) = HIDDEN.get() {
        set_state(h.prev | ABS_AUTOHIDE);
        apply(true);
    }
}
fn show() {
    for t in taskbars() {
        blank(t, false);
        unsafe { let _ = ShowWindow(t, SW_SHOW); }
    }
}
fn give_back(prev: Option<u32>) {
    if let Some(p) = prev {
        set_state(p);
    }
    show();
    let _ = std::fs::remove_file(marker_file());
}
/// On the way out. (Not when another dock has taken over the hiding since.)
pub fn restore() {
    if let Some(h) = HIDDEN.take() {
        if !others(marker()) {
            give_back(Some(h.prev));
        }
    }
}
/// `--restore-taskbar`, whatever state things are in.
pub fn rescue() {
    give_back(marker().map(|m| m.0));
}

/// A second, tiny copy of this program that waits for the dock to end, however it ends.
fn guard() -> std::io::Result<()> {
    let start = |flags: PROCESS_CREATION_FLAGS| std::process::Command::new(std::env::current_exe()?).args(["--guard", &std::process::id().to_string()]).creation_flags(flags.0).spawn().map(drop);
    // (not tied to the terminal or program that started the dock, where that is allowed)
    start(CREATE_BREAKAWAY_FROM_JOB | DETACHED_PROCESS).or_else(|_| start(DETACHED_PROCESS))
}
/// What that copy does: after a crash the taskbar comes back; a dock that answers nothing for 50 s is ended, and started again.
pub fn watch(pid: u32) {
    unsafe {
        let (since, mut stuck, mut frozen) = (Instant::now(), 0, false);
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) {
            while WaitForSingleObject(p, 10_000) == WAIT_TIMEOUT {
                let mut owner = 0;
                // (asked directly: Windows' own IsHungAppWindow only knows once someone has clicked it)
                let hung = FindWindowW(crate::CLASS, None).is_ok_and(|h| {
                    GetWindowThreadProcessId(h, Some(&mut owner));
                    SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_BLOCK, 2000, None).0 == 0
                });
                stuck = if hung && owner == pid { stuck + 1 } else { 0 };
                if stuck == 5 {
                    frozen = true;
                    let _ = TerminateProcess(p, 1);
                    WaitForSingleObject(p, 10_000);
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(300));
        // (no marker: the dock put everything back itself; another number: a newer dock has its own guard)
        if let Some((prev, _)) = marker().filter(|m| m.1 == pid) {
            give_back(Some(prev));
        }
        if frozen && since.elapsed() > Duration::from_secs(120) {
            let _ = std::env::current_exe().and_then(|e| std::process::Command::new(e).creation_flags(DETACHED_PROCESS.0).spawn());
        }
    }
}

/// Keep this much of the screen, at this edge of it, free of maximized windows; `None`: nothing.
pub fn reserve(h: HWND, want: Option<(Edge, RECT)>) {
    if RESERVED.get() == want {
        return;
    }
    let side = |e| match e { Edge::Bottom => ABE_BOTTOM, Edge::Top => ABE_TOP, Edge::Left => ABE_LEFT, Edge::Right => ABE_RIGHT };
    let mut d = APPBARDATA { hWnd: h, uCallbackMessage: WM_BAR, uEdge: want.map_or(ABE_BOTTOM, |w| side(w.0)), ..Default::default() };
    match want {
        None => { ask(ABM_REMOVE, &mut d); }
        Some((e, r)) => {
            if RESERVED.get().is_none() {
                ask(ABM_NEW, &mut d);
            }
            d.rc = r;
            ask(ABM_QUERYPOS, &mut d);
            match e {
                Edge::Bottom => d.rc.top = d.rc.bottom - (r.bottom - r.top),
                Edge::Top => d.rc.bottom = d.rc.top + (r.bottom - r.top),
                Edge::Left => d.rc.right = d.rc.left + (r.right - r.left),
                Edge::Right => d.rc.left = d.rc.right - (r.right - r.left),
            }
            ask(ABM_SETPOS, &mut d);
        }
    }
    RESERVED.set(want);
}
/// Something else at the edge changed, or Explorer is new: ask for the space again.
pub fn reserve_again(h: HWND, fresh: bool) {
    let want = RESERVED.get();
    if fresh {
        RESERVED.set(None);
    } else if want.is_some() {
        RESERVED.set(Some((Edge::Bottom, RECT::default())));
    }
    if want.is_some() {
        reserve(h, want);
    }
}
