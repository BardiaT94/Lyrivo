//! What there is to show, as Kotlin reads it: each time only the parts that are new.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use lyrivo_core::about;
use lyrivo_core::accounts::Accounts;
use lyrivo_core::arrange::{first_names, stays, together};
use lyrivo_core::backend::{Reading, Snapshot, Who};
use lyrivo_core::concerts::{self, Concert, Concerts, Near, Part, Seller, Tour};
use lyrivo_core::downloads::{Download, State};
use lyrivo_core::deck::{Deck, Going, Stops};
use lyrivo_core::hearing::Hearing;
use lyrivo_core::keeping::{self, Room};
use lyrivo_core::pages::{Home, Mix, Sheet};
use lyrivo_core::releases::Releases;
use lyrivo_core::talk::Comments;
use lyrivo_core::translation::Translating;
use model::{Account, Album, Artist, Card, Charts, Comment, Credit, Found, Lyrics, MoodGroup, Playlist, Rating, Shelf, Track, Translation};
use player::queue::Repeat;
use serde::Serialize;

/// Whether something is being read, and what went wrong with it.
#[derive(Serialize)]
struct Read<'a> {
    reading: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    trouble: Option<&'a str>,
}

impl<'a> From<&'a Reading> for Read<'a> {
    fn from(r: &'a Reading) -> Self {
        Read { reading: *r == Reading::Yes, trouble: if let Reading::Failed(why) = r { Some(why) } else { None } }
    }
}

/// Something that comes from YouTube when somebody looks at it.
#[derive(Serialize)]
struct Paper<'a, T> {
    it: Option<&'a T>,
    #[serde(flatten)]
    read: Read<'a>,
}

impl<'a, T> From<&'a Sheet<T>> for Paper<'a, T> {
    fn from(s: &'a Sheet<T>) -> Self {
        Paper { it: s.it.as_deref(), read: (&s.reading).into() }
    }
}

#[derive(Serialize)]
struct Person<'a> {
    /// "unknown", "nobody", "signing_in" or "someone".
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<&'a Account>,
    accounts: &'a Accounts,
    /// The sign-in page is open for one more account.
    adding: bool,
}

/// A playlist, whether it is kept at the top, and whether it can leave the library.
#[derive(Serialize)]
struct Listed<'a> {
    #[serde(flatten)]
    list: &'a Playlist,
    pinned: bool,
    stays: bool,
    /// Those who share it: "Robin Hale and Sam Rivers"; and their first names.
    #[serde(skip_serializing_if = "String::is_empty")]
    people: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    first_names: String,
}

#[derive(Serialize)]
struct Library<'a> {
    lists: Vec<Listed<'a>>,
    /// No playlist gets songs with one tap, and somebody wants it so.
    no_default: bool,
    #[serde(flatten)]
    read: Read<'a>,
}

#[derive(Serialize)]
struct Playing<'a> {
    song: Option<&'a Track>,
    list: Option<&'a str>,
    /// "not", "soon" or "yes".
    going: &'static str,
    ms: u64,
    length_ms: u64,
    shuffled: bool,
    repeat: Repeat,
    volume: f32,
    lyrics_read: bool,
    /// The language a translation is on its way in, or did not come in.
    translating: Option<&'a str>,
    untranslated: Option<&'a str>,
    stops_after_song: bool,
    /// Seconds until the sleep timer.
    stops_in: Option<u64>,
}

/// Songs of a list: the ones from `from` on. Those before it are as they were.
#[derive(Serialize)]
struct Tracks<'a> {
    title: &'a str,
    cover: Option<&'a str>,
    total: Option<usize>,
    from: usize,
    tracks: &'a [Track],
    #[serde(flatten)]
    read: Read<'a>,
}

#[derive(Serialize)]
struct AddTo<'a> {
    id: &'a str,
    title: &'a str,
    songs: &'a HashSet<String>,
}

