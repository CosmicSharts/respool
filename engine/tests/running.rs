//! Whole films: parts must join without a seam, a stop must cost no more than a part, and nothing may hang.
//! Needs ffmpeg and a graphics chip.

use restore_engine::gpu::Gpu;
use restore_engine::media::{Tools, probe};
use restore_engine::plan::Choices;
use restore_engine::render::{Job, render};
use restore_engine::survey::survey;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

struct Place(PathBuf);
impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Ten seconds of striped film with sound, as a cheap capture stick would write it.
fn tape(name: &str) -> (Place, PathBuf) {
    let dir = std::env::temp_dir().join(format!("restore-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("Birthday.avi");
    let t = Tools::find().unwrap();
    let ok = Command::new(&t.ffmpeg)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=720x576:r=50,noise=alls=6:allf=t,tinterlace=interleave_top,setfield=tff", "-f", "lavfi", "-i", "sine=300:r=48000"])
        .args(["-t", "10", "-c:v", "mjpeg", "-q:v", "3", "-pix_fmt", "yuvj422p", "-c:a", "pcm_s16le"])
        .arg(&p)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    (Place(dir), p)
}

fn job(p: &Path, out: &str) -> Job {
    let tools = Tools::find().unwrap();
    let info = probe(&tools, p).unwrap();
    let never = Arc::new(AtomicBool::new(false));
    let (survey, _) = survey(&tools, &info, None, 4, &never, |_| {}).unwrap();
    let range = (0, survey.frames);
    Job { tools, gpu: Gpu::new().unwrap(), info, survey, choices: Choices::default(), out: p.with_file_name(out), range, compare: false, line: None, part: 2 }
}

/// How long each picture is shown, and how many there are.
fn clock(p: &Path) -> Vec<(String, usize)> {
    let t = Tools::find().unwrap();
    let o = Command::new(&t.ffprobe).args(["-v", "quiet", "-select_streams", "v:0", "-show_entries", "packet=duration_time", "-of", "csv=p=0"]).arg(p).output().unwrap();
    let mut n: std::collections::BTreeMap<String, usize> = Default::default();
    for l in String::from_utf8_lossy(&o.stdout).lines() {
        *n.entry(l.trim_end_matches(',').to_string()).or_default() += 1;
    }
    n.into_iter().collect()
}

fn sound_seconds(p: &Path) -> f64 {
    let t = Tools::find().unwrap();
    let o = Command::new(&t.ffprobe).args(["-v", "quiet", "-select_streams", "a:0", "-show_entries", "stream=duration", "-of", "csv=p=0"]).arg(p).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim().trim_end_matches(',').parse().unwrap()
}

#[test]
fn a_film_in_parts() {
    let (_place, p) = tape("parts");
    let before = std::fs::read(&p).unwrap();
    let j = job(&p, "film.mp4");
    let film = render(&j, &Arc::new(AtomicBool::new(false)), |_| {}).unwrap();
    assert_eq!(clock(&film), [("0.020000".to_string(), 500)]);
    assert!((sound_seconds(&film) - 10.).abs() < 0.04, "sound {} s", sound_seconds(&film));
    assert!(!Job::work_folder(&j.out).exists(), "the work folder is still there");
    // A second run finds the name taken and leaves the first film alone.
    let size = std::fs::metadata(&film).unwrap().len();
    let again = render(&j, &Arc::new(AtomicBool::new(false)), |_| {}).unwrap();
    assert_ne!(film, again);
    assert_eq!(std::fs::metadata(&film).unwrap().len(), size);
    assert!(std::fs::read(&p).unwrap() == before, "the tape was changed");
}

#[test]
fn stop_and_go_on() {
    let (_place, p) = tape("stop");
    let j = job(&p, "film.mp4");
    let stop = Arc::new(AtomicBool::new(false));
    let r = render(&j, &stop, |p| {
        if p.done > 260 {
            stop.store(true, Ordering::Relaxed);
        }
    });
    assert_eq!(r, Err("Stopped.".to_string()));
    let work = Job::work_folder(&j.out);
    let parts = |w: &Path| -> Vec<(String, std::time::SystemTime)> {
        let mut v: Vec<_> = std::fs::read_dir(w).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("part-")).map(|f| (f.file_name().to_string_lossy().to_string(), f.metadata().unwrap().modified().unwrap())).collect();
        v.sort();
        v
    };
    let kept = parts(&work);
    assert!(kept.len() >= 2 && kept.iter().all(|k| !k.0.contains("unfinished")), "{kept:?}");
    let mut least = u64::MAX;
    let film = render(&j, &Arc::new(AtomicBool::new(false)), |p| least = least.min(p.done)).unwrap();
    assert!(least >= 200, "began again at {least}");
    assert_eq!(clock(&film), [("0.020000".to_string(), 500)]);
}

#[test]
fn a_disk_that_goes_away() {
    let (_place, p) = tape("gone");
    let j = job(&p, "film.mp4");
    let work = Job::work_folder(&j.out);
    let begin = Instant::now();
    let mut gone = false;
    let r = render(&j, &Arc::new(AtomicBool::new(false)), |p| {
        if p.done > 120 && !gone {
            gone = true;
            std::fs::remove_dir_all(&work).unwrap();
        }
    });
    assert!(r.is_err(), "{r:?}");
    assert!(begin.elapsed() < Duration::from_secs(60), "took {:?}", begin.elapsed());
    println!("said: {}", r.unwrap_err());
}

#[test]
fn a_file_that_ends_early() {
    let (_place, p) = tape("short");
    let never = Arc::new(AtomicBool::new(false));
    // The first look counted `more` frames that are not there.
    let longer = |out: &str, more: u64| {
        let mut j = job(&p, out);
        j.survey.frames += more;
        j.survey.scenes.last_mut().unwrap().count += more;
        j.survey.path.resize(j.survey.frames as usize, [0.; 4]);
        j.range.1 += more;
        j
    };
    // A handful is made good with the last picture, so that sound and pictures end together.
    let film = render(&longer("film.mp4", 3), &never, |_| {}).unwrap();
    assert_eq!(clock(&film), [("0.020000".to_string(), 506)]);
    // More than that is said, and where it happened.
    let r = render(&longer("other.mp4", 60), &never, |_| {});
    let e = r.unwrap_err();
    assert!(e.contains("Only the first 0:1") || e.contains("Only the first 10 s"), "{e}");
    println!("said: {e}");
}
