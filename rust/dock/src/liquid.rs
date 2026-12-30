//! Nimbus's liquid glass: the shader of src/renderer/core/glass.js, worked out on the processor. It bends the
//! wallpaper picture only, never the screen, and runs only when a pill changes shape.
use smooth_shapes::{rect, Rect};

/// How far the shadow (and so the picture) reaches past the pill.
pub const REACH: f32 = 60.0;
/// The bend looks at most this far past the pill.
const LOOK: i32 = 96;
const BLURS: [f32; 4] = [0.0, 0.8, 1.6, 2.5];

#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub blur: f32,
    pub tint: f32,
    pub bevel: f32,
    pub depth: f32,
    pub radius: f32,
    /// Dark text on a bright wallpaper.
    pub black_ink: bool,
    /// A panel's glass: blurred so much that it is drawn from small copies of the picture.
    pub panel: bool,
}
impl Look {
    /// Settings, Look, Glass (0-100), as glassLook() in dock.js.
    pub fn new(glass: f32, radius: f32, half: f32, black_ink: bool) -> Look {
        let v = glass.clamp(0.0, 100.0) / 50.0;
        let (soft, deep) = ((1.0 - v).max(0.0), (v - 1.0).max(0.0));
        Look {
            blur: 2.5 + 10.5 * soft,
            tint: 0.12 + 0.14 * soft - 0.02 * deep,
            bevel: (24.0 + 9.5 * deep).min(half).min(radius.max(12.0)),
            depth: 42.0 + 4.0 * soft + 50.0 * deep,
            radius: radius.min(half),
            black_ink,
            panel: false,
        }
    }
    /// The same for panels: they hold much more small text, so they stay blurrier.
    pub fn panel(glass: f32, radius: f32, half: f32, black_ink: bool) -> Look {
        let v = glass.clamp(0.0, 100.0) / 50.0;
        let (soft, deep) = ((1.0 - v).max(0.0), (v - 1.0).max(0.0));
        Look {
            blur: 18.0 + 8.0 * soft - 2.0 * deep,
            tint: if black_ink { 0.42 } else { 0.34 } + 0.08 * soft,
            bevel: 24f32.min(half).min(radius.max(12.0)),
            depth: 46.0 + 38.0 * deep,
            radius: radius.min(half),
            black_ink,
            panel: true,
        }
    }
}

type Rgb = [f32; 3];
const ALL: [usize; 3] = [0, 1, 2];

struct Small {
    w: i32,
    h: i32,
    step: f32,
    px: Vec<[u8; 4]>,
}

/// The part of the desktop picture the glass needs: a strip round the dock at several blurs, and small copies of all of it.
pub struct Wall {
    w: i32,
    left: i32,
    top: i32,
    cols: i32,
    rows: i32,
    strips: Vec<Vec<[u8; 4]>>,
    blurs: [f32; 4],
    /// A half, a quarter, an eighth ... of its size.
    small: [Small; 5],
    to_lin: Vec<f32>,
    to_srgb: Vec<f32>,
}

fn mirror(i: i32, n: i32) -> i32 {
    if i >= 0 && i < n {
        return i;
    }
    let m = i.rem_euclid(2 * n);
    if m < n { m } else { 2 * n - 1 - m }
}
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// Rounded rectangle with slightly squared, continuous corners. Negative inside.
fn shape(x: f32, y: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let (qx, qy) = (x.abs() - hx + r, y.abs() - hy + r);
    let (mx, my) = (qx.max(0.0), qy.max(0.0));
    let l = if mx == 0.0 { my } else if my == 0.0 { mx } else { (mx.powf(2.3) + my.powf(2.3)).powf(1.0 / 2.3) };
    qx.max(qy).min(0.0) + l - r
}