#[derive(Serialize)]
struct Holding<'a> {
    song: &'a str,
    lists: &'a HashSet<String>,
}

#[derive(Serialize)]
struct Said<'a> {
    number: u64,
    text: &'a str,
    undo: bool,
}

#[derive(Serialize)]
struct FirstPage<'a> {
    loved: &'a [Mix],
    mixes: &'a [Card],
    around: &'a [Shelf],
    recent: &'a [Track],
    albums: &'a [Card],
    shelves: &'a [Shelf],
    #[serde(flatten)]
    read: Read<'a>,
}

#[derive(Serialize)]
struct Looked<'a> {
    words: &'a str,
    own: &'a [Track],
    asked: &'a str,
    found: Paper<'a, Found>,
    all_songs: bool,
    all_videos: bool,
}

#[derive(Serialize)]
struct Written<'a> {
    all: &'a [Comment],
    more: bool,
    #[serde(flatten)]
    read: Read<'a>,
}

/// What people wrote under a song.
#[derive(Serialize)]
struct Talk<'a> {
    song: &'a str,
    count: Option<&'a str>,
    off: bool,
    #[serde(flatten)]
    list: Written<'a>,
    answers: HashMap<&'a str, Written<'a>>,
}

impl<'a> From<&'a Comments> for Talk<'a> {
    fn from(c: &'a Comments) -> Self {
        let list = |all: &'a Arc<Vec<Comment>>, next: &Option<String>, reading: &'a Reading| Written { all, more: next.is_some(), read: reading.into() };
        Talk {
            song: &c.song,
            count: c.count.as_deref(),
            off: c.off,
            list: list(&c.all, &c.next, &c.reading),
            answers: c.answers.iter().map(|(id, a)| (id.as_str(), list(&a.all, &a.next, &a.reading))).collect(),
        }
    }
}

#[derive(Serialize)]
struct Ticket<'a> {
    /// "2027-05-06".
    date: String,
    time: &'a str,
    city: &'a str,
    venue: &'a str,
    sellers: &'a [Seller],
    /// "80 miles", only where it is near.
    #[serde(skip_serializing_if = "Option::is_none")]
    near: Option<String>,
}

/// The concerts of one artist.
#[derive(Serialize)]
struct Touring<'a> {
    id: Option<&'a str>,
    name: &'a str,
    picture: Option<&'a str>,
    about: String,
    all: Vec<Ticket<'a>>,
    /// There can be later ones.
    cut: bool,
}

impl<'a> From<&'a Tour> for Touring<'a> {
    fn from(t: &'a Tour) -> Self {
        let ticket = |c: &'a Concert| Ticket { date: c.date.to_string(), time: &c.time, city: &c.city, venue: &c.venue, sellers: &c.sellers, near: c.miles.filter(|_| c.near).map(concerts::distance) };
        Touring { id: t.act.id.as_deref(), name: &t.act.name, picture: t.act.picture.as_deref(), about: concerts::summary(t), all: t.all.iter().map(ticket).collect(), cut: t.cut }
    }
}

#[derive(Serialize)]
struct Artists<'a> {
    tours: Vec<Touring<'a>>,
    /// "Low, Enya and 9 more": those without a concert.
    quiet: String,
}

impl<'a> From<&'a Part> for Artists<'a> {
    fn from(p: &'a Part) -> Self {
        const NAMED: usize = 8;
        Artists { tours: p.tours.iter().map(|t| (&**t).into()).collect(), quiet: concerts::names(&p.quiet, NAMED) }
    }
}

#[derive(Serialize)]
struct Stage<'a> {
    followed: Artists<'a>,
    heard: Artists<'a>,
    others: Artists<'a>,
    follows: Option<usize>,
    done: usize,
    of: usize,
    /// What to say where nothing is near.
    nothing: String,
    /// The line on Home; not there without a concert.
    #[serde(skip_serializing_if = "Option::is_none")]
    home: Option<OnHome>,
    #[serde(flatten)]
    read: Read<'a>,
}

