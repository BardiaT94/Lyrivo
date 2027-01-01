//! The microphone, for as long as somebody asks which song is around them.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use rtrb::{Producer, RingBuffer};

use crate::resample::Resampler;

/// How often what was heard is taken from the sound card's thread.
const TICK: Duration = Duration::from_millis(60);

#[derive(Default)]
struct Shared {
    /// One channel at the rate that was asked for, from the first sound on.
    heard: Mutex<Vec<i16>>,
    /// The loudest sample of the last moment, 0 to 1.
    loud: AtomicU32,
    error: Mutex<Option<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// An open microphone; it closes when this is dropped.
pub struct Ear {
    shared: Arc<Shared>,
    _open: Sender<()>,
}

impl Ear {
    /// Begins to listen, with so many samples a second. At most `seconds` are kept.
    pub fn open(rate: u32, seconds: usize) -> anyhow::Result<Ear> {
        let shared = Arc::new(Shared::default());
        let (open, closed) = mpsc::channel::<()>();
        let (ready, began) = mpsc::channel();
        let s = shared.clone();
        // A stream stays on the thread that made it.
        std::thread::Builder::new().name("ear".into()).spawn(move || {
            let (stream, mut from, mut resampler) = match listen(&s, rate) {
                Ok(l) => {
                    let _ = ready.send(Ok(()));
                    l
                }
                Err(e) => return drop(ready.send(Err(e))),
            };
            let mut chunk = vec![];
            while closed.recv_timeout(TICK) == Err(RecvTimeoutError::Timeout) {
                while let Ok(v) = from.pop() {
                    chunk.push(v);
                }
                s.loud.store(chunk.iter().fold(0.0f32, |a, v| a.max(v.abs())).to_bits(), Relaxed);
                resampler.run(&mut chunk);
                let mut heard = lock(&s.heard);
                // Nothing but zeros is a microphone nobody allowed yet, not a silent room.
                if !heard.is_empty() || chunk.iter().any(|v| *v != 0.0) {
                    let room = (rate as usize * seconds).saturating_sub(heard.len());
                    heard.extend(chunk.iter().take(room).map(|v| (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16));
                }
                chunk.clear();
            }
            drop(stream);
        })?;
        began.recv().map_err(|_| anyhow::anyhow!("the microphone did not open"))??;
        Ok(Ear { shared, _open: open })
    }

    /// How many samples there are.
    pub fn count(&self) -> usize {
        lock(&self.shared.heard).len()
    }

    /// The last ones, at most so many.
    pub fn last(&self, most: usize) -> Vec<i16> {
        let heard = lock(&self.shared.heard);
        heard[heard.len().saturating_sub(most)..].to_vec()
    }

    pub fn loud(&self) -> f32 {
        f32::from_bits(self.shared.loud.load(Relaxed))
    }

    /// Why it hears no more, if that is so.
    pub fn error(&self) -> Option<String> {
        lock(&self.shared.error).clone()
    }
}

type Listening = (cpal::Stream, rtrb::Consumer<f32>, Resampler);

fn listen(shared: &Arc<Shared>, rate: u32) -> anyhow::Result<Listening> {
    let device = cpal::default_host().default_input_device().ok_or_else(|| anyhow::anyhow!("there is no microphone"))?;
    let usual = device.default_input_config()?;
    let (channels, own) = (usual.channels() as usize, usual.sample_rate());
    // Two seconds, should this computer be busy.
    let (into, from) = RingBuffer::new(own as usize * 2);
    let config = usual.config();
    let stream = match usual.sample_format() {
        SampleFormat::F32 => stream::<f32>(&device, config, channels, into, shared),
        SampleFormat::F64 => stream::<f64>(&device, config, channels, into, shared),
        SampleFormat::I8 => stream::<i8>(&device, config, channels, into, shared),
        SampleFormat::I16 => stream::<i16>(&device, config, channels, into, shared),
        SampleFormat::I24 => stream::<cpal::I24>(&device, config, channels, into, shared),
        SampleFormat::I32 => stream::<i32>(&device, config, channels, into, shared),
        SampleFormat::U8 => stream::<u8>(&device, config, channels, into, shared),
        SampleFormat::U16 => stream::<u16>(&device, config, channels, into, shared),
        other => anyhow::bail!("the microphone speaks {other}, which nobody here understands"),
    }?;
    stream.play()?;
    log::info!("the microphone is open: {channels} channels, {own} a second");
    Ok((stream, from, Resampler::new(own, rate, 1)))
}

fn stream<T: SizedSample>(device: &cpal::Device, config: cpal::StreamConfig, channels: usize, mut into: Producer<f32>, shared: &Arc<Shared>) -> anyhow::Result<cpal::Stream>
where
    f32: FromSample<T>,
{
    let errors = shared.clone();
    Ok(device.build_input_stream(
        config,
        move |all: &[T], _: &_| {
            for frame in all.chunks_exact(channels.max(1)) {
                let _ = into.push(frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32);
            }
        },
        move |e| {
            log::warn!("microphone: {e}");
            if matches!(e.kind(), cpal::ErrorKind::DeviceNotAvailable) {
                *lock(&errors.error) = Some("the microphone is gone".into());
            }
        },
        None,
    )?)
}
