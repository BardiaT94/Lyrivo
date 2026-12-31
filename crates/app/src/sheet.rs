//! The song that is on, over the page: its words, which light up as they are sung, and what
//! comes next. It lies in the page's own glass, so an open sheet costs no second one.

use std::sync::Arc;
use std::time::Duration;

use egui::{Color32, Key, Modifiers, Painter, Pos2, Rect, Sense, Ui, pos2, vec2};
use model::{Lyrics, LyricsFrom, Rating, Track, Translation};

use crate::app::{self, App};
use crate::backend::Command;
use crate::deck::{Going, Order};
use crate::edits::Edit;
use crate::menus::Menu;
use crate::rows::Rows;
use crate::theme::Look;
use crate::translation::Translating;
use crate::{fonts, icons, kit};

/// How long the sheet takes to come up, in seconds.
const RISE: f32 = 0.42;
/// One line takes this long to its new place, and starts this much after the one above.
const MOVE: f64 = 0.62;
const AFTER: f64 = 0.045;
/// The line that is sung stands at this part of the height.
const STAND: f32 = 0.30;
const GROWN: f32 = 1.07;
/// The words are out before the line's time is: singers hold the last one.
const SUNG: f32 = 0.86;
/// The second text of a line, beside the first one's size.
const SECOND: f32 = 0.6;
/// A line's two texts take this long to change places, and start this much after the ones nearer
/// to the line that is sung.
const TURN: f64 = 0.46;
const TURN_AFTER: f64 = 0.028;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Words,
    Next,
    Talk,
}

#[derive(Default)]
pub struct Sheet {
    pub open: bool,
    pub tab: Tab,
    /// Somebody scrolled: the words stay where they were put, in points from the first.
    free: Option<f32>,
    /// The song and the line at the last picture, and how far each line still has to go.
    song: String,
    line: usize,
    since: f64,
    way: Vec<f32>,
    broken: Option<Broken>,
    turned: Option<Turned>,
    pub talked: crate::comments::Talked,
    /// Where its tabs stand.
    middle: f32,
}

/// The words had another look before `since`: a translation came, went, or changed places
/// with the original, which goes from where it was to its new place.
struct Turned {
    since: f64,
    /// For each line, how far up or down it was, in points.
    by: Vec<f32>,
    /// It was as large as this, and stood on the right.
    size: Vec<f32>,
    right: Vec<bool>,
}

impl Sheet {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.no_window();
    }

    /// Its times are those of a window.
    pub fn no_window(&mut self) {
        (self.free, self.song, self.broken, self.turned) = (None, String::new(), None, None);
    }
}

#[cfg(feature = "demo")]
impl Sheet {
    /// As if somebody had scrolled there.
    pub fn scrolled(&mut self, to: f32) {
        self.free = Some(to);
    }
}

/// The words broken into rows for one width.
struct Broken {
    from: From,
    lines: Vec<Block>,
}

/// What the rows were made from.
#[derive(Clone, Copy, PartialEq)]
struct From {
    lyrics: usize,
    width: u32,
    /// All letters side by side.
    letters: u32,
    translation: Option<usize>,
    original_large: bool,
}

struct Block {
    original: Piece,
    translated: Option<Piece>,
    /// From the top of the first line.
    top: f32,
    height: f32,
    /// It stands on the right, as its large text runs from there.
    right: bool,
}

/// One text of a line.
struct Piece {
    rows: Vec<String>,
    size: f32,
    /// From the top of its line.
    top: f32,
    height: f32,
    wide: f32,
    rtl: bool,
    /// The smaller one of two.
    second: bool,
}

/// Where a text still is on its way, and how much of it is there.
#[derive(Clone, Copy)]
struct Way {
    scale: f32,
    by: egui::Vec2,
    seen: f32,
}

impl Way {
    const THERE: Way = Way { scale: 1.0, by: egui::Vec2::ZERO, seen: 1.0 };
}

/// How one line is drawn.
struct Ink {
    /// 0 for a line that waits, 1 for the one that is sung.
    lit: f32,
    /// 1 for the line that is sung, which is larger.
    grown: f32,
    /// How much of it was sung, 0 to 1. `None`: all of it is lit at once.
    sung: Option<f32>,
    /// How far out of focus, in points.
    soft: f32,
}

