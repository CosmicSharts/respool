//! The pretend tape itself: camera, tape and capture box, one half-picture at a time.

use crate::rng::Rng;
use serde::{Deserialize, Serialize};

pub const FILM_W: usize = 1440;
pub const FILM_H: usize = 1080;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Standard {
    /// 576 lines, 50 half-pictures a second.
    Pal,
    /// 480 lines, 59.94 half-pictures a second.
    Ntsc,
}

impl Standard {
    pub fn lines(self) -> usize {
        if self == Standard::Pal { 576 } else { 480 }
    }
    /// How many of the 720 samples hold the 4:3 picture.
    pub fn active(self) -> usize {
        if self == Standard::Pal { 702 } else { 704 }
    }
    pub fn rate(self) -> &'static str {
        if self == Standard::Pal { "25" } else { "30000/1001" }
    }
    pub fn sar(self) -> &'static str {
        if self == Standard::Pal { "12/11" } else { "10/11" }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Format {
    /// Digital camcorder stream.
    Dv,
    /// Disc or TV recorder.
    Mpeg2,
    /// A careful capture, nothing lost.
    Lossless,
    /// A cheap capture stick: striped pictures squeezed into a small MP4 that claims to be whole.
    Stick,
}

impl Format {
    /// Whether the half-picture with the top line comes first.
    pub fn top_first(self) -> bool {
        self != Format::Dv
    }
}

/// Everything tape does to a picture. Zero means "not at all".
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Damage {
    /// Cut into half-pictures, 50 or 60 a second. Off: whole pictures at 25 or 30.
    pub stripes: bool,
    /// How much brightness detail survives, in megahertz (VHS about 3, camcorder Hi8 5, DV everything).
    pub detail_mhz: f32,
    /// Bright and dark outlines added by the recorder.
    pub outline: f32,
    /// How much colour detail survives, in megahertz (VHS about 0.5).
    pub colour_mhz: f32,
    /// Colour printed off its place: samples to the right and half-picture lines down.
    pub colour_right: f32,
    pub colour_down: f32,
    /// Lost colour strength and contrast, 0 to 1.
    pub fade: f32,
    /// Colour cast: red, green and blue strength.
    pub cast: [f32; 3],
    /// Noise, in steps of 255.
    pub camera_noise: f32,
    pub noise: f32,
    pub colour_noise: f32,
    /// Each line a touch lighter or darker than the next, along its whole length.
    pub line_noise: f32,
    /// Slow side-to-side bending of the lines, in samples.
    pub wobble: f32,
    /// Each line jumping by itself, in samples.
    pub jitter: f32,
    /// The bent top of a tape picture, in samples.
    pub hook: f32,
    /// Torn lines at the bottom of each half-picture.
    pub torn: usize,
    /// White or black streaks per half-picture.
    pub dropouts: f32,
    /// Single lines ripped sideways, new ones per half-picture. A scratch crosses a few half-pictures in a row.
    #[serde(default)]
    pub ripped: f32,
    /// Blue leaking in along the left edge of bright lines, in steps of 255 at full light
    #[serde(default)]
    pub stain: f32,
    /// Brightness pulsing, 0 to 1.
    pub flicker: f32,
    /// Black edges left and right, as every capture has.
    pub borders: bool,
}

impl Default for Damage {
    fn default() -> Self {
        Self {
            stripes: true,
            detail_mhz: 0.,
            outline: 0.,
            colour_mhz: 0.,
            colour_right: 0.,
            colour_down: 0.,
            fade: 0.,
            cast: [1.; 3],
            camera_noise: 0.,
            noise: 0.,
            colour_noise: 0.,
            line_noise: 0.,
            wobble: 0.,
            jitter: 0.,
            hook: 0.,
            torn: 0,
            dropouts: 0.,
            ripped: 0.,
            stain: 0.,
            flicker: 0.,
            borders: true,
        }
    }
}

