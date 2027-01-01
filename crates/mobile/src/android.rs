//! The functions Kotlin calls (`Engine.kt`), and what the backend needs of Android, which
//! Kotlin does (`Host.kt`).

use std::path::Path;
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use anyhow::Context as _;
use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jbyteArray, jint, jlong, jstring};
use jni::{JNIEnv, JavaVM};
use lyrivo_core::backend::{Backend, Folders};
use lyrivo_core::pictures::{Answer, Line, step};
use lyrivo_core::system::System;
use ytm::Session;

use crate::asks::Ask;
use crate::bell::News;
use crate::looks;
use crate::pair::{self, Event, Sealed, Television};
use crate::shown::{self, Told};

struct Engine {
    backend: Backend,
    line: Arc<Line>,
    news: Arc<News>,
    /// What Kotlin was told last.
    told: Mutex<Option<Told>>,
}

static ENGINE: OnceLock<Engine> = OnceLock::new();

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Kotlin's `Host`, for calls from the backend's threads.
struct Host {
    vm: JavaVM,
    /// Found once by a thread of Java's: the others do not see the app's classes.
    class: GlobalRef,
}

impl Host {
    /// Calls a static function of `Host`. What it throws becomes an error.
    fn call<T>(&self, f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<T>) -> anyhow::Result<T> {
        let mut env = self.vm.attach_current_thread_permanently()?;
        // These threads never go back to Java, which would clean up after them.
        let r = env.with_local_frame(16, |env| -> anyhow::Result<T> {
            let class = JClass::from(env.new_local_ref(self.class.as_obj())?);
            match f(env, &class) {
                Err(jni::errors::Error::JavaException) => {
                    let thrown = env.exception_occurred()?;
                    env.exception_clear()?;
                    let text = env.call_method(&thrown, "toString", "()Ljava/lang/String;", &[])?.l()?;
                    let text: String = env.get_string(&JString::from(text))?.into();
                    anyhow::bail!("{}", text.split_once(": ").map_or(text.as_str(), |t| t.1))
                }
                r => Ok(r?),
            }
        });
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        r
    }

    fn bytes(env: &mut JNIEnv, o: JObject) -> jni::errors::Result<Option<Vec<u8>>> {
        if o.is_null() { Ok(None) } else { env.convert_byte_array(JByteArray::from(o)).map(Some) }
    }

    fn cover(&self, url: &str, side: u32, pixels: Option<&[u8]>, gone: bool) {
        let told = self.call(|env, class| {
            let url = env.new_string(url)?;
            let pixels = pixels.map_or(Ok(JObject::null()), |p| env.byte_array_from_slice(p).map(JObject::from))?;
            env.call_static_method(class, "cover", "(Ljava/lang/String;I[BZ)V", &[(&url).into(), JValue::Int(side as jint), (&pixels).into(), JValue::Bool(gone as jboolean)])?.v()
        });
        if let Err(e) = told {
            log::warn!("a cover did not reach the app: {e:#}");
        }
    }
}

struct Phone {
    host: Arc<Host>,
    news: Arc<News>,
    /// For files that are handed to the process that prepares the player script.
    cache: std::path::PathBuf,
}

impl System for Phone {
    fn ask(&self) -> anyhow::Result<Option<String>> {
        self.host.call(|env, class| {
            let s = env.call_static_method(class, "signIn", "()Ljava/lang/String;", &[])?.l()?;
            if s.is_null() { Ok(None) } else { Ok(Some(env.get_string(&JString::from(s))?.into())) }
        })
    }

    fn load(&self, id: &str) -> anyhow::Result<Option<Session>> {
        let kept = self.host.call(|env, class| {
            let id = env.new_string(id)?;
            let b = env.call_static_method(class, "load", "(Ljava/lang/String;)[B", &[(&id).into()])?.l()?;
            Host::bytes(env, b)
        })?;
        kept.map(|b| serde_json::from_slice(&b).context("the kept session is not whole")).transpose()
    }

    fn save(&self, id: &str, session: &Session) -> anyhow::Result<()> {
        let bytes = serde_json::to_vec(session)?;
        self.host.call(|env, class| {
            let (id, bytes) = (env.new_string(id)?, env.byte_array_from_slice(&bytes)?);
            env.call_static_method(class, "save", "(Ljava/lang/String;[B)V", &[(&id).into(), (&bytes).into()])?.v()
        })
    }

    fn delete(&self, id: &str) -> anyhow::Result<()> {
        self.host.call(|env, class| {
            let id = env.new_string(id)?;
            env.call_static_method(class, "delete", "(Ljava/lang/String;)V", &[(&id).into()])?.v()
        })
    }

