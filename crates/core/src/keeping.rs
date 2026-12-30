//! Where the sound of a song comes from: what was heard before is on disk and plays without
//! asking anybody; the rest comes from YouTube, and stays. How much may stay, and whether data
//! is to be saved, somebody chooses once for all accounts here.

use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use model::{Address, Stream, Track};
use player::{Media, Source};
use serde::{Deserialize, Serialize};
use store::sounds::{Form, Quality, Sound};
use tokio::runtime::Handle;

use crate::backend::{Worker, lock, words};

const FILE: &str = "keeping.json";
pub(crate) const NO_SPACE: &str = "The songs cannot be written. Is the disk full?";
/// While data is saved, this much of a song is fetched before it is heard.
const AHEAD_MS: u64 = 60_000;
/// What may be chosen, in MB. The first is nothing at all.
pub const CHOICES: [(u32, &str); 7] = [(0, "Nothing"), (250, "250 MB"), (500, "500 MB"), (1_000, "1 GB"), (2_000, "2 GB"), (5_000, "5 GB"), (10_000, "10 GB")];

/// What somebody chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Keeping {
    pub most_mb: u32,
    /// Lower quality, and no more of a song than somebody hears.
    pub saver: bool,
    /// Downloads ask before they take more than `downloads::LARGE`.
    pub warn: bool,
}

impl Default for Keeping {
    fn default() -> Self {
        Keeping { most_mb: 2_000, saver: false, warn: true }
    }
}

impl Keeping {
    pub fn read(data: &Path) -> Keeping {
        std::fs::read(data.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write(&self, data: &Path) -> anyhow::Result<()> {
        let part = data.join(format!("{FILE}.part"));
        std::fs::write(&part, serde_json::to_vec_pretty(self)?)?;
        Ok(std::fs::rename(part, data.join(FILE))?)
    }

    pub fn bytes(&self) -> u64 {
        self.most_mb as u64 * 1_000_000
    }
}

/// The same for the window, with what is kept now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Room {
    pub most_mb: u32,
    pub saver: bool,
    /// Songs that play without the internet.
    pub songs: usize,
    pub bytes: u64,
    /// The same of downloaded playlists, which are counted apart.
    pub loaded: usize,
    pub loaded_bytes: u64,
    /// Downloads ask before they grow very large.
    pub warn: bool,
}

/// "512 MB", "1.2 GB".
pub fn size(bytes: u64) -> String {
    match bytes / 1_000_000 {
        mb @ 0..1_000 => format!("{mb} MB"),
        mb if mb % 1_000 < 100 => format!("{} GB", mb / 1_000),
        mb => format!("{}.{} GB", mb / 1_000, mb % 1_000 / 100),
    }
}

/// "84 songs, 512 MB".
fn count(songs: usize, bytes: u64) -> String {
    format!("{songs} {}, {}", if songs == 1 { "song" } else { "songs" }, size(bytes))
}

/// The songs that were heard.
pub fn used(r: &Room) -> String {
    count(r.songs, r.bytes)
}

/// The downloaded ones.
pub fn loaded(r: &Room) -> String {
    count(r.loaded, r.loaded_bytes)
}

impl Worker {
    pub(crate) fn saver(&self) -> bool {
        lock(&self.keeping).saver
    }

    /// Tells the window how much is kept. The first time a folder with many songs is read.
    pub(crate) async fn show_room(&self) {
        let sounds = self.sounds.clone();
        let Ok(used) = tokio::task::spawn_blocking(move || sounds.used()).await else { return };
        let k = *lock(&self.keeping);
        let room = Room { most_mb: k.most_mb, saver: k.saver, songs: used.songs, bytes: used.bytes, loaded: used.held, loaded_bytes: used.held_bytes, warn: k.warn };
        if lock(&self.shown).room != Some(room) {
            self.change(|s| s.room = Some(room));
        }
    }

