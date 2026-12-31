//! The order of the playlists. YouTube has only its own, so what somebody moved or pinned is
//! kept on this device, for each account in its own library.

use model::Playlist;
use serde::{Deserialize, Serialize};

use crate::backend::{Snapshot, Worker, lock};
use crate::edits::ADD_LIST;

const ARRANGED: &str = "arranged";

/// What somebody changed about the order, by the ids of the playlists.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arranged {
    /// All of them, once one was moved; empty while the order is YouTube's.
    order: Vec<String>,
    /// These stand at the top, in this order.
    pinned: Vec<String>,
}

impl Arranged {
    /// The library without its top. New playlists come after the one they follow at YouTube.
    fn whole(&self, theirs: &[Playlist]) -> Vec<Playlist> {
        let mut all: Vec<Playlist> = self.order.iter().filter_map(|id| theirs.iter().find(|l| l.id == *id)).cloned().collect();
        let mut before: Option<&str> = None;
        for l in theirs {
            if !self.order.contains(&l.id) {
                let at = before.and_then(|b| all.iter().position(|a| a.id == b)).map_or(0, |k| k + 1);
                all.insert(at, l.clone());
            }
            before = Some(&l.id);
        }
        all
    }

    /// As they are shown: the default one, the pinned ones, the others.
    fn shown(&self, theirs: &[Playlist], default: Option<&str>) -> Vec<Playlist> {
        let mut all = self.whole(theirs);
        all.sort_by_key(|l| {
            if Some(l.id.as_str()) == default {
                return (0, 0);
            }
            self.pinned.iter().position(|p| *p == l.id).map_or((2, 0), |k| (1, k))
        });
        all
    }

    fn pin(&mut self, list: &str, on: bool) {
        self.pinned.retain(|p| p != list);
        if on {
            self.pinned.push(list.into());
        }
    }

    /// Puts a playlist at place `to` among those it stands with: the pinned ones, or the
    /// others. The default one stays where it is.
    fn place(&mut self, theirs: &[Playlist], default: Option<&str>, list: &str, to: usize) {
        if default == Some(list) || !theirs.iter().any(|l| l.id == list) {
            return;
        }
        let up = self.pinned.iter().any(|p| p == list);
        let with = |l: &&Playlist| l.id != list && Some(l.id.as_str()) != default && self.pinned.contains(&l.id) == up;
        let with: Vec<String> = self.shown(theirs, default).iter().filter(with).map(|l| l.id.clone()).collect();
        if !up {
            self.order = self.whole(theirs).into_iter().map(|l| l.id).collect();
        }
        let all = if up { &mut self.pinned } else { &mut self.order };
        all.retain(|l| l != list);
        let find = |id: &String| all.iter().position(|l| l == id);
        let at = with.get(to).and_then(find).or_else(|| with.last().and_then(find).map(|k| k + 1)).unwrap_or(all.len());
        all.insert(at, list.into());
    }

    fn forget(&mut self, list: &str) {
        self.order.retain(|l| l != list);
        self.pinned.retain(|l| l != list);
    }
}

impl Snapshot {
    /// The place of a playlist among those it can change places with, and how many they are.
    /// The default one always stands first.
    pub fn place(&self, list: &str) -> Option<(usize, usize)> {
        let default = self.add_list.as_ref().map(|a| a.id.as_str());
        if default == Some(list) {
            return None;
        }
        let up = self.pinned.iter().any(|p| p == list);
        let with = || self.lists.iter().filter(|l| Some(l.id.as_str()) != default && self.pinned.contains(&l.id) == up);
        Some((with().position(|l| l.id == list)?, with().count()))
    }
}

/// YouTube's own lists, which nobody can take out of a library: the songs that are liked,
/// episodes for later and new episodes.
pub fn stays(list: &str) -> bool {
    ["LM", "SE", "RDPN"].contains(&list)
}

