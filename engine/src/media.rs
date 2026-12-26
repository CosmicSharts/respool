//! Reading what people have, through ffmpeg running beside us as a separate program.

use serde_json::Value;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

pub type Res<T> = Result<T, String>;

/// Where ffmpeg and ffprobe are.
#[derive(Clone, Debug)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

impl Tools {
    /// Looks beside the program first, then on the usual search path and in the usual places.
    pub fn find() -> Res<Self> {
        let one = |name: &str| -> Option<PathBuf> {
            let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
            if let Some(p) = std::env::var_os(name.to_uppercase()) {
                return Some(p.into());
            }
            let mut places: Vec<PathBuf> = vec![];
            if let Ok(me) = std::env::current_exe() {
                if let Some(d) = me.parent() {
                    places.push(d.into());
                    places.push(d.join("tools"));
                    places.push(d.join("../Resources"));
                    places.push(d.join("../Helpers"));
                }
            }
            if let Some(p) = std::env::var_os("PATH") {
                places.extend(std::env::split_paths(&p));
            }
            places.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
            places.into_iter().map(|p| p.join(&file)).find(|p| p.is_file())
        };
        match (one("ffmpeg"), one("ffprobe")) {
            (Some(ffmpeg), Some(ffprobe)) => Ok(Self { ffmpeg, ffprobe }),
            _ => Err("The part that reads video files (ffmpeg) is missing. Put it beside this program.".into()),
        }
    }

    pub fn command(&self, program: &Path) -> Command {
        #[allow(unused_mut)]
        let mut c = Command::new(program);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // no black window
        }
        c
    }
}

/// How the colour planes of the raw pictures are laid out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pix {
    pub name: &'static str,
    /// Brightness samples per colour sample, across and down.
    pub sx: u32,
    pub sy: u32,
    /// Two bytes a sample, with this many bits used.
    pub bits: u32,
}

