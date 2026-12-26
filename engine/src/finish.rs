//! From a repaired picture at tape size to the finished one, ready for a film file or the screen.

use crate::gpu::{Arg, Batch, Gpu, Kernel, Pic};
use crate::plan::Plan;
use bytemuck::{Pod, Zeroable};

pub struct Finish {
    tint_across: Kernel,
    tint_fit: Kernel,
    soften: Kernel,
    clean: Kernel,
    edges: Kernel,
    enlarge: Kernel,
    finish: Kernel,
    show: Kernel,
    a: Pic,
    b: Pic,
    c: Pic,
    d: Pic,
    /// How well colour goes with brightness at each spot
    sure: Pic,
    cleaned: Pic,
    edge: Pic,
    big: Pic,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Last {
    w: u32,
    h: u32,
    deep: u32,
    seed: u32,
    crisp: f32,
    wide: f32,
    core: f32,
    grain: f32,
    rows: [[f32; 4]; 3],
    gamma: f32,
    knee: f32,
    pad: [f32; 2],
    /// Colour cast in both colours, black, and how much brightness is stretched.
    cast: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Enlarge {
    w: u32,
    h: u32,
    sw: f32,
    sh: f32,
    m0: [f32; 4],
    m1: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Clean {
    w: u32,
    h: u32,
    iw: f32,
    ih: f32,
    noise: f32,
    strength: f32,
    tint: f32,
    halo: f32,
    crisp: f32,
    pad: [f32; 3],
}

fn f(v: f32) -> u32 {
    v.to_bits()
}

impl Finish {
    pub fn new(g: &Gpu, p: &Plan) -> Self {
        let (w, h) = (p.layout.w, p.layout.h);
        let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
        Self {
            tint_across: g.kernel("tint_across"),
            tint_fit: g.kernel("tint_fit"),
            soften: g.kernel("soften"),
            clean: g.kernel("clean"),
            edges: g.kernel("edges"),
            enlarge: g.kernel("enlarge"),
            finish: g.kernel("finish"),
            show: g.kernel("show"),
            a: g.pic(hw, hh),
            b: g.pic(hw, hh),
            c: g.pic(hw, hh),
            d: g.pic(hw, hh),
            sure: g.pic(hw, hh),
            cleaned: g.pic(w, h),
            edge: g.pic(w, h),
            big: g.pic(p.out_w, p.out_h),
        }
    }

    /// The repaired picture with its colour laid straight and its last noise taken off, still at tape size.
    pub fn clean(&self, b: &mut Batch, p: &Plan, pic: &Pic) -> &Pic {
        let (w, h) = (pic.w, pic.h);
        let (hw, hh) = (self.a.w, self.a.h);
        let (iw, ih) = (1. / w as f32, 1. / h as f32);
        let k = if p.choices.clean && p.stage != crate::repair::Stage::Whole { p.strength } else { 0. };
        let tape = p.detail < 0.6;
        let reach = if tape { 7 } else { 3 };
        if p.tint > 0. {
            let s = [hw, hh, f(iw), f(ih), reach, f(0.02 + p.settings.noise), 0, 0u32];
            b.run(&self.tint_across, &s, &[Arg::Pic(pic), Arg::Pic(&self.a), Arg::Pic(&self.b), Arg::Smooth], hw, hh);
            let s = [hw, hh, f(iw), f(ih), if tape { 4 } else { 2 }, f(0.02 + p.settings.noise), f(0.006 + 0.7 * p.settings.colour_noise), 0u32];
            b.run(&self.tint_fit, &s, &[Arg::Pic(&self.a), Arg::Pic(&self.b), Arg::Pic(&self.c), Arg::Pic(&self.sure)], hw, hh);
            b.run(&self.soften, &[hw, hh, 1, 0, if tape { 4 } else { 2 }, 0, 0, 0u32], &[Arg::Pic(&self.c), Arg::Pic(&self.d)], hw, hh);
            b.run(&self.soften, &[hw, hh, 0, 1, 2, 0, 0, 0u32], &[Arg::Pic(&self.d), Arg::Pic(&self.c)], hw, hh);
        }
        let s = Clean { w, h, iw, ih, noise: p.settings.noise, strength: 1.1 * k, tint: p.tint, halo: 0., crisp: 0., pad: [0.; 3] };
        b.run(&self.clean, &s, &[Arg::Pic(pic), Arg::Pic(&self.c), Arg::Pic(&self.cleaned), Arg::Smooth, Arg::Pic(&self.sure)], w, h);
        &self.cleaned
    }

    fn enlarge(&self, b: &mut Batch, p: &Plan, n: usize, pic: &Pic) {
        b.run(&self.edges, &[pic.w, pic.h, 0, 0u32], &[Arg::Pic(pic), Arg::Pic(&self.edge)], pic.w, pic.h);
        let fr = &p.frames[n.min(p.frames.len() - 1)];
        let s = Enlarge { w: p.out_w, h: p.out_h, sw: pic.w as f32, sh: pic.h as f32, m0: [fr.m0[0], fr.m0[1], fr.m0[2], plain_lens(p)], m1: [fr.m1[0], fr.m1[1], fr.m1[2], 0.] };
        b.run(&self.enlarge, &s, &[Arg::Pic(pic), Arg::Pic(&self.edge), Arg::Pic(&self.big), Arg::Smooth], p.out_w, p.out_h);
    }

    fn last(&self, p: &Plan, n: usize, deep: bool) -> Last {
        let look = p.looks[p.frames[n.min(p.frames.len() - 1)].scene];
        let k = if p.choices.crisp { p.strength } else { 0. };
        // Soft tapes get more help over a wider reach; sharp sources hardly any.
        let soft = ((0.9 - p.detail) / 0.6).clamp(0.15, 1.);
        // Enlarging makes soft. A sharp picture that keeps its size is left as it is.
        let larger = (p.out_h as f32 / p.layout.h as f32 - 1.).clamp(0., 1.);
        let need = if p.tape { larger.max((soft - 0.15) / 0.85) } else { larger };
        // Light that is not changed needs no soft shoulder at the top either.
        let same = look == crate::survey::Look::default();
        // Grain is there to stand in for the noise that was taken out. A clean picture gets none.
        let had = ((p.settings.noise * 255. - 0.6) / 1.4).clamp(0., 1.);
        Last {
            w: p.out_w,
            h: p.out_h,
            deep: deep as u32,
            seed: n as u32,
            crisp: 0.55 * k * need,
            wide: 0.75 * k * soft * need,
            core: 0.006 + 0.5 * p.settings.noise,
            grain: if p.choices.grain { 0.011 * had } else { 0. },
            rows: look.rows(p.hd_colours),
            gamma: look.gamma,
            knee: if same { 4. } else { 0.9 },
            pad: [0.; 2],
            cast: look.cast(),
        }
    }

    /// Bytes of a finished picture for the film file: 8 or 10 bits, brightness first, then the colours in pairs.
    pub fn bytes(&self, b: &mut Batch, p: &Plan, n: usize, pic: &Pic, deep: bool, out: &wgpu::Buffer) {
        self.enlarge(b, p, n, pic);
        b.run(&self.finish, &self.last(p, n, deep), &[Arg::Pic(&self.big), Arg::Buf(out)], p.out_w / 4, p.out_h / 2);
    }

    pub fn size(p: &Plan, deep: bool) -> u64 {
        (p.out_w * p.out_h * 3 / 2) as u64 * if deep { 2 } else { 1 }
    }

    /// The finished picture for a window, onto a picture made with `Gpu::screen`.
    pub fn screen(&self, b: &mut Batch, p: &Plan, n: usize, pic: &Pic, out: &Pic) {
        self.enlarge(b, p, n, pic);
        b.run(&self.show, &self.last(p, n, false), &[Arg::Pic(&self.big), Arg::Pic(out)], p.out_w, p.out_h);
    }

    /// The untouched picture in the same place and size, as any player would show it. While the film runs it keeps
    /// its own shake (`still` false); on a still both halves must meet, so it takes the same place as the other.
    pub fn plain(&self, b: &mut Batch, p: &Plan, n: usize, pic: &Pic, still: bool, out: &Pic) {
        let l = self.untouched(b, p, n, pic, still, false);
        b.run(&self.show, &l, &[Arg::Pic(&self.big), Arg::Pic(out)], p.out_w, p.out_h);
    }

    /// The same as bytes for the film file.
    pub fn plain_bytes(&self, b: &mut Batch, p: &Plan, n: usize, pic: &Pic, deep: bool, out: &wgpu::Buffer) {
        let l = self.untouched(b, p, n, pic, false, deep);
        b.run(&self.finish, &l, &[Arg::Pic(&self.big), Arg::Buf(out)], p.out_w / 4, p.out_h / 2);
    }

    fn untouched(&self, b: &mut Batch, p: &Plan, n: usize, pic: &Pic, still: bool, deep: bool) -> Last {
        let fr = &p.frames[n.min(p.frames.len() - 1)];
        let (m0, m1) = if still { (fr.m0, fr.m1) } else { p.calm(fr.scene) };
        b.run(&self.edges, &[pic.w, pic.h, 0, 0u32], &[Arg::Pic(pic), Arg::Pic(&self.edge)], pic.w, pic.h);
        let s = Enlarge { w: p.out_w, h: p.out_h, sw: pic.w as f32, sh: pic.h as f32, m0: [m0[0], m0[1], m0[2], plain_lens(p)], m1: [m1[0], m1[1], m1[2], 0.] };
        b.run(&self.enlarge, &s, &[Arg::Pic(pic), Arg::Pic(&self.edge), Arg::Pic(&self.big), Arg::Smooth], p.out_w, p.out_h);
        Last { crisp: 0., wide: 0., grain: 0., rows: crate::survey::Look::default().rows(p.hd_colours), cast: [0., 0., 0., 1.], gamma: 1., knee: 4., ..self.last(p, n, deep) }
    }
}

/// 1 for a picture that keeps its size both ways: the lens that follows edges would sharpen it.
fn plain_lens(p: &Plan) -> f32 {
    let (x, y) = ((p.crop.right - p.crop.left) / p.out_w as f32, (p.crop.bottom - p.crop.top) / p.out_h as f32);
    if (x - 1.).abs() < 0.05 && (y - 1.).abs() < 0.05 { 1. } else { 0. }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Wipe {
    w: u32,
    h: u32,
    deep: u32,
    words_w: u32,
    at: f32,
    thick: f32,
    scale: f32,
    pad: f32,
    a: [f32; 4],
    b: [f32; 4],
    from: [f32; 4],
}

/// Before and after in one film, with a line that wanders across the picture.
pub struct Compare {
    hold: Option<f32>,
    raw: Raw,
    wipe: Kernel,
    before: wgpu::Buffer,
    sheet: wgpu::Buffer,
}

/// The words "Before" and "After" as a sheet of ink: how wide and high it is, and how wide the first word is.
const WORDS: &[u8] = include_bytes!("words.bin");
const SHEET: (u32, u32, u32) = (412, 72, 232);

impl Compare {
    pub fn new(g: &Gpu, p: &Plan, deep: bool, hold: Option<f32>) -> Self {
        let sheet = g.buffer(WORDS.len() as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
        crate::repair::upload(g, &sheet, WORDS);
        Self { hold, raw: Raw::new(g, p), wipe: g.kernel("wipe"), before: g.buffer(Finish::size(p, deep), wgpu::BufferUsages::STORAGE), sheet }
    }

    /// Where the line stands after `t` seconds, 0 to 1: it starts far right, rests a little at either end.
    pub fn line(t: f32) -> f32 {
        let c = (t * std::f32::consts::TAU / 10.).cos();
        0.5 + 0.47 * ((1.5 * c).clamp(-1., 1.) * std::f32::consts::FRAC_PI_2).sin()
    }

    /// Lays the untouched frame over the left part of the finished bytes in `out`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, g: &Gpu, b: &mut Batch, f: &Finish, p: &Plan, n: usize, frame: &[u8], t: f32, deep: bool, out: &wgpu::Buffer) {
        self.raw.lay_out(g, b, p, frame);
        f.plain_bytes(b, p, n, &self.raw.pic, deep, &self.before);
        let (w, h) = (p.out_w as f32, p.out_h as f32);
        let at = (self.hold.unwrap_or_else(|| Self::line(t)) * w).round();
        let scale = h / 1080. * 0.62;
        let (wa, wb) = (SHEET.2 as f32, (SHEET.0 - SHEET.2) as f32);
        let edge = 0.045 * h;
        let (xa, xb) = (edge, w - edge - wb * scale);
        // A label is there only while its side is wide enough for it.
        let see = |room: f32| (room / (0.08 * w)).clamp(0., 1.);
        let s = Wipe {
            w: p.out_w,
            h: p.out_h,
            deep: deep as u32,
            words_w: SHEET.0,
            at,
            thick: (h / 1080. * 4.).max(2.),
            scale,
            pad: 0.,
            a: [xa, edge * 0.8, wa, see(at - xa - wa * scale)],
            b: [xb, edge * 0.8, wb, see(xb - at)],
            from: [0., wa, SHEET.1 as f32, 0.],
        };
        b.run(&self.wipe, &s, &[Arg::Buf(&self.before), Arg::Buf(&self.sheet), Arg::Buf(out)], p.out_w / if deep { 2 } else { 4 }, p.out_h * 3 / 2);
    }
}

/// A raw frame just as it lies in the file, both halves woven together.
pub struct Raw {
    unpack: Kernel,
    raw: wgpu::Buffer,
    stack: Pic,
    pub pic: Pic,
}

impl Raw {
    pub fn new(g: &Gpu, p: &Plan) -> Self {
        let stack = g.pics(p.layout.w, p.layout.h, 1);
        Self { unpack: g.kernel("unpack"), raw: g.buffer(p.layout.pix.bytes(p.layout.w, p.layout.h) as u64 + 8, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST), pic: stack.layer(0), stack }
    }
    pub fn lay_out(&self, g: &Gpu, b: &mut Batch, p: &Plan, bytes: &[u8]) {
        crate::repair::upload(g, &self.raw, bytes);
        let l = crate::repair::Layout { striped: false, ..p.layout };
        let s = crate::repair::unpack_settings(&l, [(0, 0); 2], 0., 0., &[]);
        b.run(&self.unpack, &s, &[Arg::Buf(&self.raw), Arg::Pic(&self.stack)], l.w, l.h);
    }
}
