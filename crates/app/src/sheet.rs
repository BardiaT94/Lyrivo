//! The song that is on, over the page: its words, which light up as they are sung, and what
//! comes next. It lies in the page's own glass, so an open sheet costs no second one.

use std::sync::Arc;
use std::time::Duration;

use egui::{Color32, Key, Modifiers, Painter, Pos2, Rect, Sense, Ui, pos2, vec2};
use model::{Lyrics, LyricsFrom, Rating, Track};

use crate::app::App;
use crate::backend::Command;
use crate::deck::{Going, Order};
use crate::edits::Edit;
use crate::rows::Rows;
use crate::theme::Look;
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Words,
    Next,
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
}

impl Sheet {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.no_window();
    }

    /// Its times are those of a window.
    pub fn no_window(&mut self) {
        (self.free, self.song, self.broken) = (None, String::new(), None);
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
    /// What it was made from.
    from: (usize, u32, u32),
    lines: Vec<Block>,
    size: f32,
}

struct Block {
    rows: Vec<String>,
    /// From the top of the first line.
    top: f32,
    height: f32,
    right: bool,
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
        if open && self.menu.is_none() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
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
        if kit::round(ui, &look, pos2(r.left() + 33.0, r.top() + 31.0), icons::DOWN, "close", "Back (Esc)", false, look.text).clicked() {
            self.sheet.toggle();
        }
        let tabs = [Tab::Words, Tab::Next];
        let chosen = tabs.iter().position(|t| *t == self.sheet.tab).unwrap_or(0);
        let at = (egui::Align2::CENTER_TOP, pos2(r.center().x, r.top() + 12.0));
        if let Some(k) = kit::segments(ui, &look, "tabs", at, &["Lyrics", "Up next"], chosen).1 {
            self.sheet.tab = tabs[k];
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
            let text = if deck.lyrics_read { "Nobody has written down the words of this song yet." } else { "Looking for the words" };
            kit::lines(ui.painter(), pos2(view.left(), view.top() + view.height() * STAND), view.width(), 3, text, &fonts::semi(22.0), look.sub);
            return;
        };
        let now = ui.input(|i| i.time);
        self.break_up(ui, &lyrics, view.width());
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
        if !settled {
            ui.ctx().request_repaint();
        }

        let mut seek = None;
        let origin = view.top() + view.height() * STAND - scroll;
        let mask = Mask { view };
        for (k, b) in broken.lines.iter().enumerate() {
            let y = origin + b.top + self.sheet.shift(k, now);
            let place = Rect::from_min_size(pos2(view.left(), y), vec2(view.width(), b.height));
            // A line that is all behind the bar is not worth a letter.
            if place.bottom() < view.top() || place.top() > view.top() + view.height() * Mask::GONE {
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
            }
            let l = &lyrics.lines[k];
            let sung = (on && moving).then(|| (ms.saturating_sub(l.start_ms) as f32 / ((l.end_ms - l.start_ms).max(1) as f32 * SUNG)).min(1.0));
            let far = k.abs_diff(n).min(5) as f32;
            let soft = if moving && self.sheet.free.is_none() && !over { far * 0.42 * (1.0 - lit) } else { 0.0 };
            let ink = Ink { grown: if moving { lit } else { 0.0 }, lit: if !lyrics.timed || over { lit.max(0.8) } else { lit }, sung, soft };
            // The one that is sung is cut out by itself: its light then draws nothing else again.
            let seen = view.expand2(vec2(40.0, 0.0)).intersect(ui.clip_rect());
            let p = ui.painter().with_clip_rect(if on { place.expand2(vec2(40.0, 6.0)).intersect(seen) } else { seen });
            draw(&p, &look, b, place, broken.size, &ink, &mask);
        }
        let from = match (lyrics.from, lyrics.timed) {
            (LyricsFrom::YouTube, true) => "Lyrics from YouTube Music",
            (LyricsFrom::Lrclib, true) => "Lyrics from LRCLIB",
            (LyricsFrom::YouTube, false) => "Lyrics from YouTube Music, without the times they are sung at",
            (LyricsFrom::Lrclib, false) => "Lyrics from LRCLIB, without the times they are sung at",
        };
        let end = origin + broken.lines.last().map_or(0.0, |b| b.top + b.height) + 34.0;
        if end < view.top() + view.height() * 0.8 {
            kit::line(ui.painter(), pos2(view.left(), end), view.width(), from, fonts::body(12.5), look.sub);
        }

