//! What plays: the queue, the song that is on, and the next one, fetched ahead. It runs
//! beside the backend and needs no window: the window only shows it.

use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use model::{Address, Lyrics, Stream, Track};
use player::queue::{Queue, Repeat};
use player::{Media, OnChange, Player, Source, State};
use serde::{Deserialize, Serialize};
use tokio::runtime::Handle;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::backend::{Worker, lock, now, words};
use crate::light::Light;

/// Previous goes to the start of a song that has played for longer than this.
const START_OVER_MS: u64 = 3000;
/// The next song is fetched once nobody has changed anything for this long.
const SETTLED: Duration = Duration::from_secs(3);
/// An address lasts about six hours; one fetched ahead is not used after this.
const ADDRESS_FOR: Duration = Duration::from_secs(3 * 3600);
/// A song heard for this long, or half of it, counts as played.
const PLAYED_MS: u64 = 30_000;
/// How often the place in the song is kept, in case the computer stops.
const KEEP_EVERY: Duration = Duration::from_secs(20);
/// Songs that fail one after another before it gives up.
const FAILS: u32 = 3;
/// Times one song is begun again where it stopped.
const AGAIN: u32 = 2;

/// The sleep timer lets the music fade for this long, rather than cutting it off.
const FADE: Duration = Duration::from_secs(12);

const QUEUE: &str = "queue";
const PLACE: &str = "place";
const VOLUME: &str = "volume";

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// These songs, from the one at `at`, or shuffled from any. `list`: where they are from.
    Play { songs: Arc<Vec<Track>>, at: Option<usize>, list: Option<String> },
    /// This song and nothing after it yet, for a mix. If it is on, it goes on.
    Alone(Track),
    /// The songs of a mix, once they are here; `song` is the one they were asked for with.
    Follow { song: String, songs: Vec<Track> },
    /// A mix from its first song.
    Mix(Vec<Track>),
    /// The songs of a playlist that came after it began to play.
    Rest { list: String, songs: Vec<Track> },
    /// This one next.
    After(Track),
    /// The song at this place of what comes next.
    Jump(usize),
    /// Play if it stands, stand if it plays.
    Toggle,
    Next,
    Previous,
    Seek(u64),
    Shuffle(bool),
    Repeat(Repeat),
    /// 0 to 1, as the slider shows it.
    Volume(f32),
    /// Silence after a while, or never.
    Sleep(Option<Sleep>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sleep {
    In(Duration),
    AfterSong,
}

/// When the music stops by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stops {
    At(Instant),
    AfterSong,
}

/// Where a song is, now and until somebody touches it.
#[derive(Clone)]
pub enum Clock {
    Player(Arc<Player>),
    Still(u64),
    /// The demo's: it was at so many ms at that moment, and runs.
    #[cfg(feature = "demo")]
    Runs(u64, Instant),
}

impl Default for Clock {
    fn default() -> Self {
        Clock::Still(0)
    }
}

