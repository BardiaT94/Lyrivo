//! Everything YouTube changes from time to time, kept as data instead of code: client
//! versions, search and mix parameters, and the solver scripts. A newer set placed in the
//! rules folder is used in place of the built-in one, so most repairs need no new release.

use std::path::Path;

use serde::Deserialize;

const RULES: &str = include_str!("../rules/rules.json");
/// yt-dlp/ejs (Unlicense), with meriyah (ISC) and astring (MIT) inside the lib.
const SOLVER_LIB: &str = include_str!("../rules/solver.lib.js");
const SOLVER_CORE: &str = include_str!("../rules/solver.core.js");

#[derive(Clone, Deserialize)]
pub struct Client {
    pub name: String,
    pub id: String,
    pub version: String,
}

#[derive(Clone, Deserialize)]
pub struct Device {
    #[serde(flatten)]
    pub client: Client,
    pub ua: String,
    pub device_make: String,
    pub device_model: String,
    pub os_name: String,
    pub os_version: String,
}

/// A client that only needs its name, and the user agent that belongs to it.
#[derive(Clone, Deserialize)]
pub struct App {
    #[serde(flatten)]
    pub client: Client,
    pub ua: String,
}

#[derive(Clone, Deserialize)]
pub struct PlayerScript {
    pub version_page: String,
    pub path: String,
}

/// The concerts under a video.
#[derive(Clone, Deserialize)]
pub struct Tickets {
    /// What is asked of the page, which is large.
    pub fields: String,
    /// As many as it shows of one artist.
    pub most: usize,
}

#[derive(Clone, Deserialize)]
pub struct Rules {
    /// The date the set was made, as a number: the newer one wins.
    pub version: u32,
    pub ejs: String,
    pub browser_ua: String,
    pub music: Client,
    pub web: Client,
    pub visionos: Device,
    pub android_music: App,
    pub player_script: PlayerScript,
    /// Audio formats, best first.
    pub itags: Vec<u64>,
    /// The same for who wants to save data: the smallest that still sounds well first.
    #[serde(default = "little_itags")]
    pub little_itags: Vec<u64>,
    pub search_songs: String,
    pub search_videos: String,
    /// Playlists that people made.
    #[serde(default = "search_playlists")]
    pub search_playlists: String,
    pub mix_prefix: String,
    pub mix_list_prefix: String,
    pub mix_params: String,
    /// The page with the artists somebody follows.
    #[serde(default = "followed")]
    pub followed: String,
    #[serde(default = "tickets")]
    pub tickets: Tickets,
    #[serde(skip)]
    pub solver_lib: String,
    #[serde(skip)]
    pub solver_core: String,
}

/// For a set of rules from before there was a choice.
fn little_itags() -> Vec<u64> {
    vec![250, 249, 251, 140, 139]
}

// The same for sets from before there were concerts.

fn search_playlists() -> String {
    "EgeKAQQoAEABagwQDhAKEAMQBBAJEAU%3D".into()
}

fn followed() -> String {
    "FEmusic_library_corpus_artists".into()
}

fn tickets() -> Tickets {
    Tickets { fields: "contents".into(), most: 21 }
}

impl Rules {
    pub fn built_in() -> Self {
        Self::from_parts(RULES, SOLVER_LIB.into(), SOLVER_CORE.into()).expect("the built-in rules are valid")
    }

    fn from_parts(json: &str, solver_lib: String, solver_core: String) -> anyhow::Result<Self> {
        Ok(Self { solver_lib, solver_core, ..serde_json::from_str(json)? })
    }

    /// The set in `dir` when it is whole and newer, otherwise the built-in one.
    pub fn load(dir: &Path) -> Self {
        let ours = Self::built_in();
        let read = |name: &str| std::fs::read_to_string(dir.join(name));
        let Ok(json) = read("rules.json") else { return ours };
        let theirs = (|| Self::from_parts(&json, read("solver.lib.js")?, read("solver.core.js")?))();
        match theirs {
            Ok(theirs) if theirs.version > ours.version => {
                log::info!("rules {} from {}", theirs.version, dir.display());
                theirs
            }
            Ok(_) => ours,
            Err(e) => {
                log::warn!("rules in {} not used: {e:#}", dir.display());
                ours
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_and_newer_set_replaces_the_built_in_one() {
        let dir = std::env::temp_dir().join(format!("rules-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ours = Rules::built_in().version;
        let put = |version: u32| {
            let json = RULES.replace(&ours.to_string(), &version.to_string());
            std::fs::write(dir.join("rules.json"), json).unwrap();
        };
        assert_eq!(Rules::load(&dir).version, ours);
        put(ours + 1);
        assert_eq!(Rules::load(&dir).version, ours, "the solver files are missing");
        std::fs::write(dir.join("solver.lib.js"), "lib").unwrap();
        std::fs::write(dir.join("solver.core.js"), "core").unwrap();
        let new = Rules::load(&dir);
        assert_eq!((new.version, new.solver_core.as_str()), (ours + 1, "core"));
        put(ours - 1);
        assert_eq!(Rules::load(&dir).version, ours);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
