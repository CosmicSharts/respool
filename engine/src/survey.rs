//! The first look at a tape: what it is, where each scene starts, what is wrong with it and how the camera moved.
//! Everything found here goes into a small recipe that the repair then follows, so the repair never has to guess.

use crate::media::{Info, ReadFrom, Reader, Res, Tools};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

/// Runs `f(i)` for `0..n` on several threads and returns the results in order.
pub fn spread<T: Send>(n: usize, threads: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<Option<T>> = (0..n).map(|_| None).collect();
    let found: Vec<Vec<(usize, T)>> = std::thread::scope(|s| {
        let team: Vec<_> = (0..threads.min(n).max(1))
            .map(|_| {
                s.spawn(|| {
                    let mut mine = vec![];
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= n {
                            return mine;
                        }
                        mine.push((i, f(i)));
                    }
                })
            })
            .collect();
        team.into_iter().map(|t| t.join().unwrap()).collect()
    });
    for (i, v) in found.into_iter().flatten() {
        out[i] = Some(v);
    }
    out.into_iter().map(|v| v.unwrap()).collect()
}

/// What to do with the colours of one scene.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// Brightness that becomes black, and brightness that becomes white.
    pub black: f32,
    pub white: f32,
    /// Below 1 lifts the middle tones.
    pub gamma: f32,
    pub saturation: f32,
    /// Colour taken away from a neutral grey, for each unit of brightness.
    pub cast_u: f32,
    pub cast_v: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self { black: 0., white: 1., gamma: 1., saturation: 1., cast_u: 0., cast_v: 0. }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    /// First frame of the file and how many frames.
    pub first: u64,
    pub count: u64,
    pub look: Look,
    /// Nothing but black, blue or empty tape.
    pub blank: bool,
    /// When it was filmed, if the tape says so: 1992-06-14 15:32.
    pub filmed: Option<String>,
}

/// Which part of each picture is worth keeping, in samples of the file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Survey {
    pub frames: u64,
    pub striped: bool,
    pub top_first: bool,
    /// How clear the answer about the stripes was, 0 to 1.
    pub sure: f32,
    pub crop: Crop,
    /// Torn lines at the bottom of each half-picture.
    pub torn: u32,
    /// Width of one sample against its height.
    pub shape: f32,
    pub noise: f32,
    pub colour_noise: f32,
    /// How much lighter or darker lines are than the ones around them, along a good stretch: the streaky part of tape noise.
    #[serde(default)]
    pub uneven: f32,
    pub colour_right: f32,
    pub colour_down: f32,
    /// Colour that leaked in along the left edge: see stain.rs. Empty where there is none.
    #[serde(default)]
    pub stain: Vec<[f32; 2]>,
    /// How wide the edge between two colours is, in samples of brightness: about 3 on digital film, 12 on old tape.
    #[serde(default)]
    pub smear: f32,
    /// How much of the finest detail is there at all, 0 to 1: tape 0.3, camcorder 0.8.
    pub detail: f32,
    pub scenes: Vec<Scene>,
    /// Camera movement from each frame to the next: right, down, growth, turn (in samples and per sample).
    pub path: Vec<[f32; 4]>,
    /// Where a date or other letters are written into the picture: first frame and count.
    #[serde(default)]
    pub letters: Vec<(u64, u64)>,
    /// Single pictures (halves count) lit by somebody's flash, or gone black, and those whose colours alone went astray.
    #[serde(default)]
    pub flashes: Vec<u64>,
    #[serde(default)]
    pub tinted: Vec<u64>,
    /// What is wrong with each sound track.
    #[serde(default)]
    pub heard: Vec<crate::sound::Heard>,
    /// Pictures that could not be read at all; the one before stands still for them.
    #[serde(default)]
    pub lost: u64,
}

impl Survey {
    /// Whether this was on analog tape once, whatever kind of file it is now: its colours are smeared. Lines that
    /// shiver, white streaks and faded colours only come from there.
    pub fn tape(&self) -> bool {
        self.smear >= 6.
    }
    /// Whether the file says there is more on it than could be read. Streams only guess how long they are.
    pub fn short(&self, i: &Info) -> bool {
        let second = i.rate.0 as u64 / i.rate.1.max(1) as u64;
        !crate::media::stream(i) && self.frames + (i.frames / 50).max(2 * second) < i.frames
    }
    /// The number of a scene among those with something on them; none for empty tape.
    pub fn number(&self, k: usize) -> Option<usize> {
        self.scenes.get(k).filter(|c| !c.blank).map(|_| self.scenes[..=k].iter().filter(|c| !c.blank).count())
    }
    pub fn full_scenes(&self) -> usize {
        self.scenes.iter().filter(|c| !c.blank).count()
    }
    /// The part of the tape with something on it, as first frame and count. Long empty stretches at the start and the
    /// end are left out, except for their last (or first) second. `hz` is frames a second.
    pub fn filled(&self, hz: f64) -> (u64, u64) {
        let long = (10. * hz) as u64;
        let keep = hz as u64;
        let empty = |it: &mut dyn Iterator<Item = &Scene>| -> u64 { it.take_while(|c| c.blank).map(|c| c.count).sum() };
        let (a, z) = (empty(&mut self.scenes.iter()), empty(&mut self.scenes.iter().rev()));
        if a >= self.frames {
            return (0, self.frames);
        }
        let a = if a > long { a - keep } else { 0 };
        let z = if z > long { z - keep } else { 0 };
        (a, self.frames - a - z)
    }
}

/// Little pictures along the film, for finding one's way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strip {
    pub w: u32,
    pub h: u32,
    /// Frames from one little picture to the next.
    pub every: u32,
    /// Red, green, blue for each sample, one picture after the other.
    pub rgb: Vec<u8>,
}

impl Strip {
    pub fn count(&self) -> usize {
        if self.w == 0 { 0 } else { self.rgb.len() / (self.w * self.h * 3) as usize }
    }
    pub fn picture(&self, k: usize) -> Option<&[u8]> {
        let n = (self.w * self.h * 3) as usize;
        self.rgb.get(k * n..(k + 1) * n)
    }
}

/// One small half-picture, brightness only.
struct Small {
    w: usize,
    h: usize,
    p: Vec<f32>,
}

/// What a single frame tells.
struct Glance {
    small: [Small; 2],
    tones: [u32; 64],
    /// Sums for finding a colour cast: weight, brightness, two colours, and colour strength.
    cast: [f64; 6],
    /// How much the brightness varies over the picture, in steps, and how much of that is still there in large patches.
    varied: f32,
    patches: f32,
    /// Mean brightness and colours of each half of the frame, in steps of the file.
    halves: [[f32; 3]; 2],
    /// Nothing but plain black or blue, or snow: the two halves of the frame show nothing they have in common.
    empty: bool,
    little: Option<Vec<u8>>,
}

/// What two frames in a row tell.
#[derive(Clone, Default)]
struct Pair {
    motion: [f32; 4],
    /// The camera stood still.
    still: bool,
    left_over: f32,
    /// Stripe energy: same frame, bottom with next top, top with next bottom.
    comb: [f64; 3],
    /// The first of the two is empty tape.
    empty: bool,
}

pub(crate) struct Plane<'a> {
    b: &'a [u8],
    pub w: usize,
    pub h: usize,
    wide: bool,
}

impl Plane<'_> {
    #[inline]
    pub fn at(&self, x: usize, y: usize) -> f32 {
        let i = y * self.w + x;
        if self.wide { (self.b[2 * i] as u32 | (self.b[2 * i + 1] as u32) << 8) as f32 * 0.25 } else { self.b[i] as f32 }
    }
    fn line(&self, y: usize, out: &mut [f32]) {
        let i = y * self.w;
        if self.wide {
            for (o, b) in out.iter_mut().zip(self.b[2 * i..2 * (i + self.w)].chunks_exact(2)) {
                *o = u16::from_le_bytes([b[0], b[1]]) as f32 * 0.25;
            }
        } else {
            for (o, b) in out.iter_mut().zip(&self.b[i..i + self.w]) {
                *o = *b as f32;
            }
        }
    }
}

pub(crate) struct Frame<'a> {
    pub y: Plane<'a>,
    pub u: Plane<'a>,
    pub v: Plane<'a>,
}

impl<'a> Frame<'a> {
    fn new(i: &Info, b: &'a [u8]) -> Self {
        let (w, h) = (i.w as usize, i.h as usize);
        let (cw, ch) = i.pix.colour_size(i.w, i.h);
        let (cw, ch) = (cw as usize, ch as usize);
        let wide = i.pix.bits > 8;
        let k = if wide { 2 } else { 1 };
        let (a, c) = (w * h * k, cw * ch * k);
        Self { y: Plane { b: &b[..a], w, h, wide }, u: Plane { b: &b[a..a + c], w: cw, h: ch, wide }, v: Plane { b: &b[a + c..a + 2 * c], w: cw, h: ch, wide } }
    }
}