impl App {
    /// Draws the sheet where it is on its way or open, and says what is seen of the page.
    pub fn sheet(&mut self, ui: &mut Ui, page: Rect) -> Rect {
        let song = self.now.deck.song.clone();
        let open = self.sheet.open && song.is_some();
        let t = ui.ctx().animate_bool_with_time(ui.scope_id().with("sheet"), open, RISE);
        let Some(song) = song.filter(|_| t > 0.0) else { return page };
        if open && self.menu.is_none() && self.large.is_none() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.sheet.toggle();
        }
        let up = egui::emath::easing::cubic_out(t);
        let edge = page.top() + page.height() * (1.0 - up);
        let r = page.translate(vec2(0.0, edge - page.top()));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt("sheet"));
        inner.set_clip_rect(page.with_min_y(edge));
        if t < 1.0 {
            // While it moves, a light along its edge shows where it begins.
            let look = self.look;
            let line = Rect::from_min_size(r.min, vec2(r.width(), 26.0));
            inner.painter().rect(line, 20.0, Color32::TRANSPARENT, egui::Stroke::new(1.0, look.veil(0.16 * (1.0 - t))), egui::StrokeKind::Inside);
        }
        self.sheet_inside(&mut inner, r, &song);
        page.with_max_y(edge)
    }

    fn sheet_inside(&mut self, ui: &mut Ui, r: Rect, song: &Arc<Track>) {
        let look = self.look;
        // What lies under it does not feel the mouse.
        ui.interact(r, ui.scope_id().with("back"), Sense::click());
        if self.has_buttons() {
            app::grip(ui, r.with_max_y(r.top() + 40.0), "strip of the sheet");
        }
        if kit::round(ui, &look, pos2(r.left() + 33.0, r.top() + 31.0), icons::DOWN, "close", "Back (Esc)", false, look.text).clicked() {
            self.sheet.toggle();
        }
        // In a narrow window the window's buttons and the one for the language push them aside.
        let corner = if self.has_buttons() { app::BUTTONS + 200.0 } else { 0.0 };
        self.sheet.middle = r.center().x.min(r.right() - corner);
        let tabs = [Tab::Words, Tab::Next, Tab::Talk];
        let chosen = tabs.iter().position(|t| *t == self.sheet.tab).unwrap_or(0);
        let at = (egui::Align2::CENTER_TOP, pos2(self.sheet.middle, r.top() + 12.0));
        if let Some(k) = kit::segments(ui, &look, "tabs", at, &["Lyrics", "Up next", "Comments"], chosen).1 {
            self.sheet.tab = tabs[k];
        }
        if self.sheet.tab == Tab::Words && self.now.deck.lyrics.as_ref().is_some_and(|l| !l.lines.is_empty()) {
            self.translate_button(ui, r);
        }

        let body = Rect::from_min_max(r.min + vec2(40.0, 64.0), pos2(r.right() - 40.0, r.bottom()));
        // The song beside its words, where both have room.
        let side = if r.width() >= 640.0 { (body.width() * 0.36).max(220.0) } else { 0.0 };
        if side > 0.0 {
            self.song_side(ui, Rect::from_min_max(body.min, pos2(body.left() + side, body.bottom() - 130.0)), song);
        }
        let words = body.with_min_x(body.left() + if side > 0.0 { side + 44.0 } else { 0.0 });
        match self.sheet.tab {
            Tab::Words => self.words(ui, words, song),
            Tab::Next => self.up_next(ui, words),
            Tab::Talk => self.comments(ui, words, song),
        }
    }

    /// In the corner: the language the words are in now, or "Translate".
    fn translate_button(&mut self, ui: &Ui, r: Rect) {
        let look = self.look;
        let deck = &self.now.deck;
        let on = deck.translation.is_some();
        let name = match (&deck.translating, &deck.translation) {
            (Translating::Yes(_), _) => "Translating",
            (_, Some(t)) => lyrivo_core::language(&t.lang),
            _ => "Translate",
        }
        .to_owned();
        let wide = kit::icon_button_width(ui, &name);
        // Beside the window's buttons, and not under the tabs in the middle.
        let r = if self.has_buttons() { r.with_max_x(r.right() - app::BUTTONS) } else { r };
        let middle = self.sheet.middle;
        let (anchor, pressed) = if r.right() - middle > wide + 185.0 {
            kit::icon_button(ui, &look, pos2(r.right() - 14.0 - wide, r.top() + 10.0), icons::LANGUAGE, &name, false)
        } else {
            let at = pos2(r.right() - 33.0, r.top() + 31.0);
            (Rect::from_center_size(at, vec2(38.0, 38.0)), kit::round(ui, &look, at, icons::LANGUAGE, "translate", &name, on, look.text).clicked())
        };
        if pressed {
            self.open_menu(Menu::Language, anchor);
        }
    }

    fn song_side(&mut self, ui: &mut Ui, r: Rect, song: &Arc<Track>) {
        let look = self.look;
        let size = match song.title.chars().count() {
            0..=34 => 30.0,
            35..=70 => 23.0,
            _ => 19.0,
        };
        let font = fonts::bold(size);
        let unseen = ui.painter().with_clip_rect(Rect::NOTHING);
        let title = kit::lines(&unseen, pos2(0.0, 0.0), r.width(), 3, &song.title, &font, look.text);
        let under = title + 16.0 + 62.0 + 46.0;
        // A low window keeps the words and gives up some of the picture.
        let cover = r.width().min(360.0).min(r.height() - under).max(0.0);
        let cover = if cover < 90.0 { 0.0 } else { cover };
        let top = r.top() + ((r.height() - cover - under) / 2.0).max(0.0);
        if cover > 0.0 {
            let c = Rect::from_min_size(pos2(r.left(), top), vec2(cover, cover));
            let shadow = egui::epaint::Shadow { offset: [0, 14], blur: 40, spread: 0, color: Color32::from_black_alpha(70) };
            ui.painter().add(shadow.as_shape(c, 22.0));
            self.cover(ui, c, 22.0, song.cover.as_deref());
            self.enlarges(ui, c, 22.0, song.cover.as_deref(), &song.title, &song.artist_names());
        }
        let mut y = kit::lines(ui.painter(), pos2(r.left(), top + cover + 16.0), r.width(), 3, &song.title, &font, look.text) + 16.0;
        self.artists(ui, pos2(r.left(), y), r.width(), &song.artists, 17.0, "sheet's artist");
        y += 27.0;
        if let Some(a) = &song.album {
            kit::icon(ui.painter(), icons::ALBUM, pos2(r.left() + 9.0, y), 17.0, look.sub);
            self.album_link(ui, pos2(r.left() + 25.0, y), r.width() - 25.0, a, 15.0, "sheet's album");
        }
        y += 38.0;
        let rating = self.now.ratings.get(&song.id).copied().unwrap_or_default();
        for (k, (icon, name, what)) in [
            (if rating == Rating::Like { icons::LIKED } else { icons::LIKE }, "Like", Rating::Like),
            (icons::DISLIKE, "Dislike", Rating::Dislike),
        ]
        .into_iter()
        .enumerate()
        {
            let on = rating == what;
            let name = if on { format!("{name}d. Click to take it back") } else { name.to_owned() };
            if kit::round(ui, &look, pos2(r.left() + 19.0 + k as f32 * 44.0, y), icon, ("rate", k), &name, on, look.text).clicked() {
                self.edit(Edit::Rate((**song).clone(), if on { Rating::None } else { what }));
            }
        }
    }

    fn up_next(&mut self, ui: &mut Ui, r: Rect) {
        let next = self.now.deck.next.clone();
        if next.is_empty() {
            self.note(ui, pos2(r.left(), r.top() + 20.0), r.width(), "Nothing comes after this song. Start mix finds more like it.");
            return;
        }
        let mut inner = kit::part(ui, r, "next");
        inner.set_clip_rect(r.expand2(vec2(6.0, 0.0)).intersect(ui.clip_rect()));
        let hidden = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
        egui::ScrollArea::vertical().auto_shrink(false).scroll_bar_visibility(hidden).show(&mut inner, |ui| {
            let at = ui.max_rect().min;
            let bottom = self.rows(ui, at, r.width(), "next", &next, Rows { next: true, ..Default::default() });
            ui.allocate_rect(Rect::from_min_max(at, pos2(r.right(), bottom + 160.0)), Sense::hover());
        });
    }

    // ---- the words

    fn words(&mut self, ui: &mut Ui, view: Rect, song: &Arc<Track>) {
        let look = self.look;
        let deck = self.now.deck.clone();
        let Some(lyrics) = deck.lyrics.filter(|l| !l.lines.is_empty()) else {
            let text = if deck.lyrics_read { "No lyrics for this one. Hum along!" } else { "Looking for the words" };
            kit::lines(ui.painter(), pos2(view.left(), view.top() + view.height() * STAND), view.width(), 3, text, &fonts::semi(22.0), look.sub);
            return;
        };
        let now = ui.input(|i| i.time);
        let translation = deck.translation.clone().filter(|t| t.lines.len() == lyrics.lines.len());
        let before = self.break_up(ui, &lyrics, translation.as_ref(), view.width());
        let Some(broken) = self.sheet.broken.take() else { return };
        let ms = deck.clock.ms() as u32;
        let moving = self.settings.moving && lyrics.timed;
        let last = broken.lines.last().map_or(0.0, |b| b.top);
        let line = if lyrics.timed { sung_line(&lyrics, ms) } else { None };
        let n = line.unwrap_or(0);

        // The mouse over the words moves them, and from then on they do not follow.
        let area = ui.interact(view, ui.scope_id().with("words"), Sense::click_and_drag());
        let wheel = if area.contains_pointer() { ui.input(|i| i.smooth_scroll_delta().y) } else { 0.0 } + area.drag_delta().y;
        let s = &mut self.sheet;
        let follows = lyrics.timed && s.free.is_none();
        let stands = |s: &Sheet, n: usize| s.free.unwrap_or(broken.lines[n].top);
        if s.song != song.id {
            // Another song, or the sheet has just opened: everything is simply there.
            (s.song, s.line, s.free) = (song.id.clone(), n, (!lyrics.timed).then_some(0.0));
            s.way = vec![0.0; broken.lines.len()];
        }
        s.way.resize(broken.lines.len(), 0.0);
        if let Some(old) = before {
            s.turn(now, &old, &broken, n, self.settings.moving);
        }
        if wheel != 0.0 {
            let from = stands(s, s.line);
            s.free = Some((from - wheel).clamp(0.0, last));
            s.way.fill(0.0);
        } else if follows && s.line != n {
            let by = broken.lines[n].top - broken.lines[s.line.min(broken.lines.len() - 1)].top;
            s.travel(now, n, by, view.height(), moving);
        }
        s.line = n;
        let scroll = stands(s, n);
        let settled = now - s.since > MOVE + AFTER * 14.0 || s.way.iter().all(|w| *w == 0.0);
        if s.turned.as_ref().is_some_and(|t| now - t.since > TURN + TURN_AFTER * 9.0) {
            s.turned = None;
        }
        if !settled || s.turned.is_some() {
            ui.ctx().request_repaint();
        }

        let mut seek = None;
        let origin = view.top() + view.height() * STAND - scroll;
        let mask = Mask { view };
        for (k, b) in broken.lines.iter().enumerate() {
            let y = origin + b.top + self.sheet.shift(k, now);
            let place = Rect::from_min_size(pos2(view.left(), y), vec2(view.width(), b.height));
            let (way, new) = self.sheet.ways(k, n, now, b, view);
            // A line that is all behind the bar is not worth a letter.
            if place.bottom().max(place.bottom() + way.by.y) < view.top() || place.top().min(place.top() + way.by.y) > view.top() + view.height() * Mask::GONE {
                continue;
            }
            let id = ui.scope_id().with(("line", &song.id, k));
            let on = line == Some(k);
            let lit = if moving { ui.ctx().animate_bool_with_time(id, on, 0.35) } else { on as u8 as f32 };
            let mut over = false;
            if lyrics.timed {
                let press = ui.interact(place.intersect(view), id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let text = lyrics.lines[k].text.clone();
                press.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &text));
                over = press.hovered();
                kit::focus(ui, &look, &press, 8.0);
                if press.clicked() {
                    seek = Some(lyrics.lines[k].start_ms);
                }
                if press.secondary_clicked() {
                    let at = press.interact_pointer_pos().unwrap_or(place.center());
                    self.open_menu(Menu::Share(song.clone(), Some(k)), Rect::from_min_size(at, egui::Vec2::ZERO));
                }
            }
            let l = &lyrics.lines[k];
            let sung = (on && moving).then(|| (ms.saturating_sub(l.start_ms) as f32 / ((l.end_ms - l.start_ms).max(1) as f32 * SUNG)).min(1.0));
            let far = k.abs_diff(n).min(5) as f32;
            let soft = if moving && self.sheet.free.is_none() && !over { far * 0.42 * (1.0 - lit) } else { 0.0 };
            let ink = Ink { grown: if moving { lit } else { 0.0 }, lit: if !lyrics.timed || over { lit.max(0.8) } else { lit }, sung, soft };
            // The one that is sung is cut out by itself: its light then draws nothing else again.
            let seen = view.expand2(vec2(40.0, 0.0)).intersect(ui.clip_rect());
            let alone = on && self.sheet.turned.is_none();
            let p = ui.painter().with_clip_rect(if alone { place.expand2(vec2(40.0, 6.0)).intersect(seen) } else { seen });
            draw(&p, &look, (&b.original, b.right), place, &ink, &mask, way);
            if let Some(t) = &b.translated {
                // Nobody sings it word by word: it lights up as a whole.
                draw(&p, &look, (t, b.right), place, &Ink { sung: None, ..ink }, &mask, new);
            }
        }
        let from = match (lyrics.from, lyrics.timed) {
            (LyricsFrom::YouTube, true) => "Lyrics from YouTube Music",
            (LyricsFrom::Lrclib, true) => "Lyrics from LRCLIB",
            (LyricsFrom::YouTube, false) => "Lyrics from YouTube Music, without the times they are sung at",
            (LyricsFrom::Lrclib, false) => "Lyrics from LRCLIB, without the times they are sung at",
        };
        let from = if translation.is_some() { format!("{from}. Translated by Google") } else { from.to_owned() };
        let end = origin + broken.lines.last().map_or(0.0, |b| b.top + b.height) + 34.0;
        if end < view.top() + view.height() * 0.8 {
            kit::line(ui.painter(), pos2(view.left(), end), view.width(), &from, fonts::body(12.5), look.sub);
        }

        if let Some(ms) = seek {
            self.ask(Command::Play(Order::Seek(ms as u64)));
            self.follow_again(now, &broken, n, view.height(), moving);
        }
        if let Translating::Failed(lang) = &deck.translating {
            let again = "Google did not answer. Try again";
            let wide = kit::icon_button_width(ui, again);
            if kit::icon_button(ui, &look, pos2(view.right() - wide, view.bottom() - 188.0), icons::LANGUAGE, again, true).1 {
                self.ask(Command::Translate(Some(lang.clone())));
            }
        } else if lyrics.timed && self.sheet.free.is_some() {
            let wide = kit::icon_button_width(ui, "Back to the song");
            if kit::icon_button(ui, &look, pos2(view.right() - wide, view.bottom() - 188.0), icons::WORDS, "Back to the song", true).1 {
                self.follow_again(now, &broken, n, view.height(), moving);
            }
        }
        if deck.going == Going::Yes && lyrics.timed {
            let l = &lyrics.lines[n];
            let singing = moving && line.is_some() && ms < l.start_ms + ((l.end_ms - l.start_ms) as f32 * SUNG) as u32;
            // At rest nothing is drawn until the next line begins.
            let next = lyrics.lines.iter().map(|l| l.start_ms).find(|t| *t > ms);
            let wait = if singing { Some(20) } else { next.map(|t| (t - ms).max(10)) };
            if let Some(w) = wait {
                ui.ctx().request_repaint_after(Duration::from_millis(w as u64));
            }
        }
        self.sheet.broken = Some(broken);
    }

    fn follow_again(&mut self, now: f64, broken: &Broken, n: usize, height: f32, moving: bool) {
        if let Some(from) = self.sheet.free.take() {
            self.sheet.travel(now, n, broken.lines[n].top - from, height, moving);
        }
    }

    /// Breaks the words into rows, once for each song, width and language. It gives what was
    /// there before when only the language is new.
    fn break_up(&mut self, ui: &Ui, lyrics: &Arc<Lyrics>, translation: Option<&Arc<Translation>>, width: f32) -> Option<Broken> {
        let size = if !lyrics.timed { 21.0 } else if width < 420.0 { 24.0 } else { 30.0 };
        // Grown, the longest row still has to fit.
        let room = width / GROWN;
        let measure = |s: &str, size: f32| ui.painter().layout_no_wrap(kit::visual(s).into_owned(), fonts::semi(size), Color32::WHITE).size();
        // The system's fonts come a moment after the start, and with them other widths.
        let letters: f32 = lyrics.lines.iter().map(|l| &l.text).chain(translation.iter().flat_map(|t| &t.lines)).map(|l| measure(l, size).x).sum();
        let original_large = self.settings.original_large && translation.is_some();
        let from = From { lyrics: Arc::as_ptr(lyrics) as usize, width: width as u32, letters: letters as u32, translation: translation.map(|t| Arc::as_ptr(t) as usize), original_large };
        if self.sheet.broken.as_ref().is_some_and(|b| b.from == from) {
            return None;
        }
        let old = self.sheet.broken.take();
        let piece = |text: &str, top: f32, second: bool| {
            let size = if second { (size * SECOND).round() } else { size };
            let row = measure("X", size).y;
            let rows = balanced_rows(text, room, |s| measure(s, size).x);
            let wide = rows.iter().map(|r| measure(r, size).x).fold(0.0, f32::max);
            Piece { height: rows.len() as f32 * row, rows, size, top, wide, rtl: kit::from_right(text), second }
        };
        let (pad, verse) = if lyrics.timed { (9.0, 28.0) } else { (3.0, 20.0) };
        let mut top = 0.0;
        let mut lines = vec![];
        for (k, l) in lyrics.lines.iter().enumerate() {
            if l.verse && k > 0 {
                top += verse;
            }
            let other = translation.map(|t| t.lines[k].as_str()).filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case(&l.text));
            let large = if original_large { &l.text } else { other.unwrap_or(&l.text) };
            let first = piece(large, pad, false);
            let second = other.map(|o| piece(if original_large { o } else { &l.text }, first.top + first.height + 3.0, true));
            // Pairs stand a little further apart than lines alone.
            let height = second.as_ref().map_or(first.top + first.height, |s| s.top + s.height + 3.0) + pad;
            let right = first.rtl;
            let (original, translated) = match second {
                Some(s) if original_large => (first, Some(s)),
                Some(s) => (s, Some(first)),
                None => (first, None),
            };
            lines.push(Block { original, translated, top, height, right });
            top += height;
        }
        self.sheet.broken = Some(Broken { from, lines });
        old.filter(|b| (b.from.lyrics, b.from.width) == (from.lyrics, from.width) && (b.from.translation, b.from.original_large) != (from.translation, from.original_large))
    }
}