/// Bilinear, in pixels from the top left of a picture `w` wide; `get` reads one pixel.
#[inline(always)]
fn bilinear<const N: usize>(x: f32, y: f32, get: impl Fn(i32, i32) -> [f32; N]) -> [f32; N] {
    let (x, y) = (x - 0.5, y - 0.5);
    let (fx, fy) = (x.floor(), y.floor());
    let (tx, ty, ix, iy) = (x - fx, y - fy, fx as i32, fy as i32);
    let (a, b, c, d) = (get(ix, iy), get(ix + 1, iy), get(ix, iy + 1), get(ix + 1, iy + 1));
    std::array::from_fn(|i| mix(mix(a[i], b[i], tx), mix(c[i], d[i], tx), ty))
}

impl Small {
    fn new(w: i32, h: i32, step: i32, get: impl Fn(i32, i32) -> Rgb) -> Small {
        let (sw, sh) = ((w / step).max(1), (h / step).max(1));
        let mut px = Vec::with_capacity((sw * sh) as usize);
        for y in 0..sh {
            for x in 0..sw {
                let mut s = [0f32; 3];
                for j in 0..step {
                    for i in 0..step {
                        let c = get((x * step + i).min(w - 1), (y * step + j).min(h - 1));
                        (0..3).for_each(|k| s[k] += c[k]);
                    }
                }
                let c = s.map(|v| (v / (step * step) as f32 * 255.0 + 0.5) as u8);
                px.push([c[0], c[1], c[2], 255]);
            }
        }
        Small { w: sw, h: sh, step: step as f32, px }
    }
    #[inline(always)]
    fn at<const N: usize>(&self, x: f32, y: f32, pick: [usize; N]) -> [f32; N] {
        bilinear(x / self.step, y / self.step, |i, j| {
            let c = self.px[(mirror(j, self.h) * self.w + mirror(i, self.w)) as usize];
            pick.map(|k| c[k] as f32 / 255.0)
        })
    }
}

#[inline(always)]
fn pixel(bgra: &[u8], w: i32, h: i32, x: i32, y: i32) -> Rgb {
    let i = ((mirror(y, h) * w + mirror(x, w)) * 4) as usize;
    [bgra[i + 2] as f32 / 255.0, bgra[i + 1] as f32 / 255.0, bgra[i] as f32 / 255.0]
}
impl Wall {
    /// `bgra`: the whole desktop picture, `w`×`h` pixels; `scale`: pixels per unit; the dock is somewhere in `at`: left, top, right, bottom.
    pub fn new(bgra: &[u8], w: i32, h: i32, at: [i32; 4], scale: f32, blur: f32) -> Wall {
        let mut wall = Wall {
            w,
            left: 0,
            top: 0,
            cols: 0,
            rows: 0,
            strips: vec![],
            blurs: [0.0; 4],
            small: [2, 4, 8, 16, 32].map(|s| Small::new(w, h, s, |x, y| pixel(bgra, w, h, x, y))),
            to_lin: (0..=1023).map(|i| (i as f32 / 1023.0).powf(2.2)).collect(),
            to_srgb: (0..=4095).map(|i| (i as f32 / 4095.0).powf(1.0 / 2.2)).collect(),
        };
        wall.cut(bgra, h, at, scale, blur);
        wall
    }
    /// Whether the strips are those a dock there with this blur needs.
    pub fn holds(&self, [left, from, right, to]: [i32; 4], scale: f32, blur: f32) -> bool {
        let look = (LOOK as f32 * scale).ceil() as i32;
        self.left <= (left - look).max(0) && self.left + self.cols >= (right + look).min(self.w) && self.top <= from - look && self.top + self.rows >= to + look && self.blurs == BLURS.map(|b| b * blur / 2.5)
    }
    /// Cuts the strips from the picture, all four at the same time: a slider in Settings waits for them.
    pub fn cut(&mut self, bgra: &[u8], h: i32, [left, from, right, to]: [i32; 4], scale: f32, blur: f32) {
        let w = self.w;
        let get = |x, y| pixel(bgra, w, h, x, y);
        let look = (LOOK as f32 * scale).ceil() as i32;
        let (top, rows) = (from - look, to - from + 2 * look);
        let left = (left - look).max(0);
        let cols = (right + look).min(w) - left;
        // (the glass at its softest blurs more than its clear setting: the same four steps, further apart)
        let blurs = BLURS.map(|b| b * blur / 2.5);
        let strip = |b: f32| {
            let b = b * scale;
            let spots: Vec<(f32, f32)> = (0..16).map(|i| {
                let (a, r) = (i as f32 * 2.39996, ((i as f32 + 0.5) / 16.0).sqrt() * b);
                (r * a.cos(), r * a.sin())
            }).collect();
            let mut out = Vec::with_capacity((cols * rows) as usize);
            for y in 0..rows {
                for x in left..left + cols {
                    let c = if b == 0.0 { get(x, top + y) } else {
                        let mut s = [0f32; 3];
                        for (dx, dy) in &spots {
                            let c = bilinear(x as f32 + 0.5 + dx, (top + y) as f32 + 0.5 + dy, get);
                            (0..3).for_each(|k| s[k] += c[k] / 16.0);
                        }
                        s
                    };
                    out.push([(c[0] * 255.0 + 0.5) as u8, (c[1] * 255.0 + 0.5) as u8, (c[2] * 255.0 + 0.5) as u8, 255]);
                }
            }
            out
        };
        self.strips = std::thread::scope(|s| blurs.map(|b| s.spawn(move || strip(b))).map(|t| t.join().unwrap()).into());
        (self.left, self.top, self.cols, self.rows, self.blurs) = (left, top, cols, rows, blurs);
    }