    pub(crate) async fn choose(&self, f: impl FnOnce(&mut Keeping)) {
        let new = {
            let mut k = lock(&self.keeping);
            f(&mut k);
            *k
        };
        if let Err(e) = new.write(&self.data) {
            log::warn!("what was chosen about data is not kept: {e:#}");
        }
        let sounds = self.sounds.clone();
        let _ = tokio::task::spawn_blocking(move || sounds.keep_at_most(new.bytes())).await;
        self.show_room().await;
        // What waited because of it goes on.
        self.look_at_downloads();
    }

    pub(crate) async fn forget_songs(&self) {
        let sounds = self.sounds.clone();
        let _ = tokio::task::spawn_blocking(move || sounds.forget_all()).await;
        self.show_room().await;
        self.show_downloads().await;
        self.say("The songs kept here are deleted".into(), None);
    }
}

/// Whether what is here will do for somebody who wants `want`, which is unknown until the
/// account was read. A song that is only partly here is no reason for another quality.
fn will_do(sound: &Sound, whole: bool, want: Option<Quality>) -> bool {
    if whole { want.is_none_or(|w| sound.quality >= w) } else { want == Some(sound.quality) }
}

fn about(s: &Stream, song: &Track, little: bool) -> Sound {
    Sound {
        form: match &s.address {
            Address::File { size, .. } => Form::File { size: *size },
            Address::Segments(all) => Form::Segments { starts: all.iter().map(|(at, _)| *at).collect() },
        },
        quality: if little { Quality::Little } else if s.client == ytm::WEB_PLAYER { Quality::Premium } else { Quality::Plain },
        itag: s.itag,
        opus: s.opus,
        bitrate: s.bitrate,
        duration_ms: if s.duration_ms > 0 { s.duration_ms } else { song.duration_s.unwrap_or(0) as u64 * 1000 },
        loudness_db: s.loudness_db,
    }
}

/// The sound to take for a song: the one that is here, or one from YouTube with its address.
/// It says as well whether all of it is here.
async fn pick(worker: &Worker, song: &Track) -> anyhow::Result<(Sound, Option<Arc<Stream>>, bool)> {
    let asked = Instant::now();
    let saver = worker.saver();
    let want = if saver { Some(Quality::Little) } else { worker.yt.premium_known().map(|p| if p { Quality::Premium } else { Quality::Plain }) };
    let (sounds, id) = (worker.sounds.clone(), song.id.clone());
    let here = tokio::task::spawn_blocking(move || sounds.find(&id)).await?;
    let picked = match here {
        Some((sound, whole)) if will_do(&sound, whole, want) => {
            log::info!("{} here after {:?}: itag {}, {} kbps", if whole { "all of it is" } else { "a part of it is" }, asked.elapsed(), sound.itag, sound.bitrate / 1000);
            (sound, None, whole)
        }
        here => match worker.yt.stream(&song.id, saver).await {
            Ok(s) => {
                log::info!("an address after {:?}: itag {}, {} kbps, {}", asked.elapsed(), s.itag, s.bitrate / 1000, s.client);
                (about(&s, song, saver), Some(Arc::new(s)), false)
            }
            // Better a little less good than not at all.
            Err(e) => match here.filter(|(_, whole)| *whole && ytm::offline(&e)) {
                Some((sound, _)) => (sound, None, true),
                None => return Err(e),
            },
        },
    };
    Ok(picked)
}

async fn supply(worker: &Arc<Worker>, song: &Track, sound: &Sound, stream: Option<Arc<Stream>>) -> anyhow::Result<Supply> {
    let (sounds, id, s) = (worker.sounds.clone(), song.id.clone(), sound.clone());
    let keeps = tokio::task::spawn_blocking(move || sounds.begin(&id, &s)).await?;
    Ok(Supply { worker: Arc::downgrade(worker), song: song.id.clone(), sound: sound.clone(), keeps, now: Mutex::new((0, stream)), again: Default::default() })
}

/// Fetches all of a song, to stay. An error is in words.
pub(crate) async fn fetch_whole(worker: &Arc<Worker>, song: &Track) -> Result<(), String> {
    const TOGETHER: usize = 3;
    const TRIES: usize = 3;
    let (sound, stream, whole) = pick(worker, song).await.map_err(|e| words(&e))?;
    if whole {
        return Ok(());
    }
    let from = supply(worker, song, &sound, stream).await.map_err(|e| words(&e))?;
    if !from.keeps {
        return Err(NO_SPACE.into());
    }
    let parts: Vec<Part> = match &sound.form {
        Form::File { size } => player::blocks(*size).map(|(a, b)| Part::Bytes(a, b)).collect(),
        Form::Segments { starts } => (0..starts.len()).map(Part::Segment).collect(),
    };
    let one = async |part: Part| {
        let mut tried = 0;
        loop {
            tried += 1;
            match from.read(part).await {
                Ok(_) => return Ok(()),
                Err(why) if tried == TRIES || why == crate::backend::NO_CONNECTION => return Err(why),
                Err(_) => tokio::time::sleep(std::time::Duration::from_millis(400 << tried)).await,
            }
        }
    };
    for some in parts.chunks(TOGETHER) {
        futures_util::future::try_join_all(some.iter().map(|p| one(*p))).await?;
    }
    // The parts are written behind the player's back: a full disk says nothing to anybody.
    if worker.sounds.whole(std::slice::from_ref(&song.id)) == 1 { Ok(()) } else { Err(NO_SPACE.into()) }
}

/// The sound of a song for the player, and its length in ms.
pub(crate) async fn source(worker: &Arc<Worker>, song: &Track) -> anyhow::Result<(Source, u64)> {
    let saver = worker.saver();
    let (sound, stream, _) = pick(worker, song).await?;
    let from = Arc::new(supply(worker, song, &sound, stream).await?);
    let handle = Handle::current();
    let media = match &sound.form {
        Form::File { size } => {
            let size = *size;
            Media::File { size, opus: sound.opus, fetch: Arc::new(move |a, b| handle.block_on(from.read(Part::Bytes(a, b)))) }
        }
        Form::Segments { starts } => Media::Segments { starts: starts.clone(), fetch: Arc::new(move |i| handle.block_on(from.read(Part::Segment(i)))) },
    };
    let length_ms = sound.duration_ms;
    Ok((Source { media, loudness_db: sound.loudness_db, ahead_ms: saver.then_some(AHEAD_MS), length_ms }, length_ms))
}

#[derive(Clone, Copy)]
enum Part {
    Bytes(u64, u64),
    Segment(usize),
}

impl Part {
    /// Its name on disk, and its length where that is known.
    fn name(self) -> (u64, Option<u64>) {
        match self {
            Part::Bytes(a, b) => (a, Some(b - a + 1)),
            Part::Segment(i) => (i as u64, None),
        }
    }
}

/// The parts of one song, from disk or from YouTube. An address that is refused in the
/// middle of a song is replaced by a new one, once for all threads that read it.
struct Supply {
    /// Weak: a song that is still being fetched does not hold up the end of the program.
    worker: Weak<Worker>,
    song: String,
    sound: Sound,
    keeps: bool,
    /// The stream, once one was needed, and how many came before it.
    now: Mutex<(u32, Option<Arc<Stream>>)>,
    again: tokio::sync::Mutex<()>,
}

impl Supply {
    /// Called on the player's own threads, which may wait for the disk.
    async fn read(&self, part: Part) -> Result<Vec<u8>, String> {
        let worker = self.worker.upgrade().ok_or("Lyrivo is closing")?;
        let (name, length) = part.name();
        if self.keeps && let Some(b) = worker.sounds.read(&self.song, name, length) {
            return Ok(b);
        }
        let bytes = self.fetch(&worker, part).await?;
        if self.keeps {
            worker.sounds.write(&self.song, name, &bytes);
        }
        Ok(bytes)
    }

