//! The songs that play, one after another: their order, shuffled or not, and what comes
//! after the one that is on.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    /// The whole queue.
    All,
    /// This song.
    One,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Queue<T> {
    /// In the order they came.
    songs: Arc<Vec<T>>,
    /// Places in `songs`, in the order they play.
    order: Vec<u32>,
    /// The place in `order` of the song that is on.
    at: usize,
    shuffled: bool,
    pub repeat: Repeat,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Queue { songs: Arc::default(), order: vec![], at: 0, shuffled: false, repeat: Repeat::Off }
    }
}

impl<T: Clone> Queue<T> {
    /// Takes these songs in place of the old ones. `first` is the one to begin with; with
    /// `None` and a shuffled queue, any of them.
    pub fn set(&mut self, songs: Arc<Vec<T>>, first: Option<usize>, seed: u64) {
        self.order = (0..songs.len() as u32).collect();
        self.songs = songs;
        self.at = first.unwrap_or(0).min(self.order.len().saturating_sub(1));
        if self.shuffled {
            if first.is_none() && !self.order.is_empty() {
                self.at = (mixed(seed) % self.order.len() as u64) as usize;
            }
            self.mix(seed);
        }
    }

    /// A queue read from disk can be anything.
    pub fn whole(&self) -> bool {
        self.order.iter().all(|k| (*k as usize) < self.songs.len()) && (self.at < self.order.len() || self.order.is_empty())
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    pub fn shuffled(&self) -> bool {
        self.shuffled
    }

    fn song(&self, at: usize) -> Option<&T> {
        self.songs.get(*self.order.get(at)? as usize)
    }

    pub fn now(&self) -> Option<&T> {
        self.song(self.at)
    }

    /// The songs after this one, in order.
    pub fn after(&self) -> impl Iterator<Item = &T> {
        (self.at + 1..self.order.len()).filter_map(|k| self.song(k))
    }

    fn next_place(&self, asked: bool) -> Option<usize> {
        if self.order.is_empty() {
            return None;
        }
        // Somebody who presses Next wants another song.
        if self.repeat == Repeat::One && !asked {
            return Some(self.at);
        }
        let next = self.at + 1;
        if next < self.order.len() { Some(next) } else { (self.repeat != Repeat::Off).then_some(0) }
    }

    /// The song that will follow this one by itself.
    pub fn following(&self) -> Option<&T> {
        self.song(self.next_place(false)?)
    }

    /// Goes on to the next song. `asked`: somebody pressed Next; otherwise this one ended.
    /// `false` at the end of the queue, which then stays where it is.
    pub fn go_on(&mut self, asked: bool) -> bool {
        let Some(next) = self.next_place(asked) else { return false };
        self.at = next;
        true
    }

    /// Goes on to the song `k` places after the next one, over those between.
    pub fn jump(&mut self, k: usize) -> bool {
        let there = self.at + 1 + k;
        let ok = there < self.order.len();
        if ok {
            self.at = there;
        }
        ok
    }

    pub fn go_back(&mut self) -> bool {
        if self.at > 0 {
            self.at -= 1;
        } else if self.repeat == Repeat::All && !self.order.is_empty() {
            self.at = self.order.len() - 1;
        } else {
            return false;
        }
        true
    }

    /// Goes to the first song that is the one looked for.
    pub fn go_to(&mut self, wanted: impl Fn(&T) -> bool) -> bool {
        // From where it is: a song can be there twice.
        let n = self.order.len();
        let found = (0..n).map(|k| (self.at + k) % n).find(|k| self.song(*k).is_some_and(&wanted));
        self.at = found.unwrap_or(self.at);
        found.is_some()
    }

    /// The song that is on stays on; what comes after it changes.
    pub fn shuffle(&mut self, on: bool, seed: u64) {
        if self.shuffled == on {
            return;
        }
        self.shuffled = on;
        if on {
            self.mix(seed);
        } else if let Some(song) = self.order.get(self.at).copied() {
            self.order.sort_unstable();
            self.at = self.order.iter().position(|k| *k == song).unwrap_or(0);
        }
    }

    /// The song that is on first, then the others in any order (Fisher and Yates).
    fn mix(&mut self, seed: u64) {
        if self.order.is_empty() {
            return;
        }
        self.order.swap(0, self.at);
        self.at = 0;
        let mut state = seed;
        for k in (2..self.order.len()).rev() {
            state = mixed(state);
            self.order.swap(k, 1 + (state % k as u64) as usize);
        }
    }

    /// Puts songs at the end.
    pub fn append(&mut self, songs: Vec<T>) {
        let first = self.songs.len() as u32;
        self.order.extend(first..first + songs.len() as u32);
        Arc::make_mut(&mut self.songs).extend(songs);
    }

    pub fn all(&self) -> &[T] {
        &self.songs
    }

    /// Puts a song right after this one.
    pub fn insert(&mut self, song: T) {
        let place = self.songs.len() as u32;
        Arc::make_mut(&mut self.songs).push(song);
        let at = (self.at + 1).min(self.order.len());
        self.order.insert(at, place);
    }
}

/// SplitMix64: a number that looks like chance, out of one that does not.
fn mixed(n: u64) -> u64 {
    let n = n.wrapping_add(0x9e3779b97f4a7c15);
    let n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    let n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    n ^ (n >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(n: u32, first: usize) -> Queue<u32> {
        let mut q = Queue::default();
        q.set(Arc::new((0..n).collect()), Some(first), 1);
        q
    }

    fn all(q: &Queue<u32>) -> Vec<u32> {
        q.now().into_iter().chain(q.after()).copied().collect()
    }

    #[test]
    fn it_goes_on_and_back_and_stops_at_the_ends() {
        let mut q = queue(3, 1);
        assert!(q.go_on(false) && q.now() == Some(&2) && q.following().is_none());
        assert!(!q.go_on(true) && q.now() == Some(&2));
        assert!(q.go_back() && q.go_back() && !q.go_back() && q.now() == Some(&0));
        assert!(q.go_to(|s| *s == 2) && !q.go_to(|s| *s == 9) && q.now() == Some(&2));
        assert!(!Queue::<u32>::default().go_to(|_| true));
    }

    #[test]
    fn repeating() {
        let mut q = queue(2, 1);
        q.repeat = Repeat::All;
        assert_eq!(q.following(), Some(&0));
        assert!(q.go_on(false) && q.go_back() && q.now() == Some(&1));
        q.repeat = Repeat::One;
        assert_eq!(q.following(), Some(&1));
        assert!(q.go_on(false) && q.now() == Some(&1));
        assert!(q.go_on(true) && q.now() == Some(&0), "Next still goes on");
    }

    #[test]
    fn shuffling_keeps_the_song_and_loses_none() {
        let mut q = queue(50, 20);
        q.shuffle(true, 7);
        let mixed = all(&q);
        assert_eq!((mixed[0], mixed.len()), (20, 50));
        assert!(mixed.windows(2).filter(|w| w[1] == w[0] + 1).count() < 10);
        q.go_on(true);
        let song = *q.now().unwrap();
        q.shuffle(false, 0);
        assert_eq!(all(&q), (song..50).collect::<Vec<_>>());
        q.shuffle(true, 8);
        q.set(Arc::new((0..50).collect()), None, 9);
        assert_eq!(all(&q).len(), 50);
    }

    #[test]
    fn a_song_put_next_is_next() {
        for shuffled in [false, true] {
            let mut q = queue(5, 2);
            q.shuffle(shuffled, 3);
            q.insert(99);
            assert_eq!((q.following(), q.len()), (Some(&99), 6));
        }
        let mut q = queue(2, 1);
        q.append(vec![7, 8]);
        assert_eq!((all(&q), q.all().len()), (vec![1, 7, 8], 4));
        let mut empty = Queue::default();
        empty.insert(1);
        assert_eq!(empty.now(), Some(&1));
        assert!(empty.whole() && !Queue { order: vec![4], ..queue(2, 0) }.whole());
    }

    #[test]
    fn a_song_further_down_can_be_picked() {
        let mut q = Queue::default();
        q.set(Arc::new(vec!["a", "b", "c", "d"]), Some(0), 0);
        assert!(q.jump(1));
        assert_eq!((q.now(), q.after().count()), (Some(&"c"), 1));
        assert!(!q.jump(1));
        assert_eq!(q.now(), Some(&"c"));
    }
}
