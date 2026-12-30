//! What the dock asks Windows: open windows, their icons, the desktop picture, Nimbus's own settings.
use crate::edge::Edge;
use crate::extra::Extra;
use crate::{looks, tray};
use smooth_compose::Bitmap;
use smooth_shapes::color::Color;
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn hwnd(h: isize) -> HWND {
    HWND(h as *mut c_void)
}

/// A window the taskbar would show, and what its app is started and drawn from.
pub struct Win {
    pub hwnd: isize,
    pub target: String,
    /// The program behind it (what Nimbus's settings know an app by); for a Store app in a frame, its target.
    pub exe: String,
}

fn dwm<T: Default>(h: HWND, what: DWMWINDOWATTRIBUTE) -> T {
    let mut v = T::default();
    unsafe { let _ = DwmGetWindowAttribute(h, what, &mut v as *mut T as _, size_of::<T>() as u32); }
    v
}
pub fn class(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}

/// Windows' own surfaces, never apps. (Same lists as win32.js and apps.js.)
const SHELL_CLASSES: [&str; 15] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame",
    "ForegroundStaging", "TopLevelWindowForOverflowXamlIsland", "NotifyIconOverflowWindow", "Shell_InputSwitchTopLevelWindow", "EdgeUiInputTopWndClass",
    "ApplicationManager_ImmersiveShellWindow", "Windows.Internal.Shell.TabProxyWindow", "SysShadow"];
const SHELL: [&str; 12] = ["startmenuexperiencehost.exe", "searchhost.exe", "searchapp.exe", "shellexperiencehost.exe", "shellhost.exe", "textinputhost.exe", "lockapp.exe", "widgets.exe",
    "widgetboard.exe", "peopleexperiencehost.exe", "searchui.exe", "cortana.exe"];

fn on_taskbar(h: HWND) -> bool {
    unsafe {
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 || dwm::<u32>(h, DWMWA_CLOAKED) != 0 || SHELL_CLASSES.contains(&class(h).as_str()) {
            return false;
        }
        ex.contains(WS_EX_APPWINDOW) || (!ex.contains(WS_EX_TOOLWINDOW) && !ex.contains(WS_EX_NOACTIVATE) && GetWindow(h, GW_OWNER).is_err())
    }
}

pub fn pid(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)); }
    pid
}
/// The program's file; empty when Windows won't tell.
pub fn exe_of_pid(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if ok { String::from_utf16_lossy(&b[..n as usize]) } else { String::new() }
    }
}
pub fn exe(h: HWND) -> String {
    exe_of_pid(pid(h))
}
pub fn file(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}
/// Start, Search and the like are in front.
pub fn is_shell(h: HWND) -> bool {
    SHELL.contains(&file(&exe(h)).to_lowercase().as_str())
}

/// A Store app's start name: from its frame's window, or from its process.
fn store_id(h: HWND) -> Option<String> {
    unsafe {
        if class(h) == "ApplicationFrameWindow" {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
            return Some(store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string()).filter(|s| !s.is_empty());
        }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid(h)).ok()?;
        let mut b = [0u16; 512];
        let mut n = b.len() as u32;
        let ok = GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr()))) == ERROR_SUCCESS;
        let _ = CloseHandle(p);
        ok.then(|| String::from_utf16_lossy(&b[..n.saturating_sub(1) as usize]))
    }
}

pub fn windows() -> Vec<Win> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        let out = &mut *(out.0 as *mut Vec<Win>);
        if on_taskbar(h) {
            let exe = exe(h);
            if !SHELL.contains(&file(&exe).to_lowercase().as_str()) {
                let framed = class(h) == "ApplicationFrameWindow";
                match store_id(h).map(|id| format!("shell:AppsFolder\\{id}")) {
                    Some(target) => out.push(Win { hwnd: h.0 as isize, exe: if framed { target.clone() } else { exe }, target }),
                    None if !framed && !exe.is_empty() => out.push(Win { hwnd: h.0 as isize, target: exe.clone(), exe }),
                    None => {}
                }
            }
        }
        TRUE
    }
    let mut out = Vec::new();
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out
}

