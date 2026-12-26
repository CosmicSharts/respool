//! How close is a picture to the truth? Numbers for single pictures and for how steady they are in time.

use serde::Serialize;

/// Three planes in steps of 255: brightness, then two colour differences around 0.
#[derive(Clone)]
pub struct Pic {
    pub w: usize,
    pub h: usize,
    pub p: [Vec<f32>; 3],
}

#[derive(Clone, Copy, PartialEq)]
pub enum Matrix {
    Bt601,
    Bt709,
}

impl Matrix {
    pub fn kr_kb(self) -> (f32, f32) {
        if self == Matrix::Bt601 { (0.299, 0.114) } else { (0.2126, 0.0722) }
    }
}

impl Pic {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, p: [vec![0.; w * h], vec![0.; w * h], vec![0.; w * h]] }
    }
    pub fn from_rgb24(w: usize, h: usize, b: &[u8], m: Matrix) -> Self {
        let mut o = Self::new(w, h);
        let (kr, kb) = m.kr_kb();
        for i in 0..w * h {
            let (r, g, bl) = (b[3 * i] as f32, b[3 * i + 1] as f32, b[3 * i + 2] as f32);
            let y = kr * r + (1. - kr - kb) * g + kb * bl;
            o.p[0][i] = y;
            o.p[1][i] = (bl - y) / (2. * (1. - kb));
            o.p[2][i] = (r - y) / (2. * (1. - kr));
        }
        o
    }
    /// From 10-bit video-range planes at full colour size.
    pub fn from_yuv444p10(w: usize, h: usize, b: &[u8]) -> Self {
        let mut o = Self::new(w, h);
        let n = w * h;
        for k in 0..3 {
            for i in 0..n {
                let q = 2 * (k * n + i);
                let v = u16::from_le_bytes([b[q], b[q + 1]]) as f32;
                o.p[k][i] = if k == 0 { (v - 64.) * 255. / 876. } else { (v - 512.) * 255. / 896. };
            }
        }
        o
    }
    /// The part of this picture that starts at (x0, y0) and is `sw` by `sh` in size, redrawn at `w` by `h`.
    pub fn resample(&self, x0: f32, y0: f32, sw: f32, sh: f32, w: usize, h: usize) -> Self {
        let (sx, sy) = (sw / w as f32, sh / h as f32);
        let table = |n: usize, s: f32, o: f32, max: usize| -> Vec<(i32, Vec<f32>)> {
            let k = s.max(1.);
            (0..n)
                .map(|i| {
                    let c = o + (i as f32 + 0.5) * s - 0.5;
                    let a = (c - 3. * k).ceil() as i32;
                    let mut v: Vec<f32> = (a..=(c + 3. * k).floor() as i32)
                        .map(|q| {
                            let t = (q as f32 - c) / k;
                            if t.abs() < 1e-4 {
                                1.
                            } else {
                                let p = std::f32::consts::PI * t;
                                p.sin() / p * (p / 3.).sin() / (p / 3.)
                            }
                        })
                        .collect();
                    let t: f32 = v.iter().sum();
                    v.iter_mut().for_each(|x| *x /= t);
                    let _ = max;
                    (a, v)
                })
                .collect()
        };
        let (tx, ty) = (table(w, sx, x0, self.w), table(h, sy, y0, self.h));
        let mut o = Self::new(w, h);
        for k in 0..3 {
            let mut mid = vec![0.; w * self.h];
            for y in 0..self.h {
                let l = &self.p[k][y * self.w..][..self.w];
                for (x, (a, v)) in tx.iter().enumerate() {
                    mid[y * w + x] = v.iter().enumerate().map(|(i, c)| c * l[(a + i as i32).clamp(0, self.w as i32 - 1) as usize]).sum();
                }
            }
            for (y, (a, v)) in ty.iter().enumerate() {
                let out = &mut o.p[k][y * w..][..w];
                for (i, c) in v.iter().enumerate() {
                    let r = (a + i as i32).clamp(0, self.h as i32 - 1) as usize;
                    for (d, s) in out.iter_mut().zip(&mid[r * w..][..w]) {
                        *d += c * s;
                    }
                }
            }
        }
        o
    }
}

#[derive(Clone, Copy, Default, Debug, Serialize)]
pub struct Score {
    /// Likeness of brightness and colour in decibels: higher is closer.
    pub psnr_y: f64,
    pub psnr_c: f64,
    /// Likeness of structure, 1 is identical.
    pub ssim: f64,
    /// Wrong change from one picture to the next, in steps of 255: shimmer, boiling noise, flicker.
    pub unrest: f64,
    /// The same where the true picture stands still.
    pub shimmer: f64,
    /// Fine detail kept, against the truth: 1 is the same amount, less is softer.
    pub detail: f64,
    pub pictures: usize,
}

