//! Drives the window without showing it, for tests and pictures.
//!
//! Every argument is a step, done in turn:
//! size=1280x800  scale=2  home=DIR (empty folder for its notes)  add=FILE[,FILE…]  looked (wait until every tape
//! has been looked at)  still (wait until the picture on the stage is the wanted one)  click=X,Y  dclick=X,Y
//! drag=X,Y,X,Y  move=X,Y  press=LABEL  key=right|shift+right|space|z|o…  steps=N  sleep=SECONDS  at=SECONDS
//! split=0.5  start  done (wait until nothing is running)  close (as if the window was to be closed)  fail=WORDS (as if
//! the chosen tape had failed)  shot=FILE.png  say

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use restore_app::app::App;
use restore_app::tape::State;
use restore_engine::media::Tools;
use std::path::PathBuf;
use std::time::{Duration, Instant};

type H = Harness<'static, App>;

fn nums(v: &str) -> Vec<f32> {
    v.split([',', 'x']).map(|n| n.trim().parse().unwrap_or_else(|_| panic!("not a number in {v}"))).collect()
}

struct Drive {
    h: H,
    worst: f32,
    all: Vec<f32>,
}

impl Drive {
    fn step(&mut self) {
        let t = Instant::now();
        self.h.step();
        let ms = t.elapsed().as_secs_f32() * 1000.;
        self.worst = self.worst.max(ms);
        self.all.push(ms);
    }
    fn until(&mut self, what: &str, longest: u64, f: impl Fn(&App) -> bool) {
        let t = Instant::now();
        while !f(self.h.state()) {
            if t.elapsed() > Duration::from_secs(longest) {
                eprintln!("gave up waiting for: {what}");
                break;
            }
            self.step();
            std::thread::sleep(Duration::from_millis(15));
        }
        for _ in 0..3 {
            self.step();
        }
    }
    fn click(&mut self, p: Pos2, n: usize) {
        self.h.event(Event::PointerMoved(p));
        self.step();
        for _ in 0..n {
            for down in [true, false] {
                self.h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE });
                self.step();
            }
        }
        self.step();
    }
}