impl Clock {
    pub fn ms(&self) -> u64 {
        match self {
            Clock::Player(p) => p.position_ms(),
            Clock::Still(ms) => *ms,
            #[cfg(feature = "demo")]
            Clock::Runs(ms, since) => ms + since.elapsed().as_millis() as u64,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Going {
    /// Paused, or not begun.
    #[default]
    Not,
    /// It will sound as soon as it is here.
    Soon,
    Yes,
}

/// The part of the snapshot that is about playing.
#[derive(Clone, Default)]
pub struct Deck {
    pub song: Option<Arc<Track>>,
    /// The playlist it plays from.
    pub list: Option<String>,
    pub going: Going,
    pub clock: Clock,
    /// The song's length, once it is known for sure.
    pub length_ms: u64,
    pub shuffled: bool,
    pub repeat: Repeat,
    pub volume: f32,
    pub lyrics: Option<Arc<Lyrics>>,
    /// They were looked for: without any, there are none.
    pub lyrics_read: bool,
    /// The songs after this one, the first of them.
    pub next: Arc<Vec<Track>>,
    pub light: Option<Arc<Light>>,
    pub stops: Option<Stops>,
}

/// What reaches the deck: from the window, and from its own songs.
pub(crate) enum Event {
    Order(Order),
    Player(u64, State),
    /// A song asked for is here, or will not come.
    Loaded(u64, anyhow::Result<Loaded>),
    /// More of a mix, from its last song.
    More(String, Vec<Track>),
    Close(std::sync::mpsc::Sender<()>),
    /// The account goes, and its queue with it: written down, then silence.
    Leave(tokio::sync::oneshot::Sender<()>),
    /// Another account is here, with a queue of its own.
    Arrive,
}

/// A song that is here, playing or ready to.
pub(crate) struct Loaded {
    song: Track,
    /// Tells its events from those of songs before it.
    turn: u64,
    player: Arc<Player>,
    length_ms: u64,
    since: Instant,
}

/// What is kept between runs, beside the queue.
#[derive(Serialize, Deserialize)]
struct Place {
    song: String,
    ms: u64,
    list: Option<String>,
    #[serde(default)]
    mix: bool,
}

struct Desk {
    me: UnboundedSender<Event>,
    worker: Arc<Worker>,
    queue: Queue<Track>,
    list: Option<String>,
    /// The queue is a mix, which never ends: more of it comes.
    mix: bool,
    more_coming: bool,
    on: Option<Loaded>,
    next: Option<Loaded>,
    /// The numbers of the songs asked for and not here yet.
    coming: Option<u64>,
    next_coming: Option<u64>,
    /// Goes up with every song asked for.
    turn: u64,
    going: Going,
    /// Where to begin when there is no player yet: after a start of Lyrivo.
    from_ms: u64,
    volume: f32,
    /// Songs that failed one after another.
    fails: u32,
    /// Times this song was begun again after it stopped by itself.
    again: u32,
    counted: bool,
    changed: Instant,
    /// When the song was asked for, until it sounds.
    asked: Option<Instant>,
    stops: Option<Stops>,
}

/// How loud the slider's place is. Loudness is felt in steps, not in sums.
fn gain(volume: f32) -> f32 {
    volume.clamp(0.0, 1.0).powi(3)
}

pub(crate) fn line() -> (UnboundedSender<Event>, UnboundedReceiver<Event>) {
    unbounded_channel()
}

/// Runs the deck until the program closes.
pub(crate) async fn run(worker: Arc<Worker>, me: UnboundedSender<Event>, mut events: UnboundedReceiver<Event>) {
    let mut d = Desk {
        me,
        worker,
        queue: Queue::default(),
        list: None,
        mix: false,
        more_coming: false,
        on: None,
        next: None,
        coming: None,
        next_coming: None,
        turn: 0,
        going: Going::Not,
        from_ms: 0,
        volume: 0.7,
        fails: 0,
        again: 0,
        counted: false,
        changed: Instant::now(),
        asked: None,
        stops: None,
    };
    d.remember();
    let mut kept = Instant::now();
    loop {
        // It sleeps for as long as nothing plays and nothing is to be fetched.
        let wait = if d.next_is_missing() {
            Some(SETTLED.saturating_sub(d.changed.elapsed()).max(Duration::from_millis(50)))
        } else {
            (d.going == Going::Yes).then_some(KEEP_EVERY)
        };
        let wait = match d.until_sleep() {
            Some(s) => Some(wait.map_or(s, |w| w.min(s))),
            None => wait,
        };
        let event = match wait {
            Some(t) => tokio::time::timeout(t, events.recv()).await,
            None => Ok(events.recv().await),
        };
        match event {
            Ok(Some(Event::Order(o))) => d.order(o),
            Ok(Some(Event::Player(turn, state))) => d.heard(turn, state),
            Ok(Some(Event::Loaded(turn, result))) => d.arrived(turn, result),
            Ok(Some(Event::More(last, songs))) => d.more(&last, songs),
            Ok(Some(Event::Close(done))) => {
                d.keep_place();
                d.on = None;
                d.next = None;
                d.worker.finish().await;
                let _ = done.send(());
                return;
            }
            Ok(Some(Event::Leave(done))) => {
                d.keep_place();
                d.leave();
                let _ = done.send(());
            }
            Ok(Some(Event::Arrive)) => d.remember(),
            Ok(None) => return,
            Err(_) => {}
        }
        if d.next_is_missing() && d.changed.elapsed() >= SETTLED {
            d.fetch_next();
        }
        d.count();
        d.doze();
        d.ask_for_more();
        if kept.elapsed() >= KEEP_EVERY && d.going == Going::Yes {
            kept = Instant::now();
            d.keep_place();
        }
    }
}

impl Desk {
    // ---- what the window sees

    fn show(&self) {
        let song = self.queue.now().cloned().map(Arc::new);
        let on = self.on.as_ref();
        let clock = on.map_or(Clock::Still(self.from_ms), |l| Clock::Player(l.player.clone()));
        let length = on.map(|l| l.length_ms).or(song.as_ref().and_then(|s| Some(s.duration_s? as u64 * 1000))).unwrap_or(0);
        self.worker.change(|s| {
            let d = &mut s.deck;
            if d.song.as_ref().map(|s| &s.id) != song.as_ref().map(|s| &s.id) {
                // The light stays until the next song's is there.
                (d.lyrics, d.lyrics_read) = (None, false);
            }
            (d.song, d.clock, d.length_ms, d.going) = (song, clock, length, self.going);
            d.stops = self.stops;
            (d.shuffled, d.repeat, d.volume, d.list) = (self.queue.shuffled(), self.queue.repeat, self.volume, self.list.clone());
        });
    }

    /// What comes after this song, for the window: only when it changed, as it is long.
    fn show_next(&self) {
        const MOST: usize = 100;
        let next: Vec<Track> = self.queue.after().take(MOST).cloned().collect();
        self.worker.change(|s| s.deck.next = Arc::new(next));
    }

    fn trouble(&self, what: String) {
        self.worker.say(what, None);
    }

    // ---- kept between runs

    fn remember(&mut self) {
        let store = lock(&self.worker.store);
        self.volume = store.note(VOLUME).ok().flatten().filter(|v| (0.0..=1.0).contains(v)).unwrap_or(self.volume);
        let queue = store.note::<Queue<Track>>(QUEUE).ok().flatten().filter(Queue::whole);
        let place = store.note::<Place>(PLACE).ok().flatten();
        drop(store);
        if let Some(q) = queue {
            self.queue = q;
        }
        if let Some(p) = place {
            // The queue is kept when it changes, the place more often.
            if self.queue.go_to(|s| s.id == p.song) {
                (self.from_ms, self.list, self.mix) = (p.ms, p.list, p.mix);
            }
        }
        self.show();
        self.show_next();
        self.dress();
    }

    /// Nothing plays and nothing waits, as at a first start.
    fn leave(&mut self) {
        (self.on, self.next, self.coming, self.next_coming) = (None, None, None, None);
        (self.queue, self.list, self.mix, self.from_ms) = (Queue::default(), None, false, 0);
        (self.going, self.more_coming) = (Going::Not, false);
        self.worker.change(|s| s.deck = Deck { volume: self.volume, ..Default::default() });
    }

    fn keep_queue(&self) {
        if let Err(e) = lock(&self.worker.store).set_note(QUEUE, &self.queue) {
            log::warn!("the queue is not kept: {e:#}");
        }
        self.keep_place();
    }

    fn keep_place(&self) {
        let Some(song) = self.queue.now() else { return };
        let place = Place { song: song.id.clone(), ms: self.ms(), list: self.list.clone(), mix: self.mix };
        if let Err(e) = lock(&self.worker.store).set_note(PLACE, &place) {
            log::warn!("the place is not kept: {e:#}");
        }
    }

    fn ms(&self) -> u64 {
        self.on.as_ref().map_or(self.from_ms, |l| l.player.position_ms())
    }

    /// Notes the song as played, once, when enough of it was heard.
    fn count(&mut self) {
        let Some(l) = self.on.as_ref().filter(|_| !self.counted) else { return };
        if l.player.position_ms() >= PLAYED_MS.min(l.length_ms / 2) && self.going == Going::Yes {
            self.counted = true;
            if let Err(e) = lock(&self.worker.store).played(&l.song, now()) {
                log::warn!("the play is not kept: {e:#}");
            }
            self.worker.show_recent();
        }
    }

    // ---- orders

    fn order(&mut self, o: Order) {
        match o {
            Order::Play { songs, at, list } => {
                if songs.is_empty() {
                    return;
                }
                if at.is_none() {
                    self.queue.shuffle(true, seed());
                }
                self.queue.set(songs, at, seed());
                (self.list, self.mix) = (list, false);
                self.fails = 0;
                self.begin(true);
                self.keep_queue();
            }
            Order::Alone(song) => {
                let on = self.queue.now().is_some_and(|s| s.id == song.id);
                self.queue.shuffle(false, 0);
                self.queue.set(Arc::new(vec![song]), Some(0), 0);
                (self.list, self.mix) = (None, true);
                self.fails = 0;
                if !on {
                    self.begin(true);
                } else {
                    self.touched();
                    if self.going == Going::Not {
                        self.order(Order::Toggle);
                    }
                }
                self.keep_queue();
            }
            Order::Follow { song, mut songs } => {
                // Somebody may have picked something else meanwhile.
                if self.queue.len() == 1 && self.queue.now().is_some_and(|s| s.id == song) {
                    songs.retain(|s| s.id != song);
                    self.queue.append(songs);
                    self.touched();
                    self.keep_queue();
                }
            }
            Order::Mix(songs) => {
                self.queue.shuffle(false, 0);
                self.queue.set(Arc::new(songs), Some(0), 0);
                (self.list, self.mix) = (None, true);
                self.fails = 0;
                self.begin(true);
                self.keep_queue();
            }
            Order::Rest { list, songs } => {
                if self.list.as_ref() == Some(&list) {
                    self.queue.append(songs);
                    self.touched();
                    self.keep_queue();
                }
            }
            Order::After(song) => {
                let first = self.queue.is_empty();
                self.worker.say(format!("{} is next", song.title), None);
                self.queue.insert(song);
                if first {
                    self.begin(true);
                }
                self.touched();
                self.keep_queue();
            }
            Order::Toggle => match (self.going, &self.on) {
                (Going::Not, Some(l)) => {
                    l.player.resume();
                    self.going = Going::Soon;
                    self.show();
                }
                // It is on its way already.
                (Going::Not, None) if self.coming.is_some() => {
                    self.going = Going::Soon;
                    self.show();
                }
                (Going::Not, None) => {
                    if self.queue.now().is_some() {
                        (self.fails, self.again) = (0, 0);
                        self.load(self.from_ms);
                    }
                }
                (_, on) => {
                    if let Some(l) = on {
                        l.player.pause();
                    }
                    self.going = Going::Not;
                    self.show();
                    self.keep_place();
                }
            },
            Order::Next => {
                self.fails = 0;
                if self.queue.go_on(true) {
                    self.begin(self.going != Going::Not);
                }
            }
            Order::Jump(k) => {
                self.fails = 0;
                if self.queue.jump(k) {
                    self.begin(true);
                }
            }
            Order::Previous => {
                self.fails = 0;
                if self.ms() > START_OVER_MS || !self.queue.go_back() {
                    self.seek(0);
                } else {
                    self.begin(self.going != Going::Not);
                }
            }
            Order::Seek(ms) => self.seek(ms),
            Order::Shuffle(on) => {
                self.queue.shuffle(on, seed());
                self.touched();
                self.keep_queue();
            }
            Order::Repeat(r) => {
                self.queue.repeat = r;
                self.touched();
                self.keep_queue();
            }
            Order::Sleep(s) => {
                self.stops = s.map(|s| match s {
                    Sleep::In(d) => Stops::At(Instant::now() + d),
                    Sleep::AfterSong => Stops::AfterSong,
                });
                // It may have been fading already.
                if let Some(l) = &self.on {
                    l.player.set_volume(gain(self.volume));
                }
                self.show();
            }
            Order::Volume(v) => {
                self.volume = v.clamp(0.0, 1.0);
                for l in self.on.iter().chain(&self.next) {
                    l.player.set_volume(gain(self.volume));
                }
                self.show();
                if let Err(e) = lock(&self.worker.store).set_note(VOLUME, &self.volume) {
                    log::warn!("the volume is not kept: {e:#}");
                }
            }
        }
    }

    /// How long until the sleep timer has something to do.
    fn until_sleep(&self) -> Option<Duration> {
        let Some(Stops::At(t)) = self.stops else { return None };
        let left = t.saturating_duration_since(Instant::now());
        Some(if left > FADE { left - FADE } else { left.min(Duration::from_millis(200)) })
    }

    /// The sleep timer: softer and softer, then silence. The volume is as before then.
    fn doze(&mut self) {
        let Some(Stops::At(t)) = self.stops else { return };
        let left = t.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.stops = None;
            if self.going != Going::Not {
                self.order(Order::Toggle);
            }
            for l in self.on.iter().chain(&self.next) {
                l.player.set_volume(gain(self.volume));
            }
            self.show();
        } else if left < FADE
            && let Some(l) = &self.on
        {
            l.player.set_volume(gain(self.volume) * left.as_secs_f32() / FADE.as_secs_f32());
        }
    }

    fn seek(&mut self, ms: u64) {
        match &self.on {
            Some(l) => l.player.seek(ms.min(l.length_ms.saturating_sub(500))),
            None => {
                self.from_ms = ms;
                // One on its way would begin at the old place.
                if self.coming.is_some() && self.going != Going::Not {
                    self.load(ms);
                }
                self.coming = self.coming.filter(|_| self.going != Going::Not);
            }
        }
        self.show();
        if self.going == Going::Not {
            self.keep_place();
        }
    }

    /// What follows may be another song now.
    fn touched(&mut self) {
        self.changed = Instant::now();
        if self.next.as_ref().map(|l| &l.song.id) != self.queue.following().map(|s| &s.id) {
            self.next = None;
            self.next_coming = None;
        }
        self.show();
        self.show_next();
    }

    /// A mix gets longer before it ends.
    fn ask_for_more(&mut self) {
        const FEW: usize = 5;
        if !self.mix || self.more_coming || self.going != Going::Yes || self.queue.len() < 2 || self.queue.after().count() >= FEW {
            return;
        }
        let Some(last) = self.queue.after().last().or(self.queue.now()).map(|s| s.id.clone()) else { return };
        self.more_coming = true;
        let (me, w) = (self.me.clone(), self.worker.clone());
        tokio::spawn(async move {
            let songs = w.yt.mix(&last).await.unwrap_or_else(|e| {
                log::warn!("no more of the mix: {e:#}");
                vec![]
            });
            let _ = me.send(Event::More(last, songs));
        });
    }

    fn more(&mut self, last: &str, mut songs: Vec<Track>) {
        self.more_coming = false;
        let known: std::collections::HashSet<&str> = self.queue.all().iter().map(|s| s.id.as_str()).collect();
        // Another queue by now, or nothing new: then this one ends as any other.
        let ours = self.mix && known.contains(last);
        songs.retain(|s| !known.contains(s.id.as_str()));
        if !ours || songs.is_empty() {
            self.mix = self.mix && !ours;
            return;
        }
        self.queue.append(songs);
        self.touched();
        self.keep_queue();
    }

    // ---- songs

    /// The queue's song from its start. Without `play` it is only shown.
    fn begin(&mut self, play: bool) {
        (self.from_ms, self.again, self.counted) = (0, 0, false);
        if play {
            self.load(0);
        } else {
            self.on = None;
            self.coming = None;
            self.touched();
        }
        self.show_next();
        self.dress();
        self.keep_place();
    }

    fn load(&mut self, from_ms: u64) {
        self.changed = Instant::now();
        self.asked = Some(self.changed);
        // Quiet at once, whatever comes next.
        self.on = None;
        self.coming = None;
        let Some(song) = self.queue.now().cloned() else { return };
        self.going = Going::Soon;
        self.from_ms = from_ms;
        self.next_coming = None;
        let usable = |l: &Loaded| l.song.id == song.id && from_ms == 0 && l.since.elapsed() < ADDRESS_FOR && l.player.state() != State::Failed;
        if let Some(l) = self.next.take().filter(usable) {
            l.player.set_volume(gain(self.volume));
            l.player.resume();
            self.on = Some(l);
        } else {
            self.coming = Some(self.fetch(song, from_ms));
        }
        self.show();
    }

    /// Asks for a song, which arrives as an event with the number returned.
    fn fetch(&mut self, song: Track, from_ms: u64) -> u64 {
        self.turn += 1;
        let (turn, me, worker, volume) = (self.turn, self.me.clone(), self.worker.clone(), gain(self.volume));
        tokio::spawn(async move {
            let tell = me.clone();
            let load = async {
                let asked = Instant::now();
                let stream = worker.yt.stream(&song.id).await?;
                log::info!("an address after {:?}: itag {}, {} kbps, {}", asked.elapsed(), stream.itag, stream.bitrate / 1000, stream.client);
                let length_ms = if stream.duration_ms > 0 { stream.duration_ms } else { song.duration_s.unwrap_or(0) as u64 * 1000 };
                let source = source(&worker, &song.id, stream);
                let tell: OnChange = Arc::new(move |s| drop(tell.send(Event::Player(turn, s))));
                let player = Arc::new(Player::prepare(source, volume, from_ms, tell)?);
                Ok(Loaded { song, turn, player, length_ms, since: asked })
            };
            let result = load.await;
            let _ = me.send(Event::Loaded(turn, result));
        });
        turn
    }

    fn arrived(&mut self, turn: u64, result: anyhow::Result<Loaded>) {
        if self.next_coming == Some(turn) {
            self.next_coming = None;
            match result {
                Ok(l) => self.next = Some(l),
                Err(e) => {
                    log::warn!("the next song is not here yet: {e:#}");
                    // Not again before a minute has gone.
                    self.changed = Instant::now() + Duration::from_secs(60);
                }
            }
        } else if self.coming == Some(turn) {
            self.coming = None;
            match result {
                Ok(l) => {
                    l.player.set_volume(gain(self.volume));
                    if self.going != Going::Not {
                        l.player.resume();
                    }
                    self.on = Some(l);
                    self.show();
                }
                Err(e) => {
                    log::warn!("a song did not load: {e:#}");
                    // Without a connection the next one would fail as well.
                    self.failed(words(&e), ytm::offline(&e));
                }
            }
        }
    }

    fn next_is_missing(&self) -> bool {
        // The same song again needs nothing.
        self.going == Going::Yes
            && self.next.is_none()
            && self.next_coming.is_none()
            && self.queue.following().is_some_and(|n| self.queue.now().is_none_or(|s| s.id != n.id))
    }

    fn fetch_next(&mut self) {
        if let Some(song) = self.queue.following().cloned() {
            self.next_coming = Some(self.fetch(song, 0));
        }
    }

    /// A song says how it is.
    fn heard(&mut self, turn: u64, state: State) {
        let Some(l) = self.on.as_ref().filter(|l| l.turn == turn) else { return };
        match state {
            State::Playing => {
                if let Some(t) = self.asked.take() {
                    log::info!("sound after {:?}", t.elapsed());
                }
                self.fails = 0;
                // Somebody may have pressed Pause meanwhile.
                if self.going != Going::Not {
                    self.going = Going::Yes;
                    self.changed = Instant::now();
                }
                self.show();
            }
            State::Ended => {
                self.count();
                if self.stops == Some(Stops::AfterSong) {
                    self.stops = None;
                    self.going = Going::Not;
                    self.queue.go_on(false);
                    self.begin(false);
                } else if self.queue.go_on(false) {
                    self.begin(true);
                } else {
                    // The end of the queue: its last song, ready to be played again.
                    self.going = Going::Not;
                    self.begin(false);
                }
            }
            State::Failed => {
                let why = l.player.error().unwrap_or_default();
                let at = l.player.position_ms();
                log::warn!("a song stopped: {why}");
                self.on = None;
                self.from_ms = at;
                if self.going == Going::Not {
                    // Play will fetch it again.
                    self.show();
                } else if self.again < AGAIN {
                    // From there, with a new address and the sound card as it is now.
                    self.again += 1;
                    self.load(at);
                } else {
                    self.failed(words(&anyhow::anyhow!(why)), false);
                }
            }
            State::Loading | State::Ready | State::Paused => {}
        }
    }

    fn failed(&mut self, why: String, give_up: bool) {
        self.fails += 1;
        self.on = None;
        let name = self.queue.now().map(|s| s.title.clone()).unwrap_or_default();
        if self.going != Going::Not && !give_up && self.fails < FAILS && self.queue.go_on(true) {
            self.trouble(format!("“{name}” cannot be played. The next one is on."));
            self.begin(true);
        } else {
            self.going = Going::Not;
            self.trouble(why);
            self.show();
        }
    }

    /// Lyrics and light for the song that is on, each when it comes.
    fn dress(&self) {
        let Some(song) = self.queue.now().cloned() else { return };
        let w = self.worker.clone();
        tokio::spawn(async move {
            let set = |f: &dyn Fn(&mut Deck)| {
                w.change(|s| {
                    if s.deck.song.as_ref().is_some_and(|s| s.id == song.id) {
                        f(&mut s.deck);
                    }
                });
            };
            let light = async {
                let Some(url) = &song.cover else { return set(&|d| d.light = None) };
                match crate::pictures::fetch(url, 192, &w.yt, &w.covers).await {
                    Ok(img) => {
                        let light = Arc::new(Light::of(&img));
                        set(&|d| d.light = Some(light.clone()));
                    }
                    Err(e) => log::info!("no light: {e:#}"),
                }
            };
            let words = async {
                let found = w.lyrics(&song).await.map(Arc::new);
                set(&|d| {
                    d.lyrics.clone_from(&found);
                    d.lyrics_read = true;
                });
            };
            let rating = async {
                // Lists say it for their songs; a mix does not.
                if lock(&w.shown).ratings.contains_key(&song.id) || w.yt.session().is_none() {
                    return;
                }
                match w.yt.rating(&song.id).await {
                    Ok(Some(r)) => w.know([(song.id.as_str(), r)]),
                    Ok(None) => {}
                    Err(e) => log::info!("no rating: {e:#}"),
                }
            };
            futures_util::future::join3(light, words, rating).await;
        });
    }
}

/// Songs shuffled now should not come in the same order next time.
fn seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
}

/// A stream as the player reads it, on its own threads. An address that is refused in the
/// middle of a song is replaced by a new one, once for all of its threads.
fn source(worker: &Arc<Worker>, song: &str, stream: Stream) -> Source {
    let (opus, loudness_db) = (stream.opus, stream.loudness_db);
    let handle = Handle::current();
    let from = Arc::new(Renewed { worker: Arc::downgrade(worker), song: song.to_owned(), now: Mutex::new((0, Arc::new(stream))), again: tokio::sync::Mutex::new(()) });
    let first = lock(&from.now).1.clone();
    let media = match &first.address {
        Address::File { size, .. } => {
            let size = *size;
            Media::File { size, opus, fetch: Arc::new(move |a, b| handle.block_on(from.read(Part::Bytes(a, b)))) }
        }
        Address::Segments(all) => {
            let starts = all.iter().map(|(at, _)| *at).collect();
            Media::Segments { starts, fetch: Arc::new(move |i| handle.block_on(from.read(Part::Segment(i)))) }
        }
    };
    Source { media, loudness_db }
}

#[derive(Clone, Copy)]
enum Part {
    Bytes(u64, u64),
    Segment(usize),
}

struct Renewed {
    /// Weak: a song that is still being fetched does not hold up the end of the program.
    worker: Weak<Worker>,
    song: String,
    /// The stream, and how many came before it.
    now: Mutex<(u32, Arc<Stream>)>,
    again: tokio::sync::Mutex<()>,
}

impl Renewed {
    async fn read(&self, part: Part) -> Result<Vec<u8>, String> {
        let worker = self.worker.upgrade().ok_or("Lyrivo is closing")?;
        let get = async |s: &Stream| match part {
            Part::Bytes(a, b) => worker.yt.bytes(s, a, b).await,
            Part::Segment(i) => worker.yt.segment(s, i).await,
        };
        let (n, stream) = lock(&self.now).clone();
        let first = match get(&stream).await {
            Ok(b) => return Ok(b),
            Err(e) => e,
        };
        // A lost connection comes back; the address is not to blame.
        if ytm::offline(&first) {
            return Err(words(&first));
        }
        let _one = self.again.lock().await;
        let (count, mut stream) = lock(&self.now).clone();
        if count == n {
            if n >= 3 {
                return Err(format!("{first:#}"));
            }
            let new = worker.yt.stream(&self.song).await.map_err(|e| format!("{e:#}"))?;
            if !same_file(&stream, &new) {
                return Err(format!("{first:#}"));
            }
            log::info!("a new address in the middle of a song");
            stream = Arc::new(new);
            *lock(&self.now) = (n + 1, stream.clone());
        }
        get(&stream).await.map_err(|e| format!("{e:#}"))
    }
}

/// Whether the parts of one can go on from the parts of the other.
fn same_file(a: &Stream, b: &Stream) -> bool {
    a.itag == b.itag
        && match (&a.address, &b.address) {
            (Address::File { size: a, .. }, Address::File { size: b, .. }) => a == b,
            (Address::Segments(a), Address::Segments(b)) => a.len() == b.len(),
            _ => false,
        }
}
