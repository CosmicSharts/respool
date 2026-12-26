//! One tape in the list, and the list as it is kept between two starts.

use crate::system;
use crate::words;
use restore_engine::media::{Info, dvd_piece};
use restore_engine::plan::{Choices, Plan};
use restore_engine::render::Progress;
use restore_engine::survey::{Strip, Survey};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum State {
    /// Just added, not looked at yet.
    Fresh,
    Ready,
    Waiting,
    Working,
    /// Finished, with the seconds it took.
    Done(f32),
    Stopped,
    Trouble(String),
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tape {
    pub id: u64,
    pub path: PathBuf,
    pub choices: Choices,
    pub state: State,
    pub out: Option<PathBuf>,
    #[serde(skip)]
    pub info: Option<Arc<Info>>,
    #[serde(skip)]
    pub survey: Option<Arc<Survey>>,
    /// Only a few seconds of the tape have been looked at so far.
    #[serde(skip)]
    pub quick: bool,
    #[serde(skip)]
    pub looking: Option<f32>,
    #[serde(skip)]
    pub strip: Option<Arc<Strip>>,
    #[serde(skip)]
    pub progress: Progress,
    /// The plan for this survey and these choices, with a number that changes whenever it does.
    #[serde(skip)]
    pub plan: Option<Arc<Plan>>,
    #[serde(skip)]
    pub key: u64,
    /// The file was not there: its disk may come back.
    #[serde(skip)]
    pub missing: bool,
    /// The moment being looked at, in finished pictures.
    pub at: u64,
}

impl Tape {
    pub fn new(id: u64, path: PathBuf, choices: Choices) -> Self {
        Self { id, path, choices, state: State::Fresh, out: None, info: None, survey: None, quick: false, looking: None, strip: None, progress: Progress::default(), plan: None, key: 0, missing: false, at: 0 }
    }
    pub fn name(&self) -> String {
        if self.disc().is_some() { format!("{} (DVD)", self.stem()) } else { self.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }
    }
    /// The name without its ending, for the finished film. A DVD is called what its folder is called.
    pub fn stem(&self) -> String {
        let name = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_string()).filter(|s| !s.is_empty()).unwrap_or("Tape".into());
        match self.disc() {
            Some((d, 1)) => name(&d),
            Some((d, n)) => format!("{}, film {n}", name(&d)),
            None => name(&self.path),
        }
    }
    /// For a film on a DVD: the folder of the disc, and which film of the disc it is.
    fn disc(&self) -> Option<(PathBuf, u32)> {
        let n = self.path.file_name()?.to_str()?;
        dvd_piece(n)?;
        let d = self.path.parent()?;
        let d = if d.file_name().is_some_and(|x| x.eq_ignore_ascii_case("VIDEO_TS")) { d.parent()? } else { d };
        Some((d.into(), n[4..6].parse().ok()?))
    }
    /// The folder beside which the finished film belongs.
    pub fn place(&self) -> PathBuf {
        self.disc().map(|d| d.0).or(self.path.parent().map(Path::to_path_buf)).unwrap_or_default()
    }
    pub fn frames(&self) -> u64 {
        match (&self.survey, &self.info) {
            (Some(s), _) => s.frames,
            (_, Some(i)) => i.frames,
            _ => 0,
        }
    }
    /// Frames a second.
    pub fn hz(&self) -> f64 {
        self.info.as_ref().map_or(25., |i| i.rate.0 as f64 / i.rate.1 as f64)
    }
    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / self.hz()
    }
    pub fn per(&self) -> u64 {
        self.plan.as_ref().map_or(1, |p| p.per_frame as u64)
    }
    /// "1:02:13 · PAL camcorder tape · 13 GB"
    pub fn about(&self) -> String {
        let Some(i) = &self.info else {
            return match (&self.state, self.missing) {
                (_, true) => "Not there at the moment",
                (State::Trouble(_), _) => "Not a film that can be read",
                _ => "Not read yet",
            }
            .into();
        };
        if self.short() {
            return format!("Only {} of {} can be read · {}", words::time(self.seconds()), words::time(i.frames as f64 / self.hz()), kind(i));
        }
        format!("{} · {} · {}", words::time(self.seconds()), kind(i), words::size(i.bytes))
    }
    /// The tape breaks off before its end.
    pub fn short(&self) -> bool {
        !self.quick && self.survey.as_ref().zip(self.info.as_ref()).is_some_and(|(s, i)| s.short(i))
    }
    /// Which part of the tape goes into the film: first frame and how many.
    pub fn part(&self) -> (u64, u64) {
        match &self.survey {
            Some(s) if !self.quick => self.choices.part(s, self.hz()),
            _ => (0, self.frames()),
        }
    }
    /// How much work the film is, in the units of `Plan::work`.
    pub fn work(&self) -> f64 {
        self.plan.as_ref().map_or(0., |p| p.work() * self.part().1 as f64 / self.hz())
    }
    /// Bytes the finished film will take, roughly.
    pub fn weight(&self) -> u64 {
        let Some(p) = &self.plan else { return 0 };
        p.weight(self.part().1 as f64 / self.hz(), self.choices.kind)
    }
    pub fn rethink(&mut self, key: u64) {
        if let (Some(i), Some(s)) = (&self.info, &self.survey) {
            self.plan = Some(Arc::new(Plan::new(i, s, &self.choices)));
            self.key = key;
        }
    }
    /// Which scene a frame lies in.
    pub fn scene(&self, frame: u64) -> usize {
        self.survey.as_ref().map_or(0, |s| s.scenes.partition_point(|c| c.first <= frame).saturating_sub(1))
    }
}

