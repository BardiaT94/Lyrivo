//! Everything that waits: the network, the disk, the sessions. It runs on threads of its
//! own. The app sends it commands and draws from the last [`Snapshot`] it published.
//!
//! What is on disk is shown first; what YouTube says replaces it when it comes.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use model::{Account, Album, Artist, Card, Charts, Credit, Lyrics, MoodGroup, Playlist, Rating, Shelf, Track};
use store::sounds::Sounds;
use store::{Covers, Kept, Store};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use ytm::YouTube;

use crate::accounts::Accounts;
use crate::deck::{self, Deck, Event, Order};
use crate::edits::{AddList, Edit, Going, News};
use crate::keeping::{Keeping, Room};
use crate::pages::{Home, Look, More, Sheet};
use crate::pictures::{self, Line};
use crate::system::System;

/// A list is read whole again after this long, even when its start and length are the same.
const WHOLE_AGAIN: u64 = 24 * 3600;
/// Looking at a list again within this time asks YouTube nothing.
const FRESH: Duration = Duration::from_secs(60);
/// Stands for the library among the lists that were read; no list has this id.
const LIBRARY: &str = "";
const ACCOUNT: &str = "account";
/// Covers on disk, in bytes together.
const COVERS: u64 = 200 << 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Google's page, for the first account or for one more.
    SignIn,
    /// This account goes from the computer, by its id.
    SignOut(String),
    /// Another account that is signed in here.
    Switch(String),
    /// The library again, and what is open.
    Refresh,
    /// The app is seen again: the library may have changed somewhere else meanwhile.
    Seen,
    Open(String),
    Play(Order),
    Edit(Edit),
    /// Songs like this one, after it.
    Mix(Track),
    /// Songs like those of a playlist.
    MixList(String),
    /// What the pages show: read again only when it has grown old.
    Home,
    Charts(String),
    Artist(String),
    Album(String),
    /// Songs of the library with these words in them: asks nobody.
    Look(String),
    Search(String),
    /// More songs, or videos, for the words that were searched for.
    More(More),
    /// Plays a playlist, an album or a song from its card.
    PlayCard { card: Card, shuffled: bool },
    /// A mix of an artist: its id, and the name.
    MixNamed(String, String),
    /// Follows an artist by the id of their page, or stops it.
    Follow(String, bool),
    /// How many MB of songs that were heard may stay here.
    KeepSongs(u32),
    /// Those that are here now go.
    ForgetSongs,
    /// Fetches a whole playlist, to hear it without the internet; and takes it away again.
    Download(String),
    Undownload(String),
    /// No more songs of it: those that are here stay.
    StopDownload(String),
    /// All of a very large one; with `true`, nobody is asked again.
    DownloadLarge(String, bool),
    /// Whether to ask before downloads grow very large.
    WarnLarge(bool),
    /// Downloads go on with mobile internet too.
    DownloadAnyway,
    /// Less data for a little less to hear.
    SaveData(bool),
    /// What people wrote under a song.
    Comments(String),
    MoreComments,
    /// The answers to a comment, or more of them.
    Answers(String),
    /// The page with the concerts: what has grown old is asked for again.
    Concerts,
    /// What came out lately.
    Releases,
    /// The moods and kinds of music to choose from, and the playlists of one.
    Moods,
    Mood(String),
    /// Who made a song, by its id.
    Credits(String),
    /// Opens the music video of a song on YouTube.
    Video(Track),
    /// No more of the newer version that is told of.
    HideUpdate,
    /// Whether there is a newer version, now and not only once a day.
    CheckUpdate,
    /// Where somebody is, as they typed it: a city or a ZIP code. Empty: it is not said.
    Near(String),
    /// How many miles are near; `None` is any distance.
    Within(Option<u32>),
    /// The words of the song that is on in this language, or as they are sung.
    Translate(Option<String>),
    /// Which song is playing around here: the microphone listens.
    Hear,
    /// Somebody says what they look for.
    Speak,
    /// Ends either.
    HearNoMore,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Who {
    /// Not known yet: the session is still being read.
    #[default]
    Unknown,
    Nobody,
    /// Google's page is open.
    SigningIn,
    Someone(Account),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Reading {
    #[default]
    No,
    Yes,
    /// What went wrong, in words for the user.
    Failed(String),
}

#[derive(Clone, Default)]
pub struct Songs {
    pub title: String,
    /// For a list that is not in the library.
    pub cover: Option<String>,
    pub tracks: Arc<Vec<Track>>,
    /// How many there are, once YouTube has said so.
    pub total: Option<usize>,
    pub reading: Reading,
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub who: Who,
    /// Everybody who is signed in on this computer.
    pub accounts: Accounts,
    /// Google's page is open for one more account.
    pub adding: bool,
    /// The library, in the order it is shown in.
    pub lists: Arc<Vec<Playlist>>,
    /// The playlists that are kept at the top, by their ids.
    pub pinned: Arc<Vec<String>>,
    /// The names of those who share a playlist, by its id; only where there are several.
    pub people: Arc<HashMap<String, Vec<String>>>,
    pub reading: Reading,
    pub songs: HashMap<String, Songs>,
    pub deck: Deck,
    pub ratings: Arc<HashMap<String, Rating>>,
    pub add_list: Option<AddList>,
    /// There is none because somebody wants it so.
    pub no_default: bool,
    /// A song somebody asked about, and the playlists that have it.
    pub holding: Option<(String, Arc<HashSet<String>>)>,
    pub news: Option<News>,
    pub home: Arc<Home>,
    pub charts: Sheet<Charts>,
    pub artists: HashMap<String, Sheet<Artist>>,
    pub albums: HashMap<String, Sheet<Album>>,
    pub look: Look,
    pub comments: Arc<crate::talk::Comments>,
    pub concerts: Arc<crate::concerts::Concerts>,
    pub releases: Arc<crate::releases::Releases>,
    pub moods: Sheet<Vec<MoodGroup>>,
    /// The ones that were opened, by their ids.
    pub mood: HashMap<String, Sheet<Vec<Shelf>>>,
    /// By the songs they are of.
    pub credits: HashMap<String, Sheet<Vec<Credit>>>,
    /// The concerts of the artists whose pages were opened, by their ids.
    pub tours: HashMap<String, Arc<crate::concerts::Tour>>,
    pub near: Option<Arc<crate::concerts::Near>>,
    /// The songs that play without the internet, and how many there may be.
    pub room: Option<Room>,
    /// The playlists that are to be here whole.
    pub downloads: Arc<HashMap<String, crate::downloads::Download>>,
    /// A page of the internet that was asked for and is known now, for the app to open: a
    /// number, new each time, and the address.
    pub opens: Option<(u64, String)>,
    /// A Lyrivo that is newer than this one.
    pub update: Option<crate::updates::Update>,
    /// What the microphone listens for, or has found.
    pub hearing: crate::hearing::Hearing,
    /// The language somebody can say a song's name in; `None` where the system has no service for that.
    pub speaks: Option<String>,
    /// There is an icon in the tray, so the window can go without the music.
    pub tray: bool,
}

#[derive(Clone)]
pub struct Backend {
    to: UnboundedSender<Command>,
    deck: UnboundedSender<Event>,
    shown: Arc<Mutex<Arc<Snapshot>>>,
}

pub struct Folders {
    pub cache: PathBuf,
    pub data: PathBuf,
    pub config: PathBuf,
}

impl Folders {
    fn rules(&self) -> PathBuf {
        self.config.join("rules")
    }
}

impl Backend {
    /// `beside` is called on the backend's threads: with `tokio::spawn` the app can have
    /// something of its own live there.
    pub fn start(folders: Folders, system: Arc<dyn System>, line: Arc<Line>, beside: impl FnOnce(Backend) + Send + 'static) -> Backend {
        let (to, from) = unbounded_channel();
        let (deck, events) = deck::line();
        let deck_too = deck.clone();
        let shown = Arc::new(Mutex::new(Arc::default()));
        let show = shown.clone();
        let backend = Backend { to, deck, shown };
        let ours = backend.clone();
        let work = move || {
            let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("backend").enable_all().build();
            let ready = runtime.map_err(anyhow::Error::from).and_then(|r| Ok((r, Worker::new(&folders, show.clone(), deck_too.clone(), system)?)));
            match ready {
                Ok((r, w)) => {
                    let inside = r.enter();
                    beside(ours);
                    drop(inside);
                    r.block_on(Arc::new(w).run(from, line, (deck_too, events)))
                }
                Err(e) => {
                    log::error!("the backend did not start: {e:#}");
                    let reading = Reading::Failed(format!("Lyrivo could not start its engine: {e:#}"));
                    *lock(&show) = Arc::new(Snapshot { who: Who::Nobody, reading, ..Default::default() });
                }
            }
        };
        if let Err(e) = std::thread::Builder::new().name("backend".into()).spawn(work) {
            log::error!("the backend did not start: {e}");
        }
        backend
    }

    pub fn send(&self, c: Command) {
        // The deck listens by itself: a slow answer from the network does not hold up Pause.
        let _ = match c {
            Command::Play(o) => self.deck.send(Event::Order(o)).map_err(drop),
            c => self.to.send(c).map_err(drop),
        };
    }

    /// Before the program ends: the place in the song is kept.
    pub fn close(&self) {
        let (done, wait) = std::sync::mpsc::channel();
        if self.deck.send(Event::Close(done)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_secs(4));
        }
    }

    pub fn now(&self) -> Arc<Snapshot> {
        lock(&self.shown).clone()
    }

    /// The tray says whether it is there.
    pub fn set_tray(&self, there: bool) {
        Arc::make_mut(&mut lock(&self.shown)).tray = there;
    }
}