impl Damage {
    pub fn preset(name: &str) -> Option<Self> {
        let d = Self::default();
        Some(match name {
            "stripes" => d,
            "good" => Self { stripes: false, borders: false, ..d },
            "dv" => Self { camera_noise: 1.6, borders: true, ..d },
            "hi8" => Self {
                detail_mhz: 4.6,
                outline: 0.25,
                colour_mhz: 0.75,
                colour_right: 1.0,
                colour_down: 0.5,
                fade: 0.12,
                cast: [1.03, 1.0, 0.96],
                camera_noise: 2.0,
                noise: 2.6,
                colour_noise: 3.0,
                wobble: 0.3,
                jitter: 0.12,
                hook: 0.6,
                torn: 4,
                dropouts: 0.25,
                flicker: 0.004,
                ..d
            },
            "vhs" => Self {
                detail_mhz: 3.0,
                outline: 0.45,
                colour_mhz: 0.5,
                colour_right: 2.6,
                colour_down: 1.3,
                fade: 0.32,
                cast: [1.06, 0.98, 0.93],
                camera_noise: 2.4,
                noise: 4.4,
                colour_noise: 5.0,
                wobble: 0.8,
                jitter: 0.28,
                hook: 2.0,
                torn: 5,
                dropouts: 0.8,
                flicker: 0.008,
                ..d
            },
            "worn" => Self {
                detail_mhz: 2.5,
                outline: 0.55,
                colour_mhz: 0.42,
                colour_right: 4.2,
                colour_down: 2.2,
                fade: 0.5,
                cast: [1.13, 0.94, 0.90],
                camera_noise: 3.5,
                noise: 8.0,
                colour_noise: 9.0,
                wobble: 1.5,
                jitter: 0.55,
                hook: 3.5,
                torn: 7,
                dropouts: 2.6,
                flicker: 0.018,
                ..d
            },
            _ => return None,
        })
    }
    /// The same tape with only one kind of damage left on it.
    pub fn only(&self, what: &str) -> Option<Self> {
        let z = Self { stripes: false, borders: false, ..Self::default() };
        let s = self.clone();
        Some(match what {
            "stripes" => Self { stripes: true, ..z },
            "noise" => Self { stripes: true, camera_noise: s.camera_noise, noise: s.noise, colour_noise: s.colour_noise, line_noise: s.line_noise, ..z },
            "wobble" => Self { stripes: true, wobble: s.wobble, jitter: s.jitter, hook: s.hook, borders: true, ..z },
            "streaks" => Self { stripes: true, dropouts: s.dropouts.max(1.5), ..z },
            "ripped" => Self { stripes: true, ripped: s.ripped.max(0.3), ..z },
            "smear" => Self { stripes: true, colour_mhz: s.colour_mhz, colour_right: s.colour_right, colour_down: s.colour_down, ..z },
            "fade" => Self { stripes: true, fade: s.fade, cast: s.cast, ..z },
            "soft" => Self { stripes: true, detail_mhz: s.detail_mhz, outline: s.outline, ..z },
            "torn" => Self { stripes: true, torn: s.torn, borders: true, ..z },
            _ => return None,
        })
    }
}

/// What was really done to one half-picture, kept so that repairs can be checked against it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FieldTruth {
    /// How far each line was pushed to the right, in samples.
    pub shift: Vec<f32>,
    /// Streaks: line in the half-picture, first and last sample.
    pub streaks: Vec<(usize, usize, usize)>,
    /// Lines ripped sideways.
    #[serde(default)]
    pub rips: Vec<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tape {
    pub standard: Standard,
    pub format: Format,
    pub damage: Damage,
    pub seed: u64,
}

pub struct Film {
    /// Brightness 0 to 1 and two colour differences around 0, each 1440 by 1080.
    pub y: Vec<f32>,
    pub u: Vec<f32>,
    pub v: Vec<f32>,
}

impl Film {
    pub fn from_rgb24(b: &[u8], fade: f32, cast: [f32; 3]) -> Self {
        let n = FILM_W * FILM_H;
        let (mut y, mut u, mut v) = (vec![0.; n], vec![0.; n], vec![0.; n]);
        let (lift, gain, sat) = (0.055 * fade, 1. - 0.24 * fade, 1. - 0.62 * fade);
        for i in 0..n {
            let c = [0, 1, 2].map(|k| (b[3 * i + k] as f32 / 255. * cast[k]).min(1.) * gain + lift);
            let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            y[i] = l;
            u[i] = (c[2] - l) / 1.772 * sat;
            v[i] = (c[0] - l) / 1.402 * sat;
        }
        Self { y, u, v }
    }
}

