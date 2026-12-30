//! Downloads of what plays (grabber.js and grabView in widgets/controls.js): a song as MP3, a video as MP4 in the
//! qualities it has, or its cover picture, from YouTube and Pinterest. yt-dlp and FFmpeg do the work. They don't come
//! with Landing: the panel fetches both once from their own GitHub pages, and keeps them only when their published
//! checksums agree. What is downloaded goes to Downloads, so Recents shows it.
use crate::kit::*;
use crate::panels::{bytes, Act};
use crate::recents::Pixels;
use crate::web::Web;
use crate::{media, shelf, test, win};
use serde_json::Value;
use smooth_compose::{Align, Bitmap, TextStyle};
use smooth_shapes::rect;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Security::Cryptography::{BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData, BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Accessibility::*;

const YTDLP: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";
const FFMPEG: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/";
const ZIP: &str = "ffmpeg-master-latest-win64-gpl-shared.zip";

#[derive(Clone, PartialEq, Debug, Default)]
struct Video {
    id: String,
    url: String,
    title: String,
    about: String,
    picture: Option<Pixels>,
    /// How tall, how large (0: not known) and how many pictures a second.
    heights: Vec<(u32, u64, u32)>,
    sound: Option<u64>,
    /// Found by its name only.
    guess: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Mp3,
    Mp4(u32),
    Cover,
}
#[derive(Clone, PartialEq, Debug)]
enum Step {
    /// The tools aren't here yet.
    Need,
    Wait(&'static str),
    /// What is done now, how far (0 to 1), more about that; `job`: it can be stopped.
    Work { text: String, part: f32, more: String, job: bool },
    /// Which video it is couldn't be told.
    Ask(&'static str),
    Choose(Arc<Video>),
    Done(PathBuf),
    Failed(&'static str, String),
}
/// Where it is, and the number of who may say so: a new question silences the one before.
static STEP: Mutex<(Option<Step>, u64)> = Mutex::new((None, 0));
/// The download that runs: its process, and the video it is of.
static JOB: Mutex<Option<(u32, String)>> = Mutex::new(None);

fn step() -> Option<Step> {
    STEP.lock().ok()?.0.clone()
}
fn turn(first: Step) -> u64 {
    let n = STEP.lock().map_or(0, |mut s| { *s = (Some(first), s.1 + 1); s.1 });
    media::nudge();
    n
}
fn say(turn: u64, what: Step) {
    if let Ok(mut s) = STEP.lock() {
        if s.1 == turn {
            s.0 = Some(what);
            drop(s);
            media::nudge();
        }
    }
}
fn work(text: &str, part: f32) -> Step {
    Step::Work { text: text.into(), part, more: String::new(), job: false }
}

fn tools() -> PathBuf {
    win::config_dir().join("tools")
}
fn ytdlp() -> PathBuf {
    tools().join("yt-dlp.exe")
}
fn ready() -> bool {
    ytdlp().exists() && tools().join("ffmpeg\\ffmpeg.exe").exists()
}
fn run(exe: &Path) -> Command {
    let mut c = Command::new(exe);
    c.creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::null());
    c
}

/// SHA-256, by Windows.
struct Sha(BCRYPT_HASH_HANDLE);
impl Sha {
    fn new() -> Result<Sha, String> {
        let mut h = BCRYPT_HASH_HANDLE::default();
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0).ok() }.map_err(|e| e.to_string())?;
        Ok(Sha(h))
    }
    fn add(&self, b: &[u8]) -> bool {
        unsafe { BCryptHashData(self.0, b, 0).is_ok() }
    }
    fn end(self) -> String {
        let mut out = [0u8; 32];
        let ok = unsafe { BCryptFinishHash(self.0, &mut out, 0).is_ok() };
        if ok { out.iter().map(|b| format!("{b:02x}")).collect() } else { String::new() }
    }
}
impl Drop for Sha {
    fn drop(&mut self) {
        unsafe { let _ = BCryptDestroyHash(self.0); }
    }
}
/// The checksum published for this file.
fn sum_of(list: &str, name: &str) -> Option<String> {
    list.lines().filter_map(|l| l.trim().split_once(char::is_whitespace)).find(|l| l.1.trim_start().trim_start_matches('*') == name).map(|l| l.0.to_lowercase()).filter(|s| s.len() == 64)
}
/// Gets a file, and keeps it only when it is the one that was published.
fn fetch(web: &Web, from: &str, sums: &str, name: &str, to: &Path, said: &dyn Fn(u64, u64)) -> Result<(), String> {
    let list = web.get(&format!("{from}{sums}"), 1 << 20)?;
    let want = sum_of(&String::from_utf8_lossy(&list), name).ok_or("No checksum is published for it")?;
    let part = to.with_extension("part");
    let got = (|| {
        let (mut f, sha, mut n, mut at) = (std::fs::File::create(&part).map_err(|e| e.to_string())?, Sha::new()?, 0u64, Instant::now());
        let mut wrote = Ok(());
        web.stream(&format!("{from}{name}"), &mut |b, all| {
            wrote = f.write_all(b).map_err(|e| e.to_string());
            n += b.len() as u64;
            if at.elapsed() > Duration::from_millis(250) {
                at = Instant::now();
                said(n, all);
            }
            wrote.is_ok() && sha.add(b)
        })?;
        wrote?;
        Ok::<_, String>(sha.end())
    })();
    let done = got.and_then(|sum| if sum == want { std::fs::rename(&part, to).map_err(|e| e.to_string()) } else { Err(format!("{name} isn't the file that was published, so it wasn't kept")) });
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}
fn set_up(turn: u64) -> Result<(), String> {
    let (io, web, dir) = (|e: std::io::Error| e.to_string(), Web::new()?, tools());
    std::fs::create_dir_all(&dir).map_err(io)?;
    let said = |name: &'static str, first: f32| move |n: u64, all: u64| {
        let part = if all > 0 { n as f32 / all as f32 } else { 0.0 };
        say(turn, Step::Work { text: format!("Getting {name}"), part: first + part / 2.0, more: format!("{} of {}", bytes(n, 0), bytes(all, 0)), job: false });
    };
    if !ytdlp().exists() {
        fetch(&web, YTDLP, "SHA2-256SUMS", "yt-dlp.exe", &ytdlp(), &said("yt-dlp", 0.0))?;
    }
    if !ready() {
        let (zip, open) = (dir.join(ZIP), dir.join("ffmpeg-unpack"));
        fetch(&web, FFMPEG, "checksums.sha256", ZIP, &zip, &said("FFmpeg", 0.5))?;
        say(turn, work("Unpacking FFmpeg", 0.99));
        let _ = std::fs::remove_dir_all(&open);
        std::fs::create_dir_all(&open).map_err(io)?;
        // (Windows' own tar opens ZIP files)
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\tar.exe");
        run(&tar).arg("-xf").arg(&zip).arg("-C").arg(&open).status().map_err(io)?;
        let bin = std::fs::read_dir(&open).map_err(io)?.flatten().map(|d| d.path().join("bin")).find(|b| b.join("ffmpeg.exe").exists()).ok_or("FFmpeg wasn't in its package")?;
        let _ = std::fs::remove_dir_all(dir.join("ffmpeg"));
        std::fs::rename(bin, dir.join("ffmpeg")).map_err(io)?;
        let _ = std::fs::remove_dir_all(&open);
        let _ = std::fs::remove_file(&zip);
    }
    let _ = std::fs::write(dir.join("updated.txt"), win::now_ms().to_string());
    Ok(())
}
/// YouTube changes often; yt-dlp keeps up by updating itself. Once a week.
fn freshen() {
    let f = tools().join("updated.txt");
    let at = std::fs::read_to_string(&f).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0);
    if win::now_ms().saturating_sub(at) > 7 * 86_400_000 {
        let _ = std::fs::write(&f, win::now_ms().to_string());
        let _ = run(&ytdlp()).arg("-U").stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

/// A page downloads work for: a video on YouTube, a pin on Pinterest.
fn supported(url: &str) -> bool {
    const PINS: [&str; 46] = [
        "com", "at", "be", "ca", "ch", "cl", "co", "cz", "de", "dk", "ec", "es", "fi", "fr", "hu", "id", "ie", "in", "info", "it", "jp", "kr", "nl", "nz", "pe", "ph", "pt", "ru", "se", "th", "tw", "vn", "co.at",
        "co.in", "co.kr", "co.nz", "co.uk", "com.au", "com.bo", "com.ec", "com.mx", "com.pe", "com.py", "com.uy", "com.vn", "co.vn",
    ];
    let low = url.trim().to_lowercase();
    let u = low.strip_prefix("https://").or(low.strip_prefix("http://")).unwrap_or(&low);
    let Some((host, path)) = u.split_once('/') else { return false };
    let host = ["www.", "m.", "music."].iter().find_map(|p| host.strip_prefix(p)).unwrap_or(host);
    let pin = host.split_once("pinterest.").is_some_and(|(sub, end)| (sub.is_empty() || (sub.len() == 3 && sub.ends_with('.'))) && PINS.contains(&end));
    match host {
        "youtube.com" => ["watch?", "shorts/", "live/"].iter().any(|p| path.starts_with(p)),
        "youtu.be" | "pin.it" => !path.is_empty(),
        _ => pin && path.starts_with("pin/"),
    }
}
/// Only letters and digits, for comparing titles.
fn plain(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
/// The address in the bar of a browser's window.
fn address(h: windows::Win32::Foundation::HWND) -> windows::core::Result<String> {
    unsafe {
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)?;
        let edits = ui.ElementFromHandle(h)?.FindAll(TreeScope_Descendants, &ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_EditControlTypeId.0.into())?)?;
        for i in 0..edits.Length()? {
            let e = edits.GetElement(i)?;
            let name = e.CurrentName().unwrap_or_default().to_string().to_lowercase();
            let Ok(v) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|p| p.CurrentValue()) else { continue };
            let v = v.to_string();
            if !v.is_empty() && !v.contains(' ') && (v.contains('/') || ["address", "search bar", "url"].iter().any(|w| name.contains(w))) {
                return Ok(if v.contains("://") { v } else { format!("https://{v}") });
            }
        }
        Ok(String::new())
    }
}
/// Where what plays comes from: the address of the browser's window that shows it; else, for YouTube, a search for it.
fn source(title: &str, by: &str, app: &str) -> (Option<String>, bool) {
    const BROWSERS: [&str; 7] = ["chrome.exe", "msedge.exe", "brave.exe", "vivaldi.exe", "opera.exe", "firefox.exe", "arc.exe"];
    let name: String = plain(title).chars().take(40).collect();
    if name.is_empty() {
        return (None, false);
    }
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let (mut tube, mut other) = (app.to_lowercase().contains("agimnkijcamfeangaknmldooml"), false); // (YouTube, installed as an app)
    for w in win::windows() {
        let says = win::title(w.hwnd);
        if !plain(&says).contains(&name) {
            continue;
        }
        tube |= says.to_lowercase().contains("youtube");
        if BROWSERS.contains(&win::file(&win::exe(win::hwnd(w.hwnd))).to_lowercase().as_str()) {
            let url = address(win::hwnd(w.hwnd)).unwrap_or_default();
            if supported(&url) {
                return (Some(url), false);
            }
            other |= !url.is_empty();
        }
    }
    (tube.then(|| format!("ytsearch1:{title} {by}")), other)
}
/// The sharpest cover of a YouTube video that plays in a browser: Windows only passes on a small one.
pub fn cover(title: &str, by: &str, app: &str) -> Option<Vec<u8>> {
    let url = source(title, by, app).0?;
    let id = ["v=", "youtu.be/", "shorts/", "live/"].iter().find_map(|p| url.split_once(p)).filter(|_| url.starts_with("http"))?.1;
    let id: String = id.chars().take_while(|c| c.is_ascii_alphanumeric() || "-_".contains(*c)).collect();
    let web = Web::new().ok()?;
    ["maxresdefault", "sddefault", "hqdefault"].iter().filter(|_| id.len() == 11).find_map(|n| web.get(&format!("https://i.ytimg.com/vi/{id}/{n}.jpg"), 4 << 20).ok())
}

