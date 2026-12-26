//! Colours, fonts and small drawing helpers: a light grey window with squared corners.

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Rangef, Rect, Stroke, TextStyle, pos2};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub bar: (Color32, Color32),
    pub edge: Color32,
    pub shine: Color32,
    pub panel: Color32,
    pub strip: Color32,
    pub desk: Color32,
    pub field: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub accent: Color32,
    pub hot: (Color32, Color32),
    pub hot_edge: Color32,
    pub on: (Color32, Color32),
    pub on_edge: Color32,
    pub good: Color32,
    pub bad: Color32,
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

impl Look {
    /// Behind questions and warnings.
    pub fn warm(&self) -> Color32 {
        if self.dark { rgb(0x524624) } else { rgb(0xFFF3CD) }
    }
}

pub fn bold() -> FontFamily {
    FontFamily::Name("strong".into())
}
pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn strong(size: f32) -> FontId {
    FontId::new(size, bold())
}

impl Look {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bar: (rgb(0x43494F), rgb(0x363B40)),
                edge: rgb(0x1F2225),
                shine: rgb(0x555C63),
                panel: rgb(0x33383D),
                strip: rgb(0x2C3034),
                desk: rgb(0x1B1D20),
                field: rgb(0x24282C),
                text: rgb(0xE3E7EB),
                weak: rgb(0x9AA3AC),
                accent: rgb(0x5B9BE0),
                hot: (rgb(0x545C64), rgb(0x495057)),
                hot_edge: rgb(0x6A737C),
                on: (rgb(0x2F4A66), rgb(0x37587A)),
                on_edge: rgb(0x5B9BE0),
                good: rgb(0x72C08A),
                bad: rgb(0xEC8276),
            }
        } else {
            Self {
                dark,
                bar: (rgb(0xF7F8F9), rgb(0xDEE1E5)),
                edge: rgb(0xA7ADB4),
                shine: rgb(0xFFFFFF),
                panel: rgb(0xF1F3F5),
                strip: rgb(0xDDE1E6),
                desk: rgb(0x2B2E32),
                field: rgb(0xFFFFFF),
                text: rgb(0x20262D),
                weak: rgb(0x626B75),
                accent: rgb(0x2C6DB4),
                hot: (rgb(0xFFFFFF), rgb(0xE9EDF2)),
                hot_edge: rgb(0x9DB2C9),
                on: (rgb(0xC6DBF1), rgb(0xDCE9F7)),
                on_edge: rgb(0x5E8FC2),
                good: rgb(0x2C7A3A),
                bad: rgb(0xB3362A),
            }
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let theme = if self.dark { egui::Theme::Dark } else { egui::Theme::Light };
        ctx.set_theme(theme);
        let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        let r = CornerRadius::same(2);
        v.override_text_color = Some(self.text);
        v.window_corner_radius = CornerRadius::same(3);
        v.menu_corner_radius = CornerRadius::ZERO;
        v.panel_fill = self.panel;
        v.window_fill = self.panel;
        v.window_stroke = Stroke::new(1., self.edge);
        v.extreme_bg_color = self.field;
        v.hyperlink_color = self.accent;
        v.selection.bg_fill = self.on.1;
        v.selection.stroke = Stroke::new(1., self.on_edge);
        v.window_shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(70) };
        v.popup_shadow = egui::Shadow { offset: [2, 3], blur: 6, spread: 0, color: Color32::from_black_alpha(60) };
        let line = if self.dark { rgb(0x59626B) } else { rgb(0xADB4BC) };
        let fill = if self.dark { rgb(0x4A5158) } else { rgb(0xF4F6F8) };
        let w = &mut v.widgets;
        for (x, f, s) in [
            (&mut w.noninteractive, self.panel, Stroke::new(1., if self.dark { rgb(0x4A5057) } else { rgb(0xC9CED4) })),
            (&mut w.inactive, fill, Stroke::new(1., line)),
            (&mut w.hovered, self.hot.1, Stroke::new(1., self.hot_edge)),
            (&mut w.active, self.on.1, Stroke::new(1., self.on_edge)),
            (&mut w.open, self.on.1, Stroke::new(1., self.on_edge)),
        ] {
            x.corner_radius = r;
            x.bg_fill = f;
            x.weak_bg_fill = f;
            x.bg_stroke = s;
            x.fg_stroke = Stroke::new(1.2, self.text);
            x.expansion = 0.;
        }
        ctx.set_visuals_of(theme, v);
        ctx.style_mut_of(theme, |s| {
            s.text_styles = [(TextStyle::Body, font(12.5)), (TextStyle::Button, font(12.5)), (TextStyle::Small, font(11.)), (TextStyle::Heading, strong(15.)), (TextStyle::Monospace, FontId::new(12., FontFamily::Monospace))].into();
            s.spacing.item_spacing = egui::vec2(6., 5.);
            s.spacing.button_padding = egui::vec2(9., 4.);
            s.spacing.interact_size = egui::vec2(28., 22.);
            s.spacing.menu_margin = egui::Margin::same(4);
            s.spacing.scroll = egui::style::ScrollStyle::solid();
            s.interaction.selectable_labels = false;
        });
    }
}