#[derive(Serialize)]
struct OnHome {
    title: String,
    next: String,
}

/// What came out lately.
#[derive(Serialize)]
struct New<'a> {
    yours: &'a [Card],
    others: &'a [Card],
    songs: &'a [Track],
    #[serde(flatten)]
    read: Read<'a>,
}

impl<'a> From<&'a Releases> for New<'a> {
    fn from(r: &'a Releases) -> Self {
        New { yours: &r.yours, others: &r.others, songs: &r.songs, read: (&r.reading).into() }
    }
}

impl<'a> Stage<'a> {
    fn new(c: &'a Concerts, near: Option<&Near>) -> Self {
        Stage { home: concerts::on_home(c).map(|(title, next)| OnHome { title, next }), nothing: near.map(|n| concerts::nothing_near(c, n)).unwrap_or_default(), followed: (&c.followed).into(), heard: (&c.heard).into(), others: (&c.others).into(), follows: c.follows, done: c.done, of: c.of, read: (&c.reading).into() }
    }
}

/// A newer Lyrivo, and the page that tells of it.
#[derive(Serialize)]
struct Newer<'a> {
    version: &'a str,
    url: &'a str,
}

/// What the microphone listens for. `state`: "no", "listening", "found", "nothing" or "failed"; while
/// somebody speaks "speaking", then "said" or "unsaid".
#[derive(Default, Serialize)]
struct Hears<'a> {
    state: &'static str,
    /// 0 to 1, while it listens.
    loud: f32,
    trouble: Option<&'a str>,
    number: u64,
    title: &'a str,
    artist: &'a str,
    words: &'a str,
    songs: &'a [Track],
}

impl<'a> From<&'a Hearing> for Hears<'a> {
    fn from(h: &'a Hearing) -> Self {
        match h {
            Hearing::No => Hears { state: "no", ..Default::default() },
            Hearing::Listening(loud) => Hears { state: "listening", loud: *loud, ..Default::default() },
            Hearing::Found(h) => Hears { state: "found", number: h.number, title: &h.title, artist: &h.artist, words: &h.words, songs: &h.songs, ..Default::default() },
            Hearing::Nothing => Hears { state: "nothing", ..Default::default() },
            Hearing::Failed(why) => Hears { state: "failed", trouble: Some(why), ..Default::default() },
            Hearing::Speaking(loud, words) => Hears { state: "speaking", loud: *loud, words, ..Default::default() },
            Hearing::Said(number, words) => Hears { state: "said", number: *number, words, ..Default::default() },
            Hearing::Unsaid(why) => Hears { state: "unsaid", trouble: Some(why), ..Default::default() },
        }
    }
}

/// A page of the internet that is to be opened.
#[derive(Serialize)]
struct Opens<'a> {
    number: u64,
    url: &'a str,
}

/// Where somebody is, and what is near for them.
#[derive(Serialize)]
struct Place<'a> {
    place: &'a str,
    miles: Option<u32>,
    wrong: Option<&'a str>,
    choices: Vec<Far>,
}

#[derive(Serialize)]
struct Far {
    miles: Option<u32>,
    name: &'static str,
}

impl<'a> From<&'a Near> for Place<'a> {
    fn from(n: &'a Near) -> Self {
        Place { place: &n.place, miles: n.miles, wrong: n.wrong.as_deref(), choices: concerts::FAR.iter().map(|&(miles, name)| Far { miles, name }).collect() }
    }
}

/// How far the download of a playlist is. `state`: "coming", "here", "enough", "wifi", "large" or
/// "stopped"; the last two say more in words.
#[derive(Serialize)]
struct Fetching<'a> {
    here: usize,
    all: usize,
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    trouble: Option<&'a str>,
}