    /// Whether dark text reads better than white over this part of the picture (inkFor in glass.js).
    pub fn wants_black(&self, r: Rect) -> bool {
        let s = &self.small[2];
        let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let (mut sum, mut n) = (0.0, 0.0);
        for y in (r.y / s.step) as i32..=(r.bottom() / s.step) as i32 {
            for x in (r.x / s.step) as i32..=(r.right() / s.step) as i32 {
                let c = s.px[(mirror(y, s.h) * s.w + mirror(x, s.w)) as usize];
                let c = [0, 1, 2].map(|k| lin(c[k] as f32 / 255.0));
                sum += 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                n += 1.0;
            }
        }
        let l = sum / f32::max(n, 1.0);
        (l + 0.05) / 0.05 > 1.05 / (l + 0.05) * 1.6
    }

    /// The colours `pick` of the picture at one blur; `blurred` is between two of them.
    #[inline(always)]
    fn strip<const N: usize>(&self, k: usize, x: f32, y: f32, pick: [usize; N]) -> [f32; N] {
        let s = &self.strips[k];
        bilinear(x, y - self.top as f32, |i, j| {
            let c = s[(j.clamp(0, self.rows - 1) * self.cols + (mirror(i, self.w) - self.left).clamp(0, self.cols - 1)) as usize];
            pick.map(|k| c[k] as f32 / 255.0)
        })
    }
    /// blurred() of glass.js: sixteen looks round the place, each in the copy that suits this blur (`b` in pixels).
    fn soft<const N: usize>(&self, x: f32, y: f32, b: f32, pick: [usize; N]) -> [f32; N] {
        let lod = ((b * 0.55).log2() - 1.0).clamp(0.0, 3.99);
        let (k, t) = (lod as usize, lod.fract());
        let mut s = [0f32; N];
        for i in 0..16 {
            let (a, r) = (i as f32 * 2.39996, ((i as f32 + 0.5) / 16.0).sqrt() * b);
            let (x, y) = (x + r * a.cos(), y + r * a.sin());
            let (c, d) = (self.small[k].at(x, y, pick), self.small[k + 1].at(x, y, pick));
            (0..N).for_each(|j| s[j] += mix(c[j], d[j], t) / 16.0);
        }
        s
    }
    #[inline(always)]
    fn blurred<const N: usize>(&self, x: f32, y: f32, b: f32, pick: [usize; N]) -> [f32; N] {
        let k = (1..3).find(|&k| b <= self.blurs[k]).unwrap_or(3);
        let t = ((b - self.blurs[k - 1]) / (self.blurs[k] - self.blurs[k - 1]).max(1e-4)).clamp(0.0, 1.0);
        if t > 0.98 {
            return self.strip(k, x, y, pick);
        }
        let (a, c) = (self.strip(k - 1, x, y, pick), self.strip(k, x, y, pick));
        std::array::from_fn(|i| mix(a[i], c[i], t))
    }

