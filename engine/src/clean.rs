//! Cleaning a sound: hiss, hum, crackle and rumble. Well-known methods, nothing trained.
//!
//! Only what never changes is taken for a fault. Music, laughter and the sound of the room come and go, and stay.

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::f64::consts::TAU;
use std::sync::Arc;

/// A piece of sound, one row of samples for each channel.
#[derive(Clone, Debug)]
pub struct Sound {
    pub rate: u32,
    pub channels: Vec<Vec<f32>>,
}

impl Sound {
    pub fn new(rate: u32, channels: Vec<Vec<f32>>) -> Self {
        Self { rate, channels }
    }
}

/// The faults, in the order in which they are kept and taken out.
pub const NAMES: [&str; 4] = ["Crackle", "Rumble", "Hum and buzz", "Hiss"];

fn db(power: f64) -> f64 {
    10. * (power + 1e-20).log10()
}

/// The value that a share `q` of all values lie below. Changes the order.
fn quantile(v: &mut [f32], q: f64) -> f32 {
    if v.is_empty() {
        return 0.;
    }
    let k = ((v.len() - 1) as f64 * q).round() as usize;
    *v.select_nth_unstable_by(k, f32::total_cmp).1
}

// ---------------------------------------------------------------- windows

/// Short overlapping windows: a quarter apart, shaped the same way going in and coming out.
struct Frames {
    n: usize,
    shape: Vec<f32>,
    there: Arc<dyn RealToComplex<f32>>,
    back: Arc<dyn ComplexToReal<f32>>,
}

