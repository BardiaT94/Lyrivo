//! What each color is for, worked out from a palette, and how far the glass may go before
//! text on it gets hard to read.

use crate::light::gray;
use crate::themes::{ALL, GONE, Palette};

/// Red, green and blue.
pub type Color = [u8; 3];
const BLACK: Color = [0; 3];
const WHITE: Color = [255; 3];

/// Contrast every text keeps, on glass too.
pub const TEXT_CONTRAST: f32 = 4.5;

pub const ACCENTS: [(&str, Color); 14] = [
    ("Rosewater", [0xf5, 0xe0, 0xdc]),
    ("Flamingo", [0xf2, 0xcd, 0xcd]),
    ("Pink", [0xf5, 0xc2, 0xe7]),
    ("Mauve", [0xcb, 0xa6, 0xf7]),
    ("Red", [0xf3, 0x8b, 0xa8]),
    ("Maroon", [0xeb, 0xa0, 0xac]),
    ("Peach", [0xfa, 0xb3, 0x87]),
    ("Yellow", [0xf9, 0xe2, 0xaf]),
    ("Green", [0xa6, 0xe3, 0xa1]),
    ("Teal", [0x94, 0xe2, 0xd5]),
    ("Sky", [0x89, 0xdc, 0xeb]),
    ("Sapphire", [0x74, 0xc7, 0xec]),
    ("Blue", [0x89, 0xb4, 0xfa]),
    ("Lavender", [0xb4, 0xbe, 0xfe]),
];

/// How much of the cover's light the panels let through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glass {
    Off,
    Some,
    #[default]
    Lot,
}

impl Glass {
    /// 0 is a plain panel, 1 the thinnest glass.
    pub fn strength(self) -> f32 {
        match self {
            Glass::Off => 0.0,
            Glass::Some => 0.55,
            Glass::Lot => 1.0,
        }
    }
}

/// A panel's own color and how thin its glass may get.
#[derive(Clone, Copy)]
pub enum Panel {
    Side,
    Page,
    Bar,
    Menu,
}

impl Panel {
    fn thinness(self) -> f32 {
        match self {
            Panel::Side => 0.52,
            Panel::Page => 0.30,
            Panel::Bar => 0.46,
            Panel::Menu => 0.34,
        }
    }
}

/// The colors of one theme by their job.
#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub dark: bool,
    /// The window, behind the panels.
    pub crust: Color,
    /// The bar.
    pub mantle: Color,
    /// The page.
    pub base: Color,
    pub text: Color,
    pub sub: Color,
    /// Lines, dots and light fills.
    pub accent: Color,
    /// The accent where it has to be seen on a panel: the line of the song, a slider.
    pub mark: Color,
    /// The accent as a color for icons and words.
    pub accent_text: Color,
    /// Filled buttons, with `ink` on them.
    pub fill: Color,
    pub ink: Color,
}

impl Look {
    pub fn new(p: &Palette, accent: Option<Color>) -> Look {
        let accent = accent.unwrap_or(p.accent);
        let ink = if luminance(accent) > 0.19 { [0x10, 0x10, 0x15] } else { WHITE };
        // A few accents sit where neither ink is easy to read: move them away from theirs.
        let away = if ink == WHITE { BLACK } else { WHITE };
        let fill = (0..=20)
            .map(|k| mix(accent, away, k as f32 * 0.02))
            .find(|c| contrast(*c, ink) >= TEXT_CONTRAST)
            .unwrap_or(accent);
        let crust = if p.dark { mix(BLACK, p.bg, 0.82) } else { p.bg };
        // The first of these shades that is easy to read on every panel: closer to the
        // theme's text, and for the palest themes a little past it.
        let reads = |c: &Color| [crust, p.bg, p.panel].iter().all(|b| contrast(*c, *b) >= TEXT_CONTRAST + 0.1);
        let end = if p.dark { WHITE } else { BLACK };
        let text = (0..=20).map(|k| mix(p.text, end, k as f32 * 0.05)).find(reads).unwrap_or(end);
        let quiet = if p.dark { 0.55 } else { 0.45 };
        let sub = (0..=20).map(|k| mix(text, p.text_dim, quiet * (1.0 - k as f32 * 0.05))).find(reads).unwrap_or(text);
        // Pale accents disappear on light panels: closer to the text until they do not.
        let toward_text = |from: Color, goal: f32| {
            let seen = |c: &Color| [crust, p.bg, p.panel].iter().all(|b| contrast(*c, *b) >= goal);
            (0..=20).map(|k| mix(from, text, k as f32 * 0.05)).find(seen).unwrap_or(text)
        };
        let mark = toward_text(accent, 3.0);
        let start = if p.dark { mix(accent, WHITE, 0.2) } else { mix(text, accent, 0.45) };
        let accent_text = toward_text(start, TEXT_CONTRAST + 0.1);
        Look {
            dark: p.dark,
            crust,
            mantle: p.bg,
            base: p.panel,
            text,
            sub,
            accent,
            mark,
            accent_text,
            fill,
            ink,
        }
    }

    pub fn panel_color(&self, p: Panel) -> Color {
        match p {
            Panel::Side => self.crust,
            Panel::Page => self.base,
            Panel::Bar | Panel::Menu => self.mantle,
        }
    }

    /// How much of a panel is its own color; the rest is what shines through.
    pub fn cover(&self, p: Panel, g: Glass) -> f32 {
        1.0 - g.strength() * p.thinness()
    }

