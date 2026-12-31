//! Adapted from Aeri (GPL-3.0), src/jsc.rs at 730d6a0.
//! Solves the challenges on signed-in stream addresses (`sig` and `n`) with yt-dlp's EJS
//! solver, in an embedded QuickJS. YouTube's player script is prepared once per version and
//! kept on disk as bytecode; the engine is dropped after a while to give its memory back.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rquickjs::{Context, Runtime, qjs};
use tokio::sync::oneshot;

use crate::rules::{InUse, Rules};

/// What the lib needs that QuickJS lacks; it copies plain data only.
const SHIM: &str = "globalThis.structuredClone ??= (x) => JSON.parse(JSON.stringify(x));";
const IDLE: Duration = Duration::from_secs(20);
/// YouTube has a new player version every few days.
const CHECK_EVERY: Duration = Duration::from_secs(3600);
/// Preparing a player that failed is not tried again for this long.
const FAILED_FOR: Duration = Duration::from_secs(600);
const JS_LIMIT: Duration = Duration::from_secs(60);
const STACK: usize = 64 << 20;
/// YouTube goes back and forth between two versions while it brings one out.
const KEPT: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Player {
    id: String,
    pub sts: u32,
}

/// Turns YouTube's player script into the prepared one: [`prepare_player`], or something that
/// runs it elsewhere.
pub type Prepare = Arc<dyn Fn(&str) -> anyhow::Result<String> + Send + Sync>;

/// Finds the solving functions in the player script and returns them as a script of their own.
/// It takes seconds and about 260 MB, not all of which the system gets back: a desktop app
/// does better to run it in a process of its own.
pub fn prepare_player(rules: &Path, base: &str) -> anyhow::Result<String> {
    preprocess(&Rules::load(rules), base)
}

type Solved = (Option<String>, Option<String>);

struct Job {
    path: PathBuf,
    n: Option<String>,
    sig: Option<String>,
    reply: oneshot::Sender<anyhow::Result<Solved>>,
}

#[derive(Default)]
struct State {
    player: Option<(Player, Instant)>,
    failed: Option<Instant>,
}

pub(crate) struct Solver {
    cache: PathBuf,
    rules: InUse,
    prepare: Option<Prepare>,
    /// Held while a version is checked and prepared, which is so done once for all.
    state: tokio::sync::Mutex<State>,
    worker: Mutex<Option<Sender<Job>>>,
}

impl Solver {
    pub fn new(cache: &Path, rules: InUse) -> Self {
        Self { cache: cache.to_owned(), rules, prepare: None, state: Default::default(), worker: Mutex::new(None) }
    }

    pub fn prepare_with(&mut self, f: Prepare) {
        self.prepare = Some(f);
    }

    /// Each set of rules prepares the scripts in its own way.
    fn dir(&self) -> PathBuf {
        let rules = self.rules.now();
        self.cache.join("solver").join(format!("{}-{}", rules.ejs, rules.version))
    }

    /// The rules are others now: what was prepared, or could not be, says nothing any more.
    pub async fn begin_anew(&self) {
        *self.state.lock().await = State::default();
    }

    /// The current player version, prepared.
    pub async fn player(&self, http: &reqwest::Client) -> anyhow::Result<Player> {
        let mut state = self.state.lock().await;
        if let Some((p, at)) = &state.player
            && at.elapsed() < CHECK_EVERY
        {
            return Ok(p.clone());
        }
        anyhow::ensure!(state.failed.is_none_or(|at| at.elapsed() >= FAILED_FOR), "the player script could not be prepared a moment ago");
        match self.prepare(http).await {
            Ok(p) => {
                state.player = Some((p.clone(), Instant::now()));
                state.failed = None;
                Ok(p)
            }
            Err(e) => {
                state.failed = Some(Instant::now());
                Err(e)
            }
        }
    }

