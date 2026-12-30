//! More looks for volume, brightness, the load of this PC, its operating mode and the power button: gauges and small
//! controls that are used on the dock itself. (`Lead::Own` in looks.rs shows them, alone or before words.)
use crate::kit::{Icon, Tone, Ui, SEMIBOLD};
use smooth_compose::Align;
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use std::f32::consts::TAU;

#[derive(Clone, PartialEq, Debug)]
pub enum Meter {
    /// A sound wave, lit as far as it is loud.
    Wave(u8),
    /// Large, what it counts, over a line.
    Figure(Icon, String, u8),
    /// A wide slider with its number in it.
    Capsule(Icon, String, u8),
    /// Less and more, with the number between them.
    Stepper(Icon, String),
    /// A round knob with marks around it.
    Knob(u8),
    /// The sun, with as many rays as it is bright; and a track from the moon to the sun.
    Rays(u8),
    Dusk(u8),
    /// Processor, graphics and memory; with the operating mode after them, as a button.
    Load(Form, [Option<u8>; 3], Option<u8>),
    /// The three modes: with a thumb on the one that is on, on a speedometer, as rising bars, in its colour, on a knob.
    Switch(u8),
    Speed(u8),
    Rise(u8),
    Pill(Icon, String, u8),
    Turn(u8),
    /// A round red button; a ring that is filled so far.
    Red,
    Ring(Icon, u8),
    /// Shut down, in words; and a switch as on a machine.
    Off,
    Rocker,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    /// The busiest one large, with the others beside it.
    Top,
    /// Rows of ten dots.
    Rows,
    /// Icons in rings, with the numbers below them when wanted.
    Icons(bool),
}
use Meter::*;

