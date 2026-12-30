//! The keyboard's light (widgets/controls.js): its panel, with a wheel of colours that the keyboard follows. The
//! light itself is changed in sense.rs.
use crate::kit::*;
use crate::sense::Now;
use crate::win::{self, Widget};
use crate::brand;
use smooth_compose::{Align, Bitmap};
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use std::rc::Rc;

pub const LEVELS: [&str; 4] = ["Off", "Low", "Medium", "High"];
pub const COLORS: [u32; 9] = [0xffffff, 0xff3b30, 0xff9500, 0xffcc00, 0x34c759, 0x00c7be, 0x0a84ff, 0x5e5ce6, 0xff2d92];
/// Any colour: a ring of all hues, and in it a square from white to the colour, down to black. (The ring has the number of
/// the volume's slider: panels are dragged by it.)
pub const HUE: usize = crate::panels::SLIDER;
pub const SHADE: usize = 41_000;
pub const LEVEL: usize = 30;
const COLOR: usize = 40;
const EFFECT: usize = 50;
const SPEED: usize = 55;
const WIDTH: f32 = 330.0;
const X: f32 = 16.0;
const W: f32 = WIDTH - 2.0 * X;

/// The keyboard can't tell its colour: the last one picked is remembered.
#[derive(Clone, PartialEq, Debug)]
pub struct Shine {
    pub color: Color,
    /// Its place on the ring, also while it is white or black.
    hue: f32,
    /// Still, breathing, through all colours; and slow, normal, fast.
    effect: usize,
    speed: usize,
}
impl Shine {
    pub fn of(w: &Widget) -> Shine {
        let v = win::kept(w);
        let n = |k: &str, or: usize| v[k].as_u64().map_or(or, |n| (n as usize).min(2));
        let color = v["kbdColor"].as_str().and_then(Color::parse).unwrap_or(Color::WHITE);
        Shine { color, hue: v["kbdHue"].as_f64().map_or(place(color).0, |h| h as f32), effect: n("kbdEffect", 0), speed: n("kbdSpeed", 1) }
    }
    pub fn keep(&self, w: &Widget) -> std::io::Result<()> {
        win::keep(w, &[("kbdColor", self.color.hex().into()), ("kbdHue", self.hue.into()), ("kbdEffect", self.effect.into()), ("kbdSpeed", self.speed.into())])
    }
    /// As the keyboard wants to be told.
    pub fn bytes(&self) -> [u8; 6] {
        let c = |v: f32| (v * 255.0).round() as u8;
        [0xb4, self.effect as u8, c(self.color.r), c(self.color.g), c(self.color.b), [0xe1, 0xeb, 0xf5][self.speed]]
    }
    /// Whether pressing this changed it.
    pub fn act(&mut self, id: usize) -> bool {
        let was = self.clone();
        match id {
            i if (COLOR..COLOR + COLORS.len()).contains(&i) => {
                self.color = rgb(COLORS[i - COLOR]);
                if place(self.color).1 > 0.0 {
                    self.hue = place(self.color).0;
                }
            }
            i if (EFFECT..EFFECT + 3).contains(&i) => self.effect = i - EFFECT,
            i if (SPEED..SPEED + 3).contains(&i) => self.speed = i - SPEED,
            _ => {}
        }
        *self != was
    }
    /// The colour at this place of the ring or, held there, of the square; beside it, the nearest.
    pub fn slide(&mut self, id: usize, (x, y): (f32, f32)) {
        let (_, s, v) = place(self.color);
        if id == SHADE {
            self.color = shade(self.hue, ((x - SQUARE.x) / SQUARE.w).clamp(0.0, 1.0), 1.0 - ((y - SQUARE.y) / SQUARE.h).clamp(0.0, 1.0));
        } else {
            self.hue = ((y - WHEEL.cy()).atan2(x - WHEEL.cx()) / std::f32::consts::TAU).rem_euclid(1.0);
            // (from white or black it would change nothing that is seen)
            self.color = if s < 0.05 || v < 0.05 { hue(self.hue) } else { shade(self.hue, s, v) };
        }
    }
    /// The arrows: round the ring, or lighter and darker.
    pub fn step(&mut self, id: usize, by: f32) {
        let (_, s, v) = place(self.color);
        if id == SHADE {
            self.color = shade(self.hue, s, (v + by * 0.05).clamp(0.0, 1.0));
        } else {
            self.hue = (self.hue + by * 0.02).rem_euclid(1.0);
            self.color = shade(self.hue, s, v);
        }
    }
}
const WHEEL: Rect = rect(X, 134.0, 200.0, 200.0);
const RING: f32 = 19.0;
const SQUARE: Rect = rect(WHEEL.x + 46.0, WHEEL.y + 46.0, 108.0, 108.0);
fn hue(part: f32) -> Color {
    Color::from_hsl(part.rem_euclid(1.0) * 360.0, 1.0, 0.5)
}
/// How strong it is, from white, and how bright, from black.
fn shade(round: f32, strong: f32, bright: f32) -> Color {
    let c = Color::WHITE.mix(hue(round), strong);
    Color { r: c.r * bright, g: c.g * bright, b: c.b * bright, a: 1.0 }
}
/// Where a colour lies: how far round, how strong, how bright.
fn place(c: Color) -> (f32, f32, f32) {
    let (top, low) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    (c.hsl().0 / 360.0, if top > 0.0 { 1.0 - low / top } else { 0.0 }, top)
}
/// The ring as a picture, its rims smooth.
fn drawn() -> Rc<Bitmap> {
    let n = 480u32;
    let mid = n as f32 / 2.0;
    let mut px = Vec::with_capacity((n * n * 4) as usize);
    for i in 0..n * n {
        let (dx, dy) = ((i % n) as f32 + 0.5 - mid, (i / n) as f32 + 0.5 - mid);
        let d = dx.hypot(dy);
        let inner = mid * (1.0 - 2.0 * RING / WHEEL.w);
        let (c, a) = (hue(dy.atan2(dx) / std::f32::consts::TAU), (mid - d).min(d - inner).clamp(0.0, 1.0));
        px.extend([c.b, c.g, c.r, 1.0].map(|v| (v * a * 255.0).round() as u8));
    }
    Bitmap::new(n, n, px)
}

