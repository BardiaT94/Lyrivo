//! The search: the library's own songs while somebody types, then YouTube Music and what
//! people uploaded. Words for a mood work as well as names.

use std::sync::Arc;

use egui::{Id, Key, Pos2, Rect, Ui, pos2, vec2};
use model::{Card, Kind};

use crate::app::{App, Page};
use crate::backend::{Command, Reading};
use crate::icons;
use crate::pages::{More, by_name};
use crate::rows::Rows;
use crate::{fonts, kit};

const HINT: &str = "A song, an artist, a line, or a mood";
/// YouTube is asked once nobody typed for this many seconds: a request for every letter
/// would soon look like a robot's.
const PAUSE: f64 = 0.7;
const FEW: usize = 5;

const FEELINGS: [&str; 6] = ["Calm, no words, for studying", "80s pop", "Metal", "ویگن و آهنگ‌های قدیمی", "For a night drive", "Something to sleep to"];
const MOODS: [&str; 12] = ["Focus", "Chill", "Commute", "Party", "Romance", "Sad", "Workout", "Jazz", "Classical", "Decades", "Hip-hop", "Folk"];

/// What stands in the field.
#[derive(Default)]
pub struct Typed {
    pub text: String,
    /// When it changed last, while YouTube has not been asked for it.
    since: Option<f64>,
    /// A mood was picked: playlists come first.
    mood: bool,
    all_own: bool,
    pub focus: bool,
}

impl Typed {
    /// Its time is that of a window.
    pub fn no_window(&mut self) {
        self.since = None;
    }
}

impl App {
    /// Opens the search with these words in it.
    pub fn search_for(&mut self, words: &str) {
        self.search = Typed { text: words.to_owned(), ..Default::default() };
        self.ask(Command::Look(words.to_owned()));
        self.ask(Command::Search(words.to_owned()));
        self.go(Page::Search);
        self.search.focus = false;
    }

