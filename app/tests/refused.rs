//! A driver that refuses the repairs: while there is another way to the graphics chip the program asks to be started again,
//! and when there is none it says so and offers nothing it cannot do. Needs a graphics chip. Opens no window.

use egui_kittest::Harness;
use restore_app::app::App;
use restore_app::launch::{WAYS, setup};
use restore_engine::media::Tools;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[test]
fn a_refusal_is_not_the_end() {
    let dir = std::env::temp_dir().join(format!("restorer-refused-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // All the programs as they are, but for one that no driver takes.
    for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../engine/src/wgsl")).unwrap().flatten() {
        std::fs::copy(f.path(), dir.join(f.file_name())).unwrap();
    }
    let mend = std::fs::read_to_string(dir.join("mend.wgsl")).unwrap();
    std::fs::write(dir.join("mend.wgsl"), mend + "\nno driver takes this").unwrap();
    // SAFETY: nothing else runs in this program yet.
    unsafe {
        std::env::set_var("RESTORER_QUIET", "1");
        std::env::set_var("RESTORER_HOME", dir.join("home"));
        std::env::set_var("RESTORE_WGSL", &dir);
    }
    for more in [true, false] {
        let s = setup(eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle(), WAYS[0]);
        let mut h: Harness<'static, App> = Harness::builder().wgpu_setup(eframe::egui_wgpu::WgpuSetup::CreateNew(s)).build_eframe(|cc| App::new(cc, Tools::find()));
        let ctx = h.ctx.clone();
        let app = h.state_mut();
        let asked = Arc::new(AtomicBool::new(false));
        app.other_way = more.then(|| asked.clone());
        let t = Instant::now();
        while app.viewer.is_some() {
            assert!(t.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
            app.tick(&ctx);
        }
        assert_eq!(asked.load(Ordering::Relaxed), more);
        assert_eq!(app.blocked.is_some(), !more);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
