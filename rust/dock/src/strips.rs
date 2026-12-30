//! More looks for Recents: the newest files as a film strip, large, in a row, by name, by day, or in a pile.
use crate::kit::{Icon, Ui, SEMIBOLD};
use crate::looks::file;
use crate::recents::Pixels;
use smooth_compose::Align;
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};
use std::sync::Arc;

pub type Files = Vec<(Icon, Option<Arc<Pixels>>)>;
#[derive(Clone, PartialEq, Debug)]
pub enum Strip {
    Film(Files),
    Large(Files),
    Sizes(Files),
    Names(Vec<(Icon, String)>),
    /// How many came on each of the last seven days, and which day of the week today is.
    Week([usize; 7], usize),
    /// The newest four, and how many more there are.
    Pile(Files, usize),
}
use Strip::*;

impl Strip {
    pub fn width(&self) -> f32 {
        match self {
            Film(_) => 134.0,
            Large(_) => 58.0,
            Sizes(_) => 102.0,
            Names(_) => 128.0,
            Week(..) => 91.0,
            Pile(_, more) => 100.0 + if *more > 0 { 22.0 } else { 0.0 },
        }
    }
    pub fn paint(&self, ui: &mut Ui, r: Rect, u: f32) {
        let (t, cy) = (ui.t, r.cy());
        let none = (Icon::File, None);
        match self {
            Film(l) => {
                let c = r.center(r.w, 42.0 * u);
                ui.p.fill(c, 4.0 * u, rgb(0x14171d));
                for i in 0..19 {
                    for y in [c.y + 1.9 * u, c.bottom() - 5.1 * u] {
                        ui.p.fill(rect(c.x + (2.6 + 6.9 * i as f32) * u, y, 4.2 * u, 3.2 * u), 0.9 * u, Color::WHITE.alpha(0.75));
                    }
                }
                for i in 0..4 {
                    let one = rect(c.x + (3.0 + 32.4 * i as f32) * u, c.y + 7.0 * u, 30.6 * u, 28.0 * u);
                    ui.p.fill(one, 2.0 * u, Color::WHITE.alpha(0.12));
                    match l.get(i) {
                        Some((_, Some(p))) => ui.p.image(&crate::looks::bitmap(p), one, 2.0 * u, 1.0),
                        Some((icon, None)) => ui.icon(*icon, one.cx(), one.cy(), 14.0 * u, 2.1, Color::WHITE),
                        None => {}
                    }
                }
            }
            Large(l) => file(ui, r.center(r.w, 42.0 * u), l.first().unwrap_or(&none).0, &l.first().unwrap_or(&none).1, 7.0 * u),
            Sizes(l) => {
                let mut x = r.x;
                for (i, one) in [40.0, 30.0, 22.0].into_iter().enumerate() {
                    // (they stand on one line)
                    let c = rect(x, cy + (20.0 - one) * u, one * u, one * u);
                    x += (one + 5.0) * u;
                    match l.get(i) { Some(f) => file(ui, c, f.0, &f.1, one * 0.2 * u), None => ui.p.fill(c, one * 0.2 * u, t.track) }
                }
            }
            Names(l) if l.is_empty() => ui.text("No files yet", r, 13.0 * u, SEMIBOLD, t.fg, Align::Left),
            Names(l) => for (i, (icon, name)) in l.iter().enumerate() {
                let y = if l.len() < 2 { cy } else { cy + (i as f32 * 19.0 - 9.5) * u };
                let ink = if i == 0 { t.fg } else { t.fg2 };
                ui.icon(*icon, r.x + 7.0 * u, y, 13.0 * u, 2.1, ink);
                ui.text(name, rect(r.x + 20.0 * u, y, r.w - 20.0 * u, 0.0), 12.0 * u, SEMIBOLD, ink, Align::Left);
            },
            Week(l, today) => {
                let most = l.iter().copied().max().unwrap_or(0).max(1) as f32;
                for (i, n) in l.iter().enumerate() {
                    let (x, now) = (r.x + (6.5 + 13.0 * i as f32) * u, i == 6);
                    let h = if *n > 0 { (24.0 * *n as f32 / most).max(7.0) } else { 3.0 } * u;
                    ui.p.fill(rect(x - 3.5 * u, cy + 6.0 * u - h, 7.0 * u, h), 2.5 * u.min(h), if *n == 0 { t.track } else if now { t.live } else { t.fg.alpha(0.55) });
                    ui.text(["S", "M", "T", "W", "T", "F", "S"][(today + i + 1) % 7], rect(x - 6.5 * u, cy + 15.0 * u, 13.0 * u, 0.0), 10.0 * u, SEMIBOLD, if now { t.fg } else { t.fg2 }, Align::Center);
                }
            }
            Pile(l, more) => {
                let place = |i: usize| rect(r.x + 22.0 * i as f32 * u, cy - 17.0 * u, 34.0 * u, 34.0 * u);
                if *more > 0 {
                    let c = place(4);
                    ui.p.fill(c, c.w / 2.0, t.module_hover);
                    ui.text(&format!("+{}", (*more).min(99)), rect(c.x + 11.0 * u, cy, 23.0 * u, 0.0), 10.5 * u, SEMIBOLD, t.fg, Align::Center);
                }
                // (the newest first, and on top)
                for i in (0..4).rev() {
                    let c = place(i);
                    ui.p.fill(c.inset(-1.5 * u, -1.5 * u), c.w, if t.black { Color::WHITE } else { rgb(0x2a303b) });
                    match l.get(i) { Some(f) => file(ui, c, f.0, &f.1, c.w / 2.0), None => ui.p.fill(c, c.w / 2.0, t.track) }
                }
            }
        }
    }
}
