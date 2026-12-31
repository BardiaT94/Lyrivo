//! What the pages show beside the playlists: Home, the charts, artists, albums and a search.
//! Home and the charts are kept on disk, so that they are there at once at the next start.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use model::{Album, Card, Charts, Found, Kind, Mood, MoodGroup, Shelf, Track};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::backend::{Command, Reading, Snapshot, Worker, lock, now, words};
use crate::deck::{Event, Going, Order};

/// How long each part is good for, in seconds.
const HOME_FOR: u64 = 3 * 3600;
const HISTORY_FOR: u64 = 10 * 60;
const CHARTS_FOR: u64 = 12 * 3600;
const MIXES_FOR: u64 = 24 * 3600;
const MOODS_FOR: u64 = 7 * 24 * 3600;
/// An artist, an album or a search is asked for again after this.
const SHEET_FOR: Duration = Duration::from_secs(3600);
/// Answers for Home that YouTube gives in parts: so many of them are read.
const PARTS: usize = 3;
const MIXES: usize = 3;
/// Shelves of YouTube's that Home offers to look around in. More would be a crowd again.
const AROUND: usize = 4;
/// Songs under "Played recently", on their own page.
const RECENT: usize = 200;
/// Artists and albums in memory; the ones looked at first go first.
const SHEETS: usize = 30;

/// The shelf with YouTube's own mixes for the account.
const MADE: &str = "Made for you";
/// Not on Home: what came out lately has a page of its own, and playlists of strangers are
/// the noise that hides everything else.
const ELSEWHERE: [&str; 2] = ["New releases", "From the community"];

const HOME: &str = "home";
const CHARTS: &str = "charts";
const HISTORY: &str = "history";
const LOVED: &str = "mixes";
const MOODS: &str = "moods in color";

/// Something that comes from YouTube when somebody looks at it.
#[derive(Clone)]
pub struct Sheet<T> {
    pub it: Option<Arc<T>>,
    pub reading: Reading,
}

impl<T> Default for Sheet<T> {
    fn default() -> Self {
        Sheet { it: None, reading: Reading::No }
    }
}

/// A song, and the mix that begins with it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mix {
    pub song: Track,
    pub songs: Vec<Track>,
}

#[derive(Clone, Default)]
pub struct Home {
    /// Mixes from songs the user likes.
    pub loved: Vec<Mix>,
    /// Those and YouTube's own for this account, in one row. A card of a loved song's mix has
    /// an id as [`starts_mix`] knows it.
    pub mixes: Vec<Card>,
    /// Heard here or anywhere else with this account, the last one first.
    pub recent: Arc<Vec<Track>>,
    pub albums: Vec<Card>,
    pub shelves: Vec<Shelf>,
    /// The few of the shelves that are shown, one at a time.
    pub around: Vec<Shelf>,
    pub reading: Reading,
}

impl Home {
    /// Works out what is shown from what was read.
    pub fn arranged(mut self) -> Home {
        self.arrange();
        self
    }

    fn arrange(&mut self) {
        let theirs = self.shelves.iter().filter(|s| s.title == MADE).flat_map(|s| &s.cards).cloned();
        self.mixes = self.loved.iter().map(Mix::card).chain(theirs).collect();
        let shown = |s: &&Shelf| s.title != MADE && !ELSEWHERE.contains(&s.title.as_str());
        self.around = self.shelves.iter().filter(shown).take(AROUND).cloned().collect();
    }
}

impl Mix {
    fn card(&self) -> Card {
        let own = &self.song.artists;
        let mut names: Vec<&str> = vec![];
        for a in self.songs.iter().filter_map(|t| t.artists.first()) {
            if names.len() < 2 && !names.contains(&a.name.as_str()) && own.iter().all(|o| o.name != a.name) {
                names.push(&a.name);
            }
        }
        let subtitle = if names.is_empty() { self.song.artist_names() } else { format!("Leads to {}", names.join(", ")) };
        Card { kind: Kind::Song, id: format!("{STARTS}{}", self.song.id), title: self.song.title.clone(), subtitle, cover: self.song.cover.clone(), song: None }
    }
}

const STARTS: &str = "mix ";

