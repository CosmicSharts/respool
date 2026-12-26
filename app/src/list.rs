//! The list of tapes on the left, and the large empty place before there are any.

use crate::app::App;
use crate::kit::{Kit, clip};
use crate::tape::{State, Tape};
use crate::theme::{font, hline, strong, vline};
use crate::words;
use egui::{Align2, Color32, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, UiBuilder, pos2, vec2};
use std::collections::HashMap;

const ROW: f32 = 66.;

#[derive(Default)]
pub struct Thumbs(HashMap<u64, (usize, TextureHandle)>);

enum Act {
    Choose(u64),
    Remove(u64),
    Again(u64),
    Show(std::path::PathBuf),
    Play(std::path::PathBuf),
}

/// The little picture that shows most: bright and dark together, not black or blue.
fn best(t: &Tape) -> Option<usize> {
    let s = t.strip.as_ref()?;
    (0..s.count()).max_by_key(|k| {
        let v = s.picture(*k).unwrap_or(&[]);
        let l: Vec<i64> = v.chunks(3).step_by(3).map(|c| (c[0] as i64 * 2 + c[1] as i64 * 5 + c[2] as i64) / 8).collect();
        let n = l.len().max(1) as i64;
        let m = l.iter().sum::<i64>() / n;
        let spread = l.iter().map(|x| (x - m) * (x - m)).sum::<i64>() / n;
        spread - (m - 110).abs() * 6
    })
}

impl App {
    fn thumb(&mut self, ui: &Ui, t: &Tape) -> Option<(egui::TextureId, f32)> {
        let s = t.strip.as_ref()?;
        let known = self.thumbs.0.get(&t.id).filter(|x| x.0 == s.rgb.len());
        if known.is_none() {
            let px = s.picture(best(t)?)?;
            let img = egui::ColorImage::from_rgb([s.w as usize, s.h as usize], px);
            self.thumbs.0.insert(t.id, (s.rgb.len(), ui.ctx().load_texture("tape", img, egui::TextureOptions::LINEAR)));
        }
        Some((self.thumbs.0[&t.id].1.id(), s.w as f32 / s.h as f32))
    }

