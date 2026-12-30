//! The clock's panel: the time, a month, and what is coming up (calendarCard in widgets/time.js). Its events are Nimbus's.
use crate::kit::*;
use crate::{ics, win};
use smooth_compose::Align;
use smooth_shapes::rect;
use windows::Win32::Foundation::SYSTEMTIME;

const PREV: usize = 1;
const NOW: usize = 2;
const NEXT: usize = 3;
pub const NEW: usize = 4;
pub const NAME: usize = 5;
pub const TIME: usize = 6;
pub const ADD: usize = 7;
const CANCEL: usize = 8;
const UNDO: usize = 9;
pub const DAY: usize = 100;
const DELETE: usize = 1_000;
const ROW: usize = 1_000_000;
pub const WIDTH: f32 = 300.0;
/// The tallest it gets: six weeks, the form and three events with one line more.
pub const TALLEST: f32 = 620.0;
/// One day's row with the gap under it.
const WEEK: f32 = 26.25;

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

type Date = (i32, u32, u32);
/// 0 = Monday.
fn weekday((y, m, d): Date) -> usize {
    let y = if m < 3 { y - 1 } else { y };
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][m as usize - 1];
    ((y + y / 4 - y / 100 + y / 400 + t + d as i32 + 6) % 7) as usize
}
fn days_in(y: i32, m: u32) -> u32 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
fn key((y, m, d): Date) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}
fn date(key: &str) -> Option<Date> {
    let mut p = key.splitn(3, '-').map(|n| n.parse::<u32>().ok());
    let (y, m, d) = (p.next()??, p.next()??, p.next()??);
    ((1..=12).contains(&m) && d >= 1 && d <= days_in(y as i32, m)).then_some((y as i32, m, d))
}
/// "9", "9:30", "930", "9.30 pm": as "09:30"; nothing for what is no time.
fn read_time(s: &str) -> Option<String> {
    let s = s.to_lowercase().replace([' ', '.'], "");
    let (s, half) = match (s.strip_suffix("am"), s.strip_suffix("pm")) {
        (Some(s), _) => (s.to_string(), Some(0)),
        (_, Some(s)) => (s.to_string(), Some(12)),
        _ => (s, None),
    };
    let digits = s.replace(':', "");
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m) = match s.split_once(':') {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.parse::<u32>().ok().filter(|_| m.len() == 2)?),
        None if digits.len() < 3 => (digits.parse().ok()?, 0),
        None => { let n: u32 = digits.parse().ok()?; (n / 100, n % 100) }
    };
    let h = match half {
        Some(add) if (1..=12).contains(&h) => h % 12 + add,
        Some(_) => return None,
        None => h,
    };
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}
pub fn show_time(t: &str, h24: bool) -> String {
    match t.split_once(':').and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m))) {
        Some((h, m)) if !h24 => format!("{}:{m} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }),
        _ => t.to_string(),
    }
}

#[derive(Default)]
struct Form {
    name: Field,
    time: Field,
    wrong: bool,
}
pub struct Calendar {
    data: win::Events,
    month: (i32, u32),
    picked: Option<String>,
    form: Option<Form>,
    /// The event deleted last, until something else is done.
    gone: Option<win::Event>,
    /// Something went wrong: said in the panel.
    note: Option<String>,
    h24: bool,
}

/// Where its parts begin, from its top.
struct Tops {
    section: f32,
    form: f32,
    list: f32,
    end: f32,
}