    async fn fetch(&self, worker: &Worker, part: Part) -> Result<Vec<u8>, String> {
        let get = async |s: &Stream| match part {
            Part::Bytes(a, b) => worker.yt.bytes(s, a, b).await,
            Part::Segment(i) => worker.yt.segment(s, i).await,
        };
        let (n, stream) = lock(&self.now).clone();
        let mut refused = None;
        if let Some(s) = stream {
            match get(&s).await {
                Ok(b) => return Ok(b),
                // A lost connection comes back; the address is not to blame.
                Err(e) if ytm::offline(&e) => return Err(words(&e)),
                Err(e) => refused = Some(format!("{e:#}")),
            }
        }
        let _one = self.again.lock().await;
        let (count, mut stream) = lock(&self.now).clone();
        if count == n && (stream.is_none() || refused.is_some()) {
            if let Some(why) = refused.as_ref().filter(|_| n >= 3) {
                return Err(why.clone());
            }
            let new = worker.yt.stream(&self.song, self.sound.quality == Quality::Little).await.map_err(|e| if ytm::offline(&e) { words(&e) } else { format!("{e:#}") })?;
            if !same_parts(&self.sound, &new) {
                // What is here cannot be finished with that. The player begins again, without it.
                worker.sounds.forget(&self.song);
                return Err(refused.unwrap_or_else(|| "YouTube has another file for this song now".into()));
            }
            log::info!("{} address in the middle of a song", if refused.is_some() { "a new" } else { "the first" });
            stream = Some(Arc::new(new));
            *lock(&self.now) = (n + 1, stream.clone());
        }
        let stream = stream.ok_or("the song has no address")?;
        get(&stream).await.map_err(|e| format!("{e:#}"))
    }
}

/// Whether the parts of a stream can go on from those of a sound.
fn same_parts(a: &Sound, b: &Stream) -> bool {
    a.itag == b.itag
        && match (&a.form, &b.address) {
            (Form::File { size: a }, Address::File { size: b, .. }) => a == b,
            (Form::Segments { starts }, Address::Segments(b)) => starts.len() == b.len(),
            _ => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(quality: Quality) -> Sound {
        Sound { form: Form::File { size: 10 }, quality, itag: 251, opus: true, bitrate: 1, duration_ms: 1, loudness_db: None }
    }

    #[test]
    fn a_whole_song_plays_from_here_unless_it_could_sound_better() {
        use Quality::*;
        for (here, want, does) in [(Plain, Some(Plain), true), (Premium, Some(Little), true), (Little, Some(Plain), false), (Plain, Some(Premium), false), (Little, None, true)] {
            assert_eq!(will_do(&sound(here), true, want), does, "{here:?} for {want:?}");
        }
        assert!(will_do(&sound(Little), false, Some(Little)));
        assert!(!will_do(&sound(Premium), false, Some(Little)), "the rest of it would cost more");
        assert!(!will_do(&sound(Plain), false, None));
    }

    #[test]
    fn what_was_chosen_is_there_next_time() {
        let dir = std::env::temp_dir().join(format!("keeping-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Keeping::read(&dir), Keeping { most_mb: 2_000, saver: false, warn: true });
        let k = Keeping { most_mb: 0, saver: true, warn: false };
        k.write(&dir).unwrap();
        assert_eq!(Keeping::read(&dir), k);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sizes_are_said_in_words() {
        let r = |songs, mb: u64| used(&Room { songs, bytes: mb * 1_000_000, ..Default::default() });
        assert_eq!([r(0, 0), r(1, 4), r(230, 1_290)], ["0 songs, 0 MB", "1 song, 4 MB", "230 songs, 1.2 GB"]);
    }
}