fn shrink(y: &Plane, parity: usize, step: usize, f: usize) -> Small {
    let lines = y.h / step;
    let per = (f / step).max(1);
    let (w, h) = (y.w / f, lines / per);
    let mut p = vec![0.; w * h];
    let mut l = vec![0.; y.w];
    for r in 0..h {
        let out = &mut p[r * w..][..w];
        for k in 0..per {
            y.line((r * per + k) * step + parity, &mut l);
            for (o, c) in out.iter_mut().zip(l.chunks_exact(f)) {
                *o += c.iter().sum::<f32>();
            }
        }
        let s = 1. / (f * per) as f32;
        out.iter_mut().for_each(|v| *v *= s);
    }
    Small { w, h, p }
}

/// A little colour picture, from the top half of the lines so that no stripes show.
fn little(fr: &Frame, w: usize, h: usize, black: f32, white: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h * 3);
    let (sx, sy) = (fr.y.w / fr.u.w, fr.y.h / fr.u.h);
    let k = 255. / (white - black);
    for y in 0..h {
        for x in 0..w {
            let (x0, x1) = (x * fr.y.w / w, ((x + 1) * fr.y.w / w).max(x * fr.y.w / w + 1));
            let (y0, y1) = (y * fr.y.h / h, (y + 1) * fr.y.h / h);
            let (mut l, mut n) = (0., 0.);
            for r in (y0 & !1..y1).step_by(2) {
                for c in (x0..x1).step_by(2) {
                    l += fr.y.at(c, r);
                    n += 1.;
                }
            }
            let (cx, cy) = ((x0 + x1) / 2 / sx, ((y0 + y1) / 2 / sy) & !1);
            let l = (l / n - black) * k;
            let u = (fr.u.at(cx.min(fr.u.w - 1), cy.min(fr.u.h - 1)) - 128.) * 1.138;
            let v = (fr.v.at(cx.min(fr.u.w - 1), cy.min(fr.u.h - 1)) - 128.) * 1.138;
            for c in [l + 1.402 * v, l - 0.344 * u - 0.714 * v, l + 1.772 * u] {
                out.push(c.clamp(0., 255.) as u8);
            }
        }
    }
    out
}

fn glance(fr: &Frame, f: usize, black: f32, white: f32, tiny: Option<(usize, usize)>) -> Glance {
    let small = [shrink(&fr.y, 0, 2, f), shrink(&fr.y, 1, 2, f)];
    let mut tones = [0u32; 64];
    let k = 1. / (white - black);
    let s = &small[0];
    let (mx, my) = (s.w / 12, s.h / 12);
    for r in my..s.h - my {
        for v in &s.p[r * s.w + mx..(r + 1) * s.w - mx] {
            tones[(((v - black) * k).clamp(0., 0.999) * 64.) as usize] += 1;
        }
    }
    let (varied, patches, common) = in_common(&small[0], &small[1], mx, my);
    // The noise of an empty tape is new in every half-picture. Whatever was filmed is in both.
    let empty = common < 0.012 * (white - black) || common * common < 0.15 * varied * varied;
    // Colour: every fourth sample
    let mut cast = [0f64; 6];
    let mut halves = [[0f32; 3]; 2];
    for (k, h) in halves.iter_mut().enumerate() {
        let s = &small[k];
        let mut n = 0.;
        for r in my..s.h - my {
            h[0] += s.p[r * s.w + mx..(r + 1) * s.w - mx].iter().sum::<f32>();
            n += (s.w - 2 * mx) as f32;
        }
        h[0] /= n;
        n = 0.;
        for y in (fr.u.h / 10 / 2 * 2 + k..fr.u.h * 9 / 10).step_by(6) {
            for x in (fr.u.w / 12..fr.u.w * 11 / 12).step_by(4) {
                h[1] += fr.u.at(x, y);
                h[2] += fr.v.at(x, y);
                n += 1.;
            }
        }
        h[1] /= n;
        h[2] /= n;
    }
    let (sx, sy) = (fr.y.w / fr.u.w, fr.y.h / fr.u.h);
    let c = 1. / 224f32;
    for y in (fr.u.h / 10..fr.u.h * 9 / 10).step_by(6) {
        for x in (fr.u.w / 12..fr.u.w * 11 / 12).step_by(4) {
            let l = ((fr.y.at(x * sx, y * sy) - black) * k).clamp(0., 1.);
            let (u, v) = ((fr.u.at(x, y) - 128.) * c, (fr.v.at(x, y) - 128.) * c);
            let strong = (u * u + v * v).sqrt();
            // Greys and whites tell most about the light; strong colours tell nothing.
            let w = l * (1. - l).max(0.05) * (-(strong / 0.07).powi(2)).exp();
            cast[0] += (w * l * l) as f64;
            cast[1] += (w * l * u) as f64;
            cast[2] += (w * l * v) as f64;
            cast[3] += strong as f64;
            cast[4] += 1.;
            // Clear greens, less clear pinks: noise makes as many of the one as of the other.
            if strong > 0.05 && (u + v).abs() > 0.75 * strong {
                cast[5] -= (u + v).signum() as f64;
            }
        }
    }
    Glance { small, tones, cast, varied, patches, halves, empty, little: tiny.map(|(w, h)| little(fr, w, h, black, white)) }
}

/// How much the brightness varies in two half-pictures of one frame, how much of it is left in large patches, and how
/// much of it they have in common; all in steps.
fn in_common(a: &Small, b: &Small, mx: usize, my: usize) -> (f32, f32, f32) {
    let (w, h) = (a.w - 2 * mx, a.h.min(b.h) - 2 * my);
    let n = (w * h) as f64;
    let (mut s, mut sq, mut both) = ([0f64; 2], [0f64; 2], 0f64);
    const ACROSS: usize = 12;
    const DOWN: usize = 8;
    let mut tile = [[0f64; 2]; ACROSS * DOWN];
    for y in 0..h {
        let (p, q) = (&a.p[(y + my) * a.w + mx..][..w], &b.p[(y + my) * b.w + mx..][..w]);
        for (x, (p, q)) in p.iter().zip(q).enumerate() {
            let (p, q) = (*p as f64, *q as f64);
            s[0] += p;
            s[1] += q;
            sq[0] += p * p;
            sq[1] += q * q;
            both += p * q;
            let t = &mut tile[y * DOWN / h * ACROSS + x * ACROSS / w];
            t[0] += p;
            t[1] += 1.;
        }
    }
    let m = [s[0] / n, s[1] / n];
    let varied = (0.5 * ((sq[0] + sq[1]) / n - m[0] * m[0] - m[1] * m[1])).max(0.).sqrt();
    let common = (both / n - m[0] * m[1]).max(0.).sqrt();
    let patches = (tile.iter().map(|t| (t[0] / t[1].max(1.) - m[0]).powi(2)).sum::<f64>() / tile.len() as f64).sqrt();
    (varied as f32, patches as f32, common as f32)
}

/// Watches for letters that were written into the picture, such as the date a camcorder shows: thin strokes that stay
/// put while everything else moves.
#[derive(Default)]
struct Letters {
    /// How often each spot was a light stroke (above nought) or a dark one, with older looks counting less.
    hold: Vec<f32>,
    looks: f32,
    /// How far the picture has moved since the last look, and the frame of the first one.
    moved: [f32; 2],
    since: u64,
    /// How much usually differs from one picture to the next when movement is taken out.
    usual: f32,
    /// First frame, how many, and the frame at which they were seen to be gone.
    found: Vec<(u64, u64, u64)>,
}

impl Letters {
    fn see(&mut self, s: &Small, frame: u64, motion: &[f32; 4], left_over: f32, empty: bool) {
        // Another scene, perhaps; it does no harm if not.
        let new = left_over > 7. && left_over > 2.6 * self.usual + 3.;
        if empty || new {
            *self = Self { found: std::mem::take(&mut self.found), ..Self::default() };
        }
        if empty {
            return;
        }
        self.usual += 0.2 * (left_over.min(20.) - self.usual) * (!new) as u8 as f32;
        self.moved = [self.moved[0] + motion[0], self.moved[1] + motion[1]];
        if self.looks > 0. && self.moved[0].hypot(self.moved[1]) < 1.25 {
            return;
        }
        self.moved = [0.; 2];
        if self.looks == 0. {
            self.since = frame;
            self.hold = vec![0.; s.p.len()];
        }
        const FADE: f32 = 0.93;
        self.looks = self.looks * FADE + 1.;
        let (mx, my) = (s.w / 14, s.h / 14);
        let mut rows = vec![0; s.h];
        let (mut all, mut here) = (0, 0);
        for y in my..s.h - my {
            let l = &s.p[y * s.w..(y + 1) * s.w];
            for x in mx..s.w - mx {
                let d = l[x] - 0.5 * (l[x - 1] + l[x + 1]);
                let d = if d.abs() > 5. { d.signum() } else { 0. };
                let h = &mut self.hold[y * s.w + x];
                *h = *h * FADE + d;
                if h.abs() > 0.8 * self.looks {
                    rows[y] += 1;
                    all += 1;
                    here += (d * *h > 0.) as usize;
                }
            }
        }
        // One line of letters is a few rows high.
        let most = rows.windows(8).map(|r| r.iter().sum::<usize>()).max().unwrap_or(0);
        if here * 2 < all {
            // They are gone.
            self.looks = 0.;
            if let Some(f) = self.found.last_mut() {
                f.2 = f.2.min(frame);
            }
        } else if self.looks > 4.5 && most >= if self.looks > 6. { 40 } else { 80 } && most * 5 > all * 2 {
            // Many spots that stay put, and a good part of them in one row; scenery is spread over the picture.
            match self.found.last_mut() {
                Some(f) if f.0 + f.1 >= self.since => f.1 = frame + 1 - f.0,
                _ => self.found.push((self.since, frame + 1 - self.since, u64::MAX)),
            }
        } else if self.looks > 7. && most < 20 {
            // Nothing so far. They may still come, so the next few looks count afresh.
            self.looks = 0.;
        }
    }

