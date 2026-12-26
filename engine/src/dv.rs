//! Raw tape files (`.dv`): every frame has the same size, one after the other, with nothing around them.
//!
//! ffmpeg reads such a file until the first frame whose beginning it does not know, and then ends as if the tape were
//! over. One bad spot in the middle, or a few bytes lost while the tape was copied, would cost everything behind it
//! without a word. So the frames are handed to it one by one: a frame that only lost its beginning gets it back, one
//! that slipped is found again, and where nothing is left the picture before stands still, without sound.

use crate::media::{Info, Res};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug)]
pub struct Dv {
    path: PathBuf,
    start: u64,
    size: usize,
    /// How many frames there are.
    pub frames: u64,
    /// The first bytes of a good frame, and the byte that tells its kind.
    head: [u8; 8],
    kind: u8,
}

/// Blocks of 80 bytes make a sequence of 150, and 10 to 48 sequences a frame.
const BLOCK: usize = 80;
const SEQUENCE: usize = 150 * BLOCK;
/// Where the kind of recording stands, in the lower five bits.
const KIND: usize = 5 * BLOCK + 48 + 3;
const SIZES: [usize; 6] = [120000, 144000, 240000, 288000, 480000, 576000];

fn begins(b: &[u8]) -> bool {
    b.len() >= 8 && b[..3] == [0x1f, 0x07, 0x00] && b[3] & 0x7f == 0x3f
}

/// Whether the blocks lie where they belong, whatever is in them. What is no tape at all gets one in eight right.
fn in_place(b: &[u8]) -> bool {
    let (mut right, mut all) = (0, 0);
    for s in b.chunks_exact(SEQUENCE) {
        for (n, c) in s.chunks_exact(BLOCK).enumerate().step_by(7) {
            let want = match n {
                0 => 0,
                1..=2 => 1,
                3..=5 => 2,
                _ if (n - 6) % 16 == 0 => 3,
                _ => 4,
            };
            right += (c[0] >> 5 == want) as u32;
            all += 1;
        }
    }
    right * 2 > all
}

/// Takes the sound out of a frame.
fn hush(b: &mut [u8]) {
    for s in b.chunks_exact_mut(SEQUENCE) {
        for c in s.chunks_exact_mut(BLOCK).skip(6).step_by(16) {
            c[8..].fill(0);
        }
    }
}

