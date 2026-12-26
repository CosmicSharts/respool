//! The window: what it knows, what happens when something is pressed, and where everything sits.

use crate::icons::Icons;
use crate::stage::Stage;
use crate::system::{self, Awake};
use crate::tape::{self, Kept, State, Tape};
use crate::theme::Look;
use crate::words;
use crate::work::{LEAST_ROOM, Order, Said, Wake, What, Workers};
use egui::{Key, Modifiers, Rect, Ui, UiBuilder, pos2, vec2};
use restore_engine::gpu::Gpu;
use restore_engine::media::{Tools, dvd_piece};
use restore_engine::plan::Kind;
use restore_engine::render::{Job, free_name};
use restore_engine::view::Viewer;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Endings of films that come from tapes and cameras.
pub const ENDINGS: &[&str] = &["dv", "avi", "mov", "mp4", "m4v", "mpg", "mpeg", "m2v", "vob", "ts", "m2ts", "mts", "mkv", "dif", "wmv", "asf", "3gp", "mod", "tod"];

pub struct App {
    pub kept: Kept,
    pub look: Look,
    pub icons: Icons,
    pub workers: Option<Workers>,
    pub viewer: Option<Viewer>,
    /// Something without which nothing works, in words.
    pub blocked: Option<String>,
    pub chosen: Option<u64>,
    pub stage: Stage,
    pub running: bool,
    /// The last run was cut short, and the person has not said yet what to do.
    pub ask_continue: bool,
    /// The disk has no room for the next film: what to tell the person. Goes on by itself once there is room.
    pub full: Option<String>,
    awake: Option<Awake>,
    pub word: Option<(String, Instant, bool)>,
    /// What was finished in this run: films, seconds of tape, seconds of work.
    pub run: (usize, f64, f64),
    next_key: u64,
    free: Option<(Instant, PathBuf, Option<u64>)>,
    saved: Instant,
    looked_for: Instant,
    dirty: bool,
    ctx: egui::Context,
    pub thumbs: crate::list::Thumbs,
    /// How far the short before-and-after film is, while one is being made.
    pub clip: Option<f32>,
    /// This computer's speed is being tried out, or was.
    tried: bool,
    /// Files handed over by a second start of the program.
    handed: Option<std::sync::mpsc::Receiver<Vec<PathBuf>>>,
    /// Set when this program ends: from then on nothing is taken over any more.
    closing: Arc<AtomicBool>,
    /// The window was to be closed while tapes are being restored, and the person is asked first.
    pub ask_close: bool,
    /// They said yes.
    pub leave: bool,
    /// The Help page is up.
    pub help: bool,
    /// What the window's title says.
    title: String,
    /// Where to say that this way to the graphics chip is no good, if there is another one to try.
    pub other_way: Option<Arc<AtomicBool>>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, tools: Result<Tools, String>) -> Self {
        let ctx = cc.egui_ctx.clone();
        crate::theme::fonts(&ctx);
        let mut kept = Kept::load();
        let look = Look::new(kept.dark);
        look.apply(&ctx);
        let wake: Wake = {
            let c = ctx.clone();
            Arc::new(move || c.request_repaint())
        };
        let (mut workers, mut viewer, mut blocked) = (None, None, None);
        match (&tools, &cc.wgpu_render_state) {
            (Ok(t), Some(rs)) => {
                let (adapter, instance) = (rs.adapter.clone(), rs.instance.clone());
                workers = Some(Workers::new(t.clone(), wake.clone(), move || {
                    // The overnight work has a connection of its own, so that the window stays quick.
                    let _ = &instance;
                    Gpu::on(&adapter).map_err(|e| e.0).and_then(|g| g.warm().map(|_| g))
                }));
                let i = rs.adapter.get_info();
                if rs.device.limits().max_storage_textures_per_shader_stage >= 4 {
                    let g = Gpu::shared(rs.device.clone(), rs.queue.clone(), i.name, format!("{:?}", i.backend));
                    viewer = Some(Viewer::new(g, t.clone(), wake));
                }
            }
            (Err(e), _) => blocked = Some(e.clone()),
            (_, None) => blocked = Some("No graphics chip was found that this program can use.".into()),
        }
        let ask_continue = kept.running;
        for t in &mut kept.tapes {
            if matches!(t.state, State::Working | State::Waiting) {
                t.state = if ask_continue { State::Waiting } else { State::Ready };
            }
        }
        let mut s = Self {
            kept,
            look,
            icons: Icons::default(),
            workers,
            viewer,
            blocked,
            chosen: None,
            stage: Stage::default(),
            running: false,
            ask_continue,
            full: None,
            awake: None,
            word: None,
            run: (0, 0., 0.),
            next_key: 1,
            free: None,
            saved: Instant::now(),
            looked_for: Instant::now(),
            dirty: false,
            ctx,
            thumbs: Default::default(),
            clip: None,
            tried: false,
            handed: None,
            closing: Default::default(),
            ask_close: false,
            leave: false,
            help: false,
            title: String::new(),
            other_way: None,
        };
        if let Some(w) = &s.workers {
            for t in &s.kept.tapes {
                w.look(t.id, t.path.clone(), false);
            }
        }
        s.chosen = s.kept.tapes.first().map(|t| t.id);
        s
    }

    /// Looks now and then whether a second start has left files for this window.
    pub fn watch(&mut self, home: PathBuf) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (ctx, closing) = (self.ctx.clone(), self.closing.clone());
        self.handed = Some(rx);
        std::thread::spawn(move || {
            while !closing.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(200));
                for v in crate::launch::notes(&home.join("inbox")) {
                    if tx.send(v).is_err() {
                        return;
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    ctx.request_repaint();
                }
            }
        });
    }

    pub fn say(&mut self, words: impl Into<String>, bad: bool) {
        self.word = Some((words.into(), Instant::now(), bad));
    }

    pub fn tape(&self, id: u64) -> Option<&Tape> {
        self.kept.tapes.iter().find(|t| t.id == id)
    }
    pub fn tape_mut(&mut self, id: u64) -> Option<&mut Tape> {
        self.kept.tapes.iter_mut().find(|t| t.id == id)
    }
    pub fn current(&self) -> Option<&Tape> {
        self.tape(self.chosen?)
    }

    fn fresh_key(&mut self) -> u64 {
        self.next_key += 1;
        self.next_key
    }

    pub fn save(&mut self) {
        self.dirty = true;
    }

    /// Adds files, and everything that looks like a film in folders.
    pub fn add(&mut self, files: Vec<PathBuf>) {
        let mut all = vec![];
        for f in files {
            if f.is_dir() { walk(&f, 0, &mut all) } else { all.push(f) }
        }
        // The pieces of a DVD film are one tape.
        let mut had_piece = std::collections::HashSet::new();
        all = all.into_iter().map(first_piece).filter(|f| had_piece.insert(f.clone())).collect();
        let (mut added, mut had) = (vec![], None);
        for f in all {
            if let Some(t) = self.kept.tapes.iter().find(|t| t.path == f) {
                had = Some(t.id);
                continue;
            }
            self.kept.next += 1;
            let id = self.kept.next;
            self.kept.tapes.push(Tape::new(id, f.clone(), self.kept.usual.clone()));
            added.push((id, f));
        }
        if let Some((id, _)) = added.first() {
            self.choose(*id);
        } else if let Some(id) = had {
            self.choose(id);
            self.say("That tape is in the list already.", false);
        } else {
            self.say("No films were found there.", false);
        }
        if let Some(w) = &self.workers {
            for (id, f) in added {
                w.look(id, f, false);
            }
        }
        self.save();
    }

    pub fn choose(&mut self, id: u64) {
        if self.chosen != Some(id) {
            self.chosen = Some(id);
            self.stage.leave();
            // A tape that is looked at by the person is looked at first by the program too.
            if let (Some(w), Some(t)) = (&self.workers, self.tape(id))
                && t.survey.is_none()
                && t.looking.is_none()
                && t.state == State::Fresh
            {
                w.look(id, t.path.clone(), true);
            }
        }
    }

    pub fn remove(&mut self, id: u64) {
        if self.tape(id).is_some_and(|t| t.state == State::Working) {
            self.say("This tape is being restored. Press Stop first.", false);
            return;
        }
        if let Some(w) = &self.workers {
            w.forget(id);
        }
        tape::forget(id);
        let at = self.kept.tapes.iter().position(|t| t.id == id);
        self.kept.tapes.retain(|t| t.id != id);
        if self.chosen == Some(id) {
            self.chosen = at.and_then(|a| self.kept.tapes.get(a.min(self.kept.tapes.len().saturating_sub(1)))).map(|t| t.id);
            self.stage.leave();
        }
        self.save();
    }

    /// Takes over changed choices for one tape.
    pub fn changed(&mut self, id: u64) {
        let key = self.fresh_key();
        if let Some(t) = self.tape_mut(id) {
            t.rethink(key);
            if matches!(t.state, State::Done(_) | State::Stopped) {
                t.state = State::Ready;
            }
        }
        self.save();
    }

    /// Puts a finished or failed tape back in line, and reads it anew if it never could be read.
    pub fn again(&mut self, id: u64) {
        let new = self.tape(id).map(|t| (t.path.clone(), t.survey.is_none()));
        if let Some(t) = self.tape_mut(id) {
            t.state = if t.survey.is_some() { State::Ready } else { State::Fresh };
        }
        if let (Some((p, true)), Some(w)) = (new, &self.workers) {
            w.look(id, p, true);
        }
        self.save();
    }

    /// Everything that is to be done when the big button is pressed. What failed is tried again, if it can be read.
    pub fn todo(&self) -> Vec<u64> {
        let again = |t: &Tape| matches!(t.state, State::Trouble(_)) && t.survey.is_some() && !self.running;
        self.kept.tapes.iter().filter(|t| matches!(t.state, State::Fresh | State::Ready | State::Stopped | State::Waiting) || again(t)).map(|t| t.id).collect()
    }

    /// Where the finished film of a tape goes.
    pub fn target(&self, t: &Tape) -> PathBuf {
        let ext = if t.choices.kind == Kind::Edit { "mov" } else { "mp4" };
        let dir = self.kept.save_to.clone().unwrap_or_else(|| Some(t.place()).filter(|d| system::can_write(d)).unwrap_or_else(system::films));
        dir.join(format!("{} (restored).{ext}", t.stem()))
    }

    pub fn start(&mut self) {
        let todo = self.todo();
        if todo.is_empty() || self.workers.is_none() {
            return;
        }
        for t in &mut self.kept.tapes {
            if todo.contains(&t.id) {
                t.state = State::Waiting;
            }
        }
        // A trial of speed that is still going makes way.
        if let Some(w) = &self.workers {
            w.halt();
        }
        self.running = true;
        self.ask_continue = false;
        self.kept.running = true;
        self.run = (0, 0., 0.);
        self.awake = Some(Awake::new());
        self.stage.pause(&self.viewer);
        self.save();
        self.pump();
    }

    pub fn stop(&mut self) {
        if let Some(w) = &self.workers {
            w.halt();
        }
        for t in &mut self.kept.tapes {
            if t.state == State::Waiting {
                t.state = State::Ready;
            }
        }
        self.rest();
        self.save();
    }

    fn rest(&mut self) {
        self.running = false;
        self.kept.running = false;
        self.full = None;
        self.awake = None;
    }

    /// Where a tape's film goes, how much room it still needs while it is made, and how much there is.
    fn fits(&self, t: &Tape) -> (PathBuf, u64, Option<u64>) {
        // An unfinished film is carried on under its own name; otherwise nothing that exists is replaced.
        let want = self.target(t);
        let out = match &t.out {
            Some(o) if Job::work_folder(o).exists() && o.parent() == want.parent() && o.extension() == want.extension() => o.clone(),
            _ => free_name(&want),
        };
        // The parts, and then all of it once more while they are put together
        let need = (t.weight() * 21 / 10).saturating_sub(Job::there(&out)).max(t.weight() / 10) + LEAST_ROOM;
        let free = out.parent().and_then(system::free_space);
        (out, need, free)
    }

    /// Gives the next tape to the worker if it has nothing to do.
    fn pump(&mut self) {
        if !self.running || self.kept.tapes.iter().any(|t| t.state == State::Working) {
            return;
        }
        if self.full.is_some() && self.looked_for.elapsed() < Duration::from_secs(3) {
            return;
        }
        // The first that there is room for: a short film may still fit where a long one does not.
        let (mut next, mut short) = (None, None);
        for (k, t) in self.kept.tapes.iter().enumerate().filter(|(_, t)| t.state == State::Waiting && t.survey.is_some() && !t.quick) {
            let (out, need, free) = self.fits(t);
            if free.is_none_or(|f| f >= need) {
                next = Some((k, out));
                break;
            }
            short.get_or_insert((t.name(), need, free.unwrap_or(0)));
        }
        if let (None, Some((name, need, free))) = (&next, short) {
            self.looked_for = Instant::now();
            self.ctx.request_repaint_after(Duration::from_secs(3));
            self.full = Some(format!("Not enough room on the disk. {name} needs {} while it is made, and {} is free. It goes on by itself as soon as there is room.", words::size(need), words::size(free)));
            // Nothing happens until somebody makes room, so the computer may sleep.
            self.awake = None;
            return;
        }
        if self.full.take().is_some() {
            self.awake = Some(Awake::new());
        }
        let Some((k, out)) = next else {
            if !self.kept.tapes.iter().any(|t| t.state == State::Waiting) {
                self.rest();
                let (n, tape, work) = self.run;
                // Somebody busy with something else is told once, quietly.
                if self.ctx.input(|i| i.viewport().focused == Some(false)) {
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
                }
                if n > 0 {
                    self.say(format!("All done: {}, {} of tape in {}.", words::many(n, "film"), words::span(tape), words::span(work)), false);
                }
                self.save();
            }
            return;
        };
        let t = &self.kept.tapes[k];
        let order = Order { id: t.id, info: (**t.info.as_ref().unwrap()).clone(), survey: (**t.survey.as_ref().unwrap()).clone(), choices: t.choices.clone(), out: out.clone(), range: t.part(), what: What::Film };
        let t = &mut self.kept.tapes[k];
        t.out = Some(out);
        t.state = State::Working;
        t.progress = Default::default();
        self.workers.as_ref().unwrap().make(order);
        self.save();
    }

    /// What the worker needs to know about a tape, or nothing while it has not been looked through.
    fn order(&self, t: &Tape, out: PathBuf, range: (u64, u64), what: What) -> Option<Order> {
        Some(Order { id: t.id, info: (**t.info.as_ref()?).clone(), survey: (**t.survey.as_ref().filter(|_| !t.quick)?).clone(), choices: t.choices.clone(), out, range, what })
    }

    /// Lets this computer make a few seconds of film once, so that times can be told in advance.
    fn try_speed(&mut self) {
        if self.tried || self.running || self.kept.pace > 0. {
            return;
        }
        let o = self.kept.tapes.iter().find(|t| t.state == State::Ready).and_then(|t| self.order(t, system::home().join("trial"), t.part(), What::Trial));
        if let (Some(o), Some(w)) = (o, &self.workers) {
            w.make(o);
            self.tried = true;
        }
    }

    /// Where something extra for a tape goes: beside its film.
    fn beside(&self, t: &Tape, what: &str) -> PathBuf {
        free_name(&self.target(t).with_file_name(format!("{} {what}", t.stem())))
    }

    /// Fifteen seconds from here with a line wandering between before and after, to send to somebody.
    pub fn make_clip(&mut self) {
        let Some(t) = self.current() else { return };
        let hz = t.hz();
        let (_, n) = (0, t.frames());
        let long = ((15. * hz) as u64).min(n);
        let first = (t.at / t.per()).min(n - long);
        let mut t = t.clone();
        t.choices.kind = Kind::Mp4;
        let out = self.beside(&t, "(before and after).mp4");
        if let (Some(o), Some(w)) = (self.order(&t, out, (first, long), What::Compare), &self.workers) {
            w.make(o);
            self.clip = Some(0.);
        }
    }

    /// Writes the picture that is up into a file beside the film.
    pub fn keep_picture(&mut self) {
        let Some(t) = self.current() else { return };
        let s = (t.at / t.per()) as f64 / t.hz();
        let to = self.beside(t, &format!("at {}.png", words::time(s).replace(':', ".")));
        self.stage.pause(&self.viewer);
        if let Some(v) = &self.viewer {
            v.keep(to);
        }
    }

    fn listen(&mut self) {
        let Some(w) = &self.workers else { return };
        let all: Vec<Said> = w.rx.try_iter().collect();
        for s in all {
            match s {
                Said::Read(id, r) => {
                    let Some(t) = self.tape_mut(id) else { continue };
                    match r {
                        Ok(i) => {
                            t.info = Some(Arc::new(i));
                            t.looking = Some(0.);
                            if std::mem::take(&mut t.missing) {
                                t.state = State::Ready;
                            }
                        }
                        Err(e) => {
                            t.looking = None;
                            t.missing = !t.path.exists();
                            t.state = State::Trouble(e);
                        }
                    }
                }
                Said::Quick(id, s) => {
                    let key = self.fresh_key();
                    let Some(t) = self.tape_mut(id) else { continue };
                    let first = t.survey.is_none();
                    t.survey = Some(Arc::new(s));
                    t.quick = true;
                    t.rethink(key);
                    if first && t.at == 0 {
                        t.at = good_start(t);
                    }
                }
                Said::Looking(id, p) => {
                    if let Some(t) = self.tape_mut(id) {
                        t.looking = Some(p);
                    }
                }
                Said::Looked(id, r) => {
                    let key = self.fresh_key();
                    let watched = self.chosen == Some(id) && self.stage.touched;
                    let Some(t) = self.tape_mut(id) else { continue };
                    t.looking = None;
                    match r {
                        Ok((s, strip)) => {
                            // A tape that somebody has begun to look at closely keeps its moment.
                            let free = t.at == 0 || (t.at == good_start(t) && !watched);
                            t.survey = Some(Arc::new(s));
                            t.strip = Some(Arc::new(strip));
                            t.quick = false;
                            t.rethink(key);
                            if free {
                                t.at = good_start(t);
                            }
                            t.at = t.at.min((t.frames() * t.per()).saturating_sub(1));
                            if matches!(t.state, State::Fresh | State::Trouble(_)) {
                                t.state = State::Ready;
                            }
                        }
                        Err(e) => t.state = State::Trouble(e),
                    }
                    self.save();
                }
                Said::Making(id, p) => {
                    if let Some(t) = self.tape_mut(id)
                        && t.state == State::Working
                    {
                        t.progress = p;
                    }
                }
                Said::Made(id, r) => {
                    let Some(t) = self.tape_mut(id) else { continue };
                    let (seconds, work) = (t.part().1 as f64 / t.hz(), t.work());
                    match r {
                        Ok((p, took)) => {
                            t.out = Some(p);
                            t.state = State::Done(took);
                            self.run.0 += 1;
                            self.run.1 += seconds;
                            self.run.2 += took as f64;
                            if took > 5. {
                                self.kept.pace = (work / took as f64) as f32;
                            }
                        }
                        Err(e) if e == "Stopped." => t.state = State::Stopped,
                        Err(e) => {
                            let name = t.name();
                            t.state = State::Trouble(e.clone());
                            self.say(format!("{name}: {e}"), true);
                        }
                    }
                    self.free = None;
                    self.save();
                }
                Said::Full(id) => {
                    if let Some(t) = self.tape_mut(id) {
                        t.state = State::Waiting;
                    }
                    self.free = None;
                    self.save();
                }
                Said::Comparing(p) => self.clip = Some(p),
                Said::Compared(r) => {
                    self.clip = None;
                    self.free = None;
                    match r {
                        Ok(p) => {
                            self.say(format!("Saved: {}", p.display()), false);
                            system::reveal(&p);
                        }
                        Err(e) if e == "Stopped." => {}
                        Err(e) => self.say(e, true),
                    }
                }
                Said::Tried(p) => {
                    if p > 0. {
                        self.kept.pace = p;
                        self.save();
                    }
                }
            }
        }
        let kept = self.viewer.as_ref().and_then(|v| v.board.lock().unwrap().kept.take());
        match kept {
            Some(Ok(p)) => self.say(format!("Saved: {}", p.display()), false),
            Some(Err(e)) => self.say(e, true),
            None => {}
        }
        // A disk that was not connected may be back.
        if self.kept.tapes.iter().any(|t| t.missing) {
            if self.looked_for.elapsed() > Duration::from_secs(3) {
                self.looked_for = Instant::now();
                for t in self.kept.tapes.iter().filter(|t| t.missing && t.path.exists()) {
                    self.workers.as_ref().unwrap().look(t.id, t.path.clone(), true);
                }
            }
            self.ctx.request_repaint_after(Duration::from_secs(3));
        }
        self.try_speed();
        self.pump();
    }

    /// Free space where the films will go, looked up now and then.
    pub fn room(&mut self) -> Option<u64> {
        let dir = self.kept.save_to.clone().or_else(|| self.current().and_then(|t| t.path.parent()).map(Path::to_path_buf))?;
        if let Some((t, d, f)) = &self.free
            && *d == dir
            && t.elapsed() < Duration::from_secs(5)
        {
            return *f;
        }
        let f = system::free_space(&dir);
        self.free = Some((Instant::now(), dir, f));
        f
    }

    /// Seconds of work for a tape, from what this computer is doing or did before. Nothing if it never did any.
    pub fn guess(&self, t: &Tape) -> Option<f64> {
        let now = self.kept.tapes.iter().find(|t| t.state == State::Working && t.progress.speed > 0.1);
        let pace = now.and_then(|t| Some(t.progress.speed as f64 * t.plan.as_ref()?.work())).unwrap_or(self.kept.pace as f64);
        (pace > 0. && t.plan.is_some()).then(|| t.work() / pace)
    }

    pub fn ask_for_tapes(&mut self) {
        let mut d = rfd::FileDialog::new().set_title("Choose your tapes");
        d = d.add_filter("Films from tapes and cameras", ENDINGS).add_filter("Any file", &["*"]);
        if let Some(v) = d.pick_files() {
            self.add(v);
        }
    }
    pub fn ask_for_folder(&mut self) {
        let mut d = rfd::FileDialog::new().set_title("Where the finished films go");
        if let Some(f) = &self.kept.save_to {
            d = d.set_directory(f);
        }
        if let Some(f) = d.pick_folder() {
            self.kept.save_to = Some(f);
            self.free = None;
            self.save();
        }
    }

    fn keys(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::NONE, Key::F1) {
            self.help = !self.help;
        }
        if self.help {
            // Nothing behind the page listens.
            self.help = !hit(Modifiers::NONE, Key::Escape);
            return;
        }
        if self.ask_close && hit(Modifiers::NONE, Key::Escape) {
            self.ask_close = false;
        }
        if hit(Modifiers::COMMAND, Key::O) {
            self.ask_for_tapes();
        }
        let Some(id) = self.chosen else { return };
        if hit(Modifiers::NONE, Key::Delete) || hit(Modifiers::NONE, Key::Backspace) {
            self.remove(id);
            return;
        }
        let Some(t) = self.tape(id) else { return };
        let (per, hz, last) = (t.per(), t.hz().round() as u64, (t.frames() * t.per()).saturating_sub(1));
        let at = t.at;
        let second = hz * per;
        let mut to = None;
        // Longer combinations come first, because a plain key also matches while Shift is held.
        if hit(Modifiers::SHIFT, Key::ArrowRight) {
            to = Some(at + second);
        } else if hit(Modifiers::SHIFT, Key::ArrowLeft) {
            to = Some(at.saturating_sub(second));
        } else if hit(Modifiers::NONE, Key::ArrowRight) {
            to = Some(at + 1);
        } else if hit(Modifiers::NONE, Key::ArrowLeft) {
            to = Some(at.saturating_sub(1));
        } else if hit(Modifiers::NONE, Key::Home) {
            to = Some(0);
        } else if hit(Modifiers::NONE, Key::End) {
            to = Some(last);
        }
        let up = hit(Modifiers::NONE, Key::ArrowUp);
        if up || hit(Modifiers::NONE, Key::ArrowDown) {
            let ids: Vec<u64> = self.kept.tapes.iter().map(|t| t.id).collect();
            let k = ids.iter().position(|x| *x == id).unwrap_or(0);
            let n = if up { k.saturating_sub(1) } else { (k + 1).min(ids.len() - 1) };
            self.choose(ids[n]);
            return;
        }
        if let Some(n) = to {
            self.go(n.min(last));
        }
        if hit(Modifiers::NONE, Key::Space) {
            self.stage.play = !self.stage.play;
        }
        if hit(Modifiers::NONE, Key::Z) {
            self.stage.closer(None);
        }
        self.stage.original = ctx.input(|i| i.key_down(Key::O) && i.modifiers.is_none());
    }

    /// Shows another moment of the chosen tape.
    pub fn go(&mut self, picture: u64) {
        self.stage.play = false;
        if let Some(id) = self.chosen
            && let Some(t) = self.tape_mut(id)
        {
            t.at = picture.min((t.frames() * t.per()).saturating_sub(1));
        }
    }

    fn drops(&mut self, ui: &Ui) {
        let files: Vec<PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !files.is_empty() {
            self.add(files);
        }
    }

    /// Whatever has to go on whether or not anybody can see the window. While it is covered or put away nothing is
    /// drawn, and only this is called.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.listen();
        if let Some(e) = self.viewer.as_ref().and_then(|v| v.board.lock().unwrap().refused.take()) {
            eprintln!("{e}");
            self.viewer = None;
            if let Some(o) = &self.other_way {
                // The program starts itself again, another way.
                o.store(true, Ordering::Relaxed);
                self.leave = true;
                self.kept.save();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.blocked = Some("The graphics chip of this computer does not take the repairs. A newer driver for it may help.".into());
            }
        }
        let handed: Vec<Vec<PathBuf>> = self.handed.as_ref().map(|r| r.try_iter().collect()).unwrap_or_default();
        for v in handed.into_iter().filter(|v| !v.is_empty()) {
            self.add(v);
        }
        let mut close = self.running && !self.leave && ctx.input(|i| i.viewport().close_requested());
        #[cfg(target_os = "macos")]
        {
            let (files, quit) = crate::mac::asked(ctx, self.running && !self.leave);
            close |= quit;
            if !files.is_empty() {
                self.add(files);
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            }
        }
        if close {
            self.ask_close = true;
            for c in [egui::ViewportCommand::CancelClose, egui::ViewportCommand::Minimized(false), egui::ViewportCommand::Focus] {
                ctx.send_viewport_cmd(c);
            }
            ctx.request_repaint();
        }
        self.ask_close &= self.running;
        let at = self.kept.tapes.iter().find(|t| t.state == State::Working).map(|t| 100 * t.progress.done / t.progress.total.max(1));
        let title = at.map_or("Respool".to_string(), |p| format!("{p}% - Respool"));
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        if self.dirty && self.saved.elapsed() > Duration::from_millis(400) {
            self.kept.save();
            self.dirty = false;
            self.saved = Instant::now();
        } else if self.dirty {
            ctx.request_repaint_after(Duration::from_millis(450));
        }
    }

    pub fn frame(&mut self, ui: &mut Ui, rs: Option<&eframe::egui_wgpu::RenderState>) {
        self.drops(ui);
        self.keys(ui);
        let all = ui.max_rect();
        let bar = Rect::from_min_size(all.min, vec2(all.width(), 58.));
        let foot = Rect::from_min_max(pos2(all.min.x, all.max.y - 24.), all.max);
        let news = if self.asks() { crate::bars::BANNER } else { 0. };
        let mid = Rect::from_min_max(pos2(all.min.x, bar.max.y + news), pos2(all.max.x, foot.min.y));
        let part = |ui: &mut Ui, name: &str, r: Rect, f: &mut dyn FnMut(&mut Ui)| {
            ui.scope_builder(UiBuilder::new().id_salt(name).max_rect(r), |ui| {
                ui.set_clip_rect(r.intersect(ui.clip_rect()));
                f(ui)
            });
        };
        if self.kept.tapes.is_empty() {
            part(ui, "empty", mid, &mut |ui| self.empty(ui, mid));
        } else {
            let left = Rect::from_min_max(mid.min, pos2(mid.min.x + 272., mid.max.y));
            let right = Rect::from_min_max(pos2(mid.max.x - 262., mid.min.y), mid.max);
            let centre = Rect::from_min_max(pos2(left.max.x, mid.min.y), pos2(right.min.x, mid.max.y));
            part(ui, "list", left, &mut |ui| self.list(ui, left));
            part(ui, "side", right, &mut |ui| self.side(ui, right));
            part(ui, "stage", centre, &mut |ui| crate::stage::show(self, ui, centre, rs));
        }
        part(ui, "bar", bar, &mut |ui| self.bar(ui, bar));
        part(ui, "foot", foot, &mut |ui| self.foot(ui, foot));
        self.over(ui, all);
        if self.help {
            self.help_page(ui, all);
        }
    }
}

