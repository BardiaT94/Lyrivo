//! The colors of a theme as egui wants them. What they are is worked out in `lyrivo_core`.

use egui::Color32;
use lyrivo_core::theme as core;
pub use lyrivo_core::theme::{Glass, Panel, find};

/// The steps of the glass, as Settings names them.
pub const GLASSES: [(Glass, &str); 3] = [(Glass::Off, "Off"), (Glass::Some, "Some"), (Glass::Lot, "A lot")];

/// How far what lies under a floating panel is blurred, in points.
pub fn blur(g: Glass) -> f32 {
    match g {
        Glass::Off => 0.0,
        Glass::Some => 18.0,
        Glass::Lot => 30.0,
    }
}

/// `core::Look`, whose fields these are.
#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub core: core::Look,
    pub crust: Color32,
    pub mantle: Color32,
    pub base: Color32,
    pub text: Color32,
    pub sub: Color32,
    pub accent: Color32,
    pub mark: Color32,
    pub accent_text: Color32,
    pub fill: Color32,
    pub ink: Color32,
}

impl Look {
    /// The theme and the accent by their names; no accent is the theme's own.
    pub fn named(theme: &str, accent: &str) -> Look {
        let l = core::Look::new(core::find(theme), core::accent(accent));
        Look {
            core: l,
            crust: color(l.crust),
            mantle: color(l.mantle),
            base: color(l.base),
            text: color(l.text),
            sub: color(l.sub),
            accent: color(l.accent),
            mark: color(l.mark),
            accent_text: color(l.accent_text),
            fill: color(l.fill),
            ink: color(l.ink),
        }
    }

    pub fn dark(&self) -> bool {
        self.core.dark
    }

    /// Text at part strength, for fills that work on any panel.
    pub fn veil(&self, a: f32) -> Color32 {
        self.text.gamma_multiply(a)
    }

    pub fn panel_color(&self, p: Panel) -> Color32 {
        color(self.core.panel_color(p))
    }

    /// How much of a panel is its own color; the rest is what shines through.
    pub fn cover(&self, p: Panel, g: Glass) -> f32 {
        self.core.cover(p, g)
    }
}

/// `t` of `b` in `a`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// The same for colors one can see through.
pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let (a, b) = (a.to_array(), b.to_array());
    let [r, g, b, alpha] = std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8);
    Color32::from_rgba_premultiplied(r, g, b, alpha)
}

pub fn color([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn rgb(c: Color32) -> [f32; 3] {
    [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0)
}
