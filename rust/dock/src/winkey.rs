//! The Windows key opens Nimbus's Start. Every key passes on as it is: this only notices the Windows key being pressed
//! and let go with nothing in between, so Win+E and the others stay Windows' own. Nothing typed is kept or looked at.
use crate::win::{self, hwnd};
use std::sync::atomic::{AtomicIsize, AtomicU64, AtomicU8, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_START: u32 = WM_APP + 3;
/// Marks the key this sends itself.
const OURS: usize = 0x4e64;
/// A key no keyboard has. Pressed while the Windows key is held, it keeps Windows' own Start closed.
const NONE: u16 = 0xe8;
static DOCK: AtomicIsize = AtomicIsize::new(0);
static STATE: AtomicU8 = AtomicU8::new(0);
/// When a Windows key was last heard, whoever pressed it.
static HEARD: AtomicU64 = AtomicU64::new(0);

/// The next state (0 up, 1 held alone, 2 held with another key), and whether it was a tap. `held`: it was down before this.
fn next(state: u8, win: bool, down: bool, held: bool) -> (u8, bool) {
    match (win, down) {
        (true, true) if held => (state, false), // (it repeats)
        (true, true) => (1, false),
        (true, false) => (0, state == 1),
        (false, true) if state == 1 => (2, false),
        _ => (state, false),
    }
}
unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
    let v = VIRTUAL_KEY(k.vkCode as u16);
    let win = v == VK_LWIN || v == VK_RWIN;
    if win {
        HEARD.store(GetTickCount64(), Relaxed);
    }
    if code == HC_ACTION as i32 && k.dwExtraInfo != OURS {
        let held = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
        let (state, tap) = next(STATE.load(Relaxed), win, matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN), held(v) || [VK_CONTROL, VK_MENU, VK_SHIFT].into_iter().any(held));
        STATE.store(state, Relaxed);
        let dock = hwnd(DOCK.load(Relaxed));
        // (a dock that hangs doesn't take the key away)
        if tap && !IsHungAppWindow(dock).as_bool() && PostMessageW(Some(dock), WM_START, WPARAM(0), LPARAM(0)).is_ok() {
            // (the other key has to come before the Windows key is up: so this one stops here, and all three are sent anew)
            let send = |k: VIRTUAL_KEY, how| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: how, dwExtraInfo: OURS, ..Default::default() } } };
            let all = [send(VIRTUAL_KEY(NONE), KEYBD_EVENT_FLAGS(0)), send(VIRTUAL_KEY(NONE), KEYEVENTF_KEYUP), send(v, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY)];
            if SendInput(&all, size_of::<INPUT>() as i32) == 3 {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}
/// Presses a shortcut of Windows' own, like Win+N; nothing here hears it.
pub fn press(keys: &[VIRTUAL_KEY]) {
    if crate::test("nofocus").is_some() {
        return eprintln!("keys: {:?}", keys.iter().map(|k| k.0).collect::<Vec<_>>());
    }
    unsafe {
        keys.iter().for_each(|k| keybd_event(k.0 as u8, 0, KEYBD_EVENT_FLAGS(0), OURS));
        keys.iter().rev().for_each(|k| keybd_event(k.0 as u8, 0, KEYEVENTF_KEYUP, OURS));
    }
}
/// Listens from now on, on a thread of its own: Windows waits for the answer at every key, also while the dock draws.
pub fn listen(dock: HWND) {
    DOCK.store(dock.0 as isize, Relaxed);
    std::thread::spawn(|| unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let me = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
        let hook = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), Some(me.into()), 0).inspect_err(|e| eprintln!("windows key: {e}"));
        let mut on = hook();
        // (after a few late answers Windows drops a listener and tells nobody: so it is set anew all the time, but never
        // while the key is down)
        SetTimer(None, 0, 5000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == WM_TIMER && [VK_LWIN, VK_RWIN].iter().all(|k| GetAsyncKeyState(k.0 as i32) >= 0) {
                STATE.store(0, Relaxed);
                let new = hook();
                if new.is_ok() {
                    let _ = std::mem::replace(&mut on, new).map(|h| UnhookWindowsHookEx(h));
                }
            }
        }
    });
}
/// Windows' own Start came to the front though no key was heard: over a program that runs as administrator nobody else hears
/// it. (Its button on the taskbar still opens it.)
pub fn missed(front: HWND) -> bool {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        DOCK.load(Relaxed) != 0
            && GetTickCount64() - HEARD.load(Relaxed) > 1500
            && ["startmenuexperiencehost.exe", "searchhost.exe"].contains(&win::file(&win::exe(front)).to_lowercase().as_str())
            && !win::class(GetAncestor(WindowFromPoint(p), GA_ROOT)).ends_with("TrayWnd")
    }
}

#[cfg(test)]
mod tests {
    use super::next;
    #[test]
    fn only_the_key_alone_is_a_tap() {
        let run = |keys: &[(bool, bool, bool)]| keys.iter().fold((0, 0), |(s, taps), k| { let (s, t) = next(s, k.0, k.1, k.2); (s, taps + t as i32) }).1;
        let (down, again, up, e, e_up) = ((true, true, false), (true, true, true), (true, false, true), (false, true, false), (false, false, true));
        assert_eq!(run(&[down, up]), 1);
        assert_eq!(run(&[down, again, again, up]), 1);
        assert_eq!(run(&[down, e, e_up, up]), 0);
        assert_eq!(run(&[down, e, again, up]), 0);
        // Win+L: the lock screen gets the rest; the next tap counts again
        assert_eq!(run(&[down, e, down, up]), 1);
        assert_eq!(run(&[e, e_up, up]), 0);
    }
}
