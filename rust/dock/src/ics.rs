//! Calendars from their links (.ics): Google's "secret address", Outlook's "publish", iCloud's public link. Read only.
//! What repeats is worked out for the next 60 days on the event's own clock in its own zone, so a weekly 9:00 in New York
//! stays at 9:00 there when summer time comes. (Ported from src/main/calendar.js.)
use crate::{sense, tz, web, win};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const DAY: i64 = 86_400;

#[derive(Default)]
struct State {
    links: Vec<String>,
    tried: Option<Instant>,
    busy: bool,
    list: Vec<win::Event>,
    /// What each of the links is called, once they were tried; nothing: it couldn't be read.
    names: Vec<Option<String>>,
}
static STATE: Mutex<Option<State>> = Mutex::new(None);
/// Goes up when there is something new.
static NEWS: AtomicU32 = AtomicU32::new(0);

/// Reads the links when it is time: every quarter of an hour, and at once when they were changed.
pub fn keep(links: &[String], dock: HWND) {
    let Ok(mut s) = STATE.lock() else { return };
    let s = s.get_or_insert_default();
    if s.links != links {
        *s = State { links: links.to_vec(), busy: s.busy, ..Default::default() };
        NEWS.fetch_add(1, Relaxed);
    }
    if s.busy || links.is_empty() || s.tried.is_some_and(|t| t.elapsed() < Duration::from_secs(if s.names.contains(&None) { 120 } else { 900 })) {
        return;
    }
    (s.busy, s.tried) = (true, Some(Instant::now()));
    let (links, dock) = (links.to_vec(), dock.0 as isize);
    std::thread::spawn(move || {
        let now = win::now_ms() as i64 / 1000;
        let (mut list, mut names) = (vec![], vec![]);
        for l in &links {
            // (never the link itself in what is said: it is a secret)
            match read(l) {
                Ok(raw) => { list.extend(coming(&raw, now)); names.push(Some(called(&raw))); }
                Err(e) => { eprintln!("calendar: {e}"); names.push(None); }
            }
        }
        list.sort_by(|a: &win::Event, b| (&a.date, &a.time).cmp(&(&b.date, &b.time)));
        list.truncate(400);
        if let Ok(mut s) = STATE.lock() {
            let s = s.get_or_insert_default();
            s.busy = false;
            // (changed meanwhile: they are read again)
            if s.links == links {
                // (what was known stays when the internet is gone)
                if names.iter().any(|n| n.is_some()) {
                    s.list = list;
                }
                s.names = names;
            }
        }
        NEWS.fetch_add(1, Relaxed);
        unsafe { let _ = PostMessageW(Some(win::hwnd(dock)), sense::WM_SENSE, WPARAM(0), LPARAM(0)); }
    });
}
pub fn stamp() -> u32 {
    NEWS.load(Relaxed)
}
pub fn list() -> Vec<win::Event> {
    STATE.lock().ok().and_then(|s| s.as_ref().map(|s| s.list.clone())).unwrap_or_default()
}
pub fn unread() -> usize {
    names().iter().filter(|n| n.is_none()).count()
}
pub fn names() -> Vec<Option<String>> {
    STATE.lock().ok().and_then(|s| s.as_ref().map(|s| s.names.clone())).unwrap_or_default()
}
/// The link as it is kept, if it can be one.
pub fn link(typed: &str) -> Option<String> {
    let s = typed.trim();
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("webcal://"))?;
    (rest.split('/').next().is_some_and(|h| h.contains('.')) && rest.contains('/') && !s.contains(char::is_whitespace)).then(|| format!("https://{rest}"))
}
fn read(link: &str) -> Result<String, String> {
    let link = link.replacen("webcal://", "https://", 1);
    let raw = web::Web::new()?.get(&link, 16 << 20)?;
    let raw = String::from_utf8_lossy(&raw).into_owned();
    if raw.contains("BEGIN:VCALENDAR") { Ok(raw) } else { Err("not a calendar link".into()) }
}
fn called(raw: &str) -> String {
    raw.lines().find_map(|l| l.strip_prefix("X-WR-CALNAME:")).map_or("Calendar".into(), said)
}
/// What is in it from yesterday to 60 days on, as this PC's clock shows it.
fn coming(raw: &str, now: i64) -> Vec<win::Event> {
    let name = called(raw);
    let mut rounds = 300_000;
    parse(raw).iter().flat_map(|e| expand(e, now - DAY, now + 60 * DAY, &mut rounds).into_iter().map(|s| {
        let t = tz::split(tz::there(None, s).unwrap_or(s));
        let time = if e.start.whole { String::new() } else { format!("{:02}:{:02}", t.wHour, t.wMinute) };
        let title = if e.title.is_empty() { "(no title)".into() } else { e.title.clone() };
        win::Event { id: serde_json::Value::Null, title, date: format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay), time, cal: name.clone() }
    }).collect::<Vec<_>>()).collect()
}

