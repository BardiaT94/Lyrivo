//! What a few seconds of sound look like to the service that knows songs: the loudest spots
//! among its tones, and when they come. The sound itself cannot be made from it again.
//!
//! Adapted from SongRec (GPL-3.0) by marin-m and contributors.

use std::f32::consts::PI;

use base64::Engine as _;

/// Samples a second, of one channel.
pub const RATE: u32 = 16_000;
/// So many samples are looked at together, and so many are new each time.
const WINDOW: usize = 2048;
const STEP: usize = 128;
const BINS: usize = WINDOW / 2 + 1;
/// A spot is compared with what comes up to this many steps after it.
const LATER: usize = 46;

/// A loud spot: at which step, how loud, and its tone in 64ths of a bin.
struct Spot {
    step: u32,
    loud: u16,
    tone: u16,
}

pub struct Mark {
    samples: u32,
    /// By their tones: 250, 520, 1450 and 3500 Hz are where the bands begin.
    bands: [Vec<Spot>; 4],
}

/// The last 256 steps.
struct Ring {
    all: Vec<[f32; BINS]>,
    next: usize,
}

impl Ring {
    fn new() -> Ring {
        Ring { all: vec![[0.0; BINS]; 256], next: 0 }
    }

    /// The step this far from the next one; it goes round.
    fn at(&mut self, off: isize) -> &mut [f32; BINS] {
        &mut self.all[(self.next as isize + off).rem_euclid(256) as usize]
    }

    fn see(&self, off: isize) -> &[f32; BINS] {
        &self.all[(self.next as isize + off).rem_euclid(256) as usize]
    }
}

impl Mark {
    pub fn of(sound: &[i16]) -> Mark {
        let mut mark = Mark { samples: sound.len() as u32, bands: Default::default() };
        let hann: Vec<f32> = (1..=WINDOW).map(|k| (PI * k as f32 / (WINDOW + 1) as f32).sin().powi(2)).collect();
        let fft = Fft::new();
        let (mut tones, mut spread) = (Ring::new(), Ring::new());
        let mut heard = vec![0i16; WINDOW];
        let (mut re, mut im) = (vec![0.0f32; WINDOW], vec![0.0f32; WINDOW]);
        for (n, new) in sound.as_chunks::<STEP>().0.iter().enumerate() {
            heard.copy_within(STEP.., 0);
            heard[WINDOW - STEP..].copy_from_slice(new);
            for k in 0..WINDOW {
                (re[k], im[k]) = (heard[k] as f32 * hann[k], 0.0);
            }
            fft.run(&mut re, &mut im);
            let now = tones.at(0);
            for k in 0..BINS {
                now[k] = ((re[k] * re[k] + im[k] * im[k]) / (1 << 17) as f32).max(1e-10);
            }
            let mut wide = *now;
            tones.next = (tones.next + 1) % 256;
            // A loud spot covers its neighbors: two tones below, and steps before it.
            for k in 0..BINS - 2 {
                wide[k] = wide[k].max(wide[k + 1]).max(wide[k + 2]);
            }
            *spread.at(0) = wide;
            for before in [1, 3, 6] {
                for (a, b) in spread.at(-before).iter_mut().zip(&wide) {
                    *a = a.max(*b);
                }
            }
            spread.next = (spread.next + 1) % 256;
            if n + 1 >= LATER {
                mark.look((n + 1 - LATER) as u32, &tones, &spread);
            }
        }
        mark
    }

    /// The spots of one step that are louder than all around them.
    fn look(&mut self, step: u32, tones: &Ring, spread: &Ring) {
        let now = tones.see(-(LATER as isize));
        let near = spread.see(-49);
        for k in 10..BINS - 10 {
            let here = now[k];
            if here < 1.0 / 64.0 || here < near[k - 1] {
                continue;
            }
            let beside = [-10, -7, -4, -3, 1, 2, 5, 8].into_iter().any(|o: isize| near[(k as isize + o) as usize] >= here);
            if beside || [-53, -45, 165, 172, 179, 186, 193, 200, 214, 221, 228, 235, 242, 249].into_iter().any(|o| spread.see(o)[k - 1] >= here) {
                continue;
            }
            let loud = |v: f32| v.ln().max(1.0 / 64.0) * 1477.3 + 6144.0;
            let (before, at, after) = (loud(now[k - 1]), loud(here), loud(now[k + 1]));
            let bend = at * 2.0 - before - after;
            // All three as quiet as it gets: the top is in the middle.
            let off = if bend > 0.0 { (after - before) * 32.0 / bend } else { 0.0 };
            let tone = (k as i32 * 64 + off as i32) as u16;
            let band = match (tone as f32 * (RATE as f32 / 2.0 / 1024.0 / 64.0)) as i32 {
                250..520 => 0,
                520..1450 => 1,
                1450..3500 => 2,
                3500..=5500 => 3,
                _ => continue,
            };
            self.bands[band].push(Spot { step, loud: at as u16, tone });
        }
    }

    /// How many spots it has: a hundred a second in music, hardly any in silence.
    pub fn spots(&self) -> usize {
        self.bands.iter().map(Vec::len).sum()
    }

