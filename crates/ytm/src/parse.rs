//! Reads YouTube Music's answers. The shapes follow Aeri (GPL-3.0), src/ytm.rs at 730d6a0.

use std::sync::Arc;

use model::{Added, Line, Person, Rating, Link, Playlist, Track};
use serde_json::Value;

pub(crate) type Page = (Vec<Track>, Option<String>);

pub(crate) fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub(crate) fn text(v: &Value) -> Option<String> {
    let s: String = arr(&v["runs"]).iter().filter_map(|r| r["text"].as_str()).collect();
    (!s.is_empty()).then_some(s)
}

/// Every value under `key`, however deep.
pub(crate) fn find_all<'a>(v: &'a Value, key: &str) -> Vec<&'a Value> {
    fn walk<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
        match v {
            Value::Object(o) => o.iter().for_each(|(k, v)| {
                if k == key {
                    out.push(v);
                }
                walk(v, key, out);
            }),
            Value::Array(a) => a.iter().for_each(|v| walk(v, key, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(v, key, &mut out);
    out
}

/// "3:22" or "1:02:03", in seconds.
pub(crate) fn duration(s: &str) -> Option<u32> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || p.len() > 2) {
        return None;
    }
    parts.iter().try_fold(0u32, |all, p| Some(all * 60 + p.parse::<u32>().ok()?))
}

/// The widest picture on offer.
pub(crate) fn cover(v: &Value) -> Option<String> {
    let thumbs = arr(&v["thumbnail"]["thumbnails"]);
    thumbs.iter().max_by_key(|t| t["width"].as_u64().unwrap_or(0))?["url"].as_str().map(str::to_owned)
}

/// The artists, album and length in a line of linked words: "A & B • Album • 3:22".
pub(crate) fn byline(line: &[Value], track: &mut Track) {
    for run in line {
        let words = run["text"].as_str().unwrap_or_default();
        let browse = &run["navigationEndpoint"]["browseEndpoint"];
        let link = || Link { name: words.to_owned(), id: browse["browseId"].as_str().map(str::to_owned) };
        match browse["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]["pageType"].as_str() {
            Some("MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL") => track.artists.push(link()),
            Some("MUSIC_PAGE_TYPE_ALBUM") => track.album = Some(link()),
            _ => track.duration_s = track.duration_s.or_else(|| duration(words)),
        }
    }
}

/// The artist of a line where nobody is linked: its first part that isn't a kind of item.
pub(crate) fn unlinked_artist(line: &[Value]) -> Option<Link> {
    let all: String = line.iter().filter_map(|r| r["text"].as_str()).collect();
    let name = all.split('•').map(str::trim).find(|p| !p.is_empty() && !matches!(*p, "Song" | "Video" | "Episode") && duration(p).is_none())?;
    Some(Link { name: name.to_owned(), id: None })
}