/// Whose clock a time is on.
#[derive(Clone)]
enum Clock {
    Here,
    /// So many seconds from Greenwich.
    Off(i64),
    There(Box<tz::Zone>),
}
#[derive(Clone)]
struct When {
    /// What that clock shows, as seconds since 1970.
    shown: i64,
    clock: Clock,
    /// A whole day.
    whole: bool,
}
fn real(shown: i64, clock: &Clock) -> i64 {
    match clock {
        Clock::Off(o) => shown - o,
        Clock::Here => tz::moment(None, shown).unwrap_or(shown),
        Clock::There(z) => tz::moment(Some(z), shown).unwrap_or(shown),
    }
}
impl When {
    fn real(&self) -> i64 {
        real(self.shown, &self.clock)
    }
}
#[derive(Default)]
struct Ev {
    uid: String,
    title: String,
    start: When,
    end: Option<When>,
    lasts: Option<i64>,
    rule: Option<HashMap<String, String>>,
    not: Vec<When>,
    also: Vec<When>,
    /// It stands for this one of a series.
    of: Option<When>,
    off: bool,
    replaced: Vec<i64>,
}
impl Default for When {
    fn default() -> Self {
        When { shown: i64::MIN, clock: Clock::Here, whole: false }
    }
}

fn said(v: &str) -> String {
    let (mut out, mut it) = (String::new(), v.trim().chars());
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() { Some('n' | 'N') => out.push(' '), Some(c) => out.push(c), None => {} },
            c => out.push(c),
        }
    }
    out.trim().to_string()
}
/// NAME;A=b;C="d:e":value
fn take(line: &str) -> Option<(String, HashMap<String, String>, &str)> {
    let mut quoted = false;
    let cut = line.char_indices().find(|(_, c)| { if *c == '"' { quoted = !quoted; } *c == ':' && !quoted })?.0;
    let mut quoted = false;
    let mut parts = line[..cut].split(|c| { if c == '"' { quoted = !quoted; } c == ';' && !quoted });
    let name = parts.next()?.to_uppercase();
    Some((name, parts.filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_uppercase(), v.trim_matches('"').to_string())).collect(), &line[cut + 1..]))
}
/// "+0530", "-08:00".
fn offset(s: &str) -> Option<i64> {
    let (sign, rest) = match s.as_bytes().first()? { b'+' => (1, &s[1..]), b'-' => (-1, &s[1..]), _ => return None };
    let d: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == ':').filter(|c| *c != ':').collect();
    let (h, m) = d.split_at_checked(d.len().min(2))?;
    Some(sign * (h.parse::<i64>().ok()? * 3600 + m.get(..2).and_then(|m| m.parse::<i64>().ok()).unwrap_or(0) * 60))
}
struct Zones {
    /// Those that the file itself describes: how far from Greenwich in winter.
    own: HashMap<String, i64>,
    known: HashMap<String, Clock>,
}
impl Zones {
    fn clock(&mut self, id: &str) -> Clock {
        let id = id.trim_matches('"').trim();
        if let Some(c) = self.known.get(id) {
            return c.clone();
        }
        let c = self.find(id);
        self.known.insert(id.into(), c.clone());
        c
    }
    fn find(&self, id: &str) -> Clock {
        if ["UTC", "GMT", "Z"].iter().any(|u| id.eq_ignore_ascii_case(u)) || id.starts_with("(UTC)") {
            return Clock::Off(0);
        }
        // ("/mozilla.org/20050126_1/America/New_York" too)
        let tail = id.rsplitn(3, '/').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("/");
        if let Some(z) = tz::zone(id).or_else(|| tz::zone(&tail)) {
            return Clock::There(z.into());
        }
        if let Some(o) = self.own.get(id) {
            return Clock::Off(*o);
        }
        // Outlook's "(UTC+01:00) Amsterdam, Berlin, Bern": known by its cities, else that far from Greenwich
        let Some((off, cities)) = id.strip_prefix("(UTC").and_then(|r| r.split_once(')')) else { return Clock::Here };
        cities.split(',').find_map(tz::place).map(|z| Clock::There(z.into())).or(offset(off).map(Clock::Off)).unwrap_or(Clock::Here)
    }
    /// 20250310, 20250310T090000, with Z for Greenwich.
    fn when(&mut self, v: &str, p: &HashMap<String, String>) -> Option<When> {
        let v = v.trim();
        let n = |a: usize, b: usize| v.get(a..b).filter(|s| s.bytes().all(|b| b.is_ascii_digit())).and_then(|s| s.parse::<i64>().ok());
        let (y, m, d) = (n(0, 4)?, n(4, 6)?, n(6, 8)?);
        ((1601..9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)).then_some(())?;
        let day = tz::days(y, m, d) * DAY;
        if v.len() == 8 || p.get("VALUE").is_some_and(|v| v.eq_ignore_ascii_case("DATE")) {
            return Some(When { shown: day, clock: Clock::Here, whole: true });
        }
        (v.get(8..9) == Some("T")).then_some(())?;
        let clock = if v.ends_with('Z') { Clock::Off(0) } else { p.get("TZID").map_or(Clock::Here, |id| self.clock(id)) };
        Some(When { shown: day + n(9, 11)? * 3600 + n(11, 13)? * 60 + n(13, 15).unwrap_or(0), clock, whole: false })
    }
}
/// P1DT2H30M, in seconds.
fn lasts(v: &str) -> Option<i64> {
    let v = v.trim();
    let (sign, v) = if let Some(v) = v.strip_prefix('-') { (-1, v) } else { (1, v.strip_prefix('+').unwrap_or(v)) };
    let (mut all, mut n, mut late) = (0i64, 0i64, false);
    for c in v.strip_prefix('P')?.chars() {
        match c {
            '0'..='9' => n = n.saturating_mul(10).saturating_add(c as i64 - 48).min(1 << 32),
            'T' => late = true,
            _ => {
                all += n * match c { 'W' => 7 * DAY, 'D' => DAY, 'H' => 3600, 'M' if late => 60, 'S' => 1, _ => return None };
                n = 0;
            }
        }
    }
    Some(sign * all)
}

