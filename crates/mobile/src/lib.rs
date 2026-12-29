//! The engine for the Android app. For now only the proof that it runs there: signing in with
//! the cookies of a WebView, and playing one song.

#![cfg(target_os = "android")]

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use jni::JNIEnv;
use jni::objects::{JClass, JObject, JString};
use jni::sys::jstring;
use model::Address;
use player::{Media, Player, Source};
use ytm::YouTube;

struct Engine {
    runtime: tokio::runtime::Runtime,
    yt: Arc<YouTube>,
    session: PathBuf,
    player: Mutex<Option<Player>>,
}

static ENGINE: OnceLock<Engine> = OnceLock::new();

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn engine() -> anyhow::Result<&'static Engine> {
    ENGINE.get().ok_or_else(|| anyhow::anyhow!("the engine has not started"))
}

impl Engine {
    fn start(dir: PathBuf) -> anyhow::Result<Engine> {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
        let yt = Arc::new(YouTube::new(&dir.join("cache"), &dir.join("rules"))?);
        let session = dir.join("session.json");
        let kept = std::fs::read(&session).ok().and_then(|b| serde_json::from_slice(&b).ok());
        runtime.block_on(yt.set_session(kept));
        Ok(Engine { runtime, yt, session, player: Mutex::new(None) })
    }

    /// Google replaces cookies as they are used.
    fn keep(&self) -> anyhow::Result<()> {
        if let Some(s) = self.yt.session() {
            std::fs::write(&self.session, serde_json::to_vec(&s)?)?;
        }
        Ok(())
    }

    fn play(&self, song: &str) -> anyhow::Result<String> {
        let asked = Instant::now();
        let stream = self.runtime.block_on(self.yt.stream(song))?;
        let about = format!("{}, itag {}, {} kbps, address after {:.1?}", stream.client, stream.itag, stream.bitrate / 1000, asked.elapsed());
        let (opus, loudness_db) = (stream.opus, stream.loudness_db);
        let (yt, handle) = (self.yt.clone(), self.runtime.handle().clone());
        let media = match &stream.address {
            Address::File { size, .. } => {
                let size = *size;
                Media::File { size, opus, fetch: Arc::new(move |a, b| handle.block_on(yt.bytes(&stream, a, b)).map_err(|e| format!("{e:#}"))) }
            }
            Address::Segments(all) => {
                let starts = all.iter().map(|(at, _)| *at).collect();
                Media::Segments { starts, fetch: Arc::new(move |i| handle.block_on(yt.segment(&stream, i)).map_err(|e| format!("{e:#}"))) }
            }
        };
        *lock(&self.player) = Some(Player::start(Source { media, loudness_db }, 0.6)?);
        self.keep()?;
        Ok(about)
    }

    fn status(&self) -> String {
        let player = lock(&self.player);
        let playing = player.as_ref().map_or("nothing plays".into(), |p| {
            let error = p.error().map(|e| format!(", {e}")).unwrap_or_default();
            format!("{:?} at {:.1} s, {} gaps{error}", p.state(), p.position_ms() as f64 / 1000.0, p.underruns())
        });
        // How much memory it takes now, and took at most.
        let memory = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let memory: Vec<String> = memory.lines().filter(|l| l.starts_with("VmRSS") || l.starts_with("VmHWM")).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        format!("{playing} | {}", memory.join(", "))
    }
}

/// What happened, in words, for Java.
fn answer(env: &JNIEnv, r: anyhow::Result<String>) -> jstring {
    let text = r.unwrap_or_else(|e| format!("error: {e:#}"));
    log::info!("{text}");
    env.new_string(text).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

fn words(env: &mut JNIEnv, s: &JString) -> anyhow::Result<String> {
    Ok(env.get_string(s)?.into())
}

/// `dir`: a folder of the app's own.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_start(mut env: JNIEnv, _: JClass, context: JObject, dir: JString) -> jstring {
    let start = |env: &mut JNIEnv| {
        if ENGINE.get().is_some() {
            return Ok("already started".to_owned());
        }
        android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("Lyrivo"));
        let context = env.new_global_ref(&context)?;
        // SAFETY: both pointers are Java's own; the context is kept for as long as the app
        // runs, which is what the sound system needs it for.
        unsafe { ndk_context::initialize_android_context(env.get_java_vm()?.get_java_vm_pointer().cast(), context.as_obj().as_raw().cast()) };
        std::mem::forget(context);
        let dir = words(env, &dir)?;
        let e = Engine::start(dir.into())?;
        let signed_in = e.yt.session().is_some();
        let _ = ENGINE.set(e);
        Ok(format!("started, {}", if signed_in { "with a session" } else { "nobody is signed in" }))
    };
    let r = start(&mut env);
    answer(&env, r)
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_signIn(mut env: JNIEnv, _: JClass, cookie: JString) -> jstring {
    let r = words(&mut env, &cookie).and_then(|cookie| {
        let e = engine()?;
        let a = e.runtime.block_on(e.yt.sign_in(&cookie))?;
        e.keep()?;
        Ok(format!("signed in, Premium: {}", if a.premium { "yes" } else { "no" }))
    });
    answer(&env, r)
}

/// Whether the session still works.
#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_check(env: JNIEnv, _: JClass) -> jstring {
    let check = || {
        let e = engine()?;
        let a = e.runtime.block_on(e.yt.account())?;
        e.keep()?;
        Ok(format!("the session works, Premium: {}", if a.premium { "yes" } else { "no" }))
    };
    answer(&env, check())
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_play(mut env: JNIEnv, _: JClass, song: JString) -> jstring {
    let r = words(&mut env, &song).and_then(|s| engine()?.play(&s));
    answer(&env, r)
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_stop(env: JNIEnv, _: JClass) -> jstring {
    answer(&env, engine().map(|e| {
        *lock(&e.player) = None;
        "stopped".to_owned()
    }))
}

#[unsafe(no_mangle)]
extern "system" fn Java_io_github_bardiat94_lyrivo_Engine_status(env: JNIEnv, _: JClass) -> jstring {
    answer(&env, engine().map(Engine::status))
}