impl Sheet {
    /// Sends every line on its way to where it stands once `n` is sung.
    fn travel(&mut self, now: f64, n: usize, by: f32, height: f32, moving: bool) {
        // After a jump in the song, the way is no longer than what can be seen of it.
        let by = by.clamp(-height * 0.6, height * 0.6);
        let left: Vec<f32> = (0..self.way.len()).map(|k| self.shift(k, now)).collect();
        for (way, left) in self.way.iter_mut().zip(left) {
            *way = if moving { left + by } else { 0.0 };
        }
        (self.since, self.line) = (now, n);
    }

    /// The words have another look now. The line that is sung stays where it is, or, where
    /// somebody scrolled, the one at that height.
    fn turn(&mut self, now: f64, old: &Broken, new: &Broken, n: usize, moving: bool) {
        self.way.fill(0.0);
        let from = self.free.unwrap_or(old.lines[n].top);
        let to = match self.free {
            None => new.lines[n].top,
            Some(at) => {
                let k = old.lines.partition_point(|b| b.top <= at).saturating_sub(1);
                let (a, b) = (&old.lines[k], &new.lines[k]);
                let to = b.top + (at - a.top) / a.height.max(1.0) * b.height;
                self.free = Some(to);
                to
            }
        };
        let by = old.lines.iter().zip(&new.lines).map(|(a, b)| (a.top + a.original.top - from) - (b.top + b.original.top - to)).collect();
        self.turned = moving.then(|| Turned {
            since: now,
            by,
            size: old.lines.iter().map(|b| b.original.size).collect(),
            right: old.lines.iter().map(|b| b.right).collect(),
        });
    }