/// An app on this PC (never a network place, never arguments): checkLaunch in guard.js.
pub fn can_launch(target: &str) -> bool {
    let t = target.to_lowercase();
    if let Some(id) = t.strip_prefix("shell:appsfolder\\") {
        return !id.is_empty() && !id.contains(|c: char| c.is_whitespace() || "\"&|<>".contains(c));
    }
    t.as_bytes().get(1..3) == Some(b":\\") && t.as_bytes()[0].is_ascii_lowercase() && [".exe", ".lnk", ".appref-ms", ".url"].iter().any(|e| t.ends_with(e))
}
fn shell_open(file: &str, args: Option<&str>, dir: Option<&str>) {
    let (args, dir) = (args.map(HSTRING::from), dir.map(HSTRING::from));
    let p = |s: &Option<HSTRING>| s.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(file), p(&args), p(&dir), SW_SHOWNORMAL); }
}
pub fn launch(target: &str) {
    if can_launch(target) {
        shell_open(target, None, std::path::Path::new(target).parent().and_then(|p| p.to_str()).filter(|_| !target.starts_with("shell:")));
    }
}
/// Whether files can be given to this program. (Never to one that runs what is in them.)
pub fn opens_files(exe: &str) -> bool {
    const RUN: [&str; 14] = ["cmd.exe", "powershell.exe", "pwsh.exe", "wscript.exe", "cscript.exe", "mshta.exe", "rundll32.exe", "regsvr32.exe", "msiexec.exe", "wt.exe", "windowsterminal.exe", "python.exe", "pythonw.exe", "node.exe"];
    exe.get(1..3) == Some(":\\") && exe.to_lowercase().ends_with(".exe") && !RUN.contains(&file(exe).to_lowercase().as_str())
}
pub fn open_files(exe: &str, files: &[String]) {
    if !opens_files(exe) || files.is_empty() {
        return;
    }
    if crate::test("nofocus").is_some() {
        return eprintln!("open {} with {}", files.len(), file(exe));
    }
    // (no file's name has a quote in it)
    let args: Vec<String> = files.iter().filter(|f| !f.contains('"')).map(|f| format!("\"{}\"", f.trim_end_matches('\\'))).collect();
    shell_open(exe, Some(&args.join(" ")), None);
}
/// The colour Windows uses for its own things.
pub fn accent() -> Option<Color> {
    let (mut c, mut mixed) = (0, FALSE);
    unsafe { DwmGetColorizationColor(&mut c, &mut mixed).ok()? };
    Some(smooth_shapes::color::rgb(c & 0xffffff))
}
/// The screens, the main one first.
pub fn screens() -> Vec<HMONITOR> {
    unsafe extern "system" fn one(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<HMONITOR>)).push(m);
        TRUE
    }
    let mut l: Vec<HMONITOR> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut l as *mut _ as isize));
        let main = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        l.sort_by_key(|m| *m != main);
    }
    l
}
/// Asks where to save a copy of all settings, or which file to take them from. (Called while nothing holds the dock.)
pub fn carry_settings(over: HWND, out: bool) -> std::io::Result<()> {
    let ask = || -> Result<PathBuf> {
        unsafe {
            let kind = [Common::COMDLG_FILTERSPEC { pszName: w!("Landing settings"), pszSpec: w!("*.json") }];
            let d: IFileDialog = CoCreateInstance(if out { &FileSaveDialog } else { &FileOpenDialog }, None, CLSCTX_INPROC_SERVER)?;
            d.SetFileTypes(&kind)?;
            d.SetDefaultExtension(w!("json"))?;
            if out {
                d.SetFileName(w!("Landing settings"))?;
            }
            d.Show(Some(over))?;
            let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string();
            CoTaskMemFree(Some(name.0 as _));
            Ok(path?.into())
        }
    };
    // (closed without choosing: nothing is done)
    let Ok(file) = ask() else { return Ok(()) };
    if out {
        return std::fs::copy(config_file(), file).map(drop);
    }
    take(&std::fs::read(file)?)
}
/// Windows' own "Open with".
pub fn open_with(path: &str) {
    let dir = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    shell_open(&format!("{dir}\\System32\\OpenWith.exe"), Some(&format!("\"{path}\"")), None);
}
pub fn properties(path: &str) {
    if let Err(e) = unsafe { SHObjectProperties(None, SHOP_FILEPATH, &HSTRING::from(path), None).ok() } {
        eprintln!("properties: {e}");
    }
}
/// The words on the clipboard.
pub fn copied_text() -> String {
    if crate::test("nofocus").is_some() {
        return "youtu.be/abc".into(); // (a test doesn't look at the user's)
    }
    unsafe {
        if OpenClipboard(None).is_err() {
            return String::new();
        }
        let s = GetClipboardData(CF_UNICODETEXT.0 as u32).map_or(String::new(), |h| {
            let m = HGLOBAL(h.0);
            let p = GlobalLock(m) as *const u16;
            let s = if p.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(p, GlobalSize(m) / 2)) };
            let _ = GlobalUnlock(m);
            s.split('\0').next().unwrap_or_default().to_string()
        });
        let _ = CloseClipboard();
        s
    }
}
/// Another number each time something was copied.
pub fn copy_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}
/// What was copied, unless whoever put it there (a password manager) asks that nobody keeps it.
pub fn copied_for_keeps() -> String {
    let secret = [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")].iter().any(|n| unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(*n)) }.is_ok());
    if secret { String::new() } else { copied_text() }
}
/// Has Windows do something with files, as Explorer does: it shows how far it is, and it can be undone there.
fn files(flags: FILEOPERATION_FLAGS, with: impl FnOnce(&IFileOperation) -> Result<()>) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let done = (|| {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(FOF_ALLOWUNDO | flags)?;
            with(&op)?;
            op.PerformOperations()
        })();
        CoUninitialize();
        done.or_else(|e| if e.code() == COPYENGINE_E_USER_CANCELLED { Ok(()) } else { Err(e) })
    }
}
fn item(path: &str) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
}
/// To the Recycle Bin; what can't go there Windows asks about first.
pub fn bin(paths: &[String]) -> Result<()> {
    files(FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOFX_RECYCLEONDELETE, |op| paths.iter().try_for_each(|p| unsafe { op.DeleteItem(&item(p)?, None) }))
}
/// Copies or moves files into this folder. Nothing is written over: a name that is taken gets another ending.
pub fn paste(dir: &str, paths: &[String], cut: bool) -> Result<()> {
    files(FOF_RENAMEONCOLLISION | FOF_NOCONFIRMMKDIR, |op| {
        let into = item(dir)?;
        paths.iter().try_for_each(|p| unsafe { if cut { op.MoveItem(&item(p)?, &into, None, None) } else { op.CopyItem(&item(p)?, &into, None, None) } })
    })
}
/// Nothing is on the clipboard any more: what was cut has been moved.
pub fn copy_nothing() -> Result<()> {
    copy(&[])
}
/// A new name in the same folder, never that of another file.
pub fn rename(path: &std::path::Path, name: &str) -> std::result::Result<PathBuf, &'static str> {
    if name.is_empty() || name.encode_utf16().count() > 255 || name.contains(|c: char| c.is_control() || "\\/:*?\"<>|".contains(c)) || name.ends_with(['.', ' ']) {
        return Err("That name can't be used");
    }
    let to = path.with_file_name(name);
    if to.to_string_lossy().to_lowercase() != path.to_string_lossy().to_lowercase() && to.exists() {
        return Err("Something with that name is already there");
    }
    std::fs::rename(path, &to).map_err(|e| { eprintln!("rename: {e}"); "It couldn't be renamed" })?;
    Ok(to)
}
/// The archive this is, or is in.
pub fn archive(path: &std::path::Path) -> Option<&std::path::Path> {
    path.ancestors().find(|p| p.exists()).filter(|p| p.is_file())
}
/// WinRAR, where it is installed.
pub fn winrar() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(|p| PathBuf::from(p).join("WinRAR\\WinRAR.exe")).find(|p| p.exists())
}
/// WinRAR shows how far it is by itself, and asks for a password when there is one.
pub fn pack(args: &[&str], dir: &std::path::Path) {
    if let Some(Err(e)) = winrar().map(|exe| std::process::Command::new(exe).args(args).current_dir(dir).spawn()) {
        eprintln!("WinRAR: {e}");
    }
}
pub fn reveal(path: &str) {
    shell_open("explorer.exe", Some(&format!("/select,\"{path}\"")), None);
}
/// Puts this on the clipboard, in Windows' own formats.
fn copy(what: &[(u32, Vec<u8>)]) -> Result<()> {
    if crate::test("nofocus").is_some() {
        eprintln!("copy: {:?}", what.iter().map(|w| (w.0, w.1.len())).collect::<Vec<_>>()); // (a test leaves the user's clipboard alone)
        return Ok(());
    }
    unsafe {
        // (another program can hold it for a moment; without an owner of its own nothing can be put on it)
        let owner = crate::dock(|d| d.input);
        let mut open = OpenClipboard(owner);
        for _ in 0..10 {
            if open.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            open = OpenClipboard(owner);
        }
        open?;
        let done = EmptyClipboard().and_then(|_| what.iter().try_for_each(|(kind, bytes)| {
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(mem) as *mut u8, bytes.len());
            let _ = GlobalUnlock(mem);
            SetClipboardData(*kind, Some(HANDLE(mem.0))).map(|_| ()).inspect_err(|_| { let _ = GlobalFree(Some(mem)); })
        }));
        let _ = CloseClipboard();
        done
    }
}
fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_ne_bytes).collect()
}
pub fn copy_text(s: &str) -> Result<()> {
    copy(&[(CF_UNICODETEXT.0 as u32, wide(s))])
}
/// The clipboard of a test.
static HELD: std::sync::Mutex<(Vec<String>, bool)> = std::sync::Mutex::new((Vec::new(), false));
fn effect() -> u32 {
    unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) }
}
/// The files themselves, to be pasted in a folder or a message; `cut`: they move there.
pub fn copy_files(paths: &[String], cut: bool) -> Result<()> {
    if crate::test("nofocus").is_some() {
        *HELD.lock().unwrap() = (paths.to_vec(), cut);
    }
    // (DROPFILES: where the names begin, no point, UTF-16; an empty name ends the list)
    let head = [20u32, 0, 0, 0, 1].map(u32::to_ne_bytes).concat();
    let list = [head, paths.iter().flat_map(|p| wide(p)).collect(), vec![0, 0]].concat();
    copy(&[(CF_HDROP.0 as u32, list), (effect(), if cut { 2u32 } else { 5 }.to_ne_bytes().into())])
}
/// The files on the clipboard, and whether they were cut.
pub fn copied_files() -> (Vec<String>, bool) {
    if crate::test("nofocus").is_some() {
        return HELD.lock().unwrap().clone(); // (nor does it look at it)
    }
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_err() || OpenClipboard(None).is_err() {
            return Default::default();
        }
        let list = GetClipboardData(CF_HDROP.0 as u32).map_or(vec![], |h| {
            let drop = HDROP(h.0);
            (0..DragQueryFileW(drop, u32::MAX, None)).map(|i| {
                let mut b = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let n = DragQueryFileW(drop, i, Some(&mut b)) as usize;
                String::from_utf16_lossy(&b[..n])
            }).collect()
        });
        let cut = GetClipboardData(effect()).is_ok_and(|h| {
            let m = HGLOBAL(h.0);
            let p = GlobalLock(m) as *const u32;
            let cut = !p.is_null() && GlobalSize(m) >= 4 && p.read_unaligned() & 2 != 0;
            let _ = GlobalUnlock(m);
            cut
        });
        let _ = CloseClipboard();
        (list, cut)
    }
}
/// Opens what comes from Windows' own app list, a file of the user, or a settings page.
pub fn show(what: &str) {
    if !what.starts_with("shell:AppsFolder") && archive(std::path::Path::new(what)).is_none_or(|p| p == std::path::Path::new(what)) {
        return shell_open(what, None, None);
    }
    // (an app's id may have spaces in it: it is looked up first, never read as a command)
    unsafe {
        let mut item = std::ptr::null_mut();
        let opened = SHParseDisplayName(&HSTRING::from(what), None, &mut item, 0, None).and_then(|_| {
            ShellExecuteExW(&mut SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_IDLIST, lpIDList: item as _, nShow: SW_SHOWNORMAL.0, ..Default::default() })
        });
        CoTaskMemFree(Some(item as _));
        if let Err(e) = opened {
            eprintln!("open: {e}");
        }
    }
}
pub fn as_admin(exe: &str, args: &str) {
    unsafe { ShellExecuteW(None, w!("runas"), &HSTRING::from(exe), &HSTRING::from(args), None, SW_SHOWNORMAL); }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Power {
    Lock,
    Sleep,
    Restart,
    ShutDown,
    SignOut,
}
pub fn power(what: Power) {
    use std::os::windows::process::CommandExt;
    if crate::test("nofocus").is_some() {
        return eprintln!("power: {what:?}"); // (a test never does it)
    }
    let run = |file: &str, args: &[&str]| {
        let dir = format!("{}\\System32\\", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()));
        if let Err(e) = std::process::Command::new(dir + file).args(args).creation_flags(CREATE_NO_WINDOW.0).spawn() {
            eprintln!("power: {e}");
        }
    };
    match what {
        Power::Lock => unsafe { let _ = windows::Win32::System::Shutdown::LockWorkStation(); },
        // (on its own thread: Windows answers when the PC wakes up again)
        Power::Sleep => { std::thread::spawn(|| unsafe { windows::Win32::System::Power::SetSuspendState(false, false, false) }); }
        Power::Restart => run("shutdown.exe", &["/r", "/t", "0"]),
        Power::ShutDown => run("shutdown.exe", &["/s", "/t", "0"]),
        Power::SignOut => run("shutdown.exe", &["/l"]),
    }
}
/// Memory that was needed for a moment goes back to Windows, instead of being kept for the next time.
pub fn give_back() {
    let how = [1u32, 0]; // (HEAP_OPTIMIZE_RESOURCES_INFORMATION: its version, no flags)
    unsafe { let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&how as *const _ as _), size_of_val(&how)); }
}
/// Gives the keyboard to this window of ours, also when the user last touched another program.
pub fn focus(h: HWND) {
    unsafe {
        if !SetForegroundWindow(h).as_bool() || GetForegroundWindow() != h {
            // (Windows lets a program come forward right after input of its own: a mouse movement of nothing)
            SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(h);
        }
    }
}
pub fn activate(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        if !SetForegroundWindow(h).as_bool() {
            // Windows refused; a tap of Alt lifts that
            keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            let _ = SetForegroundWindow(h);
        }
    }
}