    /// In a process of its own, as on the desktop: it takes hundreds of megabytes, which only
    /// go back when a process ends.
    fn prepare(&self, rules: &Path, base: &str) -> anyhow::Result<String> {
        let (from, to) = (self.cache.join("player.js"), self.cache.join("player.ready.js"));
        let _ = std::fs::remove_file(&to);
        std::fs::write(&from, base)?;
        let done = self.host.call(|env, class| {
            let all = [rules, &from, &to].map(|p| p.to_string_lossy().into_owned());
            let [r, f, t] = [env.new_string(&all[0])?, env.new_string(&all[1])?, env.new_string(&all[2])?];
            const S: &str = "Ljava/lang/String;";
            env.call_static_method(class, "prepare", format!("({S}{S}{S})V"), &[(&r).into(), (&f).into(), (&t).into()])?.v()
        });
        let ready = done.and_then(|()| std::fs::read_to_string(&to).context("nothing was prepared"));
        let _ = std::fs::remove_file(&from);
        let _ = std::fs::remove_file(&to);
        ready
    }

    fn metered(&self) -> bool {
        self.host.call(|env, class| env.call_static_method(class, "metered", "()Z", &[])?.z()).unwrap_or(false)
    }

    fn hear(&self) -> anyhow::Result<bool> {
        self.host.call(|env, class| env.call_static_method(class, "hear", "()Z", &[])?.z())
    }

    fn changed(&self) {
        self.news.ring();
    }
}

fn text(env: &mut JNIEnv, s: &JString) -> anyhow::Result<String> {
    Ok(env.get_string(s)?.into())
}

/// Gives `r` back to Java, or throws what went wrong.
fn answer<T>(env: &mut JNIEnv, r: anyhow::Result<T>, otherwise: T) -> T {
    r.unwrap_or_else(|e| {
        log::error!("{e:#}");
        if !env.exception_check().unwrap_or(true) {
            let _ = env.throw_new("java/lang/IllegalStateException", format!("{e:#}"));
        }
        otherwise
    })
}

fn bytes(env: &JNIEnv, b: &[u8]) -> anyhow::Result<jbyteArray> {
    Ok(env.byte_array_from_slice(b)?.into_raw())
}

fn log_here() {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("Lyrivo"));
}

/// Starts the engine once for the life of the process. `host`: the class of Kotlin's `Host`.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_start(mut env: JNIEnv, _: JClass, context: JObject, host: JClass, cache: JString, data: JString, config: JString) {
    log_here();
    let start = |env: &mut JNIEnv| -> anyhow::Result<()> {
        if ENGINE.get().is_some() {
            return Ok(());
        }
        let context = env.new_global_ref(&context)?;
        // SAFETY: both pointers are Java's own; the context is kept for as long as the app
        // runs, which is what the sound system needs it for.
        unsafe { ndk_context::initialize_android_context(env.get_java_vm()?.get_java_vm_pointer().cast(), context.as_obj().as_raw().cast()) };
        std::mem::forget(context);
        let host = Arc::new(Host { vm: env.get_java_vm()?, class: env.new_global_ref(&host)? });
        let folders = Folders { cache: text(env, &cache)?.into(), data: text(env, &data)?.into(), config: text(env, &config)?.into() };
        for d in [&folders.cache, &folders.data, &folders.config] {
            std::fs::create_dir_all(d)?;
        }
        let news = Arc::new(News::default());
        let phone = Phone { host: host.clone(), news: news.clone(), cache: folders.cache.clone() };
        let line = Arc::new(Line::new(move |(url, side), a| match a {
            Answer::Here(img) => host.cover(&url, side, Some(&looks::pixels(&img)), false),
            Answer::Failed => host.cover(&url, side, None, false),
            Answer::Dropped => host.cover(&url, side, None, true),
        }));
        let backend = Backend::start(folders, Arc::new(phone), line.clone(), |_| ());
        news.ring();
        let _ = ENGINE.set(Engine { backend, line, news, told: Mutex::new(None) });
        Ok(())
    };
    let r = start(&mut env);
    answer(&mut env, r, ());
}

/// Waits until there is something new to show, and gives it as JSON. One thread only.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_news(mut env: JNIEnv, _: JClass) -> jbyteArray {
    let r = (|| {
        let e = ENGINE.get().context("the engine has not started")?;
        loop {
            e.news.wait();
            let now = e.backend.now();
            let mut told = lock(&e.told);
            if let Some(json) = shown::news(told.as_ref(), &now)? {
                *told = Some(Told::now(now));
                return bytes(&env, &json);
            }
        }
    })();
    answer(&mut env, r, std::ptr::null_mut())
}

/// A wish of the user's, as JSON. It does not wait for what comes of it.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_ask(mut env: JNIEnv, _: JClass, json: JByteArray) {
    let r = (|| {
        let e = ENGINE.get().context("the engine has not started")?;
        let ask: Ask = serde_json::from_slice(&env.convert_byte_array(&json)?)?;
        if let Some(c) = ask.command(&e.backend.now()) {
            e.backend.send(c);
        }
        anyhow::Ok(())
    })();
    answer(&mut env, r, ());
}

/// Where the song is, in ms. Cheap enough for every picture on the screen.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_position(_: JNIEnv, _: JClass) -> jlong {
    ENGINE.get().map_or(0, |e| e.backend.now().deck.clock.ms() as jlong)
}

/// The size a cover comes in for a place so many pixels wide.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_side(_: JNIEnv, _: JClass, pixels: jint) -> jint {
    step(pixels as f32) as jint
}

