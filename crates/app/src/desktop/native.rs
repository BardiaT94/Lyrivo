//! macOS and Windows: the icon in the menu bar or the tray, and what the system shows of the
//! song, with the media keys. Both live on the main thread, which the window's loop runs on.

use std::time::{Duration, Instant};

use souvlaki::{MediaControlEvent as Event, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use super::{ITEMS, Item, Shown};
use crate::backend::{Backend, Command, Snapshot};
use crate::deck::{Going, Order};
use crate::window::{Wake, Waker};

const JUMP_MS: u64 = 1500;

pub struct Desktop {
    tray: Option<TrayIcon>,
    items: Vec<MenuItem>,
    controls: Option<MediaControls>,
    shown: Option<Shown>,
    /// Where the song was when Now Playing was told, and whether it went on from there.
    place: (u64, Instant, bool),
    wake: Waker,
}

impl Desktop {
    /// `window`: Windows ties the media keys to one, which has to stay.
    pub fn new(b: &Backend, wake: Waker, window: Option<*mut std::ffi::c_void>) -> Desktop {
        #[cfg(target_os = "macos")]
        super::dock::hear_dock(wake.clone());
        let first = Shown::default();
        let items: Vec<MenuItem> = ITEMS.iter().enumerate().map(|(k, i)| MenuItem::with_id(k.to_string(), first.label(*i), first.enabled(*i), None)).collect();
        let tray = icon(&items).map_err(|e| log::warn!("no icon in the tray: {e:#}")).ok();
        b.set_tray(tray.is_some());
        let tell = wake.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if let Ok(k) = e.id.0.parse() {
                tell(Wake::Item(k));
            }
        })));
        // In the tray of Windows a click opens the window, and only the right button the menu.
        #[cfg(windows)]
        {
            use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
            let tell = wake.clone();
            TrayIconEvent::set_event_handler(Some(move |e| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    tell(Wake::Show(None));
                }
            }));
        }
        let config = PlatformConfig { display_name: "Lyrivo", dbus_name: "lyrivo", hwnd: window };
        let mut controls = MediaControls::new(config).map_err(|e| log::warn!("no media keys: {e:?}")).ok();
        if let Some(c) = &mut controls {
            let (b, wake) = (b.clone(), wake.clone());
            if let Err(e) = c.attach(move |e| heard(&b, &wake, e)) {
                log::warn!("no media keys: {e:?}");
            }
        }
        Desktop { tray, items, controls, shown: None, place: (0, Instant::now(), false), wake }
    }

    pub fn clicked(&self, k: usize, b: &Backend) {
        match ITEMS.get(k) {
            Some(Item::Open) => (self.wake)(Wake::Show(None)),
            Some(Item::Exit) => (self.wake)(Wake::Exit),
            Some(i) => {
                if let Some(c) = Shown::of(&b.now()).command(*i) {
                    b.send(c);
                }
            }
            None => {}
        }
    }

    pub fn update(&mut self, s: &Snapshot) {
        let new = Shown::of(s);
        let fresh = self.shown.as_ref() != Some(&new);
        if fresh {
            for (item, i) in self.items.iter().zip(ITEMS) {
                item.set_text(new.label(i));
                item.set_enabled(new.enabled(i));
            }
            if let Some(t) = &self.tray {
                let _ = t.set_tooltip(Some(new.line()));
            }
        }
        let ms = s.deck.clock.ms();
        let by_itself = self.place.0 + if self.place.2 { self.place.1.elapsed().as_millis() as u64 } else { 0 };
        if let Some(c) = &mut self.controls
            && (fresh || ms.abs_diff(by_itself) > JUMP_MS || (s.deck.going == Going::Yes) != self.place.2)
        {
            if fresh {
                let t = new.song.as_ref();
                let artists = t.map(|t| t.artist_names());
                let _ = c.set_metadata(MediaMetadata {
                    title: t.map(|t| t.title.as_str()),
                    album: t.and_then(|t| t.album.as_ref()).map(|a| a.name.as_str()),
                    artist: artists.as_deref(),
                    cover_url: t.and_then(|t| t.cover.as_deref()),
                    duration: (new.length_ms > 0).then(|| Duration::from_millis(new.length_ms)),
                });
            }
            let progress = Some(MediaPosition(Duration::from_millis(ms)));
            let _ = c.set_playback(match (&new.song, new.playing) {
                (None, _) => MediaPlayback::Stopped,
                (_, true) => MediaPlayback::Playing { progress },
                (_, false) => MediaPlayback::Paused { progress },
            });
            self.place = (ms, Instant::now(), s.deck.going == Going::Yes);
        }
        self.shown = Some(new);
    }
}

fn icon(items: &[MenuItem]) -> anyhow::Result<TrayIcon> {
    let menu = Menu::new();
    for (item, i) in items.iter().zip(ITEMS) {
        menu.append(item)?;
        if matches!(i, Item::Open | Item::Add) {
            menu.append(&PredefinedMenuItem::separator())?;
        }
    }
    let tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Lyrivo");
    // One color, as all icons up there: macOS makes it dark or light with the bar.
    #[cfg(target_os = "macos")]
    let tray = {
        const SIDE: u16 = 44;
        let pixels = crate::icons::mark(SIDE).pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
        tray.with_icon_templated(Icon::from_rgba(pixels, SIDE as u32, SIDE as u32)?)
    };
    #[cfg(windows)]
    let tray = {
        let img = image::load_from_memory(include_bytes!("../../assets/icon/32.png"))?.into_rgba8();
        let (w, h) = img.dimensions();
        tray.with_icon(Icon::from_rgba(img.into_raw(), w, h)?).with_menu_on_left_click(false)
    };
    Ok(tray.build()?)
}

fn heard(b: &Backend, wake: &Waker, e: Event) {
    let now = b.now();
    let (going, ms) = (now.deck.going != Going::Not, now.deck.clock.ms());
    let step = |d: SeekDirection, by: Duration| {
        let by = by.as_millis() as u64;
        Order::Seek(if d == SeekDirection::Forward { ms + by } else { ms.saturating_sub(by) })
    };
    let order = match e {
        Event::Play if !going => Order::Toggle,
        Event::Pause | Event::Stop if going => Order::Toggle,
        Event::Toggle => Order::Toggle,
        Event::Next => Order::Next,
        Event::Previous => Order::Previous,
        Event::Seek(d) => step(d, Duration::from_secs(10)),
        Event::SeekBy(d, by) => step(d, by),
        Event::SetPosition(p) => Order::Seek(p.0.as_millis() as u64),
        Event::SetVolume(v) => Order::Volume(v as f32),
        Event::SetShuffle(on) => Order::Shuffle(on),
        Event::Raise => return wake(Wake::Show(None)),
        Event::Quit => return wake(Wake::Exit),
        _ => return,
    };
    b.send(Command::Play(order));
}