/// A thread that died while holding it left whole values behind.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) struct Worker {
    pub yt: Arc<YouTube>,
    pub store: Mutex<Store>,
    pub shown: Arc<Mutex<Arc<Snapshot>>>,
    pub deck: UnboundedSender<Event>,
    /// Songs taken out here and not yet at YouTube.
    pub going: Mutex<Vec<Going>>,
    numbers: AtomicU64,
    pub system: Arc<dyn System>,
    pub covers: Arc<Covers>,
    pub sounds: Arc<Sounds>,
    pub(crate) keeping: Mutex<Keeping>,
    pub(crate) chosen: Mutex<crate::downloads::Chosen>,
    pub(crate) doing: Mutex<crate::downloads::Doing>,
    /// The task that downloads: to look, to begin anew, and on mobile internet too.
    pub(crate) kick: tokio::sync::Notify,
    pub(crate) again: std::sync::atomic::AtomicBool,
    pub(crate) anyway: std::sync::atomic::AtomicBool,
    lrclib: lyrics::Lrclib,
    /// Knows songs by their sound.
    pub service: Arc<listen::Service>,
    /// Goes up with each time somebody lets it listen, or stops that.
    pub hears: AtomicU64,
    /// The song that was on stands still while it listens.
    pub hushed: std::sync::atomic::AtomicBool,
    pub google: lyrics::translate::Google,
    /// The session as the system keeps it.
    pub saved: Mutex<Option<ytm::Session>>,
    /// The lists being read now, and when each was read last.
    pub busy: Mutex<HashSet<String>>,
    pub read: Mutex<HashMap<String, std::time::Instant>>,
    /// The account is known, or that there is none: the pages can be asked for.
    pub ready: std::sync::atomic::AtomicBool,
    /// It is known who is signed in, if anybody: pages that need no more than that can be read.
    pub settled: std::sync::atomic::AtomicBool,
    /// The folder of the libraries.
    pub data: PathBuf,
    /// The folder of newer rules for YouTube.
    pub rules: PathBuf,
    /// Songs did not play: whoever saw that wants to hear when they do.
    pub broken: std::sync::atomic::AtomicBool,
    /// While one account takes another's place, no session is written down.
    pub moving: std::sync::atomic::AtomicBool,
    /// Goes up with every sign-in and sign-out: an answer for the account before is dropped.
    pub turn: AtomicU64,
}