#[derive(Default, Clone)]
pub struct Sums {
    se: [f64; 3],
    n: f64,
    ssim: f64,
    ssim_n: f64,
    unrest: f64,
    unrest_n: f64,
    still: f64,
    still_n: f64,
    det: [f64; 2],
    pictures: usize,
}

fn ssim(a: &[f32], b: &[f32], w: usize, r: [usize; 4]) -> (f64, f64) {
    let (mut s, mut n) = (0., 0.);
    let (c1, c2) = (6.5025f64, 58.5225f64);
    let mut y = r[1];
    while y + 8 <= r[3] {
        let mut x = r[0];
        while x + 8 <= r[2] {
            let (mut ma, mut mb, mut aa, mut bb, mut ab) = (0f64, 0f64, 0f64, 0f64, 0f64);
            for j in y..y + 8 {
                for i in x..x + 8 {
                    let (p, q) = (a[j * w + i] as f64, b[j * w + i] as f64);
                    ma += p;
                    mb += q;
                    aa += p * p;
                    bb += q * q;
                    ab += p * q;
                }
            }
            let (ma, mb) = (ma / 64., mb / 64.);
            let (va, vb, vab) = (aa / 64. - ma * ma, bb / 64. - mb * mb, ab / 64. - ma * mb);
            s += (2. * ma * mb + c1) * (2. * vab + c2) / ((ma * ma + mb * mb + c1) * (va + vb + c2));
            n += 1.;
            x += 4;
        }
        y += 4;
    }
    (s, n)
}

impl Sums {
    /// Adds one picture; `region` is left, top, right, bottom. The pictures before it judge steadiness.
    pub fn add(&mut self, got: &Pic, truth: &Pic, before: Option<(&Pic, &Pic)>, region: [usize; 4]) {
        let w = got.w;
        for k in 0..3 {
            for y in region[1]..region[3] {
                let (a, b) = (&got.p[k][y * w + region[0]..y * w + region[2]], &truth.p[k][y * w + region[0]..y * w + region[2]]);
                self.se[k] += a.iter().zip(b).map(|(a, b)| ((a - b) * (a - b)) as f64).sum::<f64>();
            }
        }
        self.n += ((region[2] - region[0]) * (region[3] - region[1])) as f64;
        let (s, n) = ssim(&got.p[0], &truth.p[0], w, region);
        self.ssim += s;
        self.ssim_n += n;
        for y in region[1] + 1..region[3] - 1 {
            for x in region[0] + 1..region[2] - 1 {
                let i = y * w + x;
                for (k, p) in [got, truth].into_iter().enumerate() {
                    let p = &p.p[0];
                    let e = 4. * p[i] - p[i - 1] - p[i + 1] - p[i - w] - p[i + w];
                    self.det[k] += (e * e) as f64;
                }
            }
        }
        if let Some((g0, t0)) = before {
            for y in region[1]..region[3] {
                for x in region[0]..region[2] {
                    let i = y * w + x;
                    let (dg, dt) = (got.p[0][i] - g0.p[0][i], truth.p[0][i] - t0.p[0][i]);
                    self.unrest += (dg - dt).abs() as f64;
                    if dt.abs() < 0.75 {
                        self.still += (dg - dt).abs() as f64;
                        self.still_n += 1.;
                    }
                }
            }
            self.unrest_n += ((region[2] - region[0]) * (region[3] - region[1])) as f64;
        }
        self.pictures += 1;
    }
    pub fn join(&mut self, o: &Sums) {
        for k in 0..3 {
            self.se[k] += o.se[k];
        }
        self.n += o.n;
        self.ssim += o.ssim;
        self.ssim_n += o.ssim_n;
        self.unrest += o.unrest;
        self.unrest_n += o.unrest_n;
        self.still += o.still;
        self.still_n += o.still_n;
        self.det[0] += o.det[0];
        self.det[1] += o.det[1];
        self.pictures += o.pictures;
    }
    pub fn score(&self) -> Score {
        let db = |se: f64, n: f64| 10. * (255. * 255. / (se / n.max(1.)).max(1e-9)).log10();
        Score {
            psnr_y: db(self.se[0], self.n),
            psnr_c: db(self.se[1] + self.se[2], 2. * self.n),
            ssim: self.ssim / self.ssim_n.max(1.),
            unrest: self.unrest / self.unrest_n.max(1.),
            shimmer: self.still / self.still_n.max(1.),
            detail: (self.det[0] / self.det[1].max(1e-9)).sqrt(),
            pictures: self.pictures,
        }
    }
}
