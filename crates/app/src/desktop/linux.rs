//! Linux: a StatusNotifierItem for the tray, and MPRIS for media keys and players' widgets,
//! both over D-Bus and on the backend's threads.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use ksni::TrayMethods as _;
use mpris_server::zbus::{self, fdo};
use mpris_server::{LoopStatus, Metadata, PlaybackRate, PlaybackStatus, PlayerInterface, Property, RootInterface, Server, Signal, Time, TrackId, Volume};
use player::queue::Repeat;
use tokio::sync::Notify;

use super::{ITEMS, Item, Shown};
use crate::backend::{Backend, Command};
use crate::deck::{Going, Order};
use crate::window::{Wake, Waker};

/// Players are found by names that begin with `org.mpris.MediaPlayer2.`.
const NAME: &str = "lyrivo";
/// The song is somewhere else than it would be by itself: somebody moved it.
const JUMP_MS: u64 = 1500;

/// Asks a Lyrivo that is running already to show its window. `false`: there is none.
#[cfg(not(feature = "demo"))]
pub fn is_running() -> bool {
    let ask = async {
        let bus = zbus::Connection::session().await?;
        let name = format!("org.mpris.MediaPlayer2.{NAME}");
        bus.call_method(Some(name.as_str()), "/org/mpris/MediaPlayer2", Some("org.mpris.MediaPlayer2"), "Raise", &()).await
    };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return false };
    // One that hangs is no reason not to start.
    rt.block_on(async { tokio::time::timeout(std::time::Duration::from_secs(2), ask).await }).is_ok_and(|r| r.is_ok())
}

/// Tells the desktop what plays, for as long as the program runs.
pub async fn run(b: Backend, changed: Arc<Notify>, wake: Waker) {
    let mut shown = Shown::of(&b.now());
    let tray = Tray { shown: shown.clone(), backend: b.clone(), wake: wake.clone() };
    let tray = match tray.spawn().await {
        Ok(t) => {
            b.set_tray(true);
            Some(t)
        }
        Err(e) => {
            log::info!("no tray here: {e}");
            None
        }
    };
    let player = Server::new(NAME, Player { backend: b.clone(), wake }).await.map_err(|e| log::warn!("no media keys: {e}")).ok();
    // Where the song was when it was last looked at, and whether it went on from there.
    let mut place = (0, Instant::now(), false);
    let mut other = Other::default();
    loop {
        changed.notified().await;
        let now = b.now();
        let new = Shown::of(&now);
        let same_song = new.song.as_ref().map(|s| &s.id) == shown.song.as_ref().map(|s| &s.id);
        if new != shown {
            if let Some(t) = &tray {
                let s = new.clone();
                t.update(move |t| t.shown = s).await;
            }
            if let Some(p) = &player {
                let all = [Property::PlaybackStatus(status(&new)), Property::Metadata(metadata(&new)), Property::CanPlay(new.song.is_some())];
                told(p.properties_changed(all).await);
            }
            shown = new;
        }
        let new = Other { volume: now.deck.volume, shuffled: now.deck.shuffled, repeat: now.deck.repeat };
        if new != other
            && let Some(p) = &player
        {
            told(p.properties_changed([Property::Volume(new.volume as f64), Property::Shuffle(new.shuffled), Property::LoopStatus(looped(new.repeat))]).await);
            other = new;
        }
        let ms = now.deck.clock.ms();
        let by_itself = place.0 + if place.2 { place.1.elapsed().as_millis() as u64 } else { 0 };
        if same_song
            && ms.abs_diff(by_itself) > JUMP_MS
            && let Some(p) = &player
        {
            told(p.emit(Signal::Seeked { position: time(ms) }).await);
        }
        place = (ms, Instant::now(), now.deck.going == Going::Yes);
    }
}

fn told(r: zbus::Result<()>) {
    if let Err(e) = r {
        log::warn!("the desktop was not told: {e}");
    }
}

#[derive(PartialEq, Default)]
struct Other {
    volume: f32,
    shuffled: bool,
    repeat: Repeat,
}

fn status(s: &Shown) -> PlaybackStatus {
    match (&s.song, s.playing) {
        (None, _) => PlaybackStatus::Stopped,
        (_, true) => PlaybackStatus::Playing,
        (_, false) => PlaybackStatus::Paused,
    }
}

fn looped(r: Repeat) -> LoopStatus {
    match r {
        Repeat::Off => LoopStatus::None,
        Repeat::All => LoopStatus::Playlist,
        Repeat::One => LoopStatus::Track,
    }
}

fn time(ms: u64) -> Time {
    Time::from_millis(ms.min(i64::MAX as u64 / 1000) as i64)
}

/// A song's id as a path: YouTube's can hold a dash, which a path may not.
fn path(id: &str) -> TrackId {
    let id: String = id.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("_{b:02x}") }).collect();
    TrackId::try_from(format!("/io/github/bardiat94/Lyrivo/song/{id}")).unwrap_or(TrackId::NO_TRACK)
}