impl Pix {
    const ALL: [Pix; 8] = [
        Pix { name: "yuv420p", sx: 2, sy: 2, bits: 8 },
        Pix { name: "yuv422p", sx: 2, sy: 1, bits: 8 },
        Pix { name: "yuv411p", sx: 4, sy: 1, bits: 8 },
        Pix { name: "yuv444p", sx: 1, sy: 1, bits: 8 },
        Pix { name: "yuv420p10le", sx: 2, sy: 2, bits: 10 },
        Pix { name: "yuv422p10le", sx: 2, sy: 1, bits: 10 },
        Pix { name: "yuv444p10le", sx: 1, sy: 1, bits: 10 },
        Pix { name: "yuv410p", sx: 4, sy: 4, bits: 8 },
    ];
    /// The layout that keeps everything a file's own layout holds.
    pub fn for_file(name: &str) -> Pix {
        let find = |n: &str| *Self::ALL.iter().find(|p| p.name == n).unwrap();
        if let Some(p) = Self::ALL.iter().find(|p| p.name == name) {
            return *p;
        }
        let deep = ["10", "12", "14", "16"].iter().any(|d| name.contains(d)) && !name.contains("nv12") && !name.contains("410") && !name.contains("nv16");
        match name {
            "yuvj420p" | "nv12" | "nv21" | "yuva420p" => find("yuv420p"),
            "yuvj422p" | "nv16" | "yuyv422" | "uyvy422" | "yvyu422" | "yuva422p" => find("yuv422p"),
            "yuvj411p" | "uyyvyy411" => find("yuv411p"),
            _ if name.contains("420") || name.starts_with("p01") => find(if deep || name.starts_with("p01") { "yuv420p10le" } else { "yuv420p" }),
            _ if name.contains("422") || name.starts_with("p21") || name.starts_with("y21") || name == "v210" => find("yuv422p10le"),
            _ if deep => find("yuv444p10le"),
            _ => find("yuv444p"),
        }
    }
    pub fn colour_size(&self, w: u32, h: u32) -> (u32, u32) {
        (w.div_ceil(self.sx), h.div_ceil(self.sy))
    }
    pub fn bytes(&self, w: u32, h: u32) -> usize {
        let (cw, ch) = self.colour_size(w, h);
        (w * h + 2 * cw * ch) as usize * if self.bits > 8 { 2 } else { 1 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub path: PathBuf,
    pub codec: String,
    pub container: String,
    pub w: u32,
    pub h: u32,
    pub pix: Pix,
    pub full_range: bool,
    /// Pixel shape the file claims, 0 when it says nothing.
    pub sar: (u32, u32),
    /// Pictures a second as a fraction.
    pub rate: (u32, u32),
    pub frames: u64,
    pub seconds: f64,
    /// What the file claims about its stripes: progressive, tt, bb, tb, bt or unknown.
    pub claims: String,
    pub matrix: String,
    pub transfer: String,
    pub primaries: String,
    pub rotation: i32,
    /// One entry a sound track: codec, samples a second, channels.
    pub sound: Vec<(String, u32, u32)>,
    pub video_index: u32,
    pub tags: Vec<(String, String)>,
    pub bytes: u64,
    /// Seconds by which the picture starts later than the file itself.
    pub sound_late: f64,
}

fn fraction(v: &Value) -> (u32, u32) {
    let s = v.as_str().unwrap_or("0/1");
    let (a, b) = s.split_once(['/', ':']).unwrap_or((s, "1"));
    (a.parse().unwrap_or(0), b.parse().unwrap_or(1).max(1))
}

/// "12:03" or "1:12:03"
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.).round() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// A DVD keeps one film in pieces of a gigabyte: VTS_01_1.VOB, VTS_01_2.VOB and so on. From the first piece, this
/// finds the others. Anything else is one piece.
pub fn pieces(p: &Path) -> Vec<PathBuf> {
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let Some((set, k)) = dvd_piece(name) else {
        return vec![p.into()];
    };
    let v: Vec<PathBuf> = (k..10).map(|k| p.with_file_name(format!("{set}{k}{}", &name[8..]))).take_while(|q| q.is_file()).collect();
    if v.is_empty() { vec![p.into()] } else { v }
}

/// "VTS_01_2.VOB" is the second piece of "VTS_01_". The menus, "VTS_01_0.VOB", are no film.
pub fn dvd_piece(name: &str) -> Option<(&str, u32)> {
    let b = name.as_bytes();
    let fits = name.is_ascii() && b.len() == 12 && name[..4].eq_ignore_ascii_case("VTS_") && name[8..].eq_ignore_ascii_case(".VOB") && b[6] == b'_' && b[4..6].iter().chain(&b[7..8]).all(u8::is_ascii_digit);
    if fits { Some((&name[..7], (b[7] - b'0') as u32)).filter(|x| x.1 > 0) } else { None }
}

/// What ffmpeg is told to open: the file, or all pieces of a DVD film one after the other.
pub fn source(p: &Path) -> OsString {
    let v = pieces(p);
    if v.len() == 1 {
        return p.into();
    }
    let mut s = OsString::from("concat:");
    for (k, q) in v.iter().enumerate() {
        if k > 0 {
            s.push("|");
        }
        s.push(q);
    }
    s
}

pub fn probe(t: &Tools, path: &Path) -> Res<Info> {
    if !path.exists() {
        return Err("Not found. Is its disk connected?".into());
    }
    let out = t.command(&t.ffprobe).args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"]).arg(source(path)).stdin(Stdio::null()).output().map_err(|e| format!("The part that reads video files did not start: {e}"))?;
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| "This file could not be read.".to_string())?;
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let film = streams.iter().filter(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1).max_by_key(|s| s["width"].as_u64().unwrap_or(0) * s["height"].as_u64().unwrap_or(0)).ok_or_else(|| "No picture in this file.".to_string())?;
    let num = |v: &Value| -> f64 { v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0.) };
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut rate = fraction(&film["avg_frame_rate"]);
    let r = fraction(&film["r_frame_rate"]);
    // Some files claim nonsense in one of the two places.
    let sane = |f: (u32, u32)| f.1 > 0 && (4. ..=121.).contains(&(f.0 as f64 / f.1 as f64));
    if !sane(rate) {
        rate = r;
    }
    // Capture boxes sometimes write a rate that is a hair off the real one.
    for (a, b) in [(25u32, 1u32), (30000, 1001), (24000, 1001), (50, 1), (60000, 1001), (30, 1), (60, 1), (24, 1)] {
        let (x, y) = (rate.0 as f64 / rate.1 as f64, a as f64 / b as f64);
        if (x - y).abs() / y < 0.0004 {
            rate = (a, b);
            break;
        }
    }
    if !sane(rate) {
        rate = (25, 1);
    }
    let seconds = {
        let s = num(&film["duration"]);
        if s > 0. { s } else { num(&v["format"]["duration"]) }
    };
    let mut frames = num(&film["nb_frames"]) as u64;
    if frames == 0 {
        frames = (seconds * rate.0 as f64 / rate.1 as f64).round() as u64;
    }
    let name = text(&film["pix_fmt"]);
    let mut tags = vec![];
    for o in [&v["format"]["tags"], &film["tags"]] {
        if let Some(m) = o.as_object() {
            tags.extend(m.iter().map(|(k, v)| (k.to_lowercase(), v.as_str().unwrap_or("").to_string())));
        }
    }
    let rotation = film["side_data_list"].as_array().and_then(|l| l.iter().find_map(|d| d["rotation"].as_i64())).unwrap_or(0) as i32;
    Ok(Info {
        path: path.into(),
        codec: text(&film["codec_name"]),
        container: text(&v["format"]["format_name"]),
        w: num(&film["width"]) as u32,
        h: num(&film["height"]) as u32,
        pix: Pix::for_file(&name),
        full_range: film["color_range"] == "pc" || name.starts_with("yuvj"),
        sar: if film["sample_aspect_ratio"].is_string() { fraction(&film["sample_aspect_ratio"]) } else { (0, 1) },
        rate,
        frames,
        seconds,
        claims: film["field_order"].as_str().unwrap_or("unknown").into(),
        matrix: text(&film["color_space"]),
        transfer: text(&film["color_transfer"]),
        primaries: text(&film["color_primaries"]),
        rotation,
        sound: streams.iter().filter(|s| s["codec_type"] == "audio").map(|s| (text(&s["codec_name"]), num(&s["sample_rate"]) as u32, num(&s["channels"]) as u32)).collect(),
        video_index: num(&film["index"]) as u32,
        tags,
        bytes: num(&v["format"]["size"]) as u64,
        sound_late: (num(&film["start_time"]) - num(&v["format"]["start_time"])).clamp(-30., 30.),
    })
}