fn fill(f: &mut File, at: u64, b: &mut [u8]) -> std::io::Result<usize> {
    f.seek(SeekFrom::Start(at))?;
    let mut n = 0;
    while n < b.len() {
        match f.read(&mut b[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

impl Dv {
    /// Finds out how the frames lie in a raw tape file; nothing for any other file, or for one that is too odd.
    pub fn of(i: &Info) -> Option<Self> {
        if i.container != "dv" {
            return None;
        }
        let mut f = File::open(&i.path).ok()?;
        let mut b = vec![0; 4 * SIZES[5]];
        let n = fill(&mut f, 0, &mut b).ok()?;
        b.truncate(n);
        let heads: Vec<usize> = (0..b.len().saturating_sub(KIND)).filter(|k| b[*k] == 0x1f && begins(&b[*k..])).collect();
        // Two beginnings as far apart as a frame is long, and a third as far again unless the file ends there.
        let (start, size) = heads.iter().enumerate().find_map(|(k, a)| heads[k + 1..].iter().map(|z| z - a).find(|s| SIZES.contains(s) && (a + 2 * s + KIND >= b.len() || heads.binary_search(&(a + 2 * s)).is_ok())).map(|s| (*a, s)))?;
        let frames = (i.bytes.saturating_sub(start as u64)) / size as u64;
        // The kind most frames say they are, from all over the tape
        let mut kinds: Vec<([u8; 8], u8)> = vec![];
        let mut h = vec![0; KIND + 1];
        for k in 0..15 {
            let at = start as u64 + frames * k / 15 * size as u64;
            if fill(&mut f, at, &mut h).ok()? == h.len() && begins(&h) {
                kinds.push((h[..8].try_into().unwrap(), h[KIND] & 0x1f));
            }
        }
        let (head, kind) = *kinds.iter().max_by_key(|a| kinds.iter().filter(|b| b == a).count())?;
        Some(Self { path: i.path.clone(), start: start as u64, size, frames, head, kind })
    }

    fn good(&self, b: &[u8]) -> bool {
        begins(b) && b[3] == self.head[3] && b[KIND] & 0x1f == self.kind
    }

    /// Frame `n` as it is on the tape, or false if nothing of it is there. Only looks at the place itself, so that the
    /// same frame comes out wherever reading began.
    fn get(&self, f: &mut File, n: u64, b: &mut Vec<u8>) -> Res<bool> {
        let (at, size) = (self.start + n * self.size as u64, self.size);
        let lost = |e: std::io::Error| format!("The tape could not be read: {e}");
        b.resize(size, 0);
        if fill(f, at, b).map_err(lost)? < size {
            return Ok(false);
        }
        if self.good(b) {
            return Ok(true);
        }
        if !in_place(b) {
            // Slipped: the next frame begins somewhere in here, and another one right behind it.
            let mut wide = vec![0; 2 * size + KIND + 1];
            let have = fill(f, at, &mut wide).map_err(lost)?;
            let Some(k) = (1..size).find(|k| wide[*k] == 0x1f && k + size <= have && begins(&wide[*k..]) && in_place(&wide[*k..k + size])) else {
                return Ok(false);
            };
            b.copy_from_slice(&wide[k..k + size]);
        }
        b[..8].copy_from_slice(&self.head);
        b[KIND] = b[KIND] & 0xe0 | self.kind;
        Ok(true)
    }

    /// One frame for those who want to look into it.
    pub fn frame(&self, n: u64) -> Option<Vec<u8>> {
        let mut b = vec![];
        self.get(&mut File::open(&self.path).ok()?, n, &mut b).ok()?.then_some(b)
    }

    /// Writes `count` frames from `first` on (0 for all) until nobody wants them any more. `lost` counts those that
    /// had to be bridged.
    pub fn pour(self, first: u64, count: u64, mut into: impl Write + Send + 'static, lost: Option<Arc<AtomicU64>>) -> Res<()> {
        let mut f = File::open(&self.path).map_err(|e| format!("The tape could not be opened: {e}"))?;
        let end = if count == 0 { self.frames } else { (first + count).min(self.frames) };
        std::thread::Builder::new()
            .name("tape".into())
            .spawn(move || {
                let (mut b, mut last) = (vec![], vec![]);
                for n in first..end {
                    match self.get(&mut f, n, &mut b) {
                        Ok(true) => {
                            if into.write_all(&b).is_err() {
                                return;
                            }
                            std::mem::swap(&mut b, &mut last);
                            continue;
                        }
                        // The disk is gone. What comes out is too short, and that is noticed.
                        Err(_) => return,
                        Ok(false) => {}
                    }
                    if let Some(l) = &lost {
                        l.fetch_add(1, Ordering::Relaxed);
                    }
                    if last.is_empty() {
                        last = self.near(&mut f, n).unwrap_or_default();
                    }
                    hush(&mut last);
                    if last.is_empty() || into.write_all(&last).is_err() {
                        return;
                    }
                }
            })
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// The closest good frame before `n`, or else behind it.
    fn near(&self, f: &mut File, n: u64) -> Option<Vec<u8>> {
        let steps = || std::iter::successors(Some(1u64), |d| Some(d + 1 + d / 40));
        let mut b = vec![];
        let mut ok = |k: u64| self.get(f, k, &mut b).unwrap_or(false);
        let found = steps().take_while(|d| *d <= n).any(|d| ok(n - d)) || steps().take_while(|d| n + d < self.frames).any(|d| ok(n + d));
        found.then_some(b)
    }
}
