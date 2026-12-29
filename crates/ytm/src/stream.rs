//! Adapted from Aeri (GPL-3.0), src/innertube.rs and src/webmusic.rs at 730d6a0.
//! Finds a song's audio file in a player answer.

use base64::Engine;
use model::{Address, Stream};
use reqwest::Url;
use serde_json::Value;

use crate::between;
use crate::parse::arr;
use crate::solver::{Player, Solver};

/// A video's original audio says so in `xtags`, a protobuf in URL-safe base64; a dub has
/// `acont=dubbed` there.
fn is_original(xtags: &str) -> bool {
    const PAIR: &[u8] = b"\x05acont\x12\x08original";
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(xtags.trim_end_matches('=')).is_ok_and(|b| b.windows(PAIR.len()).any(|w| w == PAIR))
}

/// The best format of `itags`, in the song's own language where it is dubbed.
fn pick<'a>(formats: &'a [Value], itags: &[u64]) -> Option<&'a Value> {
    itags.iter().find_map(|itag| {
        let same = || formats.iter().filter(|f| f["itag"] == *itag);
        same().find(|f| f["xtags"].as_str().is_some_and(is_original)).or_else(|| same().find(|f| f["audioTrack"]["audioIsDefault"] == true)).or_else(|| same().next())
    })
}

fn loudness(resp: &Value, format: &Value) -> Option<f32> {
    format["loudnessDb"].as_f64().map(|v| v as f32).or_else(|| {
        let a = &resp["playerConfig"]["audioConfig"];
        let track = a["trackAbsoluteLoudnessLkfs"].as_f64().or_else(|| a["perceptualLoudnessDb"].as_f64())?;
        Some((track - a["loudnessTargetLkfs"].as_f64().unwrap_or(-14.0)) as f32)
    })
}

/// The answer's audio, and the address as it came: plain, or still with its challenge.
pub(crate) fn choose(resp: &Value, itags: &[u64], ua: &str, client: &'static str) -> anyhow::Result<(Stream, Option<String>)> {
    let status = &resp["playabilityStatus"];
    anyhow::ensure!(status["status"] == "OK", "{}: {}", status["status"].as_str().unwrap_or("no status"), status["reason"].as_str().unwrap_or("no reason given"));
    let f = pick(arr(&resp["streamingData"]["adaptiveFormats"]), itags).ok_or_else(|| anyhow::anyhow!("no audio in the answer"))?;
    let number = |v: &Value| v.as_str().and_then(|s| s.parse::<u64>().ok());
    let cipher = f["signatureCipher"].as_str().map(str::to_owned);
    let url = f["url"].as_str().map(str::to_owned);
    anyhow::ensure!(url.is_some() || cipher.is_some(), "the audio has no address");
    let stream = Stream {
        address: Address::File { url: url.unwrap_or_default(), size: number(&f["contentLength"]).ok_or_else(|| anyhow::anyhow!("the audio's size is unknown"))? },
        user_agent: ua.to_owned(),
        duration_ms: number(&f["approxDurationMs"]).unwrap_or(0),
        loudness_db: loudness(resp, f),
        opus: f["mimeType"].as_str().is_some_and(|m| m.starts_with("audio/webm")),
        itag: f["itag"].as_u64().unwrap_or(0) as u32,
        bitrate: f["averageBitrate"].as_u64().or(f["bitrate"].as_u64()).unwrap_or(0),
        client,
    };
    Ok((stream, cipher))
}

/// The stream with the challenges on its address solved.
pub(crate) async fn solved(solver: &Solver, player: &Player, mut stream: Stream, cipher: Option<String>) -> anyhow::Result<Stream> {
    let Address::File { url: plain, .. } = &mut stream.address else { return Ok(stream) };
    let mut challenge = None;
    if let Some(c) = cipher {
        // `s=<challenge>&sp=<parameter>&url=<address>`
        let q: Vec<(String, String)> = Url::parse(&format!("http://x/?{c}"))?.query_pairs().into_owned().collect();
        let get = |k: &str| q.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        *plain = get("url").ok_or_else(|| anyhow::anyhow!("no address in the cipher"))?;
        let s = get("s").ok_or_else(|| anyhow::anyhow!("no signature in the cipher"))?;
        challenge = Some((s, get("sp").unwrap_or_else(|| "signature".into())));
    }
    let mut url = Url::parse(plain).map_err(|_| anyhow::anyhow!("the address is not one"))?;
    let mut pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    let n = pairs.iter().find(|(k, _)| k == "n").map(|(_, v)| v.clone());
    let (n, sig) = solver.solve(player, n, challenge.as_ref().map(|(s, _)| s.clone())).await?;
    if let Some(n) = n {
        pairs.iter_mut().filter(|(k, _)| k == "n").for_each(|(_, v)| v.clone_from(&n));
    }
    if let (Some(sig), Some((_, name))) = (sig, challenge) {
        pairs.push((name, sig));
    }
    url.query_pairs_mut().clear().extend_pairs(pairs);
    *plain = url.into();
    Ok(stream)
}