impl Calendar {
    pub fn new(h24: bool, now: &SYSTEMTIME) -> Calendar {
        Calendar { data: win::events(), month: (now.wYear as i32, now.wMonth as u32), picked: None, form: None, gone: None, note: None, h24 }
    }
    fn weeks(&self) -> usize {
        (weekday((self.month.0, self.month.1, 1)) + days_in(self.month.0, self.month.1) as usize).div_ceil(7)
    }
    /// The events the list shows (their place in `data`), and how many more there are.
    fn coming(&self, today: &str) -> (Vec<usize>, usize) {
        let mut l: Vec<usize> = (0..self.data.list.len()).filter(|i| { let e = &self.data.list[*i]; self.picked.as_ref().map_or(e.date.as_str() >= today, |p| e.date == *p) }).collect();
        l.sort_by_key(|i| (&self.data.list[*i].date, &self.data.list[*i].time));
        let more = l.len().saturating_sub(3);
        l.truncate(3);
        (l, more)
    }
    fn tops(&self, today: &str) -> Tops {
        let section = 137.25 + self.weeks() as f32 * WEEK + 14.0;
        let form = section + 18.65 + 8.0;
        let list = form + if self.form.is_some() { 78.0 } else { 0.0 } + if self.note.is_some() { 22.0 } else { 0.0 };
        let (l, more) = self.coming(today);
        let rows = l.len() as f32 * 47.6 + if l.is_empty() { 32.25 } else { 0.0 } + if more > 0 { 32.25 } else { 0.0 } + if self.gone.is_some() { 32.25 } else { 0.0 } + if ics::unread() > 0 { 32.25 } else { 0.0 };
        Tops { section, form, list, end: list + rows + 16.0 }
    }
    pub fn height(&self, now: &SYSTEMTIME) -> f32 {
        self.tops(&key(today(now))).end
    }