/// A filter that lets through detail up to `mhz`, on lines sampled at 13.5 MHz.
pub fn low_pass(mhz: f32) -> Vec<f32> {
    let fc = mhz / 13.5;
    let r = ((1.35 / fc).round() as i32).clamp(2, 60);
    let mut k: Vec<f32> = (-r..=r)
        .map(|i| {
            let x = i as f32;
            let s = if i == 0 { 2. * fc } else { (std::f32::consts::TAU * fc * x).sin() / (std::f32::consts::PI * x) };
            s * (0.5 + 0.5 * (std::f32::consts::PI * x / (r as f32 + 1.)).cos())
        })
        .collect();
    let t: f32 = k.iter().sum();
    k.iter_mut().for_each(|v| *v /= t);
    k
}

pub fn filter(line: &[f32], k: &[f32], out: &mut [f32]) {
    let (n, r) = (line.len() as i32, (k.len() / 2) as i32);
    for (x, o) in out.iter_mut().enumerate() {
        let x = x as i32;
        *o = if x >= r && x + r < n {
            let s = &line[(x - r) as usize..=(x + r) as usize];
            s.iter().zip(k).map(|(a, b)| a * b).sum()
        } else {
            k.iter().enumerate().map(|(i, b)| line[(x + i as i32 - r).clamp(0, n - 1) as usize] * b).sum()
        };
    }
}

fn cubic(line: &[f32], x: f32) -> f32 {
    let i = x.floor();
    let (f, i, n) = (x - i, i as i32, line.len() as i32);
    let g = |k: i32| line[(i + k).clamp(0, n - 1) as usize];
    let (a, b, c, d) = (g(-1), g(0), g(1), g(2));
    b + 0.5 * f * (c - a + f * (2. * a - 5. * b + 4. * c - d + f * (3. * (b - c) + d - a)))
}

/// Shrinks rows or columns with a clean, sharp filter.
struct Shrink {
    first: Vec<i32>,
    weights: Vec<Vec<f32>>,
}

impl Shrink {
    fn sinc(from: usize, to: usize) -> Self {
        let s = from as f32 / to as f32;
        Self::build(from, to, 3. * s, |d| {
            let t = d / s;
            if t.abs() < 1e-5 {
                1.
            } else if t.abs() >= 3. {
                0.
            } else {
                let p = std::f32::consts::PI * t;
                p.sin() / p * (p / 3.).sin() / (p / 3.)
            }
        })
    }
    /// What a sensor row of the given height, in output rows, really sees.
    fn sensor(from: usize, to: usize, rows: f32) -> Self {
        let half = 0.5 * rows * from as f32 / to as f32;
        Self::build(from, to, half + 1., |d| (half + 0.5 - d.abs()).clamp(0., 1.))
    }
    fn build(from: usize, to: usize, reach: f32, w: impl Fn(f32) -> f32) -> Self {
        let s = from as f32 / to as f32;
        let (mut first, mut weights) = (vec![], vec![]);
        for i in 0..to {
            let c = (i as f32 + 0.5) * s - 0.5;
            let a = (c - reach).floor() as i32;
            let mut v: Vec<f32> = (a..=(c + reach).ceil() as i32).map(|k| w(k as f32 - c)).collect();
            let t: f32 = v.iter().sum();
            v.iter_mut().for_each(|x| *x /= t);
            first.push(a);
            weights.push(v);
        }
        Self { first, weights }
    }
}

pub struct Maker {
    pub tape: Tape,
    down: Shrink,
    across: Shrink,
    k_y: Option<Vec<f32>>,
    k_c: Option<Vec<f32>>,
    k_noise: Vec<f32>,
    k_low: Vec<f32>,
    k_cnoise: Vec<f32>,
    norm_y: f32,
    norm_c: f32,
}

/// One damaged half-picture: 720 samples by half the lines, three planes.
pub struct Field {
    pub y: Vec<f32>,
    pub u: Vec<f32>,
    pub v: Vec<f32>,
    pub truth: FieldTruth,
}

