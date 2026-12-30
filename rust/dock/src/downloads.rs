//! Files that are being downloaded, one by one (src/main/livedl.js): those of browsers in the Downloads folder, of
//! JDownloader by its own list, and of Blip both ways. Only read from this disk; web addresses are never looked at.
use crate::sense;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::*;

/// One that hasn't grown for this long was stopped.
const LIVE: Duration = Duration::from_secs(45);
#[derive(Clone, PartialEq, Debug)]
pub struct Moving {
    pub name: String,
    /// "browser" with its ending, "jdownloader" or "blip".
    pub by: &'static str,
    pub ending: String,
    pub here: Option<u64>,
    pub all: Option<u64>,
    /// Bytes a second.
    pub speed: u64,
    /// It is being sent, not received.
    pub out: bool,
}
impl Moving {
    pub fn part(&self) -> Option<f32> {
        Some((self.here? as f64 / self.all.filter(|a| *a > 0)? as f64).clamp(0.0, 1.0) as f32)
    }
    pub fn left(&self) -> Option<u64> {
        (self.speed > 1024).then_some(())?;
        Some(self.all?.saturating_sub(self.here?) / self.speed)
    }
}

// ---- a plain zip, and the way it is packed (RFC 1951) ----
struct Bits<'a> { d: &'a [u8], at: usize, n: u32, v: u32 }
impl Bits<'_> {
    fn take(&mut self, n: u32) -> Option<u32> {
        while self.n < n {
            self.v |= (*self.d.get(self.at)? as u32) << self.n;
            (self.at, self.n) = (self.at + 1, self.n + 8);
        }
        let out = self.v & ((1u32 << n) - 1);
        (self.v, self.n) = (self.v >> n, self.n - n);
        Some(out)
    }
}
/// How many codes there are of each length, and the symbols in their order.
fn codes(l: &[u8]) -> ([u16; 16], Vec<u16>) {
    let mut count = [0u16; 16];
    l.iter().for_each(|n| count[*n as usize] += 1);
    count[0] = 0;
    let mut sym: Vec<u16> = (0..l.len() as u16).filter(|i| l[*i as usize] > 0).collect();
    sym.sort_by_key(|i| (l[*i as usize], *i));
    (count, sym)
}
fn symbol(b: &mut Bits, (count, sym): &([u16; 16], Vec<u16>)) -> Option<u16> {
    let (mut code, mut first, mut at) = (0i32, 0i32, 0i32);
    for c in &count[1..] {
        code |= b.take(1)? as i32;
        let c = *c as i32;
        if code - c < first {
            return sym.get((at + code - first) as usize).copied();
        }
        (at, first, code) = (at + c, (first + c) << 1, code << 1);
    }
    None
}
fn inflate(d: &[u8], most: usize) -> Option<Vec<u8>> {
    const LEN: [(u16, u8); 29] = [(3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0)];
    const FAR: [(u16, u8); 30] = [(1, 0), (2, 0), (3, 0), (4, 0), (5, 1), (7, 1), (9, 2), (13, 2), (17, 3), (25, 3), (33, 4), (49, 4), (65, 5), (97, 5), (129, 6), (193, 6), (257, 7), (385, 7), (513, 8), (769, 8), (1025, 9), (1537, 9), (2049, 10), (3073, 10), (4097, 11), (6145, 11), (8193, 12), (12289, 12), (16385, 13), (24577, 13)];
    let (mut b, mut out) = (Bits { d, at: 0, n: 0, v: 0 }, Vec::new());
    loop {
        let last = b.take(1)? == 1;
        let (lit, dist) = match b.take(2)? {
            0 => {
                (b.n, b.v) = (0, 0);
                let n = u16::from_le_bytes([*d.get(b.at)?, *d.get(b.at + 1)?]) as usize;
                out.extend_from_slice(d.get(b.at + 4..b.at + 4 + n)?);
                b.at += 4 + n;
                if last || out.len() > most { return (out.len() <= most).then_some(out); }
                continue;
            }
            1 => {
                let l: Vec<u8> = (0..288).map(|i| match i { 0..=143 => 8, 144..=255 => 9, 256..=279 => 7, _ => 8 }).collect();
                (codes(&l), codes(&[5; 30]))
            }
            2 => {
                let (n, m, k) = (b.take(5)? as usize + 257, b.take(5)? as usize + 1, b.take(4)? as usize + 4);
                let mut l = [0u8; 19];
                for i in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15].into_iter().take(k) {
                    l[i] = b.take(3)? as u8;
                }
                let (c, mut l) = (codes(&l), Vec::new());
                while l.len() < n + m {
                    match symbol(&mut b, &c)? {
                        16 => { let v = *l.last()?; for _ in 0..b.take(2)? + 3 { l.push(v) } }
                        17 => for _ in 0..b.take(3)? + 3 { l.push(0) },
                        18 => for _ in 0..b.take(7)? + 11 { l.push(0) },
                        s => l.push(s as u8),
                    }
                }
                (codes(l.get(..n)?), codes(l.get(n..n + m)?))
            }
            _ => return None,
        };
        loop {
            match symbol(&mut b, &lit)? {
                256 => break,
                s if s < 256 => out.push(s as u8),
                s => {
                    let (l, x) = *LEN.get(s as usize - 257)?;
                    let len = l as usize + b.take(x as u32)? as usize;
                    let (f, x) = *FAR.get(symbol(&mut b, &dist)? as usize)?;
                    let from = out.len().checked_sub(f as usize + b.take(x as u32)? as usize)?;
                    (0..len).for_each(|i| out.push(out[from + i]));
                }
            }
            if out.len() > most {
                return None;
            }
        }
        if last {
            return Some(out);
        }
    }
}
/// The files in a zip, by name.
pub fn unzip(d: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let u16_ = |i: usize| Some(u16::from_le_bytes([*d.get(i)?, *d.get(i + 1)?]) as usize);
    let u32_ = |i: usize| Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize);
    let end = (d.len().saturating_sub(65557)..=d.len().checked_sub(22)?).rev().find(|i| u32_(*i) == Some(0x06054b50))?;
    let (mut p, mut out) = (u32_(end + 16)?, vec![]);
    for _ in 0..u16_(end + 10)? {
        (u32_(p)? == 0x02014b50).then_some(())?;
        let (how, size, n, local) = (u16_(p + 10)?, u32_(p + 20)?, u16_(p + 28)?, u32_(p + 42)?);
        let name = String::from_utf8_lossy(d.get(p + 46..p + 46 + n)?).into_owned();
        p += 46 + n + u16_(p + 30)? + u16_(p + 32)?;
        let from = local + 30 + u16_(local + 26)? + u16_(local + 28)?;
        let raw = d.get(from..from + size)?;
        if let Some(f) = match how { 0 => Some(raw.to_vec()), 8 => inflate(raw, 16 << 20), _ => None } {
            out.push((name, f));
        }
    }
    Some(out)
}

