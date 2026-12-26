//! Starting the program.

use crate::app::App;
use crate::system;
use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
use restore_engine::media::Tools;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The system's ways to the graphics chip, tried one after the other until a window opens. On Windows DirectX comes first
/// and alone, because some drivers crash as soon as they are asked for another way.
pub const WAYS: &[&str] = if cfg!(windows) {
    &["dx12", "vulkan", "gl"]
} else if cfg!(target_os = "macos") {
    &["metal"]
} else {
    &["vulkan", "gl"]
};
/// Says which way to take. Whoever sets it by hand gets just that one.
const BY_HAND: &str = "WGPU_BACKEND";
/// The same, from a program that starts itself again because the way before did not work.
const AGAIN: &str = "RESPOOL_WAY";

/// The way to take, and the one to try when it opens no window or its driver refuses the repairs.
fn way(by_hand: Option<String>, again: Option<String>, last: Option<String>) -> (String, Option<&'static str>) {
    let after = |w: &str| WAYS.iter().position(|x| *x == w).and_then(|k| WAYS.get(k + 1)).copied();
    match (by_hand, again, last.filter(|w| WAYS[1..].contains(&w.as_str()))) {
        (Some(w), _, _) => (w, None),
        (_, Some(w), _) => (w.clone(), after(&w)),
        // It worked the last time. If it does not any more, all of them are tried anew.
        (_, _, Some(w)) => (w, Some(WAYS[0])),
        _ => (WAYS[0].into(), after(WAYS[0])),
    }
}

/// The window's connection to the graphics chip, with everything the repairs need switched on.
pub fn setup(mut s: WgpuSetupCreateNew, way: &str) -> WgpuSetupCreateNew {
    s.instance_descriptor.backends = eframe::wgpu::Backends::from_comma_list(way);
    s.power_preference = eframe::wgpu::PowerPreference::HighPerformance;
    s.device_descriptor = Arc::new(|a| eframe::wgpu::DeviceDescriptor { label: Some("window"), required_limits: a.limits(), ..Default::default() });
    s
}

pub fn main() -> eframe::Result {
    // What the system passes by itself starts with a dash.
    let files: Vec<PathBuf> = std::env::args_os().skip(1).filter(|a| !a.to_string_lossy().starts_with('-')).map(|a| std::path::absolute(&a).unwrap_or_else(|_| a.into())).collect();
    let home = system::home();
    let _ = std::fs::create_dir_all(&home);
    let Some(lock) = alone(&home, &files) else {
        return Ok(());
    };
    let kept = crate::tape::Kept::load();
    let by_hand = std::env::var(BY_HAND).ok();
    let (way, other) = way(by_hand.clone(), std::env::var(AGAIN).ok(), kept.way.clone());
    let [w, h] = kept.window.filter(|w| w[0] > 300. && w[1] > 300.).unwrap_or([1280., 800.]);
    let mut v = egui::ViewportBuilder::default().with_title("Respool").with_app_id("respool").with_inner_size([w, h]).with_min_inner_size([960., 600.]).with_drag_and_drop(true);
    if !cfg!(target_os = "macos") {
        v = v.with_icon(egui::IconData { rgba: crate::icons::app_icon(256), width: 256, height: 256 });
    }
    let mut o = eframe::NativeOptions { viewport: v, renderer: eframe::Renderer::Wgpu, persist_window: false, ..Default::default() };
    if let WgpuSetup::CreateNew(s) = o.wgpu_options.wgpu_setup.clone() {
        o.wgpu_options.wgpu_setup = WgpuSetup::CreateNew(setup(s, &way));
    }
    let refused = Arc::new(AtomicBool::new(false));
    let tell = other.map(|_| refused.clone());
    let make: eframe::AppCreator = Box::new(move |cc| {
        let mut app = App::new(cc, Tools::find());
        app.other_way = tell;
        if by_hand.is_none() {
            app.kept.way = Some(way).filter(|w| w != WAYS[0]);
        }
        if !files.is_empty() {
            app.add(files);
        }
        app.watch(home);
        Ok(Box::new(app))
    });
    #[cfg(target_os = "macos")]
    let r = crate::mac::run("Respool", o, make);
    #[cfg(not(target_os = "macos"))]
    let r = eframe::run_native("Respool", o, make);
    drop(lock);
    // No window came up, or no repair can run: this program starts itself once more, another way.
    if (r.is_err() || refused.load(Ordering::Relaxed))
        && let Some(w) = other
        && std::env::current_exe().is_ok_and(|me| std::process::Command::new(me).args(std::env::args_os().skip(1)).env(AGAIN, w).spawn().is_ok())
    {
        return Ok(());
    }
    r
}