    /// Nothing in it that a song could be known by: silence, or next to it.
    pub fn is_empty(&self) -> bool {
        self.spots() < 8
    }

    pub fn ms(&self) -> u64 {
        self.samples as u64 * 1000 / RATE as u64
    }

    fn bytes(&self) -> Vec<u8> {
        let mut spots = vec![];
        for (band, all) in self.bands.iter().enumerate().filter(|(_, all)| !all.is_empty()) {
            let mut one = vec![];
            let mut step = 0;
            for s in all {
                if s.step - step >= 255 {
                    one.push(0xff);
                    one.extend(s.step.to_le_bytes());
                    step = s.step;
                }
                one.push((s.step - step) as u8);
                one.extend(s.loud.to_le_bytes());
                one.extend(s.tone.to_le_bytes());
                step = s.step;
            }
            spots.extend((0x6003_0040 + band as u32).to_le_bytes());
            spots.extend((one.len() as u32).to_le_bytes());
            one.resize(one.len().next_multiple_of(4), 0);
            spots.extend(one);
        }
        let size = spots.len() as u32 + 8;
        // The number 3 stands for 16,000 samples a second.
        let head = [0x9411_9c00, 0, 0, 0, 3 << 27, 0, 0, self.samples + (RATE as f32 * 0.24) as u32, (15 << 19) + 0x40000, 0x4000_0000, size];
        let mut rest: Vec<u8> = size.to_le_bytes().into();
        rest.extend(head.iter().flat_map(|n: &u32| n.to_le_bytes()));
        rest.extend(spots);
        let mut all: Vec<u8> = 0xcafe_2580u32.to_le_bytes().into();
        all.extend(crc32(&rest).to_le_bytes());
        all.extend(rest);
        all
    }

    pub fn uri(&self) -> String {
        format!("data:audio/vnd.shazam.sig;base64,{}", base64::prelude::BASE64_STANDARD.encode(self.bytes()))
    }
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |mut crc, b| {
        crc ^= *b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
        crc
    })
}

/// Cooley and Tukey's, for one size only.
struct Fft {
    turns: Vec<(f32, f32)>,
}

impl Fft {
    fn new() -> Fft {
        Fft { turns: (0..WINDOW / 2).map(|k| (-2.0 * std::f64::consts::PI * k as f64 / WINDOW as f64).sin_cos()).map(|(s, c)| (c as f32, s as f32)).collect() }
    }

    fn run(&self, re: &mut [f32], im: &mut [f32]) {
        let bits = WINDOW.trailing_zeros();
        for k in 0..WINDOW {
            let other = k.reverse_bits() >> (usize::BITS - bits);
            if other > k {
                re.swap(k, other);
                im.swap(k, other);
            }
        }
        let mut half = 1;
        while half < WINDOW {
            let stride = WINDOW / (2 * half);
            for start in (0..WINDOW).step_by(2 * half) {
                for k in 0..half {
                    let (c, s) = self.turns[k * stride];
                    let (a, b) = (start + k, start + k + half);
                    let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    (re[b], im[b]) = (re[a] - x, im[a] - y);
                    (re[a], im[a]) = (re[a] + x, im[a] + y);
                }
            }
            half *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_is_the_usual_one() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn the_transform_finds_a_tone() {
        let (mut re, mut im): (Vec<f32>, Vec<f32>) = (0..WINDOW).map(|k| ((2.0 * PI * 100.0 * k as f32 / WINDOW as f32).cos(), 0.0)).unzip();
        Fft::new().run(&mut re, &mut im);
        assert!((re[100] - WINDOW as f32 / 2.0).abs() < 0.5, "{}", re[100]);
        assert!(re[99].abs() + im[99].abs() + re[101].abs() + im[300].abs() < 0.5);
    }

    #[test]
    fn silence_has_no_mark_and_beeps_have_one() {
        assert!(Mark::of(&[0; 48_000]).is_empty());
        assert!(Mark::of(&[]).is_empty());
        // A beep of another tone every quarter of a second.
        let beeps: Vec<i16> = (0..96_000)
            .map(|k| {
                let (n, t) = (k / 4000, (k % 4000) as f32);
                let hz = 400.0 + 230.0 * (n * 7 % 17) as f32;
                ((2.0 * PI * hz * t / RATE as f32).sin() * 9000.0 * (1.0 - t / 4000.0)) as i16
            })
            .collect();
        let mark = Mark::of(&beeps);
        assert!(!mark.is_empty());
        assert_eq!(mark.ms(), 6000);
        for s in mark.bands.iter().flatten() {
            let hz = s.tone as f32 * 8000.0 / 65536.0;
            assert!((0..17).any(|n| (400.0 + 230.0 * n as f32 - hz).abs() < 60.0), "{hz}");
        }
        let bytes = mark.bytes();
        assert_eq!(&bytes[..4], &[0x80, 0x25, 0xfe, 0xca]);
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize, bytes.len() - 48);
        assert_eq!(bytes[8..12], bytes[52..56]);
        assert_eq!(bytes.len() % 4, 0);
    }
}
