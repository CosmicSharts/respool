//! The sound. It is read once, cleaned, kept in step with the picture and written beside it while the pictures are
//! still being made, so that nobody waits for it at the end.

use crate::clean::{self, Sound};
use crate::media::{Info, Res, Tools};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What was heard in a sound track, and so what will be done about it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    /// How much of each of `clean::NAMES` is taken out, 0 to 1.
    pub fix: [f32; 4],
    /// The same in words, the worst first: "Hum and buzz: strong, 50 Hz".
    pub words: Vec<String>,
}

impl Heard {
    /// Nothing to do.
    pub fn clean(&self) -> bool {
        self.fix.iter().all(|f| *f == 0.)
    }
}

/// Tells ffmpeg which stretch of the file to read. Raw tapes are handed over frame by frame (see `dv.rs`): then what
/// comes back has to go to `pour` once ffmpeg runs.
fn open(c: &mut std::process::Command, i: &Info, at: f64, long: f64) -> Option<(crate::dv::Dv, u64, u64)> {
    let Some(d) = crate::dv::Dv::of(i) else {
        if at > 0.0005 {
            c.args(["-ss", &format!("{at:.6}")]);
        }
        c.args(["-t", &format!("{long:.6}"), "-i"]).arg(crate::media::source(&i.path)).stdin(Stdio::null());
        return None;
    };
    let hz = i.rate.0 as f64 / i.rate.1 as f64;
    let first = (at.max(0.) * hz + 0.001).floor();
    let rest = (at.max(0.) - first / hz).max(0.);
    c.args(["-t", &format!("{:.6}", long + rest), "-f", "dv", "-i", "pipe:0"]).stdin(Stdio::piped());
    if rest > 0.0005 {
        c.args(["-ss", &format!("{rest:.6}")]);
    }
    Some((d, first as u64, ((long + rest) * hz).ceil() as u64 + 2))
}

fn pour(raw: Option<(crate::dv::Dv, u64, u64)>, p: &mut std::process::Child) -> Res<()> {
    match (raw, p.stdin.take()) {
        (Some((d, first, count)), Some(to)) => d.pour(first, count, to, None),
        _ => Ok(()),
    }
}

/// Listens to a few passages from all over a sound track.
pub fn listen(t: &Tools, i: &Info, k: usize, stop: &AtomicBool) -> Heard {
    const PLACES: usize = 8;
    const LONG: f64 = 10.;
    let Some((_, rate, channels)) = &i.sound.get(k) else {
        return Heard::default();
    };
    let (rate, channels) = ((*rate).max(8000), (*channels).clamp(1, 8) as usize);
    let short = i.seconds < PLACES as f64 * LONG * 1.4;
    let places: Vec<(f64, f64)> = if short { vec![(0., i.seconds + 1.)] } else { (0..PLACES).map(|p| ((i.seconds - LONG) * (p as f64 + 0.5) / PLACES as f64, LONG)).collect() };
    let mut all: Vec<Vec<f32>> = vec![vec![]; channels];
    for (at, long) in places {
        if stop.load(Ordering::Relaxed) {
            return Heard::default();
        }
        let mut c = t.command(&t.ffmpeg);
        c.args(["-v", "error", "-nostdin"]);
        let raw = open(&mut c, i, at, long);
        c.args(["-map", &format!("0:a:{k}"), "-vn", "-f", "f32le", "-ar", &rate.to_string(), "-ac", &channels.to_string(), "pipe:1"]);
        let r = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok().and_then(|mut p| {
            pour(raw, &mut p).ok()?;
            p.wait_with_output().ok()
        });
        for f in r.map(|o| o.stdout).unwrap_or_default().chunks_exact(4 * channels) {
            for (c, v) in all.iter_mut().zip(f.chunks_exact(4)) {
                c.push(finite(v));
            }
        }
    }
    judge(Sound::new(rate, all))
}

fn finite(v: &[u8]) -> f32 {
    let v = f32::from_le_bytes(v.try_into().unwrap());
    if v.is_finite() { v } else { 0. }
}

/// What is wrong with a sound.
pub fn judge(s: Sound) -> Heard {
    if s.channels.iter().flatten().all(|v| v.abs() <= QUIET) {
        return Heard::default();
    }
    let (fix, words) = clean::listen(&s);
    Heard { fix, words }
}