/// Only one of these programs runs at a time, so that two never write to the same list. The first to come gets a lock,
/// which goes with the program even after a crash. Anyone after leaves a note with its files for the window that is open
/// already, and gets nothing. That one takes no notes any more when it is just closing: then this waits for its end and
/// goes on in its place.
fn alone(home: &Path, files: &[PathBuf]) -> Option<Option<File>> {
    if let Some(l) = claim(home) {
        return Some(l);
    }
    let note = hand_over(home, files)?;
    for _ in 0..600 {
        std::thread::sleep(Duration::from_millis(50));
        if !note.exists() {
            return None;
        }
        if let Some(l) = claim(home) {
            let _ = std::fs::remove_file(note);
            return Some(l);
        }
    }
    None
}

/// The lock, unless another one of these programs has it. A disk without locks is no reason not to start.
fn claim(home: &Path) -> Option<Option<File>> {
    let f = File::options().write(true).create(true).truncate(false).open(home.join("running")).ok();
    if f.as_ref().is_some_and(|f| matches!(f.try_lock(), Err(TryLockError::WouldBlock))) { None } else { Some(f) }
}

/// Leaves a note for the window that is open already.
fn hand_over(home: &Path, files: &[PathBuf]) -> Option<PathBuf> {
    let dir = home.join("inbox");
    std::fs::create_dir_all(&dir).ok()?;
    let list: Vec<String> = files.iter().filter_map(|f| f.to_str().map(String::from)).collect();
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let note = dir.join(format!("{n}.json"));
    system::write_safely(&note, &serde_json::to_vec(&list).unwrap_or_default());
    Some(note)
}

/// Reads such notes.
pub fn notes(dir: &Path) -> Vec<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.retain(|p| p.extension().is_some_and(|e| e == "json"));
    v.sort();
    v.into_iter()
        .map(|p| {
            let list: Vec<String> = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let _ = std::fs::remove_file(&p);
            list.into_iter().map(PathBuf::from).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_is_tried_once() {
        let mut seen = vec![];
        let mut now = way(None, None, None);
        loop {
            assert!(!seen.contains(&now.0));
            seen.push(now.0);
            let Some(w) = now.1 else { break };
            now = way(None, Some(w.into()), Some("what is remembered counts only for the first start".into()));
        }
        assert_eq!(seen, WAYS);
        assert!(WAYS.iter().all(|w| !eframe::wgpu::Backends::from_comma_list(w).is_empty()));
        // Somebody's own choice is left alone.
        assert_eq!(way(Some("something else".into()), None, None), ("something else".into(), None));
        // What worked the last time comes first, and if it fails all are tried from the beginning.
        if let Some(w) = WAYS.get(1) {
            assert_eq!(way(None, None, Some(w.to_string())), (w.to_string(), Some(WAYS[0])));
        }
        assert_eq!(way(None, None, Some("nonsense".into())).0, WAYS[0]);
    }

    #[test]
    fn a_second_start_hands_over_or_takes_over() {
        let home = std::env::temp_dir().join(format!("restorer-alone-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let first = alone(&home, &[]).unwrap();
        assert!(first.is_some());
        // While the first one runs it takes the note, and the second one ends.
        let h = home.clone();
        let second = std::thread::spawn(move || alone(&h, &["/a tape.dv".into()]).is_some());
        let mut got = vec![];
        while got.is_empty() {
            std::thread::sleep(Duration::from_millis(5));
            got = notes(&home.join("inbox"));
        }
        assert_eq!(got, [[PathBuf::from("/a tape.dv")]]);
        assert!(!second.join().unwrap());
        // When the first one is closing it does not, and the second one goes on in its place.
        let h = home.clone();
        let third = std::thread::spawn(move || alone(&h, &["/a tape.dv".into()]).is_some());
        std::thread::sleep(Duration::from_millis(200));
        drop(first);
        assert!(third.join().unwrap());
        assert!(notes(&home.join("inbox")).is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }
}