impl Frames {
    fn new(rate: u32) -> Self {
        // About a twenty-fifth of a second: long enough to tell tones apart, short enough for consonants.
        let n = ((rate as f64 * 0.04) as usize).next_power_of_two();
        let mut p = RealFftPlanner::<f32>::new();
        // Squared and summed over four windows these shapes give exactly 2.
        let shape = (0..n).map(|i| ((i as f64 + 0.5) / n as f64 * TAU / 2.).sin() as f32 * 0.5f32.sqrt()).collect();
        Self { n, shape, there: p.plan_fft_forward(n), back: p.plan_fft_inverse(n) }
    }
    fn hop(&self) -> usize {
        self.n / 4
    }
    fn count(&self, len: usize) -> usize {
        len.div_ceil(self.hop()) + 3
    }
    /// Calls `f` with every window's spectrum, and puts together what it leaves of them.
    fn walk(&self, x: &[f32], keep: bool, mut f: impl FnMut(usize, &mut [Complex<f32>])) -> Vec<f32> {
        let (n, hop) = (self.n, self.hop());
        let mut out = vec![0f32; if keep { x.len() } else { 0 }];
        let (mut a, mut s) = (self.there.make_input_vec(), self.there.make_output_vec());
        let mut room = self.there.make_scratch_vec();
        let mut room2 = self.back.make_scratch_vec();
        for k in 0..self.count(x.len()) {
            let first = (k * hop) as isize - (n - hop) as isize;
            for (j, v) in a.iter_mut().enumerate() {
                let p = first + j as isize;
                *v = if p >= 0 { x.get(p as usize).copied().unwrap_or(0.) * self.shape[j] } else { 0. };
            }
            self.there.process_with_scratch(&mut a, &mut s, &mut room).unwrap();
            f(k, &mut s);
            if !keep {
                continue;
            }
            // The two ends of a real sound's spectrum have no second part.
            s[0].im = 0.;
            s[n / 2].im = 0.;
            self.back.process_with_scratch(&mut s, &mut a, &mut room2).unwrap();
            for (j, v) in a.iter().enumerate() {
                let p = first + j as isize;
                if p >= 0
                    && let Some(o) = out.get_mut(p as usize)
                {
                    *o += v * self.shape[j] / n as f32;
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------- hiss

/// How loud the sound that never stops is, for each tone: what is left when everything else pauses. And for how large
/// a share of the tones it is really steady: the calmest moments of good speech fade away and are not.
fn floor(f: &Frames, x: &[f32]) -> (Vec<f32>, f64) {
    /// How many windows are looked at together, and how much louder the noise is on average than in its calmest
    /// twentieth. Both belong together; the second was measured with even noise.
    const TOGETHER: f32 = 5.;
    const CALMEST: f64 = 0.05;
    const LOUDER: f32 = 2.3;
    let bins = f.n / 2 + 1;
    let mut slow = vec![0f32; bins];
    let mut all: Vec<Vec<f32>> = vec![vec![]; bins];
    let whole = x.len() / f.hop();
    let mut silent = 0;
    f.walk(x, false, |k, s| {
        // A gap in the tape says nothing about its calm. Short pauses do.
        silent = if s.iter().all(|v| v.norm_sqr() < 1e-9) { silent + 1 } else { 0 };
        for (b, v) in s.iter().enumerate() {
            let p = v.norm_sqr();
            slow[b] = if k <= 3 { p } else { slow[b] + (p - slow[b]) / TOGETHER };
            // Windows that hang over the ends are only half full.
            if k > 12 && k < whole && k % 2 == 0 && silent < 120 {
                all[b].push(slow[b]);
            }
        }
    });
    let rough: Vec<f32> = all.iter_mut().map(|v| quantile(v, CALMEST) * LOUDER).collect();
    let steady = all.iter_mut().zip(&rough).map(|(v, r)| *r > 1e-9 && quantile(v, CALMEST * 4.) < *r * 1.3).filter(|s| *s).count() as f64 / bins as f64;
    // Hiss has no sharp tones: neighbours are taken together, more of them the higher the tone.
    let even = (0..bins)
        .map(|b| {
            let w = 1 + b / 24;
            let part = &rough[b.saturating_sub(w)..(b + w + 1).min(bins)];
            part.iter().sum::<f32>() / part.len() as f32
        })
        .collect();
    (even, steady)
}

/// Turns the hiss down by `down` dB, less wherever something else is to be heard.
fn hiss(x: &[f32], rate: u32, down: f32) -> Vec<f32> {
    /// How far each tone and moment looks round before it is judged: hiss alone is full of single loud specks.
    const TIMES: [f32; 5] = [0.1, 0.2, 0.4, 0.2, 0.1];
    let f = Frames::new(rate);
    let (noise, _) = floor(&f, x);
    let bins = noise.len();
    let mut loud: Vec<f32> = Vec::with_capacity(bins * f.count(x.len()));
    f.walk(x, false, |_, s| {
        let p = |b: usize| s[b.min(bins - 1)].norm_sqr();
        loud.extend((0..bins).map(|b| (0.25 * p(b.saturating_sub(1)) + 0.5 * p(b) + 0.25 * p(b + 1)) / (noise[b] + 1e-14)));
    });
    let least = 10f32.powf(-down / 20.);
    let last = loud.len() / bins - 1;
    f.walk(x, true, |k, s| {
        for (b, v) in s.iter_mut().enumerate() {
            let over: f32 = TIMES.iter().enumerate().map(|(j, w)| w * loud[(k + j).saturating_sub(2).min(last) * bins + b]).sum();
            let r = (1.7 / over.max(1e-6)).min(1.);
            *v *= (1. - r * r.sqrt()).max(least);
        }
    })
}

// ---------------------------------------------------------------- hum

/// The hum of the mains: its pitch and the overtones that stand out.
struct Hum {
    pitch: f64,
    tones: Vec<Tone>,
}

struct Tone {
    /// Which overtone
    step: usize,
    hz: f64,
    /// How far it stands out, in dB
    far: f64,
}

fn find_hum(x: &[f32], rate: u32) -> Vec<Hum> {
    // Windows of about three seconds tell tones apart that are a third of a hertz away from each other.
    let n = (rate as usize * 2).next_power_of_two();
    if x.len() < n {
        return vec![];
    }
    let there = RealFftPlanner::<f32>::new().plan_fft_forward(n);
    let (mut a, mut s) = (there.make_input_vec(), there.make_output_vec());
    let top = (2600. * n as f64 / rate as f64) as usize;
    let top = top.min(n / 2 - 8);
    let steps = ((x.len() - n) / (n / 2) + 1).min(60);
    let mut all = vec![Vec::with_capacity(steps); top + 8];
    for k in 0..steps {
        let at = if steps > 1 { (x.len() - n) / (steps - 1) * k } else { 0 };
        for (j, v) in a.iter_mut().enumerate() {
            *v = x[at + j] * (0.5 - 0.5 * (j as f64 / n as f64 * TAU).cos()) as f32;
        }
        there.process(&mut a, &mut s).unwrap();
        for (b, v) in all.iter_mut().enumerate() {
            v.push(s[b].norm_sqr());
        }
    }
    // A hum is there all the time; a voice or a note is not, so a low share of the windows does not know it.
    let calm: Vec<f64> = all.iter_mut().map(|v| quantile(v, 0.15) as f64).collect();
    let hz = rate as f64 / n as f64;
    let stands = |f: f64| -> f64 {
        let c = (f / hz).round() as usize;
        if c < 24 || c + 24 >= calm.len() {
            return 0.;
        }
        let peak = calm[c - 1..=c + 1].iter().cloned().fold(0., f64::max);
        let mut round: Vec<f32> = (6..24).flat_map(|d| [calm[c - d] as f32, calm[c + d] as f32]).collect();
        db(peak) - db(quantile(&mut round, 0.5) as f64)
    };
    // The top of the curve through the three highest points
    let exact = |f: f64| -> f64 {
        let c = (f / hz).round() as usize;
        let c = (c - 1..=c + 1).max_by(|a, b| calm[*a].total_cmp(&calm[*b])).unwrap();
        let [l, m, r] = [db(calm[c - 1]), db(calm[c]), db(calm[c + 1])];
        let off = (l - r) / (2. * (l - 2. * m + r)).min(-1e-9);
        (c as f64 + off.clamp(-0.5, 0.5)) * hz
    };
    // Both can be on one tape: the country it was filmed in, and the one it was copied in.
    [50., 60.]
        .into_iter()
        .filter_map(|mains: f64| {
            // Tapes do not run at exactly the right speed.
            let all = (-60..=60).map(|k| mains * (1. + k as f64 * 0.0002));
            let sum = |p: f64| (1..=12).map(|h| (stands(p * h as f64) - 6.).clamp(0., 25.)).sum::<f64>();
            let pitch = all.max_by(|a, b| sum(*a).total_cmp(&sum(*b)))?;
            let tones: Vec<Tone> = (1..=(2400. / pitch) as usize).map(|h| Tone { step: h, hz: exact(pitch * h as f64), far: stands(pitch * h as f64) }).filter(|t| t.far > 9.).collect();
            // One tone alone may be anything, such as an organ or a fridge that was really there. The fifth overtone of
            // the one is the sixth of the other, so shared tones do not count.
            let own = tones.iter().filter(|t| t.step <= 12 && (mains * t.step as f64) % 300. != 0.).count();
            (own >= 2 && sum(pitch) > 20.).then_some(Hum { pitch, tones })
        })
        .collect()
}

/// Takes single tones out, each no wider than about two hertz, forwards and backwards so that nothing moves in time.
fn hum(x: &mut [f32], rate: u32, amount: f32) {
    let all = find_hum(x, rate);
    let mut found = vec![0f32; x.len()];
    let a = 1. - (-TAU * 1.5 / rate as f64).exp();
    let mut slow: Vec<(f64, f64)> = vec![(0., 0.); x.len()];
    let mut done: Vec<f64> = vec![];
    for hz in all.iter().flat_map(|h| h.tones.iter().map(|t| t.hz)) {
        if done.iter().any(|d| (d - hz).abs() < 3.) {
            continue;
        }
        done.push(hz);
        let (ds, dc) = (TAU * hz / rate as f64).sin_cos();
        let (mut c, mut s) = (1f64, 0f64);
        let mut z = (0f64, 0f64);
        for (v, o) in x.iter().zip(slow.iter_mut()) {
            let v = *v as f64;
            z.0 += (v * c - z.0) * a;
            z.1 += (v * s - z.1) * a;
            *o = z;
            (c, s) = (c * dc - s * ds, s * dc + c * ds);
        }
        let mut z = slow[slow.len() - 1];
        for (o, w) in slow.iter().zip(found.iter_mut()).rev() {
            (c, s) = (c * dc + s * ds, s * dc - c * ds);
            z.0 += (o.0 - z.0) * a;
            z.1 += (o.1 - z.1) * a;
            *w += (2. * (z.0 * c + z.1 * s)) as f32;
        }
    }
    x.iter_mut().zip(found).for_each(|(v, f)| *v -= f * amount);
}

// ---------------------------------------------------------------- rumble

/// Leaves out what lies below the deepest voice, forwards and backwards.
fn rumble(x: &mut [f32], rate: u32, amount: f32) {
    let w = TAU * 45. / rate as f64;
    let (sin, cos) = w.sin_cos();
    let alpha = sin / 2f64.sqrt();
    let a0 = 1. + alpha;
    let (b0, b1) = ((1. + cos) / 2. / a0, -(1. + cos) / a0);
    let (a1, a2) = (-2. * cos / a0, (1. - alpha) / a0);
    let mut y: Vec<f64> = x.iter().map(|v| *v as f64).collect();
    for _ in 0..2 {
        let (mut p, mut q) = (0., 0.);
        for v in y.iter_mut() {
            let o = b0 * *v + p;
            p = b1 * *v - a1 * o + q;
            q = b0 * *v - a2 * o;
            *v = o;
        }
        y.reverse();
    }
    x.iter_mut().zip(y).for_each(|(v, y)| *v += (y as f32 - *v) * amount);
}

// ---------------------------------------------------------------- crackle

/// How a sound usually goes on: each sample as a sum of the `ORDER` before it.
const ORDER: usize = 24;

fn habits(x: &[f32]) -> Option<[f64; ORDER]> {
    let mut r = [0f64; ORDER + 1];
    for (lag, r) in r.iter_mut().enumerate() {
        *r = x.iter().zip(&x[lag..]).map(|(a, b)| *a as f64 * *b as f64).sum();
    }
    if r[0] < 1e-7 {
        return None;
    }
    r[0] *= 1.000001;
    // Levinson and Durbin
    let mut a = [0f64; ORDER];
    let mut left = r[0];
    for k in 0..ORDER {
        let mut c = r[k + 1];
        for j in 0..k {
            c -= a[j] * r[k - j];
        }
        c /= left;
        let old = a;
        a[k] = c;
        for j in 0..k {
            a[j] = old[j] - c * old[k - 1 - j];
        }
        left *= 1. - c * c;
    }
    Some(a)
}

/// Where the sound jumps for less than a thousandth of a second in a way that nothing before or after explains.
fn find_crackle(x: &[f32], rate: u32) -> Vec<(usize, usize)> {
    let part = rate as usize / 25;
    let longest = (rate as usize / 1000).max(8);
    let mut found: Vec<(usize, usize)> = vec![];
    let mut at = ORDER;
    // A click spoils the habits of the part it is in. So those of the parts before and after are asked: a word that
    // begins agrees with one of them, a click with neither.
    let known: Vec<Option<[f64; ORDER]>> = x.chunks(part).map(habits).collect();
    while at + part + ORDER <= x.len() {
        let k = at / part;
        let sides: Vec<&[f64; ORDER]> = [k.wrapping_sub(1), k + 1].iter().filter_map(|k| known.get(*k)?.as_ref()).collect();
        if sides.len() == 2 {
            // A click also spoils what is foretold from it. Told forwards that lies behind it, told backwards before it;
            // the click itself is where both fail.
            let off = |a: &[f64; ORDER], p: usize| {
                let there = (0..ORDER).fold(x[p] as f64, |s, k| s - a[k] * x[p - 1 - k] as f64).abs();
                let back = (0..ORDER).fold(x[p] as f64, |s, k| s - a[k] * x[p + 1 + k] as f64).abs();
                there.min(back) as f32
            };
            let miss: Vec<f32> = (at..at + part).map(|p| off(sides[0], p).min(off(sides[1], p))).collect();
            let usual = quantile(&mut miss.clone(), 0.5);
            // Voices have beats of their own, up to a dozen in such a part; a click is alone and far louder.
            let here = &x[at..at + part];
            let round = (here.iter().map(|v| v * v).sum::<f32>() / part as f32).sqrt();
            let limit = (usual * 22.).max(0.004).max(round * 0.8);
            let mut j = 0;
            let mut here = vec![];
            while j < part {
                if miss[j] > limit {
                    let mut end = j + 1;
                    let mut k = j + 1;
                    while k < part && k < end + 8 {
                        if miss[k] > limit * 0.3 {
                            end = k + 1;
                        }
                        k += 1;
                    }
                    here.push((at + j, at + end));
                    j = end + 8;
                } else {
                    j += 1;
                }
            }
            if here.len() <= 2 {
                found.extend(here.into_iter().filter(|h| h.1 - h.0 <= longest));
            }
        }
        at += part;
    }
    found
}

/// Fills each click with what fits best between its two sides (least squares, after Janssen).
fn crackle(x: &mut [f32], rate: u32) {
    for (from, to) in find_crackle(x, rate) {
        let (from, to) = (from.saturating_sub(2), to + 2);
        let round = rate as usize / 50;
        if from < round + ORDER || to + round + ORDER > x.len() {
            continue;
        }
        let n = to - from;
        x[from..to].fill(0.);
        // A straight line first; then twice what the neighbourhood's habits ask for.
        let (l, r) = (x[from - 1], x[to]);
        for j in 0..n {
            x[from + j] = l + (r - l) * (j as f32 + 1.) / (n as f32 + 1.);
        }
        for _ in 0..2 {
            let Some(a) = habits(&x[from - round..to + round]) else {
                break;
            };
            let mut c = [0f64; ORDER + 1];
            c[0] = 1.;
            (0..ORDER).for_each(|k| c[k + 1] = -a[k]);
            let like: Vec<f64> = (0..=ORDER).map(|d| (0..=ORDER - d).map(|k| c[k] * c[k + d]).sum()).collect();
            let mut m = vec![0f64; n * n];
            let mut v = vec![0f64; n];
            for i in 0..n {
                for j in 0..n {
                    m[i * n + j] = like.get(i.abs_diff(j)).copied().unwrap_or(0.);
                }
                let p = from + i;
                v[i] = -(1..=ORDER).map(|d| {
                    let side = |q: usize| if (from..to).contains(&q) { 0. } else { x[q] as f64 };
                    like[d] * (side(p - d) + side(p + d))
                }).sum::<f64>();
            }
            // Cholesky: such a table is always fit for it.
            let mut fine = true;
            for i in 0..n {
                for j in 0..=i {
                    let s: f64 = m[i * n + j] - (0..j).map(|k| m[i * n + k] * m[j * n + k]).sum::<f64>();
                    if i == j {
                        fine &= s > 0.;
                        m[i * n + i] = s.max(1e-30).sqrt();
                    } else {
                        m[i * n + j] = s / m[j * n + j];
                    }
                }
            }
            if !fine {
                break;
            }
            for i in 0..n {
                v[i] = (v[i] - (0..i).map(|k| m[i * n + k] * v[k]).sum::<f64>()) / m[i * n + i];
            }
            for i in (0..n).rev() {
                v[i] = (v[i] - (i + 1..n).map(|k| m[k * n + i] * v[k]).sum::<f64>()) / m[i * n + i];
            }
            (0..n).for_each(|i| x[from + i] = (v[i] as f32).clamp(-1., 1.));
        }
    }
}

// ---------------------------------------------------------------- all of it

/// How much of each fault should go, 0 to 1, and in words, the worst first.
pub fn listen(s: &Sound) -> ([f32; 4], Vec<String>) {
    let mut fix = [0f32; 4];
    let mut more = [const { String::new() }; 4];
    let ramp = |v: f64, none: f64, all: f64| ((v - none) / (all - none)).clamp(0., 1.) as f32;
    for x in &s.channels {
        let seconds = x.len() as f64 / s.rate as f64;
        if seconds < 1. || x.iter().all(|v| v.abs() < 0.0003) {
            continue;
        }
        let part = s.rate as usize / 10;
        let mut loud: Vec<f32> = x.chunks(part).map(|c| c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).collect();
        let loud = db(quantile(&mut loud, 0.9) as f64);
        // Crackle: how many a second
        let often = find_crackle(x, s.rate).len() as f64 / seconds;
        fix[0] = fix[0].max(if often > 0.5 { ramp(often, 0., 2.) } else { 0. });
        // Rumble: what lies below 35 Hz, against everything
        let mut deep = x.clone();
        rumble(&mut deep, s.rate, 1.);
        let mut below: Vec<f32> = x.chunks(part * 5).zip(deep.chunks(part * 5)).map(|(a, b)| a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() / a.len() as f32).collect();
        let below = db(quantile(&mut below, 0.5) as f64);
        if below > -62. {
            fix[1] = fix[1].max(ramp(below - loud, -32., -18.));
        }
        // Hum: how many tones stand out, and how far
        for h in find_hum(x, s.rate) {
            let far = ramp(h.tones.iter().map(|t| t.far).fold(0., f64::max), 6., 20.);
            if far > fix[2] {
                fix[2] = far;
                more[2] = format!(", {} Hz", if h.pitch < 55. { 50 } else { 60 });
            }
        }
        // Hiss: everything steady above 300 Hz, against the loud moments
        let f = Frames::new(s.rate);
        let first = (300. * f.n as f64 / s.rate as f64) as usize;
        // Parseval, for one side of the spectrum and the shape of the windows
        let (noise, share) = floor(&f, x);
        let steady = noise[first..].iter().map(|p| *p as f64).sum::<f64>() * 2. / (f.n * f.n) as f64 * 4.;
        if db(steady) > -78. && share > 0.25 {
            fix[3] = fix[3].max(ramp(loud - db(steady), 58., 38.));
        }
    }
    fix.iter_mut().for_each(|f| *f = if *f < 0.1 { 0. } else { *f });
    let mut order: Vec<usize> = (0..4).filter(|k| fix[*k] > 0.).collect();
    order.sort_by(|a, b| fix[*b].total_cmp(&fix[*a]));
    let words = order.into_iter().map(|k| format!("{}: {}{}", NAMES[k], if fix[k] > 0.75 { "strong" } else if fix[k] > 0.4 { "clear" } else { "slight" }, more[k])).collect();
    (fix, words)
}

/// Takes the faults out. `strength` 1 turns hiss down by up to 15 dB, which leaves a little air between the words.
/// Gives nothing back when `stop` says so.
pub fn clean(s: &Sound, fix: &[f32; 4], strength: f32, stop: &dyn Fn() -> bool) -> Option<Sound> {
    let mut s = s.clone();
    let much = |k: usize| (fix[k] * strength).clamp(0., 1.);
    for x in s.channels.iter_mut() {
        if x.len() < s.rate as usize / 2 || x.iter().all(|v| v.abs() < 0.0003) {
            continue;
        }
        if fix[0] > 0. {
            crackle(x, s.rate);
        }
        if stop() {
            return None;
        }
        if fix[1] > 0. {
            rumble(x, s.rate, much(1));
        }
        if fix[2] > 0. {
            hum(x, s.rate, much(2));
        }
        if stop() {
            return None;
        }
        if fix[3] > 0. {
            *x = hiss(x, s.rate, (15. * fix[3] * strength).clamp(0., 24.));
        }
        if stop() {
            return None;
        }
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(n: usize) -> Vec<f32> {
        let mut s = 5u32;
        (0..n)
            .map(|_| {
                let mut one = || {
                    s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                    (s >> 8) as f32 / 16777216. - 0.5
                };
                (0..6).map(|_| one()).sum::<f32>() * 0.02
            })
            .collect()
    }

    #[test]
    fn windows_give_back_what_went_in() {
        let x = noise(50_001);
        let y = Frames::new(32_000).walk(&x, true, |_, _| {});
        assert!(x.iter().zip(&y).all(|(a, b)| (a - b).abs() < 1e-5));
    }

    /// `LOUDER` in `floor` is right: even noise is found as loud as it is.
    #[test]
    fn even_noise_is_measured_right() {
        let x = noise(32_000 * 60);
        let f = Frames::new(32_000);
        let (p, steady) = floor(&f, &x);
        assert!(steady > 0.9);
        let said = p[20..].iter().map(|v| *v as f64).sum::<f64>() / (p.len() - 20) as f64;
        let mut sum = 0f64;
        let mut n = 0f64;
        f.walk(&x, false, |k, s| {
            if k > 10 && k < 7000 {
                sum += s[20..].iter().map(|v| v.norm_sqr() as f64).sum::<f64>();
                n += (s.len() - 20) as f64;
            }
        });
        let off = db(said) - db(sum / n);
        println!("off by {off:.2} dB");
        assert!(off.abs() < 0.5);
    }

    #[test]
    fn clicks_are_filled() {
        let rate = 32_000;
        let mut x: Vec<f32> = (0..rate * 4).map(|i| ((i as f32 * 0.05).sin() + (i as f32 * 0.131).sin()) * 0.15).collect();
        x.iter_mut().zip(noise(rate * 4)).for_each(|(v, n)| *v += n * 0.03);
        let truth = x.clone();
        let at: Vec<usize> = (1..30).map(|k| k * 4111).collect();
        for a in &at {
            for j in 0..12 {
                x[a + j] += if j % 3 == 0 { 0.5 } else { -0.35 };
            }
        }
        assert_eq!(find_crackle(&truth, rate as u32).len(), 0);
        let before: f32 = x.iter().zip(&truth).map(|(a, b)| (a - b) * (a - b)).sum();
        crackle(&mut x, rate as u32);
        let after: f32 = x.iter().zip(&truth).map(|(a, b)| (a - b) * (a - b)).sum();
        println!("{} dB less", db(before as f64) - db(after as f64));
        assert!(after < before * 0.02);
    }
}