const NAMES: [&str; 3] = ["CPU", "GPU", "RAM"];
/// The mode that follows; the button for it.
pub const NEXT: usize = 9;
fn mode_icon(m: u8) -> Icon {
    [Icon::Leaf, Icon::Gauge, Icon::Turbo].get(m as usize).copied().unwrap_or(Icon::Gauge)
}
/// Green, blue, orange: calm to fast; white is read on each of them.
fn mode_ink(m: u8, t: &Tone) -> Color {
    [rgb(0x248a3d), t.fill, rgb(0xc93400)].get(m as usize).copied().unwrap_or(t.track)
}
fn load_ink(i: usize, v: u8, t: &Tone) -> Color {
    if v >= 90 { t.hot } else { [t.live, t.warn, t.good][i] }
}
/// A place on a circle, `turn` of the way round from the top.
fn on(x: f32, y: f32, radius: f32, turn: f32) -> (f32, f32) {
    let (s, c) = (turn * TAU).sin_cos();
    (x + s * radius, y - c * radius)
}
/// The part of a knob that turns: from the lower left over the top.
fn turned(part: f32) -> f32 {
    0.625 + 0.75 * part
}
fn knob(ui: &Ui, x: f32, y: f32, radius: f32, turn: f32, u: f32) {
    let t = ui.t;
    let c = rect(x - radius, y - radius, radius * 2.0, radius * 2.0);
    let (top, low) = if t.black { (rgb(0xffffff), rgb(0xdde3ee)) } else { (rgb(0x5a6478), rgb(0x333b4b)) };
    ui.p.fill_gradient(c, radius, &[(0.0, top), (1.0, low)], false);
    ui.p.stroke(c, radius, 0.8, if t.black { Color::BLACK.alpha(0.18) } else { Color::WHITE.alpha(0.25) });
    ui.p.line(&[on(x, y, radius * 0.4, turn), on(x, y, radius * 0.78, turn)], 2.4 * u, t.fg);
}
fn press(ui: &Ui, r: Rect, icon: Icon, ink: Color, bed: Color, hot: bool) {
    ui.p.fill(r, r.h / 2.0, bed);
    if hot {
        ui.p.fill(r, r.h / 2.0, Color::WHITE.alpha(0.16));
    }
    ui.icon(icon, r.cx(), r.cy(), r.h * 0.48, 2.2, ink);
}
impl Form {
    fn width(self) -> f32 {
        match self { Form::Top => 132.0, Form::Rows => 134.0, Form::Icons(_) => 132.0 }
    }
}
impl Meter {
    pub fn width(&self) -> f32 {
        match self {
            Wave(_) => 62.0,
            Figure(..) => 66.0,
            Capsule(..) => 124.0,
            Stepper(..) => 126.0,
            Knob(_) | Turn(_) => 42.0,
            Rays(_) => 36.0,
            Dusk(_) => 122.0,
            Load(f, _, m) => f.width() + if m.is_some() { 53.0 } else { 0.0 },
            Switch(_) => 110.0,
            Speed(_) => 48.0,
            Rise(_) => 26.0,
            Pill(..) => 128.0,
            Red | Ring(..) => 38.0,
            Off => 112.0,
            Rocker => 58.0,
        }
    }
    /// What can be pressed on it, in its order, as wide as a finger needs.
    pub fn keys(&self, r: Rect, u: f32) -> Vec<(Rect, usize)> {
        let at = |x: f32, w: f32| rect(x, r.cy() - 18.0 * u, w, 36.0 * u);
        match self {
            Stepper(..) => vec![(at(r.x, 36.0 * u), 0), (at(r.right() - 36.0 * u, 36.0 * u), 1)],
            Load(_, _, Some(_)) => vec![(at(r.right() - 36.0 * u, 36.0 * u), NEXT)],
            Switch(_) => (0..3).map(|i| (at(r.x + r.w / 3.0 * i as f32, r.w / 3.0), i)).collect(),
            Pill(..) | Turn(_) => vec![(at(r.x, r.w), NEXT)],
            _ => vec![],
        }
    }
    /// Where it can be pulled.
    pub fn slide(&self, r: Rect, u: f32) -> Option<Rect> {
        match self {
            Capsule(..) => Some(r),
            Dusk(_) => Some(rect(r.x + 22.0 * u, r.y, r.w - 44.0 * u, r.h)),
            _ => None,
        }
    }
    pub fn paint(&self, ui: &mut Ui, r: Rect, u: f32, hot: Option<usize>) {
        let (t, cx, cy) = (ui.t, r.cx(), r.cy());
        match self {
            Wave(v) => {
                let tall = [8.0, 14.0, 22.0, 12.0, 28.0, 18.0, 34.0, 20.0, 30.0, 14.0, 24.0, 12.0, 8.0];
                for (i, h) in tall.into_iter().enumerate() {
                    let lit = *v as f32 / 100.0 * tall.len() as f32 > i as f32;
                    let h = if *v == 0 { 4.0 } else { h } * u;
                    ui.p.fill(rect(r.x + i as f32 * 4.9 * u, cy - h / 2.0, 3.2 * u, h), 1.6 * u, if lit { t.fg } else { t.track });
                }
            }
            Figure(icon, say, v) => {
                ui.text(say, rect(r.x, cy - 5.0 * u, r.w, 0.0), 23.0 * u, 650, t.fg, Align::Left);
                ui.icon(*icon, r.right() - 8.0 * u, cy - 5.0 * u, 16.0 * u, 2.1, t.fg2);
                line(ui, rect(r.x, cy + 13.0 * u, r.w, 4.0 * u), *v, t.fg);
            }
            Capsule(icon, say, v) => {
                let c = r.center(r.w, 36.0 * u);
                ui.p.fill(c, c.h / 2.0, t.well);
                ui.p.fill(c, c.h / 2.0, t.track.alpha(t.track.a * 0.5));
                ui.p.clip(rect(c.x, c.y, c.w * *v as f32 / 100.0, c.h));
                ui.p.fill(c, c.h / 2.0, t.fill);
                ui.p.unclip();
                // (each is white over the filled part, and else as the other words)
                let over = |x: f32| if c.w * *v as f32 / 100.0 > x { Color::WHITE } else { t.fg };
                ui.icon(*icon, c.x + 20.0 * u, cy, 17.0 * u, 2.1, over(24.0 * u));
                ui.text(say, rect(c.x, cy, c.w - 14.0 * u, 0.0), 13.0 * u, SEMIBOLD, over(c.w - 26.0 * u), Align::Right);
            }
            Stepper(icon, say) => {
                for (b, i) in self.keys(r, u) {
                    let c = b.center(34.0 * u, 34.0 * u);
                    ui.p.circle(c.cx(), cy, c.w / 2.0, t.module_hover);
                    if hot == Some(i) {
                        ui.p.circle(c.cx(), cy, c.w / 2.0, Color::WHITE.alpha(0.14));
                    }
                    let arm = 6.0 * u;
                    ui.p.line(&[(c.cx() - arm, cy), (c.cx() + arm, cy)], 2.2 * u, t.fg);
                    if i == 1 {
                        ui.p.line(&[(c.cx(), cy - arm), (c.cx(), cy + arm)], 2.2 * u, t.fg);
                    }
                }
                ui.icon(*icon, cx, cy - 9.0 * u, 15.0 * u, 2.1, t.fg2);
                ui.text(say, rect(r.x, cy + 9.0 * u, r.w, 0.0), 13.0 * u, SEMIBOLD, t.fg, Align::Center);
            }
            Knob(v) => {
                for i in 0..=10 {
                    let part = i as f32 / 10.0;
                    let (x, y) = on(cx, cy + 1.0 * u, 19.5 * u, turned(part));
                    ui.p.circle(x, y, 1.5 * u, if *v > 0 && *v as f32 >= part * 100.0 - 0.5 { t.live } else { t.track });
                }
                knob(ui, cx, cy + 1.0 * u, 14.0 * u, turned(*v as f32 / 100.0), u);
            }
            Rays(v) => {
                let ink = rgb(if t.black { 0xd97b00 } else { 0xffc83d });
                ui.p.circle(cx, cy, (5.0 + 2.5 * *v as f32 / 100.0) * u, ink);
                for i in 0..10 {
                    let turn = i as f32 / 10.0;
                    let lit = *v as f32 > i as f32 * 10.0;
                    ui.p.line(&[on(cx, cy, 11.5 * u, turn), on(cx, cy, 16.0 * u, turn)], 2.6 * u, if lit { ink } else { t.track });
                }
            }
            Dusk(v) => {
                let Some(b) = self.slide(r, u) else { return };
                ui.icon(Icon::Moon, r.x + 8.0 * u, cy, 15.0 * u, 2.1, t.fg2);
                ui.icon(Icon::Sun, r.right() - 8.0 * u, cy, 16.0 * u, 2.1, t.fg);
                ui.p.fill_gradient(rect(b.x, cy - 3.0 * u, b.w, 6.0 * u), 3.0 * u, &[(0.0, rgb(0x5b6fb8)), (1.0, rgb(0xffb52e))], true);
                let x = b.x + b.w * *v as f32 / 100.0;
                ui.p.circle(x, cy + 0.8 * u, 9.0 * u, Color::BLACK.alpha(0.16));
                ui.p.circle(x, cy, 8.5 * u, Color::WHITE);
            }
            Load(form, all, mode) => {
                let part = rect(r.x, r.y, form.width() * u, r.h);
                load(ui, *form, all, part, u);
                if let Some(m) = mode {
                    ui.p.fill(rect(part.right() + 8.0 * u, cy - 15.0 * u, 1.0, 30.0 * u), 0.0, t.sep.alpha(t.sep.a * 1.4));
                    let c = self.keys(r, u)[0].0.center(34.0 * u, 34.0 * u);
                    let known = *m < 3;
                    press(ui, c, mode_icon(*m), if known { Color::WHITE } else { t.fg2 }, mode_ink(*m, &t), hot.is_some() && known);
                }
            }
            Switch(m) => {
                let c = r.center(r.w, 36.0 * u);
                ui.p.fill(c, c.h / 2.0, t.module_hover);
                for (b, i) in self.keys(r, u) {
                    let own = i == *m as usize;
                    if own || hot == Some(i) {
                        let thumb = b.center(b.w - 4.0 * u, 32.0 * u);
                        ui.p.fill(thumb, thumb.h / 2.0, if own { mode_ink(*m, &t) } else { t.module_hover });
                    }
                    ui.icon(mode_icon(i as u8), b.cx(), cy, 17.0 * u, 2.1, if own { Color::WHITE } else { t.fg });
                }
            }
            Speed(m) => {
                let (y, radius) = (cy + 10.0 * u, 20.0 * u);
                for (i, ink) in [t.good, t.live, t.warn].into_iter().enumerate() {
                    let from = 0.75 + i as f32 / 6.0 + 0.008;
                    ui.p.arc(cx, y, radius, 4.0 * u, from, from + 1.0 / 6.0 - 0.016, if *m < 3 { ink.alpha(if i == *m as usize { 1.0 } else { 0.4 }) } else { t.track });
                }
                if *m < 3 {
                    ui.p.line(&[(cx, y), on(cx, y, 13.5 * u, 0.75 + (*m as f32 + 0.5) / 6.0)], 2.6 * u, t.fg);
                }
                ui.p.circle(cx, y, 3.4 * u, t.fg);
            }
            Rise(m) => for i in 0..3 {
                let h = (12.0 + 10.0 * i as f32) * u;
                let lit = *m < 3 && i <= *m;
                ui.p.fill(rect(r.x + i as f32 * 9.5 * u, cy + 16.0 * u - h, 7.0 * u, h), 2.5 * u, if lit { [t.good, t.live, t.warn][*m as usize] } else { t.track });
            },
            Pill(icon, say, m) => {
                let c = r.center(r.w, 36.0 * u);
                let known = *m < 3;
                ui.p.fill(c, c.h / 2.0, if known { mode_ink(*m, &t) } else { t.module_hover });
                if hot.is_some() {
                    ui.p.fill(c, c.h / 2.0, Color::WHITE.alpha(0.14));
                }
                let ink = if known { Color::WHITE } else { t.fg };
                ui.icon(*icon, c.x + 20.0 * u, cy, 17.0 * u, 2.1, ink);
                ui.text(say, rect(c.x + 35.0 * u, cy, c.w - 42.0 * u, 0.0), 13.0 * u, SEMIBOLD, ink, Align::Left);
            }
            Turn(m) => {
                let at = |i: u8| 0.8 + 0.2 * i as f32;
                for i in 0..3 {
                    let (x, y) = on(cx, cy + 2.0 * u, 20.0 * u, at(i));
                    ui.p.circle(x, y, if i == *m { 2.8 } else { 1.8 } * u, if i == *m { [t.good, t.live, t.warn][i as usize] } else { t.track });
                }
                knob(ui, cx, cy + 2.0 * u, 14.0 * u, if *m < 3 { at(*m) } else { 0.5 }, u);
            }
            Red => press(ui, r.center(36.0 * u, 36.0 * u), Icon::Power, Color::WHITE, rgb(0xd70015), hot.is_some()),
            Ring(icon, v) => {
                let radius = r.w / 2.0 - 2.0 * u;
                ui.p.arc(cx, cy, radius, 3.0 * u, 0.0, 1.0, t.track);
                if *v > 0 {
                    ui.p.arc(cx, cy, radius, 3.0 * u, 0.0, *v as f32 / 100.0, t.live);
                }
                ui.icon(*icon, cx, cy, 16.0 * u, 2.2, t.fg);
            }
            Off => {
                let c = r.center(r.w, 36.0 * u);
                ui.p.fill(c, c.h / 2.0, t.module_hover);
                ui.p.circle(c.x + 18.0 * u, cy, 14.0 * u, rgb(0xd70015));
                ui.icon(Icon::Power, c.x + 18.0 * u, cy, 14.0 * u, 2.4, Color::WHITE);
                ui.text("Shut down", rect(c.x + 37.0 * u, cy, c.w - 40.0 * u, 0.0), 12.5 * u, SEMIBOLD, t.fg, Align::Left);
            }
            Rocker => {
                let c = r.center(r.w, 32.0 * u);
                let (top, low) = if t.black { (rgb(0xffffff), rgb(0xdde3ee)) } else { (rgb(0x5a6478), rgb(0x333b4b)) };
                ui.p.fill(c.inset(-2.0 * u, -2.0 * u), 9.0 * u, t.track);
                ui.p.fill_gradient(c, 7.0 * u, &[(0.0, low), (0.5, low), (1.0, top)], true);
                // (this side is down: it is on)
                ui.p.fill(rect(c.x, c.y, c.w / 2.0, c.h), 7.0 * u, t.good.alpha(0.3));
                ui.p.fill(rect(cx - 0.5, c.y, 1.0, c.h), 0.0, Color::BLACK.alpha(0.25));
                ui.p.line(&[(c.x + c.w * 0.25, cy - 6.0 * u), (c.x + c.w * 0.25, cy + 6.0 * u)], 2.4 * u, t.good_ink);
                ui.p.arc(c.x + c.w * 0.75, cy, 5.5 * u, 2.2 * u, 0.0, 1.0, t.fg);
            }
        }
    }
}
/// How far something is, as a line with round ends.
fn line(ui: &Ui, r: Rect, v: u8, ink: Color) {
    ui.p.fill(r, r.h / 2.0, ui.t.track);
    if v > 0 {
        ui.p.fill(rect(r.x, r.y, (r.w * v as f32 / 100.0).max(r.h), r.h), r.h / 2.0, ink);
    }
}
fn load(ui: &Ui, form: Form, all: &[Option<u8>; 3], r: Rect, u: f32) {
    let (t, cy) = (ui.t, r.cy());
    let say = |v: Option<u8>, sign: &str| v.map_or("\u{2013}".into(), |v| format!("{v}{sign}"));
    // (the first of those that are as busy)
    let top = (0..3).rev().max_by_key(|i| all[*i]).unwrap_or(0);
    let mut below = 0.0;
    for (i, v) in all.iter().enumerate() {
        let (n, part) = (i as f32, v.unwrap_or(0));
        let ink = load_ink(i, part, &t);
        match form {
            Form::Top if i == top => {
                ui.text(&say(*v, ""), rect(r.x, cy, 44.0 * u, 0.0), if part > 99 { 23.0 } else { 32.0 } * u, 650, t.fg, Align::Left);
                ui.text("%", rect(r.x + 43.0 * u, cy - 9.0 * u, 24.0 * u, 0.0), 13.0 * u, SEMIBOLD, t.fg2, Align::Left);
                ui.text(NAMES[i], rect(r.x + 43.0 * u, cy + 8.0 * u, 30.0 * u, 0.0), 11.0 * u, SEMIBOLD, if part >= 90 { t.hot } else { [t.accent, t.warn, t.good_ink][i] }, Align::Left);
                ui.p.fill(rect(r.x + 73.0 * u, cy - 16.0 * u, 1.0, 32.0 * u), 0.0, t.sep.alpha(t.sep.a * 1.4));
            }
            Form::Top => {
                let y = cy + (below * 18.0 - 9.0) * u;
                below += 1.0;
                ui.text(NAMES[i], rect(r.x + 81.0 * u, y, 26.0 * u, 0.0), 11.0 * u, SEMIBOLD, t.fg2, Align::Left);
                ui.text(&say(*v, "%"), rect(r.x + 100.0 * u, y, 32.0 * u, 0.0), 11.0 * u, SEMIBOLD, if part >= 90 { t.hot } else { t.fg }, Align::Right);
            }
            Form::Rows => {
                let y = cy + (n - 1.0) * 14.0 * u;
                ui.text(NAMES[i], rect(r.x, y, 32.0 * u, 0.0), 11.0 * u, SEMIBOLD, t.fg2, Align::Left);
                for k in 0..10u8 {
                    ui.p.circle(r.x + (36.0 + 10.5 * k as f32) * u, y, 3.4 * u, if part > k * 10 { ink } else { t.track });
                }
            }
            Form::Icons(num) => {
                let (x, y, radius) = (r.x + (20.0 + 46.0 * n) * u, if num { cy - 6.5 * u } else { cy }, if num { 15.5 } else { 18.0 } * u);
                ui.p.arc(x, y, radius, 3.4 * u, 0.0, 1.0, t.track);
                if part > 0 {
                    ui.p.arc(x, y, radius, 3.4 * u, 0.0, part as f32 / 100.0, ink);
                }
                ui.icon([Icon::Cpu, Icon::Gpu, Icon::Memory][i], x, y, if num { 14.0 } else { 17.0 } * u, 2.1, t.fg);
                if num {
                    ui.text(&say(*v, "%"), rect(x - 20.0 * u, cy + 18.5 * u, 40.0 * u, 0.0), 11.0 * u, SEMIBOLD, t.fg, Align::Center);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_can_be_pressed() {
        let find = |m: &Meter, x: f32| { let r = rect(10.0, 0.0, m.width(), 60.0); m.keys(r, 1.0).into_iter().find(|k| k.0.contains(10.0 + x, 30.0)).map(|k| k.1) };
        let s = Stepper(Icon::Sun, "50%".into());
        assert_eq!([find(&s, 5.0), find(&s, 63.0), find(&s, 120.0)], [Some(0), None, Some(1)]);
        assert_eq!([10.0, 55.0, 100.0].map(|x| find(&Switch(0), x)), [Some(0), Some(1), Some(2)]);
        let l = |m| Load(Form::Icons(false), [None; 3], m);
        assert_eq!([find(&l(Some(1)), 170.0), find(&l(Some(1)), 40.0), find(&l(None), 80.0)], [Some(NEXT), None, None]);
        assert!(Red.keys(rect(0.0, 0.0, 38.0, 60.0), 1.0).is_empty()); // (it opens the list, which asks first)
        // the track begins after the moon and ends before the sun
        assert_eq!(Dusk(0).slide(rect(0.0, 0.0, 122.0, 60.0), 1.0).map(|r| (r.x, r.right())), Some((22.0, 100.0)));
    }
}
