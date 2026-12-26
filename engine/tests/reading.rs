//! Every frame must be the right one, wherever reading starts and whatever the file is. Needs ffmpeg.

use restore_engine::media::{ReadFrom, Reader, Tools, probe};
use std::path::{Path, PathBuf};

const W: u32 = 720;
const H: u32 = 576;

/// The number drawn into a frame as eighteen black and white blocks.
fn number(f: &[u8]) -> u32 {
    (0..12).fold(0, |n, k| {
        let (x, y) = (60 + k * 50 + 25, 300);
        let mut sum = 0u32;
        for j in 0..9 {
            for i in 0..9 {
                sum += f[(y + j) * W as usize + x + i] as u32;
            }
        }
        n | ((sum / 81 > 128) as u32) << k
    })
}

/// 130 frames, each with its own number, written as `args` say.
fn make(t: &Tools, dir: &Path, name: &str, args: &[&str]) -> PathBuf {
    let to = dir.join(name);
    let mut c = t.command(&t.ffmpeg);
    c.args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i"]);
    // N counts frames; block k shows bit k.
    let bits = "gt(mod(floor(N/pow(2,floor((X-60)/50))),2),0)";
    c.arg(format!("nullsrc=s=180x144:r=25,format=gray,geq=lum='if(between(Y,60,90)*between(X*4,60,659),if({},220,30),110)',scale={W}:{H}:flags=neighbor,format=yuv420p", bits.replace('X', "X*4")));
    c.args(["-f", "lavfi", "-i", "sine=440:r=48000", "-frames:v", "130", "-t", "5.2"]).args(args);
    assert!(c.arg(&to).status().unwrap().success(), "{name} could not be made");
    to
}

fn numbers(t: &Tools, p: &Path, first: u64, count: u64, exact: bool) -> Vec<u32> {
    let i = probe(t, p).unwrap();
    let mut r = Reader::open(t, &i, ReadFrom { first, count, filter: String::new(), pix: "gray", bytes: (W * H) as usize, exact }).unwrap();
    let mut v = vec![];
    while let Some(f) = r.next() {
        v.push(number(&f.unwrap()));
    }
    v
}

