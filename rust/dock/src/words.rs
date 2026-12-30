//! Words typed into Start's search that ask for something: "5 km to miles", "100 usd to eur", "time in tokyo", "volume 30",
//! "make it pink" in many languages, or a widget's name. (Ported from src/renderer/widgets/search.js.)
use crate::extra::Extra;
use crate::hub;
use crate::kit::Icon;
use crate::shelf::fold;
use crate::win::{self, Settings, Widget};
use crate::{dock, log, setup, sum, tz};
use windows::Win32::System::SystemInformation::GetSystemTime;

/// What is done when it is chosen.
#[derive(Clone, PartialEq, Debug)]
pub enum Order {
    Put(&'static str, serde_json::Value),
    Volume(f32),
    Mute(bool),
    Bright(u8),
    Dark(bool),
    Setup,
    /// A widget that is on the dock, by its number; one to put there, by its kind.
    Press(String),
    Add(&'static str),
}
#[derive(Clone, PartialEq, Debug)]
pub struct Say {
    pub icon: Icon,
    pub name: String,
    pub more: &'static str,
    pub what: Order,
}

const COLOURS: [(&str, &str, &str); 10] = [
    ("pink", "#ff4fa3", "pink rosa rose rosado pembe розовый розовым 粉 粉色 粉红 粉紅 ピンク 핑크 gulabi gulaabi गुलाबी گلابی وردي"),
    ("red", "#ff3b30", "red rojo rouge rot rosso vermelho kirmizi красный красным 红 紅 红色 赤 빨강 laal lal लाल لال سرخ أحمر merah"),
    ("orange", "#ff8a1f", "orange naranja arancione laranja turuncu оранжевый 橙 橙色 オレンジ 주황 narangi नारंगी نارنجی برتقالي oranye"),
    ("yellow", "#ffcc00", "yellow amarillo jaune gelb giallo amarelo sari жёлтый желтый 黄 黄色 黃色 노랑 peela pila पीला پیلا زرد أصفر kuning"),
    ("green", "#34c759", "green verde vert grun gruen yesil зелёный зеленый 绿 綠 绿色 緑 초록 hara हरा ہرا سبز أخضر hijau"),
    ("mint", "#00c7be", "mint teal turquoise turquesa turkis turchese бирюзовый 青绿 ミント firozi فیروزی"),
    ("blue", "#0a84ff", "blue azul bleu blau blu mavi синий синим 蓝 藍 蓝色 青 파랑 neela nila नीला نیلا آبی أزرق biru"),
    ("indigo", "#5e5ce6", "indigo índigo индиго 靛蓝 インディゴ"),
    ("purple", "#bf5af2", "purple violet morado purpura lila viola roxo mor фиолетовый 紫 紫色 보라 baingani jamuni बैंगनी जामुनी بینگنی بنفش بنفسجي ungu"),
    ("graphite", "#8e8e93", "graphite gray grey gris grau grigio cinza gri серый 灰 灰色 グレー surmai सलेटी خاکستری رمادي"),
];
/// Words that only carry a request: with these and a colour it is a clear one.
const FILLER: &str = "make it turn set change the dock colour color accent theme to into please go be all everything hazlo ponlo ponla pon de el la en couleur mets le rends mach es farbe auf rendi lo colore deixa cor fica yap renk сделай цвет в banao bana do kar karo kardo rang ko ka mein में का को रंग बनाओ करो कर दो کو رنگ بناؤ کرو کر دو میں jadikan warna اجعله لون";
const VOLUME: &str = "volume vol volumen lautstarke lautstaerke громкость 音量 볼륨 awaz aawaz awaaz आवाज آواز الصوت suara";
const MUTE: &str = "mute silence stumm silencio silenciar muet muto mudo sessiz 静音 ミュート chup خاموش चुप";
const UNMUTE: &str = "unmute 取消静音";
const BRIGHT: &str = "brightness brillo luminosite helligkeit luminosita brilho parlaklik яркость 亮度 明るさ 밝기 roshni रोशनी روشنی السطوع kecerahan";
const CORNERS: &str = "corner corners radius esquinas coins ecken angoli cantos kose углы 圆角 角丸 모서리 kone कोने کونے";
const DARK: &str = "dark mode|dark theme|night mode|modo oscuro|tema oscuro|mode sombre|theme sombre|dunkelmodus|dunkler modus|modalita scura|tema scuro|modo escuro|karanlik mod|темная тема|深色|暗色|ダークモード|다크 모드|dark kar do|الوضع الداكن";
const LIGHT: &str = "light mode|light theme|day mode|modo claro|tema claro|mode clair|theme clair|hellmodus|heller modus|modalita chiara|tema chiaro|aydinlik mod|светлая тема|浅色|亮色|ライトモード|라이트 모드|light kar do|الوضع الفاتح";
const TO: [&str; 9] = [" to ", " in ", " into ", " en ", " a ", " nach ", " em ", " в ", " को "];

fn is(w: &str, list: &str) -> bool {
    list.split(' ').any(|l| fold(l) == w)
}
/// What the words ask the dock to do, and widgets of that name.
pub fn asked(typed: &str, set: &Settings) -> Vec<Say> {
    let q = fold(typed);
    let words: Vec<&str> = q.split_whitespace().collect();
    let any = |list: &str| words.iter().any(|w| is(w, list));
    // (the whole number, so 1000 is too much and not 100)
    let n = words.iter().find_map(|w| w.trim_end_matches('%').parse::<f32>().ok());
    let per = n.filter(|n| (0.0..=100.0).contains(n));
    let say = |icon, name: String, more, what| Some(Say { icon, name, more, what });
    let colour = || {
        let c = COLOURS.iter().find(|c| any(c.2));
        let own = words.iter().find(|w| w.len() == 7 && w.starts_with('#') && w[1..].bytes().all(|b| b.is_ascii_hexdigit()));
        let (name, hex) = own.map(|w| (*w, *w)).or(c.map(|c| (c.0, c.1)))?;
        let rest = words.iter().any(|w| *w != hex && !c.is_some_and(|c| is(w, c.2)) && !is(w, FILLER));
        (!rest).then_some(())?;
        say(Icon::Pipette, format!("Make the accents {name}"), "Colour", Order::Put("tint", hex.into()))
    };
    let mut out: Vec<Say> = [
        colour(),
        if any(UNMUTE) { say(Icon::Loud, "Sound on".into(), "Volume", Order::Mute(false)) }
        else if any(MUTE) && words.len() < 3 { say(Icon::Mute, "Mute".into(), "Volume", Order::Mute(true)) }
        else { per.filter(|_| any(VOLUME)).and_then(|n| say(Icon::Loud, format!("Volume {n:.0}%"), "Sound", Order::Volume(n))) },
        per.filter(|_| any(BRIGHT)).and_then(|n| say(Icon::Sun, format!("Brightness {n:.0}%"), "Screen", Order::Bright(n.max(1.0) as u8))),
        n.filter(|n| any(CORNERS) && (4.0..=39.0).contains(n)).and_then(|n| say(Icon::Sliders, format!("Corners {n:.0} px"), "Between 4 and 39", Order::Put("radius", n.into()))),
        if DARK.split('|').any(|d| q.contains(d)) { say(Icon::Moon, "Dark mode".into(), "Windows", Order::Dark(true)) } else if LIGHT.split('|').any(|d| q.contains(d)) { say(Icon::Sun, "Light mode".into(), "Windows", Order::Dark(false)) } else { None },
        [("24", true), ("12", false)].into_iter().find(|h| [format!("{} hour", h.0), format!("{}h", h.0), format!("{} h", h.0)].iter().any(|s| q == *s || q.starts_with(&format!("{s} ")) || q.starts_with(&format!("{s}s"))) || q.starts_with(&format!("{}-hour", h.0)))
            .and_then(|h| say(Icon::Clock, format!("{}-hour clock", h.0), "Clocks on the dock", Order::Put("clock24", h.1.into()))),
        [("bigger", 1.0), ("larger", 1.0), ("smaller", -1.0)].into_iter().find(|w| words == [w.0] || (words.contains(&w.0) && words.contains(&"dock")))
            .map(|w| (w.1, (set.size + w.1 * 10.0).clamp(70.0, 115.0))).filter(|s| s.1 != set.size)
            .and_then(|(by, s)| say(Icon::Sliders, if by > 0.0 { "Bigger dock" } else { "Smaller dock" }.into(), "Size", Order::Put("size", s.into()))),
        (["dock settings", "landing settings", "widgets", "add widget", "add widgets"].contains(&&*q)).then(|| Say { icon: Icon::Sliders, name: "Landing's settings".into(), more: "Styles, look and widgets", what: Order::Setup }),
    ].into_iter().flatten().collect();
    if q.chars().count() > 1 {
        let named = setup::GROUPS.iter().flat_map(|g| g.1).filter(|k| !["apps", "divider", "launcher", "start"].contains(k)).filter_map(|k| {
            let what = Widget::read(&serde_json::json!({ "uid": "", "type": k, "settings": {} }), &serde_json::Value::Null)?.what;
            let ((name, icon), key) = (setup::title(what), fold(setup::title(what).0));
            (key.starts_with(&q) || (q.len() > 2 && key.contains(&q))).then(|| match set.widgets.iter().find(|w| w.what == what) {
                Some(w) => Say { icon, name: name.into(), more: "Widget on your dock", what: Order::Press(w.uid.clone()) },
                None => Say { icon, name: name.into(), more: "Widget, add it to the dock", what: Order::Add(k) },
            })
        });
        out.extend(named.take(2));
    }
    out
}
impl Order {
    /// Whether it is what Enter does at once. (A widget has only the same name.)
    pub fn first(&self) -> bool {
        !matches!(self, Order::Press(_) | Order::Add(_))
    }
    /// Does it. (Called while nothing holds the dock.)
    pub fn run(self) {
        let done = match self {
            Order::Put(k, v) => win::put(k, v),
            Order::Add(k) => win::add_widget(k, "", 0),
            Order::Volume(n) => { dock(|d| log("volume", d.sound(Some(n)))); return; }
            Order::Mute(on) => { dock(|d| if matches!(&d.now.sound, Some(Some(s)) if s.muted != on) { log("mute", d.sound(None)) }); return; }
            Order::Bright(_) | Order::Dark(_) => {
                dock(|d| hub::keep(vec![Extra::Bright, Extra::Dark], d.input));
                hub::act(match self { Order::Bright(n) => hub::Do::Bright(n), Order::Dark(on) => hub::Do::Dark(on), _ => return });
                dock(|d| d.ask_use());
                return;
            }
            Order::Setup => { dock(|d| log("settings", d.open_setup(None))); return; }
            Order::Press(uid) => return crate::press(&uid),
        };
        match done {
            Ok(()) => crate::reread(),
            Err(e) => crate::say(Default::default(), &format!("Couldn't save it: {e}")),
        }
    }
}

/// "5 km to miles": every way to take it apart into a number, what it is, and what it should be.
fn parts(q: &str) -> Vec<(Option<f64>, String, String)> {
    let mut out = Vec::new();
    for sep in TO {
        for (at, _) in q.match_indices(sep) {
            let (left, right) = (q[..at].trim(), q[at + sep.len()..].trim());
            let digits: String = left.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect();
            let from = if left.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '-' || c == '.') { left.trim_start_matches(|c: char| c.is_ascii_digit() || "-., ".contains(c)) } else { left.trim_end_matches(|c: char| c.is_ascii_digit() || "., ".contains(c)) };
            // (m2: the digit belongs to the name)
            let n = if digits.is_empty() { None } else if let Some(n) = left.strip_suffix(from).map(|n| n.replace([',', ' '], "")).filter(|n| !n.is_empty()) { n.parse().ok() } else { digits.parse().ok() };
            out.push((n, from.to_string(), right.to_string()));
        }
    }
    out
}
/// What it measures, how much of the first one it is, and its names.
const UNITS: [(u8, f64, &str); 45] = [
    (0, 1.0, "m meter meters metre metres"), (0, 1000.0, "km kilometer kilometers kilometre kilometres"), (0, 0.01, "cm centimeter centimeters"), (0, 0.001, "mm millimeter millimeters"), (0, 1609.344, "mi mile miles"), (0, 0.3048, "ft foot feet"), (0, 0.0254, "in inch inches \""), (0, 0.9144, "yd yard yards"),
    (1, 1.0, "kg kilo kilos kilogram kilograms"), (1, 0.001, "g gram grams"), (1, 1e-6, "mg"), (1, 0.45359237, "lb lbs pound pounds"), (1, 0.028349523, "oz ounce ounces"), (1, 6.35029318, "st stone"),
    (2, 1.0, "l liter liters litre litres"), (2, 0.001, "ml"), (2, 3.785411784, "gal gallon gallons"), (2, 0.2365882365, "cup cups"), (2, 0.0295735296, "floz"), (2, 0.473176473, "pint pints"),
    (3, 1.0, "km/h kmh kph"), (3, 1.609344, "mph"), (3, 3.6, "m/s mps"), (3, 1.852, "kn knot knots"),
    (4, 1.0, "B byte bytes"), (4, 1024.0, "KB"), (4, 1_048_576.0, "MB"), (4, 1_073_741_824.0, "GB"), (4, 1_099_511_627_776.0, "TB"),
    (5, 1.0, "s sec secs second seconds"), (5, 60.0, "min mins minute minutes"), (5, 3600.0, "h hr hrs hour hours"), (5, 86_400.0, "d day days"), (5, 604_800.0, "weeks wk week"),
    (6, 1.0, "m² m2 sqm"), (6, 0.09290304, "ft² ft2 sqft"), (6, 4046.8564224, "acres acre"), (6, 10_000.0, "ha hectare hectares"),
    (7, 1.0, "°C c celsius"), (7, 2.0, "°F f fahrenheit"), (7, 3.0, "K kelvin"),
    (8, 1.0, "W watt watts"), (8, 1000.0, "kW kilowatt kilowatts"), (8, 745.699872, "hp horsepower"), (8, 735.49875, "PS"),
];
fn round(v: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (v * k).round() / k
}
/// The answer as it is read, and as it is copied.
pub fn convert(typed: &str) -> Option<(String, String)> {
    let find = |n: &str| UNITS.iter().find(|u| u.2.split(' ').any(|w| w.to_lowercase() == n));
    parts(&typed.trim().to_lowercase()).into_iter().find_map(|(n, from, to)| {
        let (a, b, n) = (find(&from)?, find(&to)?, n?);
        (a.0 == b.0).then_some(())?;
        let name = b.2.split(' ').next()?;
        let v = if a.0 == 7 {
            // (1 is Celsius, 2 Fahrenheit, 3 Kelvin)
            let c = match a.1 as u8 { 3 => n - 273.15, 2 => (n - 32.0) * 5.0 / 9.0, _ => n };
            round(match b.1 as u8 { 3 => c + 273.15, 2 => c * 9.0 / 5.0 + 32.0, _ => c }, 2)
        } else {
            let v = n * a.1 / b.1;
            if v.abs() < 0.001 { v } else { round(v, 4) }
        };
        Some((format!("{} {name}", sum::text(v, ",")), sum::text(v, "")))
    })
}
const MONEY: &str = "$ USD dollar USD dollars USD € EUR euro EUR euros EUR £ GBP pound GBP pounds GBP ¥ JPY yen JPY ₹ INR rupee INR rupees INR rs INR rs. INR ₩ KRW won KRW ₽ RUB ₺ TRY dirham AED dirhams AED riyal SAR yuan CNY franc CHF francs CHF";
const CODES: &str = "AED AUD BDT BGN BHD BRL CAD CHF CLP CNY COP CZK DKK EGP EUR GBP HKD HUF IDR ILS INR ISK JPY KES KRW KWD LKR MAD MXN MYR NGN NOK NPR NZD OMR PEN PHP PKR PLN QAR RON RUB SAR SEK SGD THB TRY TWD UAH USD VND ZAR";
/// How much of which money, in which other.
pub fn money(typed: &str) -> Option<(f64, String, String)> {
    let code = |s: &str| {
        let all: Vec<&str> = MONEY.split(' ').collect();
        all.chunks(2).find(|c| c[0] == s).map(|c| c[1]).or_else(|| CODES.split(' ').find(|c| c.eq_ignore_ascii_case(s))).map(String::from)
    };
    parts(&typed.trim().to_lowercase()).into_iter().find_map(|(n, from, to)| Some((n.unwrap_or(1.0), code(&from)?, code(&to)?))).filter(|m| m.1 != m.2)
}
/// "time in tokyo", "tokyo time".
pub fn time(typed: &str, h24: bool) -> Option<(String, String)> {
    let q = fold(typed);
    let q = q.trim_end_matches(['?', '.', '!']);
    let place = ["time in ", "time at ", "time ", "what time is it in ", "what is the time in ", "what's the time in ", "hora en ", "heure a ", "uhrzeit in ", "waqt ", "samay "].iter().find_map(|p| q.strip_prefix(p)).or_else(|| q.strip_suffix(" time"))?;
    let zone = tz::place(place)?;
    let t = tz::split(tz::there(Some(&zone), tz::whole(&unsafe { GetSystemTime() }))?);
    let day = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][t.wDayOfWeek as usize % 7];
    let clock = if h24 { format!("{:02}:{:02}", t.wHour, t.wMinute) } else { format!("{}:{:02} {}", (t.wHour + 11) % 12 + 1, t.wMinute, if t.wHour < 12 { "AM" } else { "PM" }) };
    Some((format!("{clock}, {day}"), clock))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn units_and_money() {
        let c = |s: &str| convert(s).map(|a| a.0);
        for (s, a) in [("5 km to miles", "3.1069 mi"), ("5in to cm", "12.7 cm"), ("10 cm in in", "3.937 in"), ("100 f to c", "37.78 °C"), ("-40 c in f", "-40 °F"), ("1,500 g in kg", "1.5 kg"), ("2 gb to mb", "2,048 MB"), ("20 m2 to ft2", "215.2782 ft²"), ("90 min to hours", "1.5 h")] {
            assert_eq!(c(s).as_deref(), Some(a), "{s}");
        }
        assert!(["5 km to kg", "km to miles", "talk to me", "5 to 6", "how to c"].iter().all(|s| c(s).is_none()));
        let m = |s: &str| money(s);
        assert_eq!(m("100 usd to eur"), Some((100.0, "USD".into(), "EUR".into())));
        assert_eq!(m("$1,250.50 in inr"), Some((1250.5, "USD".into(), "INR".into())));
        assert_eq!(m("eur in dollars"), Some((1.0, "EUR".into(), "USD".into())));
        assert!(m("usd to usd").is_none() && m("back to the").is_none());
    }
    #[test]
    fn plain_words() {
        let mut set = win::settings();
        (set.size, set.widgets) = (100.0, vec![]);
        let what = |s: &str| asked(s, &set).into_iter().next().map(|s| s.what);
        assert_eq!(what("make it pink"), Some(Order::Put("tint", "#ff4fa3".into())));
        assert_eq!(what("हरा कर दो"), Some(Order::Put("tint", "#34c759".into())));
        assert_eq!(what("#12abEF"), Some(Order::Put("tint", "#12abef".into())));
        assert_eq!([what("volume 30"), what("Lautstärke 45%"), what("volume 1000"), what("brightness 60")], [Some(Order::Volume(30.0)), Some(Order::Volume(45.0)), None, Some(Order::Bright(60))]);
        assert_eq!([what("mute"), what("unmute"), what("dark mode"), what("24 hour clock")], [Some(Order::Mute(true)), Some(Order::Mute(false)), Some(Order::Dark(true)), Some(Order::Put("clock24", true.into()))]);
        assert_eq!([what("bigger dock"), what("corner radius 20")], [Some(Order::Put("size", 110f32.into())), Some(Order::Put("radius", 20f32.into()))]);
        assert_eq!([what("stopw"), what("orange juice recipe"), what("notes")], [Some(Order::Add("stopwatch")), None, None]);
    }
    #[test]
    fn time_elsewhere() {
        assert!(time("time in tokyo", true).is_some_and(|t| t.0.contains("day") && t.1.len() == 5) && time("New York time", false).is_some_and(|t| t.1.ends_with('M')));
        assert!(time("time machine", true).is_none() && time("screen time", true).is_none());
    }
}
