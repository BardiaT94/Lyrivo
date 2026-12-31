//! What the crates pass to each other. No network and no UI here.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    pub id: Option<String>,
}

/// What the account thinks of a song.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    #[default]
    None,
    Like,
    Dislike,
}

/// Somebody who shares a playlist.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub picture: Option<String>,
}

/// When a song came into a playlist, in seconds since 1970, and who put it there, which
/// YouTube says of shared playlists only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Added {
    pub at: Option<u64>,
    pub by: Option<Arc<Person>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artists: Vec<Link>,
    pub album: Option<Link>,
    pub duration_s: Option<u32>,
    pub cover: Option<String>,
    /// The entry's own id in a playlist, which removing it needs. Without it the account may
    /// not remove the song: somebody else put it into a shared playlist.
    pub set_id: Option<String>,
    #[serde(default)]
    pub added: Added,
    /// As the answer it came in says. It is kept by the song, not by the entry.
    #[serde(skip)]
    pub rating: Option<Rating>,
}

impl Track {
    pub fn artist_names(&self) -> String {
        self.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// Whether the account may take it out of the playlist it is in. A song added here a moment
    /// ago has no id yet, but nobody's name either.
    pub fn can_go(&self) -> bool {
        self.set_id.is_some() || self.added.by.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover: Option<String>,
    /// The account's own, which it can change and delete.
    #[serde(default)]
    pub own: bool,
    /// The account can put songs into it: its own, and those others share with it.
    #[serde(default)]
    pub adds: bool,
}

/// What a card stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Playlist,
    Album,
    Artist,
    Song,
}

/// Something with a picture that can be opened, or played.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub kind: Kind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover: Option<String>,
    /// The song itself, where it is one.
    #[serde(default)]
    pub song: Option<Box<Track>>,
}

/// An album or a single that came out lately, and whose it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub card: Card,
    pub artists: Vec<Link>,
}

/// Cards under one heading.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    pub title: String,
    pub cards: Vec<Card>,
}

/// A mood or a kind of music YouTube has playlists for. `id` is what it is asked for with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mood {
    pub id: String,
    pub name: String,
    /// YouTube's color for it, red, green and blue: gray for Sad, orange for Workout.
    pub color: [u8; 3],
}

/// "For you", "Genres".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoodGroup {
    pub title: String,
    pub all: Vec<Mood>,
}

/// What somebody did for a song: "Produced by", and the names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    pub what: String,
    pub names: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Artist {
    pub name: String,
    /// "503M listeners each month", as far as YouTube says.
    pub known_by: String,
    pub picture: Option<String>,
    pub songs: Vec<Track>,
    /// The playlist with more of their songs than those.
    pub all_songs: Option<String>,
    /// What a mix of this artist is asked for with.
    pub mix: Option<String>,
    pub shelves: Vec<Shelf>,
    pub about: String,
    /// The text is Wikipedia's, which has to be said.
    pub from_wikipedia: bool,
    /// The channel to follow, and whether the account does.
    pub channel: Option<String>,
    pub followed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Album {
    pub title: String,
    /// "Album", "Single" or "EP", and the year.
    pub about: String,
    pub artists: Vec<Link>,
    pub cover: Option<String>,
    /// The album as a playlist, for a mix of it.
    pub list: Option<String>,
    pub songs: Vec<Track>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Country {
    pub code: String,
    pub name: String,
}

/// What is heard most in a country.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Charts {
    /// The name of the country, as in `countries`.
    pub country: String,
    pub countries: Vec<Country>,
    pub lists: Vec<Card>,
    pub albums: Vec<Card>,
    pub artists: Vec<Card>,
}

/// What a search found, by kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    /// What YouTube thinks was meant.
    pub best: Option<Card>,
    pub songs: Vec<Track>,
    pub videos: Vec<Track>,
    pub artists: Vec<Card>,
    pub albums: Vec<Card>,
    pub playlists: Vec<Card>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub premium: bool,
    /// "@somebody", or the mail address: tells two accounts of one name apart.
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub picture: Option<String>,
}

impl Account {
    /// What one is called: the first of the names.
    pub fn first_name(&self) -> Option<&str> {
        self.name.split_whitespace().next()
    }
}

/// What somebody wrote under a song.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    /// "@somebody".
    pub by: String,
    pub face: Option<String>,
    /// The artist wrote it.
    pub artist: bool,
    /// "2 years ago".
    pub when: String,
    pub text: String,
    /// "1.2K"; empty for none.
    pub likes: String,
    /// The artist gave it a heart.
    pub loved: bool,
    /// How many answers it has; empty for none.
    pub count: String,
    /// There is a way to them.
    pub answered: bool,
    /// That way, for the engine.
    #[serde(skip)]
    pub answers: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LyricsFrom {
    YouTube,
    Lrclib,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub start_ms: u32,
    pub end_ms: u32,
    pub text: String,
    /// The first one of a verse.
    pub verse: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    /// In the order they are sung.
    pub lines: Vec<Line>,
    /// Without this, only the words of the lines mean anything.
    pub timed: bool,
    pub from: LyricsFrom,
}

/// The words of a song in another language.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Translation {
    /// The language it is in, and the one it was made from, as Google's codes.
    pub lang: String,
    pub from: String,
    /// One for each line of the lyrics; an empty one was not translated.
    pub lines: Vec<String>,
}

/// Lyrics without times. An empty line comes between two verses.
pub fn plain_lines(text: &str) -> Vec<Line> {
    let mut verse = true;
    let mut lines = vec![];
    for l in text.lines().map(str::trim) {
        if l.is_empty() {
            verse = true;
        } else {
            lines.push(Line { start_ms: 0, end_ms: 0, text: l.to_owned(), verse });
            verse = false;
        }
    }
    lines
}

/// Where a song's sound is. No `Debug`: the addresses are signed and must not reach a log.
#[derive(Clone)]
pub enum Address {
    /// One file, read in ranges.
    File { url: String, size: u64 },
    /// A few seconds per file: each one's start in ms, and its address. AAC only.
    Segments(Vec<(u64, String)>),
}

#[derive(Clone)]
pub struct Stream {
    pub address: Address,
    pub user_agent: String,
    pub duration_ms: u64,
    /// dB above YouTube's loudness target; positive is louder.
    pub loudness_db: Option<f32>,
    /// Opus in WebM; otherwise AAC, in MP4 when it is one file.
    pub opus: bool,
    pub itag: u32,
    pub bitrate: u64,
    /// Which client of YouTube's gave it.
    pub client: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_is_called_by_the_first_name() {
        let first = |n: &str| Account { name: n.into(), ..Default::default() }.first_name().map(str::to_owned);
        assert_eq!((first(" Robin Hale"), first("پریا نیک"), first(" ")), (Some("Robin".into()), Some("پریا".into()), None));
    }
}
