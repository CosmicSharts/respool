//! faketape make --film clean.mkv ... --preset vhs [--only noise] [--standard pal] [--format dv] -o tape.dv
//! faketape judge --got repaired.mkv --truth clean.mkv [--crop x0,y0,w,h] ...

use faketape::measure::{Matrix, Pic, Sums};
use faketape::pipe::{Reader, Writer};
use faketape::tape::{FILM_H, FILM_W, Film, Maker};
use faketape::{Damage, Format, Standard, Tape, spread};
use serde_json::json;

struct Args(Vec<String>);

impl Args {
    fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().position(|a| a == k).and_then(|i| self.0.get(i + 1)).map(|s| s.as_str())
    }
    fn all(&self, k: &str) -> Vec<&str> {
        self.0.iter().enumerate().filter(|(_, a)| *a == k).filter_map(|(i, _)| self.0.get(i + 1)).map(|s| s.as_str()).collect()
    }
    fn has(&self, k: &str) -> bool {
        self.0.iter().any(|a| a == k)
    }
    fn num<T: std::str::FromStr>(&self, k: &str, d: T) -> T {
        self.get(k).and_then(|v| v.parse().ok()).unwrap_or(d)
    }
}

fn threads(a: &Args) -> usize {
    a.num("--threads", 6)
}

/// A film named as `path`, or `path@first+count` for a part of it.
fn film(spec: &str) -> (String, usize, usize) {
    match spec.rsplit_once('@') {
        Some((p, r)) => {
            let (a, n) = r.split_once('+').unwrap_or((r, "1000000"));
            (p.into(), a.parse().unwrap(), n.parse().unwrap())
        }
        None => {
            let probe = std::env::var("FFPROBE").unwrap_or("ffprobe".into());
            let o = std::process::Command::new(probe).args(["-v", "error", "-select_streams", "v:0", "-count_packets", "-show_entries", "stream=nb_read_packets", "-of", "csv=p=0", spec]).output().unwrap();
            let n = String::from_utf8_lossy(&o.stdout).trim().trim_end_matches(',').parse().expect("cannot count pictures");
            (spec.into(), 0, n)
        }
    }
}

fn open(spec: &str, w: usize, h: usize, pix: &str, bytes: usize) -> (Reader, usize) {
    let (p, first, n) = film(spec);
    let sel = format!("select='between(n,{first},{})',scale={w}:{h}:flags=lanczos+accurate_rnd", first + n - 1);
    (Reader::new(&["-i", &p, "-map", "0:v:0", "-vf", &sel, "-fps_mode", "passthrough"], pix, bytes).expect("ffmpeg"), n)
}

