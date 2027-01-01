//! The page of an artist, and the page of an album.

use std::sync::Arc;

use egui::{Pos2, Rect, Ui, pos2, vec2};
use model::Album;

use crate::app::{App, Page};
use crate::backend::{Command, Reading};
use crate::cards::HEAD;
use crate::deck::Order;
use crate::icons;
use crate::rows::Rows;
use crate::{fonts, kit};

/// YouTube's shelves for an artist that are shown, and what they are called here.
const SHELVES: [(&str, &str); 5] = [
    ("Albums", "Albums"),
    ("Singles & EPs", "Singles and EPs"),
    ("Live performances", "Live"),
    ("Featured on", "In these playlists"),
    ("Fans might also like", "Similar artists"),
];

impl App {
    pub fn artist_page(&mut self, ui: &mut Ui, at: Pos2, width: f32, id: &str) -> f32 {
        let look = self.look;
        let sheet = self.now.artists.get(id).cloned().unwrap_or_default();
        let Some(a) = sheet.it else { return self.not_here(ui, at, width, &sheet.reading, "Reading about the artist", Command::Artist(id.to_owned())) };
        let (x, under) = self.head(ui, at, width, a.picture.as_deref(), true, &a.name);
        let right = at.x + width;
        kit::line(ui.painter(), pos2(x, under), right - x, &a.known_by, fonts::body(14.0), look.sub);

        // A long name would push the other buttons away.
        let mix = if a.name.chars().count() <= 22 { format!("{} mix", a.name) } else { "Artist mix".into() };
        let mut buttons = vec![];
        if a.mix.is_some() {
            buttons.push((icons::MIX, mix.as_str(), 0));
        }
        if !a.songs.is_empty() {
            buttons.extend([(icons::PLAY, "Play", 1), (icons::SHUFFLE, "Shuffle", 2)]);
        }
        if a.channel.is_some() && matches!(self.now.who, crate::backend::Who::Someone(_)) {
            buttons.push(if a.followed { (icons::TICK, "Following", 3) } else { (icons::ARTIST, "Follow", 3) });
        }
        let shown: Vec<_> = buttons.iter().map(|b| (b.0, b.1)).collect();
        let (pressed, bottom) = kit::icon_buttons(ui, &look, pos2(x, under + 24.0), right, &shown);
        match pressed.map(|k| buttons[k].2) {
            Some(0) => self.ask(Command::MixNamed(a.mix.clone().unwrap_or_default(), a.name.clone())),
            Some(3) => self.ask(Command::Follow(id.to_owned(), !a.followed)),
            Some(n) => {
                let shuffled = n == 2;
                self.ask(match &a.all_songs {
                    // All their songs, not only the few on this page.
                    Some(list) => {
                        let card = model::Card { kind: model::Kind::Playlist, id: list.clone(), title: a.name.clone(), subtitle: String::new(), cover: None, song: None };
                        Command::PlayCard { card, shuffled }
                    }
                    None => Command::Play(Order::Play { songs: Arc::new(a.songs.clone()), at: (!shuffled).then_some(0), list: None }),
                });
            }
            None => {}
        }
        let mut y = bottom.max(at.y + HEAD);

        if !a.songs.is_empty() {
            let top = pos2(at.x, y);
            let top = match &a.all_songs {
                Some(list) => {
                    let (top, all) = self.heading_with(ui, top, width, "Popular songs", "All");
                    if all {
                        self.go(Page::List(list.clone()));
                    }
                    top
                }
                None => self.heading(ui, top, width, "Popular songs"),
            };
            y = self.rows(ui, pos2(at.x, top), width, "popular", &Arc::new(a.songs.clone()), Rows::default());
        }
        if let Some(t) = self.now.tours.get(id).filter(|t| !t.all.is_empty()).cloned() {
            let top = self.heading(ui, pos2(at.x, y), width, "Concerts");
            y = self.tickets(ui, pos2(at.x, top), width, &t);
        }
        for (theirs, ours) in SHELVES {
            if let Some(s) = a.shelves.iter().find(|s| s.title == theirs) {
                y = self.strip(ui, pos2(at.x, y), width, ours, &s.cards);
            }
        }
        if a.about.is_empty() { y } else { self.about(ui, pos2(at.x, y), width, id, &a) }
    }