impl<'a> From<&'a Download> for Fetching<'a> {
    fn from(d: &'a Download) -> Self {
        let (state, trouble) = match &d.state {
            State::Coming => ("coming", None),
            State::Here => ("here", None),
            State::Enough => ("enough", None),
            State::Wifi => ("wifi", None),
            State::Large(why) => ("large", Some(why.as_str())),
            State::Stopped(why) => ("stopped", Some(why.as_str())),
        };
        Fetching { here: d.here, all: d.all, state, trouble }
    }
}

/// The songs that stay on the device, and how many there may be.
#[derive(Serialize)]
struct Stays {
    most_mb: u32,
    saver: bool,
    some: bool,
    /// "84 songs, 512 MB".
    used: String,
    /// The same of downloads; empty without any.
    loaded: String,
    warn: bool,
    choices: Vec<Choice>,
}

#[derive(Serialize)]
struct Choice {
    mb: u32,
    name: &'static str,
}

impl From<Room> for Stays {
    fn from(r: Room) -> Self {
        Stays { most_mb: r.most_mb, saver: r.saver, some: r.bytes > 0, used: keeping::used(&r), loaded: if r.loaded_bytes > 0 { keeping::loaded(&r) } else { String::new() }, warn: r.warn, choices: keeping::CHOICES.iter().map(|&(mb, name)| Choice { mb, name }).collect() }
    }
}

/// A part that may be there and empty: `Some(None)` says that it is gone.
type Maybe<T> = Option<Option<T>>;

/// Lyrivo itself, for Settings.
#[derive(Serialize)]
struct Itself {
    version: &'static str,
    words: [&'static str; 3],
    links: [(&'static str, &'static str); 3],
    /// Whether a newer version can be asked for here.
    looks: bool,
}

#[derive(Default, Serialize)]
#[serde(default)]
struct News<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    about: Option<Itself>,
    #[serde(skip_serializing_if = "Option::is_none")]
    who: Option<Person<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    library: Option<Library<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    deck: Option<Playing<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lyrics: Maybe<&'a Lyrics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    translation: Maybe<&'a Translation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<&'a [Track]>,
    /// The light is another one: the pictures made of it are old.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    light: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    ratings: Option<&'a HashMap<String, Rating>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    add_list: Maybe<AddTo<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    holding: Maybe<Holding<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    said: Maybe<Said<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    room: Option<Stays>,
    #[serde(skip_serializing_if = "Option::is_none")]
    downloads: Option<HashMap<&'a str, Fetching<'a>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    home: Option<FirstPage<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    charts: Option<Paper<'a, Charts>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    look: Option<Looked<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comments: Option<Talk<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    concerts: Option<Stage<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    releases: Option<New<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    moods: Option<Paper<'a, Vec<MoodGroup>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    near: Option<Place<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    opens: Option<Opens<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    update: Maybe<Newer<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hearing: Option<Hears<'a>>,
    /// Somebody can say a song's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    speaks: Option<bool>,
    /// These by id; `null` for one that is gone.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    songs: HashMap<&'a str, Option<Tracks<'a>>>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    artists: HashMap<&'a str, Option<Paper<'a, Artist>>>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    albums: HashMap<&'a str, Option<Paper<'a, Album>>>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    tours: HashMap<&'a str, Option<Touring<'a>>>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    mood: HashMap<&'a str, Option<Paper<'a, Vec<Shelf>>>>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    credits: HashMap<&'a str, Option<Paper<'a, Vec<Credit>>>>,
}

fn same<T: ?Sized>(a: &Arc<T>, b: &Arc<T>) -> bool {
    Arc::ptr_eq(a, b)
}

fn same_maybe<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same(a, b),
        (None, None) => true,
        _ => false,
    }
}

fn same_sheet<T>(a: &Sheet<T>, b: &Sheet<T>) -> bool {
    same_maybe(&a.it, &b.it) && a.reading == b.reading
}

