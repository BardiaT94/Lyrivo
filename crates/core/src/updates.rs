//! Whether there is a newer Lyrivo, and newer rules for what YouTube has changed. Both stand in
//! one small file on Lyrivo's page on GitHub, `packaging/latest.json`, which is read once a day.
//! Newer rules are fetched and used at once. A newer Lyrivo is only told of: it is never
//! installed by itself. Where a package manager brings it, nothing is said.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::about::VERSION;
use crate::backend::{Worker, lock, now, words};
use crate::pages::fresh;

const FILE: &str = "updates.json";
const LATEST: &str = "main/packaging/latest.json";
const RELEASES: &str = "https://github.com/BardiaT94/Lyrivo/releases/tag/";
const LOOK_FOR: u64 = 24 * 3600;
/// Not in the first moments, which belong to the music.
const FIRST: Duration = Duration::from_secs(20);
/// How often it is seen whether a day has gone by. A computer that slept has clocks of its own.
const TICK: Duration = Duration::from_secs(1800);
/// Songs that do not play ask for new rules too, but not more often than this.
const REPAIR: Duration = Duration::from_secs(1800);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Latest {
    version: String,
    /// Android's version has a release of its own.
    android: String,
    #[serde(default)]
    rules: Option<NewRules>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct NewRules {
    version: u32,
    /// Where in the project's history they stand, so that the files belong together.
    commit: String,
    /// The first Lyrivo that understands them.
    since: String,
}

/// What is kept between two starts.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    at: u64,
    latest: Latest,
    /// The version somebody does not want to hear of again.
    hidden: String,
}

impl Kept {
    fn read(data: &Path) -> Kept {
        std::fs::read(data.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write(&self, data: &Path) {
        let part = data.join(format!("{FILE}.part"));
        let written = serde_json::to_vec(self).map_err(std::io::Error::other).and_then(|b| std::fs::write(&part, b)).and_then(|()| std::fs::rename(part, data.join(FILE)));
        if let Err(e) = written {
            log::warn!("what was read about new versions is not kept: {e}");
        }
    }

    /// The version to tell of on this system.
    fn news(&self, own: &str) -> Option<Update> {
        let (version, tag) = match std::env::consts::OS {
            "android" => (&self.latest.android, "android-v"),
            // There it is built by whoever uses it.
            "ios" => return None,
            _ => (&self.latest.version, "v"),
        };
        let ours = version.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        (ours && newer(version, own) && *version != self.hidden).then(|| Update { version: version.clone(), url: format!("{RELEASES}{tag}{version}") })
    }
}

/// A Lyrivo that is newer than this one.
#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    /// The page that says what is new, and how to install it.
    pub url: String,
}

/// apt, dnf or pacman put it here, and bring the next version with the rest of the system.
fn packaged() -> bool {
    cfg!(target_os = "linux") && std::env::current_exe().is_ok_and(|p| p.starts_with("/usr/bin"))
}

/// Whether somebody can ask here for a newer Lyrivo.
pub fn can_look() -> bool {
    cfg!(not(target_os = "ios")) && !packaged()
}

/// "0.10.0" is newer than "0.9.2".
fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| v.split('.').map(|n| n.parse().unwrap_or(0)).chain(std::iter::repeat(0)).take(4).collect::<Vec<u32>>();
    parts(a) > parts(b)
}

impl Worker {
    pub(crate) async fn updates(&self) {
        self.show_update(&Kept::read(&self.data));
        tokio::time::sleep(FIRST).await;
        loop {
            if !fresh(Kept::read(&self.data).at, LOOK_FOR)
                && let Err(e) = self.look_for_updates().await
            {
                log::info!("no word about new versions: {e:#}");
            }
            tokio::time::sleep(TICK).await;
        }
    }

    fn show_update(&self, kept: &Kept) {
        // Not with `change`, which keeps it as it is.
        Arc::make_mut(&mut lock(&self.shown)).update = kept.news(VERSION).filter(|_| !packaged());
        self.system.changed();
    }

    async fn look_for_updates(&self) -> anyhow::Result<()> {
        let latest: Latest = serde_json::from_str(&self.yt.project_file(LATEST).await?)?;
        let kept = Kept { at: now(), latest: latest.clone(), ..Kept::read(&self.data) };
        kept.write(&self.data);
        self.show_update(&kept);
        match latest.rules {
            Some(r) if r.version > self.yt.rules_version() && !newer(&r.since, VERSION) => self.take_rules(&r).await,
            _ => Ok(()),
        }
    }