/// Raw pictures from a file, read ahead on a thread of its own.
pub struct Reader {
    child: Child,
    rx: Option<Receiver<Res<Vec<u8>>>>,
    back: SyncSender<Vec<u8>>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// How to read from the start instead, should a jump into the file find nothing.
    plod: Option<Box<(Tools, Info, ReadFrom)>>,
    /// Pictures of a raw tape that were not there and had to be bridged.
    pub lost: Arc<AtomicU64>,
}

pub struct ReadFrom {
    /// First picture and how many (0 for all).
    pub first: u64,
    pub count: u64,
    /// Extra filters, or empty.
    pub filter: String,
    pub pix: &'static str,
    pub bytes: usize,
    /// Every frame must be the right one, however long it takes to get there.
    pub exact: bool,
}

/// DVD files and camcorder streams have no index, and their clocks can start again in the middle.
pub fn stream(i: &Info) -> bool {
    ["mpeg", "vob", "h264", "hevc", "m4v"].iter().any(|n| i.container.contains(n)) && !i.container.contains("mp4")
}

impl Reader {
    pub fn open(t: &Tools, i: &Info, o: ReadFrom) -> Res<Self> {
        let mut r = Self::begin(t, i, &o)?;
        if stream(i) && !o.exact && o.first > 0 {
            r.plod = Some(Box::new((t.clone(), i.clone(), ReadFrom { exact: true, ..o })));
        }
        Ok(r)
    }