/// Ends the programs of these windows at once, never Windows itself or the dock. What to tell when that failed.
pub fn end_task(windows: &[isize], name: &str) -> Option<String> {
    const PROTECTED: [&str; 18] = ["explorer.exe", "applicationframehost.exe", "dwm.exe", "csrss.exe", "winlogon.exe", "wininit.exe", "lsass.exe", "services.exe", "smss.exe", "svchost.exe",
        "sihost.exe", "fontdrvhost.exe", "ctfmon.exe", "taskhostw.exe", "startmenuexperiencehost.exe", "searchhost.exe", "shellexperiencehost.exe", "textinputhost.exe"];
    unsafe extern "system" fn child(h: HWND, out: LPARAM) -> BOOL {
        (*(out.0 as *mut Vec<u32>)).push(pid(h));
        TRUE
    }
    let mut pids = Vec::new();
    for h in windows.iter().map(|h| hwnd(*h)) {
        pids.push(pid(h));
        if class(h) == "ApplicationFrameWindow" {
            unsafe { let _ = EnumChildWindows(Some(h), Some(child), LPARAM(&mut pids as *mut _ as isize)); }
        }
    }
    pids.sort();
    pids.dedup();
    let (mut ended, mut failed) = (0, 0);
    for pid in pids {
        let exe = file(&exe_of_pid(pid)).to_lowercase();
        if pid == 0 || pid == std::process::id() || exe.contains("nimbus") || PROTECTED.contains(&exe.as_str()) {
            continue;
        }
        let ok = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid).and_then(|p| { let r = TerminateProcess(p, 1); let _ = CloseHandle(p); r }) };
        if ok.is_ok() { ended += 1 } else { failed += 1 }
    }
    match (ended, failed) {
        (0, 0) => Some(format!("{name} is part of Windows and can't be ended here.")),
        (0, _) => Some(format!("Couldn't end {name}. It may be running as administrator.")),
        _ => None,
    }
}

/// An app's name: a Store app's own, else from its file (prettyName in apps.js).
pub fn name(target: &str) -> String {
    if target.starts_with("shell:") {
        let own = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(target), None).and_then(|i| i.GetDisplayName(SIGDN_NORMALDISPLAY)) };
        if let Ok(n) = own {
            let s = unsafe { n.to_string() }.unwrap_or_default();
            unsafe { CoTaskMemFree(Some(n.0 as _)) };
            return s;
        }
    }
    let base = file(target);
    let base = base.rsplit_once('.').map_or(base, |b| b.0);
    let known = [("msedge", "Microsoft Edge"), ("chrome", "Google Chrome"), ("explorer", "File Explorer"), ("code", "VS Code"), ("winword", "Word"), ("excel", "Excel"), ("powerpnt", "PowerPoint"),
        ("outlook", "Outlook"), ("windowsterminal", "Terminal"), ("systemsettings", "Settings")];
    if let Some(k) = known.iter().find(|k| k.0.eq_ignore_ascii_case(base)) {
        return k.1.into();
    }
    let mut c = base.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_else(|| "App".into())
}

/// One of this dock's own windows.
pub fn ours(h: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)); }
    pid == std::process::id()
}
pub fn title(h: isize) -> String {
    let mut b = [0u16; 300];
    let n = unsafe { GetWindowTextW(hwnd(h), &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
/// "Animation effects" is off in Windows.
pub fn calm() -> bool {
    if STILL.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    let mut on = TRUE;
    unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default()); }
    !on.as_bool()
}

/// Where a window is seen; nothing for a minimized one.
pub fn seen(h: isize) -> Option<RECT> {
    unsafe { (!IsIconic(hwnd(h)).as_bool()).then(|| dwm(hwnd(h), DWMWA_EXTENDED_FRAME_BOUNDS)) }
}

/// Screenshot tools cover the screen while you pick an area; that isn't a full-screen app. (Same list as win32.js.)
const SCREENSHOT: [&str; 11] = ["screenclippinghost", "snippingtool", "screensketch", "sharex", "lightshot", "greenshot", "snagit32", "snagiteditor", "flameshot", "picpick", "gamebar"];

/// A full-screen game or video is in front on this screen. The same rule as isFullscreenWindow in win32.js.
pub fn fullscreen(screen: RECT) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        let mut r = RECT::default();
        if h.is_invalid() || GetWindowRect(h, &mut r).is_err() || ["Progman", "WorkerW"].contains(&class(h).as_str()) {
            return false;
        }
        // (2 px to spare: at some scalings the screen's size comes back a pixel too big)
        if !(r.left <= screen.left + 2 && r.top <= screen.top + 2 && r.right >= screen.right - 2 && r.bottom >= screen.bottom - 2) {
            return false;
        }
        let exe = file(&exe(h)).to_lowercase();
        if exe.strip_suffix(".exe").is_some_and(|t| SCREENSHOT.contains(&t)) {
            return false;
        }
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        let framed = style & WS_CAPTION.0 == WS_CAPTION.0 && style & WS_THICKFRAME.0 != 0;
        if !framed {
            return true;
        }
        // a big window with its normal frame only counts when Windows itself says: full-screen app, game or presentation
        !IsZoomed(h).as_bool() && SHQueryUserNotificationState().is_ok_and(|q| [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&q))
    }
}

/// An app's icon, `size` pixels wide.
pub fn icon(target: &str, size: i32) -> Result<Rc<Bitmap>> {
    pixels(target, size, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).map(|(w, h, px)| Bitmap::new(w, h, px))
}
/// Its width, height and BGRA; can be read beside the dock.
pub fn pixels(target: &str, size: i32, how: SIIGBF) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(target), None)?;
        let hb = item.GetImage(SIZE { cx: size, cy: size }, how)?;
        let mut bm = BITMAP::default();
        GetObjectW(hb.into(), size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as _));
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let dc = GetDC(None);
        let rows = GetDIBits(dc, hb, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(hb.into());
        if rows == 0 {
            return Err(E_FAIL.into());
        }
        if px.chunks(4).all(|p| p[3] == 0) {
            px.chunks_mut(4).for_each(|p| p[3] = 255); // (an old icon without transparency)
        }
        Ok((w as u32, h as u32, px))
    }
}

fn reg(key: PCWSTR, name: PCWSTR) -> String {
    let mut b = [0u16; 64];
    let mut n = size_of_val(&b) as u32;
    let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) } == ERROR_SUCCESS;
    if ok { String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]) } else { String::new() }
}
fn appdata() -> PathBuf {
    std::env::var_os("APPDATA").unwrap_or_default().into()
}
fn picture() -> PathBuf {
    appdata().join("Microsoft/Windows/Themes/TranscodedWallpaper")
}
/// Windows is still writing the desktop picture: nobody can read it yet.
pub fn picture_busy() -> bool {
    busy(&picture())
}
fn busy(file: &std::path::Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    // (sharing it as the picture reader does: only with others who read)
    std::fs::File::options().read(true).share_mode(1).open(file).is_err_and(|e| e.raw_os_error() == Some(32))
}
/// Changes when the desktop picture or the way it is laid out does.
pub fn desktop_stamp() -> (Option<SystemTime>, String) {
    let d = w!("Control Panel\\Desktop");
    (std::fs::metadata(picture()).and_then(|m| m.modified()).ok(), [reg(d, w!("WallpaperStyle")), reg(d, w!("TileWallpaper")), reg(w!("Control Panel\\Colors"), w!("Background"))].join("/"))
}