impl Worker {
    pub fn new(folders: &Folders, shown: Arc<Mutex<Arc<Snapshot>>>, deck: UnboundedSender<Event>, system: Arc<dyn System>) -> anyhow::Result<Worker> {
        let accounts = Accounts::read(&folders.data);
        let store = open_store(&folders.data, &accounts.now)?;
        {
            let mut shown = lock(&shown);
            let s = Arc::make_mut(&mut shown);
            (s.accounts, s.near) = (accounts, Some(crate::concerts::Near::read(&folders.data).into()));
        }
        let mut yt = YouTube::new(&folders.cache, &folders.rules())?;
        let covers = Arc::new(Covers::new(&folders.cache.join("covers"), COVERS));
        let keeping = Keeping::read(&folders.data);
        // Not with what the system may clear away; that is where they were at first.
        let (songs, before) = (folders.data.join("songs"), folders.cache.join("songs"));
        if before.exists() && !songs.exists() && let Err(e) = std::fs::rename(&before, &songs) {
            log::warn!("the songs kept before stay where they are: {e}");
        }
        let sounds = Arc::new(Sounds::new(&songs, keeping.bytes()));
        let (rules, elsewhere) = (folders.rules(), system.clone());
        yt.prepare_with(Arc::new(move |base| elsewhere.prepare(&rules, base)));
        Ok(Worker { yt: yt.into(), store: store.into(), shown, deck, going: Default::default(), numbers: Default::default(), system, covers, sounds, keeping: keeping.into(), chosen: crate::downloads::Chosen::read(&folders.data).into(), doing: Default::default(), kick: Default::default(), again: Default::default(), anyway: Default::default(), lrclib: lyrics::Lrclib::new()?, service: listen::Service::new()?.into(), hears: Default::default(), hushed: Default::default(), google: lyrics::translate::Google::new()?, saved: Default::default(), busy: Default::default(), read: Default::default(), ready: Default::default(), settled: Default::default(), data: folders.data.clone(), rules: folders.rules(), broken: Default::default(), moving: Default::default(), turn: Default::default() })
    }