/// The system's own letters, so that the program looks at home everywhere.
pub fn fonts(ctx: &egui::Context) {
    let mut d = FontDefinitions::default();
    let mut add = |name: &str, files: &[(&str, u32)], fams: &[FontFamily]| -> bool {
        for (f, i) in files {
            let Ok(b) = std::fs::read(f) else { continue };
            let mut data = FontData::from_owned(b);
            data.index = *i;
            d.font_data.insert(name.into(), Arc::new(data));
            for fam in fams {
                d.families.entry(fam.clone()).or_default().insert(0, name.into());
            }
            return true;
        }
        false
    };
    let (sans, heavy): (Vec<(&str, u32)>, Vec<(&str, u32)>) = if cfg!(target_os = "macos") {
        let (l, h) = ("/System/Library/Fonts/LucidaGrande.ttc", "/System/Library/Fonts/Helvetica.ttc");
        (vec![(l, 0), (h, 0)], vec![(l, 1), (h, 1)])
    } else if cfg!(windows) {
        (vec![("C:\\Windows\\Fonts\\segoeui.ttf", 0), ("C:\\Windows\\Fonts\\tahoma.ttf", 0), ("C:\\Windows\\Fonts\\arial.ttf", 0)], vec![("C:\\Windows\\Fonts\\segoeuib.ttf", 0), ("C:\\Windows\\Fonts\\tahomabd.ttf", 0), ("C:\\Windows\\Fonts\\arialbd.ttf", 0)])
    } else {
        let d = [
            ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"),
            ("/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf", "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf"),
            ("/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf"),
            ("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf"),
            ("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf"),
            ("/usr/share/fonts/google-noto/NotoSans-Regular.ttf", "/usr/share/fonts/google-noto/NotoSans-Bold.ttf"),
            ("/usr/share/fonts/noto/NotoSans-Regular.ttf", "/usr/share/fonts/noto/NotoSans-Bold.ttf"),
        ];
        (d.map(|d| (d.0, 0)).to_vec(), d.map(|d| (d.1, 0)).to_vec())
    };
    let have = add("sans", &sans, &[FontFamily::Proportional]);
    if !add("strong", &heavy, &[bold()]) && have {
        add("strong", &sans, &[bold()]);
    }
    let base = d.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let v = d.families.entry(bold()).or_default();
    for b in &base {
        if !v.contains(b) {
            v.push(b.clone());
        }
    }
    ctx.set_fonts(d);
}

/// Fill from one shade at the top to another at the bottom.
pub fn shade(p: &Painter, r: Rect, c: (Color32, Color32)) {
    let mut m = egui::Mesh::default();
    for (pos, c) in [(r.left_top(), c.0), (r.right_top(), c.0), (r.right_bottom(), c.1), (r.left_bottom(), c.1)] {
        m.colored_vertex(pos, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(m);
}

/// A crisp line of one point.
pub fn hline(p: &Painter, x: Rangef, y: f32, c: Color32) {
    p.rect_filled(Rect::from_min_max(pos2(x.min, y), pos2(x.max, y + 1.)), 0., c);
}
pub fn vline(p: &Painter, x: f32, y: Rangef, c: Color32) {
    p.rect_filled(Rect::from_min_max(pos2(x, y.min), pos2(x + 1., y.max)), 0., c);
}
