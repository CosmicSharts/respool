//! The sound: cleaned a minute at a time it must come out as long as it went in, in step, without a seam to be heard.

use restore_engine::sound::{Wash, judge};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use restore_engine::clean::Sound;

const RATE: usize = 32_000;

/// Something like speech: words of a few tones, with pauses between them. No two seconds are alike.
fn words(n: usize) -> Vec<f32> {
    let mut seed = 7u32;
    let mut dice = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    let mut x = vec![0f32; n];
    let mut at = RATE / 3;
    while at + RATE < n {
        let long = (RATE as f32 * (0.15 + 0.35 * dice())) as usize;
        let tone = 110. + 120. * dice();
        for j in 0..long {
            let t = j as f32 / RATE as f32;
            let swell = (j as f32 / long as f32 * std::f32::consts::PI).sin();
            let v: f32 = (1..14).map(|h| (t * tone * h as f32 * std::f32::consts::TAU).sin() / h as f32).sum();
            x[at + j] += 0.12 * swell * v;
        }
        at += long + (RATE as f32 * (0.08 + 0.5 * dice())) as usize;
    }
    x
}

fn worn(x: &[f32]) -> Vec<f32> {
    let mut seed = 99u32;
    x.iter()
        .enumerate()
        .map(|(i, v)| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let hiss = ((seed >> 8) as f32 / 16777216. - 0.5) * 0.03;
            let t = i as f32 / RATE as f32;
            let hum: f32 = [50., 100., 150., 250.].iter().map(|f| (t * f * std::f32::consts::TAU).sin()).sum::<f32>() * 0.006;
            v + hiss + hum
        })
        .collect()
}

fn loud(x: &[f32]) -> f32 {
    10. * (x.iter().map(|v| (v * v) as f64).sum::<f64>() / x.len().max(1) as f64 + 1e-14).log10() as f32
}

#[test]
fn a_long_sound_comes_out_whole_and_in_step() {
    let n = RATE * 200 + 1234;
    let truth = [words(n), words(n).iter().map(|v| v * 0.6).collect::<Vec<_>>()];
    let tape = [worn(&truth[0]), worn(&truth[1])];
    let heard = judge(Sound::new(RATE as u32, tape.iter().map(|c| c[..RATE * 40].to_vec()).collect()));
    println!("{:?}", heard);
    assert!(!heard.clean() && heard.words.iter().any(|w| w.starts_with("Hum")) && heard.words.iter().any(|w| w.starts_with("Hiss")));
    let mut w = Wash::new(&heard, 1., RATE as u32, 2, Arc::new(AtomicBool::new(false)));
    let mut out: Vec<u8> = vec![];
    let bytes: Vec<u8> = (0..n).flat_map(|j| [tape[0][j], tape[1][j]]).flat_map(|v| v.to_le_bytes()).collect();
    let since = std::time::Instant::now();
    // In uneven portions, as a pipe hands them over
    for b in bytes.chunks(4 * 13_331) {
        w.feed(b);
        while let Some(p) = w.next(false) {
            out.extend(p);
        }
    }
    while let Some(p) = w.next(true) {
        out.extend(p);
    }
    println!("200 s of two channels in {:.1} s", since.elapsed().as_secs_f32());
    assert_eq!(out.len(), bytes.len());
    let got: Vec<f32> = out.chunks_exact(4).map(|v| f32::from_le_bytes(v.try_into().unwrap())).collect();
    for c in 0..2 {
        let g: Vec<f32> = got.iter().skip(c).step_by(2).copied().collect();
        let left = |x: &[f32]| x.iter().zip(&truth[c]).map(|(a, b)| a - b).collect::<Vec<f32>>();
        let (before, after) = (left(&tape[c]), left(&g));
        println!("channel {c}: voice {:.1} dB, faults {:.1} dB before and {:.1} after", loud(&truth[c]), loud(&before), loud(&after));
        assert!(loud(&after) < loud(&before) - 6., "the faults are still there");
        // In step to the sample: the voice fits best where it was
        let fit = |s: isize| (RATE * 3..n - RATE).step_by(3).map(|j| (g[(j as isize + s) as usize] * truth[c][j]) as f64).sum::<f64>();
        let best = (-40..=40).max_by(|a, b| fit(*a).total_cmp(&fit(*b))).unwrap();
        assert_eq!(best, 0, "the sound has moved");
        // No seam: around each joint the error is no larger than elsewhere
        let part = RATE / 10;
        let usual = after.chunks(part).map(loud).fold(-200f32, f32::max);
        for k in 1..=3 {
            let at = RATE * 60 * k;
            let jump = after[at - 200..at + RATE / 2 + 200].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0f32, f32::max);
            let most = after.windows(2).step_by(7).map(|w| (w[1] - w[0]).abs()).fold(0f32, f32::max);
            assert!(jump <= most * 1.3 && loud(&after[at..at + part]) <= usual, "a seam at {at}");
        }
    }
}

#[test]
fn silence_and_good_sound_are_left_alone() {
    let quiet = judge(Sound::new(RATE as u32, vec![vec![0.; RATE * 30]]));
    assert!(quiet.clean() && quiet.words.is_empty());
    let good = judge(Sound::new(RATE as u32, vec![words(RATE * 40)]));
    println!("{:?}", good);
    assert!(good.clean(), "good sound was found hissing or humming: {good:?}");
}

