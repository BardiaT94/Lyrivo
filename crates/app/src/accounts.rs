//! The accounts that are signed in on this computer. One of them is on; the others wait
//! with their libraries, and one click changes to them. Their names are in a small file, their
//! sessions only in the system's keyring.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;

use model::Account;
use serde::{Deserialize, Serialize};
use ytm::Session;

use crate::backend::{Reading, Snapshot, Who, Worker, lock, open_store, words};
use crate::deck::Event;

const FILE: &str = "accounts.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Known {
    /// Ours, not Google's. The first account's is empty.
    pub id: String,
    pub account: Account,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Accounts {
    /// The id of the one that is on.
    pub now: String,
    pub all: Vec<Known>,
}

impl Accounts {
    pub fn read(data: &Path) -> Accounts {
        // Without the file there is one account at most, the one from before there was a file.
        std::fs::read(data.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write(&self, data: &Path) -> anyhow::Result<()> {
        let part = data.join(format!("{FILE}.part"));
        std::fs::write(&part, serde_json::to_vec_pretty(self)?)?;
        Ok(std::fs::rename(part, data.join(FILE))?)
    }

    /// The one this is, if it was signed in before. Its handle says so; only where YouTube
    /// gives none, its name.
    fn find(&self, a: &Account) -> Option<&Known> {
        let same = |b: &Account| if a.handle.is_empty() || b.handle.is_empty() { a.name == b.name } else { a.handle == b.handle };
        self.all.iter().find(|k| same(&k.account))
    }

    /// An id nobody has.
    fn new_id(&self) -> String {
        if self.all.is_empty() {
            return String::new();
        }
        (2..).map(|n: u32| n.to_string()).find(|n| self.all.iter().all(|k| k.id != *n)).unwrap_or_default()
    }
}

/// The sessions. In tests they are only in memory.
pub enum Secrets {
    Keyring,
    Memory(Mutex<HashMap<String, Session>>),
}

impl Secrets {
    pub fn new(keyring: bool) -> Secrets {
        if keyring { Secrets::Keyring } else { Secrets::Memory(Default::default()) }
    }

    // The keyring can ask the user for a password first: that waits on a thread for waiting.

    pub async fn load(&self, id: &str) -> anyhow::Result<Option<Session>> {
        match self {
            Secrets::Keyring => {
                let id = id.to_owned();
                tokio::task::spawn_blocking(move || login::load(&id)).await?
            }
            Secrets::Memory(all) => Ok(lock(all).get(id).cloned()),
        }
    }

    pub async fn save(&self, id: &str, session: Session) -> anyhow::Result<()> {
        match self {
            Secrets::Keyring => {
                let id = id.to_owned();
                tokio::task::spawn_blocking(move || login::save(&id, &session)).await?
            }
            Secrets::Memory(all) => {
                lock(all).insert(id.to_owned(), session);
                Ok(())
            }
        }
    }

    async fn delete(&self, id: &str) -> anyhow::Result<()> {
        match self {
            Secrets::Keyring => {
                let id = id.to_owned();
                tokio::task::spawn_blocking(move || login::delete(&id)).await?
            }
            Secrets::Memory(all) => {
                lock(all).remove(id);
                Ok(())
            }
        }
    }
}

impl Worker {
    /// The id of the account that is on.
    pub fn account_id(&self) -> String {
        lock(&self.shown).accounts.now.clone()
    }

    fn change_accounts(&self, f: impl FnOnce(&mut Accounts)) {
        self.change(|s| f(&mut s.accounts));
        let all = lock(&self.shown).accounts.clone();
        if let Err(e) = all.write(&self.data) {
            log::warn!("the accounts are not kept: {e:#}");
        }
    }

    /// Takes over what YouTube says of the account that is on.
    pub fn known(&self, a: &Account) {
        let id = self.account_id();
        if lock(&self.shown).accounts.all.iter().any(|k| k.id == id && k.account == *a) {
            return;
        }
        self.change_accounts(|all| match all.all.iter_mut().find(|k| k.id == id) {
            Some(k) => k.account = a.clone(),
            None => all.all.push(Known { id, account: a.clone() }),
        });
    }

    pub async fn sign_in(&self) {
        let before = {
            let s = lock(&self.shown);
            if s.adding || s.who == Who::SigningIn {
                return;
            }
            s.who.clone()
        };
        // Somebody who is signed in goes on listening while Google's page is open.
        let first = !matches!(before, Who::Someone(_));
        self.change(|s| {
            if first {
                s.who = Who::SigningIn;
            }
            s.adding = !first;
        });
        let profile = std::env::temp_dir().join(format!("lyrivo-{}", std::process::id()));
        let asked = tokio::task::spawn_blocking(move || login::ask(&profile)).await.map_err(anyhow::Error::from).flatten();
        let answer = match asked {
            Ok(Some(cookie)) => self.yt.check(&cookie).await.map(Some),
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        };
        self.change(|s| s.adding = false);
        match answer {
            Ok(Some((account, session))) => {
                let all = lock(&self.shown).accounts.clone();
                let id = all.find(&account).map_or_else(|| all.new_id(), |k| k.id.clone());
                if let Err(e) = self.secrets.save(&id, session.clone()).await {
                    log::warn!("the session is not kept: {e:#}");
                }
                self.become_account(&id, Some(account), Some(session)).await;
                self.arrive().await;
            }
            Ok(None) => self.change(|s| s.who = before),
            Err(e) => {
                log::warn!("no sign-in: {e:#}");
                let why = format!("The sign-in did not work: {}", words(&e));
                self.change(|s| {
                    s.who = before;
                    if first {
                        s.reading = Reading::Failed(why.clone());
                    }
                });
                if !first {
                    self.say(why, None);
                }
            }
        }
    }

    pub async fn switch(&self, id: &str) {
        if id == self.account_id() || self.moving.load(Relaxed) {
            return;
        }
        let Some(known) = lock(&self.shown).accounts.all.iter().find(|k| k.id == id).cloned() else { return };
        match self.secrets.load(id).await {
            Ok(Some(session)) => {
                self.become_account(id, Some(known.account), Some(session)).await;
                self.arrive().await;
            }
            Ok(None) => self.say(format!("The sign-in of {} is gone. Sign in again", known.account.name), None),
            Err(e) => self.say(words(&e), None),
        }
    }

    pub async fn sign_out(&self, id: &str) {
        if self.moving.load(Relaxed) {
            return;
        }
        let on = id == self.account_id();
        let left = lock(&self.shown).accounts.all.iter().find(|k| k.id != id).cloned();
        if on {
            // What was taken out of a list a moment ago is still theirs to say.
            self.finish().await;
        }
        if let Err(e) = self.secrets.delete(id).await {
            log::warn!("the session is still in the keyring: {e:#}");
        }
        if !on {
            self.change_accounts(|a| a.all.retain(|k| k.id != id));
            self.forget_library(id);
            return;
        }
        // Somebody else who is signed in here takes over; without one, nobody does.
        let session = match &left {
            Some(k) => self.secrets.load(&k.id).await.unwrap_or_default(),
            None => None,
        };
        let next = left.filter(|_| session.is_some());
        let next_id = next.as_ref().map(|k| k.id.clone()).unwrap_or_default();
        self.become_account(&next_id, next.as_ref().map(|k| k.account.clone()), session).await;
        self.change_accounts(|a| a.all.retain(|k| k.id != id));
        if next_id == id {
            if let Err(e) = lock(&self.store).forget_account() {
                log::warn!("the library is still on disk: {e:#}");
            }
            self.change(|s| *s = Snapshot { who: Who::Nobody, accounts: s.accounts.clone(), deck: std::mem::take(&mut s.deck), ..Default::default() });
        } else {
            self.forget_library(id);
        }
        match next {
            Some(k) => {
                self.say(format!("Signed out. This is {} now", k.account.name), None);
                self.arrive().await;
            }
            None => self.pages_ready().await,
        }
    }

    fn forget_library(&self, id: &str) {
        match open_store(&self.data, id).and_then(|mut s| s.forget_account()) {
            Ok(()) => {}
            Err(e) => log::warn!("the library is still on disk: {e:#}"),
        }
    }

    /// Puts one account in the place of another: its library, its queue, its session. Nothing
    /// is asked of YouTube yet.
    async fn become_account(&self, id: &str, account: Option<Account>, session: Option<Session>) {
        self.moving.store(true, Relaxed);
        // The one before says what is still to be said, and writes down its queue.
        self.finish().await;
        let (done, left) = tokio::sync::oneshot::channel();
        if self.deck.send(Event::Leave(done)).is_ok() {
            let _ = left.await;
        }
        self.turn.fetch_add(1, Relaxed);
        self.yt.set_session(None).await;
        if id != self.account_id() {
            match open_store(&self.data, id) {
                Ok(store) => *lock(&self.store) = store,
                Err(e) => log::error!("no library for this account: {e:#}"),
            }
        }
        lock(&self.read).clear();
        lock(&self.busy).clear();
        self.change(|s| {
            let who = account.clone().map_or(Who::Nobody, Who::Someone);
            *s = Snapshot { who, accounts: std::mem::take(&mut s.accounts), deck: std::mem::take(&mut s.deck), ..Default::default() };
        });
        let someone = account.is_some();
        self.change_accounts(|a| {
            a.now = id.to_owned();
            if let Some(account) = account {
                match a.all.iter_mut().find(|k| k.id == id) {
                    Some(k) => k.account = account,
                    None => a.all.push(Known { id: id.to_owned(), account }),
                }
            }
        });
        *lock(&self.saved) = session.clone();
        self.yt.set_session(session).await;
        self.moving.store(false, Relaxed);
        if someone {
            let who = lock(&self.shown).who.clone();
            self.show_kept();
            // The library may not know yet whose it is.
            self.change(|s| s.who = who);
        }
        let _ = self.deck.send(Event::Arrive);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use model::{Playlist, Track};

    use super::*;
    use crate::backend::Folders;

    fn account(name: &str, handle: &str) -> Account {
        Account { name: name.into(), handle: handle.into(), ..Default::default() }
    }

    fn session(key: &str) -> Session {
        serde_json::from_value(serde_json::json!({"cookie": format!("SAPISID={key}"), "index": 0, "page_id": null, "visitor": null})).unwrap()
    }

    #[test]
    fn an_account_is_known_again() {
        let mut all = Accounts::default();
        assert_eq!(all.new_id(), "");
        all.all = vec![Known { id: String::new(), account: account("Sam", "@sam") }, Known { id: "3".into(), account: account("Robin", "") }];
        assert_eq!(all.new_id(), "2");
        let find = |n: &str, h: &str| all.find(&account(n, h)).map(|k| k.id.clone());
        assert_eq!((find("Sam B", "@sam"), find("Sam", "@other"), find("Robin", "@robin")), (Some("".into()), None, Some("3".into())));
    }

    #[tokio::test]
    async fn two_accounts_keep_apart_what_is_theirs() {
        let dir = std::env::temp_dir().join(format!("accounts-test-{}", std::process::id()));
        let folders = Folders { cache: dir.join("cache"), data: dir.join("data"), config: dir.join("config"), keyring: false, outside: false };
        let (deck, mut events) = crate::deck::line();
        let w = Arc::new(Worker::new(&folders, Default::default(), deck, Arc::new(|| ())).unwrap());
        // Stands in for the deck, which answers before the account may change.
        tokio::spawn(async move {
            while let Some(e) = events.recv().await {
                if let Event::Leave(done) = e {
                    let _ = done.send(());
                }
            }
        });
        let list = |id: &str| vec![Playlist { id: id.into(), title: id.into(), own: true, ..Default::default() }];
        let lists = |w: &Worker| lock(&w.shown).lists.iter().map(|l| l.id.clone()).collect::<String>();

        for (id, name) in [("", "Sam"), ("2", "Robin")] {
            w.secrets.save(id, session(name)).await.unwrap();
            w.become_account(id, Some(account(name, name)), Some(session(name))).await;
            assert_eq!(lists(&w), "", "nothing of the one before is seen");
            lock(&w.store).set_playlists(&list(name)).unwrap();
            lock(&w.store).played(&Track { id: name.into(), ..Default::default() }, 5).unwrap();
        }
        w.become_account("", Some(account("Sam", "Sam")), Some(session("Sam"))).await;
        assert_eq!((lists(&w).as_str(), w.account_id().as_str()), ("Sam", ""));
        assert_eq!(lock(&w.shown).home.recent.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["Sam"]);
        assert!(w.yt.session() == Some(session("Sam")));
        // A session that changed with use is written down as this account's.
        *lock(&w.saved) = None;
        w.keep_session().await;
        assert!(w.secrets.load("2").await.unwrap() == Some(session("Robin")));

        // The other one goes: this one stays as it is.
        w.sign_out("2").await;
        assert!(w.secrets.load("2").await.unwrap().is_none());
        assert_eq!((lists(&w).as_str(), lock(&w.shown).accounts.all.len()), ("Sam", 1));
        assert!(open_store(&folders.data, "2").unwrap().playlists().unwrap().is_empty());
        assert_eq!(Accounts::read(&folders.data).all.len(), 1);
        // Windows keeps the folder while the library in it is still open.
        let _ = std::fs::remove_dir_all(dir);
    }
}