    async fn prepare(&self, http: &reqwest::Client) -> anyhow::Result<Player> {
        let get = async |url: String| anyhow::Ok(http.get(url).send().await?.error_for_status()?.text().await?);
        let (dir, rules) = (self.dir(), self.rules.now());
        let page = get(rules.player_script.version_page.clone()).await?;
        let id = player_id(&page).ok_or_else(|| anyhow::anyhow!("no player version on YouTube's page"))?;
        let (js, note) = (dir.join(format!("{id}.js")), dir.join(format!("{id}.sts")));
        if let Some(sts) = std::fs::read_to_string(&note).ok().and_then(|s| s.trim().parse().ok()).filter(|_| js.exists()) {
            return Ok(Player { id, sts });
        }
        let t = Instant::now();
        let base = get(format!("https://www.youtube.com/s/player/{id}/{}", rules.player_script.path)).await?;
        let sts = signature_timestamp(&base).ok_or_else(|| anyhow::anyhow!("no signature timestamp in player {id}"))?;
        let (reply, rx) = oneshot::channel();
        let elsewhere = self.prepare.clone();
        let work = move || elsewhere.map_or_else(|| preprocess(rules, &base), |f| f(&base));
        std::thread::Builder::new().name("solver-prepare".into()).spawn(move || drop(reply.send(work())))?;
        let prepared = rx.await?.map_err(|e| e.context(format!("preparing player {id}")))?;
        write_whole(&js, prepared.as_bytes())?;
        // Last, so that a note never stands for half a script.
        write_whole(&note, sts.to_string().as_bytes())?;
        remove_old(&dir);
        log::info!("player {id} prepared in {:?}", t.elapsed());
        Ok(Player { id, sts })
    }

    pub async fn solve(&self, player: &Player, n: Option<String>, sig: Option<String>) -> anyhow::Result<Solved> {
        let path = self.dir().join(format!("{}.js", player.id));
        // Twice: the worker may have gone idle just as the first job arrived.
        for _ in 0..2 {
            let (reply, rx) = oneshot::channel();
            self.send(Job { path: path.clone(), n: n.clone(), sig: sig.clone(), reply })?;
            if let Ok(res) = rx.await {
                return res.map_err(|e| e.context(format!("solving with player {}", player.id)));
            }
        }
        anyhow::bail!("the solver stopped")
    }

    fn send(&self, mut job: Job) -> anyhow::Result<()> {
        let mut worker = self.worker.lock().unwrap();
        if let Some(tx) = worker.as_ref() {
            match tx.send(job) {
                Ok(()) => return Ok(()),
                Err(e) => job = e.0,
            }
        }
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new().name("solver".into()).spawn(move || {
            let mut loaded: Option<(PathBuf, Runtime, Context)> = None;
            loop {
                let job = match rx.recv_timeout(IDLE) {
                    Ok(job) => job,
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return,
                };
                if loaded.as_ref().is_none_or(|(p, ..)| *p != job.path) {
                    match load(&job.path) {
                        Ok((rt, ctx)) => loaded = Some((job.path, rt, ctx)),
                        Err(e) => {
                            loaded = None;
                            let _ = job.reply.send(Err(e));
                            continue;
                        }
                    }
                }
                let (_, rt, ctx) = loaded.as_ref().unwrap();
                limit(rt);
                let _ = job.reply.send(run(ctx, job.n, job.sig));
            }
        })?;
        tx.send(job).map_err(|_| anyhow::anyhow!("the solver did not start"))?;
        *worker = Some(tx);
        Ok(())
    }
}

pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Removes the files of all but the `KEPT` versions prepared last.
fn remove_old(dir: &Path) {
    let files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).collect();
    let ext = |p: &Path, e: &str| p.extension().is_some_and(|x| x == e);
    let mut notes: Vec<_> = files.iter().filter(|p| ext(p, "sts")).filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p.file_stem()?))).collect();
    notes.sort_by(|a, b| b.cmp(a));
    notes.truncate(KEPT);
    for f in files.iter().filter(|p| !ext(p, "tmp")) {
        if notes.iter().all(|(_, stem)| f.file_stem() != Some(*stem)) {
            let _ = std::fs::remove_file(f);
        }
    }
}

