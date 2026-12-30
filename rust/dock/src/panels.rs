//! The panels of System, Battery, Volume, the keyboard's light and the weather (card() in widgets/system.js and controls.js), all from the parts of kit.rs.
use crate::cards::Card;
use crate::keys::{self, Shine};
use crate::media::{self, Player};
use crate::kit::*;
use crate::sense::{self, Now, Output, CPU, GPU};
use crate::tiles::{device, level, span, volume_icon, Level};
use crate::sky;
use crate::win::What;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};

pub const SLIDER: usize = 1;
const MUTE: usize = 2;
const FIRST: usize = 3;
const SECOND: usize = 4;
const CHART: usize = 10;
const OUTPUT: usize = 20;
/// Where the slider lies, from the panel's left edge.
const BED: (f32, f32) = (16.0, 288.0);
// shortcut: as many outputs as fit, when someone has more
const OUTPUTS: usize = 8;

pub struct Panel {
    pub what: What,
    pub now: Now,
    /// The part the chart shows.
    chart: usize,
    h24: bool,
    /// Of the keyboard.
    pub shine: Shine,
    pub player: Player,
    /// One of the smaller widgets.
    pub card: Card,
}
/// What pressing something asks for.
pub enum Act {
    Again,
    Mute,
    Output(String),
    /// A page of Windows' settings, or the Task Manager: the panel makes room for it.
    Open(&'static str),
    TaskManager,
    Light(u8),
    /// The keyboard has another colour.
    Shine,
    /// Ask for the weather again.
    Weather,
    Media(media::Do),
    /// The panel goes, then this; or it stays.
    Close(Box<dyn FnOnce()>),
    Do(Box<dyn FnOnce()>),
    /// The settings of its widget.
    Setup,
}

pub fn bytes(n: u64, digits: usize) -> String {
    let (mut n, mut i) = (n as f64, 0);
    while n >= 1024.0 && i < 4 {
        (n, i) = (n / 1024.0, i + 1);
    }
    format!("{n:.*} {}", if n >= 100.0 || i == 0 { 0 } else { digits }, ["B", "KB", "MB", "GB", "TB"][i])
}
/// The name people know a program by.
pub fn app(name: &str) -> String {
    const NAMES: [(&str, &str); 46] = [
        ("msedge", "Microsoft Edge"), ("chrome", "Google Chrome"), ("firefox", "Firefox"), ("brave", "Brave"), ("opera", "Opera"), ("code", "VS Code"), ("explorer", "File Explorer"),
        ("svchost", "Windows services"), ("dwm", "Desktop Window Manager"), ("msmpeng", "Microsoft Defender"), ("searchhost", "Windows Search"), ("ms-teams", "Microsoft Teams"), ("teams", "Microsoft Teams"),
        ("winword", "Word"), ("excel", "Excel"), ("powerpnt", "PowerPoint"), ("outlook", "Outlook"), ("olk", "Outlook"), ("spotify", "Spotify"), ("discord", "Discord"), ("steam", "Steam"), ("steamwebhelper", "Steam"),
        ("node", "Node.js"), ("powershell", "PowerShell"), ("pwsh", "PowerShell"), ("windowsterminal", "Windows Terminal"), ("taskmgr", "Task Manager"), ("audiodg", "Windows Audio"), ("csrss", "Windows (csrss)"),
        ("lsass", "Windows sign-in"), ("wmiprvse", "Windows Management"), ("runtimebroker", "Runtime Broker"), ("shellexperiencehost", "Windows Shell"), ("startmenuexperiencehost", "Start menu"),
        ("widgets", "Windows Widgets"), ("phoneexperiencehost", "Phone Link"), ("onedrive", "OneDrive"), ("whatsapp", "WhatsApp"), ("whatsapp.root", "WhatsApp"), ("telegram", "Telegram"), ("obs64", "OBS Studio"), ("vlc", "VLC"),
        ("nimbus dock", "Landing"), ("landing", "Landing"), ("nimbus-helper", "Landing helper"), ("memcompression", "Compressed memory"),
    ];
    let low = name.to_lowercase();
    NAMES.iter().find(|n| n.0 == low).map_or_else(|| {
        let mut c = name.chars();
        c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
    }, |n| n.1.to_string())
}

/// What the Battery panel says.
struct Charge {
    state: &'static str,
    sub: &'static str,
    when: String,
    watts: f32,
    /// Battery care stops the charging here.
    note: String,
}

impl Panel {
    /// `scale`: how many pixels a unit of the panel is.
    pub fn new(what: What, now: Now, h24: bool, shine: Shine, scale: f32) -> Panel {
        let player = if what == What::Media { Player::new(&now.media, scale) } else { Player::default() };
        Panel { what, now, chart: CPU, h24, shine, player, card: Card::default() }
    }
    pub fn with(self, card: Card) -> Panel {
        Panel { card, ..self }
    }
    /// The field that is typed in, and what Enter does.
    pub fn field(&mut self) -> Option<(&mut Field, usize)> {
        if self.card.kind.is_some() { self.card.typed() } else { Some((self.player.load.as_mut()?.field()?, crate::grab::FIND)) }
    }
    pub fn update(&mut self, now: &Now) {
        self.now = now.clone();
        if self.what == What::Media {
            self.player.update(&now.media);
        }
    }
    /// Its size, and the largest it can get.
    pub fn size(&self, g: &Shared) -> ((f32, f32), (f32, f32)) {
        match self.what {
            What::Volume => {
                let list = self.outputs();
                let h = |rows: f32| 68.0 + 42.0 + 39.0 + rows + 64.0;
                ((320.0, h(list.iter().map(row_height).sum::<f32>().max(40.0))), (320.0, h(OUTPUTS as f32 * 49.0)))
            }
            What::Battery => {
                let most = (320.0, 412.0);
                let h = match &self.now.battery {
                    Some(None) => 212.0,
                    _ => 318.0 + self.charge().filter(|c| !c.note.is_empty()).map_or(0.0, |c| 26.0 + note_height(g, &c.note)),
                };
                ((320.0, h), most)
            }
            What::Keys => ((keys::SIZE.0, keys::height(&self.now, &self.shine)), keys::SIZE),
            What::Weather => (sky::SIZE, sky::SIZE),
            What::Media => self.player.size(),
            What::Extra(_) => self.card.size(&self.now),
            _ => ((360.0, 541.0), (360.0, 541.0)),
        }
    }
    pub fn paint(&self, ui: &mut Ui) {
        match self.what {
            What::Volume => self.volume(ui),
            What::Battery => self.battery(ui),
            What::Keys => keys::paint(ui, &self.now, &self.shine),
            What::Media => self.player.paint(ui, self.outputs()),
            What::Weather => sky::paint(ui, &self.now.weather, self.h24),
            What::Extra(_) => self.card.paint(ui, &self.now, self.h24),
            _ => self.system(ui),
        }
    }
    pub fn act(&mut self, id: usize) -> Option<Act> {
        if self.card.kind.is_some() {
            return self.card.act(id, &self.now);
        }
        if self.what == What::Media {
            return self.player.act(id, &self.now.outputs.as_deref().unwrap_or_default()[..self.outputs().len()]);
        }
        Some(match (self.what, id) {
            (What::Volume, MUTE) => Act::Mute,
            (What::Volume, FIRST) => Act::Open("ms-settings:apps-volume"),
            (What::Volume, SECOND) => Act::Open("ms-settings:sound"),
            (What::Volume, i) if i >= OUTPUT => Act::Output(self.outputs().get(i - OUTPUT).filter(|o| !o.on)?.id.clone()),
            (What::Battery, FIRST) => Act::Open("ms-settings:batterysaver"),
            (What::Battery, SECOND) => Act::Open("ms-settings:powersleep"),
            (What::Keys, i) if (keys::LEVEL..keys::LEVEL + 4).contains(&i) => Act::Light((i - keys::LEVEL) as u8),
            (What::Keys, i) => { self.shine.act(i).then_some(())?; Act::Shine }
            (What::Weather, sky::AGAIN) => Act::Weather,
            (What::System, FIRST) => Act::TaskManager,
            (What::System, i) if (CHART..CHART + 3).contains(&i) => { self.chart = i - CHART; Act::Again }
            _ => return None,
        })
    }
    /// How loud a place on the slider is.
    pub fn slide(x: f32) -> f32 {
        ((x - BED.0) / BED.1 * 100.0).round().clamp(0.0, 100.0)
    }