/// The desktop as Windows draws it on a `w`×`h` display, BGRA (place() in src/main/wallpapers.js).
// shortcut: one picture on one display (no "span"), read IDesktopWallpaper when more displays are supported
pub fn desktop(w: i32, h: i32) -> Vec<u8> {
    let d = w!("Control Panel\\Desktop");
    let rgb: Vec<u8> = reg(w!("Control Panel\\Colors"), w!("Background")).split(' ').filter_map(|v| v.parse().ok()).collect();
    let rgb = if rgb.len() == 3 { rgb } else { vec![0; 3] };
    let mut out = [rgb[2], rgb[1], rgb[0], 255].repeat((w * h) as usize);
    let style = reg(d, w!("WallpaperStyle")).parse().unwrap_or(10);
    let tile = style == 0 && reg(d, w!("TileWallpaper")) == "1";
    let mut draw = || -> Result<()> {
        unsafe {
            let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let frame = f.CreateDecoderFromFilename(&HSTRING::from(picture().as_path()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let (mut iw, mut ih) = (0, 0);
            frame.GetSize(&mut iw, &mut ih)?;
            let (kx, ky) = (w as f32 / iw as f32, h as f32 / ih as f32);
            let (sx, sy) = match style { 2 => (kx, ky), 6 => (kx.min(ky), kx.min(ky)), 0 => (1.0, 1.0), _ => (kx.max(ky), kx.max(ky)) };
            let (pw, ph) = (((iw as f32 * sx).round() as i32).max(1), ((ih as f32 * sy).round() as i32).max(1));
            let scaler = f.CreateBitmapScaler()?;
            scaler.Initialize(&frame, pw as u32, ph as u32, WICBitmapInterpolationModeFant)?;
            let conv = f.CreateFormatConverter()?;
            conv.Initialize(&scaler, &GUID_WICPixelFormat32bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let mut px = vec![0u8; (pw * ph * 4) as usize];
            conv.CopyPixels(std::ptr::null(), pw as u32 * 4, &mut px)?;
            let (x0, y0) = if tile { (0, 0) } else { ((w - pw) / 2, (h - ph) / 2) };
            for y in 0..h {
                for x in 0..w {
                    let (mut u, mut v) = (x - x0, y - y0);
                    if tile {
                        (u, v) = (u % pw, v % ph);
                    }
                    if u >= 0 && v >= 0 && u < pw && v < ph {
                        let (from, to) = (((v * pw + u) * 4) as usize, ((y * w + x) * 4) as usize);
                        out[to..to + 3].copy_from_slice(&px[from..from + 3]);
                    }
                }
            }
            Ok(())
        }
    };
    if let Err(e) = draw() {
        eprintln!("desktop picture: {e}"); // (the plain desktop colour then)
    }
    out
}

/// A picture file, as small as still covers `w`×`h` pixels; its size and BGRA.
pub fn decode(file: &[u8], w: u32, h: u32) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let from = SHCreateMemStream(Some(file)).ok_or(E_FAIL)?;
        let frame = f.CreateDecoderFromStream(&from, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        frame.GetSize(&mut iw, &mut ih)?;
        let k = (w as f32 / iw.max(1) as f32).max(h as f32 / ih.max(1) as f32).min(1.0);
        let (pw, ph) = (((iw as f32 * k).ceil() as u32).max(1), ((ih as f32 * k).ceil() as u32).max(1));
        let scaler = f.CreateBitmapScaler()?;
        scaler.Initialize(&frame, pw, ph, WICBitmapInterpolationModeFant)?;
        let conv = f.CreateFormatConverter()?;
        conv.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0u8; (pw * ph * 4) as usize];
        conv.CopyPixels(std::ptr::null(), pw * 4, &mut px)?;
        Ok((pw, ph, px))
    }
}
/// A `w`×`h` picture, `k` times smaller.
pub fn smaller(px: &[u8], w: usize, h: usize, k: usize) -> Rc<Bitmap> {
    let (nw, nh, step) = ((w / k).max(1), (h / k).max(1), (k / 8).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let (mut sum, mut n) = ([0u32; 3], 0);
            for v in (y * k..((y + 1) * k).min(h)).step_by(step) {
                for u in (x * k..((x + 1) * k).min(w)).step_by(step) {
                    (0..3).for_each(|c| sum[c] += px[(v * w + u) * 4 + c] as u32);
                    n += 1;
                }
            }
            out.extend(sum.map(|s| (s / n.max(1)) as u8));
            out.push(255);
        }
    }
    Bitmap::new(nw as u32, nh as u32, out)
}

/// Where Nimbus keeps its settings. (NIMBUS_DIR: another folder, for tests.)
pub fn config_dir() -> PathBuf {
    std::env::var_os("NIMBUS_DIR").map_or_else(|| appdata().join("Nimbus Dock"), PathBuf::from)
}
fn config_file() -> PathBuf {
    config_dir().join("config.json")
}
pub fn config_stamp() -> Option<SystemTime> {
    std::fs::metadata(config_file()).and_then(|m| m.modified()).ok()
}

#[derive(Clone, PartialEq, Debug)]
pub struct Pin {
    pub name: String,
    pub target: String,
    pub exe: String,
    /// It stands with the open apps, also when it is closed.
    pub open: bool,
}
impl Pin {
    pub fn is(&self, target: &str, exe: &str) -> bool {
        self.exe.eq_ignore_ascii_case(exe) || self.target.eq_ignore_ascii_case(target)
    }
}