fn js_err(ctx: &rquickjs::Ctx, e: rquickjs::Error) -> anyhow::Error {
    if !matches!(e, rquickjs::Error::Exception) {
        return anyhow::anyhow!("js: {e}");
    }
    let ex = ctx.catch();
    let said = ex.as_exception().map(|x| x.to_string()).or_else(|| ex.as_string().and_then(|s| s.to_string().ok()));
    anyhow::anyhow!("js: {}", said.unwrap_or_else(|| "exception".into()))
}

/// Stops what `rt` runs from now on after `JS_LIMIT`.
fn limit(rt: &Runtime) {
    let end = Instant::now() + JS_LIMIT;
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() >= end)));
}

fn engine() -> anyhow::Result<(Runtime, Context)> {
    let rt = Runtime::new()?;
    rt.set_max_stack_size(STACK);
    limit(&rt);
    let ctx = Context::full(&rt)?;
    Ok((rt, ctx))
}

fn preprocess(rules: &Rules, base: &str) -> anyhow::Result<String> {
    let (_rt, ctx) = engine()?;
    ctx.with(|ctx| {
        let input = serde_json::json!({"type": "player", "player": base, "output_preprocessed": true, "requests": []});
        let src = format!(
            "{SHIM}\n{}\nfunction require(name) {{ return lib.lib[name]; }}\n{}\nJSON.stringify(jsc.default({input}))",
            rules.solver_lib, rules.solver_core
        );
        let out: String = ctx.eval(src).map_err(|e| js_err(&ctx, e))?;
        let v: serde_json::Value = serde_json::from_str(&out)?;
        v["preprocessed_player"].as_str().map(str::to_owned).ok_or_else(|| anyhow::anyhow!("the solver returned no player: {out:.200}"))
    })
}

fn load(path: &Path) -> anyhow::Result<(Runtime, Context)> {
    let t = Instant::now();
    let (rt, ctx) = engine()?;
    let kept = path.with_extension("qbc");
    let ran = std::fs::read(&kept).is_ok_and(|bc| ctx.with(|ctx| run_bytecode(&ctx, &bc)).is_ok());
    if !ran {
        let bc = compile(&std::fs::read_to_string(path)?)?;
        ctx.with(|ctx| run_bytecode(&ctx, &bc))?;
        let _ = write_whole(&kept, &bc);
    }
    log::debug!("solver loaded in {:?}", t.elapsed());
    Ok((rt, ctx))
}

/// The prepared script (a function body that fills `_result`) as bytecode that defines `_r`.
fn compile(prepared: &str) -> anyhow::Result<Vec<u8>> {
    let (_rt, ctx) = engine()?;
    // QuickJS wants a NUL after the source.
    let src = format!("var _r = {{n: null, sig: null}};\n(function (_result) {{\n{prepared}\n}})(_r);\n\0");
    // SAFETY: `src` outlives the call and ends in NUL; the value and the buffer QuickJS
    // returns are each freed once, by the context that made them.
    ctx.with(|ctx| unsafe {
        let c = ctx.as_raw().as_ptr();
        let flags = (qjs::JS_EVAL_TYPE_GLOBAL | qjs::JS_EVAL_FLAG_COMPILE_ONLY) as i32;
        let f = qjs::JS_Eval(c, src.as_ptr().cast(), (src.len() - 1) as _, c"solver.js".as_ptr(), flags);
        if qjs::JS_IsException(f) {
            return Err(js_err(&ctx, rquickjs::Error::Exception));
        }
        let mut len = 0;
        let flags = (qjs::JS_WRITE_OBJ_BYTECODE | qjs::JS_WRITE_OBJ_STRIP_SOURCE | qjs::JS_WRITE_OBJ_STRIP_DEBUG) as i32;
        let buf = qjs::JS_WriteObject(c, &mut len, f, flags);
        qjs::JS_FreeValue(c, f);
        anyhow::ensure!(!buf.is_null(), "js: no bytecode");
        let out = std::slice::from_raw_parts(buf, len as usize).to_vec();
        qjs::js_free(c, buf.cast());
        Ok(out)
    })
}