pub fn height(now: &Now, s: &Shine) -> f32 {
    match &now.keys {
        Some(Some(k)) if !k.rgb => 110.0,
        Some(None) => 212.0,
        _ if s.effect == 0 => 418.0,
        _ => 452.0,
    }
}
pub const SIZE: (f32, f32) = (WIDTH, 452.0);
pub fn paint(ui: &mut Ui, now: &Now, s: &Shine) {
    let t = ui.t;
    if now.keys == Some(None) {
        ui.head(WIDTH, Icon::Keyboard, "Keyboard light", "");
        ui.p.circle(165.0, 109.0, 23.0, t.module_hover);
        ui.icon(Icon::Keyboard, 165.0, 109.0, 22.0, 2.0, t.fg2);
        ui.text("Not available", rect(X, 151.0, W, 0.0), MD, BOLD, t.fg, Align::Center);
        return ui.text("This PC doesn't let apps control its keyboard light.", rect(X, 174.0, W, 0.0), SM, REGULAR, t.fg2, Align::Center);
    }
    ui.head(WIDTH, Icon::Keyboard, "Keyboard light", "Fn+F2 / F3 change it too");
    let k = now.keys.as_ref().and_then(|k| k.as_ref());
    let colored = k.is_none_or(|k| k.rgb);
    ui.choices(LEVEL, rect(X, 68.0, W, 26.0), &LEVELS, k.map_or(9, |k| k.level as usize));
    if !colored {
        return;
    }
    ui.section(110.0, "Colour");
    for (i, c) in COLORS.into_iter().map(rgb).enumerate() {
        let (cx, cy, id) = (WHEEL.right() + 28.0 + (i % 3) as f32 * 29.0, 252.0 + (i / 3) as f32 * 31.0, COLOR + i);
        let k = if ui.down == Some(id) { 0.92 } else { 1.0 };
        ui.p.circle(cx, cy, 11.0 * k, c);
        ui.p.stroke(rect(cx - 11.0 * k, cy - 11.0 * k, 22.0 * k, 22.0 * k), 11.0, 1.0, if t.black { Color::BLACK.alpha(0.16) } else { Color::WHITE.alpha(0.25) });
        let at = rect(cx - 14.0, cy - 14.0, 28.0, 28.0);
        if c.hex() == s.color.hex() {
            ui.p.stroke(at, 14.0, 2.0, t.accent);
        } else if ui.is_hot(id) {
            ui.p.stroke(at, 14.0, 1.5, t.fg3);
        }
        ui.ring(id, at, 14.0);
        ui.hit(id, at);
    }
    if let Some(b) = brand::picture("wheel", || Some(drawn())) {
        ui.p.image_fit(&b, WHEEL, 1.0);
    }
    // (white to the colour, and black over it from above)
    ui.p.fill_gradient(SQUARE, 6.0, &[(0.0, Color::WHITE), (1.0, hue(s.hue))], true);
    ui.p.fill_gradient(SQUARE, 6.0, &[(0.0, Color::BLACK.alpha(0.0)), (1.0, Color::BLACK)], false);
    ui.p.stroke(SQUARE, 6.0, 1.0, if t.black { Color::BLACK.alpha(0.14) } else { Color::WHITE.alpha(0.2) });
    let (_, strong, bright) = place(s.color);
    let (sin, cos) = (s.hue * std::f32::consts::TAU).sin_cos();
    let far = (WHEEL.w - RING) / 2.0;
    for (id, x, y, c) in [(HUE, WHEEL.cx() + cos * far, WHEEL.cy() + sin * far, hue(s.hue)), (SHADE, SQUARE.x + strong * SQUARE.w, SQUARE.bottom() - bright * SQUARE.h, s.color)] {
        let big = if ui.down == Some(id) { 1.2 } else { 1.0 };
        ui.p.circle(x, y + 0.5, 11.0 * big, Color::BLACK.alpha(0.3));
        ui.p.circle(x, y, 10.0 * big, Color::WHITE);
        ui.p.circle(x, y, 7.5 * big, c);
    }
    ui.ring(HUE, WHEEL, WHEEL.w / 2.0);
    ui.hit(HUE, WHEEL);
    ui.ring(SHADE, SQUARE, 6.0);
    ui.hit(SHADE, SQUARE.inset(-8.0, -8.0));
    // (what it is now, beside it)
    let at = WHEEL.right() + 57.0;
    ui.p.circle(at, 162.0, 26.0, s.color.alpha(0.22));
    ui.p.circle(at, 162.0, 19.0, s.color);
    ui.p.stroke(rect(at - 19.0, 143.0, 38.0, 38.0), 19.0, 1.0, if t.black { Color::BLACK.alpha(0.16) } else { Color::WHITE.alpha(0.25) });
    ui.text(&s.color.hex().to_uppercase(), rect(at - 49.0, 192.0, 98.0, 18.0), MD, SEMIBOLD, t.fg, Align::Center);
    ui.text("Changes live", rect(at - 49.0, 209.0, 98.0, 16.0), XS, REGULAR, t.fg2, Align::Center);
    ui.section(352.0, "Effect");
    ui.choices(EFFECT, rect(X, 375.0, W, 26.0), &["Still", "Breathing", "Colour cycle"], s.effect);
    if s.effect > 0 {
        ui.choices(SPEED, rect(X, 409.0, W, 26.0), &["Slow", "Normal", "Fast"], s.speed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours() {
        let mut s = Shine { color: Color::WHITE, hue: 0.0, effect: 0, speed: 1 };
        assert_eq!(s.bytes(), [0xb4, 0, 255, 255, 255, 0xeb]);
        assert!(s.act(COLOR + 1) && !s.act(COLOR + 1) && s.act(SPEED + 2) && s.act(EFFECT + 2) && !s.act(LEVEL));
        assert_eq!(s.bytes(), [0xb4, 2, 0xff, 0x3b, 0x30, 0xf5]);
        // on the ring red is to the right, green a third of the way round; from white it is seen at once
        let mut s = Shine { color: Color::WHITE, ..s };
        let mut ring = |x: f32, y: f32| { s.slide(HUE, (WHEEL.cx() + x, WHEEL.cy() + y)); s.color.hex() };
        assert_eq!([ring(71.0, 0.0), ring(-100.0, 173.2)], ["#ff0000", "#00ff00"].map(String::from));
        // in the square: the colour, white, black, and halfway; black keeps its hue
        let mut at = |x: f32, y: f32| { s.slide(SHADE, (SQUARE.x + x * SQUARE.w, SQUARE.y + y * SQUARE.h)); s.color.hex() };
        assert_eq!([at(1.0, 0.0), at(-1.0, 0.0), at(0.5, 2.0), at(1.0, 0.5)], ["#00ff00", "#ffffff", "#000000", "#008000"].map(String::from));
    }
}