impl Maker {
    pub fn new(tape: Tape) -> Self {
        let d = &tape.damage;
        let h = tape.standard.lines();
        let k_noise = low_pass(if d.detail_mhz > 0. { (d.detail_mhz * 1.25).min(6.) } else { 6. });
        let k_low = low_pass(0.9);
        let k_cnoise = low_pass(if d.colour_mhz > 0. { d.colour_mhz * 1.2 } else { 2. });
        let mut m = Self {
            down: Shrink::sensor(FILM_H, h, if d.stripes { 2. } else { 1. }),
            across: Shrink::sinc(FILM_W, tape.standard.active()),
            k_y: (d.detail_mhz > 0.).then(|| low_pass(d.detail_mhz)),
            k_c: (d.colour_mhz > 0.).then(|| low_pass(d.colour_mhz)),
            k_noise,
            k_low,
            k_cnoise,
            norm_y: 1.,
            norm_c: 1.,
            tape,
        };
        // Bring both kinds of noise to a spread of exactly 1 before they are scaled.
        let mut r = Rng::new(1, 1);
        let mut s = (0., 0.);
        for _ in 0..200 {
            let (a, b) = (m.noise_line(&mut r), m.colour_noise_line(&mut r));
            s.0 += a.iter().map(|v| v * v).sum::<f32>() / 720. / 200.;
            s.1 += b.iter().map(|v| v * v).sum::<f32>() / 720. / 200.;
        }
        m.norm_y = 1. / s.0.sqrt();
        m.norm_c = 1. / s.1.sqrt();
        m
    }

    /// Tape brightness noise is weak in broad areas and strong in fine detail.
    fn noise_line(&self, r: &mut Rng) -> Vec<f32> {
        let w: Vec<f32> = (0..720).map(|_| r.bell()).collect();
        let (mut a, mut b) = (vec![0.; 720], vec![0.; 720]);
        filter(&w, &self.k_noise, &mut a);
        filter(&w, &self.k_low, &mut b);
        a.iter().zip(&b).map(|(a, b)| (a - 0.65 * b) * self.norm_y).collect()
    }
    /// Colour noise is the opposite: broad blotches drawn out along the lines.
    fn colour_noise_line(&self, r: &mut Rng) -> Vec<f32> {
        let w: Vec<f32> = (0..720).map(|_| r.bell()).collect();
        let mut a = vec![0.; 720];
        filter(&w, &self.k_cnoise, &mut a);
        a.iter_mut().for_each(|v| *v *= self.norm_c);
        a
    }

    /// Where a sample of the tape picture lies in the clean film.
    pub fn geometry(&self) -> (f32, f32, f32, f32) {
        let (a, h) = (self.tape.standard.active() as f32, self.tape.standard.lines() as f32);
        (FILM_W as f32 / a, (720. - a) / 2., FILM_H as f32 / h, 0.)
    }

    /// Whole clean picture at the tape's own size, for judging repairs before enlargement.
    pub fn clean(&self, f: &Film) -> [Vec<f32>; 3] {
        let h = self.tape.standard.lines();
        let down = Shrink::sinc(FILM_H, h);
        [&f.y, &f.u, &f.v].map(|p| {
            let mut out = vec![0.; 720 * h];
            for r in 0..h {
                self.line(p, &down, r, &mut out[r * 720..][..720]);
            }
            out
        })
    }

    fn line(&self, plane: &[f32], down: &Shrink, row: usize, out: &mut [f32]) {
        let mut tall = vec![0.; FILM_W];
        for (k, w) in down.weights[row].iter().enumerate() {
            let y = (down.first[row] + k as i32).clamp(0, FILM_H as i32 - 1) as usize;
            for (t, s) in tall.iter_mut().zip(&plane[y * FILM_W..][..FILM_W]) {
                *t += s * w;
            }
        }
        let (n, left) = (self.tape.standard.active(), (720 - self.tape.standard.active()) / 2);
        for x in 0..n {
            let a = self.across.first[x];
            out[left + x] = self.across.weights[x].iter().enumerate().map(|(k, w)| tall[(a + k as i32).clamp(0, FILM_W as i32 - 1) as usize] * w).sum();
        }
        // Without borders the picture simply carries on to the edge.
        if !self.tape.damage.borders {
            for x in 0..left {
                out[x] = out[left];
            }
            for x in left + n..720 {
                out[x] = out[left + n - 1];
            }
        }
    }