fn run_bytecode(ctx: &rquickjs::Ctx, bc: &[u8]) -> anyhow::Result<()> {
    // SAFETY: `bc` comes from `compile`, through this app's own cache folder; the evaluated
    // function is consumed by the call and its result is freed.
    unsafe {
        let c = ctx.as_raw().as_ptr();
        let f = qjs::JS_ReadObject(c, bc.as_ptr(), bc.len() as _, qjs::JS_READ_OBJ_BYTECODE as i32);
        if qjs::JS_IsException(f) {
            return Err(js_err(ctx, rquickjs::Error::Exception));
        }
        let r = qjs::JS_EvalFunction(c, f);
        if qjs::JS_IsException(r) {
            return Err(js_err(ctx, rquickjs::Error::Exception));
        }
        qjs::JS_FreeValue(c, r);
    }
    Ok(())
}

fn run(ctx: &Context, n: Option<String>, sig: Option<String>) -> anyhow::Result<Solved> {
    ctx.with(|ctx| {
        let one = |kind: &str, input: Option<String>| -> anyhow::Result<Option<String>> {
            let Some(input) = input else { return Ok(None) };
            let src = format!("_r.{kind}({})", serde_json::to_string(&input)?);
            Ok(Some(ctx.eval(src).map_err(|e| js_err(&ctx, e))?))
        };
        Ok((one("n", n)?, one("sig", sig)?))
    })
}

/// `player\/5203c085\/` in YouTube's version page.
fn player_id(page: &str) -> Option<String> {
    page.match_indices("player").find_map(|(i, _)| {
        let rest = page[i + 6..].trim_start_matches(['\\', '/']);
        let id = rest.get(..8)?;
        (id.bytes().all(|b| b.is_ascii_hexdigit()) && rest[8..].starts_with(['\\', '/'])).then(|| id.to_owned())
    })
}

fn signature_timestamp(base: &str) -> Option<u32> {
    ["signatureTimestamp", "sts"].iter().find_map(|key| {
        base.match_indices(key).find_map(|(i, _)| {
            let rest = base[i + key.len()..].trim_start().strip_prefix(':')?.trim_start();
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            (5..=8).contains(&digits.len()).then(|| digits.parse().ok()).flatten()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_version_and_its_timestamp() {
        assert_eq!(player_id(r"var a='https:\/\/www.youtube.com\/s\/player\/5203c085\/www-widgetapi.vflset'").as_deref(), Some("5203c085"));
        assert_eq!(player_id("player/nothexxx/"), None);
        assert_eq!(signature_timestamp("x={a:1,signatureTimestamp:20732,b:2}"), Some(20732));
        assert_eq!(signature_timestamp("sts:123,sts:20733"), Some(20733));
    }

    #[test]
    fn a_prepared_script_runs_from_bytecode_too() {
        let dir = std::env::temp_dir().join(format!("solver-test-{}", std::process::id()));
        let js = dir.join("aaaaaaaa.js");
        write_whole(&js, b"_result.n = x => x + 'n'; _result.sig = x => 's' + x;").unwrap();
        for _ in 0..2 {
            let (_rt, ctx) = load(&js).unwrap();
            assert_eq!(run(&ctx, Some("a\"b".into()), Some("c".into())).unwrap(), (Some("a\"bn".into()), Some("sc".into())));
        }
        assert!(js.with_extension("qbc").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