/// The AAC playlist's address in an HLS master playlist: group 234, what itag 140 is as a
/// file. `track` is the one to take where the song is dubbed.
pub(crate) fn hls_audio(master: &str, track: Option<&str>) -> Option<String> {
    let lists = || master.lines().filter(|l| l.starts_with("#EXT-X-MEDIA:") && l.contains("GROUP-ID=\"234\"") && l.contains("URI=\""));
    let named = track.map(|t| format!("YT-EXT-AUDIO-CONTENT-ID=\"{t}\""));
    let line = named.and_then(|n| lists().find(|l| l.contains(&n))).or_else(|| lists().next())?;
    Some(between(line, "URI=\"", "\"")?.to_owned())
}

/// Each segment's start in ms and its address. `None` when the playlist isn't whole, as a
/// live broadcast's never is.
pub(crate) fn hls_segments(list: &str) -> Option<Vec<(u64, String)>> {
    let (mut segments, mut at, mut length) = (Vec::new(), 0.0, 0.0);
    for line in list.lines().map(str::trim) {
        if let Some(d) = line.strip_prefix("#EXTINF:") {
            length = d.split(',').next()?.trim().parse::<f64>().ok()?;
        } else if line.starts_with("https://") {
            segments.push(((at * 1000.0_f64).round() as u64, line.to_owned()));
            at += length;
        }
    }
    (list.contains("#EXT-X-ENDLIST") && !segments.is_empty()).then_some(segments)
}

/// What an HLS stream needs from the player answer: the master playlist's address, and
/// which track is the original.
pub(crate) fn hls_master(resp: &Value) -> Option<(String, Option<String>)> {
    let aac = pick(arr(&resp["streamingData"]["adaptiveFormats"]), &[140]);
    let track = aac.and_then(|f| f["audioTrack"]["id"].as_str()).map(str::to_owned);
    Some((resp["streamingData"]["hlsManifestUrl"].as_str()?.to_owned(), track))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn format(itag: u64, extra: Value) -> Value {
        let mut f = json!({"itag": itag, "url": "https://x/", "contentLength": "10", "approxDurationMs": "1000", "bitrate": 5,
            "mimeType": if matches!(itag, 774 | 251) { "audio/webm; codecs=\"opus\"" } else { "audio/mp4" }});
        f.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        f
    }

    #[test]
    fn takes_the_best_format_and_the_original_language() {
        let best = [774, 141, 251, 140, 139];
        let ok = |formats: Value| json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": formats}});
        let itag = |v: &Value| choose(v, &best, "ua", "test").map(|(s, _)| (s.itag, s.opus)).unwrap();
        assert_eq!(itag(&ok(json!([format(140, json!({})), format(251, json!({})), format(774, json!({}))]))), (774, true));
        assert_eq!(itag(&ok(json!([format(140, json!({})), format(141, json!({}))]))), (141, false));
        let dub = format(251, json!({"url": "https://dub/", "audioTrack": {"audioIsDefault": false}}));
        let own = format(251, json!({"url": "https://own/", "audioTrack": {"audioIsDefault": true}}));
        let picked = choose(&ok(json!([dub, own])), &best, "ua", "test").unwrap().0;
        assert!(matches!(picked.address, Address::File { url, size: 10 } if url == "https://own/"));
    }

    #[test]
    fn reads_hls_playlists() {
        let line = |group: &str, id: &str| format!("#EXT-X-MEDIA:URI=\"https://{group}{id}\",TYPE=AUDIO,GROUP-ID=\"{group}\",YT-EXT-AUDIO-CONTENT-ID=\"{id}\"");
        let master = [line("233", "en.4"), line("234", "de.3"), line("234", "en.4")].join("\n");
        assert_eq!(hls_audio(&master, Some("en.4")).as_deref(), Some("https://234en.4"));
        assert_eq!(hls_audio(&master, None).as_deref(), Some("https://234de.3"));
        let list = "#EXTM3U\n#EXTINF:5.005,\nhttps://a\n#EXTINF:4.5,\nhttps://b\n";
        assert_eq!(hls_segments(list), None);
        let whole = format!("{list}#EXT-X-ENDLIST\n");
        assert_eq!(hls_segments(&whole).unwrap(), [(0, "https://a".to_owned()), (5005, "https://b".to_owned())]);
    }

    #[test]
    fn a_refusal_says_why() {
        let v = json!({"playabilityStatus": {"status": "LOGIN_REQUIRED", "reason": "Sign in to confirm you're not a bot"}});
        let e = choose(&v, &[251], "ua", "test").err().unwrap().to_string();
        assert!(e.contains("LOGIN_REQUIRED") && e.contains("not a bot"));
    }
}
