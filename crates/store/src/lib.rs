//! What Lyrivo keeps on disk between runs: the playlists with their songs in order, covers,
//! and small things like the queue and the last position. No network and no UI here.
//!
//! Everything in it can be read again from YouTube, but the plays. A database that cannot
//! be opened is therefore put aside and a new one begun.

mod covers;
pub mod sounds;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use model::{Added, Lyrics, Person, Playlist, Rating, Track, Translation};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub use covers::Covers;

/// One step for each version, in order. Never change one that was released: add another.
const STEPS: [&str; 6] = ["
CREATE TABLE song (
    id TEXT PRIMARY KEY, title TEXT NOT NULL, artists TEXT NOT NULL, album TEXT, seconds INTEGER, cover TEXT
) WITHOUT ROWID;
CREATE TABLE playlist (
    id TEXT PRIMARY KEY, title TEXT NOT NULL, subtitle TEXT NOT NULL, cover TEXT,
    -- its place in the library; NULL when it is not in there
    place INTEGER,
    -- when all its songs were last read, in seconds since 1970, and how many YouTube said
    -- there are: it counts some that nobody can play and that it does not list
    read_at INTEGER, said INTEGER
) WITHOUT ROWID;
CREATE TABLE entry (
    playlist TEXT NOT NULL, place INTEGER NOT NULL, song TEXT NOT NULL, set_id TEXT,
    PRIMARY KEY (playlist, place)
) WITHOUT ROWID;
CREATE INDEX entry_song ON entry (song);
CREATE TABLE play (song TEXT NOT NULL, at INTEGER NOT NULL);
CREATE INDEX play_at ON play (at);
CREATE TABLE note (name TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
", "
-- value is NULL where nobody has lyrics for the song
CREATE TABLE lyrics (song TEXT PRIMARY KEY, value TEXT, at INTEGER NOT NULL) WITHOUT ROWID;
", "
CREATE TABLE person (id TEXT PRIMARY KEY, name TEXT NOT NULL, picture TEXT) WITHOUT ROWID;
ALTER TABLE entry ADD COLUMN added_at INTEGER;
ALTER TABLE entry ADD COLUMN added_by TEXT;
-- lists read before this are read again, to learn it
UPDATE playlist SET read_at = 0 WHERE read_at IS NOT NULL;
", "
ALTER TABLE playlist ADD COLUMN own INTEGER NOT NULL DEFAULT 0;
-- 1 is a like, -1 a dislike, 0 neither; a song that is not here was never asked about
CREATE TABLE rating (song TEXT PRIMARY KEY, value INTEGER NOT NULL) WITHOUT ROWID;
UPDATE playlist SET read_at = 0 WHERE read_at IS NOT NULL;
", "
-- `words` stands for the lyrics it was made from: with others it is of no use
CREATE TABLE translation (song TEXT NOT NULL, lang TEXT NOT NULL, words INTEGER NOT NULL, value TEXT NOT NULL, PRIMARY KEY (song, lang)) WITHOUT ROWID;
", "
ALTER TABLE playlist ADD COLUMN adds INTEGER NOT NULL DEFAULT 0;
UPDATE playlist SET adds = own;
"];

pub struct Store {
    db: Connection,
}

/// A playlist as it was when it was last read whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub title: String,
    pub tracks: Vec<Track>,
    /// Seconds since 1970.
    pub read_at: u64,
    /// How many songs YouTube said it has. It can be more than it then lists.
    pub said: Option<usize>,
}

impl Store {
    pub fn open(file: &Path) -> anyhow::Result<Store> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        match Connection::open(file).map_err(Into::into).and_then(Store::ready) {
            Ok(s) => Ok(s),
            // Made by a newer Lyrivo: it is not ours to put aside.
            Err(e) if e.is::<Newer>() => Err(e),
            Err(e) => {
                log::warn!("{} is put aside: {e:#}", file.display());
                std::fs::rename(file, file.with_extension("broken")).context("the database cannot be opened, nor moved")?;
                Store::ready(Connection::open(file)?)
            }
        }
    }

    /// Kept nowhere, for tests and for when the disk fails.
    pub fn in_memory() -> anyhow::Result<Store> {
        Store::ready(Connection::open_in_memory()?)
    }

    fn ready(mut db: Connection) -> anyhow::Result<Store> {
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        // A crash of the computer can lose the last change, never the file.
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        let version: usize = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > STEPS.len() {
            return Err(Newer.into());
        }
        for (k, step) in STEPS.iter().enumerate().skip(version) {
            let t = db.transaction()?;
            t.execute_batch(step)?;
            t.pragma_update(None, "user_version", k + 1)?;
            t.commit()?;
        }
        Ok(Store { db })
    }

    // ---- playlists

    /// The library's playlists, in YouTube's order.
    pub fn playlists(&self) -> anyhow::Result<Vec<Playlist>> {
        let mut q = self.db.prepare_cached("SELECT id, title, subtitle, cover, own, adds FROM playlist WHERE place IS NOT NULL ORDER BY place")?;
        let rows = q.query_map([], |r| Ok(Playlist { id: r.get(0)?, title: r.get(1)?, subtitle: r.get(2)?, cover: r.get(3)?, own: r.get(4)?, adds: r.get(5)? }))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Takes over the library as it is now. Playlists that left it are forgotten with
    /// their songs.
    pub fn set_playlists(&mut self, all: &[Playlist]) -> anyhow::Result<()> {
        let t = self.db.transaction()?;
        t.execute("UPDATE playlist SET place = NULL", [])?;
        {
            let mut q = t.prepare_cached(
                "INSERT INTO playlist (id, title, subtitle, cover, place, own, adds) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (id) DO UPDATE SET title = ?2, subtitle = ?3, cover = ?4, place = ?5, own = ?6, adds = ?7",
            )?;
            for (k, p) in all.iter().enumerate() {
                q.execute(params![p.id, p.title, p.subtitle, p.cover, k, p.own, p.adds])?;
            }
        }
        t.execute("DELETE FROM entry WHERE playlist IN (SELECT id FROM playlist WHERE place IS NULL)", [])?;
        t.execute("DELETE FROM playlist WHERE place IS NULL", [])?;
        t.commit()?;
        Ok(())
    }

    /// A playlist's songs, if they were ever read whole.
    pub fn playlist(&self, id: &str) -> anyhow::Result<Option<Kept>> {
        let mut q = self.db.prepare_cached("SELECT title, read_at, said FROM playlist WHERE id = ? AND read_at IS NOT NULL")?;
        let Some((title, read_at, said)) = q.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()? else { return Ok(None) };
        let mut q = self.db.prepare_cached(
            "SELECT s.id, s.title, s.artists, s.album, s.seconds, s.cover, e.set_id, e.added_at, e.added_by
             FROM entry e JOIN song s ON s.id = e.song WHERE e.playlist = ? ORDER BY e.place",
        )?;
        let mut people = self.db.prepare_cached("SELECT id, name, picture FROM person")?;
        let people = people.query_map([], |r| Ok(Arc::new(Person { id: r.get(0)?, name: r.get(1)?, picture: r.get(2)? })))?;
        let people: Vec<Arc<Person>> = people.collect::<Result<_, _>>()?;
        let tracks = q.query_map([id], |r| {
            let by: Option<String> = r.get(8)?;
            let by = by.and_then(|id| people.iter().find(|p| p.id == id).cloned());
            Ok(Track {
                id: r.get(0)?,
                title: r.get(1)?,
                artists: json(r, 2)?,
                album: r.get::<_, Option<String>>(3)?.map(|_| json(r, 3)).transpose()?,
                duration_s: r.get(4)?,
                cover: r.get(5)?,
                set_id: r.get(6)?,
                added: Added { at: r.get(7)?, by },
                rating: None,
            })
        })?;
        Ok(Some(Kept { title, read_at, said, tracks: tracks.collect::<Result<_, _>>()? }))
    }

    /// Keeps all songs of a playlist, in order.
    pub fn set_playlist(&mut self, id: &str, list: &Kept) -> anyhow::Result<()> {
        let t = self.db.transaction()?;
        t.execute(
            "INSERT INTO playlist (id, title, subtitle, read_at, said) VALUES (?1, ?2, '', ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET title = ?2, read_at = ?3, said = ?4",
            params![id, list.title, list.read_at, list.said],
        )?;
        t.execute("DELETE FROM entry WHERE playlist = ?", [id])?;
        {
            let mut person = t.prepare_cached("INSERT INTO person VALUES (?1, ?2, ?3) ON CONFLICT (id) DO UPDATE SET name = ?2, picture = ?3")?;
            let mut known: Vec<&Person> = vec![];
            for p in list.tracks.iter().filter_map(|t| t.added.by.as_deref()) {
                if !known.contains(&p) {
                    person.execute(params![p.id, p.name, p.picture])?;
                    known.push(p);
                }
            }
            let mut entry = t.prepare_cached("INSERT INTO entry VALUES (?, ?, ?, ?, ?, ?)")?;
            for (k, s) in list.tracks.iter().enumerate() {
                put_song(&t, s)?;
                entry.execute(params![id, k, s.id, s.set_id, s.added.at, s.added.by.as_ref().map(|p| &p.id)])?;
            }
        }
        // Songs nothing points to any more.
        t.execute("DELETE FROM song WHERE id NOT IN (SELECT song FROM entry) AND id NOT IN (SELECT song FROM play)", [])?;
        t.commit()?;
        Ok(())
    }

    /// Who put songs into each playlist that several people share, whoever added most first.
    pub fn people(&self) -> anyhow::Result<HashMap<String, Vec<String>>> {
        let mut q = self.db.prepare_cached("SELECT e.playlist, p.name FROM entry e JOIN person p ON p.id = e.added_by GROUP BY e.playlist, p.id ORDER BY count(*) DESC, p.name")?;
        let mut all: HashMap<String, Vec<String>> = HashMap::new();
        for row in q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
            let (list, name) = row?;
            all.entry(list).or_default().push(name);
        }
        all.retain(|_, people| people.len() > 1);
        Ok(all)
    }

    /// The kept playlists a song is in.
    pub fn lists_with(&self, song: &str) -> anyhow::Result<Vec<String>> {
        let mut q = self.db.prepare_cached("SELECT DISTINCT playlist FROM entry WHERE song = ?")?;
        Ok(q.query_map([song], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }

    pub fn ratings(&self) -> anyhow::Result<HashMap<String, Rating>> {
        let mut q = self.db.prepare_cached("SELECT song, value FROM rating")?;
        let rating = |n: i64| match n {
            1 => Rating::Like,
            -1 => Rating::Dislike,
            _ => Rating::None,
        };
        Ok(q.query_map([], |r| Ok((r.get(0)?, rating(r.get(1)?))))?.collect::<Result<_, _>>()?)
    }

    pub fn set_ratings<'a>(&mut self, all: impl IntoIterator<Item = (&'a str, Rating)>) -> anyhow::Result<()> {
        let t = self.db.transaction()?;
        {
            let mut q = t.prepare_cached("INSERT INTO rating VALUES (?1, ?2) ON CONFLICT (song) DO UPDATE SET value = ?2")?;
            for (song, r) in all {
                let n = match r {
                    Rating::Like => 1,
                    Rating::Dislike => -1,
                    Rating::None => 0,
                };
                q.execute(params![song, n])?;
            }
        }
        t.commit()?;
        Ok(())
    }

    /// Notes that a song was heard.
    pub fn played(&mut self, song: &Track, now: u64) -> anyhow::Result<()> {
        let t = self.db.transaction()?;
        put_song(&t, song)?;
        t.execute("INSERT INTO play VALUES (?, ?)", params![song.id, now])?;
        t.commit()?;
        Ok(())
    }

    /// Songs heard here, the last one first, each once with the moment it was last heard.
    pub fn heard(&self, most: usize) -> anyhow::Result<Vec<(Track, u64)>> {
        self.songs("JOIN (SELECT song, max(at) AS at FROM play GROUP BY song) p ON p.song = s.id ORDER BY p.at DESC LIMIT ?", "p.at", most)
    }

    /// The same songs with how often each was heard, the most heard one first.
    pub fn plays(&self) -> anyhow::Result<Vec<(Track, u64)>> {
        self.songs("JOIN (SELECT song, count(*) AS n, max(at) AS at FROM play GROUP BY song) p ON p.song = s.id ORDER BY p.n DESC, p.at DESC LIMIT ?", "p.n", usize::MAX >> 1)
    }

    /// Liked songs, in no order.
    pub fn liked(&self) -> anyhow::Result<Vec<Track>> {
        Ok(self.songs("JOIN rating r ON r.song = s.id WHERE r.value = 1 LIMIT ?", "0", usize::MAX >> 1)?.into_iter().map(|s| s.0).collect())
    }

    /// Every song of the library's playlists, once.
    pub fn library_songs(&self) -> anyhow::Result<Vec<Track>> {
        let from = "WHERE s.id IN (SELECT e.song FROM entry e JOIN playlist p ON p.id = e.playlist WHERE p.place IS NOT NULL) LIMIT ?";
        Ok(self.songs(from, "0", usize::MAX >> 1)?.into_iter().map(|s| s.0).collect())
    }

    /// Songs and one number for each. `from` is the rest of the query, ours only.
    fn songs(&self, from: &str, number: &str, most: usize) -> anyhow::Result<Vec<(Track, u64)>> {
        let mut q = self.db.prepare_cached(&format!("SELECT s.id, s.title, s.artists, s.album, s.seconds, s.cover, {number} FROM song s {from}"))?;
        let rows = q.query_map([most], |r| {
            let album = r.get::<_, Option<String>>(3)?.map(|_| json(r, 3)).transpose()?;
            let t = Track { id: r.get(0)?, title: r.get(1)?, artists: json(r, 2)?, album, duration_s: r.get(4)?, cover: r.get(5)?, ..Default::default() };
            Ok((t, r.get(6)?))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    // ---- lyrics

    /// What was found for a song, and when: `Some(None)` is that there was nothing.
    pub fn lyrics(&self, song: &str) -> anyhow::Result<Option<(Option<Lyrics>, u64)>> {
        let mut q = self.db.prepare_cached("SELECT value, at FROM lyrics WHERE song = ?")?;
        let row: Option<(Option<String>, u64)> = q.query_row([song], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        Ok(row.map(|(text, at)| (text.and_then(|t| serde_json::from_str(&t).ok()), at)))
    }

    /// Those looked up more than `keep_s` seconds ago go.
    pub fn set_lyrics(&self, song: &str, found: Option<&Lyrics>, now: u64, keep_s: u64) -> anyhow::Result<()> {
        let text = found.map(serde_json::to_string).transpose()?;
        self.db.execute("INSERT INTO lyrics VALUES (?1, ?2, ?3) ON CONFLICT (song) DO UPDATE SET value = ?2, at = ?3", params![song, text, now])?;
        self.db.execute("DELETE FROM lyrics WHERE at < ?", [now.saturating_sub(keep_s)])?;
        Ok(())
    }

    /// These lyrics of a song in another language, if they were ever translated.
    pub fn translation(&self, song: &str, lang: &str, lyrics: &Lyrics) -> anyhow::Result<Option<Translation>> {
        let mut q = self.db.prepare_cached("SELECT value FROM translation WHERE song = ? AND lang = ? AND words = ?")?;
        let text: Option<String> = q.query_row(params![song, lang, stands_for(lyrics)], |r| r.get(0)).optional()?;
        Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
    }

    pub fn set_translation(&self, song: &str, lyrics: &Lyrics, t: &Translation) -> anyhow::Result<()> {
        let value = params![song, t.lang, stands_for(lyrics), serde_json::to_string(t)?];
        self.db.execute("INSERT OR REPLACE INTO translation VALUES (?, ?, ?, ?)", value)?;
        Ok(())
    }

    /// Everything that belongs to one account. Called when somebody signs out.
    pub fn forget_account(&mut self) -> anyhow::Result<()> {
        let t = self.db.transaction()?;
        for table in ["entry", "playlist", "person", "rating", "play", "song", "note"] {
            t.execute(&format!("DELETE FROM {table}"), [])?;
        }
        t.commit()?;
        Ok(())
    }

    // ---- small things by name

    pub fn note<T: DeserializeOwned>(&self, name: &str) -> anyhow::Result<Option<T>> {
        let mut q = self.db.prepare_cached("SELECT value FROM note WHERE name = ?")?;
        let text: Option<String> = q.query_row([name], |r| r.get(0)).optional()?;
        // One written by another version is as good as none.
        Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
    }

    pub fn set_note<T: Serialize>(&self, name: &str, value: &T) -> anyhow::Result<()> {
        let mut q = self.db.prepare_cached("INSERT INTO note VALUES (?1, ?2) ON CONFLICT (name) DO UPDATE SET value = ?2")?;
        q.execute(params![name, serde_json::to_string(value)?])?;
        Ok(())
    }
}

/// A number for the words of these lyrics.
fn stands_for(l: &Lyrics) -> i64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    // Goes up when lyrics are translated in a better way: those from before are made again.
    2u8.hash(&mut h);
    l.lines.iter().for_each(|l| l.text.hash(&mut h));
    h.finish() as i64
}

fn put_song(db: &Connection, s: &Track) -> anyhow::Result<()> {
    let mut q = db.prepare_cached(
        "INSERT INTO song (id, title, artists, album, seconds, cover) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (id) DO UPDATE SET title = ?2, artists = ?3, album = ?4, seconds = ?5, cover = ?6",
    )?;
    let album = s.album.as_ref().map(serde_json::to_string).transpose()?;
    q.execute(params![s.id, s.title, serde_json::to_string(&s.artists)?, album, s.duration_s, s.cover])?;
    Ok(())
}

fn json<T: DeserializeOwned>(r: &rusqlite::Row, at: usize) -> rusqlite::Result<T> {
    let text: String = r.get(at)?;
    serde_json::from_str(&text).map_err(|e| rusqlite::Error::FromSqlConversionFailure(at, rusqlite::types::Type::Text, e.into()))
}

#[derive(Debug)]
struct Newer;

impl std::fmt::Display for Newer {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("the database was made by a newer version of Lyrivo")
    }
}

impl std::error::Error for Newer {}

#[cfg(test)]
mod tests {
    use super::*;
    use model::Link;

    fn song(id: &str) -> Track {
        Track {
            id: id.into(),
            title: format!("Song {id}"),
            artists: vec![Link { name: "A".into(), id: Some("UC1".into()) }, Link { name: "ب".into(), id: None }],
            album: (id != "c").then(|| Link { name: "Album".into(), id: None }),
            duration_s: Some(200),
            cover: None,
            set_id: Some(format!("set-{id}")),
            rating: None,
            added: Added {
                at: Some(1_700_000_000),
                by: (id != "c").then(|| Arc::new(Person { id: "UC7".into(), name: "پریا".into(), picture: None })),
            },
        }
    }

    fn list(id: &str) -> Playlist {
        Playlist { id: id.into(), title: format!("List {id}"), subtitle: "3 songs".into(), cover: None, own: id == "one", adds: true }
    }

    #[test]
    fn a_playlist_comes_back_as_it_went_in() {
        let mut s = Store::in_memory().unwrap();
        s.set_playlists(&[list("two"), list("one")]).unwrap();
        assert_eq!(s.playlists().unwrap().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["two", "one"]);
        assert!(s.playlist("one").unwrap().is_none(), "its songs were not read yet");
        // The same song twice, as YouTube allows.
        let tracks = vec![song("b"), song("a"), song("b"), song("c")];
        let list_one = Kept { title: "List one".into(), tracks, read_at: 7, said: Some(5) };
        s.set_playlist("one", &list_one).unwrap();
        assert_eq!(s.playlist("one").unwrap().unwrap(), list_one);
        // Reading the library again leaves the songs.
        s.set_playlists(&[list("one")]).unwrap();
        assert_eq!(s.playlist("one").unwrap().unwrap().tracks.len(), 4);
        assert_eq!(s.playlists().unwrap().len(), 1);
        s.set_playlists(&[]).unwrap();
        assert!(s.playlist("one").unwrap().is_none());
    }

    #[test]
    fn a_shared_playlist_knows_its_people() {
        let mut s = Store::in_memory().unwrap();
        let by = |id: &str, who: &str| Track { added: Added { at: None, by: Some(Arc::new(Person { id: who.into(), name: format!("{who} Vale"), picture: None })) }, ..song(id) };
        let keep = |s: &mut Store, id: &str, tracks| s.set_playlist(id, &Kept { title: id.into(), tracks, read_at: 1, said: None }).unwrap();
        keep(&mut s, "ours", vec![by("a", "Sam"), by("b", "Robin"), by("c", "Robin"), Track { added: Added::default(), ..song("d") }]);
        keep(&mut s, "mine", vec![by("a", "Robin")]);
        assert_eq!(s.people().unwrap(), HashMap::from([("ours".to_owned(), vec!["Robin Vale".to_owned(), "Sam Vale".into()])]));
    }

    #[test]
    fn songs_that_left_every_playlist_are_forgotten() {
        let mut s = Store::in_memory().unwrap();
        for tracks in [vec![song("a"), song("b")], vec![song("b")]] {
            s.set_playlist("one", &Kept { title: "One".into(), tracks, read_at: 1, said: None }).unwrap();
        }
        assert_eq!(s.db.query_row("SELECT count(*) FROM song", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    }

    #[test]
    fn a_song_that_was_heard_stays_and_lyrics_grow_old() {
        let mut s = Store::in_memory().unwrap();
        s.set_playlist("one", &Kept { title: "One".into(), tracks: vec![song("a")], read_at: 1, said: None }).unwrap();
        s.played(&song("b"), 5).unwrap();
        s.set_playlist("one", &Kept { title: "One".into(), tracks: vec![], read_at: 2, said: None }).unwrap();
        assert_eq!(s.db.query_row("SELECT id FROM song", [], |r| r.get::<_, String>(0)).unwrap(), "b");
        let words = Lyrics { lines: model::plain_lines("a\n\nb"), timed: false, from: model::LyricsFrom::Lrclib };
        s.set_lyrics("a", Some(&words), 100, 50).unwrap();
        s.set_lyrics("b", None, 120, 50).unwrap();
        assert_eq!((s.lyrics("a").unwrap(), s.lyrics("b").unwrap()), (Some((Some(words), 100)), Some((None, 120))));
        s.set_lyrics("c", None, 160, 50).unwrap();
        assert_eq!(s.lyrics("a").unwrap(), None);
    }

    #[test]
    fn a_translation_belongs_to_the_words_it_was_made_from() {
        let s = Store::in_memory().unwrap();
        let words = |t: &str| Lyrics { lines: model::plain_lines(t), timed: false, from: model::LyricsFrom::Lrclib };
        let t = Translation { lang: "fa".into(), from: "en".into(), lines: vec!["یک".into()] };
        s.set_translation("a", &words("one"), &t).unwrap();
        s.set_translation("a", &words("one"), &t).unwrap();
        assert_eq!(s.translation("a", "fa", &words("one")).unwrap(), Some(t));
        assert_eq!(s.translation("a", "fa", &words("two")).unwrap(), None);
        assert_eq!(s.translation("a", "es", &words("one")).unwrap(), None);
    }

    #[test]
    fn it_knows_what_was_heard_what_is_liked_and_what_is_in_the_library() {
        let mut s = Store::in_memory().unwrap();
        s.set_playlists(&[list("one")]).unwrap();
        for (id, song_id) in [("one", "a"), ("visited", "b")] {
            s.set_playlist(id, &Kept { title: id.into(), tracks: vec![song(song_id)], read_at: 1, said: None }).unwrap();
        }
        for (id, at) in [("a", 5), ("b", 6), ("a", 9), ("c", 7)] {
            s.played(&song(id), at).unwrap();
        }
        let ids = |t: Vec<Track>| t.into_iter().map(|t| t.id).collect::<Vec<_>>();
        let heard = s.heard(2).unwrap();
        assert_eq!(heard.iter().map(|(t, at)| (t.id.as_str(), *at)).collect::<Vec<_>>(), [("a", 9), ("c", 7)]);
        assert_eq!(heard[0].0.artists.len(), 2);
        s.set_ratings([("a", Rating::Dislike), ("b", Rating::Like)]).unwrap();
        assert_eq!((ids(s.liked().unwrap()), ids(s.library_songs().unwrap())), (vec!["b".to_owned()], vec!["a".to_owned()]));
    }

    #[test]
    fn it_knows_where_a_song_is_and_what_it_is_worth() {
        let mut s = Store::in_memory().unwrap();
        for id in ["one", "two"] {
            s.set_playlist(id, &Kept { title: id.into(), tracks: vec![song("a"), song(id), song("a")], read_at: 1, said: None }).unwrap();
        }
        assert_eq!((s.lists_with("a").unwrap(), s.lists_with("two").unwrap()), (vec!["one".to_owned(), "two".into()], vec!["two".to_owned()]));
        s.set_ratings([("a", Rating::Like), ("b", Rating::None)]).unwrap();
        s.set_ratings([("a", Rating::Dislike)]).unwrap();
        assert_eq!(s.ratings().unwrap(), [("a".to_owned(), Rating::Dislike), ("b".into(), Rating::None)].into());
        s.set_playlists(&[list("one"), list("two")]).unwrap();
        assert_eq!(s.playlists().unwrap().iter().map(|p| p.own).collect::<Vec<_>>(), [true, false]);
    }

    #[test]
    fn notes_change_and_a_strange_one_is_none() {
        let s = Store::in_memory().unwrap();
        assert_eq!(s.note::<u32>("volume").unwrap(), None);
        s.set_note("volume", &3).unwrap();
        s.set_note("volume", &4).unwrap();
        assert_eq!(s.note::<u32>("volume").unwrap(), Some(4));
        assert_eq!(s.note::<Vec<String>>("volume").unwrap(), None);
    }

    #[test]
    fn a_broken_file_is_put_aside_and_a_newer_one_left_alone() {
        let dir = std::env::temp_dir().join(format!("store-test-{}", std::process::id()));
        let file = dir.join("library.db");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, vec![7u8; 5000]).unwrap();
        Store::open(&file).unwrap().set_note("a", &1).unwrap();
        assert!(file.with_extension("broken").exists());
        assert_eq!(Store::open(&file).unwrap().note::<u32>("a").unwrap(), Some(1));
        Connection::open(&file).unwrap().pragma_update(None, "user_version", 99).unwrap();
        assert!(Store::open(&file).is_err());
        assert!(file.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