    /// Where letters are shown. They were only looked for when the picture moved, so this fills up to where a scene
    /// begins and ends, unless they were seen to go before that.
    fn places(&self, scenes: &[Scene]) -> Vec<(u64, u64)> {
        let mut v = vec![];
        for &(a, n, gone) in &self.found {
            let (mut a, mut z) = (a, a + n);
            for s in scenes {
                let end = s.first + s.count;
                if s.first <= a && a < end && a - s.first < 150 {
                    a = s.first;
                }
                if s.first < z && z <= end && gone >= end {
                    z = end;
                }
            }
            v.push((a, z - a));
        }
        v
    }
}

/// Pictures that stand out from those before them and from those after them alike: in light, or else in colour only.
fn odd_ones(v: &[[f32; 3]]) -> (Vec<u64>, Vec<u64>) {
    let (mut light, mut colour) = (vec![], vec![]);
    let usual = |r: std::ops::Range<usize>, c: usize| middle(&v[r].iter().map(|x| x[c]).collect::<Vec<_>>(), 0.5).unwrap_or(0.);
    for k in 2..v.len().saturating_sub(2) {
        let off = |c: usize| {
            let (a, b) = (v[k][c] - usual(k.saturating_sub(4)..k, c), v[k][c] - usual(k + 1..(k + 5).min(v.len()), c));
            if a * b <= 0. { 0. } else { a.signum() * a.abs().min(b.abs()) }
        };
        if off(0).abs() > 14. {
            light.push(k as u64);
        } else if off(1).hypot(off(2)) > 5. {
            colour.push(k as u64);
        }
    }
    (light, colour)
}

/// Snow that a cheap capture stick has smoothed: no large shapes, and nothing stays from one frame to the next.
fn snowy(a: &Glance, left_over: f32) -> bool {
    a.patches < 0.35 * a.varied && left_over > 0.55 * a.varied && a.varied > 6.
}

fn half(s: &Small, f: usize) -> Small {
    let (w, h) = (s.w / f, s.h / f);
    let mut p = vec![0.; w * h];
    for y in 0..h * f {
        for x in 0..w * f {
            p[(y / f) * w + x / f] += s.p[y * s.w + x];
        }
    }
    let k = 1. / (f * f) as f32;
    p.iter_mut().for_each(|v| *v *= k);
    Small { w, h, p }
}

/// How the camera moved between two small pictures: shift, growth and turn, found from the majority of the picture.
fn camera(a: &Small, b: &Small) -> ([f32; 4], f32, bool) {
    let (ca, cb) = (half(a, 4), half(b, 4));
    let reach = 6i32;
    let (mut best, mut at) = (f32::MAX, (0i32, 0i32));
    let mean = |s: &Small| s.p.iter().sum::<f32>() / s.p.len() as f32;
    let lift = mean(&cb) - mean(&ca);
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let (mut sum, mut n) = (0., 0.);
            for y in (dy.max(0) - dy).max(0)..(ca.h as i32).min(cb.h as i32 - dy) {
                let y2 = y + dy;
                if y2 < 0 || y2 >= cb.h as i32 {
                    continue;
                }
                let x0 = (-dx).max(0);
                let x1 = (ca.w as i32).min(cb.w as i32 - dx);
                let l = &ca.p[(y as usize * ca.w + x0 as usize)..][..(x1 - x0) as usize];
                let r = &cb.p[(y2 as usize * cb.w + (x0 + dx) as usize)..][..(x1 - x0) as usize];
                sum += l.iter().zip(r).map(|(a, b)| (a + lift - b).abs()).sum::<f32>();
                n += (x1 - x0) as f32;
            }
            let v = sum / n + 0.02 * (dx.abs() + dy.abs()) as f32;
            if v < best {
                best = v;
                at = (dx, dy);
            }
        }
    }
    let first = (at.0 as f32 * 4., at.1 as f32 * 4.);
    // Slide blocks to their exact places
    let (bw, bh) = (16usize, 12usize);
    let (nx, ny) = ((a.w - 8) / bw, (a.h - 8) / bh);
    let mut found: Vec<[f32; 6]> = Vec::with_capacity(nx * ny);
    let get = |s: &Small, x: f32, y: f32| -> f32 {
        let (x, y) = (x.clamp(0., s.w as f32 - 1.001), y.clamp(0., s.h as f32 - 1.001));
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f32, y - j as f32);
        let k = j * s.w + i;
        (s.p[k] * (1. - fx) + s.p[k + 1] * fx) * (1. - fy) + (s.p[k + s.w] * (1. - fx) + s.p[k + s.w + 1] * fx) * fy
    };
    for j in 0..ny {
        for i in 0..nx {
            let (x0, y0) = (4 + i * bw, 4 + j * bh);
            let (mut hxx, mut hxy, mut hyy, mut sx, mut sy) = (0., 0., 0., 0., 0.);
            for y in y0..y0 + bh {
                for x in x0..x0 + bw {
                    let k = y * a.w + x;
                    let (gx, gy) = (0.5 * (a.p[k + 1] - a.p[k - 1]), 0.5 * (a.p[k + a.w] - a.p[k - a.w]));
                    hxx += gx * gx;
                    hxy += gx * gy;
                    hyy += gy * gy;
                    sx += gx;
                    sy += gy;
                }
            }
            let n = (bw * bh) as f32;
            hxx -= sx * sx / n;
            hxy -= sx * sy / n;
            hyy -= sy * sy / n;
            let weak = 0.5 * (hxx + hyy) - (0.25 * (hxx - hyy) * (hxx - hyy) + hxy * hxy).sqrt();
            if weak < n * 0.15 {
                continue;
            }
            let soft = n * 0.05;
            let det = (hxx + soft) * (hyy + soft) - hxy * hxy;
            let mut v = first;
            let mut err = 0.;
            for _ in 0..4 {
                let (mut bx, mut by, mut m, mut e2) = (0., 0., 0., 0.);
                for y in y0..y0 + bh {
                    for x in x0..x0 + bw {
                        let k = y * a.w + x;
                        let e = get(b, x as f32 + v.0, y as f32 + v.1) - a.p[k];
                        let (gx, gy) = (0.5 * (a.p[k + 1] - a.p[k - 1]), 0.5 * (a.p[k + a.w] - a.p[k - a.w]));
                        bx += gx * e;
                        by += gy * e;
                        m += e;
                        e2 += e * e;
                    }
                }
                err = (e2 / n - (m / n) * (m / n)).max(0.);
                bx -= sx * m / n;
                by -= sy * m / n;
                v.0 -= (((hyy + soft) * bx - hxy * by) / det).clamp(-2., 2.);
                v.1 -= (((hxx + soft) * by - hxy * bx) / det).clamp(-2., 2.);
            }
            if (v.0 - first.0).abs() > 8. || (v.1 - first.1).abs() > 8. {
                continue;
            }
            let cx = x0 as f32 + bw as f32 / 2. - a.w as f32 / 2.;
            let cy = y0 as f32 + bh as f32 / 2. - a.h as f32 / 2.;
            found.push([cx, cy, v.0, v.1, weak.sqrt().min(60.) / (1. + err / 40.), err]);
        }
    }
    if found.len() < 4 {
        return ([first.0, first.1, 0., 0.], best, false);
    }
    // The movement most blocks agree on
    let mid = |k: usize| -> f32 {
        let mut v: Vec<(f32, f32)> = found.iter().map(|f| (f[k], f[4])).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let t: f32 = v.iter().map(|x| x.1).sum::<f32>() / 2.;
        let mut s = 0.;
        for (x, w) in &v {
            s += w;
            if s >= t {
                return *x;
            }
        }
        0.
    };
    let mut m = [mid(2), mid(3), 0f32, 0f32];
    for turn in 0..6 {
        let scale: f32 = [4., 2.5, 1.5, 1., 0.7, 0.7][turn];
        // Unknowns: tx ty a b;  dx = tx + a x - b y,  dy = ty + b x + a y
        let (mut w, mut wx, mut wy, mut wr, mut dx, mut dy, mut da, mut db) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
        for f in &found {
            let (x, y) = (f[0], f[1]);
            let (ex, ey) = (f[2] - (m[0] + m[2] * x - m[3] * y), f[3] - (m[1] + m[3] * x + m[2] * y));
            let k = f[4] * (-(ex * ex + ey * ey) / (scale * scale)).exp();
            w += k;
            wx += k * x;
            wy += k * y;
            wr += k * (x * x + y * y);
            dx += k * f[2];
            dy += k * f[3];
            da += k * (x * f[2] + y * f[3]);
            db += k * (x * f[3] - y * f[2]);
        }
        if w < 1e-3 {
            break;
        }
        let (mx, my, ux, uy) = (wx / w, wy / w, dx / w, dy / w);
        let r = wr - w * (mx * mx + my * my) + w * 400.;
        let a = (da - w * (mx * ux + my * uy)) / r;
        let b = (db - w * (mx * uy - my * ux)) / r;
        m = [ux - a * mx + b * my, uy - b * mx - a * my, a, b];
    }
    // A camera on a stand: much of the picture did not move at all, more than went along with anything else. What did
    // move are waves, leaves or people, and the picture must not follow them.
    let share = |r: f32, m: [f32; 4]| {
        let (mut a, mut b) = (0., 0.);
        for f in &found {
            a += f[4];
            if (f[2] - (m[0] + m[2] * f[0] - m[3] * f[1])).hypot(f[3] - (m[1] + m[3] * f[0] + m[2] * f[1])) < r {
                b += f[4];
            }
        }
        b / a
    };
    let still = [(0.02, 0.25), (0.04, 0.35)].iter().any(|(r, least)| share(*r, [0.; 4]) >= share(*r, m).max(*least));
    if still {
        m = [0.; 4];
    }
    // What the camera does not explain
    let (mut sum, mut n) = (0., 0.);
    for y in (3..a.h - 3).step_by(3) {
        for x in (3..a.w - 3).step_by(3) {
            let (cx, cy) = (x as f32 - a.w as f32 / 2., y as f32 - a.h as f32 / 2.);
            let (tx, ty) = (x as f32 + m[0] + m[2] * cx - m[3] * cy, y as f32 + m[1] + m[3] * cx + m[2] * cy);
            if tx > 0. && ty > 0. && tx < b.w as f32 - 1. && ty < b.h as f32 - 1. {
                sum += (get(b, tx, ty) - a.p[y * a.w + x] - lift).abs();
                n += 1.;
            }
        }
    }
    (m, if n > 50. { sum / n } else { best }, still)
}