    /// One half-picture (or a whole one when there are no stripes). `p` counts them from the start.
    pub fn field(&self, film: &Film, p: usize) -> Field {
        let d = &self.tape.damage;
        let h = self.tape.standard.lines();
        let bottom = if d.stripes { (p % 2 == 1) == self.tape.format.top_first() } else { false };
        let (rows, step) = if d.stripes { (h / 2, 2) } else { (h, 1) };
        let mut r = Rng::new(self.tape.seed, p as u64 + 1);
        let mut out = Field { y: vec![0.; 720 * rows], u: vec![0.; 720 * rows], v: vec![0.; 720 * rows], truth: FieldTruth { shift: vec![0.; rows], streaks: vec![], rips: vec![] } };
        let (mut t, mut t2) = (vec![0.; 720], vec![0.; 720]);
        for n in 0..rows {
            let row = n * step + bottom as usize;
            for (src, dst) in [(&film.y, &mut out.y), (&film.u, &mut out.u), (&film.v, &mut out.v)] {
                self.line(src, &self.down, row, &mut dst[n * 720..][..720]);
            }
            let y = &mut out.y[n * 720..][..720];
            if d.camera_noise > 0. {
                for v in y.iter_mut() {
                    *v += r.bell() * d.camera_noise / 255. * (0.65 + 0.9 * (1. - *v).clamp(0., 1.).powi(3));
                }
            }
            if d.outline > 0. {
                filter(y, &self.k_low, &mut t);
                for (v, l) in y.iter_mut().zip(&t) {
                    *v += (*v - l) * d.outline;
                }
            }
            if let Some(k) = &self.k_y {
                filter(y, k, &mut t);
                y.copy_from_slice(&t);
            }
            for c in [&mut out.u, &mut out.v] {
                let c = &mut c[n * 720..][..720];
                if let Some(k) = &self.k_c {
                    filter(c, k, &mut t);
                    c.copy_from_slice(&t);
                }
                if d.colour_right != 0. {
                    t.copy_from_slice(c);
                    for (x, v) in c.iter_mut().enumerate() {
                        *v = cubic(&t, x as f32 - d.colour_right);
                    }
                }
            }
        }
        if d.colour_down > 0. {
            for c in [&mut out.u, &mut out.v] {
                let s = c.clone();
                for n in 0..rows {
                    // The recorder's comb filter also averages two lines.
                    let at = n as f32 - d.colour_down;
                    for x in 0..720 {
                        let g = |q: f32| {
                            let i = q.floor();
                            let f = q - i;
                            let l = |k: i32| s[(k.clamp(0, rows as i32 - 1) as usize) * 720 + x];
                            l(i as i32) * (1. - f) + l(i as i32 + 1) * f
                        };
                        c[n * 720 + x] = 0.5 * (g(at - 0.5) + g(at + 0.5));
                    }
                }
            }
        }
        // Noise from the tape itself
        let pulse = 1. + d.flicker * r.bell();
        for n in 0..rows {
            if d.noise > 0. {
                for (v, k) in out.y[n * 720..][..720].iter_mut().zip(self.noise_line(&mut r)) {
                    *v += k * d.noise / 255.;
                }
            }
            if d.line_noise > 0. {
                // Partly the same along the whole line, partly drifting along it
                let whole = r.bell() * 0.75;
                let mut knots = [0f32; 14];
                knots.iter_mut().for_each(|k| *k = r.bell() * 0.8);
                for (x, v) in out.y[n * 720..][..720].iter_mut().enumerate() {
                    let at = x as f32 / 60.;
                    let (i, f) = (at as usize, at.fract());
                    *v += (whole + knots[i] * (1. - f) + knots[i + 1] * f) * d.line_noise / 255.;
                }
            }
            if d.colour_noise > 0. {
                for c in [&mut out.u, &mut out.v] {
                    let s = r.bell() * 0.35;
                    for (v, k) in c[n * 720..][..720].iter_mut().zip(self.colour_noise_line(&mut r)) {
                        *v += (k * 0.94 + s) * d.colour_noise / 255.;
                    }
                }
            }
            if d.stain > 0. {
                let light = out.y[n * 720..][14..32].iter().sum::<f32>() / 18.;
                for (x, v) in out.u[n * 720..][..60].iter_mut().enumerate() {
                    let far = (x as f32 - 22.) / if x < 22 { 9. } else { 11. };
                    *v += d.stain / 255. * light.clamp(0., 0.85) * (-0.5 * far * far).exp();
                }
            }
            if d.flicker > 0. {
                out.y[n * 720..][..720].iter_mut().for_each(|v| *v *= pulse);
            }
        }
        if d.colour_noise > 0. {
            // Colour noise lines are never quite independent.
            for c in [&mut out.u, &mut out.v] {
                for n in (1..rows).rev() {
                    let (a, b) = c.split_at_mut(n * 720);
                    for (v, w) in b[..720].iter_mut().zip(&a[(n - 1) * 720..]) {
                        *v = 0.72 * *v + 0.28 * w;
                    }
                }
            }
        }
        // Streaks
        for _ in 0..if d.dropouts > 0. { r.count(d.dropouts) } else { 0 } {
            let n = (r.unit() * (rows - 14) as f32) as usize + 4;
            let len = (10. - 62. * r.unit().max(1e-4).ln()).min(320.);
            let x0 = r.range(12., 700.);
            let x1 = (x0 + len).min(708.);
            let (white, lines) = (r.unit() < 0.7, if r.unit() < 0.3 { 2 } else { 1 });
            for l in n..(n + lines).min(rows) {
                for x in x0 as usize..x1 as usize {
                    let e = ((x as f32 - x0 + 1.) / 2.5).min((x1 - x as f32) / 5.).clamp(0., 1.);
                    let to = if white { 0.98 + 0.05 * r.bell() } else { 0.03 + 0.03 * r.bell() };
                    let i = l * 720 + x;
                    out.y[i] += (to - out.y[i]) * e;
                    out.u[i] *= 1. - e;
                    out.v[i] *= 1. - e;
                }
                out.truth.streaks.push((l, x0 as usize, x1 as usize));
            }
        }
        // Single lines ripped sideways
        if d.ripped > 0. {
            for q in p.saturating_sub(5)..=p {
                let mut e = Rng::new(self.tape.seed, 900_000 + q as u64);
                for _ in 0..e.count(d.ripped) {
                    let (line, drift) = (e.range(12., rows as f32 - 16.), e.range(-1., 1.));
                    let life = e.range(1., 6.) as usize;
                    let (far, blend) = (e.range(4., 12.) * if e.unit() < 0.5 { -1. } else { 1. }, e.range(0.55, 1.));
                    if q + life <= p {
                        continue;
                    }
                    let n = (line + drift * (p - q) as f32) as usize;
                    out.truth.rips.push(n);
                    let far = far + r.bell();
                    for c in [&mut out.y, &mut out.u, &mut out.v] {
                        let c = &mut c[n * 720..][..720];
                        t2.copy_from_slice(c);
                        for (x, v) in c.iter_mut().enumerate() {
                            *v = blend * cubic(&t2, x as f32 - far) + (1. - blend) * cubic(&t2, x as f32 - far * 0.4);
                        }
                    }
                }
            }
        }
        // Lines out of place
        if d.wobble > 0. || d.jitter > 0. || d.hook > 0. || d.torn > 0 {
            let mut slow = Rng::new(self.tape.seed, 77);
            let (p1, p2) = (slow.range(90., 160.) / step as f32 * 2., slow.range(38., 60.) / step as f32 * 2.);
            let (a, b) = (r.range(0., std::f32::consts::TAU), r.range(0., std::f32::consts::TAU));
            let (s1, s2) = (r.range(0.5, 1.2), r.range(0.2, 0.6));
            let hook = d.hook * (0.7 + 0.5 * r.bell());
            let mut j = 0.;
            let tear = r.range(9., 26.) * if r.unit() < 0.5 { -1. } else { 1. };
            for n in 0..rows {
                let f = n as f32;
                j = 0.35 * j + r.bell() * d.jitter;
                let mut s = d.wobble * (s1 * (std::f32::consts::TAU * f / p1 + a).sin() + s2 * (std::f32::consts::TAU * f / p2 + b).sin()) + j + hook * (-f / 5.).exp();
                let left = rows - n;
                let torn = d.torn > 0 && left <= d.torn;
                if torn {
                    s += tear * (1. + 0.5 * (d.torn - left) as f32) + r.bell() * 2.;
                }
                out.truth.shift[n] = s;
                for (k, c) in [&mut out.y, &mut out.u, &mut out.v].into_iter().enumerate() {
                    let c = &mut c[n * 720..][..720];
                    t2.copy_from_slice(c);
                    for (x, v) in c.iter_mut().enumerate() {
                        *v = cubic(&t2, x as f32 - s);
                    }
                    if torn {
                        c.iter_mut().for_each(|v| *v += r.bell() * if k == 0 { 0.16 } else { 0.08 });
                    }
                }
            }
        }
        out
    }

