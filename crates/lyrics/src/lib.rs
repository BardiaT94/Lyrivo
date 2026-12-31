//! Lyrics from LRCLIB, a free collection anybody can add to, for songs YouTube Music has no
//! timed lyrics of. It is asked by title and artist, without anything about the person who listens.
//! And their translation, by Google: see [`translate`].

pub mod translate;

use std::time::Duration;

use model::{Line, Lyrics, LyricsFrom, Track};
use serde::Deserialize;

const SEARCH: &str = "https://lrclib.net/api/search";
/// LRCLIB asks programs to say who they are.
const WHO: &str = concat!("Lyrivo/", env!("CARGO_PKG_VERSION"), " (https://github.com/BardiaT94/Lyrivo)");
/// Another recording of a song has other times: its length may differ by this much.
const NEAR_S: f64 = 3.0;
/// A line that ends the file is sung for this long at most.
const LAST_LINE_MS: u32 = 8_000;

/// With Mozilla's list of certificates on Android, where the system's is only for Java:
/// without it reqwest panics there at the first request.
fn client() -> reqwest::ClientBuilder {
    let b = reqwest::Client::builder().connect_timeout(Duration::from_secs(8)).timeout(Duration::from_secs(15));
    #[cfg(target_os = "android")]
    let b = b.tls_certs_only(webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().filter_map(|c| reqwest::Certificate::from_der(c).ok()));
    b
}

