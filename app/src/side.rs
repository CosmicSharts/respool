//! The settings on the right: one slider for most people, a switch for each repair for those who look.

use crate::app::App;
use crate::kit::Kit;
use crate::tape::Tape;
use crate::theme::{font, vline};
use egui::{Rect, Ui, UiBuilder, pos2};
use restore_engine::plan::{Choices, Kind};

/// What was found on this tape, for each repair in turn.
fn found(t: &Tape) -> [String; 13] {
    let mut f: [String; 13] = Default::default();
    let (Some(i), Some(s)) = (&t.info, &t.survey) else {
        return f;
    };
    let c = &t.choices;
    let hz = (i.rate.0 as f64 / i.rate.1 as f64).round() as u32;
    f[0] = if !s.striped { "This tape has no stripes".into() } else { format!("Striped; now {} pictures a second", if c.smooth { hz * 2 } else { hz }) };
    let digital = "Digital from the start, so not needed";
    f[1] = if !s.tape() {
        digital.into()
    } else if s.striped {
        "Straightens edges that shiver sideways".into()
    } else {
        "Only needed for striped tapes".into()
    };
    let k = t.scene(t.at / t.per());
    let left = c.camera && t.plan.as_ref().and_then(|p| p.steadied.get(k)).is_some_and(|m| *m < 0.05);
    let letters = s.scenes.get(k).is_some_and(|c| s.letters.iter().any(|l| l.0 < c.first + c.count && c.first < l.0 + l.1));
    f[2] = match (left, letters) {
        (true, true) => "Not here: the date would start to float".into(),
        (true, false) => "The camera stands still in this scene".into(),
        _ => "Takes out hand shake, keeps the pans".into(),
    };
    f[3] = if s.lost > 0 {
        format!("{} could not be read; bridged", crate::words::many(s.lost as usize, "picture"))
    } else if s.tape() {
        "White dashes and gaps from worn tape".into()
    } else {
        digital.into()
    };
    let grade = |v: f32| match v * 219. {
        v if v < 1.3 => ("Hardly any", "hardly any"),
        v if v < 2.6 => ("A little", "a little"),
        v if v < 4.5 => ("A fair amount", "a fair amount"),
        _ => ("A lot", "a lot"),
    };
    let (a, b) = (grade(s.noise), grade(s.colour_noise));
    f[4] = if a == b { format!("{} was found", a.0) } else { format!("{}; {} in the colours", a.0, b.1) };
    let slip = s.colour_right.hypot(s.colour_down);
    f[5] = match (slip >= 0.25, !s.stain.is_empty()) {
        (true, true) => format!("Slipped {slip:.1} dots, left edge stained"),
        (true, false) => format!("Slipped by {slip:.1} dots; put back"),
        (false, true) => "The left edge is stained; cleaned".into(),
        _ => "Sits right already".into(),
    };
    if let Some(sc) = s.scenes.get(k) {
        let l = &sc.look;
        let cast = (l.cast_u.powi(2) + l.cast_v.powi(2)).sqrt();
        let dull = l.white - l.black < 0.86 || l.saturation > 1.1;
        f[6] = match (dull, cast > 0.02) {
            (true, true) => "This scene is faded and tinted".into(),
            (true, false) => "This scene is faded".into(),
            (false, true) => "This scene has a tint".into(),
            _ => "This scene needs little".into(),
        };
    }
    let (l, t_, r, b) = (s.crop.left, s.crop.top, i.w as f32 - s.crop.right, i.h as f32 - s.crop.bottom);
    let cut: Vec<String> = [(l, "left"), (r, "right"), (t_, "top"), (b, "bottom")].iter().filter(|x| x.0 >= 0.5).map(|x| format!("{:.0} {}", x.0, x.1)).collect();
    f[7] = if cut.is_empty() { "Clean to the edges already".into() } else { format!("Dots cut: {}", cut.join(", ")) };
    if let Some(p) = &t.plan {
        let same = !p.tape && p.out_h as f32 <= i.h as f32 * 1.02;
        f[9] = if same { "Sharp already".into() } else { "With restraint, no halos".into() };
        f[8] = if p.out_h > i.h { format!("{} × {} becomes {} × {}", i.w, i.h, p.out_w, p.out_h) } else { format!("Large already: {} × {}", i.w, i.h) };
    }
    f[10] = if s.noise * 255. < 0.6 { "None needed, the picture is clean".into() } else { "Like film, so that nothing looks waxy".into() };
    let faults: Vec<&str> = s.heard.iter().flat_map(|h| &h.words).filter_map(|w| w.split(':').next()).collect();
    f[11] = if i.sound.is_empty() {
        "This tape has no sound".into()
    } else if t.quick {
        "Not listened to yet".into()
    } else if faults.is_empty() {
        "Sounds clean already".into()
    } else {
        // The first two, once each: "Hum and buzz, hiss"
        let mut v: Vec<String> = vec![];
        for w in faults {
            let w = if v.is_empty() { w.to_string() } else { w.to_lowercase() };
            if !v.iter().any(|o| o.eq_ignore_ascii_case(&w)) {
                v.push(w);
            }
        }
        v.truncate(2);
        v.join(", ")
    };
    let (a, n) = s.filled(t.hz());
    let (a, z) = (a as f64 / t.hz(), (s.frames - a - n) as f64 / t.hz());
    f[12] = match (a > 0., z > 0.) {
        _ if t.quick => "Not looked through yet".into(),
        (true, true) => format!("{} at the start, {} at the end", crate::words::span(a), crate::words::span(z)),
        (true, false) => format!("{} at the start", crate::words::span(a)),
        (false, true) => format!("{} at the end", crate::words::span(z)),
        _ => "None found".into(),
    };
    f
}