fn metadata(s: &Shown) -> Metadata {
    let mut m = Metadata::new();
    let Some(t) = &s.song else { return m };
    m.set_trackid(Some(path(&t.id)));
    m.set_title(Some(t.title.clone()));
    m.set_artist(Some(t.artists.iter().map(|a| a.name.clone())));
    m.set_album(t.album.as_ref().map(|a| a.name.clone()));
    m.set_art_url(t.cover.clone());
    m.set_length((s.length_ms > 0).then(|| time(s.length_ms)));
    m.set_url(Some(format!("https://music.youtube.com/watch?v={}", t.id)));
    m
}

// ---- the tray

struct Tray {
    shown: Shown,
    backend: Backend,
    wake: Waker,
}

impl Tray {
    fn clicked(&self, i: Item, token: Option<String>) {
        match i {
            Item::Open => (self.wake)(Wake::Show(token)),
            Item::Exit => (self.wake)(Wake::Exit),
            _ => {
                if let Some(c) = self.shown.command(i) {
                    self.backend.send(c);
                }
            }
        }
    }
}

const SIGN: &str = "io.github.bardiat94.Lyrivo-symbolic";

/// Where programs put their icons on this system.
fn share_folders() -> Vec<PathBuf> {
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let own = set("XDG_DATA_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(set("HOME")?).join(".local/share")));
    let all = set("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    own.into_iter().chain(std::env::split_paths(&all)).collect()
}

fn installed(share: &[PathBuf]) -> bool {
    share.iter().any(|d| d.join(format!("icons/hicolor/symbolic/apps/{SIGN}.svg")).exists())
}

/// The icon as the tray wants it: four bytes for each pixel, the strength first.
fn pixels(png: &[u8]) -> Option<ksni::Icon> {
    let mut img = image::load_from_memory(png).ok()?.into_rgba8();
    img.pixels_mut().for_each(|p| p.0.rotate_right(1));
    Some(ksni::Icon { width: img.width() as i32, height: img.height() as i32, data: img.into_raw() })
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        NAME.into()
    }

    fn title(&self) -> String {
        "Lyrivo".into()
    }

    /// A sign of one color where it is installed, as bars show the others: the picture itself is
    /// only a blur there. Without it the name would lead nowhere, and the picture stands in.
    fn icon_name(&self) -> String {
        static NAMED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| installed(&share_folders()));
        if *NAMED { SIGN.into() } else { String::new() }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        const ALL: [&[u8]; 4] = [
            include_bytes!("../../assets/icon/24.png"),
            include_bytes!("../../assets/icon/32.png"),
            include_bytes!("../../assets/icon/48.png"),
            include_bytes!("../../assets/icon/64.png"),
        ];
        ALL.iter().filter_map(|p| pixels(p)).collect()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: self.shown.line(), ..Default::default() }
    }

    fn activate(&mut self, _x: i32, _y: i32, token: Option<String>) {
        self.clicked(Item::Open, token);
    }

    /// The middle button, as on other players.
    fn secondary_activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        self.clicked(Item::Play, None);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let mut all: Vec<ksni::MenuItem<Self>> = vec![];
        for i in ITEMS {
            // Two underscores: one alone would mark a letter for the keyboard.
            let label = self.shown.label(i).replace('_', "__");
            let activate = Box::new(move |t: &mut Self, token: Option<String>| t.clicked(i, token));
            all.push(ksni::menu::StandardItem { label, enabled: self.shown.enabled(i), activate, ..Default::default() }.into());
            if matches!(i, Item::Open | Item::Add) {
                all.push(ksni::MenuItem::Separator);
            }
        }
        all
    }

    /// The bar of the desktop may only be starting again.
    fn tray_unavailable(&self, _reason: ksni::Error) -> bool {
        self.backend.set_tray(false);
        true
    }

    fn tray_available(&self) {
        self.backend.set_tray(true);
    }
}

// ---- MPRIS

struct Player {
    backend: Backend,
    wake: Waker,
}

impl Player {
    fn order(&self, o: Order) {
        self.backend.send(Command::Play(o));
    }

    fn going(&self) -> bool {
        self.backend.now().deck.going != Going::Not
    }
}

impl RootInterface for Player {
    async fn raise(&self) -> fdo::Result<()> {
        (self.wake)(Wake::Show(None));
        Ok(())
    }

    async fn quit(&self) -> fdo::Result<()> {
        (self.wake)(Wake::Exit);
        Ok(())
    }

    async fn can_quit(&self) -> fdo::Result<bool> {
        Ok(true)
    }