/// The piece a DVD film begins with, if this is one of its pieces.
fn first_piece(p: PathBuf) -> PathBuf {
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    match dvd_piece(name) {
        Some((set, _)) => Some(p.with_file_name(format!("{set}1{}", &name[8..]))).filter(|q| q.is_file()).unwrap_or(p),
        None => p,
    }
}

/// The first moment worth looking at: a little way in, past any empty tape. Once the whole tape is known, a clear and
/// lively one while the camera is calm, and one that looks like the rest of its scene: not somebody's back.
fn good_start(t: &Tape) -> u64 {
    let Some(s) = &t.survey else { return 0 };
    let c = s.scenes.iter().find(|c| !c.blank && c.count as f64 > 2. * t.hz()).or(s.scenes.first());
    let usual = c.map_or(0, |c| c.first + (c.count / 3).min((4. * t.hz()) as u64));
    let Some(strip) = t.strip.as_ref().filter(|p| p.count() > 3 && s.path.len() as u64 == s.frames) else {
        return usual * t.per();
    };
    let half = (0.5 * t.hz()) as u64;
    let scene = |f: u64| s.scenes.partition_point(|c| c.first <= f).checked_sub(1);
    let size = strip.w as usize * strip.h as usize;
    let light = |k: usize| strip.picture(k).map(|p| p.chunks_exact(3).map(|p| 0.3 * p[0] as f32 + 0.6 * p[1] as f32 + 0.1 * p[2] as f32).collect::<Vec<f32>>());
    let mut usual_look = vec![(vec![0f32; size], 0f32); s.scenes.len()];
    for k in 0..strip.count() {
        if let (Some(c), Some(l)) = (scene(k as u64 * strip.every as u64), light(k)) {
            usual_look[c].0.iter_mut().zip(&l).for_each(|(a, b)| *a += b);
            usual_look[c].1 += 1.;
        }
    }
    let longest = s.scenes.iter().filter(|c| !c.blank).map(|c| c.count).max().unwrap_or(0);
    let worth = |k: usize| -> Option<f32> {
        let f = k as u64 * strip.every as u64;
        let which = scene(f)?;
        let c = &s.scenes[which];
        if c.blank || c.count < longest / 3 || f < c.first + half || f + half >= c.first + c.count || s.flashes.iter().any(|p| (p / t.per()).abs_diff(f) <= half) {
            return None;
        }
        let (w, h) = (strip.w as usize, strip.h as usize);
        let light = light(k)?;
        let (sum, many) = &usual_look[which];
        let odd = light.iter().zip(sum).map(|(a, b)| (a - b / many).abs()).sum::<f32>() / light.len() as f32;
        let mean = light.iter().sum::<f32>() / light.len() as f32;
        let spread = (light.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / light.len() as f32).sqrt();
        let fine = (0..h).flat_map(|y| (1..w).map(move |x| y * w + x)).map(|i| (light[i] - light[i - 1]).abs()).sum::<f32>() / light.len() as f32;
        let near = &s.path[(f - half) as usize..(f + half) as usize];
        let sway = near.iter().map(|m| m[0].hypot(m[1])).sum::<f32>() / near.len().max(1) as f32 / t.info.as_ref()?.w as f32;
        let dim = ((mean - 30.) / 60.).clamp(0., 1.);
        Some(dim * ((spread / 55.).min(1.) + (fine / 9.).min(1.5)) - 150. * sway - odd / 15. - 0.3 * k as f32 / strip.count() as f32)
    };
    let best = (0..strip.count()).filter_map(|k| Some((k, worth(k)?))).max_by(|a, b| a.1.total_cmp(&b.1));
    best.map_or(usual, |b| b.0 as u64 * strip.every as u64) * t.per()
}

