//! What the user chose, in one small file: read before the window opens, written by a
//! thread of its own.

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use serde::{Deserialize, Serialize};

use crate::theme::Glass;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    /// One of `theme::ACCENTS`, or empty for the theme's own.
    pub accent: String,
    pub glass: Glass,
    /// The words of a song light up as they are sung, and move.
    pub moving: bool,
    /// Closing the window leaves the music on, with an icon in the tray.
    pub stay: bool,
    /// Our own buttons to close and size the window. `None`: where the desktop has none.
    pub buttons: Option<bool>,
    /// The language somebody last read lyrics in, which then stands first.
    pub language: String,
    /// With a translation on, the original is the large text.
    pub original_large: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { theme: "Catppuccin Mocha".into(), accent: "Peach".into(), glass: Glass::default(), moving: true, stay: true, buttons: None, language: String::new(), original_large: false }
    }
}

fn file() -> Option<PathBuf> {
    Some(directories::ProjectDirs::from("", "", "lyrivo")?.config_dir().join("settings.json"))
}

/// A missing file gives the defaults; so does a broken one, which is kept beside the new one.
pub fn load() -> Settings {
    let Some(path) = file() else { return Settings::default() };
    let Ok(text) = std::fs::read_to_string(&path) else { return Settings::default() };
    serde_json::from_str(&text).unwrap_or_else(|e| {
        log::warn!("settings not read: {e}");
        let _ = std::fs::rename(&path, path.with_extension("broken.json"));
        Settings::default()
    })
}

/// Writes in the background; dropping it waits for the last one.
pub struct Saver {
    to: Option<Sender<Settings>>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    pub fn start() -> Saver {
        let (to, from) = channel::<Settings>();
        let work = move || {
            while let Ok(mut s) = from.recv() {
                while let Ok(newer) = from.try_recv() {
                    s = newer;
                }
                if let Err(e) = write(&s) {
                    log::warn!("settings not saved: {e}");
                }
            }
        };
        let thread = std::thread::Builder::new().name("settings".into()).spawn(work).ok();
        Saver { to: Some(to), thread }
    }

    pub fn save(&self, s: &Settings) {
        if let Some(to) = &self.to {
            let _ = to.send(s.clone());
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.to = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn write(s: &Settings) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("no home folder"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Whole or not at all: a crash halfway leaves the old file.
    let part = path.with_extension("part");
    std::fs::write(&part, serde_json::to_string_pretty(s)?)?;
    std::fs::rename(&part, &path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_file_still_reads() {
        let s: Settings = serde_json::from_str(r#"{"glass":"some","gone":1}"#).unwrap();
        assert_eq!(s, Settings { glass: Glass::Some, ..Default::default() });
    }
}