    async fn fullscreen(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn set_fullscreen(&self, _: bool) -> zbus::Result<()> {
        Ok(())
    }

    async fn can_set_fullscreen(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn can_raise(&self) -> fdo::Result<bool> {
        Ok(true)
    }

    async fn has_track_list(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn identity(&self) -> fdo::Result<String> {
        Ok("Lyrivo".into())
    }

    async fn desktop_entry(&self) -> fdo::Result<String> {
        Ok(crate::window::APP_ID.into())
    }

    async fn supported_uri_schemes(&self) -> fdo::Result<Vec<String>> {
        Ok(vec![])
    }

    async fn supported_mime_types(&self) -> fdo::Result<Vec<String>> {
        Ok(vec![])
    }
}

impl PlayerInterface for Player {
    async fn next(&self) -> fdo::Result<()> {
        self.order(Order::Next);
        Ok(())
    }

    async fn previous(&self) -> fdo::Result<()> {
        self.order(Order::Previous);
        Ok(())
    }

    async fn pause(&self) -> fdo::Result<()> {
        if self.going() {
            self.order(Order::Toggle);
        }
        Ok(())
    }

    async fn play_pause(&self) -> fdo::Result<()> {
        self.order(Order::Toggle);
        Ok(())
    }

    async fn stop(&self) -> fdo::Result<()> {
        self.pause().await
    }

    async fn play(&self) -> fdo::Result<()> {
        if !self.going() {
            self.order(Order::Toggle);
        }
        Ok(())
    }

    async fn seek(&self, by: Time) -> fdo::Result<()> {
        let d = &self.backend.now().deck;
        let to = d.clock.ms().saturating_add_signed(by.as_millis());
        // Past the end means the next song.
        self.order(if d.length_ms > 0 && to >= d.length_ms { Order::Next } else { Order::Seek(to) });
        Ok(())
    }

    async fn set_position(&self, song: TrackId, to: Time) -> fdo::Result<()> {
        let d = &self.backend.now().deck;
        // The song may have changed since somebody looked.
        let ours = d.song.as_ref().is_some_and(|s| path(&s.id) == song);
        if ours && let Ok(ms) = u64::try_from(to.as_millis()) && ms <= d.length_ms {
            self.order(Order::Seek(ms));
        }
        Ok(())
    }

    async fn open_uri(&self, _: String) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported("Lyrivo opens no addresses".into()))
    }

    async fn playback_status(&self) -> fdo::Result<PlaybackStatus> {
        Ok(status(&Shown::of(&self.backend.now())))
    }

    async fn loop_status(&self) -> fdo::Result<LoopStatus> {
        Ok(looped(self.backend.now().deck.repeat))
    }

    async fn set_loop_status(&self, l: LoopStatus) -> zbus::Result<()> {
        self.order(Order::Repeat(match l {
            LoopStatus::None => Repeat::Off,
            LoopStatus::Playlist => Repeat::All,
            LoopStatus::Track => Repeat::One,
        }));
        Ok(())
    }

    async fn rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(1.0)
    }

    async fn set_rate(&self, _: PlaybackRate) -> zbus::Result<()> {
        Ok(())
    }

    async fn shuffle(&self) -> fdo::Result<bool> {
        Ok(self.backend.now().deck.shuffled)
    }

    async fn set_shuffle(&self, on: bool) -> zbus::Result<()> {
        self.order(Order::Shuffle(on));
        Ok(())
    }

    async fn metadata(&self) -> fdo::Result<Metadata> {
        Ok(metadata(&Shown::of(&self.backend.now())))
    }

    async fn volume(&self) -> fdo::Result<Volume> {
        Ok(self.backend.now().deck.volume as f64)
    }

    async fn set_volume(&self, v: Volume) -> zbus::Result<()> {
        self.order(Order::Volume(v as f32));
        Ok(())
    }

    async fn position(&self) -> fdo::Result<Time> {
        Ok(time(self.backend.now().deck.clock.ms()))
    }

    async fn minimum_rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(1.0)
    }

    async fn maximum_rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(1.0)
    }

    async fn can_go_next(&self) -> fdo::Result<bool> {
        Ok(true)
    }

    async fn can_go_previous(&self) -> fdo::Result<bool> {
        Ok(true)
    }

    async fn can_play(&self) -> fdo::Result<bool> {
        Ok(self.backend.now().deck.song.is_some())
    }

    async fn can_pause(&self) -> fdo::Result<bool> {
        Ok(true)
    }

    async fn can_seek(&self) -> fdo::Result<bool> {
        Ok(true)
    }

    async fn can_control(&self) -> fdo::Result<bool> {
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_songs_id_becomes_a_path_and_no_two_the_same() {
        assert_eq!(path("a-B_9").to_string(), "/io/github/bardiat94/Lyrivo/song/a_2dB_5f9");
        assert_ne!(path("a-b"), path("a_b"));
        assert_ne!(path("-"), TrackId::NO_TRACK);
    }

    #[test]
    fn the_sign_is_named_only_where_it_is_installed() {
        let dir = std::env::temp_dir().join(format!("sign-test-{}", std::process::id()));
        let share = [dir.join("one"), dir.join("two")];
        assert!(!installed(&share));
        let apps = share[1].join("icons/hicolor/symbolic/apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(apps.join(format!("{SIGN}.svg")), "").unwrap();
        assert!(installed(&share));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_icon_has_its_strength_first() {
        let i = pixels(include_bytes!("../../assets/icon/32.png")).unwrap();
        assert_eq!((i.width, i.data.len()), (32, 32 * 32 * 4));
        // The middle is full, the corner empty.
        assert_eq!((i.data[(16 * 32 + 16) * 4], i.data[0]), (255, 0));
    }
}
