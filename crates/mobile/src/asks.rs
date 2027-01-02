//! What the app asks of the backend, as Kotlin writes it down.

use std::sync::Arc;
use std::time::Duration;

use lyrivo_core::backend::{Command, Snapshot};
use lyrivo_core::deck::{Order, Sleep};
use lyrivo_core::edits::Edit;
use lyrivo_core::hearing::Hearing;
use lyrivo_core::pages::More;
use model::{Card, Rating, Track};
use player::queue::Repeat;
use serde::Deserialize;

/// Songs that are on the screen. They are named by where they stand, not sent back: a
/// playlist can have thousands.
#[derive(Debug, Deserialize)]
#[serde(tag = "in", content = "id", rename_all = "snake_case")]
pub enum From {
    List(String),
    Artist(String),
    Album(String),
    /// Played recently.
    Recent,
    /// The library's own songs, for the words of the search.
    Own,
    Found,
    Videos,
    /// The new songs YouTube put together.
    Releases,
    /// The one that was recognized by its sound.
    Heard,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Ask {
    SignIn,
    SignOut { id: String },
    Switch { id: String },
    Refresh,
    Seen,
    Open { id: String },
    Home,
    Charts { code: String },
    Artist { id: String },
    Album { id: String },
    Look { words: String },
    Search { words: String },
    MoreSongs,
    MoreVideos,
    Follow { id: String, on: bool },
    /// Without `at` they are shuffled.
    Play { from: From, at: Option<usize> },
    PlayCard { card: Card, shuffled: bool },
    Mix { song: Track },
    MixList { id: String },
    MixNamed { id: String, name: String },
    /// The mix from a loved song at this place on Home.
    MixLoved { at: usize },
    After { song: Track },
    Jump { at: usize },
    Toggle,
    Next,
    Previous,
    Seek { ms: u64 },
    Shuffle { on: bool },
    Repeat { how: Repeat },
    Volume { to: f32 },
    SleepIn { minutes: u64 },
    SleepAfterSong,
    SleepNever,
    KeepSongs { mb: u32 },
    ForgetSongs,
    SaveData { on: bool },
    /// A whole playlist, to hear it without the internet; and away with it.
    Download { list: String },
    Undownload { list: String },
    /// No more songs of it: those that are here stay.
    StopDownload { list: String },
    DownloadAnyway,
    /// All of a very large one; `never_ask`: from now on without a question.
    DownloadLarge { list: String, never_ask: bool },
    WarnLarge { on: bool },
    /// What people wrote under a song, more of it, and the answers to one.
    Comments { song: String },
    MoreComments,
    Answers { id: String },
    /// The page with the concerts, the city or ZIP code they are near to, and how many miles
    /// are near; without `miles`, any distance.
    Concerts,
    Releases,
    Moods,
    Mood { id: String },
    Credits { song: String },
    /// No more of the newer version that is told of.
    HideUpdate,
    CheckUpdate,
    /// Opens the music video of a song on YouTube.
    Video { song: Track },
    Near { words: String },
    Within { miles: Option<u32> },
    /// The lyrics of the song that is on: without `to`, as they are sung.
    Translate { to: Option<String> },
    /// Which song is playing around here; and no more of it.
    Hear,
    /// Somebody says what they look for.
    Speak,
    HearNoMore,
    /// To the playlist for one tap, or to `list`.
    Add { song: Track, list: Option<String> },
    TakeOut { song: String, list: Option<String> },
    NewList { title: String, song: Option<Track> },
    AddHere { list: String },
    AddNowhere,
    Pin { list: String, on: bool },
    Place { list: String, to: usize },
    DeleteList { list: String },
    Rate { song: Track, how: Rating },
    /// What the last news offers to undo.
    Undo,
    Where { song: String },
}

impl Ask {
    /// The command for it; `None` when what it is about is gone.
    pub fn command(self, now: &Snapshot) -> Option<Command> {
        let play = |o| Some(Command::Play(o));
        let edit = |e| Some(Command::Edit(e));
        let add_list = |list: Option<String>| list.or_else(|| now.add_list.as_ref().map(|a| a.id.clone()));
        match self {
            Ask::SignIn => Some(Command::SignIn),
            Ask::SignOut { id } => Some(Command::SignOut(id)),
            Ask::Switch { id } => Some(Command::Switch(id)),
            Ask::Refresh => Some(Command::Refresh),
            Ask::Seen => Some(Command::Seen),
            Ask::Open { id } => Some(Command::Open(id)),
            Ask::Home => Some(Command::Home),
            Ask::Charts { code } => Some(Command::Charts(code)),
            Ask::Artist { id } => Some(Command::Artist(id)),
            Ask::Album { id } => Some(Command::Album(id)),
            Ask::Look { words } => Some(Command::Look(words)),
            Ask::Search { words } => Some(Command::Search(words)),
            Ask::MoreSongs => Some(Command::More(More::Songs)),
            Ask::MoreVideos => Some(Command::More(More::Videos)),
            Ask::Follow { id, on } => Some(Command::Follow(id, on)),
            Ask::Play { from, at } => {
                let songs = from.songs(now)?;
                let list = if let From::List(id) = from { Some(id) } else { None };
                if at.is_some_and(|k| k >= songs.len()) { None } else { play(Order::Play { songs, at, list }) }
            }
            Ask::PlayCard { card, shuffled } => Some(Command::PlayCard { card, shuffled }),
            Ask::Mix { song } => Some(Command::Mix(song)),
            Ask::MixList { id } => Some(Command::MixList(id)),
            Ask::MixNamed { id, name } => Some(Command::MixNamed(id, name)),
            Ask::MixLoved { at } => play(Order::Mix(now.home.loved.get(at)?.songs.clone())),
            Ask::After { song } => play(Order::After(song)),
            Ask::Jump { at } => play(Order::Jump(at)),
            Ask::Toggle => play(Order::Toggle),
            Ask::Next => play(Order::Next),
            Ask::Previous => play(Order::Previous),
            Ask::Seek { ms } => play(Order::Seek(ms)),
            Ask::Shuffle { on } => play(Order::Shuffle(on)),
            Ask::Repeat { how } => play(Order::Repeat(how)),
            Ask::Volume { to } => play(Order::Volume(to)),
            Ask::SleepIn { minutes } => play(Order::Sleep(Some(Sleep::In(Duration::from_secs(minutes * 60))))),
            Ask::SleepAfterSong => play(Order::Sleep(Some(Sleep::AfterSong))),
            Ask::SleepNever => play(Order::Sleep(None)),
            Ask::KeepSongs { mb } => Some(Command::KeepSongs(mb)),
            Ask::ForgetSongs => Some(Command::ForgetSongs),
            Ask::Download { list } => Some(Command::Download(list)),
            Ask::Undownload { list } => Some(Command::Undownload(list)),
            Ask::StopDownload { list } => Some(Command::StopDownload(list)),
            Ask::DownloadLarge { list, never_ask } => Some(Command::DownloadLarge(list, never_ask)),
            Ask::WarnLarge { on } => Some(Command::WarnLarge(on)),
            Ask::DownloadAnyway => Some(Command::DownloadAnyway),
            Ask::SaveData { on } => Some(Command::SaveData(on)),
            Ask::Comments { song } => Some(Command::Comments(song)),
            Ask::MoreComments => Some(Command::MoreComments),
            Ask::Answers { id } => Some(Command::Answers(id)),
            Ask::Concerts => Some(Command::Concerts),
            Ask::Releases => Some(Command::Releases),
            Ask::Moods => Some(Command::Moods),
            Ask::Mood { id } => Some(Command::Mood(id)),
            Ask::HideUpdate => Some(Command::HideUpdate),
            Ask::CheckUpdate => Some(Command::CheckUpdate),
            Ask::Video { song } => Some(Command::Video(song)),
            Ask::Credits { song } => Some(Command::Credits(song)),
            Ask::Near { words } => Some(Command::Near(words)),
            Ask::Within { miles } => Some(Command::Within(miles)),
            Ask::Hear => Some(Command::Hear),
            Ask::Speak => Some(Command::Speak),
            Ask::HearNoMore => Some(Command::HearNoMore),
            Ask::Translate { to } => Some(Command::Translate(to)),
            Ask::Add { song, list } => edit(Edit::Add { list: add_list(list)?, song }),
            Ask::TakeOut { song, list } => edit(Edit::TakeOut { list: add_list(list)?, song }),
            Ask::NewList { title, song } => edit(Edit::NewList { title, song }),
            Ask::AddHere { list } => edit(Edit::AddHere(list)),
            Ask::AddNowhere => edit(Edit::AddNowhere),
            Ask::Pin { list, on } => edit(Edit::Pin { list, on }),
            Ask::Place { list, to } => edit(Edit::Place { list, to }),
            Ask::DeleteList { list } => edit(Edit::DeleteList(list)),
            Ask::Rate { song, how } => edit(Edit::Rate(song, how)),
            Ask::Undo => edit(Edit::Undo(now.news.as_ref()?.undo.clone()?)),
            Ask::Where { song } => edit(Edit::Where(song)),
        }
    }
}

impl From {
    fn songs(&self, now: &Snapshot) -> Option<Arc<Vec<Track>>> {
        let found = || now.look.found.it.as_ref();
        let songs = match self {
            From::List(id) => now.songs.get(id)?.tracks.clone(),
            From::Artist(id) => now.artists.get(id)?.it.as_ref()?.songs.clone().into(),
            From::Album(id) => now.albums.get(id)?.it.as_ref()?.songs.clone().into(),
            From::Recent => now.home.recent.clone(),
            From::Own => now.look.own.clone(),
            From::Found => found()?.songs.clone().into(),
            From::Videos => found()?.videos.clone().into(),
            From::Releases => now.releases.songs.clone(),
            From::Heard => if let Hearing::Found(h) = &now.hearing { h.songs.clone() } else { return None },
        };
        (!songs.is_empty()).then_some(songs)
    }
}

#[cfg(test)]
mod tests {
    use lyrivo_core::backend::Songs;
    use lyrivo_core::edits::{AddList, News, Undo};