    /// Where line `k`'s original still is on its way to its place, and its translation.
    fn ways(&self, k: usize, n: usize, now: f64, b: &Block, view: Rect) -> (Way, Way) {
        let Some(t) = &self.turned else { return (Way::THERE, Way::THERE) };
        let gone = now - t.since - k.abs_diff(n).min(8) as f64 * TURN_AFTER;
        let e = spring((gone / TURN).clamp(0.0, 1.0) as f32);
        let was = t.size[k] / b.original.size;
        // From one side to the other: its near edge goes there.
        let across = match (t.right[k], b.right) {
            (false, true) => b.original.wide * was - view.width(),
            (true, false) => view.width() - b.original.wide * was,
            _ => 0.0,
        };
        let new = egui::emath::easing::cubic_out(((gone - 0.09) / 0.38).clamp(0.0, 1.0) as f32);
        (
            Way { scale: was + (1.0 - was) * e, by: vec2(across, t.by[k]) * (1.0 - e), seen: 1.0 },
            Way { scale: 1.0, by: vec2(0.0, 12.0 * (1.0 - new)), seen: new },
        )
    }

    /// How far line `k` still is from its place.
    fn shift(&self, k: usize, now: f64) -> f32 {
        let way = self.way.get(k).copied().unwrap_or(0.0);
        if way == 0.0 {
            return 0.0;
        }
        // One after another, from the line above the one that is sung.
        let late = (k + 1).saturating_sub(self.line).min(12) as f64 * AFTER;
        way * (1.0 - spring(((now - self.since - late) / MOVE).clamp(0.0, 1.0) as f32))
    }
}

