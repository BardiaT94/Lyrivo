//! Which song is this? A few seconds of sound in, its name out. Shazam's service is asked, as
//! SongRec (GPL-3.0) does it: it gets a [`Mark`] of the sound, not the sound.

mod mark;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context as _;
pub use mark::{Mark, RATE};
use serde_json::{Value, json};

const TAG: &str = "https://amp.shazam.com/discovery/v5/en/US/android/-/tag";
const HOW: &str = "sync=true&webv3=true&sampling=true&connected=&shazamapiversion=v3&sharehub=true&video=v3";
const WHO: &str = concat!("Lyrivo/", env!("CARGO_PKG_VERSION"), " (https://github.com/BardiaT94/Lyrivo)");

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub title: String,
    pub artist: String,
}

pub struct Service {
    http: reqwest::Client,
}

impl Service {
    pub fn new() -> anyhow::Result<Service> {
        let b = reqwest::Client::builder().user_agent(WHO).http1_only().connect_timeout(Duration::from_secs(8)).timeout(Duration::from_secs(12));
        // Without them reqwest panics on Android at the first request.
        #[cfg(target_os = "android")]
        let b = b.tls_certs_only(webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().filter_map(|c| reqwest::Certificate::from_der(c).ok()));
        Ok(Service { http: b.build()? })
    }

    /// The song with this mark; `None` when nobody knows it, or not from so little of it.
    pub async fn find(&self, mark: &Mark) -> anyhow::Result<Option<Found>> {
        let at = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
        let body = json!({ "signature": { "samplems": mark.ms(), "timestamp": at, "uri": mark.uri() }, "timestamp": at, "timezone": "UTC" });
        let url = format!("{TAG}/{}/{}?{HOW}", uuid()?.to_uppercase(), uuid()?);
        let answer = self.http.post(url).header("Content-Language", "en_US").json(&body).send().await?;
        anyhow::ensure!(answer.status() != 429, "too many songs were asked for from this network; try again in a few minutes");
        let answer: Value = answer.error_for_status()?.json().await?;
        read(&answer)
    }
}

/// Whether it is the connection that is missing.
pub fn offline(e: &anyhow::Error) -> bool {
    e.downcast_ref::<reqwest::Error>().is_some_and(|e| e.is_connect() || e.is_timeout())
}

fn read(answer: &Value) -> anyhow::Result<Option<Found>> {
    let Some(track) = answer.get("track") else {
        anyhow::ensure!(answer.get("matches").is_some_and(Value::is_array), "the service for songs gave an answer nobody understands");
        return Ok(None);
    };
    let text = |name: &str| track[name].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
    Ok(Some(Found { title: text("title").context("the song that was found has no title")?, artist: text("subtitle").unwrap_or_default() }))
}

fn uuid() -> anyhow::Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
    (b[6], b[8]) = (b[6] & 0x0f | 0x40, b[8] & 0x3f | 0x80);
    let h: String = b.iter().map(|b| format!("{b:02x}")).collect();
    Ok([&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_a_song_or_nothing() {
        let song = json!({"matches": [{"id": "1", "offset": 60.0}], "track": {"title": "Paper Boats", "subtitle": "Nora Vale", "key": "1"}});
        assert_eq!(read(&song).unwrap(), Some(Found { title: "Paper Boats".into(), artist: "Nora Vale".into() }));
        assert_eq!(read(&json!({"matches": [], "tagid": "x", "retryms": 5000})).unwrap(), None);
        assert!(read(&json!({"error": "no"})).is_err());
        assert!(read(&json!({"matches": [], "track": {"subtitle": "Nora Vale"}})).is_err());
    }

    #[test]
    fn ids_are_as_they_should_be() {
        let id = uuid().unwrap();
        assert_eq!((id.len(), &id[14..15], id.matches('-').count()), (36, "4", 4));
        assert_ne!(id, uuid().unwrap());
    }
}