    pub fn paint(&self, ui: &mut Ui, now: &SYSTEMTIME) {
        let (t, inner) = (ui.t, WIDTH - 32.0);
        let today = today(now);
        let tops = self.tops(&key(today));
        let h = now.wHour as u32;
        let hour = if self.h24 { format!("{h:02}") } else { format!("{}", (h + 11) % 12 + 1) };
        let clock = format!("{hour}:{:02}:{:02}", now.wMinute, now.wSecond);
        let x = ui.spaced(&clock, 18.0, 33.75, 30.0, HEAVY, t.fg, -0.9);
        if !self.h24 {
            ui.text(if h < 12 { "AM" } else { "PM" }, rect(x + 4.0, 39.6, 40.0, 0.0), MD, BOLD, t.fg2, Align::Left);
        }
        ui.text(&format!("{} {} {} {}", DAYS[weekday(today)], today.2, MONTHS[today.1 as usize - 1], today.0), rect(18.0, 61.5, inner, 0.0), SM, REGULAR, t.fg2, Align::Left);

        let (y, m) = self.month;
        ui.text(&format!("{} {y}", MONTHS[m as usize - 1]), rect(16.0, 95.7, 160.0, 0.0), MD, BOLD, t.fg, Align::Left);
        for (i, (id, icon, size)) in [(PREV, Icon::Left, 15.0), (NOW, Icon::Now, 13.0), (NEXT, Icon::Right, 15.0)].into_iter().enumerate() {
            ui.button(id, rect(192.0 + i as f32 * 32.0, 81.7, 28.0, 28.0), icon, size);
        }
        let (col, step) = ((inner - 12.0) / 7.0, (inner - 12.0) / 7.0 + 2.0);
        for (i, d) in DAYS.iter().enumerate() {
            ui.text(&d[..2], rect(16.0 + i as f32 * step, 126.4, col, 0.0), 10.5, REGULAR, t.fg2, Align::Center);
        }
        let start = weekday((y, m, 1));
        for d in 1..=days_in(y, m) {
            let at = start + d as usize - 1;
            let r = rect(16.0 + (at % 7) as f32 * step, 139.25 + (at / 7) as f32 * WEEK, col, WEEK - 2.0);
            let (id, k) = (DAY + d as usize, key((y, m, d)));
            let is_today = (y, m, d) == today;
            if is_today {
                ui.p.fill(r, 8.0, t.fill);
            } else if self.picked.as_ref() == Some(&k) {
                ui.p.fill(r, 8.0, t.module_hover);
                ui.p.stroke(r, 8.0, 1.0, t.fg.alpha(0.3));
            } else if ui.is_hot(id) {
                ui.p.fill(r, 8.0, t.module_hover);
            }
            let color = if is_today { smooth_shapes::color::Color::WHITE } else if at % 7 > 4 { t.fg2 } else { t.fg };
            ui.text(&d.to_string(), r, SM, if is_today { HEAVY } else { REGULAR }, color, Align::Center);
            if self.data.list.iter().any(|e| e.date == k) {
                ui.p.circle(r.cx(), r.bottom() - 3.0, 2.0, if is_today { color } else { t.accent });
            }
            ui.ring(id, r, 8.0);
            ui.hit(id, r);
        }

        let cy = tops.section + 9.3;
        let title = self.picked.as_deref().and_then(date).map_or("Coming up".into(), |d| format!("{} {} {}", DAYS[weekday(d)], d.2, &MONTHS[d.1 as usize - 1][..3]));
        ui.spaced(&title.to_uppercase(), 18.0, cy, XS, BOLD, t.fg2, 0.66);
        if self.form.is_some() {
            ui.link(CANCEL, 282.0, cy, "Cancel", None);
        } else {
            ui.link(NEW, 282.0, cy, "New event", Some(Icon::Plus));
        }
        if let Some(f) = &self.form {
            // (the day is the one picked above: no date to type)
            let on = self.picked.as_deref().and_then(date).unwrap_or(today);
            ui.field(NAME, rect(16.0, tops.form, inner, 32.0), &f.name, &format!("Event on {} {} {}", &DAYS[weekday(on)][..3], on.2, &MONTHS[on.1 as usize - 1][..3]), false);
            let y = tops.form + 38.0;
            ui.field(TIME, rect(16.0, y, inner - 74.0, 32.0), &f.time, "Time (optional)", f.wrong);
            let r = rect(16.0 + inner - 68.0, y, 68.0, 32.0);
            let ready = !f.name.value().is_empty();
            ui.p.fill(r, 16.0, t.fill.alpha(if !ready { 0.45 } else if ui.is_hot(ADD) { 0.88 } else { 1.0 }));
            ui.text("Add", r, SM, SEMIBOLD, smooth_shapes::color::Color::WHITE.alpha(if ready { 1.0 } else { 0.7 }), Align::Center);
            ui.ring(ADD, r, 16.0);
            ui.hit(ADD, r);
        }
        if let Some(n) = &self.note {
            ui.text(n, rect(18.0, tops.list - 22.0, inner, 18.0), XS, REGULAR, t.bad, Align::Left);
        }

        let (list, more) = self.coming(&key(today));
        ui.group(rect(16.0, tops.list, inner, tops.end - 16.0 - tops.list));
        let mut y = tops.list;
        let line = |ui: &Ui, y: f32| if y > tops.list { ui.line(28.0, y, inner - 12.0) };
        for i in &list {
            let e = &self.data.list[*i];
            line(ui, y);
            let Some(d) = date(&e.date) else { continue };
            let chip = rect(28.0, y + 8.8, 30.0, 30.0);
            ui.p.fill(chip, 8.0, if d == today { t.accent.alpha(0.22) } else { t.module_hover });
            ui.text(&d.2.to_string(), rect(chip.x, chip.y + 10.5, 30.0, 0.0), MD, HEAVY, t.fg, Align::Center);
            ui.text(&MONTHS[d.1 as usize - 1][..3].to_uppercase(), rect(chip.x, chip.y + 22.5, 30.0, 0.0), 10.0, HEAVY, t.bad, Align::Center);
            // its delete button is there when the pointer is on the row
            let (row, id) = (rect(16.0, y, inner, 47.6), DELETE + i);
            let on = ui.is_hot(id) || ui.is_hot(ROW + i);
            let own = e.cal.is_empty();
            let w = inner - 64.0 - if on && own { 30.0 } else { 0.0 };
            ui.text(&e.title, rect(68.0, y + 16.0, w, 0.0), SM, REGULAR, t.fg, Align::Left);
            let time = if e.time.is_empty() { "All day".into() } else { show_time(&e.time, self.h24) };
            ui.text(&if own { time } else { format!("{time} · {}", e.cal) }, rect(68.0, y + 32.0, w, 0.0), XS, REGULAR, t.fg2, Align::Left);
            ui.hit(ROW + i, row);
            let r = rect(WIDTH - 16.0 - 12.0 - 24.0, y + 11.8, 24.0, 24.0);
            if on && own {
                ui.button(id, r, Icon::Close, 12.0);
            } else if own {
                ui.hit(id, r); // (it is pressed right where the pointer came to rest)
            }
            y += 47.6;
        }
        let mut say = |ui: &mut Ui, s: &str| {
            let at = y + 16.1;
            line(ui, y);
            ui.text(s, rect(28.0, y, inner - 24.0, 32.25), SM, REGULAR, t.fg2, Align::Left);
            y += 32.25;
            at
        };
        if list.is_empty() {
            say(ui, if self.picked.is_some() { "Nothing on this day." } else { "Nothing planned." });
        }
        if more > 0 {
            say(ui, &format!("{more} more coming up"));
        }
        if self.gone.is_some() {
            let at = say(ui, "Event deleted");
            ui.link(UNDO, 276.0, at, "Undo", None);
        }
        match ics::unread() {
            0 => {}
            1 => { say(ui, "A calendar link couldn't be read."); }
            n => { say(ui, &format!("{n} calendar links couldn't be read.")); }
        }
    }

