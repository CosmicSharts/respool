//! The picture before and after with a line to drag between them, and the film below it to find one's way.

use crate::app::App;
use crate::kit::Kit;
use crate::tape::{State, Tape};
use crate::theme::{font, hline, shade, strong};
use crate::words;
use eframe::egui_wgpu::RenderState;
use egui::{Align2, Color32, CursorIcon, Rect, Sense, Shape, Stroke, StrokeKind, TextureId, Ui, UiBuilder, Vec2, pos2, vec2};
use restore_engine::view::{Shown, Subject, Viewer};
use std::sync::Arc;

pub struct Stage {
    /// Where the line stands, 0 to 1 across the picture.
    pub split: f32,
    pub play: bool,
    /// The whole original while a key is held.
    pub original: bool,
    /// 1 fits the picture into the window; otherwise screen dots for each dot of the film.
    zoom: Option<f32>,
    /// The point of the picture in the middle, 0 to 1.
    middle: Vec2,
    drag_line: bool,
    asked: Option<(u64, u64, bool)>,
    set: u64,
    faces: Vec<(TextureId, TextureId)>,
    last: Option<(Shown, (u32, u32))>,
    film: Option<(u64, u32, egui::TextureHandle)>,
    pub took: f32,
    /// Something was pressed here since this tape was chosen: from then on nothing moves by itself.
    pub touched: bool,
}

impl Default for Stage {
    fn default() -> Self {
        Self { split: 0.5, play: false, original: false, zoom: None, middle: vec2(0.5, 0.5), drag_line: false, asked: None, set: 0, faces: vec![], last: None, film: None, took: 0., touched: false }
    }
}

impl Stage {
    pub fn leave(&mut self) {
        self.play = false;
        self.asked = None;
        self.touched = false;
    }
    pub fn pause(&mut self, v: &Option<Viewer>) {
        if self.play {
            self.play = false;
            self.asked = None;
            if let Some(v) = v {
                v.pause();
            }
        }
    }
    /// Switches between the whole picture and a closer look.
    pub fn closer(&mut self, at: Option<Vec2>) {
        self.zoom = if self.zoom.is_some() { None } else { Some(2.) };
        if let Some(a) = at {
            self.middle = a;
        }
    }

    /// Takes over new pictures from the viewer.
    fn fetch(&mut self, v: &Viewer, rs: &RenderState) {
        let b = v.board.lock().unwrap();
        if b.set != self.set {
            let mut r = rs.renderer.write();
            for (x, y) in self.faces.drain(..) {
                r.free_texture(&x);
                r.free_texture(&y);
            }
            let soft = eframe::wgpu::FilterMode::Linear;
            self.faces = b.pairs.iter().map(|p| (r.register_native_texture(&rs.device, &p.before.view, soft), r.register_native_texture(&rs.device, &p.after.view, soft))).collect();
            self.set = b.set;
            self.last = None;
        }
        if let Some(s) = b.shown
            && s.set == self.set
        {
            let p = &b.pairs[s.pair];
            if s.took > 0. {
                self.took = s.took;
            }
            self.last = Some((s, (p.after.w, p.after.h)));
        }
    }
}

fn subject(t: &Tape) -> Option<Subject> {
    Some(Subject { key: t.key, tape: t.id, info: t.info.clone()?, plan: t.plan.clone()?, frames: t.frames() })
}

