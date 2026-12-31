//! What came out lately. YouTube has a page of it, the same for everybody but for a mix of its own
//! choice. The artists somebody follows, hears or has in their playlists are picked out of it
//! here: no artist is asked about, a whole day costs three requests.

use std::collections::HashMap;
use std::sync::Arc;

use model::{Card, Release, Track};
use serde::{Deserialize, Serialize};

use crate::backend::{Reading, Worker, lock, words};
use crate::pages::fresh;

const RELEASES: &str = "releases";
/// The page is read again after this, in seconds.
const RELEASES_FOR: u64 = 24 * 3600;
/// Of those that are nobody's known here.
const OTHERS: usize = 40;
/// How much an artist counts for: followed, for a time their song was played here, and for a
/// song that is in the library or was heard lately.
const FOLLOWED: u64 = 100_000;
const PLAYED: u64 = 3;
const THERE: u64 = 1;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Releases {
    /// Albums and singles of artists they know, the one they know best first.
    pub yours: Vec<Card>,
    pub others: Vec<Card>,
    /// New songs YouTube has put together for them.
    pub songs: Arc<Vec<Track>>,
    pub reading: Reading,
}

/// As YouTube said it: who is known here can be another matter tomorrow.
#[derive(Default, Serialize, Deserialize)]
struct Kept {
    all: Vec<Release>,
    songs: Vec<Track>,
}

/// Those of known artists, and the first of the rest. `known`: how much each artist counts for, by their id.
fn sorted(all: &[Release], known: &HashMap<String, u64>) -> (Vec<Card>, Vec<Card>) {
    let worth = |r: &Release| r.artists.iter().filter_map(|a| known.get(a.id.as_deref()?)).max().copied().unwrap_or(0);
    let mut yours: Vec<(u64, &Release)> = all.iter().map(|r| (worth(r), r)).filter(|r| r.0 > 0).collect();
    // Among equals YouTube's order stays.
    yours.sort_by_key(|r| std::cmp::Reverse(r.0));
    let others = all.iter().filter(|r| worth(r) == 0).take(OTHERS);
    (yours.into_iter().map(|r| r.1.card.clone()).collect(), others.map(|r| r.card.clone()).collect())
}

impl Worker {
    /// The artists somebody knows, by their ids, and how well.
    fn known_artists(&self) -> HashMap<String, u64> {
        let (library, plays) = {
            let store = lock(&self.store);
            (store.library_songs().unwrap_or_default(), store.plays().unwrap_or_default())
        };
        let recent = lock(&self.shown).home.recent.clone();
        let mut known: HashMap<String, u64> = HashMap::new();
        let songs = library.iter().chain(recent.iter()).map(|t| (t, THERE)).chain(plays.iter().map(|(t, n)| (t, n * PLAYED)));
        for (song, n) in songs {
            for id in song.artists.iter().filter_map(|a| a.id.as_ref()) {
                *known.entry(id.clone()).or_default() += n;
            }
        }
        for id in self.followed().into_iter().flat_map(|f| f.1).filter_map(|a| a.id) {
            *known.entry(id).or_default() += FOLLOWED;
        }
        known
    }

    fn change_releases(&self, f: impl FnOnce(&mut Releases)) {
        self.change(|s| f(Arc::make_mut(&mut s.releases)));
    }

    fn show_releases(&self, kept: &Kept) {
        let (yours, others) = sorted(&kept.all, &self.known_artists());
        self.change_releases(|r| (r.yours, r.others, r.songs) = (yours, others, Arc::new(kept.songs.clone())));
    }

    /// Somebody looks at the page: what is kept at once, then today's.
    pub async fn releases(&self) {
        self.somebody().await;
        let kept = self.noted::<Kept>(RELEASES);
        if let Some(n) = &kept {
            self.show_releases(&n.it);
        }
        if kept.as_ref().is_some_and(|n| fresh(n.at, RELEASES_FOR)) || !lock(&self.busy).insert(RELEASES.into()) {
            return;
        }
        let turn = self.turn();
        self.change_releases(|r| r.reading = Reading::Yes);
        let answer = self.ask_releases(turn, kept.map(|n| n.it).unwrap_or_default()).await;
        if turn != self.turn() {
            return;
        }
        lock(&self.busy).remove(RELEASES);
        match answer {
            Ok(new) => {
                self.note(RELEASES, &new);
                self.show_releases(&new);
                self.change_releases(|r| r.reading = Reading::No);
            }
            Err(e) => {
                log::warn!("what is new was not read: {e:#}");
                self.change_releases(|r| r.reading = Reading::Failed(words(&e)));
            }
        }
    }

    async fn ask_releases(&self, turn: u64, before: Kept) -> anyhow::Result<Kept> {
        if let Err(e) = self.read_followed(turn).await {
            log::warn!("the followed artists were not read: {e:#}");
        }
        // The long list is two megabytes before it is packed.
        let (all, mix) = self.yt.releases(!self.saver()).await?;
        let songs = match mix {
            Some(id) => match self.yt.playlist_start(&id).await {
                Ok(start) => start.page.tracks,
                Err(e) => {
                    log::warn!("the mix of new songs was not read: {e:#}");
                    before.songs
                }
            },
            None => vec![],
        };
        Ok(Kept { all, songs })
    }
}

#[cfg(test)]
mod tests {
    use model::{Kind, Link};

    use super::*;

    #[test]
    fn whom_somebody_knows_best_comes_first() {
        let release = |title: &str, by: &[&str]| Release {
            card: Card { kind: Kind::Album, id: title.into(), title: title.into(), subtitle: String::new(), cover: None, song: None },
            artists: by.iter().map(|id| Link { name: (*id).into(), id: Some((*id).into()) }).collect(),
        };
        let all = [release("stranger", &["x"]), release("once", &["a"]), release("together", &["x", "b"]), release("followed", &["f"]), release("once too", &["c"])];
        let known: HashMap<String, u64> = [("a", 1), ("b", 40), ("c", 1), ("f", FOLLOWED)].map(|(id, n)| (id.to_owned(), n)).into();
        let (yours, others) = sorted(&all, &known);
        let titles = |c: &[Card]| c.iter().map(|c| c.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&yours), ["followed", "together", "once", "once too"]);
        assert_eq!(titles(&others), ["stranger"]);
        assert!(sorted(&all, &HashMap::new()).0.is_empty());
    }
}
