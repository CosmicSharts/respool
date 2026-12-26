//! The program's own icons, drawn on a grid of 20 by 20.
//!
//! Each icon is a list of outlines divided by `|`. An outline starts with its paints: `f` and a colour fills it,
//! `s` and a colour draws its line, with an optional width after it.

use egui::{Color32, ColorImage, Painter, Rect, TextureHandle, pos2};
use kurbo::{BezPath, PathEl};
use std::collections::HashMap;
use std::sync::Mutex;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

const TAPE: &str = "M1.5 4.5h17v11h-17z";

#[rustfmt::skip]
const ICONS: &[(&str, &str)] = &[
    ("tape", "fk sk {TAPE} | f#C9D3DE s#59636E0.8 M3.5 6.2h13v5.6h-13z | fw sk0.8 M7 7.2a1.8 1.8 0 1 1 0 3.6a1.8 1.8 0 1 1 0-3.6zM13 7.2a1.8 1.8 0 1 1 0 3.6a1.8 1.8 0 1 1 0-3.6z | fw M5 13.2h10v1.1H5z"),
    ("add", "fk sk M1.5 3.5h13.5v9H1.5z | f#C9D3DE s#59636E0.8 M3.3 5h10v4.4h-10z | fw sk0.7 M6 5.8a1.4 1.4 0 1 1 0 2.8a1.4 1.4 0 1 1 0-2.8zM10.600 5.800a1.400 1.400 0 1 1 0 2.800a1.400 1.400 0 1 1 0-2.800z | fe sw0.7 M13 9.300h2.800v2.900h2.900V15h-2.900v2.900H13V15h-2.900v-2.800H13z"),
    ("folder", "fy sk M2.500 4.500h5l1.500 2h8.500v9.500h-15z | f#FBE08A sk0.6 M2.500 8h15v8h-15z"),
    ("play", "fe s#1E5F2D0.8 M5 3l11.500 7L5 17z"),
    ("run", "fw s#1E5F2D0.8 M5 3l11.500 7L5 17z"),
    ("pause", "fk M5 3.500h3.600v13H5zM11.400 3.500H15v13h-3.600z"),
    ("start", "fk M4.500 3.500h2v13h-2zM16 3.500v13L7 10z"),
    ("back", "fk M13.500 4v12L4.500 10zM14.300 4h2v12h-2z"),
    ("next", "fk M6.500 4v12l9-6zM3.700 4h2v12h-2z"),
    ("stop", "fr s#7E2019 M4.500 4.500h11v11h-11z"),
    ("stopw", "fw M4.500 4.500h11v11h-11z"),
    ("zoom", "f#DCEBFA sk1.400 M8.200 2.800a5.400 5.400 0 1 1 0 10.800a5.400 5.400 0 1 1 0-10.800z | sk2.600 M12.300 12.300l4.600 4.600 | sb1.600 M8.200 5.800v4.800M5.800 8.200h4.800"),
    ("tick", "se2.800 M3.500 10.500l4.200 4.700L16.500 4.500"),
    ("cross", "sr2.400 M5 5l10 10M15 5L5 15"),
    ("shut", "sg1.700 M6 6l8 8M14 6l-8 8"),
    ("clock", "fw sk1.300 M10 2.500a7.500 7.500 0 1 1 0 15a7.500 7.500 0 1 1 0-15z | sb1.600 M10 5.500V10l3.400 2"),
    ("warn", "fy sk M10 2.500l8.300 14.500H1.700z | sk1.900 M10 7.500v4.500 | fk M10 13.400a1.100 1.100 0 1 1 0 2.200a1.100 1.100 0 1 1 0-2.200z"),
    ("eye", "fw sk1.200 M1.800 10C4.200 6.200 7 4.500 10 4.500s5.800 1.700 8.200 5.500c-2.400 3.800-5.200 5.500-8.200 5.500S4.200 13.800 1.800 10z | fb M10 7a3 3 0 1 1 0 6a3 3 0 1 1 0-6z | fk M10 8.700a1.300 1.300 0 1 1 0 2.600a1.300 1.300 0 1 1 0-2.600z"),
    ("photo", "fk sk0.8 M2 6h3.800l1.600-2.600h5.200L14.200 6H18v10.500H2z | fw M10 7.400a3.700 3.700 0 1 1 0 7.400a3.700 3.700 0 1 1 0-7.400z | fb M10 9a2.100 2.100 0 1 1 0 4.200a2.100 2.100 0 1 1 0-4.200z"),
    ("both", "f#9AA6B1 M2 4.500h8v11H2z | f#6E7F8D M2 6.300h8v1H2zM2 8.900h8v1H2zM2 11.500h8v1H2z | f#A9D2F5 M10 4.500h8v11h-8z | sk1.100 M2 4.500h16v11H2z | sk1.800 M10 2.500v15"),
    ("film", "fk M2 3h16v14H2z | f#CFE6FA M5.500 4.500h9v5h-9zM5.500 10.500h9v5h-9z | fw M3 4.200h1.400v1.500H3zM3 7.200h1.400v1.500H3zM3 10.300h1.400v1.500H3zM3 13.400h1.400v1.500H3zM15.600 4.200H17v1.500h-1.400zM15.600 7.200H17v1.500h-1.400zM15.600 10.300H17v1.500h-1.400zM15.600 13.400H17v1.500h-1.400z"),
    ("person", "f#DCE9F7 sk1.200 M10 2.800a3.500 3.500 0 1 1 0 7a3.500 3.500 0 1 1 0-7zM3.500 17.200c0-4 2.700-6 6.500-6s6.500 2 6.500 6z"),
    ("help", "f#4C86C6 M10 1.8a8.200 8.200 0 1 0 0 16.400a8.200 8.200 0 1 0 0-16.400z | sw1.9 M7.500 7.600a2.500 2.500 0 1 1 3.700 2.200c-.8.5-1.200 1-1.200 1.900 | fw M10 13.300a1.150 1.150 0 1 0 0 2.300a1.150 1.150 0 1 0 0-2.300z"),
    ("night", "fv s#4C35780.8 M12.600 2.800a7.600 7.600 0 1 0 4.800 10.600A6.300 6.300 0 0 1 12.600 2.800z"),
];