/// A song row of a playlist or a search.
pub(crate) fn row(r: &Value) -> Option<Track> {
    let cols: Vec<&Value> = arr(&r["flexColumns"]).iter().map(|c| &c["musicResponsiveListItemFlexColumnRenderer"]["text"]).collect();
    let first = cols.first()?;
    let data = &r["playlistItemData"];
    let id = data["videoId"].as_str().or_else(|| arr(&first["runs"]).iter().find_map(|r| r["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str()))?;
    let mut track = Track {
        id: id.to_owned(),
        title: text(first)?,
        cover: cover(&r["thumbnail"]["musicThumbnailRenderer"]),
        // The id is there in any case; the menu offers to remove the song only where that is allowed.
        set_id: data["playlistSetVideoId"].as_str().filter(|_| !find_all(&r["menu"], "playlistEditEndpoint").is_empty()).map(str::to_owned),
        added: added(r),
        rating: rating(&r["menu"], id),
        duration_s: text(&r["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]["text"]).as_deref().and_then(duration),
        ..Default::default()
    };
    for col in &cols[1..] {
        byline(arr(&col["runs"]), &mut track);
    }
    if track.artists.is_empty() {
        track.artists.extend(cols.get(1).and_then(|c| unlinked_artist(arr(&c["runs"]))));
    }
    Some(track)
}

/// The account's rating of a song, in anything that has its like button.
pub(crate) fn rating(v: &Value, song: &str) -> Option<Rating> {
    let buttons = find_all(v, "likeButtonRenderer");
    let ours = buttons.iter().find(|b| {
        let target = |b: &Value| b["target"]["videoId"].as_str() == Some(song);
        target(b) || arr(&b["serviceEndpoints"]).iter().any(|e| target(&e["likeEndpoint"]))
    })?;
    match ours["likeStatus"].as_str()? {
        "LIKE" => Some(Rating::Like),
        "DISLIKE" => Some(Rating::Dislike),
        "INDIFFERENT" => Some(Rating::None),
        _ => None,
    }
}

/// The new entry's own id, in the answer to an added song. `None`: it was there already.
pub(crate) fn added_entry(v: &Value) -> Option<String> {
    let data = |r: &Value| Some(r["playlistEditVideoAddedResultData"]["setVideoId"].as_str()?.to_owned());
    arr(&v["playlistEditResults"]).iter().find_map(data)
}

/// When a playlist's row came into it, and by whom.
fn added(r: &Value) -> Added {
    // The number YouTube sorts by votes with. Without votes it is the moment the song was
    // added; anything that cannot be a moment of YouTube Music's life is not one.
    const SINCE: u64 = 1_100_000_000;
    let number = &r["playlistItemData"]["voteSortValue"];
    let at = number.as_u64().or_else(|| number.as_str()?.parse().ok()).filter(|t| (SINCE..SINCE * 4).contains(t));
    let stack = &r["contributorsAvatars"]["avatarStackViewModel"];
    let one = &stack["avatars"][0]["avatarViewModel"];
    let id = stack["rendererContext"]["commandContext"]["onTap"]["innertubeCommand"]["browseEndpoint"]["browseId"].as_str();
    let person = |name: &str| Person {
        id: id.unwrap_or(name).to_owned(),
        name: name.to_owned(),
        picture: one["image"]["sources"][0]["url"].as_str().map(str::to_owned),
    };
    Added { at, by: one["accessibilityText"].as_str().map(|n| Arc::new(person(n))) }
}

/// A song of a mix.
fn panel_row(item: &Value) -> Option<Track> {
    let wrapped = &item["playlistPanelVideoWrapperRenderer"]["primaryRenderer"]["playlistPanelVideoRenderer"];
    let r = if wrapped.is_null() { &item["playlistPanelVideoRenderer"] } else { wrapped };
    let mut track = Track {
        id: r["videoId"].as_str()?.to_owned(),
        title: text(&r["title"])?,
        duration_s: text(&r["lengthText"]).as_deref().and_then(duration),
        cover: cover(r),
        ..Default::default()
    };
    let line = arr(&r["longBylineText"]["runs"]);
    byline(line, &mut track);
    if track.artists.is_empty() {
        track.artists.extend(unlinked_artist(line));
    }
    Some(track)
}

fn rows(items: &[Value]) -> Page {
    let tracks = items.iter().filter_map(|i| row(&i["musicResponsiveListItemRenderer"])).collect();
    let next = items.iter().find_map(|i| {
        let e = &i["continuationItemRenderer"]["continuationEndpoint"];
        e["continuationCommand"]["token"]
            .as_str()
            .or_else(|| arr(&e["commandExecutorCommand"]["commands"]).iter().find_map(|c| c["continuationCommand"]["token"].as_str()))
    });
    (tracks, next.map(str::to_owned))
}

pub(crate) fn next_of(shelf: &Value) -> Option<String> {
    shelf["continuations"][0]["nextContinuationData"]["continuation"].as_str().map(str::to_owned)
}

fn shelf(shelf: &Value) -> Page {
    let (tracks, next) = rows(arr(&shelf["contents"]));
    (tracks, next.or_else(|| next_of(shelf)))
}

pub(crate) fn search(v: &Value) -> Vec<Track> {
    let sections = &v["contents"]["tabbedSearchResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]["contents"];
    arr(sections).iter().flat_map(|s| shelf(&s["musicShelfRenderer"]).0).collect()
}

pub(crate) fn mix(v: &Value) -> Vec<Track> {
    let tab = &v["contents"]["singleColumnMusicWatchNextResultsRenderer"]["tabbedRenderer"]["watchNextTabbedResultsRenderer"]["tabs"][0];
    let panel = &tab["tabRenderer"]["content"]["musicQueueRenderer"]["content"]["playlistPanelRenderer"];
    arr(&panel["contents"]).iter().filter_map(panel_row).collect()
}

/// The music video of a song, which a queue pairs with it. After Aeri's `paired_video`.
pub(crate) fn music_video(v: &Value, song: &str) -> Option<String> {
    let is_video = |r: &&Value| find_all(&r["navigationEndpoint"], "musicVideoType").first().is_some_and(|k| **k == "MUSIC_VIDEO_TYPE_OMV");
    let pair = find_all(v, "playlistPanelVideoWrapperRenderer").into_iter().find(|w| w["primaryRenderer"]["playlistPanelVideoRenderer"]["videoId"] == song);
    let others = pair.iter().flat_map(|w| arr(&w["counterpart"])).map(|c| &c["counterpartRenderer"]["playlistPanelVideoRenderer"]);
    let own = find_all(v, "playlistPanelVideoRenderer").into_iter().filter(|r| r["videoId"] == song);
    own.chain(others).find(is_video)?["videoId"].as_str().map(str::to_owned)
}

fn playlist_header(v: &Value) -> &Value {
    let top = &v["contents"]["twoColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]["contents"][0];
    let own = &top["musicEditablePlaylistDetailHeaderRenderer"]["header"]["musicResponsiveHeaderRenderer"];
    if own.is_null() { &top["musicResponsiveHeaderRenderer"] } else { own }
}

/// The page of a song's Lyrics tab. Without lyrics the tab opens nothing.
pub(crate) fn lyrics_page(watch: &Value) -> Option<&str> {
    let tabs = &watch["contents"]["singleColumnMusicWatchNextResultsRenderer"]["tabbedRenderer"]["watchNextTabbedResultsRenderer"]["tabs"];
    arr(tabs).iter().filter(|t| t["tabRenderer"]["unselectable"] != true).find_map(|t| {
        let id = t["tabRenderer"]["endpoint"]["browseEndpoint"]["browseId"].as_str()?;
        id.starts_with("MPLY").then_some(id)
    })
}

/// The lines of a Lyrics tab as the phone app gets it. `None` unless each has its time.
pub(crate) fn timed_lyrics(v: &Value) -> Option<Vec<Line>> {
    /// Nobody sings for this long: a new verse comes after it.
    const VERSE_MS: u32 = 2_500;
    let data = &v["contents"]["elementRenderer"]["newElement"]["type"]["componentType"]["model"]["timedLyricsModel"]["lyricsData"]["timedLyricsData"];
    let ms = |v: &Value| v.as_str()?.parse::<u32>().ok();
    let mut lines: Vec<Line> = vec![];
    let mut pause = true;
    for l in arr(data) {
        let (start_ms, end_ms) = (ms(&l["cueRange"]["startTimeMilliseconds"])?, ms(&l["cueRange"]["endTimeMilliseconds"])?);
        let text = l["lyricLine"].as_str()?.trim();
        // A note stands for a stretch without words.
        if text.is_empty() || text == "♪" {
            pause = true;
            continue;
        }
        let verse = pause || lines.last().is_some_and(|b| start_ms >= b.end_ms + VERSE_MS);
        lines.push(Line { start_ms, end_ms: end_ms.max(start_ms), text: text.to_owned(), verse });
        pause = false;
    }
    let in_order = lines.windows(2).all(|w| w[0].start_ms <= w[1].start_ms);
    // All at one time is how untimed ones come.
    let spread = lines.first().zip(lines.last()).is_some_and(|(a, b)| lines.len() == 1 || a.start_ms < b.start_ms);
    (in_order && spread).then_some(lines)
}

pub(crate) fn plain_lyrics(v: &Value) -> String {
    let sections = arr(&v["contents"]["sectionListRenderer"]["contents"]).iter();
    sections.flat_map(|s| arr(&s["musicDescriptionShelfRenderer"]["description"]["runs"])).filter_map(|r| r["text"].as_str()).collect()
}

/// A playlist's title and first page. `None` when the answer has no playlist in it.
pub(crate) fn playlist(v: &Value) -> Option<(String, Page)> {
    let list = &v["contents"]["twoColumnBrowseResultsRenderer"]["secondaryContents"]["sectionListRenderer"]["contents"][0];
    let list = if list["musicPlaylistShelfRenderer"].is_null() { &list["musicShelfRenderer"] } else { &list["musicPlaylistShelfRenderer"] };
    Some((text(&playlist_header(v)["title"])?, shelf(list)))
}

pub(crate) fn playlist_cover(v: &Value) -> Option<String> {
    cover(&playlist_header(v)["thumbnail"]["musicThumbnailRenderer"])
}

/// The "2,457 songs" (or "tracks") under the title. We always ask in English.
pub(crate) fn playlist_count(v: &Value) -> Option<usize> {
    arr(&playlist_header(v)["secondSubtitle"]["runs"]).iter().find_map(|r| {
        let (number, what) = r["text"].as_str()?.trim().split_once(' ')?;
        ["song", "songs", "track", "tracks"].contains(&what).then(|| number.replace(',', "").parse().ok())?
    })
}

pub(crate) fn playlist_more(v: &Value) -> Option<Page> {
    let appended = &v["onResponseReceivedActions"][0]["appendContinuationItemsAction"]["continuationItems"];
    if appended.is_array() {
        return Some(rows(arr(appended)));
    }
    let more = &v["continuationContents"];
    // After the last songs of a mix YouTube offers one more page, and then has nothing for it.
    if v["onResponseReceivedActions"].is_null() && more.is_null() && v["contents"].is_null() && !v["trackingParams"].is_null() {
        return Some((vec![], None));
    }
    let more = if more["musicPlaylistShelfContinuation"].is_null() { &more["musicShelfContinuation"] } else { &more["musicPlaylistShelfContinuation"] };
    (!more.is_null()).then(|| shelf(more))
}

fn cards(items: &[Value]) -> Vec<Playlist> {
    items
        .iter()
        .map(|i| &i["musicTwoRowItemRenderer"])
        .filter_map(|r| {
            // "New playlist" is a card too, but opens nothing.
            let id = r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str()?;
            let own = !find_all(&r["menu"], "playlistEditorEndpoint").is_empty();
            Some(Playlist {
                id: id.strip_prefix("VL").unwrap_or(id).to_owned(),
                title: text(&r["title"])?,
                subtitle: text(&r["subtitle"]).unwrap_or_default(),
                cover: cover(&r["thumbnailRenderer"]["musicThumbnailRenderer"]),
                own,
                adds: own,
            })
        })
        .collect()
}

pub(crate) fn library(v: &Value) -> (Vec<Playlist>, Option<String>) {
    let more = &v["continuationContents"]["gridContinuation"];
    if !more.is_null() {
        return (cards(arr(&more["items"])), next_of(more));
    }
    let tab = &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"];
    let grids: Vec<&Value> = arr(&tab["sectionListRenderer"]["contents"]).iter().flat_map(|s| find_all(s, "gridRenderer")).collect();
    (grids.iter().flat_map(|g| cards(arr(&g["items"]))).collect(), grids.iter().find_map(|g| next_of(g)))
}

/// The playlists YouTube offers under "Save to playlist", by id: the account can put songs into them.
pub(crate) fn open_to_songs(v: &Value) -> Vec<&str> {
    find_all(v, "playlistAddToOptionRenderer").iter().filter_map(|o| o["playlistId"].as_str()).map(|id| id.strip_prefix("VL").unwrap_or(id)).collect()
}

/// Whether YouTube took the request as signed out.
pub(crate) fn signed_out(v: &Value) -> bool {
    arr(&v["responseContext"]["serviceTrackingParams"])
        .iter()
        .flat_map(|s| arr(&s["params"]))
        .any(|p| p["key"] == "logged_in" && p["value"] == "0")
}

/// The name in the account menu; `None` when it isn't a signed-in account's.
pub(crate) fn account_name(menu: &Value) -> Option<String> {
    text(&find_all(menu, "activeAccountHeaderRenderer").first()?["accountName"])
}

/// What tells the account from others of the same name, and its picture.
pub(crate) fn account_face(menu: &Value) -> (String, Option<String>) {
    let found = find_all(menu, "activeAccountHeaderRenderer");
    let Some(h) = found.first() else { return Default::default() };
    let handle = text(&h["channelHandle"]).or_else(|| text(&h["email"])).unwrap_or_default();
    (handle, h["accountPhoto"]["thumbnails"][0]["url"].as_str().map(str::to_owned))
}

/// Whether the account menu is a YouTube Music Premium member's: it offers "Paid
/// memberships" and no upgrade. Told by icons and ids, never by translated words.
pub(crate) fn music_premium(menu: &Value) -> bool {
    let icons = find_all(menu, "iconType");
    let pages = find_all(menu, "browseId");
    let has = |icon: &str, page: &str| icons.iter().any(|i| **i == *icon) || pages.iter().any(|p| **p == *page);
    account_name(menu).is_some() && !has("UNLIMITED", "SPunlimited") && has("MONETIZATION_ON", "SPmemberships")
}

/// Whether youtube.com shows its Premium logo.
pub(crate) fn youtube_premium(home: &Value) -> bool {
    let logo = &home["topbar"]["desktopTopbarRenderer"]["logo"]["topbarLogoRenderer"];
    logo["iconImage"]["iconType"] == "YOUTUBE_PREMIUM_LOGO" || logo["tooltipText"].to_string().to_lowercase().contains("premium")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn link(words: &str, id: &str, kind: &str) -> Value {
        json!({"text": words, "navigationEndpoint": {"browseEndpoint": {"browseId": id,
            "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": kind}}}}})
    }

    fn song_row() -> Value {
        let col = |runs: Value| json!({"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": runs}}});
        json!({"musicResponsiveListItemRenderer": {
            "playlistItemData": {"videoId": "vid1", "playlistSetVideoId": "SET1"},
            "menu": {"menuRenderer": {"items": [{"menuServiceItemRenderer": {"serviceEndpoint": {"playlistEditEndpoint": {"actions": [{"action": "ACTION_REMOVE_VIDEO"}]}}}}]}},
            "thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": "small", "width": 60}, {"url": "big", "width": 120}]}}},
            "flexColumns": [
                col(json!([{"text": "Song one"}])),
                col(json!([link("A", "UC1", "MUSIC_PAGE_TYPE_ARTIST"), {"text": " & "}, link("B", "UC2", "MUSIC_PAGE_TYPE_ARTIST"), {"text": " • "},
                    link("Album", "MPRE1", "MUSIC_PAGE_TYPE_ALBUM"), {"text": " • "}, {"text": "3:22"}])),
            ]}})
    }

    #[test]
    fn reads_lengths_only_where_there_is_one() {
        assert_eq!((duration("3:22"), duration("1:02:03"), duration("2:3:4:5"), duration("2021"), duration("a:10")), (Some(202), Some(3723), None, None, None));
    }

    #[test]
    fn reads_a_song_row_whole() {
        let t = row(&song_row()["musicResponsiveListItemRenderer"]).unwrap();
        assert_eq!((t.id.as_str(), t.title.as_str(), t.artist_names().as_str()), ("vid1", "Song one", "A, B"));
        assert_eq!((t.album.unwrap().name.as_str(), t.duration_s, t.cover.as_deref(), t.set_id.as_deref()), ("Album", Some(202), Some("big"), Some("SET1")));
    }

    #[test]
    fn reads_who_added_a_song_and_when() {
        let mut r = song_row()["musicResponsiveListItemRenderer"].clone();
        assert_eq!(row(&r).unwrap().added, Added::default());
        r["playlistItemData"]["voteSortValue"] = json!(1798261313);
        r["contributorsAvatars"] = json!({"avatarStackViewModel": {
            "avatars": [{"avatarViewModel": {"accessibilityText": "Somebody", "image": {"sources": [{"url": "face"}]}}}],
            "rendererContext": {"commandContext": {"onTap": {"innertubeCommand": {"browseEndpoint": {"browseId": "UC9"}}}}}}});
        let a = row(&r).unwrap().added;
        assert_eq!((a.at, a.by.as_deref()), (Some(1798261313), Some(&Person { id: "UC9".into(), name: "Somebody".into(), picture: Some("face".into()) })));
        r["playlistItemData"]["voteSortValue"] = json!(3);
        assert_eq!(row(&r).unwrap().added.at, None);
    }

    #[test]
    fn reads_ratings_and_new_entries() {
        let button = |song: &str, status: &str| json!({"menuRenderer": {"topLevelButtons": [{"likeButtonRenderer": {"likeStatus": status,
            "serviceEndpoints": [{"likeEndpoint": {"status": "LIKE", "target": {"videoId": song}}}]}}]}});
        assert_eq!(rating(&button("a", "LIKE"), "a"), Some(Rating::Like));
        assert_eq!(rating(&button("a", "INDIFFERENT"), "a"), Some(Rating::None));
        assert_eq!(rating(&button("b", "DISLIKE"), "a"), None);
        assert_eq!(rating(&json!({}), "a"), None);
        let answer = json!({"status": "STATUS_SUCCEEDED", "playlistEditResults": [{"playlistEditVideoAddedResultData": {"videoId": "a", "setVideoId": "S1"}}]});
        assert_eq!(added_entry(&answer).as_deref(), Some("S1"));
        assert_eq!(added_entry(&json!({"status": "STATUS_SUCCEEDED"})), None);
    }

    #[test]
    fn an_unlinked_artist_still_has_a_name() {
        let line = json!([{"text": "Video"}, {"text": " • "}, {"text": "Some Band"}, {"text": " • "}, {"text": "4:00"}]);
        assert_eq!(unlinked_artist(arr(&line)).unwrap().name, "Some Band");
    }

    #[test]
    fn a_song_leads_to_its_music_video() {
        let one = |id: &str, kind: &str| json!({"playlistPanelVideoRenderer": {"videoId": id, "navigationEndpoint": {"watchEndpoint": {"videoId": id,
            "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": format!("MUSIC_VIDEO_TYPE_{kind}")}}}}}});
        let pair = json!({"contents": [{"playlistPanelVideoWrapperRenderer": {"primaryRenderer": one("a", "ATV"), "counterpart": [{"counterpartRenderer": one("b", "OMV")}]}}, one("c", "OMV"), one("d", "ATV")]});
        assert_eq!(music_video(&pair, "a").as_deref(), Some("b"));
        assert_eq!(music_video(&pair, "c").as_deref(), Some("c"), "it is one itself");
        assert_eq!(music_video(&pair, "d"), None);
    }

    #[test]
    fn reads_a_playlist_and_its_next_page() {
        let next = json!({"continuationItemRenderer": {"continuationEndpoint": {"continuationCommand": {"token": "NEXT"}}}});
        let v = json!({"contents": {"twoColumnBrowseResultsRenderer": {
            "tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [{"musicEditablePlaylistDetailHeaderRenderer": {
                "header": {"musicResponsiveHeaderRenderer": {"title": {"runs": [{"text": "Mine"}]},
                "secondSubtitle": {"runs": [{"text": "12 views"}, {"text": " • "}, {"text": "2,457 songs"}, {"text": " • "}, {"text": "150+ hours"}]}}}}}]}}}}],
            "secondaryContents": {"sectionListRenderer": {"contents": [{"musicPlaylistShelfRenderer": {"contents": [song_row(), next]}}]}}}}});
        let (title, (tracks, token)) = playlist(&v).unwrap();
        assert_eq!((title.as_str(), tracks.len(), token.as_deref()), ("Mine", 1, Some("NEXT")));
        assert_eq!(playlist_count(&v), Some(2457));
        let more = json!({"onResponseReceivedActions": [{"appendContinuationItemsAction": {"continuationItems": [song_row(), song_row()]}}]});
        let (tracks, token) = playlist_more(&more).unwrap();
        assert_eq!((tracks.len(), token), (2, None));
        assert!(playlist(&json!({})).is_none() && playlist_more(&json!({})).is_none());
        assert_eq!(playlist_more(&json!({"trackingParams": "x"})), Some((vec![], None)), "a mix ends with an empty answer");
        assert!(playlist_more(&json!({"trackingParams": "x", "continuationContents": {"other": {}}})).is_none(), "a page of another shape is no end");
    }

    #[test]
    fn reads_the_library_without_the_new_playlist_card() {
        let card = json!({"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "Road"}]}, "subtitle": {"runs": [{"text": "12 songs"}]},
            "navigationEndpoint": {"browseEndpoint": {"browseId": "VLPL1"}},
            "menu": {"menuRenderer": {"items": [{"menuNavigationItemRenderer": {"navigationEndpoint": {"playlistEditorEndpoint": {}}}}]}}}});
        let new = json!({"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "New playlist"}]}, "navigationEndpoint": {"createPlaylistEndpoint": {}}}});
        let v = json!({"contents": {"singleColumnBrowseResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [
            {"gridRenderer": {"items": [new, card], "continuations": [{"nextContinuationData": {"continuation": "T"}}]}}]}}}}]}}});
        let (lists, token) = library(&v);
        assert_eq!((lists.len(), lists[0].id.as_str(), lists[0].title.as_str(), token.as_deref()), (1, "PL1", "Road", Some("T")));
        assert!(lists[0].own && lists[0].adds);
    }

    #[test]
    fn a_shared_playlist_takes_songs_and_gives_back_only_ones_own() {
        let v = json!({"contents": [{"addToPlaylistRenderer": {"playlists": [{"playlistAddToOptionRenderer": {"playlistId": "LM"}}, {"playlistAddToOptionRenderer": {"playlistId": "PL1"}}]}}]});
        assert_eq!(open_to_songs(&v), ["LM", "PL1"]);
        let mut theirs = song_row();
        let r = &mut theirs["musicResponsiveListItemRenderer"];
        r["menu"] = json!({});
        r["contributorsAvatars"] = json!({"avatarStackViewModel": {"avatars": [{"avatarViewModel": {"accessibilityText": "Sam"}}]}});
        assert!(!row(r).unwrap().can_go());
        assert!(row(&song_row()["musicResponsiveListItemRenderer"]).unwrap().can_go());
    }

    #[test]
    fn reads_timed_lyrics_or_none() {
        let line = |a: &str, b: &str, t: &str| json!({"lyricLine": t, "cueRange": {"startTimeMilliseconds": a, "endTimeMilliseconds": b}});
        let page = |l: Value| json!({"contents": {"elementRenderer": {"newElement": {"type": {"componentType": {"model": {"timedLyricsModel": {"lyricsData": {"timedLyricsData": l}}}}}}}}});
        let got = timed_lyrics(&page(json!([line("0", "900", "♪"), line("1000", "3000", "One"), line("3000", "4000", "Two "), line("7000", "9000", "Three")]))).unwrap();
        assert_eq!(got.iter().map(|l| (l.start_ms, l.text.as_str(), l.verse)).collect::<Vec<_>>(), [(1000, "One", true), (3000, "Two", false), (7000, "Three", true)]);
        assert!(timed_lyrics(&page(json!([line("0", "0", "One"), line("0", "0", "Two")]))).is_none());
        assert!(timed_lyrics(&page(json!([line("0", "", "One")]))).is_none());
        assert!(timed_lyrics(&json!({})).is_none());
    }

    #[test]
    fn an_account_has_a_face() {
        let menu = json!({"header": {"activeAccountHeaderRenderer": {"accountName": {"runs": [{"text": "Me"}]},
            "channelHandle": {"runs": [{"text": "@me"}]}, "accountPhoto": {"thumbnails": [{"url": "face"}]}}}});
        assert_eq!(account_face(&menu), ("@me".into(), Some("face".into())));
        assert_eq!(account_face(&json!({})), (String::new(), None));
    }

    #[test]
    fn the_music_only_plan_counts_as_premium() {
        let menu = |links: Value| json!({"header": {"activeAccountHeaderRenderer": {"accountName": {"runs": [{"text": "Me"}]}}}, "links": links});
        let link = |icon: &str, page: &str| json!({"icon": {"iconType": icon}, "browseEndpoint": {"browseId": page}});
        assert!(music_premium(&menu(json!([link("MONETIZATION_ON", "SPmemberships")]))));
        assert!(!music_premium(&menu(json!([link("MONETIZATION_ON", "SPmemberships"), link("UNLIMITED", "SPunlimited")]))));
        assert!(!music_premium(&menu(json!([]))));
        assert!(!music_premium(&json!({"links": [link("MONETIZATION_ON", "SPmemberships")]})));
    }
}
