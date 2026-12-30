//! Exo 2 for everything it has letters for, Vazirmatn for Persian and Arabic. Both are built
//! in. The other scripts come from the system's own fonts, a moment after the window opens.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use egui::epaint::text::VariationCoords;
use egui::{Context, FontData, FontDefinitions, FontFamily, FontId};

const EXO: &[u8] = include_bytes!("../assets/Exo2-VariableFont_wght.ttf");
const VAZIR: &[u8] = include_bytes!("../assets/Vazirmatn-Regular.ttf");
const VAZIR_SEMI: &[u8] = include_bytes!("../assets/Vazirmatn-SemiBold.ttf");

const SEMI: &str = "semi";
const BOLD: &str = "bold";

/// The system's fonts, once they are found.
static OTHERS: OnceLock<Vec<FontData>> = OnceLock::new();

pub fn install(ctx: &Context) {
    ctx.set_fonts(known());
}

/// Whether one of the fonts has the colored pictures people put among letters.
static PICTURES: AtomicBool = AtomicBool::new(false);

pub fn pictures() -> bool {
    PICTURES.load(Relaxed)
}

/// Bitmaps or layers of color are named in the list of a font's parts, at its start.
fn colored(f: &FontData) -> bool {
    let bytes: &[u8] = (*f.font).as_ref();
    // In a collection, the first font's list comes after the collection's own.
    let list = &bytes[..bytes.len().min(4096)];
    list.windows(4).any(|w| matches!(w, b"CBDT" | b"COLR" | b"sbix"))
}

/// Every font there is by now, for letters that are not drawn in the window.
pub fn known() -> FontDefinitions {
    definitions(OTHERS.get().map_or(&[], Vec::as_slice))
}

/// Finds the system's fonts for the scripts ours lack. It takes a moment, so it does not
/// hold up the window.
pub fn more(ctx: &Context) {
    let ctx = ctx.clone();
    let find = move || {
        // A second window finds them there.
        let fonts = OTHERS.get_or_init(|| {
            let mut all: Vec<FontData> = system().iter().filter_map(|(file, index)| map(file, *index)).collect();
            // Before the others, some of which have a few of its pictures in black and white.
            all.sort_by_key(|f| !colored(f));
            all
        });
        if !fonts.is_empty() {
            ctx.set_fonts(definitions(fonts));
            PICTURES.store(fonts.iter().any(colored), Relaxed);
            ctx.request_repaint();
        }
    };
    if let Err(e) = std::thread::Builder::new().name("fonts".into()).spawn(find) {
        log::warn!("only the built-in fonts: {e}");
    }
}

fn definitions(others: &[FontData]) -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let others: Vec<String> = others
        .iter()
        .enumerate()
        .map(|(k, f)| {
            let name = format!("system-{k}");
            fonts.font_data.insert(name.clone(), f.clone().into());
            name
        })
        .collect();
    for (family, weight, persian) in [
        (FontFamily::Proportional, 500.0, VAZIR),
        (FontFamily::Name(SEMI.into()), 640.0, VAZIR_SEMI),
        (FontFamily::Name(BOLD.into()), 700.0, VAZIR_SEMI),
    ] {
        let mut exo = FontData::from_static(EXO);
        exo.tweak.coords = VariationCoords::new([(b"wght", weight)]);
        let mut names = vec![format!("exo-{weight}"), format!("vazir-{weight}")];
        fonts.font_data.insert(names[0].clone(), exo.into());
        fonts.font_data.insert(names[1].clone(), FontData::from_static(persian).into());
        names.extend(others.iter().cloned());
        fonts.families.insert(family, names);
    }
    let body = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(FontFamily::Monospace, body);
    fonts
}

/// Files, and which font in them.
#[cfg(target_os = "linux")]
fn system() -> Vec<(PathBuf, u32)> {
    // fontconfig's own order of preference, with the languages each font has.
    let out = std::process::Command::new("fc-match")
        .args(["-s", "sans-serif", "--format=%{file}\t%{index}\t%{lang}\n"])
        .output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    pick(&text)
}