/// Sends for a cover, which arrives at `Host.cover`.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_askCover(mut env: JNIEnv, _: JClass, url: JString, side: jint) {
    if let (Some(e), Ok(url)) = (ENGINE.get(), text(&mut env, &url)) {
        e.line.ask((url, side as u32));
    }
}

/// The light of the song that is on, as `looks::light` says.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_light(mut env: JNIEnv, _: JClass, theme: JString, accent: JString, glass: jint) -> jbyteArray {
    let r = (|| {
        let on = ENGINE.get().and_then(|e| e.backend.now().deck.light.clone());
        let (theme, accent) = (text(&mut env, &theme)?, text(&mut env, &accent)?);
        bytes(&env, &looks::light(on.as_deref(), &theme, &accent, glass))
    })();
    answer(&mut env, r, std::ptr::null_mut())
}

fn string(env: &mut JNIEnv, s: anyhow::Result<String>) -> jstring {
    let r = s.and_then(|s| Ok(env.new_string(s)?.into_raw()));
    answer(env, r, std::ptr::null_mut())
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_colors(mut env: JNIEnv, _: JClass, theme: JString, accent: JString) -> jstring {
    let r = (|| looks::colors(&text(&mut env, &theme)?, &text(&mut env, &accent)?))();
    string(&mut env, r)
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_themes(mut env: JNIEnv, _: JClass) -> jstring {
    string(&mut env, looks::themes())
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_languages(mut env: JNIEnv, _: JClass) -> jstring {
    string(&mut env, looks::languages())
}

/// The television's side of signing in through the phone, while its number is on the screen.
struct Waiting {
    port: u16,
    events: Arc<Mutex<Receiver<Event>>>,
}

static WAITING: Mutex<Option<Waiting>> = Mutex::new(None);
/// The phone's side, from the right number until Google's page is through.
static LINKED: Mutex<Option<Sealed>> = Mutex::new(None);

/// Begins to wait for a phone. Gives the port and the number, with a space between them.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_tvOpen(mut env: JNIEnv, _: JClass) -> jstring {
    let r = (|| {
        let tv = Television::open()?;
        let (port, first) = (tv.port()?, format!("{} {}", tv.port()?, tv.number()));
        let (to, events) = channel();
        std::thread::Builder::new().name("television".into()).spawn(move || {
            if let Err(e) = tv.serve(|e| to.send(e).is_ok()) {
                log::warn!("no sign-in through the phone: {e:#}");
            }
        })?;
        *lock(&WAITING) = Some(Waiting { port, events: Arc::new(events.into()) });
        Ok(env.new_string(first)?.into_raw())
    })();
    answer(&mut env, r, std::ptr::null_mut())
}

/// Waits for what happens next: "number 1234", "linked", "lost" or "cookie ..."; null when it is over.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_tvNext(mut env: JNIEnv, _: JClass) -> jstring {
    let events = lock(&WAITING).as_ref().map(|w| w.events.clone());
    let event = events.and_then(|e| lock(&e).recv().ok());
    let said = match event {
        None => return std::ptr::null_mut(),
        Some(Event::Number(n)) => format!("number {n}"),
        Some(Event::Linked) => "linked".into(),
        Some(Event::Lost) => "lost".into(),
        Some(Event::Cookie(c)) => format!("cookie {c}"),
    };
    let r = env.new_string(said).map(|s| s.into_raw()).map_err(Into::into);
    answer(&mut env, r, std::ptr::null_mut())
}

/// Nobody waits any more.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_tvClose(_: JNIEnv, _: JClass) {
    if let Some(w) = lock(&WAITING).take() {
        drop(w.events);
        // It waits at its door: knocking once lets it see that it is alone.
        let _ = TcpStream::connect(("127.0.0.1", w.port));
    }
}

/// On the phone: is this the number on that television? Throws why not.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_tvLink(mut env: JNIEnv, _: JClass, host: JString, port: jint, number: JString) {
    let r = (|| {
        let (host, number) = (text(&mut env, &host)?, text(&mut env, &number)?);
        *lock(&LINKED) = Some(pair::link((host.as_str(), port as u16), &number)?);
        anyhow::Ok(())
    })();
    answer(&mut env, r, ());
}

/// Hands the cookie to that television, or without one hangs up.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_tvGive(mut env: JNIEnv, _: JClass, cookie: JString) {
    let linked = lock(&LINKED).take();
    if cookie.is_null() {
        return;
    }
    let r = (|| linked.context("The television is gone")?.give(&text(&mut env, &cookie)?))();
    answer(&mut env, r, ());
}

/// Prepares YouTube's player script from one file to another. In a process of its own.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_prepare(mut env: JNIEnv, _: JClass, rules: JString, from: JString, to: JString) {
    log_here();
    let r = (|| {
        let (rules, from, to) = (text(&mut env, &rules)?, text(&mut env, &from)?, text(&mut env, &to)?);
        std::fs::write(to, ytm::prepare_player(rules.as_ref(), &std::fs::read_to_string(from)?)?)?;
        anyhow::Ok(())
    })();
    answer(&mut env, r, ());
}
