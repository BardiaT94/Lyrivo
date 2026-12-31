//! How things look, for the screens in Kotlin: pictures as bytes, colors and names as JSON.

use std::collections::HashMap;

use lyrivo_core::light::{self, Light, SIDE};
use lyrivo_core::pictures::RgbImage;
use lyrivo_core::theme::{ACCENTS, Color, Glass, Look, accent, find};
use lyrivo_core::themes::{ALL, GONE};
use serde::Serialize;

/// Four bytes a pixel, the last one full.
pub fn pixels(img: &RgbImage) -> Vec<u8> {
    img.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect()
}

fn look(theme: &str, accent_name: &str) -> Look {
    Look::new(find(theme), accent(accent_name))
}

/// The light of the song that is on as it falls on a theme: three square pictures one after
/// another, four bytes a pixel: the bare light, and as seen through the side and the page.
pub fn light(on: Option<&Light>, theme: &str, accent: &str, glass: i32) -> Vec<u8> {
    let glass = match glass {
        0 => Glass::Off,
        1 => Glass::Some,
        _ => Glass::Lot,
    };
    let mut px = Vec::with_capacity(SIDE * SIDE * 3 * 4);
    for c in light::over(on, &look(theme, accent), glass) {
        let [r, g, b] = c.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8);
        px.extend_from_slice(&[r, g, b, 255]);
    }
    px
}

#[derive(Serialize)]
struct Colors {
    dark: bool,
    crust: Color,
    mantle: Color,
    base: Color,
    text: Color,
    sub: Color,
    accent: Color,
    mark: Color,
    accent_text: Color,
    fill: Color,
    ink: Color,
}

/// The colors of a theme with an accent, by their jobs.
pub fn colors(theme: &str, accent: &str) -> anyhow::Result<String> {
    let l = look(theme, accent);
    let c = Colors { dark: l.dark, crust: l.crust, mantle: l.mantle, base: l.base, text: l.text, sub: l.sub, accent: l.accent, mark: l.mark, accent_text: l.accent_text, fill: l.fill, ink: l.ink };
    Ok(serde_json::to_string(&c)?)
}

/// All themes and accents: names, and the colors of their small pictures in Settings.
pub fn themes() -> anyhow::Result<String> {
    #[derive(Serialize)]
    struct Theme {
        name: &'static str,
        dark: bool,
        bg: Color,
        panel: Color,
        raised: Color,
        accent: Color,
        text: Color,
    }
    #[derive(Serialize)]
    struct Accent {
        name: &'static str,
        color: Color,
    }
    #[derive(Serialize)]
    struct Both {
        themes: Vec<Theme>,
        accents: Vec<Accent>,
        /// Themes of earlier versions, and the one that looks most like each.
        gone: HashMap<&'static str, &'static str>,
    }
    let themes = ALL.iter().map(|p| Theme { name: p.name, dark: p.dark, bg: p.bg, panel: p.panel, raised: p.raised, accent: p.accent, text: p.text }).collect();
    let accents = ACCENTS.iter().map(|(name, color)| Accent { name, color: *color }).collect();
    let gone = GONE.iter().flat_map(|(heir, all)| all.iter().map(move |g| (*g, *heir))).collect();
    Ok(serde_json::to_string(&Both { themes, accents, gone })?)
}

/// The languages lyrics can be translated to: Google's code, the language's own name, the English one.
pub fn languages() -> anyhow::Result<String> {
    Ok(serde_json::to_string(&lyrivo_core::LANGUAGES[..])?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_is_told_whole() {
        assert_eq!(light(None, "Catppuccin Mocha", "Peach", 2).len(), SIDE * SIDE * 3 * 4);
        let c: serde_json::Value = serde_json::from_str(&colors("Catppuccin Latte", "").unwrap()).unwrap();
        assert_eq!((&c["dark"], c["accent_text"].as_array().map(Vec::len)), (&serde_json::json!(false), Some(3)));
        let t: serde_json::Value = serde_json::from_str(&themes().unwrap()).unwrap();
        assert_eq!(t["themes"].as_array().map(Vec::len), Some(ALL.len()));
        assert_eq!(t["gone"]["Dracula"], "Nord");
        assert_eq!(pixels(&RgbImage::from_pixel(2, 1, [1, 2, 3].into())), [1, 2, 3, 255, 1, 2, 3, 255]);
    }
}
