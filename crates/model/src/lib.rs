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
    /// The entry's own id in a playlist, which removing it needs.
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
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover: Option<String>,
    /// The account's own, which it can change.
    #[serde(default)]
    pub own: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub premium: bool,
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