/// Whether this card starts the mix of a loved song.
pub fn starts_mix(c: &Card) -> bool {
    c.kind == Kind::Song && c.id.starts_with(STARTS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum More {
    Songs,
    Videos,
}

/// A search: for which words, what the library has, and what YouTube has.
#[derive(Clone, Default)]
pub struct Look {
    pub words: String,
    pub own: Arc<Vec<Track>>,
    /// The words `found` belongs to.
    pub asked: String,
    pub found: Sheet<Found>,
    /// Nothing more comes for these.
    pub all_songs: bool,
    pub all_videos: bool,
}

/// A part of a page on disk, and when it was read.
#[derive(Serialize, Deserialize)]
pub(crate) struct Noted<T> {
    pub at: u64,
    pub it: T,
}

impl Worker {
    pub async fn page(self: &Arc<Self>, c: Command) {
        match c {
            Command::Home => {
                self.home().await;
                self.concerts_by_the_way().await;
            }
            Command::Charts(code) => self.charts(Some(code)).await,
            Command::Artist(id) => {
                let get = self.yt.artist(&id);
                let artist = self.sheet(format!("artist {id}"), get, |s, x| drop(s.artists.insert(id.clone(), x)), |s| s.artists.get(&id).cloned()).await;
                self.change(|s| trim(&mut s.artists, &id));
                if let Some(a) = artist {
                    self.tour_of(&id, &a).await;
                }
            }
            Command::Album(id) => drop(self.album(&id).await),
            Command::Look(words) => self.look(&words),
            Command::Search(words) => self.search(&words).await,
            Command::More(what) => self.more(what).await,
            Command::PlayCard { card, shuffled } => self.play_card(card, shuffled).await,
            Command::MixNamed(id, name) => match self.yt.mix_named(&id).await {
                Ok(songs) => {
                    self.say(format!("{name} mix. {} songs are waiting", songs.len()), None);
                    self.order(Order::Mix(songs));
                }
                Err(e) => {
                    log::warn!("no mix: {e:#}");
                    self.say(format!("There is no mix of {name}. {}", words(&e)), None);
                }
            },
            Command::Follow(id, on) => self.follow(&id, on).await,
            Command::Moods => self.moods().await,
            Command::Mood(id) => {
                let get = async {
                    match id.strip_prefix(ABOUT) {
                        Some(words) => self.yt.playlists_about(words).await,
                        None => self.yt.mood(&id).await,
                    }
                };
                self.sheet(format!("mood {id}"), get, |s, x| drop(s.mood.insert(id.clone(), x)), |s| s.mood.get(&id).cloned()).await;
                self.change(|s| trim(&mut s.mood, &id));
            }
            Command::Video(song) => self.video(&song).await,
            Command::Credits(id) => {
                let get = self.yt.credits(&id);
                self.sheet(format!("credits {id}"), get, |s, x| drop(s.credits.insert(id.clone(), x)), |s| s.credits.get(&id).cloned()).await;
                self.change(|s| trim(&mut s.credits, &id));
            }
            _ => {}
        }
    }

    fn order(&self, o: Order) {
        let _ = self.deck.send(Event::Order(o));
    }

    pub(crate) fn noted<T: DeserializeOwned>(&self, name: &str) -> Option<Noted<T>> {
        lock(&self.store).note(name).ok().flatten()
    }

    pub(crate) fn note<T: Serialize>(&self, name: &str, it: &T) {
        if let Err(e) = lock(&self.store).set_note(name, &Noted { at: now(), it }) {
            log::warn!("{name} is not kept: {e:#}");
        }
    }

    fn change_home(&self, f: impl FnOnce(&mut Home)) {
        self.change(|s| {
            let home = Arc::make_mut(&mut s.home);
            f(home);
            home.arrange();
        });
    }

    // ---- Home

    /// What was there when Lyrivo was closed.
    pub fn show_kept_pages(&self) {
        let shelves = self.noted::<Vec<Shelf>>(HOME).map(|n| n.it).unwrap_or_default();
        let loved = self.noted::<Vec<Mix>>(LOVED).map(|n| n.it).unwrap_or_default();
        self.change_home(|h| (h.shelves, h.loved) = (shelves, loved));
        if let Some(n) = self.noted::<Charts>(CHARTS) {
            self.change(|s| s.charts.it = Some(n.it.into()));
        }
        self.show_recent();
        // Home has a line about them.
        self.show_concerts();
    }

    /// Once it is known who is there. Before that, Home would be somebody else's.
    pub async fn pages_ready(&self) {
        self.ready.store(true, Relaxed);
        self.home().await;
    }

    /// Whose pages these are is known a moment after the start. Nothing else has to be waited for.
    pub(crate) async fn somebody(&self) {
        while !self.settled.load(Relaxed) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    async fn home(&self) {
        if !self.ready.load(Relaxed) || !lock(&self.busy).insert(HOME.into()) {
            return;
        }
        // One after another: many requests in one moment look like a robot's.
        self.history().await;
        self.loved().await;
        self.shelves().await;
        self.charts(None).await;
        lock(&self.busy).remove(HOME);
    }

    async fn shelves(&self) {
        let turn = self.turn();
        if self.noted::<Vec<Shelf>>(HOME).is_some_and(|n| fresh(n.at, HOME_FOR) && !n.it.is_empty()) {
            return self.change_home(|h| h.reading = Reading::No);
        }
        self.change_home(|h| h.reading = Reading::Yes);
        let read = async {
            let (mut all, mut more) = self.yt.home(None).await?;
            for _ in 1..PARTS {
                let Some(token) = more.take() else { break };
                match self.yt.home(Some(&token)).await {
                    Ok((next, after)) => {
                        all.extend(next);
                        more = after;
                    }
                    Err(e) => log::warn!("a part of Home did not come: {e:#}"),
                }
            }
            anyhow::Ok(all)
        };
        let read = read.await;
        if turn != self.turn() {
            return;
        }
        match read {
            Ok(all) => {
                let shelves = arrange(all);
                self.note(HOME, &shelves);
                self.change_home(|h| (h.shelves, h.reading) = (shelves, Reading::No));
            }
            Err(e) => {
                log::warn!("Home was not read: {e:#}");
                self.change_home(|h| h.reading = Reading::Failed(words(&e)));
            }
        }
    }

    async fn history(&self) {
        let turn = self.turn();
        if self.yt.session().is_none() || self.noted::<Vec<(u8, Track)>>(HISTORY).is_some_and(|n| fresh(n.at, HISTORY_FOR)) {
            return;
        }
        match self.yt.history().await {
            Ok(days) if turn == self.turn() => {
                let songs = days.into_iter().flat_map(|(day, songs)| {
                    let age = age_of(&day);
                    songs.into_iter().map(move |t| (age, t))
                });
                self.note(HISTORY, &songs.take(RECENT).collect::<Vec<_>>());
                self.show_recent();
            }
            Ok(_) => {}
            Err(e) => log::warn!("the history was not read: {e:#}"),
        }
    }

    /// The songs heard last, here and elsewhere, and their albums.
    pub fn show_recent(&self) {
        let here = lock(&self.store).heard(RECENT).unwrap_or_else(|e| {
            log::warn!("what was heard is not known: {e:#}");
            vec![]
        });
        let today = chrono::Local::now().date_naive();
        let days_ago = |at: u64| chrono::DateTime::from_timestamp(at as i64, 0).map_or(i64::MAX, |t| (today - t.with_timezone(&chrono::Local).date_naive()).num_days());
        let here = here.into_iter().map(|(t, at)| (age(days_ago(at)), t)).collect();
        let kept = self.noted::<Vec<(u8, Track)>>(HISTORY);
        // Its headings grew older since it was read.
        let old = kept.as_ref().map_or(0, |n| days_ago(n.at));
        let there = kept.map(|n| n.it).unwrap_or_default().into_iter().map(|(a, t)| (if old > 0 { a.saturating_add(1).min(LONG_AGO) } else { a }, t)).collect();
        let recent = merged(here, there);
        let albums = albums_of(&recent);
        self.change_home(|h| (h.recent, h.albums) = (Arc::new(recent), albums));
    }

    /// Three mixes a day, each from another song the user likes.
    async fn loved(&self) {
        let turn = self.turn();
        if self.noted::<Vec<Mix>>(LOVED).is_some_and(|n| fresh(n.at, MIXES_FOR) && n.it.len() == MIXES) {
            return;
        }
        let mut from = lock(&self.store).liked().unwrap_or_default();
        // What somebody put into their own list, they like as well.
        let list = lock(&self.shown).add_list.as_ref().map(|a| a.id.clone());
        if let Some(kept) = list.and_then(|id| lock(&self.store).playlist(&id).ok().flatten()) {
            from.extend(kept.tracks);
        }
        if from.len() < MIXES {
            from = lock(&self.shown).home.recent.to_vec();
        }
        let mut mixes = vec![];
        for song in pick(from, MIXES, now() / (24 * 3600)) {
            match self.yt.mix(&song.id).await {
                Ok(songs) => mixes.push(Mix { song, songs }),
                Err(e) => log::warn!("no mix for Home: {e:#}"),
            }
            if turn != self.turn() {
                return;
            }
        }
        if !mixes.is_empty() {
            self.note(LOVED, &mixes);
            self.change_home(|h| h.loved = mixes);
        }
    }

    /// The charts of a country, or of the one chosen last.
    async fn charts(&self, country: Option<String>) {
        let kept = self.noted::<Charts>(CHARTS);
        if country.is_none() && kept.as_ref().is_some_and(|n| fresh(n.at, CHARTS_FOR)) {
            return;
        }
        let code = country.or_else(|| kept.and_then(|n| Some(n.it.countries.iter().find(|c| c.name == n.it.country)?.code.clone())));
        self.change(|s| s.charts.reading = Reading::Yes);
        match self.yt.charts(code.as_deref()).await {
            Ok(c) => {
                self.note(CHARTS, &c);
                self.change(|s| s.charts = Sheet { it: Some(c.into()), reading: Reading::No });
            }
            Err(e) => {
                log::warn!("the charts were not read: {e:#}");
                self.change(|s| s.charts.reading = Reading::Failed(words(&e)));
            }
        }
    }

    /// The moods to choose from. Without them the search has a few of its own.
    async fn moods(&self) {
        // Else the first group would not be this account's.
        self.somebody().await;
        let kept = self.noted::<Vec<MoodGroup>>(MOODS);
        let shown = lock(&self.shown).moods.it.is_some();
        let good = kept.as_ref().is_some_and(|n| fresh(n.at, MOODS_FOR));
        if let Some(n) = kept
            && !shown
        {
            self.change(|s| s.moods.it = Some(with_ours(n.it).into()));
        }
        if good || !lock(&self.busy).insert(MOODS.into()) {
            return;
        }
        let turn = self.turn();
        let answer = self.yt.moods().await;
        if turn != self.turn() {
            return;
        }
        lock(&self.busy).remove(MOODS);
        match answer {
            Ok(all) if !all.is_empty() => {
                self.note(MOODS, &all);
                self.change(|s| s.moods.it = Some(with_ours(all).into()));
            }
            Ok(_) => log::warn!("YouTube has no moods to choose from"),
            Err(e) => log::warn!("the moods were not read: {e:#}"),
        }
    }

    // ---- pages that are asked for when somebody opens them

    /// Reads one, unless it was read a while ago. What is there stays while it is read again.
    async fn sheet<T>(&self, name: String, get: impl Future<Output = anyhow::Result<T>>, put: impl Fn(&mut Snapshot, Sheet<T>), now: impl Fn(&Snapshot) -> Option<Sheet<T>>) -> Option<Arc<T>> {
        let before = now(&lock(&self.shown)).unwrap_or_default();
        let read = lock(&self.read).get(&name).is_some_and(|at| at.elapsed() < SHEET_FOR);
        if before.it.is_some() && read || !lock(&self.busy).insert(name.clone()) {
            return before.it;
        }
        let turn = self.turn();
        self.change(|s| put(s, Sheet { it: before.it.clone(), reading: Reading::Yes }));
        let answer = get.await;
        lock(&self.busy).remove(&name);
        if turn != self.turn() {
            return None;
        }
        match answer {
            Ok(it) => {
                let it = Arc::new(it);
                lock(&self.read).insert(name, std::time::Instant::now());
                self.change(|s| put(s, Sheet { it: Some(it.clone()), reading: Reading::No }));
                Some(it)
            }
            Err(e) => {
                log::warn!("a page was not read: {e:#}");
                self.change(|s| put(s, Sheet { it: before.it.clone(), reading: Reading::Failed(words(&e)) }));
                None
            }
        }
    }

    async fn album(&self, id: &str) -> Option<Arc<Album>> {
        let get = self.yt.album(id);
        let album = self.sheet(format!("album {id}"), get, |s, x| drop(s.albums.insert(id.to_owned(), x)), |s| s.albums.get(id).cloned()).await;
        self.change(|s| trim(&mut s.albums, id));
        if let Some(a) = &album {
            self.know(a.songs.iter().filter_map(|t| Some((t.id.as_str(), t.rating?))));
        }
        album
    }

    /// Plays what is on a card without opening it.
    async fn play_card(self: &Arc<Self>, card: Card, shuffled: bool) {
        let at = if shuffled { None } else { Some(0) };
        match card.kind {
            Kind::Song if starts_mix(&card) => {
                let home = lock(&self.shown).home.clone();
                if let Some(m) = home.loved.iter().find(|m| card.id.strip_prefix(STARTS) == Some(&m.song.id)) {
                    self.order(Order::Mix(m.songs.clone()));
                    self.say(format!("Mix from {}. {} songs are waiting", m.song.title, m.songs.len()), None);
                }
            }
            Kind::Song => {
                if let Some(song) = card.song {
                    self.order(Order::Play { songs: Arc::new(vec![*song]), at: Some(0), list: None });
                }
            }
            Kind::Album => match self.album(&card.id).await {
                Some(a) if !a.songs.is_empty() => self.order(Order::Play { songs: Arc::new(a.songs.clone()), at, list: None }),
                _ => self.say(format!("{} cannot be played now", card.title), None),
            },
            Kind::Playlist => self.play_list(card, at).await,
            Kind::Artist => {}
        }
    }

    async fn play_list(&self, card: Card, at: Option<usize>) {
        let id = card.id;
        // One that is here already, whole, sounds at once.
        let shown = lock(&self.shown).songs.get(&id).filter(|s| s.reading == Reading::No && !s.tracks.is_empty()).map(|s| s.tracks.clone());
        let kept = shown.or_else(|| lock(&self.store).playlist(&id).ok().flatten().map(|k| Arc::new(k.tracks)).filter(|t| !t.is_empty()));
        if let Some(songs) = kept {
            return self.order(Order::Play { songs, at, list: Some(id) });
        }
        match self.yt.playlist_start(&id).await {
            Ok(start) if !start.page.tracks.is_empty() => {
                self.order(Order::Play { songs: Arc::new(start.page.tracks), at, list: Some(id.clone()) });
                let (mut next, mut rest) = (start.page.next, vec![]);
                while let Some(token) = next.take() {
                    let Ok(page) = self.yt.playlist_next(&token).await else { break };
                    rest.extend(page.tracks);
                    next = page.next;
                }
                if !rest.is_empty() {
                    self.order(Order::Rest { list: id, songs: rest });
                }
            }
            Ok(_) => self.say(format!("{} has no songs", card.title), None),
            Err(e) => {
                log::warn!("a playlist did not play: {e:#}");
                self.say(words(&e), None);
            }
        }
    }

    async fn follow(&self, id: &str, on: bool) {
        let Some(artist) = lock(&self.shown).artists.get(id).and_then(|a| a.it.clone()) else { return };
        let Some(channel) = &artist.channel else { return };
        let set = |on: bool| {
            self.change(|s| {
                if let Some(a) = s.artists.get_mut(id).and_then(|a| a.it.as_mut()) {
                    Arc::make_mut(a).followed = on;
                }
            })
        };
        set(on);
        let done = self.yt.follow(channel, on).await;
        if done.is_ok() {
            self.follows(id, &artist, on);
        }
        match done {
            Ok(()) if on => self.say(format!("You follow {}", artist.name), None),
            Ok(()) => self.say(format!("You no longer follow {}", artist.name), None),
            Err(e) => {
                log::warn!("not followed: {e:#}");
                set(!on);
                self.say(format!("YouTube did not take it. {}", words(&e)), None);
            }
        }
    }

    /// Opens a song's music video on YouTube, and stops the music for it.
    async fn video(&self, song: &Track) {
        let url = match self.yt.music_video(&song.id).await {
            Ok(Some(id)) => format!("https://www.youtube.com/watch?v={id}"),
            Ok(None) => {
                self.say(format!("YouTube names no video for {}. Here is a search for it", song.title), None);
                format!("https://www.youtube.com/results?search_query={}", in_address(&format!("{} {} official video", song.artist_names(), lyrics::bare_title(&song.title))))
            }
            Err(e) => {
                log::warn!("no video: {e:#}");
                return self.say(words(&e), None);
            }
        };
        if lock(&self.shown).deck.going != Going::Not {
            self.order(Order::Toggle);
        }
        let number = self.number();
        self.change(|s| s.opens = Some((number, url)));
    }

    // ---- search

    /// The library's songs with all of these words in them.
    fn look(&self, words: &str) {
        let own = if words.trim().is_empty() { vec![] } else { matching(lock(&self.store).library_songs().unwrap_or_default(), words) };
        self.change(|s| (s.look.words, s.look.own) = (words.to_owned(), Arc::new(own)));
    }

    async fn search(&self, asked: &str) {
        let asked = asked.trim();
        {
            let now = lock(&self.shown).look.clone();
            if asked.is_empty() || (now.asked == asked && matches!(now.found.reading, Reading::Yes) | now.found.it.is_some()) {
                return;
            }
        }
        // What was found before stays until the new songs are here: the page does not jump.
        self.change(|s| {
            s.look.asked = asked.to_owned();
            s.look.found.reading = Reading::Yes;
        });
        let answer = self.yt.search(asked).await;
        self.change(|s| {
            // Somebody typed on meanwhile.
            if s.look.asked != asked {
                return;
            }
            (s.look.all_songs, s.look.all_videos) = (false, false);
            s.look.found = match answer {
                Ok(f) => Sheet { it: Some(f.into()), reading: Reading::No },
                Err(e) => {
                    log::warn!("nothing was searched: {e:#}");
                    Sheet { it: None, reading: Reading::Failed(words(&e)) }
                }
            };
        });
    }

    async fn more(&self, what: More) {
        let asked = lock(&self.shown).look.asked.clone();
        if asked.is_empty() {
            return;
        }
        let answer = match what {
            More::Songs => self.yt.search_songs(&asked).await,
            More::Videos => self.yt.search_videos(&asked).await,
        };
        match answer {
            Ok(new) => self.change(|s| {
                if s.look.asked != asked {
                    return;
                }
                let Some(found) = &mut s.look.found.it else { return };
                let found = Arc::make_mut(found);
                let (list, all) = match what {
                    More::Songs => (&mut found.songs, &mut s.look.all_songs),
                    More::Videos => (&mut found.videos, &mut s.look.all_videos),
                };
                *all = true;
                *list = lengthened(list, new);
            }),
            Err(e) => {
                log::warn!("no more: {e:#}");
                self.say(words(&e), None);
            }
        }
    }
}

/// The songs that are on the screen where they are, then the new ones. The second answer
/// says more about a song, as its album and its length.
fn lengthened(shown: &[Track], mut new: Vec<Track>) -> Vec<Track> {
    let mut all: Vec<Track> = shown.iter().map(|t| new.iter().position(|n| n.id == t.id).map_or_else(|| t.clone(), |k| new.remove(k))).collect();
    all.append(&mut new);
    all
}

pub(crate) fn fresh(at: u64, for_s: u64) -> bool {
    now().saturating_sub(at) < for_s
}

/// Before the words of a mood that is ours: its playlists are looked for.
const ABOUT: &str = "about:";

/// What YouTube has no page for: the name, what is searched for, and a color.
const PERSIAN: [(&str, &str, [u8; 3]); 10] = [
    ("Persian pop", "Persian pop", [0xff, 0x78, 0xff]),
    ("Old Persian songs", "old Persian songs", [0xff, 0xc2, 0x00]),
    ("Persian traditional", "موسیقی سنتی ایرانی", [0x00, 0xa5, 0x13]),
    ("Persian rap", "Persian rap", [0xe2, 0x4b, 0x00]),
    ("Persian rock", "Persian rock", [0xcc, 0x00, 0x00]),
    ("Persian instrumental", "موسیقی بی کلام ایرانی", [0x4d, 0xee, 0xff]),
    ("Sad Persian songs", "آهنگ غمگین ایرانی", [0x8c, 0x8c, 0x8c]),
    ("Persian party", "آهنگ شاد ایرانی", [0xb4, 0x7b, 0xff]),
    ("Bandari", "آهنگ بندری", [0xff, 0x8d, 0x40]),
    ("Persian love songs", "آهنگ عاشقانه ایرانی", [0xff, 0x89, 0x83]),
];
const FINER: [(&str, &str, [u8; 3]); 24] = [
    ("Ambient", "ambient music", [0xa4, 0xc5, 0xff]),
    ("Dark ambient", "dark ambient", [0x60, 0x60, 0x60]),
    ("Lo-fi", "lofi beats", [0xb4, 0x7b, 0xff]),
    ("Piano", "calm piano", [0xcc, 0xcc, 0xcc]),
    ("Neoclassical", "modern neoclassical", [0xff, 0xe7, 0x80]),
    ("Celtic", "Celtic music", [0x00, 0xa5, 0x13]),
    ("Nordic folk", "Nordic folk Viking music", [0x33, 0x7d, 0xff]),
    ("Flamenco", "flamenco", [0xcc, 0x00, 0x00]),
    ("Turkish pop", "Turkish pop", [0xff, 0x8d, 0x40]),
    ("Dream pop", "dream pop shoegaze", [0xff, 0x78, 0xff]),
    ("Post-rock", "post-rock", [0x00, 0x92, 0xbf]),
    ("Progressive rock", "progressive rock", [0x7b, 0x3e, 0xdb]),
    ("Grunge", "grunge", [0x8c, 0x8c, 0x8c]),
    ("Punk", "punk rock", [0xa4, 0xff, 0xa4]),
    ("Gothic", "gothic rock", [0x7b, 0x3e, 0xdb]),
    ("Symphonic metal", "symphonic metal", [0xff, 0x89, 0x83]),
    ("Nu metal", "nu metal", [0xe2, 0x4b, 0x00]),
    ("Black metal", "black metal", [0x60, 0x60, 0x60]),
    ("Synthwave", "synthwave", [0xff, 0x78, 0xff]),
    ("Techno", "techno", [0x4d, 0xee, 0xff]),
    ("House", "house music", [0xff, 0xc2, 0x00]),
    ("Trance", "trance", [0x33, 0x7d, 0xff]),
    ("Drum & bass", "drum and bass", [0xff, 0x8d, 0x40]),
    ("Trap", "trap music", [0xcc, 0x00, 0x00]),
];

/// YouTube's moods and kinds of music, and ours behind them.
fn with_ours(mut all: Vec<MoodGroup>) -> Vec<MoodGroup> {
    let group = |title: &str, of: &[(&str, &str, [u8; 3])]| MoodGroup {
        title: title.into(),
        all: of.iter().map(|&(name, words, color)| Mood { id: format!("{ABOUT}{words}"), name: name.into(), color }).collect(),
    };
    all.push(group("Persian playlists", &PERSIAN));
    all.push(group("Finer genres", &FINER));
    all
}

/// The search of Musixmatch for a song, for a browser. Finding a song there by hand takes long.
pub fn musixmatch(song: &Track) -> String {
    let words = format!("{} {}", lyrics::bare_title(&song.title), song.artists.first().map_or("", |a| a.name.as_str()));
    format!("https://www.musixmatch.com/search?query={}", in_address(words.trim()))
}

/// Words as they stand behind the question mark of an address.
fn in_address(words: &str) -> String {
    let safe = |b: u8| match b {
        b' ' => "+".to_owned(),
        _ if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    };
    words.bytes().map(safe).collect()
}

/// Leaves only so many, and always the one that is open.
fn trim<T>(all: &mut std::collections::HashMap<String, Sheet<T>>, open: &str) {
    while all.len() > SHEETS {
        let Some(other) = all.keys().find(|k| *k != open).cloned() else { return };
        all.remove(&other);
    }
}

/// YouTube's shelves in our order: its own mixes for this account first, then playlists and
/// albums. Songs it would play one by one are left out: Home has the mixes for that.
fn arrange(all: Vec<Shelf>) -> Vec<Shelf> {
    const FEW: usize = 3;
    // "Discover Mix", "Replay Mix" and their like have ids of this kind.
    let ours = |c: &Card| c.kind == Kind::Playlist && c.id.starts_with("RDTMAK");
    let mut seen = HashSet::new();
    let mut mixes = Shelf { title: MADE.into(), cards: vec![] };
    let mut rest = vec![];
    for mut s in all {
        s.cards.retain(|c| c.kind != Kind::Song && seen.insert(c.id.clone()));
        let (mix, other) = std::mem::take(&mut s.cards).into_iter().partition(ours);
        mixes.cards.extend::<Vec<Card>>(mix);
        s.cards = other;
        // What was heard last is on Home already, from more than YouTube's shelf.
        if s.cards.len() >= FEW && s.title != "Listen again" {
            rest.push(s);
        }
    }
    if !mixes.cards.is_empty() {
        rest.insert(0, mixes);
    }
    rest
}

const LONG_AGO: u8 = 3;

/// How long ago, as coarsely as YouTube's history says it.
fn age(days: i64) -> u8 {
    match days {
        ..=0 => 0,
        1 => 1,
        2..=6 => 2,
        _ => LONG_AGO,
    }
}

fn age_of(heading: &str) -> u8 {
    match heading {
        "Today" => 0,
        "Yesterday" => 1,
        "This week" => 2,
        _ => LONG_AGO,
    }
}

/// Two histories as one, each song once. YouTube's knows only the day, so within a day the
/// songs heard here come first.
fn merged(here: Vec<(u8, Track)>, there: Vec<(u8, Track)>) -> Vec<Track> {
    let mut all: Vec<(u8, Track)> = here.into_iter().chain(there).collect();
    all.sort_by_key(|(age, _)| *age);
    let mut seen = HashSet::new();
    all.retain(|(_, t)| seen.insert(t.id.clone()));
    all.truncate(RECENT);
    all.into_iter().map(|(_, t)| t).collect()
}

/// The albums of these songs, in the same order.
fn albums_of(songs: &[Track]) -> Vec<Card> {
    const MOST: usize = 20;
    let mut seen = HashSet::new();
    let album = |t: &Track| {
        let a = t.album.as_ref()?;
        let id = a.id.clone()?;
        let by = t.artists.first().map(|a| a.name.clone()).unwrap_or_default();
        seen.insert(id.clone()).then(|| Card { kind: Kind::Album, id, title: a.name.clone(), subtitle: by, cover: t.cover.clone(), song: None })
    };
    songs.iter().filter_map(album).take(MOST).collect()
}

/// A few songs of different artists, others every day.
fn pick(mut from: Vec<Track>, most: usize, day: u64) -> Vec<Track> {
    from.sort_by_cached_key(|t| {
        let mut h = DefaultHasher::new();
        (&t.id, day).hash(&mut h);
        h.finish()
    });
    let mut seen = HashSet::new();
    from.retain(|t| seen.insert(t.artists.first().map(|a| a.name.clone())));
    from.truncate(most);
    from
}

/// Letters as a search takes them: small, without the marks people leave out, and the
/// Arabic forms of two Persian letters as the Persian ones.
fn folded(s: &str) -> String {
    let same = |c: char| match c {
        'ي' | 'ى' => 'ی',
        'ك' => 'ک',
        'أ' | 'إ' | 'آ' => 'ا',
        'ة' => 'ه',
        '\u{200c}' | '-' | '_' => ' ',
        '’' => '\'',
        c => c,
    };
    s.chars().filter(|c| !matches!(c, '\u{64b}'..='\u{65f}' | '\u{640}')).flat_map(char::to_lowercase).map(same).collect()
}

/// Those with every word in the title, the artists or the album; the ones with the words in
/// their title first.
pub fn matching(all: Vec<Track>, words: &str) -> Vec<Track> {
    const MOST: usize = 100;
    let words = folded(words);
    let words: Vec<&str> = words.split_whitespace().collect();
    let mut found: Vec<(bool, String, Track)> = all
        .into_iter()
        .filter_map(|t| {
            let title = folded(&t.title);
            let all = format!("{title}\n{}\n{}", folded(&t.artist_names()), t.album.as_ref().map(|a| folded(&a.name)).unwrap_or_default());
            words.iter().all(|w| all.contains(w)).then(|| (!words.iter().all(|w| title.contains(w)), title, t))
        })
        .collect();
    found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    found.truncate(MOST);
    found.into_iter().map(|(.., t)| t).collect()
}

/// Whether the words ask for a song or somebody by name, as far as what was found tells.
/// Otherwise they say a mood, and playlists fit it best.
pub fn by_name(words: &str, found: &Found) -> bool {
    let words = folded(words);
    let words: Vec<&str> = words.split_whitespace().collect();
    let named = |s: String| words.iter().all(|w| s.contains(w));
    found.best.as_ref().is_some_and(|b| matches!(b.kind, Kind::Artist | Kind::Album))
        || found.songs.iter().take(5).any(|t| named(folded(&format!("{} {}", t.title, t.artist_names()))))
        || found.artists.iter().take(2).any(|a| named(folded(&a.title)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::Link;

    fn song(id: &str, title: &str, by: &str) -> Track {
        Track { id: id.into(), title: title.into(), artists: vec![Link { name: by.into(), id: None }], ..Default::default() }
    }

    fn ids(t: &[Track]) -> String {
        t.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn two_histories_become_one() {
        let s = |age: u8, id: &str| (age, song(id, id, "x"));
        let here = vec![s(0, "a"), s(1, "b"), s(3, "c")];
        let there = vec![s(0, "d"), s(0, "b"), s(2, "a"), s(2, "e")];
        assert_eq!(ids(&merged(here, there)), "adbec");
        assert_eq!([-1, 0, 1, 6, 7].map(age), [0, 0, 1, 2, 3]);
    }

    #[test]
    fn a_library_is_searched_in_both_scripts() {
        let all = || vec![song("a", "Yellow", "Coldplay"), song("b", "کوچه‌ی باران", "مهتاب نيك"), song("c", "Coldplay Night", "Robin"), song("d", "Other", "Nobody")];
        assert_eq!(ids(&matching(all(), "yellow COLD")), "a");
        assert_eq!(ids(&matching(all(), "coldplay")), "ca", "the title counts more");
        assert_eq!(ids(&matching(all(), "کوچه ی")), "b");
        assert_eq!(ids(&matching(all(), "نیک")), "b");
        assert_eq!(ids(&matching(all(), "yellow robin")), "");
    }

    #[test]
    fn more_songs_come_below_and_say_more_of_those_above() {
        let long = |id: &str| Track { duration_s: Some(200), ..song(id, "t", "x") };
        let all = lengthened(&[song("b", "t", "x"), song("a", "t", "x"), song("z", "t", "x")], vec![long("a"), long("c"), long("b")]);
        assert_eq!(ids(&all), "bazc");
        assert_eq!(all.iter().map(|t| t.duration_s.is_some()).collect::<Vec<_>>(), [true, true, false, true]);
    }

    #[test]
    fn a_mood_is_told_from_a_name() {
        let found = Found { songs: vec![song("a", "Yellow", "Coldplay"), song("b", "Soft Piano", "Calm Keys")], ..Default::default() };
        assert!(by_name("yellow coldplay", &found));
        assert!(!by_name("calm music for studying", &found));
    }

    #[test]
    fn home_leaves_out_songs_and_what_comes_twice() {
        let card = |id: &str, kind| Card { kind, id: id.into(), title: id.into(), subtitle: String::new(), cover: None, song: None };
        let list = |id: &str| card(id, Kind::Playlist);
        let shelf = |title: &str, cards| Shelf { title: title.into(), cards };
        let all = vec![
            shelf("Listen again", vec![list("a"), list("RDTMAK1"), card("s", Kind::Song), list("b"), list("c")]),
            shelf("Hits", vec![list("d"), list("e"), list("f"), list("RDTMAK1")]),
            shelf("Few", vec![list("d"), list("g"), card("t", Kind::Song)]),
        ];
        let got = arrange(all);
        assert_eq!(got.iter().map(|s| (s.title.as_str(), s.cards.len())).collect::<Vec<_>>(), [("Made for you", 1), ("Hits", 3)]);
    }

    #[test]
    fn home_shows_one_row_of_mixes_and_a_few_shelves() {
        let list = |id: &str| Card { kind: Kind::Playlist, id: id.into(), title: id.into(), subtitle: String::new(), cover: None, song: None };
        let shelf = |title: &str| Shelf { title: title.into(), cards: vec![list(title)] };
        let loved = Mix { song: song("a", "Yellow", "X"), songs: vec![song("a", "Yellow", "X"), song("b", "B", "Y"), song("c", "C", "Y"), song("d", "D", "Z"), song("e", "E", "W")] };
        let shelves = ["Made for you", "From the community", "One", "New releases", "Two", "Three", "Four", "Five"].map(shelf).to_vec();
        let h = Home { loved: vec![loved], shelves, ..Default::default() }.arranged();
        assert_eq!(h.mixes.iter().map(|c| (c.title.as_str(), c.subtitle.as_str(), starts_mix(c))).collect::<Vec<_>>(), [("Yellow", "Leads to Y, Z", true), ("Made for you", "", false)]);
        assert_eq!(h.around.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["One", "Two", "Three", "Four"]);
    }

    #[test]
    fn our_own_genres_come_after_youtubes() {
        let theirs = MoodGroup { title: "Playlists by genre".into(), all: vec![Mood { id: "p".into(), name: "Jazz".into(), color: [0; 3] }] };
        let all = with_ours(vec![theirs]);
        assert_eq!(all.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Playlists by genre", "Persian playlists", "Finer genres"]);
        let ids: HashSet<&str> = all.iter().flat_map(|g| &g.all).map(|m| m.id.as_str()).collect();
        assert_eq!(ids.len(), 1 + PERSIAN.len() + FINER.len(), "nothing twice");
        assert_eq!(all[1].all[3].id.strip_prefix(ABOUT), Some("Persian rap"));
    }

    #[test]
    fn musixmatch_is_asked_with_a_bare_title() {
        assert_eq!(musixmatch(&song("a", "Low Tide (Official Video)", "Nora & Sam")), "https://www.musixmatch.com/search?query=Low+Tide+Nora+%26+Sam");
        assert_eq!(musixmatch(&Track { title: "نور".into(), ..Default::default() }), "https://www.musixmatch.com/search?query=%D9%86%D9%88%D8%B1");
    }

    #[test]
    fn the_mixes_change_with_the_day_and_not_before() {
        let all: Vec<Track> = (0..40).map(|k| song(&k.to_string(), "t", &(k / 2).to_string())).collect();
        let day = |d| ids(&pick(all.clone(), 3, d));
        assert_eq!(day(1), day(1));
        assert_ne!(day(1), day(2));
        let artists: HashSet<String> = pick(all.clone(), 3, 1).iter().map(Track::artist_names).collect();
        assert_eq!(artists.len(), 3);
    }
}
