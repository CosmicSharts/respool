//! The Help panel: how it goes, the keys, and what the program is made of.

use crate::app::App;
use crate::kit::Kit;
use crate::theme::{font, hline, shade, strong};
use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use std::path::PathBuf;

const STEPS: [(&str, &str); 4] = [
    ("Add your tapes", "Drop films or whole folders anywhere on this window. Every file from a camcorder, a DVD or a cheap capture stick will do."),
    ("Look, if you like", "Drag the line across the picture to see before and after. Everything is set for each tape by itself, and you can change it."),
    ("Press Restore", "Leave it alone, overnight if need be. If the computer is switched off in between, it carries on where it was."),
    ("Watch your films", "They go next to the tapes, with a chapter for each scene. Your tapes are only read, never changed."),
];

fn keys() -> [(&'static str, &'static str); 10] {
    [
        (if cfg!(target_os = "macos") { "Command O" } else { "Ctrl O" }, "Add tapes"),
        ("Space", "Play and stop"),
        ("Left, Right", "One picture back or on"),
        ("Shift Left, Right", "One second back or on"),
        ("Home, End", "Beginning and end"),
        ("Up, Down", "The tape above or below"),
        ("O, held down", "The whole picture as it was"),
        ("Z", "Closer, and back"),
        ("Delete", "Take a tape off the list"),
        ("F1", "This page"),
    ]
}

/// The text with every licence, which lies beside the program.
fn licences() -> Option<PathBuf> {
    let d = std::env::current_exe().ok()?.parent()?.to_path_buf();
    ["Licences.txt", "../Resources/Licences.txt"].map(|p| d.join(p)).into_iter().find(|p| p.is_file())
}

impl App {
    pub fn help_page(&mut self, ui: &mut Ui, all: Rect) {
        let look = self.look.clone();
        let icons = std::mem::take(&mut self.icons);
        let kit = Kit { look: &look, icons: &icons };
        let r = Rect::from_center_size(all.center(), vec2(760., 452.));
        let mut close = false;
        egui::Area::new(egui::Id::unique("help")).order(egui::Order::Foreground).fixed_pos(all.min).show(ui.ctx(), |ui| {
            let behind = ui.allocate_rect(all, Sense::click());
            close = behind.clicked() && behind.interact_pointer_pos().is_some_and(|p| !r.contains(p));
            let p = ui.painter().clone();
            p.rect_filled(all, 0., Color32::from_black_alpha(110));
            p.rect_filled(r, 0., look.panel);
            let top = Rect::from_min_size(r.min, vec2(r.width(), 40.));
            shade(&p, top, look.bar);
            hline(&p, top.x_range(), top.max.y - 1., look.edge);
            p.text(pos2(top.min.x + 16., top.center().y), Align2::LEFT_CENTER, "Respool", strong(15.), look.text);
            p.text(pos2(top.max.x - 16., top.center().y), Align2::RIGHT_CENTER, concat!("Version ", env!("CARGO_PKG_VERSION")), font(12.), look.weak);
            let words = |at: Pos2, wide: f32, text: &str, strong_: bool, weak: bool| -> f32 {
                let g = p.layout(text.into(), if strong_ { strong(13.) } else { font(12.5) }, if weak { look.weak } else { look.text }, wide);
                let h = g.size().y;
                p.galley(at, g, look.text);
                h
            };
            let mut y = top.max.y + 18.;
            for (k, (what, how)) in STEPS.iter().enumerate() {
                let b = Rect::from_min_size(pos2(r.min.x + 18., y), vec2(24., 24.));
                p.rect_filled(b, 2., look.accent);
                p.text(b.center(), Align2::CENTER_CENTER, k + 1, strong(13.), Color32::WHITE);
                y += words(pos2(b.max.x + 12., y - 1.), 316., what, true, false) + 2.;
                y += words(pos2(b.max.x + 12., y), 316., how, false, true) + 14.;
            }
            let x = r.min.x + 410.;
            hline(&p, egui::Rangef::new(x, r.max.x - 18.), top.max.y + 34., look.edge);
            p.text(pos2(x, top.max.y + 24.), Align2::LEFT_CENTER, "Keys", strong(13.), look.text);
            let mut y = top.max.y + 46.;
            for (key, does) in keys() {
                let g = p.layout_no_wrap(key.into(), font(12.), look.text);
                let b = Rect::from_min_size(pos2(x, y), g.size() + vec2(12., 5.));
                p.rect(b, 2., look.field, Stroke::new(1., look.edge), StrokeKind::Inside);
                p.galley(b.min + vec2(6., 2.5), g, look.text);
                p.text(pos2(x + 136., b.center().y), Align2::LEFT_CENTER, does, font(12.5), look.text);
                y += 27.;
            }
            let foot = Rect::from_min_max(pos2(r.min.x, r.max.y - 66.), r.max);
            shade(&p, foot, (look.strip, look.strip));
            hline(&p, foot.x_range(), foot.min.y, look.edge);
            p.text(pos2(foot.min.x + 16., foot.min.y + 22.), Align2::LEFT_CENTER, "Everything happens on this computer. Nothing is sent anywhere, and no face is ever invented.", font(12.5), look.text);
            p.text(pos2(foot.min.x + 16., foot.min.y + 43.), Align2::LEFT_CENTER, "Films are read and written by FFmpeg, free software under the LGPL 2.1.", font(12.), look.weak);
            p.rect_stroke(r, 0., Stroke::new(1., look.edge), StrokeKind::Inside);
            ui.scope_builder(UiBuilder::new().max_rect(foot.shrink2(vec2(14., 0.))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                close |= kit.button(ui, "Close", true).clicked();
                if let Some(f) = licences()
                    && kit.button(ui, "Licences", true).clicked()
                {
                    crate::system::open(&f);
                }
            });
        });
        self.icons = icons;
        if close {
            self.help = false;
        }
    }
}