/// The entries of `new` that are not as in `old`, and `None` for those that went.
fn entries<'a, T, U>(old: &'a HashMap<String, T>, new: &'a HashMap<String, T>, same: impl Fn(&T, &T) -> bool, show: impl Fn(Option<&'a T>, &'a T) -> U) -> HashMap<&'a str, Option<U>> {
    let changed = new.iter().filter(|(k, v)| !old.get(*k).is_some_and(|o| same(o, v))).map(|(k, v)| (k.as_str(), Some(show(old.get(k), v))));
    changed.chain(old.keys().filter(|k| !new.contains_key(*k)).map(|k| (k.as_str(), None))).collect()
}

fn playing(d: &Deck) -> Playing<'_> {
    Playing {
        song: d.song.as_deref(),
        list: d.list.as_deref(),
        going: match d.going {
            Going::Not => "not",
            Going::Soon => "soon",
            Going::Yes => "yes",
        },
        ms: d.clock.ms(),
        length_ms: d.length_ms,
        shuffled: d.shuffled,
        repeat: d.repeat,
        volume: d.volume,
        lyrics_read: d.lyrics_read,
        translating: if let Translating::Yes(l) = &d.translating { Some(l) } else { None },
        untranslated: if let Translating::Failed(l) = &d.translating { Some(l) } else { None },
        stops_after_song: d.stops == Some(Stops::AfterSong),
        stops_in: if let Some(Stops::At(t)) = d.stops { Some(t.saturating_duration_since(Instant::now()).as_secs()) } else { None },
    }
}

fn same_deck(a: &Deck, b: &Deck) -> bool {
    same_maybe(&a.song, &b.song)
        && a.translating == b.translating
        && (&a.list, a.going, a.length_ms, a.shuffled, a.repeat, a.volume, a.lyrics_read, a.stops) == (&b.list, b.going, b.length_ms, b.shuffled, b.repeat, b.volume, b.lyrics_read, b.stops)
}

/// How many songs at the start of `new` the app has already.
fn known(old: Option<&Vec<Track>>, new: &[Track]) -> usize {
    old.filter(|o| !o.is_empty() && o.len() <= new.len() && o.as_slice() == &new[..o.len()]).map_or(0, Vec::len)
}

fn first_page(h: &Home) -> FirstPage<'_> {
    FirstPage { loved: &h.loved, mixes: &h.mixes, around: &h.around, recent: &h.recent, albums: &h.albums, shelves: &h.shelves, read: (&h.reading).into() }
}

/// What the app was told last. A snapshot's clock goes on, so where the song was is noted.
#[derive(Clone)]
pub struct Told {
    pub all: Arc<Snapshot>,
    ms: u64,
    at: Instant,
}

impl Told {
    pub fn now(all: Arc<Snapshot>) -> Told {
        Told { ms: all.deck.clock.ms(), at: Instant::now(), all }
    }

    /// The song is somewhere else than it would be by itself: somebody moved it.
    fn moved(&self, ms: u64) -> bool {
        const LITTLE_MS: u64 = 1200;
        let by_itself = if self.all.deck.going == Going::Yes { self.at.elapsed().as_millis() as u64 } else { 0 };
        ms.abs_diff(self.ms + by_itself) > LITTLE_MS
    }
}

