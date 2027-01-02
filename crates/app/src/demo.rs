//! Made-up songs, and the measuring. Only in builds with the `demo` feature.
//!
//! lyrivo [--glass off|some|lot] [--theme NAME] [--accent NAME] [--page home|search|concerts|artist|album|recent|settings] [--song N]
//!        [--words "WHAT TO SEARCH"] [--id ID, the artist or album to open]
//!        [--real, or --nobody for the network without the account [--data FOLDER] [--open N [--start N]] [--volume 0.5]] [--menu volume|song|pick|details|countries|list|delete|remove|share] [--picture LOOK,LINES] [--large] [--newer] [--hear listening|found|nothing|failed|speaking|spoken|unsaid] [--speaks]
//!        [--outside] [--buttons] [--mac] [--welcome] [--sheet words|next|talk [--at MS] [--free POINTS]]
//!        [--do 5:next,8:toggle,9:seek:120] [--size WxH] [--full] [--flat-out] [--check] [--play] [--scroll] [--seconds N] [--down POINTS]
//!        [--shot FILE.png [--after SECONDS]] [--film FOLDER [--seconds N]]
//!
//! With `--seconds` it warms up for two seconds, measures itself for that long, prints one
//! line of JSON and closes. `--shot` saves a picture of the window and closes. `--film` saves
//! 25 pictures for each second of the song, however long each one takes to draw.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Color32, ColorImage, Context, Rect, vec2};
use lyrivo_core::concerts::{Act, Concerts, Part, Tour, demo};
use lyrivo_core::downloads::{Download, State};
use lyrivo_core::light::Light;
use lyrivo_core::pictures::RgbImage;
use lyrivo_core::talk::{Answers, Comments};
use model::{Added, Album, Artist, Card, Charts, Comment, Country, Found, Kind, Line, Link, Lyrics, LyricsFrom, Person, Playlist, Rating, Shelf, Track, Translation};
use vello_cpu::kurbo::Affine;

use crate::app::{App, Page};
use crate::backend::{Command, Folders, Reading, Snapshot, Songs, Who};
use crate::deck::{Clock, Deck, Going, Order, Sleep, Stops};
use crate::edits::{AddList, Edit, Undo};
use crate::icons;
use crate::menus::Menu;
use crate::pages::{Home, Look, Mix, Sheet};
use crate::settings::Settings;
use crate::sheet::Tab;
use crate::system::Place;
use crate::theme::{Glass, mix};
use crate::translation::Translating;

/// Title, artist, album, seconds, color, shape. As in the design.
const SONGS: [(&str, &str, &str, u32, u32, usize); 6] = [
    ("Paper Boats", "Nora Vale", "Low Tide", 222, 0x6c8fb8, 0),
    ("Second Summer", "The Lanterns", "Second Summer", 205, 0xd0a13f, 3),
    ("کوچه‌ی باران", "مهتاب نیک", "شب‌های بلند", 254, 0x5f9e8f, 2),
    ("Glass Elevator", "Mira Sol", "Floors", 241, 0xa86f9c, 4),
    ("Letters Home", "Nora Vale", "Low Tide", 263, 0x7e86c4, 1),
    ("چراغ آخر", "آوای شهر", "ایستگاه", 231, 0xb85f63, 2),
];
/// The first song's lines: when, words, for how long, in seconds.
const LINES: [(u32, &str, u32); 20] = [
    (14, "I folded up the morning news", 5),
    (19, "And set it on the stream", 5),
    (24, "A little boat of yesterdays", 6),
    (30, "To carry half a dream", 7),
    (46, "The river never asked my name", 6),
    (52, "It only took it slow", 5),
    (57, "Past every light I left turned on", 6),
    (63, "And every place I know", 8),
    (78, "So let the paper boats go", 7),
    (85, "Let them drift, let them fold", 7),
    (92, "What the water wants to keep", 6),
    (98, "Was never mine to hold", 9),
    (121, "I found one in the reeds today", 6),
    (127, "The ink had all run blue", 6),
    (133, "But I could read the final word", 6),
    (139, "It still belonged to you", 9),
    (156, "So let the paper boats go", 7),
    (163, "Let them drift, let them fold", 7),
    (170, "What the water wants to keep", 6),
    (176, "Was never mine to hold", 11),
];
/// The first song's in Persian and in Spanish, as Google gives them.
const TRANSLATED: [(&str, [&str; 16]); 2] = [("fa", [
    "اخبار صبح را جمع کردم",
    "و آن را روی جریان قرار دهید",
    "قایق کوچک دیروز",
    "برای حمل نیمی از رویا",
    "رودخانه هرگز نام من را نپرسید",
    "فقط آهسته طول کشید",
    "از هر چراغی که گذاشتم روشن گذشت",
    "و هر جایی که می‌شناسم",
    "پس بگذارید قایق‌های کاغذی بروند",
    "بگذارید آنها رانده شوند، بگذارید تا شوند",
    "چیزی که آب می‌خواهد نگه دارد",
    "هرگز مال من نبود که نگه دارم",
    "امروز یکی را در نیزارها پیدا کردم",
    "جوهر همه آبی شده بود",
    "اما من توانستم کلمه پایانی را بخوانم",
    "هنوز مال تو بود",
]), ("es", [
    "Doblé las noticias de la mañana",
    "Y ponlo en la transmisión",
    "Un barquito de ayer",
    "Para llevar medio sueño",
    "El río nunca preguntó mi nombre",
    "Sólo fue lento",
    "Más allá de cada luz que dejé encendida",
    "Y cada lugar que conozco",
    "Así que deja ir los barcos de papel.",
    "Déjalos ir, déjalos plegarse",
    "Lo que el agua quiere conservar",
    "Nunca fue mío para sostener",
    "Encontré uno en los juncos hoy",
    "Toda la tinta se había vuelto azul.",
    "Pero pude leer la última palabra.",
    "todavía te pertenecía",
])];
/// The third song's, which run from the right.
const PERSIAN: [(u32, &str, u32); 8] = [
    (10, "باران که می‌زند به کوچه", 6),
    (17, "نام تو را صدا می‌کنم", 6),
    (24, "چراغ خانه روشن است", 6),
    (31, "و من هنوز در راهم", 7),
    (46, "بگو که شب تمام می‌شود", 7),
    (54, "بگو که صبح نزدیک است و پنجره‌ها دوباره باز می‌شوند", 9),
    (64, "بگو که راه خانه را", 6),
    (71, "هنوز یادم هست", 8),
];
const COVER: u16 = 288;
/// Pictures a second in a film, and how many go by before it begins.
const FILM: u32 = 25;
const BEFORE: u32 = 30;
const WARM: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Demo {
    pub size: [f32; 2],
    theme: Option<String>,
    accent: Option<String>,
    glass: Option<Glass>,
    page: Option<Page>,
    /// To search for, once the pages can be asked for.
    words: Option<String>,
    /// The artist or album to open in place of the made-up one.
    id: Option<String>,
    song: usize,
    full: bool,
    /// With the tray and the media keys.
    outside: bool,
    /// The window's own buttons.
    buttons: bool,
    /// The side as on macOS, with its three buttons drawn in.
    pub mac: bool,
    /// As at the first start.
    welcome: bool,
    large: bool,
    /// There is a newer Lyrivo.
    newer: bool,
    /// What the microphone is at: listening, found, nothing or failed.
    hear: String,
    /// As on a Mac, where a song's name can be said.
    speaks: bool,
    /// See `flat_out`.
    flat: bool,
    /// Draw every picture twice, in part and whole, and compare them.
    pub check: bool,
    /// With the account and the network, as without the demo.
    pub real: bool,
    /// With the network, but without the account, and with a library of its own.
    nobody: bool,
    /// Another folder for the library: a copy, while the real one is in use.
    data: Option<PathBuf>,
    /// The menu to open: volume, song, pick or details.
    menu: String,
    open: Option<usize>,
    /// The sheet over the page, and where in the song it is, in ms.
    sheet: Option<Tab>,
    at: Option<u64>,
    /// The words scrolled by hand, in points.
    free: Option<f32>,
    asked: bool,
    drawn: u32,
    checked: [usize; 3],
    playing: bool,
    /// Pressed since the last picture.
    orders: RefCell<Vec<Order>>,
    edits: RefCell<Vec<Edit>>,
    /// The words in another language were asked for: "" for the original.
    language: RefCell<Option<String>>,
    original_large: bool,
    /// For a picture of a line: its look, and how many lines.
    look: usize,
    lines: usize,
    /// In a build with the network: the song of the open list to play, and how loud.
    start: Option<usize>,
    volume: Option<f32>,
    /// When to close the window, as with its button.
    close: Option<f32>,
    /// What to press, and after how many seconds.
    then: Vec<(f32, Command)>,
    scroll: bool,
    longest: f32,
    seconds: Option<f64>,
    shot: Option<PathBuf>,
    /// Where the pictures of a film go, and how many are there.
    film: Option<PathBuf>,
    filmed: u32,
    /// Seconds until that.
    after: f32,
    /// Points down the page.
    down: Option<f32>,
    started: Option<Instant>,
    measure: Option<Measure>,
    done: bool,
}

