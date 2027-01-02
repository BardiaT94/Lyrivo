//! Which song is playing around somebody: the microphone is open for a few seconds, and what was
//! recognized is looked for on YouTube Music.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use listen::{Found, Mark, RATE};
use model::Track;
use player::Ear;
use tokio::task::JoinHandle;

use crate::backend::{Command, Worker, lock};
use crate::deck::{Event, Going, Order};

/// After so many seconds of sound the service is asked. Most songs need 8 to 12.
const ASKED_AT: [usize; 5] = [6, 9, 12, 16, 20];
/// It knows no more from a longer piece.
const PIECE_S: usize = 12;
/// How often the picture of the loudness moves.
pub(crate) const TICK: Duration = Duration::from_millis(110);
/// A microphone that gives nothing for so long is not allowed, or off. On a Mac the question
/// whether it may be used stands open meanwhile.
pub(crate) const DEAF: Duration = Duration::from_secs(25);

const NOT_ALLOWED: &str = "Lyrivo may not use the microphone. Allow it in the settings of your system, then try again.";
/// Whether there was only silence, and the song.
type Answer = anyhow::Result<(bool, Option<Found>)>;

const QUIET: &str = "Lyrivo hears no music. Look whether the right microphone is on, or go closer.";
const NO_CONNECTION: &str = "There is no connection to the service that knows songs. Check the internet, then try again.";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Hearing {
    #[default]
    No,
    /// How loud it is, 0 to 1.
    Listening(f32),
    Found(Arc<Heard>),
    /// Nobody knows it.
    Nothing,
    /// What went wrong, in words for the user.
    Failed(String),
    /// Somebody says what they look for: how loud it is, and the words so far.
    Speaking(f32, String),
    /// They said this. The number is another one each time.
    Said(u64, String),
    /// Nothing was understood, and why, in words for the user.
    Unsaid(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    /// Another one each time, also for the same song.
    pub number: u64,
    pub title: String,
    pub artist: String,
    /// What YouTube Music was searched for.
    pub words: String,
    /// The song there, alone in its list; empty when it does not have it.
    pub songs: Arc<Vec<Track>>,
}

impl Worker {
    /// Listens until the song is known, or nobody knows it.
    pub async fn hear(self: &Arc<Self>) {
        let turn = self.turn_to(Hearing::Listening(0.0));
        let end = self.recognize(turn).await;
        if self.hears.load(Relaxed) != turn {
            // Somebody closed it, or began anew.
            if lock(&self.shown).hearing == Hearing::No {
                self.go_on();
            }
            return;
        }
        let end = match end {
            Ok(Some(found)) => Hearing::Found(self.look_up(found).await.into()),
            Ok(None) => Hearing::Nothing,
            Err(e) => {
                log::warn!("the song was not recognized: {e:#}");
                Hearing::Failed(if listen::offline(&e) { NO_CONNECTION.into() } else { crate::backend::words(&e) })
            }
        };
        if self.hears.load(Relaxed) != turn {
            return;
        }
        // With a song found, it is the one somebody wants to hear now.
        if matches!(end, Hearing::Found(_)) {
            self.hushed.store(false, Relaxed);
        } else {
            self.go_on();
        }
        self.change(|s| s.hearing = end);
    }

    /// The microphone is for this now, and for nothing else. Its number is given.
    pub(crate) fn turn_to(&self, what: Hearing) -> u64 {
        let turn = self.hears.fetch_add(1, Relaxed) + 1;
        self.change(|s| s.hearing = what);
        // Lyrivo's own music would be all it hears.
        if lock(&self.shown).deck.going != Going::Not && !self.hushed.swap(true, Relaxed) {
            let _ = self.deck.send(Event::Order(Order::Toggle));
        }
        turn
    }

    /// The system hears that the microphone is closed, unless it is open for something newer.
    pub(crate) async fn closed(&self, turn: u64) {
        if self.hears.load(Relaxed) != turn && lock(&self.shown).hearing != Hearing::No {
            return;
        }
        let system = self.system.clone();
        let _ = tokio::task::spawn_blocking(move || system.heard()).await;
    }

    /// No more of it, whether it listens or has an answer.
    pub fn hear_no_more(&self) {
        self.hears.fetch_add(1, Relaxed);
        if lock(&self.shown).hearing != Hearing::No {
            self.change(|s| s.hearing = Hearing::No);
        }
    }

    /// The song that was stopped for it, unless somebody let it play already.
    pub(crate) fn go_on(&self) {
        if self.hushed.swap(false, Relaxed) && lock(&self.shown).deck.going == Going::Not {
            let _ = self.deck.send(Event::Order(Order::Toggle));
        }
    }

    async fn recognize(&self, turn: u64) -> anyhow::Result<Option<Found>> {
        let system = self.system.clone();
        let allowed = tokio::task::spawn_blocking(move || system.hear()).await??;
        anyhow::ensure!(allowed, NOT_ALLOWED);
        let found = self.listen(turn).await;
        self.closed(turn).await;
        found
    }

    async fn listen(&self, turn: u64) -> anyhow::Result<Option<Found>> {
        let most = ASKED_AT[ASKED_AT.len() - 1] + 1;
        let ear = tokio::task::spawn_blocking(move || Ear::open(RATE, most)).await??;
        let (rate, began) = (RATE as usize, Instant::now());
        let mut asked = 0;
        let mut trouble = None;
        let mut quiet = true;
        // One question at a time, while it goes on listening.
        let mut question: Option<JoinHandle<Answer>> = None;
        loop {
            tokio::time::sleep(TICK).await;
            if self.hears.load(Relaxed) != turn {
                return Ok(None);
            }
            if let Some(why) = ear.error() {
                anyhow::bail!(why);
            }
            let count = ear.count();
            anyhow::ensure!(count > 0 || began.elapsed() < DEAF, "The microphone gives no sound. Look whether it is on, and whether Lyrivo may use it in the settings of your system.");
            let loud = (ear.loud() * 50.0).round() / 50.0;
            if !matches!(lock(&self.shown).hearing, Hearing::Listening(l) if l == loud) {
                self.change(|s| {
                    if let Hearing::Listening(l) = &mut s.hearing {
                        *l = loud;
                    }
                });
            }
            if question.as_ref().is_some_and(|q| q.is_finished())
                && let Some(q) = question.take()
            {
                match q.await? {
                    Ok((_, Some(found))) => return Ok(Some(found)),
                    Ok((silence, None)) => (trouble, quiet) = (None, quiet && silence),
                    Err(e) => trouble = Some(e),
                }
            }
            if question.is_some() {
                continue;
            }
            match ASKED_AT.iter().rposition(|s| count >= s * rate) {
                // What was passed while an answer was on its way is not asked for any more.
                Some(k) if k >= asked => {
                    asked = k + 1;
                    let (sound, service) = (ear.last(PIECE_S * rate), self.service.clone());
                    question = Some(tokio::spawn(async move {
                        let mark = tokio::task::spawn_blocking(move || Mark::of(&sound)).await?;
                        let silence = mark.is_empty();
                        let found = if silence { Ok(None) } else { service.find(&mark).await };
                        log::info!("{} ms with {} spots: {}", mark.ms(), mark.spots(), if matches!(found, Ok(Some(_))) { "known" } else { "not known" });
                        found.map(|f| (silence, f))
                    }));
                }
                _ if asked == ASKED_AT.len() => {
                    anyhow::ensure!(!quiet || trouble.is_some(), QUIET);
                    return trouble.map_or(Ok(None), Err);
                }
                _ => {}
            }
        }
    }

    /// The song on YouTube Music. The search for it is then the one that is shown.
    async fn look_up(self: &Arc<Self>, found: Found) -> Heard {
        let words = format!("{} {}", lyrics::bare_title(&found.title), found.artist).trim().to_owned();
        self.page(Command::Look(words.clone())).await;
        self.page(Command::Search(words.clone())).await;
        let songs = {
            let look = &lock(&self.shown).look;
            let all = look.found.it.as_ref().filter(|_| look.asked == words);
            all.and_then(|f| same_song(&found, f.songs.iter().chain(&f.videos))).cloned()
        };
        Heard { number: self.number(), title: found.title, artist: found.artist, words, songs: Arc::new(songs.into_iter().collect()) }
    }
}

/// Letters and digits only, as two services write a name differently.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The song that was meant among those a search found: of the same name, and best by the same
/// artist.
fn same_song<'a>(found: &Found, all: impl Iterator<Item = &'a Track>) -> Option<&'a Track> {
    let bare = |t: &str| plain(t.split(['(', '[']).next().filter(|t| !t.trim().is_empty()).unwrap_or(t));
    let (title, artist) = (bare(&found.title), plain(&found.artist));
    let by = |t: &Track| t.artists.iter().map(|a| plain(&a.name)).any(|a| !a.is_empty() && (artist.contains(&a) || a.contains(&artist)) && !artist.is_empty());
    let worth = |t: &Track| {
        let name = bare(&t.title);
        let exact = plain(&t.title) == plain(&found.title);
        match (name == title && !title.is_empty(), by(t)) {
            (true, true) => 4 + exact as u8,
            (false, true) if !title.is_empty() && name.contains(&title) => 3,
            (true, false) => 1 + exact as u8,
            _ => 0,
        }
    };
    // The first of the best: YouTube's own order counts.
    let mut best = None;
    for t in all {
        let w = worth(t);
        if w > best.map_or(0, |b: (u8, _)| b.0) {
            best = Some((w, t));
        }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use model::Link;

    use super::*;

    fn song(id: &str, title: &str, artist: &str) -> Track {
        Track { id: id.into(), title: title.into(), artists: vec![Link { name: artist.into(), id: None }], ..Default::default() }
    }

    fn pick(title: &str, artist: &str, all: &[Track]) -> Option<String> {
        same_song(&Found { title: title.into(), artist: artist.into() }, all.iter()).map(|t| t.id.clone())
    }

    #[test]
    fn the_song_that_was_heard_is_found_again() {
        let all = [song("live", "Yellow (Live)", "Coldplay"), song("other", "Yellow", "Somebody"), song("it", "Yellow", "Coldplay")];
        assert_eq!(pick("Yellow", "Coldplay", &all).as_deref(), Some("it"));
        // Shazam names everybody in one line.
        assert_eq!(pick("yellow", "Coldplay & Nora Vale", &all).as_deref(), Some("it"));
        assert_eq!(pick("Yellow (Live)", "Coldplay", &all).as_deref(), Some("live"));
        assert_eq!(pick("Yellow", "Nobody", &all).as_deref(), Some("other"), "the name alone is better than nothing");
        assert_eq!(pick("Clocks", "Coldplay", &all), None);
        assert_eq!(pick("گل گلدون من", "سیمین غانم", &[song("fa", "گل گلدون من", "سیمین غانم")]).as_deref(), Some("fa"));
        assert_eq!(pick("!!!", "", &[song("x", "Song", "")]), None);
    }
}