    use super::*;

    fn ask(json: &str, now: &Snapshot) -> Option<Command> {
        serde_json::from_str::<Ask>(json).unwrap().command(now)
    }

    #[test]
    fn songs_are_named_by_their_place() {
        let mut now = Snapshot::default();
        let tracks = Arc::new(vec![Track { id: "a".into(), ..Default::default() }, Track { id: "b".into(), ..Default::default() }]);
        now.songs.insert("L".into(), Songs { tracks: tracks.clone(), ..Default::default() });
        let play = |at| Some(Command::Play(Order::Play { songs: tracks.clone(), at, list: Some("L".into()) }));
        assert_eq!(ask(r#"{"do":"play","from":{"in":"list","id":"L"},"at":1}"#, &now), play(Some(1)));
        assert_eq!(ask(r#"{"do":"play","from":{"in":"list","id":"L"}}"#, &now), play(None));
        assert_eq!(ask(r#"{"do":"play","from":{"in":"list","id":"L"},"at":2}"#, &now), None, "the list got shorter meanwhile");
        assert_eq!(ask(r#"{"do":"play","from":{"in":"recent"},"at":0}"#, &now), None);
    }

    #[test]
    fn adding_goes_to_the_list_for_one_tap() {
        let mut now = Snapshot::default();
        let json = r#"{"do":"take_out","song":"a"}"#;
        assert_eq!(ask(json, &now), None, "there is no such list yet");
        now.add_list = Some(AddList { id: "L".into(), title: "Ours".into(), songs: Arc::default() });
        assert_eq!(ask(json, &now), Some(Command::Edit(Edit::TakeOut { list: "L".into(), song: "a".into() })));
        assert_eq!(ask(r#"{"do":"take_out","song":"a","list":"M"}"#, &now), Some(Command::Edit(Edit::TakeOut { list: "M".into(), song: "a".into() })));
        assert_eq!(ask(r#"{"do":"undo"}"#, &now), None);
        now.news = Some(News { number: 1, text: String::new(), undo: Some(Undo::Keep(4)) });
        assert_eq!(ask(r#"{"do":"undo"}"#, &now), Some(Command::Edit(Edit::Undo(Undo::Keep(4)))));
    }
}
