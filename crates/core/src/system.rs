//! What the backend needs of the system it runs on. A desktop and a phone do it differently.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use ytm::Session;

use crate::backend::lock;

/// All of it but `changed` may wait, for the user too: it is called on threads for waiting.
pub trait System: Send + Sync + 'static {
    /// Shows Google's sign-in page until it is done with, and gives its cookie. `None`: the
    /// user closed it.
    fn ask(&self) -> anyhow::Result<Option<String>>;

    /// The session kept for an account, by the account's id.
    fn load(&self, id: &str) -> anyhow::Result<Option<Session>>;
    fn save(&self, id: &str, session: &Session) -> anyhow::Result<()>;
    fn delete(&self, id: &str) -> anyhow::Result<()>;

    /// Prepares YouTube's player script, with newer rules from the folder `rules`. It takes
    /// 260 MB for a few seconds, so better in a process that ends after it.
    fn prepare(&self, rules: &Path, base: &str) -> anyhow::Result<String> {
        ytm::prepare_player(rules, base)
    }

    /// Whether the internet is one that is paid by what goes through it.
    fn metered(&self) -> bool {
        false
    }

    /// Before the microphone opens: whether it may. Asks somebody where the system wants that.
    fn hear(&self) -> anyhow::Result<bool> {
        Ok(true)
    }

    /// The microphone is closed again.
    fn heard(&self) {}

    /// There is something new to show. Called from any thread, often: it must not wait.
    fn changed(&self);
}

/// Sessions in memory only, and nobody to ask: for tests, and for a demo without an account.
#[derive(Default)]
pub struct Memory(Mutex<HashMap<String, Session>>);

impl System for Memory {
    fn ask(&self) -> anyhow::Result<Option<String>> {
        Ok(None)
    }

    fn load(&self, id: &str) -> anyhow::Result<Option<Session>> {
        Ok(lock(&self.0).get(id).cloned())
    }

    fn save(&self, id: &str, session: &Session) -> anyhow::Result<()> {
        lock(&self.0).insert(id.to_owned(), session.clone());
        Ok(())
    }

    fn delete(&self, id: &str) -> anyhow::Result<()> {
        lock(&self.0).remove(id);
        Ok(())
    }

    fn changed(&self) {}
}