const TOWNS: [&str; 3] = ["London", "New York", "Tokyo"];
/// "Europe/London, Asia/Tokyo", as Nimbus kept them, or only their names.
fn towns(v: &serde_json::Value) -> Vec<String> {
    let l: Vec<String> = v.as_str().unwrap_or_default().split([',', '\n']).filter_map(|z| {
        let name = z.trim().rsplit('/').next()?.replace('_', " ");
        looks::CITIES.iter().find(|c| c.0.eq_ignore_ascii_case(&name)).map(|c| c.0.into())
    }).collect();
    if l.is_empty() { TOWNS.map(String::from).into() } else { l }
}
/// The widgets this dock has.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    /// Start and the pinned apps; and those that are only open, which can stand elsewhere.
    Apps,
    Open,
    Clock,
    System,
    Volume,
    Battery,
    Weather,
    Keys,
    Walls,
    Recents,
    Media,
    Tray,
    /// One of the smaller ones (extra.rs).
    Extra(Extra),
    /// Only a line.
    Line,
    /// A pill with nothing on it yet.
    Pill,
}
/// A widget on the dock, in the user's order.
#[derive(Clone, PartialEq, Debug)]
pub struct Widget {
    pub what: What,
    pub uid: String,
    /// Which pill it stands on, from the left.
    pub zone: u8,
    /// Its number is written out.
    pub num: bool,
    /// The same on a dock at the side.
    pub under: bool,
    /// Weather: which city (none: where this PC is), and whether in Fahrenheit.
    pub place: (String, bool),
    /// Which of its looks (`looks::NAMES`), 0 the first.
    pub look: usize,
    /// Tray: which icons stand on the dock.
    pub tray: tray::Sort,
    /// Clock: the other city it can show; World clocks: all of them.
    pub there: String,
    pub towns: Vec<String>,
    /// Clipboard: it keeps what is copied.
    pub record: bool,
    /// Storage: the drive on its tile.
    pub drive: char,
}
impl What {
    pub fn icons(self) -> bool {
        matches!(self, What::Apps | What::Open)
    }
}
impl Widget {
    pub fn of(what: What, num: bool) -> Widget {
        Widget { what, uid: String::new(), zone: 0, num, under: false, place: Default::default(), look: 0, tray: Default::default(), there: String::new(), towns: TOWNS.map(String::from).into(), record: false, drive: 'C' }
    }
    pub fn read(w: &serde_json::Value, data: &serde_json::Value) -> Option<Widget> {
        let s = &w["settings"];
        let old = |icon_only: bool| !s["iconOnly"].as_bool().unwrap_or(icon_only);
        let kind = w["type"].as_str()?;
        let (what, num) = match kind {
            "apps" => (What::Apps, false),
            "open-apps" => (What::Open, false),
            "clock" => (What::Clock, false),
            "system" => (What::System, s["num"] == true),
            "volume" => (What::Volume, old(true)),
            "weather" => (What::Weather, old(false)),
            "keyboard-light" => (What::Keys, old(true)),
            "wallpapers" => (What::Walls, false),
            "downloads" => (What::Recents, false),
            // (its number: also there when nothing plays)
            "nowplaying" | "nowplaying-wide" => (What::Media, s["onlyWhenPlaying"] == false),
            "tray" => (What::Tray, false),
            "divider" => (What::Line, false),
            "pill" => (What::Pill, false),
            _ if kind == "battery" || kind.starts_with("battery-") => (What::Battery, old(kind != "battery")),
            "media-controls" => (What::Media, true),
            _ => (What::Extra(Extra::named(kind)?), false),
        };
        let uid = w["uid"].as_str().unwrap_or_default();
        Some(Widget {
            look: looks::by_name(what, s["tileLook"].as_str().unwrap_or(if kind == "media-controls" { "Buttons" } else { "" })),
            tray: tray::Sort::read(s, &data[uid]),
            there: s["there"].as_str().unwrap_or("London").into(),
            towns: towns(&s["zones"]),
            record: s["record"] == true,
            drive: s["drive"].as_str().and_then(|d| d.chars().next()).unwrap_or('C').to_ascii_uppercase(),
            what, uid: uid.into(), num: s["barNum"].as_bool().unwrap_or(num), under: s["num"] == true,
            zone: match w["zone"].as_str() { Some("middle") => 1, Some("right") => 2, _ => w["zone"].as_u64().unwrap_or(0).min(99) as u8 },
            place: (s["city"].as_str().unwrap_or_default().trim().into(), s["units"] == "f"),
        })
    }
}
pub fn widgets(list: &[serde_json::Value], data: &serde_json::Value) -> Vec<Widget> {
    let mut l: Vec<Widget> = Vec::new();
    for w in list.iter().filter_map(|w| Widget::read(w, data)) {
        // (one row of apps is all this dock can have)
        if !matches!(w.what, What::Apps | What::Open) || l.iter().all(|o| o.what != w.what) {
            l.push(w);
        }
    }
    if l.is_empty() {
        l = [What::Apps, What::Clock].map(|what| Widget::of(what, false)).into();
    }
    l.sort_by_key(|w| w.zone); // (within a pill the order stays)
    // (an empty pill is one no longer once something stands on it)
    let full = |z: u8, l: &[Widget]| l.iter().any(|w| w.zone == z && w.what != What::Pill);
    l = l.iter().enumerate().filter(|(i, w)| w.what != What::Pill || !full(w.zone, &l) && l[..*i].iter().all(|o| o.zone != w.zone)).map(|w| w.1.clone()).collect();
    // counted from the left, none left out
    let (mut last, mut n) = (l.first().map_or(0, |w| w.zone), 0);
    for w in &mut l {
        n += (w.zone != last) as u8;
        (last, w.zone) = (w.zone, n.min(MOST_PILLS as u8 - 1));
    }
    l
}
/// The open apps stand right after the pinned ones until they are moved.
const OPEN: &str = "open";
fn with_open(mut l: Vec<Widget>) -> Vec<Widget> {
    if let Some(i) = l.iter().position(|w| w.what == What::Apps).filter(|_| l.iter().all(|w| w.what != What::Open)) {
        l.insert(i + 1, Widget { uid: OPEN.into(), zone: l[i].zone, ..Widget::of(What::Open, false) });
    }
    l
}
fn keep_open(l: &mut Vec<serde_json::Value>, now: &[(String, u8)]) {
    if now.iter().any(|n| n.0 == OPEN) && l.iter().all(|w| w["uid"] != OPEN) {
        l.push(serde_json::json!({ "uid": OPEN, "type": "open-apps", "settings": {} }));
    }
}
pub const MOST_PILLS: usize = 6;
/// What a widget keeps for itself, like the keyboard's colour.
pub fn kept(w: &Widget) -> serde_json::Value {
    let v: serde_json::Value = std::fs::read(config_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v["widgetData"][&w.uid].clone()
}
pub fn keep(w: &Widget, what: &[(&str, serde_json::Value)]) -> std::io::Result<()> {
    if w.uid.is_empty() {
        return Ok(());
    }
    change(|all| {
        let data = all.entry("widgetData").or_insert_with(|| serde_json::json!({}));
        what.iter().for_each(|(k, v)| data[&w.uid][k] = v.clone());
    })
}
/// Where it is kept whether a number is shown: at the side that is a choice of its own.
pub fn num_key() -> &'static str {
    if SIDE.load(std::sync::atomic::Ordering::Relaxed) { "num" } else { "barNum" }
}
pub fn save_num(w: &Widget, num: bool) -> std::io::Result<()> {
    set(w, num_key(), num.into())
}
/// One of a widget's own settings.
pub fn set(w: &Widget, key: &str, v: serde_json::Value) -> std::io::Result<()> {
    change(|all| {
        for o in all.get_mut("widgets").and_then(|w| w.as_array_mut()).into_iter().flatten().filter(|o| o["uid"] == w.uid.as_str()) {
            o["settings"][key] = v.clone();
        }
    })
}

/// One setting of the dock.
pub fn put(key: &str, v: serde_json::Value) -> std::io::Result<()> {
    change(|all| { all.insert(key.into(), v); })
}
fn place_of(l: &[serde_json::Value], uid: &str) -> Option<usize> {
    l.iter().position(|w| w["uid"] == uid)
}
fn on_widgets(with: impl FnOnce(&mut Vec<serde_json::Value>)) -> std::io::Result<()> {
    change(|all| if let Some(l) = all.get_mut("widgets").and_then(|w| w.as_array_mut()) {
        with(l);
        let there = widgets(l, &serde_json::Value::Null);
        l.retain(|w| w["type"] != "pill" || there.iter().any(|t| w["uid"] == t.uid));
    })
}
/// Puts the widgets this dock shows in this order, each on its piece of glass.
pub fn save_order(now: &[(String, u8)]) -> std::io::Result<()> {
    on_widgets(|l| { keep_open(l, now); order(l, now) })
}
/// Those it doesn't know keep their places; and when the list is another one by now, everything stays.
fn order(l: &mut [serde_json::Value], now: &[(String, u8)]) {
    let seen = widgets(l, &serde_json::Value::Null);
    let at: Vec<usize> = (0..l.len()).filter(|i| seen.iter().any(|w| l[*i]["uid"] == w.uid)).collect();
    let mut old: Vec<_> = at.iter().map(|i| l[*i].clone()).collect();
    let new: Option<Vec<_>> = now.iter().map(|(uid, z)| {
        let mut w = old.swap_remove(place_of(&old, uid)?);
        w["zone"] = zone(*z);
        Some(w)
    }).collect();
    if let Some(new) = new.filter(|_| old.is_empty()) {
        at.into_iter().zip(new).for_each(|(i, w)| l[i] = w);
    }
}
/// The first three have names, as they had in Nimbus.
pub fn zone(z: u8) -> serde_json::Value {
    ["main", "middle", "right"].get(z as usize).map_or(z.into(), |n| (*n).into())
}
/// Puts the widgets on other pills.
fn on_pills(l: &mut [serde_json::Value], to: impl Fn(&Widget) -> u8) {
    let now: Vec<_> = widgets(l, &serde_json::Value::Null).iter().map(|w| (w.uid.clone(), to(w))).collect();
    order(l, &now);
}
/// One past the last is a pill of its own.
pub fn set_zone(uid: &str, z: u8) -> std::io::Result<()> {
    on_widgets(|l| on_pills(l, |w| if w.uid == uid { z } else { w.zone }))
}
/// This pill goes; what stood on it stands on the one beside it. An empty one just goes.
pub fn remove_pill(z: u8) -> std::io::Result<()> {
    on_widgets(|l| {
        let gone: Vec<_> = widgets(l, &serde_json::Value::Null).into_iter().filter(|w| w.zone == z && w.what == What::Pill).map(|w| w.uid).collect();
        l.retain(|w| !gone.iter().any(|g| w["uid"] == g.as_str()));
        if gone.is_empty() {
            on_pills(l, |w| if w.zone == z { if z == 0 { 1 } else { z - 1 } } else { w.zone });
        }
    })
}
pub fn remove_widget(uid: &str) -> std::io::Result<()> {
    on_widgets(|l| {
        let apps = l.iter().any(|w| w["uid"] == uid && w["type"] == "apps");
        l.retain(|w| w["uid"] != uid && !(apps && w["type"] == "open-apps"));
    })
}
/// On this pill; "pill" on the one past the last is a new one.
pub fn add_widget(kind: &str, look: &str, z: u8) -> std::io::Result<()> {
    on_widgets(|l| {
        on_pills(l, |w| w.zone);
        l.push(serde_json::json!({ "uid": format!("w{}", now_ms()), "type": kind, "settings": if look.is_empty() { serde_json::json!({}) } else { serde_json::json!({ "tileLook": look }) }, "zone": zone(z) }))
    })
}

/// With this number, where it stands in this order.
pub fn add_there(kind: &str, look: &str, uid: &str, now: &[(String, u8)]) -> std::io::Result<()> {
    on_widgets(|l| {
        l.push(serde_json::json!({ "uid": uid, "type": kind, "settings": if look.is_empty() { serde_json::json!({}) } else { serde_json::json!({ "tileLook": look }) }, "zone": zone(now.iter().find(|n| n.0 == uid).map_or(0, |n| n.1)) }));
        keep_open(l, now);
        order(l, now);
    })
}