/// What is new since `told`, as JSON; `None` when nothing is. Without `told`, everything.
pub fn news(told: Option<&Told>, new: &Snapshot) -> serde_json::Result<Option<Vec<u8>>> {
    let empty = Snapshot::default();
    let first = told.is_none();
    let old = told.map_or(&empty, |t| &*t.all);
    let mut n = News::default();
    if first {
        n.about = Some(Itself { version: about::VERSION, words: about::WORDS, links: about::LINKS, looks: lyrivo_core::updates::can_look() });
    }
    if first || (&old.who, &old.accounts, old.adding) != (&new.who, &new.accounts, new.adding) {
        let (state, account) = match &new.who {
            Who::Unknown => ("unknown", None),
            Who::Nobody => ("nobody", None),
            Who::SigningIn => ("signing_in", None),
            Who::Someone(a) => ("someone", Some(a)),
        };
        n.who = Some(Person { state, account, accounts: &new.accounts, adding: new.adding });
    }
    if first || !same(&old.lists, &new.lists) || !same(&old.pinned, &new.pinned) || !same(&old.people, &new.people) || (old.no_default, &old.reading) != (new.no_default, &new.reading) {
        let people = |l: &Playlist| new.people.get(&l.id).map(Vec::as_slice).unwrap_or_default();
        let lists = new.lists.iter().map(|l| Listed { list: l, pinned: new.pinned.contains(&l.id), stays: stays(&l.id), people: together(people(l)), first_names: first_names(people(l)) }).collect();
        n.library = Some(Library { lists, no_default: new.no_default, read: (&new.reading).into() });
    }
    if first || !same_deck(&old.deck, &new.deck) || told.is_some_and(|t| t.moved(new.deck.clock.ms())) {
        n.deck = Some(playing(&new.deck));
    }
    if !same_maybe(&old.deck.lyrics, &new.deck.lyrics) {
        n.lyrics = Some(new.deck.lyrics.as_deref());
    }
    if !same_maybe(&old.deck.translation, &new.deck.translation) {
        n.translation = Some(new.deck.translation.as_deref());
    }
    if !same(&old.deck.next, &new.deck.next) {
        n.next = Some(&new.deck.next);
    }
    n.light = !same_maybe(&old.deck.light, &new.deck.light);
    if !same(&old.ratings, &new.ratings) {
        n.ratings = Some(&new.ratings);
    }
    if old.add_list != new.add_list {
        n.add_list = Some(new.add_list.as_ref().map(|a| AddTo { id: &a.id, title: &a.title, songs: &a.songs }));
    }
    if old.holding != new.holding {
        n.holding = Some(new.holding.as_ref().map(|(song, lists)| Holding { song, lists }));
    }
    if old.news != new.news {
        n.said = Some(new.news.as_ref().map(|s| Said { number: s.number, text: &s.text, undo: s.undo.is_some() }));
    }
    if old.room != new.room {
        n.room = new.room.map(Stays::from);
    }
    if first || !same(&old.home, &new.home) {
        n.home = Some(first_page(&new.home));
    }
    if !same_sheet(&old.charts, &new.charts) {
        n.charts = Some((&new.charts).into());
    }
    let (a, b) = (&old.look, &new.look);
    if !same(&a.own, &b.own) || !same_sheet(&a.found, &b.found) || (&a.words, &a.asked, a.all_songs, a.all_videos) != (&b.words, &b.asked, b.all_songs, b.all_videos) {
        n.look = Some(Looked { words: &b.words, own: &b.own, asked: &b.asked, found: (&b.found).into(), all_songs: b.all_songs, all_videos: b.all_videos });
    }
    if !same(&old.downloads, &new.downloads) {
        n.downloads = Some(new.downloads.iter().map(|(l, d)| (l.as_str(), d.into())).collect());
    }
    if !same(&old.comments, &new.comments) {
        n.comments = Some((&*new.comments).into());
    }
    if !same(&old.concerts, &new.concerts) || !same_maybe(&old.near, &new.near) {
        n.concerts = Some(Stage::new(&new.concerts, new.near.as_deref()));
    }
    if !same_sheet(&old.moods, &new.moods) {
        n.moods = Some((&new.moods).into());
    }
    if !same(&old.releases, &new.releases) {
        n.releases = Some((&*new.releases).into());
    }
    if !same_maybe(&old.near, &new.near) {
        n.near = new.near.as_deref().map(Place::from);
    }
    if old.update != new.update {
        n.update = Some(new.update.as_ref().map(|u| Newer { version: &u.version, url: &u.url }));
    }
    if old.hearing != new.hearing {
        n.hearing = Some((&new.hearing).into());
    }
    if old.speaks != new.speaks {
        n.speaks = Some(new.speaks.is_some());
    }
    if old.opens != new.opens {
        n.opens = new.opens.as_ref().map(|(number, url)| Opens { number: *number, url });
    }
    n.songs = entries(
        &old.songs,
        &new.songs,
        |a, b| same(&a.tracks, &b.tracks) && (&a.title, &a.cover, a.total, &a.reading) == (&b.title, &b.cover, b.total, &b.reading),
        |old, s| {
            let from = known(old.map(|o| &*o.tracks), &s.tracks);
            Tracks { title: &s.title, cover: s.cover.as_deref(), total: s.total, from, tracks: &s.tracks[from..], read: (&s.reading).into() }
        },
    );
    n.artists = entries(&old.artists, &new.artists, same_sheet, |_, s| s.into());
    n.albums = entries(&old.albums, &new.albums, same_sheet, |_, s| s.into());
    n.mood = entries(&old.mood, &new.mood, same_sheet, |_, s| s.into());
    n.credits = entries(&old.credits, &new.credits, same_sheet, |_, s| s.into());
    n.tours = entries(&old.tours, &new.tours, same, |_, t| (&**t).into());
    let json = serde_json::to_vec(&n)?;
    Ok((json != b"{}").then_some(json))
}

