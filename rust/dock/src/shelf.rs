//! What Start can open: the apps Windows knows, the newest files, Windows' settings pages; and finding them by name.
//! Everything slow happens beside the dock and comes back as news.
use crate::kit::Icon;
use crate::win;
use smooth_compose::Bitmap;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{FoldStringW, MAP_COMPOSITE};
use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
use windows::Win32::Storage::EnhancedStorage::{PKEY_DateModified, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath, PKEY_Size};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, PeekMessageW, PostMessageW, MSG, PM_REMOVE, WM_APP};

/// Something was found; the dock looks.
pub const WM_NEWS: u32 = WM_APP + 2;
/// As many files as are looked through, at most.
const MANY: usize = 30_000;
/// As many of one folder as are shown.
const FULL: usize = 400;

pub struct App {
    /// What Windows' own app list knows it by; and the program behind it, when it is an ordinary one.
    pub id: String,
    pub name: String,
    key: String,
    pub exe: String,
    pub args: String,
}
impl App {
    pub fn target(&self) -> String {
        format!("shell:AppsFolder\\{}", self.id)
    }
    /// As the dock pins it: the program itself, or for a Store app (or one started with words of its own) its entry.
    pub fn pin(&self) -> win::Pin {
        let target = if self.exe.is_empty() || !self.args.is_empty() { self.target() } else { self.exe.clone() };
        win::Pin { name: self.name.clone(), exe: target.clone(), target, open: true }
    }
    /// The letter it stands under.
    pub fn letter(&self) -> char {
        self.key.chars().next().filter(|c| c.is_alphabetic()).and_then(|c| c.to_uppercase().next()).unwrap_or('#')
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct File {
    pub path: PathBuf,
    pub name: String,
    key: String,
    pub icon: Icon,
    pub when: u64,
    /// Not of a folder.
    pub size: Option<u64>,
}
impl File {
    /// What its picture is known by: another one when the file was changed. (No path has a "?" in it.)
    pub fn seen(&self) -> String {
        format!("?{}?{}", self.path.display(), self.when)
    }
}
/// What is in a folder, as it was when that was last changed.
pub struct Folder {
    pub path: PathBuf,
    stamp: Option<SystemTime>,
    /// Nothing: it can't be opened.
    pub files: Option<Vec<File>>,
    /// How many more there are.
    pub more: usize,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    App(usize),
    Page(usize),
    File(usize),
    /// Something the words ask for (words.rs).
    Say(usize),
    Web,
}
enum News {
    Apps(Vec<App>),
    Recent(Vec<File>),
    All(Vec<File>),
    /// What one of this money is worth in the others; nothing: it couldn't be asked.
    Rates(String, Option<serde_json::Value>),
    Icons(Vec<(String, Option<(u32, u32, Vec<u8>)>)>),
    Look(PathBuf, Option<u64>, Option<(u32, u32, Vec<u8>)>, Option<String>),
    Folder(Folder),
}
/// What is known about the file that is looked at.
pub struct Look {
    path: PathBuf,
    pub size: Option<u64>,
    pub picture: Option<Rc<Bitmap>>,
    /// How a text begins.
    pub words: Option<String>,
    /// It has been read, picture or not.
    pub done: bool,
}
type Job = Box<dyn FnOnce(&dyn Fn(News)) + Send>;
pub struct Shelf {
    /// Asked for (nothing yet), and what came, with when.
    rates: Vec<(String, Instant, Option<Option<serde_json::Value>>)>,
    pub apps: Vec<App>,
    pub loaded: bool,
    pub recent: Vec<File>,
    /// Every file in the user's folders; read when the first letter is typed, let go when Start closes.
    all: Option<Vec<File>>,
    walking: bool,
    /// The apps pinned to Start, by id.
    pub pins: Vec<String>,
    pub user: String,
    icons: HashMap<String, Option<Rc<Bitmap>>>,
    want: RefCell<Vec<String>>,
    pub look: Option<Look>,
    pub folder: Option<Folder>,
    /// Which look is the newest: the ones before it are not worth reading any more.
    turn: Arc<AtomicUsize>,
    /// The one that reads apps and icons while Start is open.
    reader: Option<Sender<Job>>,
    dock: isize,
    tx: Sender<News>,
    rx: Receiver<News>,
}

/// The first part of a file, if that is text.
fn words(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut b = Vec::new();
    std::fs::File::open(path).ok()?.take(6000).read_to_end(&mut b).ok()?;
    let s = String::from_utf8_lossy(&b);
    // (the cut can go through the middle of a letter)
    let s = s.trim_start_matches('\u{feff}').trim_end_matches('\u{fffd}').replace('\t', "    ");
    (!s.contains(['\0', '\u{fffd}']) && !s.trim().is_empty()).then_some(s)
}
/// Lower case and without accents, so "e" finds "é".
pub fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.trim().to_ascii_lowercase();
    }
    let from: Vec<u16> = s.trim().encode_utf16().collect();
    let mut to = vec![0u16; from.len() * 4 + 8];
    let n = unsafe { FoldStringW(MAP_COMPOSITE, &from, Some(&mut to)) }.max(0) as usize;
    let whole = if n == 0 { s.trim().to_string() } else { String::from_utf16_lossy(&to[..n]) };
    whole.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).flat_map(char::to_lowercase).collect()
}
/// How well a name fits what was typed: 4 is the name itself, 0 is not at all.
fn rank(key: &str, q: &str) -> u8 {
    if key == q {
        4
    } else if key.starts_with(q) {
        3
    } else if q.split_whitespace().all(|w| key.split(|c: char| !c.is_alphanumeric()).any(|k| k.starts_with(w))) {
        2
    } else if q.chars().count() > 2 && key.contains(q) {
        1
    } else {
        0
    }
}