    async fn run(self: Arc<Self>, mut from: UnboundedReceiver<Command>, line: Arc<Line>, deck: (UnboundedSender<Event>, UnboundedReceiver<Event>)) {
        self.show_kept();
        tokio::spawn(pictures::serve(line, self.yt.clone(), self.covers.clone(), self.system.clone()));
        tokio::spawn(deck::run(self.clone(), deck.0, deck.1));
        let me = self.clone();
        tokio::spawn(async move { me.updates().await });
        let me = self.clone();
        tokio::spawn(async move { me.show_speaks().await });
        let me = self.clone();
        tokio::spawn(async move {
            me.show_room().await;
            me.show_downloads().await;
        });
        tokio::spawn(self.clone().downloads());
        let me = self.clone();
        tokio::spawn(async move { me.begin().await });
        while let Some(c) = from.recv().await {
            let me = self.clone();
            tokio::spawn(async move {
                match c {
                    Command::SignIn => me.sign_in().await,
                    Command::SignOut(id) => me.sign_out(&id).await,
                    Command::Switch(id) => me.switch(&id).await,
                    Command::Refresh => me.refresh().await,
                    Command::Seen => me.seen().await,
                    Command::Open(id) => me.open(&id).await,
                    Command::Play(_) => {}
                    Command::Edit(e) => me.edit(e).await,
                    Command::Mix(song) => me.mix(song).await,
                    Command::MixList(id) => me.mix_list(&id).await,
                    Command::KeepSongs(mb) => me.choose(|k| k.most_mb = mb).await,
                    Command::SaveData(on) => me.choose(|k| k.saver = on).await,
                    Command::ForgetSongs => me.forget_songs().await,
                    Command::Download(list) => me.download(&list).await,
                    Command::Undownload(list) => me.undownload(&list).await,
                    Command::StopDownload(list) => me.stop_download(&list).await,
                    Command::DownloadLarge(list, never_ask) => me.download_large(&list, never_ask).await,
                    Command::WarnLarge(on) => me.choose(|k| k.warn = on).await,
                    Command::DownloadAnyway => me.download_anyway().await,
                    Command::Translate(to) => me.translate(to).await,
                    Command::Hear => me.hear().await,
                    Command::Speak => me.speak().await,
                    Command::HearNoMore => me.hear_no_more(),
                    Command::HideUpdate => me.hide_update(),
                    Command::CheckUpdate => me.check_update().await,
                    Command::Comments(song) => me.comments(&song).await,
                    Command::MoreComments => me.more_comments().await,
                    Command::Concerts => me.concerts().await,
                    Command::Releases => me.releases().await,
                    Command::Near(typed) => me.be_near(typed).await,
                    Command::Within(miles) => me.within(miles),
                    Command::Answers(id) => me.answers(&id).await,
                    c => me.page(c).await,
                }
                me.keep_session().await;
            });
        }
    }