#[cfg(test)]
mod tests {
    use lyrivo_core::backend::Songs;
    use lyrivo_core::deck::Clock;
    use lyrivo_core::edits::AddList;
    use lyrivo_core::hearing::Heard;
    use serde_json::{Value, json};

    use super::*;

    fn told(old: Option<&Snapshot>, new: &Snapshot) -> Value {
        let old = old.map(|o| Told::now(Arc::new(o.clone())));
        news(old.as_ref(), new).unwrap().map_or(Value::Null, |b| serde_json::from_slice(&b).unwrap())
    }

    fn song(id: &str) -> Track {
        Track { id: id.into(), ..Default::default() }
    }

    #[test]
    fn only_what_is_new_is_told() {
        let old = Snapshot::default();
        let all = told(None, &old);
        assert_eq!((&all["who"]["state"], &all["deck"]["going"]), (&json!("unknown"), &json!("not")));
        assert_eq!(told(Some(&old), &old.clone()), Value::Null);

        let mut new = old.clone();
        new.deck.song = Some(Arc::new(song("a")));
        new.add_list = Some(AddList { id: "L".into(), title: "Ours".into(), songs: Arc::default() });
        let n = told(Some(&old), &new);
        assert_eq!(n.as_object().unwrap().keys().collect::<Vec<_>>(), ["add_list", "deck"]);
        // What is gone is told as well.
        assert_eq!(told(Some(&new), &Snapshot { add_list: None, ..new.clone() }), json!({"add_list": null}));
    }

    #[test]
    fn what_was_heard_is_told() {
        let old = Snapshot::default();
        let mut new = old.clone();
        new.hearing = Hearing::Listening(0.5);
        assert_eq!(told(Some(&old), &new)["hearing"]["loud"], json!(0.5));
        new.hearing = Hearing::Found(Arc::new(Heard { number: 3, title: "Paper Boats".into(), artist: "Nora Vale".into(), words: "Paper Boats Nora Vale".into(), songs: Arc::new(vec![song("a")]) }));
        let n = told(Some(&old), &new);
        assert_eq!((&n["hearing"]["state"], &n["hearing"]["songs"][0]["id"]), (&json!("found"), &json!("a")));
        assert_eq!(told(Some(&new), &old)["hearing"]["state"], json!("no"));
        (new.hearing, new.speaks) = (Hearing::Said(4, "low tide".into()), Some("en-US".into()));
        let n = told(Some(&old), &new);
        assert_eq!((&n["hearing"]["state"], &n["hearing"]["words"], &n["hearing"]["number"], &n["speaks"]), (&json!("said"), &json!("low tide"), &json!(4), &json!(true)));
    }

