//! What the crates pass to each other. No network and no UI here.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    pub id: Option<String>,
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
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub premium: bool,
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