pub fn show(app: &mut App, ui: &mut Ui, r: Rect, rs: Option<&RenderState>) {
    let look = app.look.clone();
    ui.painter().rect_filled(r, 0., look.desk);
    app.stage.touched |= ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| r.contains(p)));
    let strip = Rect::from_min_max(pos2(r.min.x, r.max.y - 104.), r.max);
    let area = Rect::from_min_max(r.min, pos2(r.max.x, strip.min.y));

    // Ask for what is to be seen, and take over what is ready.
    let id = app.chosen.unwrap_or(0);
    let sub = app.current().and_then(subject);
    if let (Some(v), Some(rs)) = (&app.viewer, rs) {
        app.stage.fetch(v, rs);
        if let Some(s) = &sub {
            let at = app.kept.tapes.iter().find(|t| t.id == id).map_or(0, |t| t.at);
            let st = &mut app.stage;
            if st.play {
                match (st.asked, st.last) {
                    (Some((k, _, true)), Some((sh, _))) if k == s.key => {
                        // The film carries the place along.
                        if sh.key == s.key {
                            let done = !sh.playing && sh.picture + 2 >= s.frames * s.plan.per_frame as u64;
                            if let Some(t) = app.kept.tapes.iter_mut().find(|t| t.id == id)
                                && (sh.playing || done)
                            {
                                t.at = sh.picture;
                            }
                            if done {
                                app.stage.play = false;
                            }
                        }
                    }
                    _ => {
                        v.play(s.clone(), at);
                        st.asked = Some((s.key, at, true));
                    }
                }
            } else if st.asked != Some((s.key, at, false)) {
                v.show(s.clone(), at);
                st.asked = Some((s.key, at, false));
            }
        }
    }

    let kit = Kit { look: &look, icons: &app.icons };
    let trouble = app.viewer.as_ref().and_then(|v| v.board.lock().unwrap().trouble.clone());
    let have = app.stage.last.filter(|(s, _)| s.tape == id && sub.is_some());
    let wrong = app.current().and_then(|t| if let State::Trouble(e) = &t.state { Some((e.clone(), t.missing)) } else { None });
    let (mut off, mut again) = (false, false);
    if let Some((s, size)) = have {
        picture(&mut app.stage, ui, area, s, size);
        // Read, but the film could not be made: the reason in full, over the picture.
        if let Some((e, _)) = &wrong {
            let g = crate::kit::block(ui, e, font(12.5), look.text, area.width() - 60.);
            let b = Rect::from_min_size(area.min, vec2(area.width(), g.size().y + 16.));
            ui.painter().rect_filled(b, 0., look.warm());
            app.icons.paint(ui.painter(), "warn", Rect::from_center_size(pos2(b.min.x + 20., b.center().y), vec2(17., 17.)), 1., look.dark);
            ui.painter().galley(pos2(b.min.x + 38., b.min.y + 8.), g, look.text);
        }
    } else if let Some((e, missing)) = &wrong {
        let help = if *missing { "Connect the disk it is on, or put the file back. It is read again by itself." } else { "If another program can play it, try once more. If none can, the file is not a film or the copy went wrong." };
        let mut y = area.center().y - 60.;
        for (text, f, c) in [(e.as_str(), strong(15.), 225), (help, font(13.), 170)] {
            let mut job = egui::text::LayoutJob::simple(text.into(), f, Color32::from_gray(c), (area.width() - 80.).min(460.));
            job.halign = egui::Align::Center;
            let g = ui.painter().layout_job(job);
            let high = g.size().y;
            ui.painter().galley(pos2(area.center().x, y), g, Color32::WHITE);
            y += high + 12.;
        }
        let row = Rect::from_min_size(pos2(area.center().x - 125., y + 6.), vec2(250., 26.));
        ui.scope_builder(UiBuilder::new().id_salt("wrong").max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            again = kit.button(ui, "Try once more", true).clicked();
            off = kit.button(ui, "Take it off this list", true).clicked();
        });
    } else {
        let g = crate::kit::block(ui, &trouble.unwrap_or("Looking at the tape…".into()), font(14.), Color32::from_gray(190), area.width() - 80.);
        ui.painter().galley(area.center() - g.size() / 2., g, Color32::WHITE);
    }

    // The film below
    if off {
        app.remove(id);
        return;
    }
    if again {
        app.again(id);
    }
    let kit = Kit { look: &look, icons: &app.icons };
    shade(ui.painter(), strip, look.bar);
    hline(ui.painter(), strip.x_range(), strip.min.y, look.edge);
    let Some(t) = app.kept.tapes.iter().find(|t| t.id == id).cloned() else {
        return;
    };
    let line = Rect::from_min_max(strip.min + vec2(12., 11.), pos2(strip.max.x - 12., strip.min.y + 55.));
    let mut to = timeline(&mut app.stage, ui, line, &t, &look);
    let row = Rect::from_min_max(pos2(strip.min.x + 10., line.max.y + 13.), pos2(strip.max.x - 10., strip.max.y - 8.));
    let last = (t.frames() * t.per()).saturating_sub(1);
    let (mut toggle, mut clip, mut photo) = (false, false, false);
    let busy = app.viewer.as_ref().is_none_or(|v| v.board.lock().unwrap().busy);
    ui.scope_builder(UiBuilder::new().id_salt("buttons").max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        let ready = sub.is_some();
        if kit.small(ui, "start", false, ready, "Back to the beginning (Home)").clicked() {
            to = Some(0);
        }
        if kit.small(ui, "back", false, ready, "One picture back (left arrow; with Shift one second)").clicked() {
            to = Some(t.at.saturating_sub(1));
        }
        let playing = app.stage.play;
        if kit.small(ui, if playing { "pause" } else { "play" }, playing, ready, if playing { "Pause (space bar)" } else { "Play it restored from here (space bar)" }).clicked() {
            toggle = true;
        }
        if kit.small(ui, "next", false, ready, "One picture on (right arrow; with Shift one second)").clicked() {
            to = Some((t.at + 1).min(last));
        }
        ui.add_space(8.);
        let hz = t.hz() * t.per() as f64;
        let place = format!("{}  of  {}", words::time(t.at as f64 / hz), words::time(t.seconds()));
        ui.label(egui::RichText::new(place).size(12.5));
        if let Some(s) = &t.survey
            && !t.quick
            && (s.scenes.len() > 1 || s.full_scenes() == 0)
        {
            let k = t.scene(t.at / t.per());
            let mut text = s.number(k).map_or("Empty tape".into(), |n| format!("Scene {n} of {}", s.full_scenes()));
            if let Some(d) = &s.scenes[k].filmed {
                text += &format!(" · filmed {d}");
            }
            ui.add_space(8.);
            ui.label(egui::RichText::new(text).size(12.).color(look.weak));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let on = app.stage.zoom.is_some();
            if kit.small(ui, "zoom", on, ready, "Closer look (Z, or double-click the picture)").clicked() {
                app.stage.closer(None);
            }
            let r = kit.small(ui, "eye", app.stage.original, ready, "Hold to see the whole picture as it was (O)");
            if r.is_pointer_button_down_on() {
                app.stage.original = true;
            }
            ui.add_space(8.);
            let calm = ready && !t.quick && !app.running && app.clip.is_none();
            if kit.small(ui, "both", app.clip.is_some(), calm, "Make a short film of before and after from here, 15 seconds, to show somebody").clicked() {
                clip = true;
            }
            if kit.small(ui, "photo", false, ready && !busy, "Save this restored picture as a photo").clicked() {
                photo = true;
            }
        });
    });
    if toggle {
        app.stage.play = !app.stage.play;
        if app.stage.play && t.at >= last {
            if let Some(t) = app.tape_mut(id) {
                t.at = 0;
            }
            app.stage.asked = None;
        }
    }
    if let Some(n) = to {
        app.go(n);
    }
    if clip {
        app.make_clip();
    }
    if photo {
        app.keep_picture();
    }
}