/// How much a picture woven from the top lines of one frame and the bottom lines of another is torn into stripes.
fn comb(top: &Plane, bottom: &Plane, slack: f32) -> f64 {
    let mut s = 0f64;
    let w = top.w;
    let (mut a, mut b, mut c) = (vec![0.; w], vec![0.; w], vec![0.; w]);
    let mut y = top.h / 10 / 2 * 2;
    while y + 3 < top.h * 9 / 10 {
        top.line(y, &mut a);
        bottom.line(y + 1, &mut b);
        top.line(y + 2, &mut c);
        let e = w / 12;
        s += a[e..w - e]
            .iter()
            .zip(&b[e..w - e])
            .zip(&c[e..w - e])
            .map(|((a, b), c)| {
                // Only what sticks out beyond both lines around it
                let up = (b - a.max(*c)).max(a.min(*c) - b);
                (up - slack).max(0.)
            })
            .sum::<f32>() as f64;
        y += 10;
    }
    s
}

/// Noise, borders, torn lines and colour placement, from a frame that is looked at closely.
#[derive(Default)]
struct Close {
    noise: Vec<f32>,
    colour_noise: Vec<f32>,
    uneven: Vec<f32>,
    smear: Vec<f32>,
    /// How far to the right of its edge in brightness each edge in colour lies
    slip: Vec<f32>,
    left: Vec<f32>,
    right: Vec<f32>,
    top: Vec<f32>,
    bottom: Vec<f32>,
    torn: Vec<f32>,
    /// How unlike the line above it each of the last lines is, the last one first; 1 is usual.
    unlike: Vec<[f32; 14]>,
    detail: Vec<f32>,
    /// Misfit of colour against brightness for each tried shift.
    fit: Vec<f64>,
    fit_down: Vec<f64>,
}

const SHIFTS: i32 = 10;

fn low_part(v: &mut [f32], q: f32) -> f32 {
    if v.is_empty() {
        return 0.;
    }
    let k = ((v.len() - 1) as f32 * q) as usize;
    *v.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1
}

/// Noise from the quietest of many small tiles. Tape noise is different on every line; glittering water or leaves are
/// not, and what neighbouring lines have in common is taken off again.
fn quiet_part(tiles: &mut [(f32, f32)], q: f32) -> f32 {
    if tiles.is_empty() {
        return 0.;
    }
    tiles.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let k = ((tiles.len() - 1) as f32 * q) as usize;
    let (own, shared) = tiles[..(k + 1).max(12).min(tiles.len())].iter().fold((1e-6, 0.), |s, t| (s.0 + t.0 * t.0, s.1 + t.1));
    tiles[k].0 * (1. - 1.35 * (shared / own - 0.03).max(0.)).max(0.).sqrt()
}

/// Unevenness left in small tiles once a tilted plane is taken off, and how much of it the line below shares.
fn quiet_tiles(p: &Plane, step: usize, tw: usize, th: usize, lo: f32, hi: f32) -> Vec<(f32, f32)> {
    let lines = p.h / step;
    let mut out = vec![];
    let mut l = vec![0.; p.w];
    let mut all = vec![0.; p.w * th];
    let mut y = lines / 8;
    while y + th < lines * 7 / 8 {
        let n = p.w / tw;
        let mut m = vec![[0f32; 4]; n];
        for r in 0..th {
            p.line((y + r) * step, &mut l);
            let ry = r as f32 - (th as f32 - 1.) / 2.;
            for (i, t) in m.iter_mut().enumerate().take(n - 1).skip(1) {
                for (k, v) in l[i * tw..(i + 1) * tw].iter().enumerate() {
                    let rx = k as f32 - (tw as f32 - 1.) / 2.;
                    t[0] += v;
                    t[1] += v * v;
                    t[2] += v * rx;
                    t[3] += v * ry;
                }
            }
            all[r * p.w..][..p.w].copy_from_slice(&l);
        }
        let c = (tw * th) as f32;
        let vx = c * (tw * tw - 1) as f32 / 12.;
        let vy = c * (th * th - 1) as f32 / 12.;
        for (i, t) in m.iter().enumerate().take(n - 1).skip(1) {
            let mean = t[0] / c;
            if mean > lo && mean < hi {
                let (ax, ay) = (t[2] / vx, t[3] / vy);
                let left = |r: usize, k: usize| all[r * p.w + i * tw + k] - mean - ax * (k as f32 - (tw as f32 - 1.) / 2.) - ay * (r as f32 - (th as f32 - 1.) / 2.);
                let shared: f32 = (0..th - 1).map(|r| (0..tw).map(|k| left(r, k) * left(r + 1, k)).sum::<f32>()).sum();
                out.push((((t[1] - c * mean * mean - t[2] * ax - t[3] * ay) / (c - 3.)).max(0.).sqrt(), shared / ((th - 1) * tw) as f32));
            }
        }
        y += th * 2;
    }
    out
}

/// How far lines differ in brightness from the two around them over 48 samples, in the calmest places of a picture.
fn unevenness(p: &Plane, step: usize, dark: f32, bright: f32) -> Option<f32> {
    const WIDE: usize = 48;
    let (n, lines) = (p.w / WIDE, p.h / step);
    let mut l = vec![0.; p.w];
    let mut tiles = vec![];
    let mut y = lines / 8;
    while y + 10 < lines * 7 / 8 {
        let rows: Vec<Vec<f32>> = (0..10)
            .map(|r| {
                p.line((y + r) * step, &mut l);
                (0..n).map(|i| l[i * WIDE..(i + 1) * WIDE].iter().sum::<f32>() / WIDE as f32).collect()
            })
            .collect();
        for i in 1..n - 1 {
            let mean = rows.iter().map(|r| r[i]).sum::<f32>() / 10.;
            if mean > dark && mean < bright {
                let e: f32 = (1..9).map(|r| (rows[r][i] - 0.5 * (rows[r - 1][i] + rows[r + 1][i])).powi(2)).sum();
                tiles.push((e / 8. / 1.5).sqrt());
            }
        }
        y += 12;
    }
    (tiles.len() > 20).then(|| low_part(&mut tiles, 0.2) * 1.15)
}

