//! Concerts that are to come: of the artists somebody follows, of those they hear most, and
//! near them of others they may know. YouTube tells them one artist at a time, so they are
//! asked for slowly, only once somebody looks, and kept.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use chrono::{Datelike, NaiveDate};
use model::{Card, Track};
use serde::{Deserialize, Serialize};
pub use ytm::Seller;
use ytm::{Event, Events};

use crate::backend::{Reading, Worker, lock, now, words};
use crate::places::{self, Spot};

const FILE: &str = "near.json";
const TOURS: &str = "concerts";
const FOLLOWED: &str = "followed";
const DAY: u64 = 24 * 3600;
const FOLLOWED_FOR: u64 = 6 * 3600;
/// An artist with concerts is asked about again after this, and one without.
const TOUR_FOR: u64 = DAY;
const NONE_FOR: u64 = 2 * DAY;
/// The same for artists who are only looked at for what is near.
const OTHERS_FOR: u64 = 14 * DAY;
/// What nobody asked about for this long goes.
const KEPT_FOR: u64 = 45 * DAY;
/// When all of them were looked at last, and how often that happens without anybody at the page.
const LOOKED: &str = "concerts looked at";
const BY_THE_WAY: u64 = 7 * DAY;
/// From one question to the next: many in one moment look like a robot's.
const PAUSE: Duration = Duration::from_millis(1200);
/// Artists asked about at one look at the page; the others wait for the next one.
const AT_ONCE: usize = 40;
const OTHERS_AT_ONCE: usize = 60;
/// How many artists count as those somebody hears most.
const MOST_HEARD: usize = 15;
/// Artists like those on tour who are looked at for what is near, beside all of the library's.
const ALIKE: usize = 60;
/// What may be chosen for "near", in miles.
pub const FAR: [(Option<u32>, &str); 4] = [(Some(50), "50 miles"), (Some(100), "100 miles"), (Some(250), "250 miles"), (None, "Any")];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Act {
    pub id: Option<String>,
    pub name: String,
    pub picture: Option<String>,
    /// One of their songs, which YouTube is asked with.
    #[serde(default)]
    pub song: Option<String>,
}

impl Act {
    fn key(&self) -> &str {
        self.id.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Concert {
    pub date: NaiveDate,
    /// "8:00 PM".
    pub time: String,
    pub city: String,
    pub venue: String,
    pub sellers: Vec<Seller>,
    at: Option<Spot>,
    /// How far it is, where both places are known.
    #[serde(default)]
    pub miles: Option<u32>,
    /// It is as near as somebody chose.
    #[serde(default)]
    pub near: bool,
}

/// The concerts of one artist, the next one first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tour {
    pub act: Act,
    pub all: Vec<Concert>,
    /// YouTube shows no more of them: there can be later ones.
    pub cut: bool,
    asked: u64,
    /// Whom the fans of this artist hear as well.
    similar: Vec<Act>,
}

/// Where somebody is, and how far they would go. Kept once for all accounts here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Near {
    /// "Miami Beach, FL"; empty while it is not said.
    pub place: String,
    pub at: Option<Spot>,
    /// `None`: any distance.
    pub miles: Option<u32>,
    /// What was typed last and is no place.
    #[serde(skip)]
    pub wrong: Option<String>,
}

impl Default for Near {
    fn default() -> Self {
        Near { place: String::new(), at: None, miles: Some(100), wrong: None }
    }
}