fn make(a: &Args) {
    let mut d = Damage::preset(a.get("--preset").unwrap_or("vhs")).expect("no such preset");
    if let Some(o) = a.get("--only") {
        d = d.only(o).expect("no such damage");
    }
    if let Some(s) = a.get("--set") {
        // e.g. --set noise=6,dropouts=0
        let mut v = serde_json::to_value(&d).unwrap();
        for kv in s.split(',') {
            let (k, x) = kv.split_once('=').expect("name=value");
            assert!(v.get(k).is_some(), "no such damage: {k}");
            v[k] = serde_json::from_str(x).unwrap();
        }
        d = serde_json::from_value(v).unwrap();
    }
    let standard = if a.get("--standard") == Some("ntsc") { Standard::Ntsc } else { Standard::Pal };
    let out = a.get("-o").expect("-o file").to_string();
    let format = match a.get("--format").unwrap_or("dv") {
        "dv" => Format::Dv,
        "mpeg2" => Format::Mpeg2,
        "lossless" => Format::Lossless,
        "stick" => Format::Stick,
        o => panic!("no such format: {o}"),
    };
    let m = Maker::new(Tape { standard, format, damage: d.clone(), seed: a.num("--seed", 1) });
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let h = standard.lines();
    let before = s(&["-f", "rawvideo", "-pix_fmt", m.pix(), "-s", &format!("720x{h}"), "-r", standard.rate()]);
    let shape = format!("setsar={}", if a.has("--no-shape") { "1" } else { standard.sar() });
    let order = if format.top_first() { "tff" } else { "bff" };
    let vf = if d.stripes && format != Format::Stick { format!("setfield={order},{shape}") } else { shape };
    let sound = "aevalsrc='0.12*sin(2*PI*50*t)+0.05*sin(2*PI*100*t)+0.02*(random(0)-0.5)+0.35*sin(2*PI*660*t)*exp(-18*mod(t,1))|0.12*sin(2*PI*50*t)+0.02*(random(1)-0.5)+0.35*sin(2*PI*660*t)*exp(-18*mod(t,1))':s=48000";
    let pictures: usize = a.all("--film").iter().map(|f| film(f).2).sum();
    let seconds = pictures as f64 / if standard == Standard::Pal { 50. } else { 60000. / 1001. };
    let sound = format!("{sound}:d={seconds:.4}");
    let mut after = s(&["-f", "lavfi", "-i", &sound, "-map", "0:v", "-map", "1:a", "-vf", &vf]);
    after.extend(match format {
        Format::Dv => s(&["-c:v", "dvvideo", "-c:a", "pcm_s16le", "-ar", "48000"]),
        Format::Mpeg2 => {
            let mut v = s(&["-c:v", "mpeg2video", "-b:v", "6500k", "-maxrate", "8500k", "-bufsize", "1835k", "-g", "12", "-c:a", "mp2", "-b:a", "224k"]);
            if d.stripes {
                v.extend(s(&["-flags", "+ildct+ilme"]));
            }
            v
        }
        Format::Lossless => s(&["-c:v", "ffv1", "-level", "3", "-c:a", "pcm_s16le"]),
        Format::Stick => s(&["-c:v", "libx264", "-preset", "fast", "-b:v", "3200k", "-c:a", "aac_at", "-b:a", "128k"]),
    });
    after.push(out.clone());
    let mut w = Writer::new(&before, &after).unwrap();
    let mut clean = a.get("--clean").map(|c| {
        let r = if standard == Standard::Pal { "50" } else { "60000/1001" };
        Writer::new(&s(&["-f", "rawvideo", "-pix_fmt", "yuv444p10le", "-s", &format!("720x{h}"), "-r", r]), &s(&["-c:v", "ffv1", "-level", "3", "-vf", &format!("setsar={}", standard.sar()), c])).unwrap()
    });
    let (mut p, mut cuts, mut truth) = (0usize, vec![], vec![]);
    let n = threads(a);
    let mut left: Vec<Film> = vec![];
    let mut push = |films: &mut Vec<Film>, last: bool, p: &mut usize, w: &mut Writer, clean: &mut Option<Writer>, truth: &mut Vec<_>| {
        // Two film pictures make one tape frame.
        let whole = films.len() / 2 * 2;
        let part: Vec<Film> = films.drain(..whole).collect();
        let made = spread(part.len() / 2, n, |i| {
            let (x, y) = (&part[2 * i], &part[2 * i + 1]);
            let q = *p + 2 * i;
            if d.stripes {
                let (f0, f1) = (m.field(x, q), m.field(y, q + 1));
                (m.pack(&f0, Some(&f1)), vec![f0.truth, f1.truth])
            } else {
                let f0 = m.field(x, q / 2);
                (m.pack(&f0, None), vec![f0.truth])
            }
        });
        for (b, t) in made {
            w.write(&b).unwrap();
            truth.extend(t);
        }
        if let Some(c) = clean {
            for b in spread(part.len(), n, |i| {
                let q = m.clean(&part[i]);
                let mut b = Vec::with_capacity(6 * q[0].len());
                for (k, pl) in q.iter().enumerate() {
                    for v in pl {
                        let v = if k == 0 { 64. + 876. * v } else { 512. + 896. * v };
                        b.extend_from_slice(&(v.round().clamp(4., 1019.) as u16).to_le_bytes());
                    }
                }
                b
            }) {
                c.write(&b).unwrap();
            }
        }
        *p += part.len();
        let _ = last;
    };
    for spec in a.all("--film") {
        cuts.push(p + left.len());
        let (mut r, count) = open(spec, FILM_W, FILM_H, "rgb24", FILM_W * FILM_H * 3);
        for _ in 0..count {
            let Some(b) = r.read() else { break };
            left.push(Film::from_rgb24(&b, d.fade, d.cast));
            if left.len() == 2 * n {
                push(&mut left, false, &mut p, &mut w, &mut clean, &mut truth);
            }
        }
        push(&mut left, true, &mut p, &mut w, &mut clean, &mut truth);
    }
    assert!(w.finish().unwrap(), "ffmpeg could not write the tape");
    if let Some(c) = clean {
        assert!(c.finish().unwrap());
    }
    let g = m.geometry();
    std::fs::write(format!("{out}.truth.json"), serde_json::to_string(&json!({"tape": m.tape, "cuts": cuts, "pictures": p, "scale_x": g.0, "left": g.1, "scale_y": g.2, "fields": truth})).unwrap()).unwrap();
    println!("{out}: {} pictures, cuts at {:?}", p, cuts);
}

