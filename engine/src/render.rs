//! A whole film from start to end: read, repair, write. Works in parts of about a minute, so that a stop, a power cut
//! or a restart never costs more than the part it was in. The original is only ever read.

use crate::finish::{Compare, Finish};
use crate::gpu::{Batch, Gpu, Pic};
use crate::media::{Info, ReadFrom, Reader, Res, Tools};
use crate::plan::{Choices, Kind, Plan};
use crate::repair::{Repair, Stage};
use crate::survey::Survey;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The repair with its finishing passes: raw frames in, finished pictures out in order.
pub struct Line {
    pub repair: Repair,
    pub finish: Finish,
    pub plan: Arc<Plan>,
}

impl Line {
    /// `first` is the number of the first frame that will be fed.
    pub fn new(gpu: Arc<Gpu>, plan: Arc<Plan>, first: u64) -> Self {
        let mut repair = Repair::new(gpu.clone(), plan.layout, plan.settings.clone(), plan.stage);
        repair.start_at(first as i64 * plan.per_frame as i64);
        Self { repair, finish: Finish::new(&gpu, &plan), plan }
    }

    /// The same line set to begin somewhere else.
    pub fn again(mut self, first: u64) -> Self {
        self.repair.start_at(first as i64 * self.plan.per_frame as i64);
        self
    }

    /// Frames that must be fed before the first one that is wanted, so that its neighbours are known.
    pub fn lead(plan: &Plan) -> u64 {
        match (plan.stage, plan.layout.striped) {
            (Stage::Whole, _) => 0,
            (_, true) => 9,
            _ => 16,
        }
    }

