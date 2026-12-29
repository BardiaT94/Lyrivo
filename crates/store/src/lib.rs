//! What Lyrivo keeps on disk between runs: the playlists with their songs in order, covers,
//! and small things like the queue and the last position. No network and no UI here.
//!
//! Everything in it can be read again from YouTube, but the plays. A database that cannot
//! be opened is therefore put aside and a new one begun.

mod covers;

use std::path::Path;

use anyhow::Context;
use model::{Playlist, Track};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub use covers::Covers;

/// One step for each version, in order. Never change one that was released: add another.
const STEPS: [&str; 1] = ["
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
        let mut q = self.db.prepare_cached("SELECT id, title, subtitle, cover FROM playlist WHERE place IS NOT NULL ORDER BY place")?;
        let rows = q.query_map([], |r| Ok(Playlist { id: r.get(0)?, title: r.get(1)?, subtitle: r.get(2)?, cover: r.get(3)? }))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Takes over the library as it is now. Playlists that left it are forgotten with
    /// their songs.
    pub fn set_playlists(&mut self, all: &[Playlist]) -> anyhow::Result<()> {
        let t = self.db.transaction()?;
        t.execute("UPDATE playlist SET place = NULL", [])?;
        {
            let mut q = t.prepare_cached(
                "INSERT INTO playlist (id, title, subtitle, cover, place) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (id) DO UPDATE SET title = ?2, subtitle = ?3, cover = ?4, place = ?5",
            )?;
            for (k, p) in all.iter().enumerate() {
                q.execute(params![p.id, p.title, p.subtitle, p.cover, k])?;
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
            "SELECT s.id, s.title, s.artists, s.album, s.seconds, s.cover, e.set_id
             FROM entry e JOIN song s ON s.id = e.song WHERE e.playlist = ? ORDER BY e.place",
        )?;
        let tracks = q.query_map([id], |r| {
            Ok(Track {
                id: r.get(0)?,
                title: r.get(1)?,
                artists: json(r, 2)?,
                album: r.get::<_, Option<String>>(3)?.map(|_| json(r, 3)).transpose()?,
                duration_s: r.get(4)?,
                cover: r.get(5)?,
                set_id: r.get(6)?,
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
            let mut song = t.prepare_cached(
                "INSERT INTO song (id, title, artists, album, seconds, cover) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (id) DO UPDATE SET title = ?2, artists = ?3, album = ?4, seconds = ?5, cover = ?6",
            )?;
            let mut entry = t.prepare_cached("INSERT INTO entry (playlist, place, song, set_id) VALUES (?, ?, ?, ?)")?;
            for (k, s) in list.tracks.iter().enumerate() {
                let album = s.album.as_ref().map(serde_json::to_string).transpose()?;
                song.execute(params![s.id, s.title, serde_json::to_string(&s.artists)?, album, s.duration_s, s.cover])?;
                entry.execute(params![id, k, s.id, s.set_id])?;
            }
        }
        // Songs nothing points to any more.
        t.execute("DELETE FROM song WHERE id NOT IN (SELECT song FROM entry) AND id NOT IN (SELECT song FROM play)", [])?;
        t.commit()?;
        Ok(())
    }

    /// Everything that belongs to one account. Called when somebody signs out.
    pub fn forget_account(&mut self) -> anyhow::Result<()> {
        let t = self.db.transaction()?;
        for table in ["entry", "playlist", "play", "song", "note"] {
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
        }
    }

    fn list(id: &str) -> Playlist {
        Playlist { id: id.into(), title: format!("List {id}"), subtitle: "3 songs".into(), cover: None }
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
    fn songs_that_left_every_playlist_are_forgotten() {
        let mut s = Store::in_memory().unwrap();
        for tracks in [vec![song("a"), song("b")], vec![song("b")]] {
            s.set_playlist("one", &Kept { title: "One".into(), tracks, read_at: 1, said: None }).unwrap();
        }
        assert_eq!(s.db.query_row("SELECT count(*) FROM song", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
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