/// The line that is sung at `ms`, or was last. `None` before the first.
pub fn sung_line(l: &Lyrics, ms: u32) -> Option<usize> {
    l.lines.partition_point(|l| l.start_ms <= ms).checked_sub(1)
}

/// Out fast, a little too far, and back: the curve (.22, 1.25, .36, 1) of the design.
fn spring(x: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let bezier = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..14 {
        let mid = (low + high) / 2.0;
        if bezier(mid, 0.22, 0.36) < x { low = mid } else { high = mid }
    }
    bezier((low + high) / 2.0, 1.25, 1.0)
}

/// Words put into rows as long as they fit.
pub fn broken_rows(text: &str, fits: impl Fn(&str) -> bool) -> Vec<String> {
    let mut rows: Vec<String> = vec![];
    for word in text.split_whitespace() {
        match rows.last_mut() {
            Some(r) if fits(&format!("{r} {word}")) => {
                r.push(' ');
                r.push_str(word);
            }
            _ => rows.push(word.to_owned()),
        }
    }
    rows
}

/// The same number of rows, about as long as each other: no word stands alone in the last one.
pub fn balanced_rows(text: &str, room: f32, wide: impl Fn(&str) -> f32) -> Vec<String> {
    let mut rows = broken_rows(text, |s| wide(s) <= room);
    if rows.len() < 2 {
        return rows;
    }
    let (mut low, mut high) = (0.0, room);
    for _ in 0..6 {
        let mid = (low + high) / 2.0;
        let tried = broken_rows(text, |s| wide(s) <= mid);
        // One long word may be wider than that.
        if tried.len() == rows.len() && tried.iter().all(|r| wide(r) <= mid) {
            (rows, high) = (tried, mid);
        } else {
            low = mid;
        }
    }
    rows
}

