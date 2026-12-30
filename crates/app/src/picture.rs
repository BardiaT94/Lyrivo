//! The picture of a few lines of a song, to send to somebody. It is made here on the
//! processor, off the window's thread, with the window's own fonts and at a size of its own.

use std::sync::Arc;

use egui::epaint::text::{Fonts, FontsView, TextOptions};
use egui::{Color32, ColorImage, FontId, Galley, Pos2, pos2};
use lyrivo_core::light::{Light, SIDE, gray, toward};
use lyrivo_core::pictures::RgbImage;

use crate::sheet::balanced_rows;
use crate::theme::rgb;
use crate::{fonts, icons, kit};

pub const WIDTH: usize = 1080;
pub const HEIGHT: usize = 1350;
/// A hundredth of the width: every size here is counted in these.
const U: f32 = WIDTH as f32 / 100.0;
/// From the left and the right.
const EDGE: f32 = 8.5;
const NIGHT: Color32 = Color32::from_rgb(0x0b, 0x0b, 0x12);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// The light of the cover.
    #[default]
    Light,
    /// The cover, and the lines under it.
    Cover,
    /// Its color only, and the song's lines as a bar.
    Verses,
}

pub const STYLES: [(Style, &str); 3] = [(Style::Light, "Light"), (Style::Cover, "Cover"), (Style::Verses, "Verses")];

#[derive(Clone, Default)]
pub struct Wanted {
    pub style: Style,
    /// Each with its second text, where a translation is on.
    pub lines: Vec<(String, Option<String>)>,
    pub title: String,
    pub by: String,
    pub cover: Option<Arc<ColorImage>>,
    /// The song's lines: how long, whether a verse begins, and whether it is in the picture.
    pub bar: Vec<(f32, bool, bool)>,
}

type Color = [f32; 3];
const WHITE: Color = [1.0; 3];

/// Makes pictures one after another. The fonts are read once.
pub struct Maker {
    fonts: Fonts,
}

struct Paper {
    pixels: Vec<Color>,
}

/// One text broken into rows, and how high it is.
struct Rows {
    rows: Vec<Arc<Galley>>,
    height: f32,
    seen: f32,
    right: bool,
}

impl Maker {
    pub fn new() -> Maker {
        // Large letters do not all fit on the usual sheet.
        Maker { fonts: Fonts::new(TextOptions { max_texture_side: 4096, ..Default::default() }, fonts::known()) }
    }

    pub fn make(&mut self, w: &Wanted) -> ColorImage {
        self.fonts.begin_pass(*self.fonts.options(), Default::default());
        let cover = w.cover.as_deref().map(plain);
        let light = cover.as_ref().map(Light::of);
        let color = light.as_ref().map_or([0.42, 0.45, 0.56], |l| l.color().map(|v| v as f32 / 255.0));
        let (dark, bright) = (toward(rgb(NIGHT), color, 0.34), toward(WHITE, color, 0.45));
        let mut p = match (w.style, &light) {
            (Style::Light, Some(l)) => Paper::lit(l),
            _ => Paper::plain(dark),
        };
        // Where the lines may stand, from above, and which end of it they keep to.
        let (from, to, keep) = match w.style {
            Style::Light => (8.0, 98.0, 0.5),
            Style::Cover => (46.0, 99.0, 1.0),
            Style::Verses => (10.0, 89.0, 0.0),
        };
        if w.style == Style::Cover
            && let Some(c) = &cover
        {
            p.fading(c, 70.0, 0.62);
        }
        let mut view = self.fonts.with_pixels_per_point(1.0);
        let texts = fitting(&mut view, w, to - from);
        let high = tall(&texts);
        let mut y = (from + (to - from - high / U) * keep) * U;
        // What was laid out for a trial is on the sheet as well: it is taken when all is there.
        let foot = Foot::new(&mut view, w);
        let sheet = view.image();
        let ink = if w.style == Style::Verses { bright } else { WHITE };
        for (k, pair) in texts.iter().enumerate() {
            if k > 0 {
                y += 3.0 * U;
            }
            for t in pair {
                y += t.above();
                for row in &t.rows {
                    let x = if t.right { WIDTH as f32 - EDGE * U - row.size().x } else { EDGE * U };
                    let step = t.height / t.rows.len() as f32;
                    p.text(&sheet, row, pos2(x, y + (step - row.size().y) / 2.0), ink, t.seen);
                    y += step;
                }
            }
        }
        if w.style == Style::Verses {
            p.bar(&w.bar, bright);
        }
        foot.draw(&mut p, &sheet, cover.as_ref().filter(|_| w.style != Style::Cover));
        p.done()
    }
}