    fn about(&mut self, ui: &mut Ui, at: Pos2, width: f32, id: &str, a: &model::Artist) -> f32 {
        const SHORT: usize = 620;
        const PICTURE: f32 = 220.0;
        let look = self.look;
        let top = self.heading(ui, at, width, "About");
        let mut x = at.x;
        // One picture beside the text, where both have room.
        if width >= 640.0 && a.picture.is_some() {
            self.cover(ui, Rect::from_min_size(pos2(x, top), vec2(PICTURE, PICTURE)), 18.0, a.picture.as_deref());
            x += PICTURE + 26.0;
        }
        let room = (at.x + width - x).min(620.0);
        let open = ui.scope_id().with(("whole text", id));
        let whole = ui.data_mut(|d| *d.get_temp_mut_or_default::<bool>(open));
        let long = a.about.chars().count() > SHORT + 80;
        let mut y = top;
        let text = if long && !whole {
            let cut: String = a.about.chars().take(SHORT).collect();
            let end = cut.rfind(' ').unwrap_or(cut.len());
            format!("{}…", cut[..end].trim_end_matches([',', '.', ';']))
        } else {
            a.about.clone()
        };
        for part in text.lines().filter(|l| !l.trim().is_empty()) {
            y = kit::lines(ui.painter(), pos2(x, y), room, usize::MAX, part, &fonts::body(15.0), look.text) + 10.0;
        }
        if a.from_wikipedia {
            kit::line(ui.painter(), pos2(x, y + 8.0), room, "From Wikipedia, through YouTube. License: CC BY-SA", fonts::body(12.5), look.sub);
            y += 24.0;
        }
        if long {
            let name = if whole { "Less" } else { "Read all" };
            if kit::button(ui, &look, Rect::from_min_size(pos2(x, y + 6.0), vec2(96.0, 34.0)), name, false) {
                ui.data_mut(|d| d.insert_temp(open, !whole));
            }
            y += 40.0;
        }
        if x > at.x { y.max(top + PICTURE) } else { y }
    }

    pub fn album_page(&mut self, ui: &mut Ui, at: Pos2, width: f32, id: &str) -> f32 {
        let sheet = self.now.albums.get(id).cloned().unwrap_or_default();
        let Some(a) = sheet.it else { return self.not_here(ui, at, width, &sheet.reading, "Reading the album", Command::Album(id.to_owned())) };
        self.rows(ui, at, width, "songs", &Arc::new(a.songs.clone()), Rows { album: false, ..Default::default() })
    }

    /// What stands over an album's songs, and where it ends.
    pub fn album_head(&mut self, ui: &mut Ui, at: Pos2, width: f32, a: &Album) -> f32 {
        let look = self.look;
        let (x, under) = self.head(ui, at, width, a.cover.as_deref(), false, &a.title);
        let right = at.x + width;
        let count = if a.songs.len() == 1 { "1 song".to_owned() } else { format!("{} songs", a.songs.len()) };
        let minutes = a.songs.iter().filter_map(|t| t.duration_s).sum::<u32>().div_ceil(60);
        let about = format!("{}, {count}, {minutes} minutes", a.about);
        let wide = ui.painter().layout_no_wrap(about.clone(), fonts::body(14.0), look.sub).size().x;
        let by = self.artists(ui, pos2(x, under), (right - x - wide - 26.0).max(80.0), &a.artists, 14.0, "album by");
        let mut spot = x;
        if by > 0.0 {
            ui.painter().circle_filled(pos2(x + by + 11.0, under + 1.0), 1.8, look.sub);
            spot += by + 22.0;
        }
        kit::line(ui.painter(), pos2(spot, under), right - spot, &about, fonts::body(14.0), look.sub);

        let songs = Arc::new(a.songs.clone());
        let mut buttons = vec![(icons::PLAY, "Play"), (icons::SHUFFLE, "Shuffle")];
        if a.list.is_some() {
            buttons.push((icons::MIX, "Start mix"));
        }
        let (pressed, bottom) = kit::icon_buttons(ui, &look, pos2(x, under + 24.0), right, &buttons);
        match (pressed, &a.list) {
            (Some(2), Some(list)) => self.ask(Command::MixNamed(format!("RDAMPL{list}"), a.title.clone())),
            (Some(k), _) => self.ask(Command::Play(Order::Play { songs: songs.clone(), at: (k == 0).then_some(0), list: None })),
            _ => {}
        }
        bottom.max(at.y + HEAD) + 14.0
    }

    /// A page that is on its way, or did not come.
    fn not_here(&mut self, ui: &mut Ui, at: Pos2, width: f32, reading: &Reading, words: &str, again: Command) -> f32 {
        match reading {
            Reading::Failed(why) => self.trouble(ui, at, width, why, again),
            _ => self.note(ui, at, width, words),
        }
    }
}