    fn begin(t: &Tools, i: &Info, o: &ReadFrom) -> Res<Self> {
        let mut c = t.command(&t.ffmpeg);
        c.args(["-v", "error", "-nostdin", "-noautorotate"]);
        // A jump into a stream lands beside the mark, up to a second late. So it aims a second early and drops what is
        // too much, and if every picture has to be the right one, the stream is read from its start.
        let stream = stream(i);
        let second = (i.rate.0 as u64).div_ceil(i.rate.1 as u64);
        let walk = stream && o.first > 0 && (o.exact || o.first <= second);
        let early = if stream && !walk && o.first > 0 { second } else { 0 };
        // Frames are counted from the first picture, also where the sound begins before it. Aims a little early, so
        // that rounding never skips a picture; from half a picture on, ffmpeg would hand the first one over twice.
        let raw = crate::dv::Dv::of(i);
        if raw.is_none() && !walk && (o.first > 0 || (!stream && i.sound_late > 0.)) {
            c.args(["-ss", &format!("{:.6}", (i.sound_late + ((o.first - early) as f64 - 0.3) * i.rate.1 as f64 / i.rate.0 as f64).max(0.))]);
        }
        match &raw {
            Some(_) => c.args(["-f", "dv", "-i", "pipe:0"]).stdin(Stdio::piped()),
            None => c.arg("-i").arg(source(&i.path)).stdin(Stdio::null()),
        };
        c.args(["-map", &format!("0:{}", i.video_index), "-fps_mode", "cfr", "-r", &format!("{}/{}", i.rate.0, i.rate.1)]);
        let mut filter = o.filter.clone();
        if walk || early > 0 {
            // After a jump, what is missing in front of the first picture counts too.
            let (from, drop) = if walk { ("", o.first) } else { (":start_time=0", early) };
            filter = format!("fps={}/{}{from},trim=start_frame={drop},setpts=PTS-STARTPTS{}{}", i.rate.0, i.rate.1, if filter.is_empty() { "" } else { "," }, filter);
        }
        if !filter.is_empty() {
            c.args(["-vf", &filter]);
        }
        if o.count > 0 {
            c.args(["-frames:v", &o.count.to_string()]);
        }
        c.args(["-f", "rawvideo", "-pix_fmt", o.pix, "pipe:1"]);
        let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("The part that reads video files did not start: {e}"))?;
        let lost = Arc::new(AtomicU64::new(0));
        if let Some(d) = raw {
            d.pour(o.first, o.count, child.stdin.take().unwrap(), Some(lost.clone()))?;
        }
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let (tx, rx) = sync_channel::<Res<Vec<u8>>>(12);
        let (back, spare) = sync_channel::<Vec<u8>>(16);
        let said = Arc::new(std::sync::Mutex::new(String::new()));
        let s2 = said.clone();
        std::thread::spawn(move || {
            let mut b = vec![0u8; 4096];
            while let Ok(n) = err.read(&mut b) {
                if n == 0 {
                    break;
                }
                let mut s = s2.lock().unwrap();
                if s.len() < 20000 {
                    s.push_str(&String::from_utf8_lossy(&b[..n]));
                }
            }
        });
        let bytes = o.bytes;
        let thread = std::thread::spawn(move || {
            let mut any = false;
            loop {
                let mut b = spare.try_recv().unwrap_or_default();
                b.resize(bytes, 0);
                if out.read_exact(&mut b).is_err() {
                    break;
                }
                any = true;
                if tx.send(Ok(b)).is_err() {
                    return;
                }
            }
            if !any {
                std::thread::sleep(std::time::Duration::from_millis(50));
                let s = said.lock().unwrap().clone();
                let _ = tx.send(Err(if s.is_empty() { "No pictures could be read from this file.".into() } else { s.lines().last().unwrap_or("").to_string() }));
            }
        });
        Ok(Self { child, rx: Some(rx), back, thread: Some(thread), plod: None, lost })
    }

    pub fn next(&mut self) -> Option<Res<Vec<u8>>> {
        let got = self.rx.as_ref().unwrap().recv().ok();
        self.or_plod(got)
    }
    fn or_plod(&mut self, got: Option<Res<Vec<u8>>>) -> Option<Res<Vec<u8>>> {
        match (got, self.plod.take()) {
            (Some(Err(_)), Some(p)) => match Self::begin(&p.0, &p.1, &p.2) {
                Ok(r) => {
                    *self = r;
                    self.next()
                }
                Err(e) => Some(Err(e)),
            },
            (got, _) => got,
        }
    }
    /// The same, but gives up as soon as `stop` is set, or when nothing has come for three minutes.
    pub fn next_unless(&mut self, stop: &AtomicBool) -> Option<Res<Vec<u8>>> {
        for _ in 0..1800 {
            match self.rx.as_ref().unwrap().recv_timeout(Duration::from_millis(100)) {
                Ok(r) => return self.or_plod(Some(r)),
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) if stop.load(Ordering::Relaxed) => return None,
                _ => {}
            }
        }
        Some(Err("Nothing could be read for three minutes. Is the disk with the tape still there?".into()))
    }
    /// Hands a used buffer back so that it need not be made again.
    pub fn recycle(&self, b: Vec<u8>) {
        let _ = self.back.try_send(b);
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        drop(self.rx.take());
        let _ = self.child.wait();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