/// The lines as large as they can be: few and short ones are larger.
fn fitting(view: &mut FontsView<'_>, w: &Wanted, room: f32) -> Vec<Vec<Rows>> {
    let two = w.lines.iter().any(|l| l.1.is_some());
    let n = w.lines.len().clamp(1, 4) - 1;
    let mut size = match (w.style, two) {
        (Style::Cover, false) => [9.6, 8.0, 6.6, 5.6][n],
        (Style::Cover, true) => [6.6, 5.6, 4.6, 4.6][n],
        (_, false) => [11.5, 9.4, 8.0, 7.0][n],
        (_, true) => [7.6, 7.6, 6.2, 6.2][n],
    };
    loop {
        let texts: Vec<Vec<Rows>> = w
            .lines
            .iter()
            .map(|(large, small)| {
                let mut all = vec![rows(view, large, size, 1.2, 1.0)];
                let right = all[0].right;
                all.extend(small.as_ref().map(|s| Rows { right, ..rows(view, s, size * 0.56, 1.3, 0.8) }));
                all
            })
            .collect();
        if tall(&texts) <= room * U || size < 2.6 {
            return texts;
        }
        size *= 0.94;
    }
}

fn tall(texts: &[Vec<Rows>]) -> f32 {
    texts.iter().flatten().map(|t| t.above() + t.height).sum::<f32>() + 3.0 * U * texts.len().saturating_sub(1) as f32
}

fn rows(view: &mut FontsView<'_>, text: &str, size: f32, spaced: f32, seen: f32) -> Rows {
    let font = if seen < 1.0 { fonts::semi(size * U) } else { fonts::bold(size * U) };
    let room = (100.0 - 2.0 * EDGE) * U;
    let broken = {
        let view = std::cell::RefCell::new(&mut *view);
        balanced_rows(text, room, |s| laid(&mut view.borrow_mut(), s, font.clone()).size().x)
    };
    let rows: Vec<_> = broken.iter().map(|r| laid(view, r, font.clone())).collect();
    Rows { height: rows.len() as f32 * size * U * spaced, rows, seen, right: kit::from_right(text) }
}

impl Rows {
    /// The second text keeps a little away from the first.
    fn above(&self) -> f32 {
        if self.seen < 1.0 { self.height / self.rows.len().max(1) as f32 * 0.2 } else { 0.0 }
    }
}

fn laid(view: &mut FontsView<'_>, text: &str, font: FontId) -> Arc<Galley> {
    view.layout_no_wrap(kit::visual(text).into_owned(), font, Color32::WHITE)
}

/// Whose song it is, and where the picture is from.
struct Foot {
    title: Arc<Galley>,
    by: Arc<Galley>,
    name: Arc<Galley>,
}

impl Foot {
    fn new(view: &mut FontsView<'_>, w: &Wanted) -> Foot {
        Foot {
            title: laid(view, &w.title, fonts::bold(4.5 * U)),
            by: laid(view, &w.by, fonts::body(3.7 * U)),
            name: laid(view, "Lyrivo", fonts::bold(3.7 * U)),
        }
    }

