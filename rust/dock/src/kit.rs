//! What every floating surface is made of: Nimbus's inks, type, buttons, groups and icons for the liquid glass
//! (styles.css, body[data-glass="liquid"]), so a menu, a preview and a panel always look like one thing.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use std::time::Instant;

// --fs-*, --fw-*
pub const XS: f32 = 11.0;
pub const SM: f32 = 12.5;
pub const MD: f32 = 13.5;
pub const LG: f32 = 15.0;
pub const XL: f32 = 17.0;
pub const REGULAR: u16 = 400;
pub const MEDIUM: u16 = 500;
pub const SEMIBOLD: u16 = 600;
pub const BOLD: u16 = 650;
pub const HEAVY: u16 = 700;

#[derive(Clone, Copy)]
pub struct Tone {
    /// Dark text, on a bright wallpaper.
    pub black: bool,
    pub fg: Color,
    pub fg2: Color,
    pub fg3: Color,
    pub sep: Color,
    pub module: Color,
    pub module_hover: Color,
    /// Blue text and lines; and the one solid blue, with white on it.
    pub accent: Color,
    pub fill: Color,
    pub bad: Color,
    /// How something is doing, for dots, rings and lines; and what is not filled of them.
    pub live: Color,
    pub good: Color,
    /// Green for thin lines and words.
    pub good_ink: Color,
    pub warn: Color,
    pub hot: Color,
    pub track: Color,
    /// A slider: its bed in the glass, and the light that fills it.
    pub well: Color,
    pub light: Color,
    /// Over a blurred screen; and on top of another piece of glass.
    pub coat: Color,
    pub over: Color,
}
/// The colour things are drawn in instead of blue (0: blue), and whether glass is nearly closed.
static DYE: AtomicU32 = AtomicU32::new(0);
static SOLID: AtomicBool = AtomicBool::new(false);
pub fn dress(dye: Option<Color>, solid: bool) {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    DYE.store(dye.map_or(0, |c| 1 << 24 | b(c.r) << 16 | b(c.g) << 8 | b(c.b)), Relaxed);
    SOLID.store(solid, Relaxed);
}
/// How much of a coat covers what is behind it.
pub fn covered(c: Color) -> Color {
    if SOLID.load(Relaxed) { c.alpha(0.98) } else { c }
}
/// Hue from 0 to 6, how strong, and how light.
pub fn hsl_of(c: Color) -> (f32, f32, f32) {
    let (hi, lo) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let (l, d) = ((hi + lo) / 2.0, hi - lo);
    if d <= 0.0 {
        return (0.0, 0.0, l);
    }
    let h = if hi == c.r { (c.g - c.b) / d } else if hi == c.g { (c.b - c.r) / d + 2.0 } else { (c.r - c.g) / d + 4.0 };
    (h.rem_euclid(6.0), d / (1.0 - (2.0 * l - 1.0).abs()).max(0.001), l)
}
pub fn hsl(h: f32, s: f32, l: f32) -> Color {
    let c = |n: f32| { let k = (n + h * 2.0).rem_euclid(12.0); l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0) };
    Color { r: c(0.0), g: c(8.0), b: c(4.0), a: 1.0 }
}