/// Names as people say them: "Robin and Sam", "Robin, Sam and Kim".
pub fn together(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The same with first names only, for a narrow place.
pub fn first_names(names: &[String]) -> String {
    together(&names.iter().map(|n| n.split_whitespace().next().unwrap_or(n).to_owned()).collect::<Vec<_>>())
}

impl Worker {
    fn arranged(&self) -> Arranged {
        lock(&self.store).note(ARRANGED).ok().flatten().unwrap_or_default()
    }

    /// Shows the library, which is given in YouTube's order.
    pub fn show_lists(&self, theirs: &[Playlist]) {
        let arranged = self.arranged();
        let default = lock(&self.store).note::<String>(ADD_LIST).ok().flatten();
        let lists = arranged.shown(theirs, default.as_deref());
        let none = default.as_deref() == Some("");
        self.change(|s| (s.lists, s.pinned, s.no_default) = (lists.into(), arranged.pinned.into(), none));
        self.show_add_list();
        self.show_people();
    }

    /// Changes the order here; nobody else hears of it.
    fn arrange(&self, f: impl FnOnce(&mut Arranged, &[Playlist], Option<&str>)) {
        let mut arranged = self.arranged();
        let theirs = self.theirs();
        let default = lock(&self.shown).add_list.as_ref().map(|a| a.id.clone());
        f(&mut arranged, &theirs, default.as_deref());
        if let Err(e) = lock(&self.store).set_note(ARRANGED, &arranged) {
            log::warn!("the order is not kept: {e:#}");
        }
        self.show_lists(&theirs);
    }

    /// The library as it is kept, in YouTube's order.
    pub fn theirs(&self) -> Vec<Playlist> {
        lock(&self.store).playlists().unwrap_or_else(|e| {
            log::warn!("playlists not read from disk: {e:#}");
            vec![]
        })
    }

    pub fn pin(&self, list: &str, on: bool) {
        self.arrange(|a, _, _| a.pin(list, on));
    }

    pub fn place(&self, list: &str, to: usize) {
        self.arrange(|a, theirs, default| a.place(theirs, default, list, to));
    }

    /// A playlist that is gone leaves no trace in the order.
    pub fn unarrange(&self, list: &str) {
        self.arrange(|a, _, _| a.forget(list));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lists(ids: &str) -> Vec<Playlist> {
        ids.chars().map(|c| Playlist { id: c.into(), ..Default::default() }).collect()
    }

    fn shown(a: &Arranged, theirs: &str, default: Option<&str>) -> String {
        a.shown(&lists(theirs), default).iter().map(|l| l.id.as_str()).collect()
    }

    #[test]
    fn the_default_one_is_first_then_the_pinned_ones() {
        let mut a = Arranged::default();
        assert_eq!(shown(&a, "abcde", None), "abcde");
        assert_eq!(shown(&a, "abcde", Some("c")), "cabde");
        a.pin("e", true);
        a.pin("b", true);
        assert_eq!(shown(&a, "abcde", Some("c")), "cebad");
        // One that is both stands once, and is still pinned when another one is the default.
        a.pin("c", true);
        assert_eq!(shown(&a, "abcde", Some("c")), "cebad");
        assert_eq!(shown(&a, "abcde", Some("a")), "aebcd");
        a.pin("e", false);
        assert_eq!(shown(&a, "abcde", Some("a")), "abcde");
    }

    #[test]
    fn a_playlist_moves_among_its_own_kind() {
        let mut a = Arranged::default();
        for p in ["e", "c", "b"] {
            a.pin(p, true);
        }
        let all = lists("abcdefg");
        assert_eq!(shown(&a, "abcdefg", Some("c")), "cebadfg");
        a.place(&all, Some("c"), "b", 0);
        assert_eq!(shown(&a, "abcdefg", Some("c")), "cbeadfg");
        a.place(&all, Some("c"), "g", 1);
        assert_eq!(shown(&a, "abcdefg", Some("c")), "cbeagdf");
        a.place(&all, Some("c"), "a", 9);
        assert_eq!(shown(&a, "abcdefg", Some("c")), "cbegdfa");
        // Neither the default one moves, nor one that is not there.
        let before = a.clone();
        a.place(&all, Some("c"), "c", 2);
        a.place(&all, Some("c"), "x", 0);
        assert_eq!(a, before);
        // YouTube's order may change: ours stays.
        assert_eq!(shown(&a, "gfedcba", Some("c")), "cbegdfa");
    }

    #[test]
    fn new_playlists_come_where_youtube_puts_them() {
        let mut a = Arranged::default();
        a.place(&lists("abc"), None, "c", 0);
        assert_eq!(shown(&a, "abc", None), "cab");
        assert_eq!(shown(&a, "anmbc", None), "canmb");
        assert_eq!(shown(&a, "nabc", None), "ncab");
        assert_eq!(shown(&a, "ab", None), "ab");
        a.forget("c");
        assert_eq!(shown(&a, "abc", None), "abc");
    }

    #[test]
    fn a_place_is_counted_among_its_own_kind() {
        let add = crate::edits::AddList { id: "a".into(), title: String::new(), songs: Default::default() };
        let s = Snapshot { lists: lists("abcde").into(), pinned: vec!["b".into(), "c".into()].into(), add_list: Some(add), ..Default::default() };
        let place = |l| s.place(l);
        assert_eq!((place("a"), place("b"), place("c"), place("e"), place("x")), (None, Some((0, 2)), Some((1, 2)), Some((1, 2)), None));
    }
}
