//! Changes to the account: songs put into playlists and taken out, new playlists, likes.
//!
//! The window shows a change at once; YouTube hears of it behind that. A song taken out is
//! only taken out there when nobody pressed Undo for a while, so that Undo brings it back
//! with its place, its day and the person who added it.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use model::{Added, Playlist, Rating, Track};
use store::Kept;

use crate::arrange::stays;
use crate::backend::{Reading, Songs, Worker, lock, now, words};

/// How long Undo is offered.
pub const UNDO_S: f64 = 7.0;
/// A little longer: a click in the last moment still counts.
const WAIT: Duration = Duration::from_millis(7_500);
pub(crate) const ADD_LIST: &str = "add list";

/// The playlist that gets songs with one click.
#[derive(Clone, Debug, PartialEq)]
pub struct AddList {
    pub id: String,
    pub title: String,
    /// The songs in it, by their ids.
    pub songs: Arc<HashSet<String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Add { list: String, song: Track },
    TakeOut { list: String, song: String },
    /// A new playlist, with a first song in it.
    NewList { title: String, song: Option<Track> },
    /// One click on Add goes there from now on.
    AddHere(String),
    /// No playlist gets songs with one click: Add asks where to put each.
    AddNowhere,
    /// Keeps a playlist at the top, or no longer.
    Pin { list: String, on: bool },
    /// Puts a playlist at this place among the pinned ones, or among the others.
    Place { list: String, to: usize },
    /// One's own playlist is deleted at YouTube, for good; another leaves the library.
    DeleteList(String),
    Rate(Track, Rating),
    Undo(Undo),
    /// Somebody looks at the playlists for this song: which ones have it?
    Where(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Undo {
    TakeOut { list: String, song: String },
    /// Leaves a song in that was about to go, by the number of its going.
    Keep(u64),
}

/// Words for the window about what just happened.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    /// New each time.
    pub number: u64,
    pub text: String,
    pub undo: Option<Undo>,
}

/// A song that is out of its list here, and not yet at YouTube.
pub struct Going {
    number: u64,
    pub list: String,
    pub song: Track,
    at: usize,
}

impl Worker {
    pub fn say(&self, text: String, undo: Option<Undo>) {
        let number = self.number();
        self.change(|s| s.news = Some(News { number, text, undo }));
    }

    pub async fn edit(self: &Arc<Self>, e: Edit) {
        match e {
            Edit::Add { list, song } => self.add(&list, song).await,
            Edit::TakeOut { list, song } => self.take_out(&list, &song, true),
            Edit::NewList { title, song } => self.new_list(&title, song).await,
            Edit::AddHere(id) => {
                if let Err(e) = lock(&self.store).set_note(ADD_LIST, &id) {
                    log::warn!("the choice is not kept: {e:#}");
                }
                self.show_lists(&self.theirs());
                self.say(format!("One click on Add now goes to {}", self.title(&id)), None);
                self.open(&id).await;
            }
            Edit::AddNowhere => {
                // Empty, and not gone: nobody is asked again for a choice that was made.
                if let Err(e) = lock(&self.store).set_note(ADD_LIST, &"") {
                    log::warn!("the choice is not kept: {e:#}");
                }
                self.show_lists(&self.theirs());
                self.say("Add asks where to put a song from now on".into(), None);
            }
            Edit::Pin { list, on } => self.pin(&list, on),
            Edit::Place { list, to } => self.place(&list, to),
            Edit::DeleteList(id) => self.delete_list(&id).await,
            Edit::Rate(song, r) => self.rate(song, r).await,
            Edit::Undo(Undo::TakeOut { list, song }) => self.take_out(&list, &song, false),
            Edit::Undo(Undo::Keep(number)) => self.keep(number),
            Edit::Where(song) => self.find(song),
        }
    }

    // ---- the list for one click

    /// Which one it is, and what is in it as far as we know.
    pub fn show_add_list(&self) {
        let id = lock(&self.store).note::<String>(ADD_LIST).ok().flatten();
        let list = id.and_then(|id| {
            let title = self.title(&id);
            // One that left the library is no place to put songs.
            (!title.is_empty()).then(|| AddList { songs: Arc::new(self.ids(&id)), title, id })
        });
        self.change(|s| s.add_list = list);
    }

