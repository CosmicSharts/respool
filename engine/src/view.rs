//! Any moment of a tape, before and after, and the film running from there. Works on a thread of its own and draws
//! straight onto pictures the window can show, so nothing is copied and the window never waits.

use crate::finish::{Finish, Raw};
use crate::gpu::{Gpu, Pic};
use crate::media::{Info, ReadFrom, Reader, Tools};
use crate::plan::Plan;
use crate::render::Line;
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What is to be looked at. A new `key` means that something about the tape or its plan has changed.
#[derive(Clone)]
pub struct Subject {
    pub key: u64,
    pub tape: u64,
    pub info: Arc<Info>,
    pub plan: Arc<Plan>,
    pub frames: u64,
}

enum Ask {
    Show(Subject, u64),
    Play(Subject, u64),
    Pause,
    /// Write the finished picture that is up into a file.
    Keep(PathBuf),
}

/// Two pictures the same size: as it was, and as it becomes.
#[derive(Clone)]
pub struct Pair {
    pub before: Pic,
    pub after: Pic,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub key: u64,
    pub tape: u64,
    /// Number of the finished picture (half-pictures counted) and which pair holds it.
    pub picture: u64,
    pub set: u64,
    pub pair: usize,
    pub playing: bool,
    /// How many seconds it took to have it ready.
    pub took: f32,
}

#[derive(Default)]
pub struct Board {
    pub shown: Option<Shown>,
    pub pairs: Vec<Pair>,
    pub set: u64,
    pub trouble: Option<String>,
    /// The driver of the graphics chip does not take the repairs, and why.
    pub refused: Option<String>,
    pub busy: bool,
    /// A picture that was written, or why it was not.
    pub kept: Option<Result<PathBuf, String>>,
}