struct Measure {
    size: [u32; 2],
    from: Instant,
    cpu: f64,
    gpu: f64,
    last: Option<Instant>,
    /// Milliseconds: the work for each picture, and from one to the next.
    work: Vec<f64>,
    between: Vec<f64>,
}

impl Demo {
    pub fn from_args(args: &[String]) -> Demo {
        let mut d = Demo { size: [1240.0, 800.0], after: 0.7, ..Default::default() };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            let mut next = || it.next().cloned().unwrap_or_default();
            match a.as_str() {
                "--glass" => {
                    d.glass = Some(match next().as_str() {
                        "off" => Glass::Off,
                        "some" => Glass::Some,
                        _ => Glass::Lot,
                    })
                }
                "--theme" => d.theme = Some(next()),
                "--accent" => d.accent = Some(next()),
                "--page" => {
                    d.page = match next().as_str() {
                        "settings" => Some(Page::Settings),
                        "search" => Some(Page::Search),
                        "concerts" => Some(Page::Concerts),
                        "new" => Some(Page::New),
                        "mood" => Some(Page::Mood("Focus".into(), "Focus".into())),
                        "recent" => Some(Page::Recent),
                        "charts" => Some(Page::Charts),
                        "artist" => Some(Page::Artist("UC-Nora Vale".into())),
                        "album" => Some(Page::Album("MPRE-Low Tide".into())),
                        _ => None,
                    }
                }
                "--words" => d.words = Some(next()),
                "--id" => d.id = Some(next()),
                "--song" => d.song = next().parse().unwrap_or(0) % SONGS.len(),
                "--size" => {
                    if let Some((Ok(w), Ok(h))) = next().split_once('x').map(|(w, h)| (w.parse(), h.parse())) {
                        d.size = [w, h];
                    }
                }
                "--real" => d.real = true,
                "--data" => d.data = Some(next().into()),
                "--nobody" => (d.real, d.nobody) = (true, true),
                "--open" => d.open = next().parse().ok(),
                "--start" => d.start = next().parse().ok(),
                "--volume" => d.volume = next().parse().ok(),
                "--do" => {
                    for step in next().split(',') {
                        let mut w = step.split(':');
                        if let Some(at) = step.strip_suffix(":close").and_then(|t| t.parse().ok()) {
                            d.close = Some(at);
                            continue;
                        }
                        let (at, what, n) = (w.next().and_then(|t| t.parse().ok()), w.next(), w.next().and_then(|n| n.parse().ok()));
                        // The song that is on, for the orders that need one.
                        let edit = |e| Command::Edit(e);
                        let order = match what {
                            Some("add") => edit(Edit::Add { list: String::new(), song: Track::default() }),
                            Some("out") => edit(Edit::TakeOut { list: String::new(), song: String::new() }),
                            Some("undo") => edit(Edit::Undo(Undo::Keep(0))),
                            Some("here") => edit(Edit::AddHere(n.unwrap_or(0).to_string())),
                            Some("download") => Command::Download(n.unwrap_or(0).to_string()),
                            Some("undownload") => Command::Undownload(n.unwrap_or(0).to_string()),
                            Some("stopdownload") => Command::StopDownload(n.unwrap_or(0).to_string()),
                            Some("mix") => Command::Mix(Track::default()),
                            Some("card") => Command::PlayCard { card: card(Kind::Playlist, "", "", 0), shuffled: false },
                            Some("album") => Command::PlayCard { card: card(Kind::Album, "", "", 0), shuffled: false },
                            Some("moresongs") => Command::More(crate::pages::More::Songs),
                            Some("mixlist") => Command::MixList(String::new()),
                            Some("next") => Command::Play(Order::Next),
                            Some("previous") => Command::Play(Order::Previous),
                            Some("hear") => Command::Hear,
                            Some("hush") => Command::HearNoMore,
                            Some("toggle") => Command::Play(Order::Toggle),
                            Some("sleep") => Command::Play(Order::Sleep(Some(Sleep::In(Duration::from_secs(n.unwrap_or(600)))))),
                            Some("translate") => Command::Translate(n.and_then(|n: u64| TRANSLATED.get(n as usize)).map(|t| t.0.to_owned())),
                            Some("shuffle") => Command::Play(Order::Shuffle(true)),
                            Some("seek") => Command::Play(Order::Seek(n.unwrap_or(0) * 1000)),
                            _ => continue,
                        };
                        d.then.extend(at.map(|t| (t, order)));
                    }
                }
                "--translate" => d.language = Some(next()).into(),
                "--original-large" => d.original_large = true,
                "--menu" => d.menu = next(),
                "--picture" => {
                    let all = next();
                    let mut n = all.split(',').filter_map(|n| n.parse().ok());
                    (d.menu, d.look, d.lines) = ("picture".into(), n.next().unwrap_or(0) % 3, n.next().unwrap_or(1));
                }
                "--sheet" => {
                    d.sheet = Some(match next().as_str() {
                        "next" => Tab::Next,
                        "talk" => Tab::Talk,
                        _ => Tab::Words,
                    })
                },
                "--free" => d.free = next().parse().ok(),
                "--at" => d.at = next().parse().ok(),
                "--check" => d.check = true,
                "--flat-out" => d.flat = true,
                "--outside" => d.outside = true,
                "--buttons" => d.buttons = true,
                "--mac" => d.mac = true,
                "--large" => d.large = true,
                "--newer" => d.newer = true,
                "--hear" => d.hear = next(),
                "--speaks" => d.speaks = true,
                "--welcome" => d.welcome = true,
                "--full" => d.full = true,
                "--play" => d.playing = true,
                "--scroll" => d.scroll = true,
                "--seconds" => d.seconds = next().parse().ok(),
                "--after" => d.after = next().parse().unwrap_or(d.after),
                "--down" => d.down = next().parse().ok(),
                "--film" => d.film = Some(next().into()),
                "--shot" => d.shot = Some(next().into()),
                other => eprintln!("not known: {other}"),
            }
        }
        d
    }

    pub fn change(&self, s: &mut Settings) {
        if let Some(t) = &self.theme {
            s.theme = t.clone();
        }
        if let Some(a) = &self.accent {
            s.accent = a.clone();
        }
        if let Some(g) = self.glass {
            s.glass = g;
        }
        if self.buttons {
            s.buttons = Some(true);
        }
        s.original_large |= self.original_large;
    }

    /// In a film the time goes by its pictures.
    pub fn film_time(&self, input: &mut egui::RawInput) {
        if self.film.is_some() {
            input.time = Some(self.film_seconds());
            input.predicted_dt = 1.0 / FILM as f32;
        }
    }

    fn film_seconds(&self) -> f64 {
        self.drawn as f64 / FILM as f64
    }

    pub fn place(&self, usual: Option<Place>) -> Option<Place> {
        let outside = self.outside;
        if !self.nobody {
            return usual.map(|p| Place { folders: Folders { data: self.data.clone().unwrap_or(p.folders.data), ..p.folders }, outside, ..p });
        }
        let dir = std::env::temp_dir().join("lyrivo-nobody");
        let folders = Folders { cache: dir.join("cache"), data: dir.join("data"), config: dir.join("config") };
        Some(Place { folders, keyring: false, outside })
    }

    pub fn order(&self, o: &Order) {
        self.orders.borrow_mut().push(o.clone());
    }

    pub fn edit(&self, e: &Edit) {
        self.edits.borrow_mut().push(e.clone());
    }

    /// Playlists change places here as they do in the backend.
    fn arrange(app: &mut App) {
        for e in app.demo.edits.take() {
            let mut now = (*app.now).clone();
            let (lists, pinned) = (Arc::make_mut(&mut now.lists), Arc::make_mut(&mut now.pinned));
            match e {
                _ if app.demo.real => {}
                Edit::Place { list, to } => {
                    if let (Some(at), Some((from, _))) = (lists.iter().position(|l| l.id == list), app.now.place(&list)) {
                        let l = lists.remove(at);
                        lists.insert(at + to - from, l);
                    }
                }
                Edit::Pin { list, on } => {
                    pinned.retain(|p| *p != list);
                    if on {
                        pinned.push(list);
                    }
                    lists.sort_by_key(|l| (l.id != "ours", pinned.iter().position(|p| *p == l.id).unwrap_or(9)));
                }
                Edit::DeleteList(list) => lists.retain(|l| l.id != list),
                _ => {}
            }
            app.now = Arc::new(now);
        }
    }

    pub fn translate(&self, to: Option<&str>) {
        *self.language.borrow_mut() = Some(to.unwrap_or_default().to_owned());
    }

    /// Only what is made up here can be had; any other language does not come.
    fn turn(app: &mut App) {
        let Some(to) = app.demo.language.take().filter(|_| !app.demo.real) else { return };
        let mut deck = app.now.deck.clone();
        let count = deck.lyrics.as_ref().map_or(0, |l| l.lines.len());
        let found = TRANSLATED.iter().find(|t| t.0 == to && count == LINES.len());
        let line = |k: usize, all: &[&str; 16]| all[if k > 15 { k - 8 } else { k }].to_owned();
        deck.translating = if to.is_empty() || found.is_some() { Translating::No } else { Translating::Failed(to.clone()) };
        if deck.translating == Translating::No {
            deck.translation = found.map(|(lang, all)| Arc::new(Translation { lang: (*lang).into(), from: "en".into(), lines: (0..count).map(|k| line(k, all)).collect() }));
        }
        app.now = Arc::new(Snapshot { deck, ..(*app.now).clone() });
    }

    /// The deck as the backend would show it, with one of the made-up songs.
    fn deck(n: usize, clock: Clock, going: Going) -> Deck {
        let s = SONGS[n];
        let link = |kind: &str, name: &str| Link { name: name.into(), id: Some(format!("{kind}-{name}")) };
        let song = Track {
            id: n.to_string(),
            title: s.0.into(),
            artists: vec![link("UC", s.1)],
            album: Some(link("MPRE", s.2)),
            duration_s: Some(s.3),
            cover: Some(format!("made-up:{n}")),
            set_id: None,
            added: Default::default(),
            rating: None,
        };
        let line = |k: usize| {
            let (at, words, long) = if n == 2 { PERSIAN[k] } else { LINES[k] };
            Line { start_ms: at * 1000, end_ms: (at + long) * 1000, text: words.into(), verse: k.is_multiple_of(4) }
        };
        let lyrics = Lyrics { lines: (0..if n == 2 { PERSIAN.len() } else { LINES.len() }).map(line).collect(), timed: true, from: LyricsFrom::YouTube };
        Deck {
            song: Some(Arc::new(song)),
            going,
            clock,
            length_ms: s.3 as u64 * 1000,
            lyrics: (n == 0 || n == 2).then(|| Arc::new(lyrics)),
            lyrics_read: true,
            light: Some(Arc::new(Light::of(&plain(&cover(s.4, s.5))))),
            volume: 0.7,
            ..Default::default()
        }
    }

    /// What `--do` leaves open: the song that is on, the list for one click, the last Undo.
    fn filled(app: &App, c: Command) -> Command {
        let song = app.now.deck.song.as_deref().cloned().unwrap_or_default();
        let list = app.now.add_list.as_ref().map(|a| a.id.clone()).unwrap_or_default();
        match c {
            Command::Mix(_) => Command::Mix(song),
            // The first list, or album, of the charts.
            Command::PlayCard { card, shuffled } => {
                let charts = app.now.charts.it.clone().unwrap_or_default();
                let all = if card.kind == Kind::Album { &charts.albums } else { &charts.lists };
                Command::PlayCard { card: all.first().cloned().unwrap_or(card), shuffled }
            }
            Command::Download(n) => Command::Download(n.parse().ok().and_then(|n: usize| app.now.lists.get(n)).map(|l| l.id.clone()).unwrap_or_default()),
            Command::Undownload(n) => Command::Undownload(n.parse().ok().and_then(|n: usize| app.now.lists.get(n)).map(|l| l.id.clone()).unwrap_or_default()),
            Command::StopDownload(n) => Command::StopDownload(n.parse().ok().and_then(|n: usize| app.now.lists.get(n)).map(|l| l.id.clone()).unwrap_or_default()),
            Command::MixList(_) => Command::MixList(app.now.lists.last().map(|l| l.id.clone()).unwrap_or_default()),
            Command::Edit(Edit::Add { .. }) => Command::Edit(Edit::Add { list, song }),
            Command::Edit(Edit::TakeOut { .. }) => Command::Edit(Edit::TakeOut { list, song: song.id }),
            Command::Edit(Edit::AddHere(n)) => {
                let list = n.parse().ok().and_then(|n: usize| app.now.lists.get(n));
                Command::Edit(Edit::AddHere(list.map(|l| l.id.clone()).unwrap_or_default()))
            }
            Command::Edit(Edit::Undo(u)) => Command::Edit(Edit::Undo(app.now.news.as_ref().and_then(|n| n.undo.clone()).unwrap_or(u))),
            other => other,
        }
    }

    fn obey(app: &mut App) {
        let orders = std::mem::take(&mut *app.demo.orders.borrow_mut());
        if orders.is_empty() || app.demo.real {
            return;
        }
        let mut deck = app.now.deck.clone();
        let clock = |ms: u64, going: Going| if going == Going::Yes { Clock::Runs(ms, Instant::now()) } else { Clock::Still(ms) };
        for o in orders {
            let ms = deck.clock.ms();
            match o {
                Order::Toggle => {
                    deck.going = if deck.going == Going::Yes { Going::Not } else { Going::Yes };
                    deck.clock = clock(ms, deck.going);
                }
                Order::Seek(ms) => deck.clock = clock(ms, deck.going),
                Order::Next | Order::Previous => {
                    let by = if o == Order::Next { 1 } else { SONGS.len() - 1 };
                    app.demo.song = (app.demo.song + by) % SONGS.len();
                    deck = Deck { volume: deck.volume, ..Self::deck(app.demo.song, clock(0, deck.going), deck.going) };
                }
                Order::Shuffle(on) => deck.shuffled = on,
                Order::Repeat(r) => deck.repeat = r,
                Order::Volume(v) => deck.volume = v,
                Order::Sleep(s) => {
                    deck.stops = s.map(|s| match s {
                        Sleep::In(d) => Stops::At(Instant::now() + d),
                        Sleep::AfterSong => Stops::AfterSong,
                    })
                }
                // These come from pages the demo does not have.
                Order::Play { .. } | Order::Alone(_) | Order::Follow { .. } | Order::Mix(_) | Order::Jump(_) | Order::Rest { .. } | Order::After(_) => {}
            }
        }
        app.now = Arc::new(Snapshot { deck, ..(*app.now).clone() });
    }

    /// Two playlists of the made-up songs, the first one shared and with the songs' days.
    fn lists() -> Snapshot {
        let who = |name: &str| Some(Arc::new(Person { id: name.into(), name: name.into(), picture: None }));
        let song = |k: usize| {
            let song = Self::deck(k % SONGS.len(), Clock::default(), Going::Not).song.expect("the demo's deck has a song");
            let at = Some(1_798_400_000 - k as u64 * 90_000);
            Track { added: Added { at, by: who(if k % 4 == 1 { "Sam" } else { "Robin" }) }, ..(*song).clone() }
        };
        let list = |id: &str, title: &str| Playlist {
            id: id.into(),
            title: title.into(),
            subtitle: "24 songs".into(),
            cover: Some(format!("made-up:{}", id.len() % SONGS.len())),
            own: true,
            adds: true,
        };
        let tracks: Vec<Track> = (0..24).map(song).collect();
        let songs = Songs { title: "Ours".into(), cover: None, total: Some(24), tracks: Arc::new(tracks), reading: Reading::No };
        let ids = ["0", "2", "4"].map(str::to_owned).into();
        Snapshot {
            who: Who::Someone(model::Account { name: "Robin Hale".into(), premium: true, ..Default::default() }),
            accounts: crate::accounts::Accounts {
                now: String::new(),
                all: [("", "Robin", true), ("2", "Sam", false)]
                    .map(|(id, name, premium)| crate::accounts::Known {
                        id: id.into(),
                        account: model::Account { name: name.into(), premium, handle: format!("@{}", name.to_lowercase()), picture: None },
                    })
                    .into(),
            },
            lists: vec![list("ours", "Ours"), list("quiet", "Quiet"), list("road", "For the road"), list("favorites", "Favorites"), Playlist { own: false, ..list("rain", "Coffee and Rain") }].into(),
            people: Arc::new([("ours".to_owned(), vec!["Robin Hale".to_owned(), "Sam Rivers".into()])].into()),
            pinned: vec!["quiet".to_owned(), "road".into()].into(),
            room: Some(crate::keeping::Room { most_mb: 1_000, saver: false, songs: 84, bytes: 512_000_000, loaded: 33, loaded_bytes: 290_000_000, warn: true }),
            songs: [("rain".to_owned(), Songs { title: "Coffee and Rain".into(), ..songs.clone() }), ("ours".to_owned(), songs)].into(),
            add_list: Some(AddList { id: "ours".into(), title: "Ours".into(), songs: Arc::new(ids) }),
            downloads: Arc::new([("ours", 9, State::Coming), ("quiet", 24, State::Here), ("rain", 15, State::Enough), ("road", 0, State::Large("Your downloads would take about 21.3 GB. That is more than 10 GB.".into()))].map(|(l, here, state)| (l.to_owned(), Download { here, all: 24, state })).into()),
            comments: Self::comments().into(),
            ratings: Arc::new([("0".to_owned(), Rating::Like)].into()),
            home: Self::home(&song).into(),
            charts: Sheet { it: Some(Self::charts().into()), reading: Reading::No },
            artists: [("UC-Nora Vale".to_owned(), Sheet { it: Some(Self::artist(&song).into()), reading: Reading::No })].into(),
            albums: [("MPRE-Low Tide".to_owned(), Sheet { it: Some(Self::album(&song).into()), reading: Reading::No })].into(),
            concerts: Self::concerts().into(),
            releases: lyrivo_core::releases::Releases {
                yours: SONGS.iter().enumerate().map(|(k, s)| card(Kind::Album, s.2, &format!("Single • {}", s.1), k)).collect(),
                others: SONGS.iter().enumerate().rev().map(|(k, s)| card(Kind::Album, s.2, &format!("Album • {}", s.1), k)).collect(),
                songs: Arc::new((0..SONGS.len()).map(song).collect()),
                reading: Reading::No,
            }
            .into(),
            moods: Sheet { it: Some(Self::moods().into()), reading: Reading::No },
            mood: [("Focus".to_owned(), Sheet { it: Some(Self::home(&song).shelves.into()), reading: Reading::No })].into(),
            credits: [("0".to_owned(), Sheet { it: Some(Self::credits().into()), reading: Reading::No })].into(),
            tours: [("UC-Nora Vale".to_owned(), Self::tour(0, 7))].into(),
            near: Some(lyrivo_core::concerts::Near { place: "Tampa, FL".into(), at: Some((27.95, -82.46)), ..Default::default() }.into()),
            look: Look {
                words: "nora".into(),
                own: Arc::new(crate::pages::matching((0..SONGS.len()).map(song).collect(), "nora")),
                asked: "nora".into(),
                found: Sheet {
                    it: Some(Arc::new(Found {
                        best: Some(card(Kind::Artist, "Nora Vale", "1.2M listeners each month", 0)),
                        songs: (0..6).map(song).collect(),
                        videos: (2..5).map(song).collect(),
                        albums: vec![card(Kind::Album, "Low Tide", "Nora Vale", 0)],
                        ..Default::default()
                    })),
                    reading: Reading::No,
                },
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn moods() -> Vec<model::MoodGroup> {
        const MOOD: [[u8; 3]; 7] = [[0xff, 0x8d, 0x40], [0x33, 0x7d, 0xff], [0xcc, 0, 0], [0x7b, 0x3e, 0xdb], [0xa4, 0xc5, 0xff], [0xff, 0xc2, 0], [0, 0xa5, 0x13]];
        [("Playlists for you", "Focus, Chill, Commute, Sleep"), ("Playlists for a mood", "Energize, Feel good, Focus, Party, Romance, Sad, Workout"), ("Playlists by genre", "Classical, Folk & acoustic, Jazz, Metal, Pop, Rock")]
            .map(|(title, names)| model::MoodGroup { title: title.into(), all: names.split(", ").map(|n| model::Mood { id: n.into(), name: n.into(), color: MOOD[n.len() % MOOD.len()] }).collect() })
            .into()
    }

    fn credits() -> Vec<model::Credit> {
        [("Performed by", "Nora Vale"), ("Written by", "Nora Vale, Sam Rivers, Mira Sol, Robin Hale, Hana Reed"), ("Produced by", "Hana Reed"), ("Source", "Tall Pines Records")]
            .map(|(what, names)| model::Credit { what: what.into(), names: names.into() })
            .into()
    }

    /// Under the first song: short and long, from the right, with pictures, one with answers.
    fn comments() -> Comments {
        let c = |id: &str, by: &str, when: &str, text: &str, likes: &str| Comment {
            id: id.into(),
            by: by.into(),
            face: Some(format!("made-up:{}", id.len() % SONGS.len())),
            when: when.into(),
            text: text.into(),
            likes: likes.into(),
            ..Default::default()
        };
        let long = "I heard this for the first time on a night bus, somewhere between two towns I never learned the names of. The driver had the radio on low and nobody was talking.\n\n".repeat(4);
        let all = vec![
            Comment { loved: true, count: "3".into(), answers: Some("T".into()), ..c("a", "@tidewatcher", "2 years ago", "The line about the reeds gets me every single time ❤️", "1.2K") },
            Comment { artist: true, ..c("bb", "@noravale", "2 years ago", "Written in one evening, on a kitchen table. Thank you for listening 🌊", "4.8K") },
            c("ccc", "@baran", "3 months ago", "این آهنگ من را یاد خانه‌ی مادربزرگم می‌اندازد. هر شب گوش می‌دهم 🌙", "87"),
            c("dddd", "@longwayhome", "1 year ago", &long, "215"),
            c("eeeee", "@kiko", "5 days ago", "🍒😍🍒", ""),
            c("f", "@someone-with-a-very-long-name-indeed-0815", "1 hour ago", "Second verse. That's all.", "3"),
        ];
        let answers = Answers {
            all: Arc::new(vec![c("g", "@harbor", "1 year ago", "@tidewatcher and then the ink runs blue", "12"), Comment { artist: true, ..c("hh", "@noravale", "1 year ago", "That one is true, by the way", "340") }]),
            next: Some("T".into()),
            ..Default::default()
        };
        Comments { song: "0".into(), count: Some("1,204".into()), all: all.into(), answers: [("a".to_owned(), answers)].into(), ..Default::default() }
    }

    /// So many concerts of one of the artists.
    fn tour(k: usize, many: usize) -> Arc<Tour> {
        const PLACES: [(&str, &str, Option<u32>); 9] = [
            ("Tampa, FL", "The Orange Room", Some(4)),
            ("Oslo, Norway", "Harbor Hall", Some(4800)),
            ("New York", "Pier Nine", Some(1005)),
            ("Montréal, QC, Canada", "Théâtre des Quais", Some(1310)),
            ("Orlando, FL", "Lakeside Amphitheater at the Old Citrus Exchange", Some(78)),
            ("Ciudad de México, CDMX, Mexico", "Foro del Agua", Some(1180)),
            ("Berlin, Germany", "Alte Werft", Some(4900)),
            ("Denver, CO", "Granite Theater", Some(1510)),
            ("Zürich, Switzerland", "Halle am See", Some(4860)),
        ];
        let from = chrono::NaiveDate::from_ymd_opt(2027, 1, 14).unwrap_or_default();
        let one = |n: usize| {
            let (city, venue, miles) = PLACES[(n + k) % PLACES.len()];
            let sellers: &[&str] = if n % 4 == 1 { &["Ticketmaster", "Eventim", "See Tickets"] } else { &["Ticketmaster"] };
            demo::concert(from + chrono::Days::new((n * 9 + k * 5) as u64), if n.is_multiple_of(3) { "7:30 PM" } else { "8:00 PM" }, city, venue, sellers, miles)
        };
        let act = Act { id: Some(format!("UC-{}", SONGS[k].1)), name: SONGS[k].1.into(), picture: Some(format!("made-up:{k}")), song: None };
        Arc::new(demo::tour(act, (0..many).map(one).collect(), many >= 21))
    }

    fn concerts() -> Concerts {
        let near = |k| {
            let mut t = (*Self::tour(k, 9)).clone();
            t.all.retain(|c| c.near);
            Arc::new(t)
        };
        Concerts {
            followed: Part { tours: vec![Self::tour(0, 7), Self::tour(2, 1)], quiet: vec!["Tall Pines".into()] },
            heard: Part { tours: vec![Self::tour(3, 21)], quiet: ["Hana Reed", "Calm Keys", "Ode & Ember"].map(str::to_owned).into() },
            others: Part { tours: vec![near(1), near(5)], quiet: vec![] },
            follows: Some(3),
            ..Default::default()
        }
    }

    fn home(song: &dyn Fn(usize) -> Track) -> Home {
        let mix = |k: usize| Mix { song: song(k), songs: (0..SONGS.len()).map(|n| song(k + n)).collect() };
        let shelf = |title: &str, names: &[&str]| Shelf {
            title: title.into(),
            cards: names.iter().enumerate().map(|(k, n)| card(Kind::Playlist, n, "Nora Vale, Mira Sol and more", k + 1)).collect(),
        };
        Home {
            loved: vec![mix(3), mix(1), mix(2)],
            recent: Arc::new((0..SONGS.len()).map(song).collect()),
            albums: SONGS.iter().enumerate().map(|(k, s)| card(Kind::Album, s.2, s.1, k)).collect(),
            shelves: vec![
                shelf("Made for you", &["Discover Mix", "Replay Mix", "New Release Mix"]),
                shelf("From the community", &["뉴사피", "broken heart", "background"]),
                shelf("Mindful instrumentals", &["Deep Chill", "Ambient Focus", "Epic Film Scores"]),
                shelf("Slow mornings", &["Mellow Indie", "Quiet Strings", "Coffee and Rain", "Sunday Folk", "Late Breakfast", "Soft Focus", "Windows Open"]),
            ],
            ..Default::default()
        }
        .arranged()
    }

    fn charts() -> Charts {
        let names = ["Top 100 Songs", "Trending 20", "Top 100 Music Videos", "Top 50 Jazz", "Top 50 Rock", "Top 50 Pop", "Top 50 Metal"];
        let country = |code: &str, name: &str| Country { code: code.into(), name: name.into() };
        Charts {
            country: "Germany".into(),
            countries: vec![country("AR", "Argentina"), country("DE", "Germany"), country("ZZ", "Global"), country("TR", "Turkey")],
            lists: names.iter().enumerate().map(|(k, n)| card(Kind::Playlist, n, "YouTube Charts", k)).collect(),
            albums: vec![],
            artists: SONGS.iter().enumerate().map(|(k, s)| card(Kind::Artist, s.1, "2.4M subscribers", k)).collect(),
        }
    }

    fn artist(song: &dyn Fn(usize) -> Track) -> Artist {
        let albums = ["Low Tide", "Harbor Days", "First Light"].iter().enumerate().map(|(k, n)| card(Kind::Album, n, &(2026 - 2 * k).to_string(), k)).collect();
        let similar = SONGS.iter().enumerate().skip(1).map(|(k, s)| card(Kind::Artist, s.1, "2.4M listeners each month", k)).collect();
        Artist {
            name: "Nora Vale".into(),
            known_by: "1.2M listeners each month".into(),
            picture: Some("made-up:0".into()),
            songs: vec![song(0), song(4)],
            mix: Some("mix".into()),
            shelves: vec![Shelf { title: "Albums".into(), cards: albums }, Shelf { title: "Fans might also like".into(), cards: similar }],
            about: "Nora Vale grew up between two harbors and wrote a first record on a borrowed tape machine. Four albums later the songs are still short, quiet and mostly about leaving and coming back.".into(),
            from_wikipedia: true,
            channel: Some("channel".into()),
            ..Default::default()
        }
    }

    fn album(song: &dyn Fn(usize) -> Track) -> Album {
        let first = song(0);
        Album { title: "Low Tide".into(), about: "Album, 2026".into(), artists: first.artists.clone(), cover: first.cover.clone(), list: Some("list".into()), songs: vec![first, song(4)] }
    }

    /// macOS's three buttons, where `lights.rs` puts them there: 14 points large, 23 apart.
    fn lights(ctx: &Context) {
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("lights")));
        for (k, c) in [0xff5f57, 0xfebc2e, 0x28c840].into_iter().enumerate() {
            let [_, r, g, b] = u32::to_be_bytes(c);
            p.circle_filled(crate::app::LIGHTS + vec2(7.0 + 23.0 * k as f32, 0.0), 7.0, Color32::from_rgb(r, g, b));
        }
    }

    pub fn frame(app: &mut App, ctx: &Context) {
        if app.demo.started.is_none() {
            app.demo.started = Some(Instant::now());
            if app.demo.full {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            if let Some(p) = app.demo.page.take() {
                app.page = match (p, app.demo.id.take()) {
                    (Page::Artist(_), Some(id)) => Page::Artist(id),
                    (Page::Album(_), Some(id)) => Page::Album(id),
                    (p, _) => p,
                };
                app.back.begin();
            }
            if let Some(v) = app.demo.volume {
                app.ask(Command::Play(Order::Volume(v)));
            }
            if let Some(tab) = app.demo.sheet {
                (app.sheet.open, app.sheet.tab) = (true, tab);
                app.sheet.talked.show("a");
            }
            if !app.demo.real {
                let ms = app.demo.at.unwrap_or(88_000);
                let clock = if app.demo.playing { Clock::Runs(ms, Instant::now()) } else { Clock::Still(ms) };
                let going = if app.demo.playing { Going::Yes } else { Going::Not };
                let lists = Self::lists();
                let next = lists.home.recent.clone();
                app.now = Arc::new(Snapshot { deck: Deck { next, ..Self::deck(app.demo.song, clock, going) }, ..lists });
                if !app.demo.hear.is_empty() {
                    use lyrivo_core::hearing::{Heard, Hearing};
                    let words = app.now.look.words.clone();
                    let hearing = match app.demo.hear.as_str() {
                        "listening" => Hearing::Listening(0.4),
                        "found" => Hearing::Found(Arc::new(Heard { number: 1, title: SONGS[0].0.into(), artist: SONGS[0].1.into(), words, songs: Arc::new(app.now.deck.song.as_deref().cloned().into_iter().collect()) })),
                        "nothing" => Hearing::Nothing,
                        "speaking" => Hearing::Speaking(0.3, String::new()),
                        "spoken" => Hearing::Speaking(0.6, "Bring me to life".into()),
                        "unsaid" => Hearing::Unsaid("No words were understood. Try it again, a little closer to the microphone.".into()),
                        _ => Hearing::Failed("There is no microphone.".into()),
                    };
                    app.now = Arc::new(Snapshot { hearing, ..(*app.now).clone() });
                }
                if app.demo.speaks {
                    app.now = Arc::new(Snapshot { speaks: Some("en-US".into()), ..(*app.now).clone() });
                }
                if app.demo.newer {
                    let update = Some(lyrivo_core::updates::Update { version: "9.9.0".into(), url: String::new() });
                    app.now = Arc::new(Snapshot { update, ..(*app.now).clone() });
                }
                if app.demo.welcome {
                    app.now = Arc::new(Snapshot { who: Who::Nobody, charts: app.now.charts.clone(), ..Default::default() });
                }
                for (k, s) in SONGS.iter().enumerate() {
                    app.pictures.put(ctx, &format!("made-up:{k}"), cover(s.4, s.5));
                }
            }
        }
        let mut gone = app.demo.started.map_or(0.0, |s| s.elapsed().as_secs_f32());
        if app.demo.film.is_some() {
            gone = app.demo.filmed as f32 / FILM as f32;
            let mut now = (*app.now).clone();
            now.deck.going = Going::Yes;
            now.deck.clock = Clock::Still(app.demo.at.unwrap_or(88_000) + app.demo.filmed as u64 * 1000 / FILM as u64);
            app.now = Arc::new(now);
            ctx.request_repaint();
        }
        while let Some((_, o)) = app.demo.then.first().filter(|s| s.0 <= gone).cloned() {
            app.demo.then.remove(0);
            let o = Self::filled(app, o);
            let on = app.now.deck.song.as_ref().map_or("nothing", |s| &s.title);
            println!("{:?} on: {on}, {} songs found, news: {:?}", app.now.deck.going, app.now.look.found.it.as_ref().map_or(0, |f| f.songs.len()), app.now.news.as_ref().map(|n| &n.text));
            println!("{gone:5.1} s: {}, at {} ms", format!("{o:?}").chars().take(60).collect::<String>(), app.now.deck.clock.ms());
            app.ask(o);
        }
        if let Some(at) = app.demo.close {
            ctx.request_repaint_after(Duration::from_millis(100));
            if at <= gone {
                app.demo.close = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Some((at, _)) = app.demo.then.first() {
            ctx.request_repaint_after(Duration::from_secs_f32((at - gone).max(0.01)));
        }
        if app.demo.drawn == 8
            && let Some(to) = app.demo.free.take()
        {
            app.sheet.scrolled(to);
        }
        if app.demo.drawn == 8 && std::mem::take(&mut app.demo.large) {
            app.enlarge(Rect::from_min_size(egui::pos2(300.0, 200.0), vec2(300.0, 300.0)), 22.0, "made-up:0", SONGS[0].0, SONGS[0].1);
        }
        Self::turn(app);
        if cfg!(not(target_os = "macos")) && app.has_lights(ctx) {
            Self::lights(ctx);
        }
        if !app.demo.menu.is_empty()
            && let Some(song) = app.now.deck.song.clone()
        {
            let what = match std::mem::take(&mut app.demo.menu).as_str() {
                "volume" => Menu::Volume,
                "pick" => Menu::Pick(song),
                "details" => Menu::Details(song),
                "countries" => Menu::Countries,
                "sleep" => Menu::Sleep,
                "addlist" => Menu::AddList,
                "language" => Menu::Language,
                "keep" => Menu::Keep,
                "share" => Menu::Share(song, None),
                "picture" => {
                    app.style = crate::picture::STYLES[app.demo.look].0;
                    app.begin_picture(None);
                    app.pictured(app.demo.lines);
                    Menu::Picture
                }
                "list" => Menu::List("road".into()),
                "defaultlist" => Menu::List("ours".into()),
                "download" => Menu::Download("road".into()),
                "otherlist" => Menu::List("rain".into()),
                "delete" => Menu::DeleteList(app.now.lists[0].clone()),
                "remove" => Menu::DeleteList(app.now.lists[4].clone()),
                "forget" => Menu::Forget,
                _ => Menu::Song { song, list: app.now.lists.first().map(|l| l.id.clone()), bar: true },
            };
            let corner = ctx.content_rect().right_bottom();
            let mouse = matches!(what, Menu::List(_) | Menu::DeleteList(_) | Menu::Download(_)).then(|| Rect::from_min_size(egui::pos2(150.0, 340.0), egui::Vec2::ZERO));
            app.open_menu(what, mouse.unwrap_or(Rect::from_center_size(corner - vec2(63.0, 92.0), vec2(38.0, 38.0))));
        }
        Self::obey(app);
        Self::arrange(app);
        // The Nth song of the page, as soon as it is there.
        if let (Page::List(id), Some(n)) = (&app.page, app.demo.start)
            && let Some(songs) = app.now.songs.get(id).filter(|s| s.tracks.len() > n)
        {
            let order = Order::Play { songs: songs.tracks.clone(), at: Some(n), list: Some(id.clone()) };
            app.demo.start = None;
            app.ask(Command::Play(order));
        }
        if app.demo.scroll || app.demo.shot.is_some() {
            ctx.request_repaint();
        }
        // What a page shows can be asked for once it is known who is there.
        if !app.demo.asked && (!app.demo.real || !matches!(app.now.who, Who::Unknown) && gone > 2.0) {
            app.demo.asked = true;
            match app.demo.words.take() {
                Some(w) => app.search_for(&w),
                None => app.arrived(),
            }
        } else if !app.demo.asked {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        // The Nth playlist, as soon as there is one.
        if let Some(l) = app.demo.open.and_then(|n| app.now.lists.get(n)).cloned() {
            app.demo.open = None;
            app.go(Page::List(l.id));
        }
        app.quit |= app.demo.done;
        let Some(started) = app.demo.started else { return };
        if let Some(seconds) = app.demo.seconds.filter(|_| app.demo.film.is_none()) {
            let gone = started.elapsed();
            let end = WARM + Duration::from_secs_f64(seconds);
            if app.demo.measure.is_none() {
                if gone >= WARM {
                    app.demo.measure = Some(Measure::start());
                } else {
                    ctx.request_repaint_after(WARM - gone);
                }
            }
            if gone >= end && !app.demo.done {
                app.demo.done = true;
                if app.demo.check {
                    let [all, in_part, wrong] = app.demo.checked;
                    println!("{all} pictures, {in_part} drawn in part, at most {wrong} pixels wrong");
                }
                if let Some(m) = app.demo.measure.take() {
                    m.print();
                }
                app.quit = true;
            } else if app.demo.measure.is_some() {
                ctx.request_repaint_after(end.saturating_sub(gone));
            }
        }
    }

    /// Once, when the window has settled: time to measure what a picture costs the card.
    pub fn flat_out(&mut self) -> bool {
        self.started.is_some_and(|s| s.elapsed() > WARM) && std::mem::take(&mut self.flat)
    }

    pub fn compare(&mut self, part: &ColorImage, whole: &ColorImage, in_part: bool) {
        let off = |a: u8, b: u8| a.abs_diff(b) > 2;
        let wrong = part.pixels.iter().zip(&whole.pixels).filter(|(a, b)| off(a.r(), b.r()) || off(a.g(), b.g()) || off(a.b(), b.b()));
        let wrong = wrong.count();
        self.checked[0] += 1;
        self.checked[1] += in_part as usize;
        self.checked[2] = self.checked[2].max(wrong);
    }

    /// Up and down the page, 1500 points a second.
    pub fn scroll(&self) -> Option<f32> {
        let t = self.started?.elapsed().as_secs_f32();
        let far = (t * 1500.0) % (self.longest.max(1.0) * 2.0);
        if self.down.is_some() {
            return self.down;
        }
        self.scroll.then_some(if far > self.longest { 2.0 * self.longest - far } else { far })
    }

    pub fn scrolls(&mut self, by: f32) {
        self.longest = by.max(0.0);
    }

    pub fn painted(&mut self, painter: &egui_glow::Painter, size: [u32; 2], begun: Instant) {
        if let Some(m) = &mut self.measure {
            m.size = size;
            m.work.push(begun.elapsed().as_secs_f64() * 1000.0);
            if let Some(last) = m.last.replace(begun) {
                m.between.push((begun - last).as_secs_f64() * 1000.0);
            }
        }
        // The first pictures are still finding their sizes and lighting up, and the very
        // first one can take longer than all of `after`.
        self.drawn += 1;
        if let Some(folder) = self.film.as_ref().filter(|_| self.drawn > BEFORE) {
            if let Err(e) = save(&painter.read_screen_rgba(size), &folder.join(format!("{:04}.png", self.filmed))) {
                eprintln!("{}: {e}", folder.display());
            }
            self.filmed += 1;
            self.done = self.filmed as f64 >= self.seconds.unwrap_or(8.0) * FILM as f64;
        }
        if self.drawn > 20
            && self.started.is_some_and(|s| s.elapsed().as_secs_f32() > self.after)
            && let Some(path) = self.shot.take()
        {
            if let Err(e) = save(&painter.read_screen_rgba(size), &path) {
                eprintln!("{}: {e}", path.display());
            }
            self.done = true;
        }
    }
}

fn card(kind: Kind, title: &str, subtitle: &str, k: usize) -> Card {
    let id = match kind {
        Kind::Artist => format!("UC-{title}"),
        Kind::Album => format!("MPRE-{title}"),
        _ => title.to_owned(),
    };
    Card { kind, id, title: title.into(), subtitle: subtitle.into(), cover: Some(format!("made-up:{}", k % SONGS.len())), song: None }
}

/// The design's five invented covers.
fn cover(color: u32, shape: usize) -> ColorImage {
    let c = Color32::from_rgb((color >> 16) as u8, (color >> 8) as u8, color as u8);
    let dark = mix(Color32::from_rgb(0x11, 0x11, 0x1b), c, 0.55);
    let light = mix(Color32::WHITE, c, 0.55);
    let parts: &[(Color32, &str)] = &match shape {
        0 => [(light, "M20 62a30 30 0 1 0 60 0a30 30 0 1 0 -60 0z"), (dark, "M0 70q25-12 50 0t50 0v30H0z")],
        1 => [(dark, "M22 22h56v78h-56z"), (light, "M36 38h28v28h-28z")],
        2 => [(dark, "M0 100V60l30-30 30 30 20-18 20 20v38z"), (light, "M65 24a9 9 0 1 0 18 0a9 9 0 1 0 -18 0z")],
        3 => [(light, "M10 90a40 40 0 0 1 80 0z"), (dark, "M28 90a22 22 0 0 1 44 0z")],
        _ => [(dark, "M20 0h18v100H20zM56 0h10v100H56z"), (light, "M0 44h100v14H0z")],
    };
    icons::picture(COVER, |p| {
        p.set_transform(Affine::scale(COVER as f64 / 100.0));
        for (color, path) in std::iter::once(&(c, "M0 0h100v100H0z")).chain(parts) {
            p.set_paint(vello_cpu::peniko::Color::from_rgb8(color.r(), color.g(), color.b()));
            p.fill_path(&icons::path(path));
        }
    })
}

fn plain(img: &ColorImage) -> RgbImage {
    let bytes = img.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
    RgbImage::from_raw(img.size[0] as u32, img.size[1] as u32, bytes).expect("three bytes for each pixel")
}

fn save(img: &ColorImage, path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut e = png::Encoder::new(std::fs::File::create(path)?, img.size[0] as u32, img.size[1] as u32);
    e.set_color(png::ColorType::Rgb);
    e.write_header()?.write_image_data(&plain(img))?;
    Ok(())
}

impl Measure {
    fn start() -> Measure {
        Measure { size: [0, 0], from: Instant::now(), cpu: cpu(), gpu: gpu(), last: None, work: vec![], between: vec![] }
    }

    fn print(mut self) {
        let wall = self.from.elapsed().as_secs_f64();
        let (cpu, gpu) = (cpu() - self.cpu, gpu() - self.gpu);
        let frames = self.work.len();
        self.work.sort_by(f64::total_cmp);
        self.between.sort_by(f64::total_cmp);
        let at = |v: &[f64], q: f64| v.get(((v.len() as f64 - 1.0) * q).max(0.0) as usize).copied().unwrap_or(0.0);
        println!(
            "{}",
            serde_json::json!({
                "size": self.size,
                "seconds": wall,
                "frames": frames,
                "cpu_percent": cpu / wall * 100.0,
                "gpu_percent": gpu / wall * 100.0,
                "gpu_ms_each": gpu * 1000.0 / frames.max(1) as f64,
                "work_ms": [at(&self.work, 0.5), at(&self.work, 0.99)],
                "between_ms": [at(&self.between, 0.5), at(&self.between, 0.99), at(&self.between, 1.0)],
            })
        );
    }
}

/// Seconds of processor time this program has used, all threads together.
fn cpu() -> f64 {
    let tasks = std::fs::read_dir("/proc/self/task").into_iter().flatten().flatten();
    let ns = tasks.filter_map(|t| std::fs::read_to_string(t.path().join("schedstat")).ok()?.split(' ').next()?.parse::<f64>().ok());
    ns.sum::<f64>() / 1e9
}

/// Seconds the graphics card's render engine has worked for this program.
fn gpu() -> f64 {
    let mut seen = std::collections::HashMap::new();
    for e in std::fs::read_dir("/proc/self/fdinfo").into_iter().flatten().flatten() {
        let s = std::fs::read_to_string(e.path()).unwrap_or_default();
        let field = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().trim_end_matches(" ns").to_owned());
        if let Some((id, ns)) = field("drm-client-id:").zip(field("drm-engine-render:")) {
            seen.insert(id, ns.parse().unwrap_or(0.0));
        }
    }
    seen.values().sum::<f64>() / 1e9
}
