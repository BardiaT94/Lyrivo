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
/// Something comes down to here: a newer Lyrivo.
pub const UPDATE: Icon = Icon("M12 6.500v8M8.500 11.200l3.500 3.500 3.500-3.500M8.500 17.500h7M3.500 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0z", "");
/// The first, the second and the third.
pub const CHARTS: Icon = Icon("M6 19.500v-7M12 19.500v-15M18 19.500v-10", "");
/// A film, on YouTube.
pub const VIDEO: Icon = Icon("M6 5.500h12a2.500 2.500 0 0 1 2.500 2.500v8a2.500 2.500 0 0 1-2.500 2.500h-12a2.500 2.500 0 0 1-2.500-2.500v-8a2.500 2.500 0 0 1 2.500-2.500z", "M10.200 9.200v5.600a.5.5 0 0 0 .8.4l4.300-2.800a.5.5 0 0 0 0-.8l-4.300-2.800a.5.5 0 0 0-.8.4z");
/// The sun as it comes up: what is new.
pub const NEW: Icon = Icon("M3.5 18.500h17M7 18.500a5 5 0 0 1 10 0M12 5.500v3.500M5 9l2.200 2.200M19 9l-2.200 2.200", "");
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

pub const DELETE: Icon = Icon("M5 7h14M9.5 7V4.5h5V7M7 7l.8 12.5h8.4L17 7M10.3 11v5M13.7 11v5", "");
pub const KEEP: Icon = Icon("M12 4v10M8 10.5l4 4 4-4M5 19h14", "");
pub const LANGUAGE: Icon = Icon("M4 6h9M8.5 4v2M11 6c-.8 4-3.5 6.5-7 8M6 9c1 2.5 3 4.2 5.5 5M13 20l4-9 4 9M14.5 17h5", "");

/// One song, and where it leads.
pub const MIX: Icon = Icon("M8 12c5 0 4-7 9-7h3M8 12h12M8 12c5 0 4 7 9 7h3", "M2.2 12a2.8 2.8 0 1 0 5.6 0a2.8 2.8 0 1 0 -5.6 0z");
pub const ADD: Icon = Icon("M4 6h15M4 11h9M4 16h6M17 12.5v8M13 16.5h8", "");
/// It is in the list.
pub const ADDED: Icon = Icon("M4 6h15M4 11h9M4 16h6M13.5 17l3 3 5-6.5", "");
pub const TAKE_OUT: Icon = Icon("M4 6h15M4 11h9M4 16h6M13 16.5h8", "");
pub const MORE: Icon = Icon(
    "",
    "M3.2 12a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0z M10.2 12a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0z M17.2 12a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0z",
);
pub const WORDS: Icon = Icon("M4 6h9M4 12h16M4 18h5", "");
pub const MINIMIZE: Icon = Icon("M6 12.5h12", "");
pub const MAXIMIZE: Icon = Icon("M8.5 6.5h7a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-7a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2z", "");
/// A note with waves of sound: which song is playing around here?
pub const RECOGNIZE: Icon = Icon("M9.400 15.800V4.200c.5 1.900 1.900 2.700 3.900 3M15 11.200a5.500 5.500 0 0 1 0 6.600M17.900 8.700a9.500 9.500 0 0 1 0 11.600", "M4.500 15.800a2.900 2.900 0 1 0 5.800 0a2.900 2.900 0 1 0 -5.800 0z");
/// A microphone: say what you look for.
pub const MIC: Icon = Icon("M9 6.5a3 3 0 0 1 6 0v5a3 3 0 0 1-6 0zM5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3", "");
pub const CLOSE: Icon = Icon("M7 7l10 10M17 7L7 17", "");
pub const MOON: Icon = Icon("M19.5 14.5A8 8 0 1 1 10 4.5a6.5 6.5 0 0 0 9.5 10z", "");
pub const BACK: Icon = Icon("M15 6l-6 6 6 6", "");
pub const FORWARD: Icon = Icon("M9 6l6 6-6 6", "");
pub const ARTIST: Icon = Icon("M8 8a4 4 0 1 0 8 0a4 4 0 1 0 -8 0z M4.5 20c.8-4 3.8-6 7.5-6s6.700 2 7.500 6", "");
pub const ALBUM: Icon = Icon("M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0z M9.5 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0z", "");
pub const PLACE: Icon = Icon("M12 21c4.5-4.600 7-8.200 7-11a7 7 0 1 0-14 0c0 2.800 2.500 6.400 7 11z M9.5 10a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0z", "");
pub const DOWN: Icon = Icon("M6 9l6 6 6-6", "");
pub const LIKE: Icon = Icon("M7 11v8H4v-8zM7 11l4-7c1.7 0 2.5 1.2 2.2 2.7L12.5 10H18c1.3 0 2.2 1.2 1.9 2.5l-1.4 5A2 2 0 0 1 16.5 19H7", "");
/// The hand is full where the song is liked, so that it shows without its color.
pub const LIKED: Icon = Icon("M7 11v8H4v-8zM7 11l4-7c1.7 0 2.5 1.2 2.2 2.7L12.5 10H18c1.3 0 2.2 1.2 1.9 2.5l-1.4 5A2 2 0 0 1 16.5 19H7", "M7 11l4-7c1.7 0 2.5 1.2 2.2 2.7L12.5 10H18c1.3 0 2.2 1.2 1.9 2.5l-1.4 5A2 2 0 0 1 16.5 19H7zM7 11v8H4v-8z");
pub const DISLIKE: Icon = Icon("M17 13V5h3v8zM17 13l-4 7c-1.7 0-2.5-1.2-2.2-2.7l.7-3.3H6c-1.3 0-2.2-1.2-1.9-2.5l1.4-5A2 2 0 0 1 7.5 5H17", "");
pub const SHARE: Icon = Icon("M12 15V4M8 7.5L12 3.5l4 4M5 12v6.5A1.5 1.5 0 0 0 6.5 20h11a1.5 1.5 0 0 0 1.5-1.5V12", "");
pub const QUEUE: Icon = Icon("M4 6h16M4 11h16M4 16h8", "M16 14.5v6l5-3z");
pub const PIN: Icon = Icon("M9 4h6l-1 6 3 3H7l3-3zM12 13v7", "");
/// The playlist that gets songs with one click; the star is full at the one that does.
pub const STAR: Icon = Icon("M12.0 3.9L14.3 9.5L20.4 10.0L15.7 13.9L17.2 19.8L12.0 16.6L6.8 19.8L8.3 13.9L3.6 10.0L9.7 9.5z", "");
pub const STARRED: Icon = Icon("M12.0 3.9L14.3 9.5L20.4 10.0L15.7 13.9L17.2 19.8L12.0 16.6L6.8 19.8L8.3 13.9L3.6 10.0L9.7 9.5z", "M12.0 3.9L14.3 9.5L20.4 10.0L15.7 13.9L17.2 19.8L12.0 16.6L6.8 19.8L8.3 13.9L3.6 10.0L9.7 9.5z");
pub const UP: Icon = Icon("M6 15l6-6 6 6", "");
pub const COPY: Icon = Icon("M10.5 8.5h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z M5.500 15.500a2 2 0 0 1-1-1.700V6.500a2 2 0 0 1 2-2h7.300a2 2 0 0 1 1.700 1", "");
/// Words sent to somebody.
pub const TALK: Icon = Icon("M5 5h14a1.500 1.500 0 0 1 1.500 1.500v8A1.500 1.500 0 0 1 19 16h-7l-4.500 4v-4H5a1.500 1.500 0 0 1-1.500-1.500v-8A1.500 1.500 0 0 1 5 5z", "");
pub const INFO: Icon = Icon("M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0z M12 11v5M12 8v.1", "");