    fn system(&self, ui: &mut Ui) {
        let (t, now, (cpu, threads, ghz)) = (ui.t, &self.now, sense::pc());
        ui.head(360.0, Icon::Activity, "System", &[cpu.clone(), format!("{threads} threads"), format!("on for {}", span(sense::up()))].join(" · "));

        let heat = now.heat.map_or(String::new(), |h| format!(" · {h}°C"));
        let memory = format!("{} of {}", bytes(now.mem.0, 1), bytes(now.mem.1, 0));
        let w = (328.0 - 16.0) / 3.0;
        for (i, (name, col, sub)) in [("CPU", t.live, format!("{ghz:.1} GHz{heat}")), ("RAM", t.good, memory), ("GPU", t.warn, "3D engine".to_string())].into_iter().enumerate() {
            let r = rect(16.0 + i as f32 * (w + 8.0), 68.0, w, 104.0);
            ui.group(r);
            let v = now.last(i);
            let p = v.unwrap_or(0.0);
            let col = if p >= 90.0 { t.hot } else if p >= 70.0 { t.warn } else { col };
            let (cy, radius) = (r.y + 53.8, 35.5);
            ui.p.arc(r.cx(), cy, radius, 7.3, -0.25, 0.25, t.track);
            ui.p.arc(r.cx(), cy, radius, 7.3, -0.25, -0.25 + p / 200.0, col);
            let text = v.map_or(if i == GPU { "n/a".into() } else { "–".to_string() }, |v| format!("{v}%"));
            ui.text(&text, rect(r.x, r.y + 48.5, r.w, 0.0), XL, HEAVY, t.fg, Align::Center);
            ui.text(name, rect(r.x, r.y + 72.5, r.w, 0.0), SM, SEMIBOLD, t.fg, Align::Center);
            ui.text(if v.is_some() { &sub } else { "" }, rect(r.x + 4.0, r.y + 89.0, r.w - 8.0, 0.0), 10.5, REGULAR, t.fg2, Align::Center);
        }

        let r = rect(16.0, 180.0, 328.0, 98.0);
        ui.group(r);
        ui.choices(CHART, rect(r.x + 10.0, r.y + 8.0, r.w - 20.0, 26.0), &["CPU", "RAM", "GPU"], self.chart);
        let (a, l) = (rect(r.x + 10.0, r.y + 43.0, r.w - 20.0, 48.0), &now.log[self.chart]);
        if l.len() < 2 {
            ui.text("Collecting…", a, SM, REGULAR, t.fg2, Align::Center);
        } else {
            let top = l.iter().fold(25.0f32, |a, b| a.max(*b)) * 1.1;
            ui.p.chart(a, &l.iter().map(|v| v / top).collect::<Vec<_>>(), 2.0, t.live, true);
        }

        ui.section(294.0, "Busiest apps · CPU");
        let g = rect(16.0, 317.0, 328.0, 160.0);
        ui.group(g);
        if now.procs.is_empty() {
            ui.text("Measuring…", rect(g.x + 12.0, g.y, 200.0, 40.0), SM, REGULAR, t.fg2, Align::Left);
        }
        for (i, p) in now.procs.iter().enumerate() {
            let y = g.y + i as f32 * 40.0;
            if i > 0 {
                ui.line(g.x + 12.0, y, g.w - 24.0);
            }
            let (main, rest) = (format!("{:.1}%", p.cpu), format!(" · {}", bytes(p.mem, 1)));
            let (right, wide) = (g.right() - 12.0, ui.p.measure(&rest, SM, REGULAR));
            let lead = ui.p.measure(&main, SM, SEMIBOLD);
            let row = rect(g.x + 12.0, y + 16.5, g.w - 40.0 - wide - lead, 0.0);
            ui.text(&app(&p.name), row, SM, REGULAR, t.fg, Align::Left);
            ui.text(&rest, rect(right - wide - 1.0, y + 20.0, wide + 2.0, 0.0), SM, REGULAR, t.fg2, Align::Left);
            ui.text(&main, rect(right - wide - lead - 2.0, y + 20.0, lead + 2.0, 0.0), SM, SEMIBOLD, t.fg, Align::Left);
            let part = p.cpu / now.procs[0].cpu.max(0.01); // (beside the busiest)
            let bar = rect(row.x, y + 29.0, row.w.min(140.0), 3.0);
            ui.p.fill(bar, 1.5, t.track);
            ui.p.fill(rect(bar.x, bar.y, bar.w * part.clamp(0.02, 1.0), 3.0), 1.5, t.live);
        }
        ui.action(FIRST, rect(16.0, 491.0, 328.0, 34.0), Icon::Activity, "Task Manager");
    }