impl Tone {
    pub fn new(black: bool) -> Tone {
        let mut t = Tone::plain(black);
        let dye = DYE.load(Relaxed);
        if dye > 0 {
            // (each as light as its place needs: white writing stands on `fill`)
            let (h, s, _) = hsl_of(rgb(dye & 0xffffff));
            (t.fill, t.accent, t.live) = (hsl(h, s * 0.9, 0.42), hsl(h, s, if black { 0.38 } else { 0.74 }), hsl(h, s, if black { 0.46 } else { 0.58 }));
        }
        (t.coat, t.over) = (covered(t.coat), covered(t.over));
        t
    }
    fn plain(black: bool) -> Tone {
        let fill = rgb(0x0071e3);
        if black {
            Tone {
                black, fill, fg: rgb(0x0d131c), fg2: rgb(0x263040), fg3: rgb(0x0d131c).alpha(0.76), sep: rgb(0x0d1e3c).alpha(0.12), module: Color::WHITE.alpha(0.34), module_hover: Color::WHITE.alpha(0.54),
                accent: rgb(0x0070eb), bad: rgb(0xd70015), live: rgb(0x007aff), good: rgb(0x28cd41), good_ink: rgb(0x1a8f2c), warn: rgb(0xff9500), hot: rgb(0xff3b30), track: rgb(0x0d1e3c).alpha(0.16), well: rgb(0x142850).alpha(0.1), light: Color::WHITE.alpha(0.8),
                coat: rgb(0xf9f8f8).alpha(0.734), over: rgb(0xf6f9fd).alpha(0.9),
            }
        } else {
            Tone {
                black, fill, fg: Color::WHITE, fg2: rgb(0xdde3f7), fg3: Color::WHITE.alpha(0.8), sep: Color::WHITE.alpha(0.13), module: Color::WHITE.alpha(0.08), module_hover: Color::WHITE.alpha(0.16),
                accent: rgb(0x80bfff), bad: rgb(0xff6961), live: rgb(0x0a84ff), good: rgb(0x30d158), good_ink: rgb(0x30d158), warn: rgb(0xff9f0a), hot: rgb(0xff453a), track: Color::WHITE.alpha(0.24), well: Color::BLACK.alpha(0.2), light: Color::WHITE.alpha(0.42),
                coat: rgb(0x19191b).alpha(0.707), over: rgb(0x222636).alpha(0.86),
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Close,
    Left,
    Right,
    Now,
    Plus,
    Search,
    Settings,
    Lock,
    Power,
    File,
    Text,
    Image,
    Video,
    Music,
    Folder,
    Globe,
    Enter,
    Open,
    Copy,
    Paste,
    Pin,
    Shield,
    Check,
    Activity,
    Mute,
    Quiet,
    Loud,
    Battery,
    BatteryLow,
    Charging,
    Zap,
    Heart,
    Leaf,
    Headphones,
    Speaker,
    Sliders,
    Plug,
    Keyboard,
    Offline,
    History,
    Up,
    Upward,
    Down,
    Back,
    Forward,
    Shuffle,
    Repeat,
    Play,
    Pause,
    Download,
    Link,
    Alert,
    Umbrella,
    Coat,
    Grid,
    Layers,
    Monitor,
    Cloud,
    Clock,
    Wifi,
    Bluetooth,
    NoBluetooth,
    Moon,
    Sun,
    Coffee,
    Bell,
    NoBell,
    Mic,
    NoMic,
    Trash,
    Cpu,
    Memory,
    Gpu,
    Heat,
    Drive,
    Calendar,
    Timer,
    Hourglass,
    Sums,
    Pipette,
    Gauge,
    Language,
    Undo,
    Flag,
    Camera,
    Leave,
    Plane,
    Windows,
    Board,
    Turbo,
}
impl Icon {
    /// Lucide's drawings on their 24 grid, as in icons.js (its circles and boxes written as paths).
    fn path(self) -> &'static str {
        match self {
            Icon::Close => "M18 6 6 18M6 6l12 12",
            Icon::Left => "M15 18l-6-6 6-6",
            Icon::Right => "M9 18l6-6-6-6",
            Icon::Plus => "M5 12h14M12 5v14",
            Icon::Now => "M11 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0",
            Icon::Search => "M21 21l-4.34-4.34M3 11a8 8 0 1 0 16 0a8 8 0 1 0-16 0",
            Icon::Settings => "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
            Icon::Lock => "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM7 11V7a5 5 0 0 1 10 0v4",
            Icon::Power => "M12 2v10M18.4 6.6a9 9 0 1 1-12.77.04",
            Icon::File => "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2zM14 2v5a1 1 0 0 0 1 1h5",
            Icon::Text => "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2zM14 2v5a1 1 0 0 0 1 1h5M10 9H8M16 13H8M16 17H8",
            Icon::Image => "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM7 9a2 2 0 1 0 4 0a2 2 0 1 0-4 0M21 15l-3.086-3.086a2 2 0 0 0-2.828 0L6 21",
            Icon::Video => "M16 13l5.223 3.482a.5.5 0 0 0 .777-.416V7.87a.5.5 0 0 0-.752-.432L16 10.5M4 6h10a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
            Icon::Music => "M21 16V3a1 1 0 0 0-1.28-.96l-10 2.917a1 1 0 0 0-.72.96V19M15 16a3 3 0 1 0 6 0a3 3 0 1 0-6 0M3 19a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
            Icon::Folder => "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
            Icon::Enter => "M20 4v7a4 4 0 0 1-4 4H4M9 10l-5 5 5 5",
            Icon::Open => "M6 14l1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2",
            Icon::Copy => "M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2zM4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2",
            Icon::Paste => "M9 2h6a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1zM16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2",
            Icon::Pin => "M12 17v5M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z",
            // (with arcs for its curves)
            Icon::Shield => "M20 13a10.5 10.5 0 0 1-8 9 10.5 10.5 0 0 1-8-9V6a1 1 0 0 1 1-1 12 12 0 0 0 7-3 12 12 0 0 0 7 3 1 1 0 0 1 1 1z",
            Icon::Activity => "M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2",
            Icon::Mute => "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298zM16.5 14.5l5-5M16.5 9.5l5 5",
            Icon::Quiet => "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298zM16 9a5 5 0 0 1 0 6",
            Icon::Loud => "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298zM16 9a5 5 0 0 1 0 6M19.364 18.364a9 9 0 0 0 0-12.728",
            Icon::Battery => "M22 14v-4M4 6h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
            Icon::BatteryLow => "M22 14v-4M6 14v-4M4 6h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
            Icon::Charging => "M11 7l-3 5h4l-3 5M14.856 6H16a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2.935M22 14v-4M5.14 18H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h2.936",
            Icon::Zap => "M15.914 4a1.5 1.5 0 0 0-2.474-1.561l-9 9A1.5 1.5 0 0 0 5.5 14h4.002a.5.5 0 0 1 .471.666L8.086 20a1.5 1.5 0 0 0 2.475 1.56l9-9A1.5 1.5 0 0 0 18.5 10h-3.997a.5.5 0 0 1-.472-.667z",
            Icon::Heart => "M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5a8 8 0 0 1-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15a8 8 0 0 1-3-5.5",
            Icon::Leaf => "M11 20a10 10 0 0 0 10-10 25.9 25.9 0 0 0-1.04-7.281 1 1 0 0 0-1.755-.325a11 11 0 0 1-8.405 3.706A7 7 0 0 0 11 20M2 21a5 5 0 0 1 2.911-4.544a14 14 0 0 0 6.089-3.456",
            Icon::Headphones => "M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3",
            Icon::Speaker => "M6 2h12a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zM12 6h.01M8 14a4 4 0 1 0 8 0a4 4 0 1 0-8 0M12 14h.01",
            Icon::Sliders => "M10 5H3M12 19H3M14 3v4M16 17v4M21 12h-9M21 19h-5M21 5h-7M8 10v4M8 12H3",
            Icon::Plug => "M6.3 20.3a2.4 2.4 0 0 0 3.4 0L12 18l-6-6-2.3 2.3a2.4 2.4 0 0 0 0 3.4ZM2 22l3-3M7.5 13.5L10 11M10.5 16.5L13 14M18 3l-4 4h6l-4 4",
            Icon::Keyboard => "M10 8h.01M12 12h.01M14 8h.01M16 12h.01M18 8h.01M6 8h.01M7 16h10M8 12h.01M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z",
            Icon::Offline => "M12 20h.01M8.5 16.429a5 5 0 0 1 7 0M5 12.859a10 10 0 0 1 5.17-2.69M19 12.859a10 10 0 0 0-2.007-1.523M2 8.82a15 15 0 0 1 4.177-2.643M22 8.82a15 15 0 0 0-11.288-3.764M2 2l20 20",
            Icon::History => "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5M12 7v5l4 2",
            Icon::Up => "M18 15l-6-6-6 6",
            Icon::Upward => "M5 12l7-7 7 7M12 19V5",
            Icon::Down => "M12 5v14M19 12l-7 7-7-7",
            Icon::Back => "M17.971 4.285A2 2 0 0 1 21 6v12a2 2 0 0 1-3.029 1.715l-9.997-5.998a2 2 0 0 1-.003-3.432zM3 20V4",
            Icon::Forward => "M21 4v16M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z",
            Icon::Play => "M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z",
            Icon::Pause => "M15 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1h-3a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM6 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z",
            Icon::Shuffle => "M18 14l4 4-4 4M18 2l4 4-4 4M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-8.6a4 4 0 0 1 3.3-1.7H22M2 6h1.972a4 4 0 0 1 3.6 2.2M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45",
            Icon::Repeat => "M17 2l4 4-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v1a4 4 0 0 1-4 4H3",
            Icon::Download => "M12 15V3M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5",
            Icon::Link => "M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71",
            Icon::Alert => "M21.73 18l-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3M12 9v4M12 17h.01",
            Icon::Layers => "M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83zM2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17",
            Icon::Grid => "M3 3h7v7H3zM14 3h7v7h-7zM14 14h7v7h-7zM3 14h7v7H3z",
            Icon::Monitor => "M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM8 21h8M12 17v4",
            Icon::Cloud => "M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z",
            Icon::Clock => "M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0M12 6v6l4 2",
            Icon::Umbrella => "M12 13v7a2 2 0 0 0 4 0M12 2v2M20.992 13a1 1 0 0 0 .97-1.274 10.284 10.284 0 0 0-19.923 0A1 1 0 0 0 3 13z",
            Icon::Coat => "M20.38 3.46L16 2a4 4 0 0 1-8 0L3.62 3.46a2 2 0 0 0-1.34 2.23l.58 3.47a1 1 0 0 0 .99.84H6v10a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V10h2.15a1 1 0 0 0 .99-.84l.58-3.47a2 2 0 0 0-1.34-2.23z",
            Icon::Wifi => "M12 20h.01M2 8.82a15 15 0 0 1 20 0M5 12.859a10 10 0 0 1 14 0M8.5 16.429a5 5 0 0 1 7 0",
            Icon::Bluetooth => "M7 7l10 10-5 5V2l5 5L7 17",
            Icon::NoBluetooth => "M17 17l-5 5V12l-5 5M2 2l20 20M14.5 9.5L17 7l-5-5v4.5",
            Icon::Moon => "M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401",
            Icon::Sun => "M8 12a4 4 0 1 0 8 0a4 4 0 1 0-8 0M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41",
            Icon::Coffee => "M10 2v2M14 2v2M16 8a1 1 0 0 1 1 1v8a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1h14a4 4 0 1 1 0 8h-1M6 2v2",
            Icon::Bell => "M10.268 21a2 2 0 0 0 3.464 0M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326",
            Icon::NoBell => "M10.268 21a2 2 0 0 0 3.464 0M17 17H4a1 1 0 0 1-.74-1.673C4.59 13.956 6 12.499 6 8a6 6 0 0 1 .258-1.742M2 2l20 20M8.668 3.01A6 6 0 0 1 18 8c0 2.687.77 4.653 1.707 6.05",
            Icon::Mic => "M12 19v3M19 10v2a7 7 0 0 1-14 0v-2M12 2a3 3 0 0 1 3 3v7a3 3 0 0 1-6 0V5a3 3 0 0 1 3-3z",
            Icon::NoMic => "M12 19v3M15 9.34V5a3 3 0 0 0-5.68-1.33M16.95 16.95A7 7 0 0 1 5 12v-2M18.89 13.23A7 7 0 0 0 19 12v-2M2 2l20 20M9 9v3a3 3 0 0 0 5.12 2.12",
            Icon::Trash => "M10 11v6M14 11v6M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M3 6h18M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2",
            Icon::Cpu => "M12 20v2M12 2v2M17 20v2M17 2v2M2 12h2M2 17h2M2 7h2M20 12h2M20 17h2M20 7h2M7 20v2M7 2v2M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM8 8h8v8H8z",
            Icon::Gpu => "M2 21V3M2 5h18a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H2.26M7 17v3a1 1 0 0 0 1 1h5a1 1 0 0 0 1-1v-3M14 11a2 2 0 1 0 4 0a2 2 0 1 0-4 0M6 11a2 2 0 1 0 4 0a2 2 0 1 0-4 0",
            Icon::Memory => "M12 12v-2M12 18v-2M16 12v-2M16 18v-2M2 11h1.5M20 18v-2M20.5 11H22M4 18v-2M8 12v-2M8 18v-2M4 6h16a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
            Icon::Heat => "M14 4v10.54a4 4 0 1 1-4 0V4a2 2 0 0 1 4 0Z",
            Icon::Drive => "M10 16h.01M2.212 11.577a2 2 0 0 0-.212.896V18a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-5.527a2 2 0 0 0-.212-.896L18.55 5.11A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11zM21.946 12.013H2.054M6 16h.01",
            Icon::Calendar => "M8 2v3M16 2v3M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM3 9h18M8 13h.01M12 13h.01M16 13h.01M8 17h.01M12 17h.01M16 17h.01",
            Icon::Timer => "M10 2h4M12 14l3-3M4 14a8 8 0 1 0 16 0a8 8 0 1 0-16 0",
            Icon::Hourglass => "M5 22h14M5 2h14M17 22v-4.172a2 2 0 0 0-.586-1.414L12 12l-4.414 4.414A2 2 0 0 0 7 17.828V22M7 2v4.172a2 2 0 0 0 .586 1.414L12 12l4.414-4.414A2 2 0 0 0 17 6.172V2",
            Icon::Sums => "M6 2h12a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zM8 6h8M16 14v4M16 10h.01M12 10h.01M8 10h.01M12 14h.01M8 14h.01M12 18h.01M8 18h.01",
            Icon::Pipette => "M12 9l-8.414 8.414A2 2 0 0 0 3 18.828v1.344a2 2 0 0 1-.586 1.414A2 2 0 0 1 3.828 21h1.344a2 2 0 0 0 1.414-.586L15 12M18 9l.4.4a1 1 0 1 1-3 3l-3.8-3.8a1 1 0 1 1 3-3l.4.4 3.4-3.4a1 1 0 1 1 3 3z",
            Icon::Gauge => "M12 14l4-4M3.34 19a10 10 0 1 1 17.32 0",
            Icon::Language => "M5 8l6 6M4 14l6-6 2-3M2 5h12M7 2h1M22 22l-5-10-5 10M14 18h6",
            Icon::Undo => "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5",
            Icon::Flag => "M4 22V4a1 1 0 0 1 .4-.8A6 6 0 0 1 8 2c3 0 5 2 7.333 2 1.333 0 2.355-.267 3.067-.8A1 1 0 0 1 20 4v10a1 1 0 0 1-.4.8A6 6 0 0 1 16 16c-3 0-5-2-8-2a6 6 0 0 0-4 1.528",
            Icon::Camera => "M13.997 4a2 2 0 0 1 1.76 1.05l.486.9A2 2 0 0 0 18.003 7H20a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2h1.997a2 2 0 0 0 1.759-1.048l.489-.904A2 2 0 0 1 10.004 4zM9 13a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
            Icon::Leave => "M16 17l5-5-5-5M21 12H9M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4",
            Icon::Plane => "M17.8 19.2L16 11l3.5-3.5C21 6 21.5 4 21 3c-1-.5-3 0-4.5 1.5L13 8 4.8 6.2c-.5-.1-.9.1-1.1.5l-.3.5c-.2.5-.1 1 .3 1.3L9 12l-2 3H4l-1 1 3 2 2 3 1-1v-3l3-2 3.5 5.3c.3.4.8.5 1.3.3l.5-.2c.4-.3.6-.7.5-1.2z",
            Icon::Windows => "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM3 9h18M9 21V9",
            Icon::Board => "M3 3h7v9H3zM14 3h7v5h-7zM14 12h7v9h-7zM3 16h7v5H3z",
            Icon::Turbo => "M12 15v5c0 0 3.03-.55 4-2 1.08-1.62 0-5 0-5M4.5 16.5c-1.5 1.26-2 5-2 5c0 0 3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09M9 12a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.4 22.4 0 0 1-4 2zM9 12H4c0 0 .55-3.03 2-4 1.62-1.08 5 .05 5 .05",
            Icon::Check => "M20 6 9 17l-5-5",
            Icon::Globe => "M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20M2 12h20",
        }
    }
}
/// The lines of an SVG path: moves, straight lines, curves and arcs of circles, which is all these icons need.
pub fn lines(path: &str) -> Vec<Vec<(f32, f32)>> {
    let (mut out, mut s, mut op): (Vec<Vec<(f32, f32)>>, _, _) = (vec![], path, 'M');
    let (mut x, mut y) = (0.0f32, 0.0f32);
    fn number(s: &mut &str) -> f32 {
        *s = s.trim_start_matches([' ', ',']);
        let mut dot = false;
        let n = s.char_indices().find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && *c == '-') || (*c == '.' && !std::mem::replace(&mut dot, true)))).map_or(s.len(), |c| c.0);
        let (a, b) = s.split_at(n);
        *s = b;
        a.parse().expect("a number in an icon")
    }
    loop {
        s = s.trim_start_matches([' ', ',']);
        let Some(c) = s.chars().next() else { return out };
        if c.is_ascii_alphabetic() {
            (op, s) = (c, &s[1..]);
        }
        let (dx, dy) = if op.is_lowercase() { (x, y) } else { (0.0, 0.0) };
        match op.to_ascii_lowercase() {
            'z' => {
                let line = out.last_mut().expect("a line to close");
                (x, y) = line[0];
                line.push((x, y));
                continue;
            }
            'h' => x = dx + number(&mut s),
            'v' => y = dy + number(&mut s),
            'a' => {
                let r = number(&mut s);
                let (_, _, big, sweep) = (number(&mut s), number(&mut s), number(&mut s) != 0.0, number(&mut s) != 0.0);
                let (x2, y2) = (dx + number(&mut s), dy + number(&mut s));
                // (the circle's middle lies beside the middle of the chord)
                let (hx, hy) = ((x2 - x) / 2.0, (y2 - y) / 2.0);
                let half = hx.hypot(hy);
                let r = r.max(half);
                let off = (r * r - half * half).max(0.0).sqrt() / half * if big == sweep { -1.0 } else { 1.0 };
                let (cx, cy) = (x + hx - hy * off, y + hy + hx * off);
                let (from, to) = ((y - cy).atan2(x - cx), (y2 - cy).atan2(x2 - cx));
                let turn = std::f32::consts::TAU;
                let by = if sweep { (to - from).rem_euclid(turn) } else { -(from - to).rem_euclid(turn) };
                let n = (by.abs() / 0.25).ceil().max(1.0);
                let line = out.last_mut().expect("a line to go on");
                line.extend((1..n as i32).map(|i| { let (s, c) = (from + by * i as f32 / n).sin_cos(); (cx + r * c, cy + r * s) }));
                (x, y) = (x2, y2);
            }
            'c' => {
                let p: [f32; 6] = std::array::from_fn(|i| number(&mut s) + if i % 2 == 0 { dx } else { dy });
                let at = |t: f32, a: f32, b: f32, c: f32, d: f32| { let u = 1.0 - t; u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d };
                let line = out.last_mut().expect("a line to go on");
                line.extend((1..10).map(|i| { let t = i as f32 / 10.0; (at(t, x, p[0], p[2], p[4]), at(t, y, p[1], p[3], p[5])) }));
                (x, y) = (p[4], p[5]);
            }
            _ => (x, y) = (dx + number(&mut s), dy + number(&mut s)),
        }
        if op.eq_ignore_ascii_case(&'m') {
            out.push(vec![(x, y)]);
            op = if op == 'm' { 'l' } else { 'L' };
        } else {
            out.last_mut().expect("a line to go on").push((x, y));
        }
    }
}