    pub fn change(&self, f: impl FnOnce(&mut Snapshot)) {
        {
            let mut shown = lock(&self.shown);
            let s = Arc::make_mut(&mut shown);
            let (tray, room, near, update) = (s.tray, s.room, s.near.clone(), s.update.clone());
            f(s);
            // An account that goes takes everything with it but these.
            s.tray = tray;
            s.room = s.room.or(room);
            s.near = s.near.take().or(near);
            s.update = update;
        }
        self.system.changed();
    }

    /// A number nobody had before.
    pub fn number(&self) -> u64 {
        self.numbers.fetch_add(1, Relaxed) + 1
    }

    pub fn turn(&self) -> u64 {
        self.turn.load(Relaxed)
    }

    // ---- the account

    /// What was there when Lyrivo was closed, before anything is asked.
    pub fn show_kept(&self) {
        let lists = self.theirs();
        let store = lock(&self.store);
        let who = store.note(ACCOUNT).ok().flatten().map_or(Who::Unknown, Who::Someone);
        let ratings = store.ratings().unwrap_or_default();
        drop(store);
        self.change(|s| (s.who, s.ratings) = (who, ratings.into()));
        self.show_lists(&lists);
        self.show_kept_pages();
    }

    async fn begin(&self) {
        let session = self.load_session(&self.account_id()).await;
        let trouble = session.as_ref().err().map(|e| format!("{e:#}"));
        let session = session.ok().flatten();
        if session.is_none() {
            self.change(|s| {
                s.who = Who::Nobody;
                s.reading = trouble.map_or(Reading::No, |t| Reading::Failed(format!("Your sign-in could not be read: {t}.")));
            });
            self.settled.store(true, Relaxed);
            self.pages_ready().await;
            return;
        }
        *lock(&self.saved) = session.clone();
        self.yt.set_session(session).await;
        self.settled.store(true, Relaxed);
        self.arrive().await;
        self.keep_session().await;
    }

    /// Signed in: the account, its library, and what the first song will need.
    pub async fn arrive(&self) {
        let turn = self.turn();
        let account = async {
            match self.yt.account().await {
                Ok(a) if turn == self.turn() => {
                    if let Err(e) = lock(&self.store).set_note(ACCOUNT, &a) {
                        log::warn!("the account is not kept: {e:#}");
                    }
                    self.known(&a);
                    self.change(|s| s.who = Who::Someone(a));
                    if let Err(e) = self.yt.warm().await {
                        log::warn!("the player script is not ready: {e:#}");
                    }
                }
                Ok(_) => {}
                Err(e) => log::warn!("the account was not read: {e:#}"),
            }
        };
        futures_util::future::join(account, self.library()).await;
        // What the Add button shows depends on this one.
        let add = lock(&self.shown).add_list.as_ref().map(|a| a.id.clone());
        if let Some(id) = add {
            self.open(&id).await;
        }
        self.show_downloads().await;
        self.look_at_downloads();
        self.pages_ready().await;
    }

    /// Google replaces cookies now and then, and wants the new ones next time.
    pub async fn keep_session(&self) {
        let id = self.account_id();
        let Some(now) = self.yt.session() else { return };
        // Between two accounts, it could be written down as the other one's.
        if self.moving.load(Relaxed) || id != self.account_id() {
            return;
        }
        {
            let mut saved = lock(&self.saved);
            if saved.as_ref() == Some(&now) {
                return;
            }
            *saved = Some(now.clone());
        }
        if let Err(e) = self.save_session(&id, now).await {
            log::warn!("the session is not kept: {e:#}");
        }
    }