    fn draw(self, p: &mut Paper, sheet: &ColorImage, cover: Option<&RgbImage>) {
        const HIGH: f32 = 14.0;
        let middle = HEIGHT as f32 - (7.5 + HIGH / 2.0) * U;
        let mut x = EDGE * U;
        if let Some(c) = cover {
            p.square(c, pos2(x, middle - HIGH / 2.0 * U), HIGH * U, 3.0 * U);
            x += (HIGH + 3.4) * U;
        }
        let right = WIDTH as f32 - EDGE * U - self.name.size().x;
        p.text(sheet, &self.name, pos2(right, middle - self.name.size().y / 2.0), WHITE, 0.9);
        let side = (5.6 * U).round();
        let logo = icons::mark(side as u16);
        let at = right - side - 1.4 * U;
        p.stamp(&logo, pos2(at, middle - side / 2.0), 0.9);
        let room = at - x - 3.0 * U;
        p.fading_text(sheet, &self.title, pos2(x, middle - 0.2 * U - self.title.size().y), 1.0, room);
        p.fading_text(sheet, &self.by, pos2(x, middle + 0.2 * U), 0.85, room);
    }
}

fn plain(img: &ColorImage) -> RgbImage {
    let bytes = img.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
    RgbImage::from_raw(img.width() as u32, img.height() as u32, bytes).unwrap_or_default()
}

/// The color at a place of a picture, from 0 to 1 across and down, between its pixels.
fn between(at: impl Fn(usize, usize) -> Color, [w, h]: [usize; 2], x: f32, y: f32) -> Color {
    let (x, y) = ((x * w as f32 - 0.5).clamp(0.0, w as f32 - 1.0), (y * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0));
    let (a, b) = (x as usize, y as usize);
    let (c, d) = ((a + 1).min(w - 1), (b + 1).min(h - 1));
    toward(toward(at(a, b), at(c, b), x.fract()), toward(at(a, d), at(c, d), x.fract()), y.fract())
}

fn pixel(img: &RgbImage) -> impl Fn(usize, usize) -> Color {
    |x, y| img.get_pixel(x as u32, y as u32).0.map(|v| v as f32 / 255.0)
}

impl Paper {
    fn plain(c: Color) -> Paper {
        Paper { pixels: vec![c; WIDTH * HEIGHT] }
    }

    fn each(mut self, f: impl Fn(f32, f32) -> Color) -> Paper {
        for (k, p) in self.pixels.iter_mut().enumerate() {
            *p = f((k % WIDTH) as f32 / WIDTH as f32, (k / WIDTH) as f32 / HEIGHT as f32);
        }
        self
    }

    /// The light of the cover, dark enough for white letters on every spot.
    fn lit(l: &Light) -> Paper {
        const MOST: f32 = 0.44;
        Paper::plain(WHITE).each(|x, y| {
            // The middle of it, as the picture is taller than the cover.
            let c = between(|x, y| l.0[y * SIDE + x], [SIDE, SIDE], 0.12 + x * 0.76, 0.03 + y * 0.94);
            let c = toward(c, rgb(NIGHT), 0.40 + 0.26 * y);
            let g = gray(c);
            if g > MOST { c.map(|v| v * MOST / g) } else { c }
        })
    }

    fn mix(&mut self, x: i32, y: i32, c: Color, part: f32) {
        if part > 0.0 && (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
            let p = &mut self.pixels[y as usize * WIDTH + x as usize];
            *p = toward(*p, c, part.min(1.0));
        }
    }

    /// A picture across the top, `high` units of it, gone at its lower end.
    fn fading(&mut self, img: &RgbImage, high: f32, whole: f32) {
        let size = [img.width() as usize, img.height() as usize];
        let rows = (high * U) as usize;
        for y in 0..rows {
            let t = y as f32 / rows as f32;
            let part = 1.0 - ((t - whole) / (1.0 - whole)).clamp(0.0, 1.0);
            for x in 0..WIDTH {
                // Its middle: the picture is a square, its place is not.
                let v = (1.0 - high / 100.0) / 2.0 + y as f32 / WIDTH as f32;
                self.mix(x as i32, y as i32, between(pixel(img), size, x as f32 / WIDTH as f32, v), part);
            }
        }
    }

