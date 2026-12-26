//! From what was found and what the person chose to exactly what happens to every single picture.

use crate::media::Info;
use crate::repair::{Layout, Settings, Stage};
use crate::survey::{Look, Survey};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// Plays everywhere.
    Mp4,
    /// Half the size, for newer devices.
    Small,
    /// Large, for editing.
    Edit,
}

/// The switches a person sees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// How much is done, 0 to 1.5; 1 is the usual amount.
    pub strength: f32,
    /// Every half-picture becomes a picture: 50 or 60 a second instead of 25 or 30.
    pub smooth: bool,
    pub lines: bool,
    pub streaks: bool,
    pub clean: bool,
    pub colour: bool,
    pub light: bool,
    pub camera: bool,
    pub crisp: bool,
    pub trim: bool,
    pub enlarge: bool,
    pub grain: bool,
    /// Hiss, hum, rumble and crackle out of the sound.
    pub sound: bool,
    /// Leave out long stretches of empty tape at the start and the end.
    pub skip_blank: bool,
    /// Picture shape: 0 for what the file says, else width against height.
    pub shape: f32,
    pub kind: Kind,
    /// If the first look got the stripes wrong: Some(top half first).
    pub order: Option<bool>,
}

impl Default for Choices {
    fn default() -> Self {
        Self { strength: 1., smooth: true, lines: true, streaks: true, clean: true, colour: true, light: true, camera: true, crisp: true, trim: true, enlarge: true, grain: true, sound: true, skip_blank: true, shape: 0., kind: Kind::Mp4, order: None }
    }
}

/// How one finished picture is taken out of its repaired one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Source x = m0[0] X + m0[1] Y + m0[2], and the same for y.
    pub m0: [f32; 3],
    pub m1: [f32; 3],
    pub scene: usize,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub layout: Layout,
    pub settings: Settings,
    /// How far the repair goes. Film without stripes and noise has nothing to gain from its neighbours in time.
    pub stage: Stage,
    pub out_w: u32,
    pub out_h: u32,
    /// Finished pictures a second.
    pub rate: (u32, u32),
    /// Repaired pictures for each tape frame, and which of them are kept (every one, or every second).
    pub per_frame: u32,
    pub every: u32,
    pub frames: Vec<Frame>,
    pub looks: Vec<Look>,
    pub strength: f32,
    pub choices: Choices,
    pub hd_colours: bool,
    pub detail: f32,
    /// From analog tape, soft and noisy, and not from a digital camera.
    pub tape: bool,
    /// How much colour is laid back over the shapes in brightness, 0 to 1: only where it is smeared.
    pub tint: f32,
    /// The kept part of the picture, and how much each scene is enlarged to leave room for steadying.
    pub(crate) crop: crate::survey::Crop,
    zooms: Vec<f32>,
    /// How much of the steadying each scene gets, 0 to 1: none where the camera stood on something.
    pub steadied: Vec<f32>,
}

fn bell(v: &[f32], reach: usize, sigma: f32) -> Vec<f32> {
    let n = v.len() as i64;
    let k: Vec<f32> = (0..=reach).map(|i| (-(i as f32 * i as f32) / (2. * sigma * sigma)).exp()).collect();
    (0..n)
        .map(|i| {
            // Mirrored about both ends in place and in height, so that a pan runs on instead of stopping.
            let at = |j: i64| -> f32 {
                if j < 0 {
                    2. * v[0] - v[(-j).min(n - 1) as usize]
                } else if j >= n {
                    2. * v[n as usize - 1] - v[(2 * (n - 1) - j).max(0) as usize]
                } else {
                    v[j as usize]
                }
            };
            let (mut s, mut t) = (0., 0.);
            for (d, w) in k.iter().enumerate() {
                let d = d as i64;
                if d == 0 {
                    s += w * at(i);
                    t += w;
                } else {
                    s += w * (at(i - d) + at(i + d));
                    t += 2. * w;
                }
            }
            s / t
        })
        .collect()
}

impl Choices {
    /// Which part of the tape goes into the film: first frame and how many.
    pub fn part(&self, s: &Survey, hz: f64) -> (u64, u64) {
        if self.skip_blank { s.filled(hz) } else { (0, s.frames) }
    }
}