    /// The words of a song: from disk, from YouTube Music, or from LRCLIB when it has no
    /// times for them.
    pub async fn lyrics(&self, song: &Track) -> Option<Lyrics> {
        const FOUND_S: u64 = 28 * 24 * 3600;
        const NOTHING_S: u64 = 3 * 24 * 3600;
        let kept = lock(&self.store).lyrics(&song.id).ok().flatten();
        if let Some((found, at)) = kept
            && now().saturating_sub(at) < if found.as_ref().is_some_and(|l| l.timed) { FOUND_S } else { NOTHING_S }
        {
            return found;
        }
        let theirs = self.yt.lyrics(&song.id).await;
        let mut answered = theirs.is_ok();
        let mut found = theirs.unwrap_or_else(|e| {
            log::warn!("no lyrics from YouTube: {e:#}");
            None
        });
        if !found.as_ref().is_some_and(|l| l.timed) {
            match self.lrclib.find(song).await {
                Ok(other) => found = other.filter(|l| l.timed || found.is_none()).or(found),
                Err(e) => {
                    log::warn!("no lyrics from LRCLIB: {e:#}");
                    answered = false;
                }
            }
        }
        log::info!("lyrics: {}", found.as_ref().map_or("none".into(), |l| format!("{} lines, timed: {}, {:?}", l.lines.len(), l.timed, l.from)));
        // What a failed request left out is looked for again next time.
        if answered && let Err(e) = lock(&self.store).set_lyrics(&song.id, found.as_ref(), now(), FOUND_S) {
            log::warn!("the lyrics are not kept: {e:#}");
        }
        found
    }

    // ---- mixes

    async fn mix(&self, song: Track) {
        // The song itself sounds while YouTube looks for the others.
        let _ = self.deck.send(Event::Order(Order::Alone(song.clone())));
        match self.yt.mix(&song.id).await {
            Ok(songs) => {
                let count = songs.len();
                let _ = self.deck.send(Event::Order(Order::Follow { song: song.id.clone(), songs }));
                self.say(format!("Mix from {}. {count} songs are waiting", song.title), None);
            }
            Err(e) => {
                log::warn!("no mix: {e:#}");
                self.say(format!("There is no mix from {}. {}", song.title, words(&e)), None);
            }
        }
    }

    async fn mix_list(&self, id: &str) {
        let title = self.title(id);
        match self.yt.mix_of_list(id).await {
            Ok(songs) => {
                self.say(format!("Mix from {title}. {} songs are waiting", songs.len()), None);
                let _ = self.deck.send(Event::Order(Order::Mix(songs)));
            }
            Err(e) => {
                log::warn!("no mix: {e:#}");
                self.say(format!("There is no mix from {title}. {}", words(&e)), None);
            }
        }
    }

    // ---- playlists

    async fn refresh(&self) {
        lock(&self.read).clear();
        let open: Vec<String> = lock(&self.shown).songs.keys().cloned().collect();
        self.library().await;
        for id in open {
            self.open(&id).await;
        }
        self.pages_ready().await;
    }

    /// Reads the library again without a word, where the last time is a while ago or did not work.
    async fn seen(&self) {
        let fresh = lock(&self.read).get(LIBRARY).is_some_and(|at| at.elapsed() < FRESH);
        if fresh || lock(&self.shown).reading == Reading::Yes || self.yt.session().is_none() || !lock(&self.busy).insert(LIBRARY.into()) {
            return;
        }
        let turn = self.turn();
        let answer = self.yt.library_playlists().await;
        lock(&self.busy).remove(LIBRARY);
        match answer {
            _ if turn != self.turn() => {}
            Ok(lists) => {
                lock(&self.read).insert(LIBRARY.into(), std::time::Instant::now());
                if lock(&self.shown).reading != Reading::No {
                    self.change(|s| s.reading = Reading::No);
                }
                if lists == self.theirs() {
                    return;
                }
                if let Err(e) = lock(&self.store).set_playlists(&lists) {
                    log::warn!("the playlists are not kept: {e:#}");
                }
                self.show_lists(&lists);
            }
            // What is shown stays; nobody asked for this.
            Err(e) => log::warn!("the playlists were not read again: {e:#}"),
        }
    }