#[cfg(target_os = "macos")]
fn system() -> Vec<(PathBuf, u32)> {
    let names = ["Hiragino Sans GB.ttc", "PingFang.ttc", "AppleSDGothicNeo.ttc", "Helvetica.ttc", "ArialHB.ttc", "Kohinoor.ttc", "Thonburi.ttc", "Apple Symbols.ttf", "Apple Color Emoji.ttc"];
    names.iter().map(|n| (PathBuf::from("/System/Library/Fonts").join(n), 0)).filter(|f| f.0.exists()).collect()
}

#[cfg(windows)]
fn system() -> Vec<(PathBuf, u32)> {
    // Japanese, Korean, Chinese, then Greek, Cyrillic and Hebrew, India, Thai, Ethiopic, and signs.
    let names = ["YuGothM.ttc", "malgun.ttf", "msyh.ttc", "segoeui.ttf", "Nirmala.ttc", "Nirmala.ttf", "LeelawUI.ttf", "ebrima.ttf", "seguisym.ttf", "seguiemj.ttf"];
    let folder = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from).join("Fonts");
    names.iter().map(|n| (folder.join(n), 0)).filter(|f| f.0.exists()).collect()
}

/// The first font for each script in which songs are named, each once.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn pick(list: &str) -> Vec<(PathBuf, u32)> {
    // The last one is that of the colored pictures.
    const LANGUAGES: [&str; 15] = ["ja", "ko", "zh-cn", "el", "ru", "he", "hi", "bn", "ta", "te", "th", "ka", "hy", "am", "und-zsye"];
    let fonts: Vec<(&str, u32, &str)> = list
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?, f.next()?.parse().ok()?, f.next()?))
        })
        .collect();
    let mut picked: Vec<(PathBuf, u32)> = vec![];
    for language in LANGUAGES {
        if let Some((file, index, _)) = fonts.iter().find(|f| f.2.split('|').any(|l| l == language)) {
            // The upper half of the number names a style of a variable font.
            let font = (PathBuf::from(file), index & 0xffff);
            if !picked.contains(&font) {
                picked.push(font);
            }
        }
    }
    picked
}

/// A font file as part of the memory for as long as the program runs: only the pages with
/// the letters in use are ever read, out of 20 MB for some.
fn map(file: &Path, index: u32) -> Option<FontData> {
    let f = std::fs::File::open(file).ok()?;
    // SAFETY: a system font, which package managers replace with a new file and do not
    // write into.
    let bytes: &'static [u8] = Box::leak(Box::new(unsafe { memmap2::Mmap::map(&f) }.ok()?));
    // Something else under a font's name must not reach the parser.
    let font = bytes.get(..4).is_some_and(|m| matches!(m, [0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf"));
    font.then(|| FontData { index, ..FontData::from_static(bytes) })
}

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMI.into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_font_for_each_script() {
        let list = "/a.ttf\t0\ten|ru|el\n/cjk.ttc\t0\tja|zh-cn\n/cjk.ttc\t1\tko\n/b.ttf\t65536\tru|th\nbroken\n";
        let got = pick(list);
        let want = [("/cjk.ttc", 0), ("/cjk.ttc", 1), ("/a.ttf", 0), ("/b.ttf", 0)];
        assert_eq!(got, want.map(|(f, i)| (PathBuf::from(f), i)));
    }

    /// Laying text out with every font in place, as the window does.
    #[test]
    fn every_font_can_be_used() {
        let ctx = Context::default();
        let system: Vec<FontData> = system().iter().filter_map(|(f, i)| map(f, *i)).collect();
        ctx.set_fonts(definitions(&system));
        let out = ctx.run_ui(Default::default(), |ui| {
            for f in [body(14.0), semi(14.0), bold(30.0)] {
                let g = ui.painter().layout_no_wrap("Song آهنگ 노래 歌 Песня".into(), f, egui::Color32::WHITE);
                assert!(g.size().x > 0.0);
            }
        });
        out.drop_without_applying_deltas();
    }
}