    fn square(&mut self, img: &RgbImage, at: Pos2, side: f32, radius: f32) {
        let size = [img.width() as usize, img.height() as usize];
        // Made smaller, each of ours stands for several of its pixels.
        const FINE: usize = 3;
        for y in 0..side as usize {
            for x in 0..side as usize {
                let mut sum = [0.0; 3];
                for k in 0..FINE * FINE {
                    let part = |n: usize, k: usize| (n as f32 + (k as f32 + 0.5) / FINE as f32) / side;
                    let c = between(pixel(img), size, part(x, k % FINE), part(y, k / FINE));
                    (0..3).for_each(|i| sum[i] += c[i] / (FINE * FINE) as f32);
                }
                self.mix(at.x as i32 + x as i32, at.y as i32 + y as i32, sum, inside(x as f32 + 0.5, y as f32 + 0.5, side, side, radius));
            }
        }
    }

    fn pill(&mut self, [x, y, w, h]: [f32; 4], c: Color, part: f32) {
        for py in y as i32..=(y + h) as i32 {
            for px in x as i32..=(x + w) as i32 {
                self.mix(px, py, c, part * inside(px as f32 + 0.5 - x, py as f32 + 0.5 - y, w, h, (h / 2.0).min(w / 2.0)));
            }
        }
    }

    fn stamp(&mut self, img: &ColorImage, at: Pos2, seen: f32) {
        for (k, p) in img.pixels.iter().enumerate() {
            self.mix(at.x as i32 + (k % img.width()) as i32, at.y as i32 + (k / img.width()) as i32, WHITE, p.a() as f32 / 255.0 * seen);
        }
    }

    fn text(&mut self, sheet: &ColorImage, g: &Galley, at: Pos2, c: Color, seen: f32) {
        self.letters(sheet, g, at, c, |_| seen);
    }

    /// A name longer than its room fades out where it ends, as in the app.
    fn fading_text(&mut self, sheet: &ColorImage, g: &Galley, at: Pos2, seen: f32, room: f32) {
        const FADE: f32 = 70.0;
        let long = g.size().x > room;
        self.letters(sheet, g, at, WHITE, |x| if long { seen * ((at.x + room - x) / FADE).clamp(0.0, 1.0) } else { seen });
    }

    /// Letters as they lie on the fonts' sheet, a pixel for a pixel.
    fn letters(&mut self, sheet: &ColorImage, g: &Galley, at: Pos2, c: Color, seen: impl Fn(f32) -> f32) {
        let at = at.round();
        for r in &g.rows {
            for (n, v) in r.row.visuals.mesh.vertices.as_chunks::<4>().0.iter().enumerate() {
                // A colored picture among the letters keeps its colors.
                let glyph = r.row.glyphs.partition_point(|g| g.first_vertex as usize <= 4 * n).checked_sub(1);
                let own = glyph.is_some_and(|k| r.row.glyphs[k].is_color);
                let (from, to) = (at + r.pos.to_vec2() + v[0].pos.to_vec2(), at + r.pos.to_vec2() + v[3].pos.to_vec2());
                let (w, h) = ((to.x - from.x).round() as usize, (to.y - from.y).round() as usize);
                let (u, t) = (v[0].uv.x as usize, v[0].uv.y as usize);
                for y in 0..h {
                    for x in 0..w {
                        let Some(p) = sheet.pixels.get((t + y) * sheet.width() + u + x) else { continue };
                        let px = from.x.round() + x as f32;
                        let c = if own { rgb(Color32::from_rgb(whole(p.r(), p.a()), whole(p.g(), p.a()), whole(p.b(), p.a()))) } else { c };
                        self.mix(px as i32, from.y.round() as i32 + y as i32, c, p.a() as f32 / 255.0 * seen(px));
                    }
                }
            }
        }
    }