/// A file that is on its way: where it is on this disk, what it will be called, and how large.
struct Link { path: PathBuf, name: String, all: Option<u64>, by: &'static str, ending: String }
fn local() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").unwrap_or_default().into()
}
fn names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}
fn grown(p: &Path) -> Option<(u64, SystemTime)> {
    std::fs::metadata(p).ok().filter(|m| m.is_file()).and_then(|m| Some((m.len(), m.modified().ok()?)))
}

/// What has to be remembered between two looks.
#[derive(Default)]
pub struct Looker {
    /// JDownloader's list: the file it was read from, when that was written, and what is in it.
    jd: Option<(PathBuf, SystemTime, Vec<(PathBuf, String, Option<u64>)>)>,
    seen: HashMap<PathBuf, (u64, Instant, f64)>,
    blip: Blip,
}
impl Looker {
    /// Everything that moves now.
    pub fn look(&mut self) -> Vec<Moving> {
        let mut all = self.jdownloader();
        all.extend(browsers());
        let (mut out, mut there) = (vec![], vec![]);
        let incoming = self.blip.incoming();
        for l in all.into_iter().chain(incoming) {
            // (JDownloader writes "name.part", or the name itself when that is switched off)
            let tries = if l.by == "jdownloader" { vec![PathBuf::from(format!("{}.part", l.path.display())), l.path.clone()] } else { vec![l.path.clone()] };
            let Some((p, size)) = tries.into_iter().find_map(|p| {
                let (size, when) = grown(&p)?;
                let done = l.by == "jdownloader" && p == l.path && l.all.is_some_and(|a| size >= a);
                (when.elapsed().unwrap_or_default() < LIVE && !done).then_some((p, size))
            }) else { continue };
            if there.contains(&p) {
                continue;
            }
            let now = Instant::now();
            let speed = self.seen.get(&p).filter(|s| now > s.1).map_or(0.0, |s| {
                let v = size.saturating_sub(s.0) as f64 / (now - s.1).as_secs_f64();
                if s.2 > 0.0 { (s.2 + v) / 2.0 } else { v }
            });
            self.seen.insert(p.clone(), (size, now, speed));
            there.push(p);
            out.push(Moving { name: l.name, by: l.by, ending: l.ending, here: Some(size), all: l.all.filter(|a| *a >= size), speed: speed as u64, out: false });
        }
        self.seen.retain(|k, _| there.contains(k));
        let takes = out.iter().any(|m| m.by == "blip");
        out.extend(self.blip.outgoing(takes));
        out
    }
    fn jdownloader(&mut self) -> Vec<Link> {
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_default();
        for dir in [local().join("JDownloader 2").join("cfg"), local().join("JDownloader 2.0").join("cfg"), pf.join("JDownloader").join("cfg")] {
            let number = |n: &str| n.strip_prefix("downloadList")?.strip_suffix(".zip")?.parse::<u64>().ok();
            let Some(file) = names(&dir).into_iter().filter_map(|n| Some((number(&n)?, n))).max().map(|n| dir.join(n.1)) else { continue };
            let Some((_, when)) = grown(&file) else { continue };
            if self.jd.as_ref().is_none_or(|j| (&j.0, j.1) != (&file, when)) {
                let l = std::fs::read(&file).ok().and_then(|b| unzip(&b)).map(|e| links(&e)).unwrap_or_default();
                self.jd = Some((file, when, l));
            }
            return self.jd.iter().flat_map(|j| &j.2).map(|(p, n, a)| Link { path: p.clone(), name: n.clone(), all: *a, by: "jdownloader", ending: String::new() }).collect();
        }
        vec![]
    }
}
/// The unfinished files of JDownloader's list: packages are "00", their files "00_01".
fn links(e: &[(String, Vec<u8>)]) -> Vec<(PathBuf, String, Option<u64>)> {
    let json = |b: &[u8]| serde_json::from_slice::<serde_json::Value>(b).ok();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let homes: HashMap<&str, String> = e.iter().filter(|e| digits(&e.0)).filter_map(|e| Some((e.0.as_str(), json(&e.1)?["downloadFolder"].as_str()?.to_string()))).collect();
    e.iter().filter_map(|(n, b)| {
        let (home, i) = n.split_once('_')?;
        let (home, v) = (homes.get(home).filter(|_| digits(i))?, json(b)?);
        (!v["finalLinkState"].as_str().unwrap_or_default().starts_with("FINISHED")).then_some(())?;
        let p = &v["properties"];
        let name = p["FINAL_FILENAME"].as_str().or(v["name"].as_str())?.to_string();
        let all = p["VERIFIEDFILESIZE"].as_i64().or(v["size"].as_i64()).filter(|s| *s > 0).map(|s| s as u64);
        Some((Path::new(home).join(&name), name, all))
    }).collect()
}
fn browsers() -> Vec<Link> {
    fn scan(dir: &Path, deep: bool, out: &mut Vec<Link>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let (name, path) = (e.file_name().to_string_lossy().into_owned(), e.path());
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if deep && !name.starts_with('.') {
                    scan(&path, false, out);
                }
                continue;
            }
            let Some((bare, end)) = name.rsplit_once('.').map(|(a, b)| (a, b.to_lowercase())).filter(|e| ["crdownload", "part", "partial", "opdownload"].contains(&e.1.as_str())) else { continue };
            // (a name like this until it is checked)
            let bare = if bare.starts_with("Unconfirmed ") { "Unnamed download" } else { bare };
            out.push(Link { name: bare.into(), all: None, by: "browser", ending: end, path });
        }
    }
    let mut out = vec![];
    if let Some(d) = crate::shelf::homes().into_iter().find(|h| h.0 == 0) {
        scan(&d.1, true, &mut out);
    }
    out
}