// ---- the first start, and copies of the settings (src/main/store.js) ----
fn copies() -> Vec<PathBuf> {
    let mut l: Vec<PathBuf> = std::fs::read_dir(config_dir().join("backups")).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| saved_at(f).is_some()).collect();
    l.sort();
    l.reverse();
    l
}
/// 2026-12-26 09:05, from the name of a copy: config-20261226-090507.json.
fn saved_at(f: &std::path::Path) -> Option<String> {
    let n = f.file_name()?.to_str()?.strip_prefix("config-")?.strip_suffix(".json")?;
    let ok = n.len() == 15 && n.bytes().enumerate().all(|(i, b)| if i == 8 { b == b'-' } else { b.is_ascii_digit() });
    ok.then(|| format!("{}-{}-{} {}:{}", &n[..4], &n[4..6], &n[6..8], &n[9..11], &n[11..13]))
}
fn good(b: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(b).is_ok_and(|v| v["widgets"].is_array())
}
fn keep_copy() -> std::io::Result<()> {
    let now = std::fs::read(config_file())?;
    if !good(&now) || copies().first().and_then(|f| std::fs::read(f).ok()).is_some_and(|b| b == now) {
        return Ok(());
    }
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let dir = config_dir().join("backups");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(format!("config-{:04}{:02}{:02}-{:02}{:02}{:02}.json", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)), now)?;
    for old in copies().iter().skip(5) {
        std::fs::remove_file(old)?;
    }
    Ok(())
}
/// Before the dock is built: settings to begin with, a copy of good ones; damaged ones are put aside and the newest copy is used.
/// Whether it is the first start.
pub fn prepare() -> std::io::Result<bool> {
    let file = config_file();
    match std::fs::read(&file) {
        Ok(b) if good(&b) => return keep_copy().map(|_| false),
        // (there, but it can't be read now: nothing is written over it)
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        Err(_) => std::fs::create_dir_all(config_dir())?,
        Ok(_) => { std::fs::rename(&file, config_dir().join("config.json.damaged"))?; }
    }
    if let Some(b) = copies().iter().filter_map(|f| std::fs::read(f).ok()).find(|b| good(b)) {
        return std::fs::write(&file, b).map(|_| false);
    }
    let l: Vec<_> = ["weather", "system", "apps", "downloads", "nowplaying", "volume", "battery-ring", "tray", "clock"].iter().enumerate().map(|(i, kind)| {
        serde_json::json!({ "uid": format!("w{}", i + 1), "type": kind, "settings": if *kind == "apps" { serde_json::json!({ "showStart": true }) } else { serde_json::json!({}) } })
    }).collect();
    std::fs::write(&file, serde_json::to_vec_pretty(&serde_json::json!({ "version": 1, "widgets": l, "widgetData": {}, "pinned": [] }))?).map(|_| true)
}
/// The copies there are: their file, and what to call them.
pub fn backups() -> Vec<(String, String)> {
    copies().iter().filter_map(|f| {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(f).ok()?).ok()?;
        Some((f.file_name()?.to_str()?.to_string(), format!("{}  ·  {} widgets", saved_at(f)?, v["widgets"].as_array()?.len())))
    }).collect()
}
pub fn restore(name: &str) -> std::io::Result<()> {
    take(&std::fs::read(config_dir().join("backups").join(name))?)
}
/// These settings replace the ones now, of which a copy is kept.
fn take(b: &[u8]) -> std::io::Result<()> {
    if !good(b) {
        return Err(std::io::Error::other("these are no settings of Landing"));
    }
    keep_copy()?;
    let tmp = config_dir().join("config.json.rust-tmp");
    std::fs::write(&tmp, b)?;
    std::fs::rename(tmp, config_file())
}

// ---- starting with Windows ----
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// The name the dock always had there: the one before this one is replaced, so there are never two.
const RUN_NAME: PCWSTR = w!("app.nimbusdock");
fn me() -> String {
    format!("\"{}\"", std::env::current_exe().unwrap_or_default().display())
}
pub fn starts() -> bool {
    reg(RUN, RUN_NAME).eq_ignore_ascii_case(&me())
}
pub fn start_with_windows(on: bool) -> std::io::Result<()> {
    if crate::test("nofocus").is_some() {
        eprintln!("start with Windows: {on}");
        return Ok(());
    }
    let v: Vec<u16> = me().encode_utf16().chain([0]).collect();
    let r = unsafe { if on { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2) } else { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME) } };
    if r == ERROR_SUCCESS || (!on && r == ERROR_FILE_NOT_FOUND) { Ok(()) } else { Err(std::io::Error::from_raw_os_error(r.0 as i32)) }
}
/// An installed dock starts with Windows unless that was turned off. (One that is being worked on leaves it alone.)
pub fn keep_starting() {
    let v: serde_json::Value = std::fs::read(config_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if v["launchAtStartup"] != false && !me().contains("\\target\\") && !starts() {
        start_with_windows(true).unwrap_or_else(|e| eprintln!("start with Windows: {e}"));
    }
}

/// Nimbus's settings, as far as this dock knows them.
#[derive(Clone, PartialEq)]
pub struct Settings {
    pub widgets: Vec<Widget>,
    pub edge: Edge,
    pub size: f32,
    pub spacing: f32,
    /// How round the corners are; nothing: as the size has them.
    pub radius: Option<f32>,
    pub glass: f32,
    pub clock24: bool,
    pub magnify: bool,
    pub auto_hide: bool,
    pub hide_taskbar: bool,
    pub reserve: bool,
    pub start: bool,
    /// The island, cards for new files, sounds, and what to speak up about.
    pub island: bool,
    pub notes: bool,
    pub sounds: bool,
    /// Links to calendars.
    pub calendars: Vec<String>,
    pub alerts: Alerts,
    pub stand: Stand,
    /// Writing in black or in white; nothing: as the wallpaper asks for.
    pub ink: Option<bool>,
    pub tint: Tint,
    pub solid: bool,
    pub still: bool,
    /// Which screen, counted from the main one; which of SEARCH_KEYS; and Alt+Shift+D brings the keyboard to the dock.
    pub display: usize,
    pub search: usize,
    pub keys: bool,
    /// The Start button in white; else in Windows' own blue.
    pub start_white: bool,
    pub previews: bool,
    /// The windows of an app share one icon; and what a program says on its icon is shown.
    pub group: bool,
    pub badges: bool,
    pub pins: Vec<Pin>,
    pub line: Line,
}
/// Where the pills stand along the edge.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stand {
    Centre,
    Left,
    Right,
    Edges,
    Full,
}
pub const STANDS: [(&str, Stand); 5] = [("centre", Stand::Centre), ("left", Stand::Left), ("right", Stand::Right), ("edges", Stand::Edges), ("full", Stand::Full)];
/// Where the colour of switches and buttons comes from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tint {
    Blue,
    Wallpaper,
    Windows,
    Own(Color),
}
/// The keys that open Start's search.
pub const SEARCH_KEYS: [(&str, &str); 4] = [("ctrl-alt", "Ctrl Alt Space"), ("alt", "Alt Space"), ("ctrl-shift", "Ctrl Shift Space"), ("off", "Off")];
/// Animations are off here, whatever Windows says.
/// The dock stands at the left or right.
pub static SIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static STILL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Alerts {
    pub battery: bool,
    pub disk: bool,
    pub meeting: bool,
    pub cpu: bool,
}
/// The colour of every dividing line on the dock, and how much of it is seen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Line {
    /// Nothing: like the dock. Else a colour of its own, or the accent.
    pub color: Option<Option<Color>>,
    pub seen: f32,
}
fn line(v: &serde_json::Value) -> Line {
    // (before it was one look for all, each Divider kept its own: the first one set is the look)
    let own = || v["widgets"].as_array()?.iter().find(|w| w["type"] == "divider" && w["settings"].as_object().is_some_and(|s| !s.is_empty())).map(|w| &w["settings"]);
    let l = Some(&v["dividerLook"]).filter(|l| l.is_object()).or_else(own).unwrap_or(&serde_json::Value::Null);
    let color = match l["color"].as_str() {
        Some("accent") => Some(None),
        Some("custom") => l["custom"].as_str().and_then(Color::parse).map(Some),
        _ => None,
    };
    Line { color, seen: l["opacity"].as_f64().unwrap_or(100.0).clamp(0.0, 100.0) as f32 / 100.0 }
}
/// The whole file.
pub fn all() -> serde_json::Value {
    std::fs::read(config_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
pub fn settings() -> Settings {
    let v = all();
    let num = |k: &str, d: f64, lo: f64, hi: f64| v[k].as_f64().unwrap_or(d).clamp(lo, hi) as f32;
    let yes = |k: &str, d: bool| v[k].as_bool().unwrap_or(d);
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let text = |p: &serde_json::Value, k: &str| p[k].as_str().unwrap_or_default().to_string();
    let edge = Edge::named(v["edge"].as_str());
    SIDE.store(edge.side(), std::sync::atomic::Ordering::Relaxed);
    let mut widgets = with_open(widgets(&list("widgets"), &v["widgetData"]));
    if edge.side() {
        widgets.iter_mut().filter(|w| w.what != What::Media).for_each(|w| w.num = w.under);
    }
    Settings {
        widgets,
        edge,
        size: num("size", 100.0, 70.0, 115.0),
        spacing: num("spacing", 100.0, 40.0, 150.0) / 100.0,
        radius: v["radius"].as_f64().map(|r| r.clamp(4.0, 39.0) as f32),
        glass: num("glass", 80.0, 0.0, 100.0),
        clock24: yes("clock24", false),
        magnify: yes("magnify", true),
        auto_hide: yes("autoHide", false),
        hide_taskbar: yes("hideTaskbar", true),
        reserve: yes("reserveSpace", true),
        island: yes("island", true),
        notes: yes("notes", true),
        sounds: yes("sounds", false),
        calendars: list("calendars").iter().filter_map(|u| u.as_str()).filter(|u| !u.is_empty()).map(String::from).collect(),
        alerts: { let a = |k: &str| v["alerts"][k].as_bool().unwrap_or(true); Alerts { battery: a("battery"), disk: a("disk"), meeting: a("meeting"), cpu: a("cpu") } },
        stand: STANDS.iter().find(|s| v["stand"] == s.0).map_or(Stand::Centre, |s| s.1),
        ink: match v["ink"].as_str() { Some("dark") => Some(false), Some("light") => Some(true), _ => None },
        tint: match v["tint"].as_str() { Some("wallpaper") => Tint::Wallpaper, Some("windows") => Tint::Windows, Some(s) => Color::parse(s).map_or(Tint::Blue, Tint::Own), _ => Tint::Blue },
        solid: v["reduceTransparency"] == "on",
        still: v["reduceMotion"] == "on",
        display: v["display"].as_u64().unwrap_or(0) as usize,
        search: SEARCH_KEYS.iter().position(|k| v["searchKeys"] == k.0).unwrap_or(0),
        keys: yes("focusKeys", true),
        previews: !list("widgets").iter().any(|w| w["type"] == "apps" && w["settings"]["previews"] == false),
        group: !list("widgets").iter().any(|w| w["type"] == "apps" && w["settings"]["group"] == false),
        badges: !list("widgets").iter().any(|w| w["type"] == "apps" && w["settings"]["badges"] == false),
        start_white: list("widgets").iter().any(|w| w["type"] == "apps" && w["settings"]["startLogo"] == "white"),
        start: list("widgets").iter().any(|w| w["type"] == "apps" && w["settings"]["showStart"] == true),
        pins: list("pinned").iter().map(|p| {
            let (target, exe) = (text(p, "target"), text(p, "exe"));
            Pin { name: text(p, "name"), exe: if exe.is_empty() { target.clone() } else { exe }, target, open: p["open"] == true }
        }).filter(|p| can_launch(&p.target)).collect(),
        line: line(&v),
    }
}
pub fn save_pins(pins: &[Pin]) -> std::io::Result<()> {
    change(|all| {
        all.insert("pinned".into(), pins.iter().map(|p| serde_json::json!({ "name": p.name, "target": p.target, "exe": p.exe, "open": p.open })).collect());
    })
}

pub fn save_start_logo(white: bool) -> std::io::Result<()> {
    change(|all| {
        for w in all.get_mut("widgets").and_then(|w| w.as_array_mut()).into_iter().flatten().filter(|w| w["type"] == "apps") {
            w["settings"]["startLogo"] = if white { "white" } else { "blue" }.into();
        }
    })
}
/// The apps pinned to Start, by their id in Windows' list; nothing until the user changes them.
pub fn start_pins() -> Option<Vec<String>> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(config_file()).ok()?).ok()?;
    Some(v["startPins"].as_array()?.iter().filter_map(|p| p.as_str()).map(String::from).collect())
}
pub fn save_start_pins(ids: &[String]) -> std::io::Result<()> {
    change(|all| { all.insert("startPins".into(), ids.into()); })
}

