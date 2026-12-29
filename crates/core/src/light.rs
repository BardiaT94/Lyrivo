//! The light of a cover: a small, very soft picture of it, made once per song. The app is lit
//! by it; nothing is blurred again while drawing.

use image::RgbImage;

use crate::theme::{Glass, Look, Panel, level, rgb};

/// Pixels a side. The blur is far wider than one of them.
pub const SIDE: usize = 128;
/// The blur, in those pixels: 64 points on a window 1440 wide.
const SIGMA: f32 = 4.6;

/// `SIDE` by `SIDE` colors, red, green and blue from 0 to 1.
#[derive(Clone)]
pub struct Light(pub Vec<[f32; 3]>);

impl Light {
    pub fn of(cover: &RgbImage) -> Light {
        let (w, h) = (cover.width() as usize, cover.height() as usize);
        if w == 0 || h == 0 {
            return Light(vec![[0.0; 3]; SIDE * SIDE]);
        }
        // The middle square, each of our pixels the average of the ones it stands for.
        let s = w.min(h);
        let (x0, y0) = ((w - s) / 2, (h - s) / 2);
        let mut small = Vec::with_capacity(SIDE * SIDE);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let (ax, ay) = (x0 + x * s / SIDE, y0 + y * s / SIDE);
                let (bx, by) = ((x0 + (x + 1) * s / SIDE).max(ax + 1), (y0 + (y + 1) * s / SIDE).max(ay + 1));
                let mut sum = [0.0; 3];
                for py in ay..by {
                    for p in cover.as_raw()[(py * w + ax) * 3..(py * w + bx) * 3].as_chunks::<3>().0 {
                        (0..3).for_each(|i| sum[i] += p[i] as f32 / 255.0);
                    }
                }
                let n = ((bx - ax) * (by - ay)) as f32;
                small.push(sum.map(|v| v / n));
            }
        }
        let across = blur(&small, 1, SIDE);
        Light(blur(&across, SIDE, 1).into_iter().map(|c| saturate(c, 1.35)).collect())
    }

    /// The cover's color, all of it together: red, green and blue.
    pub fn color(&self) -> [u8; 3] {
        let n = self.0.len().max(1) as f32;
        let sum = self.0.iter().fold([0.0; 3], |s, c| std::array::from_fn(|i| s[i] + c[i]));
        sum.map(|v| (v / n * 255.0).clamp(0.0, 255.0) as u8)
    }
}

/// The gray of a color.
pub fn gray(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Stronger colors, or with `by` under 1 paler ones.
pub fn saturate(c: [f32; 3], by: f32) -> [f32; 3] {
    let y = gray(c);
    c.map(|v| (y + (v - y) * by).clamp(0.0, 1.0))
}

/// How strong the light is over the window's own color.
const STRENGTH: f32 = 0.62;
/// How much stronger colors get behind a panel; the bar's shader does the same.
pub const BOOST: f32 = 1.45;

/// The window's background lit by this cover, then what the side and the page make of it,
/// as three pictures one after another. No spot is so bright (or, in a light theme, so
/// dark) that text on the panels gets hard to read.
pub fn over(this: Option<&Light>, look: &Look, glass: Glass) -> Vec<[f32; 3]> {
    let crust = rgb(look.crust);
    let part = STRENGTH * glass.strength();
    let ends = [look.limit(Panel::Side, glass), look.limit(Panel::Page, glass)];
    let limit = if look.dark { ends[0].min(ends[1]) } else { ends[0].max(ends[1]) };
    let room: Vec<[f32; 3]> = match this {
        None => vec![crust; SIDE * SIDE],
        Some(l) => l.0.iter().map(|l| hold(toward(crust, *l, part), look.dark, limit)).collect(),
    };
    let through = |panel| {
        let (own, cover) = (rgb(look.panel_color(panel)), look.cover(panel, glass));
        room.iter().map(move |c| toward(saturate(*c, BOOST), own, cover))
    };
    let panels: Vec<_> = through(Panel::Side).chain(through(Panel::Page)).collect();
    [room, panels].concat()
}

/// `t` of the way from `a` to `b`.
pub fn toward(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// `c` dimmed, or lifted in a light theme, until what a panel makes of it is within `limit`.
fn hold(mut c: [f32; 3], dark: bool, limit: f32) -> [f32; 3] {
    if dark {
        let l = level(saturate(c, BOOST));
        return if l > limit { c.map(|v| v * limit / l) } else { c };
    }
    // Stronger colors are cut off at white, which costs a little: hence a few rounds.
    for _ in 0..6 {
        let y = gray(saturate(c, BOOST));
        if y >= limit - 0.001 {
            break;
        }
        let k = (limit - y) / (1.0 - y);
        c = c.map(|v| v + (1.0 - v) * k);
    }
    c
}

/// A Gaussian along one direction; the edge pixel goes on past the edge.
fn blur(from: &[[f32; 3]], step: usize, other: usize) -> Vec<[f32; 3]> {
    let r = (SIGMA * 3.0).ceil() as i32;
    let w: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * SIGMA * SIGMA)).exp()).collect();
    let sum: f32 = w.iter().sum();
    let mut to = vec![[0.0; 3]; from.len()];
    for line in 0..SIDE {
        for at in 0..SIDE as i32 {
            let mut c = [0.0; 3];
            for (k, w) in w.iter().enumerate() {
                let i = (at + k as i32 - r).clamp(0, SIDE as i32 - 1) as usize;
                let p = from[line * other + i * step];
                (0..3).for_each(|n| c[n] += p[n] * w);
            }
            to[line * other + at as usize * step] = c.map(|v| v / sum);
        }
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{TEXT_CONTRAST, contrast_of, luminance, luminance_of};
    use crate::themes::ALL;

    /// Whatever the cover, the quiet text on side and page keeps its contrast.
    #[test]
    fn no_cover_makes_text_unreadable() {
        let covers: Vec<Light> = [0xffffff, 0x000000, 0xffff00, 0x00ff00, 0x0000ff, 0xff0000, 0xff00ff, 0x00ffff, 0x808080]
            .map(|v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8])
            .map(|c| Light(vec![saturate(rgb(c), 1.35)]))
            .into();
        let mut bad = vec![];
        for p in &ALL {
            let look = Look::new(p, None);
            for glass in [Glass::Some, Glass::Lot] {
                for (n, cover) in covers.iter().enumerate() {
                    let px = over(Some(cover), &look, glass);
                    for shown in [px[1], px[2]] {
                        let got = contrast_of(luminance_of(shown), luminance(look.sub));
                        if got < TEXT_CONTRAST {
                            bad.push(format!("{} cover {n} {glass:?}: {got:.2}", p.name));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn a_blur_keeps_a_plain_cover_plain() {
        let l = Light::of(&RgbImage::from_pixel(300, 200, image::Rgb([100; 3])));
        assert!(l.0.iter().all(|c| (c[0] - 100.0 / 255.0).abs() < 1e-3));
    }
}
