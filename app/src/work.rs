//! The two workers behind the window: one looks at new tapes, the other restores them one after the other.

use crate::system;
use crate::tape::{keep_survey, kept_survey};
use restore_engine::gpu::Gpu;
use restore_engine::media::{Info, Tools, probe};
use restore_engine::plan::Choices;
use restore_engine::render::{Job, Progress, render, trial};
use restore_engine::survey::{Strip, Survey, survey};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub enum Said {
    Read(u64, Result<Info, String>),
    /// A first idea from a few seconds of tape.
    Quick(u64, Survey),
    Looking(u64, f32),
    Looked(u64, Result<(Survey, Strip), String>),
    Making(u64, Progress),
    Made(u64, Result<(PathBuf, f32), String>),
    /// The disk ran full before this film was done. What is there of it is kept.
    Full(u64),
    /// How far the short before-and-after film is, and that it is there.
    Comparing(f32),
    Compared(Result<PathBuf, String>),
    /// How much work this computer does in a second.
    Tried(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// The whole restored film.
    Film,
    /// A short one that shows before and after.
    Compare,
    /// A few seconds only, to learn how fast this computer is.
    Trial,
}

pub struct Order {
    pub id: u64,
    pub info: Info,
    pub survey: Survey,
    pub choices: Choices,
    pub out: PathBuf,
    /// First frame and how many.
    pub range: (u64, u64),
    pub what: What,
}

/// Below this many free bytes nothing more is written.
pub const LEAST_ROOM: u64 = 300_000_000;

/// Something to be told whenever there is news.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Workers {
    pub rx: Receiver<Said>,
    look: Arc<(Mutex<Vec<(u64, PathBuf)>>, std::sync::Condvar)>,
    /// Told to drop the tape it is looking at.
    pub drop_look: Arc<Mutex<Option<u64>>>,
    make: Sender<Order>,
    pub stop: Arc<Mutex<Arc<AtomicBool>>>,
    /// Name of the graphics chip that does the work, once known.
    pub chip: Arc<Mutex<Result<String, String>>>,
}

impl Workers {
    pub fn new(tools: Tools, wake: Wake, gpu: impl Fn() -> Result<Arc<Gpu>, String> + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let look: Arc<(Mutex<Vec<(u64, PathBuf)>>, std::sync::Condvar)> = Default::default();
        let drop_look: Arc<Mutex<Option<u64>>> = Default::default();
        {
            let (t, q, w, tx, d) = (tools.clone(), look.clone(), wake.clone(), tx.clone(), drop_look.clone());
            std::thread::Builder::new().name("looker".into()).spawn(move || looker(t, q, d, w, tx)).unwrap();
        }
        let (make, orders) = channel::<Order>();
        let stop = Arc::new(Mutex::new(Arc::new(AtomicBool::new(false))));
        let chip = Arc::new(Mutex::new(Err(String::new())));
        {
            let (stop, chip) = (stop.clone(), chip.clone());
            std::thread::Builder::new().name("maker".into()).spawn(move || maker(tools, orders, stop, chip, wake, tx, gpu)).unwrap();
        }
        Self { rx, look, drop_look, make, stop, chip }
    }
    /// Puts a tape in line to be looked at. With `now` it goes first.
    pub fn look(&self, id: u64, path: PathBuf, now: bool) {
        let mut q = self.look.0.lock().unwrap();
        q.retain(|x| x.0 != id);
        if now {
            q.insert(0, (id, path))
        } else {
            q.push((id, path))
        }
        self.look.1.notify_one();
    }
    pub fn forget(&self, id: u64) {
        self.look.0.lock().unwrap().retain(|x| x.0 != id);
        *self.drop_look.lock().unwrap() = Some(id);
    }
    pub fn make(&self, o: Order) {
        *self.stop.lock().unwrap() = Arc::new(AtomicBool::new(false));
        let _ = self.make.send(o);
    }
    pub fn halt(&self) {
        self.stop.lock().unwrap().store(true, Ordering::Relaxed);
    }
}