    /// The song as a bar of its lines, the ones in the picture lit.
    fn bar(&mut self, all: &[(f32, bool, bool)], bright: Color) {
        let whole = 100.0 - 2.0 * EDGE;
        let n = all.len().max(1) as f32;
        let gap = (whole / n * 0.3).min(1.1);
        let verses = all.iter().skip(1).filter(|l| l.1).count() as f32;
        let wider = (gap * 1.5).min(whole * 0.2 / verses.max(1.0));
        let long = all.iter().map(|l| l.0).sum::<f32>().max(0.001);
        let room = whole - gap * (n - 1.0) - wider * verses;
        let middle = HEIGHT as f32 / U - 30.5;
        let mut x = EDGE;
        for (k, (length, verse, on)) in all.iter().enumerate() {
            if k > 0 {
                x += gap + if *verse { wider } else { 0.0 };
            }
            let wide = length / long * room;
            let high = if *on { 4.2 } else { 1.7 };
            let (c, part) = if *on { (bright, 1.0) } else { (WHITE, 0.24) };
            self.pill([x, middle - high / 2.0, wide, high].map(|v| v * U), c, part);
            x += wide;
        }
    }

    fn done(self) -> ColorImage {
        let pixels = self.pixels.iter().map(|c| c.map(|v| (v * 255.0).round() as u8)).map(|[r, g, b]| Color32::from_rgb(r, g, b)).collect();
        ColorImage::new([WIDTH, HEIGHT], pixels)
    }
}

/// A color that was made darker by its own alpha, as it was before.
fn whole(v: u8, alpha: u8) -> u8 {
    (v as f32 * 255.0 / alpha.max(1) as f32).min(255.0) as u8
}

/// How much of a pixel lies in a box with round corners.
fn inside(x: f32, y: f32, w: f32, h: f32, radius: f32) -> f32 {
    let (dx, dy) = ((x - w / 2.0).abs() - w / 2.0 + radius, (y - h / 2.0).abs() - h / 2.0 + radius);
    let out = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
    (0.5 - out).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(style: Style, lines: &[(&str, Option<&str>)]) -> Wanted {
        let cover = ColorImage::new([64, 64], (0..64 * 64).map(|k| if k % 64 > 32 { Color32::WHITE } else { Color32::from_rgb(250, 220, 90) }).collect());
        Wanted {
            style,
            lines: lines.iter().map(|(a, b)| ((*a).to_owned(), b.map(str::to_owned))).collect(),
            title: "The Night We Drove All the Way to the Sea and Never Once Turned the Radio Down".into(),
            by: "Nora Vale".into(),
            cover: Some(Arc::new(cover)),
            bar: (0..90).map(|k| (1.0 + (k % 3) as f32, k % 8 == 0, (4..6).contains(&k))).collect(),
        }
    }

    #[test]
    fn every_picture_fits_and_its_edge_stays_free() {
        let long = "And I will walk along the river until the river has forgotten every single name that anybody ever gave it";
        let persian = "بگو که صبح نزدیک است و پنجره‌ها دوباره باز می‌شوند";
        let mut m = Maker::new();
        for (style, _) in STYLES {
            for lines in [&[("One", None)][..], &[(long, Some(persian)); 4], &[(persian, Some(long)); 4]] {
                let w = wanted(style, lines);
                m.fonts.begin_pass(TextOptions { max_texture_side: 4096, ..Default::default() }, Default::default());
                let mut view = m.fonts.with_pixels_per_point(1.0);
                let texts = fitting(&mut view, &w, 50.0);
                assert!(tall(&texts) <= 50.0 * U, "{style:?}");
                assert!(texts.iter().flatten().flat_map(|t| &t.rows).all(|r| r.size().x <= (100.0 - 2.0 * EDGE) * U + 1.0));
                let img = m.make(&w);
                assert_eq!(img.size, [WIDTH, HEIGHT]);
            }
        }
    }

    #[test]
    fn white_letters_can_be_read_on_a_bright_cover() {
        let white = RgbImage::from_pixel(8, 8, [255; 3].into());
        let p = Paper::lit(&Light::of(&white));
        assert!(p.pixels.iter().all(|c| gray(*c) < 0.45));
    }

    #[test]
    fn a_box_has_round_corners() {
        assert_eq!((inside(5.0, 5.0, 10.0, 10.0, 3.0), inside(0.1, 0.1, 10.0, 10.0, 5.0), inside(-3.0, 5.0, 10.0, 10.0, 3.0)), (1.0, 0.0, 0.0));
    }
}
