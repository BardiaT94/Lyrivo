//! What can be sent to somebody: a link to a song, a link to a moment of it, and a picture
//! of its lines.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use egui::{ColorImage, Context, Rect, Sense, TextureHandle, TextureOptions, Ui, pos2, vec2};
use model::{Lyrics, Track, Translation};

use crate::app::App;
use crate::icons;
use crate::kit;
use crate::picture::{HEIGHT, Maker, STYLES, Style, WIDTH, Wanted};
use crate::sheet::sung_line;
use crate::{fonts, system};

/// So many lines fit into a picture.
const MOST: usize = 4;
const PAD: f32 = 24.0;
const SHOWN: egui::Vec2 = vec2(300.0, 375.0);
const ROW: f32 = 40.0;

/// A link to a song, or to a moment of it.
pub fn link(song: &str, from_ms: Option<u32>) -> String {
    let from = from_ms.map_or_else(String::new, |ms| format!("&t={}", ms / 1000));
    format!("https://music.youtube.com/watch?v={song}{from}")
}

/// Telegram's own page for it, which opens the app where there is one.
pub fn telegram(song: &Track) -> String {
    let text = format!("{}, {}", song.title, song.artist_names());
    format!("https://t.me/share/url?url={}&text={}", escaped(&link(&song.id, None)), escaped(&text))
}

fn escaped(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The first and the last line of the picture after a click on line `n`. They stay next to
/// each other: a line further away begins anew.
fn picked((a, z): (usize, usize), n: usize) -> (usize, usize) {
    if (a..=z).contains(&n) {
        return match n {
            _ if a == z => (a, z),
            n if n == a => (a + 1, z),
            n => (a, n - 1),
        };
    }
    let (a, z) = (a.min(n), z.max(n));
    if z - a < MOST { (a, z) } else { (n, n) }
}

enum Job {
    Make(Box<Wanted>, u64),
    Save(Arc<ColorImage>, String),
}

enum Done {
    /// The picture, and the same as small as it is shown.
    Made(Arc<ColorImage>, ColorImage, u64),
    Saved(Option<PathBuf>),
}

#[derive(Clone, Copy, PartialEq)]
enum Then {
    Copy,
    Save,
}

/// The picture somebody makes now.
pub struct Share {
    song: Arc<Track>,
    lyrics: Arc<Lyrics>,
    translation: Option<Arc<Translation>>,
    original_large: bool,
    lines: (usize, usize),
    style: Style,
    /// The number of the picture that is wanted, and what it was wanted with.
    number: u64,
    wanted: Option<((usize, usize), Style, bool)>,
    made: Option<(Arc<ColorImage>, TextureHandle, u64)>,
    then: Option<Then>,
    placed: bool,
    to: Sender<Job>,
    from: Receiver<Done>,
}

/// Works through the jobs, until nobody can send any more.
fn work(jobs: Receiver<Job>, done: Sender<Done>, ctx: Context, wide: u32) {
    let mut maker = Maker::new();
    let mut waiting = None;
    while let Some(job) = waiting.take().or_else(|| jobs.recv().ok()) {
        let answer = match job {
            Job::Make(w, number) => {
                // Only the last one counts.
                if let Ok(next) = jobs.try_recv() {
                    let made = matches!(next, Job::Make(..));
                    waiting = Some(next);
                    if made {
                        continue;
                    }
                }
                let img = maker.make(&w);
                let small = smaller(&img, wide);
                Done::Made(Arc::new(img), small, number)
            }
            Job::Save(img, name) => Done::Saved(save(&img, &name).map_err(|e| log::warn!("the picture is not saved: {e:#}")).ok()),
        };
        let _ = done.send(answer);
        ctx.request_repaint();
    }
}

fn bytes(img: &ColorImage) -> image::RgbImage {
    let all = img.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
    image::RgbImage::from_raw(img.width() as u32, img.height() as u32, all).unwrap_or_default()
}

fn smaller(img: &ColorImage, wide: u32) -> ColorImage {
    let wide = wide.clamp(1, WIDTH as u32);
    let high = wide * HEIGHT as u32 / WIDTH as u32;
    let small = image::imageops::resize(&bytes(img), wide, high, image::imageops::FilterType::Triangle);
    ColorImage::from_rgb([wide as usize, high as usize], &small)
}

/// Into a folder of its own among the user's pictures, beside the ones that are there.
fn save(img: &ColorImage, name: &str) -> anyhow::Result<PathBuf> {
    let dirs = directories::UserDirs::new().ok_or_else(|| anyhow::anyhow!("no home folder"))?;
    let folder = dirs.picture_dir().map_or_else(|| dirs.home_dir().join("Pictures"), Into::into).join("Lyrivo");
    std::fs::create_dir_all(&folder)?;
    let name = file_name(name);
    let free = (1..).map(|k| if k == 1 { format!("{name}.png") } else { format!("{name} {k}.png") }).map(|n| folder.join(n)).find(|p| !p.exists());
    let path = free.ok_or_else(|| anyhow::anyhow!("no free name"))?;
    bytes(img).save(&path)?;
    Ok(path)
}

/// A title as a name for a file, on every system.
fn file_name(title: &str) -> String {
    let clean: String = title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).take(80).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_matches('.').trim();
    if clean.is_empty() { "Lyrics".into() } else { clean.into() }
}