    /// The pill `r` with its shadow, premultiplied BGRA, as a picture that starts REACH up and left of it.
    /// `r` in units from the display's corner (its width whole pixels); `scale`: pixels per unit.
    pub fn draw(&self, r: Rect, look: &Look, scale: f32, mould: &mut Mould) -> (u32, u32, Vec<u8>) {
        let (w, h) = (((r.w + 2.0 * REACH) * scale).ceil() as usize, ((r.h + 2.0 * REACH) * scale).ceil() as usize);
        mould.fit(r, look, scale, w, h);
        let mould = &*mould;
        // a panel's flat middle is so soft that every fourth pixel is enough
        let (x0, y0, full) = (r.x * scale - 8.0, r.y * scale - 8.0, look.blur * scale);
        let flat = look.panel.then(|| Small::new((r.w * scale) as i32 + 16, (r.h * scale) as i32 + 16, 4, |x, y| if x % 4 == 0 && y % 4 == 0 { self.soft(x0 + x as f32 + 2.0, y0 + y as f32 + 2.0, full, ALL).map(|v| v * 16.0) } else { [0.0; 3] }));
        let flat = flat.as_ref().map(|f| (f, x0, y0));
        let mut out = vec![0u8; w * h * 4];
        // four at a time, each every fourth row: all the work is in the middle ones
        let mut rows: [Vec<(usize, &mut [u8])>; 4] = Default::default();
        out.chunks_exact_mut(w * 4).enumerate().for_each(|(y, row)| rows[y % 4].push((y, row)));
        std::thread::scope(|t| {
            for rows in rows {
                t.spawn(move || {
                    for (y, row) in rows {
                        let (qy, bends) = ((y as f32 + 0.5) / scale - REACH - r.h / 2.0, &mould.bends[y * mould.cols..][..mould.cols]);
                        for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                            // (left end, the middle over and over, right end)
                            let half = mould.cols / 2;
                            let at = if x < half { x } else if x >= w - half { x + mould.cols - w } else { half };
                            *px = self.pixel((x as f32 + 0.5) / scale - REACH - r.w / 2.0, qy, &bends[at], r, look, scale, flat);
                        }
                    }
                });
            }
        });
        (w as u32, h as u32, out)
    }

    fn pixel(&self, qx: f32, qy: f32, m: &Bend, at: Rect, l: &Look, scale: f32, flat: Option<(&Small, f32, f32)>) -> [u8; 4] {
        if m.cover <= 0.0 {
            return [0, 0, 0, (m.shadow * 255.0 + 0.5) as u8];
        }
        let (hy, white, u) = (at.h / 2.0, l.black_ink, m.u);
        // everything below reads the picture, which is in pixels
        let (px, py) = ((at.cx() + qx) * scale, (at.cy() + qy) * scale);
        let mut g = if let Some((f, x0, y0)) = flat {
            if m.blur > l.blur * 0.98 {
                f.at(px - x0, py - y0, ALL)
            } else {
                std::array::from_fn(|i| self.soft(px - m.n.0 * m.shift[i], py - m.n.1 * m.shift[i], m.blur * scale, [i])[0])
            }
        } else if u > 0.0 {
            std::array::from_fn(|i| self.blurred(px - m.n.0 * m.shift[i], py - m.n.1 * m.shift[i], m.blur, [i])[0])
        } else {
            self.blurred(px, py, m.blur, [0, 1, 2])
        };
        let grey = 0.2126 * g[0] + 0.7152 * g[1] + 0.0722 * g[2];
        let tint = if white { [1.0, 1.0, 1.0] } else { [0.07, 0.08, 0.11] };
        let above = 1.0 - ((qy + hy) / (2.0 * hy)).clamp(0.0, 1.0);
        let fall = (if white { 0.05 } else { 0.075 }) * above.powf(1.6); // light falls from above
        for i in 0..3 {
            g[i] = mix(mix(grey, g[i], 1.12), tint[i], l.tint * (1.0 - 0.75 * u * u)) + fall;
        }

        // Behind text the glass is never too bright for white text, or too dark for black: at least 4.5:1. The rim is free.
        let mut lin = g.map(|v| self.to_lin[(v.clamp(0.0, 1.0) * 1023.0 + 0.5) as usize]);
        let y = 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
        if white {
            let k = m.mid * ((0.42 - y) / (1.0 - y).max(0.01)).clamp(0.0, 1.0);
            lin = lin.map(|v| mix(v, 1.0, k));
        } else if y >= 0.07 {
            let k = mix(1.0, (0.07 + 0.09 * (1.0 - ((0.07 - y) / 0.09).exp())) / y, m.mid);
            lin = lin.map(|v| v * k);
        }
        g = lin.map(|v| self.to_srgb[(v.clamp(0.0, 1.0) * 4095.0 + 0.5) as usize]);

        if m.fr > 0.002 {
            let o = 14.0 + 110.0 * u; // the rim mirrors what lies just outside it
            let p = |far: f32, up: f32| (px + m.n.0 * far * scale, py + (m.n.1 * far - up) * scale);
            let (a, b, c) = (p(o, 0.0), p(o + 60.0, 0.0), p(o + 130.0, 40.0));
            let (a, b, c1, c2) = (self.small[2].at(a.0, a.1, ALL), self.small[3].at(b.0, b.1, ALL), self.small[3].at(c.0, c.1, ALL), self.small[4].at(c.0, c.1, ALL));
            for i in 0..3 {
                let env = (a[i] + b[i] + mix(c1[i], c2[i], 0.6)) / 3.0;
                g[i] = 1.0 - (1.0 - g[i]) * (1.0 - env * (if white { 0.25 } else { 0.75 }) * m.fr) + m.glow;
            }
        }
        g = g.map(|v| mix(v, 1.0, m.line)); // the lit hairline
        let c = |v: f32| (v.clamp(0.0, 1.0) * m.cover * 255.0 + 0.5) as u8;
        [c(g[2]), c(g[1]), c(g[0]), ((m.shadow * (1.0 - m.cover) + m.cover) * 255.0 + 0.5) as u8]
    }
}

