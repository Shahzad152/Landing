//! Quiet sounds, off unless they are turned on (core/sounds.js): a tick for a click, a small rise when something opens, two
//! notes when a file has come. They are worked out here, not recorded, and follow the volume of Windows.
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Tap,
    Open,
    Done,
}
const RATE: f32 = 44_100.0;
/// From when, how high at first and in the end, how long and how loud.
fn tones(k: Kind) -> &'static [(f32, f32, f32, f32, f32)] {
    match k {
        Kind::Tap => &[(0.0, 1900.0, 900.0, 0.035, 0.05)],
        Kind::Open => &[(0.0, 520.0, 780.0, 0.09, 0.045)],
        Kind::Done => &[(0.0, 880.0, 880.0, 0.32, 0.08), (0.11, 1318.5, 1318.5, 0.42, 0.07)],
    }
}
fn made(k: Kind) -> Vec<u8> {
    let long = tones(k).iter().map(|t| t.0 + t.3).fold(0.0, f32::max) + 0.03;
    let mut l = vec![0.0f32; (long * RATE) as usize];
    for &(from, a, b, time, loud) in tones(k) {
        let (mut turn, at) = (0.0f32, (from * RATE) as usize);
        for i in 0..(time * RATE) as usize {
            let t = i as f32 / RATE;
            turn += a * (b / a).powf(t / time) / RATE;
            // (it comes in 6 ms and dies away)
            let v = if t < 0.006 { t / 0.006 } else { (-7.0 * (t - 0.006) / time).exp() };
            l[at + i] += (turn * std::f32::consts::TAU).sin() * v * loud;
        }
    }
    let n = l.len() as u32 * 2;
    let mut w = Vec::with_capacity(44 + n as usize);
    w.extend(b"RIFF");
    w.extend((36 + n).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend([16u32, 0x0001_0001, RATE as u32, RATE as u32 * 2, 0x0010_0002].iter().flat_map(|v| v.to_le_bytes()));
    w.extend(b"data");
    w.extend(n.to_le_bytes());
    w.extend(l.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()));
    w
}
pub fn play(k: Kind) {
    static ALL: OnceLock<[Vec<u8>; 3]> = OnceLock::new();
    if crate::test("nofocus").is_some() {
        return eprintln!("sound: {k:?}");
    }
    let w = &ALL.get_or_init(|| [Kind::Tap, Kind::Open, Kind::Done].map(made))[k as usize];
    unsafe { let _ = PlaySoundW(PCWSTR(w.as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_wave_as_windows_reads_it() {
        for k in [Kind::Tap, Kind::Open, Kind::Done] {
            let w = made(k);
            let n = |i: usize| u32::from_le_bytes(w[i..i + 4].try_into().unwrap()) as usize;
            assert_eq!((n(4), n(40), n(24), &w[8..16]), (w.len() - 8, w.len() - 44, 44_100, &b"WAVEfmt "[..]));
            let top = w[44..].chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs()).max().unwrap();
            assert!((800..6000).contains(&top), "{k:?} {top}");
        }
    }
}
