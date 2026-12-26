//! When something was filmed. Digital camcorders write the date and time beside every picture.

use crate::media::{Info, Tools};
use std::process::Stdio;

fn bcd(b: u8, mask: u8) -> Option<u32> {
    let b = b & mask;
    let (t, u) = (b >> 4, b & 15);
    (t <= 9 && u <= 9).then_some(t as u32 * 10 + u as u32)
}

fn sane(y: u32, mo: u32, d: u32, h: u32, mi: u32) -> bool {
    (1980..2060).contains(&y) && (1..=12).contains(&mo) && (1..=31).contains(&d) && h < 24 && mi < 60
}

/// From one raw frame of a DV tape.
pub fn from_dv(f: &[u8]) -> Option<String> {
    let (mut date, mut time) = (None, None);
    let mut look = |p: &[u8]| match p[0] {
        0x62 if date.is_none() => {
            if let (Some(d), Some(m), Some(y)) = (bcd(p[2], 0x3f), bcd(p[3], 0x1f), bcd(p[4], 0xff)) {
                date = Some((if y >= 75 { 1900 + y } else { 2000 + y }, m, d));
            }
        }
        0x63 if time.is_none() => {
            if let (Some(s), Some(m), Some(h)) = (bcd(p[2], 0x7f), bcd(p[3], 0x7f), bcd(p[4], 0x3f)) {
                time = Some((h, m, s));
            }
        }
        _ => {}
    };
    for seq in f.chunks_exact(12000) {
        for b in 1..3 {
            for k in 0..6 {
                look(&seq[80 * b + 3 + 8 * k + 3..]);
            }
        }
        for b in 3..6 {
            for k in 0..15 {
                look(&seq[80 * b + 3 + 5 * k..]);
            }
        }
    }
    let (y, mo, d) = date?;
    let (h, mi, _) = time.unwrap_or((0, 0, 0));
    sane(y, mo, d, h, mi).then(|| if time.is_some() { format!("{y}-{mo:02}-{d:02} {h:02}:{mi:02}") } else { format!("{y}-{mo:02}-{d:02}") })
}

/// From the notes that later camcorders put into their stream.
pub fn from_stream(f: &[u8]) -> Option<String> {
    let at = f.windows(4).position(|w| w == b"MDPM")? + 4;
    let n = *f.get(at)? as usize;
    // Notes inside such a stream have a 3 put after every pair of zeros.
    let mut v = Vec::with_capacity(5 * n);
    let mut zeros = 0;
    for b in f.get(at + 1..)?.iter() {
        if zeros >= 2 && *b == 3 {
            zeros = 0;
            continue;
        }
        zeros = if *b == 0 { zeros + 1 } else { 0 };
        v.push(*b);
        if v.len() >= 5 * n {
            break;
        }
    }
    let tag = |t: u8| v.chunks_exact(5).find(|c| c[0] == t);
    let (a, b) = (tag(0x18)?, tag(0x19)?);
    let y = bcd(a[2], 0xff)? * 100 + bcd(a[3], 0xff)?;
    let (mo, d, h, mi) = (bcd(a[4], 0xff)?, bcd(b[1], 0xff)?, bcd(b[2], 0xff)?, bcd(b[3], 0xff)?);
    sane(y, mo, d, h, mi).then(|| format!("{y}-{mo:02}-{d:02} {h:02}:{mi:02}"))
}

/// The dates at some frames of a file, as far as they can be found.
pub fn filmed(t: &Tools, i: &Info, frames: &[u64]) -> Vec<Option<String>> {
    let dv = i.codec == "dvvideo";
    if !dv && i.codec != "h264" {
        return vec![None; frames.len()];
    }
    let raw = crate::dv::Dv::of(i);
    let one = |n: u64| -> Option<String> {
        if let Some(d) = &raw {
            return from_dv(&d.frame(n)?);
        }
        let at = n as f64 * i.rate.1 as f64 / i.rate.0 as f64;
        let o = t
            .command(&t.ffmpeg)
            .args(["-v", "error", "-nostdin", "-ss", &format!("{at:.3}"), "-i"])
            .arg(&i.path)
            .args(["-map", &format!("0:{}", i.video_index), "-c", "copy", "-frames:v", if dv { "1" } else { "4" }, "-f", "data", "pipe:1"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if dv { from_dv(&o.stdout) } else { from_stream(&o.stdout) }
    };
    // If the beginning, the middle and the end know nothing, the rest will not either.
    if frames.len() > 6 && [0, frames.len() / 2, frames.len() - 1].iter().all(|k| one(frames[*k]).is_none()) {
        return vec![None; frames.len()];
    }
    crate::survey::spread(frames.len(), 6, |k| one(frames[k]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tape_date() {
        let mut f = vec![0xffu8; 144000];
        // One date and one time in the third block of the second sequence
        let at = 12000 + 80 * 3 + 3;
        f[at..at + 5].copy_from_slice(&[0x62, 0xff, 0x24, 0x12, 0x98]);
        f[at + 5..at + 10].copy_from_slice(&[0x63, 0xff, 0x33, 0x05, 0x19]);
        assert_eq!(from_dv(&f).as_deref(), Some("1998-12-24 19:05"));
        assert_eq!(from_dv(&vec![0xffu8; 120000]), None);
    }

    #[test]
    fn camera_date() {
        let mut f = vec![1, 2, 3];
        f.extend(b"MDPM");
        f.extend([2, 0x18, 0x42, 0x20, 0x09, 0x07, 0x19, 0x31, 0x08, 0x15, 0x59]);
        assert_eq!(from_stream(&f).as_deref(), Some("2009-07-31 08:15"));
    }
}