    fn ids(&self, list: &str) -> HashSet<String> {
        let all = |t: &[Track]| t.iter().map(|t| t.id.clone()).collect();
        // The songs on the screen are newer than the ones on disk, unless they still come in.
        let shown = lock(&self.shown).songs.get(list).filter(|s| s.reading != Reading::Yes).map(|s| s.tracks.clone());
        if let Some(t) = shown {
            return all(&t);
        }
        lock(&self.store).playlist(list).ok().flatten().map(|k| all(&k.tracks)).unwrap_or_default()
    }

    /// After a list changed.
    pub fn songs_changed(&self, list: &str) {
        let ours = lock(&self.shown).add_list.as_ref().is_some_and(|a| a.id == list);
        if ours {
            let songs = Arc::new(self.ids(list));
            self.change(|s| {
                if let Some(a) = &mut s.add_list {
                    a.songs = songs;
                }
            });
        }
        // A download follows its playlist.
        if lock(&self.shown).downloads.contains_key(list) {
            self.look_at_downloads();
        }
        let looked = lock(&self.shown).holding.as_ref().map(|h| h.0.clone());
        if let Some(song) = looked {
            self.find(song);
        }
    }

    fn find(&self, song: String) {
        let lists: HashSet<String> = lock(&self.store).lists_with(&song).unwrap_or_default().into_iter().collect();
        self.change(|s| s.holding = Some((song, Arc::new(lists))));
    }

    // ---- songs in and out

    /// Changes a list here: what is shown of it, and what is kept. `by`: how many more
    /// songs YouTube will say it has.
    fn change_list(&self, list: &str, by: isize, f: impl Fn(&mut Vec<Track>)) {
        self.change(|s| {
            if let Some(songs) = s.songs.get_mut(list) {
                f(Arc::make_mut(&mut songs.tracks));
                if songs.reading != Reading::Yes {
                    songs.total = Some(songs.tracks.len());
                }
            }
        });
        let mut store = lock(&self.store);
        let kept = store.playlist(list).ok().flatten();
        if let Some(Kept { title, mut tracks, read_at, said }) = kept {
            f(&mut tracks);
            let said = said.map(|n| n.saturating_add_signed(by));
            if let Err(e) = store.set_playlist(list, &Kept { title, tracks, read_at, said }) {
                log::warn!("the change is not kept: {e:#}");
            }
        }
        drop(store);
        self.songs_changed(list);
    }

    async fn add(self: &Arc<Self>, list: &str, song: Track) {
        let title = self.title(list);
        let id = song.id.clone();
        // Taken out a moment ago: then it only stays.
        let going = lock(&self.going).iter().find(|g| g.list == list && g.song.id == id).map(|g| g.number);
        if let Some(number) = going {
            return self.keep(number);
        }
        if self.ids(list).contains(&id) {
            return self.say(format!("{title} has it already"), None);
        }
        let ours = Track { set_id: None, added: Added { at: Some(now()), by: None }, ..song };
        self.change_list(list, 1, |t| t.insert(place(t), ours.clone()));
        let undo = Undo::TakeOut { list: list.into(), song: id.clone() };
        self.say(format!("Added to {title}"), Some(undo));
        match self.yt.add_to_playlist(list, &id).await {
            Ok(Some(entry)) => self.change_list(list, 0, |t| {
                if let Some(t) = t.iter_mut().find(|t| t.id == id && t.set_id.is_none()) {
                    t.set_id = Some(entry.clone());
                }
            }),
            Ok(None) => {
                // It was there, added somewhere else meanwhile: read the list as it is.
                self.read_again(list);
                self.open(list).await;
            }
            Err(e) => {
                log::warn!("not added: {e:#}");
                self.change_list(list, -1, |t| t.retain(|t| t.id != id || t.set_id.is_some()));
                self.say(format!("It was not added to {title}. {}", words(&e)), None);
            }
        }
    }