/// Windows' settings pages: name, address, other words for it.
pub const PAGES: [(&str, &str, &str); 48] = [
    ("Display", "display", "screen monitor resolution scale brightness"),
    ("Night light", "nightlight", "blue light warm"),
    ("Sound", "sound", "audio volume speaker microphone output input"),
    ("Notifications", "notifications", "disturb quiet banners"),
    ("Focus", "quiethours", "disturb quiet concentrate"),
    ("Power and battery", "powersleep", "sleep screen timeout energy saver"),
    ("Battery saver", "batterysaver", "energy"),
    ("Storage", "storagesense", "disk space clean up drive"),
    ("Multitasking", "multitasking", "snap windows alt tab desktops"),
    ("Clipboard", "clipboard", "copy paste history"),
    ("Remote Desktop", "remotedesktop", "rdp"),
    ("About this PC", "about", "device name specifications version system ram processor"),
    ("Bluetooth and devices", "bluetooth", "pair headphones mouse"),
    ("Printers and scanners", "printers", "print"),
    ("Mouse", "mousetouchpad", "pointer speed scroll"),
    ("Touchpad", "devices-touchpad", "gestures scroll"),
    ("Keyboard and typing", "typing", "autocorrect emoji"),
    ("USB", "usb", ""),
    ("AutoPlay", "autoplay", "usb drive"),
    ("Wi-Fi", "network-wifi", "wifi wireless internet network"),
    ("Ethernet", "network-ethernet", "cable internet network"),
    ("VPN", "network-vpn", "network"),
    ("Mobile hotspot", "network-mobilehotspot", "share internet tethering"),
    ("Airplane mode", "network-airplanemode", "flight"),
    ("Proxy", "network-proxy", "network"),
    ("Network status", "network-status", "internet data usage"),
    ("Background", "personalization-background", "wallpaper desktop picture"),
    ("Colors", "personalization-colors", "dark mode light mode accent theme"),
    ("Themes", "themes", "desktop icons cursor"),
    ("Lock screen", "lockscreen", "screen saver"),
    ("Taskbar", "taskbar", "tray icons"),
    ("Fonts", "fonts", "typeface"),
    ("Installed apps", "appsfeatures", "uninstall remove programs"),
    ("Default apps", "defaultapps", "browser open with"),
    ("Startup apps", "startupapps", "autostart boot"),
    ("Optional features", "optionalfeatures", "windows features"),
    ("Your info", "yourinfo", "account picture"),
    ("Sign-in options", "signinoptions", "password pin fingerprint face hello"),
    ("Email and accounts", "emailandaccounts", ""),
    ("Date and time", "dateandtime", "clock time zone"),
    ("Language and region", "regionlanguage", "keyboard layout country format"),
    ("Game Mode", "gaming-gamemode", "gaming performance"),
    ("Text size", "easeofaccess-display", "accessibility bigger larger"),
    ("Magnifier", "easeofaccess-magnifier", "zoom accessibility"),
    ("Camera privacy", "privacy-webcam", "webcam permission"),
    ("Microphone privacy", "privacy-microphone", "permission"),
    ("Windows Security", "windowsdefender", "antivirus defender firewall virus"),
    ("Windows Update", "windowsupdate", "check for updates upgrade"),
];
/// Pinned until the user pins their own: those of these that are there (308… is Firefox; after `_` anything may follow).
const FIRST: [&str; 11] = [
    "Microsoft.Windows.Explorer", "Chrome", "MSEdge", "308046B0AF4A39CB", "windows.immersivecontrolpanel_", "Microsoft.WindowsStore_", "Microsoft.WindowsNotepad_", "Microsoft.WindowsCalculator_",
    "Microsoft.WindowsTerminal_", "Microsoft.ScreenSketch_", "Microsoft.Paint_",
];

