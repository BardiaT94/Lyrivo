//! What people wrote under the song somebody looks at: read only, and only when it is
//! looked at. Asked without the account, which has nothing to do with it.

use std::collections::HashMap;
use std::sync::Arc;

use model::Comment;

use crate::backend::{Reading, Worker, lock, words};

/// The answers to one comment.
#[derive(Clone, Default)]
pub struct Answers {
    pub all: Arc<Vec<Comment>>,
    pub next: Option<String>,
    pub reading: Reading,
}

#[derive(Clone, Default)]
pub struct Comments {
    /// The song they are about; empty while nobody asked.
    pub song: String,
    /// How many there are, as YouTube writes it.
    pub count: Option<String>,
    pub all: Arc<Vec<Comment>>,
    /// The way to more of them.
    pub next: Option<String>,
    pub reading: Reading,
    /// Nobody can write under this song.
    pub off: bool,
    /// By the comment they are for.
    pub answers: HashMap<String, Answers>,
}

/// More of a list: those that are in it already come twice now and then.
fn grown(all: &mut Arc<Vec<Comment>>, new: Vec<Comment>) {
    let fresh: Vec<Comment> = new.into_iter().filter(|c| !all.iter().any(|a| a.id == c.id)).collect();
    Arc::make_mut(all).extend(fresh);
}

impl Worker {
    /// Changes the comments of this song, if they are still the ones that are looked at.
    fn change_talk(&self, song: &str, f: impl FnOnce(&mut Comments)) {
        self.change(|s| {
            if s.comments.song == song {
                f(Arc::make_mut(&mut s.comments));
            }
        });
    }

    /// The first ones of a song. Asked again, only what failed is read anew.
    pub async fn comments(&self, song: &str) {
        let now = lock(&self.shown).comments.clone();
        if now.song == song && !matches!(now.reading, Reading::Failed(_)) {
            return;
        }
        self.change(|s| s.comments = Arc::new(Comments { song: song.into(), reading: Reading::Yes, ..Default::default() }));
        let got = self.yt.comments(song).await;
        self.change_talk(song, |c| match got {
            Ok(Some(t)) => (c.count, c.all, c.next, c.reading) = (t.count, Arc::new(t.all), t.next, Reading::No),
            Ok(None) => (c.off, c.reading) = (true, Reading::No),
            Err(e) => {
                log::warn!("no comments: {e:#}");
                c.reading = Reading::Failed(words(&e));
            }
        });
    }

    pub async fn more_comments(&self) {
        let now = lock(&self.shown).comments.clone();
        let Some(token) = now.next.clone().filter(|_| now.reading != Reading::Yes) else { return };
        self.change_talk(&now.song, |c| c.reading = Reading::Yes);
        let got = self.yt.more_comments(&token, false).await;
        self.change_talk(&now.song, |c| match got {
            Ok(t) => {
                grown(&mut c.all, t.all);
                (c.next, c.reading) = (t.next, Reading::No);
            }
            Err(e) => {
                log::warn!("no more comments: {e:#}");
                c.reading = Reading::Failed(words(&e));
            }
        });
    }

    /// The answers to a comment, or more of them.
    pub async fn answers(&self, to: &str) {
        let now = lock(&self.shown).comments.clone();
        let known = now.answers.get(to);
        let token = match known {
            Some(a) if a.reading == Reading::Yes => return,
            // It failed before anything came: from the start again.
            Some(a) if !a.all.is_empty() => a.next.clone(),
            _ => now.all.iter().find(|c| c.id == to).and_then(|c| c.answers.clone()),
        };
        let Some(token) = token else { return };
        self.change_talk(&now.song, |c| c.answers.entry(to.into()).or_default().reading = Reading::Yes);
        let got = self.yt.more_comments(&token, true).await;
        self.change_talk(&now.song, |c| {
            let a = c.answers.entry(to.into()).or_default();
            match got {
                Ok(t) => {
                    grown(&mut a.all, t.all);
                    (a.next, a.reading) = (t.next, Reading::No);
                }
                Err(e) => {
                    log::warn!("no answers: {e:#}");
                    a.reading = Reading::Failed(words(&e));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_that_comes_twice_stands_once() {
        let c = |id: &str| Comment { id: id.into(), ..Default::default() };
        let mut all = Arc::new(vec![c("a"), c("b")]);
        grown(&mut all, vec![c("b"), c("c")]);
        assert_eq!(all.iter().map(|c| c.id.as_str()).collect::<String>(), "abc");
    }
}