fn closely(fr: &Frame, next: Option<&Frame>, striped: bool, black: f32) -> Close {
    let step = if striped { 2 } else { 1 };
    let mut c = Close::default();
    let white = if black > 0. { 235. } else { 255. };
    let mut t = quiet_tiles(&fr.y, step, 16, 8, black + 14., white - 16.);
    if t.len() > 30 {
        c.noise.push(quiet_part(&mut t, 0.12) * 1.08);
    }
    // The same spot on the next frame: where nothing moves, the difference is noise and nothing else.
    if let Some(nx) = next {
        let (mut a, mut b) = (vec![0.; fr.y.w], vec![0.; fr.y.w]);
        let n = fr.y.w / 16;
        let mut tiles = vec![];
        let lines = fr.y.h / step;
        let mut y = lines / 8;
        while y + 8 < lines * 7 / 8 {
            let mut m = vec![[0f32; 4]; n];
            let mut above = vec![0.; fr.y.w];
            for r in 0..8 {
                fr.y.line((y + r) * step, &mut a);
                nx.y.line((y + r) * step, &mut b);
                for (i, t) in m.iter_mut().enumerate() {
                    for k in i * 16..(i + 1) * 16 {
                        let d = a[k] - b[k];
                        t[0] += d;
                        t[1] += d * d;
                        t[2] += a[k];
                        if r > 0 {
                            t[3] += d * above[k];
                        }
                        above[k] = d;
                    }
                }
            }
            for t in &m[1..n - 1] {
                if t[2] / 128. > black + 14. && t[2] / 128. < white - 16. {
                    let mean = t[0] / 128.;
                    tiles.push((((t[1] - t[0] * mean) / 127.).max(0.).sqrt() / std::f32::consts::SQRT_2, 0.5 * (t[3] / 112. - mean * mean)));
                }
            }
            y += 16;
        }
        if tiles.len() > 30 {
            let v = quiet_part(&mut tiles, 0.12) * 1.08;
            if let Some(n) = c.noise.last_mut() {
                *n = n.min(v);
            } else {
                c.noise.push(v);
            }
        }
    }
    c.uneven.extend(unevenness(&fr.y, step, black + 14., white - 16.));
    let mut both = vec![];
    for p in [&fr.u, &fr.v] {
        let s = if fr.u.h < fr.y.h { step } else { step };
        let mut t: Vec<f32> = quiet_tiles(p, s, 12, 6, 20., 236.).into_iter().map(|t| t.0).collect();
        if t.len() > 20 {
            both.push(low_part(&mut t, 0.15) * 1.1);
        }
    }
    if !both.is_empty() {
        c.colour_noise.push(both.iter().sum::<f32>() / both.len() as f32);
    }
    // Borders: where does each side light up?
    let (w, h) = (fr.y.w, fr.y.h);
    let mut cols = vec![0f32; w];
    let mut l = vec![0.; w];
    let mut rows = vec![0f32; h];
    let mut n = 0.;
    for y in (h / 6..h * 5 / 6).step_by(5) {
        fr.y.line(y, &mut l);
        for (c, v) in cols.iter_mut().zip(&l) {
            *c += (v - black).max(0.);
        }
        n += 1.;
    }
    cols.iter_mut().for_each(|c| *c /= n);
    for (y, r) in rows.iter_mut().enumerate() {
        if y < h / 8 || y > h * 7 / 8 {
            fr.y.line(y, &mut l);
            *r = l[w / 6..w * 5 / 6].iter().map(|v| (v - black).max(0.)).sum::<f32>() / (w * 2 / 3) as f32;
        }
    }
    let side = |v: &dyn Fn(usize) -> f32, reach: usize, inner: std::ops::Range<usize>| -> Option<f32> {
        let mut m: Vec<f32> = inner.map(v).collect();
        let level = low_part(&mut m, 0.5);
        if level < 14. {
            return None; // too dark to tell
        }
        // Last place, seen from the edge, that is still nearly black
        let mut at = 0.;
        for k in 0..reach {
            if v(k) < 0.35 * level && v(k) < 16. {
                at = k as f32 + 1.;
            } else if k as f32 > at + 6. {
                break;
            }
        }
        Some(at)
    };
    let reach = w / 12;
    if let Some(v) = side(&|k| cols[k], reach, 12..reach) {
        c.left.push(v);
    }
    if let Some(v) = side(&|k| cols[w - 1 - k], reach, 12..reach) {
        c.right.push(v);
    }
    let reach = h / 9;
    if let Some(v) = side(&|k| rows[k], reach, 8..reach) {
        c.top.push(v);
    }
    if let Some(v) = side(&|k| rows[h - 1 - k], reach, 24..reach) {
        c.bottom.push(v);
    }
    // Torn lines: they no longer fit the line above them.
    if striped {
        let lines = h / 2;
        let (mut a, mut b) = (vec![0.; w], vec![0.; w]);
        let mut unlike = |n: usize, q: usize| -> f32 {
            fr.y.line((n - 1) * 2 + q, &mut a);
            fr.y.line(n * 2 + q, &mut b);
            let e = w / 10;
            a[e..w - e].iter().zip(&b[e..w - e]).map(|(a, b)| (a - b).abs()).sum::<f32>() / (w - 2 * e) as f32
        };
        for q in 0..2 {
            let mut usual: Vec<f32> = (lines - 60..lines - 20).step_by(3).map(|n| unlike(n, q)).collect();
            let u = low_part(&mut usual, 0.6).max(1.2);
            let mut torn = 0;
            for k in 1..=14 {
                if unlike(lines - k, q) > 2.1 * u + 1.5 {
                    torn = k;
                } else if k > torn + 2 {
                    break;
                }
            }
            c.torn.push(torn as f32);
            let mut usual: Vec<f32> = (lines - 34..lines - 10).step_by(2).map(|n| unlike(n, q)).collect();
            let u = low_part(&mut usual, 0.6).max(1.2);
            c.unlike.push(std::array::from_fn(|k| unlike(lines - 1 - k, q) / u));
        }
    }
    // Fine detail along the lines against coarser detail
    {
        let (mut fine, mut coarse) = (0f64, 0f64);
        for y in (h / 8..h * 7 / 8).step_by(9) {
            fr.y.line(y, &mut l);
            for x in w / 10..w * 9 / 10 {
                let a = l[x] - 0.5 * (l[x - 2] + l[x + 2]);
                let b = 0.5 * (l[x] + l[x + 1]) - 0.25 * (l[x - 6] + l[x - 5] + l[x + 6] + l[x + 7]);
                fine += (a * a) as f64;
                coarse += (b * b) as f64;
            }
        }
        let n = c.noise.first().copied().unwrap_or(2.) as f64;
        let count = (h * 6 / 8 / 9 * w * 8 / 10) as f64;
        let f = (fine / count - 1.5 * n * n).max(0.);
        let g = (coarse / count - 0.6 * n * n).max(0.05);
        if g > 6. {
            c.detail.push((f / g).sqrt() as f32);
        }
    }
    // Where does the colour belong? Try each shift and see how well brightness explains colour there.
    let (sx, sy) = (w / fr.u.w, h / fr.u.h);
    let mut fit = vec![0f64; (2 * SHIFTS + 1) as usize];
    let mut fit_down = vec![0f64; 13];
    let mut any = false;
    let tile = (32 / sx).max(8);
    let rows_c = fr.u.h / step;
    let mut l2 = vec![0.; fr.u.w];
    let acc = |line_y: &[f32], col: &[f32], out: &mut f64, count: &mut f64| {
        let n = col.len() as f32;
        let (my, mc) = (line_y.iter().sum::<f32>() / n, col.iter().sum::<f32>() / n);
        let (mut yy, mut yc, mut cc) = (0., 0., 0.);
        for (a, b) in line_y.iter().zip(col) {
            yy += (a - my) * (a - my);
            yc += (a - my) * (b - mc);
            cc += (b - mc) * (b - mc);
        }
        if cc > n * 9. {
            *out += (yc * yc / (yy + n * 4.)) as f64;
            *count += cc as f64;
        }
    };
    let mut total = 0f64;
    // How abruptly colour changes: a clean edge does it in one step, a smeared one in many small ones.
    let span = (16 / sx).max(3);
    let (mut steps, mut jumps) = (0f64, 0f64);
    let calm = c.colour_noise.first().copied().unwrap_or(2.);
    let blur = |src: &[f32], x: f32, r: i32| -> f32 {
        // Brightness as soft as colour is on tape
        let c = x.round() as i32;
        let mut s = 0.;
        for k in -r..=r {
            s += src[(c + k).clamp(0, src.len() as i32 - 1) as usize];
        }
        s / (2 * r + 1) as f32
    };
    for cy in (rows_c / 8..rows_c * 7 / 8).step_by(7) {
        for q in 0..step {
            let luma_row = ((cy as f32 * sy as f32 + if sy == 2 { 0.5 } else { 0. }) as usize * step + q).min(h - 1);
            fr.y.line(luma_row, &mut l);
            let edges = lone_edges(&l, 24. + 4. * c.noise.first().copied().unwrap_or(2.));
            for p in [&fr.u, &fr.v] {
                p.line(cy * step + q, &mut l2);
                for e in &edges {
                    // The middle of the change in colour, from the area under it
                    let reach = 24.;
                    let level = |x: f32| (0..3).map(|j| l2[((x / sx as f32) as i32 + j - 1).clamp(0, l2.len() as i32 - 1) as usize]).sum::<f32>() / 3.;
                    let (a, b) = (level(e - reach), level(e + reach));
                    if (b - a).abs() > 9. + 4. * calm {
                        let (i0, i1) = (((e - reach) / sx as f32).ceil() as i32, ((e + reach) / sx as f32).floor() as i32);
                        let part: f32 = (i0..=i1).map(|i| (b - l2[i.clamp(0, l2.len() as i32 - 1) as usize]) / (b - a)).sum();
                        let at = i0 as f32 * sx as f32 + (part - 0.5) * sx as f32 - e;
                        if at.abs() < 14. {
                            c.slip.push(at);
                        }
                    }
                }
                for x in fr.u.w / 12..fr.u.w * 11 / 12 - span {
                    let d = l2[x + span] - l2[x];
                    if d.abs() > 10. + 5. * calm {
                        let small: f32 = l2[x..=x + span].windows(2).map(|p| (p[1] - p[0]) * (p[1] - p[0])).sum();
                        steps += (small - calm * calm * span as f32).max(d * d / span as f32) as f64;
                        jumps += (d * d) as f64;
                    }
                }
                let mut x0 = 2 * tile;
                while x0 + 3 * tile < fr.u.w {
                    let col = &l2[x0..x0 + tile];
                    let mut e = 0.;
                    for (i, s) in (-SHIFTS..=SHIFTS).enumerate() {
                        let y: Vec<f32> = (0..tile).map(|k| blur(&l, ((x0 + k) * sx) as f32 - s as f32, 5)).collect();
                        acc(&y, col, &mut fit[i], &mut e);
                    }
                    if e > 0. {
                        any = true;
                        total += e;
                    }
                    x0 += tile;
                }
            }
        }
    }
    let _ = total;
    if any {
        c.fit = fit;
    }
    if jumps > 20000. {
        c.smear.push((jumps / steps) as f32 * sx as f32);
    }
    // The same up and down, in half-picture lines
    let mut any = false;
    for x in (fr.u.w / 8..fr.u.w * 7 / 8).step_by(11) {
        for q in 0..step {
            for p in [&fr.u, &fr.v] {
                let tall = 16usize;
                let mut y0 = 8;
                while y0 + tall + 8 < rows_c {
                    let col: Vec<f32> = (0..tall).map(|k| p.at(x, (y0 + k) * step + q)).collect();
                    let mut e = 0.;
                    for (i, f) in fit_down.iter_mut().enumerate() {
                        let s = (i as f32 - 4.) * 0.5;
                        let y: Vec<f32> = (0..tall)
                            .map(|k| {
                                let r = ((y0 + k) as f32 * sy as f32 + if sy == 2 { 0.5 } else { 0. } - s).max(0.);
                                let i = r as usize;
                                let t = r - i as f32;
                                let g = |n: usize| {
                                    let n = (n * step + q).min(h - 2 + q % 2);
                                    0.25 * fr.y.at(x * sx - 2, n) + 0.5 * fr.y.at(x * sx, n) + 0.25 * fr.y.at((x * sx + 2).min(w - 1), n)
                                };
                                g(i) * (1. - t) + g(i + 1) * t
                            })
                            .collect();
                        acc(&y, &col, f, &mut e);
                    }
                    any |= e > 0.;
                    y0 += tall * 3;
                }
            }
        }
    }
    if any {
        c.fit_down = fit_down;
    }
    c
}

