//! Covers for the window. A page asks for one each time it draws it; the first time that
//! sends it on its way: from disk, or from the network, then unpacked and made small on
//! another thread. Until it is there the page draws an empty place.
//!
//! What was asked for last comes first, and what scrolled away before its turn is not
//! fetched at all.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use store::Covers;
use tokio::sync::Notify;
use ytm::YouTube;

/// Fetched at the same time.
const TOGETHER: usize = 6;
/// Waiting at most: about three screens of rows. Older ones are dropped, and asked for
/// again if they are still there.
const WAITING: usize = 60;
/// Kept on the graphics card, about 12 MB.
const KEPT: usize = 400;
/// Handed to the graphics card in one picture, so that scrolling stays smooth.
const AT_ONCE: usize = 6;
/// A failed one is not asked for again for this many seconds.
const AGAIN: f64 = 60.0;

type Key = (String, u32);

enum Cover {
    Coming,
    Here(TextureHandle, u64),
    Failed(f64),
}

pub struct Pictures {
    all: HashMap<Key, Cover>,
    line: Arc<Line>,
    done: Receiver<(Key, Answer)>,
    /// Counts the pictures drawn, to know which cover was seen last.
    turn: u64,
}

enum Answer {
    Here(ColorImage),
    Failed,
    /// Its turn never came.
    Dropped,
}

/// Covers waiting to be fetched, between the window and the backend.
pub struct Line {
    waiting: Mutex<VecDeque<Key>>,
    more: Notify,
    done: Mutex<Sender<(Key, Answer)>>,
}

impl Pictures {
    pub fn new() -> Pictures {
        let (to, done) = channel();
        let line = Line { waiting: Default::default(), more: Notify::new(), done: Mutex::new(to) };
        Pictures { all: HashMap::new(), line: Arc::new(line), done, turn: 0 }
    }

    pub fn line(&self) -> Arc<Line> {
        self.line.clone()
    }

    /// The window goes, and the pictures on its card with it.
    pub fn forget(&mut self) {
        self.all.clear();
    }

    /// Once for each picture of the window, before anything asks.
    pub fn arrive(&mut self, ctx: &Context) {
        self.turn += 1;
        for k in 0.. {
            if k == AT_ONCE {
                ctx.request_repaint();
                break;
            }
            let Ok((key, answer)) = self.done.try_recv() else { break };
            match answer {
                Answer::Here(img) => {
                    let t = ctx.load_texture("cover", img, TextureOptions::LINEAR);
                    self.all.insert(key, Cover::Here(t, self.turn));
                }
                Answer::Failed => drop(self.all.insert(key, Cover::Failed(ctx.input(|i| i.time)))),
                Answer::Dropped => drop(self.all.remove(&key)),
            }
        }
        if self.all.len() > KEPT + KEPT / 4 {
            let mut seen: Vec<u64> = self.all.values().filter_map(|c| if let Cover::Here(_, at) = c { Some(*at) } else { None }).collect();
            seen.sort_unstable();
            let oldest = seen.get(seen.len().saturating_sub(KEPT)).copied().unwrap_or(0).min(self.turn - 1);
            self.all.retain(|_, c| !matches!(c, Cover::Here(_, at) if *at < oldest));
        }
    }

    /// A picture that comes from nowhere: the demo's.
    #[cfg(feature = "demo")]
    pub fn put(&mut self, ctx: &Context, url: &str, img: ColorImage) {
        for side in SIDES {
            let t = ctx.load_texture("cover", img.clone(), TextureOptions::LINEAR);
            self.all.insert((url.to_owned(), side), Cover::Here(t, self.turn));
        }
    }

    /// The cover at `url`, `side` pixels wide, if it is here.
    pub fn get(&mut self, ctx: &Context, url: &str, side: f32) -> Option<TextureHandle> {
        let key = (url.to_owned(), step(side));
        match self.all.get_mut(&key) {
            Some(Cover::Here(t, at)) => {
                *at = self.turn;
                return Some(t.clone());
            }
            Some(Cover::Coming) => return None,
            Some(Cover::Failed(at)) if ctx.input(|i| i.time) - *at < AGAIN => return None,
            _ => {}
        }
        self.all.insert(key.clone(), Cover::Coming);
        self.line.ask(key);
        None
    }
}

/// A few sizes only, so that one file serves every place that is nearly as large.
const SIDES: [u32; 4] = [96, 192, 320, 544];

fn step(side: f32) -> u32 {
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
    fn ask(&self, key: Key) {
        let mut w = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        w.push_back(key);
        let gone = (w.len() > WAITING).then(|| w.pop_front()).flatten();
        drop(w);
        if let Some(key) = gone {
            self.answer(key, Answer::Dropped);
        }
        self.more.notify_one();
    }

    fn answer(&self, key: Key, a: Answer) {
        let _ = self.done.lock().unwrap_or_else(|e| e.into_inner()).send((key, a));
    }

    async fn next(&self) -> Key {
        loop {
            let last = self.waiting.lock().unwrap_or_else(|e| e.into_inner()).pop_back();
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
pub async fn serve(line: Arc<Line>, yt: Arc<YouTube>, covers: Arc<Covers>, wake: Arc<dyn Fn() + Send + Sync>) {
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
            line.answer((url, side), answer);
            wake();
        }
    };
    let all: Vec<_> = (0..TOGETHER).map(|_| one()).collect();
    futures_util::future::join_all(all).await;
}

/// The cover at `url`, `side` pixels wide.
pub async fn fetch(url: &str, side: u32, yt: &YouTube, covers: &Arc<Covers>) -> anyhow::Result<ColorImage> {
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
fn small(bytes: &[u8], side: u32) -> anyhow::Result<ColorImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(4096), Some(4096));
    r.limits(limits);
    let img = r.decode()?;
    let s = img.width().min(img.height());
    let img = img.crop_imm((img.width() - s) / 2, (img.height() - s) / 2, s, s);
    let img = if s > side { img.resize_exact(side, side, image::imageops::FilterType::Triangle) } else { img }.into_rgb8();
    let pixels = img.pixels().map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect();
    Ok(ColorImage::new([img.width() as usize, img.height() as usize], pixels))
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

    #[test]
    fn the_last_one_asked_for_comes_first_and_the_oldest_is_dropped() {
        let ctx = Context::default();
        let mut p = Pictures::new();
        for k in 0..=WAITING {
            assert!(p.get(&ctx, &format!("u{k}"), 50.0).is_none());
        }
        let line = p.line();
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        assert_eq!(rt.block_on(line.next()).0, format!("u{WAITING}"));
        p.arrive(&ctx);
        assert!(!p.all.contains_key(&("u0".to_owned(), 96)));
        assert_eq!(p.all.len(), WAITING);
    }

    #[test]
    fn a_wide_picture_becomes_a_small_square() {
        let mut file = vec![];
        image::RgbImage::from_pixel(300, 100, image::Rgb([9, 8, 7]))
            .write_to(&mut std::io::Cursor::new(&mut file), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(small(&file, 96).unwrap().size, [96, 96]);
        assert_eq!(small(&file, 192).unwrap().size, [100, 100]);
        assert!(small(b"nothing", 96).is_err());
    }
}
