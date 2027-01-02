//! Somebody says what they look for instead of typing it. The system's own speech service makes the
//! words; where there is none, nobody is asked to speak.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use listen::RATE;
use player::Ear;
use speech::{Listener, Said};

use crate::backend::{Worker, lock};
use crate::hearing::{DEAF, Hearing, TICK};

/// With no new word for so long, all is said.
const PAUSE: Duration = Duration::from_millis(1600);
/// Nobody begins to speak.
const SILENCE: Duration = Duration::from_secs(8);
/// Names are short.
const MOST_S: u64 = 15;
/// The service looks at all the words once more at their end.
const LAST_WORD: Duration = Duration::from_millis(2500);

const NOT_ALLOWED: &str = "Lyrivo may not listen to you. Allow the microphone and speech recognition in the settings of your system, then try again.";
const NOTHING: &str = "No words were understood. Try it again, a little closer to the microphone.";
const NO_SERVICE: &str = "The speech service of your system did not answer. Check the internet, and that dictation is on in the settings of your system.";

/// What the service says when it heard no words.
const NO_WORDS: &str = "kAFAssistantErrorDomain 1110";

/// What there is to do after a look at the words.
#[derive(Debug, PartialEq)]
enum Next {
    Listen,
    End,
}

/// `spoken`: how long there is sound; `still`: how long nothing new was understood.
fn next(said: &Said, spoken: Duration, still: Duration) -> Next {
    let enough = said.done || spoken >= Duration::from_secs(MOST_S) || if said.words.is_empty() { spoken >= SILENCE } else { still >= PAUSE };
    if enough { Next::End } else { Next::Listen }
}

/// The words, or why there are none.
fn answer(said: Said) -> Result<String, &'static str> {
    let words = said.words.trim();
    match &said.error {
        // Words that are here count, whatever came after them.
        _ if !words.is_empty() => Ok(words.to_owned()),
        Some(e) if !e.starts_with(NO_WORDS) => Err(NO_SERVICE),
        _ => Err(NOTHING),
    }
}

impl Worker {
    pub(crate) async fn show_speaks(&self) {
        let language = tokio::task::spawn_blocking(speech::language).await.unwrap_or_default();
        if language.is_some() {
            self.change(|s| s.speaks = language);
        }
    }

    /// Listens until somebody has said what they look for, and searches for it.
    pub async fn speak(self: &Arc<Self>) {
        let Some(language) = lock(&self.shown).speaks.clone() else { return };
        let turn = self.turn_to(Hearing::Speaking(0.0, String::new()));
        let end = self.words(turn, &language).await;
        let now = self.hears.load(Relaxed) == turn;
        // Their music goes on, whatever came of it; not if the microphone is open for something else.
        if now || lock(&self.shown).hearing == Hearing::No {
            self.go_on();
        }
        if !now {
            return;
        }
        let end = match end {
            Ok(Ok(words)) => Hearing::Said(self.number(), words),
            Ok(Err(why)) => Hearing::Unsaid(why.into()),
            Err(e) => {
                log::warn!("nothing was understood: {e:#}");
                Hearing::Unsaid(crate::backend::words(&e))
            }
        };
        self.change(|s| s.hearing = end);
    }

    async fn words(&self, turn: u64, language: &str) -> anyhow::Result<Result<String, &'static str>> {
        let system = self.system.clone();
        // The one question after the other.
        let allowed = tokio::task::spawn_blocking(move || Ok::<_, anyhow::Error>(speech::allowed() && system.hear()?)).await??;
        if !allowed {
            return Ok(Err(NOT_ALLOWED));
        }
        let said = if self.hears.load(Relaxed) == turn { self.understand(turn, language).await } else { Ok(Said::default()) };
        self.closed(turn).await;
        let said = said?;
        if let Some(e) = &said.error {
            // Without the words themselves: they are nobody's business.
            log::info!("the speech service: {e}");
        }
        Ok(answer(said))
    }

    async fn understand(&self, turn: u64, language: &str) -> anyhow::Result<Said> {
        let language = language.to_owned();
        let (ear, listener) = tokio::task::spawn_blocking(move || {
            let listener = Listener::open(&language, RATE)?;
            anyhow::Ok((Ear::open(RATE, MOST_S as usize + 2)?, listener))
        })
        .await??;
        let (opened, mut began) = (Instant::now(), None);
        let (mut given, mut said, mut changed) = (0, Said::default(), Instant::now());
        loop {
            tokio::time::sleep(TICK).await;
            if self.hears.load(Relaxed) != turn {
                return Ok(said);
            }
            if let Some(why) = ear.error() {
                anyhow::bail!(why);
            }
            let sound = ear.since(given);
            given += sound.len();
            if given > 0 && began.is_none() {
                began = Some(Instant::now());
            }
            anyhow::ensure!(given > 0 || opened.elapsed() < DEAF, "The microphone gives no sound. Look whether it is on, and whether Lyrivo may use it in the settings of your system.");
            listener.feed(sound);
            let new = listener.said();
            if new.words != said.words {
                changed = Instant::now();
            }
            said = new;
            let (loud, words) = ((ear.loud() * 50.0).round() / 50.0, &said.words);
            if !matches!(&lock(&self.shown).hearing, Hearing::Speaking(l, w) if *l == loud && w == words) {
                self.change(|s| {
                    if let Hearing::Speaking(l, w) = &mut s.hearing {
                        (*l, *w) = (loud, words.clone());
                    }
                });
            }
            if next(&said, began.map_or(Duration::ZERO, |b: Instant| b.elapsed()), changed.elapsed()) == Next::End {
                break;
            }
        }
        // The microphone is closed before the last words come.
        drop(ear);
        listener.end();
        let ended = Instant::now();
        while !listener.said().done && ended.elapsed() < LAST_WORD && self.hears.load(Relaxed) == turn {
            tokio::time::sleep(TICK).await;
        }
        Ok(listener.said())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(words: &str, done: bool, error: Option<&str>) -> Said {
        Said { words: words.into(), done, error: error.map(Into::into) }
    }

    #[test]
    fn it_ends_after_the_last_word() {
        let s = Duration::from_secs;
        assert_eq!(next(&said("", false, None), s(5), s(5)), Next::Listen, "somebody still thinks");
        assert_eq!(next(&said("", false, None), s(8), s(8)), Next::End);
        assert_eq!(next(&said("bring me", false, None), s(5), s(1)), Next::Listen);
        assert_eq!(next(&said("bring me to life", false, None), s(5), s(2)), Next::End);
        assert_eq!(next(&said("and on and on", false, None), s(15), s(0)), Next::End);
        assert_eq!(next(&said("", true, Some("x")), s(0), s(0)), Next::End);
    }

    #[test]
    fn words_count_more_than_an_error_after_them() {
        assert_eq!(answer(said(" paper boats ", true, Some("kAFAssistantErrorDomain 203: Retry"))), Ok("paper boats".into()));
        assert_eq!(answer(said("", true, Some("kAFAssistantErrorDomain 1110: No speech detected"))), Err(NOTHING));
        assert_eq!(answer(said("", false, None)), Err(NOTHING));
        assert_eq!(answer(said("", true, Some("kLSRErrorDomain 201: Siri and Dictation are disabled"))), Err(NO_SERVICE));
    }
}