    #[test]
    fn a_song_that_was_moved_is_told() {
        let still = Snapshot::default();
        let at = |ms| {
            let mut s = still.clone();
            s.deck.clock = Clock::Still(ms);
            s
        };
        assert_eq!(told(Some(&at(5000)), &at(5400)), Value::Null);
        assert_eq!(told(Some(&at(5000)), &at(9000))["deck"]["ms"], json!(9000));
    }

    #[test]
    fn a_translation_is_told_and_that_it_did_not_come() {
        let old = Snapshot::default();
        let mut new = old.clone();
        new.deck.translating = Translating::Failed("fa".into());
        assert_eq!(told(Some(&old), &new)["deck"]["untranslated"], json!("fa"));
        new.deck.translation = Some(Arc::new(Translation { lang: "es".into(), from: "en".into(), lines: vec!["uno".into()] }));
        assert_eq!(told(Some(&old), &new)["translation"]["lines"], json!(["uno"]));
        assert_eq!(told(Some(&new), &old)["translation"], Value::Null);
        assert!(told(Some(&new), &old).as_object().unwrap().contains_key("translation"), "it is said that it went");
    }

    #[test]
    fn concerts_are_told_with_how_far_they_are() {
        let old = Snapshot::default();
        let tour = |near: bool| -> Arc<Tour> {
            let c = json!({"date": "2027-05-06", "time": "8:00 PM", "city": "Oslo, Norway", "venue": "Hall", "sellers": [{"name": "S", "url": "https://s.example"}], "at": null, "miles": 80, "near": near});
            Arc::new(serde_json::from_value(json!({"act": {"id": "UC", "name": "Nora", "picture": null}, "all": [c], "cut": false, "asked": 0, "similar": []})).unwrap())
        };
        let mut new = old.clone();
        new.concerts = Arc::new(Concerts { heard: Part { tours: vec![tour(false)], quiet: vec!["Low".into()] }, ..Default::default() });
        new.tours.insert("UC".into(), tour(true));
        new.near = Some(Arc::new(Near { miles: None, ..Default::default() }));
        let n = told(Some(&old), &new);
        let heard = &n["concerts"]["heard"];
        assert_eq!((&heard["quiet"], &heard["tours"][0]["about"]), (&json!("Low"), &json!("One concert, on May 6 in Oslo, Norway")));
        assert_eq!(heard["tours"][0]["all"][0], json!({"date": "2027-05-06", "time": "8:00 PM", "city": "Oslo, Norway", "venue": "Hall", "sellers": [{"name": "S", "url": "https://s.example"}]}));
        assert_eq!((&n["tours"]["UC"]["all"][0]["near"], &n["near"]["miles"], &n["near"]["choices"][3]["name"]), (&json!("80 miles"), &Value::Null, &json!("Any")));
        assert_eq!(told(Some(&new), &Snapshot { tours: HashMap::new(), ..new.clone() }), json!({"tours": {"UC": null}}));
    }

    #[test]
    fn a_growing_list_is_told_by_its_end() {
        let list = |ids: &[&str]| {
            let mut s = Snapshot::default();
            s.songs.insert("L".into(), Songs { tracks: Arc::new(ids.iter().map(|i| song(i)).collect()), ..Default::default() });
            s
        };
        let ids = |v: &Value| v["songs"]["L"]["tracks"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_owned()).collect::<String>();
        let (two, three, other) = (list(&["a", "b"]), list(&["a", "b", "c"]), list(&["b", "c"]));
        let n = told(Some(&two), &three);
        assert_eq!((&n["songs"]["L"]["from"], ids(&n).as_str()), (&json!(2), "c"));
        let n = told(Some(&three), &other);
        assert_eq!((&n["songs"]["L"]["from"], ids(&n).as_str()), (&json!(0), "bc"));
        assert_eq!(told(Some(&two), &Snapshot::default())["songs"], json!({"L": null}));
    }
}