/// The words fade out at the top, and before they reach the bar.
struct Mask {
    view: Rect,
}

impl Mask {
    const GONE: f32 = 0.84;

    fn at(&self, y: f32) -> f32 {
        let y = (y - self.view.top()) / self.view.height();
        (y / 0.12).clamp(0.0, 1.0) * ((Self::GONE - y) / (Self::GONE - 0.66)).clamp(0.0, 1.0)
    }
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One text of a line, letter by letter: lit up to where it is sung, the word being sung
/// a little higher, and everything of it faded by the mask.
fn draw(p: &Painter, look: &Look, (b, right): (&Piece, bool), line: Rect, ink: &Ink, mask: &Mask, way: Way) {
    const EDGE: f32 = 14.0;
    let lift_by = b.size * 0.1;
    let grown = 1.0 + (GROWN - 1.0) * smooth(0.0, 1.0, ink.grown);
    let anchor = if right { line.right_center() } else { line.left_center() };
    let place = Rect::from_min_size(pos2(line.left(), line.top() + b.top), vec2(line.width(), b.height));
    let corner = if right { place.right_top() } else { place.left_top() };
    // Small letters need more light to be read.
    let waiting = if b.second { 0.66 } else { 0.58 };
    let bright = |lit: f32| waiting + (1.0 - waiting) * lit;
    let letters: usize = b.rows.iter().map(|r| r.chars().count()).sum();
    let height = place.height() / b.rows.len().max(1) as f32;
    let mut before = 0;
    for (k, row) in b.rows.iter().enumerate() {
        let g = p.layout_no_wrap(kit::visual(row).into_owned(), fonts::semi(b.size), Color32::WHITE);
        let wide = g.size().x;
        let count = row.chars().count();
        // How far into this row the voice is, in points from where it starts.
        let front = ink.sung.map(|s| ((s * letters as f32 - before as f32) / count.max(1) as f32).clamp(0.0, 1.05) * (wide + EDGE));
        before += count;
        let y = place.top() + (k as f32 + 0.5) * height - g.size().y / 2.0;
        let left = if right { place.right() - wide } else { place.left() };
        let words = word_spans(&g);
        let mut out = Arc::unwrap_or_clone(g);
        for r in &mut out.rows {
            let shift = r.pos;
            let row = Arc::make_mut(&mut r.row);
            for v in &mut row.visuals.mesh.vertices {
                let x = shift.x + v.pos.x;
                let along = |x: f32| if b.rtl { wide - x } else { x };
                let mut lit = ink.lit;
                let mut lift = 0.0;
                if let Some(front) = front {
                    // What is not sung yet is quieter than the lines around it.
                    let sung = ((front - along(x)) / EDGE).clamp(0.0, 1.0);
                    lit = sung * ink.lit - (1.0 - sung) * 0.48 * ink.lit;
                    if let Some((a, z)) = words.iter().find(|w| x >= w.0 - 1.0 && x <= w.1 + 1.0) {
                        let (from, to) = if b.rtl { (wide - z, wide - a) } else { (*a, *z) };
                        let part = (front - from) / (to - from).max(1.0);
                        lift = lift_by * smooth(0.0, 0.3, part) * (1.0 - smooth(1.0, 1.7, part));
                    }
                }
                let at = pos2(left + x, y + shift.y + v.pos.y - lift);
                let at = anchor + (at - anchor) * grown;
                let at = corner + (at - corner) * way.scale + way.by;
                v.pos = pos2(at.x - left - shift.x, at.y - y - shift.y);
                v.color = v.color.gamma_multiply((bright(lit) * mask.at(at.y) * way.seen).clamp(0.0, 1.0));
            }
            row.visuals.mesh_bounds = row.visuals.mesh_bounds.expand2(vec2(wide * 0.1 + 4.0 + way.by.x.abs(), 12.0 + way.by.y.abs()));
        }
        paint(p, pos2(left, y), out, look.text, ink.soft);
    }
}

/// The letters in one color, or several times around their place, which looks out of focus.
fn paint(p: &Painter, at: Pos2, mut g: egui::Galley, color: Color32, soft: f32) {
    const AROUND: usize = 6;
    let tinted = |share: f32, g: &mut egui::Galley| {
        for r in &mut g.rows {
            for v in &mut Arc::make_mut(&mut r.row).visuals.mesh.vertices {
                // They were laid out in white: what is left is how much of each is seen.
                v.color = color.gamma_multiply(v.color.a() as f32 / 255.0 * share);
            }
        }
    };
    if soft < 0.2 {
        tinted(1.0, &mut g);
        p.galley(at, g.into(), color);
        return;
    }
    // Seven thin pictures lie over each other as strong as one.
    tinted(1.35 / (AROUND + 1) as f32, &mut g);
    let g = Arc::new(g);
    p.galley(at, g.clone(), color);
    for k in 0..AROUND {
        let to = egui::Vec2::angled(std::f32::consts::TAU * k as f32 / AROUND as f32) * soft;
        p.galley(at + to, g.clone(), color);
    }
}

/// Where each word begins and ends in a row, in points.
fn word_spans(g: &egui::Galley) -> Vec<(f32, f32)> {
    let mut all: Vec<(f32, f32)> = vec![];
    let mut open = false;
    for r in &g.rows {
        for c in &r.row.glyphs {
            if c.chr.is_whitespace() {
                open = false;
                continue;
            }
            let (a, z) = (r.pos.x + c.pos.x, r.pos.x + c.pos.x + c.advance_width);
            match all.last_mut().filter(|_| open) {
                Some(w) => *w = (w.0.min(a), w.1.max(z)),
                None => all.push((a, z)),
            }
            open = true;
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::Line;

    #[test]
    fn the_line_that_is_sung_is_found() {
        let line = |s: u32| Line { start_ms: s, end_ms: s + 500, text: "x".into(), verse: false };
        let l = Lyrics { lines: vec![line(1000), line(2000), line(9000)], timed: true, from: LyricsFrom::Lrclib };
        assert_eq!([0, 999, 1000, 1999, 5000, 99_000].map(|ms| sung_line(&l, ms)), [None, None, Some(0), Some(0), Some(1), Some(2)]);
    }

    #[test]
    fn a_line_goes_a_little_too_far_and_comes_back() {
        assert_eq!((spring(0.0), spring(1.0)), (0.0, 1.0));
        let most = (0..100).map(|k| spring(k as f32 / 100.0)).fold(0.0, f32::max);
        assert!((1.0..1.1).contains(&most), "{most}");
    }

    #[test]
    fn long_lines_break_between_words() {
        assert_eq!(broken_rows("one two  three four", |s| s.len() <= 9), ["one two", "three", "four"]);
        assert_eq!(broken_rows("unbreakable", |_| false), ["unbreakable"]);
        assert!(broken_rows("  ", |_| true).is_empty());
        let wide = |s: &str| s.len() as f32;
        assert_eq!(balanced_rows("one two three four five", 20.0, wide), ["one two three", "four five"]);
        assert_eq!(balanced_rows("a unbreakable", 11.0, wide), ["a", "unbreakable"]);
        assert_eq!(balanced_rows("one", 20.0, wide), ["one"]);
    }

    #[test]
    fn a_line_keeps_its_height_when_the_language_changes() {
        let piece = |top: f32, size: f32| Piece { rows: vec![], size, top, height: size, wide: 50.0, rtl: false, second: size < 30.0 };
        let block = |k: usize, high: f32, at: f32, right: bool| Block { original: piece(at, if at > 9.0 { 18.0 } else { 30.0 }), translated: None, top: k as f32 * high, height: high, right };
        let from = From { lyrics: 1, width: 300, letters: 0, translation: None, original_large: false };
        let old = Broken { from, lines: (0..5).map(|k| block(k, 50.0, 9.0, false)).collect() };
        let new = Broken { from, lines: (0..5).map(|k| block(k, 80.0, 45.0, true)).collect() };
        let view = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 400.0));
        let mut s = Sheet { way: vec![7.0; 5], ..Default::default() };
        s.turn(1.0, &old, &new, 2, true);
        assert_eq!(s.turned.as_ref().unwrap().by, [24.0, -6.0, -36.0, -66.0, -96.0]);
        let (way, translated) = s.ways(2, 2, 1.0, &new.lines[2], view);
        // Its left edge begins where it was: at the left, as large as before.
        assert_eq!((way.scale, translated.seen), (30.0 / 18.0, 0.0));
        assert!((300.0 - 50.0 * way.scale + way.by.x).abs() < 0.01);
        let (way, translated) = s.ways(2, 2, 3.0, &new.lines[2], view);
        assert_eq!((way.scale, way.by, translated.seen), (1.0, vec2(0.0, 0.0), 1.0));
        // Scrolled to the middle of a line: it stays in the middle of that line.
        s.free = Some(125.0);
        s.turn(5.0, &old, &new, 0, false);
        assert_eq!((s.free, s.turned.is_none()), (Some(200.0), true));
    }

    #[test]
    fn lines_on_their_way_arrive() {
        let mut s = Sheet { way: vec![0.0; 5], ..Default::default() };
        s.travel(10.0, 2, 50.0, 1000.0, true);
        assert_eq!(s.shift(1, 10.0), 50.0);
        // Another one before they are there: from where they are.
        let there = s.shift(4, 10.2);
        s.travel(10.2, 3, 50.0, 1000.0, true);
        assert!((s.shift(4, 10.2) - there - 50.0).abs() < 0.01);
        assert_eq!(s.shift(4, 12.0), 0.0);
        s.travel(12.0, 4, 50.0, 1000.0, false);
        assert_eq!(s.shift(4, 12.0), 0.0);
    }
}