    async fn library(&self) {
        let turn = self.turn();
        self.change(|s| s.reading = Reading::Yes);
        let asked = std::time::Instant::now();
        let answer = self.yt.library_playlists().await;
        log::info!("the library after {:?}", asked.elapsed());
        match answer {
            _ if turn != self.turn() => {}
            Ok(lists) => {
                if let Err(e) = lock(&self.store).set_playlists(&lists) {
                    log::warn!("the playlists are not kept: {e:#}");
                }
                self.show_lists(&lists);
                lock(&self.read).insert(LIBRARY.into(), std::time::Instant::now());
                self.change(|s| s.reading = Reading::No);
            }
            Err(e) => {
                log::warn!("the playlists were not read: {e:#}");
                self.change(|s| s.reading = Reading::Failed(words(&e)));
            }
        }
    }

    /// Forgets that a list was read a moment ago.
    pub fn read_again(&self, id: &str) {
        lock(&self.read).remove(id);
    }

    pub async fn open(&self, id: &str) {
        if !lock(&self.busy).insert(id.to_owned()) {
            return;
        }
        self.songs(id).await;
        lock(&self.busy).remove(id);
    }

    async fn songs(&self, id: &str) {
        let turn = self.turn();
        if lock(&self.read).get(id).is_some_and(|at| at.elapsed() < FRESH) {
            return;
        }
        // From disk first.
        let kept = lock(&self.store).playlist(id).unwrap_or_else(|e| {
            log::warn!("playlist not read from disk: {e:#}");
            None
        });
        let tracks = kept.as_ref().map(|k| Arc::new(k.tracks.clone()));
        let start = match (&kept, tracks) {
            (Some(k), Some(tracks)) => Songs { title: k.title.clone(), total: Some(tracks.len()), tracks, reading: Reading::Yes, cover: None },
            _ => Songs { title: self.title(id), reading: Reading::Yes, ..Default::default() },
        };
        self.change(|s| drop(s.songs.insert(id.to_owned(), start)));

        let result = self.read_songs(id, kept.as_ref(), turn).await;
        if turn != self.turn() {
            return;
        }
        match result {
            Ok(()) => {
                lock(&self.read).insert(id.to_owned(), std::time::Instant::now());
                self.change(|s| s.songs.entry(id.to_owned()).or_default().reading = Reading::No);
                self.songs_changed(id);
                self.show_people();
            }
            Err(e) => {
                log::warn!("a playlist was not read: {e:#}");
                self.change(|s| s.songs.entry(id.to_owned()).or_default().reading = Reading::Failed(words(&e)));
            }
        }
    }

    /// Who shares which playlist.
    pub fn show_people(&self) {
        let people = lock(&self.store).people().unwrap_or_else(|e| {
            log::warn!("who shares the playlists is not known: {e:#}");
            HashMap::new()
        });
        if *lock(&self.shown).people != people {
            self.change(|s| s.people = people.into());
        }
    }

    pub fn title(&self, id: &str) -> String {
        lock(&self.shown).lists.iter().find(|p| p.id == id).map(|p| p.title.clone()).unwrap_or_default()
    }

