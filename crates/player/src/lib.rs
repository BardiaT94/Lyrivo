//! Plays a song's file. It knows neither YouTube nor a UI: the file comes through a function.
//!
//! One thread decodes into a queue of about two seconds; the sound card's callback only
//! copies out of it. A busy computer therefore has two seconds to catch up before the
//! sound would stop.

mod buffer;
mod decode;
mod ear;
pub mod queue;
mod resample;
mod segments;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, Producer, RingBuffer};

pub use buffer::blocks;
pub use ear::Ear;
use buffer::{Blocks, Reader};
use decode::{Decode, FileDecoder};
use resample::Resampler;
use segments::SegmentDecoder;

const QUEUE_SECONDS: usize = 2;
/// How often the decoder looks whether the queue has room.
const TICK: Duration = Duration::from_millis(200);
/// How often it looks whether the last sound has been heard.
const TICK_AT_THE_END: Duration = Duration::from_millis(10);

/// Fetches bytes `from..=to` of a file. It may block.
pub type FetchRange = Arc<dyn Fn(u64, u64) -> Result<Vec<u8>, String> + Send + Sync>;
/// Fetches a whole segment by its number. It may block.
pub type FetchSegment = Arc<dyn Fn(usize) -> Result<Vec<u8>, String> + Send + Sync>;

pub enum Media {
    /// Opus in WebM, or else AAC in MP4.
    File { size: u64, opus: bool, fetch: FetchRange },
    /// AAC in files of a few seconds, with each one's start in ms.
    Segments { starts: Vec<u64>, fetch: FetchSegment },
}

pub struct Source {
    pub media: Media,
    /// dB above the usual loudness: such a song is turned down by that much.
    pub loudness_db: Option<f32>,
    /// How many ms are fetched before they are heard; `None` for all of the song at once.
    /// What nobody listens to is then not fetched either.
    pub ahead_ms: Option<u64>,
    pub length_ms: u64,
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    Loading,
    /// Waiting for `resume`, with its first seconds ready.
    Ready,
    Playing,
    Paused,
    Ended,
    Failed,
}

/// Told of every new state, on the player's own threads.
pub type OnChange = Arc<dyn Fn(State) + Send + Sync>;

enum Command {
    Pause,
    Resume,
    Seek(u64),
}

struct Shared {
    state: AtomicU8,
    volume: AtomicU32,
    /// Where the sound is, in ms.
    position: AtomicU64,
    /// Times the queue was empty while the song went on.
    underruns: AtomicU32,
    decoded_all: AtomicBool,
    first_sound: Mutex<Option<Instant>>,
    error: Mutex<Option<String>>,
    on_change: OnChange,
}

impl Shared {
    fn set(&self, s: State) {
        if self.state.swap(s as u8, Relaxed) != s as u8 {
            (self.on_change)(s);
        }
    }
}

/// A song being played; it stops when this is dropped.
pub struct Player {
    commands: Sender<Command>,
    shared: Arc<Shared>,
}

impl Player {
    pub fn start(source: Source, volume: f32) -> anyhow::Result<Self> {
        let player = Self::prepare(source, volume, 0, Arc::new(|_| ()))?;
        player.resume();
        Ok(player)
    }

    /// Fetches a song and gets it ready at `from_ms`. It plays after `resume`.
    pub fn prepare(source: Source, volume: f32, from_ms: u64, on_change: OnChange) -> anyhow::Result<Self> {
        let shared = Arc::new(Shared {
            state: AtomicU8::new(State::Loading as u8),
            volume: AtomicU32::new(volume.to_bits()),
            position: AtomicU64::new(from_ms),
            underruns: AtomicU32::new(0),
            decoded_all: AtomicBool::new(false),
            first_sound: Mutex::new(None),
            error: Mutex::new(None),
            on_change,
        });
        let (commands, rx) = mpsc::channel();
        let s = shared.clone();
        std::thread::Builder::new().name("player".into()).spawn(move || {
            if let Err(e) = play(source, from_ms, &s, &rx) {
                *s.error.lock().unwrap() = Some(format!("{e:#}"));
                s.set(State::Failed);
            }
        })?;
        Ok(Self { commands, shared })
    }

    pub fn pause(&self) {
        let _ = self.commands.send(Command::Pause);
    }

    pub fn resume(&self) {
        let _ = self.commands.send(Command::Resume);
    }

    pub fn seek(&self, ms: u64) {
        let _ = self.commands.send(Command::Seek(ms));
    }