fn parse(raw: &str) -> Vec<Ev> {
    let raw = raw.replace("\r\n", "\n").replace('\r', "\n").replace("\n ", "").replace("\n\t", "");
    let mut z = Zones { own: HashMap::new(), known: HashMap::new() };
    let (mut id, mut std) = (None, false);
    for l in raw.lines() {
        match l.trim_end() {
            "BEGIN:VTIMEZONE" => id = Some(""),
            "END:VTIMEZONE" => id = None,
            "BEGIN:STANDARD" => std = true,
            "END:STANDARD" => std = false,
            l => if let Some(i) = &mut id {
                if let Some(n) = l.strip_prefix("TZID:") { *i = n.trim() } else if let Some(o) = l.strip_prefix("TZOFFSETTO:").filter(|_| std).and_then(|o| offset(o.trim())) { z.own.insert(i.to_string(), o); }
            }
        }
    }
    let (mut all, mut ev, mut deep) = (vec![], None, 0);
    for l in raw.lines() {
        let l = l.trim_end();
        match l {
            "BEGIN:VEVENT" => { (ev, deep) = (Some(Ev::default()), 0); continue; }
            "END:VEVENT" => { all.extend(ev.take().filter(|e: &Ev| e.start.shown != i64::MIN)); continue; }
            _ => {}
        }
        let Some(e) = &mut ev else { continue };
        // (alarms inside an event)
        if l.starts_with("BEGIN:") { deep += 1; continue; }
        if l.starts_with("END:") { deep -= 1; continue; }
        let Some((name, p, v)) = take(l).filter(|_| deep == 0) else { continue };
        match &*name {
            "UID" => e.uid = v.trim().into(),
            "SUMMARY" => e.title = said(v),
            "DTSTART" => e.start = z.when(v, &p).unwrap_or_default(),
            "DTEND" => e.end = z.when(v, &p),
            "DURATION" => e.lasts = lasts(v),
            "RRULE" => e.rule = Some(v.split(';').filter_map(|x| x.split_once('=')).map(|(k, v)| (k.to_uppercase(), v.trim().to_uppercase())).collect()),
            "EXDATE" => e.not.extend(v.split(',').filter_map(|v| z.when(v, &p))),
            "RDATE" => e.also.extend(v.split(',').filter_map(|v| z.when(v, &p))),
            "RECURRENCE-ID" => e.of = z.when(v, &p),
            "STATUS" => e.off = v.trim().eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }
    // a changed one stands for that one of its series
    let mut moved: HashMap<String, Vec<i64>> = HashMap::new();
    all.iter().filter(|e| !e.uid.is_empty()).for_each(|e| if let Some(o) = &e.of { moved.entry(e.uid.clone()).or_default().push(o.real()) });
    all.retain(|e| !e.off);
    for e in &mut all {
        if e.of.is_some() { e.rule = None } else { e.replaced = moved.get(&e.uid).cloned().unwrap_or_default() }
    }
    all
}

const DAYS: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];
fn weekday(day: i64) -> i64 {
    (day + 4).rem_euclid(7)
}
fn days_in(y: i64, m: i64) -> i64 {
    tz::days(y + m / 12, m % 12 + 1, 1) - tz::days(y, m, 1)
}
fn named(s: &str) -> Option<i64> {
    s.get(s.len().checked_sub(2)?..).and_then(|d| DAYS.iter().position(|n| *n == d)).map(|d| d as i64)
}
/// The so-manyth, or from the end.
fn nth(l: &[i64], k: i64) -> Option<i64> {
    let at = if k > 0 { k - 1 } else { l.len() as i64 + k };
    (k != 0).then(|| l.get(usize::try_from(at).ok()?).copied())?
}
/// Its times from here to there. `rounds`: how much work the whole calendar may still be.
fn expand(e: &Ev, from: i64, to: i64, rounds: &mut u32) -> Vec<i64> {
    // (most of a calendar is single ones from years ago: left out before any work with zones)
    let last = e.end.as_ref().map_or(e.start.shown + e.lasts.unwrap_or(0).max(DAY), |w| w.shown);
    if e.rule.is_none() && e.also.is_empty() && (e.start.shown > to + 2 * DAY || last < from - 2 * DAY) {
        return vec![];
    }
    let first = e.start.real();
    let long = e.end.as_ref().map(|w| w.real() - first).or(e.lasts).unwrap_or(if e.start.whole { DAY } else { 3600 });
    let not: Vec<i64> = e.not.iter().map(When::real).chain(e.replaced.iter().copied()).collect();
    let mut out = vec![];
    let mut push = |s: i64| if s + long.max(1) > from && s <= to && not.iter().all(|x| (x - s).abs() >= 60) && !out.contains(&s) { out.push(s) };
    e.also.iter().for_each(|w| push(w.real()));
    let Some(r) = &e.rule else { push(first); return out };

    let list = |k: &str| r.get(k).map(|v| v.split(',').filter_map(|n| n.parse::<i64>().ok()).collect::<Vec<_>>());
    let num = |k: &str| r.get(k).and_then(|v| v.parse::<i64>().ok());
    let (freq, every) = (r.get("FREQ").map_or("", |f| f), num("INTERVAL").unwrap_or(1).clamp(1, 10_000));
    let count = num("COUNT").unwrap_or(i64::MAX);
    let until = r.get("UNTIL").and_then(|u| Zones { own: HashMap::new(), known: HashMap::new() }.when(u, &HashMap::new()))
        // (a day is meant as all of it)
        .map_or(i64::MAX, |u| if u.whole { real(u.shown, &e.start.clock) + DAY - 1 } else if u.clock_is_here() { u.shown } else { u.real() });
    let by: Option<Vec<&str>> = r.get("BYDAY").map(|v| v.split(',').collect());
    let (monthdays, months, pos) = (list("BYMONTHDAY"), list("BYMONTH"), list("BYSETPOS"));
    let (day0, time) = (e.start.shown.div_euclid(DAY), e.start.shown.rem_euclid(DAY));
    let (y0, m0, d0) = tz::date(day0);
    // the days of a month that are meant
    let month = |y: i64, m: i64| -> Vec<i64> {
        let n = days_in(y, m);
        let mut l: Vec<i64> = if let Some(l) = &monthdays {
            l.iter().map(|d| if *d > 0 { *d } else { n + d + 1 }).filter(|d| (1..=n).contains(d)).collect()
        } else if let Some(by) = &by {
            by.iter().flat_map(|s| {
                let all: Vec<i64> = named(s).map_or(vec![], |w| (1..=n).filter(|d| weekday(tz::days(y, m, *d)) == w).collect());
                match s[..s.len().saturating_sub(2)].parse::<i64>() { Ok(k) => nth(&all, k).into_iter().collect(), Err(_) => all }
            }).collect()
        } else if d0 <= n { vec![d0] } else { vec![] }; // (the 31st: not in shorter months)
        l.sort_unstable();
        l.dedup();
        l.into_iter().map(|d| tz::days(y, m, d)).collect()
    };
    let pick = |l: Vec<i64>| match &pos { Some(p) => { let mut l: Vec<i64> = p.iter().filter_map(|k| nth(&l, *k)).collect(); l.sort_unstable(); l } None => l };
    let period = |i: i64| -> Vec<i64> {
        match freq {
            "DAILY" => {
                let d = day0 + i * every;
                let ok = by.as_ref().is_none_or(|b| b.iter().any(|s| named(s) == Some(weekday(d)))) && months.as_ref().is_none_or(|m| m.contains(&tz::date(d).1));
                if ok { vec![d] } else { vec![] }
            }
            "WEEKLY" => {
                let begin = r.get("WKST").and_then(|w| named(w)).unwrap_or(1);
                let week = day0 - (weekday(day0) - begin).rem_euclid(7) + i * every * 7;
                let mut l: Vec<i64> = by.as_ref().map_or(vec![weekday(day0)], |b| b.iter().filter_map(|s| named(s)).collect()).into_iter().map(|w| week + (w - begin).rem_euclid(7)).collect();
                l.sort_unstable();
                l
            }
            "MONTHLY" => {
                let n = y0 * 12 + m0 - 1 + i * every;
                let (y, m) = (n.div_euclid(12), n.rem_euclid(12) + 1);
                if months.as_ref().is_none_or(|l| l.contains(&m)) { pick(month(y, m)) } else { vec![] }
            }
            _ => {
                let mut l: Vec<i64> = months.clone().unwrap_or(vec![m0]).into_iter().filter(|m| (1..=12).contains(m)).flat_map(|m| month(y0 + i * every, m)).collect();
                l.sort_unstable();
                pick(l)
            }
        }
    };
    if !["DAILY", "WEEKLY", "MONTHLY", "YEARLY"].contains(&freq) {
        push(first);
        return out;
    }
    // (one without a count may have begun years ago: not every day since is walked)
    let skip = match freq { "DAILY" => every * DAY, "WEEKLY" => every * 7 * DAY, _ => 0 };
    let start = if count == i64::MAX && skip > 0 { ((from - first).div_euclid(skip) - 2).max(0) } else { 0 };
    let mut n = 0;
    for i in start..start + 20_000 {
        if *rounds == 0 || n >= count {
            break;
        }
        *rounds -= 1;
        for shown in period(i).into_iter().map(|d| d * DAY + time).filter(|s| *s >= e.start.shown) {
            // (long over: counted without the work with zones)
            if shown + long.max(0) < from - 2 * DAY && shown < until.saturating_sub(2 * DAY) {
                n += 1;
                continue;
            }
            let s = real(shown, &e.start.clock);
            if s > until || s > to || n >= count {
                return out;
            }
            n += 1;
            push(s);
        }
    }
    out
}
impl When {
    fn clock_is_here(&self) -> bool {
        matches!(self.clock, Clock::Here)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The times in Greenwich of what this says, from the first of January 2026 to a year later.
    fn times(ev: &str) -> Vec<String> {
        let raw = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n{}\r\nEND:VEVENT\r\nEND:VCALENDAR", ev.replace('\n', "\r\n"));
        let (from, mut rounds) = (tz::days(2026, 1, 1) * DAY, 300_000);
        let mut l: Vec<i64> = parse(&raw).iter().flat_map(|e| expand(e, from, from + 365 * DAY, &mut rounds)).collect();
        l.sort_unstable();
        l.into_iter().map(|s| { let t = tz::split(s); format!("{:02}{:02}T{:02}{:02}", t.wMonth, t.wDay, t.wHour, t.wMinute) }).collect()
    }
    #[test]
    fn repeats() {
        let ny = "DTSTART;TZID=America/New_York:20260302T090000\nDTEND;TZID=America/New_York:20260302T093000\nRRULE:FREQ=WEEKLY;COUNT=3";
        assert_eq!(times(ny), ["0302T1400", "0309T1300", "0316T1300"]); // (summer time began on the 8th)
        assert_eq!(times("DTSTART:20200106T100000Z\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE;UNTIL=20260121T235959Z"), ["0112T1000", "0114T1000"]);
        assert_eq!(times("DTSTART:20260113T080000Z\nRRULE:FREQ=MONTHLY;BYDAY=2TU;COUNT=3\nEXDATE:20260210T080000Z"), ["0113T0800", "0310T0800"]);
        assert_eq!(times("DTSTART:20260130T080000Z\nRRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=3"), ["0130T0800", "0227T0800", "0331T0800"]);
        assert_eq!(times("DTSTART:20260131T080000Z\nRRULE:FREQ=MONTHLY;COUNT=3"), ["0131T0800", "0331T0800", "0531T0800"]);
        assert_eq!(times("DTSTART:20260131T080000Z\nRRULE:FREQ=MONTHLY;BYMONTHDAY=-1;UNTIL=20260301"), ["0131T0800", "0228T0800"]);
        assert_eq!(times("DTSTART:20201126T120000Z\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=4TH"), ["1126T1200"]);
        assert_eq!(times("DTSTART:20260102T080000Z\nRRULE:FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR;COUNT=3"), ["0102T0800", "0105T0800", "0106T0800"]);
        assert_eq!(times("DTSTART:20260105T080000Z\nRDATE:20260107T090000Z\nDURATION:PT45M"), ["0105T0800", "0107T0900"]);
        assert_eq!(times("DTSTART:20260105T080000Z\nSTATUS:CANCELLED"), [""; 0]);
    }
    #[test]
    fn one_of_a_series_is_moved_and_one_is_off() {
        let one = |of: &str, more: &str| format!("\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID:{of}\n{more}");
        let s = format!("UID:a\nDTSTART:20260105T080000Z\nRRULE:FREQ=DAILY;COUNT=4{}{}", one("20260106T080000Z", "DTSTART:20260106T150000Z"), one("20260107T080000Z", "DTSTART:20260107T080000Z\nSTATUS:CANCELLED"));
        assert_eq!(times(&s), ["0105T0800", "0106T1500", "0108T0800"]);
    }
    #[test]
    fn zones_as_programs_write_them() {
        for (id, want) in [("W. Europe Standard Time", "0701T0700"), ("/mozilla.org/20050126_1/America/New_York", "0701T1300"), ("\"(UTC+01:00) Amsterdam, Berlin, Bern\"", "0701T0700"), ("\"(UTC+05:45) Somewhere\"", "0701T0315"), ("UTC", "0701T0900")] {
            assert_eq!(times(&format!("DTSTART;TZID={id}:20260701T090000")), [want], "{id}");
        }
        let own = "DTSTART;TZID=Ours:20260701T090000\nEND:VEVENT\nBEGIN:VTIMEZONE\nTZID:Ours\nBEGIN:STANDARD\nTZOFFSETTO:+0300\nEND:STANDARD\nEND:VTIMEZONE\nBEGIN:VEVENT";
        assert_eq!(times(own), ["0701T0600"]);
    }
    #[test]
    fn what_is_shown() {
        let now = tz::days(2026, 12, 27) * DAY + 12 * 3600;
        let raw = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Work\\, mine\r\nBEGIN:VEVENT\r\nSUMMARY:A very long\r\n  name\\, folded\r\nDTSTART;VALUE=DATE:20261230\r\nBEGIN:VALARM\r\nSUMMARY:no\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20210101T090000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:rubbish\r\nEND:VEVENT\r\nEND:VCALENDAR";
        let l = coming(raw, now);
        assert_eq!(l.len(), 1);
        assert_eq!((&*l[0].title, &*l[0].date, &*l[0].time, &*l[0].cal), ("A very long name, folded", "2026-12-30", "", "Work, mine"));
        assert_eq!([lasts("P1DT2H30M"), lasts("-PT15M"), lasts("PT"), lasts("x")], [Some(DAY + 9000), Some(-900), Some(0), None]);
        assert_eq!(link(" webcal://a.b/c.ics "), Some("https://a.b/c.ics".into()));
        assert!(["http://a.b/c", "a.b/c.ics", "https://localhost/x", "https://a.b", "https://a.b/c d"].iter().all(|l| link(l).is_none()));
    }
}
