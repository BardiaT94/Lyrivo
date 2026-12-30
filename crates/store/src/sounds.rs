//! The sound of songs that were heard, kept so that they play again without the internet. A
//! folder for each song, with the parts of it as they came from the network; the songs heard
//! longest ago go first when they get too many.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

const ABOUT: &str = "about.json";

/// How good the sound is that was asked for, the least first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Little,
    Plain,
    Premium,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    /// One file of this many bytes. Its parts are named by the byte they begin at.
    File { size: u64 },
    /// A few seconds in each part: when each begins, in ms.
    Segments { starts: Vec<u64> },
}

/// What is known about a song's sound beside the sound itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    pub form: Form,
    pub quality: Quality,
    pub itag: u32,
    pub opus: bool,
    pub bitrate: u64,
    pub duration_ms: u64,
    pub loudness_db: Option<f32>,
}

impl Sound {
    /// About how many bytes all of it has.
    pub fn bytes(&self) -> u64 {
        match self.form {
            Form::File { size } => size,
            Form::Segments { .. } => self.bitrate / 8 * self.duration_ms / 1000,
        }
    }

    /// Whether these parts, by name and length, are all of it.
    fn whole(&self, parts: &HashMap<u64, u64>) -> bool {
        match &self.form {
            Form::Segments { starts } => (0..starts.len() as u64).all(|k| parts.contains_key(&k)),
            Form::File { size } => {
                let mut at = 0;
                while at < *size {
                    match parts.get(&at) {
                        Some(n) if *n > 0 => at += n,
                        _ => return false,
                    }
                }
                at == *size
            }
        }
    }
}

struct Song {
    sound: Sound,
    /// The length of each part that is here.
    parts: HashMap<u64, u64>,
    heard: SystemTime,
}

impl Song {
    fn bytes(&self) -> u64 {
        self.parts.values().sum()
    }
}

#[derive(Default)]
struct All {
    /// Songs of playlists somebody wants here: they do not count, and never go by themselves.
    held: HashSet<String>,
    songs: HashMap<String, Song>,
    read: bool,
}

pub struct Sounds {
    dir: PathBuf,
    most: AtomicU64,
    all: Mutex<All>,
    number: AtomicU64,
}

/// How much is kept now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Used {
    /// The songs that are here from beginning to end.
    pub songs: usize,
    pub bytes: u64,
    /// The same of those that are held, which are not among the others.
    pub held: usize,
    pub held_bytes: u64,
}

impl Sounds {
    /// `most`: how many bytes they may take together; with 0 nothing is kept. The folder is
    /// read when somebody first asks for something in it.
    pub fn new(dir: &Path, most: u64) -> Sounds {
        Sounds { dir: dir.to_owned(), most: most.into(), all: Default::default(), number: Default::default() }
    }

