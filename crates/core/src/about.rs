//! What Settings say about Lyrivo itself, the same on the desktop and on phones.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const WORDS: [&str; 3] = [
    "A player for YouTube Music, with the lyrics at its center. It is free, its source is open to everybody, and nothing about you is collected.",
    "Music, playlists and concerts come from YouTube, lyrics also from LRCLIB, translations from Google, and the map of cities from GeoNames.",
    "Lyrivo is independent and has no connection to Google or YouTube.",
];

/// Pages for a browser, by what stands on their buttons.
pub const LINKS: [(&str, &str); 3] = [
    ("Source code", "https://github.com/BardiaT94/Lyrivo"),
    ("Report a problem", "https://github.com/BardiaT94/Lyrivo/issues"),
    ("Licenses", "https://github.com/BardiaT94/Lyrivo/blob/main/THIRD-PARTY-NOTICES.md"),
];