/// Takes the faults out of a sound as it streams by, a minute at a time.
pub struct Wash {
    fix: [f32; 4],
    strength: f32,
    stop: Arc<AtomicBool>,
    rate: u32,
    /// Samples of each channel that are still needed. The first `lead` have been given out already and only tell the
    /// next piece what came before it.
    kept: Vec<Vec<f32>>,
    lead: usize,
    /// How the piece before would have gone on: the next one takes over from it softly.
    tail: Vec<Vec<f32>>,
    /// Which channel the next sample belongs to
    place: usize,
}

/// Seconds in a piece, seconds it knows of what is around it, and seconds in which one piece takes over from another.
const PIECE: f64 = 60.;
const AROUND: f64 = 5.;
const BLEND: f64 = 0.5;

impl Wash {
    pub fn new(h: &Heard, strength: f32, rate: u32, channels: usize, stop: Arc<AtomicBool>) -> Self {
        Self { fix: h.fix, strength, stop, rate, kept: vec![vec![]; channels], lead: 0, tail: vec![vec![]; channels], place: 0 }
    }
    /// Samples as they come, channel after channel.
    pub fn feed(&mut self, b: &[u8]) {
        let n = self.kept.len();
        for v in b.chunks_exact(4) {
            self.kept[self.place].push(finite(v));
            self.place = (self.place + 1) % n;
        }
    }
    /// The next clean piece, once enough has come in to make it; when the sound has `ended`, whatever is left.
    pub fn next(&mut self, ended: bool) -> Option<Vec<u8>> {
        let at = |s: f64| (s * self.rate as f64) as usize;
        let (piece, around, blend) = (at(PIECE), at(AROUND), at(BLEND));
        let all = self.kept.iter().map(|c| c.len()).min().unwrap_or(0);
        let have = all - self.lead;
        if have == 0 || (!ended && have < piece + around) {
            return None;
        }
        let last = have <= piece + around;
        let (give, upto) = if last { (have, all) } else { (piece, self.lead + piece + around) };
        let sound = Sound::new(self.rate, self.kept.iter().map(|c| c[..upto].to_vec()).collect());
        let clean = clean::clean(&sound, &self.fix, self.strength, &|| self.stop.load(Ordering::Relaxed))?;
        let mut out = vec![0u8; give * self.kept.len() * 4];
        let n = self.kept.len();
        for (c, x) in clean.channels.iter().enumerate() {
            for j in 0..give {
                let mut v = x[self.lead + j];
                if let Some(t) = self.tail[c].get(j) {
                    let w = (j as f32 + 0.5) / self.tail[c].len() as f32;
                    v = t * (1. - w) + v * w;
                }
                out[(j * n + c) * 4..][..4].copy_from_slice(&v.to_le_bytes());
            }
            let z = self.lead + give;
            self.tail[c] = x[z..(z + blend).min(x.len())].to_vec();
        }
        let lead = (self.lead + give).min(around);
        let gone = self.lead + give - lead;
        self.kept.iter_mut().for_each(|c| drop(c.drain(..gone)));
        self.lead = lead;
        Some(out)
    }
}

/// The files with the finished sound tracks in `work`, in their order. A track nobody can hear, such as the second
/// one many camcorders write, is left out. `from` and `seconds` say which part of the film is wanted, `strength` how
/// much is done about what was heard; 0 leaves the sound as it is.
#[allow(clippy::too_many_arguments)]
pub fn write(t: &Tools, i: &Info, from: f64, seconds: f64, heard: &[Heard], strength: f32, how: &[String], ending: &str, work: &Path, stop: &Arc<AtomicBool>) -> Res<Vec<PathBuf>> {
    let list = work.join("sound.txt");
    if let Ok(s) = std::fs::read_to_string(&list) {
        // Made in an earlier run
        let v: Vec<PathBuf> = s.lines().map(|l| work.join(l)).collect();
        if v.iter().all(|p| p.exists()) {
            return Ok(v);
        }
    }
    let mut made = vec![];
    for k in 0..i.sound.len() {
        let p = work.join(format!("sound-{k}.{ending}"));
        let wash = (strength > 0.).then(|| heard.get(k).cloned().unwrap_or_else(|| listen(t, i, k, stop))).filter(|h| !h.clean());
        let wash = wash.map(|h| Wash::new(&h, strength, i.sound[k].1.max(8000), i.sound[k].2.clamp(1, 8) as usize, stop.clone()));
        let loudest = track(t, i, k, from, seconds, wash, how, &p, stop)?;
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped.".into());
        }
        made.push((p, loudest));
    }
    let heard = made.iter().any(|m| m.1 > QUIET);
    let mut keep = vec![];
    for (k, (p, loudest)) in made.into_iter().enumerate() {
        if loudest > QUIET || (!heard && k == 0) {
            keep.push(p);
        } else {
            let _ = std::fs::remove_file(&p);
        }
    }
    let names: String = keep.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string() + "\n").collect();
    std::fs::write(&list, names).map_err(|e| format!("The sound could not be kept: {e}"))?;
    Ok(keep)
}