    /// 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.shared.volume.store(volume.clamp(0.0, 1.0).to_bits(), Relaxed);
    }

    pub fn state(&self) -> State {
        const ALL: [State; 6] = [State::Loading, State::Ready, State::Playing, State::Paused, State::Ended, State::Failed];
        ALL[self.shared.state.load(Relaxed) as usize]
    }

    pub fn position_ms(&self) -> u64 {
        self.shared.position.load(Relaxed)
    }

    pub fn underruns(&self) -> u32 {
        self.shared.underruns.load(Relaxed)
    }

    /// When the first sample went to the sound card.
    pub fn first_sound(&self) -> Option<Instant> {
        *self.shared.first_sound.lock().unwrap()
    }

    pub fn error(&self) -> Option<String> {
        self.shared.error.lock().unwrap().clone()
    }
}

/// The part of the queue the callback reads, and the time of its first sample. A jump
/// makes a new one, so nothing from before it is heard.
struct Queue {
    samples: Consumer<f32>,
    from_ms: u64,
    taken: u64,
}

/// What runs on the sound card's thread. It never waits and never allocates.
struct Output {
    shared: Arc<Shared>,
    queue: Queue,
    /// The queue that takes over, put here by a jump. Never waited for.
    next: Arc<Mutex<Option<Queue>>>,
    /// Where replaced queues go to be freed on another thread.
    old: Producer<Queue>,
    rate: u64,
    channels: usize,
    gain: f32,
    /// The volume as it is now, which follows the one asked for without a click.
    volume: f32,
    started: Producer<Instant>,
    heard: bool,
    dry: bool,
}

impl Output {
    fn fill(&mut self, out: &mut [f32]) {
        let next = self.next.try_lock().ok().and_then(|mut n| n.take());
        if let Some(q) = next {
            let old = std::mem::replace(&mut self.queue, q);
            let _ = self.old.push(old);
            self.dry = true;
        }
        let wanted = f32::from_bits(self.shared.volume.load(Relaxed)) * self.gain;
        let mut got = 0;
        for frame in out.chunks_exact_mut(self.channels) {
            self.volume += (wanted - self.volume) * 0.002;
            if self.queue.samples.slots() < self.channels {
                frame.fill(0.0);
                continue;
            }
            for s in frame {
                *s = self.queue.samples.pop().unwrap_or(0.0) * self.volume;
            }
            got += 1;
        }
        let short = got * self.channels < out.len();
        if short && !self.dry && !self.shared.decoded_all.load(Relaxed) {
            self.shared.underruns.fetch_add(1, Relaxed);
        }
        self.dry = short;
        if got > 0 {
            if !self.heard {
                self.heard = self.started.push(Instant::now()).is_ok();
            }
            self.queue.taken += got as u64;
            self.shared.position.store(self.queue.from_ms + self.queue.taken * 1000 / self.rate, Relaxed);
        }
    }
}

/// The rate the default sound card plays at, given a song's own: that one, unless the card
/// refuses it.
fn card_rate(device: &cpal::Device, rate: u32, channels: usize) -> anyhow::Result<u32> {
    let takes = |c: &cpal::SupportedStreamConfigRange| {
        c.channels() as usize == channels && c.sample_format() == cpal::SampleFormat::F32 && (c.min_sample_rate()..=c.max_sample_rate()).contains(&rate)
    };
    if device.supported_output_configs()?.any(|c| takes(&c)) {
        return Ok(rate);
    }
    let other = device.default_output_config()?.sample_rate();
    log::info!("the sound card does not take {rate} a second; it gets {other}");
    Ok(other)
}

