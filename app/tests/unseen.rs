//! The list must go on while the window is covered or put away: nothing is drawn then, and only `tick` is called.
//! Needs ffmpeg and a graphics chip. Opens no window.

use egui_kittest::Harness;
use restore_app::app::App;
use restore_app::tape::State;
use restore_engine::media::Tools;
use std::process::Command;
use std::time::{Duration, Instant};

#[test]
fn the_list_goes_on_unseen() {
    let dir = std::env::temp_dir().join(format!("restorer-unseen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: nothing else runs in this program yet.
    unsafe {
        std::env::set_var("RESTORER_QUIET", "1");
        std::env::set_var("RESTORER_HOME", dir.join("home"));
    }
    let tools = Tools::find().unwrap();
    let films = ["One.avi", "Two.avi"].map(|n| dir.join(n));
    for f in &films {
        let ok = Command::new(&tools.ffmpeg).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=720x576:r=50,tinterlace=interleave_top,setfield=tff", "-t", "3", "-c:v", "mjpeg", "-q:v", "3", "-pix_fmt", "yuvj422p"]).arg(f).status().unwrap().success();
        assert!(ok);
    }
    let setup = restore_app::launch::setup(eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle(), restore_app::launch::WAYS[0]);
    let mut h: Harness<'static, App> = Harness::builder().wgpu_setup(eframe::egui_wgpu::WgpuSetup::CreateNew(setup)).build_eframe(|cc| App::new(cc, Tools::find()));
    let ctx = h.ctx.clone();
    let app = h.state_mut();
    app.add(films.to_vec());
    let mut wait = |app: &mut App, what: &str, f: &dyn Fn(&App) -> bool| {
        let t = Instant::now();
        while !f(app) {
            assert!(t.elapsed() < Duration::from_secs(240), "waited in vain for {what}");
            std::thread::sleep(Duration::from_millis(20));
            app.tick(&ctx);
        }
    };
    wait(app, "the first look", &|a| a.kept.tapes.iter().all(|t| t.strip.is_some()));
    app.start();
    wait(app, "both films", &|a| !a.running);
    for t in &app.kept.tapes {
        assert!(matches!(t.state, State::Done(_)), "{:?}", t.state);
        assert!(t.out.as_ref().is_some_and(|p| p.metadata().is_ok_and(|m| m.len() > 10_000)));
    }
    drop(h);
    let _ = std::fs::remove_dir_all(&dir);
}