fn colour(c: char, rest: &mut &str, dark: bool) -> [u8; 3] {
    let v: u32 = match c {
        '#' => {
            let v = u32::from_str_radix(&rest[..6], 16).unwrap_or(0);
            *rest = &rest[6..];
            v
        }
        'k' => {
            if dark {
                0xD6DCE2
            } else {
                0x3B434C
            }
        }
        'w' => 0xFFFFFF,
        'g' => 0x8A949F,
        'b' => 0x2F74BD,
        'e' => 0x3E9A52,
        'r' => 0xC8402F,
        'y' => 0xF2C24B,
        'v' => 0x8F6FC4,
        _ => 0,
    };
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

fn draw(what: &str, side: u32, dark: bool) -> Pixmap {
    let mut pic = Pixmap::new(side, side).unwrap();
    let k = side as f32 / 20.;
    for part in what.replace("{TAPE}", TAPE).split('|') {
        let part = part.trim();
        let (mut fill, mut line): (Option<[u8; 3]>, Option<([u8; 3], f32)>) = (None, None);
        let mut path = None;
        for word in part.split_inclusive(' ') {
            let w = word.trim();
            let mut c = w.chars();
            match c.next() {
                Some(a @ ('f' | 's')) => {
                    let p = c.next().unwrap_or('k');
                    let mut rest = c.as_str();
                    let col = colour(p, &mut rest, dark);
                    if a == 'f' { fill = Some(col) } else { line = Some((col, rest.parse().unwrap_or(1.))) }
                }
                Some(_) => {
                    let at = word.as_ptr() as usize - part.as_ptr() as usize;
                    path = Some(&part[at..]);
                    break;
                }
                None => {}
            }
        }
        let Some(b) = path.and_then(|p| BezPath::from_svg(p).ok()) else {
            continue;
        };
        let mut o = PathBuilder::new();
        for e in b.elements() {
            match e {
                PathEl::MoveTo(p) => o.move_to(p.x as f32, p.y as f32),
                PathEl::LineTo(p) => o.line_to(p.x as f32, p.y as f32),
                PathEl::QuadTo(a, p) => o.quad_to(a.x as f32, a.y as f32, p.x as f32, p.y as f32),
                PathEl::CurveTo(a, b, p) => o.cubic_to(a.x as f32, a.y as f32, b.x as f32, b.y as f32, p.x as f32, p.y as f32),
                PathEl::ClosePath => o.close(),
            }
        }
        let Some(o) = o.finish() else { continue };
        let t = Transform::from_scale(k, k);
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        if let Some(c) = fill {
            paint.set_color_rgba8(c[0], c[1], c[2], 255);
            pic.fill_path(&o, &paint, FillRule::Winding, t, None);
        }
        if let Some((c, w)) = line {
            paint.set_color_rgba8(c[0], c[1], c[2], 255);
            pic.stroke_path(&o, &paint, &Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }, t, None);
        }
    }
    pic
}

#[derive(Default)]
pub struct Icons {
    made: Mutex<HashMap<(String, u32, bool), TextureHandle>>,
}

impl Icons {
    pub fn paint(&self, p: &Painter, name: &str, r: Rect, strength: f32, dark: bool) {
        let side = (r.width() * p.ctx().pixels_per_point()).round().max(1.) as u32;
        let mut m = self.made.lock().unwrap();
        let t = m.entry((name.into(), side, dark)).or_insert_with(|| {
            let what = ICONS.iter().find(|i| i.0 == name).map(|i| i.1).unwrap_or("fr M2 2h16v16H2z");
            let pic = draw(what, side, dark);
            let img = ColorImage::from_rgba_premultiplied([side as usize, side as usize], pic.data());
            p.ctx().load_texture(format!("icon {name}"), img, egui::TextureOptions::LINEAR)
        });
        p.image(t.id(), r, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE.gamma_multiply(strength));
    }
}

/// The picture of the program itself: a tape on the left that turns into a clear film on the right.
pub fn app_icon(side: u32) -> Vec<u8> {
    let what = "f#24425E M4.2 1.2h11.6a3 3 0 0 1 3 3v11.600a3 3 0 0 1-3 3H4.200a3 3 0 0 1-3-3V4.200a3 3 0 0 1 3-3z | f#8FA0AE M3 5h7v10H3z | f#6E7F8D M3 6.200h7v.9H3zM3 8.400h7v.9H3zM3 10.600h7v.9H3zM3 12.800h7v.9H3z | f#CFE6FA M10 5h7v10h-7z | fy M14.300 6.300a1.300 1.300 0 1 1 0 2.600a1.300 1.300 0 1 1 0-2.600z | fe M10 15v-3.400l2-2.300 2.400 2.700 1.200-1.400L17 12.400V15z | fw M9.600 3.200h.8v13.600h-.8z";
    draw(what, side, false).data().to_vec()
}