impl Share {
    fn wants(&self, cover: Option<Arc<ColorImage>>) -> Wanted {
        let (a, z) = self.lines;
        let line = |k: usize| {
            let own = &self.lyrics.lines[k].text;
            let other = self.translation.as_ref().map(|t| t.lines[k].as_str()).filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case(own));
            match other {
                Some(t) if self.original_large => (own.clone(), Some(t.to_owned())),
                Some(t) => (t.to_owned(), Some(own.clone())),
                None => (own.clone(), None),
            }
        };
        // Without times, a line is as long as its words.
        let long = |k: usize| {
            let l = &self.lyrics.lines[k];
            if self.lyrics.timed { l.end_ms.saturating_sub(l.start_ms).max(1) as f32 } else { l.text.chars().count().max(1) as f32 }
        };
        Wanted {
            style: self.style,
            lines: (a..=z).map(line).collect(),
            title: self.song.title.clone(),
            by: self.song.artist_names(),
            cover,
            bar: (0..self.lyrics.lines.len()).map(|k| (long(k), self.lyrics.lines[k].verse, (a..=z).contains(&k))).collect(),
        }
    }
}

impl App {
    /// Whether there are words of this song to make a picture of.
    pub fn has_words(&self, song: &Track) -> bool {
        let deck = &self.now.deck;
        deck.song.as_ref().is_some_and(|s| s.id == song.id) && deck.lyrics.as_ref().is_some_and(|l| !l.lines.is_empty())
    }

    /// Begins a picture of this line, or of the one that is sung.
    pub fn begin_picture(&mut self, line: Option<usize>) -> bool {
        let deck = &self.now.deck;
        let (Some(song), Some(lyrics)) = (deck.song.clone(), deck.lyrics.clone().filter(|l| !l.lines.is_empty())) else { return false };
        let sung = if lyrics.timed { sung_line(&lyrics, deck.clock.ms() as u32) } else { None };
        let line = line.or(sung).unwrap_or(0).min(lyrics.lines.len() - 1);
        let translation = deck.translation.clone().filter(|t| t.lines.len() == lyrics.lines.len());
        let ((to, jobs), (done, from)) = (channel(), channel());
        let (ctx, wide) = (self.ctx.clone(), (SHOWN.x * self.ctx.pixels_per_point()).round() as u32);
        if let Err(e) = std::thread::Builder::new().name("picture".into()).spawn(move || work(jobs, done, ctx, wide)) {
            log::warn!("no pictures: {e}");
            return false;
        }
        self.share = Some(Share {
            song,
            lyrics,
            translation,
            original_large: self.settings.original_large,
            lines: (line, line),
            style: self.style,
            number: 0,
            wanted: None,
            made: None,
            then: None,
            placed: false,
            to,
            from,
        });
        true
    }