/// Three lines of verse. Heavier than an icon: 3 wide.
const LOGO: &str = "M4 6h9M4 12h16M4 18h5";

type Sheets = HashMap<(Icon, u16), TextureHandle>;

pub fn paint(p: &Painter, icon: Icon, rect: Rect, color: Color32) {
    draw(p, icon, 1.8, rect, color);
}

pub fn logo(p: &Painter, rect: Rect, color: Color32) {
    draw(p, Icon(LOGO, ""), 3.0, rect, color);
}

/// The three lines alone, in white: for a picture of a line, and for the menu bar of macOS,
/// which colors them itself.
pub fn mark(side: u16) -> ColorImage {
    raster(Icon(LOGO, ""), 3.0, side)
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
        for i in [RECOGNIZE, MIC, MAXIMIZE, CLOSE, LANGUAGE, KEEP, DELETE, MOON, WORDS, BACK, FORWARD, ARTIST, ALBUM, PLACE, HOME, SEARCH, NEW, CONCERTS, SETTINGS, TICK, SHUFFLE, REPEAT, VOLUME, MUTED, MIX, ADD, ADDED, TAKE_OUT, MORE, DOWN, LIKE, LIKED, DISLIKE, SHARE, QUEUE, PIN, STAR, STARRED, UP, COPY, TALK, INFO, PLAY, PAUSE, NEXT, PREVIOUS, Icon(LOGO, "")] {
            for s in [i.0, i.1].into_iter().filter(|s| !s.is_empty()) {
                assert!(BezPath::from_svg(s).is_ok_and(|p| !p.elements().is_empty()), "{s}");
            }
            let drawn = raster(i, 1.8, 35).pixels.iter().filter(|p| p.a() > 128).count();
            assert!((40..800).contains(&drawn), "{} {drawn}", i.0);
        }
    }
}