/// Places along a line where brightness changes once and strongly, with calm on both sides.
fn lone_edges(l: &[f32], least: f32) -> Vec<f32> {
    let w = l.len();
    let g: Vec<f32> = (0..w).map(|x| if x < 2 || x + 2 >= w { 0. } else { l[x + 2] - l[x - 2] }).collect();
    let mut v = vec![];
    let mut x = w / 10;
    while x < w * 9 / 10 {
        let m = g[x].abs();
        if m > least && (1..=4).all(|d| g[x - d].abs() <= m && g[x + d].abs() < m) && (7..=24).all(|d| g[x - d].abs() < 0.3 * m && g[x + d].abs() < 0.3 * m) {
            let (a, b) = (l[x - 9..x - 5].iter().sum::<f32>() / 4., l[x + 6..x + 10].iter().sum::<f32>() / 4.);
            if (b - a).abs() > 0.7 * m {
                let part: f32 = l[x - 7..=x + 7].iter().map(|v| (b - v) / (b - a)).sum();
                v.push(x as f32 - 7. + part - 0.5);
                x += 10;
            }
        }
        x += 1;
    }
    v
}

fn middle(v: &[f32], q: f32) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    let mut v = v.to_vec();
    Some(low_part(&mut v, q))
}

/// The top of a curve given by single values, to a fraction of a step.
fn peak(v: &[f64]) -> Option<f32> {
    let k = (0..v.len()).max_by(|a, b| v[*a].total_cmp(&v[*b]))?;
    if v[k] <= 0. {
        return None;
    }
    if k == 0 || k + 1 == v.len() {
        return Some(k as f32);
    }
    let (a, b, c) = (v[k - 1], v[k], v[k + 1]);
    let q = a - 2. * b + c;
    Some(k as f32 + if q.abs() > 1e-12 { (0.5 * (a - c) / q).clamp(-0.5, 0.5) as f32 } else { 0. })
}

/// What greys look like in a scene: how far towards magenta (or green), how far towards warm (or cold), and how much of
/// a green may be a fault, from 1 (all of it) to 0 (there are plants, and wood and water take on their green).
type Greys = Option<(f32, f32, f32)>;

/// Levels, light and colour strength for one scene, from everything seen in it. Never more than a careful hand would do.
fn judge(tones: &[u64; 64], cast: &[f64; 6]) -> (Look, Greys) {
    let n: u64 = tones.iter().sum();
    if n == 0 {
        return (Look::default(), None);
    }
    let at = |q: f64| -> f32 {
        let want = q * n as f64;
        let mut s = 0.;
        for (i, t) in tones.iter().enumerate() {
            if s + *t as f64 >= want {
                return (i as f32 + ((want - s) / (*t).max(1) as f64) as f32) / 64.;
            }
            s += *t as f64;
        }
        1.
    };
    let (dark, low, mid, bright) = (at(0.004), at(0.05), at(0.5), at(0.995));
    let mut l = Look::default();
    // Black: take off a grey veil, but leave a picture without any black alone.
    l.black = (0.8 * (dark - 0.014)).clamp(0., 0.07) * (1. - ((low - 0.25) / 0.2).clamp(0., 1.));
    // White: let the brightest parts come near white, at most a fifth more. Dark rooms stay dark rooms.
    let top = (bright - l.black).max(0.05);
    let want = 0.93f32;
    let gain = (want / top).clamp(1., 1.22);
    let gain = 1. + (gain - 1.) * ((bright - 0.35) / 0.3).clamp(0.15, 1.);
    l.white = l.black + 1. / gain;
    let m = ((mid - l.black) * gain).clamp(0.01, 0.99);
    // Middle tones: only ever a small push towards a comfortable brightness.
    let target = m + (0.42 - m) * 0.18;
    l.gamma = (target.ln() / m.ln()).clamp(0.86, 1.08);
    if m > 0.55 {
        l.gamma = l.gamma.min(1.06);
    }
    let strong = (cast[3] / cast[4].max(1.)) as f32;
    // Colour strength: a natural scene holds about 0.075 on this scale.
    l.saturation = (0.075 / strong.max(0.01)).powf(0.45).clamp(1.0, 1.32);
    let greys = (cast[0] > 1e-6).then(|| {
        let (u, v) = ((cast[1] / cast[0]) as f32, (cast[2] / cast[0]) as f32);
        let plants = (cast[5] / cast[4].max(1.)) as f32;
        ((u + v) * std::f32::consts::FRAC_1_SQRT_2, (v - u) * std::f32::consts::FRAC_1_SQRT_2, 1. - (plants / 0.1).clamp(0., 1.))
    });
    (l, greys)
}

/// Takes colour casts off all scenes together. Two different things make greys coloured. Green or magenta comes from
/// the tape and the recorder: it is the same in every scene and goes almost entirely, while what one scene has beyond
/// the others is more likely its lawn. Warm or cold comes from the light in the room: candle light should stay warm.
fn balance(scenes: &mut [Scene], greys: &[Greys]) {
    let long = |s: &Scene| (s.count as f32).min(500.);
    let mut seen: Vec<(f32, f32)> = scenes.iter().zip(greys).filter_map(|(s, g)| g.map(|(t, _, fault)| (t, long(s) * if t < 0. { fault } else { 1. }))).collect();
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    let all: f32 = seen.iter().map(|s| s.1).sum();
    let most = scenes.iter().map(long).fold(1., f32::max);
    let at = |q: f32| {
        let mut sum = 0.;
        seen.iter()
            .find(|s| {
                sum += s.1;
                sum >= all * q
            })
            .map_or(0., |s| s.0)
    };
    // Only what two scenes in three have at the least, and the more scenes there are, the surer that is.
    let own = (at(0.35).max(0.) + at(0.65).min(0.)) * all / (all + 1.5 * most);
    let part = |v: f32, share: f32, most: f32| v.signum() * (v.abs() * share).min(most);
    let h = std::f32::consts::FRAC_1_SQRT_2;
    for (s, g) in scenes.iter_mut().zip(greys) {
        let Some((t, w, fault)) = *g else { continue };
        let fault = if t < own { fault } else { 1. };
        let tint = part(own, 0.9, 0.08) + part(t - own, 0.35 * fault, 0.03);
        let warm = part(w, 0.6, 0.05);
        // What is left must not grow along with the colours.
        let rest = 1. - 1. / s.look.saturation;
        let (tint, warm) = (tint + (t - tint) * rest * fault, warm + (w - warm) * rest);
        s.look.cast_u = (tint - warm) * h;
        s.look.cast_v = (tint + warm) * h;
    }
}

/// Goes through the whole film once. `tell` hears how far it is, from 0 to 1.
/// With a `part` (first frame and count) it only looks there: quick, good enough for a first try, without scenes.
pub fn survey(t: &Tools, i: &Info, part: Option<(u64, u64)>, threads: usize, stop: &AtomicBool, tell: impl FnMut(f32)) -> Res<(Survey, Strip)> {
    if part.is_some() {
        return watch(t, i, part, threads, stop, tell);
    }
    std::thread::scope(|s| {
        let ear = s.spawn(|| (0..i.sound.len()).map(|k| crate::sound::listen(t, i, k, stop)).collect());
        let seen = watch(t, i, part, threads, stop, tell);
        let heard = ear.join().unwrap_or_default();
        seen.map(|(v, strip)| (Survey { heard, ..v }, strip))
    })
}

