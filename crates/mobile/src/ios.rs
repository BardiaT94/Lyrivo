//! The functions the iOS app calls (`ios/Lyrivo/Engine.h`), and what the backend needs of iOS,
//! which the app does. Text goes over as UTF-8 that ends with a zero.

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::Context as _;
use lyrivo_core::backend::{Backend, Folders};
use lyrivo_core::pictures::{Answer, Line, step};
use lyrivo_core::system::System;
use ytm::Session;

use crate::asks::Ask;
use crate::bell::News;
use crate::looks;
use crate::shown::{self, Told};

/// What the app does for the engine, on any thread. The first two may wait.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Host {
    /// Google's page; the cookie, or null when somebody closed it. Made with `strdup`.
    sign_in: extern "C" fn() -> *mut c_char,
    /// The session kept by this name, or null. Made with `strdup`.
    load: extern "C" fn(id: *const c_char) -> *mut c_char,
    save: extern "C" fn(id: *const c_char, session: *const c_char) -> bool,
    remove: extern "C" fn(id: *const c_char),
    log: extern "C" fn(line: *const c_char),
    /// Whether this internet is paid by what goes through it.
    metered: extern "C" fn() -> bool,
    /// Before the microphone opens: whether it may. It may wait for somebody's answer.
    hear: extern "C" fn() -> bool,
    /// The microphone is closed again.
    heard: extern "C" fn(),
    /// A cover that was asked for: `length` bytes, four a pixel, only for as long as the call;
    /// null when it did not come. `gone`: its turn never came.
    cover: extern "C" fn(url: *const c_char, side: u32, pixels: *const u8, length: usize, gone: bool),
}

struct Engine {
    backend: Backend,
    line: Arc<Line>,
    news: Arc<News>,
    /// What the app was told last.
    told: Mutex<Option<Told>>,
}

static ENGINE: OnceLock<Engine> = OnceLock::new();
static LOG: OnceLock<Host> = OnceLock::new();

struct Log;

impl log::Log for Log {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info
    }

    fn log(&self, r: &log::Record) {
        if let Some(h) = LOG.get().filter(|_| self.enabled(r.metadata())) {
            (h.log)(c(&format!("{} {}: {}", r.level(), r.target(), r.args())).as_ptr());
        }
    }

    fn flush(&self) {}
}

/// Without the zeros that would end it early.
fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// # Safety
/// `s` is null, or text that ends with a zero.
unsafe fn text(s: *const c_char) -> Option<String> {
    // SAFETY: as above.
    (!s.is_null()).then(|| unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned())
}

/// Takes over what the app made with `strdup`.
///
/// # Safety
/// `s` is null or came from `strdup`, and nobody else has it.
unsafe fn taken(s: *mut c_char) -> Option<String> {
    unsafe extern "C" {
        fn free(p: *mut c_void);
    }
    // SAFETY: as above; it is not used again.
    unsafe {
        let t = text(s);
        free(s.cast());
        t
    }
}

struct Phone {
    host: Host,
    news: Arc<News>,
}

impl System for Phone {
    fn ask(&self) -> anyhow::Result<Option<String>> {
        // SAFETY: the header asks for `strdup`.
        Ok(unsafe { taken((self.host.sign_in)()) })
    }

    fn load(&self, id: &str) -> anyhow::Result<Option<Session>> {
        // SAFETY: the header asks for `strdup`.
        let kept = unsafe { taken((self.host.load)(c(id).as_ptr())) };
        kept.map(|t| serde_json::from_str(&t).context("the kept session is not whole")).transpose()
    }

    fn save(&self, id: &str, session: &Session) -> anyhow::Result<()> {
        let done = (self.host.save)(c(id).as_ptr(), c(&serde_json::to_string(session)?).as_ptr());
        anyhow::ensure!(done, "the keychain did not take the session");
        Ok(())
    }

    fn delete(&self, id: &str) -> anyhow::Result<()> {
        (self.host.remove)(c(id).as_ptr());
        Ok(())
    }

    fn metered(&self) -> bool {
        (self.host.metered)()
    }

    fn hear(&self) -> anyhow::Result<bool> {
        Ok((self.host.hear)())
    }

    fn heard(&self) {
        (self.host.heard)();
    }

    fn changed(&self) {
        self.news.ring();
    }
}