pub struct Lrclib {
    http: reqwest::Client,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl Lrclib {
    pub fn new() -> anyhow::Result<Lrclib> {
        Ok(Lrclib { http: client().user_agent(WHO).build()? })
    }

    /// The best lyrics for a song; `None` when there are none.
    pub async fn find(&self, song: &Track) -> anyhow::Result<Option<Lyrics>> {
        let Some(artist) = song.artists.first() else { return Ok(None) };
        let words = [("track_name", bare_title(&song.title)), ("artist_name", artist.name.as_str())];
        let hits: Vec<Hit> = self.http.get(SEARCH).query(&words).send().await?.error_for_status()?.json().await?;
        Ok(best(&hits, song.duration_s))
    }
}

/// A title without what is said about it: "Yellow (Official Video)", "Song (feat. Somebody)".
/// Brackets that name another recording stay, as "(Live)" or "(2011 Remaster)" do.
pub fn bare_title(title: &str) -> &str {
    const NOISE: [&str; 9] = ["official", "video", "audio", "lyric", "visualizer", "feat", "ft.", "with ", "prod"];
    let mut t = title.trim();
    while let Some(open) = t.rfind(['(', '[']).filter(|_| t.ends_with([')', ']'])) {
        let inside = t[open + 1..].to_lowercase();
        if open == 0 || !NOISE.iter().any(|n| inside.contains(n)) {
            break;
        }
        t = t[..open].trim_end();
    }
    t
}

fn best(hits: &[Hit], seconds: Option<u32>) -> Option<Lyrics> {
    let filled = |t: &Option<String>| t.as_deref().is_some_and(|t| !t.trim().is_empty());
    let off = |h: &Hit| match (h.duration, seconds) {
        (Some(d), Some(s)) => (d - s as f64).abs(),
        // A length nobody knows is not a reason to say no.
        _ => 0.0,
    };
    let near = || hits.iter().filter(|h| !h.instrumental && off(h) <= NEAR_S);
    let closest = |timed: bool| {
        near().filter(|h| filled(if timed { &h.synced_lyrics } else { &h.plain_lyrics })).min_by(|a, b| off(a).total_cmp(&off(b)))
    };
    let song_ms = seconds.map(|s| s * 1000);
    let timed = closest(true).map(|h| read_lrc(h.synced_lyrics.as_deref().unwrap_or_default(), song_ms)).filter(|l| !l.is_empty());
    if let Some(lines) = timed {
        return Some(Lyrics { lines, timed: true, from: LyricsFrom::Lrclib });
    }
    let plain = closest(false)?.plain_lyrics.as_deref().unwrap_or_default();
    Some(Lyrics { lines: model::plain_lines(plain), timed: false, from: LyricsFrom::Lrclib })
}

/// Reads LRC: `[mm:ss.xx]words`. One line can have several times; one without words ends the
/// line before it and starts a new verse.
pub fn read_lrc(text: &str, song_ms: Option<u32>) -> Vec<Line> {
    let mut offset = 0;
    let mut sung: Vec<(u32, String)> = vec![];
    for raw in text.lines() {
        let mut rest = raw.trim();
        if let Some(o) = rest.strip_prefix("[offset:").and_then(|r| r.strip_suffix(']')) {
            offset = o.trim().parse().unwrap_or(0);
            continue;
        }
        let mut times = vec![];
        while let Some((time, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(ms) = time_ms(time) else { break };
            times.push(ms);
            rest = after.trim_start();
        }
        let words = without_word_times(rest);
        sung.extend(times.into_iter().map(|t| (t, words.clone())));
    }
    // Repeats belong further down.
    sung.sort_by_key(|s| s.0);
    // A positive offset makes the words come sooner.
    let at = |ms: u32| (ms as i64 - offset as i64).max(0) as u32;
    let mut lines: Vec<Line> = vec![];
    let mut verse = true;
    for (k, (start, words)) in sung.iter().enumerate() {
        if words.is_empty() {
            verse = true;
            continue;
        }
        let start_ms = at(*start);
        let last = song_ms.unwrap_or(u32::MAX).clamp(start_ms, start_ms.saturating_add(LAST_LINE_MS));
        let end_ms = sung.get(k + 1).map_or(last, |n| at(n.0)).max(start_ms);
        lines.push(Line { start_ms, end_ms, text: words.clone(), verse });
        verse = false;
    }
    lines
}

/// `03:21.45`, `3:21` or `1:03:21.5`.
fn time_ms(t: &str) -> Option<u32> {
    let mut parts = t.trim().rsplit(':');
    let seconds: f64 = parts.next()?.parse().ok().filter(|s: &f64| (0.0..60.0).contains(s))?;
    let minutes: u32 = parts.next()?.parse().ok()?;
    let hours: u32 = parts.next().map_or(Some(0), |h| h.parse().ok())?;
    let whole = hours.checked_mul(60)?.checked_add(minutes)?.checked_mul(60_000)?;
    whole.checked_add((seconds * 1000.0).round() as u32)
}

/// Some files time each word: `<03:21.45>word`.
fn without_word_times(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    let mut rest = words;
    while let Some((before, after)) = rest.split_once('<') {
        out.push_str(before);
        match after.split_once('>').filter(|(t, _)| time_ms(t).is_some()) {
            Some((_, later)) => rest = later,
            None => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start_ms: u32, end_ms: u32, text: &str, verse: bool) -> Line {
        Line { start_ms, end_ms, text: text.into(), verse }
    }

    #[test]
    fn reads_times_verses_and_repeats() {
        let text = "[ar:Somebody]\n[00:10.50] One\n[00:12.00][00:30.00]Two <3\n[00:15]\n[00:20.00]<00:20.00>Three <00:21.00>words\nno time\n";
        assert_eq!(
            read_lrc(text, Some(33_000)),
            [
                line(10_500, 12_000, "One", true),
                line(12_000, 15_000, "Two <3", false),
                line(20_000, 30_000, "Three words", true),
                line(30_000, 33_000, "Two <3", false),
            ]
        );
        assert_eq!(read_lrc("[offset:500]\n[00:01.00]a\n[00:00.20]b", None)[1], line(500, 8_500, "a", false));
        assert!(read_lrc("[99999999:00.00]a\n[x:y]b\n[", None).is_empty());
    }

    #[test]
    fn takes_the_nearest_recording_and_times_before_words() {
        let hit = |d: f64, synced: Option<&str>| Hit { duration: Some(d), instrumental: false, plain_lyrics: Some("words\n\nmore".into()), synced_lyrics: synced.map(Into::into) };
        let hits = [hit(200.0, None), hit(202.5, Some("[00:01.00]later")), hit(201.0, Some("[00:01.00]near")), hit(150.0, Some("[00:01.00]other"))];
        let l = best(&hits, Some(200)).unwrap();
        assert!(l.timed && l.lines[0].text == "near");
        let l = best(&hits[..1], Some(200)).unwrap();
        assert!(!l.timed && l.lines.len() == 2 && l.lines[1].verse);
        assert!(best(&hits, Some(400)).is_none());
    }

    #[test]
    fn titles_lose_only_noise() {
        assert_eq!(bare_title("Yellow (Official Video) [HD audio]"), "Yellow");
        assert_eq!(bare_title("Song (feat. Somebody)"), "Song");
        assert_eq!(bare_title("Song (Live)"), "Song (Live)");
        assert_eq!(bare_title("(Audio)"), "(Audio)");
    }
}
