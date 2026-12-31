//! The palettes, dark and light: only ones that look different at a glance, as the accent is
//! chosen by itself. From Mochi (GPL-3.0), which has most of them from the editor themes of the
//! same names. One line each: name, dark, then the colors in the order of [`Palette`]'s fields.

use crate::theme::Color;

pub struct Palette {
    pub name: &'static str,
    pub dark: bool,
    pub bg: Color,
    pub panel: Color,
    pub raised: Color,
    pub accent: Color,
    pub text: Color,
    pub text_dim: Color,
    /// For messages about what went wrong.
    pub danger: Color,
}

const fn p(name: &'static str, dark: bool, c: [u32; 7]) -> Palette {
    const fn rgb(v: u32) -> Color {
        [(v >> 16) as u8, (v >> 8) as u8, v as u8]
    }
    Palette {
        name,
        dark,
        bg: rgb(c[0]),
        panel: rgb(c[1]),
        raised: rgb(c[2]),
        accent: rgb(c[3]),
        text: rgb(c[4]),
        text_dim: rgb(c[5]),
        danger: rgb(c[6]),
    }
}

#[rustfmt::skip]
pub const ALL: [Palette; 15] = [
    p("Catppuccin Mocha", true, [0x181825, 0x1e1e2e, 0x262638, 0xcba6f7, 0xcdd6f4, 0x9399b2, 0xf38ba8]),
    p("Carbonfox", true, [0x0c0c0c, 0x161616, 0x252525, 0x78a9ff, 0xf2f4f8, 0x7b7c7e, 0xee5396]),
    p("Zenburn", true, [0x383838, 0x3f3f3f, 0x4f4f4f, 0x8cd0d3, 0xdcdccc, 0x9fafaf, 0xcc9393]),
    p("Nord", true, [0x272c36, 0x2e3440, 0x3b4252, 0x88c0d0, 0xeceff4, 0x9aa3b5, 0xbf616a]),
    p("Cobalt2", true, [0x15232d, 0x193549, 0x1f4662, 0xffc600, 0xffffff, 0x9fb3c8, 0xff628c]),
    p("Night Owl", true, [0x010e1a, 0x011627, 0x0b2942, 0x82aaff, 0xd6deeb, 0x7f97ab, 0xef5350]),
    p("Shades of Purple", true, [0x1e1e3f, 0x2d2b55, 0x1e1e3f, 0xfad000, 0xffffff, 0xa599e9, 0xec3a37]),
    p("Solarized Dark", true, [0x00222b, 0x002b36, 0x073642, 0x268bd2, 0xaab5b5, 0x657b83, 0xdc322f]),
    p("Gruvbox", true, [0x1d2021, 0x282828, 0x32302f, 0xd79921, 0xebdbb2, 0xa89984, 0xfb4934]),
    p("High Contrast Dark", true, [0x000000, 0x000000, 0x141414, 0x4cc9ff, 0xffffff, 0xc8c8c8, 0xff7a7a]),
    p("Catppuccin Latte", false, [0xe6e9ef, 0xeff1f5, 0xdce0e8, 0x8839ef, 0x4c4f69, 0x6c6f85, 0xd20f39]),
    p("Paper", false, [0xf7f8fa, 0xffffff, 0xe8ebef, 0x1f6feb, 0x1c1f24, 0x6a727f, 0xd63333]),
    p("Solarized Light", false, [0xeee8d5, 0xfdf6e3, 0xe9e2cb, 0x268bd2, 0x073642, 0x657b83, 0xdc322f]),
    p("Gruvbox Light", false, [0xf2e5bc, 0xfbf1c7, 0xebdbb2, 0x076678, 0x3c3836, 0x7c6f64, 0x9d0006]),
    p("Horizon Light", false, [0xfadad1, 0xfdf0ed, 0xfff8f6, 0xd63c63, 0x1c1e26, 0x7a6f6c, 0xe33e5a]),
];

/// Names of version 0.1.1 that are gone, each beside the one that looks most like it: whoever
/// had chosen one gets that.
#[rustfmt::skip]
pub const GONE: [(&str, &[&str]); 13] = [
    ("Catppuccin Mocha", &["Navy", "Tokyo Night", "Rosé Pine", "Catppuccin Macchiato", "Rosé Pine Moon", "Tokyo Night Storm", "Nightfox", "GitHub Dark Dimmed", "Horizon", "Synthwave '84", "Moonlight", "Poimandres", "Iceberg", "Andromeda", "Duskfox", "Embark", "Tokyo Night Moon", "Challenger Deep"]),
    ("Carbonfox", &["Midnight", "Lagoon", "Ayu Dark", "Kanagawa Dragon", "Flexoki Dark", "GitHub Dark", "Oxocarbon", "Vesper", "Vitesse Dark", "Everblush", "Jellybeans", "Srcery", "Cyberdream", "Vague", "Moonfly", "Material Ocean", "Oldworld", "Aura Dark", "Houston", "Lackluster", "Fleet Dark"]),
    ("Zenburn", &["Darcula"]),
    ("Nord", &["Dracula", "One Dark", "Everforest", "Catppuccin Frappé", "Material Palenight", "Ayu Mirage", "Doom One", "Sonokai", "Edge Dark", "Mariana", "Nordfox"]),
    ("Cobalt2", &["Oceanic Next", "Selenized Dark"]),
    ("Solarized Dark", &["Noctis"]),
    ("Gruvbox", &["Graphite", "Kanagawa", "Monokai", "Tomorrow Night", "Dark Modern", "Xcode Dark", "Material Darker", "Gruvbox Material", "Monokai Pro", "Terafox", "Eighties", "Panda", "Spacemacs Dark", "Melange Dark"]),
    ("High Contrast Dark", &["Modus Vivendi"]),
    ("Catppuccin Latte", &["Rosé Pine Dawn", "Ayu Light", "Tokyo Night Day", "Light Owl", "Dayfox", "Iceberg Light", "Quiet Light", "PaperColor", "Dawnfox", "Edge Light", "Zenbones", "Spacemacs Light", "Melange Light", "Material Lighter", "Pencil Light"]),
    ("Paper", &["Linen", "One Light", "Flexoki Light", "GitHub Light", "Tomorrow", "Modus Operandi", "Light Modern", "IntelliJ Light", "Xcode Light", "Vitesse Light", "Alabaster", "Leuven", "Doom One Light", "Bluloco Light", "Min Light", "High Contrast Light"]),
    ("Solarized Light", &["Everforest Light", "Selenized Light", "Alucard", "Noctis Lux"]),
    ("Gruvbox Light", &["Kanagawa Lotus", "Gruvbox Material Light"]),
    ("Horizon Light", &["Monokai Pro Light"]),
];