fn main() {
    let steps: Vec<String> = std::env::args().skip(1).collect();
    let find = |k: &str| steps.iter().find_map(|s| s.strip_prefix(k).map(String::from));
    // The program's own icon, in every size that a system asks for.
    if let Some(d) = find("icons=") {
        std::fs::create_dir_all(&d).unwrap();
        for n in [16, 24, 32, 48, 64, 128, 256, 512, 1024] {
            let mut p = restore_app::icons::app_icon(n);
            // Pictures in files do not have their colours multiplied by how solid they are.
            for c in p.chunks_exact_mut(4).filter(|c| c[3] > 0) {
                let a = c[3] as u32;
                c[..3].iter_mut().for_each(|v| *v = (*v as u32 * 255 / a).min(255) as u8);
            }
            image::RgbaImage::from_raw(n, n, p).unwrap().save(format!("{d}/{n}.png")).unwrap();
        }
        return;
    }
    let size = nums(&find("size=").unwrap_or("1280x800".into()));
    let scale: f32 = find("scale=").map_or(1.5, |s| s.parse().unwrap());
    unsafe {
        std::env::set_var("RESTORER_QUIET", "1");
        if let Some(h) = find("home=") {
            std::env::set_var("RESTORER_HOME", h);
        }
    }
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup = restore_app::launch::setup(setup, restore_app::launch::WAYS[0]);
    let h: H = Harness::builder()
        .with_size([size[0], size[1]])
        .with_pixels_per_point(scale)
        .with_step_dt(1. / 60.)
        .with_max_steps(4)
        .allow_missing_glyphs()
        .with_theme(if restore_app::tape::Kept::load().dark { egui::Theme::Dark } else { egui::Theme::Light })
        .wgpu_setup(eframe::egui_wgpu::WgpuSetup::CreateNew(setup))
        .build_eframe(|cc| App::new(cc, Tools::find()));
    let mut d = Drive { h, worst: 0., all: vec![] };
    for s in &steps {
        let (k, v) = s.split_once('=').unwrap_or((s, ""));
        match k {
            "size" | "scale" | "home" => {}
            "add" => {
                let files = v.split(',').map(|p| std::path::absolute(PathBuf::from(p)).unwrap()).collect();
                d.h.state_mut().add(files);
                d.step();
            }
            "looked" => d.until("the first look", 600, |a| a.kept.tapes.iter().all(|t| t.strip.is_some() || matches!(t.state, State::Trouble(_)))),
            "still" => d.until("the picture", 60, |a| {
                let Some(t) = a.current() else { return true };
                a.viewer.as_ref().is_none_or(|v| v.board.lock().unwrap().shown.is_some_and(|s| s.key == t.key && (s.picture == t.at || a.stage.play)))
            }),
            "click" | "dclick" => {
                let n = nums(v);
                d.click(pos2(n[0], n[1]), if k == "click" { 1 } else { 2 });
            }
            "move" => {
                let n = nums(v);
                d.h.event(Event::PointerMoved(pos2(n[0], n[1])));
                d.step();
                d.step();
            }
            "drag" => {
                let n = nums(v);
                d.h.event(Event::PointerMoved(pos2(n[0], n[1])));
                d.step();
                d.h.event(Event::PointerButton { pos: pos2(n[0], n[1]), button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
                d.step();
                for i in 1..=8 {
                    let t = i as f32 / 8.;
                    d.h.event(Event::PointerMoved(pos2(n[0] + (n[2] - n[0]) * t, n[1] + (n[3] - n[1]) * t)));
                    d.step();
                }
                d.h.event(Event::PointerButton { pos: pos2(n[2], n[3]), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
                d.step();
                d.step();
            }
            "press" => {
                let p = d.h.get_by_label(v).rect().center();
                d.click(p, 1);
            }
            "key" => {
                let mut m = Modifiers::NONE;
                let mut key = None;
                for p in v.split('+') {
                    match p {
                        "shift" => m |= Modifiers::SHIFT,
                        "cmd" => m |= Modifiers::COMMAND | Modifiers::MAC_CMD,
                        "right" => key = Some(Key::ArrowRight),
                        "left" => key = Some(Key::ArrowLeft),
                        "up" => key = Some(Key::ArrowUp),
                        "down" => key = Some(Key::ArrowDown),
                        "space" => key = Some(Key::Space),
                        _ => key = Key::from_name(p).or_else(|| Key::from_name(&p.to_uppercase())),
                    }
                }
                let key = key.unwrap_or_else(|| panic!("no key {v}"));
                d.h.key_press_modifiers(m, key);
                d.step();
                d.step();
            }
            "steps" => (0..v.parse().unwrap()).for_each(|_| {
                d.step();
                std::thread::sleep(Duration::from_millis(8));
            }),
            "sleep" => {
                let t = Instant::now();
                while t.elapsed().as_secs_f32() < v.parse().unwrap() {
                    d.step();
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            "at" => {
                let t = d.h.state().current().map(|t| (t.hz(), t.per())).unwrap();
                d.h.state_mut().go((v.parse::<f64>().unwrap() * t.0) as u64 * t.1);
                d.step();
            }
            "split" => d.h.state_mut().stage.split = v.parse().unwrap(),
            "start" => {
                d.h.state_mut().start();
                d.step();
            }
            "done" => d.until("the films", 3600, |a| !a.running),
            "close" => {
                d.h.state_mut().ask_close = true;
                d.step();
                d.step();
            }
            "fail" => {
                let id = d.h.state().chosen.unwrap();
                d.h.state_mut().tape_mut(id).unwrap().state = State::Trouble(v.into());
                d.step();
                d.step();
            }
            "shot" => {
                d.step();
                let img = d.h.render().unwrap_or_else(|e| panic!("could not draw: {e}"));
                img.save(v).unwrap();
                println!("{v}: {} x {}", img.width(), img.height());
            }
            "clip" => d.until("the before-and-after film", 300, |a| a.clip.is_none()),
            "tried" => d.until("the trial of speed", 120, |a| a.kept.pace > 0.),
            "say" => {
                let a = d.h.state();
                for t in &a.kept.tapes {
                    println!("{} | {} | {:?} | at {} | out {:?}", t.name(), t.about(), t.state, t.at, t.out);
                }
                println!("news: {:?}; blocked: {:?}; last still took {:.0} ms", a.word.as_ref().map(|w| &w.0), a.blocked, a.stage.took * 1000.);
                let mut v = d.all.clone();
                v.sort_by(f32::total_cmp);
                println!("window: {} steps, middle {:.1} ms, 95 in 100 under {:.1} ms, worst {:.0} ms", v.len(), v[v.len() / 2], v[v.len() * 95 / 100], d.worst);
            }
            _ => panic!("unknown step {s}"),
        }
    }
}