impl App {
    pub fn side(&mut self, ui: &mut Ui, r: Rect) {
        let look = self.look.clone();
        ui.painter().rect_filled(r, 0., look.panel);
        vline(ui.painter(), r.min.x, r.y_range(), look.edge);
        let Some(t) = self.current().cloned() else {
            return;
        };
        let mut c = t.choices.clone();
        let kit = Kit { look: &look, icons: &self.icons };
        let (x0, x1) = (r.min.x + 13., r.max.x - 11.);
        let mut y = r.min.y + 9.;
        let mut line = |h: f32| {
            let q = Rect::from_min_max(pos2(x0, y), pos2(x1, y + h));
            y += h;
            q
        };
        let ready = t.survey.is_some();
        kit.heading(ui, line(20.), "How much");
        kit.slider(ui, line(44.), &mut c.strength, 1.5, &[(0.5, "Gentle"), (1., "Usual"), (1.5, "Strong")], 1.);
        kit.heading(ui, line(24.), "What is done");
        // With little height each switch keeps one line; what was found stays in its tip.
        let tall = r.height() - 20. - 44. - 24. - 9. - 142.;
        const N: f32 = 13.;
        let two = tall >= N * 30.;
        let h = if two { (tall / N).min(34.) } else { (tall / N).clamp(16., 24.) };
        let f = found(&t);
        let striped = t.survey.as_ref().is_none_or(|s| s.striped);
        let tape = t.survey.as_ref().is_none_or(|s| s.tape());
        let sound = t.info.as_ref().is_none_or(|i| !i.sound.is_empty());
        let big = t.info.as_ref().is_some_and(|i| i.h >= 1080);
        let list: [(&mut bool, &str, &str, bool); 13] = [
            (&mut c.smooth, "Smooth motion", "Old video holds two half-pictures in every picture, a moment apart. Each becomes a full picture of its own, so movement is as smooth as it was on the television.", striped),
            (&mut c.lines, "Steady the lines", "Worn tape shifts every line a little sideways, so upright edges look wavy. Each line is put back in its place.", striped && tape),
            (&mut c.camera, "Steady the camera", "Takes the shake out of hand-held filming, gently. A little of the edge is given up for it.", true),
            (&mut c.streaks, "Repair streaks", "Where the tape has lost its coating, short white streaks flash up. They are filled from the pictures just before and after.", tape),
            (&mut c.clean, "Clean the noise", "The same spot is followed through several pictures and averaged, so noise goes and real detail stays.", true),
            (&mut c.colour, "Put colour back in place", "On tape the colours slip to the side and down. They are measured on this tape and moved back.", true),
            (&mut c.light, "Light and colour", "Faded, dark or tinted scenes get their light and colour back. Every scene has one setting, so nothing flickers.", true),
            (&mut c.trim, "Trim the edges", "Cuts off black edges and the torn strip at the bottom that televisions used to hide.", true),
            (&mut c.enlarge, "Enlarge", "Makes the picture larger along its own edges. It never adds detail that was not there.", !big),
            (&mut c.crisp, "Crisper", "A little more bite for soft tape.", true),
            (&mut c.grain, "Fine grain", "A breath of grain, as film has.", true),
            (&mut c.sound, "Clean the sound", "Hiss, hum, rumble and crackle are turned down. Voices, music and laughter stay, and so does a little air between the words.", sound),
            (&mut c.skip_blank, "Leave out empty tape", "Long stretches of snow, plain blue or black before the first scene and after the last one stay out of the film. Nothing between scenes is ever cut.", true),
        ];
        for (k, (on, label, tip, usable)) in list.into_iter().enumerate() {
            let q = line(h);
            let text = if two { tip.to_string() } else { format!("{}\n\n{tip}", f[k]) };
            kit.switch(ui, q, on, label, if two { &f[k] } else { "" }, &text, two, usable && ready);
        }
        let mut y = r.max.y - 134.;
        kit.heading(ui, Rect::from_min_max(pos2(x0, y), pos2(x1, y + 20.)), "The finished film");
        y += 24.;
        let pick = |ui: &mut Ui, y: f32, label: &str, f: &mut dyn FnMut(&mut Ui)| {
            ui.painter().text(pos2(x0, y + 11.), egui::Align2::LEFT_CENTER, label, font(12.), look.text);
            let q = Rect::from_min_max(pos2(x0 + 52., y), pos2(x1, y + 22.));
            ui.scope_builder(UiBuilder::new().id_salt(label).max_rect(q).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| f(ui));
        };
        const KINDS: [(Kind, &str); 3] = [(Kind::Mp4, "Plays everywhere (MP4)"), (Kind::Small, "Smaller, for newer devices"), (Kind::Edit, "Large, for editing")];
        pick(ui, y, "File", &mut |ui| {
            let now = KINDS.iter().find(|k| k.0 == c.kind).unwrap().1;
            let r = egui::ComboBox::from_id_salt("kind").selected_text(now).width(ui.available_width()).show_ui(ui, |ui| {
                for (k, l) in KINDS {
                    ui.selectable_value(&mut c.kind, k, l);
                }
            });
            r.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, format!("Kind of file: {now}")));
        });
        y += 27.;
        pick(ui, y, "Shape", &mut |ui| {
            kit.one_of(ui, &mut c.shape, &[(0., "As filmed"), (4. / 3., "4 : 3"), (16. / 9., "16 : 9")]);
        });
        y += 29.;
        let q = Rect::from_min_max(pos2(x0, y), pos2(x1, y + 24.));
        let many = self.kept.tapes.len() > 1;
        let (mut all, mut usual) = (false, false);
        ui.scope_builder(UiBuilder::new().id_salt("same").max_rect(q).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            let differs = self.kept.tapes.iter().any(|o| o.choices != c);
            all = kit.button(ui, "Same for all tapes", many && differs).on_hover_text("Uses these settings for every tape in the list, and for new ones").clicked();
            usual = kit.button(ui, "Usual", c != Choices::default()).on_hover_text("Back to the usual settings").clicked();
        });
        let note = "Every dot comes from your own tape.";
        let g = crate::kit::clip(ui, note, font(10.8), look.weak, x1 - x0);
        ui.painter().galley(pos2(x0, r.max.y - 21.), g, look.weak);
        if usual {
            c = Choices { kind: c.kind, shape: c.shape, ..Default::default() };
        }
        if c != t.choices {
            self.tape_mut(t.id).unwrap().choices = c.clone();
            self.changed(t.id);
        }
        if all {
            self.kept.usual = c.clone();
            let ids: Vec<u64> = self.kept.tapes.iter().filter(|o| o.choices != c && !matches!(o.state, crate::tape::State::Working)).map(|o| o.id).collect();
            for id in ids {
                self.tape_mut(id).unwrap().choices = c.clone();
                self.changed(id);
            }
            self.say("All tapes now use these settings.", false);
        }
    }
}
