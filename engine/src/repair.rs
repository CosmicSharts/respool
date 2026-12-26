//! The repair itself: tape frames go in, clean whole pictures come out, a few pictures later.

use crate::gpu::{Arg, Batch, Gpu, Kernel, Pic};
use crate::media::Pix;
use crate::ring::Ring;
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;

/// How the raw pictures of a file are laid out.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub w: u32,
    pub h: u32,
    pub pix: Pix,
    pub striped: bool,
    pub top_first: bool,
    pub full_range: bool,
    /// PAL camcorder streams keep the two colours on different lines.
    pub pal_dv: bool,
}

/// What the repair is told to do. All noise figures are the spread of brightness on a scale of 0 to 1.
#[derive(Clone, Debug)]
pub struct Settings {
    pub noise: f32,
    pub colour_noise: f32,
    /// How much lighter or darker whole lines are than the ones around them; 0 leaves them alone.
    pub uneven: f32,
    /// Colour moved left and up by this much, in samples and half-picture lines.
    pub colour_right: f32,
    pub colour_down: f32,
    /// Colour that leaked in along the left edge, taken off again.
    pub stain: Vec<[f32; 2]>,
    /// Picture numbers at which a new scene starts.
    pub cuts: Vec<i64>,
    /// Pictures that no other one can help and that can help no other one, such as those lit by a flash.
    pub alone: Vec<i64>,
    /// Pictures whose colours went astray; they get them from their neighbours.
    pub tinted: Vec<i64>,
    /// Put each line back where it belongs.
    pub steady_lines: bool,
    /// Paint over white and black streaks, 0 to 1.
    pub streaks: f32,
    /// Torn lines at the bottom of each half-picture, which are not to be believed.
    pub torn: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { noise: 0.02, colour_noise: 0.02, uneven: 0., colour_right: 0., colour_down: 0., stain: vec![], cuts: vec![0], alone: vec![], tinted: vec![], steady_lines: true, streaks: 1., torn: 0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Whole,
    Mended,
    Near,
    Far,
}

struct Kernels {
    unpack: Kernel,
    along: Kernel,
    even: Kernel,
    bob: Kernel,
    shrink: Kernel,
    motion: Kernel,
    dense: Kernel,
    carry: Kernel,
    light: Kernel,
    spot: Kernel,
    differ: Kernel,
    fuse: Kernel,
    chain: Kernel,
    predict: Kernel,
    lines: Kernel,
    settle: Kernel,
    mend: Kernel,
}

impl Kernels {
    fn new(g: &Gpu) -> Self {
        Self {
            unpack: g.kernel("unpack"),
            along: g.kernel("along"),
            even: g.kernel("even"),
            bob: g.kernel("bob"),
            shrink: g.kernel("shrink"),
            motion: g.kernel("motion"),
            dense: g.kernel("dense"),
            carry: g.kernel("carry"),
            light: g.kernel("light"),
            spot: g.kernel("spot"),
            differ: g.kernel("differ"),
            fuse: g.kernel("fuse"),
            chain: g.kernel("chain"),
            predict: g.kernel("predict"),
            lines: g.kernel("lines"),
            settle: g.kernel("settle"),
            mend: g.kernel("mend"),
        }
    }
}

const NEAR: [i64; 4] = [-1, 1, -2, 2];
const FAR: [i64; 4] = [-3, 3, -6, 6];
/// Places for how far lines were pushed, and the most lines in each.
const PUSHED: i64 = 24;
const LINES: u64 = 640;

pub struct Repair {
    pub gpu: Arc<Gpu>,
    pub layout: Layout,
    pub settings: Settings,
    k: Kernels,
    raw: Vec<wgpu::Buffer>,
    levels: Vec<(u32, u32)>,
    /// Half-pictures as they came, and the mean brightness along their lines, while these are evened out.
    bare: Pic,
    along: Pic,
    half: Ring,
    whole: Ring,
    small: Vec<Ring>,
    /// Movement to the four nearest pictures, to those three away, and to those six away.
    flow: Ring,
    three: Ring,
    six: Ring,
    fixed: Ring,
    near: Ring,
    far: Ring,
    said: Pic,
    spots: Pic,
    mended: Pic,
    found: wgpu::Buffer,
    /// Lines that are better taken from the neighbours whole.
    ripped: wgpu::Buffer,
    /// How far each line of a half-picture was pushed: in all, and the slow part alone.
    moved: wgpu::Buffer,
    carried: Pic,
    light: Pic,
    differ: Pic,
    grids: Vec<[Pic; 2]>,
    /// Pictures in one tape frame.
    n: i64,
    /// Number of half-pictures (or pictures) in all, once known.
    pub total: i64,
    /// Number of the first picture that was fed.
    from: i64,
    t: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Unpack {
    w: u32,
    h: u32,
    step: u32,
    wide: u32,
    off_u: u32,
    off_v: u32,
    cw: u32,
    ch: u32,
    y0: f32,
    ky: f32,
    c0: f32,
    kc: f32,
    csx: f32,
    cox: f32,
    csy: f32,
    /// Spots of the stained edge for each sample, or 0 where the edge is clean
    spot: f32,
    /// First line, where the two colours sit, layer to write.
    part: [[f32; 4]; 2],
    stain: [[f32; 2]; crate::stain::SPOTS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Motion {
    w: u32,
    h: u32,
    gw: u32,
    gh: u32,
    pw: u32,
    ph: u32,
    iw: f32,
    ih: f32,
    noise: f32,
    same: u32,
    reach: i32,
    turns: u32,
    pull: f32,
    /// Movements closer together than this count as one.
    close: f32,
    /// What a guess is multiplied by.
    grow: f32,
    pad: u32,
    pair: [[u32; 4]; 8],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Predict {
    a: [u32; 4],
    b: [f32; 4],
    part: [PredictPart; 2],
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PredictPart {
    near: [u32; 4],
    on: [f32; 4],
    rest: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Carry {
    w: u32,
    h: u32,
    iw: f32,
    ih: f32,
    bent: [u32; 4],
    pair: [CarryPair; 8],
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct CarryPair {
    there: u32,
    flow: u32,
    on: u32,
    far: u32,
    first: u32,
    first_there: u32,
    moved: u32,
    moved_there: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Fuse {
    w: u32,
    h: u32,
    iw: f32,
    ih: f32,
    trust: [f32; 4],
    noise: f32,
    ease: f32,
    slack: f32,
    counted: f32,
    part: [[u32; 4]; 2],
}

/// A row of four settings followed by any number of others, whole numbers and fractions as they come.
#[repr(C)]
#[derive(Clone, Copy)]
struct Mixed<const N: usize>([[u32; 4]; N]);
unsafe impl<const N: usize> Pod for Mixed<N> {}
unsafe impl<const N: usize> Zeroable for Mixed<N> {}

fn f(v: f32) -> u32 {
    v.to_bits()
}

/// Where the colour sits, in colour lines of this half-picture for each of its brightness lines, and where it starts.
fn colour_lines(l: &Layout, first: u32) -> (f32, f32, f32) {
    match (l.pix.sy, l.striped) {
        (1, _) => (1., 0., 0.),
        (2, false) => (0.5, -0.25, -0.25),
        (2, true) if l.pal_dv => (0.5, -0.5, 0.),
        (2, true) => {
            let o = if first == 0 { -0.125 } else { -0.375 };
            (0.5, o, o)
        }
        (s, false) => (1. / s as f32, 0.5 / s as f32 - 0.5, 0.5 / s as f32 - 0.5),
        (s, true) => (1. / s as f32, 0., 0.),
    }
}

/// Settings for laying out both half-pictures (or a whole one) from raw bytes, with the colour moved back in place.
/// `parts` holds the first line of each and the layer it goes to.
pub fn unpack_settings(l: &Layout, parts: [(u32, u32); 2], right: f32, down: f32, stain: &[[f32; 2]]) -> impl Pod + use<> {
    let (cw, ch) = l.pix.colour_size(l.w, l.h);
    let top = (1u32 << (l.pix.bits - 8)) as f32;
    let (y0, ky, c0, kc) = if l.full_range { (0., 255., 128., 255.) } else { (16., 219., 128., 224.) };
    let csy = colour_lines(l, 0).0;
    Unpack {
        w: l.w,
        h: l.h,
        step: if l.striped { 2 } else { 1 },
        wide: (l.pix.bits > 8) as u32,
        off_u: l.w * l.h,
        off_v: l.w * l.h + cw * ch,
        cw,
        ch,
        y0: y0 * top,
        ky: 1. / (ky * top),
        c0: c0 * top,
        kc: 1. / (kc * top),
        csx: 1. / l.pix.sx as f32,
        cox: right / l.pix.sx as f32,
        csy,
        spot: if stain.is_empty() { 0. } else { 360. / l.w as f32 },
        part: parts.map(|(first, layer)| {
            let (_, u, v) = colour_lines(l, first);
            [first as f32, u + down * csy, v + down * csy, layer as f32]
        }),
        stain: std::array::from_fn(|k| stain.get(k).copied().unwrap_or_default()),
    }
}

/// Sends raw bytes to the graphics chip, whatever their number.
pub fn upload(g: &Gpu, to: &wgpu::Buffer, f: &[u8]) {
    let n = f.len() / 4 * 4;
    g.queue.write_buffer(to, 0, &f[..n]);
    if n < f.len() {
        let mut tail = [0u8; 4];
        tail[..f.len() - n].copy_from_slice(&f[n..]);
        g.queue.write_buffer(to, n as u64, &tail);
    }
}

impl Repair {
    /// `upto` is the furthest step that will ever be asked for.
    pub fn new(gpu: Arc<Gpu>, layout: Layout, settings: Settings, upto: Stage) -> Self {
        let (w, h) = (layout.w, layout.h);
        // Film that goes straight through needs no room for its neighbours.
        let bare = upto == Stage::Whole;
        let mut levels = vec![];
        let (mut a, mut b) = (w.div_ceil(2), h.div_ceil(2));
        loop {
            levels.push((a, b));
            if a <= 60 || levels.len() == 7 {
                break;
            }
            (a, b) = (a.div_ceil(2), b.div_ceil(2));
        }
        let g = &*gpu;
        let ring = |n: usize, per: u32, w: u32, h: u32| Ring::new(g, n, per, w, h);
        let hh = if layout.striped { h / 2 } else { h };
        let of = |need: bool, w: u32, h: u32| if need { (w, h) } else { (1, 1) };
        let (fw, fh) = of(!bare, w, h);
        let (sw, sh) = of(!bare, w, hh);
        let (hw, hhh) = of(!bare, levels[0].0, levels[0].1);
        let (aw, ah) = of(layout.striped, w, hh);
        let (ew, eh) = of(settings.uneven > 0., w, hh);
        let n = if layout.striped { 2 } else { 1 };
        Self {
            k: Kernels::new(g),
            raw: (0..4).map(|_| g.buffer(layout.pix.bytes(w, h) as u64 + 8, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST)).collect(),
            bare: g.pics(ew, eh, n),
            along: g.pics(ew, eh, n),
            half: ring(6, 1, aw, ah),
            whole: ring(8, 1, w, h),
            small: levels.iter().map(|l| of(!bare, l.0, l.1)).map(|l| ring(8, 1, l.0, l.1)).collect(),
            flow: ring(8, 4, hw, hhh),
            three: ring(16, 2, hw, hhh),
            six: ring(2, 2, hw, hhh),
            fixed: ring(8, 1, fw, fh),
            said: g.pics(sw, sh, 2 * n),
            spots: g.pics(sw, sh, n),
            mended: g.pics(sw, sh, n),
            found: g.buffer(16 * LINES * 4, wgpu::BufferUsages::STORAGE),
            ripped: g.buffer(4 * LINES * 2, wgpu::BufferUsages::STORAGE),
            moved: g.buffer(8 * LINES * PUSHED as u64, wgpu::BufferUsages::STORAGE),
            near: ring(16, 1, fw, fh),
            far: ring(2, 1, fw, fh),
            carried: g.pics(fw, fh, 4 * n),
            light: g.pics(fw.div_ceil(8), fh.div_ceil(8), 2 * n),
            differ: g.pics(fw, fh, 3 * n),
            grids: levels.iter().map(|l| std::array::from_fn(|_| g.pics(l.0.div_ceil(4), l.1.div_ceil(4), 4 * n))).collect(),
            levels,
            n: n as i64,
            total: i64::MAX,
            from: 0,
            t: 0,
            layout,
            settings,
            gpu,
        }
    }

    /// Begins in the middle of a film: the next frame fed holds picture `p`.
    pub fn start_at(&mut self, p: i64) {
        self.from = p;
        self.t = p;
    }

    /// Which scene a picture belongs to.
    fn scene(&self, p: i64) -> usize {
        self.settings.cuts.partition_point(|c| *c <= p)
    }
    fn joined(&self, p: i64, q: i64) -> bool {
        let alone = |p: i64| self.settings.alone.binary_search(&p).is_ok();
        q >= self.from && q < self.total && self.scene(p) == self.scene(q) && !alone(p) && !alone(q)
    }
    /// Whether picture `p` can be joined with the one `d` away. Three and six away are reached over the ones between.
    fn reach(&self, p: i64, d: i64) -> bool {
        let one = d.signum();
        match d.abs() {
            3 => self.joined(p, p + one) && self.joined(p + one, p + d),
            6 => self.reach(p, 3 * one) && self.reach(p + 3 * one, 3 * one),
            _ => self.joined(p, p + d),
        }
    }
    /// Something for each of the pictures that are worked on together.
    fn both<T: Default + Copy>(&self, mut f: impl FnMut(i64) -> T) -> [T; 2] {
        std::array::from_fn(|i| if (i as i64) < self.n { f(i as i64) } else { T::default() })
    }
    /// Something for each of them and each of its four neighbours.
    fn eight<T: Default + Copy>(&self, mut f: impl FnMut(i64, usize) -> T) -> [T; 8] {
        std::array::from_fn(|i| if (i as i64) < 4 * self.n { f(i as i64 / 4, i % 4) } else { T::default() })
    }

    /// Whether the top line of half-picture `p` belongs to it (0) or to the other one (1).
    fn first_line(&self, p: i64) -> u32 {
        if self.layout.striped { (p.rem_euclid(2) == 1) as u32 ^ (!self.layout.top_first) as u32 } else { 0 }
    }
    fn pushed(p: i64) -> u32 {
        p.rem_euclid(PUSHED) as u32
    }

    fn bob(k: &Kernel, l: &Layout, noise: f32, quick: bool, b: &mut Batch, from: &Pic, to: &Pic, part: [[u32; 4]; 2]) {
        b.run_deep(k, &Mixed([[l.w, l.h, f(noise), quick as u32], part[0], part[1]]), &[Arg::Pic(from), Arg::Pic(to)], l.w, l.h / 2, 2);
    }

    /// The pictures as they were filmed: half ones on striped tape, else whole ones.
    fn filmed(&self) -> &Ring {
        if self.layout.striped { &self.half } else { &self.whole }
    }

    /// Lays one raw frame out as its two half-pictures (or one whole one). `p` is the number of the first.
    fn unpack(&mut self, b: &mut Batch, raw: usize, p: i64, upto: Stage) {
        let l = self.layout;
        let n = self.n as u32;
        let wholes: Vec<u32> = (p..p + self.n).map(|q| self.whole.put(q)).collect();
        let (right, down, uneven) = (self.settings.colour_right, self.settings.colour_down, self.settings.uneven);
        let layers: Vec<u32> = if l.striped { (p..p + self.n).map(|q| self.half.put(q)).collect() } else { wholes.clone() };
        let (to, lines) = if l.striped { (&self.half.all, l.h / 2) } else { (&self.whole.all, l.h) };
        let part = self.both(|i| (self.first_line(p + i), if uneven > 0. { i as u32 } else { layers[i as usize] }));
        b.run_deep(&self.k.unpack, &unpack_settings(&l, part, right, down, &self.settings.stain), &[Arg::Buf(&self.raw[raw]), Arg::Pic(if uneven > 0. { &self.bare } else { to })], l.w, lines, n);
        if uneven > 0. {
            b.run_deep(&self.k.along, &[l.w, lines, 0, 0], &[Arg::Pic(&self.bare), Arg::Pic(&self.along)], l.w, lines, n);
            let part = self.both(|i| [layers[i as usize], 0, 0, 0]);
            b.run_deep(&self.k.even, &Mixed([[l.w, lines, f(uneven), 0], part[0], part[1]]), &[Arg::Pic(&self.bare), Arg::Pic(&self.along), Arg::Pic(to)], l.w, lines, n);
        }
        if l.striped {
            let halves = &layers;
            let part = self.both(|i| [self.first_line(p + i), halves[i as usize], wholes[i as usize], 0]);
            // A plain guess at the missing lines is good enough for finding movement; the careful one comes after the lines are mended.
            Self::bob(&self.k.bob, &l, self.settings.noise, true, b, &self.half.all, &self.whole.all, part);
        }
        if upto == Stage::Whole {
            return;
        }
        for i in 0..self.levels.len() {
            let to: Vec<u32> = (p..p + self.n).map(|q| self.small[i].put(q)).collect();
            let big = if i == 0 { &self.whole } else { &self.small[i - 1] };
            let part = self.both(|k| [big.at(p + k), to[k as usize], 0, 0]);
            let small = &self.small[i].all;
            b.run_deep(&self.k.shrink, &Mixed([[small.w, small.h, f(1. / big.all.w as f32), f(1. / big.all.h as f32)], part[0], part[1]]), &[Arg::Pic(&big.all), Arg::Pic(small), Arg::Smooth], small.w, small.h, n);
        }
    }

    /// Finds how everything moves from the pictures at `p` to their four neighbours.
    /// The ones two away are searched for: on striped film they were filmed on the same lines. The ones next door start from half of that.
    fn movement(&mut self, b: &mut Batch, p: i64) {
        let noise = self.settings.noise * 0.45;
        let n = self.n as usize;
        let deep = 4 * self.n as u32;
        let on = self.eight(|i, k| self.joined(p + i, p + i + NEAR[k]) as u32);
        let mut prev: Option<&Pic> = None;
        for i in (0..self.levels.len()).rev() {
            let (w, h) = self.levels[i];
            let grid = &self.grids[i];
            let small = &self.small[i];
            let (gw, gh) = (grid[0].w, grid[0].h);
            // Which neighbours are asked together, and where each finds its guesses.
            let ask = |kinds: &[usize], half: bool| {
                let mut v = [[0u32; 4]; 8];
                for z in 0..kinds.len() * n {
                    let (j, k) = (z / kinds.len(), kinds[z % kinds.len()]);
                    let at = (4 * j + k) as u32;
                    if on[at as usize] == 1 {
                        v[z] = [small.at(p + j as i64), small.at(p + j as i64 + NEAR[k]), at + 1, if half { at + 2 } else { at }];
                    }
                }
                v
            };
            let base = Motion { w, h, gw, gh, pw: 0, ph: 0, iw: 1. / w as f32, ih: 1. / h as f32, noise: noise * [1., 0.6, 0.4, 0.3, 0.2, 0.2, 0.2][i], same: 0, reach: 0, turns: 1, pull: 0.25, close: 0.06, grow: 2., pad: 0, pair: ask(&[2, 3], false) };
            let s = match prev {
                None => Motion { reach: 4, ..base },
                Some(p) => Motion { pw: p.w, ph: p.h, ..base },
            };
            let mut go = |s: &Motion, from: &Pic, to: &Pic| b.run_deep(&self.k.motion, s, &[Arg::Pic(&small.all), Arg::Pic(&small.all), Arg::Pic(from), Arg::Pic(to), Arg::Smooth], gw, gh, 2 * n as u32);
            go(&s, prev.unwrap_or(&grid[1]), &grid[0]);
            // Patches look at what their neighbours found.
            let s = Motion { pw: gw, ph: gh, same: 1, grow: 1., ..base };
            go(&s, &grid[0], &grid[1]);
            prev = Some(&grid[1]);
            if i == 0 {
                go(&Motion { turns: 2, grow: 0.5, pair: ask(&[0, 1], true), ..s }, &grid[1], &grid[0]);
            }
        }
        let (w, h) = self.levels[0];
        let to: Vec<u32> = (p..p + self.n).map(|q| self.flow.put(q)).collect();
        let small = &self.small[0];
        let [next, away] = &self.grids[0];
        let pair = self.eight(|j, k| {
            let on = on[(4 * j) as usize + k];
            let here = small.at(p + j);
            [here, if on == 1 { small.at(p + j + NEAR[k]) } else { here }, on, to[j as usize] + k as u32]
        });
        let mut s = [[0u32; 4]; 10];
        s[0] = [w, h, away.w, away.h];
        s[1] = [f(1. / w as f32), f(1. / h as f32), f(noise), 0];
        s[2..].copy_from_slice(&pair);
        b.run_deep(&self.k.dense, &Mixed(s), &[Arg::Pic(&small.all), Arg::Pic(next), Arg::Pic(away), Arg::Pic(&self.flow.all), Arg::Smooth], w, h, deep);
    }

    /// Puts the lines of the pictures at `p` back in place and paints over their streaks, with the neighbours as witnesses.
    fn repair_lines(&mut self, b: &mut Batch, p: i64) {
        let l = self.layout;
        let (w, h, n) = (l.w, l.h, self.n as u32);
        let step = n;
        let lines = h / step;
        let noise = self.settings.noise;
        let on = self.both(|i| std::array::from_fn::<f32, 4, _>(|k| self.joined(p + i, p + i + NEAR[k]) as u32 as f32));
        let s = Predict {
            a: [w, h, step, f(noise)],
            b: [1. / w as f32, 1. / h as f32, 0., 0.],
            part: std::array::from_fn(|i| {
                if i as u32 >= n {
                    return PredictPart::zeroed();
                }
                let q = p + i as i64;
                PredictPart { near: std::array::from_fn(|k| if on[i][k] > 0. { self.whole.at(q + NEAR[k]) } else { self.whole.at(q) }), on: on[i], rest: [self.flow.at(q), self.first_line(q), 0, 0] }
            }),
        };
        b.run_deep(&self.k.predict, &s, &[Arg::Pic(&self.whole.all), Arg::Pic(&self.flow.all), Arg::Pic(&self.said), Arg::Smooth], w, lines, n);
        let steady = self.settings.steady_lines && l.striped && lines as u64 <= LINES;
        if steady {
            let part = self.both(|i| [f(self.filmed().at(p + i) as f32), f(self.flow.at(p + i) as f32), f(on[i as usize][0] * on[i as usize][1]), f(on[i as usize][2] * on[i as usize][3])]);
            b.run_deep(&self.k.lines, &Mixed([[w, h, lines, 14], [f(noise), n, 0, 0], part[0], part[1]]), &[Arg::Pic(&self.filmed().all), Arg::Pic(&self.said), Arg::Pic(&self.flow.all), Arg::Buf(&self.found)], lines, n, 1);
        }
        let part = self.both(|i| [(steady && on[i as usize].iter().any(|v| *v > 0.)) as u32, Self::pushed(p + i), 0, 0]);
        b.run_deep(&self.k.settle, &Mixed([[lines, f(noise), f(8.), 0], part[0], part[1]]), &[Arg::Buf(&self.found), Arg::Buf(&self.moved), Arg::Buf(&self.ripped)], n, 1, 1);
        let fixed: Vec<u32> = (p..p + self.n).map(|q| self.fixed.put(q)).collect();
        let tinted = self.both(|i| (self.settings.tinted.binary_search(&(p + i)).is_ok() && on[i as usize].iter().any(|v| *v > 0.)) as u32);
        let part = self.both(|i| [self.filmed().at(p + i), Self::pushed(p + i), if l.striped { i as u32 } else { fixed[0] }, tinted[i as usize]]);
        let c = &self.settings;
        if c.streaks > 0. {
            b.run_deep(&self.k.spot, &Mixed([[w, lines, f(noise), n], part[0], part[1]]), &[Arg::Pic(&self.filmed().all), Arg::Pic(&self.said), Arg::Buf(&self.moved), Arg::Pic(&self.spots)], w, lines, n);
        }
        let s = Mixed([[w, lines, f(c.colour_right), c.torn], [f(c.streaks), f(c.colour_down), f(1. / w as f32), f(1. / lines as f32)], part[0], part[1]]);
        b.run_deep(&self.k.mend, &s, &[Arg::Pic(&self.filmed().all), Arg::Pic(&self.said), Arg::Buf(&self.moved), Arg::Pic(if l.striped { &self.mended } else { &self.fixed.all }), Arg::Pic(&self.spots), Arg::Smooth, Arg::Buf(&self.ripped)], w, lines, n);
        if l.striped {
            let part = self.both(|i| [self.first_line(p + i), i as u32, fixed[i as usize], 0]);
            Self::bob(&self.k.bob, &l, noise, false, b, &self.mended, &self.fixed.all, part);
        }
    }

    /// Movement over three or six pictures, by following two shorter ones.
    fn chain(&mut self, b: &mut Batch, p: i64, far: bool) {
        let (w, h) = self.levels[0];
        let d = if far { 6 } else { 3 };
        let to: Vec<u32> = (p..p + self.n).map(|q| if far { self.six.put(q) } else { self.three.put(q) }).collect();
        let mut s = [[0u32; 4]; 5];
        s[0] = [w, h, f(1. / self.layout.w as f32), f(1. / self.layout.h as f32)];
        for z in 0..2 * self.n as usize {
            let (i, back) = (z / 2, z % 2 == 0);
            let q = p + i as i64;
            let one = if back { -1 } else { 1 };
            if !self.reach(q, one * d) {
                continue;
            }
            let k = z % 2; // the first of each kind looks back, the second ahead
            let (x, y) = if far { (self.three.at(q) + k as u32, self.three.at(q + 3 * one) + k as u32) } else { (self.flow.at(q) + k as u32, self.flow.at(q + one) + 2 + k as u32) };
            s[1 + z] = [x, y, to[i] + k as u32, 1];
        }
        let (from, out) = if far { (&self.three.all, &self.six.all) } else { (&self.flow.all, &self.three.all) };
        b.run_deep(&self.k.chain, &Mixed(s), &[Arg::Pic(from), Arg::Pic(out), Arg::Smooth], w, h, 2 * self.n as u32);
    }

    /// Joins the pictures at `p` with their neighbours at the given distances.
    fn join(&mut self, b: &mut Batch, p: i64, far: bool) {
        let (w, h, n) = (self.layout.w, self.layout.h, self.n as u32);
        let (iw, ih) = (1. / w as f32, 1. / h as f32);
        let steps = if far { FAR } else { NEAR };
        let to: Vec<u32> = (p..p + self.n).map(|q| if far { self.far.put(q) } else { self.near.put(q) }).collect();
        let source = if far { &self.near } else { &self.fixed };
        let pair = self.eight(|i, k| {
            let q = p + i;
            let r = q + steps[k];
            if !self.reach(q, steps[k]) {
                return CarryPair::default();
            }
            let flow = match (far, k) {
                (false, _) => self.flow.at(q) + k as u32,
                (true, 0 | 1) => self.three.at(q) + k as u32,
                (true, _) => self.six.at(q) + k as u32 - 2,
            };
            CarryPair { there: source.at(r), flow, on: 1, far: (far && k > 1) as u32, first: self.first_line(q), first_there: self.first_line(r), moved: Self::pushed(q), moved_there: Self::pushed(r) }
        });
        let s = Carry { w, h, iw, ih, bent: [(self.layout.striped && self.settings.steady_lines) as u32, 0, 0, 0], pair };
        let (one, two) = if far { (&self.three.all, &self.six.all) } else { (&self.flow.all, &self.flow.all) };
        b.run_deep(&self.k.carry, &s, &[Arg::Pic(&source.all), Arg::Pic(one), Arg::Pic(two), Arg::Pic(&self.carried), Arg::Smooth, Arg::Buf(&self.moved)], w, h, 4 * n);
        let (ny, nc) = (self.settings.noise, self.settings.colour_noise);
        let part = self.both(|i| [source.at(p + i), to[i as usize], n, 0]);
        let (lw, lh) = (self.light.w, self.light.h);
        b.run_deep(&self.k.light, &Mixed([[lw, lh, f(iw), f(ih)], [f(ny.max(0.002)), n, 0, 0], part[0], part[1]]), &[Arg::Pic(&source.all), Arg::Pic(&self.carried), Arg::Pic(&self.light), Arg::Smooth], lw, lh, n);
        let s = Mixed([[w, h, f(iw), f(ih)], [f(ny.max(0.002)), f(nc.max(0.003)), n, 0], part[0], part[1]]);
        b.run_deep(&self.k.differ, &s, &[Arg::Pic(&source.all), Arg::Pic(&self.carried), Arg::Pic(&self.differ), Arg::Smooth, Arg::Pic(&self.light)], w, h, n);
        let s = Fuse { w, h, iw, ih, trust: if far { [1., 1., 0.9, 0.9] } else { [1., 1., 0.95, 0.95] }, noise: ny.max(0.002), ease: 0.9, slack: 0.3, counted: far as u32 as f32, part };
        let out = if far { &self.far.all } else { &self.near.all };
        b.run_deep(&self.k.fuse, &s, &[Arg::Pic(&source.all), Arg::Pic(&self.carried), Arg::Pic(&self.differ), Arg::Pic(out), Arg::Smooth, Arg::Pic(&self.light)], w, h, n);
    }

    /// How many pictures later each step can run.
    pub fn delay(stage: Stage) -> i64 {
        match stage {
            Stage::Whole => 0,
            Stage::Mended => 2,
            Stage::Near => 4,
            Stage::Far => 10,
        }
    }

    /// Takes one tape frame (or `None` once the film has ended) and calls `done` for each picture that is ready.
    /// Both halves of a frame go through every step together: the chip is far quicker with one large task than with two small ones.
    pub fn step(&mut self, frame: Option<&[u8]>, upto: Stage, mut done: impl FnMut(&Gpu, &mut Batch, i64, &Pic)) -> wgpu::SubmissionIndex {
        let gpu = self.gpu.clone();
        let mut b = gpu.batch();
        let (t, n) = (self.t, self.n);
        self.t += n;
        if let Some(f) = frame {
            let r = (t / n) as usize % self.raw.len();
            upload(&gpu, &self.raw[r], f);
            self.unpack(&mut b, r, t, upto);
        }
        let ok = |p: i64, s: &Self| p >= s.from && p + n <= s.total;
        // Each step needs pictures that lie ahead of its own; `far` and `late` count back to the ones it can do now.
        let all = |p: i64| p..p + n;
        if upto == Stage::Whole {
            if ok(t, self) {
                all(t).for_each(|q| done(&gpu, &mut b, q, self.whole.get(q)));
            }
            return b.submit();
        }
        let p = t - 2;
        if ok(p, self) {
            self.movement(&mut b, p);
            self.repair_lines(&mut b, p);
            if upto == Stage::Mended {
                all(p).for_each(|q| done(&gpu, &mut b, q, self.fixed.get(q)));
            }
        }
        if upto == Stage::Mended {
            return b.submit();
        }
        let p = t - 4;
        if ok(p, self) {
            self.join(&mut b, p, false);
            if upto == Stage::Near {
                all(p).for_each(|q| done(&gpu, &mut b, q, self.near.get(q)));
            }
        }
        if upto == Stage::Near {
            return b.submit();
        }
        if ok(p, self) {
            self.chain(&mut b, p, false);
        }
        let p = t - 10;
        if ok(p, self) {
            self.chain(&mut b, p, true);
            self.join(&mut b, p, true);
            all(p).for_each(|q| done(&gpu, &mut b, q, self.far.get(q)));
        }
        b.submit()
    }

    /// Whether everything that was fed has come out.
    pub fn over(&self) -> bool {
        self.total != i64::MAX && self.t >= self.total + 14
    }

    /// Frames still to be pushed as `None` after the last real one, so that everything comes out.
    pub fn tail(&self) -> i64 {
        if self.layout.striped { 7 } else { 12 }
    }
}
