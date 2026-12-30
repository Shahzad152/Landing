//! Time zones as Windows knows them, also under the names other systems use (Europe/Berlin), and days as numbers.
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Time::*;

pub type Zone = DYNAMIC_TIME_ZONE_INFORMATION;

/// Days since 1970, and back.
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = y - (m < 3) as i64;
    let e = y.div_euclid(400);
    let n = y - e * 400;
    e * 146_097 + n * 365 + n / 4 - n / 100 + (153 * ((m + 9) % 12) + 2) / 5 + d - 1 - 719_468
}
pub fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let e = z.div_euclid(146_097);
    let n = z - e * 146_097;
    let y = (n - n / 1460 + n / 36_524 - n / 146_096) / 365;
    let n = n - (365 * y + y / 4 - y / 100);
    let m = (5 * n + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    (y + e * 400 + (month < 3) as i64, month, n - (153 * m + 2) / 5 + 1)
}
/// Seconds since 1970 as a date and a time, and back.
pub fn split(s: i64) -> SYSTEMTIME {
    let (y, m, d) = date(s.div_euclid(86_400));
    let t = s.rem_euclid(86_400);
    SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, wDayOfWeek: (s.div_euclid(86_400) + 4).rem_euclid(7) as u16, wHour: (t / 3600) as u16, wMinute: (t / 60 % 60) as u16, wSecond: (t % 60) as u16, wMilliseconds: 0 }
}
pub fn whole(t: &SYSTEMTIME) -> i64 {
    days(t.wYear as i64, t.wMonth as i64, t.wDay as i64) * 86_400 + t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64
}
/// What a clock shows there at this moment, summer time and all. (No zone: here.)
pub fn there(zone: Option<&Zone>, utc: i64) -> Option<i64> {
    let mut out = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTimeEx(zone.map(|z| z as *const _), &split(utc), &mut out).ok()? };
    Some(whole(&out))
}
/// The moment when a clock there shows this.
pub fn moment(zone: Option<&Zone>, shown: i64) -> Option<i64> {
    let mut out = SYSTEMTIME::default();
    unsafe { TzSpecificLocalTimeToSystemTimeEx(zone.map(|z| z as *const _), &split(shown), &mut out).ok()? };
    Some(whole(&out))
}

/// A zone by Windows' name for it, or by the one with a slash.
pub fn zone(name: &str) -> Option<Zone> {
    thread_local!(static KNOWN: RefCell<HashMap<String, Option<Zone>>> = RefCell::default());
    KNOWN.with_borrow_mut(|k| k.entry(name.into()).or_insert_with(|| if name.contains('/') { by_key(&windows_name(name)?) } else { by_key(name) }).as_ref().copied())
}
fn by_key(key: &str) -> Option<Zone> {
    (0..).map_while(|i| { let mut d = Zone::default(); (unsafe { EnumDynamicTimeZoneInformation(i, &mut d) } == 0).then_some(d) })
        .find(|d| String::from_utf16_lossy(&d.TimeZoneKeyName).split('\0').next() == Some(key))
}
/// Windows' name of a zone called like Europe/Berlin. (Its own list of them, loaded only when one is asked for.)
fn windows_name(name: &str) -> Option<String> {
    type Ask = unsafe extern "C" fn(*const u16, i32, *mut u16, i32, *mut i32) -> i32;
    unsafe {
        let lib = LoadLibraryExW(w!("icuin.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let ask: Ask = std::mem::transmute(GetProcAddress(lib, s!("ucal_getWindowsTimeZoneID"))?);
        let (id, mut out, mut bad) = (name.encode_utf16().collect::<Vec<_>>(), [0u16; 128], 0);
        let n = ask(id.as_ptr(), id.len() as i32, out.as_mut_ptr(), out.len() as i32, &mut bad);
        (bad <= 0 && n > 0).then(|| String::from_utf16_lossy(&out[..n as usize]))
    }
}

/// Places that aren't the name of a zone.
const PLACES: [(&str, &str); 16] = [
    ("America/Los_Angeles", "san francisco,sf,la,seattle,pacific time"), ("America/New_York", "nyc,boston,miami,washington,atlanta,usa,us,america,eastern time"), ("America/Chicago", "dallas,houston,austin,central time"), ("America/Denver", "mountain time"),
    ("Asia/Kolkata", "delhi,new delhi,mumbai,bangalore,bengaluru,chennai,hyderabad,india"), ("Asia/Karachi", "lahore,islamabad,pakistan"), ("Asia/Shanghai", "beijing,china,shenzhen"), ("Asia/Tokyo", "japan,osaka"), ("Asia/Seoul", "korea,south korea"),
    ("Europe/London", "uk,england,edinburgh"), ("Europe/Berlin", "germany,munich,hamburg,frankfurt"), ("Europe/Paris", "france"), ("Europe/Madrid", "spain,barcelona"), ("Europe/Rome", "italy,milan"), ("Asia/Dubai", "uae,abu dhabi"), ("Asia/Riyadh", "saudi,saudi arabia,jeddah,mecca"),
];
const MORE: [(&str, &str); 12] = [
    ("Asia/Qatar", "doha,qatar"), ("Australia/Sydney", "australia,canberra"), ("America/Toronto", "canada,ottawa"), ("America/Sao_Paulo", "brazil,rio,brasilia"), ("Europe/Moscow", "russia"), ("Europe/Istanbul", "turkey,ankara"), ("Africa/Cairo", "egypt"), ("Africa/Lagos", "nigeria"),
    ("Africa/Nairobi", "kenya"), ("Asia/Ho_Chi_Minh", "vietnam,hanoi"), ("Asia/Jakarta", "indonesia"), ("Asia/Bangkok", "thailand"),
];
/// The zone of a city or a country.
pub fn place(name: &str) -> Option<Zone> {
    let p = crate::shelf::fold(name);
    if p.is_empty() {
        return None;
    }
    if let Some(z) = PLACES.iter().chain(&MORE).find(|z| z.1.split(',').any(|n| n == p)) {
        return zone(z.0);
    }
    let city = p.split(' ').map(|w| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1)).collect::<String>()).collect::<Vec<_>>().join("_");
    ["Europe", "Asia", "America", "Africa", "Australia", "Pacific", "Atlantic"].iter().find_map(|a| zone(&format!("{a}/{city}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_and_back() {
        assert_eq!([days(1970, 1, 1), days(2000, 3, 1), days(2026, 12, 27)], [0, 11_017, 20_814]);
        for d in [-1, 0, 59, 60, 11_016, 11_017, 20_814, 47_541] {
            let (y, m, n) = date(d);
            assert_eq!(days(y, m, n), d);
        }
        assert_eq!(split(days(2026, 12, 27) * 86_400).wDayOfWeek, 0); // a Sunday
    }
    #[test]
    fn far_away() {
        let noon = |m| days(2026, m, 15) * 86_400 + 12 * 3600;
        let off = |p: &str, m| (there(place(p).as_ref(), noon(m)).unwrap() - noon(m)) / 60;
        assert_eq!([off("New York", 1), off("new york", 7), off("tokyo", 7), off("India", 7), off("berlin", 7)], [-300, -240, 540, 330, 120]);
        assert_eq!(zone("W. Europe Standard Time").unwrap().Bias, zone("Europe/Berlin").unwrap().Bias);
        assert_eq!(moment(place("berlin").as_ref(), noon(7)), Some(noon(7) - 7200));
        assert!(place("nowhere at all").is_none() && place("").is_none() && zone("../x").is_none());
    }
}