fn picture(st: &mut Stage, ui: &mut Ui, area: Rect, s: Shown, size: (u32, u32)) {
    let ppp = ui.ctx().pixels_per_point();
    let (w, h) = (size.0 as f32, size.1 as f32);
    let room = area.shrink2(vec2(14., 12.));
    let fit = (room.width() / w).min(room.height() / h);
    let scale = st.zoom.map_or(fit, |z| (z / ppp).max(fit * 1.3));
    let full = vec2(w, h) * scale;
    // Keep the closer look inside the picture
    let half = room.size() / full / 2.;
    let hold = |m: f32, h: f32| if h >= 0.5 { 0.5 } else { m.clamp(h, 1. - h) };
    st.middle = vec2(hold(st.middle.x, half.x), hold(st.middle.y, half.y));
    let whole = Rect::from_min_size(room.center() - full * st.middle, full);
    let seen = whole.intersect(room);
    let resp = ui.allocate_rect(seen, Sense::click_and_drag());
    let line_x = |st: &Stage| {
        if st.zoom.is_some() { seen.min.x + seen.width() * st.split } else { whole.min.x + full.x * st.split }
    };
    let near = resp.hover_pos().is_some_and(|p| (p.x - line_x(st)).abs() < 14.);
    if resp.drag_started() || (resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.any_pressed())) {
        st.drag_line = st.zoom.is_none() || near;
    }
    if resp.double_clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            st.closer(Some((p - whole.min) / full));
        }
    } else if resp.dragged() || (resp.is_pointer_button_down_on() && st.drag_line && resp.hovered()) {
        if st.drag_line {
            if let Some(p) = resp.interact_pointer_pos()
                && resp.dragged()
            {
                st.split = ((p.x - seen.min.x) / seen.width()).clamp(0., 1.);
            }
        } else {
            st.middle -= resp.drag_delta() / full;
        }
    }
    if near || (st.drag_line && resp.dragged()) {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    } else if st.zoom.is_some() && resp.hovered() {
        ui.ctx().set_cursor_icon(if resp.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "The picture before and after"));

    let Some(face) = st.faces.get(s.pair) else {
        return;
    };
    let p = ui.painter().with_clip_rect(room);
    let x = if st.original { seen.max.x } else { line_x(st) };
    let uv = |r: Rect| Rect::from_min_max(((r.min - whole.min) / full).to_pos2(), ((r.max - whole.min) / full).to_pos2());
    let (a, b) = (Rect::from_min_max(seen.min, pos2(x, seen.max.y)), Rect::from_min_max(pos2(x, seen.min.y), seen.max));
    if a.width() > 0. {
        p.image(face.0, a, uv(a), Color32::WHITE);
    }
    if b.width() > 0. {
        p.image(face.1, b, uv(b), Color32::WHITE);
    }
    let tag = |r: Rect, text: &str, right: bool| {
        let g = p.layout_no_wrap(text.into(), strong(11.5), Color32::WHITE);
        let q = g.size() + vec2(14., 7.);
        if r.width() < q.x + 14. {
            return;
        }
        let at = if right { pos2(r.max.x - 7. - q.x, r.min.y + 7.) } else { r.min + vec2(7., 7.) };
        p.rect_filled(Rect::from_min_size(at, q), 1., Color32::from_black_alpha(150));
        p.galley(at + vec2(7., 3.5), g, Color32::WHITE);
    };
    tag(a, "Before", false);
    tag(b, "After", true);
    if !st.original {
        let y = seen.y_range();
        p.rect_filled(Rect::from_min_max(pos2(x - 1.5, y.min), pos2(x + 1.5, y.max)), 0., Color32::from_black_alpha(110));
        p.rect_filled(Rect::from_min_max(pos2(x - 0.75, y.min), pos2(x + 0.75, y.max)), 0., Color32::WHITE);
        let k = Rect::from_center_size(pos2(x, seen.center().y), vec2(24., 30.));
        p.rect_filled(k.expand(1.), 2., Color32::from_black_alpha(130));
        shade(&p, k, (Color32::WHITE, Color32::from_gray(214)));
        for s in [-1f32, 1.] {
            let c = k.center() + vec2(5.5 * s, 0.);
            p.add(Shape::convex_polygon(vec![c + vec2(3.5 * s, 0.), c + vec2(-1.5 * s, -5.), c + vec2(-1.5 * s, 5.)], Color32::from_gray(60), Stroke::NONE));
        }
    }
}

