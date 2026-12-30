//! Playlists somebody wants here whole, to hear without the internet. Their songs lie with
//! those that were heard and are the last to go; one task fetches what is missing, a song
//! after another, slowly enough not to look like a robot.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use model::Track;
use serde::{Deserialize, Serialize};

use crate::keeping::NO_SPACE;
use crate::backend::{NO_CONNECTION, Reading, Who, Worker, lock};
use crate::keeping::{self, size};

const FILE: &str = "downloads.json";
/// Between two songs.
const PACE: Duration = Duration::from_millis(900);
/// Until it is tried again without a connection, on mobile internet, and after songs were
/// refused one after another.
const SOON: Duration = Duration::from_secs(45);
const LATER: Duration = Duration::from_secs(15 * 60);
const REFUSED: usize = 4;
/// Downloads that take more than this together are asked about first.
pub const LARGE: u64 = 10_000_000_000;
/// About how many bytes a second of a song has: with little data, or as good as it can be.
const SECOND: [u64; 2] = [10_000, 33_000];
/// For a song whose length is not known.
const USUAL_S: u64 = 210;

/// How far the download of a playlist is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub here: usize,
    pub all: usize,
    pub state: State,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Songs are being fetched, or it is not its turn yet.
    #[default]
    Coming,
    /// All of it is here that can be had.
    Here,
    /// Somebody stopped it half way: what is here stays, and nothing more comes.
    Enough,
    /// This is mobile internet.
    Wifi,
    /// It would be very large, and nobody has said yes to that: how large, in words.
    Large(String),
    /// What went wrong, in words.
    Stopped(String),
}

impl Download {
    /// Whether there is something to stop, and something that would stay.
    pub fn can_stop(&self) -> bool {
        self.here > 0 && !matches!(self.state, State::Here | State::Enough)
    }
}

/// The songs of each playlist that was chosen, under its account and its id: an account
/// that is away keeps what it wanted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Chosen {
    lists: BTreeMap<String, Vec<String>>,
    /// The ones that may be very large.
    large: BTreeSet<String>,
    /// The ones that were stopped: their songs are only those that were here then.
    stopped: BTreeSet<String>,
}

fn key(account: &str, list: &str) -> String {
    format!("{account}/{list}")
}