/// What yt-dlp knows of a video.
fn video(d: &Value, guess: bool) -> Option<Video> {
    let d = if d["_type"] == "playlist" { &d["entries"][0] } else { d };
    let text = |k: &str| d[k].as_str().unwrap_or_default().to_string();
    let (none, has) = (vec![], |f: &Value, k: &str| f[k].as_str().is_some_and(|c| c != "none"));
    let formats = d["formats"].as_array().unwrap_or(&none);
    let size = |f: &Value| f["filesize"].as_f64().or(f["filesize_approx"].as_f64()).unwrap_or(0.0) as u64;
    let sound = formats.iter().filter(|f| f["vcodec"] == "none" && has(f, "acodec")).max_by(|a, b| a["abr"].as_f64().unwrap_or(0.0).total_cmp(&b["abr"].as_f64().unwrap_or(0.0))).map(size);
    let mut heights: Vec<(u32, u64, u32)> = vec![];
    for f in formats.iter().filter(|f| has(f, "vcodec")) {
        let Some(h) = f["height"].as_u64().map(|h| h as u32).filter(|h| *h > 0) else { continue };
        let new = (h, size(f) + if has(f, "acodec") { 0 } else { sound.unwrap_or(0) }, f["fps"].as_f64().unwrap_or(0.0) as u32);
        match heights.iter_mut().find(|v| v.0 == h) {
            Some(v) => if new.1 > v.1 { *v = new },
            None => heights.push(new),
        }
    }
    heights.sort_by_key(|h| std::cmp::Reverse(h.0));
    if heights.iter().filter(|h| h.0 >= 360).count() > 2 {
        heights.retain(|h| h.0 >= 360); // (nobody wants less when there is more)
    }
    heights.truncate(8);
    let long = d["duration"].as_f64().filter(|d| *d > 0.0).map(media::clock).unwrap_or_default();
    let by = Some(text("uploader")).filter(|b| !b.is_empty()).unwrap_or(text("channel"));
    let about = [by, long, text("extractor_key")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    d["id"].as_str().map(|id| Video { id: id.into(), url: text("webpage_url"), title: text("title"), about, picture: None, heights, sound, guess })
}
/// The last thing yt-dlp complained about, in short.
fn complaint(e: &[u8], or: &str) -> String {
    let all = String::from_utf8_lossy(e);
    let last = all.lines().rfind(|l| l.contains("ERROR")).unwrap_or(or).trim_start_matches("ERROR:").trim();
    let last = if last.starts_with('[') { last.split_once(']').map_or(last, |l| l.1.trim()) } else { last };
    last.chars().take(160).collect()
}
fn read(turn: u64, url: String) {
    let guess = url.starts_with("ytsearch1:");
    if !guess && !supported(&url) {
        return say(turn, Step::Ask("Downloads work for videos on YouTube and Pinterest."));
    }
    say(turn, Step::Wait(if guess { "Searching YouTube for this song…" } else { "Reading the video…" }));
    freshen();
    let out = run(&ytdlp()).args(["-J", "--no-playlist", "--no-warnings", "--", &url]).output();
    let failed = |why: String| Step::Failed("Couldn't read that video", why);
    say(turn, match out {
        Err(e) => failed(e.to_string()),
        Ok(o) => match serde_json::from_slice::<Value>(&o.stdout).ok().and_then(|d| Some((video(&d, guess)?, d))) {
            None => failed(complaint(&o.stderr, "Nothing was found")),
            Some((mut v, d)) => {
                let d = if d["_type"] == "playlist" { &d["entries"][0] } else { &d };
                v.picture = d["thumbnail"].as_str().and_then(|u| Web::new().ok()?.get(u, 4 << 20).ok()).and_then(|f| win::decode(&f, 128, 80).ok());
                Step::Choose(Arc::new(v))
            }
        },
    });
}
/// The panel opened: what was going on goes on, else the video that plays is looked for.
fn begin(song: (String, String, String)) {
    if matches!(step(), Some(Step::Work { .. })) {
        return;
    }
    if let Some(s) = pretend() {
        turn(s);
        return;
    }
    if !ready() {
        turn(Step::Need);
        return;
    }
    let n = turn(Step::Wait("Finding the video…"));
    std::thread::spawn(move || match source(&song.0, &song.1, &song.2) {
        (Some(url), _) => read(n, url),
        (None, true) => say(n, Step::Ask("Downloads work for videos on YouTube and Pinterest.")),
        _ => say(n, Step::Ask("Open it in your browser as the front tab, or paste its link.")),
    });
}
fn set_up_now(song: (String, String, String)) {
    let n = turn(work("Starting…", 0.0));
    if test("nofocus").is_some() {
        return eprintln!("set up downloads"); // (a test fetches nothing)
    }
    std::thread::spawn(move || match set_up(n) {
        Ok(()) => { turn(Step::Wait("Finding the video…")); begin(song) }
        Err(e) => say(n, Step::Failed("Downloads aren't set up", e)),
    });
}
fn args(what: What) -> Vec<String> {
    let s = |a: &[&str]| a.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    match what {
        What::Mp3 => s(&["-f", "bestaudio/best", "-x", "--audio-format", "mp3", "--audio-quality", "320K", "--embed-thumbnail", "--embed-metadata"]),
        // (H.264 when there is a choice, for players that can't do the newer ones)
        What::Mp4(h) => s(&["-f", &format!("bv*[height<={h}]+ba/b[height<={h}]/b"), "-S", &format!("res:{h},vcodec:h264,acodec:m4a"), "--merge-output-format", "mp4", "--embed-metadata"]),
        What::Cover => s(&["--skip-download", "--write-thumbnail", "--convert-thumbnails", "jpg", "-o", "thumbnail:%(title).150B [%(id)s].%(ext)s"]),
    }
}
/// "NIMBUS 42.0%|3.1MiB/s|00:12": how far, and the rest in words.
fn progress(line: &str) -> Option<(f32, String)> {
    let mut p = line.trim().strip_prefix("NIMBUS ")?.split('|').map(str::trim);
    let part = p.next()?.trim_end_matches('%').parse::<f32>().ok()? / 100.0;
    let known = |s: Option<&str>| s.filter(|s| !s.is_empty() && !s.contains("Unknown") && !s.contains("N/A")).map(str::to_string);
    let rest = [known(p.next()), known(p.next()).map(|e| format!("{e} left"))].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    Some((part, rest))
}
fn download(v: &Video, what: What) {
    let text = if what == What::Cover { "Getting the cover" } else { "Downloading" };
    let n = turn(Step::Work { text: text.into(), part: 0.0, more: String::new(), job: true });
    let (url, id) = (v.url.clone(), v.id.clone());
    if test("nofocus").is_some() {
        return eprintln!("download: {what:?}");
    }
    std::thread::spawn(move || say(n, download_now(n, &url, &id, what)));
}
fn download_now(turn: u64, url: &str, id: &str, what: What) -> Step {
    let failed = |why: String| Step::Failed("Couldn't download it", why);
    let Some(dir) = shelf::homes().into_iter().find(|h| h.0 == 0).map(|h| h.1).filter(|_| supported(url)) else { return failed("Downloads wasn't found".into()) };
    let mut c = run(&ytdlp());
    c.args(["--no-playlist", "--newline", "--progress", "--no-warnings", "--windows-filenames", "--no-mtime", "--encoding", "utf-8", "--no-simulate"]);
    c.arg("--ffmpeg-location").arg(tools().join("ffmpeg")).arg("-P").arg(&dir);
    c.args(["-o", "%(title).150B [%(id)s].%(ext)s", "--progress-template", "download:NIMBUS %(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s", "--print", "after_move:NIMBUSFILE %(filepath)s"]);
    c.args(args(what)).args(["--", url]);
    let begun = SystemTime::now();
    let mut child = match c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() { Ok(c) => c, Err(e) => return failed(e.to_string()) };
    *JOB.lock().unwrap() = Some((child.id(), id.into()));
    let errors = child.stderr.take().map(|mut e| std::thread::spawn(move || { let mut b = vec![]; let _ = e.read_to_end(&mut b); b }));
    // (picture and sound come one after the other)
    let parts = if matches!(what, What::Mp4(_)) { 2.0 } else { 1.0 };
    let (mut file, mut done, mut last, mut at) = (None, 0.0f32, 0.0f32, Instant::now());
    for line in child.stdout.take().into_iter().flat_map(|o| BufReader::new(o).split(b'\n')).map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        if let Some(f) = line.trim().strip_prefix("NIMBUSFILE ") {
            file = Some(PathBuf::from(f));
        } else if let Some((part, more)) = progress(&line) {
            if part + 0.5 < last {
                done = (done + 1.0).min(parts - 1.0);
            }
            last = part;
            let end = part >= 1.0 && done + 1.0 >= parts;
            if end || at.elapsed() > Duration::from_millis(250) {
                at = Instant::now();
                let text = match (what, done > 0.0) { _ if end => "Putting it together", (What::Mp4(_), false) => "Downloading the picture", (What::Mp4(_), true) => "Downloading the sound", _ => "Downloading" };
                say(turn, Step::Work { text: text.into(), part: ((done + part) / parts).min(0.99), more: if end { String::new() } else { more }, job: true });
            }
        }
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    let said = errors.and_then(|e| e.join().ok()).unwrap_or_default();
    if JOB.lock().unwrap().take().is_none() {
        tidy(&dir, id); // (it was stopped: `turn` belongs to someone else by now)
        return failed(String::new());
    }
    // (yt-dlp doesn't say where a cover went)
    let new = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().contains(&format!("[{id}]"))) && p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t + Duration::from_secs(2) >= begun);
    let file = file.filter(|f| f.exists()).or_else(|| std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).find(new));
    match file.filter(|_| ok) {
        Some(f) => Step::Done(f),
        None => failed(complaint(&said, "The download stopped")),
    }
}
/// What is being downloaded here now: what it says, how far (below 0: not known) and more about it.
pub fn going() -> Option<(String, f32, String)> {
    match step()? { Step::Work { text, part, more, .. } => Some((text, if part > 0.0 { part } else { -1.0 }, more)), _ => None }
}
/// Whether this file is one the running download writes on its way.
pub fn own(name: &str) -> bool {
    JOB.lock().is_ok_and(|j| j.as_ref().is_some_and(|j| name.contains(&format!("[{}]", j.1))))
}
/// Ends the download that runs, with all it started.
pub fn stop() {
    let Some((pid, _)) = JOB.lock().ok().and_then(|mut j| j.take()) else { return };
    let _ = run(Path::new("taskkill")).args(["/PID", &pid.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}
/// The half-written pieces of this one video, never a finished file.
fn tidy(dir: &Path, id: &str) {
    for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if name.contains(&format!("[{id}]")) && shelf::is_junk(&name) {
            let _ = std::fs::remove_file(p);
        }
    }
}
/// For tests: a step to look at.
fn pretend() -> Option<Step> {
    Some(match test("grab")? as u8 {
        1 => Step::Need,
        2 => Step::Ask("Open it in your browser as the front tab, or paste its link."),
        3 => Step::Work { text: "Downloading the picture".into(), part: 0.42, more: "3.1 MB/s · 0:12 left".into(), job: true },
        4 => Step::Done("C:\\Downloads\\A song with quite a long name [x].mp3".into()),
        5 => Step::Failed("Couldn't read that video", "This video is private. It can only be watched by the people it was shared with.".into()),
        _ => Step::Choose(Arc::new(Video {
            id: "x".into(), url: "https://youtu.be/x".into(), title: "A song with quite a long name".into(), about: "Somebody · 3:35 · Youtube".into(), picture: None,
            heights: vec![(2160, 900 << 20, 60), (1440, 400 << 20, 60), (1080, 120 << 20, 60), (720, 60 << 20, 60), (480, 30 << 20, 30), (360, 18 << 20, 30)], sound: Some(4 << 20), guess: true,
        })),
    })
}

pub const FIND: usize = 33;
const BACK: usize = 30;
const GO: usize = 31;
const LINK: usize = 32;
const STOP: usize = 34;
const PICK: usize = 40;
const W: f32 = 288.0;
/// The download page of the Now playing panel.
pub struct View {
    song: (String, String, String),
    step: Option<Step>,
    link: Field,
    picture: Option<std::rc::Rc<Bitmap>>,
}
impl View {
    pub fn new(song: (String, String, String)) -> View {
        begin(song.clone());
        let mut v = View { song, step: None, link: Field::default(), picture: None };
        v.update();
        v
    }
    pub fn update(&mut self) {
        let new = step();
        if new != self.step {
            self.picture = match &new { Some(Step::Choose(v)) => v.picture.as_ref().map(|p| Bitmap::new(p.0, p.1, p.2.clone())), _ => None };
            self.step = new;
        }
    }
    fn picks(v: &Video) -> Vec<What> {
        let mp3 = v.sound.map(|_| What::Mp3);
        mp3.into_iter().chain(v.heights.iter().map(|h| What::Mp4(h.0))).chain([What::Cover]).collect()
    }
    pub fn height(&self) -> f32 {
        match &self.step {
            Some(Step::Choose(v)) => 68.0 + 60.0 + if v.guess { 36.0 } else { 8.0 } + Self::picks(v).len().div_ceil(2) as f32 * 50.0 + 4.0 + 34.0 + 16.0,
            Some(Step::Need) => 276.0,
            Some(Step::Work { .. }) => 200.0,
            _ => 240.0,
        }
    }
    /// The link that is typed or pasted, where there is a place for it.
    pub fn field(&mut self) -> Option<&mut Field> {
        matches!(self.step, Some(Step::Choose(_) | Step::Ask(_) | Step::Failed(..))).then_some(&mut self.link)
    }
    /// `None`: back to the player.
    pub fn act(&mut self, id: usize) -> Option<Act> {
        match (id, &self.step) {
            (BACK, _) => return None,
            (FIND, _) => {
                let mut url = self.link.value();
                if !url.is_empty() {
                    if !url.contains("://") {
                        url = format!("https://{url}");
                    }
                    let n = turn(Step::Wait("Reading the video…"));
                    if test("nofocus").is_some() { eprintln!("read a video"); } else { std::thread::spawn(move || read(n, url)); }
                }
            }
            (STOP, _) => {
                turn(Step::Wait("Stopping…"));
                std::thread::spawn(stop);
                begin(self.song.clone());
            }
            (GO, Some(Step::Need)) => set_up_now(self.song.clone()),
            (GO, Some(Step::Done(f))) => { let f = f.to_string_lossy().into_owned(); return Some(Act::Close(Box::new(move || win::reveal(&f)))); }
            (GO, _) => begin(self.song.clone()),
            (i, Some(Step::Choose(v))) => if let Some(w) = i.checked_sub(PICK).and_then(|i| Self::picks(v).get(i).copied()) { download(v, w) },
            _ => {}
        }
        self.update();
        Some(Act::Again)
    }
    pub fn paint(&self, ui: &mut Ui) {
        let t = ui.t;
        ui.button(BACK, rect(16.0, 18.0, 34.0, 34.0), Icon::Left, 17.0);
        ui.text("Download", rect(62.0, 16.0, W - 46.0, 20.0), LG, BOLD, t.fg, Align::Left);
        ui.text("From YouTube or Pinterest", rect(62.0, 37.0, W - 46.0, 17.0), SM, REGULAR, t.fg2, Align::Left);
        let end = self.height();
        let words = |ui: &Ui, s: &str, y: f32, h: f32| ui.p.text(s, rect(28.0, y, W - 24.0, h), TextStyle { size: SM, weight: REGULAR, align: Align::Center, color: t.fg2, wrap: true });
        let title = |ui: &Ui, icon: Icon, s: &str| {
            ui.icon(icon, 160.0, 92.0, 24.0, 2.0, t.fg2);
            ui.text(s, rect(16.0, 112.0, W, 20.0), MD, BOLD, t.fg, Align::Center);
        };
        let link = |ui: &mut Ui| {
            let r = rect(16.0, end - 50.0, W, 34.0);
            if matches!(self.step, Some(Step::Ask(_))) || !self.link.text.is_empty() {
                ui.focus = Some(LINK);
            }
            ui.field(LINK, rect(r.x, r.y, r.w - 72.0, r.h), &self.link, "Paste another link", false);
            ui.action(FIND, rect(r.right() - 64.0, r.y, 64.0, r.h), Icon::Search, "");
        };
        match &self.step {
            None | Some(Step::Wait(_)) => {
                title(ui, Icon::Download, if let Some(Step::Wait(s)) = &self.step { s } else { "" });
                words(ui, "This takes a few seconds.", 136.0, 20.0);
            }
            Some(Step::Need) => {
                title(ui, Icon::Download, "Videos and music, saved");
                words(ui, "Videos as MP4, songs as MP3, or the cover. It needs two free tools, yt-dlp and FFmpeg: about 120 MB, fetched once from their GitHub pages.", 136.0, 70.0);
                ui.action(GO, rect(16.0, end - 50.0, W, 34.0), Icon::Download, "Set up downloads");
            }
            Some(Step::Work { text, part, more, job }) => {
                ui.text(text, rect(16.0, 76.0, W - 50.0, 18.0), MD, SEMIBOLD, t.fg, Align::Left);
                ui.text(&format!("{:.0}%", part * 100.0), rect(16.0, 76.0, W, 18.0), MD, SEMIBOLD, t.fg, Align::Right);
                let bed = rect(16.0, 104.0, W, 6.0);
                ui.p.fill(bed, 3.0, t.track);
                ui.p.clip(rect(bed.x, bed.y, bed.w * part.clamp(0.0, 1.0), bed.h));
                ui.p.fill(bed, 3.0, t.accent);
                ui.p.unclip();
                ui.text(more, rect(16.0, 118.0, W, 16.0), SM, REGULAR, t.fg2, Align::Left);
                if *job {
                    ui.action(STOP, rect(16.0, end - 50.0, W, 34.0), Icon::Close, "Stop");
                }
            }
            Some(Step::Ask(why)) => {
                title(ui, Icon::Link, "Which video is it?");
                words(ui, why, 136.0, 40.0);
                link(ui);
            }
            Some(Step::Failed(what, why)) => {
                title(ui, Icon::Alert, what);
                words(ui, why, 136.0, 50.0);
                link(ui);
            }
            Some(Step::Done(f)) => {
                title(ui, Icon::Check, "Saved to Downloads");
                words(ui, &f.file_name().unwrap_or_default().to_string_lossy(), 136.0, 36.0);
                let half = (W - 8.0) / 2.0;
                ui.action(GO, rect(16.0, end - 50.0, half, 34.0), Icon::Folder, "Show it");
                ui.action(BACK, rect(24.0 + half, end - 50.0, half, 34.0), Icon::Check, "Done");
            }
            Some(Step::Choose(v)) => {
                let r = rect(16.0, 68.0, W, 56.0);
                ui.group(r);
                let p = rect(r.x + 8.0, r.y + 8.0, 64.0, 40.0);
                match &self.picture {
                    Some(b) => ui.p.image(b, p, 8.0, 1.0),
                    None => { ui.p.fill(p, 8.0, t.module_hover); ui.icon(Icon::Video, p.cx(), p.cy(), 16.0, 2.0, t.fg2); }
                }
                ui.text(&v.title, rect(p.right() + 10.0, r.y + 10.0, r.right() - p.right() - 20.0, 18.0), SM, SEMIBOLD, t.fg, Align::Left);
                ui.text(&v.about, rect(p.right() + 10.0, r.y + 29.0, r.right() - p.right() - 20.0, 16.0), XS, REGULAR, t.fg2, Align::Left);
                let mut y = r.bottom() + 12.0;
                if v.guess {
                    ui.text("Found by its name: check that it is the right one", rect(16.0, y - 5.0, W, 18.0), XS, MEDIUM, t.warn, Align::Center);
                    y += 28.0 - 8.0;
                }
                let w = (W - 6.0) / 2.0;
                for (i, what) in Self::picks(v).into_iter().enumerate() {
                    let r = rect(16.0 + (i % 2) as f32 * (w + 6.0), y + (i / 2) as f32 * 50.0, w, 44.0);
                    let about = |n: u64, s: &str| if n > 0 { format!("{s} · {}", bytes(n, 0)) } else { s.into() };
                    let (icon, name, sub) = match what {
                        What::Mp3 => (Icon::Music, "MP3".to_string(), about(v.sound.unwrap_or(0), "320 kbps")),
                        What::Cover => (Icon::Image, "Cover".into(), "JPG picture".into()),
                        What::Mp4(h) => {
                            let f = v.heights.iter().find(|f| f.0 == h).copied().unwrap_or_default();
                            let word = match h { 4320 => "8K", 2160 => "4K", 1440 => "2K", 1080 => "Full HD", 720 => "HD", _ => "Video" };
                            (Icon::Video, format!("{h}p{}", if f.2 > 30 { f.2.to_string() } else { String::new() }), about(f.1, word))
                        }
                    };
                    let id = PICK + i;
                    ui.p.fill(r, 12.0, if ui.is_hot(id) { t.module_hover } else { t.module });
                    ui.bead(r, 12.0);
                    ui.icon(icon, r.x + 20.0, r.cy(), 16.0, 2.0, t.accent);
                    ui.text(&name, rect(r.x + 38.0, r.y + 5.0, r.w - 44.0, 18.0), SM, SEMIBOLD, t.fg, Align::Left);
                    ui.text(&sub, rect(r.x + 38.0, r.y + 22.0, r.w - 44.0, 15.0), XS, REGULAR, t.fg2, Align::Left);
                    ui.ring(id, r, 12.0);
                    ui.hit(id, r);
                }
                link(ui);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_pages_with_videos() {
        for u in ["https://www.youtube.com/watch?v=abc", "youtu.be/abc", "https://music.youtube.com/watch?v=x", "https://youtube.com/shorts/x", "https://in.pinterest.com/pin/12/", "https://www.pinterest.co.uk/pin/1/", "https://pin.it/x"] {
            assert!(supported(u), "{u}");
        }
        for u in ["https://youtube.com/", "https://youtube.com.evil.com/watch?v=x", "https://evil.com/youtu.be/x", "https://pinterest.evil.com/pin/1", "https://notpinterest.com/pin/1", "file:///c:/x", "--exec=calc", "https://evilyoutube.com/watch?v=1"] {
            assert!(!supported(u), "{u}");
        }
    }
    #[test]
    fn what_yt_dlp_says() {
        let v = video(&serde_json::json!({ "id": "x", "title": "T", "uploader": "U", "duration": 215, "extractor_key": "Youtube", "webpage_url": "https://youtu.be/x", "formats": [
            { "vcodec": "none", "acodec": "opus", "abr": 50, "filesize": 10 }, { "vcodec": "none", "acodec": "opus", "abr": 130, "filesize": 100 }, { "vcodec": "none", "acodec": "none" },
            { "vcodec": "vp9", "acodec": "none", "height": 1080, "fps": 60, "filesize": 1000 }, { "vcodec": "avc", "acodec": "none", "height": 1080, "fps": 30, "filesize_approx": 2000.5 },
            { "vcodec": "avc", "acodec": "aac", "height": 720, "fps": 30, "filesize": 700 }, { "vcodec": "avc", "acodec": "none", "height": 360, "filesize": 20 }, { "vcodec": "avc", "acodec": "none", "height": 144 },
        ] }), false).unwrap();
        assert_eq!((v.heights.as_slice(), v.sound, v.about.as_str()), ([(1080, 2100, 30), (720, 700, 30), (360, 120, 0)].as_slice(), Some(100), "U · 3:35 · Youtube"));
        assert_eq!(video(&serde_json::json!({ "_type": "playlist", "entries": [] }), true), None);
        assert_eq!(progress("NIMBUS  42.0%| 3.10MiB/s|00:12\r"), Some((0.42, "3.10MiB/s · 00:12 left".into())));
        assert_eq!(progress("NIMBUS 100%|Unknown B/s|N/A"), Some((1.0, String::new())));
        assert_eq!(progress("[download] Destination: x"), None);
        assert_eq!(complaint(b"WARNING: a\nERROR: [youtube] x: Private video", ""), "x: Private video");
        assert_eq!(plain("Söng — (Live) 2!"), "söng live 2");
    }
    #[test]
    fn only_what_was_published() {
        let sha = Sha::new().unwrap();
        assert!(sha.add(b"a") && sha.add(b"bc"));
        let sum = sha.end();
        assert_eq!(sum, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sum_of(&format!("00  other.exe\n{sum}  yt-dlp.exe\n{sum} *b.zip"), "b.zip"), Some(sum.clone()));
        assert_eq!((sum_of(&format!("{sum}  yt-dlp.exe.sig"), "yt-dlp.exe"), sum_of("12 x", "x")), (None, None));
    }
}
