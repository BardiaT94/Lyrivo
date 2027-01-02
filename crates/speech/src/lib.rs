//! Words that somebody says, through the speech service of the system: Apple's, on a Mac and an
//! iPhone. Nothing to download and no key. Other systems have none that a program can ask; on Android
//! the phone's own window does it, in `android/app`.

#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(target_vendor = "apple")]
pub use apple::{Listener, allowed, language};

#[cfg(not(target_vendor = "apple"))]
mod none;
#[cfg(not(target_vendor = "apple"))]
pub use none::{Listener, allowed, language};

/// What was understood so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub words: String,
    /// Nothing more comes.
    pub done: bool,
    /// Why not, in the system's words, for the log.
    pub error: Option<String>,
}

/// Which of the languages the service knows fits best to those somebody uses, the dearest first. Names
/// as "en-US".
#[cfg_attr(not(target_vendor = "apple"), allow(dead_code))]
fn best(wanted: &[String], known: &[String]) -> Option<String> {
    let plain = |l: &str| l.replace('_', "-");
    let tongue = |l: &str| plain(l).split('-').next().unwrap_or_default().to_lowercase();
    for w in wanted {
        // "zh-Hant-TW" is "zh-TW" there.
        let ends = (tongue(w), plain(w).rsplit('-').next().unwrap_or_default().to_lowercase());
        if let Some(k) = known.iter().find(|k| (tongue(k), plain(k).rsplit('-').next().unwrap_or_default().to_lowercase()) == ends) {
            return Some(k.clone());
        }
        // English as in Iran is not known, but English is: most names of songs are spoken as Americans do.
        let same: Vec<_> = known.iter().filter(|k| tongue(k) == tongue(w)).collect();
        if let Some(k) = same.iter().find(|k| plain(k) == "en-US").or(same.first()) {
            return Some((*k).clone());
        }
    }
    known.iter().find(|k| plain(k) == "en-US").cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_language_is_taken() {
        let known: Vec<String> = ["de-DE", "en-AU", "en-US", "fr-CA", "fr-FR", "zh-CN", "zh-TW"].map(String::from).into();
        let pick = |wanted: &[&str]| best(&wanted.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>(), &known);
        assert_eq!(pick(&["fr-FR"]).as_deref(), Some("fr-FR"));
        assert_eq!(pick(&["en-IR", "de-DE"]).as_deref(), Some("en-US"));
        assert_eq!(pick(&["zh-Hant-TW"]).as_deref(), Some("zh-TW"));
        // Apple knows no Persian: the next one somebody uses, and English at last.
        assert_eq!(pick(&["fa-IR", "de-AT"]).as_deref(), Some("de-DE"));
        assert_eq!(pick(&["fa-IR"]).as_deref(), Some("en-US"));
        assert_eq!(best(&["fa-IR".into()], &[]), None);
    }
}