fn looker(t: Tools, q: Arc<(Mutex<Vec<(u64, PathBuf)>>, std::sync::Condvar)>, dropped: Arc<Mutex<Option<u64>>>, wake: Wake, tx: Sender<Said>) {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).div_ceil(2).clamp(2, 10);
    loop {
        let (id, path) = {
            let mut g = q.0.lock().unwrap();
            while g.is_empty() {
                g = q.1.wait(g).unwrap();
            }
            g.remove(0)
        };
        let say = |s: Said| {
            let ok = tx.send(s).is_ok();
            wake();
            ok
        };
        let info = match probe(&t, &path) {
            Ok(i) => i,
            Err(e) => {
                if !say(Said::Read(id, Err(e))) {
                    return;
                }
                continue;
            }
        };
        if !say(Said::Read(id, Ok(info.clone()))) {
            return;
        }
        if let Some(s) = kept_survey(id, &info) {
            say(Said::Looked(id, Ok(s)));
            continue;
        }
        let never = AtomicBool::new(false);
        // A few seconds from a little way in are enough to start with.
        if info.frames > 600 {
            // The beginning may be empty tape. Then a place further in will do.
            for first in [(info.frames / 20).min(1500), info.frames / 4, info.frames / 2, info.frames * 3 / 4] {
                match survey(&t, &info, Some((first, 120)), threads, &never, |_| {}) {
                    Ok((s, _)) if s.full_scenes() > 0 => {
                        say(Said::Quick(id, s));
                        break;
                    }
                    _ => {}
                }
            }
        }
        let gone = AtomicBool::new(false);
        let mut last = Instant::now();
        let r = survey(&t, &info, None, threads, &gone, |p| {
            if *dropped.lock().unwrap() == Some(id) {
                gone.store(true, Ordering::Relaxed);
            }
            if last.elapsed().as_millis() > 200 {
                last = Instant::now();
                say(Said::Looking(id, p));
            }
        });
        if gone.load(Ordering::Relaxed) {
            continue;
        }
        if let Ok((s, strip)) = &r {
            keep_survey(id, &info, s, strip);
        }
        if !say(Said::Looked(id, r)) {
            return;
        }
    }
}

fn maker(tools: Tools, orders: Receiver<Order>, stop: Arc<Mutex<Arc<AtomicBool>>>, chip: Arc<Mutex<Result<String, String>>>, wake: Wake, tx: Sender<Said>, gpu: impl Fn() -> Result<Arc<Gpu>, String>) {
    let mut held: Option<Arc<Gpu>> = None;
    for o in orders {
        let g = match &held {
            Some(g) => g.clone(),
            None => match gpu() {
                Ok(g) => {
                    *chip.lock().unwrap() = Ok(g.name.clone());
                    held = Some(g.clone());
                    g
                }
                Err(e) => {
                    *chip.lock().unwrap() = Err(e.clone());
                    let _ = tx.send(match o.what {
                        What::Film => Said::Made(o.id, Err(e)),
                        What::Compare => Said::Compared(Err(e)),
                        What::Trial => Said::Tried(0.),
                    });
                    wake();
                    continue;
                }
            },
        };
        let flag = stop.lock().unwrap().clone();
        let (id, what) = (o.id, o.what);
        let begin = Instant::now();
        let (mut last, mut checked, mut full) = (Instant::now(), Instant::now(), false);
        let job = Job { tools: tools.clone(), gpu: g, info: o.info, survey: o.survey, choices: o.choices, out: o.out, range: o.range, compare: what == What::Compare, line: None, part: 60 };
        if what == What::Trial {
            let _ = tx.send(Said::Tried(trial(&job, &job.out, &flag).unwrap_or(0.)));
            wake();
            continue;
        }
        let r = render(&job, &flag, |p| {
            // Stops in good time, so that the computer itself still has room to breathe.
            if checked.elapsed().as_secs() >= 2 {
                checked = Instant::now();
                if system::free_space(&job.out).is_some_and(|f| f < LEAST_ROOM) {
                    full = true;
                    flag.store(true, Ordering::Relaxed);
                }
            }
            if last.elapsed().as_millis() > 250 || p.joining {
                last = Instant::now();
                let _ = tx.send(if what == What::Compare { Said::Comparing(p.done as f32 / p.total.max(1) as f32) } else { Said::Making(id, p) });
                wake();
            }
        });
        let full = r.is_err() && (full || r.as_ref().is_err_and(|e| e.starts_with("The disk is full")));
        let said = match (what, full) {
            (What::Compare, true) => Said::Compared(Err("The disk is full.".into())),
            (What::Compare, _) => Said::Compared(r),
            (_, true) => Said::Full(id),
            _ => Said::Made(id, r.map(|p| (p, begin.elapsed().as_secs_f32()))),
        };
        if tx.send(said).is_err() {
            return;
        }
        wake();
    }
}