    /// Takes a song out here, and at YouTube a while later. `offer` Undo: not when this is one.
    fn take_out(self: &Arc<Self>, list: &str, song: &str, offer: bool) {
        let tracks = lock(&self.shown).songs.get(list).map(|s| s.tracks.clone());
        let tracks = tracks.or_else(|| Some(Arc::new(lock(&self.store).playlist(list).ok()??.tracks)));
        let Some(tracks) = tracks else { return };
        // It can be in a shared list twice, once from somebody else.
        let Some(at) = tracks.iter().position(|t| t.id == song && t.can_go()) else {
            if tracks.iter().any(|t| t.id == song) {
                self.say(format!("Only the person who added it can take it out of {}", self.title(list)), None);
            }
            return;
        };
        let track = tracks[at].clone();
        let number = self.number();
        lock(&self.going).push(Going { number, list: list.into(), song: track.clone(), at });
        self.change_list(list, -1, |t| {
            if let Some(k) = t.iter().position(|t| t.id == track.id && t.set_id == track.set_id) {
                t.remove(k);
            }
        });
        self.say(format!("Taken out of {}", self.title(list)), offer.then_some(Undo::Keep(number)));
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(if offer { WAIT } else { Duration::ZERO }).await;
            me.gone(number).await;
        });
    }

    fn keep(&self, number: u64) {
        let mut going = lock(&self.going);
        let Some(k) = going.iter().position(|g| g.number == number) else { return };
        let g = going.remove(k);
        drop(going);
        self.change_list(&g.list, 1, |t| t.insert(g.at.min(t.len()), g.song.clone()));
        self.say(format!("Back in {}", self.title(&g.list)), None);
    }

    async fn gone(&self, number: u64) {
        let g = {
            let mut going = lock(&self.going);
            let Some(k) = going.iter().position(|g| g.number == number) else { return };
            going.remove(k)
        };
        let result = match self.entry(&g).await {
            Ok(Some(entry)) => self.yt.remove_from_playlist(&g.list, &g.song.id, &entry).await,
            // Somebody else was faster.
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            log::warn!("not taken out: {e:#}");
            self.change_list(&g.list, 1, |t| t.insert(g.at.min(t.len()), g.song.clone()));
            self.say(format!("It is still in {}. {}", self.title(&g.list), words(&e)), None);
        }
    }

    /// The entry's id. A song added a moment ago may have got one after it was taken out.
    async fn entry(&self, g: &Going) -> anyhow::Result<Option<String>> {
        if let Some(id) = &g.song.set_id {
            return Ok(Some(id.clone()));
        }
        let (_, tracks) = self.yt.playlist(&g.list).await?;
        Ok(tracks.into_iter().find(|t| t.id == g.song.id).and_then(|t| t.set_id))
    }

    /// Before Lyrivo closes, what was taken out goes.
    pub async fn finish(&self) {
        let all: Vec<u64> = lock(&self.going).iter().map(|g| g.number).collect();
        for number in all {
            self.gone(number).await;
        }
    }

    /// Lists that come from YouTube still have the songs that are about to go.
    pub fn without_going(&self, list: &str, tracks: &mut Vec<Track>) {
        let going = lock(&self.going);
        let out = |t: &Track| going.iter().any(|g| g.list == list && g.song.id == t.id && g.song.set_id == t.set_id);
        tracks.retain(|t| !out(t));
    }

    async fn new_list(self: &Arc<Self>, title: &str, song: Option<Track>) {
        let title = title.trim();
        if title.is_empty() {
            return;
        }
        match self.yt.create_playlist(title).await {
            Ok(id) => {
                let list = Playlist { id: id.clone(), title: title.into(), subtitle: "0 tracks".into(), cover: None, own: true, adds: true };
                let songs = Songs { title: title.into(), total: Some(0), ..Default::default() };
                // After Liked Music, where YouTube puts it too.
                let mut lists = self.theirs();
                lists.insert(lists.len().min(1), list);
                self.change(|s| drop(s.songs.insert(id.clone(), songs)));
                let kept = {
                    let mut store = lock(&self.store);
                    let empty = Kept { title: title.into(), tracks: vec![], read_at: now(), said: Some(0) };
                    store.set_playlists(&lists).and_then(|()| store.set_playlist(&id, &empty))
                };
                if let Err(e) = kept {
                    log::warn!("the new playlist is not kept: {e:#}");
                }
                self.show_lists(&lists);
                match song {
                    Some(s) => self.add(&id, s).await,
                    None => self.say(format!("{title} is made"), None),
                }
            }
            Err(e) => {
                log::warn!("no new playlist: {e:#}");
                self.say(format!("The playlist was not made. {}", words(&e)), None);
            }
        }
    }

    async fn delete_list(&self, id: &str) {
        let turn = self.turn();
        let found = lock(&self.shown).lists.iter().find(|l| l.id == id).cloned();
        let Some(Playlist { title, own, .. }) = found.filter(|_| !stays(id)) else { return };
        let answer = if own { self.yt.delete_playlist(id).await } else { self.yt.leave_playlist(id).await };
        if let Err(e) = answer {
            log::warn!("not deleted: {e:#}");
            let what = if own { "was not deleted" } else { "is still in your library" };
            return self.say(format!("{title} {what}. {}", words(&e)), None);
        }
        if turn != self.turn() {
            return;
        }
        // Songs on their way out of it have nowhere to leave any more.
        lock(&self.going).retain(|g| g.list != id);
        let mut lists = self.theirs();
        lists.retain(|l| l.id != id);
        if let Err(e) = lock(&self.store).set_playlists(&lists) {
            log::warn!("the playlists are not kept: {e:#}");
        }
        self.read_again(id);
        self.change(|s| drop(s.songs.remove(id)));
        self.unarrange(id);
        if lock(&self.shown).downloads.contains_key(id) {
            self.undownload(id).await;
        }
        self.say(if own { format!("{title} is deleted") } else { format!("{title} is out of your library") }, None);
    }

    // ---- likes

    async fn rate(&self, song: Track, r: Rating) {
        let before = lock(&self.shown).ratings.get(&song.id).copied().unwrap_or_default();
        self.know([(song.id.as_str(), r)]);
        match self.yt.rate(&song.id, r).await {
            Ok(()) => {
                let text = match r {
                    Rating::Like => "Liked. YouTube will play more like it",
                    Rating::Dislike => "Disliked. YouTube will play less like it",
                    Rating::None if before == Rating::Dislike => "Dislike taken back",
                    Rating::None => "Like taken back",
                };
                self.say(text.into(), None);
                // Liked Music is another list now.
                self.read_again("LM");
            }
            Err(e) => {
                log::warn!("not rated: {e:#}");
                self.know([(song.id.as_str(), before)]);
                self.say(format!("YouTube did not take it. {}", words(&e)), None);
            }
        }
    }

    /// Takes over what YouTube said about songs.
    pub fn know<'a>(&self, all: impl IntoIterator<Item = (&'a str, Rating)>) {
        let known = lock(&self.shown).ratings.clone();
        let new: Vec<(&str, Rating)> = all.into_iter().filter(|(song, r)| known.get(*song) != Some(r)).collect();
        if new.is_empty() {
            return;
        }
        drop(known);
        if let Err(e) = lock(&self.store).set_ratings(new.iter().copied()) {
            log::warn!("ratings are not kept: {e:#}");
        }
        self.change(|s| Arc::make_mut(&mut s.ratings).extend(new.iter().map(|(song, r)| ((*song).to_owned(), *r))));
    }
}