impl Chosen {
    pub fn read(data: &Path) -> Chosen {
        std::fs::read(data.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write(&self, data: &Path) -> anyhow::Result<()> {
        let part = data.join(format!("{FILE}.part"));
        std::fs::write(&part, serde_json::to_vec(self)?)?;
        Ok(std::fs::rename(part, data.join(FILE))?)
    }

    pub fn songs(&self) -> HashSet<String> {
        self.lists.values().flatten().cloned().collect()
    }

    fn of(&self, account: &str) -> Vec<(String, Vec<String>)> {
        let of = |k: &String| k.split_once('/').filter(|k| k.0 == account).map(|k| k.1.to_owned());
        self.lists.iter().filter_map(|(k, songs)| Some((of(k)?, songs.clone()))).collect()
    }
}

/// What the task remembers for as long as the program runs.
#[derive(Default)]
pub(crate) struct Doing {
    states: HashMap<String, State>,
    /// Songs YouTube does not give: not asked for again until the next start.
    refused: HashSet<String>,
}

/// Why a playlist is left for now.
enum Left {
    Done,
    /// Something else may be more urgent.
    Again,
}

impl Worker {
    fn choose_downloads(&self, f: impl FnOnce(&mut Chosen)) {
        let new = {
            let mut c = lock(&self.chosen);
            f(&mut c);
            c.clone()
        };
        if let Err(e) = new.write(&self.data) {
            log::warn!("what is to be downloaded is not kept: {e:#}");
        }
        self.sounds.hold(new.songs());
    }

    /// The task looks again: something was chosen, or a playlist is another one now.
    pub(crate) fn look_at_downloads(&self) {
        self.again.store(true, Relaxed);
        self.kick.notify_one();
    }

    /// As the account was read last: known without a connection too.
    fn has_premium(&self) -> bool {
        matches!(&lock(&self.shown).who, Who::Someone(a) if a.premium)
    }

    pub async fn download(&self, list: &str) {
        if !self.has_premium() {
            return self.say("Only YouTube Premium can download playlists".into(), None);
        }
        let songs = self.tracks(list).map(|t| ids(&t)).unwrap_or_default();
        {
            let mut d = lock(&self.doing);
            d.states.remove(list);
            d.refused.clear();
        }
        self.choose_downloads(|c| {
            let key = key(&self.account_id(), list);
            c.stopped.remove(&key);
            c.lists.insert(key, songs);
        });
        self.show_downloads().await;
        self.look_at_downloads();
    }

    /// All of it, however large. `never_ask`: from now on for every playlist.
    pub async fn download_large(&self, list: &str, never_ask: bool) {
        if never_ask {
            self.choose(|k| k.warn = false).await;
        }
        self.choose_downloads(|c| _ = c.large.insert(key(&self.account_id(), list)));
        self.set_state(list, None).await;
        self.look_at_downloads();
    }

    /// How large all downloads get with this one, in words, where that has to be asked about.
    async fn too_large(&self, list: &str, tracks: &[Track]) -> Option<String> {
        let saver = {
            let k = lock(&self.keeping);
            if !k.warn {
                return None;
            }
            k.saver
        };
        if lock(&self.chosen).large.contains(&key(&self.account_id(), list)) {
            return None;
        }
        let second = SECOND[!saver as usize];
        let songs: Vec<(String, u64)> = tracks.iter().map(|t| (t.id.clone(), t.duration_s.map_or(USUAL_S, u64::from) * second)).collect();
        let sounds = self.sounds.clone();
        let count = move || {
            let missing: u64 = songs.iter().filter(|(id, _)| sounds.whole(std::slice::from_ref(id)) == 0).map(|(_, b)| b).sum();
            // With nothing more to fetch, there is nothing to ask.
            if missing == 0 { 0 } else { sounds.used().held_bytes + missing }
        };
        let all = tokio::task::spawn_blocking(count).await.unwrap_or(0);
        (all > LARGE).then(|| format!("Your downloads would take about {}. That is more than {}.", size(all), size(LARGE)))
    }

    /// On mobile internet as well, until Lyrivo is closed.
    pub async fn download_anyway(&self) {
        self.anyway.store(true, Relaxed);
        self.look_at_downloads();
    }

    /// Fetches no more of a playlist and keeps the songs that are here, until somebody wants
    /// the others after all.
    pub async fn stop_download(&self, list: &str) {
        let key = key(&self.account_id(), list);
        // First of all nothing more comes; the song that is on its way still ends.
        self.choose_downloads(|c| {
            if c.lists.contains_key(&key) {
                c.stopped.insert(key.clone());
            }
        });
        let songs = lock(&self.chosen).lists.get(&key).cloned().unwrap_or_default();
        let sounds = self.sounds.clone();
        let whole = move || songs.into_iter().filter(|s| sounds.whole(std::slice::from_ref(s)) == 1).collect::<Vec<_>>();
        let here = tokio::task::spawn_blocking(whole).await.unwrap_or_default();
        if here.is_empty() {
            return self.undownload(list).await;
        }
        self.choose_downloads(|c| {
            c.large.remove(&key);
            // Somebody may have taken it away meanwhile, or gone on.
            if c.stopped.contains(&key) && let Some(songs) = c.lists.get_mut(&key) {
                *songs = here;
            }
        });
        lock(&self.doing).states.remove(list);
        self.look_at_downloads();
        self.show_downloads().await;
        self.show_room().await;
    }

    /// The playlist stays, its songs go, but for those another download has too.
    pub async fn undownload(&self, list: &str) {
        let mut gone = vec![];
        self.choose_downloads(|c| {
            let key = key(&self.account_id(), list);
            c.large.remove(&key);
            c.stopped.remove(&key);
            gone = c.lists.remove(&key).unwrap_or_default();
        });
        lock(&self.doing).states.remove(list);
        let kept = lock(&self.chosen).songs();
        let sounds = self.sounds.clone();
        let _ = tokio::task::spawn_blocking(move || gone.iter().filter(|s| !kept.contains(*s)).for_each(|s| sounds.forget(s))).await;
        self.show_downloads().await;
        self.show_room().await;
        self.say(format!("The download of {} is removed", self.title(list)), None);
    }

    /// An account goes, and what it wanted with it.
    pub(crate) fn forget_downloads(&self, account: &str) {
        let other = |k: &String| k.split_once('/').is_none_or(|k| k.0 != account);
        self.choose_downloads(|c| {
            c.lists.retain(|k, _| other(k));
            c.large.retain(other);
            c.stopped.retain(other);
        });
    }

    /// Tells the window how far each is.
    pub(crate) async fn show_downloads(&self) {
        let lists = lock(&self.chosen).of(&self.account_id());
        let stopped = lock(&self.chosen).stopped.clone();
        let account = self.account_id();
        let sounds = self.sounds.clone();
        let counted = tokio::task::spawn_blocking(move || lists.into_iter().map(|(l, songs)| (l, sounds.whole(&songs), songs)).collect::<Vec<_>>()).await;
        let all: HashMap<String, Download> = {
            let d = lock(&self.doing);
            let one = |(list, here, songs): (String, usize, Vec<String>)| {
                let refused = songs.iter().filter(|s| d.refused.contains(*s)).count();
                let whole = !songs.is_empty() && here + refused >= songs.len();
                let state = if stopped.contains(&key(&account, &list)) { State::Enough } else if whole { State::Here } else { d.states.get(&list).cloned().unwrap_or_default() };
                (list, Download { here, all: songs.len(), state })
            };
            counted.unwrap_or_default().into_iter().map(one).collect()
        };
        if *lock(&self.shown).downloads != all {
            self.change(|s| s.downloads = all.into());
        }
    }

    async fn set_state(&self, list: &str, state: Option<State>) {
        {
            let mut d = lock(&self.doing);
            match state {
                Some(s) => drop(d.states.insert(list.into(), s)),
                None => drop(d.states.remove(list)),
            }
        }
        self.show_downloads().await;
    }

    /// The songs of a playlist, if they were ever read whole.
    fn tracks(&self, list: &str) -> Option<Arc<Vec<Track>>> {
        let shown = lock(&self.shown).songs.get(list).filter(|s| s.reading == Reading::No && !s.tracks.is_empty()).map(|s| s.tracks.clone());
        shown.or_else(|| lock(&self.store).playlist(list).ok().flatten().map(|k| Arc::new(k.tracks)).filter(|t| !t.is_empty()))
    }

    /// Waits, but no longer than until somebody wants something.
    async fn rest(&self, long: Duration) {
        let _ = tokio::time::timeout(long, self.kick.notified()).await;
    }

    /// The task, for as long as the program runs.
    pub(crate) async fn downloads(self: Arc<Self>) {
        self.sounds.hold(lock(&self.chosen).songs());
        loop {
            self.kick.notified().await;
            while self.again.swap(false, Relaxed) {
                let shown = lock(&self.shown).downloads.clone();
                let mut lists = lock(&self.chosen).of(&self.account_id());
                let stopped = lock(&self.chosen).stopped.clone();
                lists.retain(|(l, _)| !stopped.contains(&key(&self.account_id(), l)));
                // A short one does not wait for hours behind a long one.
                lists.sort_by_key(|(l, songs)| songs.len() - shown.get(l).map_or(0, |d| d.here.min(songs.len())));
                for (list, _) in lists {
                    if let Left::Again = self.fetch_list(&list).await {
                        self.again.store(true, Relaxed);
                        break;
                    }
                }
            }
        }
    }

    async fn fetch_list(self: &Arc<Self>, list: &str) -> Left {
        let (turn, account) = (self.turn(), self.account_id());
        let gone = || {
            let (c, key) = (lock(&self.chosen), key(&account, list));
            turn != self.turn() || !c.lists.contains_key(&key) || c.stopped.contains(&key)
        };
        if !self.has_premium() {
            return Left::Done;
        }
        if self.tracks(list).is_none() {
            self.open(list).await;
        }
        let Some(tracks) = self.tracks(list).filter(|_| !gone()) else { return Left::Done };
        let songs = ids(&tracks);
        let other = lock(&self.chosen).lists.get(&key(&account, list)).is_some_and(|s| *s != songs);
        if other {
            self.choose_downloads(|c| drop(c.lists.insert(key(&account, list), songs)));
        }
        if let Some(why) = self.too_large(list, &tracks).await {
            self.set_state(list, Some(State::Large(why))).await;
            return Left::Done;
        }
        self.set_state(list, None).await;
        let mut refused: Vec<String> = vec![];
        for song in tracks.iter() {
            loop {
                if gone() || self.again.load(Relaxed) {
                    return Left::Again;
                }
                // In whatever quality it is here: a change in Settings fetches nothing twice.
                if lock(&self.doing).refused.contains(&song.id) || self.sounds.whole(std::slice::from_ref(&song.id)) == 1 {
                    break;
                }
                let system = self.system.clone();
                let mobile = tokio::task::spawn_blocking(move || system.metered()).await.unwrap_or(false);
                if mobile && !self.anyway.load(Relaxed) {
                    self.set_state(list, Some(State::Wifi)).await;
                    self.rest(SOON).await;
                    continue;
                }
                match keeping::fetch_whole(self, song).await {
                    Ok(()) => {
                        refused.clear();
                        self.set_state(list, None).await;
                        self.show_room().await;
                        self.rest(PACE).await;
                        break;
                    }
                    Err(why) if why == NO_CONNECTION || why == NO_SPACE => {
                        let long = if why == NO_SPACE { LATER } else { SOON };
                        self.set_state(list, Some(State::Stopped(why))).await;
                        self.rest(long).await;
                    }
                    Err(why) => {
                        log::warn!("a song is not downloaded: {why}");
                        refused.push(song.id.clone());
                        lock(&self.doing).refused.insert(song.id.clone());
                        if refused.len() >= REFUSED {
                            // Not the songs are to blame: YouTube wants a rest.
                            lock(&self.doing).refused.retain(|s| !refused.contains(s));
                            refused.clear();
                            self.set_state(list, Some(State::Stopped("YouTube gives no more songs just now. It goes on by itself in a while.".into()))).await;
                            self.rest(LATER).await;
                        } else {
                            self.rest(PACE).await;
                        }
                    }
                }
            }
        }
        self.set_state(list, None).await;
        Left::Done
    }
}

fn ids(tracks: &[Track]) -> Vec<String> {
    let mut seen = HashSet::new();
    tracks.iter().filter(|t| seen.insert(&t.id)).map(|t| t.id.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_account_has_its_own_downloads_and_all_songs_are_held() {
        let mut c = Chosen::default();
        for (account, list, songs) in [("", "LM", ["a", "b"]), ("2", "LM", ["b", "c"]), ("", "PL/x", ["d", "a"])] {
            c.lists.insert(key(account, list), songs.map(str::to_owned).into());
        }
        assert_eq!(c.of("").iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["LM", "PL/x"]);
        assert_eq!(c.of("2"), [("LM".to_owned(), vec!["b".to_owned(), "c".into()])]);
        assert_eq!(c.songs().len(), 4);
        let dir = std::env::temp_dir().join(format!("downloads-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        c.write(&dir).unwrap();
        assert_eq!(Chosen::read(&dir), c);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_very_large_one_is_asked_about_first() {
        let dir = std::env::temp_dir().join(format!("downloads-large-{}", std::process::id()));
        let folders = crate::backend::Folders { cache: dir.join("cache"), data: dir.join("data"), config: dir.join("config") };
        let w = Worker::new(&folders, Default::default(), crate::deck::line().0, Arc::new(crate::system::Memory::default())).unwrap();
        let songs = |n: usize| (0..n).map(|k| Track { id: format!("s{k}"), duration_s: Some(200), ..Default::default() }).collect::<Vec<_>>();
        assert_eq!(w.too_large("L", &songs(1500)).await, None);
        assert_eq!(w.too_large("L", &songs(2000)).await.as_deref(), Some("Your downloads would take about 13.2 GB. That is more than 10 GB."));
        w.choose(|k| k.saver = true).await;
        assert_eq!(w.too_large("L", &songs(2000)).await, None, "in lower quality it fits");
        w.choose(|k| k.saver = false).await;
        w.download_large("L", false).await;
        assert_eq!(w.too_large("L", &songs(2000)).await, None);
        assert!(w.too_large("M", &songs(2000)).await.is_some());
        w.download_large("L", true).await;
        assert_eq!(w.too_large("M", &songs(2000)).await, None);
        // Windows keeps the folder while the library in it is still open.
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_download_is_counted_and_taken_away_but_for_songs_another_one_has() {
        use model::Account;
        use store::sounds::{Form, Quality, Sound};
        let dir = std::env::temp_dir().join(format!("downloads-task-{}", std::process::id()));
        let folders = crate::backend::Folders { cache: dir.join("cache"), data: dir.join("data"), config: dir.join("config") };
        let w = Worker::new(&folders, Default::default(), crate::deck::line().0, Arc::new(crate::system::Memory::default())).unwrap();
        let songs = |ids: &str| crate::backend::Songs { tracks: Arc::new(ids.chars().map(|c| Track { id: c.into(), ..Default::default() }).collect()), ..Default::default() };
        w.change(|s| s.songs = [("L".to_owned(), songs("abc")), ("M".into(), songs("cd"))].into());
        w.download("L").await;
        assert!(lock(&w.shown).downloads.is_empty(), "nobody with Premium is here");
        w.change(|s| s.who = Who::Someone(Account { premium: true, ..Default::default() }));
        w.download("L").await;
        w.download("M").await;
        for id in ["a", "c", "x"] {
            w.sounds.begin(id, &Sound { form: Form::File { size: 3 }, quality: Quality::Plain, itag: 1, opus: true, bitrate: 1, duration_ms: 1, loudness_db: None });
            w.sounds.write(id, 0, b"abc");
        }
        w.show_downloads().await;
        let far = |l: &str| lock(&w.shown).downloads.get(l).map(|d| (d.here, d.all, d.state.clone()));
        assert_eq!((far("L"), far("M")), (Some((2, 3, State::Coming)), Some((1, 2, State::Coming))));
        // One that YouTube does not give is no reason to wait for ever.
        lock(&w.doing).refused.insert("b".into());
        w.show_downloads().await;
        assert_eq!(far("L"), Some((2, 3, State::Here)));
        // Stopped, it is what is here; the others come once they are wanted after all.
        w.stop_download("M").await;
        assert_eq!((far("M"), Chosen::read(&folders.data).songs().contains("d")), (Some((1, 1, State::Enough)), false));
        w.download("M").await;
        assert_eq!(far("M"), Some((1, 2, State::Coming)));
        w.undownload("L").await;
        let here = ["a", "c", "x"].map(|id| w.sounds.find(id).is_some());
        assert_eq!((far("L"), here), (None, [false, true, true]));
        assert_eq!(Chosen::read(&folders.data).songs().len(), 2);
        // Where nothing is here yet, nothing is left of it.
        w.change(|s| _ = s.songs.insert("N".into(), songs("yz")));
        w.download("N").await;
        w.stop_download("N").await;
        assert_eq!((far("N"), Chosen::read(&folders.data).stopped.len()), (None, 0));
        // Windows keeps the folder while the library in it is still open.
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_song_that_is_twice_in_a_list_is_fetched_once() {
        let t = |id: &str| Track { id: id.into(), ..Default::default() };
        assert_eq!(ids(&[t("a"), t("b"), t("a")]), ["a", "b"]);
    }
}