impl Plan {
    /// How much work a second of this tape is, in units that suit any computer: repairing a sample of the tape costs
    /// about eleven times as much as finishing and writing one of the film.
    pub fn work(&self) -> f64 {
        let hz = self.rate.0 as f64 / self.rate.1 as f64;
        let each = if self.stage == Stage::Whole { 1. } else { 11. };
        hz * (self.every as f64 * self.layout.w as f64 * self.layout.h as f64 * each + self.out_w as f64 * self.out_h as f64) / 1e6
    }

    /// What a film of so many seconds will weigh, roughly, in bytes.
    pub fn weight(&self, seconds: f64, kind: Kind) -> u64 {
        let area = self.out_w as f64 * self.out_h as f64 * self.rate.0 as f64 / self.rate.1 as f64;
        let bits = match (kind, self.tape) {
            (Kind::Mp4, true) => 0.17,
            (Kind::Mp4, false) => 0.28,
            (Kind::Small, true) => 0.10,
            (Kind::Small, false) => 0.20,
            (Kind::Edit, _) => 2.0,
        };
        (seconds * (area * bits + 224000.) / 8.) as u64
    }

    pub fn new(i: &Info, s: &Survey, c: &Choices) -> Self {
        let k = c.strength.clamp(0., 1.5);
        let top_first = c.order.unwrap_or(s.top_first);
        let layout = Layout { w: i.w, h: i.h, pix: i.pix, striped: s.striped, top_first, full_range: i.full_range, pal_dv: i.codec == "dvvideo" && i.h == 576 && i.pix.sy == 2 };
        let per = if s.striped { 2 } else { 1 };
        let settings = Settings {
            noise: s.noise.max(0.002) * if c.clean { 0.35 + 0.65 * k } else { 0.12 },
            colour_noise: s.colour_noise.max(0.002) * if c.clean { 0.35 + 0.65 * k } else { 0.12 },
            // Lines of a film that never was on tape are even.
            uneven: if c.clean && s.tape() && s.uneven * 255. > 0.4 { 0.85 * s.uneven * k.min(1.2) } else { 0. },
            colour_right: if c.colour { s.colour_right } else { 0. },
            colour_down: if c.colour { s.colour_down } else { 0. },
            stain: if c.colour { s.stain.clone() } else { vec![] },
            alone: s.flashes.iter().map(|p| *p as i64).collect(),
            tinted: s.tinted.iter().map(|p| *p as i64).collect(),
            cuts: s.scenes.iter().map(|x| x.first as i64 * per as i64).collect(),
            steady_lines: c.lines && s.striped && s.tape(),
            streaks: if c.streaks && s.tape() { 1. } else { 0. },
            torn: s.torn,
        };
        let quiet = s.noise * 255. < 0.7 && s.colour_noise * 255. < 1.;
        let stage = if !s.striped && !s.tape() && (quiet || !c.clean) { Stage::Whole } else { Stage::Far };
        // The part that is kept, brought to an exact shape.
        let (w, h) = (i.w as f32, i.h as f32);
        let mut crop = s.crop;
        if !c.trim {
            crop = crate::survey::Crop { left: 0., top: 0., right: w, bottom: h };
        }
        // In samples as wide as they are high
        let whole = w * s.shape / h;
        let want = if c.shape > 0. {
            c.shape
        } else {
            // Snap to the shapes that films really have.
            [4. / 3., 16. / 9., 3. / 2.].into_iter().find(|r| (whole / r - 1.).abs() < 0.035).unwrap_or(whole)
        };
        let sar = if c.shape > 0. { s.shape * c.shape / [4. / 3., 16. / 9.].into_iter().find(|r| (whole / r - 1.).abs() < 0.035).unwrap_or(whole) } else { s.shape };
        let (cw, ch) = ((crop.right - crop.left) * sar, crop.bottom - crop.top);
        if cw / ch > want {
            let cut = (cw - ch * want) / sar;
            crop.left += cut / 2.;
            crop.right -= cut / 2.;
        } else {
            let cut = ch - cw / want;
            // Take it from the bottom and top alike, but heads matter more than feet.
            crop.top += cut * 0.4;
            crop.bottom -= cut * 0.6;
        }
        let tall = if !c.enlarge { ((crop.bottom - crop.top) / 2.).round() as u32 * 2 } else { (h as u32).max(1080) };
        let out_h = tall.div_ceil(2) * 2;
        let out_w = ((out_h as f32 * want / 4.).round() as u32) * 4;
        let hz = i.rate.0 as f32 / i.rate.1 as f32;
        let n = s.frames as usize;
        let per_us = per as usize;
        let mut frames = vec![Frame { m0: [0.; 3], m1: [0.; 3], scene: 0 }; n * per_us];
        let mut zooms = vec![1.; s.scenes.len()];
        let mut steadied = vec![0.; s.scenes.len()];
        for (si, sc) in s.scenes.iter().enumerate() {
            let (a, len) = (sc.first as usize, sc.count as usize);
            // Where everything in the picture has drifted to since the scene began
            let mut drift = [vec![0f32; len], vec![0f32; len], vec![0f32; len], vec![0f32; len]];
            for j in 1..len {
                for (q, d) in drift.iter_mut().enumerate() {
                    d[j] = d[j - 1] + s.path[a + j - 1][q];
                }
            }
            let sigma = 0.55 * hz * (0.5 + 0.5 * k);
            let calm: Vec<Vec<f32>> = drift.iter().map(|d| bell(d, (sigma * 2.6) as usize + 1, sigma)).collect();
            let limits = [0.016 * w, 0.016 * h, 0.006, 0.012];
            let mut fix: Vec<Vec<f32>> = (0..4)
                .map(|q| {
                    (0..len)
                        .map(|j| {
                            let d = calm[q][j] - drift[q][j];
                            // Never further than there is picture to spare
                            limits[q] * (d / limits[q]).tanh()
                        })
                        .collect()
                })
                .collect();
            // A camera that stood still, or nearly so, needs no help, and every redrawing costs a little detail.
            let sway = |v: &[f32], size: f32| (v.iter().map(|x| x * x).sum::<f32>() / len.max(1) as f32).sqrt() / size;
            let shaken = sway(&fix[0], w).max(sway(&fix[1], h)).max(sway(&fix[2], 2.)).max(sway(&fix[3], 1.));
            let much = if c.camera && k > 0. { ((shaken - 0.0003) / 0.0004).clamp(0., 1.) } else { 0. };
            // Where a date is written into the picture the camera stays as it was, or the date would swim about instead.
            let mut free = vec![1f32; len];
            for (f, n) in &s.letters {
                let (f, z) = (*f as f32, (f + n) as f32);
                for (j, w) in free.iter_mut().enumerate() {
                    let p = (a + j) as f32;
                    let off = ((f - p).max(p - z) / hz - 0.3).clamp(0., 1.);
                    *w = w.min(off * off * (3. - 2. * off));
                }
            }
            if free.iter().sum::<f32>() < 0.4 * len as f32 {
                free.fill(0.);
            }
            fix.iter_mut().for_each(|f| f.iter_mut().zip(&free).for_each(|(v, w)| *v *= much * w));
            steadied[si] = much * free.iter().sum::<f32>() / len.max(1) as f32;
            // How much picture must be given up at the edges in this scene
            let most = |v: &[f32]| v.iter().fold(0f32, |m, x| m.max(x.abs()));
            let (hw, hh) = ((crop.right - crop.left) / 2., (crop.bottom - crop.top) / 2.);
            let turn = most(&fix[3]);
            let need_x = (most(&fix[0]) + turn * hh / sar.max(0.5) + most(&fix[2]) * hw) / hw;
            let need_y = (most(&fix[1]) + turn * hw * sar + most(&fix[2]) * hh) / hh;
            // The trimmed borders give some room of their own.
            let spare = ((crop.left).min(w - crop.right) / hw).min(crop.top.min(h - crop.bottom) / hh).max(0.) * 0.;
            let need = (need_x.max(need_y) - spare).clamp(0., 0.06);
            let zoom = 1. - need;
            zooms[si] = zoom;
            let (cx, cy) = ((crop.left + crop.right) / 2., (crop.top + crop.bottom) / 2.);
            let sx = (crop.right - crop.left) / out_w as f32 * zoom;
            let sy = (crop.bottom - crop.top) / out_h as f32 * zoom;
            for j in 0..len {
                for q in 0..per_us {
                    let t = q as f32 / per as f32;
                    let g = |v: &Vec<f32>| {
                        if j + 1 < len { v[j] * (1. - t) + v[j + 1] * t } else { v[j] }
                    };
                    let d: Vec<f32> = fix.iter().map(&g).collect();
                    // Output centre stands on the crop centre; then the content is pushed by the fix.
                    // Turning needs true proportions, so x is counted in heights of a sample.
                    let (gr, rot) = (d[2], d[3]);
                    let m0 = [sx * (1. - gr), rot * sy / sar, 0.];
                    let m1 = [-rot * sx * sar, sy * (1. - gr), 0.];
                    let (ox, oy) = (out_w as f32 / 2., out_h as f32 / 2.);
                    let c0 = cx - d[0] - m0[0] * ox - m0[1] * oy;
                    let c1 = cy - d[1] - m1[0] * ox - m1[1] * oy;
                    frames[(a + j) * per_us + q] = Frame { m0: [m0[0], m0[1], c0], m1: [m1[0], m1[1], c1], scene: si };
                }
            }
        }
        let every = if s.striped && !c.smooth { 2 } else { 1 };
        let looks = s
            .scenes
            .iter()
            .map(|x| {
                if !c.light {
                    return Look::default();
                }
                let l = x.look;
                Look { black: l.black * k.min(1.2), white: 1. + (l.white - 1.) * k.min(1.2), gamma: 1. + (l.gamma - 1.) * k, saturation: 1. + (l.saturation - 1.) * k, cast_u: l.cast_u * k, cast_v: l.cast_v * k }
            })
            .collect();
        let hd_colours = i.matrix == "bt709" || (i.h >= 720 && i.matrix != "smpte170m" && i.matrix != "bt470bg");
        Self {
            layout,
            settings,
            stage,
            out_w,
            out_h,
            rate: (i.rate.0 * per / every, i.rate.1),
            per_frame: per,
            every,
            frames,
            looks,
            strength: k,
            choices: c.clone(),
            hd_colours,
            detail: s.detail,
            tape: s.tape(),
            tint: if c.colour { (0.95 * k).min(1.) * ((s.smear - 6.) / 5.).clamp(0., 1.) } else { 0. },
            crop,
            zooms,
            steadied,
        }
    }

