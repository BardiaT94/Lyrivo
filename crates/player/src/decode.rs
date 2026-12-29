//! Opus in WebM and AAC in MP4, the two kinds of file YouTube has; its segments are in
//! `segments`. Handling of the Opus start and of jumps follows Aeri (GPL-3.0), src/opus.rs
//! at 730d6a0.

use std::io::{Read, Seek, SeekFrom};

use rusty_opus::OpusDecoder;
use symphonia::core::audio::{AudioBufferRef, SampleBuffer};
use symphonia::core::codecs::{CODEC_TYPE_AAC, CODEC_TYPE_OPUS, Decoder as _, DecoderOptions};
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::units::{Time, TimeBase};
use symphonia::default::codecs::AacDecoder;
use symphonia::default::formats::{IsoMp4Reader, MkvReader};

use crate::buffer::Reader;

/// Opus always decodes at this rate.
const OPUS_RATE: u32 = 48_000;
/// The longest Opus packet, 120 ms.
const OPUS_FRAMES: usize = 5760;
/// Opus needs about 80 ms after a jump to settle (RFC 7845, 4.6).
const SETTLE_MS: u64 = 80;

struct Media(Reader);

impl Read for Media {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(out)
    }
}

impl Seek for Media {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(to)
    }
}

impl MediaSource for Media {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.0.size)
    }
}

enum Codec {
    Opus { decoder: Box<OpusDecoder>, pre_skip: usize },
    Aac(Box<AacDecoder>),
}

pub(crate) trait Decode {
    fn rate(&self) -> u32;
    fn channels(&self) -> usize;
    /// Puts the next frames in `out`, interleaved; `false` at the end of the song, or
    /// where the download gave up.
    fn next(&mut self, out: &mut Vec<f32>) -> bool;
    /// Goes to `ms`; what `next` gives after it starts there.
    fn seek(&mut self, ms: u64) -> anyhow::Result<()>;
}

pub(crate) struct FileDecoder {
    format: Box<dyn FormatReader>,
    track: u32,
    time_base: Option<TimeBase>,
    start_ts: u64,
    codec: Codec,
    rate: u32,
    channels: usize,
    /// Frames to drop before the next one is handed out.
    skip: usize,
}

impl FileDecoder {
    pub fn new(reader: Reader, opus: bool) -> anyhow::Result<Self> {
        let source = MediaSourceStream::new(Box::new(Media(reader)), Default::default());
        let options = FormatOptions::default();
        let format: Box<dyn FormatReader> = if opus { Box::new(MkvReader::try_new(source, &options)?) } else { Box::new(IsoMp4Reader::try_new(source, &options)?) };
        let wanted = if opus { CODEC_TYPE_OPUS } else { CODEC_TYPE_AAC };
        let track = format.tracks().iter().find(|t| t.codec_params.codec == wanted).ok_or_else(|| anyhow::anyhow!("no sound in the file"))?;
        let params = track.codec_params.clone();
        let track = track.id;
        let (codec, rate, channels) = if opus {
            // OpusHead (RFC 7845, 5.1): channels at byte 9, pre-skip at 10 and 11.
            let head = params.extra_data.as_deref().unwrap_or_default();
            let channels = head.get(9).map_or(2, |&c| c as usize);
            let pre_skip = head.get(10..12).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
            (Codec::Opus { decoder: opus_decoder(channels)?, pre_skip }, OPUS_RATE, channels)
        } else {
            let decoder = AacDecoder::try_new(&params, &DecoderOptions::default())?;
            (Codec::Aac(Box::new(decoder)), params.sample_rate.unwrap_or(44_100), params.channels.map_or(2, |c| c.count()))
        };
        anyhow::ensure!(matches!(channels, 1 | 2), "{channels} channels are not supported");
        let skip = if let Codec::Opus { pre_skip, .. } = &codec { *pre_skip } else { 0 };
        Ok(Self { format, track, time_base: params.time_base, start_ts: params.start_ts, codec, rate, channels, skip })
    }
}

impl Decode for FileDecoder {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn channels(&self) -> usize {
        self.channels
    }

    fn next(&mut self, out: &mut Vec<f32>) -> bool {
        loop {
            let Ok(packet) = self.format.next_packet() else { return false };
            if packet.track_id() != self.track {
                continue;
            }
            out.clear();
            match &mut self.codec {
                Codec::Opus { decoder, .. } => {
                    out.resize(OPUS_FRAMES * self.channels, 0.0);
                    match decoder.decode(&packet.data, OPUS_FRAMES, out) {
                        Ok(frames) => out.truncate(frames * self.channels),
                        // A damaged packet is passed over, as the song goes on after it.
                        Err(_) => continue,
                    }
                }
                Codec::Aac(decoder) => match decoder.decode(&packet) {
                    Ok(audio) => interleave(audio, out),
                    Err(_) => continue,
                },
            }
            // What comes before the point asked for is decoded, and not heard.
            let drop = self.skip.min(out.len() / self.channels);
            self.skip -= drop;
            out.drain(..drop * self.channels);
            if !out.is_empty() {
                return true;
            }
        }
    }

    fn seek(&mut self, ms: u64) -> anyhow::Result<()> {
        let from = if matches!(self.codec, Codec::Opus { .. }) { ms.saturating_sub(SETTLE_MS) } else { ms };
        let time = Time::new(from / 1000, (from % 1000) as f64 / 1000.0);
        let landed = self.format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track) })?;
        let frames = |ms: u64| ms as u128 * self.rate as u128 / 1000;
        let at = self.time_base.map_or(frames(from), |tb| {
            let ts = landed.actual_ts.saturating_sub(self.start_ts) as u128;
            ts * tb.numer as u128 * self.rate as u128 / tb.denom as u128
        });
        let mut wanted = frames(ms);
        match &mut self.codec {
            Codec::Opus { decoder, pre_skip } => {
                // Nothing from before the jump may carry over.
                *decoder = opus_decoder(self.channels)?;
                wanted += *pre_skip as u128;
            }
            Codec::Aac(decoder) => decoder.reset(),
        }
        self.skip = wanted.saturating_sub(at) as usize;
        Ok(())
    }
}

pub(crate) fn interleave(audio: AudioBufferRef, out: &mut Vec<f32>) {
    let mut samples = SampleBuffer::<f32>::new(audio.capacity() as u64, *audio.spec());
    samples.copy_interleaved_ref(audio);
    out.extend_from_slice(samples.samples());
}

fn opus_decoder(channels: usize) -> anyhow::Result<Box<OpusDecoder>> {
    OpusDecoder::new(OPUS_RATE as i32, channels).map(Box::new).map_err(|e| anyhow::anyhow!("opus: {e:?}"))
}