/// The calendar's own events, kept with the Clock widget.
#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub id: serde_json::Value,
    pub title: String,
    /// 2026-12-26, and 09:30 or nothing.
    pub date: String,
    pub time: String,
    /// The calendar behind a link that it is from; nothing: the user's own.
    pub cal: String,
}
pub struct Events {
    pub uid: String,
    pub list: Vec<Event>,
}
fn read_events(v: &serde_json::Value) -> Vec<Event> {
    let text = |e: &serde_json::Value, k: &str| e[k].as_str().unwrap_or_default().to_string();
    v.as_array().into_iter().flatten().map(|e| Event { id: e["id"].clone(), title: text(e, "title"), date: text(e, "date"), time: text(e, "time"), cal: String::new() }).collect()
}
/// The user's own, then those of the calendar links.
pub fn events() -> Events {
    let v: serde_json::Value = std::fs::read(config_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let uid = v["widgets"].as_array().into_iter().flatten().find(|w| w["type"] == "clock").and_then(|w| w["uid"].as_str()).unwrap_or_default().to_string();
    let mut list = read_events(&v["widgetData"][&uid]["events"]);
    list.extend(crate::ics::list());
    Events { list, uid }
}
/// Changes the events as they are in the file now; returns them.
pub fn save_events(uid: &str, with: impl FnOnce(&mut Vec<Event>)) -> std::io::Result<Vec<Event>> {
    if uid.is_empty() {
        return Err(std::io::Error::other("There is no Clock widget to keep it with"));
    }
    let mut list = Vec::new();
    change(|all| {
        let data = all.entry("widgetData").or_insert_with(|| serde_json::json!({}));
        list = read_events(&data[uid]["events"]);
        with(&mut list);
        data[uid]["events"] = list.iter().map(|e| serde_json::json!({ "id": e.id, "title": e.title, "date": e.date, "time": e.time })).collect();
    })?;
    Ok(list)
}
pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Changes Nimbus's settings file; everything `with` doesn't touch stays as it is. A copy of the file from before this
/// dock's first change is kept beside it.
pub fn change(with: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) -> std::io::Result<()> {
    let file = config_file();
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file)?)?;
    with(v.as_object_mut().ok_or_else(|| std::io::Error::other("the settings file is damaged"))?);
    let kept = config_dir().join("config.before-rust.json");
    if !kept.exists() {
        std::fs::copy(&file, kept)?;
    }
    let tmp = config_dir().join("config.json.rust-tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&v)?)?;
    // (antivirus or the indexer can hold the file for a moment)
    for _ in 0..5 {
        if std::fs::rename(&tmp, &file).is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    std::fs::rename(&tmp, &file)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn another_order() {
        let l = serde_json::json!([{ "uid": "a", "type": "weather", "settings": { "city": "x" } }, { "uid": "x", "type": "unknown" }, { "uid": "b", "type": "apps" }, { "uid": "c", "type": "clock", "zone": "right" }]);
        let after = |now: &[(&str, u8)]| {
            let mut l = l.as_array().unwrap().clone();
            order(&mut l, &now.iter().map(|(u, z)| (u.to_string(), *z)).collect::<Vec<_>>());
            assert_eq!((l.len(), &l[1]["uid"]), (4, &serde_json::json!("x")));
            assert!(l.iter().any(|w| w["settings"]["city"] == "x"));
            widgets(&l, &Default::default()).iter().map(|w| format!("{}{}", w.uid, w.zone)).collect::<String>()
        };
        assert_eq!([after(&[("b", 0), ("a", 0), ("c", 1)]), after(&[("b", 0), ("c", 1), ("a", 1)]), after(&[("c", 0), ("a", 0), ("b", 0)]), after(&[("c", 3), ("a", 1), ("b", 5)])], ["b0a0c1", "b0c1a1", "c0a0b0", "a0c1b2"].map(String::from));
        // (one is gone, one is new: nothing changes)
        assert_eq!([after(&[("b", 0), ("a", 0)]), after(&[("b", 0), ("a", 0), ("c", 2), ("d", 2)])], ["a0b0c1", "a0b0c1"].map(String::from));
    }
    #[test]
    fn names_of_copies() {
        let at = |n: &str| saved_at(std::path::Path::new(n));
        assert_eq!(at("C:\\x\\config-20261226-090507.json").as_deref(), Some("2026-12-26 09:05"));
        assert_eq!((at("config-2026122é-09050.json"), at("config.before-rust.json"), at("config-20261226_090507.json")), (None, None, None));
    }
    #[test]
    fn widgets_in_their_order() {
        let l: serde_json::Value = serde_json::json!([
            { "type": "clock", "zone": "right" }, { "type": "weather" }, { "type": "system", "settings": { "look": "dots", "num": true, "barNum": false } }, { "type": "apps" }, { "type": "volume" }, { "type": "apps" },
            { "type": "battery-ring", "settings": { "look": "dots" } }, { "type": "battery" }, {},
        ]);
        let l: Vec<_> = widgets(l.as_array().unwrap(), &Default::default()).iter().map(|w| (w.what, w.zone, w.num)).collect();
        assert_eq!(l, [(What::Weather, 0, true), (What::System, 0, false), (What::Apps, 0, false), (What::Volume, 0, false), (What::Battery, 0, false), (What::Battery, 0, true), (What::Clock, 1, false)]);
        // an empty pill stands only while nothing else does there
        let l = serde_json::json!([{ "type": "clock" }, { "type": "pill", "zone": 4 }, { "type": "pill", "zone": 7 }, { "type": "pill" }, { "type": "volume", "zone": 7 }, { "type": "pill", "zone": 4 }]);
        let l: Vec<_> = widgets(l.as_array().unwrap(), &Default::default()).iter().map(|w| (w.what, w.zone)).collect();
        assert_eq!(l, [(What::Clock, 0), (What::Pill, 1), (What::Volume, 2)]);
        assert_eq!(widgets(&[], &Default::default()).len(), 2);
        // the open apps: beside the pinned ones, or where they were put
        let what = |l: &[serde_json::Value]| with_open(widgets(l, &Default::default())).iter().map(|w| (w.what, w.zone)).collect::<Vec<_>>();
        let mut l = vec![serde_json::json!({ "uid": "a", "type": "apps", "zone": 1 }), serde_json::json!({ "uid": "c", "type": "clock" })];
        assert_eq!(what(&l), [(What::Clock, 0), (What::Apps, 1), (What::Open, 1)]);
        let now = [("open", 0), ("c", 0), ("a", 1)].map(|(u, z)| (u.to_string(), z));
        keep_open(&mut l, &now);
        order(&mut l, &now);
        assert_eq!(what(&l), [(What::Open, 0), (What::Clock, 0), (What::Apps, 1)]);
        let look = |v: serde_json::Value| { let l = line(&v); (l.color.map(|c| c.map(|c| c.hex())), l.seen) };
        assert_eq!(look(serde_json::json!({})), (None, 1.0));
        assert_eq!(look(serde_json::json!({ "dividerLook": { "color": "accent", "opacity": 40 } })), (Some(None), 0.4));
        assert_eq!(look(serde_json::json!({ "widgets": [{ "type": "divider" }, { "type": "divider", "settings": { "color": "custom", "custom": "#ff8000" } }] })), (Some(Some("#ff8000".into())), 1.0));
    }
    /// Alone, for it moves this process to a desktop (and so a clipboard) of its own: `cargo test clipboard -- --ignored`
    #[test]
    #[ignore]
    fn clipboard() {
        use windows::Win32::System::StationsAndDesktops::*;
        unsafe {
            let own = CreateWindowStationW(None, 0, 0x37f, None).unwrap();
            SetProcessWindowStation(own).unwrap();
            let desk = CreateDesktopW(w!("test"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            let read = |what: windows::Win32::System::Ole::CLIPBOARD_FORMAT| {
                OpenClipboard(None).unwrap();
                let h = GetClipboardData(what.0 as u32).unwrap();
                let drop = HDROP(h.0);
                let mut b = [0u16; 300];
                let said = if what == CF_HDROP { DragQueryFileW(drop, 0, Some(&mut b)); assert_eq!(DragQueryFileW(drop, u32::MAX, None), 1); PCWSTR(b.as_ptr()).to_string() } else { PCWSTR(h.0 as _).to_string() };
                CloseClipboard().unwrap();
                said.unwrap()
            };
            copy_text("1024.5 é").unwrap();
            assert_eq!(read(CF_UNICODETEXT), "1024.5 é");
            copy_files(&["C:\\Windows\\Ü n.txt".into()], false).unwrap();
            assert_eq!(read(CF_HDROP), "C:\\Windows\\Ü n.txt");
            let two = vec!["C:\\a b.txt".to_string(), "D:\\é".to_string()];
            copy_files(&two, true).unwrap();
            assert_eq!(copied_files(), (two, true));
        }
    }
    #[test]
    fn pins_are_saved_and_nothing_else_changes() {
        let dir = std::env::temp_dir().join(format!("nimbus-rust-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("NIMBUS_DIR", &dir);
        let before = r#"{"size":80,"glass":100,"secretsEnc":"AbC+/=","widgets":[{"uid":"a","type":"apps","settings":{"showStart":true}}],"x":{"y":[1.5,null]},"pinned":[]}"#;
        std::fs::write(dir.join("config.json"), before).unwrap();
        let pins = [Pin { name: "Notepad".into(), target: r"C:\Windows\notepad.exe".into(), exe: r"C:\Windows\notepad.exe".into(), open: true }];
        save_pins(&pins).unwrap();
        let mut now: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("config.json")).unwrap()).unwrap();
        let s = settings();
        assert!(s.pins == pins && s.start && s.size == 80.0);
        now["pinned"] = serde_json::json!([]);
        assert_eq!(now, serde_json::from_str::<serde_json::Value>(before).unwrap());
        assert_eq!(std::fs::read_to_string(dir.join("config.before-rust.json")).unwrap(), before);
        // the Start button: blue, or white
        assert!(!s.start_white);
        save_start_logo(true).unwrap();
        assert!(settings().start_white && settings().start && settings().pins == pins);
        save_start_logo(false).unwrap();
        // Start's own pins: none until the first change
        assert_eq!(start_pins(), None);
        save_start_pins(&["Chrome".into()]).unwrap();
        assert!(start_pins().unwrap() == ["Chrome"] && settings() == s);
        // events: added to the clock's own data, one taken away again
        let clock = r#"{"widgets":[{"uid":"k","type":"clock"}],"calendars":["https://a.b/c.ics"],"widgetData":{"k":{"events":[{"id":5,"title":"Old","date":"2026-01-02","time":""}],"other":1},"z":[2]}}"#;
        std::fs::write(dir.join("config.json"), clock).unwrap();
        let e = events();
        assert!(e.uid == "k" && e.list.len() == 1);
        let new = Event { id: 7.into(), title: "Tea".into(), date: "2026-12-26".into(), time: "16:00".into(), cal: String::new() };
        assert_eq!(save_events("k", |l| l.push(new.clone())).unwrap()[1], new);
        save_events("k", |l| l.retain(|e| e.id != 7)).unwrap();
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&std::fs::read(dir.join("config.json")).unwrap()).unwrap(), serde_json::from_str::<serde_json::Value>(clock).unwrap());
        assert!(save_events("", |_| ()).is_err());
        // a damaged file is left alone
        std::fs::write(dir.join("config.json"), "{ oops").unwrap();
        assert!(save_pins(&pins).is_err() && std::fs::read_to_string(dir.join("config.json")).unwrap() == "{ oops");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn files_move_and_nothing_is_lost() {
        let d = std::env::temp_dir().join("landing-files-test");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("into")).unwrap();
        let put = |n: &str, s: &str| std::fs::write(d.join(n), s).unwrap();
        (put("a.txt", "one"), put("b.txt", "two"), put("into/a.txt", "old"));
        // renaming: never over another, never outside, only the case is fine
        assert!(rename(&d.join("a.txt"), "B.TXT").is_err() && rename(&d.join("a.txt"), "..\\x").is_err() && rename(&d.join("a.txt"), "x. ").is_err() && rename(&d.join("a.txt"), "").is_err());
        assert_eq!(rename(&d.join("a.txt"), "A.txt").unwrap(), d.join("A.txt"));
        let all = |n: &str| d.join(n).to_string_lossy().replace('/', "\\");
        paste(&all("into"), &[all("A.txt")], false).unwrap();
        paste(&all("into"), &[all("b.txt")], true).unwrap();
        let read = |n: &str| std::fs::read_to_string(d.join(n)).unwrap_or_default();
        assert_eq!((read("into/a.txt").as_str(), read("A.txt").as_str(), read("into/b.txt").as_str(), d.join("b.txt").exists()), ("old", "one", "two", false));
        assert_eq!(std::fs::read_dir(d.join("into")).unwrap().count(), 3);
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn a_picture_being_written() {
        use std::io::Write;
        let f = std::env::temp_dir().join("landing-busy-test");
        assert!(!busy(&f)); // (none at all: a plain colour)
        let mut w = std::fs::File::create(&f).unwrap();
        w.write_all(b"half").unwrap();
        assert!(busy(&f));
        drop(w);
        assert!(!busy(&f));
        std::fs::remove_file(&f).unwrap();
    }
    #[test]
    fn only_apps_on_this_pc_start() {
        for good in [r"C:\Windows\notepad.exe", r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", r"D:\a b\c.lnk"] {
            assert!(can_launch(good), "{good}");
        }
        for bad in ["", "notepad.exe", r"\\server\x.exe", r"C:\x.bat", "https://a.b/x.exe", r"shell:AppsFolder\a b", r"C:\x.exe /c"] {
            assert!(!can_launch(bad), "{bad}");
        }
    }
}