pub const NOTE: usize = usize::MAX;
/// How large a menu with these rows is.
pub fn menu_size(items: &[(usize, String)], measure: impl Fn(&str) -> f32) -> (f32, f32) {
    let text = items.iter().map(|i| measure(&i.1).ceil()).fold(0.0, f32::max);
    ((text + 30.0).clamp(190.0, 320.0), 10.0 + items.iter().map(|i| if i.0 == 0 { 9.0 } else { 30.0 }).sum::<f32>())
}

/// A surface being drawn. What can be pressed is noted while it is drawn, the topmost last.
pub struct Ui<'a, 'b> {
    pub p: &'a mut Painter<'b>,
    pub t: Tone,
    pub hits: Vec<(Rect, usize)>,
    pub hot: Option<usize>,
    pub down: Option<usize>,
    /// The keyboard is used: what it is on gets a ring.
    pub keys: bool,
    /// The text field that is typed in.
    pub focus: Option<usize>,
}
impl Ui<'_, '_> {
    /// One line in the middle of `r`.
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color, align: Align) {
        // (a line's own box is a little taller than a tight row)
        self.p.text(s, rect(r.x, r.cy() - size, r.w, size * 2.0), TextStyle { size, weight, align, color, wrap: false });
    }
    /// Letters set wider or tighter than the font has them; returns where they end.
    pub fn spaced(&self, s: &str, mut x: f32, cy: f32, size: f32, weight: u16, color: Color, by: f32) -> f32 {
        for c in s.chars() {
            let c = c.to_string();
            self.text(&c, rect(x, cy, size * 2.0, 0.0), size, weight, color, Align::Left);
            x += self.p.measure(&c, size, weight) + by;
        }
        x
    }
    pub fn hit(&mut self, id: usize, r: Rect) {
        self.hits.push((r, id));
    }
    pub fn is_hot(&self, id: usize) -> bool {
        self.hot == Some(id)
    }
    /// Keyboard focus.
    pub fn ring(&self, id: usize, r: Rect, radius: f32) {
        if self.keys && self.is_hot(id) {
            self.p.stroke(r.inset(-2.0, -2.0), radius + 2.0, 2.0, self.t.accent);
        }
    }
    /// The hairline of light on groups and buttons (--bead).
    pub fn bead(&mut self, r: Rect, radius: f32) {
        let (side, top) = if self.t.black { (0.45, 0.5) } else { (0.09, 0.21) };
        self.p.stroke(r, radius, 0.75, Color::WHITE.alpha(side));
        self.p.clip(rect(r.x, r.y, r.w, radius * 0.45));
        self.p.stroke(r, radius, 0.75, Color::WHITE.alpha(top));
        self.p.unclip();
    }
    /// A dividing line, on whole pixels.
    pub fn line(&self, x: f32, y: f32, w: f32) {
        let k = self.p.scale;
        self.p.fill(rect(x, (y * k).round() / k, w, k.round().max(1.0) / k), 0.0, self.t.sep);
    }
    pub fn group(&mut self, r: Rect) {
        self.p.fill(r, 16.0, self.t.module);
        self.bead(r, 16.0);
    }
    /// A button that is only words, ending at `right`.
    pub fn link(&mut self, id: usize, right: f32, cy: f32, label: &str, icon: Option<Icon>) {
        let lead = if icon.is_some() { 22.0 } else { 8.0 };
        let w = self.p.measure(label, XS, SEMIBOLD) + lead + 8.0;
        let r = rect(right - w, cy - 11.0, w, 22.0);
        if self.is_hot(id) {
            self.p.fill(r, 8.0, self.t.module_hover);
        }
        if let Some(i) = icon {
            self.icon(i, r.x + 12.0, cy, 14.0, 2.4, self.t.accent);
        }
        self.text(label, rect(r.x + lead, r.y, w, r.h), XS, SEMIBOLD, self.t.accent, Align::Left);
        self.ring(id, r, 8.0);
        self.hit(id, r);
    }
    /// A round button with an icon; it gives a little under the finger.
    pub fn button(&mut self, id: usize, r: Rect, icon: Icon, size: f32) {
        let k = if self.down == Some(id) { 0.92 } else { 1.0 };
        let at = r.center(r.w * k, r.h * k);
        self.p.fill(at, at.w / 2.0, if self.is_hot(id) { self.t.module_hover } else { self.t.module });
        self.bead(at, at.w / 2.0);
        self.icon(icon, r.cx(), r.cy(), size * k, 2.0, self.t.fg);
        self.ring(id, r, r.w / 2.0);
        self.hit(id, r);
    }
    pub fn icon(&self, icon: Icon, cx: f32, cy: f32, size: f32, width: f32, col: Color) {
        let u = size / 24.0;
        for l in lines(icon.path()) {
            self.p.line(&l.iter().map(|p| (cx + (p.0 - 12.0) * u, cy + (p.1 - 12.0) * u)).collect::<Vec<_>>(), width * u, col);
        }
    }
    /// The same, filled.
    pub fn solid(&self, icon: Icon, cx: f32, cy: f32, size: f32, col: Color) {
        let u = size / 24.0;
        for l in lines(icon.path()) {
            self.p.shape(&l.iter().map(|p| (cx + (p.0 - 12.0) * u, cy + (p.1 - 12.0) * u)).collect::<Vec<_>>(), (0.0, 1.0), &[(0.0, col), (1.0, col)]);
        }
        self.icon(icon, cx, cy, size, 2.1, col);
    }
    /// The top of a panel: what it is, and one line about now. What comes next begins at 68.
    pub fn head(&self, w: f32, icon: Icon, title: &str, sub: &str) {
        self.p.fill(rect(16.0, 18.0, 34.0, 34.0), 12.0, self.t.accent.alpha(0.17));
        self.icon(icon, 33.0, 35.0, 17.0, 2.1, self.t.accent);
        let (x, w) = (62.0, w - 78.0);
        self.text(title, rect(x, 16.0, w, 20.0), LG, BOLD, self.t.fg, Align::Left);
        self.text(sub, rect(x, 37.0, w, 17.0), SM, REGULAR, self.t.fg2, Align::Left);
    }
    /// The small heading over a group, 15 high.
    pub fn section(&self, y: f32, label: &str) {
        self.spaced(&label.to_uppercase(), 18.0, y + 7.5, XS, BOLD, self.t.fg2, 0.66);
    }
    /// A word button in the row at the bottom of a panel, 34 high.
    pub fn action(&mut self, id: usize, r: Rect, icon: Icon, label: &str) {
        let k = if self.down == Some(id) { 0.97 } else { 1.0 };
        let at = r.center(r.w * k, r.h * k);
        self.p.fill(at, at.h / 2.0, if self.is_hot(id) { self.t.module_hover } else { self.t.module });
        self.bead(at, at.h / 2.0);
        let w = self.p.measure(label, SM, SEMIBOLD);
        let x = r.cx() - if label.is_empty() { 7.0 } else { (w + 20.0) / 2.0 };
        self.icon(icon, x + 7.0, r.cy(), 14.0, 2.2, self.t.fg);
        self.text(label, rect(x + 20.0, r.y, w + 2.0, r.h), SM, SEMIBOLD, self.t.fg, Align::Left);
        self.ring(id, r, r.h / 2.0);
        self.hit(id, r);
    }
    /// Filled up to `part` (0 to 1): a slider, in a bed of the glass.
    pub fn slider(&mut self, id: usize, r: Rect, part: f32, light: Color) {
        self.p.fill(r, r.h / 2.0, self.t.well);
        self.p.stroke(r, r.h / 2.0, 0.75, Color::WHITE.alpha(if self.t.black { 0.35 } else { 0.07 }));
        self.p.clip(rect(r.x, r.y, r.w * part.clamp(0.0, 1.0), r.h));
        self.p.fill(r, r.h / 2.0, light);
        self.p.unclip();
        self.ring(id, r, r.h / 2.0);
        self.hit(id, r);
    }
    /// A switch that ends at `right`; the row it stands in is what is pressed.
    pub fn toggle(&self, right: f32, cy: f32, on: bool) {
        let r = rect(right - 38.0, cy - 11.0, 38.0, 22.0);
        self.p.fill(r, 11.0, if on { self.t.fill } else { self.t.track });
        self.p.circle(if on { r.right() - 11.0 } else { r.x + 11.0 }, cy, 8.5, Color::WHITE);
    }
    /// A few choices side by side, one of them on; their ids follow `first`.
    pub fn choices(&mut self, first: usize, r: Rect, names: &[&str], on: usize) {
        self.p.fill(r, r.h / 2.0, self.t.well);
        let w = (r.w - 2.0 * (names.len() - 1) as f32) / names.len() as f32;
        for (i, name) in names.iter().enumerate() {
            let (at, id) = (rect(r.x + i as f32 * (w + 2.0), r.y, w, r.h), first + i);
            if i == on {
                self.p.fill(at, at.h / 2.0, self.t.module_hover);
                self.bead(at, at.h / 2.0);
            }
            let lit = i == on || self.is_hot(id);
            self.text(name, at, XS, if i == on { SEMIBOLD } else { MEDIUM }, if lit { self.t.fg } else { self.t.fg2 }, Align::Center);
            self.ring(id, at, at.h / 2.0);
            self.hit(id, at);
        }
    }
    /// An icon on a small square, for rows that have no picture of their own.
    pub fn tile(&self, r: Rect, icon: Icon) {
        self.p.fill(r, 7.0, self.t.module_hover);
        self.icon(icon, r.cx(), r.cy(), 14.0, 2.0, self.t.fg2);
    }
    /// The rows of a menu inside `r`. Item 0 is a dividing line, `NOTE` only says something.
    pub fn menu(&mut self, r: Rect, items: &[(usize, String)]) {
        let (mut y, x, w) = (r.y + 5.0, r.x + 5.0, r.w - 10.0);
        for (id, label) in items {
            let row = rect(x, y, w, if *id == 0 { 9.0 } else { 30.0 });
            y += row.h;
            if *id == 0 {
                self.line(x + 8.0, row.y + 4.0, w - 16.0);
                continue;
            }
            let hot = self.is_hot(*id);
            if hot {
                self.p.fill(row, 7.0, self.t.fill);
            }
            let ink = if hot { Color::WHITE } else if *id == NOTE { self.t.fg2 } else { self.t.fg };
            self.text(label, row.inset(10.0, 0.0), SM, MEDIUM, ink, Align::Left);
            if *id != NOTE {
                self.hit(*id, row);
            }
        }
    }
    /// A thin sign of how far down a list is.
    pub fn thumb(&self, r: Rect, tall: f32, at: f32) {
        if tall > r.h {
            let h = (r.h * r.h / tall).max(28.0);
            let y = r.y + 6.0 + (r.h - 12.0 - h) * at / (tall - r.h);
            self.p.fill(rect(r.right() - 5.0, y, 3.0, h), 1.5, self.t.fg.alpha(0.28));
        }
    }
    /// A menu on top of a panel; nothing under it can be pressed (`out`: beside it). `up`: `at` is its lower right corner.
    pub fn popup(&mut self, at: (f32, f32), up: bool, items: &[(usize, String)], out: usize) {
        let all = self.p.area();
        let (w, h) = menu_size(items, |s| self.p.measure(s, SM, MEDIUM));
        let (x, y) = if up { (at.0 - w, at.1 - h) } else { (at.0.min(all.w - 8.0 - w), at.1.min(all.h - 8.0 - h)) };
        let r = rect(x.max(8.0), y.max(8.0), w, h);
        self.p.fill(r, 12.0, self.t.over.alpha(0.98));
        self.bead(r, 12.0);
        self.hits.clear();
        self.hit(out, all);
        self.menu(r, items);
    }
    pub fn field(&mut self, id: usize, r: Rect, f: &Field, hint: &str, wrong: bool) {
        self.p.fill(r, 10.0, if self.is_hot(id) { self.t.module_hover } else { self.t.module });
        if wrong || self.focus == Some(id) {
            self.p.stroke(r, 10.0, 1.5, if wrong { self.t.bad } else { self.t.accent });
        }
        self.typed(id, r.inset(10.0, 0.0), f, hint, SM);
        self.hit(id, r);
    }
    /// What is typed in a field, and the caret.
    pub fn typed(&mut self, id: usize, at: Rect, f: &Field, hint: &str, size: f32) {
        let before: String = f.text[..f.at].iter().collect();
        let text: String = f.text.iter().collect();
        let x = self.p.measure(&before, size, REGULAR);
        let back = (x - at.w + 2.0).max(0.0); // (a long text moves along with the caret)
        self.p.clip(at.inset(-1.0, 0.0));
        if text.is_empty() {
            self.text(hint, rect(at.x + 2.0, at.y, at.w - 2.0, at.h), size, REGULAR, self.t.fg3, Align::Left);
        } else {
            let all = self.p.measure(&text, size, REGULAR);
            self.text(&text, rect(at.x - back, at.y, all + 4.0, at.h), size, REGULAR, self.t.fg, Align::Left);
        }
        if self.focus == Some(id) {
            let h = size * 1.2;
            self.p.fill(rect(at.x + x - back, at.cy() - h / 2.0, 1.5, h), 0.75, self.t.accent);
        }
        self.p.unclip();
    }
}

