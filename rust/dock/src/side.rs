//! The widgets on a dock at the left or right of the screen: each in its smallest look, as narrow as the dock, with its
//! number under it when that is wanted (side.js).
use crate::extra::{self, Extra};
use crate::kit::{Icon, Ui, SEMIBOLD};
use crate::looks::{self, Kept, Lead, New};
use crate::sense::{Now, CPU, GPU, RAM};
use crate::sky::{self, Ink};
use crate::tiles::{self, Face, Measure, Own};
use crate::win::{What, Widget};
use crate::{media, Sizes};
use smooth_compose::Align;
use smooth_shapes::color::Color;
use smooth_shapes::rect;
use windows::Win32::Foundation::SYSTEMTIME;

/// Whether this one has something to write under it.
pub fn counts(w: What) -> bool {
    use Extra::*;
    match w {
        What::Clock | What::System | What::Volume | What::Battery | What::Keys | What::Weather => true,
        What::Extra(k) => matches!(k, Cpu | Ram | Gpu | Heat | Disk | Net | Wifi | Up | Mic | Bright | Bin | Clip | Mode | Time),
        _ => false,
    }
}
pub fn face(w: &Widget, now: &Now, h24: bool, t: &SYSTEMTIME, kept: &Kept, z: &Sizes, m: Measure) -> Face {
    let bare = |what, look| tiles::face(&Widget { what, look, num: false, ..w.clone() }, now, h24, t, kept);
    let alone = |l| Face::New(New::Pair(l, None, 0.0), 0, false, None);
    let part = |i| now.last(i).unwrap_or(0.0) as u8;
    let percent = |v: Option<f32>| v.map_or(String::new(), |v| format!("{}%", v.round()));
    let (face, say) = match w.what {
        What::Apps | What::Open => return Face::Apps,
        What::Clock | What::Extra(Extra::Time) => {
            let Face::Clock { hm, half, date, .. } = bare(What::Clock, 0) else { return Face::Gone };
            let (_, short) = date.split_once(' ').unwrap_or(("", &date));
            let short = short.to_string();
            (Face::Clock { hm, sec: String::new(), half, date: String::new() }, short)
        }
        What::System => (alone(Lead::Thirds([CPU, RAM, GPU].map(part))), percent(now.last(CPU))),
        What::Volume => (bare(w.what, 0), now.sound.as_ref().and_then(|s| s.as_ref()).map_or(String::new(), |s| if s.muted { "Muted".into() } else { format!("{}%", s.level.round()) })),
        What::Battery => match &now.battery {
            Some(Some(b)) => (bare(w.what, 2), format!("{}%", b.percent)),
            _ => (bare(w.what, 0), String::new()),
        },
        What::Keys => (bare(w.what, 0), now.keys.as_ref().and_then(|k| k.as_ref()).map_or(String::new(), |k| crate::keys::LEVELS[k.level as usize & 3].into())),
        What::Weather => (bare(w.what, 0), now.weather.sky.as_deref().map_or(String::new(), |s| sky::words(s).0)),
        What::Media => (now.media.tile(w.num, 0).map_or(Face::Gone, Face::Media), String::new()),
        What::Tray => (Face::Icon(Icon::Up, false, None), String::new()),
        What::Extra(k) => {
            let (icon, on, say) = extra::sign(k, now);
            let own = bare(w.what, 0);
            // (what is too wide for it is only its icon)
            let own = if let Extra::Cpu | Extra::Ram | Extra::Gpu = k {
                alone(Lead::Dial(icon, part(match k { Extra::Cpu => CPU, Extra::Ram => RAM, _ => GPU })))
            } else if matches!(own, Face::Icon(..)) || tiles::width(&own, z, m) > z.bar { Face::Icon(icon, !on, None) } else { own };
            (own, extra::brief(k, now).unwrap_or(say))
        }
        _ => (bare(w.what, 0), String::new()),
    };
    if face == Face::Gone {
        return face;
    }
    // (what isn't known yet keeps its place)
    let say = if say.is_empty() { "\u{2013}".into() } else { say };
    Face::Side(face.into(), if w.num && counts(w.what) { say } else { String::new() })
}
/// How long it is, along the dock.
pub fn tall(f: &Face, say: &str, z: &Sizes) -> f32 {
    let word = if say.is_empty() { 0.0 } else { WORD };
    match f {
        Face::Line => 13.0,
        Face::Plus => z.app,
        Face::Clock { half, .. } => (22.0 + big(z) + if half.is_empty() { 0.0 } else { 14.0 } + word).round(),
        Face::Media(_) => z.bar - 16.0,
        Face::Sky(..) => (z.bar - 16.0 + word * 0.8).round(),
        Face::Wall => (20.0 * z.pad + (z.bar - 20.0) * 0.6).round(),
        Face::Icon(..) => (20.0 * z.pad + z.icon + word).round(),
        _ => z.bar - 14.0 + word,
    }
}
const WORD: f32 = 14.0;
fn big(z: &Sizes) -> f32 {
    z.text(16.0, 19.0, 21.0)
}
/// In a place as wide as the dock and `tall`.
pub fn paint(f: &Face, say: &str, z: &Sizes, own: &Own, ui: &mut Ui) {
    let (a, t) = (ui.p.area(), ui.t);
    let high = a.h - if say.is_empty() { 0.0 } else { WORD };
    // (a line in the middle, made smaller until it fits)
    let line = |ui: &mut Ui, s: &str, y: f32, size: f32, weight: u16, color: Color| {
        let size = (size * ((a.w - 10.0) / ui.p.measure(s, size, weight)).min(1.0)).max(8.5);
        ui.text(s, rect(2.0, y, a.w - 4.0, 0.0), size, weight, color, Align::Center);
    };
    let under = a.h - WORD + 2.0;
    match f {
        Face::Line => return ui.p.fill(rect((a.w - 36.0) / 2.0, 6.0, 36.0, 1.0), 0.0, own.line),
        Face::Clock { hm, half, .. } => {
            line(ui, hm, 10.0 + big(z) / 2.0, big(z), 650, t.fg);
            line(ui, half, 18.0 + big(z), 10.5, SEMIBOLD, t.fg2);
        }
        Face::Media(s) => return media::art(ui, s, rect(8.0, 0.0, a.w - 16.0, a.h), (z.radius - 8.0).max(6.0)),
        Face::Sky(code, day, _) => {
            let r = rect(8.0, 0.0, a.w - 16.0, a.h);
            sky::coat(ui.p, r, (z.radius - 8.0).max(6.0), &t, *code, *day);
            let pic = z.zoom(24.0, 28.0, 32.0);
            let up = if say.is_empty() { (a.h - pic) / 2.0 } else { 6.0 };
            sky::icon(ui.p, *code, *day, ((a.w - pic) / 2.0, up, pic), Ink::Glossy);
            return line(ui, say, a.h - 14.0, 12.5, SEMIBOLD, Color::WHITE);
        }
        Face::Wall => {
            let r = a.center(a.w - 20.0, (a.w - 20.0) * 0.6);
            if let Some(b) = &own.wall {
                ui.p.image(b, r, 6.0, 1.0);
            }
            return ui.p.stroke(r, 6.0, 1.0, Color::WHITE.alpha(0.22));
        }
        Face::Icon(icon, dim, _) => ui.icon(*icon, a.w / 2.0, high / 2.0, z.icon, 2.0, if *dim { t.fg.alpha(t.fg.a * 0.5) } else { t.fg }),
        f => {
            let shared = ui.p.shared();
            let wide = tiles::width(f, z, &|s, size, weight| shared.measure(s, size, weight, None).0);
            ui.p.inner(rect((a.w - wide) / 2.0, 0.0, wide, high), |p| tiles::paint(f, z, t, own, p));
        }
    }
    line(ui, say, under, 11.0, SEMIBOLD, t.fg);
}
/// The label of one there: also what it would write itself elsewhere.
pub fn plain(w: &Widget) -> Widget {
    Widget { num: false, look: if matches!(w.what, What::Extra(_)) && looks::names(w.what).len() > 1 { 1 } else { 0 }, ..w.clone() }
}