pub struct Viewer {
    tx: Option<Sender<Ask>>,
    pub board: Arc<Mutex<Board>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

const PAIRS: usize = 10;

struct Run {
    key: u64,
    line: Line,
    raw: Raw,
    film: Option<Reader>,
    /// Next frame to feed, and raw frames kept for drawing the untouched side.
    next: u64,
    kept: VecDeque<(u64, Arc<Vec<u8>>)>,
    /// Next picture that comes out.
    out: u64,
}

struct Hand {
    gpu: Arc<Gpu>,
    tools: Tools,
    board: Arc<Mutex<Board>>,
    wake: Arc<dyn Fn() + Send + Sync>,
    rx: Receiver<Ask>,
    run: Option<Run>,
    /// Raw frames around the last still, so that a moved switch need not read the file again.
    cache: Option<(u64, u64, Vec<Arc<Vec<u8>>>)>,
    pairs: Vec<Pair>,
    size: (u32, u32),
    set: u64,
}

impl Viewer {
    /// `wake` is called whenever there is something new on the board.
    pub fn new(gpu: Arc<Gpu>, tools: Tools, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tx, rx) = channel();
        let board = Arc::new(Mutex::new(Board::default()));
        let mut hand = Hand { gpu, tools, board: board.clone(), wake, rx, run: None, cache: None, pairs: vec![], size: (0, 0), set: 0 };
        let thread = std::thread::Builder::new().name("viewer".into()).spawn(move || hand.live()).ok();
        Self { tx: Some(tx), board, thread }
    }
    pub fn show(&self, s: Subject, picture: u64) {
        self.board.lock().unwrap().busy = true;
        let _ = self.tx.as_ref().unwrap().send(Ask::Show(s, picture));
    }
    pub fn play(&self, s: Subject, picture: u64) {
        let _ = self.tx.as_ref().unwrap().send(Ask::Play(s, picture));
    }
    pub fn keep(&self, to: PathBuf) {
        let _ = self.tx.as_ref().unwrap().send(Ask::Keep(to));
    }
    pub fn pause(&self) {
        let _ = self.tx.as_ref().unwrap().send(Ask::Pause);
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Hand {
    fn live(&mut self) {
        if let Err(e) = self.gpu.warm() {
            let mut b = self.board.lock().unwrap();
            b.refused = Some(e);
            b.busy = false;
            drop(b);
            return (self.wake)();
        }
        let mut waiting: Option<Ask> = None;
        loop {
            let ask = match waiting.take() {
                Some(a) => a,
                None => match self.rx.recv() {
                    Ok(a) => a,
                    Err(_) => return,
                },
            };
            // Only the newest wish counts.
            let mut ask = ask;
            while !matches!(ask, Ask::Keep(_))
                && let Ok(a) = self.rx.try_recv()
            {
                ask = a;
            }
            let r = match ask {
                Ask::Show(s, p) => self.still(&s, p),
                Ask::Play(s, p) => self.play(&s, p),
                Ask::Pause => Ok(None),
                Ask::Keep(p) => {
                    let r = self.keep(&p).map(|_| p);
                    self.board.lock().unwrap().kept = Some(r);
                    (self.wake)();
                    Ok(None)
                }
            };
            match r {
                Ok(next) => waiting = next,
                Err(e) => {
                    let mut b = self.board.lock().unwrap();
                    b.trouble = Some(e);
                    b.busy = false;
                    drop(b);
                    (self.wake)();
                }
            }
        }
    }

    fn ready_pairs(&mut self, p: &Plan) {
        if self.size != (p.out_w, p.out_h) {
            self.size = (p.out_w, p.out_h);
            self.pairs = (0..PAIRS).map(|_| Pair { before: self.gpu.screen(p.out_w, p.out_h), after: self.gpu.screen(p.out_w, p.out_h) }).collect();
            self.set += 1;
            let mut b = self.board.lock().unwrap();
            b.pairs = self.pairs.clone();
            b.set = self.set;
            b.shown = None;
        }
    }

    fn start(&mut self, s: &Subject, picture: u64) {
        let per = s.plan.per_frame as u64;
        let first = (picture / per).saturating_sub(Line::lead(&s.plan));
        // Building the programs for the chip takes a moment, so the line is kept when only the place changes.
        let old = self.run.take();
        let mut line = match old {
            Some(r) if r.key == s.key => r.line.again(first),
            _ => Line::new(self.gpu.clone(), s.plan.clone(), first),
        };
        line.repair.total = i64::MAX;
        let raw = Raw::new(&self.gpu, &s.plan);
        self.run = Some(Run { key: s.key, line, raw, film: None, next: first, kept: VecDeque::new(), out: first * per });
    }

    /// The next raw frame: from what was kept, or from the file.
    fn fetch(&mut self, s: &Subject) -> Result<Option<Arc<Vec<u8>>>, String> {
        let r = self.run.as_mut().unwrap();
        if r.next >= s.frames {
            return Ok(None);
        }
        if let Some((tape, first, v)) = &self.cache {
            if *tape == s.tape && r.film.is_none() && r.next >= *first && r.next < first + v.len() as u64 {
                let f = v[(r.next - first) as usize].clone();
                r.next += 1;
                return Ok(Some(f));
            }
        }
        if r.film.is_none() {
            let i = &s.info;
            r.film = Some(Reader::open(&self.tools, i, ReadFrom { first: r.next, count: 0, filter: String::new(), pix: i.pix.name, bytes: i.pix.bytes(i.w, i.h), exact: false })?);
        }
        match r.film.as_mut().unwrap().next() {
            Some(Ok(f)) => {
                r.next += 1;
                Ok(Some(Arc::new(f)))
            }
            Some(Err(e)) => Err(e),
            None => Ok(None),
        }
    }

    /// Feeds one frame; finished pictures from number `from` on go into their pairs. Returns the numbers of those.
    fn feed(&mut self, s: &Subject, from: u64, upto: u64, still: bool) -> Result<Vec<u64>, String> {
        let f = self.fetch(s)?;
        let gpu = self.gpu.clone();
        let pairs = self.pairs.clone();
        let r = self.run.as_mut().unwrap();
        match &f {
            Some(f) => {
                let n = r.next - 1;
                r.kept.push_back((n, f.clone()));
                if r.kept.len() > 24 {
                    r.kept.pop_front();
                }
            }
            None => r.line.repair.total = (r.next * s.plan.per_frame as u64) as i64,
        }
        let mut done = vec![];
        let (raw, kept) = (&r.raw, &r.kept);
        let per = s.plan.per_frame as u64;
        r.line.feed(f.as_ref().map(|f| f.as_slice()), |g: &Gpu, b, fin: &Finish, p, n, pic| {
            let n = n as u64;
            done.push(n);
            if n < from || n > upto {
                return;
            }
            let pair = &pairs[n as usize % PAIRS];
            fin.screen(b, p, n as usize, pic, &pair.after);
            // Both halves of a frame look the same on the untouched side.
            if let Some((_, f)) = kept.iter().find(|k| k.0 == n / per) {
                raw.lay_out(g, b, p, f);
                fin.plain(b, p, n as usize, &raw.pic, still, &pair.before);
            }
        });
        if let Some(n) = done.last() {
            r.out = n + 1;
        }
        gpu.poll(false);
        Ok(done)
    }

    /// Writes the finished picture that is up as a PNG.
    fn keep(&self, to: &std::path::Path) -> Result<(), String> {
        let pic = {
            let b = self.board.lock().unwrap();
            let s = b.shown.ok_or("There is no picture yet.")?;
            b.pairs[s.pair].after.clone()
        };
        let row = (pic.w * 4).next_multiple_of(256);
        let g = &self.gpu;
        let buf = g.buffer((row * pic.h) as u64, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let mut enc = g.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            pic.tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
            wgpu::Extent3d { width: pic.w, height: pic.h, depth_or_array_layers: 1 },
        );
        let i = g.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        g.wait_for(i);
        let v = buf.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        let t = &self.tools;
        let mut c = t
            .command(&t.ffmpeg)
            .args(["-v", "error", "-nostdin", "-n", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", pic.w, pic.h), "-i", "pipe:0", "-frames:v", "1", "-pix_fmt", "rgb24"])
            .arg(to)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut pipe = c.stdin.take().unwrap();
        for l in v.chunks(row as usize) {
            pipe.write_all(&l[..pic.w as usize * 4]).map_err(|_| "The picture could not be written there.")?;
        }
        drop(pipe);
        if c.wait().is_ok_and(|s| s.success()) { Ok(()) } else { Err("The picture could not be written there.".into()) }
    }

    fn put_up(&self, s: &Subject, picture: u64, playing: bool, took: f32) {
        let mut b = self.board.lock().unwrap();
        b.shown = Some(Shown { key: s.key, tape: s.tape, picture, set: self.set, pair: picture as usize % PAIRS, playing, took });
        b.busy = false;
        b.trouble = None;
        drop(b);
        (self.wake)();
    }

    fn still(&mut self, s: &Subject, picture: u64) -> Result<Option<Ask>, String> {
        let begin = Instant::now();
        let per = s.plan.per_frame as u64;
        let picture = picture.min(s.frames * per - 1);
        self.ready_pairs(&s.plan);
        let near = self.run.as_ref().is_some_and(|r| r.key == s.key && r.out <= picture && picture < r.out + 6 && r.film.is_some());
        if !near {
            self.start(s, picture);
        }
        loop {
            let done = self.feed(s, picture, picture, true)?;
            if done.contains(&picture) {
                break;
            }
            // Something newer is wanted.
            if let Ok(a) = self.rx.try_recv() {
                return Ok(Some(a));
            }
            if self.run.as_ref().unwrap().line.repair.over() {
                return Err("This moment could not be read.".into());
            }
        }
        let r = self.run.as_ref().unwrap();
        if let Some((first, _)) = r.kept.front() {
            self.cache = Some((s.tape, *first, r.kept.iter().map(|k| k.1.clone()).collect()));
        }
        self.put_up(s, picture, false, begin.elapsed().as_secs_f32());
        Ok(None)
    }

    fn play(&mut self, s: &Subject, picture: u64) -> Result<Option<Ask>, String> {
        let per = s.plan.per_frame as u64;
        let last = s.frames * per - 1;
        self.ready_pairs(&s.plan);
        let near = self.run.as_ref().is_some_and(|r| r.key == s.key && r.out <= picture && picture < r.out + 6 && r.film.is_some());
        if !near {
            self.start(s, picture);
        }
        let hz = s.info.rate.0 as f64 / s.info.rate.1 as f64 * per as f64;
        let step = s.plan.every as u64;
        let mut ready: VecDeque<u64> = VecDeque::new();
        let mut clock: Option<(Instant, u64)> = None;
        loop {
            if let Ok(a) = self.rx.try_recv() {
                return Ok(Some(a));
            }
            // Keep a few pictures ahead, but never overwrite one that is still to be shown.
            let over = self.run.as_ref().unwrap().line.repair.over();
            if ready.len() < PAIRS - 4 && !over {
                let done = self.feed(s, picture, u64::MAX, false)?;
                ready.extend(done.into_iter().filter(|n| *n >= picture && n % step == 0));
            }
            let Some(n) = ready.front().copied() else {
                if over {
                    let mut b = self.board.lock().unwrap();
                    if let Some(x) = &mut b.shown {
                        x.playing = false;
                    }
                    drop(b);
                    (self.wake)();
                    return Ok(None);
                }
                continue;
            };
            let (t0, n0) = *clock.get_or_insert_with(|| (Instant::now() + Duration::from_millis(60), n));
            let due = t0 + Duration::from_secs_f64((n - n0) as f64 / hz);
            let now = Instant::now();
            if now >= due {
                ready.pop_front();
                // When the chip cannot keep up, time waits for the picture rather than skipping.
                if now > due + Duration::from_millis(250) {
                    clock = Some((now, n));
                }
                self.put_up(s, n, n < last, 0.);
            } else if ready.len() >= PAIRS - 4 {
                std::thread::sleep((due - now).min(Duration::from_millis(8)));
            }
        }
    }
}