impl Near {
    pub fn read(data: &Path) -> Near {
        std::fs::read(data.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write(&self, data: &Path) -> anyhow::Result<()> {
        let part = data.join(format!("{FILE}.part"));
        std::fs::write(&part, serde_json::to_vec_pretty(self)?)?;
        Ok(std::fs::rename(part, data.join(FILE))?)
    }

    /// A concert as somebody at this place sees it.
    fn measure(&self, c: &mut Concert) {
        c.miles = self.at.zip(c.at).map(|(a, b)| places::miles(a, b).round() as u32);
        c.near = self.miles.is_some_and(|most| c.miles.is_some_and(|m| m <= most));
    }
}

/// The artists of one part of the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub tours: Vec<Arc<Tour>>,
    /// Those without a concert now.
    pub quiet: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Concerts {
    pub followed: Part,
    pub heard: Part,
    /// Only what is near.
    pub others: Part,
    /// How many artists the account follows, once that is known.
    pub follows: Option<usize>,
    pub reading: Reading,
    /// So many artists were asked about, of so many.
    pub done: usize,
    pub of: usize,
    /// For what is near, so many artists of the library were looked at lately, of so many.
    pub looked: usize,
    pub artists: usize,
}

/// The day of a concert. YouTube leaves the year out, and the day of the week tells it.
fn date(e: &Event, today: NaiveDate) -> Option<NaiveDate> {
    // It can still be yesterday where the concert is.
    let from = today.pred_opt()?;
    let days = || (from.year()..from.year() + 4).filter_map(|y| NaiveDate::from_ymd_opt(y, e.month, e.day)).filter(|d| *d >= from);
    days().find(|d| !e.weekday.is_empty() && d.format("%a").to_string() == e.weekday).or_else(|| days().next())
}

fn dated(events: Vec<Event>, today: NaiveDate) -> Vec<Concert> {
    let one = |e: Event| Some(Concert { date: date(&e, today)?, time: e.time, city: e.city, venue: e.venue, sellers: e.sellers, at: None, miles: None, near: false });
    let mut all: Vec<Concert> = events.into_iter().filter_map(one).collect();
    all.sort_by_key(|c| c.date);
    all
}

/// The artists of these songs, those with the highest numbers together first. Each has a song
/// with it.
fn acts(songs: impl IntoIterator<Item = (Track, u64)>, most: usize) -> Vec<Act> {
    let mut all: Vec<(Act, u64)> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    for (song, n) in songs {
        let Some(by) = song.artists.first() else { continue };
        let act = Act { id: by.id.clone(), name: by.name.clone(), picture: None, song: Some(song.id) };
        let k = *at.entry(act.key().to_owned()).or_insert(all.len());
        if k == all.len() {
            all.push((act, 0));
        }
        all[k].1 += n;
    }
    all.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    all.into_iter().take(most).map(|(a, _)| a).collect()
}

/// One of each in turn, everybody once, without those in `not`.
fn in_turn(a: Vec<Act>, b: Vec<Act>, not: &[Act]) -> Vec<Act> {
    let mut seen: HashSet<String> = not.iter().map(|a| a.key().to_owned()).collect();
    let (mut a, mut b) = (a.into_iter(), b.into_iter());
    let mut all = vec![];
    loop {
        let two = [a.next(), b.next()];
        if two.iter().all(Option::is_none) {
            return all;
        }
        all.extend(two.into_iter().flatten().filter(|x| seen.insert(x.key().to_owned())));
    }
}

fn stale(tour: Option<&Tour>, others: bool, now: u64) -> bool {
    tour.is_none_or(|t| {
        let good = if others { OTHERS_FOR } else if t.all.is_empty() { NONE_FOR } else { TOUR_FOR };
        now.saturating_sub(t.asked) >= good
    })
}

/// A tour as it is shown: without what is over, and with how far each concert is.
fn seen(t: &Tour, near: &Near, today: NaiveDate) -> Tour {
    let mut t = t.clone();
    t.all.retain(|c| c.date >= today);
    t.all.iter_mut().for_each(|c| near.measure(c));
    t
}

fn part(acts: &[Act], tours: &HashMap<String, Tour>, near: &Near, today: NaiveDate) -> Part {
    let mut p = Part::default();
    for t in acts.iter().filter_map(|a| tours.get(a.key())) {
        let t = seen(t, near, today);
        if t.all.is_empty() { p.quiet.push(t.act.name) } else { p.tours.push(t.into()) }
    }
    p.tours.sort_by_key(|t| t.all[0].date);
    p
}

/// What is near of everybody else.
fn others(not: &HashSet<&str>, tours: &HashMap<String, Tour>, near: &Near, today: NaiveDate) -> Part {
    let mut p = Part::default();
    if near.at.is_none() {
        return p;
    }
    for t in tours.iter().filter(|(k, _)| !not.contains(k.as_str())).map(|(_, t)| t) {
        let mut t = seen(t, near, today);
        t.all.retain(|c| c.near || near.miles.is_none());
        // The later ones that are missing need not be near.
        t.cut = false;
        if !t.all.is_empty() {
            p.tours.push(t.into());
        }
    }
    p.tours.sort_by(|a, b| (a.all[0].date, &a.act.name).cmp(&(b.all[0].date, &b.act.name)));
    p
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

impl Worker {
    fn near(&self) -> Arc<Near> {
        lock(&self.shown).near.clone().unwrap_or_default()
    }

    fn tours(&self) -> HashMap<String, Tour> {
        lock(&self.store).note(TOURS).ok().flatten().unwrap_or_default()
    }

    fn keep_tour(&self, tour: &Tour) {
        let store = lock(&self.store);
        let mut all: HashMap<String, Tour> = store.note(TOURS).ok().flatten().unwrap_or_default();
        all.retain(|_, t| now().saturating_sub(t.asked) < KEPT_FOR);
        all.insert(tour.act.key().to_owned(), tour.clone());
        if let Err(e) = store.set_note(TOURS, &all) {
            log::warn!("the concerts are not kept: {e:#}");
        }
    }

    /// The artists the account follows, and when that was asked.
    pub(crate) fn followed(&self) -> Option<(u64, Vec<Act>)> {
        lock(&self.store).note(FOLLOWED).ok().flatten()
    }

    fn set_followed(&self, at: u64, all: &[Act]) {
        if let Err(e) = lock(&self.store).set_note(FOLLOWED, &(at, all)) {
            log::warn!("the followed artists are not kept: {e:#}");
        }
    }

    /// Somebody follows an artist now, or no longer does.
    pub(crate) fn follows(&self, id: &str, artist: &model::Artist, on: bool) {
        let Some((at, mut all)) = self.followed() else { return };
        all.retain(|a| a.id.as_deref() != Some(id));
        if on {
            all.push(Act { id: Some(id.to_owned()), name: artist.name.clone(), picture: artist.picture.clone(), song: artist.songs.first().map(|s| s.id.clone()) });
        }
        self.set_followed(at, &all);
    }

    /// The artists that are heard most: every time counts that a song was played here, and
    /// once every song that was heard lately anywhere with this account.
    fn most_heard(&self) -> Vec<Act> {
        let here = lock(&self.store).plays().unwrap_or_default();
        let recent = lock(&self.shown).home.recent.clone();
        acts(here.into_iter().chain(recent.iter().map(|t| (t.clone(), 1))), MOST_HEARD)
    }

    /// Everything on the page, from what is kept.
    pub(crate) fn show_concerts(&self) {
        let (tours, near, today) = (self.tours(), self.near(), today());
        let followed = self.followed().map(|f| f.1);
        let first = followed.as_deref().unwrap_or_default();
        let known: HashSet<&str> = first.iter().map(Act::key).collect();
        let heard: Vec<Act> = self.most_heard().into_iter().filter(|a| !known.contains(a.key())).collect();
        let above = known.iter().copied().chain(heard.iter().map(Act::key)).collect();
        let (a, b, c) = (part(first, &tours, &near, today), part(&heard, &tours, &near, today), others(&above, &tours, &near, today));
        self.change(|s| {
            // Read again, the artists on an open page are measured anew as well.
            for (id, t) in &mut s.tours {
                if let Some(kept) = tours.get(id) {
                    *t = seen(kept, &near, today).into();
                }
            }
            let to = Arc::make_mut(&mut s.concerts);
            (to.followed, to.heard, to.others, to.follows) = (a, b, c, followed.as_ref().map(Vec::len));
        });
    }

    fn change_concerts(&self, f: impl FnOnce(&mut Concerts)) {
        self.change(|s| f(Arc::make_mut(&mut s.concerts)));
    }

    /// Somebody looks at the page: what is kept at once, then what has grown old.
    pub async fn concerts(&self) {
        self.look_at_concerts(true).await;
    }

    /// For the line on Home: once a week, and only the artists somebody follows or hears most.
    pub(crate) async fn concerts_by_the_way(&self) {
        let last: u64 = lock(&self.store).note(LOOKED).ok().flatten().unwrap_or(0);
        if !self.saver() && now().saturating_sub(last) >= BY_THE_WAY {
            self.look_at_concerts(false).await;
        }
    }

    /// `others`: those near somebody, too.
    async fn look_at_concerts(&self, others: bool) {
        self.show_concerts();
        if !lock(&self.busy).insert(TOURS.into()) {
            return;
        }
        let turn = self.turn();
        self.change_concerts(|c| (c.reading, c.done, c.of) = (Reading::Yes, 0, 0));
        let result = self.ask_concerts(turn, others).await;
        if turn != self.turn() {
            return;
        }
        lock(&self.busy).remove(TOURS);
        if result.is_ok()
            && let Err(e) = lock(&self.store).set_note(LOOKED, &now())
        {
            log::warn!("when the concerts were read is not kept: {e:#}");
        }
        self.change_concerts(|c| c.reading = match result {
            Ok(()) => Reading::No,
            Err(e) => {
                log::warn!("the concerts were not read: {e:#}");
                Reading::Failed(words(&e))
            }
        });
    }

    /// Asks whom the account follows, where that is old. `false`: somebody else is on by now.
    pub(crate) async fn read_followed(&self, turn: u64) -> anyhow::Result<bool> {
        let kept = self.followed();
        if turn == self.turn() && self.yt.session().is_some() && kept.as_ref().is_none_or(|(at, _)| now().saturating_sub(*at) >= FOLLOWED_FOR) {
            match self.yt.followed().await {
                Ok(all) if turn == self.turn() => {
                    let act = |c: Card| Act { id: Some(c.id), name: c.title, picture: c.cover, song: None };
                    self.set_followed(now(), &all.into_iter().map(act).collect::<Vec<_>>());
                }
                Ok(_) => return Ok(false),
                Err(e) if kept.is_none() => return Err(e),
                Err(e) => log::warn!("the followed artists were not read: {e:#}"),
            }
        }
        Ok(turn == self.turn())
    }

    async fn ask_concerts(&self, turn: u64, others: bool) -> anyhow::Result<()> {
        self.somebody().await;
        if !self.read_followed(turn).await? {
            return Ok(());
        }
        self.show_concerts();

        let library = lock(&self.store).library_songs().unwrap_or_default();
        let mut first = in_turn(self.followed().map(|f| f.1).unwrap_or_default(), vec![], &[]);
        first.extend(in_turn(self.most_heard(), vec![], &first));
        // A song of theirs that is here saves the question for one.
        for a in first.iter_mut().filter(|a| a.song.is_none()) {
            a.song = library.iter().find(|t| t.artists.first().is_some_and(|b| b.id.is_some() && b.id == a.id)).map(|t| t.id.clone());
        }
        let tours = self.tours();
        let mut ask: Vec<Act> = first.iter().filter(|a| stale(tours.get(a.key()), false, now())).cloned().collect();
        // Whoever was asked about longest ago, or never, comes first.
        ask.sort_by_key(|a| tours.get(a.key()).map_or(0, |t| t.asked));
        ask.truncate(AT_ONCE);
        // Those of the library that were never looked at.
        let mut names: HashSet<String> = HashSet::new();
        if others && self.near().at.is_some() {
            let own = acts(library.into_iter().map(|t| (t, 1)), usize::MAX);
            let known = own.iter().filter(|a| tours.contains_key(a.key())).count();
            self.change_concerts(|c| (c.looked, c.artists) = (known, own.len()));
            names.extend(own.iter().filter(|a| !tours.contains_key(a.key())).map(|a| a.key().to_owned()));
            let like = first.iter().filter_map(|a| tours.get(a.key())).flat_map(|t| t.similar.clone()).take(ALIKE).collect();
            let more = in_turn(own, like, &first).into_iter().filter(|a| stale(tours.get(a.key()), true, now()));
            ask.extend(more.take(OTHERS_AT_ONCE));
        }

        let count = ask.len();
        log::info!("concerts of {count} artists to ask for");
        let mut wrong = 0;
        for (k, act) in ask.into_iter().enumerate() {
            self.change_concerts(|c| (c.done, c.of) = (k, count));
            if k > 0 {
                tokio::time::sleep(PAUSE).await;
            }
            // What is known of them stays.
            let mut known = self.tours().remove(act.key()).unwrap_or_default();
            known.act = Act { picture: act.picture.or(known.act.picture), song: act.song.or(known.act.song), ..act };
            let answer = self.ask_tour(known).await;
            if turn != self.turn() {
                return Ok(());
            }
            match answer {
                Ok(tour) => {
                    wrong = 0;
                    self.keep_tour(&tour);
                    if names.remove(tour.act.key()) {
                        self.change_concerts(|c| c.looked += 1);
                    }
                    self.show_concerts();
                }
                // One artist can fail for a reason of their own; three in a row do not.
                Err(e) if ytm::offline(&e) || wrong == 2 => return Err(e),
                Err(e) => {
                    log::warn!("no concerts of an artist: {e:#}");
                    wrong += 1;
                }
            }
        }
        Ok(())
    }

    /// Asks YouTube about the artist of a tour, and where the cities are.
    async fn ask_tour(&self, known: Tour) -> anyhow::Result<Tour> {
        let mut tour = Tour { act: known.act, asked: now(), similar: known.similar, ..Default::default() };
        if tour.act.song.is_none() {
            self.read_act(&mut tour).await?;
        }
        // Somebody without a song has no page to look under.
        let Some(song) = tour.act.song.clone() else { return Ok(tour) };
        let Events { all, cut } = self.yt.concerts(&song, &tour.act.name).await?;
        let mut all = dated(all, today());
        if all.is_empty() {
            return Ok(tour);
        }
        let cities: Vec<String> = all.iter().map(|c| c.city.clone()).collect();
        let spots = tokio::task::spawn_blocking(move || places::spots(&cities.iter().map(String::as_str).collect::<Vec<_>>())).await?;
        for (c, at) in all.iter_mut().zip(spots) {
            if at.is_none() {
                log::info!("no such city in the table: {}", c.city);
            }
            c.at = at;
        }
        (tour.all, tour.cut) = (all, cut);
        // Their face, and who is like them: once.
        if tour.act.picture.is_none() || tour.similar.is_empty() {
            tokio::time::sleep(PAUSE).await;
            if let Err(e) = self.read_act(&mut tour).await {
                log::warn!("no picture of an artist: {e:#}");
            }
        }
        Ok(tour)
    }

    /// What the page of an artist says of them.
    async fn read_act(&self, tour: &mut Tour) -> anyhow::Result<()> {
        let Some(id) = tour.act.id.clone().filter(|id| id.starts_with("UC")) else { return Ok(()) };
        let artist = self.yt.artist(&id).await?;
        take(tour, &artist);
        Ok(())
    }

    /// The concerts of an artist whose page is open.
    pub(crate) async fn tour_of(&self, id: &str, artist: &model::Artist) {
        let show = |t: &Tour| {
            let t = Arc::new(seen(t, &self.near(), today()));
            self.change(|s| {
                let open = &s.artists;
                s.tours.retain(|k, _| open.contains_key(k));
                s.tours.insert(id.to_owned(), t);
            });
        };
        let kept = self.tours().remove(id);
        if let Some(t) = &kept {
            show(t);
        }
        let name = format!("tour {id}");
        if !stale(kept.as_ref(), false, now()) || !lock(&self.busy).insert(name.clone()) {
            return;
        }
        let turn = self.turn();
        let mut known = kept.unwrap_or_default();
        known.act = Act { id: Some(id.to_owned()), name: artist.name.clone(), ..Default::default() };
        take(&mut known, artist);
        let answer = self.ask_tour(known).await;
        lock(&self.busy).remove(&name);
        match answer {
            Ok(t) if turn == self.turn() => {
                self.keep_tour(&t);
                show(&t);
            }
            Ok(_) => {}
            Err(e) => log::warn!("no concerts of this artist: {e:#}"),
        }
    }

    // ---- near

    fn set_near(&self, f: impl FnOnce(&mut Near)) {
        let mut near = (*self.near()).clone();
        f(&mut near);
        if let Err(e) = near.write(&self.data) {
            log::warn!("where somebody is, is not kept: {e:#}");
        }
        self.change(|s| s.near = Some(near.into()));
        self.show_concerts();
    }

    /// Takes what somebody typed for the place they are at. Nothing typed: no place.
    pub async fn be_near(&self, typed: String) {
        if typed.trim().is_empty() {
            return self.set_near(|n| (n.place, n.at, n.wrong) = Default::default());
        }
        let asked = typed.clone();
        let found = tokio::task::spawn_blocking(move || places::place(&asked)).await.ok().flatten();
        self.set_near(|n| match found {
            Some((place, at)) => (n.place, n.at, n.wrong) = (place, Some(at), None),
            None => n.wrong = Some(typed.trim().to_owned()),
        });
    }

    pub fn within(&self, miles: Option<u32>) {
        self.set_near(|n| n.miles = miles);
    }
}

/// What the page of an artist says of them.
fn take(tour: &mut Tour, artist: &model::Artist) {
    let act = &mut tour.act;
    act.picture = artist.picture.clone().or(act.picture.take());
    // A song they only take part in could have the concerts of somebody else under it.
    let own = artist.songs.iter().find(|s| s.artists.first().is_none_or(|a| a.name == artist.name)).or(artist.songs.first());
    act.song = own.map(|s| s.id.clone()).or(act.song.take());
    let like = artist.shelves.iter().find(|s| s.title == "Fans might also like").map(|s| s.cards.as_slice()).unwrap_or_default();
    tour.similar = like.iter().map(|c| Act { id: Some(c.id.clone()), name: c.title.clone(), picture: c.cover.clone(), song: None }).collect();
}

/// "Radiohead, Low, Enya and 9 more".
pub fn names(all: &[String], most: usize) -> String {
    let more = all.len().saturating_sub(most);
    let shown = &all[..all.len() - more];
    match (shown, more) {
        ([], _) => String::new(),
        ([one], 0) => one.clone(),
        ([rest @ .., last], 0) => format!("{} and {last}", rest.join(", ")),
        _ => format!("{} and {more} more", shown.join(", ")),
    }
}

/// What to say where nothing is near.
pub fn nothing_near(c: &Concerts, near: &Near) -> String {
    let within = near.miles.map(|m| format!(" within {m} miles")).unwrap_or_default();
    match (c.looked, c.artists) {
        (_, 0) => format!("Nothing{within} so far. The artists of the playlists you open here are looked up."),
        (a, b) if a >= b => format!("Nothing{within} now. All {b} artists of your playlists were looked up, and artists like yours."),
        (a, b) => format!("Nothing{within} so far. {a} of the {b} artists of your playlists were looked up. Come back later: each time, about {OTHERS_AT_ONCE} more are."),
    }
}

/// "3 concerts, the next one on May 6 in Miami Beach, FL".
pub fn summary(t: &Tour) -> String {
    let Some(c) = t.all.first() else { return "No concerts".into() };
    let place = if c.city.is_empty() { String::new() } else { format!(" in {}", c.city) };
    let on = format!("{}{place}", c.date.format("%b %-d"));
    match t.all.len() {
        1 => format!("One concert, on {on}"),
        n => format!("{n} concerts, the next one on {on}"),
    }
}

/// The line on Home, of artists somebody follows or hears most: "2 concerts near you", and "Low on
/// May 6 in Miami Beach, FL". `None` without a concert.
pub fn on_home(c: &Concerts) -> Option<(String, String)> {
    let all: Vec<(&Tour, &Concert)> = c.followed.tours.iter().chain(&c.heard.tours).flat_map(|t| t.all.iter().map(|x| (&**t, x))).collect();
    let near: Vec<_> = all.iter().copied().filter(|(_, x)| x.near).collect();
    let (of, whose) = if near.is_empty() { (all, "of artists you hear") } else { (near, "near you") };
    let (t, x) = of.iter().min_by_key(|(_, x)| x.date)?;
    let place = if x.city.is_empty() { String::new() } else { format!(" in {}", x.city) };
    let count = if of.len() == 1 { "A concert".into() } else { format!("{} concerts", of.len()) };
    Some((format!("{count} {whose}"), format!("{} on {}{place}", t.act.name, x.date.format("%b %-d"))))
}

/// "80 miles".
pub fn distance(miles: u32) -> String {
    match miles {
        0 => "In your city".into(),
        1 => "1 mile".into(),
        n => format!("{n} miles"),
    }
}

#[cfg(feature = "demo")]
pub mod demo {
    //! Made-up concerts for the desktop's demo.
    use super::*;

    pub fn tour(act: Act, all: Vec<Concert>, cut: bool) -> Tour {
        Tour { act, all, cut, ..Default::default() }
    }

    pub fn concert(date: NaiveDate, time: &str, city: &str, venue: &str, sellers: &[&str], miles: Option<u32>) -> Concert {
        let sellers = sellers.iter().map(|s| Seller { name: (*s).into(), url: "https://example.com".into() }).collect();
        Concert { date, time: time.into(), city: city.into(), venue: venue.into(), sellers, at: None, miles, near: miles.is_some_and(|m| m <= 100) }
    }
}

#[cfg(test)]
mod tests {
    use model::Link;

    use super::*;

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn event(month: u32, day: u32, weekday: &str) -> Event {
        Event { month, day, weekday: weekday.into(), ..Default::default() }
    }

    fn act(name: &str) -> Act {
        Act { id: Some(format!("UC{name}")), name: name.into(), ..Default::default() }
    }

    #[test]
    fn home_names_the_next_concert_and_a_near_one_before_it() {
        let tour = |name: &str, all: Vec<Concert>| Arc::new(Tour { act: act(name), all, ..Default::default() });
        let mut c = Concerts::default();
        assert_eq!(on_home(&c), None);
        c.heard.tours = vec![tour("Low", vec![concert("2027-05-06", None)])];
        assert_eq!(on_home(&c), Some(("A concert of artists you hear".into(), "Low on May 6".into())));
        c.followed.tours = vec![tour("Enya", vec![concert("2027-04-01", None), Concert { city: "Tampa, FL".into(), near: true, ..concert("2027-07-09", None) }])];
        assert_eq!(on_home(&c), Some(("A concert near you".into(), "Enya on Jul 9 in Tampa, FL".into())));
        c.followed.tours = vec![tour("Enya", vec![concert("2027-04-01", None)])];
        assert_eq!(on_home(&c), Some(("2 concerts of artists you hear".into(), "Enya on Apr 1".into())));
    }

    fn concert(date: &str, at: Option<Spot>) -> Concert {
        Concert { date: day(date), time: String::new(), city: String::new(), venue: String::new(), sellers: vec![], at, miles: None, near: false }
    }

    fn tour(name: &str, all: Vec<Concert>) -> (String, Tour) {
        (format!("UC{name}"), Tour { act: act(name), all, ..Default::default() })
    }

    #[test]
    fn the_day_of_the_week_tells_the_year() {
        let today = day("2026-12-30");
        assert_eq!(date(&event(5, 6, "Thu"), today), Some(day("2027-05-06")));
        assert_eq!(date(&event(12, 31, "Thu"), today), Some(day("2026-12-31")));
        assert_eq!(date(&event(12, 29, "Tue"), today), Some(day("2026-12-29")), "still that day elsewhere");
        assert_eq!(date(&event(5, 6, "Sat"), today), Some(day("2028-05-06")), "more than a year ahead");
        assert_eq!(date(&event(5, 6, ""), today), Some(day("2027-05-06")));
        assert_eq!(date(&event(2, 29, "Tue"), today), Some(day("2028-02-29")));
        assert_eq!(date(&event(2, 30, "Tue"), today), None);
    }

    #[test]
    fn who_is_heard_most_comes_first() {
        let song = |id: &str, by: &str| Track { id: id.into(), artists: vec![Link { name: by.into(), id: None }], ..Default::default() };
        let all = acts([(song("a", "Nora"), 2), (song("b", "Mira"), 1), (song("c", "Mira"), 4), (song("d", "Sol"), 1), (Track::default(), 9)], 2);
        assert_eq!(all.iter().map(|a| (a.name.as_str(), a.song.as_deref())).collect::<Vec<_>>(), [("Mira", Some("b")), ("Nora", Some("a"))]);
        let names = |a: Vec<Act>| a.into_iter().map(|a| a.name).collect::<String>();
        assert_eq!(names(in_turn(vec![act("a"), act("b"), act("c")], vec![act("d"), act("a")], &[act("b")])), "adc");
    }

    #[test]
    fn distance_leaves_out_only_the_others() {
        let (miami, tampa, oslo) = ((25.77, -80.19), (27.95, -82.46), (59.91, 10.75));
        let today = day("2026-12-30");
        let tours: HashMap<String, Tour> = [
            tour("a", vec![concert("2026-12-01", Some(miami)), concert("2027-02-01", Some(oslo)), concert("2027-03-01", Some(miami))]),
            tour("b", vec![concert("2027-01-05", Some(oslo)), concert("2027-01-07", None)]),
            tour("c", vec![concert("2027-01-09", Some(oslo)), concert("2027-04-01", Some(miami))]),
            tour("d", vec![]),
        ]
        .into();
        let near = Near { place: "Tampa, FL".into(), at: Some(tampa), miles: Some(250), wrong: None };
        let first = part(&[act("a"), act("b"), act("d"), act("never asked")], &tours, &near, today);
        assert_eq!(first.quiet, ["d"]);
        let days = |p: &Part| p.tours.iter().map(|t| (t.act.name.clone(), t.all.iter().map(|c| c.near).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!(days(&first), [("b".into(), vec![false, false]), ("a".into(), vec![false, true])], "all of them, but what is over");
        let above = HashSet::from(["UCa", "UCb"]);
        assert_eq!(days(&others(&above, &tours, &near, today)), [("c".into(), vec![true])]);
        let any = Near { miles: None, ..near };
        assert_eq!(days(&others(&above, &tours, &any, today)), [("c".into(), vec![false, false])]);
        assert_eq!(others(&above, &tours, &Near::default(), today), Part::default());
    }

    #[test]
    fn names_and_numbers_are_said_in_words() {
        let all: Vec<String> = ["Low", "Enya", "Nora"].map(str::to_owned).into();
        assert_eq!((names(&all, 5), names(&all, 2), names(&all[..1], 2)), ("Low, Enya and Nora".into(), "Low, Enya and 1 more".into(), "Low".into()));
        let mut t = tour("a", vec![concert("2027-05-06", None)]).1;
        t.all[0].city = "Oslo, Norway".into();
        assert_eq!(summary(&t), "One concert, on May 6 in Oslo, Norway");
    }

    #[test]
    fn where_somebody_is_stays() {
        let dir = std::env::temp_dir().join(format!("near-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Near::read(&dir), Near::default());
        let any = Near { place: "Tampa, FL".into(), at: Some((27.95, -82.46)), miles: None, wrong: None };
        any.write(&dir).unwrap();
        assert_eq!(Near::read(&dir), any);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