#[test]
fn right_frames_everywhere() {
    let t = Tools::find().unwrap();
    let dir = std::env::temp_dir().join(format!("restore-reading-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mpeg: &[&str] = &["-c:v", "mpeg2video", "-b:v", "9M", "-bf", "2", "-c:a", "mp2"];
    let mut files = vec![
        make(&t, &dir, "tape.dv", &["-c:v", "dvvideo", "-ac", "2"]),
        make(&t, &dir, "disc.mpg", mpeg),
        make(&t, &dir, "disc.vob", mpeg),
        make(&t, &dir, "camera.mts", &["-c:v", "mpeg2video", "-b:v", "9M", "-bf", "2", "-c:a", "ac3", "-f", "mpegts"]),
        // One key picture, at the very start: a jump finds nothing to begin with.
        make(&t, &dir, "onekey.mts", &["-c:v", "mpeg2video", "-b:v", "9M", "-g", "600", "-sc_threshold", "1000000000", "-c:a", "ac3", "-f", "mpegts"]),
        make(&t, &dir, "old.avi", &["-c:v", "mjpeg", "-q:v", "2", "-pix_fmt", "yuvj420p", "-c:a", "pcm_s16le"]),
        make(&t, &dir, "edit.mov", &["-c:v", "prores_ks", "-c:a", "pcm_s16le"]),
        make(&t, &dir, "stick.mp4", &["-c:v", "mpeg4", "-q:v", "2", "-bf", "2", "-c:a", "aac", "-ac", "2"]),
        make(&t, &dir, "any.mkv", &["-c:v", "ffv1", "-c:a", "flac"]),
    ];
    // The picture starting later than the sound, and the other way round
    for (from, name) in [("camera.mts", "late.mts"), ("edit.mov", "late.mov"), ("any.mkv", "late.mkv")] {
        let (f, to) = (dir.join(from), dir.join(name));
        let ok = t.command(&t.ffmpeg).args(["-v", "error", "-y", "-itsoffset", "0.4", "-i"]).arg(&f).arg("-i").arg(&f).args(["-map", "0:v", "-map", "1:a", "-c", "copy"]).arg(&to).status().unwrap().success();
        assert!(ok);
        files.push(to);
        let to = dir.join(name.replace("late", "early"));
        let ok = t.command(&t.ffmpeg).args(["-v", "error", "-y", "-i"]).arg(&f).args(["-itsoffset", "0.4", "-i"]).arg(&f).args(["-map", "0:v", "-map", "1:a", "-c", "copy"]).arg(&to).status().unwrap().success();
        assert!(ok);
        files.push(to);
    }
    let mut wrong = vec![];
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let all = numbers(&t, f, 0, 0, true);
        if all != (0..130).collect::<Vec<u32>>() {
            wrong.push(format!("{name}: from the start {} frames: {:?}…", all.len(), &all[..all.len().min(14)]));
        }
        for first in [1u64, 2, 9, 30, 51, 77, 126] {
            let want: Vec<u32> = (first as u32..first as u32 + 4).filter(|n| *n < 130).collect();
            // The quick way, for looking around, has to find the right pictures too.
            for exact in [true, false] {
                let got = numbers(&t, f, first, 4, exact);
                if got != want {
                    wrong.push(format!("{name}: from {first}{} came {got:?}", if exact { "" } else { ", quickly," }));
                }
            }
        }
    }
    for f in &files {
        let _ = std::fs::remove_file(f);
    }
    let _ = std::fs::remove_dir(&dir);
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Tapes with bad spots: nothing behind one may be lost, and reading may begin anywhere.
#[test]
fn bad_spots() {
    const F: usize = 144000;
    let t = Tools::find().unwrap();
    let dir = std::env::temp_dir().join(format!("restore-spots-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let whole = std::fs::read(make(&t, &dir, "tape.dv", &["-c:v", "dvvideo", "-ac", "2"])).unwrap();
    assert_eq!(whole.len(), 130 * F);
    let all: Vec<u32> = (0..130).collect();
    let mut noise = whole.clone();
    let mut x = 1u32;
    for b in &mut noise[40 * F..45 * F] {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        *b = (x >> 24) as u8;
    }
    let mut still = all.clone();
    still[40..45].fill(39);
    let mut beheaded = whole.clone();
    beheaded[50 * F..50 * F + 80].fill(0);
    beheaded[70 * F + 451] = 0xff;
    // A few bytes too many in front, some lost in the middle of frame 60
    let mut slipped = vec![7u8; 5000];
    slipped.extend(&whole[..60 * F + 30000]);
    slipped.extend(&whole[60 * F + 41234..]);
    let mut after = all.clone();
    after.remove(60);
    let mut wrong = vec![];
    for (name, bytes, want, lost) in [("noise.dv", noise, still, 5), ("beheaded.dv", beheaded, all.clone(), 0), ("slipped.dv", slipped, after, 1)] {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        let i = probe(&t, &p).unwrap();
        let mut r = Reader::open(&t, &i, ReadFrom { first: 0, count: 0, filter: String::new(), pix: "gray", bytes: (W * H) as usize, exact: true }).unwrap();
        let mut got = vec![];
        while let Some(f) = r.next() {
            got.push(number(&f.unwrap()));
        }
        // Where a frame is torn, either half of it may show, or its neighbour.
        let torn = |a: &[u32], b: &[u32]| a.len().abs_diff(b.len()) <= 1 && a[..59] == b[..59] && a[a.len() - 68..] == b[b.len() - 68..];
        if if name == "slipped.dv" { !torn(&got, &want) } else { got != want } {
            wrong.push(format!("{name}: {} frames {got:?}", got.len()));
        }
        let n = r.lost.load(std::sync::atomic::Ordering::Relaxed);
        if n > lost || (lost == 5 && n != 5) {
            wrong.push(format!("{name}: {n} lost"));
        }
        for first in [1usize, 39, 41, 44, 46, 59, 62, 100] {
            for exact in [true, false] {
                let some = numbers(&t, &p, first as u64, 4, exact);
                if some != got[first..first + 4] {
                    wrong.push(format!("{name}: from {first} came {some:?}"));
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