/// What a person would call this kind of file.
pub fn kind(i: &Info) -> String {
    let lines = match i.h {
        576 | 288 => "PAL ",
        480 | 486 | 240 => "NTSC ",
        _ => "",
    };
    match (i.codec.as_str(), i.h) {
        ("dvvideo", 576 | 480) => format!("{lines}DV tape"),
        ("mpeg2video", 576 | 480) => format!("{lines}DVD"),
        ("mpeg2video", 1080) if i.w == 1440 => "HDV tape".into(),
        ("h264", 1080) if i.claims != "progressive" => "AVCHD camcorder".into(),
        (_, 576 | 480 | 486 | 288 | 240) => format!("{lines}recording"),
        _ => format!("{} × {} film", i.w, i.h),
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub tapes: Vec<Tape>,
    pub next: u64,
    /// The list was being worked on when the program ended.
    pub running: bool,
    pub save_to: Option<PathBuf>,
    pub dark: bool,
    /// How much work this computer does in a second, from the last time (see `Plan::work`).
    pub pace: f32,
    pub window: Option<[f32; 2]>,
    /// The way to the graphics chip that worked the last time, if it was not the usual one.
    pub way: Option<String>,
    /// What new tapes start with.
    pub usual: Choices,
}

impl Kept {
    pub fn load() -> Self {
        std::fs::read(system::home().join("tapes.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            system::write_safely(&system::home().join("tapes.json"), &b);
        }
    }
}

fn note(id: u64, end: &str) -> PathBuf {
    system::home().join("found").join(format!("{id}.{end}"))
}

/// What was found out about a tape is kept, so that it need not be looked at again.
/// Goes up whenever tapes are looked at with better eyes, so that old notes are not used any more.
const EYES: u32 = 3;

pub fn keep_survey(id: u64, i: &Info, s: &Survey, strip: &Strip) {
    if let Ok(b) = serde_json::to_vec(&(EYES, i.bytes, s)) {
        system::write_safely(&note(id, "json"), &b);
    }
    let mut b = Vec::with_capacity(12 + strip.rgb.len());
    for v in [strip.w, strip.h, strip.every] {
        b.extend(v.to_le_bytes());
    }
    b.extend(&strip.rgb);
    system::write_safely(&note(id, "strip"), &b);
}

pub fn kept_survey(id: u64, i: &Info) -> Option<(Survey, Strip)> {
    let (eyes, bytes, s): (u32, u64, Survey) = serde_json::from_slice(&std::fs::read(note(id, "json")).ok()?).ok()?;
    if eyes != EYES || bytes != i.bytes {
        return None;
    }
    let b = std::fs::read(note(id, "strip")).ok()?;
    let n = |k: usize| b.get(4 * k..4 * k + 4).map(|v| u32::from_le_bytes(v.try_into().unwrap()));
    Some((s, Strip { w: n(0)?, h: n(1)?, every: n(2)?, rgb: b[12..].to_vec() }))
}

pub fn forget(id: u64) {
    for e in ["json", "strip"] {
        let _ = std::fs::remove_file(note(id, e));
    }
}