    pub fn search_page(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let look = self.look;
        let now = ui.input(|i| i.time);
        if std::mem::take(&mut self.search.focus) {
            ui.memory_mut(|m| m.request_focus(Id::unique(HINT)));
        }
        let field = Rect::from_min_size(at, vec2(width, 54.0));
        let mut text = std::mem::take(&mut self.search.text);
        let changed = kit::field(ui, &look, field, icons::SEARCH, HINT, &mut text);
        self.search.text = text;
        if changed {
            (self.search.since, self.search.mood, self.search.all_own) = (Some(now), false, false);
            self.ask(Command::Look(self.search.text.clone()));
        }
        let words = self.search.text.trim().to_owned();
        if let Some(since) = self.search.since {
            let left = since + PAUSE - now;
            if words.chars().count() < 2 && !ui.input(|i| i.key_pressed(Key::Enter)) {
                self.search.since = None;
            } else if left <= 0.0 || ui.input(|i| i.key_pressed(Key::Enter)) {
                self.search.since = None;
                self.ask(Command::Search(words.clone()));
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
        }
        let below = pos2(at.x, field.bottom());
        if words.is_empty() { self.suggestions(ui, below, width) } else { self.results(ui, below, width, &words) }
    }

    fn suggestions(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let mut y = at.y;
        let mut picked = None;
        for (name, all) in [("Say what you feel like", &FEELINGS[..]), ("Or pick one", &MOODS[..])] {
            let mut spot = pos2(at.x, self.heading(ui, pos2(at.x, y), width, name));
            for words in all {
                let wide = kit::chip_size(ui, words).x;
                if spot.x > at.x && spot.x + wide > at.x + width {
                    spot = pos2(at.x, spot.y + 46.0);
                }
                let (_, clicked) = kit::chip(ui, &self.look, spot, None, words);
                spot.x += wide + 8.0;
                if clicked {
                    picked = Some(if all.len() == MOODS.len() { format!("{words} music") } else { (*words).to_owned() });
                }
            }
            y = spot.y + 38.0;
        }
        if let Some(words) = picked {
            self.search_for(&words);
            self.search.mood = true;
        }
        y
    }

    fn results(&mut self, ui: &mut Ui, at: Pos2, width: f32, words: &str) -> f32 {
        let look = self.now.look.clone();
        let found = look.found.it.clone();
        // What belongs to other words is only left standing while the new ones are asked.
        let current = look.asked == words;
        let mood = self.search.mood || found.as_ref().is_some_and(|f| current && !by_name(words, f));
        let mut y = at.y;

        if let Some(best) = found.as_ref().and_then(|f| f.best.as_ref()).filter(|b| b.kind == Kind::Artist && !mood) {
            self.best(ui, Rect::from_min_size(pos2(at.x, y + 18.0), vec2(width, 78.0)), best);
            y += 96.0;
        }

        if !look.own.is_empty() {
            let more = look.own.len() > FEW && !self.search.all_own;
            let top = pos2(at.x, y);
            let top = if more {
                let (top, all) = self.heading_with(ui, top, width, "In your playlists", &format!("All {}", look.own.len()));
                self.search.all_own |= all;
                top
            } else {
                self.heading(ui, top, width, "In your playlists")
            };
            y = self.rows(ui, pos2(at.x, top), width, "own", &look.own, Rows { most: if more { FEW } else { usize::MAX }, ..Default::default() });
        } else if look.words.trim() == words && !mood && !self.now.lists.is_empty() {
            y = self.note(ui, pos2(at.x, y + 24.0), width, &format!("Nothing in your playlists has “{words}” in it."));
        }

        let Some(found) = found else {
            return match &look.found.reading {
                Reading::Failed(why) => self.trouble(ui, pos2(at.x, y + 24.0), width, why, Command::Search(words.to_owned())),
                _ => self.note(ui, pos2(at.x, y + 24.0), width, "Searching YouTube Music"),
            };
        };
        if mood && !found.playlists.is_empty() {
            y = self.strip(ui, pos2(at.x, y), width, "Ready to play", &found.playlists);
        }
        let songs = if mood { "Songs like that" } else { "On YouTube Music" };
        for (name, list, all, what) in [(songs, &found.songs, look.all_songs, More::Songs), ("YouTube videos", &found.videos, look.all_videos, More::Videos)] {
            if list.is_empty() {
                continue;
            }
            let top = pos2(at.x, y);
            let top = if all {
                self.heading(ui, top, width, name)
            } else {
                let (top, more) = self.heading_with(ui, top, width, name, "More");
                if more {
                    self.ask(Command::More(what));
                }
                top
            };
            let list = Arc::new(list.clone());
            y = self.rows(ui, pos2(at.x, top), width, name, &list, Rows { most: if all { usize::MAX } else { FEW }, ..Default::default() });
        }
        for (name, cards) in [("Albums", &found.albums), ("Artists", &found.artists), ("Playlists", &found.playlists)] {
            if !cards.is_empty() && !(mood && name == "Playlists") {
                y = self.strip(ui, pos2(at.x, y), width, name, cards);
            }
        }
        if found.songs.is_empty() && found.videos.is_empty() && found.playlists.is_empty() && found.best.is_none() {
            y = self.note(ui, pos2(at.x, y + 24.0), width, "YouTube Music found nothing. Try fewer words, or the name of the artist.");
        }
        y
    }

    /// The artist who was meant, as YouTube thinks.
    fn best(&mut self, ui: &mut Ui, r: Rect, c: &Card) {
        let look = self.look;
        let press = kit::press(ui, r, "best", &c.title);
        kit::fill(ui.painter(), r, 18.0, look.veil(0.06 + 0.06 * kit::warmth(ui, &press)));
        let cover = Rect::from_min_size(r.min + vec2(9.0, 9.0), vec2(60.0, 60.0));
        self.cover(ui, cover, 30.0, c.cover.as_deref());
        let x = cover.right() + 16.0;
        let room = r.right() - 60.0 - x;
        kit::line(ui.painter(), pos2(x, r.center().y - 11.0), room, &c.title, fonts::semi(17.0), look.text);
        kit::line(ui.painter(), pos2(x, r.center().y + 12.0), room, &format!("Artist, {}", c.subtitle), fonts::body(12.5), look.sub);
        kit::icon(ui.painter(), icons::FORWARD, pos2(r.right() - 28.0, r.center().y), 20.0, look.sub);
        kit::focus(ui, &look, &press, 18.0);
        if press.clicked() {
            self.go(Page::Artist(c.id.clone()));
        }
    }
}