    /// Feeds one frame, or `None` after the end. `each` gets every repaired picture with its number.
    pub fn feed(&mut self, frame: Option<&[u8]>, mut each: impl FnMut(&Gpu, &mut Batch, &Finish, &Plan, usize, &Pic)) -> wgpu::SubmissionIndex {
        let (f, p) = (&self.finish, &*self.plan);
        self.repair.step(frame, p.stage, |g, b, n, pic| {
            let done = f.clean(b, p, pic);
            each(g, b, f, p, n as usize, done);
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    /// Finished pictures so far and in all.
    pub done: u64,
    pub total: u64,
    /// Seconds of tape finished in each second of work.
    pub speed: f32,
    /// Seconds still to go.
    pub left: f32,
    /// Putting the parts and the sound together.
    pub joining: bool,
}

/// How the film is written, once it is known what this machine can do.
#[derive(Clone, Debug, PartialEq)]
pub struct Encoder {
    pub args: Vec<String>,
    pub deep: bool,
    pub sound: Vec<String>,
    pub name: String,
}

impl Encoder {
    /// Parts need a kind of file that counts time in pictures. In others it is rounded, and the film would stumble.
    fn ending(&self) -> &'static str {
        if self.name.starts_with("prores") { "mov" } else { "mp4" }
    }
    pub fn find(t: &Tools, kind: Kind, plan: &Plan) -> Res<Self> {
        let out = t.command(&t.ffmpeg).args(["-v", "error", "-encoders"]).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
        let have = String::from_utf8_lossy(&out.stdout).to_string();
        let has = |n: &str| have.lines().any(|l| l.split_whitespace().nth(1) == Some(n));
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let area = plan.out_w as f32 * plan.out_h as f32 * plan.rate.0 as f32 / plan.rate.1 as f32;
        // Bits a second for makers that cannot aim for even quality
        let rate = |k: f32| format!("{}k", (area * k * if plan.tape { 1. } else { 1.6 } / 1000.) as u32);
        // Films from digital cameras hold more fine detail than any tape did, and need finer writing to keep it.
        let q = |tape: u32, digital: u32| if plan.tape { tape } else { digital }.to_string();
        let hz = (plan.rate.0 as f32 / plan.rate.1 as f32).round() as u32;
        let g = (hz * 2).to_string();
        let mut tries: Vec<(&str, Vec<String>, bool)> = vec![];
        if kind == Kind::Small {
            tries.push(("hevc_videotoolbox", s(&["-q:v", &q(52, 58), "-profile:v", "main10", "-tag:v", "hvc1", "-g", &g, "-allow_sw", "1"]), true));
            tries.push(("hevc_nvenc", s(&["-preset", "p5", "-rc", "vbr", "-cq", &q(25, 23), "-b:v", "0", "-profile:v", "main10", "-tag:v", "hvc1", "-g", &g]), true));
            tries.push(("hevc_qsv", s(&["-global_quality", &q(25, 23), "-profile:v", "main10", "-tag:v", "hvc1", "-g", &g]), true));
            tries.push(("hevc_amf", s(&["-quality", "quality", "-rc", "cqp", "-qp_i", &q(23, 21), "-qp_p", &q(25, 23), "-tag:v", "hvc1", "-g", &g]), false));
            tries.push(("libx265", s(&["-preset", "faster", "-crf", &q(22, 21), "-tag:v", "hvc1", "-g", &g]), true));
            tries.push(("hevc_mf", s(&["-hw_encoding", "1", "-rate_control", "quality", "-quality", &q(54, 60), "-b:v", &rate(0.11), "-tag:v", "hvc1", "-g", &g]), false));
            tries.push(("hevc_mf", s(&["-hw_encoding", "1", "-b:v", &rate(0.11), "-tag:v", "hvc1", "-g", &g]), false));
            tries.push(("hevc_mf", s(&["-b:v", &rate(0.11), "-tag:v", "hvc1", "-g", &g]), false));
        }
        match kind {
            // Where a computer cannot write the smaller kind, a film of the usual kind is better than none in the morning.
            Kind::Mp4 | Kind::Small => {
                tries.push(("h264_videotoolbox", s(&["-q:v", &q(62, 68), "-profile:v", "high", "-g", &g, "-allow_sw", "1"]), false));
                tries.push(("h264_nvenc", s(&["-preset", "p5", "-rc", "vbr", "-cq", &q(20, 18), "-b:v", "0", "-g", &g]), false));
                tries.push(("h264_qsv", s(&["-global_quality", &q(20, 18), "-g", &g]), false));
                tries.push(("h264_amf", s(&["-quality", "quality", "-rc", "cqp", "-qp_i", &q(19, 17), "-qp_p", &q(21, 19), "-g", &g]), false));
                tries.push(("libx264", s(&["-preset", "faster", "-crf", &q(18, 17), "-g", &g]), false));
                tries.push(("h264_mf", s(&["-hw_encoding", "1", "-rate_control", "quality", "-quality", &q(60, 66), "-b:v", &rate(0.16), "-g", &g]), false));
                tries.push(("h264_mf", s(&["-hw_encoding", "1", "-b:v", &rate(0.16), "-g", &g]), false));
                tries.push(("h264_mf", s(&["-rate_control", "quality", "-quality", &q(66, 72), "-b:v", &rate(0.2), "-g", &g]), false));
                tries.push(("h264_mf", s(&["-b:v", &rate(0.2), "-g", &g]), false));
                tries.push(("libopenh264", s(&["-b:v", &rate(0.25), "-g", &g]), false));
            }
            Kind::Edit => {
                tries.push(("prores_videotoolbox", s(&["-profile:v", "standard"]), true));
                tries.push(("prores_ks", s(&["-profile:v", "standard", "-vendor", "apl0"]), true));
            }
        }
        let sound = match kind {
            Kind::Edit => s(&["-c:a", "pcm_s16le"]),
            _ if has("aac_at") => s(&["-c:a", "aac_at", "-b:a", "224k"]),
            _ if has("aac_mf") => s(&["-c:a", "aac_mf", "-b:a", "192k", "-ac", "2"]),
            // The built-in maker can hang on a single channel, so it always gets two.
            _ => s(&["-c:a", "aac", "-b:a", "224k", "-ac", "2"]),
        };
        for (name, mut args, deep) in tries {
            if !has(name) {
                continue;
            }
            args.splice(0..0, s(&["-c:v", name]));
            // Being listed does not mean it works here: let it write five small pictures first.
            let ok = t
                .command(&t.ffmpeg)
                .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i", &format!("color=gray:s={}x{}:r=25,format={}", plan.out_w, plan.out_h, if deep { "p010le" } else { "nv12" }), "-frames:v", "5"])
                .args(&args)
                .args(["-f", "null", "-"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                return Ok(Self { args, deep, sound, name: name.into() });
            }
        }
        Err("No way to write this kind of film was found on this computer. Try another kind of file.".into())
    }
}

pub struct Job {
    pub tools: Tools,
    pub gpu: Arc<Gpu>,
    pub info: Info,
    pub survey: Survey,
    pub choices: Choices,
    pub out: PathBuf,
    /// First frame and how many.
    pub range: (u64, u64),
    /// Before and after in one film, with a line wandering between them, instead of the finished film alone.
    pub compare: bool,
    /// Where the line between them stands, 0 to 1; without it, it wanders to and fro.
    pub line: Option<f32>,
    /// Seconds in each part. A stop never costs more than one of them.
    pub part: u32,
}

impl Job {
    /// The folder that holds the parts until the film is whole.
    pub fn work_folder(out: &Path) -> PathBuf {
        // With its ending, or two kinds of film from one tape would get in each other's way.
        let name = out.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        out.with_file_name(format!("{name} (in progress)"))
    }
    /// How much of a film lies there already from a run that was cut short, in bytes.
    pub fn there(out: &Path) -> u64 {
        std::fs::read_dir(Self::work_folder(out)).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum()
    }
    fn part_frames(&self) -> u64 {
        (self.info.rate.0 as u64 * self.part as u64 / self.info.rate.1 as u64).max(1)
    }
    /// What the finished file will weigh, roughly, in bytes.
    pub fn weight(&self, plan: &Plan) -> u64 {
        let seconds = self.range.1 as f64 * self.info.rate.1 as f64 / self.info.rate.0 as f64;
        plan.weight(seconds, self.choices.kind)
    }
}

/// The program that writes at the moment, within reach of others, so that it can be ended when it no longer answers.
type Grip = Arc<Mutex<Option<Child>>>;

fn let_go(g: &Grip) {
    if let Some(c) = g.lock().unwrap().as_mut() {
        let _ = c.kill();
    }
}

/// With nothing read and nothing written for this long, a disk or a network has gone.
const STUCK: Duration = Duration::from_secs(180);

struct Part {
    child: Grip,
    pipe: Option<ChildStdin>,
    temp: PathBuf,
    done: PathBuf,
}

fn part_name(work: &Path, e: &Encoder, k: u64) -> PathBuf {
    work.join(format!("part-{k:04}.{}", e.ending()))
}

impl Part {
    fn open(t: &Tools, plan: &Plan, e: &Encoder, work: &Path, k: u64, grip: &Grip) -> Res<Self> {
        let done = part_name(work, e, k);
        let temp = work.join(format!("part-{k:04}.unfinished.{}", e.ending()));
        let mut child = t
            .command(&t.ffmpeg)
            .args(["-v", "error", "-nostdin", "-y", "-f", "rawvideo", "-pix_fmt", if e.deep { "p010le" } else { "nv12" }])
            .args(["-s", &format!("{}x{}", plan.out_w, plan.out_h), "-r", &format!("{}/{}", plan.rate.0, plan.rate.1)])
            .args(["-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-i", "pipe:0"])
            .args(&e.args)
            .args(["-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"])
            .arg(&temp)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("The part that writes the film did not start: {e}"))?;
        let pipe = child.stdin.take();
        *grip.lock().unwrap() = Some(child);
        Ok(Self { child: grip.clone(), pipe, temp, done })
    }
    fn write(&mut self, b: &[u8]) -> Res<()> {
        let r = self.pipe.as_mut().unwrap().write_all(b);
        r.map_err(|_| self.trouble())
    }
    /// Waits for the program to end, without holding on to it meanwhile.
    fn over(&mut self) -> bool {
        drop(self.pipe.take());
        loop {
            match self.child.lock().unwrap().as_mut().map(|c| c.try_wait()) {
                Some(Ok(Some(s))) => return s.success(),
                Some(Ok(None)) => {}
                _ => return false,
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn trouble(&mut self) -> String {
        self.over();
        let mut s = String::new();
        if let Some(mut e) = self.child.lock().unwrap().as_mut().and_then(|c| c.stderr.take()) {
            let _ = std::io::Read::read_to_string(&mut e, &mut s);
        }
        let l = s.lines().last().unwrap_or("").to_string();
        if l.contains("No space left") { "The disk is full.".into() } else { format!("The film could not be written. {l}").trim().into() }
    }
    fn finish(mut self) -> Res<()> {
        if !self.over() {
            return Err(self.trouble());
        }
        std::fs::rename(&self.temp, &self.done).map_err(|e| format!("A part could not be kept: {e}"))
    }
}

enum Ready {
    Picture(u64, wgpu::Buffer),
    End,
}

/// Writes pictures as they come from the graphics chip, each minute into a part of its own.
#[allow(clippy::too_many_arguments)]
fn writer(t: Tools, plan: Arc<Plan>, e: Encoder, work: PathBuf, first: u64, per_part: u64, total: u64, rx: Receiver<Ready>, back: Sender<wgpu::Buffer>, grip: Grip) -> Res<()> {
    let mut waiting: std::collections::BTreeMap<u64, wgpu::Buffer> = Default::default();
    let mut next = first;
    let mut part: Option<Part> = None;
    for r in rx {
        let Ready::Picture(n, b) = r else { break };
        waiting.insert(n, b);
        while let Some(b) = waiting.remove(&next) {
            if part.is_none() {
                part = Some(Part::open(&t, &plan, &e, &work, next / per_part, &grip)?);
            }
            let r = {
                let v = b.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
                part.as_mut().unwrap().write(&v)
            };
            b.unmap();
            let _ = back.send(b);
            if let Err(e) = r {
                let _ = std::fs::remove_file(&part.as_ref().unwrap().temp);
                return Err(e);
            }
            next += 1;
            if next % per_part == 0 || next == total {
                part.take().unwrap().finish()?;
            }
        }
    }
    if let Some(mut p) = part {
        // Stopped in the middle of a part: it will be made again.
        p.over();
        let _ = std::fs::remove_file(&p.temp);
    }
    Ok(())
}

/// Notes when something happened, for those who want to know where the time goes (RESTORE_SAY).
fn note(what: &str) {
    static BEGIN: std::sync::OnceLock<Option<Instant>> = std::sync::OnceLock::new();
    if let Some(t) = BEGIN.get_or_init(|| std::env::var_os("RESTORE_SAY").map(|_| Instant::now())) {
        eprintln!("{:7.2} s  {what}", t.elapsed().as_secs_f32());
    }
}

/// Makes the whole film. Parts that are already there from an earlier run are kept.
pub fn render(job: &Job, stop: &Arc<AtomicBool>, mut tell: impl FnMut(Progress)) -> Res<PathBuf> {
    note("begins");
    let plan = Arc::new(Plan::new(&job.info, &job.survey, &job.choices));
    let e = Encoder::find(&job.tools, job.choices.kind, &plan)?;
    note(&format!("writes with {}", e.name));
    let work = Job::work_folder(&job.out);
    std::fs::create_dir_all(&work).map_err(|e| format!("Nothing can be written there: {e}"))?;
    // Parts only fit together if everything about them is the same.
    let recipe =
        serde_json::json!({"survey": job.survey, "choices": job.choices, "encoder": e.args, "range": job.range, "compare": job.compare, "line": job.line, "part": job.part, "size": [plan.out_w, plan.out_h], "version": env!("CARGO_PKG_VERSION")}).to_string();
    let kept = work.join("recipe.json");
    if std::fs::read_to_string(&kept).map(|s| s != recipe).unwrap_or(true) {
        for f in std::fs::read_dir(&work).map_err(|e| e.to_string())?.flatten() {
            if ["part-", "sound"].iter().any(|s| f.file_name().to_string_lossy().starts_with(s)) {
                let _ = std::fs::remove_file(f.path());
            }
        }
        std::fs::write(&kept, &recipe).map_err(|e| format!("Nothing can be written there: {e}"))?;
    }
    let (a, n) = job.range;
    if n == 0 || a + n > job.survey.frames {
        return Err("That stretch lies beyond the end of the tape.".into());
    }
    let hz = job.info.rate.0 as f64 / job.info.rate.1 as f64;
    // The sound is made meanwhile, by a helper of its own.
    let quit = Arc::new(AtomicBool::new(false));
    let sound = {
        let (t, i, how, w, s) = (job.tools.clone(), job.info.clone(), e.sound.clone(), work.clone(), quit.clone());
        let ending = if job.choices.kind == Kind::Edit { "mov" } else { "mp4" };
        let (heard, strength) = (job.survey.heard.clone(), if job.choices.sound { job.choices.strength.clamp(0., 1.5) } else { 0. });
        std::thread::Builder::new().name("sound".into()).spawn(move || {
            let r = crate::sound::write(&t, &i, a as f64 / hz, n as f64 / hz, &heard, strength, &how, ending, &w, &s);
            note("the sound is ready");
            r
        })
    }
    .map_err(|e| e.to_string())?;
    let per_frame = (plan.per_frame / plan.every).max(1) as u64;
    let total = n * per_frame;
    let per_part = job.part_frames() * per_frame;
    let parts = total.div_ceil(per_part);
    let mut k = 0;
    let mut finished = 0;
    while k < parts {
        if part_name(&work, &e, k).exists() {
            k += 1;
            continue;
        }
        // A run of missing parts is made in one go.
        let mut z = k + 1;
        while z < parts && !part_name(&work, &e, z).exists() {
            z += 1;
        }
        let (from, to) = (k * per_part, (z * per_part).min(total));
        let already: u64 = (0..parts).filter(|j| part_name(&work, &e, *j).exists()).map(|j| per_part.min(total - j * per_part)).sum();
        let r = stretch(job, &plan, &e, &work, a, from, to, per_part, total, stop, |done, speed| {
            let rest = total - already - done;
            let hz = plan.rate.0 as f32 / plan.rate.1 as f32;
            tell(Progress { done: already + done, total, speed, left: rest as f32 / hz / speed.max(0.01), joining: false });
        });
        if r.is_err() || stop.load(Ordering::Relaxed) {
            quit.store(true, Ordering::Relaxed);
            let _ = sound.join();
            return Err(r.err().unwrap_or("Stopped.".into()));
        }
        finished += to - from;
        k = z;
    }
    let _ = finished;
    tell(Progress { done: total, total, speed: 0., left: 0., joining: true });
    note("all parts are there");
    let tracks = sound.join().map_err(|_| "The sound could not be written.".to_string())??;
    let film = join(job, &e, &work, parts, &tracks)?;
    note("joined");
    clear(&work);
    Ok(film)
}

/// How fast this computer really is: makes a few seconds of the film in a folder for scraps and tells how much work
/// it did in a second (see `Plan::work`).
pub fn trial(job: &Job, scraps: &Path, stop: &Arc<AtomicBool>) -> Res<f32> {
    let plan = Arc::new(Plan::new(&job.info, &job.survey, &job.choices));
    let e = Encoder::find(&job.tools, job.choices.kind, &plan)?;
    std::fs::create_dir_all(scraps).map_err(|e| e.to_string())?;
    let per_frame = (plan.per_frame / plan.every).max(1) as u64;
    let to = (job.range.1 * per_frame).min(5 * plan.rate.0 as u64 / plan.rate.1 as u64);
    let mut speed = 0.;
    let r = stretch(job, &plan, &e, scraps, job.range.0, 0, to, to.max(1), to, stop, |_, s| speed = s);
    clear(scraps);
    r?;
    Ok(speed * plan.work() as f32)
}

/// Takes away what we put into the work folder, and the folder itself if nothing else is in it.
pub fn clear(work: &Path) {
    for f in std::fs::read_dir(work).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_string();
        let part = n.strip_prefix("part-").and_then(|r| r.strip_suffix(".mp4").or(r.strip_suffix(".mov"))).is_some_and(|r| r.trim_end_matches(".unfinished").chars().all(|c| c.is_ascii_digit()));
        let sound = n.strip_prefix("sound-").and_then(|r| r.split_once('.')).is_some_and(|(k, e)| k.parse::<u32>().is_ok() && matches!(e, "mp4" | "mov"));
        if part || sound || matches!(n.as_str(), "recipe.json" | "parts.txt" | "chapters.txt" | "sound.txt") || n.starts_with("whole.unfinished.") {
            let _ = std::fs::remove_file(f.path());
        }
    }
    let _ = std::fs::remove_dir(work);
}

#[allow(clippy::too_many_arguments)]
fn stretch(job: &Job, plan: &Arc<Plan>, e: &Encoder, work: &Path, a: u64, from: u64, to: u64, per_part: u64, total: u64, stop: &Arc<AtomicBool>, mut tell: impl FnMut(u64, f32)) -> Res<()> {
    let gpu = &job.gpu;
    let per_frame = (plan.per_frame / plan.every).max(1) as u64;
    let first_frame = a + from / per_frame;
    let start = first_frame.saturating_sub(Line::lead(plan));
    let last_frame = a + to.div_ceil(per_frame);
    // A few frames past the end know what comes next.
    let count = (last_frame + Line::lead(plan)).min(job.survey.frames) - start;
    let i = &job.info;
    let mut film = Reader::open(&job.tools, i, ReadFrom { first: start, count, filter: String::new(), pix: i.pix.name, bytes: i.pix.bytes(i.w, i.h), exact: true })?;
    let mut line = Line::new(gpu.clone(), plan.clone(), start);
    note("programs ready");
    let size = Finish::size(plan, e.deep);
    let out = gpu.buffer(size, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let (back, free) = channel();
    const POOL: usize = 14;
    for _ in 0..POOL {
        back.send(gpu.buffer(size, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST)).unwrap();
    }
    let (tx, rx) = channel::<Ready>();
    let grip = Grip::default();
    let hand = {
        let (t, p, e, w, b, c) = (job.tools.clone(), plan.clone(), e.clone(), work.to_path_buf(), back.clone(), grip.clone());
        std::thread::Builder::new().name("writer".into()).spawn(move || writer(t, p, e, w, from, per_part, total, rx, b, c)).unwrap()
    };
    let begin = Instant::now();
    let mut warm: Option<(Instant, u64)> = None;
    let (mut fed, mut sent) = (start, from);
    let mut waiting: std::collections::VecDeque<wgpu::SubmissionIndex> = Default::default();
    let mut trouble = None;
    // Raw frames for the untouched side, until their finished pictures come out.
    let both = job.compare.then(|| Compare::new(gpu, plan, e.deep, job.line));
    let mut kept: std::collections::VecDeque<(u64, Vec<u8>)> = Default::default();
    while sent < to && !stop.load(Ordering::Relaxed) {
        let f = if fed < start + count { film.next_unless(stop) } else { None };
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let f = match f {
            Some(Ok(f)) => {
                fed += 1;
                Some(f)
            }
            Some(Err(e)) => {
                trouble = Some(e);
                break;
            }
            None => {
                line.repair.total = line.repair.total.min(fed as i64 * plan.per_frame as i64);
                None
            }
        };
        let f_none = f.is_none();
        if let (Some(_), Some(f)) = (&both, &f) {
            kept.push_back((fed - 1, f.clone()));
            if kept.len() > 24 {
                kept.pop_front();
            }
        }
        let mut used = vec![];
        let mut stuck = false;
        let index = line.feed(f.as_deref(), |g, b, fin, p, n, pic| {
            if n as u64 % p.every as u64 != 0 {
                return;
            }
            let q = (n as u64 / p.every as u64).wrapping_sub(a * per_frame);
            if (n as u64) < a * plan.per_frame as u64 || q < from || q >= to {
                return;
            }
            let since = Instant::now();
            let to_ = loop {
                if let Ok(b) = free.try_recv() {
                    break b;
                }
                g.poll(false);
                if let Ok(b) = free.recv_timeout(Duration::from_millis(2)) {
                    break b;
                }
                if since.elapsed() > STUCK {
                    stuck = true;
                    return;
                }
                // If nothing can be written any more, no buffer will ever come back.
                if stop.load(Ordering::Relaxed) || hand.is_finished() {
                    return;
                }
            };
            fin.bytes(b, p, n, pic, e.deep, &out);
            if let (Some(c), Some((_, f))) = (&both, kept.iter().find(|k| k.0 == n as u64 / p.per_frame as u64)) {
                c.draw(g, b, fin, p, n, f, q as f32 * p.rate.1 as f32 / p.rate.0 as f32, e.deep, &out);
            }
            b.copy_buffer(&out, &to_, size);
            used.push((q, to_));
        });
        for (q, b) in used {
            sent = q + 1;
            let (tx, c) = (tx.clone(), b.clone());
            b.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                if r.is_ok() {
                    let _ = tx.send(Ready::Picture(q, c));
                }
            });
        }
        if let Some(f) = f {
            film.recycle(f);
        }
        if stuck {
            trouble = Some("Nothing could be written for three minutes. Is the disk still there?".into());
            break;
        }
        if f_none && line.repair.over() && sent < to {
            // The file gave fewer pictures than the first look counted. A handful is made good with the last one, so
            // that the film stays whole; more than that must be said.
            let short = to - sent;
            if sent == from || short > 12 * per_frame {
                let hz = i.rate.0 as f64 / i.rate.1 as f64;
                trouble = Some(format!("Only the first {} could be read, though there was more at the first look. Has the file changed?", crate::media::clock(a as f64 / hz + sent as f64 / per_frame as f64 / hz)));
                break;
            }
            for q in sent..to {
                let Ok(t) = free.recv_timeout(STUCK) else {
                    break;
                };
                let mut b = gpu.batch();
                b.copy_buffer(&out, &t, size);
                b.submit();
                let (tx, c) = (tx.clone(), t.clone());
                t.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                    if r.is_ok() {
                        let _ = tx.send(Ready::Picture(q, c));
                    }
                });
                gpu.poll(true);
            }
            sent = to;
        }
        waiting.push_back(index);
        if waiting.len() > 5 {
            gpu.wait_for(waiting.pop_front().unwrap());
        } else {
            gpu.poll(false);
        }
        if warm.is_none() && sent > from + 24 {
            warm = Some((Instant::now(), sent));
            note("24 pictures are out");
        }
        let hz = plan.rate.0 as f32 / plan.rate.1 as f32;
        let speed = match warm {
            Some((t, s)) if sent > s + 10 => (sent - s) as f32 / hz / t.elapsed().as_secs_f32().max(0.001),
            _ => (sent - from) as f32 / hz / begin.elapsed().as_secs_f32().max(0.001),
        };
        tell(sent - from, speed);
        if hand.is_finished() {
            break;
        }
    }
    note("last picture sent to the chip");
    gpu.poll(true);
    note("last picture out");
    let _ = tx.send(Ready::End);
    drop(tx);
    if trouble.is_some() || stop.load(Ordering::Relaxed) {
        // What it is writing will be thrown away, so there is no need to let it finish.
        let_go(&grip);
    }
    let r = hand.join().map_err(|_| "The film could not be written.".to_string())?;
    if stop.load(Ordering::Relaxed) {
        // Whatever it complained about came from being cut off.
        return Ok(());
    }
    if let Some(t) = trouble {
        return Err(t);
    }
    r
}

/// The chapters of a film that takes `range` out of a tape: where each begins and ends, and its name. Chapters shorter
/// than `least` join their neighbour.
fn marks(scenes: &[crate::survey::Scene], (a, n): (u64, u64), least: u64) -> Vec<(u64, u64, String)> {
    let mut marks: Vec<(u64, u64, String)> = vec![];
    let mut number = 0;
    for c in scenes {
        number += !c.blank as u32;
        let (x, y) = (c.first.max(a), (c.first + c.count).min(a + n));
        if x >= y {
            continue;
        }
        match (c.blank, marks.last_mut()) {
            (false, _) => marks.push((x - a, y - a, c.filmed.clone().unwrap_or(format!("Scene {number}")))),
            // Nobody wants to jump to an empty stretch: it belongs to the scene before it.
            (true, Some(l)) => l.1 = y - a,
            (true, None) => {}
        }
    }
    // Nor to a moment that is over at once.
    let mut k = 0;
    while marks.len() > 1 && k < marks.len() {
        if marks[k].1 - marks[k].0 >= least {
            k += 1;
            continue;
        }
        let (x, y, _) = marks.remove(k);
        if k > 0 { marks[k - 1].1 = y } else { marks[0].0 = x }
    }
    if let Some(l) = marks.first_mut() {
        l.0 = 0;
    }
    marks
}

/// Puts the parts together with the sound, the chapters and the dates.
fn join(job: &Job, e: &Encoder, work: &Path, parts: u64, sound: &[PathBuf]) -> Res<PathBuf> {
    let list = work.join("parts.txt");
    let mut s = String::from("ffconcat version 1.0\n");
    for k in 0..parts {
        // The bare name: the list lies beside the parts, whatever the folder is called.
        s += &format!("file '{}'\n", part_name(work, e, k).file_name().unwrap().to_string_lossy());
    }
    std::fs::write(&list, s).map_err(|e| e.to_string())?;
    let hz = job.info.rate.0 as f64 / job.info.rate.1 as f64;
    let (a, n) = job.range;
    let mut chapters = String::from(";FFMETADATA1\n");
    let filmed = job.survey.scenes.iter().find(|c| c.first < a + n && c.first + c.count > a).and_then(|c| c.filmed.clone());
    for (x, y, title) in marks(&job.survey.scenes, (a, n), (1.5 * hz) as u64) {
        chapters += &format!("[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle={title}\n", (x as f64 / hz * 1000.) as u64, (y as f64 / hz * 1000.) as u64);
    }
    let notes = work.join("chapters.txt");
    std::fs::write(&notes, chapters).map_err(|e| e.to_string())?;
    let ext = job.out.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or("mp4".into());
    let temp = work.join(format!("whole.unfinished.{ext}"));
    let mut c = job.tools.command(&job.tools.ffmpeg);
    c.args(["-v", "error", "-nostdin", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list);
    for s in sound {
        c.arg("-i").arg(s);
    }
    c.arg("-i").arg(&notes).args(["-map", "0:v:0"]);
    for k in 0..sound.len() {
        c.args(["-map", &format!("{}:a:0", k + 1)]);
    }
    // Only the film's own notes are left behind: without the `g` the names of the chapters would go as well.
    c.args(["-map_metadata:g", "-1", "-map_chapters", &(sound.len() + 1).to_string(), "-c", "copy"]);
    if let Some(d) = filmed {
        c.args(["-metadata", &format!("creation_time={}", d.replace(' ', "T"))]);
    }
    if job.choices.kind == Kind::Small {
        c.args(["-tag:v", "hvc1"]);
    }
    if ext == "mp4" || ext == "mov" {
        c.args(["-movflags", "+faststart"]);
    }
    let o = c.arg(&temp).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        let l = String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("").to_string();
        return Err(if l.contains("No space left") { "The disk is full.".into() } else { format!("The parts could not be joined. {l}") });
    }
    // Never replace anything: if the name has been taken meanwhile, choose another.
    let to = free_name(&job.out);
    std::fs::rename(&temp, &to).map_err(|e| format!("The film could not be put in place: {e}"))?;
    Ok(to)
}

/// The same name if it is free, else with a number behind it.
pub fn free_name(p: &Path) -> PathBuf {
    if !p.exists() {
        return p.into();
    }
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
    (2..).map(|k| p.with_file_name(format!("{stem} {k}{ext}"))).find(|q| !q.exists()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survey::Scene;

    fn scene(first: u64, count: u64, blank: bool) -> Scene {
        Scene { first, count, blank, ..Default::default() }
    }

    #[test]
    fn chapters_begin_where_scenes_do() {
        let of = |v: &[(u64, u64, bool)], range| marks(&v.iter().map(|s| scene(s.0, s.1, s.2)).collect::<Vec<_>>(), range, 38);
        let m = |v: &[(u64, u64, &str)]| v.iter().map(|x| (x.0, x.1, x.2.to_string())).collect::<Vec<_>>();
        // One scene, and a tiny one at the start, in the middle, at the end
        assert_eq!(of(&[(0, 100, false)], (0, 100)), m(&[(0, 100, "Scene 1")]));
        assert_eq!(of(&[(0, 10, false), (10, 90, false)], (0, 100)), m(&[(0, 100, "Scene 2")]));
        assert_eq!(of(&[(0, 60, false), (60, 10, false), (70, 60, false)], (0, 130)), m(&[(0, 70, "Scene 1"), (70, 130, "Scene 3")]));
        assert_eq!(of(&[(0, 90, false), (90, 10, false)], (0, 100)), m(&[(0, 100, "Scene 1")]));
        assert_eq!(of(&[(0, 5, false), (5, 5, false), (10, 5, false)], (0, 15)), m(&[(0, 15, "Scene 3")]));
        // Empty tape belongs to the scene before it and has no number; at the start it belongs to the first scene
        assert_eq!(of(&[(0, 50, true), (50, 100, false), (150, 50, true), (200, 100, false)], (0, 300)), m(&[(0, 200, "Scene 1"), (200, 300, "Scene 2")]));
        // Only a stretch of the tape
        assert_eq!(of(&[(0, 100, false), (100, 100, false), (200, 100, false)], (50, 200)), m(&[(0, 50, "Scene 1"), (50, 150, "Scene 2"), (150, 200, "Scene 3")]));
        assert!(of(&[(0, 100, true)], (0, 100)).is_empty());
    }
}