        if let Some(ms) = seek {
            self.ask(Command::Play(Order::Seek(ms as u64)));
            self.follow_again(now, &broken, n, view.height(), moving);
        }
        if lyrics.timed && self.sheet.free.is_some() {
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

    /// Breaks the words into rows, once for each song and width.
    fn break_up(&mut self, ui: &Ui, lyrics: &Arc<Lyrics>, width: f32) {
        let size = if !lyrics.timed { 21.0 } else if width < 420.0 { 24.0 } else { 30.0 };
        let font = fonts::semi(size);
        // Grown, the longest row still has to fit.
        let room = width / GROWN;
        let measure = |s: &str| ui.painter().layout_no_wrap(kit::visual(s).into_owned(), font.clone(), Color32::WHITE).size();
        // The system's fonts come a moment after the start, and with them other widths.
        let all: f32 = lyrics.lines.iter().map(|l| measure(&l.text).x).sum();
        let from = (Arc::as_ptr(lyrics) as usize, width as u32, all as u32);
        if self.sheet.broken.as_ref().is_some_and(|b| b.from == from) {
            return;
        }
        let row = measure("X").y;
        let (pad, verse) = if lyrics.timed { (9.0, 28.0) } else { (3.0, 20.0) };
        let mut top = 0.0;
        let mut lines = vec![];
        for (k, l) in lyrics.lines.iter().enumerate() {
            let rows = broken_rows(&l.text, |s| measure(s).x <= room);
            if l.verse && k > 0 {
                top += verse;
            }
            let height = rows.len() as f32 * row + 2.0 * pad;
            lines.push(Block { rows, top, height, right: kit::from_right(&l.text) });
            top += height;
        }
        self.sheet.broken = Some(Broken { from, lines, size });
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
fn sung_line(l: &Lyrics, ms: u32) -> Option<usize> {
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
fn broken_rows(text: &str, fits: impl Fn(&str) -> bool) -> Vec<String> {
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

/// One line of the song, letter by letter: lit up to where it is sung, the word being sung
/// a little higher, and everything of it faded by the mask.
fn draw(p: &Painter, look: &Look, b: &Block, place: Rect, size: f32, ink: &Ink, mask: &Mask) {
    const EDGE: f32 = 14.0;
    const LIFT: f32 = 3.0;
    let grown = 1.0 + (GROWN - 1.0) * smooth(0.0, 1.0, ink.grown);
    let anchor = if b.right { place.right_center() } else { place.left_center() };
    let waiting = 0.58;
    let bright = |lit: f32| waiting + (1.0 - waiting) * lit;
    let letters: usize = b.rows.iter().map(|r| r.chars().count()).sum();
    let height = place.height() / b.rows.len().max(1) as f32;
    let mut before = 0;
    for (k, row) in b.rows.iter().enumerate() {
        let g = p.layout_no_wrap(kit::visual(row).into_owned(), fonts::semi(size), Color32::WHITE);
        let wide = g.size().x;
        let count = row.chars().count();
        // How far into this row the voice is, in points from where it starts.
        let front = ink.sung.map(|s| ((s * letters as f32 - before as f32) / count.max(1) as f32).clamp(0.0, 1.05) * (wide + EDGE));
        before += count;
        let y = place.top() + (k as f32 + 0.5) * height - g.size().y / 2.0;
        let left = if b.right { place.right() - wide } else { place.left() };
        let words = word_spans(&g);
        let mut out = Arc::unwrap_or_clone(g);
        for r in &mut out.rows {
            let shift = r.pos;
            let row = Arc::make_mut(&mut r.row);
            for v in &mut row.visuals.mesh.vertices {
                let x = shift.x + v.pos.x;
                let along = |x: f32| if b.right { wide - x } else { x };
                let mut lit = ink.lit;
                let mut lift = 0.0;
                if let Some(front) = front {
                    // What is not sung yet is quieter than the lines around it.
                    let sung = ((front - along(x)) / EDGE).clamp(0.0, 1.0);
                    lit = sung * ink.lit - (1.0 - sung) * 0.48 * ink.lit;
                    if let Some((a, z)) = words.iter().find(|w| x >= w.0 - 1.0 && x <= w.1 + 1.0) {
                        let (from, to) = if b.right { (wide - z, wide - a) } else { (*a, *z) };
                        let part = (front - from) / (to - from).max(1.0);
                        lift = LIFT * smooth(0.0, 0.3, part) * (1.0 - smooth(1.0, 1.7, part));
                    }
                }
                let at = pos2(left + x, y + shift.y + v.pos.y - lift);
                let at = anchor + (at - anchor) * grown;
                v.pos = pos2(at.x - left - shift.x, at.y - y - shift.y);
                v.color = v.color.gamma_multiply((bright(lit) * mask.at(at.y)).clamp(0.0, 1.0));
            }
            row.visuals.mesh_bounds = row.visuals.mesh_bounds.expand2(vec2(wide * 0.1 + 4.0, 12.0));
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