// ---- Blip keeps a small record of each transfer (protobuf); what comes in is written as ".blip-….blipdownload" ----
enum Part<'a> { Number(u64), Bytes(&'a [u8]) }
fn fields(d: &[u8]) -> Option<Vec<(u64, Part<'_>)>> {
    let (mut i, mut out) = (0, vec![]);
    let number = |i: &mut usize| -> Option<u64> {
        let (mut v, mut n) = (0u64, 0);
        loop {
            let b = *d.get(*i)?;
            *i += 1;
            v |= ((b & 0x7f) as u64).checked_shl(n)?;
            if b & 0x80 == 0 { return Some(v); }
            n += 7;
        }
    };
    while i < d.len() {
        let t = number(&mut i)?;
        match t & 7 {
            0 => { let v = number(&mut i)?; out.push((t >> 3, Part::Number(v))); }
            2 => { let n = number(&mut i)? as usize; out.push((t >> 3, Part::Bytes(d.get(i..i.checked_add(n)?)?))); i += n; }
            1 => i += 8,
            5 => i += 4,
            _ => return None,
        }
    }
    Some(out)
}
fn inner<'a>(f: &[(u64, Part<'a>)], n: u64) -> Option<&'a [u8]> {
    f.iter().find_map(|(k, p)| match p { Part::Bytes(b) if *k == n => Some(*b), _ => None })
}
struct Record { when: SystemTime, files: Vec<(String, PathBuf, Option<u64>)> }
#[derive(Default)]
struct Blip {
    home: Option<(Option<PathBuf>, Instant)>,
    read: Option<SystemTime>,
    list: Vec<Record>,
    pid: Option<(u32, Instant)>,
    /// What it had read from the disk, when, how fast, and when it was last busy.
    io: Option<(u64, Instant)>,
    speed: f64,
    busy: Option<Instant>,
}
impl Blip {
    fn home(&mut self) -> Option<PathBuf> {
        if self.home.as_ref().is_none_or(|h| h.0.is_none() && h.1.elapsed() > Duration::from_secs(600)) {
            let packs = local().join("Packages");
            let mut tries: Vec<PathBuf> = names(&packs).into_iter().filter(|n| n.starts_with("BlipStudioInc.BlipApp_")).map(|n| packs.join(n).join("LocalCache\\Local\\net.blip.desktop")).collect();
            tries.push(local().join("net.blip.desktop"));
            self.home = Some((tries.into_iter().find(|t| t.join("TransferMetadata").is_dir()), Instant::now()));
        }
        self.home.as_ref()?.0.clone()
    }
    fn records(&mut self) {
        let Some(dir) = self.home().map(|h| h.join("TransferMetadata")) else { return };
        let when = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
        if when.is_none() || when == self.read {
            return;
        }
        self.read = when;
        let mut l: Vec<_> = names(&dir).into_iter().filter(|n| n.ends_with(".pb")).filter_map(|n| { let p = dir.join(n); Some((grown(&p)?.1, p)) }).collect();
        l.sort_by_key(|l| std::cmp::Reverse(l.0));
        self.list = l.into_iter().take(30).filter_map(|(when, p)| Some(Record { when, files: record(&std::fs::read(p).ok()?)? })).collect();
    }
    fn incoming(&mut self) -> Vec<Link> {
        self.records();
        let (mut dirs, mut used, mut out): (Vec<PathBuf>, Vec<PathBuf>, Vec<Link>) = (vec![], vec![], vec![]);
        for d in self.list.iter().flat_map(|r| &r.files).filter_map(|f| f.1.parent()) {
            if !dirs.iter().any(|o| o == d) { dirs.push(d.into()) }
        }
        for d in dirs {
            for n in names(&d).into_iter().filter(|n| n.starts_with(".blip-") && n.ends_with(".blipdownload")) {
                // (the first of the newest transfer to here that isn't there in full yet: it takes them in turn)
                let f = self.list.iter().flat_map(|r| &r.files).find(|f| f.1.parent() == Some(&d) && !used.contains(&f.1) && grown(&f.1).is_none_or(|g| f.2.is_some_and(|a| g.0 < a)));
                used.extend(f.map(|f| f.1.clone()));
                out.push(Link { path: d.join(n), name: f.map_or("File from Blip".into(), |f| f.0.clone()), all: f.and_then(|f| f.2), by: "blip", ending: String::new() });
            }
        }
        out
    }
    /// What it sends isn't written anywhere: it shows while Blip reads from the disk.
    fn outgoing(&mut self, takes: bool) -> Vec<Moving> {
        if takes || !self.reads() {
            return vec![];
        }
        // (where most files went that came in)
        let mut dirs: HashMap<&Path, usize> = HashMap::new();
        self.list.iter().flat_map(|r| &r.files).filter_map(|f| f.1.parent()).for_each(|d| *dirs.entry(d).or_default() += 1);
        let save = dirs.into_iter().max_by_key(|d| d.1).map(|d| d.0);
        let Some(r) = self.list.iter().find(|r| r.files.iter().all(|f| f.1.parent() != save)).filter(|r| r.when.elapsed().unwrap_or_default() < Duration::from_secs(12 * 3600)) else { return vec![] };
        r.files.iter().map(|f| Moving { name: f.0.clone(), by: "blip", ending: String::new(), here: None, all: f.2, speed: (self.speed / r.files.len() as f64) as u64, out: true }).collect()
    }
    fn reads(&mut self) -> bool {
        if self.home().is_none() {
            return false;
        }
        if self.pid.is_none_or(|p| p.1.elapsed() > Duration::from_secs(30)) {
            let pid = sense::processes().unwrap_or_default().into_iter().find(|p| p.1.eq_ignore_ascii_case("blip")).map_or(0, |p| p.0);
            self.pid = Some((pid, Instant::now()));
        }
        let Some(read) = self.pid.filter(|p| p.0 > 0).and_then(|p| bytes_read(p.0)) else { self.io = None; return false };
        let now = Instant::now();
        if let Some((old, at)) = self.io.replace((read, now)).filter(|o| now > o.1) {
            let v = read.saturating_sub(old) as f64 / (now - at).as_secs_f64();
            self.speed = if self.speed > 0.0 { (self.speed + v) / 2.0 } else { v };
            if v > 256.0 * 1024.0 {
                self.busy = Some(now);
            }
        }
        self.busy.is_some_and(|b| b.elapsed() < Duration::from_secs(6))
    }
}
fn bytes_read(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut c = IO_COUNTERS::default();
        let ok = GetProcessIoCounters(h, &mut c).is_ok();
        let _ = CloseHandle(h);
        ok.then_some(c.ReadTransferCount)
    }
}
/// 1: a name and { 1: { 1: its size } }; 2: a name and where it is on this PC.
fn record(d: &[u8]) -> Option<Vec<(String, PathBuf, Option<u64>)>> {
    let (mut sizes, mut places): (HashMap<String, u64>, Vec<(String, PathBuf)>) = (HashMap::new(), vec![]);
    for (k, p) in fields(d)? {
        let Part::Bytes(b) = p else { continue };
        let Some(f) = fields(b) else { continue };
        let Some(name) = inner(&f, 1).map(|b| String::from_utf8_lossy(b).into_owned()) else { continue };
        if k == 1 {
            let size = inner(&f, 2).and_then(fields).and_then(|f| inner(&f, 1).and_then(fields)).and_then(|f| f.iter().find_map(|(k, p)| match p { Part::Number(v) if *k == 1 => Some(*v), _ => None }));
            size.map(|s| sizes.insert(name, s));
        } else if k == 2 {
            let p = inner(&f, 2).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
            if p.get(1..3) == Some(":\\") || p.starts_with("\\\\") {
                places.push((name, p.into()));
            }
        }
    }
    let l: Vec<_> = places.into_iter().map(|(n, p)| { let s = sizes.get(&n).copied(); (n, p, s) }).collect();
    (!l.is_empty()).then_some(l)
}
/// Which of these a program downloads: by the endings browsers give their files.
pub fn of(exe: &str, m: &Moving) -> bool {
    match (exe, m.by) {
        (e, "jdownloader") => e.starts_with("jdownloader"),
        ("blip.exe", "blip") => true,
        ("firefox.exe", "browser") => m.ending == "part",
        ("opera.exe", "browser") => m.ending == "opdownload",
        ("chrome.exe" | "msedge.exe" | "brave.exe" | "vivaldi.exe", "browser") => m.ending == "crdownload",
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unpacks() {
        // made by zlib: a fixed block, a stored one, and one with codes of its own
        let fixed = [0x2b, 0xc9, 0x48, 0x55, 0x28, 0x2c, 0xcd, 0x4c, 0xce, 0x56, 0x48, 0x2a, 0xca, 0x2f, 0xcf, 0x53, 0x48, 0xcb, 0xaf, 0x50, 0x28, 0x19, 0x15, 0x1b, 0x30, 0x31, 0x0];
        assert_eq!(inflate(&fixed, 9999), Some("the quick brown fox ".repeat(20).into_bytes()));
        assert_eq!(inflate(&[1, 3, 0, 0xfc, 0xff, b'a', b'b', b'c'], 9).as_deref(), Some(&b"abc"[..]));
        let own = inflate(include_bytes!("../deflated.bin"), 9999).unwrap();
        assert_eq!((own.len(), own.iter().map(|b| *b as u32).sum::<u32>() % 65521, own.starts_with(b"gamma 456 beta epsilon beta theta")), (1804, 19772, true));
        assert_eq!((inflate(&[7, 7, 7], 9), inflate(&fixed, 100)), (None, None));
    }
    #[test]
    fn a_transfer_of_blip() {
        let msg = |n: u8, b: &[u8]| [&[n << 3 | 2, b.len() as u8], b].concat();
        let size = msg(2, &msg(1, &[8, 0x80, 0x20]));
        let d = [msg(1, &[msg(1, b"a.txt"), size].concat()), msg(2, &[msg(1, b"a.txt"), msg(2, b"C:\\In\\a.txt")].concat())].concat();
        assert_eq!(record(&d), Some(vec![("a.txt".into(), "C:\\In\\a.txt".into(), Some(4096))]));
        assert_eq!(record(b"\xff\xff"), None);
    }
    #[test]
    fn jdownloaders_list() {
        let e = |n: &str, v: serde_json::Value| (n.to_string(), v.to_string().into_bytes());
        let l = links(&[e("00", serde_json::json!({ "downloadFolder": "D:\\Dl" })), e("00_00", serde_json::json!({ "name": "a.rar", "size": 100 })), e("00_01", serde_json::json!({ "name": "b.rar", "finalLinkState": "FINISHED_MIRROR" })), e("extra", serde_json::json!({}))]);
        assert_eq!(l, [(PathBuf::from("D:\\Dl\\a.rar"), "a.rar".to_string(), Some(100))]);
    }
}