/// Compares two films picture by picture.
fn judge(a: &Args) {
    let size = |f: &str| -> (usize, usize) {
        let (p, _, _) = film(f);
        let probe = std::env::var("FFPROBE").unwrap_or("ffprobe".into());
        let o = std::process::Command::new(probe).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", &p]).output().unwrap();
        let s = String::from_utf8_lossy(&o.stdout).trim().trim_end_matches(',').to_string();
        let (w, h) = s.split_once(',').expect("no picture size");
        (w.parse().unwrap(), h.split(',').next().unwrap().parse().unwrap())
    };
    let (gs, ts) = (a.get("--got").expect("--got"), a.all("--truth"));
    let (gw, gh) = size(gs);
    let (tw, th) = size(ts[0]);
    // Which part of the truth the repaired picture shows
    let crop: Vec<f32> = a.get("--crop").map(|c| c.split(',').map(|v| v.parse().unwrap()).collect()).unwrap_or(vec![0., 0., tw as f32, th as f32]);
    let same = (gw, gh) == (tw, th) && a.get("--crop").is_none();
    let e = a.num("--edge", 24usize);
    let region = [e, e, gw - e, gh - e];
    let m = if a.has("--709") { Matrix::Bt709 } else { Matrix::Bt601 };
    let (every, skip, most) = (a.num("--every", 1usize), a.num("--skip", 0usize), a.num("--most", usize::MAX));
    let (mut g, _) = open(gs, gw, gh, "yuv444p10le", gw * gh * 6);
    let rgb = a.has("--film-truth");
    let n = threads(a);
    let mut total = Sums::default();
    // Separate figures for every so many pictures, for tapes made of several scenes
    let by = a.num("--by", 0usize);
    let mut parts: Vec<Sums> = vec![];
    let mut index = 0usize;
    let mut last: Option<(Pic, Pic)> = None;
    'all: for t in ts {
        let (mut t, count) = if rgb { open(t, tw, th, "rgb24", tw * th * 3) } else { open(t, tw, th, "yuv444p10le", tw * th * 6) };
        let mut done = 0;
        while done < count {
            let mut batch = vec![];
            while batch.len() < n * 2 && done < count {
                let (Some(x), Some(y)) = (g.read(), t.read()) else {
                    break;
                };
                done += 1;
                index += 1;
                if index > skip {
                    batch.push((x, y));
                }
            }
            if batch.is_empty() {
                if done == 0 || index <= skip {
                    if done < count && index <= skip && index > 0 {
                        continue;
                    }
                }
                break;
            }
            let pics = spread(batch.len(), n, |i| {
                let (x, y) = &batch[i];
                let got = Pic::from_yuv444p10(gw, gh, x);
                let tr = if rgb { Pic::from_rgb24(tw, th, y, m) } else { Pic::from_yuv444p10(tw, th, y) };
                (got, if same { tr } else { tr.resample(crop[0], crop[1], crop[2], crop[3], gw, gh) })
            });
            let first = index - pics.len();
            for (i, s) in spread(pics.len(), n, |i| {
                let mut s = Sums::default();
                if i % every == 0 {
                    let b = if i > 0 { Some((&pics[i - 1].0, &pics[i - 1].1)) } else { last.as_ref().map(|l| (&l.0, &l.1)) };
                    s.add(&pics[i].0, &pics[i].1, b, region);
                }
                s
            })
            .into_iter()
            .enumerate()
            {
                total.join(&s);
                if by > 0 {
                    let k = (first + i) / by;
                    parts.resize_with(parts.len().max(k + 1), Sums::default);
                    parts[k].join(&s);
                }
            }
            last = pics.into_iter().last();
            if total.score().pictures >= most {
                break 'all;
            }
        }
        last = None;
    }
    for (i, p) in parts.iter().enumerate() {
        let s = p.score();
        if s.pictures > 0 {
            println!("{:<28} likeness {:5.2} dB  colour {:5.2} dB  structure {:.4}  unrest {:.2}  shimmer {:.2}  detail {:.2}", format!("{} part {}", a.get("--name").unwrap_or(""), i + 1), s.psnr_y, s.psnr_c, s.ssim, s.unrest, s.shimmer, s.detail);
        }
    }
    let s = total.score();
    if a.has("--json") {
        println!("{}", serde_json::to_string(&s).unwrap());
    } else {
        println!("{:<28} likeness {:5.2} dB  colour {:5.2} dB  structure {:.4}  unrest {:.2}  shimmer {:.2}  detail {:.2}  ({} pictures)", a.get("--name").unwrap_or(""), s.psnr_y, s.psnr_c, s.ssim, s.unrest, s.shimmer, s.detail, s.pictures);
    }
}

fn main() {
    let a = Args(std::env::args().skip(1).collect());
    match a.0.first().map(|s| s.as_str()) {
        Some("make") => make(&a),
        Some("judge") => judge(&a),
        _ => eprintln!("faketape make | judge"),
    }
}
