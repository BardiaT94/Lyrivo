//! The words of the song that is on, in another language: for this song only. Nothing goes to
//! Google before somebody asks for it.

use std::sync::Arc;
use std::time::Duration;

use model::Translation;

use crate::backend::{Worker, lock};
use crate::deck::Deck;

/// How long to wait before Google is asked again, each time it did not answer.
const AGAIN: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(4)];

/// Whether a translation is on its way, with its language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Translating {
    #[default]
    No,
    Yes(String),
    /// It did not come.
    Failed(String),
}

impl Worker {
    /// `None`: the words as they are sung.
    pub(crate) async fn translate(&self, to: Option<String>) {
        let deck = lock(&self.shown).deck.clone();
        let Some((song, words)) = deck.song.zip(deck.lyrics) else { return };
        // Only while the song is on.
        let set = |f: &dyn Fn(&mut Deck)| {
            self.change(|s| {
                if s.deck.song.as_ref().is_some_and(|s| s.id == song.id) {
                    f(&mut s.deck);
                }
            });
        };
        let Some(to) = to else { return set(&|d| (d.translation, d.translating) = (None, Translating::No)) };
        let kept = lock(&self.store).translation(&song.id, &to, &words).unwrap_or_else(|e| {
            log::warn!("no translation from disk: {e:#}");
            None
        });
        set(&|d| d.translating = Translating::Yes(to.clone()));
        let found = match kept {
            Some(t) => Ok(t),
            None => {
                let mut new = self.google.translate(&words.lines, &to).await;
                // On a slow line one request in a few is lost, and the next one arrives.
                for wait in AGAIN {
                    let Err(e) = &new else { break };
                    log::info!("no translation yet: {e:#}");
                    tokio::time::sleep(wait).await;
                    // Somebody went on to another song, or to another language.
                    let now = lock(&self.shown).deck.clone();
                    if now.song.is_none_or(|s| s.id != song.id) || now.translating != Translating::Yes(to.clone()) {
                        return;
                    }
                    new = self.google.translate(&words.lines, &to).await;
                }
                if let Ok(t) = &new
                    && let Err(e) = lock(&self.store).set_translation(&song.id, &words, t)
                {
                    log::warn!("the translation is not kept: {e:#}");
                }
                new
            }
        };
        let (new, state) = match found {
            Ok(t) if t.from == to => {
                self.say(format!("This song is in {} already", lyrics::translate::name(&to)), None);
                (None, Translating::No)
            }
            Ok(t) => (Some(Arc::new(t)), Translating::No),
            Err(e) => {
                log::warn!("no translation: {e:#}");
                (None, Translating::Failed(to.clone()))
            }
        };
        set(&|d| arrive(d, &to, new.clone(), state.clone()));
    }
}

/// Takes it in, unless something else was asked for meanwhile. One that did not come leaves
/// the words as they were.
fn arrive(d: &mut Deck, lang: &str, new: Option<Arc<Translation>>, state: Translating) {
    if !matches!(&d.translating, Translating::Yes(l) if l == lang) {
        return;
    }
    if !matches!(state, Translating::Failed(_)) {
        d.translation = new;
    }
    d.translating = state;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_language_asked_for_is_shown() {
        let t = |lang: &str| Some(Arc::new(Translation { lang: lang.into(), from: "en".into(), lines: vec![] }));
        let mut d = Deck { translating: Translating::Yes("es".into()), ..Default::default() };
        arrive(&mut d, "fa", t("fa"), Translating::No);
        assert!(d.translation.is_none(), "Spanish was asked for after Persian");
        arrive(&mut d, "es", t("es"), Translating::No);
        assert_eq!((d.translation.clone(), d.translating.clone()), (t("es"), Translating::No));
        d.translating = Translating::Yes("de".into());
        arrive(&mut d, "de", None, Translating::Failed("de".into()));
        assert_eq!((d.translation, d.translating), (t("es"), Translating::Failed("de".into())), "the Spanish one stays");
    }
}
