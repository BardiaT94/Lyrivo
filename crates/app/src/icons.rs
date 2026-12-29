//! Lyrivo's own icons: lines 1.8 wide with round ends on a grid of 24. Each is drawn once
//! for every size it is shown at, in white, and tinted when painted.

use std::collections::HashMap;

use egui::{Color32, ColorImage, Id, Painter, Rect, TextureHandle, TextureOptions, pos2};
use vello_cpu::kurbo::{Affine, BezPath, Cap, Join, Stroke};
use vello_cpu::{Pixmap, RenderContext, Resources};

/// Lines, then filled parts, as SVG paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Icon(&'static str, &'static str);

pub const HOME: Icon = Icon("M4 11l8-7 8 7v8a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 19z M9.5 20v-6h5v6", "");
pub const SEARCH: Icon = Icon("M4.5 11a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0 -13 0z M16 16l4.5 4.5", "");
pub const CONCERTS: Icon = Icon(
    "M6.5 5.5h11a2.5 2.5 0 0 1 2.5 2.5v9.5a2.5 2.5 0 0 1 -2.5 2.5h-11a2.5 2.5 0 0 1 -2.5 -2.5v-9.5a2.5 2.5 0 0 1 2.5 -2.5z M4 10h16M8.5 3.5v4M15.5 3.5v4",
    "",
);
pub const SETTINGS: Icon = Icon(
    "M4 7h9M17 7h3M4 17h3M11 17h9 M13 7a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z M7 17a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z",
    "",
);
pub const TICK: Icon = Icon("M5 12.5l4.5 4.5L19 7.5", "");
pub const PLAY: Icon = Icon("", "M8 5.2v13.6a1 1 0 0 0 1.5.9l11-6.8a1 1 0 0 0 0-1.8l-11-6.8A1 1 0 0 0 8 5.2z");
pub const PAUSE: Icon = Icon(
    "",
    "M7.8 5h1.4a1.3 1.3 0 0 1 1.3 1.3v11.4a1.3 1.3 0 0 1 -1.3 1.3h-1.4a1.3 1.3 0 0 1 -1.3 -1.3v-11.4a1.3 1.3 0 0 1 1.3 -1.3z M14.8 5h1.4a1.3 1.3 0 0 1 1.3 1.3v11.4a1.3 1.3 0 0 1 -1.3 1.3h-1.4a1.3 1.3 0 0 1 -1.3 -1.3v-11.4a1.3 1.3 0 0 1 1.3 -1.3z",
);
pub const NEXT: Icon = Icon("M18 6v12", "M5 6v12l9-6z");
pub const PREVIOUS: Icon = Icon("M6 6v12", "M19 6v12l-9-6z");

pub const SHUFFLE: Icon = Icon("M3 7h4l9 10h5M3 17h4l2.5-2.8M13.5 9.8L16 7h5M18.5 4.5L21 7l-2.5 2.5M18.5 14.5L21 17l-2.5 2.5", "");
pub const REPEAT: Icon =
    Icon("M4 12V9.5A3.5 3.5 0 0 1 7.5 6H19M16 3l3 3-3 3M20 12v2.5a3.5 3.5 0 0 1-3.5 3.5H5M8 21l-3-3 3-3", "");
pub const VOLUME: Icon = Icon("M4 9.5v5h3.5l4.5 4v-13l-4.5 4zM15.5 9a4 4 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11", "");
pub const MUTED: Icon = Icon("M4 9.5v5h3.5l4.5 4v-13l-4.5 4zM16 9.5l5 5M21 9.5l-5 5", "");

/// Three lines of verse. Heavier than an icon: 3 wide.
const LOGO: &str = "M4 6h9M4 12h16M4 18h5";

type Sheets = HashMap<(Icon, u16), TextureHandle>;

pub fn paint(p: &Painter, icon: Icon, rect: Rect, color: Color32) {
    draw(p, icon, 1.8, rect, color);
}

pub fn logo(p: &Painter, rect: Rect, color: Color32) {
    draw(p, Icon(LOGO, ""), 3.0, rect, color);
}

fn draw(p: &Painter, icon: Icon, width: f64, rect: Rect, color: Color32) {
    let ctx = p.ctx();
    let side = (rect.width() * ctx.pixels_per_point()).round().clamp(1.0, 512.0) as u16;
    let kept = ctx.data_mut(|d| d.get_temp_mut_or_default::<Sheets>(Id::NULL).get(&(icon, side)).cloned());
    let tex = kept.unwrap_or_else(|| {
        let t = ctx.load_texture("icon", raster(icon, width, side), TextureOptions::LINEAR);
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Sheets>(Id::NULL).insert((icon, side), t.clone()));
        t
    });
    // On whole pixels, so that a pixel of the picture is one of the screen's.
    let ppp = ctx.pixels_per_point();
    let min = pos2((rect.left() * ppp).round() / ppp, (rect.top() * ppp).round() / ppp);
    let rect = Rect::from_min_size(min, egui::Vec2::splat(side as f32 / ppp));
    p.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), color);
}

fn raster(icon: Icon, width: f64, side: u16) -> ColorImage {
    let scale = Affine::scale(side as f64 / 24.0);
    let stroke = Stroke::new(width).with_caps(Cap::Round).with_join(Join::Round);
    picture(side, |c| {
        c.set_paint(vello_cpu::peniko::Color::WHITE);
        c.set_transform(scale);
        c.set_stroke(stroke);
        c.stroke_path(&path(icon.0));
        c.fill_path(&path(icon.1));
    })
}

/// A square picture of `side` pixels, drawn by `f`.
pub fn picture(side: u16, f: impl FnOnce(&mut RenderContext)) -> ColorImage {
    let mut c = RenderContext::new(side, side);
    f(&mut c);
    c.flush();
    let mut to = Pixmap::new(side, side);
    c.render(&mut to, &mut Resources::new());
    let pixels = to
        .data_as_u8_slice()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3]))
        .collect();
    ColorImage::new([side as usize; 2], pixels)
}

pub fn path(svg: &str) -> BezPath {
    BezPath::from_svg(svg).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_path() {
        for i in [HOME, SEARCH, CONCERTS, SETTINGS, TICK, SHUFFLE, REPEAT, VOLUME, MUTED, PLAY, PAUSE, NEXT, PREVIOUS, Icon(LOGO, "")] {
            for s in [i.0, i.1].into_iter().filter(|s| !s.is_empty()) {
                assert!(BezPath::from_svg(s).is_ok_and(|p| !p.elements().is_empty()), "{s}");
            }
            let drawn = raster(i, 1.8, 35).pixels.iter().filter(|p| p.a() > 128).count();
            assert!((40..800).contains(&drawn), "{} {drawn}", i.0);
        }
    }
}
