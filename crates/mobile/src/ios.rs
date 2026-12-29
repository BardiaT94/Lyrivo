//! The functions the iOS app calls (`ios/Lyrivo/Engine.h`), and what the backend needs of iOS,
//! which the app does. Text goes over as UTF-8 that ends with a zero.

use std::ffi::{CStr, CString, c_char};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::Context as _;
use lyrivo_core::backend::{Backend, Folders};
use lyrivo_core::pictures::Line;
use lyrivo_core::system::System;
use ytm::Session;

use crate::asks::Ask;
use crate::bell::News;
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
}

struct Engine {
    backend: Backend,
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
        fn free(p: *mut c_char);
    }
    // SAFETY: as above; it is not used again.
    unsafe {
        let t = text(s);
        free(s);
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
    let backend = Backend::start(folders, Arc::new(phone), Arc::new(Line::new(|_, _| ())), |_| ());
    news.ring();
    let _ = ENGINE.set(Engine { backend, news, told: Mutex::new(None) });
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
/// `s` came from `lyrivo_news` and was not given back yet.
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