    /// The brightest light (in a dark theme) or the darkest (in a light one) that may lie
    /// behind a panel so that the quieter text on it still has [`TEXT_CONTRAST`].
    ///
    /// `level` never overstates a mix in a dark theme, nor `gray` in a light one, so holding
    /// one end of the mix holds the whole panel.
    pub fn limit(&self, p: Panel, g: Glass) -> f32 {
        // A little above the goal: `level` rounds the sRGB curve to a plain power.
        let goal = TEXT_CONTRAST + 0.35;
        let own = rgb(self.panel_color(p));
        let t = self.cover(p, g);
        let text = luminance(self.sub);
        let part = 1.0 - t;
        if part <= 0.0 {
            return if self.dark { 1.0 } else { 0.0 };
        }
        if self.dark {
            let most = ((text + 0.05) / goal - 0.05).max(0.0).powf(1.0 / 2.2);
            ((most - t * level(own)) / part).clamp(level(rgb(self.crust)), 1.0)
        } else {
            let least = ((text + 0.05) * goal - 0.05).clamp(0.0, 1.0).powf(1.0 / 2.2);
            ((least - t * gray(own)) / part).clamp(0.0, gray(rgb(self.crust)))
        }
    }
}

/// The theme of this name; for one that is gone, the one that looks most like it.
pub fn find(name: &str) -> &'static Palette {
    let name = GONE.iter().find(|g| g.1.contains(&name)).map_or(name, |g| g.0);
    ALL.iter().find(|p| p.name == name).unwrap_or(&ALL[0])
}

pub fn accent(name: &str) -> Option<Color> {
    ACCENTS.iter().find(|a| a.0 == name).map(|a| a.1)
}

/// `t` of `b` in `a`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// The page in the color of something, as strong as the words on it allow. `Look.tinted` in
/// Theme.kt is the same.
pub fn tinted(l: &Look, hue: Color) -> Color {
    let all = [0.26, 0.20, 0.15, 0.10, 0.05];
    all.into_iter().map(|t| mix(l.base, hue, t)).find(|c| contrast(l.text, *c) >= TEXT_CONTRAST).unwrap_or(l.base)
}

pub fn rgb(c: Color) -> [f32; 3] {
    c.map(|v| v as f32 / 255.0)
}

const WEIGHTS: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// The gray that is as bright as this color.
pub fn level(c: [f32; 3]) -> f32 {
    (0..3).map(|i| WEIGHTS[i] * c[i].max(0.0).powf(2.2)).sum::<f32>().powf(1.0 / 2.2)
}

/// Relative luminance, as WCAG defines it.
pub fn luminance(c: Color) -> f32 {
    luminance_of(rgb(c))
}

pub fn luminance_of(c: [f32; 3]) -> f32 {
    gray(c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }))
}

pub fn contrast(a: Color, b: Color) -> f32 {
    contrast_of(luminance(a), luminance(b))
}

pub fn contrast_of(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks() -> impl Iterator<Item = (String, Look)> {
        ALL.iter().flat_map(|p| {
            std::iter::once((p.name.to_string(), Look::new(p, None)))
                .chain(ACCENTS.iter().map(move |a| (format!("{} with {}", p.name, a.0), Look::new(p, Some(a.1)))))
        })
    }

    #[test]
    fn a_tint_leaves_the_words_readable() {
        let hues = [[0xcc; 3], [0xff, 0xe7, 0x80], [0xcc, 0, 0], [0x7b, 0x3e, 0xdb], [0, 0xa5, 0x13], [0x60; 3]];
        let mut plain = 0;
        for (name, l) in looks() {
            for h in hues {
                let c = tinted(&l, h);
                assert!(contrast(l.text, c) >= TEXT_CONTRAST, "{name} {h:?}");
                plain += (c == l.base) as usize;
            }
        }
        assert_eq!(plain, 0, "every theme shows the color");
    }

    #[test]
    fn text_is_readable_in_every_theme() {
        let mut bad = vec![];
        for (name, l) in looks() {
            for (what, a, b) in [
                ("text on the page", l.text, l.base),
                ("text on the side", l.text, l.crust),
                ("text on the bar", l.text, l.mantle),
                ("quiet text on the page", l.sub, l.base),
                ("quiet text on the side", l.sub, l.crust),
                ("quiet text on the bar", l.sub, l.mantle),
                ("ink on a filled button", l.ink, l.fill),
                ("the accent as text on the page", l.accent_text, l.base),
                ("the accent as text on the bar", l.accent_text, l.mantle),
            ] {
                let c = contrast(a, b);
                if c < TEXT_CONTRAST {
                    bad.push(format!("{name}: {what} {c:.2}"));
                }
            }
            if contrast(l.mark, l.mantle) < 3.0 {
                bad.push(format!("{name}: the line of the song"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn names_are_found_once() {
        for p in &ALL {
            assert_eq!(ALL.iter().filter(|q| q.name == p.name).count(), 1, "{}", p.name);
        }
        assert_eq!(find("no such theme").name, "Catppuccin Mocha");
        for (heir, gone) in GONE {
            assert_eq!(find(heir).name, heir);
            assert!(gone.iter().all(|g| find(g).name == heir && ALL.iter().all(|p| p.name != *g)), "{heir}");
        }
        assert!(!find("GitHub Light").dark && find("Dracula").dark);
    }
}