    pub fn list(&mut self, ui: &mut Ui, r: Rect) {
        let look = self.look.clone();
        ui.painter().rect_filled(r, 0., look.panel);
        let foot = Rect::from_min_max(pos2(r.min.x, r.max.y - 66.), r.max);
        let body = Rect::from_min_max(r.min, pos2(r.max.x, foot.min.y));
        let tapes = self.kept.tapes.clone();
        let mut act = None;
        ui.scope_builder(UiBuilder::new().id_salt("rows").max_rect(body), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ROW - ui.spacing().item_spacing.y, tapes.len(), |ui, which| {
                for t in &tapes[which] {
                    let (q, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW - ui.spacing().item_spacing.y), Sense::click());
                    let q = q.expand2(vec2(0., ui.spacing().item_spacing.y / 2.));
                    self.row(ui, q, &resp, t);
                    if resp.clicked() || resp.secondary_clicked() {
                        act = Some(Act::Choose(t.id));
                    }
                    if resp.double_clicked()
                        && let (State::Done(_), Some(o)) = (&t.state, &t.out)
                    {
                        act = Some(Act::Play(o.clone()));
                    }
                    let name = t.name();
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, self.chosen == Some(t.id), name.clone()));
                    if let (State::Done(_), Some(o)) = (&t.state, &t.out) {
                        let at = Rect::from_min_size(pos2(q.max.x - 72., q.max.y - 30.), vec2(60., 24.));
                        // A child of its own: a scope would pull the next row up.
                        let mut part = ui.new_child(UiBuilder::new().id_salt(("film", t.id)).max_rect(at).layout(egui::Layout::right_to_left(egui::Align::Center)));
                        part.spacing_mut().item_spacing.x = 3.;
                        let kit = Kit { look: &look, icons: &self.icons };
                        if kit.small(&mut part, "folder", false, true, "Show the finished film in its folder").clicked() {
                            act = Some(Act::Show(o.clone()));
                        }
                        if kit.small(&mut part, "play", false, true, "Play the finished film").clicked() {
                            act = Some(Act::Play(o.clone()));
                        }
                    }
                    let mut about = t.path.display().to_string();
                    if let State::Trouble(e) = &t.state {
                        about = format!("{e}\n\n{about}");
                    }
                    resp.on_hover_text(about).context_menu(|ui| {
                        if let Some(o) = t.out.as_ref().filter(|_| matches!(t.state, State::Done(_))) {
                            if ui.button("Play the finished film").clicked() {
                                act = Some(Act::Play(o.clone()));
                            }
                            if ui.button("Show the finished film in its folder").clicked() {
                                act = Some(Act::Show(o.clone()));
                            }
                        }
                        if ui.button("Show the tape file in its folder").clicked() {
                            act = Some(Act::Show(t.path.clone()));
                        }
                        ui.separator();
                        if matches!(t.state, State::Done(_) | State::Trouble(_)) && ui.button("Restore it again").clicked() {
                            act = Some(Act::Again(t.id));
                        }
                        if ui.button("Take it off this list").on_hover_text("The file itself stays where it is.").clicked() {
                            act = Some(Act::Remove(t.id));
                        }
                    });
                }
            });
        });
        match act {
            Some(Act::Choose(id)) => self.choose(id),
            Some(Act::Remove(id)) => self.remove(id),
            Some(Act::Show(p)) => crate::system::reveal(&p),
            Some(Act::Play(p)) => crate::system::open(&p),
            Some(Act::Again(id)) => self.again(id),
            None => {}
        }

        // Totals
        ui.painter().rect_filled(foot, 0., look.strip);
        hline(ui.painter(), foot.x_range(), foot.min.y, look.edge);
        let todo = self.todo();
        let n = self.kept.tapes.len();
        let all: f64 = self.kept.tapes.iter().map(|t| t.seconds()).sum();
        let rest: Option<f64> = self
            .kept
            .tapes
            .iter()
            .map(|t| match t.state {
                State::Working => Some(t.progress.left as f64),
                _ if todo.contains(&t.id) => self.guess(t),
                _ => Some(0.),
            })
            .sum();
        // The films themselves, and room to put the largest of them together
        let weights: Vec<u64> = self.kept.tapes.iter().filter(|t| todo.contains(&t.id) || t.state == State::Working).map(|t| t.weight()).collect();
        let need = weights.iter().max().map_or(0, |m| weights.iter().sum::<u64>() + m * 11 / 10 + crate::work::LEAST_ROOM);
        let room = self.room();
        let p = ui.painter();
        let x = foot.min.x + 10.;
        p.text(pos2(x, foot.min.y + 14.), Align2::LEFT_CENTER, format!("{}, {} in all", words::many(n, "tape"), words::span(all)), font(12.), look.text);
        let work = match rest {
            _ if todo.is_empty() && !self.running => "Nothing left to do".into(),
            Some(s) => format!("About {} of work", words::span(s)),
            None => "Finding out how long it takes…".into(),
        };
        p.text(pos2(x, foot.min.y + 32.), Align2::LEFT_CENTER, work, font(12.), look.text);
        if let Some(f) = room {
            let short = need > f;
            let text = if need > 0 { format!("Needs {}, {} free", words::size(need), words::size(f)) } else { format!("{} free", words::size(f)) };
            p.text(pos2(x, foot.min.y + 50.), Align2::LEFT_CENTER, text, font(12.), if short { look.bad } else { look.weak });
        }
        vline(ui.painter(), r.max.x - 1., r.y_range(), look.edge);
    }

    fn row(&mut self, ui: &Ui, q: Rect, resp: &egui::Response, t: &Tape) {
        let look = self.look.clone();
        let on = self.chosen == Some(t.id);
        if on {
            ui.painter().rect_filled(q, 0., look.on.1);
        } else if resp.hovered() {
            ui.painter().rect_filled(q, 0., look.hot.1);
        }
        hline(ui.painter(), q.x_range(), q.max.y - 1., look.edge.gamma_multiply(0.35));
        let box_ = Rect::from_min_size(q.min + vec2(9., 9.), vec2(64., 48.));
        ui.painter().rect_filled(box_, 0., Color32::from_gray(26));
        let thumb = self.thumb(ui, t);
        let kit = Kit { look: &look, icons: &self.icons };
        if let Some((id, shape)) = thumb {
            let h = (box_.width() / shape).min(box_.height());
            let pic = Rect::from_center_size(box_.center(), vec2(h * shape, h));
            ui.painter().image(id, pic, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
        } else {
            kit.icons.paint(ui.painter(), "tape", Rect::from_center_size(box_.center(), vec2(30., 30.)), 0.55, true);
        }
        ui.painter().rect_stroke(box_, 0., Stroke::new(1., look.edge), StrokeKind::Outside);
        let x = box_.max.x + 9.;
        let w = q.max.x - x - 14.;
        let g = clip(ui, &t.name(), strong(12.5), look.text, w);
        ui.painter().galley(pos2(x, q.min.y + 8.), g, look.text);
        let c = if t.short() { look.bad } else { look.weak };
        let g = clip(ui, &t.about(), font(11.), c, w);
        ui.painter().galley(pos2(x, q.min.y + 26.), g, c);
        let y = q.min.y + 50.;
        let say = |text: &str, c: Color32, dx: f32| {
            let g = clip(ui, text, font(11.5), c, w - dx);
            ui.painter().galley(pos2(x + dx, y - g.size().y / 2.), g, c);
        };
        let mark = |name: &str| self.icons.paint(ui.painter(), name, Rect::from_center_size(pos2(x + 6., y), vec2(13., 13.)), 1., look.dark);
        match (&t.state, t.looking) {
            (State::Trouble(e), _) => {
                mark("warn");
                say(e, look.bad, 17.);
            }
            (State::Working, _) => {
                let part = t.progress.done as f32 / t.progress.total.max(1) as f32;
                let text = if t.progress.joining {
                    "Finishing…".into()
                } else if t.progress.done == 0 {
                    "Starting…".into()
                } else {
                    format!("{}%, {} left", (part * 100.) as u32, words::span(t.progress.left as f64))
                };
                let g = ui.painter().layout_no_wrap(text, font(11.), look.text);
                let bw = (w - g.size().x - 8.).max(24.);
                kit.progress(ui, Rect::from_min_size(pos2(x, y - 4.5), vec2(bw, 9.)), part);
                ui.painter().galley(pos2(x + bw + 8., y - g.size().y / 2.), g, look.text);
            }
            (State::Done(took), _) => {
                mark("tick");
                let g = clip(ui, &format!("Done in {}", words::span(*took as f64)), font(11.5), look.good, w - 17. - 60.);
                ui.painter().galley(pos2(x + 17., y - g.size().y / 2.), g, look.good);
            }
            (_, Some(v)) => {
                let before = if t.state == State::Waiting { "In line. " } else { "" };
                say(&format!("{before}Looking at the tape… {}%", (v * 100.) as u32), look.weak, 0.)
            }
            (State::Fresh, _) => say("Next to be looked at", look.weak, 0.),
            (State::Ready, _) => match self.guess(t) {
                Some(s) => say(&format!("Ready, about {}", words::span(s)), look.text, 0.),
                None => say("Ready", look.text, 0.),
            },
            (State::Waiting, _) => {
                mark("clock");
                match self.guess(t) {
                    Some(s) => say(&format!("In line, about {}", words::span(s)), look.text, 17.),
                    None => say("In line", look.text, 17.),
                }
            }
            (State::Stopped, _) => say("Stopped; carries on from there", look.text, 0.),
        }
    }

    /// What is seen before there is any tape.
    pub fn empty(&mut self, ui: &mut Ui, r: Rect) {
        let look = self.look.clone();
        ui.painter().rect_filled(r, 0., look.panel);
        let resp = ui.allocate_rect(r, Sense::click());
        let w = (r.width() - 120.).min(700.);
        let b = Rect::from_center_size(r.center() - vec2(0., 10.), vec2(w, 330f32.min(r.height() - 50.)));
        ui.painter().rect_filled(b, 2., if resp.hovered() { look.hot.1 } else { look.field });
        let dash = Stroke::new(1.5, if resp.hovered() { look.accent } else { look.edge });
        ui.painter().extend(egui::Shape::dashed_line(&[b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom(), b.left_top()], dash, 7., 5.));
        self.icons.paint(ui.painter(), "tape", Rect::from_center_size(pos2(b.center().x, b.min.y + 66.), vec2(84., 84.)), 1., look.dark);
        let mut y = b.min.y + 122.;
        for (text, f, c, gap) in [
            ("Drop your old tapes here", strong(22.), look.text, 12.),
            ("One film from a camcorder or video recorder, or a whole folder of them.\nOr press here to choose.", font(13.5), look.weak, 20.),
            (
                "Then press Restore. Stripes, noise, wobble and faded colours are put right on this computer.\nNothing is sent anywhere, and your originals are never touched.\nNothing is made up either: no invented faces, no invented detail.",
                font(12.5),
                look.weak,
                0.,
            ),
        ] {
            let mut job = egui::text::LayoutJob::simple(text.into(), f, c, w - 110.);
            job.halign = egui::Align::Center;
            let g = ui.painter().layout_job(job);
            let high = g.size().y;
            ui.painter().galley(pos2(b.center().x, y), g, c);
            y += high + gap;
        }
        ui.ctx().set_cursor_icon(if resp.hovered() { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default });
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Choose tapes"));
        if resp.clicked() {
            self.ask_for_tapes();
        }
    }
}
