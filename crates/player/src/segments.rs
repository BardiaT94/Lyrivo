//! AAC in files of a few seconds each (HLS packed audio: an ID3 tag, then ADTS frames).
//! Reading the frames follows Aeri (GPL-3.0), src/hls.rs at 730d6a0.

use std::ops::Range;
use std::sync::Arc;

use symphonia::core::audio::Channels;
use symphonia::core::codecs::{CODEC_TYPE_AAC, CodecParameters, Decoder as _, DecoderOptions};
use symphonia::core::formats::Packet;
use symphonia::default::codecs::AacDecoder;

use crate::buffer::Blocks;
use crate::decode::{Decode, interleave};

/// AAC's sample rates, by their number in a frame's header.
const RATES: [u32; 13] = [96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000, 7_350];
const FRAME: u64 = 1024;

#[derive(Debug, PartialEq)]
struct Frame {
    payload: Range<usize>,
    rate: u32,
    channels: usize,
}

/// The ADTS frame at `at`, if one starts there and is whole.
fn frame(data: &[u8], at: usize) -> Option<Frame> {
    let h = data.get(at..at + 7)?;
    // The sync word, then layer 0.
    if h[0] != 0xFF || h[1] & 0xF6 != 0xF0 {
        return None;
    }
    let header = if h[1] & 1 == 1 { 7 } else { 9 };
    let rate = *RATES.get(((h[2] >> 2) & 0xF) as usize)?;
    let channels = (((h[2] & 1) << 2) | (h[3] >> 6)) as usize;
    let len = (((h[3] & 3) as usize) << 11) | ((h[4] as usize) << 3) | ((h[5] as usize) >> 5);
    (len >= header && at + len <= data.len()).then(|| Frame { payload: at + header..at + len, rate, channels })
}

/// The length of the ID3 tag at the start.
fn tag(data: &[u8]) -> usize {
    match data {
        [b'I', b'D', b'3', _, _, flags, a, b, c, d, ..] => {
            let size = [a, b, c, d].iter().fold(0, |n, &&b| (n << 7) | (b & 0x7F) as usize);
            10 + size + if flags & 0x10 != 0 { 10 } else { 0 }
        }
        _ => 0,
    }
}

pub(crate) struct SegmentDecoder {
    blocks: Blocks,
    /// Each segment's start in ms.
    starts: Vec<u64>,
    segment: usize,
    data: Arc<[u8]>,
    at: usize,
    decoder: AacDecoder,
    rate: u32,
    channels: usize,
    skip: usize,
}

impl SegmentDecoder {
    pub fn new(blocks: Blocks, starts: Vec<u64>) -> anyhow::Result<Self> {
        anyhow::ensure!(!starts.is_empty(), "a song without segments");
        let data = blocks.get(0)?;
        let at = tag(&data);
        let first = frame(&data, at).ok_or_else(|| anyhow::anyhow!("no AAC in the first segment"))?;
        let (rate, channels) = (first.rate, first.channels);
        anyhow::ensure!(matches!(channels, 1 | 2), "{channels} channels are not supported");
        let layout = if channels == 1 { Channels::FRONT_LEFT } else { Channels::FRONT_LEFT | Channels::FRONT_RIGHT };
        let mut params = CodecParameters::new();
        params.for_codec(CODEC_TYPE_AAC).with_sample_rate(rate).with_channels(layout);
        let decoder = AacDecoder::try_new(&params, &DecoderOptions::default())?;
        Ok(Self { blocks, starts, segment: 0, data, at, decoder, rate, channels, skip: 0 })
    }

    fn open(&mut self, segment: usize) -> std::io::Result<()> {
        self.data = self.blocks.get(segment)?;
        self.segment = segment;
        self.at = tag(&self.data);
        Ok(())
    }
}

impl Decode for SegmentDecoder {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn channels(&self) -> usize {
        self.channels
    }

    fn next(&mut self, out: &mut Vec<f32>) -> bool {
        loop {
            let Some(f) = frame(&self.data, self.at) else {
                let next = self.segment + 1;
                if next >= self.starts.len() || self.open(next).is_err() {
                    return false;
                }
                continue;
            };
            self.at = f.payload.end;
            out.clear();
            let packet = Packet::new_from_slice(0, 0, FRAME, &self.data[f.payload]);
            // A damaged frame is passed over.
            let Ok(audio) = self.decoder.decode(&packet) else { continue };
            interleave(audio, out);
            let drop = self.skip.min(out.len() / self.channels);
            self.skip -= drop;
            out.drain(..drop * self.channels);
            if !out.is_empty() {
                return true;
            }
        }
    }

    fn seek(&mut self, ms: u64) -> anyhow::Result<()> {
        let segment = self.starts.partition_point(|&s| s <= ms).saturating_sub(1);
        self.open(segment)?;
        self.decoder.reset();
        self.skip = (ms.saturating_sub(self.starts[segment]) * self.rate as u64 / 1000) as usize;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_frames_behind_the_tag_and_ignores_cut_ones() {
        // 44.1 kHz stereo, no CRC, 10 bytes in all.
        let f = [0xFF, 0xF1, 0x50, 0x80, 0x01, 0x5F, 0xFC, 1, 2, 3];
        let mut data = b"ID3\x04\0\0\0\0\0\x02xx".to_vec();
        data.extend(f);
        assert_eq!(tag(&data), 12);
        assert_eq!(frame(&data, 12), Some(Frame { payload: 19..22, rate: 44_100, channels: 2 }));
        assert_eq!(frame(&data[..21], 12), None);
        assert_eq!((tag(&f), frame(&f, 1)), (0, None));
    }
}
