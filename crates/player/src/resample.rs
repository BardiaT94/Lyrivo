//! Another number of samples a second, for sound cards that do not take a song's own.

const TAPS: usize = 32;
/// How many places between two samples the filter is worked out for.
const PHASES: usize = 512;

pub(crate) struct Resampler {
    channels: usize,
    /// How far the input moves for one frame of output.
    step: f64,
    /// Where the next frame is, in the frames of `kept`.
    at: f64,
    kept: Vec<f32>,
    filter: Vec<f32>,
}

impl Resampler {
    pub fn new(from: u32, to: u32, channels: usize) -> Self {
        // Going down, what the lower rate cannot hold has to go first.
        let cut = (to as f64 / from as f64).min(1.0) * 0.95;
        let half = TAPS as f64 / 2.0;
        let mut filter = Vec::with_capacity((PHASES + 1) * TAPS);
        for phase in 0..=PHASES {
            let taps: Vec<f64> = (0..TAPS)
                .map(|k| {
                    let x = k as f64 - half + 1.0 - phase as f64 / PHASES as f64;
                    let sinc = if x == 0.0 { 1.0 } else { (std::f64::consts::PI * cut * x).sin() / (std::f64::consts::PI * cut * x) };
                    // Blackman's window.
                    let w = std::f64::consts::PI * (x / half);
                    sinc * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
                })
                .collect();
            let sum: f64 = taps.iter().sum();
            filter.extend(taps.iter().map(|t| (t / sum) as f32));
        }
        let mut r = Self { channels, step: from as f64 / to as f64, at: 0.0, kept: vec![], filter };
        r.clear();
        r
    }

    /// Forgets the sound before a jump.
    pub fn clear(&mut self) {
        self.at = 0.0;
        self.kept.clear();
        // Silence before the first sample, so that it falls on the middle of the filter.
        self.kept.resize((TAPS / 2 - 1) * self.channels, 0.0);
    }

    /// Replaces the frames in `chunk` with as many as they make at the other rate.
    pub fn run(&mut self, chunk: &mut Vec<f32>) {
        self.kept.append(chunk);
        let frames = self.kept.len() / self.channels;
        while self.at as usize + TAPS <= frames {
            let first = self.at as usize;
            let phase = ((self.at - first as f64) * PHASES as f64).round() as usize;
            let taps = &self.filter[phase * TAPS..(phase + 1) * TAPS];
            for c in 0..self.channels {
                chunk.push(taps.iter().enumerate().map(|(k, t)| t * self.kept[(first + k) * self.channels + c]).sum());
            }
            self.at += self.step;
        }
        let used = (self.at as usize).min(frames);
        self.kept.drain(..used * self.channels);
        self.at -= used as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_stays_the_same_tone() {
        for (from, to) in [(48_000, 44_100), (44_100, 48_000), (44_100, 96_000)] {
            let mut r = Resampler::new(from, to, 2);
            let tone = |rate: u32, i: usize| (i as f32 * 1000.0 * std::f32::consts::TAU / rate as f32).sin() * 0.5;
            let mut out = vec![];
            // In chunks of odd sizes, as a decoder gives them.
            let mut i = 0;
            for n in [960, 7, 1024, 333].into_iter().cycle().take(40) {
                let mut chunk: Vec<f32> = (i..i + n).flat_map(|k| [tone(from, k), -tone(from, k)]).collect();
                i += n;
                r.run(&mut chunk);
                out.extend(chunk);
            }
            let frames = out.len() / 2;
            assert!((frames as f64 - i as f64 * to as f64 / from as f64).abs() < 40.0);
            // Past the silence at the start.
            for k in 100..frames {
                assert!((out[k * 2] - tone(to, k)).abs() < 0.01, "{from} to {to} at {k}: {} {}", out[k * 2], tone(to, k));
                assert_eq!(out[k * 2], -out[k * 2 + 1]);
            }
        }
    }
}