fn play(source: Source, from_ms: u64, shared: &Arc<Shared>, commands: &Receiver<Command>) -> anyhow::Result<()> {
    let failure: Box<dyn Fn() -> Option<String>>;
    let (ahead_ms, length_ms) = (source.ahead_ms, source.length_ms.max(1));
    // The same in blocks, where the song has `count` of them.
    let ahead = |count: usize| ahead_ms.map(|ms| (count as u64 * ms).div_ceil(length_ms) as usize);
    let opened: anyhow::Result<Box<dyn Decode>> = match source.media {
        Media::File { size, opus, fetch } => {
            let reader = Reader::new(size, fetch, ahead)?;
            failure = Box::new(reader.blocks.failure());
            FileDecoder::new(reader, opus).map(|d| Box::new(d) as _)
        }
        Media::Segments { starts, fetch } => {
            let blocks = Blocks::new(starts.len(), fetch, ahead(starts.len()))?;
            failure = Box::new(blocks.failure());
            SegmentDecoder::new(blocks, starts).map(|d| Box::new(d) as _)
        }
    };
    let explain = |e: anyhow::Error| failure().map_or(e, |why| anyhow::anyhow!("the download stopped: {why}"));
    let mut decoder = opened.map_err(explain)?;
    if from_ms > 0 {
        decoder.seek(from_ms).map_err(explain)?;
    }
    let channels = decoder.channels();

    // The first samples are there before anybody presses Play.
    let mut chunk = Vec::new();
    if !decoder.next(&mut chunk) {
        return Err(explain(anyhow::anyhow!("the file has no sound")));
    }
    shared.set(State::Ready);
    let mut from_ms = from_ms;
    loop {
        match commands.recv() {
            Ok(Command::Resume) => break,
            Ok(Command::Pause) => {}
            Ok(Command::Seek(ms)) => {
                from_ms = ms;
                shared.position.store(ms, Relaxed);
                decoder.seek(ms).map_err(explain)?;
                chunk.clear();
            }
            Err(_) => return Ok(()),
        }
    }

    // The card may have changed since the song was prepared.
    let device = cpal::default_host().default_output_device().ok_or_else(|| anyhow::anyhow!("no sound output"))?;
    let rate = card_rate(&device, decoder.rate(), channels)?;
    let mut resampler = (rate != decoder.rate()).then(|| Resampler::new(decoder.rate(), rate, channels));
    if let Some(r) = &mut resampler {
        r.run(&mut chunk);
    }
    let queue = || RingBuffer::<f32>::new(rate as usize * channels * QUEUE_SECONDS);
    let (mut into, samples) = queue();
    let mut at = 0;
    let next = Arc::new(Mutex::new(None));
    let replace = next.clone();
    let (old, mut freed) = RingBuffer::new(8);
    let (heard_at, mut first) = RingBuffer::new(1);
    let gain = 10f32.powf(-source.loudness_db.unwrap_or(0.0).max(0.0) / 20.0);
    let volume = f32::from_bits(shared.volume.load(Relaxed)) * gain;
    let mut output = Output {
        shared: shared.clone(),
        queue: Queue { samples, from_ms, taken: 0 },
        next,
        old,
        rate: rate as u64,
        channels,
        gain,
        volume,
        started: heard_at,
        heard: false,
        dry: true,
    };
    let config = cpal::StreamConfig { channels: channels as u16, sample_rate: rate, buffer_size: cpal::BufferSize::Default };
    let errors = shared.clone();
    let stream = device.build_output_stream(
        config,
        move |out: &mut [f32], _: &_| output.fill(out),
        move |e| {
            log::warn!("sound output: {e}");
            if matches!(e.kind(), cpal::ErrorKind::DeviceNotAvailable) {
                *errors.error.lock().unwrap() = Some("the sound output is gone".into());
                errors.set(State::Failed);
            }
        },
        None,
    )?;
    // It starts with this much in the queue, enough until the next look.
    let enough = into.buffer().capacity() - rate as usize * channels / 4;
    let mut started = false;
    let mut paused = false;

    loop {
        while freed.pop().is_ok() {}
        if let Ok(t) = first.pop() {
            *shared.first_sound.lock().unwrap() = Some(t);
        }
        // Fill the queue.
        while !shared.decoded_all.load(Relaxed) {
            let n = into.slots().min(chunk.len() - at);
            if let Ok(room) = into.write_chunk_uninit(n) {
                room.fill_from_iter(chunk[at..at + n].iter().copied());
                at += n;
            }
            if at < chunk.len() {
                break;
            }
            at = 0;
            if !started && into.slots() <= enough {
                stream.play()?;
                started = true;
                shared.set(State::Playing);
            }
            if decoder.next(&mut chunk) {
                if let Some(r) = &mut resampler {
                    r.run(&mut chunk);
                }
            } else {
                chunk.clear();
                if let Some(why) = failure() {
                    anyhow::bail!("the download stopped: {why}");
                }
                shared.decoded_all.store(true, Relaxed);
            }
        }
        // A song shorter than that.
        if !started {
            stream.play()?;
            started = true;
            shared.set(State::Playing);
        }
        let last = shared.decoded_all.load(Relaxed);
        if last && into.slots() == into.buffer().capacity() && !paused {
            shared.set(State::Ended);
        }
        let ended = shared.state.load(Relaxed) == State::Ended as u8;
        let command = if paused || ended {
            // Nothing moves until somebody says so.
            commands.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            commands.recv_timeout(if last { TICK_AT_THE_END } else { TICK })
        };
        match command {
            Ok(Command::Pause) => {
                stream.pause()?;
                paused = true;
                shared.set(State::Paused);
            }
            Ok(Command::Resume) => {
                stream.play()?;
                paused = false;
                shared.set(State::Playing);
            }
            Ok(Command::Seek(ms)) => {
                // The old place goes quiet at once, however long the new one takes to come.
                let (new, samples) = queue();
                into = new;
                chunk.clear();
                at = 0;
                shared.decoded_all.store(false, Relaxed);
                shared.position.store(ms, Relaxed);
                *replace.lock().unwrap() = Some(Queue { samples, from_ms: ms, taken: 0 });
                decoder.seek(ms).map_err(explain)?;
                if let Some(r) = &mut resampler {
                    r.clear();
                }
                if ended {
                    shared.set(State::Playing);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}