    /// Joins the half-pictures of one frame and packs it the way the chosen kind of file stores it.
    pub fn pack(&self, a: &Field, b: Option<&Field>) -> Vec<u8> {
        let h = self.tape.standard.lines();
        let (w2, h2) = self.chroma();
        let mut out = vec![0u8; 720 * h + 2 * w2 * h2];
        let luma = |v: f32| (16. + 219. * v).round().clamp(1., 254.) as u8;
        let chroma = |v: f32| (128. + 224. * v).round().clamp(1., 254.) as u8;
        let fields: Vec<(&Field, usize)> = match b {
            None => vec![(a, 0)],
            Some(b) if self.tape.format.top_first() => vec![(a, 0), (b, 1)],
            Some(b) => vec![(a, 1), (b, 0)],
        };
        let step = fields.len();
        for (f, q) in fields {
            for n in 0..h / step {
                for x in 0..720 {
                    out[(n * step + q) * 720 + x] = luma(f.y[n * 720 + x]);
                }
            }
            let rows = h / step;
            for (pi, p) in [&f.u, &f.v].into_iter().enumerate() {
                let base = 720 * h + pi * w2 * h2;
                let sub = 720 / w2;
                let get = |n: usize, x: usize| -> f32 {
                    // The colour sample sits on the left brightness sample; average gently around it.
                    let l = &p[n.min(rows - 1) * 720..][..720];
                    let r = sub as i32 / 2;
                    let (mut s, mut t) = (0., 0.);
                    for k in -r..=r {
                        let w = (r + 1 - k.abs()) as f32;
                        s += w * l[(x as i32 * sub as i32 + k).clamp(0, 719) as usize];
                        t += w;
                    }
                    s / t
                };
                for m in 0..h2 / step {
                    for x in 0..w2 {
                        let v = if h2 == h {
                            get(m, x)
                        } else if step == 1 {
                            0.5 * (get(2 * m, x) + get(2 * m + 1, x))
                        } else if self.tape.format == Format::Dv {
                            // PAL DV stores one colour on one line and the other on the next.
                            get(2 * m + 1 - pi, x)
                        } else if q == 0 {
                            0.75 * get(2 * m, x) + 0.25 * get(2 * m + 1, x)
                        } else {
                            0.25 * get(2 * m, x) + 0.75 * get(2 * m + 1, x)
                        };
                        out[base + (m * step + q) * w2 + x] = chroma(v);
                    }
                }
            }
        }
        out
    }

    pub fn chroma(&self) -> (usize, usize) {
        let h = self.tape.standard.lines();
        match (self.tape.format, self.tape.standard) {
            (Format::Lossless, _) => (360, h),
            (Format::Dv, Standard::Ntsc) => (180, h),
            _ => (360, h / 2),
        }
    }
    pub fn pix(&self) -> &'static str {
        match (self.tape.format, self.tape.standard) {
            (Format::Lossless, _) => "yuv422p",
            (Format::Dv, Standard::Ntsc) => "yuv411p",
            _ => "yuv420p",
        }
    }
}
