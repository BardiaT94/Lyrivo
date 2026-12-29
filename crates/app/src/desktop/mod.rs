//! What the desktop has of Lyrivo beside the window: the icon in the tray with its menu, and
//! what the media keys, the lock screen and a watch talk to.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "macos", windows))]
mod native;
#[cfg(target_os = "macos")]
mod dock;
#[cfg(windows)]
mod single;

#[cfg(all(target_os = "linux", not(feature = "demo")))]
pub use linux::is_running;
#[cfg(target_os = "linux")]
pub use linux::run;
#[cfg(any(target_os = "macos", windows))]
pub use native::Desktop;
#[cfg(all(windows, not(feature = "demo")))]
pub use single::is_running;
#[cfg(windows)]
pub use single::listen;

use model::Track;

use crate::backend::{Command, Snapshot};
use crate::deck::{Going, Order};
use crate::edits::Edit;
#[cfg(test)]
use crate::edits::AddList;

/// macOS sees to it itself.
#[cfg(all(target_os = "macos", not(feature = "demo")))]
pub fn is_running() -> bool {
    false
}

/// The tray's menu, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Open,
    Play,
    Previous,
    Next,
    Add,
    Exit,
}

pub const ITEMS: [Item; 6] = [Item::Open, Item::Play, Item::Previous, Item::Next, Item::Add, Item::Exit];

/// What of the snapshot the desktop shows. It is told only when this changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub song: Option<Track>,
    pub playing: bool,
    pub length_ms: u64,
    /// The playlist for one click, by its id and name, and whether the song is in it.
    pub list: Option<(String, String)>,
    pub added: bool,
}

impl Shown {
    pub fn of(s: &Snapshot) -> Shown {
        let song = s.deck.song.as_deref().cloned();
        let list = s.add_list.as_ref();
        Shown {
            playing: s.deck.going != Going::Not,
            length_ms: s.deck.length_ms,
            added: list.zip(song.as_ref()).is_some_and(|(l, t)| l.songs.contains(&t.id)),
            list: list.map(|l| (l.id.clone(), l.title.clone())),
            song,
        }
    }

    pub fn label(&self, i: Item) -> String {
        match i {
            Item::Open => "Open Lyrivo".into(),
            Item::Play if self.playing => "Pause".into(),
            Item::Play => "Play".into(),
            Item::Previous => "Previous".into(),
            Item::Next => "Next".into(),
            Item::Add => match &self.list {
                Some((_, name)) if self.added => format!("Take out of {name}"),
                Some((_, name)) => format!("Add to {name}"),
                None => "Add to a playlist".into(),
            },
            Item::Exit => "Exit".into(),
        }
    }

    pub fn enabled(&self, i: Item) -> bool {
        match i {
            Item::Open | Item::Exit => true,
            Item::Play | Item::Previous | Item::Next => self.song.is_some(),
            Item::Add => self.song.is_some() && self.list.is_some(),
        }
    }

    /// What an item asks of the backend; Open and Exit are the window's.
    pub fn command(&self, i: Item) -> Option<Command> {
        Some(match i {
            Item::Play => Command::Play(Order::Toggle),
            Item::Previous => Command::Play(Order::Previous),
            Item::Next => Command::Play(Order::Next),
            Item::Add => {
                let (song, (list, _)) = (self.song.clone()?, self.list.clone()?);
                Command::Edit(if self.added { Edit::TakeOut { list, song: song.id } } else { Edit::Add { list, song } })
            }
            Item::Open | Item::Exit => return None,
        })
    }

    /// The song in one line, for the tooltip.
    pub fn line(&self) -> String {
        self.song.as_ref().map_or("Lyrivo".into(), |s| format!("{}, {}", s.title, s.artist_names()))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn the_menu_says_what_a_click_will_do() {
        let mut s = Snapshot::default();
        let shown = Shown::of(&s);
        assert_eq!((shown.enabled(Item::Play), shown.enabled(Item::Exit), shown.line().as_str()), (false, true, "Lyrivo"));
        assert_eq!(shown.command(Item::Add), None);

        s.deck.song = Some(Arc::new(Track { id: "a".into(), title: "Paper Boats".into(), ..Default::default() }));
        s.add_list = Some(AddList { id: "L".into(), title: "Ours".into(), songs: Arc::default() });
        let shown = Shown::of(&s);
        assert_eq!((shown.label(Item::Play).as_str(), shown.label(Item::Add).as_str()), ("Play", "Add to Ours"));
        assert!(matches!(shown.command(Item::Add), Some(Command::Edit(Edit::Add { .. }))));

        s.deck.going = Going::Yes;
        s.add_list = Some(AddList { id: "L".into(), title: "Ours".into(), songs: Arc::new(["a".to_owned()].into()) });
        let shown = Shown::of(&s);
        assert_eq!((shown.label(Item::Play).as_str(), shown.label(Item::Add).as_str()), ("Pause", "Take out of Ours"));
        assert!(matches!(shown.command(Item::Add), Some(Command::Edit(Edit::TakeOut { .. }))));
    }
}
