//! Covers for the window. A page asks for one each time it draws it; the first time that
//! sends it on its way to the backend. Until it is there the page draws an empty place.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
#[cfg(feature = "demo")]
use lyrivo_core::pictures::SIDES;
use lyrivo_core::pictures::{Answer, Key, Line, step};

/// Kept on the graphics card, about 12 MB.
const KEPT: usize = 400;
/// Pixels a side of the one in a picture of a line.
const LARGE: u32 = 1080;
/// Handed to the graphics card in one picture, so that scrolling stays smooth.
const AT_ONCE: usize = 6;
/// A failed one is not asked for again for this many seconds.
const AGAIN: f64 = 60.0;

enum Cover {
    Coming,
    Here(TextureHandle, u64),
    Failed(f64),
}

pub struct Pictures {
    all: HashMap<Key, Cover>,
    line: Arc<Line>,
    done: Receiver<(Key, Got)>,
    /// The large one for a picture of a line, by its address; `None` in it when it did not come.
    large: Option<(String, Option<Option<Arc<ColorImage>>>)>,
    /// Counts the pictures drawn, to know which cover was seen last.
    turn: u64,
    #[cfg(feature = "demo")]
    demo: HashMap<String, Arc<ColorImage>>,
}

/// An answer, as egui wants it.
enum Got {
    Here(ColorImage),
    Failed,
    Dropped,
}

impl Pictures {
    pub fn new() -> Pictures {
        let (to, done) = channel();
        // On the thread it came on: the window's has other things to do.
        let line = Line::new(move |key, a| {
            let got = match a {
                Answer::Here(img) => Got::Here(ColorImage::from_rgb([img.width() as usize, img.height() as usize], &img)),
                Answer::Failed => Got::Failed,
                Answer::Dropped => Got::Dropped,
            };
            let _ = to.send((key, got));
        });
        Pictures { all: HashMap::new(), line: Arc::new(line), done, large: None, turn: 0, #[cfg(feature = "demo")] demo: HashMap::new() }
    }

    pub fn line(&self) -> Arc<Line> {
        self.line.clone()
    }

    /// The window goes, and the pictures on its card with it.
    pub fn forget(&mut self) {
        self.all.clear();
        self.large = None;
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
            if key.1 == LARGE {
                if let Some(l) = self.large.as_mut().filter(|l| l.0 == key.0) {
                    l.1 = Some(if let Got::Here(img) = answer { Some(Arc::new(img)) } else { None });
                }
                continue;
            }
            match answer {
                Got::Here(img) => {
                    let t = ctx.load_texture("cover", img, TextureOptions::LINEAR);
                    self.all.insert(key, Cover::Here(t, self.turn));
                }
                Got::Failed => drop(self.all.insert(key, Cover::Failed(ctx.input(|i| i.time)))),
                Got::Dropped => drop(self.all.remove(&key)),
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
        self.demo.insert(url.to_owned(), Arc::new(img));
    }

    /// The cover at `url` as pixels, if it is here, and whether it is still on its way.
    pub fn large(&mut self, url: &str) -> (Option<Arc<ColorImage>>, bool) {
        #[cfg(feature = "demo")]
        if let Some(img) = self.demo.get(url) {
            return (Some(img.clone()), false);
        }
        if self.large.as_ref().is_none_or(|l| l.0 != url) {
            self.large = Some((url.to_owned(), None));
            self.line.ask((url.to_owned(), LARGE));
        }
        let got = self.large.as_ref().and_then(|l| l.1.as_ref());
        (got.cloned().flatten(), got.is_none())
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

#[cfg(test)]
mod tests {
    use lyrivo_core::pictures::WAITING;

    use super::*;

    #[test]
    fn one_whose_turn_never_came_can_be_asked_for_again() {
        let ctx = Context::default();
        let mut p = Pictures::new();
        for k in 0..=WAITING {
            assert!(p.get(&ctx, &format!("u{k}"), 50.0).is_none());
        }
        p.arrive(&ctx);
        assert!(!p.all.contains_key(&("u0".to_owned(), 96)));
        assert_eq!(p.all.len(), WAITING);
    }
}