    /// How large the window for it is.
    pub fn picture_size(all: Rect) -> egui::Vec2 {
        vec2((all.width() - 40.0).min(820.0), SHOWN.y + 2.0 * PAD)
    }

    /// Draws it; whether it stays open.
    pub fn picture_menu(&mut self, ui: &mut Ui, r: Rect) -> bool {
        let look = self.look;
        let Some(mut s) = self.share.take() else { return false };
        let (cover, coming) = match s.song.cover.clone() {
            Some(url) => self.pictures.large(&url),
            None => (None, false),
        };
        // First without the cover, if that takes its time, then with it.
        let want = (s.lines, s.style, cover.is_some() || !coming);
        if s.wanted != Some(want) {
            s.number += 1;
            s.wanted = Some(want);
            let _ = s.to.send(Job::Make(Box::new(s.wants(cover)), s.number));
        }
        while let Ok(d) = s.from.try_recv() {
            match d {
                Done::Made(whole, small, number) => {
                    let t = ui.ctx().load_texture("picture", small, TextureOptions::LINEAR);
                    s.made = Some((whole, t, number));
                }
                Done::Saved(path) => {
                    self.say(if path.is_some() { "Saved among your pictures, in the folder Lyrivo" } else { "The picture could not be saved" });
                    return false;
                }
            }
        }

        let place = Rect::from_min_size(r.min + vec2(PAD, PAD), SHOWN);
        match &s.made {
            Some((_, t, _)) => egui::Image::new(t).corner_radius(18.0).paint_at(ui, place),
            None => kit::fill(ui.painter(), place, 18.0, look.veil(0.08)),
        }
        let right = Rect::from_min_max(pos2(place.right() + 26.0, place.top()), r.max - vec2(PAD, PAD));
        kit::line(ui.painter(), pos2(right.left(), right.top() + 12.0), right.width(), "Picture of a line", fonts::semi(19.0), look.text);
        let names = STYLES.map(|s| s.1);
        let now = STYLES.iter().position(|k| k.0 == s.style).unwrap_or(0);
        if let Some(k) = kit::segments(ui, &look, "looks", (egui::Align2::LEFT_TOP, pos2(right.left(), right.top() + 36.0)), &names, now).1 {
            (s.style, self.style) = (STYLES[k].0, STYLES[k].0);
        }
        let list = Rect::from_min_max(pos2(right.left(), right.top() + 90.0), pos2(right.right(), right.bottom() - 60.0));
        let mut inner = kit::part(ui, list, "lines of the picture");
        inner.set_clip_rect(list.intersect(ui.clip_rect()));
        let mut area = egui::ScrollArea::vertical().auto_shrink(false);
        if !std::mem::replace(&mut s.placed, true) {
            area = area.vertical_scroll_offset((s.lines.0 as f32 * ROW - (list.height() - ROW) / 2.0).max(0.0));
        }
        area.show(&mut inner, |ui| {
            let top = ui.max_rect().min;
            let count = s.lyrics.lines.len();
            ui.allocate_rect(Rect::from_min_size(top, vec2(list.width(), count as f32 * ROW)), Sense::hover());
            for k in 0..count {
                let row = Rect::from_min_size(top + vec2(0.0, k as f32 * ROW), vec2(list.width() - 10.0, ROW));
                if !ui.is_rect_visible(row) {
                    continue;
                }
                let on = (s.lines.0..=s.lines.1).contains(&k);
                let text = &s.lyrics.lines[k].text;
                let press = kit::press(ui, row, ("line of the picture", k), text);
                press.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, text));
                let warm = kit::warmth(ui, &press);
                let back = if on { look.accent.gamma_multiply(0.26) } else { look.veil(0.10 * warm) };
                kit::fill(ui.painter(), row.shrink2(vec2(0.0, 1.0)), 13.0, back);
                let width = row.width() - 24.0 - if on { 28.0 } else { 0.0 };
                kit::name(ui, &press, pos2(row.left() + 12.0, row.center().y), width, text, fonts::body(14.0), look.text);
                if on {
                    kit::icon(ui.painter(), icons::TICK, pos2(row.right() - 20.0, row.center().y), 20.0, look.accent_text);
                }
                kit::focus(ui, &look, &press, 13.0);
                if press.clicked() {
                    s.lines = picked(s.lines, k);
                }
            }
        });
        let (copy, pressed) = kit::icon_button(ui, &look, pos2(right.left(), right.bottom() - 44.0), icons::COPY, "Copy picture", true);
        if pressed {
            s.then = Some(Then::Copy);
        }
        if kit::icon_button(ui, &look, pos2(copy.right() + 10.0, right.bottom() - 44.0), icons::KEEP, "Save", false).1 {
            s.then = Some(Then::Save);
        }
        // Not before the picture is the one that was chosen, with its cover.
        let ready = s.made.as_ref().filter(|m| m.2 == s.number && want == (s.lines, s.style, true)).map(|m| m.0.clone());
        if let Some(img) = ready
            && let Some(then) = s.then.take()
        {
            match then {
                Then::Copy => {
                    ui.ctx().copy_image((*img).clone());
                    self.say("Picture copied");
                    return false;
                }
                Then::Save => drop(s.to.send(Job::Save(img, s.song.title.clone()))),
            }
        }
        self.share = Some(s);
        true
    }

    #[cfg(feature = "demo")]
    pub fn pictured(&mut self, lines: usize) {
        if let Some(s) = &mut self.share {
            s.lines.1 = (s.lines.0 + lines.clamp(1, MOST) - 1).min(s.lyrics.lines.len() - 1);
        }
    }

    /// Opens a page of the internet in the browser, or in the app that is there for it.
    pub fn open_link(&mut self, url: &str) {
        if let Err(e) = system::open(url) {
            log::warn!("not opened: {e}");
            self.say("No browser could be opened");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_a_picture_stay_together() {
        assert_eq!(picked((5, 5), 6), (5, 6));
        assert_eq!(picked((5, 6), 3), (3, 6));
        assert_eq!(picked((3, 6), 7), (7, 7), "a fifth one begins anew");
        assert_eq!(picked((3, 6), 6), (3, 5));
        assert_eq!(picked((3, 6), 3), (4, 6));
        assert_eq!(picked((3, 6), 5), (3, 4));
        assert_eq!(picked((3, 3), 3), (3, 3), "one always stays");
        assert_eq!(picked((3, 3), 0), (0, 3));
    }

    #[test]
    fn links_are_whole() {
        assert_eq!(link("aB-9_", None), "https://music.youtube.com/watch?v=aB-9_");
        assert_eq!(link("a", Some(85_400)), "https://music.youtube.com/watch?v=a&t=85");
        let song = Track { id: "a".into(), title: "Salt & باد".into(), ..Default::default() };
        let url = telegram(&song);
        assert!(url.starts_with("https://t.me/share/url?url=https%3A%2F%2Fmusic.youtube.com%2Fwatch%3Fv%3Da&text=Salt%20%26%20%D8%A8"), "{url}");
        assert!(url.is_ascii());
    }

    #[test]
    fn a_title_is_a_file_name() {
        assert_eq!(file_name("AC/DC: Live?  \"Now\""), "AC DC Live Now");
        assert_eq!(file_name("..."), "Lyrics");
        assert_eq!(file_name("کوچه‌ی باران"), "کوچه‌ی باران");
    }
}
