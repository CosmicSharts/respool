//! Buttons, switches, the slider and other small parts in the old style.

use crate::icons::Icons;
use crate::theme::{Look, font, shade, strong};
use egui::{Align2, Color32, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};

/// What every small part needs to draw itself.
pub struct Kit<'a> {
    pub look: &'a Look,
    pub icons: &'a Icons,
}

fn named(r: &Response, kind: Role, enabled: bool, label: &str) {
    r.widget_info(|| WidgetInfo::labeled(kind, enabled, label));
}

impl Kit<'_> {
    fn icon(&self, ui: &Ui, name: &str, c: Pos2, side: f32, strength: f32) {
        self.icons.paint(ui.painter(), name, Rect::from_center_size(c, vec2(side, side)), strength, self.look.dark);
    }

    fn face(&self, ui: &Ui, r: Rect, resp: &Response, on: bool, enabled: bool, raised: bool) {
        let (l, p) = (self.look, ui.painter());
        let down = enabled && resp.is_pointer_button_down_on();
        let (fill, edge) = if on || down {
            (l.on, l.on_edge)
        } else if enabled && (resp.hovered() || resp.has_focus()) {
            (l.hot, l.hot_edge)
        } else if raised {
            (l.bar, l.edge)
        } else {
            return;
        };
        shade(p, r.shrink(1.), fill);
        p.rect_stroke(r, 2., Stroke::new(1., edge.gamma_multiply(if enabled { 1. } else { 0.5 })), StrokeKind::Inside);
        if raised && !on && !down {
            p.rect_filled(Rect::from_min_size(r.min + vec2(2., 1.), vec2(r.width() - 4., 1.)), 0., l.shine);
        }
    }

    /// A big button for the top bar: icon above, words below.
    pub fn big(&self, ui: &mut Ui, icon: &str, label: &str, enabled: bool, tip: &str) -> Response {
        let g = ui.painter().layout_no_wrap(label.into(), font(12.), if enabled { self.look.text } else { self.look.weak });
        let size = vec2((g.size().x + 18.).max(58.), 48.);
        let (r, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
        self.face(ui, r, &resp, false, enabled, false);
        self.icon(ui, icon, pos2(r.center().x, r.min.y + 16.), 24., if enabled { 1. } else { 0.35 });
        ui.painter().galley(pos2(r.center().x - g.size().x / 2., r.max.y - 5. - g.size().y), g, self.look.text);
        named(&resp, Role::Button, enabled, label);
        resp.on_hover_text(tip)
    }

    /// The one button that matters.
    pub fn main(&self, ui: &mut Ui, r: Rect, icon: &str, label: &str, stop: bool, enabled: bool) -> Response {
        let resp = ui.allocate_rect(r, if enabled { Sense::click() } else { Sense::hover() });
        let c = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        let (mut fill, edge) = if stop { ((c(0xD9695C), c(0xB3392B)), c(0x82281D)) } else { ((c(0x5AAA68), c(0x34803F)), c(0x24602E)) };
        if !enabled {
            let l = self.look;
            shade(ui.painter(), r.shrink(1.), l.bar);
            ui.painter().rect_stroke(r, 2., Stroke::new(1., l.edge.gamma_multiply(0.6)), StrokeKind::Inside);
        } else {
            if resp.is_pointer_button_down_on() {
                fill = (fill.1, fill.0);
            } else if resp.hovered() || resp.has_focus() {
                fill = (fill.0.lerp_to_gamma(Color32::WHITE, 0.12), fill.1.lerp_to_gamma(Color32::WHITE, 0.10));
            }
            shade(ui.painter(), r.shrink(1.), fill);
            ui.painter().rect_stroke(r, 2., Stroke::new(1., edge), StrokeKind::Inside);
            ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(2., 1.), vec2(r.width() - 4., 1.)), 0., Color32::from_white_alpha(90));
        }
        let ink = if enabled { Color32::WHITE } else { self.look.weak };
        let g = ui.painter().layout_no_wrap(label.into(), strong(14.5), ink);
        let w = 26. + g.size().x;
        let x = r.center().x - w / 2.;
        self.icon(ui, icon, pos2(x + 9., r.center().y), 18., if enabled { 1. } else { 0.3 });
        ui.painter().galley(pos2(x + 26., r.center().y - g.size().y / 2.), g, ink);
        named(&resp, Role::Button, enabled, label);
        resp
    }

    /// A small square button with only an icon.
    pub fn small(&self, ui: &mut Ui, icon: &str, on: bool, enabled: bool, tip: &str) -> Response {
        let (r, resp) = ui.allocate_exact_size(vec2(28., 24.), if enabled { Sense::click() } else { Sense::hover() });
        self.face(ui, r, &resp, on, enabled, false);
        self.icon(ui, icon, r.center(), 18., if enabled { 1. } else { 0.32 });
        named(&resp, Role::Button, enabled, tip);
        resp.on_hover_text(tip)
    }

    /// A plain button with words.
    pub fn button(&self, ui: &mut Ui, label: &str, enabled: bool) -> Response {
        let g = ui.painter().layout_no_wrap(label.into(), font(12.5), if enabled { self.look.text } else { self.look.weak });
        let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 20., 24.), if enabled { Sense::click() } else { Sense::hover() });
        self.face(ui, r, &resp, false, enabled, true);
        ui.painter().galley(r.center() - g.size() / 2., g, self.look.text);
        named(&resp, Role::Button, enabled, label);
        resp
    }

    /// Buttons of which exactly one is pressed.
    pub fn one_of<T: PartialEq + Copy>(&self, ui: &mut Ui, value: &mut T, all: &[(T, &str)]) -> bool {
        let mut changed = false;
        ui.spacing_mut().item_spacing.x = 0.;
        for (v, label) in all {
            let on = *value == *v;
            let g = ui.painter().layout_no_wrap((*label).into(), font(12.), self.look.text);
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 14., 22.), Sense::click());
            self.face(ui, r.expand2(vec2(0.5, 0.)), &resp, on, true, true);
            ui.painter().galley(r.center() - g.size() / 2., g, self.look.text);
            resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, *label));
            if resp.clicked() && !on {
                *value = *v;
                changed = true;
            }
        }
        changed
    }

    /// A switch with its name, and below it in small what was found.
    pub fn switch(&self, ui: &mut Ui, r: Rect, on: &mut bool, label: &str, found: &str, tip: &str, two_lines: bool, usable: bool) -> bool {
        let id = ui.scope_id().with(label);
        let resp = ui.interact(r, id, if usable { Sense::click() } else { Sense::hover() });
        let l = self.look;
        if usable && (resp.hovered() || resp.has_focus()) {
            ui.painter().rect_filled(r, 2., l.hot.1);
        }
        let mut changed = false;
        if resp.clicked() {
            *on = !*on;
            changed = true;
        }
        let shown = *on && usable;
        let top = if two_lines { r.min.y + 10. } else { r.center().y };
        let b = Rect::from_center_size(pos2(r.min.x + 13., top), vec2(14., 14.));
        let p = ui.painter();
        p.rect_filled(b, 1., if usable { l.field } else { l.panel });
        p.rect_stroke(b, 1., Stroke::new(1., if usable { l.hot_edge.lerp_to_gamma(l.text, 0.25) } else { l.edge.gamma_multiply(0.5) }), StrokeKind::Inside);
        if shown {
            let c = b.center();
            p.add(Shape::line(vec![c + vec2(-3.8, 0.2), c + vec2(-1.2, 3.2), c + vec2(4.2, -3.8)], Stroke::new(2., l.accent)));
        }
        let ink = if usable { l.text } else { l.weak };
        let x = r.min.x + 27.;
        p.text(pos2(x, top), Align2::LEFT_CENTER, label, font(12.5), ink);
        let small = font(10.8);
        if two_lines {
            let g = clip(ui, found, small, l.weak, r.max.x - x - 4.);
            ui.painter().galley(pos2(x, r.min.y + 18.), g, l.weak);
        } else if !found.is_empty() {
            let w = ui.painter().layout_no_wrap(label.into(), font(12.5), ink).size().x;
            let g = clip(ui, found, small, l.weak, r.max.x - x - w - 14.);
            ui.painter().galley(pos2(r.max.x - 5. - g.size().x, r.center().y - g.size().y / 2.), g, l.weak);
        }
        resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, usable, shown, label));
        if !tip.is_empty() {
            resp.on_hover_text(tip);
        }
        changed
    }

    /// A long slider with words under it. Double-click brings it back to its usual place.
    pub fn slider(&self, ui: &mut Ui, r: Rect, value: &mut f32, most: f32, marks: &[(f32, &str)], usual: f32) -> bool {
        let id = ui.scope_id().with("strength");
        let resp = ui.interact(r, id, Sense::click_and_drag());
        let l = self.look;
        let track = Rect::from_min_max(pos2(r.min.x + 9., r.min.y + 11.), pos2(r.max.x - 9., r.min.y + 15.));
        let before = *value;
        if resp.double_clicked() {
            *value = usual;
        } else if (resp.dragged() || resp.is_pointer_button_down_on())
            && let Some(p) = resp.interact_pointer_pos()
        {
            let mut v = ((p.x - track.min.x) / track.width()).clamp(0., 1.) * most;
            // It likes to rest on the marks
            for (m, _) in marks {
                if ((v - m) / most * track.width()).abs() < 4. {
                    v = *m;
                }
            }
            *value = v;
        }
        if resp.has_focus() {
            let step = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32);
            *value = (*value + step * 0.05).clamp(0., most);
        }
        let p = ui.painter();
        p.rect_filled(track, 1., l.field);
        p.rect_stroke(track.expand(1.), 1., Stroke::new(1., l.edge), StrokeKind::Inside);
        let x = track.min.x + track.width() * *value / most;
        p.rect_filled(Rect::from_min_max(track.min, pos2(x, track.max.y)), 0., l.accent.gamma_multiply(0.75));
        for (m, label) in marks {
            let mx = track.min.x + track.width() * m / most;
            p.rect_filled(Rect::from_min_size(pos2(mx - 0.5, track.max.y + 5.), vec2(1., 4.)), 0., l.weak);
            let a = if *m <= 0. {
                Align2::LEFT_TOP
            } else if *m >= most {
                Align2::RIGHT_TOP
            } else {
                Align2::CENTER_TOP
            };
            let ax = if *m <= 0. {
                r.min.x + 5.
            } else if *m >= most {
                r.max.x - 5.
            } else {
                mx
            };
            p.text(pos2(ax, track.max.y + 10.), a, label, font(11.), if (*value - m).abs() < 0.001 { l.text } else { l.weak });
        }
        let k = Rect::from_center_size(pos2(x, track.center().y), vec2(11., 20.));
        shade(p, k.shrink(1.), if resp.hovered() || resp.dragged() { l.hot } else { l.bar });
        p.rect_stroke(k, 2., Stroke::new(1., if resp.has_focus() { l.accent } else { l.edge.lerp_to_gamma(l.text, 0.3) }), StrokeKind::Inside);
        for d in [-2., 0., 2.] {
            p.rect_filled(Rect::from_min_size(pos2(x + d - 0.5, k.center().y - 4.), vec2(1., 8.)), 0., l.weak.gamma_multiply(0.6));
        }
        resp.widget_info(|| WidgetInfo::slider(true, *value as f64, "How much"));
        *value != before
    }

    /// How far something is.
    pub fn progress(&self, ui: &Ui, r: Rect, part: f32) {
        let (l, p) = (self.look, ui.painter());
        p.rect_filled(r, 1., l.field);
        let f = Rect::from_min_max(r.min, pos2(r.min.x + r.width() * part.clamp(0., 1.), r.max.y)).shrink(1.);
        if f.width() > 0.5 {
            let c = l.accent;
            shade(p, f, (c.lerp_to_gamma(Color32::WHITE, 0.35), c));
        }
        p.rect_stroke(r, 1., Stroke::new(1., l.edge), StrokeKind::Inside);
    }

    /// A heading with a fine line after it.
    pub fn heading(&self, ui: &Ui, r: Rect, label: &str) {
        let g = ui.painter().layout_no_wrap(label.into(), strong(12.5), self.look.text);
        let w = g.size().x;
        ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.), g, self.look.text);
        crate::theme::hline(ui.painter(), egui::Rangef::new(r.min.x + w + 8., r.max.x), r.center().y, self.look.edge.gamma_multiply(0.6));
    }
}

/// One line of text cut short with dots if it does not fit.
pub fn clip(ui: &Ui, text: &str, f: egui::FontId, c: Color32, w: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), f, c);
    job.wrap = egui::text::TextWrapping { max_width: w.max(8.), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    ui.painter().layout_job(job)
}

/// Text in several lines within a width.
pub fn block(ui: &Ui, text: &str, f: egui::FontId, c: Color32, w: f32) -> std::sync::Arc<egui::Galley> {
    ui.painter().layout(text.into(), f, c, w)
}

pub fn size_of(v: Vec2) -> Vec2 {
    vec2(v.x.round(), v.y.round())
}