/// The part of the first look that needs eyes.
fn watch(t: &Tools, i: &Info, part: Option<(u64, u64)>, threads: usize, stop: &AtomicBool, mut tell: impl FnMut(f32)) -> Res<(Survey, Strip)> {
    let (black, white) = if i.full_range { (0f32, 255f32) } else { (16., 235.) };
    let f = ((i.w as f32 / 180.).round() as usize).max(1) / 2 * 2;
    let f = f.max(2);
    let (part_first, part_count) = part.unwrap_or((0, 0));
    let whole_shape = i.w as f32 * shape(i) / i.h as f32;
    let tiny = (if whole_shape > 1.5 { 96usize } else { 72 }, 54usize);
    let mut strip = Strip { w: tiny.0 as u32, h: tiny.1 as u32, every: (i.frames / 200).max(1) as u32, rgb: vec![] };
    let mut film = Reader::open(t, i, ReadFrom { first: part_first, count: part_count, filter: String::new(), pix: i.pix.name, bytes: i.pix.bytes(i.w, i.h), exact: false })?;
    let mut last: Option<(Vec<u8>, Glance)> = None;
    let mut notes: Vec<([u32; 64], [f64; 6])> = vec![];
    let mut halves: Vec<[[f32; 3]; 2]> = vec![];
    let mut pairs: Vec<Pair> = vec![];
    let mut near = Close::default();
    let mut stains = vec![];
    let mut frames = 0u64;
    let mut ended = false;
    // Votes on the stripes: which half comes first, and whether both halves show the same moment
    let mut votes = [0f64; 4];
    let mut letters = Letters::default();
    while !ended {
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        let mut raw = vec![];
        while raw.len() < threads * 3 {
            match film.next() {
                Some(Ok(b)) => raw.push(b),
                Some(Err(e)) if frames == 0 && raw.is_empty() => return Err(e),
                _ => {
                    ended = true;
                    break;
                }
            }
        }
        if raw.is_empty() {
            break;
        }
        let seen: Vec<Glance> = spread(raw.len(), threads, |k| {
            let little = (part.is_none() && (frames + k as u64) % strip.every as u64 == 0).then_some(tiny);
            glance(&Frame::new(i, &raw[k]), f, black, white, little)
        });
        // Pairs: the last frame of the batch before belongs to the first of this one.
        let lead = last.is_some() as usize;
        let one = |k: usize| -> (&Vec<u8>, &Glance) { if lead == 1 && k == 0 { last.as_ref().map(|l| (&l.0, &l.1)).unwrap() } else { (&raw[k - lead], &seen[k - lead]) } };
        let count = raw.len() + lead - 1;
        let first = frames as usize - lead;
        let striped_guess = votes[0].abs() >= votes[2];
        let got = spread(count, threads, |k| {
            let (a, b) = (one(k), one(k + 1));
            let (motion, left_over, still) = camera(&a.1.small[0], &b.1.small[0]);
            let empty = a.1.empty || snowy(a.1, left_over);
            let index = first + k;
            let (fa, fb) = (Frame::new(i, a.0), Frame::new(i, b.0));
            let mut c = [0.; 3];
            if !empty && (index % 3 == 0 || index < 100) {
                let slack = 5.;
                c = [comb(&fa.y, &fa.y, slack), comb(&fb.y, &fa.y, slack), comb(&fa.y, &fb.y, slack)];
            }
            let close = (index % if frames < 2000 { 7 } else { 29 } == 3).then(|| if empty { (Close::default(), vec![]) } else { (closely(&fa, Some(&fb), striped_guess, black), crate::stain::look(&fa, black)) });
            (Pair { motion, still, left_over, comb: c, empty }, close)
        });
        for (k, (p, c)) in got.into_iter().enumerate() {
            letters.see(&one(k + 1).1.small[0], (first + k + 1) as u64, &p.motion, p.left_over, p.empty);
            // Every pair has one vote, and one in which nothing moves abstains by itself: then all three are alike.
            let [own, a, b] = p.comb;
            let most = own.max(a).max(b);
            if most > i.w as f64 * 0.02 {
                let (order, whole) = ((b - a) / most, (a.min(b) - own) / most);
                votes[0] += order;
                votes[1] += order * order;
                votes[2] += whole;
                votes[3] += whole * whole;
            }
            pairs.push(p);
            if let Some((c, s)) = c {
                stains.extend(s.into_iter().map(|s| ((first + k) as u64, s)));
                near.noise.extend(c.noise);
                near.colour_noise.extend(c.colour_noise);
                near.uneven.extend(c.uneven);
                near.smear.extend(c.smear);
                near.slip.extend(c.slip);
                near.left.extend(c.left);
                near.right.extend(c.right);
                near.top.extend(c.top);
                near.bottom.extend(c.bottom);
                near.torn.extend(c.torn);
                near.unlike.extend(c.unlike);
                near.detail.extend(c.detail);
                for (a, b) in [(&mut near.fit, c.fit), (&mut near.fit_down, c.fit_down)] {
                    if !b.is_empty() {
                        a.resize(b.len(), 0.);
                        a.iter_mut().zip(&b).for_each(|(x, y)| *x += y);
                    }
                }
            }
        }
        frames += raw.len() as u64;
        let mut seen = seen;
        for g in &mut seen {
            notes.push((g.tones, g.cast));
            halves.push(g.halves);
            if let Some(l) = g.little.take() {
                strip.rgb.extend(l);
            }
        }
        if let Some((b, _)) = last.take() {
            film.recycle(b);
        }
        last = Some((raw.pop().unwrap(), seen.pop().unwrap()));
        for b in raw {
            film.recycle(b);
        }
        tell((frames as f32 / i.frames.max(1) as f32).min(1.));
    }
    if frames == 0 {
        return Err("No pictures could be read from this file.".into());
    }
    let n = frames as usize;
    let mut empty: Vec<bool> = pairs.iter().map(|p| p.empty).collect();
    empty.push(last.as_ref().is_some_and(|l| l.1.empty) || empty.last() == Some(&true));
    let second = (i.rate.0 as usize).div_ceil(i.rate.1 as usize).max(8);
    // A picture or two that flash up in the snow are no film, and a few black pictures between two scenes are no empty tape.
    fill(&mut empty, false, second / 3);
    fill(&mut empty, true, second);
    // Stripes: whole pictures fit themselves best, half-pictures fit the one filmed next to them.
    let clear = |sum: f64, squares: f64| sum.abs() > 0.5 && sum.abs() > 2.2 * squares.sqrt();
    let (ordered, whole) = (clear(votes[0], votes[1]), votes[2] > 0. && clear(votes[2], votes[3]));
    let hz = i.rate.0 as f64 / i.rate.1 as f64;
    let striped = i.h > 288
        && i.h <= 1088
        && match (ordered, whole) {
            (true, true) => votes[0].abs() > votes[2],
            (true, false) => true,
            (false, true) => false,
            // Nothing moves in this film; then the file's own word counts.
            _ => match i.claims.as_str() {
                "tt" | "tb" | "bb" | "bt" => true,
                "progressive" => false,
                _ => i.codec == "dvvideo" || (hz < 31. && i.h <= 576),
            },
        };
    let spread_ = votes[0].abs() / (votes[0].abs() + votes[2].abs()).max(1.);
    let told_top = if i.codec == "dvvideo" { false } else { !matches!(i.claims.as_str(), "bb" | "bt") };
    let top_first = if ordered { votes[0] > 0. } else { told_top };
    // Every picture in the order in which it was filmed
    let row: Vec<[f32; 3]> = halves
        .iter()
        .flat_map(|h| {
            if !striped {
                vec![std::array::from_fn(|c| 0.5 * (h[0][c] + h[1][c]))]
            } else if top_first {
                vec![h[0], h[1]]
            } else {
                vec![h[1], h[0]]
            }
        })
        .collect();
    let (flashes, tinted) = if part.is_some() { (vec![], vec![]) } else { odd_ones(&row) };
    // Cuts
    let mut cuts = vec![0u64];
    // How differently two frames are lit. Compares running sums, so that a small change of light stays small.
    let tone = |a: usize, b: usize| -> f32 {
        let (a, b) = (&notes[a].0, &notes[b].0);
        let t: u32 = a.iter().sum();
        let (mut x, mut y, mut d) = (0i64, 0i64, 0i64);
        for j in 0..64 {
            x += a[j] as i64;
            y += b[j] as i64;
            d += (x - y).abs();
        }
        d as f32 / t.max(1) as f32 / 64.
    };
    for k in 0..if part.is_some() { 0 } else { pairs.len() } {
        let e = pairs[k].left_over;
        let around: Vec<f32> = (k.saturating_sub(6)..(k + 7).min(pairs.len())).filter(|j| *j != k).map(|j| pairs[j].left_over).collect();
        let usual = middle(&around, 0.6).unwrap_or(0.);
        let lit = tone(k, k + 1);
        let jump = e > 7. && e > 2.6 * usual + 3. && (e > 14. || lit > 0.02);
        // Somebody's flash: a moment later everything looks as it did before.
        let flash = jump && lit > 0.03 && (k.saturating_sub(3)..=k).any(|a| (k + 1..(k + 5).min(n)).any(|b| b - a > 1 && tone(a, b) < 0.35 * lit));
        let jump = jump && !flash;
        let k1 = k as u64 + 1;
        // Where empty tape begins or ends is always a cut, and inside it there is none.
        if empty[k] != empty[k + 1] {
            if k1 - cuts.last().unwrap() < 8 && cuts.len() > 1 {
                cuts.pop();
            }
            cuts.push(k1);
        } else if jump && !empty[k] && k1 - cuts.last().unwrap() >= 8 && n as u64 - k1 >= 4 {
            cuts.push(k1);
        }
    }
    let mut scenes = vec![];
    let mut greys = vec![];
    for (j, c) in cuts.iter().enumerate() {
        let end = cuts.get(j + 1).copied().unwrap_or(n as u64);
        let mut tones = [0u64; 64];
        let mut cast = [0f64; 6];
        for m in &notes[*c as usize..end as usize] {
            tones.iter_mut().zip(m.0).for_each(|(a, b)| *a += b as u64);
            cast.iter_mut().zip(m.1).for_each(|(a, b)| *a += b);
        }
        let within = &empty[*c as usize..end as usize];
        let blank = within.iter().filter(|e| **e).count() * 2 > within.len();
        // Empty tape has no light and no colours that could be put right.
        let (look, grey) = if blank { (Look::default(), None) } else { judge(&tones, &cast) };
        greys.push(grey);
        scenes.push(Scene { first: *c, count: end - c, look, blank, filmed: None });
    }
    balance(&mut scenes, &greys);
    let mut path: Vec<[f32; 4]> = pairs.iter().map(|p| [p.motion[0] * f as f32, p.motion[1] * f as f32, p.motion[2], p.motion[3]]).collect();
    path.push([0.; 4]);
    for c in &cuts[1..] {
        path[*c as usize - 1] = [0.; 4];
    }
    path.iter_mut().zip(&empty).filter(|x| *x.1).for_each(|x| *x.0 = [0.; 4]);
    // Where the camera stands in most of a scene, a slight move in between was somebody walking through the picture.
    for c in &scenes {
        let k = c.first as usize..(c.first + c.count) as usize - 1;
        if pairs[k.clone()].iter().filter(|p| p.still).count() * 10 >= k.len() * 7 {
            path[k].iter_mut().filter(|m| m[0].hypot(m[1]) < 0.15 * f as f32).for_each(|m| *m = [0.; 4]);
        }
    }
    let mut torn = middle(&near.torn, 0.6).unwrap_or(0.).round() as u32;
    // Only a tape that smears its colours also moves them. On digital film they are where they belong.
    // Without a coloured edge anywhere, fine detail has to tell: tape has none.
    let detail = middle(&near.detail, 0.5).unwrap_or(0.5);
    let smear = middle(&near.smear, 0.5).unwrap_or(if detail > 0.65 { 2.5 } else { 8. });
    // Where a video recorder changes from one head to the other, its last lines are torn. In dark or plain pictures that
    // hardly shows, but over many pictures it does.
    if smear > 6. {
        let line = |k: usize| middle(&near.unlike.iter().map(|u| u[k]).collect::<Vec<_>>(), 0.5).unwrap_or(1.);
        let usual = middle(&(6..14).map(line).collect::<Vec<_>>(), 0.5).unwrap_or(1.);
        let mut t = 0;
        for k in 1..=14 {
            if line(k - 1) > 1.35 * usual {
                t = k as u32;
            } else if k as u32 > t + 2 {
                break;
            }
        }
        torn = torn.max(t);
    }
    let edge = |v: &[f32]| middle(v, 0.8).unwrap_or(0.);
    let (left, right, top, bottom) = (edge(&near.left), edge(&near.right), edge(&near.top), edge(&near.bottom));
    let (w, h) = (i.w as f32, i.h as f32);
    let lines = if striped { torn as f32 * 2. } else { 0. };
    let margin = |v: f32| if v > 0. { v + 1.5 } else { 0. };
    let crop = Crop { left: margin(left), top: if top > 0. { top + 1. } else { 0. }, right: w - margin(right), bottom: h - lines.max(if bottom > 0. { bottom + 1. } else { 0. }) };
    let (mut right_by, mut down_by) = (0., 0.);
    if smear > 6. {
        // Two ways of asking: which shift lets brightness explain the colours best, and how far apart the two lie at single clean edges. Each has its own mistakes.
        let fits = peak(&near.fit).map(|p| p - SHIFTS as f32);
        let slips = middle(&near.slip, 0.5).filter(|_| near.slip.len() >= 40);
        right_by = match (fits, slips) {
            (Some(a), Some(b)) => 0.5 * (a + b),
            (a, b) => a.or(b).unwrap_or(0.),
        };
        down_by = peak(&near.fit_down).map(|p| (p - 4.) * 0.5).unwrap_or(0.);
    }
    let colour_noise = middle(&near.colour_noise, 0.4).unwrap_or(2.);
    let noise = middle(&near.noise, 0.4).unwrap_or(2.);
    // A camera's noise is in the colours too. What is only in the brightness of a sharp picture is glitter or leaves.
    let noise = if smear < 6. { noise.min(1. + 5. * colour_noise) } else { noise };
    // Colours fade on analog tape. A digital camcorder needs a light hand, and a modern camera none at all.
    let old = ((smear - 4.5) / 3.).clamp(0., 1.);
    let old = if i.h > 576 { 0.6 * old } else { 0.3 + 0.7 * old };
    for c in &mut scenes {
        let l = c.look;
        c.look = Look { black: l.black * old, white: 1. + (l.white - 1.) * old, gamma: 1. + (l.gamma - 1.) * old, saturation: 1. + (l.saturation - 1.) * old, cast_u: l.cast_u * old, cast_v: l.cast_v * old };
    }
    let stain = if smear > 6. { crate::stain::settle(&stains, &scenes) } else { vec![] };
    let s = |v: f32| v / 219.;
    if part.is_some() {
        // Stand-ins for what only the whole film can tell
        frames = i.frames.max(frames);
        path = vec![[0.; 4]; frames as usize];
        scenes[0].first = 0;
        scenes[0].count = frames;
    }
    if part.is_none() {
        let at: Vec<u64> = scenes.iter().map(|c| c.first + (c.count / 10).min(5)).collect();
        for (c, d) in scenes.iter_mut().zip(crate::dates::filmed(t, i, &at)) {
            c.filmed = d;
        }
    }
    let found = Survey {
        heard: vec![],
        lost: film.lost.load(Ordering::Relaxed),
        frames,
        striped,
        top_first,
        sure: spread_.min(1.) as f32,
        crop,
        torn,
        shape: shape(i),
        noise: s(noise),
        colour_noise: colour_noise / 224.,
        uneven: s(middle(&near.uneven, 0.4).unwrap_or(0.)),
        colour_right: if right_by.abs() < 0.3 { 0. } else { right_by },
        colour_down: if down_by.abs() < 0.2 { 0. } else { down_by },
        stain,
        smear,
        detail,
        letters: letters.places(&scenes),
        scenes,
        path,
        flashes,
        tinted,
    };
    Ok((found, strip))
}