    /// Reads a list from YouTube, a hundred songs at a time. The first ones are shown at
    /// once. Where a kept list is on the screen already, it stays until the new one is whole.
    async fn read_songs(&self, id: &str, kept: Option<&Kept>, turn: u64) -> anyhow::Result<()> {
        let asked = std::time::Instant::now();
        let ytm::Start { title, cover, count: total, mut page } = self.yt.playlist_start(id).await?;
        log::info!("the first songs after {:?}", asked.elapsed());
        // Another account by now has another library to write to.
        anyhow::ensure!(turn == self.turn(), "somebody else signed in");
        let mut all = std::mem::take(&mut page.tracks);
        let known = |t: &[Track]| self.know(t.iter().filter_map(|t| Some((t.id.as_str(), t.rating?))));
        known(&all);
        self.without_going(id, &mut all);
        if let Some(kept) = kept
            && same_list(kept, &all, total, page.next.is_some())
            && now().saturating_sub(kept.read_at) < WHOLE_AGAIN
        {
            log::info!("the list on disk is still right");
            self.change(|s| {
                let songs = s.songs.entry(id.to_owned()).or_default();
                (songs.title, songs.cover) = (title, cover);
            });
            return Ok(());
        }
        let show = |all: &Vec<Track>, whole: bool| {
            if turn != self.turn() || kept.is_some() && !whole {
                return;
            }
            let songs = Songs {
                title: title.clone(),
                cover: cover.clone(),
                tracks: Arc::new(all.clone()),
                total: if whole { Some(all.len()) } else { total },
                reading: if whole { Reading::No } else { Reading::Yes },
            };
            self.change(|s| drop(s.songs.insert(id.to_owned(), songs)));
        };
        show(&all, false);
        while let Some(token) = page.next.take() {
            page = self.yt.playlist_next(&token).await?;
            anyhow::ensure!(turn == self.turn(), "somebody else signed in");
            known(&page.tracks);
            all.append(&mut page.tracks);
            self.without_going(id, &mut all);
            show(&all, false);
        }
        log::info!("all {} songs after {:?}", all.len(), asked.elapsed());
        show(&all, true);
        lock(&self.store).set_playlist(id, &Kept { title, tracks: all, read_at: now(), said: total })
    }
}

/// The library of one account: each has a file of its own.
pub fn open_store(data: &Path, account: &str) -> anyhow::Result<Store> {
    let name = if account.is_empty() { "library.db".into() } else { format!("library-{account}.db") };
    Store::open(&data.join(name)).or_else(|e| {
        log::warn!("nothing is kept this time: {e:#}");
        Store::in_memory()
    })
}

/// Whether a kept list is still what YouTube has, as far as its first page tells. A song
/// moved further down is only seen when the list is read whole.
fn same_list(kept: &Kept, first: &[Track], said: Option<usize>, more: bool) -> bool {
    let entry = |t: &Track| (t.id.clone(), t.set_id.clone());
    let length = if more { said.is_some() && said == kept.said } else { first.len() == kept.tracks.len() };
    length && kept.tracks.len() >= first.len() && kept.tracks.iter().zip(first).all(|(a, b)| entry(a) == entry(b))
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub const NO_CONNECTION: &str = "There is no connection to YouTube Music. Check the internet, then try again.";

/// An error in words that help.
pub fn words(e: &anyhow::Error) -> String {
    if ytm::offline(e) {
        return NO_CONNECTION.into();
    }
    let mut s = format!("{e:#}");
    if let Some(first) = s.get(..1) {
        s = first.to_uppercase() + &s[1..];
    }
    if !s.ends_with('.') {
        s.push('.');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn songs(ids: &[&str]) -> Vec<Track> {
        ids.iter().map(|id| Track { id: (*id).into(), set_id: Some(format!("s-{id}")), ..Default::default() }).collect()
    }

    #[test]
    fn a_list_is_read_again_only_when_it_changed() {
        // YouTube counts five, and lists four of them.
        let kept = |ids| Kept { title: String::new(), tracks: songs(ids), read_at: 0, said: Some(5) };
        let four = kept(&["a", "b", "c", "d"]);
        assert!(same_list(&four, &songs(&["a", "b"]), Some(5), true));
        assert!(!same_list(&four, &songs(&["a", "b"]), Some(6), true), "one came at the end");
        assert!(!same_list(&four, &songs(&["x", "a"]), Some(5), true), "one came at the start");
        assert!(!same_list(&four, &songs(&["a", "b"]), None, true), "YouTube does not say how many");
        assert!(same_list(&four, &four.tracks, None, false));
        assert!(!same_list(&four, &songs(&["a", "b", "c"]), Some(5), false));
        assert!(same_list(&kept(&[]), &[], Some(0), false));
    }

    #[test]
    fn errors_are_sentences() {
        assert_eq!(words(&anyhow::anyhow!("no such playlist")), "No such playlist.");
        assert_eq!(words(&anyhow::anyhow!("نشد")), "نشد.");
    }
}