    fn charge(&self) -> Option<Charge> {
        let b = self.now.battery.as_ref()?.as_ref()?;
        let c = self.now.cells.as_ref();
        let care = c.is_some() && b.plugged && !b.charging && (55..100).contains(&b.percent);
        let rate = c.map_or(0, |c| c.rate);
        // (in hours from mWh and mW)
        let time = |mwh: u32, mw: i32| if mw > 0 && mwh > 0 { span((mwh as f64 / mw as f64 * 3600.0) as u64) } else { String::new() };
        let full = c.map_or(String::new(), |c| time(c.full.saturating_sub(c.now), c.rate));
        let left = c.map_or(String::new(), |c| time(c.now, -c.rate));
        Some(Charge {
            state: if care { "Plugged in, not charging" } else if !b.plugged { "On battery" } else if b.percent >= 100 { "Fully charged" } else { "Charging" },
            sub: if care { "Battery care is on" } else if b.plugged { "On the charger" } else { "Running on battery" },
            when: match (b.plugged, b.left) {
                (true, _) => if full.is_empty() { full } else { format!("{full} to full") },
                (_, l) if l > 0 => format!("{} left", span(l as u64)),
                _ => if left.is_empty() { "Working out time left…".into() } else { format!("about {left} left") },
            },
            watts: (if b.plugged { rate } else { -rate }).max(0) as f32 / 1000.0,
            note: if care { format!("Charging stops at {}% to keep the battery healthy (ASUS battery care). Turn it off in MyASUS or Armoury Crate for a full charge.", b.percent) } else { String::new() },
        })
    }
    fn battery(&self, ui: &mut Ui) {
        let t = ui.t;
        let (Some(Some(b)), Some(c)) = (&self.now.battery, self.charge()) else {
            ui.head(320.0, Icon::Battery, "Battery", "");
            ui.p.circle(160.0, 109.0, 23.0, t.module_hover);
            ui.icon(Icon::Plug, 160.0, 109.0, 22.0, 2.0, t.fg2);
            ui.text("No battery", rect(16.0, 151.0, 288.0, 0.0), MD, BOLD, t.fg, Align::Center);
            ui.text("This PC runs on mains power.", rect(16.0, 174.0, 288.0, 0.0), SM, REGULAR, t.fg2, Align::Center);
            return;
        };
        ui.head(320.0, Icon::Battery, "Battery", c.sub);
        let lit = level(b);
        // (a battery that is just fine needs no colour of its own)
        let col = if !b.plugged && lit == Level::Good { t.fg } else { lit.color(&t) };
        let mid = (66.0, 118.0);
        ui.p.ring(mid.0, mid.1, 41.5, 9.0, b.percent as f32 / 100.0, col, t.track);
        ui.icon(if b.plugged { Icon::Charging } else if b.percent <= 20 { Icon::BatteryLow } else { Icon::Battery }, mid.0, mid.1, 26.0, 2.0, if col == t.good { t.good_ink } else { col });
        let (x, w) = (130.0, 174.0);
        let up = mid.1 - if c.when.is_empty() { 27.0 } else { 36.5 };
        ui.text(&format!("{}%", b.percent), rect(x, up + 15.0, w, 0.0), 30.0, HEAVY, t.fg, Align::Left);
        ui.text(c.state, rect(x, up + 45.0, w, 0.0), MD, SEMIBOLD, t.fg, Align::Left);
        ui.text(&c.when, rect(x, up + 64.5, w, 0.0), SM, REGULAR, t.fg2, Align::Left);

        let cells = self.now.cells.as_ref().filter(|c| c.full > 0);
        let some = |s: Option<String>| s.unwrap_or("–".into());
        let watts = if c.watts <= 0.5 { "0 W".into() } else if c.watts < 10.0 { format!("{:.1} W", c.watts) } else { format!("{:.0} W", c.watts) };
        let tiles = [
            (Icon::Zap, "Power", if self.now.cells.is_some() { watts } else { "–".into() }, if !b.plugged { "being used" } else if c.watts > 0.5 { "going in" } else { "idle" }.to_string()),
            (Icon::Heart, "Health", some(cells.filter(|c| c.new > 0).map(|c| format!("{}%", (c.full as f32 / c.new as f32 * 100.0).round().min(100.0)))), cells.map_or(String::new(), |c| if c.cycles > 0 { format!("{} cycles", c.cycles) } else { "of when new".into() })),
            (Icon::Battery, "Holds", some(cells.map(|c| format!("{:.0} Wh", c.full as f32 / 1000.0))), cells.filter(|c| c.new > 0).map_or(String::new(), |c| format!("new: {:.0} Wh", c.new as f32 / 1000.0))),
        ];
        let w = (288.0 - 16.0) / 3.0;
        for (i, (icon, name, value, sub)) in tiles.into_iter().enumerate() {
            let r = rect(16.0 + i as f32 * (w + 8.0), 178.0, w, 76.0);
            ui.group(r);
            ui.icon(icon, r.x + 18.0, r.y + 17.5, 12.0, 2.4, t.fg);
            ui.text(name, rect(r.x + 28.0, r.y + 17.5, r.w - 32.0, 0.0), XS, REGULAR, t.fg2, Align::Left);
            ui.text(&value, rect(r.x + 12.0, r.y + 40.0, r.w - 16.0, 0.0), XL, BOLD, t.fg, Align::Left);
            ui.text(&sub, rect(r.x + 12.0, r.y + 60.0, r.w - 14.0, 0.0), XS, REGULAR, t.fg2, Align::Left);
        }
        let mut y = 254.0;
        if !c.note.is_empty() {
            let r = rect(16.0, y + 10.0, 288.0, note_height(ui.p.shared(), &c.note) + 16.0);
            ui.p.fill(r, 12.0, t.good.alpha(0.1));
            ui.p.text(&c.note, r.inset(12.0, 8.0), TextStyle { size: XS, weight: REGULAR, align: Align::Left, color: t.fg2, wrap: true });
            y = r.bottom();
        }
        pair(ui, y + 14.0, (Icon::Leaf, "Battery saver"), (Icon::Settings, "Power settings"));
    }