fn text(p: Result<PWSTR>) -> String {
    p.map_or(String::new(), |p| unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    })
}
/// The apps pinned to Start: the user's own, or those most people want.
fn pins(apps: &[App]) -> Vec<String> {
    win::start_pins().unwrap_or_else(|| FIRST.iter().filter_map(|f| apps.iter().find(|a| if f.ends_with('_') { a.id.starts_with(f) } else { a.id == *f })).map(|a| a.id.clone()).take(8).collect())
}
fn icon(id: &str, size: i32) -> Option<crate::recents::Pixels> {
    win::pixels(&format!("shell:AppsFolder\\{id}"), size, SIIGBF_ICONONLY).ok()
}
/// The apps in Windows' own list, by name. Left out: links to web pages, manuals and uninstallers.
fn apps() -> Result<Vec<App>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut out = Vec::new();
        loop {
            let mut one = [None];
            if list.Next(&mut one, None).is_err() {
                break;
            }
            let Some(i) = one[0].take() else { break };
            let i: IShellItem2 = i.cast()?;
            let (name, id) = (text(i.GetDisplayName(SIGDN_NORMALDISPLAY)), text(i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)));
            let (exe, args) = (text(i.GetString(&PKEY_Link_TargetParsingPath)), text(i.GetString(&PKEY_Link_Arguments)));
            let key = fold(&name);
            if !name.is_empty() && !id.is_empty() && is_app(&key, &id, &exe) {
                out.push(App { id, key, name, exe, args });
            }
        }
        out.sort_by(|a, b| (a.letter() != '#', &a.key).cmp(&(b.letter() != '#', &b.key)));
        out.dedup_by(|b, a| a.key == b.key);
        Ok(out)
    }
}
fn is_app(key: &str, id: &str, exe: &str) -> bool {
    let (id, exe) = (id.to_lowercase(), exe.to_lowercase());
    id.contains('!') || !(id.starts_with("http") || [".html", ".htm", ".txt", ".pdf", ".chm", ".url", ".rtf"].iter().any(|e| exe.ends_with(e)) || ["uninstall", "readme", "help", "website", "documentation"].iter().any(|w| key.contains(w)))
}