/// Where YouTube will show a new song: at the top of a list with the newest first, at the
/// end of any other.
fn place(tracks: &[Track]) -> usize {
    let day = |t: Option<&Track>| t.and_then(|t| t.added.at);
    match (day(tracks.first()), day(tracks.last())) {
        (Some(first), Some(last)) if first > last => 0,
        _ => tracks.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Folders;
    use crate::system::Memory;

    /// A worker nobody signed in to: what it asks YouTube for fails before it leaves.
    fn worker(name: &str) -> (Arc<Worker>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("edits-test-{name}-{}", std::process::id()));
        let folders = Folders { cache: dir.join("cache"), data: dir.join("data"), config: dir.join("config") };
        let w = Worker::new(&folders, Default::default(), crate::deck::line().0, Arc::new(Memory::default())).unwrap();
        let song = |id: &str| Track { id: id.into(), title: id.into(), set_id: Some(format!("s-{id}")), ..Default::default() };
        let list = Playlist { id: "L".into(), title: "Ours".into(), own: true, adds: true, ..Default::default() };
        let kept = Kept { title: "Ours".into(), tracks: ["a", "b", "c"].map(song).into(), read_at: 1, said: Some(4) };
        {
            let mut store = lock(&w.store);
            store.set_playlists(std::slice::from_ref(&list)).unwrap();
            store.set_playlist("L", &kept).unwrap();
            store.set_note(ADD_LIST, &"L").unwrap();
        }
        w.change(|s| s.lists = vec![list].into());
        w.show_add_list();
        (Arc::new(w), dir)
    }

    fn songs(w: &Worker) -> (String, Option<usize>) {
        let kept = lock(&w.store).playlist("L").unwrap().unwrap();
        (kept.tracks.iter().map(|t| t.id.as_str()).collect(), kept.said)
    }

    fn in_list(w: &Worker, song: &str) -> bool {
        lock(&w.shown).add_list.as_ref().unwrap().songs.contains(song)
    }

    fn news(w: &Worker) -> News {
        lock(&w.shown).news.clone().unwrap()
    }

    #[tokio::test]
    async fn undo_brings_a_song_back_to_its_place() {
        let (w, dir) = worker("undo");
        w.edit(Edit::TakeOut { list: "L".into(), song: "b".into() }).await;
        assert_eq!(songs(&w), ("ac".into(), Some(3)));
        assert!(!in_list(&w, "b"));
        // A list that comes from YouTube meanwhile does not bring it back.
        let mut theirs = vec![Track { id: "b".into(), set_id: Some("s-b".into()), ..Default::default() }];
        w.without_going("L", &mut theirs);
        assert!(theirs.is_empty());
        let undo = news(&w).undo.unwrap();
        w.edit(Edit::Undo(undo.clone())).await;
        assert_eq!(songs(&w), ("abc".into(), Some(4)));
        assert!(in_list(&w, "b"));
        // Pressed twice, it does nothing more.
        w.edit(Edit::Undo(undo)).await;
        assert_eq!(songs(&w).0, "abc");
        // Windows keeps the folder while the library in it is still open.
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn what_youtube_refuses_is_taken_back_here_and_said() {
        let (w, dir) = worker("refused");
        w.edit(Edit::Add { list: "L".into(), song: Track { id: "d".into(), ..Default::default() } }).await;
        assert_eq!(songs(&w), ("abc".into(), Some(4)));
        assert!(news(&w).text.starts_with("It was not added to Ours."), "{}", news(&w).text);
        w.edit(Edit::TakeOut { list: "L".into(), song: "a".into() }).await;
        w.finish().await;
        assert_eq!(songs(&w), ("abc".into(), Some(4)));
        assert!(news(&w).text.starts_with("It is still in Ours."));
        let song = Track { id: "a".into(), ..Default::default() };
        w.edit(Edit::Rate(song, Rating::Like)).await;
        assert_eq!(lock(&w.shown).ratings.get("a"), Some(&Rating::None));
        // Windows keeps the folder while the library in it is still open.
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_song_somebody_else_added_stays_in_a_shared_list() {
        let (w, dir) = worker("shared");
        let by = |id: &str| Added { at: None, by: Some(Arc::new(model::Person { id: id.into(), name: id.into(), picture: None })) };
        let theirs = Track { id: "a".into(), title: "a".into(), added: by("Sam"), ..Default::default() };
        let mine = Track { set_id: Some("s-a".into()), added: by("Robin"), ..theirs.clone() };
        let keep = |tracks| lock(&w.store).set_playlist("L", &Kept { title: "Ours".into(), tracks, read_at: 1, said: None }).unwrap();
        keep(vec![theirs.clone()]);
        w.edit(Edit::TakeOut { list: "L".into(), song: "a".into() }).await;
        assert_eq!((songs(&w).0.as_str(), news(&w).undo), ("a", None));
        assert_eq!(news(&w).text, "Only the person who added it can take it out of Ours");
        keep(vec![theirs.clone(), mine]);
        w.edit(Edit::TakeOut { list: "L".into(), song: "a".into() }).await;
        assert_eq!(lock(&w.store).playlist("L").unwrap().unwrap().tracks, [theirs]);
        // Windows keeps the folder while the library in it is still open.
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn adding_what_was_just_taken_out_only_keeps_it() {
        let (w, dir) = worker("again");
        w.edit(Edit::TakeOut { list: "L".into(), song: "a".into() }).await;
        w.edit(Edit::Add { list: "L".into(), song: Track { id: "a".into(), ..Default::default() } }).await;
        assert_eq!(songs(&w).0, "abc");
        assert!(lock(&w.going).is_empty());
        w.edit(Edit::Add { list: "L".into(), song: Track { id: "a".into(), ..Default::default() } }).await;
        assert_eq!((songs(&w).0.as_str(), news(&w).text.as_str()), ("abc", "Ours has it already"));
        // Windows keeps the folder while the library in it is still open.
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_order_is_kept_and_a_list_youtube_does_not_delete_stays() {
        let (w, dir) = worker("order");
        let more = ["LM", "L", "M", "N"].map(|id| Playlist { id: id.into(), title: id.into(), own: id != "LM", ..Default::default() });
        lock(&w.store).set_playlists(&more).unwrap();
        let shown = |w: &Worker| lock(&w.shown).lists.iter().map(|l| l.id.clone()).collect::<Vec<_>>();
        w.edit(Edit::Pin { list: "N".into(), on: true }).await;
        assert_eq!(shown(&w), ["L", "N", "LM", "M"]);
        w.edit(Edit::Place { list: "M".into(), to: 0 }).await;
        assert_eq!(shown(&w), ["L", "N", "M", "LM"]);
        // As after a start.
        w.show_kept();
        assert_eq!((shown(&w), lock(&w.shown).pinned.to_vec()), (vec!["L".into(), "N".into(), "M".into(), "LM".into()], vec!["N".to_owned()]));
        w.edit(Edit::AddNowhere).await;
        assert_eq!(shown(&w), ["N", "M", "LM", "L"]);
        let none = |w: &Worker| {
            let s = lock(&w.shown).clone();
            (s.add_list.is_none(), s.no_default)
        };
        assert_eq!(none(&w), (true, true));
        w.show_kept();
        assert_eq!(none(&w), (true, true), "it is not forgotten with the next start");
        w.edit(Edit::AddHere("L".into())).await;
        assert_eq!((shown(&w)[0].as_str(), none(&w)), ("L", (false, false)));
        w.edit(Edit::DeleteList("M".into())).await;
        assert!(news(&w).text.starts_with("M was not deleted."), "{}", news(&w).text);
        assert_eq!(shown(&w).len(), 4);
        let number = news(&w).number;
        w.edit(Edit::DeleteList("LM".into())).await;
        assert_eq!(news(&w).number, number, "nobody is asked to delete the liked songs");
        // Windows keeps the folder while the library in it is still open.
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_new_song_goes_where_the_newest_are() {
        let list = |days: &[Option<u64>]| -> Vec<Track> {
            days.iter().map(|d| Track { added: Added { at: *d, by: None }, ..Default::default() }).collect()
        };
        assert_eq!(place(&list(&[Some(9), Some(5), Some(1)])), 0);
        assert_eq!(place(&list(&[Some(1), Some(5), Some(9)])), 3);
        assert_eq!(place(&list(&[Some(4), Some(4)])), 2);
        assert_eq!(place(&list(&[None, None])), 2);
        assert_eq!(place(&[]), 0);
    }
}