/// Starts the engine, once for the life of the process.
///
/// # Safety
/// The three folders are text that ends with a zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lyrivo_start(cache: *const c_char, data: *const c_char, config: *const c_char, host: Host) {
    if ENGINE.get().is_some() {
        return;
    }
    let _ = LOG.set(host);
    if log::set_logger(&Log).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    // SAFETY: as above.
    let folder = |p| PathBuf::from(unsafe { text(p) }.unwrap_or_default());
    let folders = Folders { cache: folder(cache), data: folder(data), config: folder(config) };
    for d in [&folders.cache, &folders.data, &folders.config] {
        if let Err(e) = std::fs::create_dir_all(d) {
            log::error!("a folder cannot be made: {e}");
        }
    }
    let news = Arc::new(News::default());
    let phone = Phone { host, news: news.clone() };
    let line = Arc::new(Line::new(move |(url, side), a| {
        let (pixels, gone) = match a {
            Answer::Here(img) => (Some(looks::pixels(&img)), false),
            Answer::Failed => (None, false),
            Answer::Dropped => (None, true),
        };
        let (at, length) = pixels.as_ref().map_or((std::ptr::null(), 0), |p| (p.as_ptr(), p.len()));
        (host.cover)(c(&url).as_ptr(), side, at, length, gone);
    }));
    let backend = Backend::start(folders, Arc::new(phone), line.clone(), |_| ());
    news.ring();
    let _ = ENGINE.set(Engine { backend, line, news, told: Mutex::new(None) });
}

/// Waits until there is something new to show, and gives it as JSON, which goes back to
/// `lyrivo_free`. One thread only.
#[unsafe(no_mangle)]
pub extern "C" fn lyrivo_news() -> *mut c_char {
    let Some(e) = ENGINE.get() else { return std::ptr::null_mut() };
    loop {
        e.news.wait();
        let now = e.backend.now();
        let mut told = e.told.lock().unwrap_or_else(|e| e.into_inner());
        match shown::news(told.as_ref(), &now) {
            Ok(Some(json)) => {
                *told = Some(Told::now(now));
                return c(&String::from_utf8_lossy(&json)).into_raw();
            }
            Ok(None) => {}
            Err(e) => log::error!("news that cannot be written: {e}"),
        }
    }
}

/// # Safety
/// `s` came from one of these functions and was not given back yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lyrivo_free(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: as above.
        drop(unsafe { CString::from_raw(s) });
    }
}

/// A wish of the user's, as JSON. It does not wait for what comes of it.
///
/// # Safety
/// `json` is text that ends with a zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lyrivo_ask(json: *const c_char) {
    // SAFETY: as above.
    let (Some(e), Some(json)) = (ENGINE.get(), unsafe { text(json) }) else { return };
    match serde_json::from_str::<Ask>(&json) {
        Ok(ask) => {
            if let Some(c) = ask.command(&e.backend.now()) {
                e.backend.send(c);
            }
        }
        Err(e) => log::error!("a wish that cannot be read: {e}"),
    }
}

/// Where the song is, in ms.
#[unsafe(no_mangle)]
pub extern "C" fn lyrivo_position() -> u64 {
    ENGINE.get().map_or(0, |e| e.backend.now().deck.clock.ms())
}

/// The size a cover comes in for a place so many pixels wide.
#[unsafe(no_mangle)]
pub extern "C" fn lyrivo_side(pixels: u32) -> u32 {
    step(pixels as f32) as u32
}

/// Sends for a cover, which arrives at the host's `cover`.
///
/// # Safety
/// `url` is text that ends with a zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lyrivo_ask_cover(url: *const c_char, side: u32) {
    // SAFETY: as above.
    if let (Some(e), Some(url)) = (ENGINE.get(), unsafe { text(url) }) {
        e.line.ask((url, side));
    }
}

/// Writes the light of the song that is on to `to`, as `looks::light` says. It gives how many
/// bytes there are; when that is more than `room`, nothing was written.
///
/// # Safety
/// The first two are text that ends with a zero; `to` has `room` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lyrivo_light(theme: *const c_char, accent: *const c_char, glass: i32, to: *mut u8, room: usize) -> usize {
    // SAFETY: as above.
    let (theme, accent) = unsafe { (text(theme), text(accent)) };
    let on = ENGINE.get().and_then(|e| e.backend.now().deck.light.clone());
    let px = looks::light(on.as_deref(), &theme.unwrap_or_default(), &accent.unwrap_or_default(), glass);
    if px.len() <= room {
        // SAFETY: `to` has room for them, and is nobody else's.
        unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), to, px.len()) };
    }
    px.len()
}

/// Text that goes back to `lyrivo_free`.
fn given(s: anyhow::Result<String>) -> *mut c_char {
    s.map_or_else(
        |e| {
            log::error!("{e:#}");
            std::ptr::null_mut()
        },
        |s| c(&s).into_raw(),
    )
}

/// # Safety
/// Both are text that ends with a zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lyrivo_colors(theme: *const c_char, accent: *const c_char) -> *mut c_char {
    // SAFETY: as above.
    let (theme, accent) = unsafe { (text(theme), text(accent)) };
    given(looks::colors(&theme.unwrap_or_default(), &accent.unwrap_or_default()))
}

#[unsafe(no_mangle)]
pub extern "C" fn lyrivo_themes() -> *mut c_char {
    given(looks::themes())
}

#[unsafe(no_mangle)]
pub extern "C" fn lyrivo_languages() -> *mut c_char {
    given(looks::languages())
}