/// Turns every run of `what` that is shorter than `least` into its opposite. At the start and the end it stays.
fn fill(v: &mut [bool], what: bool, least: usize) {
    let mut k = 0;
    while k < v.len() {
        let run = v[k..].iter().take_while(|x| **x == v[k]).count();
        if v[k] == what && run < least && (what || (k > 0 && k + run < v.len())) {
            v[k..k + run].fill(!what);
        }
        k += run;
    }
}

/// The true shape of one sample. Old files often keep quiet about it or get it wrong.
pub fn shape(i: &Info) -> f32 {
    let told = if i.sar.0 > 0 { i.sar.0 as f32 / i.sar.1 as f32 } else { 0. };
    let tape = matches!((i.w, i.h), (720 | 704 | 702 | 352 | 360 | 480 | 544 | 640, 576 | 480 | 486 | 288 | 240));
    if tape && (told == 0. || (told - 1.).abs() < 0.01) && i.w != 640 && i.w != 768 {
        // Says "square", but no tape was ever square: a 4 to 3 picture lies in about 704 of 720 samples.
        let lines = if i.h == 576 || i.h == 288 { 576. } else { 480. };
        let line = if lines == 576. { 12. / 11. } else { 10. / 11. };
        return line
            * (720.
                / if i.w >= 702 {
                    720.
                } else if i.w == 352 {
                    360.
                } else {
                    i.w as f32
                })
            * i.h as f32
            / lines;
    }
    if told > 0. {
        // Files say 16:15 or 12:11, 8:9 or 10:11 for the very same tape; the second of each is right.
        for (from, to) in [(16. / 15., 12. / 11.), (64. / 45., 16. / 11.), (8. / 9., 10. / 11.), (32. / 27., 40. / 33.)] {
            if i.w == 720 && (told - from as f32).abs() < 0.004 {
                return to;
            }
        }
        return told;
    }
    1.
}