/// The menus of a DVD.
fn menu(name: &str) -> bool {
    let n = name.to_uppercase();
    n == "VIDEO_TS.VOB" || (n.starts_with("VTS_") && n.ends_with("_0.VOB"))
}

fn walk(d: &Path, deep: usize, out: &mut Vec<PathBuf>) {
    let Ok(r) = std::fs::read_dir(d) else { return };
    let mut v: Vec<PathBuf> = r.flatten().map(|e| e.path()).collect();
    v.sort();
    for p in v {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name.starts_with('.') || name.ends_with("(in progress)") {
            continue;
        }
        if p.is_dir() {
            if deep < 6 {
                walk(&p, deep + 1, out);
            }
        } else if p.extension().is_some_and(|e| ENDINGS.contains(&e.to_string_lossy().to_lowercase().as_str())) && !name.contains("(restored)") && !name.contains("(before and after)") && !menu(&name) {
            out.push(p);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.tick(ctx);
    }
    fn ui(&mut self, ui: &mut Ui, f: &mut eframe::Frame) {
        let rs = f.wgpu_render_state().cloned();
        self.frame(ui, rs.as_ref());
    }
    fn on_exit(&mut self) {
        self.closing.store(true, Ordering::Relaxed);
        if let Some(w) = &self.workers {
            w.halt();
        }
        // `running` stays as it is: after the next start the program offers to carry on.
        if let Some(r) = self.ctx.input(|i| i.viewport().inner_rect) {
            self.kept.window = Some([r.width(), r.height()]);
        }
        self.kept.save();
    }
    fn persist_egui_memory(&self) -> bool {
        false
    }
}