    /// Where the picture sits in this scene when the camera's shake is left in.
    pub fn calm(&self, scene: usize) -> ([f32; 3], [f32; 3]) {
        let (c, z) = (&self.crop, self.zooms[scene]);
        let (sx, sy) = ((c.right - c.left) / self.out_w as f32 * z, (c.bottom - c.top) / self.out_h as f32 * z);
        ([sx, 0., (c.left + c.right) / 2. - sx * self.out_w as f32 / 2.], [0., sy, (c.top + c.bottom) / 2. - sy * self.out_h as f32 / 2.])
    }
}

impl Look {
    /// Red, green and blue from the tape's brightness and two colours, as three rows of four numbers.
    pub fn rows(&self, hd: bool) -> [[f32; 4]; 3] {
        let k = 1. / (self.white - self.black).max(0.2);
        let c = k * self.saturation;
        let (kr, kb) = if hd { (0.2126, 0.0722) } else { (0.299, 0.114) };
        let kg = 1. - kr - kb;
        let (ru, rv) = (0., 2. * (1. - kr));
        let (bu, bv) = (2. * (1. - kb), 0.);
        let (gu, gv) = (-kb * 2. * (1. - kb) / kg, -kr * 2. * (1. - kr) / kg);
        [(ru, rv), (gu, gv), (bu, bv)].map(|(u, v)| [k, u * c, v * c, -k * self.black])
    }

    /// The colour cast, which grows with brightness above black: both colours, black, and how much brightness is stretched.
    pub fn cast(&self) -> [f32; 4] {
        [self.cast_u, self.cast_v, self.black, 1. / (self.white - self.black).max(0.2)]
    }
}