/// How a pill bends, worked out once: its two ends and one column of the middle, which is the same all along. A pill
/// that only gets wider (the icons' zoom) keeps it.
#[derive(Default)]
pub struct Mould {
    key: Option<(usize, usize, Look, f32)>,
    cols: usize,
    bends: Vec<Bend>,
}
impl Mould {
    fn fit(&mut self, r: Rect, look: &Look, scale: f32, w: usize, h: usize) {
        let end = ((REACH + look.radius + 1.0) * scale).ceil() as usize + 1;
        let cols = w.min(2 * end + 1);
        let key = Some((cols, h, *look, scale));
        if self.key == key {
            return;
        }
        // the same pill, only as wide as its ends need
        let at = rect(r.x, r.y, r.w - (w - cols) as f32 / scale, r.h);
        self.bends = (0..h * cols).map(|i| Bend::new(((i % cols) as f32 + 0.5) / scale - REACH - at.w / 2.0, ((i / cols) as f32 + 0.5) / scale - REACH - at.h / 2.0, at, look, scale)).collect();
        (self.key, self.cols) = (key, cols);
    }
}

/// What the shape of the glass does to one point: the same whatever picture is behind it.
#[derive(Default)]
struct Bend {
    shadow: f32,
    cover: f32,
    /// 1 at the rim, 0 where it is flat.
    u: f32,
    blur: f32,
    /// Outwards.
    n: (f32, f32),
    /// How far each colour is bent, in pixels.
    shift: Rgb,
    /// How bright the mirrored rim, the light on it and the hairline are; and how much of the place is behind text.
    fr: f32,
    glow: f32,
    line: f32,
    mid: f32,
}
impl Bend {
    fn new(qx: f32, qy: f32, at: Rect, l: &Look, scale: f32) -> Bend {
        let (hx, hy, r, white) = (at.w / 2.0, at.h / 2.0, l.radius, l.black_ink);
        let d = shape(qx, qy, hx, hy, r);
        let out = smoothstep(-0.5, 0.5, d);
        let shadow = if out > 0.0 {
            let s = shape(qx, qy - 8.0, hx, hy, r).max(0.0);
            (if white { 0.16 } else { 0.26 }) * (-s * s / 420.0).exp() * out
        } else { 0.0 };
        let cover = 1.0 - smoothstep(-0.5 / scale, 0.5 / scale, d);
        // The glass rises on one smooth curve from the rim to the flat, and light bends by Snell's law on that slope.
        // One refractive index per channel gives the faint colour fringe.
        let u = (1.0 + d / l.bevel).clamp(0.0, 0.995);
        let mut b = Bend { shadow, cover, u, blur: l.blur * (1.0 - 0.85 * smoothstep(0.1, 0.9, u)), mid: 1.0 - smoothstep(0.45, 0.95, u), ..Default::default() };
        if cover <= 0.0 || u <= 0.0 {
            return b;
        }
        const K: f32 = 2.6;
        let nx = shape(qx + 0.75, qy, hx, hy, r) - shape(qx - 0.75, qy, hx, hy, r) + 1e-6;
        let ny = shape(qx, qy + 0.75, hx, hy, r) - shape(qx, qy - 0.75, hx, hy, r) + 1e-6;
        let len = nx.hypot(ny);
        b.n = (nx / len, ny / len);
        let k = 1.0 - u.powf(K);
        let rise = k.powf(1.0 / K) * l.bevel * 0.8;
        let a = (0.8 * u.powf(K - 1.0) / k.powf((K - 1.0) / K)).atan();
        b.shift = [1.47f32, 1.50, 1.535].map(|index| (l.depth + rise) * (a - (a.sin() / index).asin()).tan() * scale);
        let (f, fr) = (b.n.0 * -0.4512 + b.n.1 * -0.8924, u * u * u * u * u);
        b.fr = fr;
        b.glow = (if white { 0.16 } else { 0.13 }) * fr * (0.35 + 0.65 * smoothstep(-0.2, 1.0, f)) + (if white { 0.12 } else { 0.09 }) * fr * smoothstep(0.3, 1.0, -f);
        b.line = (1.0 - smoothstep(0.4, 1.5, -d)) * (0.16 + 0.74 * f.max(0.0).powf(1.6) + 0.42 * (-f).max(0.0).powf(2.2));
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(v: u8) -> Wall {
        Wall::new(&[v, v, v, 255].repeat(400 * 300), 400, 300, [0, 200, 400, 255], 1.0, 2.5)
    }
    #[test]
    fn solid_inside_shadow_outside() {
        let look = Look::new(100.0, 16.0, 27.5, false);
        let (w, h, px) = wall(120).draw(rect(100.0, 200.0, 200.0, 55.0), &look, 1.0, &mut Mould::default());
        let at = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..][..4];
        assert_eq!((w, h), (320, 175));
        assert_eq!(at(160, 87)[3], 255);
        assert!(at(160, 59)[3] > 0 && at(160, 59)[3] < 90);
        assert!(at(0, 0)[3] < 3);
        // premultiplied: no colour is ever above its alpha
        assert!(px.chunks(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
    }
    #[test]
    fn a_kept_mould_draws_the_same() {
        // the zoom reuses the ends for every width: narrower, then wider, must equal a fresh one
        let (w, look, mut kept) = (wall(90), Look::new(100.0, 16.0, 27.5, false), Mould::default());
        for wide in [120.0, 260.0, 30.0, 181.0] {
            let r = rect(60.0, 200.0, wide, 55.0);
            assert!(w.draw(r, &look, 1.0, &mut kept) == w.draw(r, &look, 1.0, &mut Mould::default()), "{wide}");
        }
    }
    #[test]
    fn a_panel_is_soft_glass() {
        // half black, half white: far from the line each side keeps its own shade, across it they flow into each other
        let half: Vec<u8> = (0..400 * 300).flat_map(|i| if i % 400 < 200 { [0, 0, 0, 255] } else { [255, 255, 255, 255] }).collect();
        let look = Look::panel(100.0, 14.0, 80.0, false);
        let (w, _, px) = Wall::new(&half, 400, 300, [0, 240, 400, 290], 1.0, 2.5).draw(rect(100.0, 40.0, 200.0, 160.0), &look, 1.0, &mut Mould::default());
        let at = |x: u32| px[((140 * w + x) * 4) as usize];
        assert!(at(90) < at(155) && at(155) < at(165) && at(165) < at(230), "{:?}", [90, 120, 155, 165, 200, 230].map(at));
        assert!(at(230) > at(200) - 3 && at(165) - at(155) < 90);
        assert_eq!(px[((140 * w + 160) * 4 + 3) as usize], 255);
    }
    #[test]
    fn text_stays_readable() {
        let r = rect(100.0, 200.0, 200.0, 55.0);
        assert!(wall(250).wants_black(r) && !wall(20).wants_black(r));
        // a white wallpaper under white text is darkened to 4.5:1 or better
        let (w, _, px) = wall(255).draw(r, &Look::new(100.0, 16.0, 27.5, false), 1.0, &mut Mould::default());
        let v = (px[((87 * w + 160) * 4) as usize] as f32 / 255.0).powf(2.2);
        assert!(1.05 / (v + 0.05) >= 4.5, "{v}");
    }
    /// Not a check: writes the glass over this PC's own wallpaper to NIMBUS_OUT, to compare with glass.js.
    #[test]
    #[ignore]
    fn picture() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let look = Look::new(100.0, 16.0, 27.5, false);
        let w = Wall::new(&crate::win::desktop(1920, 1080), 1920, 1080, [0, 1017, 1920, 1072], 1.0, look.blur);
        let r = rect(700.0, 1017.0, 420.0, 55.0);
        let t = std::time::Instant::now();
        let mut m = Mould::default();
        (0..20).for_each(|_| drop(w.draw(r, &look, 1.0, &mut m)));
        let each = t.elapsed() / 20;
        let (pw, ph, px) = w.draw(r, &look, 1.0, &mut m);
        let panel = rect(1300.0, 710.0, 246.0, 294.0);
        let t = std::time::Instant::now();
        let (_, _, soft) = w.draw(panel, &Look::panel(100.0, 14.76, 123.0, false), 1.0, &mut Mould::default());
        println!("a panel in {:?}", t.elapsed());
        std::fs::write(std::env::var("NIMBUS_OUT").unwrap() + ".panel", soft).unwrap();
        println!("{pw}x{ph} in {each:?}, black ink {}", w.wants_black(rect(600.0, 1017.0, 720.0, 55.0)));
        std::fs::write(std::env::var("NIMBUS_OUT").unwrap(), px).unwrap();
    }
}