    /// Something new came from the links.
    pub fn renew(&mut self) {
        self.data = win::events();
    }
    pub fn typing(&self) -> bool {
        self.form.is_some()
    }
    pub fn close_form(&mut self) -> bool {
        self.note = None;
        self.form.take().is_some()
    }
    pub fn edit(&mut self, id: usize, what: Edit) {
        if let Some(f) = &mut self.form {
            f.wrong = false;
            if id == NAME { f.name.edit(what) } else { f.time.edit(what) }
        }
    }
    pub fn turn(&mut self, by: i32) {
        let n = self.month.0 * 12 + self.month.1 as i32 - 1 + by;
        self.month = (n.div_euclid(12).clamp(1900, 2200), n.rem_euclid(12) as u32 + 1);
    }
    /// The day the keyboard starts on: the picked one, today, or the first.
    pub fn day(&self, now: &SYSTEMTIME) -> usize {
        let here = |d: &Date| (d.0, d.1) == self.month;
        DAY + self.picked.as_deref().and_then(date).filter(here).or(Some(today(now)).filter(here)).map_or(1, |d| d.2 as usize)
    }
    /// So many days on from this one, into the next month if need be.
    pub fn go(&mut self, id: usize, by: i32) -> usize {
        let (n, all) = ((id - DAY) as i32 + by, days_in(self.month.0, self.month.1) as i32);
        if n < 1 {
            self.turn(-1);
            DAY + (n + days_in(self.month.0, self.month.1) as i32) as usize
        } else if n > all {
            self.turn(1);
            DAY + (n - all) as usize
        } else {
            DAY + n as usize
        }
    }
    /// Something was pressed; returns what the keyboard should be on, if that changes.
    pub fn act(&mut self, id: usize, now: &SYSTEMTIME) -> Option<usize> {
        match id {
            PREV => self.turn(-1),
            NEXT => self.turn(1),
            NOW => (self.month, self.picked) = ((now.wYear as i32, now.wMonth as u32), None),
            NEW => {
                (self.form, self.gone) = (Some(Form::default()), None);
                return Some(NAME);
            }
            CANCEL => {
                self.close_form();
                return Some(NEW);
            }
            UNDO => {
                if let Some(e) = self.gone.take() {
                    self.save(|l| l.push(e));
                }
            }
            NAME | TIME | ADD => {
                let f = self.form.as_mut()?;
                if id != ADD {
                    return Some(id);
                }
                let (title, time) = (f.name.value(), f.time.value());
                if title.is_empty() {
                    return Some(NAME);
                }
                let Some(time) = (if time.is_empty() { Some(time) } else { read_time(&time) }) else {
                    f.wrong = true;
                    self.note = Some("Write the time like 9:30 or 2 pm.".into());
                    return Some(TIME);
                };
                let day = self.picked.clone().unwrap_or_else(|| key(today(now)));
                self.save(|e| e.push(win::Event { id: win::now_ms().into(), title, date: day, time, cal: String::new() }));
                if self.note.is_none() {
                    self.form = None;
                    return Some(NEW);
                }
            }
            // (deleting is asked for with the button only, not with the row)
            DELETE..ROW if self.data.list.get(id - DELETE).is_some_and(|e| e.cal.is_empty()) => {
                let gone = self.data.list[id - DELETE].clone();
                self.save(|e| e.retain(|x| x.id != gone.id));
                self.gone = Some(gone).filter(|_| self.note.is_none());
            }
            _ if id > DAY && id <= DAY + 31 => {
                let k = key((self.month.0, self.month.1, (id - DAY) as u32));
                self.picked = (self.picked.as_ref() != Some(&k)).then_some(k);
            }
            _ => {}
        }
        None
    }
    fn save(&mut self, change: impl FnOnce(&mut Vec<win::Event>)) {
        self.note = None;
        match win::save_events(&self.data.uid, change) {
            Ok(list) => {
                self.data.list = list;
                self.data.list.extend(ics::list());
            }
            Err(e) => self.note = Some(format!("Couldn't save: {e}")),
        }
    }
}
fn today(now: &SYSTEMTIME) -> Date {
    (now.wYear as i32, now.wMonth as u32, now.wDay as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates() {
        assert_eq!([weekday((2026, 12, 26)), weekday((2024, 2, 29)), weekday((2000, 1, 1)), weekday((2027, 3, 1))], [5, 3, 5, 0]);
        assert_eq!([days_in(2024, 2), days_in(2026, 2), days_in(2000, 2), days_in(2100, 2), days_in(2026, 12)], [29, 28, 29, 28, 31]);
        assert_eq!(date("2026-02-28"), Some((2026, 2, 28)));
        assert!(["2026-02-30", "2026-13-01", "", "2026-1", "x-y-z"].iter().all(|d| date(d).is_none()));
    }
    #[test]
    fn walking_through_days() {
        let mut c = Calendar { data: win::Events { uid: String::new(), list: vec![] }, month: (2026, 12), picked: None, form: None, gone: None, note: None, h24: false };
        assert_eq!((c.go(DAY + 28, 7), c.month), (DAY + 4, (2027, 1)));
        assert_eq!((c.go(DAY + 1, -1), c.month), (DAY + 31, (2026, 12)));
        assert_eq!((c.go(DAY + 10, 1), c.month, c.weeks()), (DAY + 11, (2026, 12), 5));
    }
    #[test]
    fn times_as_people_write_them() {
        for (s, t) in [("9", "09:00"), ("9:30", "09:30"), ("930", "09:30"), ("9.30 pm", "21:30"), ("12am", "00:00"), ("12 PM", "12:00"), ("23:59", "23:59")] {
            assert_eq!(read_time(s).as_deref(), Some(t), "{s}");
        }
        for s in ["", "25", "9:7", "9:75", "13 pm", "noon", "12345", ":", "0 am"] {
            assert_eq!(read_time(s), None, "{s}");
        }
        assert_eq!((show_time("14:05", false), show_time("00:30", false), show_time("14:05", true)), ("2:05 PM".into(), "12:30 AM".into(), "14:05".into()));
    }
}