    async fn take_rules(&self, r: &NewRules) -> anyhow::Result<()> {
        anyhow::ensure!(r.commit.len() == 40 && r.commit.bytes().all(|b| b.is_ascii_hexdigit()), "no such place in the history");
        let file = async |name: &str| self.yt.project_file(&format!("{}/crates/ytm/rules/{name}", r.commit)).await;
        let (json, lib, core) = (file("rules.json").await?, file("solver.lib.js").await?, file("solver.core.js").await?);
        ytm::rules::put(&self.rules, r.version, &json, &lib, &core)?;
        if self.yt.take_rules(&self.rules).await {
            log::info!("rules {} are in use", r.version);
            if self.broken.swap(false, Relaxed) {
                self.say("Lyrivo has learned what YouTube changed. Try the song again".into(), None);
            }
        }
        Ok(())
    }

    /// Songs do not play. If YouTube changed something, the repair may be there already.
    pub(crate) async fn look_for_repair(&self) {
        self.broken.store(true, Relaxed);
        {
            let mut read = lock(&self.read);
            if read.get(FILE).is_some_and(|at| at.elapsed() < REPAIR) {
                return;
            }
            read.insert(FILE.into(), Instant::now());
        }
        if let Err(e) = self.look_for_updates().await {
            log::info!("no repair: {e:#}");
        }
    }

    /// Somebody asks now. A version they once hid is told of again.
    pub(crate) async fn check_update(&self) {
        let mut kept = Kept::read(&self.data);
        if !std::mem::take(&mut kept.hidden).is_empty() {
            kept.write(&self.data);
            self.show_update(&kept);
        }
        let looked = self.look_for_updates().await;
        let new = lock(&self.shown).update.clone();
        let said = match (new, looked) {
            (Some(u), _) => format!("Lyrivo {} is out. Home leads to it", u.version),
            (None, Ok(())) => format!("Lyrivo {VERSION} is the newest version"),
            (None, Err(e)) => words(&e),
        };
        self.say(said, None);
    }

    /// Nobody wants to hear of this version again.
    pub(crate) fn hide_update(&self) {
        let mut kept = Kept::read(&self.data);
        if let Some(u) = lock(&self.shown).update.clone() {
            kept.hidden = u.version;
        }
        kept.write(&self.data);
        self.show_update(&kept);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_numbers_and_not_words() {
        assert!(newer("0.10.0", "0.9.2") && newer("1.0", "0.9.9") && newer("0.5.1", "0.5.0"));
        assert!(!newer("0.5.0", "0.5.0") && !newer("0.5", "0.5.0") && !newer("0.4.9", "0.5.0") && !newer("", "0.1.0"));
    }

    #[test]
    fn a_new_version_is_told_until_somebody_hides_it() {
        let mut k = Kept { latest: Latest { version: "0.6.0".into(), android: "0.6.0".into(), rules: None }, ..Default::default() };
        assert_eq!(k.news("0.6.0"), None);
        assert_eq!(k.news("0.5.0").map(|u| u.url).as_deref(), Some("https://github.com/BardiaT94/Lyrivo/releases/tag/v0.6.0"));
        k.hidden = "0.6.0".into();
        assert_eq!(k.news("0.5.0"), None);
        k.latest.version = "0.7.0".into();
        assert_eq!(k.news("0.5.0").unwrap().version, "0.7.0");
        k.latest.version = "0.8.0/../../elsewhere".into();
        assert_eq!(k.news("0.5.0"), None);
    }

    #[test]
    fn the_file_on_the_page_can_be_read() {
        let l: Latest = serde_json::from_str(include_str!("../../../packaging/latest.json")).unwrap();
        assert!(!newer(&l.version, VERSION), "a version is told of once it is out");
        if let Some(r) = l.rules {
            assert!(r.commit.len() == 40 && !r.since.is_empty());
        }
        let l: Latest = serde_json::from_str(r#"{"version":"1.0.0","android":"1.0.0","rules":{"version":20270105,"commit":"a","since":"0.5.0"},"later":1}"#).unwrap();
        assert_eq!(l.rules.unwrap().version, 20270105);
    }
}
