//! restore look tape.dv                       what kind of tape it is and what is wrong with it
//! restore tape.dv [-o film.mp4] [--small|--edit] [--strength 1] [--off lines,camera,...]
//!                       [--first FRAME --frames N] [--compare [--line 0.5]]     before and after in one film
//! restore stage --in tape.dv --stage near -o out.mkv     one step of the repair, at the tape's own size
//! restore sound tape.dv -o FOLDER [--strength 1]         the sound alone, cleaned, as WAV files

use restore_engine::gpu::{Arg, Gpu};
use restore_engine::media::{ReadFrom, Reader, Tools, probe};
use restore_engine::plan::{Choices, Kind, Plan};
use restore_engine::render::{Job, free_name, render};
use restore_engine::repair::{Layout, Repair, Settings, Stage};
use restore_engine::survey::{Survey, survey};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

struct Args(Vec<String>);
impl Args {
    fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().position(|a| a == k).and_then(|i| self.0.get(i + 1)).map(|s| s.as_str())
    }
    fn num<T: std::str::FromStr>(&self, k: &str, d: T) -> T {
        self.get(k).and_then(|v| v.parse().ok()).unwrap_or(d)
    }
}

fn stage(a: &Args) -> Result<(), String> {
    let tools = Tools::find()?;
    let info = probe(&tools, std::path::Path::new(a.get("--in").expect("--in")))?;
    let gpu = Gpu::new().map_err(|e| e.0)?;
    eprintln!("{} ({}), {}x{} {} {}", gpu.name, gpu.kind, info.w, info.h, info.pix.name, info.claims);
    let dv = info.codec == "dvvideo";
    let layout = Layout {
        w: info.w,
        h: info.h,
        pix: info.pix,
        striped: info.claims != "progressive",
        top_first: a.get("--order").map(|o| o == "top").unwrap_or(!matches!(info.claims.as_str(), "bb" | "bt") && !dv),
        full_range: info.full_range,
        pal_dv: dv && info.h == 576 && info.pix.sy == 2,
    };
    let stage = match a.get("--stage").unwrap_or("far") {
        "whole" => Stage::Whole,
        "mended" => Stage::Mended,
        "near" => Stage::Near,
        _ => Stage::Far,
    };
    let settings = Settings {
        uneven: a.num::<f32>("--uneven", 0.) / 255.,
        alone: a.get("--alone").map(|c| c.split(',').map(|v| v.parse().unwrap()).collect()).unwrap_or_default(),
        tinted: a.get("--tinted").map(|c| c.split(',').map(|v| v.parse().unwrap()).collect()).unwrap_or_default(),
        noise: a.num("--noise", 5.) / 255.,
        colour_noise: a.num("--colour-noise", 5.) / 255.,
        colour_right: a.num("--colour-right", 0.),
        colour_down: a.num("--colour-down", 0.),
        stain: a.get("--stain").map(|f| serde_json::from_slice::<Survey>(&std::fs::read(f).unwrap()).unwrap().stain).unwrap_or_default(),
        cuts: a.get("--cuts").map(|c| c.split(',').map(|v| v.parse().unwrap()).collect()).unwrap_or(vec![0]),
        steady_lines: a.num("--steady", 1) == 1,
        streaks: a.num("--streaks", 1.),
        torn: a.num("--torn", 0),
    };
    let mut r = Repair::new(gpu.clone(), layout, settings, stage);
    let mut film = Reader::open(&tools, &info, ReadFrom { first: 0, count: a.num("--frames", 0), filter: String::new(), pix: info.pix.name, bytes: info.pix.bytes(info.w, info.h), exact: false })?;
    let (w, h) = (info.w, info.h);
    let pack = gpu.kernel("pack444");
    let bytes = (w * h * 6) as u64;
    let out = gpu.buffer(bytes, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let n = if layout.striped { 2 } else { 1 };
    let mut child = a.get("-o").map(|o| {
        tools
            .command(&tools.ffmpeg)
            .args([
                "-v",
                "error",
                "-nostdin",
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "yuv444p10le",
                "-s",
                &format!("{w}x{h}"),
                "-r",
                &format!("{}/{}", info.rate.0 * n, info.rate.1),
                "-i",
                "pipe:0",
                "-c:v",
                "ffv1",
                "-level",
                "3",
                "-vf",
                &format!("setsar={}/{}", info.sar.0.max(1), info.sar.1),
            ])
            .arg(o)
            .stdin(Stdio::piped())
            .spawn()
            .expect("ffmpeg")
    });
    let (mut frames, mut count) = (0i64, 0);
    let mut start = Instant::now();
    let mut tail = 0;
    loop {
        let f = if r.total == i64::MAX { film.next().transpose()? } else { None };
        if f.is_none() {
            r.total = frames * n as i64;
            tail += 1;
            if tail > r.tail() {
                break;
            }
        } else {
            frames += 1;
        }
        // Each finished picture goes into its own buffer so that one submit can hold two of them.
        let mut ready: Vec<wgpu::Buffer> = vec![];
        r.step(f.as_deref(), stage, |g, b, _, pic| {
            count += 1;
            if child.is_some() {
                b.run(&pack, &[w, h, 0, 0], &[Arg::Pic(pic), Arg::Buf(&out)], w / 2, h);
                let to = g.buffer(bytes, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
                b.copy_buffer(&out, &to, bytes);
                ready.push(to);
            }
        });
        for t in &ready {
            t.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        if !ready.is_empty() || frames % 4 == 0 {
            gpu.poll(true);
        }
        for t in ready {
            let v = t.slice(..).get_mapped_range().unwrap();
            child.as_mut().unwrap().stdin.as_mut().unwrap().write_all(&v).map_err(|e| e.to_string())?;
        }
        if let Some(f) = f {
            film.recycle(f);
        }
        if frames == 5 && tail == 0 {
            gpu.poll(true);
            start = Instant::now();
            count = 0;
        }
    }
    gpu.poll(true);
    let s = start.elapsed().as_secs_f64();
    if let Some(mut c) = child {
        drop(c.stdin.take());
        c.wait().unwrap();
    }
    eprintln!("{count} pictures in {s:.2} s: {:.0} a second", count as f64 / s);
    times(&gpu, frames as f64 * n as f64);
    Ok(())
}

/// Where the time went on the graphics chip, if RESTORE_TIMES is set.
fn times(g: &Gpu, pictures: f64) {
    let (all, v): (Vec<_>, Vec<_>) = g.spent().into_iter().partition(|x| x.0 == "all together");
    if v.is_empty() {
        return;
    }
    for (_, c, mid, quick) in &all {
        println!("{:.2} ms a picture from the first step of a batch to its last in quiet moments ({:.2} usually)", *c as f64 * *quick as f64 / pictures, *c as f64 * *mid as f64 / pictures);
    }
    let sum = |f: &dyn Fn(&(String, usize, f32, f32)) -> f32| v.iter().map(|x| x.1 as f64 * f(x) as f64).sum::<f64>() / pictures;
    println!("{:.2} ms a picture, all steps added up, in quiet moments ({:.2} usually)", sum(&|x| x.3), sum(&|x| x.2));
    for (n, c, mid, quick) in &v {
        println!("  {n:24} {:6.3} ms a picture; {quick:.3} ms each (usually {mid:.3}), {:.1} each picture", *c as f64 * *quick as f64 / pictures, *c as f64 / pictures);
    }
}

fn look_at(tools: &Tools, path: &Path, a: &Args) -> Result<(restore_engine::media::Info, Survey), String> {
    let info = probe(tools, path)?;
    // The first look is kept beside the program's other notes only when asked for.
    if let Some(k) = a.get("--survey") {
        if let Ok(b) = std::fs::read(k) {
            return Ok((info, serde_json::from_slice(&b).map_err(|e| e.to_string())?));
        }
    }
    let t = Instant::now();
    let (s, _) = survey(tools, &info, None, a.num("--threads", 8), &AtomicBool::new(false), |_| {})?;
    let hz = info.rate.0 as f64 / info.rate.1 as f64;
    eprintln!("Looked at {} frames ({:.0} s of tape) in {:.1} s", s.frames, s.frames as f64 / hz, t.elapsed().as_secs_f64());
    if s.lost > 0 {
        eprintln!("{} pictures could not be read and were bridged", s.lost);
    }
    if s.short(&info) {
        eprintln!("Only {:.0} of {:.0} s can be read", s.frames as f64 / hz, info.frames as f64 / hz);
    }
    if let Some(k) = a.get("--survey") {
        std::fs::write(k, serde_json::to_vec(&s).unwrap()).map_err(|e| e.to_string())?;
    }
    Ok((info, s))
}

fn look(a: &Args) -> Result<(), String> {
    let tools = Tools::find()?;
    let (i, s) = look_at(&tools, Path::new(&a.0[1]), a)?;
    println!("{} {}x{} {} at {:.2} a second, sound {:?}", i.codec, i.w, i.h, i.pix.name, i.rate.0 as f64 / i.rate.1 as f64, i.sound);
    println!("stripes: {} (file says {}), top half first: {}, sure: {:.2}", s.striped, i.claims, s.top_first, s.sure);
    println!("kept part: {:?}, torn lines {}, sample shape {:.4}", s.crop, s.torn, s.shape);
    println!("noise {:.2}, colour noise {:.2}, uneven lines {:.2} (in steps of 255), detail {:.2}", s.noise * 255., s.colour_noise * 255., s.uneven * 255., s.detail);
    println!("colour lies {:.2} to the right and {:.2} lines down, its edges are {:.1} wide", s.colour_right, s.colour_down, s.smear);
    for (c, name) in ["blue", "red"].into_iter().enumerate().filter(|_| !s.stain.is_empty()) {
        println!("left edge stained, {name}: {}", s.stain.iter().map(|v| format!("{:.0}", v[c] * 224.)).collect::<Vec<_>>().join(" "));
    }
    for (k, c) in s.scenes.iter().enumerate() {
        println!("scene {}: frame {} + {} {:?}{}", k + 1, c.first, c.count, c.look, if c.blank { " empty" } else { "" });
    }
    let shake = |q: usize| (s.path.windows(2).map(|w| (w[1][q] - w[0][q]).powi(2)).sum::<f32>() / s.path.len() as f32).sqrt();
    println!("camera shake {:.2} across, {:.2} up and down", shake(0), shake(1));
    if !s.flashes.is_empty() || !s.tinted.is_empty() {
        println!("pictures lit by a flash {:?}, with colours astray {:?}", s.flashes, s.tinted);
    }
    for (a, n) in &s.letters {
        println!("letters in the picture: frame {a} + {n}");
    }
    Ok(())
}

fn whole(a: &Args) -> Result<(), String> {
    let tools = Tools::find()?;
    let path = PathBuf::from(&a.0[0]);
    let (info, survey) = look_at(&tools, &path, a)?;
    let mut c = Choices { strength: a.num("--strength", 1.), ..Default::default() };
    if a.0.iter().any(|x| x == "--small") {
        c.kind = Kind::Small;
    }
    if a.0.iter().any(|x| x == "--edit") {
        c.kind = Kind::Edit;
    }
    for o in a.get("--off").unwrap_or("").split(',').filter(|o| !o.is_empty()) {
        match o {
            "smooth" => c.smooth = false,
            "lines" => c.lines = false,
            "streaks" => c.streaks = false,
            "clean" => c.clean = false,
            "colour" => c.colour = false,
            "light" => c.light = false,
            "camera" => c.camera = false,
            "crisp" => c.crisp = false,
            "trim" => c.trim = false,
            "enlarge" => c.enlarge = false,
            "grain" => c.grain = false,
            "sound" => c.sound = false,
            _ => return Err(format!("There is no switch called {o}.")),
        }
    }
    let ext = if c.kind == Kind::Edit { "mov" } else { "mp4" };
    let out = a.get("-o").map(PathBuf::from).unwrap_or_else(|| path.with_file_name(format!("{} restored.{ext}", path.file_stem().unwrap().to_string_lossy()))).with_extension(ext);
    let gpu = Gpu::new().map_err(|e| e.0)?;
    eprintln!("{} ({})", gpu.name, gpu.kind);
    let plan = Plan::new(&info, &survey, &c);
    eprintln!("{}x{} at {:.2} a second", plan.out_w, plan.out_h, plan.rate.0 as f64 / plan.rate.1 as f64);
    let range = (a.num("--first", 0), a.num("--frames", survey.frames));
    let job = Job {
        tools,
        gpu,
        range: (range.0, range.1.min(survey.frames - range.0)),
        info,
        survey,
        choices: c,
        out: free_name(&out),
        compare: a.0.iter().any(|x| x == "--compare"),
        line: a.get("--line").and_then(|v| v.parse().ok()),
        part: a.get("--part").and_then(|v| v.parse().ok()).unwrap_or(60),
    };
    let t = Instant::now();
    let mut said = Instant::now();
    let film = render(&job, &Arc::new(AtomicBool::new(false)), |p| {
        if said.elapsed().as_secs_f32() > 5. {
            said = Instant::now();
            eprintln!("{} of {}: {:.2} times as fast as it plays", p.done, p.total, p.speed);
        }
    })?;
    let hz = job.info.rate.0 as f64 / job.info.rate.1 as f64;
    let (tape, took) = (job.range.1 as f64 / hz, t.elapsed().as_secs_f64());
    println!("{}: {:.0} s of tape in {:.1} s, so an hour takes {:.1} minutes", film.display(), tape, took, took / tape * 60.);
    times(&job.gpu, job.range.1 as f64 * plan.per_frame as f64);
    Ok(())
}

/// The sound alone: what is heard, and every track as a file.
fn sound(a: &Args) -> Result<(), String> {
    let tools = Tools::find()?;
    let info = probe(&tools, Path::new(&a.0[1]))?;
    let stop = Arc::new(AtomicBool::new(false));
    let t = Instant::now();
    let heard: Vec<_> = (0..info.sound.len()).map(|k| restore_engine::sound::listen(&tools, &info, k, &stop)).collect();
    for (k, h) in heard.iter().enumerate() {
        println!("track {}: {}", k + 1, if h.words.is_empty() { "nothing wrong".into() } else { h.words.join("; ") });
    }
    println!("listened in {:.1} s", t.elapsed().as_secs_f32());
    let Some(o) = a.get("-o") else { return Ok(()) };
    std::fs::create_dir_all(o).map_err(|e| e.to_string())?;
    let t = Instant::now();
    let how: Vec<String> = ["-c:a", "pcm_s16le"].map(String::from).into();
    for f in restore_engine::sound::write(&tools, &info, a.num("--from", 0.), a.num("--seconds", info.seconds), &heard, a.num("--strength", 1.), &how, "wav", Path::new(o), &stop)? {
        println!("{}", f.display());
    }
    println!("cleaned in {:.1} s, {:.0} times as fast as it plays", t.elapsed().as_secs_f32(), a.num("--seconds", info.seconds) / t.elapsed().as_secs_f64());
    Ok(())
}

/// Hands every program to the graphics chip's compiler and says what it did not like.
fn check() -> Result<(), String> {
    let g = Gpu::new().map_err(|e| e.0)?;
    let mut bad = 0;
    let all = Instant::now();
    for (name, _) in restore_engine::PROGRAMS {
        let t = Instant::now();
        let made = g.prepare(name);
        println!("{name}: {:.2} s", t.elapsed().as_secs_f32());
        if let Err(e) = made {
            bad += 1;
            println!("{e}");
        }
    }
    println!("{} programs in {:.1} s, {bad} with complaints, on {} ({})", restore_engine::PROGRAMS.len(), all.elapsed().as_secs_f32(), g.name, g.kind);
    if bad > 0 { Err("Some programs do not work.".into()) } else { Ok(()) }
}

fn main() {
    let a = Args(std::env::args().skip(1).collect());
    let r = match a.0.first().map(|s| s.as_str()) {
        Some("stage") => stage(&a),
        Some("check") => check(),
        Some("sound") if a.0.len() > 1 => sound(&a),
        Some("look") if a.0.len() > 1 => look(&a),
        Some(f) if !f.starts_with('-') => whole(&a),
        _ => Err("restore look TAPE, or restore TAPE [-o FILM]".into()),
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