/// Below this nothing can be heard: a few steps of a 16-bit recording.
const QUIET: f32 = 0.0003;

#[allow(clippy::too_many_arguments)]
fn track(t: &Tools, i: &Info, k: usize, from: f64, seconds: f64, mut wash: Option<Wash>, how: &[String], to: &Path, stop: &AtomicBool) -> Res<f32> {
    let (_, rate, channels) = &i.sound[k];
    let (rate, channels) = (rate.max(&8000).to_string(), (*channels).clamp(1, 8).to_string());
    let mut c = t.command(&t.ffmpeg);
    c.args(["-v", "error", "-nostdin"]);
    // Time runs from the first picture that is wanted.
    let at = from + i.sound_late;
    let raw = open(&mut c, i, at, seconds);
    // Camcorders let the sound drift against the picture. It is drawn along gently; gaps are filled with silence.
    c.args(["-map", &format!("0:a:{k}"), "-vn", "-af", "aresample=async=1000:first_pts=0", "-f", "f32le", "-ar", &rate, "-ac", &channels, "pipe:1"]);
    let mut read = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("The sound could not be read: {e}"))?;
    pour(raw, &mut read)?;
    let mut write = t
        .command(&t.ffmpeg)
        .args(["-v", "error", "-nostdin", "-y", "-f", "f32le", "-ar", &rate, "-ac", &channels, "-i", "pipe:0"])
        .args(how)
        // Not every maker of sound takes the rates of old camcorders and phones, or those of a studio. All take these.
        .args(["-ar", if rate == "44100" { "44100" } else { "48000" }])
        .arg(to)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("The sound could not be written: {e}"))?;
    let (mut from_, mut into) = (read.stdout.take().unwrap(), write.stdin.take().unwrap());
    // Both write what troubles them to their own channel; it has to be emptied or they would wait for ever.
    let ear = |mut e: std::process::ChildStderr| {
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = e.read_to_string(&mut s);
            s
        })
    };
    let (_said, moaned) = (ear(read.stderr.take().unwrap()), ear(write.stderr.take().unwrap()));
    let mut b = vec![0u8; 1 << 17];
    let (mut n, mut loudest) = (0, 0f32);
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = read.kill();
            let _ = write.kill();
            break;
        }
        let r = from_.read(&mut b[n..]).map_err(|e| format!("The sound could not be read: {e}"))?;
        n += r;
        let whole = n / 4 * 4;
        for v in b[..whole].chunks_exact(4) {
            loudest = loudest.max(f32::from_le_bytes(v.try_into().unwrap()).abs());
        }
        let sent = match &mut wash {
            None => into.write_all(&b[..whole]),
            Some(w) => {
                w.feed(&b[..whole]);
                let mut sent = Ok(());
                while let (true, Some(p)) = (sent.is_ok(), w.next(r == 0)) {
                    sent = into.write_all(&p);
                }
                sent
            }
        };
        if sent.is_err() || r == 0 {
            break;
        }
        b.copy_within(whole..n, 0);
        n -= whole;
    }
    drop(into);
    let _ = read.wait();
    let ok = write.wait().map(|s| s.success()).unwrap_or(false);
    let why = moaned.join().unwrap_or_default();
    if !ok && !stop.load(Ordering::Relaxed) {
        let l = why.lines().last().unwrap_or("").to_string();
        return Err(if l.contains("No space left") { "The disk is full.".into() } else { format!("The sound could not be written. {l}") });
    }
    Ok(loudest)
}
