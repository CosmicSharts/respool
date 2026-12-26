//! The stained left edge. Where a bright line starts, a recorder's colours need a moment to settle, and until then some
//! brightness gets into them: a purple or blue strip some 40 samples wide, on many old tapes and in every scene. The
//! brighter the line begins, the stronger it is, so it can be learned from the whole tape and taken off again.

use crate::survey::{Frame, Scene};

/// The strip is followed at every second of 720 samples.
pub const SPOTS: usize = 24;
/// Where it is long over, to compare with
const CALM: std::ops::Range<usize> = 26..32;
/// Where the brightness of the start of a line is taken. unpack.wgsl does the same.
const START: std::ops::Range<usize> = 8..16;
/// The spots before this one lie in the black border.
const FROM: usize = 7;
/// What it looks like on family tapes, where a tape is too short to say much itself.
const USUAL: [f32; SPOTS] = [0., 0., 0., 0.1, 0.25, 0.45, 0.67, 0.83, 0.95, 1., 1., 0.99, 0.93, 0.83, 0.7, 0.57, 0.45, 0.37, 0.3, 0.21, 0.13, 0.08, 0.04, 0.];

/// Lines of one frame that begin equally bright: how bright, how many, and how far each spot's two colours are off.
pub struct Patch {
    light: f32,
    lines: f32,
    off: [[f32; 2]; SPOTS],
}

pub fn look(fr: &Frame, black: f32) -> Vec<Patch> {
    let (w, h, cw, ch) = (fr.y.w, fr.y.h, fr.u.w, fr.u.h);
    let mut found: Vec<Patch> = (0..8).map(|_| Patch { light: 0., lines: 0., off: [[0.; 2]; SPOTS] }).collect();
    let x = |k: usize| ((k * w) as f32 / 360.) as usize;
    for y in (h / 20..h * 19 / 20).step_by(3) {
        let light = START.map(|k| fr.y.at(x(k), y)).sum::<f32>() / START.len() as f32;
        let light = ((light - black) / 219.).clamp(0., 0.8);
        let to = &mut found[((light * 10.) as usize).min(7)];
        to.light += light;
        to.lines += 1.;
        for (c, p) in [&fr.u, &fr.v].into_iter().enumerate() {
            let at = |k: usize| p.at((x(k) * cw + cw / 2) / w, y * ch / h);
            let calm = CALM.map(at).sum::<f32>() / CALM.len() as f32;
            for (k, o) in to.off.iter_mut().enumerate() {
                o[c] += (at(k) - calm) / 224.;
            }
        }
    }
    found.retain(|p| p.lines >= 6. && p.light > 0.05 * p.lines);
    for p in &mut found {
        p.light /= p.lines;
        p.off.iter_mut().flatten().for_each(|o| *o /= p.lines);
    }
    found
}

fn middle(v: &mut [f32]) -> f32 {
    v.sort_by(f32::total_cmp);
    let n = v.len();
    0.5 * (v[(n - 1) / 2] + v[n / 2])
}

/// How far off each spot's colours are at full light, or nothing if the edge is clean. `all` holds the frame of each patch.
pub fn settle(all: &[(u64, Patch)], scenes: &[Scene]) -> Vec<[f32; 2]> {
    // Something blue may stand at the edge of one scene, but hardly in most of them, so each scene has one vote.
    let mut each: Vec<[[f32; 2]; SPOTS]> = vec![];
    for s in scenes.iter().filter(|s| !s.blank) {
        let (mut sum, mut weight) = ([[0f32; 2]; SPOTS], 0.);
        for (_, p) in all.iter().filter(|(f, _)| (s.first..s.first + s.count).contains(f)) {
            weight += p.lines * p.light * p.light;
            sum.iter_mut().flatten().zip(p.off.iter().flatten()).for_each(|(a, b)| *a += p.lines * p.light * b);
        }
        if weight > 12. {
            each.push(sum.map(|c| c.map(|v| v / weight)));
        }
    }
    let mut stain = vec![[0f32; 2]; SPOTS];
    let mut any = false;
    for c in 0..2 {
        let mut mid = [0f32; SPOTS];
        let mut apart = 0.;
        for (k, m) in mid.iter_mut().enumerate() {
            let mut v: Vec<f32> = each.iter().map(|e| e[k][c]).collect();
            if v.is_empty() {
                return vec![];
            }
            *m = middle(&mut v);
            v.iter_mut().for_each(|a| *a = (*a - *m).abs());
            if k >= FROM {
                apart += middle(&mut v) + 1.5 / 224.;
            }
        }
        let seen = &mid[FROM..];
        let most = seen.iter().fold(0f32, |a, b| a.max(b.abs()));
        let sum: f32 = seen.iter().map(|m| m.abs()).sum();
        let trust = if each.len() >= 3 {
            // A strip fades out; a curtain or a door ends somewhere.
            let ends = mid[20].abs() < 0.35 * most;
            if ends { ((sum / apart - 0.9) / 0.6).clamp(0., 1.) } else { 0. }
        } else {
            // One or two scenes prove little, so here it has to look just as it always does.
            let usual = &USUAL[FROM..];
            let n = usual.len() as f32;
            let (a, b) = (seen.iter().sum::<f32>() / n, usual.iter().sum::<f32>() / n);
            let (mut ab, mut aa, mut bb) = (0., 1e-9, 0.);
            for (m, u) in seen.iter().zip(usual) {
                ab += (m - a) * (u - b);
                aa += (m - a).powi(2);
                bb += (u - b).powi(2);
            }
            let alike = ab / (aa * bb).sqrt();
            if alike > 0.95 && most > 14. / 224. { 1. } else { 0. }
        };
        // Less than this nobody sees.
        if trust == 0. || most < 7. / 224. {
            continue;
        }
        any = true;
        for (k, s) in stain.iter_mut().enumerate() {
            let near = |i: i32| mid[(k as i32 + i).clamp(0, SPOTS as i32 - 1) as usize];
            s[c] = trust * (0.25 * near(-1) + 0.5 * near(0) + 0.25 * near(1)) * ((SPOTS - 1 - k) as f32 / 4.).min(1.) * ((k as f32 - 3.) / 3.).clamp(0., 1.);
        }
    }
    if any { stain } else { vec![] }
}