/// Little pictures along the film with the scenes marked. Returns where the person wants to go.
fn timeline(st: &mut Stage, ui: &mut Ui, r: Rect, t: &Tape, look: &crate::theme::Look) -> Option<u64> {
    let resp = ui.allocate_rect(r.expand2(vec2(0., 6.)), Sense::click_and_drag());
    let p = ui.painter().clone();
    p.rect_filled(r, 0., Color32::from_gray(28));
    let frames = t.frames().max(1);
    let x_of = |f: f64| r.min.x + r.width() * (f / frames as f64) as f32;
    let mut sheet = None;
    if let Some(s) = &t.strip
        && s.count() > 0
    {
        // All little pictures in one, side by side in rows of sixteen
        const WIDE: usize = 16;
        if st.film.as_ref().is_none_or(|f| f.0 != t.id || f.1 != s.count() as u32) {
            let rows = s.count().div_ceil(WIDE);
            let (w, h) = (s.w as usize, s.h as usize);
            let mut img = egui::ColorImage::filled([w * WIDE, h * rows], Color32::BLACK);
            for k in 0..s.count() {
                let Some(px) = s.picture(k) else { break };
                let (cx, cy) = (k % WIDE * w, k / WIDE * h);
                for y in 0..h {
                    for x in 0..w {
                        let c = &px[(y * w + x) * 3..];
                        img.pixels_mut()[(cy + y) * w * WIDE + cx + x] = Color32::from_rgb(c[0], c[1], c[2]);
                    }
                }
            }
            st.film = Some((t.id, s.count() as u32, ui.ctx().load_texture("film", img, egui::TextureOptions::LINEAR)));
        }
        let tex = &st.film.as_ref().unwrap().2;
        let rows = s.count().div_ceil(WIDE) as f32;
        let uv = |k: usize| Rect::from_min_size(pos2((k % WIDE) as f32 / WIDE as f32, (k / WIDE) as f32 / rows), vec2(1. / WIDE as f32, 1. / rows)).shrink2(vec2(0.4 / (s.w as f32 * WIDE as f32), 0.4 / (s.h as f32 * rows)));
        let w = r.height() * s.w as f32 / s.h as f32;
        let n = (r.width() / w).round().max(1.);
        let w = r.width() / n;
        for k in 0..n as usize {
            let f = (k as f64 + 0.5) / n as f64 * frames as f64;
            let q = Rect::from_min_size(pos2(r.min.x + w * k as f32, r.min.y), vec2(w, r.height()));
            p.image(tex.id(), q, uv(((f / s.every as f64) as usize).min(s.count() - 1)), Color32::WHITE);
        }
        sheet = Some((tex.id(), Arc::clone(s), rows));
    }
    if let Some(s) = &t.survey
        && !t.quick
    {
        // A cut every few points would only be a grey smear.
        let mut last = f32::MIN;
        for c in s.scenes.iter() {
            let x = x_of(c.first as f64);
            if c.blank {
                p.rect_filled(Rect::from_min_max(pos2(x, r.min.y), pos2(x_of((c.first + c.count) as f64), r.max.y)), 0., Color32::from_black_alpha(170));
            }
            if c.first > 0 && x - last > 4. {
                p.rect_filled(Rect::from_min_max(pos2(x - 0.5, r.min.y), pos2(x + 0.5, r.max.y)), 0., Color32::from_white_alpha(190));
                p.add(Shape::convex_polygon(vec![pos2(x - 3.5, r.min.y - 4.), pos2(x + 3.5, r.min.y - 4.), pos2(x, r.min.y + 1.)], look.weak, Stroke::NONE));
                last = x;
            }
        }
    }
    p.rect_stroke(r, 0., Stroke::new(1., look.edge), StrokeKind::Outside);
    if let Some(v) = t.looking
        && t.strip.is_none()
    {
        let g = p.layout_no_wrap(format!("Looking through the whole tape… {}%", (v * 100.) as u32), font(12.), Color32::from_gray(200));
        p.galley(r.center() - g.size() / 2., g, Color32::WHITE);
    }
    let per = t.per();
    let x = x_of((t.at / per) as f64 + (t.at % per) as f64 / per as f64);
    p.rect_filled(Rect::from_min_max(pos2(x - 2., r.min.y - 5.), pos2(x + 2., r.max.y + 5.)), 1., Color32::from_black_alpha(140));
    p.rect_filled(Rect::from_min_max(pos2(x - 1., r.min.y - 4.), pos2(x + 1., r.max.y + 4.)), 0., Color32::from_rgb(255, 196, 60));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, "The film"));
    let at = |q: egui::Pos2| ((((q.x - r.min.x) / r.width()).clamp(0., 1.) as f64 * frames as f64) as u64).min(frames - 1);
    if let Some(q) = resp.hover_pos()
        && !resp.dragged()
    {
        // What is there, a little bigger
        let f = at(q);
        let top = p.with_layer_id(egui::LayerId::new(egui::Order::Tooltip, resp.id)).with_clip_rect(ui.ctx().content_rect());
        let (w, h) = sheet.as_ref().map_or((92., 0.), |(_, s, _)| (s.w as f32 * 1.7, s.h as f32 * 1.7));
        let bx = (q.x - w / 2.).clamp(r.min.x, r.max.x - w);
        let b = Rect::from_min_size(pos2(bx, r.min.y - h - 30.), vec2(w, h + 20.));
        top.rect_filled(b.expand(3.), 1., Color32::from_rgb(24, 26, 29));
        if let Some((id, s, rows)) = &sheet {
            let k = ((f / s.every as u64) as usize).min(s.count() - 1);
            let uv = Rect::from_min_size(pos2((k % 16) as f32 / 16., (k / 16) as f32 / rows), vec2(1. / 16., 1. / rows));
            top.image(*id, Rect::from_min_size(b.min, vec2(w, h)), uv, Color32::WHITE);
        }
        top.text(pos2(b.center().x, b.max.y - 9.), Align2::CENTER_CENTER, words::time(f as f64 / t.hz()), font(11.5), Color32::WHITE);
    }
    if resp.clicked() || resp.dragged() || resp.drag_started() {
        return resp.interact_pointer_pos().map(|q| at(q) * per);
    }
    None
}