    fn all(&self) -> MutexGuard<'_, All> {
        let mut all = self.all.lock().unwrap_or_else(|e| e.into_inner());
        if !all.read {
            all.read = true;
            for d in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
                let Ok(id) = d.file_name().into_string() else { continue };
                match read_song(&d.path()) {
                    Some(song) => drop(all.songs.insert(id, song)),
                    // Begun and never finished, or from another version.
                    None => drop(std::fs::remove_dir_all(d.path())),
                }
            }
        }
        all
    }

    fn folder(&self, song: &str) -> Option<PathBuf> {
        // YouTube's ids have nothing else in them; the name of a folder must not lead elsewhere.
        let good = !song.is_empty() && song.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        good.then(|| self.dir.join(song))
    }

    /// What is here of a song, and whether that is all of it.
    pub fn find(&self, song: &str) -> Option<(Sound, bool)> {
        let all = self.all();
        let s = all.songs.get(song)?;
        Some((s.sound.clone(), s.sound.whole(&s.parts)))
    }

    /// A song begins. What is here of it stays if it is the same sound. It says whether the
    /// song is to be kept: a very long one would push out all others.
    pub fn begin(&self, song: &str, sound: &Sound) -> bool {
        let (Some(dir), most) = (self.folder(song), self.most.load(Relaxed)) else { return false };
        let mut all = self.all();
        if sound.bytes() > most / 2 && !all.held.contains(song) {
            return false;
        }
        if let Some(s) = all.songs.get_mut(song).filter(|s| s.sound == *sound) {
            s.heard = SystemTime::now();
            if let Ok(f) = std::fs::File::options().write(true).open(dir.join(ABOUT)) {
                let _ = f.set_modified(s.heard);
            }
            return true;
        }
        all.songs.remove(song);
        let made = (|| {
            if dir.exists() {
                std::fs::remove_dir_all(&dir)?;
            }
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(ABOUT), serde_json::to_vec(sound)?)
        })();
        if let Err(e) = made {
            log::warn!("a song is not kept: {e}");
            return false;
        }
        all.songs.insert(song.to_owned(), Song { sound: sound.clone(), parts: HashMap::new(), heard: SystemTime::now() });
        true
    }

    /// The part `name` of a song, if it is here with this length, or with any.
    pub fn read(&self, song: &str, name: u64, length: Option<u64>) -> Option<Vec<u8>> {
        let here = *self.all().songs.get(song)?.parts.get(&name)?;
        if length.is_some_and(|n| n != here) {
            return None;
        }
        let bytes = std::fs::read(self.folder(song)?.join(name.to_string())).ok().filter(|b| b.len() as u64 == here);
        if bytes.is_none() {
            // Somebody took it away: it comes from the network again.
            if let Some(s) = self.all().songs.get_mut(song) {
                s.parts.remove(&name);
            }
        }
        bytes
    }

    /// Keeps a part of a song that has begun.
    pub fn write(&self, song: &str, name: u64, bytes: &[u8]) {
        let Some(dir) = self.folder(song) else { return };
        // Whole or not at all, also when two write the same one.
        let part = dir.join(format!("{name}.{}", self.number.fetch_add(1, Relaxed)));
        if let Err(e) = std::fs::write(&part, bytes).and_then(|()| std::fs::rename(&part, dir.join(name.to_string()))) {
            let _ = std::fs::remove_file(part);
            log::warn!("a part of a song is not kept: {e}");
            return;
        }
        let mut all = self.all();
        match all.songs.get_mut(song) {
            Some(s) => drop(s.parts.insert(name, bytes.len() as u64)),
            // It was deleted meanwhile.
            None => drop(std::fs::remove_dir_all(dir)),
        }
        self.tidy(&mut all, Some(song));
    }

    /// The songs heard longest ago go until the others have room; never the one being written.
    fn tidy(&self, all: &mut All, spare: Option<&str>) {
        let most = self.most.load(Relaxed);
        let held = &all.held;
        let mut sum: u64 = all.songs.iter().filter(|(id, _)| !held.contains(*id)).map(|(_, s)| s.bytes()).sum();
        while sum > most {
            let held = &all.held;
            let oldest = all.songs.iter().filter(|(id, _)| Some(id.as_str()) != spare && !held.contains(*id)).min_by_key(|(_, s)| s.heard).map(|(id, _)| id.clone());
            let Some(id) = oldest else { return };
            sum -= self.remove(all, &id);
        }
    }

    fn remove(&self, all: &mut All, song: &str) -> u64 {
        if let Some(dir) = self.folder(song)
            && let Err(e) = std::fs::remove_dir_all(dir)
        {
            log::warn!("a song kept before is still there: {e}");
        }
        all.songs.remove(song).map_or(0, |s| s.bytes())
    }

    /// What is kept of a song is of no use any more.
    pub fn forget(&self, song: &str) {
        self.remove(&mut self.all(), song);
    }

    /// All that were only heard.
    pub fn forget_all(&self) {
        let mut all = self.all();
        let songs: Vec<String> = all.songs.keys().filter(|id| !all.held.contains(*id)).cloned().collect();
        for s in &songs {
            self.remove(&mut all, s);
        }
    }

    /// These stay until somebody takes them away.
    pub fn hold(&self, songs: HashSet<String>) {
        self.all().held = songs;
    }

    /// How many of these songs are here from beginning to end.
    pub fn whole(&self, songs: &[String]) -> usize {
        let all = self.all();
        songs.iter().filter(|id| all.songs.get(*id).is_some_and(|s| s.sound.whole(&s.parts))).count()
    }

    pub fn keep_at_most(&self, bytes: u64) {
        self.most.store(bytes, Relaxed);
        self.tidy(&mut self.all(), None);
    }

    pub fn used(&self) -> Used {
        let all = self.all();
        let all = &*all;
        let count = |held: bool| {
            let of = || all.songs.iter().filter(move |(id, _)| all.held.contains(*id) == held).map(|(_, s)| s);
            (of().filter(|s| s.sound.whole(&s.parts)).count(), of().map(Song::bytes).sum())
        };
        let ((songs, bytes), (held, held_bytes)) = (count(false), count(true));
        Used { songs, bytes, held, held_bytes }
    }
}