    /// The devices there are to play on.
    fn outputs(&self) -> &[Output] {
        self.now.outputs.as_ref().map_or(&[], |o| &o[..o.len().min(OUTPUTS)])
    }
    fn volume(&self, ui: &mut Ui) {
        let t = ui.t;
        let s = self.now.sound.as_ref().and_then(|s| s.as_ref());
        let none = self.now.sound == Some(None);
        ui.head(320.0, Icon::Loud, "Sound", s.map_or(if none { "Nothing to play on" } else { "" }, |s| device(&s.device).0));
        let r = rect(BED.0, 68.0, BED.1, 42.0);
        let (v, muted) = s.map_or((0.0, none), |s| (s.level, s.muted));
        ui.slider(SLIDER, r, v / 100.0, if muted { t.fg.alpha(0.28) } else { t.light });
        let b = rect(r.x + 6.0, r.y + 6.0, 30.0, 30.0);
        if ui.is_hot(MUTE) {
            ui.p.fill(b, 15.0, Color::WHITE.alpha(0.22));
        }
        ui.icon(s.map_or(Icon::Mute, volume_icon), b.cx(), b.cy(), 17.0, 2.2, t.fg);
        ui.ring(MUTE, b, 15.0);
        ui.hit(MUTE, b);
        ui.text(&if none { "No output".into() } else if muted { "Muted".into() } else { format!("{}%", v.round()) }, rect(r.x, r.y, r.w - 14.0, r.h), SM, SEMIBOLD, t.fg, Align::Right);

        ui.section(126.0, "Play sound on");
        let list = self.outputs();
        let mut g = rect(16.0, 149.0, 288.0, list.iter().map(row_height).sum::<f32>().max(40.0));
        ui.group(g);
        if list.is_empty() {
            ui.text(if self.now.outputs.is_some() { "No speakers or headphones" } else { "Looking…" }, rect(g.x + 12.0, g.y, 250.0, 40.0), SM, REGULAR, t.fg2, Align::Left);
        }
        for (i, o) in list.iter().enumerate() {
            let (row, id) = (rect(g.x, g.y, g.w, row_height(o)), OUTPUT + i);
            if i > 0 {
                ui.line(row.x + 46.0, row.y, row.w - 58.0);
            }
            if ui.is_hot(id) && !o.on {
                ui.p.fill(row.inset(4.0, 4.0), 12.0, t.module);
            }
            let ic = rect(row.x + 12.0, row.cy() - 12.0, 24.0, 24.0);
            ui.p.fill(ic, 8.0, if o.on { t.accent.alpha(0.16) } else { t.module_hover });
            let low = o.name.to_lowercase();
            let ears = ["headphone", "headset", "buds", "airpods", "earphone"].iter().any(|w| low.contains(w));
            ui.icon(if ears { Icon::Headphones } else { Icon::Speaker }, ic.cx(), ic.cy(), 15.0, 2.1, if o.on { t.accent } else { t.fg2 });
            let (name, by) = device(&o.name);
            let at = |y: f32| rect(row.x + 46.0, y, row.w - 84.0, 0.0);
            ui.text(name, at(if by.is_empty() { row.cy() } else { row.y + 16.5 }), SM, if o.on { SEMIBOLD } else { REGULAR }, t.fg, Align::Left);
            ui.text(by, at(row.y + 33.0), XS, REGULAR, t.fg2, Align::Left);
            if o.on {
                ui.icon(Icon::Check, row.right() - 20.0, row.cy(), 15.0, 2.6, t.accent);
            } else {
                ui.ring(id, row.inset(4.0, 4.0), 12.0);
                ui.hit(id, row);
            }
            g.y += row.h;
            g.h -= row.h;
        }
        pair(ui, if list.is_empty() { g.bottom() } else { g.y } + 14.0, (Icon::Sliders, "Volume mixer"), (Icon::Settings, "Sound settings"));
    }
}
fn row_height(o: &Output) -> f32 {
    if device(&o.name).1.is_empty() { 40.0 } else { 49.0 }
}
fn note_height(g: &Shared, note: &str) -> f32 {
    g.measure(note, XS, REGULAR, Some(264.0)).1
}
/// The two buttons at the bottom.
fn pair(ui: &mut Ui, y: f32, a: (Icon, &str), b: (Icon, &str)) {
    let r = |i: f32| -> Rect { rect(16.0 + i * 148.0, y, 140.0, 34.0) };
    ui.action(FIRST, r(0.0), a.0, a.1);
    ui.action(SECOND, r(1.0), b.0, b.1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sense::{Battery, Cells};
    #[test]
    fn words() {
        assert_eq!([bytes(512, 1), bytes(7_650_000_000, 1), bytes(16_800_000_000, 0), bytes(268_435_456, 1)], ["512 B", "7.1 GB", "16 GB", "256 MB"]);
        assert_eq!([app("chrome"), app("someTool"), app("")], ["Google Chrome", "SomeTool", ""]);
        assert_eq!([Panel::slide(16.0), Panel::slide(160.0), Panel::slide(900.0)], [0.0, 50.0, 100.0]);
    }
    #[test]
    fn what_the_battery_does() {
        let c = |percent, plugged, charging, left, rate| {
            let now = Now { battery: Some(Some(Battery { percent, plugged, charging, left })), cells: Some(Cells { rate, now: 40_000, full: 50_000, new: 60_000, cycles: 0 }), ..Default::default() };
            let c = Panel::new(What::Battery, now, false, Shine::of(&crate::win::Widget::of(What::Keys, false)), 1.0).charge().unwrap();
            (c.state, c.when, c.watts, c.note.is_empty())
        };
        assert_eq!(c(80, true, true, 0, 20_000), ("Charging", "30m to full".into(), 20.0, true));
        assert_eq!(c(80, true, false, 0, 0), ("Plugged in, not charging", String::new(), 0.0, false)); // (battery care)
        assert_eq!(c(100, true, false, 0, 0), ("Fully charged", String::new(), 0.0, true));
        assert_eq!(c(80, false, false, 5400, -10_000), ("On battery", "1h 30m left".into(), 10.0, true));
        assert_eq!(c(80, false, false, 0, -10_000), ("On battery", "about 4h 0m left".into(), 10.0, true));
    }
}