fn icon_of(name: &str) -> Icon {
    let end = name.rsplit_once('.').map_or(String::new(), |e| e.1.to_lowercase());
    match end.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "avif" | "ico" | "heic" | "svg" => Icon::Image,
        "mp4" | "m4v" | "webm" | "mov" | "mkv" | "avi" => Icon::Video,
        "mp3" | "wav" | "ogg" | "m4a" | "aac" | "flac" | "opus" => Icon::Music,
        "pdf" | "txt" | "md" | "doc" | "docx" | "rtf" | "odt" | "xls" | "xlsx" | "csv" | "ppt" | "pptx" | "json" | "log" => Icon::Text,
        _ => Icon::File,
    }
}
/// Not a file to show: still downloading, a system file, yt-dlp's working files (as in files.js).
pub fn is_junk(name: &str) -> bool {
    let n = name.to_lowercase();
    let parts: Vec<&str> = n.rsplit('.').collect();
    let working = n.contains("].") && parts.len() > 2 && (parts[1] == "temp" || parts[1].strip_prefix('f').is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit() || c == '-')));
    n.starts_with('.') || n.starts_with("~$") || n == "desktop.ini" || n == "thumbs.db" || n.contains(".part-frag") || working || (parts.len() > 1 && ["crdownload", "part", "partial", "opdownload", "tmp", "download", "ytdl"].contains(&parts[0]))
}
fn ms(t: std::io::Result<SystemTime>) -> u64 {
    t.ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}
/// Where new files come: Downloads (0), screenshots (1) and recordings (2).
pub fn homes() -> Vec<(usize, PathBuf)> {
    if let Some(d) = std::env::var_os("NIMBUS_FILES").map(PathBuf::from) {
        let shots = d.join("Screenshots");
        return [(0, d), (1, shots)].into_iter().filter(|h| h.1.is_dir()).collect();
    }
    let all = [(0, FOLDERID_Downloads, ""), (1, FOLDERID_Pictures, "Screenshots"), (2, FOLDERID_Videos, "Screen Recordings"), (2, FOLDERID_Videos, "Captures")];
    all.into_iter().flat_map(|(n, id, under)| folders(&[id], &[under]).into_iter().map(move |p| (n, p))).collect()
}
/// These folders of the user. (NIMBUS_FILES: one other folder instead, for tests.)
fn folders(ids: &[GUID], under: &[&str]) -> Vec<PathBuf> {
    if let Some(d) = std::env::var_os("NIMBUS_FILES") {
        return vec![d.into()];
    }
    ids.iter().zip(under).map(|(id, under)| PathBuf::from(text(unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) })).join(under)).filter(|p| p.is_absolute() && p.is_dir()).collect()
}
/// What is in an archive, or in a folder of one: Windows itself opens ZIP, RAR, 7z and tar.
fn packed(dir: &Path) -> Result<Vec<File>> {
    use windows::Win32::System::SystemServices::SFGAO_FOLDER;
    const FOLDER: windows::Win32::System::SystemServices::SFGAO_FLAGS = SFGAO_FOLDER;
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(dir), None)?;
        let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut out = Vec::new();
        loop {
            let mut one = [None];
            if list.Next(&mut one, None).is_err() || out.len() >= MANY {
                break;
            }
            let Some(i) = one[0].take() else { break };
            let i: IShellItem2 = i.cast()?;
            let name = text(i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING));
            let dir_ = i.GetAttributes(FOLDER).is_ok_and(|a| a & FOLDER == FOLDER) && icon_of(&name) == Icon::File;
            let when = i.GetFileTime(&PKEY_DateModified).map_or(0, |t| (((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) / 10_000).saturating_sub(11_644_473_600_000));
            out.push(File { path: dir.join(&name), key: fold(&name), icon: if dir_ { Icon::Folder } else { icon_of(&name) }, name, when, size: (!dir_).then(|| i.GetUInt64(&PKEY_Size).unwrap_or(0)) });
        }
        Ok(out)
    }
}
/// Adds what is in `dir`, and in the folders under it down to `deep`.
pub fn walk(dir: &Path, deep: u32, out: &mut Vec<File>) {
    use std::os::windows::fs::MetadataExt;
    let mut under = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (Ok(m), name) = (e.metadata(), e.file_name().to_string_lossy().into_owned()) else { continue };
        // (hidden ones, and shortcuts to other folders, are left alone)
        if m.file_attributes() & 2 != 0 || m.file_type().is_symlink() || is_junk(&name) || name == "node_modules" {
            continue;
        }
        if out.len() >= MANY {
            return;
        }
        if m.is_dir() {
            under.push(e.path());
        }
        out.push(File { path: e.path(), key: fold(&name), icon: if m.is_dir() { Icon::Folder } else { icon_of(&name) }, name, when: ms(m.modified()).max(ms(m.created())), size: m.is_file().then(|| m.len()) });
    }
    if deep > 0 {
        under.iter().for_each(|d| walk(d, deep - 1, out));
    }
}
/// The newest things in Downloads and among the screenshots and recordings (recents() in files.js).
fn recent() -> Vec<File> {
    let mut out = Vec::new();
    homes().iter().for_each(|h| walk(&h.1, 0, &mut out));
    out.sort_by_key(|f| std::cmp::Reverse(f.when));
    out.truncate(12);
    out
}
fn user() -> String {
    let mut b = [0u16; 256];
    let mut n = b.len() as u32;
    let full = unsafe { GetUserNameExW(NameDisplay, Some(PWSTR(b.as_mut_ptr())), &mut n) };
    Some(String::from_utf16_lossy(&b[..n.min(256) as usize])).filter(|s| full && !s.trim().is_empty()).or(std::env::var("USERNAME").ok()).unwrap_or_default()
}