fn read_song(dir: &Path) -> Option<Song> {
    let about = dir.join(ABOUT);
    let sound = serde_json::from_slice(&std::fs::read(&about).ok()?).ok()?;
    let heard = std::fs::metadata(&about).and_then(|m| m.modified()).ok()?;
    let mut parts = HashMap::new();
    for f in std::fs::read_dir(dir).ok()?.flatten() {
        let name = f.file_name();
        match name.to_str().and_then(|n| n.parse().ok()) {
            Some(n) => drop(parts.insert(n, f.metadata().ok()?.len())),
            None if name != ABOUT => drop(std::fs::remove_file(f.path())),
            None => {}
        }
    }
    Some(Song { sound, parts, heard })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn folder(name: &str) -> Folder {
        Folder(std::env::temp_dir().join(format!("sounds-{name}-{}", std::process::id())))
    }

    fn file(size: u64) -> Sound {
        Sound { form: Form::File { size }, quality: Quality::Plain, itag: 251, opus: true, bitrate: 128_000, duration_ms: 1000, loudness_db: Some(1.5) }
    }

    #[test]
    fn a_song_is_whole_when_all_its_parts_are_there() {
        let dir = folder("whole");
        let s = Sounds::new(&dir.0, 1000);
        assert!(s.begin("a", &file(30)));
        s.write("a", 10, &[2; 20]);
        assert_eq!(s.find("a"), Some((file(30), false)));
        s.write("a", 0, &[1; 10]);
        assert_eq!(s.find("a"), Some((file(30), true)));
        assert_eq!((s.read("a", 0, Some(10)), s.read("a", 0, Some(9)), s.read("a", 5, None)), (Some(vec![1; 10]), None, None));

        // After a new start as well, without what was only half written.
        std::fs::write(dir.0.join("a").join("0.7"), "half").unwrap();
        std::fs::create_dir_all(dir.0.join("nothing")).unwrap();
        let s = Sounds::new(&dir.0, 1000);
        assert_eq!((s.find("a"), s.used()), (Some((file(30), true)), Used { songs: 1, bytes: 30, ..Default::default() }));
        assert!(!dir.0.join("nothing").exists() && !dir.0.join("a").join("0.7").exists());
        // A part that is gone is missing, not wrong.
        std::fs::remove_file(dir.0.join("a").join("10")).unwrap();
        assert_eq!((s.read("a", 10, None), s.find("a").unwrap().1), (None, false));
        // Another sound of the same song takes its place.
        assert!(s.begin("a", &Sound { quality: Quality::Premium, ..file(30) }));
        assert_eq!(s.read("a", 0, None), None);
    }

    #[test]
    fn segments_are_counted() {
        let dir = folder("segments");
        let s = Sounds::new(&dir.0, 100_000);
        let sound = Sound { form: Form::Segments { starts: vec![0, 5000] }, ..file(0) };
        s.begin("a", &sound);
        s.write("a", 1, &[1; 7]);
        assert!(!s.find("a").unwrap().1);
        s.write("a", 0, &[1; 9]);
        assert!(s.find("a").unwrap().1);
    }

    #[test]
    fn the_songs_heard_last_stay() {
        let dir = folder("last");
        let s = Sounds::new(&dir.0, 100);
        for id in ["a", "b", "c"] {
            assert!(s.begin(id, &file(30)));
            s.write(id, 0, &[0; 30]);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Heard again: now `b` is the oldest.
        assert!(s.begin("a", &file(30)));
        s.begin("d", &file(30));
        s.write("d", 0, &[0; 30]);
        let here = |s: &Sounds| ["a", "b", "c", "d"].map(|id| s.find(id).is_some());
        assert_eq!(here(&s), [true, false, true, true]);
        assert!(!s.begin("long", &file(51)), "it would take more than half of the room");
        s.keep_at_most(40);
        assert_eq!(here(&s), [false, false, false, true]);
        s.keep_at_most(0);
        assert_eq!((s.used(), s.begin("a", &file(30))), (Used::default(), false));
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0);
    }

    #[test]
    fn songs_that_are_held_stay_and_take_no_room() {
        let dir = folder("held");
        let s = Sounds::new(&dir.0, 60);
        s.hold(["a".to_owned(), "b".into()].into());
        for id in ["a", "b", "c", "d", "e"] {
            assert!(s.begin(id, &file(30)));
            s.write(id, 0, &[0; 30]);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let here = |s: &Sounds| ["a", "b", "c", "d", "e"].map(|id| s.find(id).is_some());
        assert_eq!(here(&s), [true, true, false, true, true]);
        assert_eq!(s.used(), Used { songs: 2, bytes: 60, held: 2, held_bytes: 60 });
        assert_eq!(s.whole(&["a".to_owned(), "c".into(), "d".into()]), 2);
        // Even where nothing that was heard may stay.
        s.keep_at_most(0);
        assert_eq!((here(&s), s.begin("f", &file(3)), s.begin("a", &file(300))), ([true, true, false, false, false], false, true));
        s.forget_all();
        assert!(s.find("b").is_some());
    }

    #[test]
    fn what_was_deleted_meanwhile_stays_deleted() {
        let dir = folder("deleted");
        let s = Sounds::new(&dir.0, 1000);
        s.begin("a", &file(30));
        s.forget_all();
        s.write("a", 0, &[0; 30]);
        assert_eq!((s.find("a"), s.used()), (None, Used::default()));
        assert!(!s.begin("../a", &file(3)), "a name that leads elsewhere");
    }
}