/// How far a list has moved, and where it is going.
#[derive(Default)]
pub struct Scroll {
    pub at: f32,
    pub to: f32,
    last: Option<Instant>,
}
impl Scroll {
    pub fn moving(&self) -> bool {
        self.at != self.to
    }
    /// One step of the movement; whether it moved.
    pub fn glide(&mut self) -> bool {
        if !self.moving() {
            self.last = None;
            return false;
        }
        let dt = self.last.map_or(1.0 / 60.0, |t| t.elapsed().as_secs_f32().min(0.05));
        self.last = Some(Instant::now());
        self.at += (self.to - self.at) * (1.0 - (-dt * 20.0).exp());
        if (self.to - self.at).abs() < 0.5 || crate::win::calm() {
            self.at = self.to;
        }
        true
    }
}

/// A line of text being typed.
#[derive(Default)]
pub struct Field {
    pub text: Vec<char>,
    pub at: usize,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Edit {
    Type(char),
    Back,
    Delete,
    Left,
    Right,
    Home,
    End,
}
impl Field {
    pub fn edit(&mut self, what: Edit) {
        match what {
            Edit::Type(c) if !c.is_control() && self.text.len() < 200 => {
                self.text.insert(self.at, c);
                self.at += 1;
            }
            Edit::Type(_) => {}
            Edit::Back if self.at > 0 => {
                self.at -= 1;
                self.text.remove(self.at);
            }
            Edit::Back => {}
            Edit::Delete if self.at < self.text.len() => { self.text.remove(self.at); }
            Edit::Delete => {}
            Edit::Left => self.at = self.at.saturating_sub(1),
            Edit::Right => self.at = (self.at + 1).min(self.text.len()),
            Edit::Home => self.at = 0,
            Edit::End => self.at = self.text.len(),
        }
    }
    pub fn value(&self) -> String {
        self.text.iter().collect::<String>().trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing() {
        let mut f = Field::default();
        "Lunch".chars().for_each(|c| f.edit(Edit::Type(c)));
        for e in [Edit::Left, Edit::Left, Edit::Back, Edit::Type('é'), Edit::Home, Edit::Back, Edit::Delete, Edit::End, Edit::Delete, Edit::Type('\r')] {
            f.edit(e);
        }
        assert_eq!((f.value().as_str(), f.at), ("uéch", 4));
    }
    #[test]
    fn icons_are_drawn_inside_their_square() {
        for i in [Icon::Wifi, Icon::Bluetooth, Icon::NoBluetooth, Icon::Moon, Icon::Sun, Icon::Coffee, Icon::Bell, Icon::NoBell, Icon::Mic, Icon::NoMic, Icon::Trash, Icon::Cpu, Icon::Memory, Icon::Heat, Icon::Drive, Icon::Calendar, Icon::Timer, Icon::Hourglass, Icon::Sums, Icon::Pipette, Icon::Gauge, Icon::Language, Icon::Undo, Icon::Flag, Icon::Camera, Icon::Leave, Icon::Plane, Icon::Windows, Icon::Board, Icon::Turbo, Icon::Close, Icon::Left, Icon::Right, Icon::Now, Icon::Plus, Icon::Search, Icon::Settings, Icon::Lock, Icon::Power, Icon::File, Icon::Text, Icon::Image, Icon::Video, Icon::Music, Icon::Folder, Icon::Globe, Icon::Activity, Icon::Mute, Icon::Loud, Icon::Battery, Icon::Charging, Icon::Zap, Icon::Heart, Icon::Leaf, Icon::Headphones, Icon::Speaker, Icon::Sliders, Icon::Plug, Icon::Keyboard, Icon::Offline, Icon::History, Icon::Up, Icon::Back, Icon::Forward, Icon::Shuffle, Icon::Repeat, Icon::Down, Icon::Play, Icon::Pause, Icon::Umbrella, Icon::Coat, Icon::Grid, Icon::Monitor, Icon::Cloud, Icon::Clock] {
            let l = lines(i.path());
            assert!(l.iter().all(|l| l.len() > 1) && l.iter().flatten().all(|p| (1.5..=22.5).contains(&p.0) && (1.5..=22.5).contains(&p.1)), "{i:?}");
        }
        // (the arc of the power sign goes round the bottom)
        assert!(lines(Icon::Power.path())[1].iter().any(|p| p.1 > 21.5));
    }
}