impl Shelf {
    pub fn new(dock: HWND) -> Shelf {
        let (tx, rx) = channel();
        Shelf { rates: vec![], apps: vec![], loaded: false, recent: vec![], all: None, walking: false, pins: vec![], user: user(), icons: HashMap::new(), want: RefCell::default(), look: None, folder: None, turn: Arc::default(), reader: None, dock: dock.0 as isize, tx, rx }
    }
    /// Runs these beside the dock, one after the other, until there can be no more of them.
    fn beside(&self, jobs: Receiver<Job>) {
        let (tx, dock) = (self.tx.clone(), self.dock);
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let say = |n| {
                if tx.send(n).is_ok() {
                    let _ = PostMessageW(Some(win::hwnd(dock)), WM_NEWS, WPARAM(0), LPARAM(0));
                }
            };
            loop {
                match jobs.recv_timeout(Duration::from_millis(200)) {
                    Ok(job) => job(&say),
                    // (other programs' messages to everyone must not wait for it)
                    Err(RecvTimeoutError::Timeout) => { let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } }
                    Err(_) => break,
                }
            }
            CoUninitialize();
        });
    }
    fn read(&mut self, job: impl FnOnce(&dyn Fn(News)) + Send + 'static) {
        if self.reader.is_none() {
            let (jobs, rx) = channel();
            self.beside(rx);
            self.reader = Some(jobs);
        }
        let _ = self.reader.as_ref().map(|r| r.send(Box::new(job)));
    }
    /// Start opens: what it shows is read again (what is known already shows at once).
    pub fn load(&mut self) {
        self.read(|say| {
            say(News::Recent(recent()));
            say(News::Apps(apps().unwrap_or_else(|e| { eprintln!("apps: {e}"); vec![] })));
        });
    }
    /// Reads what Start shows first, before it is ever opened.
    pub fn warm(&mut self, size: i32) {
        if self.loaded || self.reader.is_some() {
            return;
        }
        self.read(move |say| {
            let all = apps().unwrap_or_default();
            let first: Vec<String> = pins(&all).into_iter().chain(all.iter().take(10).map(|a| a.id.clone())).collect();
            say(News::Apps(all));
            say(News::Icons(first.into_iter().map(|id| { let i = icon(&id, size); (id, i) }).collect()));
        });
        self.reader = None; // (it ends when that is done)
    }
    /// Start or Recents closed: the long list of files goes, and their pictures. The icons of apps stay: reading them
    /// again costs far more memory than they do.
    pub fn rest(&mut self) {
        self.icons.retain(|k, _| !k.starts_with('?'));
        (self.all, self.reader, self.look, self.folder) = (None, None, None, None);
    }
    /// Whether anything new has come.
    pub fn news(&mut self) -> bool {
        let mut any = false;
        while let Ok(n) = self.rx.try_recv() {
            any = true;
            match n {
                News::Apps(a) => {
                    if !a.is_empty() || !self.loaded {
                        self.apps = a;
                    }
                    self.loaded = true;
                    self.pins = pins(&self.apps);
                }
                News::Recent(f) => self.recent = f,
                News::Folder(f) => self.folder = Some(f),
                News::Rates(of, v) => self.rates.iter_mut().filter(|r| r.0 == of).for_each(|r| r.2 = Some(v.clone())),
                News::All(f) => (self.all, self.walking) = (Some(f), false),
                News::Look(path, size, px, words) => {
                    if let Some(l) = self.look.as_mut().filter(|l| l.path == path) {
                        (l.size, l.picture, l.words, l.done) = (size, px.map(|(w, h, px)| Bitmap::new(w, h, px)), words, true);
                    }
                }
                // (pictures of files that nobody waits for any more are not kept)
                News::Icons(list) => self.icons.extend(list.into_iter().filter(|i| self.reader.is_some() || !i.0.starts_with('?')).map(|(id, i)| (id, i.map(|(w, h, px)| Bitmap::new(w, h, px))))),
            }
        }
        any
    }
    /// The apps with this in their name, the best first; all of them while nothing is typed.
    pub fn like(&self, typed: &str) -> Vec<usize> {
        let q = fold(typed);
        let mut l: Vec<_> = self.apps.iter().enumerate().map(|(i, a)| (rank(&a.key, &q), i)).filter(|a| q.is_empty() || a.0 > 0).collect();
        l.sort_by_key(|a| if q.is_empty() { 0 } else { u8::MAX - a.0 });
        l.into_iter().map(|a| a.1).collect()
    }
    pub fn pinned(&self) -> Vec<usize> {
        self.pins.iter().filter_map(|p| self.apps.iter().position(|a| a.id == *p)).collect()
    }
    /// An app's icon: `None` until it has been read (it is asked for), `Some(None)` when it has none.
    pub fn icon(&self, id: &str) -> Option<Option<Rc<Bitmap>>> {
        let i = self.icons.get(id).cloned();
        if i.is_none() && !self.want.borrow().iter().any(|w| w == id) {
            self.want.borrow_mut().push(id.into());
        }
        i
    }
    /// Reads the icons that were missing while drawing, a few at a time.
    pub fn fetch(&mut self, size: i32) {
        let want = std::mem::take(&mut *self.want.borrow_mut());
        if want.is_empty() {
            return;
        }
        self.icons.extend(want.iter().map(|w| (w.clone(), None))); // (asked for once)
        self.read(move |say| {
            for few in want.chunks(8) {
                say(News::Icons(few.iter().map(|id| (id.clone(), match id.strip_prefix('?').and_then(|i| i.rsplit_once('?')) {
                    Some((file, _)) => win::pixels(file, size, SIIGBF_RESIZETOFIT),
                    None => win::pixels(&format!("shell:AppsFolder\\{id}"), size, SIIGBF_ICONONLY),
                }.ok())).collect()));
            }
        });
    }
    /// Reads how large this file is, and for a picture or a film a small picture of it, `wide` pixels at most.
    pub fn look_at(&mut self, file: &File, wide: i32, close: bool) {
        let (path, icon) = (file.path.clone(), file.icon);
        if self.look.as_ref().is_some_and(|l| l.path == path) {
            return;
        }
        self.look = Some(Look { path: path.clone(), size: None, picture: None, words: None, done: false });
        let (turn, mine) = (self.turn.clone(), self.turn.fetch_add(1, Ordering::Relaxed) + 1);
        self.read(move |say| {
            if turn.load(Ordering::Relaxed) == mine {
                let size = std::fs::metadata(&path).ok().filter(|m| m.is_file()).map(|m| m.len());
                let picture = (close || matches!(icon, Icon::Image | Icon::Video)).then(|| win::pixels(&path.to_string_lossy(), wide, SIIGBF_THUMBNAILONLY).ok()).flatten();
                let words = (close && picture.is_none() && size.is_some()).then(|| words(&path)).flatten();
                say(News::Look(path, size, picture, words));
            }
        });
    }
    /// Reads what is in this folder: folders first, then the newest. (Again only when something in it was changed.)
    pub fn open(&mut self, path: PathBuf) {
        let known = self.folder.as_ref().filter(|f| f.path == path).and_then(|f| f.stamp);
        self.read(move |say| {
            let pack = win::archive(&path);
            let stamp = std::fs::metadata(pack.unwrap_or(&path)).and_then(|m| m.modified()).ok();
            if known.is_some() && known == stamp {
                return;
            }
            let files = if pack.is_some() { packed(&path).ok() } else { std::fs::read_dir(&path).ok().map(|_| { let mut l = Vec::new(); walk(&path, 0, &mut l); l }) }.map(|mut l| {
                l.sort_by_key(|f| (f.size.is_some(), std::cmp::Reverse(f.when)));
                l
            });
            let more = files.as_ref().map_or(0, |f| f.len().saturating_sub(FULL));
            say(News::Folder(Folder { path, stamp, files: files.map(|mut f| { f.truncate(FULL); f }), more }));
        });
    }
    /// What one of this money is worth in that one, once it is known. (Asked at most every six hours, or each minute while it fails.)
    pub fn rate(&mut self, from: &str, to: &str) -> Option<Option<f64>> {
        self.rates.retain(|r| r.1.elapsed() < Duration::from_secs(if r.2 == Some(None) { 60 } else { 6 * 3600 }));
        if let Some(r) = self.rates.iter().find(|r| r.0 == from) {
            return r.2.as_ref().map(|v| v.as_ref()?["rates"][to].as_f64());
        }
        self.rates.push((from.into(), Instant::now(), None));
        let ((jobs, rx), of) = (channel::<Job>(), from.to_string());
        self.beside(rx);
        let _ = jobs.send(Box::new(move |say| {
            let v = crate::web::Web::new().and_then(|w| w.get(&format!("https://open.er-api.com/v6/latest/{of}"), 1 << 20)).ok().and_then(|b| serde_json::from_slice(&b).ok());
            say(News::Rates(of, v));
        }));
        None
    }
    pub fn files(&self) -> &[File] {
        self.all.as_deref().unwrap_or(&self.recent)
    }

    /// What fits these words: apps first, then Windows' settings, files and the web, and which of them is chosen to begin with.
    pub fn find(&mut self, typed: &str) -> (Vec<What>, usize) {
        let q = fold(typed);
        if q.is_empty() {
            return (vec![], 0);
        }
        if self.all.is_none() && !self.walking {
            self.walking = true;
            // (on its own: it can take a while)
            let (jobs, rx) = channel::<Job>();
            self.beside(rx);
            let _ = jobs.send(Box::new(|say| {
                let mut out = Vec::new();
                folders(&[FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Videos, FOLDERID_Music], &[""; 6]).iter().for_each(|d| walk(d, 5, &mut out));
                say(News::All(out));
            }));
        }
        fn top<K: Ord>(ranks: impl Iterator<Item = (u8, K, What)>, n: usize) -> Vec<(u8, What)> {
            let mut v: Vec<_> = ranks.filter(|r| r.0 > 0).collect();
            v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            v.into_iter().take(n).map(|r| (r.0, r.2)).collect()
        }
        let apps = top(self.apps.iter().enumerate().map(|(i, a)| (rank(&a.key, &q), a.name.len(), What::App(i))), 5);
        // ("not" alone is no reason to show Focus, the whole of "do not disturb" is)
        let about = q.strip_prefix("do not ").unwrap_or(&q);
        let pages = top(PAGES.iter().enumerate().map(|(i, p)| (rank(&fold(p.0), &q).max(if rank(p.2, about) > 1 { 2 } else { 0 }), i, What::Page(i))), 3);
        // (eight rows are seen, and the last one is the web)
        let files = if q.chars().count() > 1 { top(self.files().iter().enumerate().map(|(i, f)| (rank(&f.key, &q), std::cmp::Reverse(f.when), What::File(i))), 7 - pages.len()) } else { vec![] };
        let of = |l: &[(u8, What)]| l.first().map_or(0, |b| b.0);
        // an app, unless only the middle of its name fits and something else fits better
        let first = if of(&apps) > 1 || of(&apps) >= of(&pages).max(of(&files)) { 0 } else { apps.len() + if of(&files) > of(&pages) { pages.len() } else { 0 } };
        (apps.into_iter().chain(pages).chain(files).map(|f| f.1).chain([What::Web]).collect(), first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finding() {
        let mut s = Shelf::new(HWND::default());
        let app = |n: &str| App { id: n.into(), name: n.into(), key: fold(n), exe: String::new(), args: String::new() };
        s.apps = ["Calculator", "Calendar", "Camera", "Élan Café", "Visual Studio Code"].map(app).into();
        let now = |n: &str, when| File { path: n.into(), name: n.into(), key: fold(n), icon: Icon::File, when, size: None };
        s.all = Some(vec![now("calculation old.xlsx", 1), now("calculation new.xlsx", 2)]);
        let best = |s: &mut Shelf, q: &str| { let (f, i) = s.find(q); f[i] };
        assert_eq!(s.find("calc"), (vec![What::App(0), What::File(1), What::File(0), What::Web], 0));
        assert_eq!(best(&mut s, "elan caf"), What::App(3));
        assert_eq!(best(&mut s, "code"), What::App(4));
        assert_eq!(best(&mut s, "vis co"), What::App(4));
        assert_eq!(PAGES[match best(&mut s, "wifi") { What::Page(i) => i, w => panic!("{w:?}") }].0, "Wi-Fi");
        assert_eq!(s.find("Camera").0[..2], [What::App(2), What::Page(44)]);
        assert!(!s.find("cal").0.iter().any(|f| matches!(f, What::Page(_)))); // (not for "scale")
        assert_eq!(s.find("not").0, [What::Page(3), What::Web]); // (not for "do not disturb")
        assert_eq!(PAGES[match best(&mut s, "do not disturb") { What::Page(i) => i, w => panic!("{w:?}") }].0, "Notifications");
        assert_eq!(s.find("qzx"), (vec![What::Web], 0));
        // an app whose name has the word comes before a file that begins with it; one with only the letters doesn't
        s.all = Some(vec![now("Studio", 1), now("lend.txt", 1)]);
        assert_eq!(best(&mut s, "studio"), What::App(4));
        assert_eq!(s.find("lend"), (vec![What::App(1), What::File(1), What::Web], 1));
        assert!(s.find("  ").0.is_empty());
    }
    #[test]
    fn what_is_left_out() {
        for junk in ["a.crdownload", "desktop.ini", ".git", "Song [x1].f137.mp4", "Song [x1].temp.mp4", "~$notes.docx", "a.mp4.part-Frag3"] {
            assert!(is_junk(junk), "{junk}");
        }
        assert!(!is_junk("Song [x1].mp4") && !is_junk("notes.f1.txt") && !is_junk("part"));
        assert!(is_app("get help", "Microsoft.GetHelp_8wekyb3d8bbwe!App", "") && !is_app("git help", "x", "c:\\x.exe") && !is_app("faq", "x", "C:\\x.HTML") && !is_app("site", "https://a.b", ""));
    }
}
