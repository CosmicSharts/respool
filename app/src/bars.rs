//! The bar with the buttons at the top, the line of news at the bottom, and questions laid over the window.

use crate::app::App;
use crate::kit::{Kit, clip};
use crate::tape::State;
use crate::theme::{font, hline, shade, strong};
use crate::words;
use egui::{Align, Align2, Color32, Layout, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use restore_engine::render::Job;
use std::time::Duration;

/// How high the strip with a question is.
pub const BANNER: f32 = 44.;

impl App {
    pub fn bar(&mut self, ui: &mut Ui, r: Rect) {
        let look = self.look.clone();
        shade(ui.painter(), r, look.bar);
        hline(ui.painter(), r.x_range(), r.max.y - 1., look.edge);
        let (mut add, mut go, mut folder, mut beside, mut dark, mut help) = (false, false, false, false, false, false);
        let todo = self.todo().len();
        // With nothing left to do, the next thing anybody wants is to see the film.
        let film = self.current().filter(|t| todo == 0 && !self.running && matches!(t.state, State::Done(_))).and_then(|t| t.out.clone());
        let kit = Kit { look: &look, icons: &self.icons };
        ui.scope_builder(UiBuilder::new().id_salt("left").max_rect(r.shrink2(vec2(8., 5.))).layout(Layout::left_to_right(Align::Center)), |ui| {
            add = kit.big(ui, "add", "Add tapes", self.blocked.is_none(), "Choose films from your tapes (Command O). You can also drop them anywhere on this window.").clicked();
            ui.add_space(4.);
            let label = if self.running {
                "Stop".to_string()
            } else if film.is_some() {
                "Play this film".into()
            } else {
                match todo {
                    0 => "Restore".into(),
                    1 => "Restore this tape".into(),
                    n => format!("Restore {n} tapes"),
                }
            };
            let q = ui.available_rect_before_wrap();
            let b = Rect::from_min_size(pos2(q.min.x, q.center().y - 19.), vec2(196., 38.));
            let resp = kit.main(ui, b, if self.running { "stopw" } else { "run" }, &label, self.running, self.running || film.is_some() || (todo > 0 && self.blocked.is_none()));
            go = resp.clicked();
            resp.on_hover_text(match (self.running, film.is_some()) {
                (true, _) => "Stops at once. What is finished is kept, and it carries on from there next time.",
                (_, true) => "Opens the finished film in your film player.",
                _ => "Does everything in the list, one after the other. You can leave it alone overnight.",
            });
        });
        ui.scope_builder(UiBuilder::new().id_salt("right").max_rect(r.shrink2(vec2(10., 5.))).layout(Layout::right_to_left(Align::Center)), |ui| {
            dark = kit.small(ui, "night", look.dark, true, "Dark window").clicked();
            help = kit.small(ui, "help", false, true, "Help and keys (F1)").clicked();
            ui.add_space(8.);
            folder = kit.button(ui, "Change…", true).clicked();
            if self.kept.save_to.is_some() {
                beside = kit.button(ui, "Beside the tapes", true).on_hover_text("Puts each film next to its tape").clicked();
            }
            let place = self.kept.save_to.as_ref().map_or("next to each tape".to_string(), |p| p.display().to_string());
            let room = (ui.available_width() - 330.).clamp(60., 420.);
            let g = clip(ui, &place, font(12.5), look.text, room);
            let l = ui.painter().layout_no_wrap("Films go".into(), font(12.5), look.weak);
            let (q, resp) = ui.allocate_exact_size(vec2(l.size().x + 6. + g.size().x + 4., 22.), Sense::hover());
            let y = q.center().y;
            ui.painter().galley(pos2(q.min.x, y - l.size().y / 2.), l.clone(), look.weak);
            ui.painter().galley(pos2(q.min.x + l.size().x + 6., y - g.size().y / 2.), g, look.text);
            resp.on_hover_text(place);
        });
        if add {
            self.ask_for_tapes();
        }
        self.help |= help;
        match film {
            _ if !go => {}
            Some(f) => crate::system::open(&f),
            None if self.running => self.stop(),
            None => self.start(),
        }
        if folder {
            self.ask_for_folder();
        }
        if beside {
            self.kept.save_to = None;
            self.save();
        }
        if dark {
            self.kept.dark = !self.kept.dark;
            self.look = crate::theme::Look::new(self.kept.dark);
            self.look.apply(ui.ctx());
            self.save();
        }
    }

    pub fn foot(&mut self, ui: &mut Ui, r: Rect) {
        let look = self.look.clone();
        ui.painter().rect_filled(r, 0., look.strip);
        hline(ui.painter(), r.x_range(), r.min.y, look.edge);
        let y = r.center().y + 0.5;
        let chip = self.workers.as_ref().and_then(|w| w.chip.lock().unwrap().clone().ok());
        let working = self.kept.tapes.iter().find(|t| t.state == State::Working);
        let mut right = String::new();
        if let Some(t) = working
            && t.progress.speed > 0.
        {
            let s = t.progress.speed;
            right = if s >= 1.95 { format!("{s:.0} times faster than playing") } else { format!("{s:.1} times as fast as playing") };
            if let Some(c) = &chip {
                right += &format!(", on {c}");
            }
        } else if let Some(p) = self.current().and_then(|t| t.plan.as_ref()).filter(|_| self.kept.pace > 0.) {
            right = format!("One hour of this tape takes about {} on this computer", words::span(3600. * p.work() / self.kept.pace as f64));
        }
        let g = ui.painter().layout_no_wrap(right, font(11.5), look.weak);
        let w = g.size().x;
        ui.painter().galley(pos2(r.max.x - 10. - w, y - g.size().y / 2.), g, look.weak);
        let mut text = ("Ready".to_string(), look.weak);
        let count = |f: fn(&State) -> bool| self.kept.tapes.iter().filter(|t| f(&t.state)).count();
        let (done, bad) = (count(|s| matches!(s, State::Done(_))), count(|s| matches!(s, State::Trouble(_))));
        if done > 0 && done + bad == self.kept.tapes.len() {
            text.0 = format!("{} finished", words::many(done, "film"));
            if bad > 0 {
                text.0 += &format!(", {} could not be done", words::many(bad, "tape"));
            }
        }
        if let Some(t) = working {
            let left = self.kept.tapes.iter().filter(|t| t.state == State::Waiting).filter_map(|t| self.guess(t)).sum::<f64>() + t.progress.left as f64;
            let n = self.kept.tapes.iter().filter(|t| t.state == State::Waiting).count();
            text = (format!("Restoring {}{}, about {} left. You can leave it alone; the computer will stay awake.", t.name(), if n > 0 { format!(" and {} more", n) } else { String::new() }, words::span(left)), look.text);
        }
        if self.full.is_some() {
            text = ("Waiting for room on the disk".into(), look.bad);
        }
        if let Some(p) = self.clip {
            text = (format!("Making the before-and-after film… {}%", (p * 100.) as u32), look.text);
        }
        if let Some((s, at, bad)) = &self.word {
            let long = if *bad { 30 } else { 12 };
            if at.elapsed() < Duration::from_secs(long) {
                text = (s.clone(), if *bad { look.bad } else { look.text });
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            } else {
                self.word = None;
            }
        }
        let g = clip(ui, &text.0, font(11.5), text.1, r.width() - w - 40.);
        ui.painter().galley(pos2(r.min.x + 10., y - g.size().y / 2.), g, text.1);
    }

    /// Whether there is a question or a problem to be shown across the window.
    pub fn asks(&self) -> bool {
        self.ask_close || self.blocked.is_some() || self.full.is_some() || (self.ask_continue && self.kept.tapes.iter().any(|t| t.state == State::Waiting))
    }

    /// What lies over everything else: files being dragged in, a run that was cut short, or real trouble.
    pub fn over(&mut self, ui: &mut Ui, all: Rect) {
        let look = self.look.clone();
        let top = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("over")));
        if ui.ctx().input(|i| !i.raw.hovered_files.is_empty()) {
            top.rect_filled(all, 0., Color32::from_black_alpha(120));
            let b = Rect::from_center_size(all.center(), vec2(380., 110.));
            top.rect_filled(b, 3., look.field);
            top.rect_stroke(b, 3., Stroke::new(2., look.accent), StrokeKind::Inside);
            top.text(b.center(), Align2::CENTER_CENTER, "Let go to add these tapes", strong(18.), look.text);
        }
        if self.ask_close {
            match banner(ui, all, &look, "Tapes are still being restored. If you close now, everything that is finished is kept, and the rest carries on next time.", &["Keep going", "Close"]) {
                Some(0) => self.ask_close = false,
                Some(_) => {
                    self.leave = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                None => {}
            }
        } else if let Some(e) = self.blocked.clone().or(self.full.clone()) {
            banner(ui, all, &look, &e, &[]);
        } else if self.ask_continue {
            let left: Vec<_> = self.kept.tapes.iter().filter(|t| t.state == State::Waiting).collect();
            if left.is_empty() {
                self.ask_continue = false;
                self.kept.running = false;
                return;
            }
            let text = format!("The last run was cut short with {} still to do. Nothing that was finished is lost.", words::many(left.len(), "tape"));
            match banner(ui, all, &look, &text, &["Carry on", "Not now"]) {
                Some(0) => self.start(),
                Some(_) => {
                    for t in self.kept.tapes.iter_mut().filter(|t| t.state == State::Waiting) {
                        let begun = t.out.as_ref().is_some_and(|o| Job::work_folder(o).exists());
                        t.state = if begun { State::Stopped } else { State::Ready };
                    }
                    self.ask_continue = false;
                    self.kept.running = false;
                    self.save();
                }
                None => {}
            }
        }
    }
}

/// A strip across the window below the top bar, with a question or a problem. Returns the button that was pressed.
fn banner(ui: &mut Ui, all: Rect, look: &crate::theme::Look, text: &str, buttons: &[&str]) -> Option<usize> {
    let r = Rect::from_min_size(pos2(all.min.x, all.min.y + 58.), vec2(all.width(), BANNER));
    let mut hit = None;
    egui::Area::new(egui::Id::unique("banner")).order(egui::Order::Foreground).fixed_pos(r.min).show(ui.ctx(), |ui| {
        ui.painter().rect_filled(r, 0., look.warm());
        hline(ui.painter(), r.x_range(), r.max.y - 1., look.edge);
        ui.scope_builder(UiBuilder::new().max_rect(r.shrink2(vec2(14., 8.))).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.label(egui::RichText::new(text).size(13.).color(look.text));
            ui.add_space(10.);
            for (k, b) in buttons.iter().enumerate() {
                if ui.button(*b).clicked() {
                    hit = Some(k);
                }
            }
        });
        ui.allocate_rect(r, Sense::hover());
    });
    hit
}
