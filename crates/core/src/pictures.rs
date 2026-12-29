//! Covers. Whoever draws them asks for one, by its address and size; the backend gets it from
//! disk or from the network, unpacks it and makes it small, and answers.
//!
//! What was asked for last comes first, and what scrolled away before its turn is not
//! fetched at all.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

pub use image::RgbImage;
use store::Covers;
use tokio::sync::Notify;
use ytm::YouTube;

use crate::backend::lock;
use crate::system::System;

/// Fetched at the same time.
const TOGETHER: usize = 6;
/// Waiting at most: about three screens of rows. Older ones are dropped, and asked for
/// again if they are still there.
pub const WAITING: usize = 60;

/// The address, and one of [`step`]'s sizes.
pub type Key = (String, u32);

pub enum Answer {
    Here(RgbImage),
    Failed,
    /// Its turn never came.
    Dropped,
}

type Done = Box<dyn Fn(Key, Answer) + Send + Sync>;

/// Covers waiting to be fetched.
pub struct Line {
    waiting: Mutex<VecDeque<Key>>,
    more: Notify,
    done: Done,
}

/// A few sizes only, so that one file serves every place that is nearly as large.
pub const SIDES: [u32; 4] = [96, 192, 320, 544];

/// The size of these for a place so many pixels wide.
pub fn step(side: f32) -> u32 {
    SIDES.into_iter().find(|s| *s as f32 >= side.floor()).unwrap_or(544)
}

/// Google's image servers make any size: it stands at the end of the address.
fn sized(url: &str, side: u32) -> String {
    match url.rsplit_once('=') {
        Some((start, end)) if start.contains("googleusercontent.com/") || start.contains("ggpht.com/") => {
            // `s` or `w` and a number, then more.
            let known = end.starts_with(['w', 's']) && end[1..].starts_with(|c: char| c.is_ascii_digit());
            if known { format!("{start}=w{side}-h{side}-l90-rj") } else { url.to_owned() }
        }
        _ => url.to_owned(),
    }
}

impl Line {
    /// `done` takes the answers, on whatever thread they come.
    pub fn new(done: impl Fn(Key, Answer) + Send + Sync + 'static) -> Line {
        Line { waiting: Default::default(), more: Notify::new(), done: Box::new(done) }
    }

    pub fn ask(&self, key: Key) {
        let mut w = lock(&self.waiting);
        w.push_back(key);
        let gone = (w.len() > WAITING).then(|| w.pop_front()).flatten();
        drop(w);
        if let Some(key) = gone {
            (self.done)(key, Answer::Dropped);
        }
        self.more.notify_one();
    }

    async fn next(&self) -> Key {
        loop {
            let last = lock(&self.waiting).pop_back();
            if let Some(key) = last {
                // Another one may be waiting for somebody else.
                self.more.notify_one();
                return key;
            }
            self.more.notified().await;
        }
    }
}

/// Fetches what stands in line, as long as the program runs.
pub(crate) async fn serve(line: Arc<Line>, yt: Arc<YouTube>, covers: Arc<Covers>, system: Arc<dyn System>) {
    let one = || async {
        loop {
            let (url, side) = line.next().await;
            let answer = match fetch(&url, side, &yt, &covers).await {
                Ok(img) => Answer::Here(img),
                Err(e) => {
                    log::info!("a cover did not come: {e:#}");
                    Answer::Failed
                }
            };
            (line.done)((url, side), answer);
            system.changed();
        }
    };
    let all: Vec<_> = (0..TOGETHER).map(|_| one()).collect();
    futures_util::future::join_all(all).await;
}

/// The cover at `url`, `side` pixels wide.
pub(crate) async fn fetch(url: &str, side: u32, yt: &YouTube, covers: &Arc<Covers>) -> anyhow::Result<RgbImage> {
    let address = &sized(url, side);
    let (c, a) = (covers.clone(), address.clone());
    let kept = tokio::task::spawn_blocking(move || c.get(&a).and_then(|b| small(&b, side).ok())).await?;
    if let Some(img) = kept {
        return Ok(img);
    }
    let bytes = yt.picture(address).await?;
    let (c, a) = (covers.clone(), address.to_owned());
    tokio::task::spawn_blocking(move || {
        let img = small(&bytes, side)?;
        if let Err(e) = c.put(&a, &bytes) {
            log::warn!("a cover is not kept: {e}");
        }
        Ok(img)
    })
    .await?
}

/// The middle square of a picture file, `side` pixels wide or less.
fn small(bytes: &[u8], side: u32) -> anyhow::Result<RgbImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(4096), Some(4096));
    r.limits(limits);
    let img = r.decode()?;
    let s = img.width().min(img.height());
    let img = img.crop_imm((img.width() - s) / 2, (img.height() - s) / 2, s, s);
    Ok(if s > side { img.resize_exact(side, side, image::imageops::FilterType::Triangle) } else { img }.into_rgb8())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_with_a_size_get_another_one() {
        assert_eq!(sized("https://lh3.googleusercontent.com/ab=w60-h60-l90-rj", 192), "https://lh3.googleusercontent.com/ab=w192-h192-l90-rj");
        assert_eq!(sized("https://yt3.ggpht.com/ab=s88-c-k", 96), "https://yt3.ggpht.com/ab=w96-h96-l90-rj");
        for same in ["https://i.ytimg.com/vi/x/hq.jpg?sqp=w1", "https://lh3.googleusercontent.com/ab", "https://lh3.googleusercontent.com/a=xy"] {
            assert_eq!(sized(same, 96), same);
        }
        assert_eq!((step(77.0), step(96.2), step(1000.0)), (96, 96, 544));
    }

    #[tokio::test]
    async fn the_last_one_asked_for_comes_first_and_the_oldest_is_dropped() {
        let (to, done) = std::sync::mpsc::channel();
        let line = Line::new(move |key, a| drop(to.send((key, matches!(a, Answer::Dropped)))));
        for k in 0..=WAITING {
            line.ask((format!("u{k}"), 96));
        }
        assert_eq!(line.next().await.0, format!("u{WAITING}"));
        assert_eq!(done.try_iter().collect::<Vec<_>>(), [(("u0".to_owned(), 96), true)]);
    }

    #[test]
    fn a_wide_picture_becomes_a_small_square() {
        let mut file = vec![];
        image::RgbImage::from_pixel(300, 100, image::Rgb([9, 8, 7]))
            .write_to(&mut std::io::Cursor::new(&mut file), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(small(&file, 96).unwrap().dimensions(), (96, 96));
        assert_eq!(small(&file, 192).unwrap().dimensions(), (100, 100));
        assert!(small(b"nothing", 96).is_err());
    }
}
