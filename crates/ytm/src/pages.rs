//! Reads the pages that are more than one list: Home, the charts, an artist, an album, and
//! a search over everything. We always ask in English, so headings can be told by words.

use base64::Engine as _;
use model::{Album, Artist, Card, Charts, Country, Credit, Found, Kind, Link, Mood, MoodGroup, Release, Shelf, Track};
use serde_json::Value;

use crate::parse::{arr, byline, cover, find_all, next_of, row, text, unlinked_artist};

fn sections(v: &Value) -> &Value {
    let more = &v["continuationContents"]["sectionListContinuation"];
    if more.is_null() { &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"] } else { more }
}

fn page_type(browse: &Value) -> &str {
    browse["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]["pageType"].as_str().unwrap_or_default()
}

/// What a link to a page opens. `None` for what Lyrivo has no page for, as podcasts.
fn opens(browse: &Value) -> Option<(Kind, String)> {
    let id = browse["browseId"].as_str()?;
    let kind = match page_type(browse) {
        "MUSIC_PAGE_TYPE_PLAYLIST" => Kind::Playlist,
        "MUSIC_PAGE_TYPE_ALBUM" => Kind::Album,
        "MUSIC_PAGE_TYPE_ARTIST" => Kind::Artist,
        _ => return None,
    };
    let id = if kind == Kind::Playlist { id.strip_prefix("VL").unwrap_or(id) } else { id };
    Some((kind, id.to_owned()))
}

/// The line under a card, without the word that says what kind of card it is.
fn under(subtitle: Option<String>) -> String {
    let s = subtitle.unwrap_or_default();
    let s = ["Playlist • ", "Artist • ", "Chart • "].iter().find_map(|k| s.strip_prefix(k)).unwrap_or(&s);
    // Short, as a card is narrow.
    s.strip_suffix(" monthly audience").map_or_else(|| s.to_owned(), |n| format!("{n} listeners"))
}

/// A card with its picture above its words.
fn card(item: &Value) -> Option<Card> {
    let r = &item["musicTwoRowItemRenderer"];
    let (title, cover) = (text(&r["title"])?, cover(&r["thumbnailRenderer"]["musicThumbnailRenderer"]));
    let subtitle = under(text(&r["subtitle"]));
    let to = &r["navigationEndpoint"];
    if let Some(id) = to["watchEndpoint"]["videoId"].as_str() {
        let line = arr(&r["subtitle"]["runs"]);
        let mut song = Track { id: id.to_owned(), title: title.clone(), cover: cover.clone(), ..Default::default() };
        byline(line, &mut song);
        if song.artists.is_empty() {
            song.artists.extend(unlinked_artist(line));
        }
        let subtitle = song.artist_names();
        return Some(Card { kind: Kind::Song, id: id.to_owned(), title, subtitle, cover, song: Some(song.into()) });
    }
    let (kind, id) = opens(&to["browseEndpoint"])?;
    Some(Card { kind, id, title, subtitle, cover, song: None })
}

/// The same as a row, with its picture beside its words.
fn card_row(item: &Value) -> Option<Card> {
    let r = &item["musicResponsiveListItemRenderer"];
    let (kind, id) = opens(&r["navigationEndpoint"]["browseEndpoint"])?;
    let col = |k: usize| text(&r["flexColumns"][k]["musicResponsiveListItemFlexColumnRenderer"]["text"]);
    Some(Card { kind, id, title: col(0)?, subtitle: under(col(1)), cover: cover(&r["thumbnail"]["musicThumbnailRenderer"]), song: None })
}

fn shelf(section: &Value) -> Option<Shelf> {
    let r = &section["musicCarouselShelfRenderer"];
    let title = text(&r["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"])?;
    let cards = arr(&r["contents"]).iter().filter_map(|i| card(i).or_else(|| card_row(i))).collect();
    Some(Shelf { title, cards })
}

pub(crate) fn home(v: &Value) -> (Vec<Shelf>, Option<String>) {
    let s = sections(v);
    (arr(&s["contents"]).iter().filter_map(shelf).filter(|s| !s.cards.is_empty()).collect(), next_of(s))
}

/// Moods and kinds of music, in YouTube's groups; the first one is made for the account.
pub(crate) fn moods(v: &Value) -> Vec<MoodGroup> {
    let one = |i: &Value| {
        let b = &i["musicNavigationButtonRenderer"];
        let [_, color @ ..] = (b["solid"]["leftStripeColor"].as_u64().unwrap_or(0xff80_8080) as u32).to_be_bytes();
        Some(Mood { id: b["clickCommand"]["browseEndpoint"]["params"].as_str()?.to_owned(), name: text(&b["buttonText"])?, color })
    };
    let group = |s: &Value| {
        let g = &s["gridRenderer"];
        let all: Vec<Mood> = arr(&g["items"]).iter().filter_map(one).collect();
        // Said so that nobody takes them for words to search with.
        let title = match text(&g["header"]["gridHeaderRenderer"]["title"])?.as_str() {
            "For you" => "Playlists for you".to_owned(),
            "Moods & moments" => "Playlists for a mood".to_owned(),
            "Genres" => "Playlists by genre".to_owned(),
            other => other.to_owned(),
        };
        Some(MoodGroup { title, all }).filter(|g| !g.all.is_empty())
    };
    arr(&sections(v)["contents"]).iter().filter_map(group).collect()
}

/// The playlists for a mood, on shelves; some kinds have them in a grid.
pub(crate) fn mood(v: &Value) -> Vec<Shelf> {
    let grid = |s: &Value| {
        let g = &s["gridRenderer"];
        Some(Shelf { title: text(&g["header"]["gridHeaderRenderer"]["title"])?, cards: arr(&g["items"]).iter().filter_map(card).collect() })
    };
    arr(&sections(v)["contents"]).iter().filter_map(|s| shelf(s).or_else(|| grid(s))).filter(|s| !s.cards.is_empty()).collect()
}

/// "1.4M views" as a number, at the end of what stands under a playlist.
fn views(subtitle: &str) -> f64 {
    let Some(n) = subtitle.rsplit('•').next().and_then(|s| s.trim().strip_suffix(" views")) else { return 0.0 };
    let (digits, by) = match n.chars().last() {
        Some('K') => (&n[..n.len() - 1], 1e3),
        Some('M') => (&n[..n.len() - 1], 1e6),
        Some('B') => (&n[..n.len() - 1], 1e9),
        _ => (n, 1.0),
    };
    digits.replace(',', "").parse::<f64>().map_or(0.0, |d| d * by)
}

/// Playlists on two shelves, in YouTube's order, which knows best what fits the words. Those hardly
/// anybody opened come last.
pub(crate) fn on_shelves(all: Vec<Card>) -> Vec<Shelf> {
    const FIRST: usize = 10;
    const FEW: f64 = 1000.0;
    let (mut good, few): (Vec<Card>, Vec<Card>) = all.into_iter().partition(|c| views(&c.subtitle) >= FEW);
    good.extend(few);
    let rest = good.split_off(good.len().min(FIRST));
    let shelf = |title: &str, cards| Shelf { title: title.into(), cards };
    [shelf("Made by listeners", good), shelf("More of them", rest)].into_iter().filter(|s| !s.cards.is_empty()).collect()
}

/// Who made a song. Uploaded videos have nobody.
pub(crate) fn credits(v: &Value) -> Vec<Credit> {
    let one = |s: &&Value| {
        let what = text(&s["title"])?;
        let what = if what == "Music metadata provided by" { "Source".to_owned() } else { what };
        Some(Credit { what, names: text(&s["subtitle"])?.replace('\n', ", ") })
    };
    find_all(v, "dismissableDialogContentSectionRenderer").iter().filter_map(one).collect()
}

/// The cards of a page of new things, which has grids and shelves.
fn new_items(v: &Value) -> impl Iterator<Item = &Value> {
    arr(&sections(v)["contents"]).iter().flat_map(|s| arr(&s["gridRenderer"]["items"]).iter().chain(arr(&s["musicCarouselShelfRenderer"]["contents"])))
}

/// The albums and singles on a page of new things.
pub(crate) fn releases(v: &Value) -> Vec<Release> {
    let one = |i: &Value| {
        let card = card(i).filter(|c| c.kind == Kind::Album)?;
        let mut by = Track::default();
        byline(arr(&i["musicTwoRowItemRenderer"]["subtitle"]["runs"]), &mut by);
        Some(Release { card, artists: by.artists })
    };
    new_items(v).filter_map(one).collect()
}

/// The playlist with new songs YouTube has put together for this account. Beside it stands one
/// that is the same for everybody.
pub(crate) fn release_mix(v: &Value) -> Option<String> {
    new_items(v).filter_map(card).find(|c| c.kind == Kind::Playlist && c.id.starts_with("RDTMAK")).map(|c| c.id)
}

pub(crate) fn history(v: &Value) -> Vec<(String, Vec<Track>)> {
    let shelves = arr(&sections(v)["contents"]).iter().map(|s| &s["musicShelfRenderer"]);
    shelves.filter_map(|s| Some((text(&s["title"])?, arr(&s["contents"]).iter().filter_map(|i| row(&i["musicResponsiveListItemRenderer"])).collect()))).collect()
}

/// The artists an account follows, and how to ask for more. In the library their ids have
/// letters before them that the pages of artists do not know.
pub(crate) fn followed(v: &Value) -> (Vec<Card>, Option<String>) {
    let more = &v["continuationContents"]["musicShelfContinuation"];
    let shelf = if more.is_null() { find_all(v, "musicShelfRenderer").first().copied().unwrap_or(more) } else { more };
    let one = |i: &Value| {
        let r = &i["musicResponsiveListItemRenderer"];
        let col = |k: usize| text(&r["flexColumns"][k]["musicResponsiveListItemFlexColumnRenderer"]["text"]);
        let id = r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str()?;
        let id = id.strip_prefix("MPLA").unwrap_or(id).to_owned();
        id.starts_with("UC").then_some(())?;
        Some(Card { kind: Kind::Artist, id, title: col(0)?, subtitle: under(col(1)), cover: cover(&r["thumbnail"]["musicThumbnailRenderer"]), song: None })
    };
    (arr(&shelf["contents"]).iter().filter_map(one).collect(), next_of(shelf))
}

/// A country's two letters, which stand inside its key: "…country_menu_316766567DE…".
fn country_code(key: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(key.replace("%3D", "=")).ok()?;
    let key = String::from_utf8_lossy(&bytes);
    let (_, rest) = key.split_once("country_menu_")?;
    let code: String = rest.trim_start_matches(|c: char| c.is_ascii_digit()).chars().take(2).collect();
    (code.len() == 2 && code.chars().all(|c| c.is_ascii_uppercase())).then_some(code)
}

pub(crate) fn charts(v: &Value) -> Charts {
    let mut all = Charts::default();
    if let Some(menu) = find_all(v, "musicSortFilterButtonRenderer").first() {
        all.country = text(&menu["title"]).unwrap_or_default();
        let options = arr(&menu["menu"]["musicMultiSelectMenuRenderer"]["options"]).iter().map(|o| &o["musicMultiSelectMenuItemRenderer"]);
        all.countries = options.filter_map(|o| Some(Country { code: country_code(o["formItemEntityKey"].as_str()?)?, name: text(&o["title"])? })).collect();
    }
    let country = all.country.clone();
    let mut lists: Vec<(bool, Card)> = vec![];
    for s in arr(&sections(v)["contents"]).iter().filter_map(shelf) {
        match s.title.as_str() {
            "Top albums" => all.albums = s.cards,
            "Top artists" => all.artists = s.cards,
            _ => lists.extend(s.cards.into_iter().filter(|c| c.kind == Kind::Playlist).map(|mut c| {
                // The country stands above them all already.
                let name = c.title.strip_suffix(&country).unwrap_or(&c.title);
                c.title = name.trim_end_matches([' ', '-']).to_owned();
                (c.title.contains("Songs") && !c.title.contains("Shorts"), c)
            })),
        }
    }
    // The songs come before the videos.
    lists.sort_by_key(|(songs, _)| !songs);
    all.lists = lists.into_iter().map(|(_, c)| c).collect();
    all
}

/// "503M monthly audience", in plainer words.
fn listeners(s: &str) -> String {
    s.strip_suffix(" monthly audience").or_else(|| s.strip_suffix(" monthly listeners")).map_or_else(|| s.to_owned(), |n| format!("{n} listeners each month"))
}

pub(crate) fn artist(v: &Value) -> Option<Artist> {
    let header = &v["header"];
    let h = ["musicImmersiveHeaderRenderer", "musicVisualHeaderRenderer", "musicHeaderRenderer"].iter().map(|k| &header[*k]).find(|h| !h.is_null())?;
    let follow = &h["subscriptionButton"]["subscribeButtonRenderer"];
    let followers = || text(&follow["longSubscriberCountText"]).or_else(|| text(&follow["subscriberCountText"]));
    let mut a = Artist {
        name: text(&h["title"])?,
        known_by: text(&h["monthlyListenerCount"]).map(|s| listeners(&s)).or_else(followers).unwrap_or_default(),
        picture: cover(&h["thumbnail"]["musicThumbnailRenderer"]).or_else(|| cover(&h["foregroundThumbnail"]["musicThumbnailRenderer"])),
        mix: h["startRadioButton"]["buttonRenderer"]["navigationEndpoint"]["watchEndpoint"]["playlistId"].as_str().map(str::to_owned),
        channel: follow["channelId"].as_str().map(str::to_owned),
        followed: follow["subscribed"] == true,
        about: text(&h["description"]).unwrap_or_default(),
        ..Default::default()
    };
    for s in arr(&sections(v)["contents"]) {
        let songs = &s["musicShelfRenderer"];
        if !songs.is_null() && a.songs.is_empty() {
            a.songs = arr(&songs["contents"]).iter().filter_map(|i| row(&i["musicResponsiveListItemRenderer"])).collect();
            a.all_songs = opens(&songs["bottomEndpoint"]["browseEndpoint"]).map(|(_, id)| id);
        }
        if let Some(about) = text(&s["musicDescriptionShelfRenderer"]["description"]) {
            a.about = about;
        }
        a.shelves.extend(shelf(s).filter(|s| !s.cards.is_empty()));
    }
    // The credit is said in our own words, below the text.
    if let Some(at) = a.about.rfind("From Wikipedia (") {
        a.about.truncate(at);
        a.from_wikipedia = true;
    }
    a.about.truncate(a.about.trim_end().len());
    Some(a)
}

pub(crate) fn album(v: &Value, id: &str) -> Option<Album> {
    let two = &v["contents"]["twoColumnBrowseResultsRenderer"];
    let h = &two["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]["contents"][0]["musicResponsiveHeaderRenderer"];
    let title = text(&h["title"])?;
    let mut by = Track::default();
    let line = arr(&h["straplineTextOne"]["runs"]);
    byline(line, &mut by);
    if by.artists.is_empty() {
        by.artists.extend(unlinked_artist(line));
    }
    let picture = cover(&h["thumbnail"]["musicThumbnailRenderer"]);
    let shelf = &two["secondaryContents"]["sectionListRenderer"]["contents"][0]["musicShelfRenderer"];
    let song = |i: &Value| {
        let mut t = row(&i["musicResponsiveListItemRenderer"])?;
        if t.artists.is_empty() {
            t.artists.clone_from(&by.artists);
        }
        t.cover = t.cover.or_else(|| picture.clone());
        t.album = Some(Link { name: title.clone(), id: Some(id.to_owned()) });
        Some(t)
    };
    let songs = arr(&shelf["contents"]).iter().filter_map(song).collect();
    let list = find_all(&h["buttons"], "playNavigationEndpoint").iter().find_map(|e| {
        let id = e["watchEndpoint"]["playlistId"].as_str().or_else(|| e["watchPlaylistEndpoint"]["playlistId"].as_str())?;
        Some(id.to_owned())
    });
    Some(Album { about: text(&h["subtitle"]).unwrap_or_default().replace(" • ", ", "), artists: by.artists, cover: picture, list, songs, title })
}

pub(crate) fn found(v: &Value) -> Found {
    let mut all = Found::default();
    let content = &v["contents"]["tabbedSearchResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]["contents"];
    for s in arr(content) {
        let best = &s["musicCardShelfRenderer"];
        if !best.is_null() {
            all.take_best(best);
        }
        for list in [&s["musicShelfRenderer"], &s["itemSectionRenderer"], best] {
            arr(&list["contents"]).iter().for_each(|i| all.take(i));
        }
    }
    all
}

/// Songs of a record label's kind, and what somebody filmed or uploaded. `None`: neither, as
/// an episode of a podcast.
fn is_song(r: &Value) -> Option<bool> {
    let kinds = find_all(r, "musicVideoType");
    match kinds.first().and_then(|k| k.as_str()) {
        Some("MUSIC_VIDEO_TYPE_ATV") => Some(true),
        Some("MUSIC_VIDEO_TYPE_PODCAST_EPISODE") => None,
        _ => Some(false),
    }
}

trait Take {
    fn take(&mut self, item: &Value);
    fn take_best(&mut self, card: &Value);
    fn put(&mut self, song: Track, is_song: bool);
}

impl Take for Found {
    fn put(&mut self, song: Track, is_song: bool) {
        let to = if is_song { &mut self.songs } else { &mut self.videos };
        if !to.iter().any(|t| t.id == song.id) {
            to.push(song);
        }
    }

    fn take(&mut self, item: &Value) {
        let r = &item["musicResponsiveListItemRenderer"];
        if let Some(c) = card_row(item) {
            let to = match c.kind {
                Kind::Artist => &mut self.artists,
                Kind::Album => &mut self.albums,
                Kind::Playlist => &mut self.playlists,
                Kind::Song => return,
            };
            if !to.iter().any(|o| o.id == c.id) {
                to.push(c);
            }
        } else if let (Some(mut song), Some(kind)) = (row(r), is_song(r)) {
            // Under an artist who was found, their songs do not say whose they are.
            if song.artists.is_empty()
                && let Some(best) = self.best.as_ref().filter(|b| b.kind == Kind::Artist)
            {
                song.artists.push(Link { name: best.title.clone(), id: Some(best.id.clone()) });
            }
            self.put(song, kind);
        }
    }

    fn take_best(&mut self, r: &Value) {
        let Some(title) = text(&r["title"]) else { return };
        let picture = cover(&r["thumbnail"]["musicThumbnailRenderer"]);
        let to = [&r["onTap"], &r["title"]["runs"][0]["navigationEndpoint"]];
        if let Some((kind, id)) = to.iter().find_map(|t| opens(&t["browseEndpoint"])) {
            let subtitle = under(text(&r["subtitle"]));
            let subtitle = if kind == Kind::Artist && subtitle.ends_with(" listeners") { format!("{subtitle} each month") } else { subtitle };
            self.best = Some(Card { kind, id, title, subtitle, cover: picture, song: None });
        } else if let Some((id, at)) = to.iter().find_map(|t| Some((t["watchEndpoint"]["videoId"].as_str()?, *t))) {
            let line = arr(&r["subtitle"]["runs"]);
            let mut song = Track { id: id.to_owned(), title, cover: picture, ..Default::default() };
            byline(line, &mut song);
            if song.artists.is_empty() {
                song.artists.extend(unlinked_artist(line));
            }
            if let Some(kind) = is_song(at) {
                self.put(song, kind);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn words(s: &str) -> Value {
        json!({"runs": [{"text": s}]})
    }

    fn page(id: &str, kind: &str) -> Value {
        json!({"browseEndpoint": {"browseId": id, "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": format!("MUSIC_PAGE_TYPE_{kind}")}}}})
    }

    fn two_row(title: &str, subtitle: &str, to: Value) -> Value {
        json!({"musicTwoRowItemRenderer": {"title": words(title), "subtitle": words(subtitle), "navigationEndpoint": to}})
    }

    fn carousel(title: &str, items: Value) -> Value {
        json!({"musicCarouselShelfRenderer": {"header": {"musicCarouselShelfBasicHeaderRenderer": {"title": words(title)}}, "contents": items}})
    }

    fn list_row(cols: &[&str], to: Value) -> Value {
        let cols: Vec<Value> = cols.iter().map(|c| json!({"musicResponsiveListItemFlexColumnRenderer": {"text": words(c)}})).collect();
        json!({"musicResponsiveListItemRenderer": {"flexColumns": cols, "navigationEndpoint": to}})
    }

    fn song(title: &str, line: &str, id: &str, kind: &str) -> Value {
        let mut r = list_row(&[title, line], Value::Null);
        r["musicResponsiveListItemRenderer"]["playlistItemData"] = json!({"videoId": id});
        r["musicResponsiveListItemRenderer"]["overlay"] = json!({"musicVideoType": format!("MUSIC_VIDEO_TYPE_{kind}")});
        r
    }

    fn browse(contents: Value) -> Value {
        json!({"contents": {"singleColumnBrowseResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {
            "contents": contents, "continuations": [{"nextContinuationData": {"continuation": "MORE"}}]}}}}]}}})
    }

    #[test]
    fn reads_moods_and_what_is_in_one() {
        let button = |name: &str| json!({"musicNavigationButtonRenderer": {"buttonText": {"runs": [{"text": name}]}, "clickCommand": {"browseEndpoint": {"browseId": "FEmusic_moods_and_genres_category", "params": format!("p-{name}")}}, "solid": {"leftStripeColor": 0xffcc_0010_u32}}});
        let grid = |title: &str, items: Value| json!({"gridRenderer": {"header": {"gridHeaderRenderer": {"title": {"runs": [{"text": title}]}}}, "items": items}});
        let groups = moods(&browse(json!([grid("For you", json!([button("Focus")])), grid("Genres", json!([button("Jazz"), button("Folk")])), grid("Empty", json!([]))])));
        assert_eq!(groups.iter().map(|g| (g.title.as_str(), g.all.len())).collect::<Vec<_>>(), [("Playlists for you", 1), ("Playlists by genre", 2)]);
        assert_eq!((groups[1].all[0].name.as_str(), groups[1].all[0].id.as_str()), ("Jazz", "p-Jazz"));
        assert_eq!(groups[1].all[0].color, [0xcc, 0, 0x10]);
        let list = |name: &str| two_row(name, "Playlist • YouTube Music", page(&format!("VL{name}"), "PLAYLIST"));
        let shelves = mood(&browse(json!([carousel("Flow state", json!([list("A"), list("B")])), grid("All", json!([list("C")]))])));
        assert_eq!(shelves.iter().map(|s| (s.title.as_str(), s.cards.len())).collect::<Vec<_>>(), [("Flow state", 2), ("All", 1)]);
    }

    #[test]
    fn what_hardly_anybody_opened_comes_last() {
        let card = |id: &str, under: &str| Card { kind: Kind::Playlist, id: id.into(), title: id.into(), subtitle: under.into(), cover: None, song: None };
        assert_eq!(["Sam • 1.4M views", "Sam • 2,310 views", "Sam • 819 views", "Sam • 84 songs", ""].map(views), [1_400_000.0, 2310.0, 819.0, 0.0, 0.0]);
        let mut all = vec![card("few", "Sam • 819 views"), card("some", "Sam • 144K views"), card("many", "Sam • 1.4M views")];
        assert_eq!(on_shelves(all.clone())[0].cards.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["some", "many", "few"]);
        all.extend((0..9).map(|k| card(&k.to_string(), "")));
        assert_eq!(on_shelves(all).iter().map(|s| s.cards.len()).collect::<Vec<_>>(), [10, 2]);
        assert!(on_shelves(vec![]).is_empty());
    }

    #[test]
    fn reads_who_made_a_song() {
        let part = |what: &str, names: &str| json!({"dismissableDialogContentSectionRenderer": {"title": {"runs": [{"text": what}]}, "subtitle": {"runs": [{"text": names}]}}});
        let v = json!({"onResponseReceivedActions": [{"openPopupAction": {"popup": {"dismissableDialogRenderer": {"sections": [part("Written by", "Nora Vale, Sam Rivers"), part("Music metadata provided by", "A Label")]}}}}]});
        assert_eq!(credits(&v).iter().map(|c| (c.what.as_str(), c.names.as_str())).collect::<Vec<_>>(), [("Written by", "Nora Vale, Sam Rivers"), ("Source", "A Label")]);
        assert!(credits(&json!({})).is_empty());
    }

    #[test]
    fn reads_what_came_out_and_whose_it_is() {
        let mut single = two_row("Low Tide", "", page("MPRE1", "ALBUM"));
        let nora = json!({"text": "Nora Vale", "navigationEndpoint": page("UC1", "ARTIST")});
        single["musicTwoRowItemRenderer"]["subtitle"] = json!({"runs": [{"text": "Single"}, {"text": " • "}, nora]});
        let video = two_row("Paper Boats", "Nora Vale • 33K views", json!({"watchEndpoint": {"videoId": "v1"}}));
        let v = browse(json!([
            {"gridRenderer": {"items": [two_row("RELEASED", "x", page("VLRDCLAK1", "PLAYLIST")), two_row("New Release Mix", "x", page("VLRDTMAK1", "PLAYLIST"))]}},
            carousel("Albums & singles", json!([single])),
            carousel("Music videos", json!([video])),
        ]));
        let all = releases(&v);
        assert_eq!(all.iter().map(|r| (r.card.id.as_str(), r.artists[0].id.as_deref())).collect::<Vec<_>>(), [("MPRE1", Some("UC1"))]);
        assert_eq!(release_mix(&v).as_deref(), Some("RDTMAK1"));
        assert!(releases(&json!({})).is_empty() && release_mix(&json!({})).is_none());
    }

    #[test]
    fn reads_home_and_leaves_out_what_it_cannot_open() {
        let watch = json!({"watchEndpoint": {"videoId": "v1"}});
        let v = browse(json!([
            carousel("Listen again", json!([
                two_row("Road", "Playlist • Me", page("VLPL1", "PLAYLIST")),
                two_row("Low Tide", "Album • Nora Vale", page("MPRE1", "ALBUM")),
                two_row("Paper Boats", "Song • Nora Vale", watch),
                two_row("A show", "Podcast", page("MPSP1", "PODCAST_SHOW_DETAIL_PAGE")),
            ])),
            carousel("Shows", json!([two_row("A show", "Podcast", page("MPSP1", "PODCAST_SHOW_DETAIL_PAGE"))])),
        ]));
        let (shelves, more) = home(&v);
        assert_eq!((shelves.len(), more.as_deref()), (1, Some("MORE")));
        let c = &shelves[0].cards;
        assert_eq!(c.iter().map(|c| (c.kind, c.id.as_str(), c.subtitle.as_str())).collect::<Vec<_>>(),
            [(Kind::Playlist, "PL1", "Me"), (Kind::Album, "MPRE1", "Album • Nora Vale"), (Kind::Song, "v1", "Nora Vale")]);
        assert_eq!(c[2].song.as_ref().unwrap().artist_names(), "Nora Vale");
        let more = json!({"continuationContents": {"sectionListContinuation": {"contents": [carousel("Mixes", json!([two_row("Mix", "x", page("VLRD1", "PLAYLIST"))]))]}}});
        assert_eq!(home(&more).0[0].cards[0].id, "RD1");
    }

    #[test]
    fn reads_the_charts_of_a_country() {
        let key = |code: &str| {
            let raw = format!("\u{12}\u{27}explore_charts_country_menu_316766567{code} \u{11}");
            base64::engine::general_purpose::STANDARD.encode(raw).replace('=', "%3D")
        };
        let option = |code: &str, name: &str| json!({"musicMultiSelectMenuItemRenderer": {"formItemEntityKey": key(code), "title": words(name)}});
        let menu = json!({"musicShelfRenderer": {"subheaders": [{"musicSortFilterButtonRenderer": {"title": words("Germany"),
            "menu": {"musicMultiSelectMenuRenderer": {"options": [option("DE", "Germany"), option("ZZ", "Global")]}}}}]}});
        let v = browse(json!([menu,
            carousel("Daily charts", json!([two_row("Daily Top Music Videos - Germany", "Chart • YouTube Charts", page("VLPL1", "PLAYLIST"))])),
            carousel("Weekly charts", json!([two_row("Top 100 Songs Germany", "Chart • YouTube Charts", page("VLPL2", "PLAYLIST"))])),
            carousel("Top artists", json!([list_row(&["Mira Sol", "2M subscribers"], page("UC1", "ARTIST"))])),
        ]));
        let c = charts(&v);
        assert_eq!((c.country.as_str(), c.countries.iter().map(|c| c.code.as_str()).collect::<Vec<_>>()), ("Germany", vec!["DE", "ZZ"]));
        assert_eq!(c.lists.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Top 100 Songs", "Daily Top Music Videos"]);
        assert_eq!((c.artists[0].kind, c.artists[0].title.as_str()), (Kind::Artist, "Mira Sol"));
    }

    #[test]
    fn reads_an_artist() {
        let mut v = browse(json!([
            {"musicShelfRenderer": {"title": words("Top songs"), "contents": [song("Paper Boats", "Nora Vale", "v1", "ATV")], "bottomEndpoint": page("VLOLAK1", "PLAYLIST")}},
            carousel("Albums", json!([two_row("Low Tide", "2026", page("MPRE1", "ALBUM"))])),
            {"musicDescriptionShelfRenderer": {"description": words("Born by the sea.\n\nFrom Wikipedia (https://en.wikipedia.org/x) under CC-BY-SA")}},
        ]));
        v["header"] = json!({"musicImmersiveHeaderRenderer": {"title": words("Nora Vale"), "monthlyListenerCount": words("1.2M monthly audience"),
            "startRadioButton": {"buttonRenderer": {"navigationEndpoint": {"watchEndpoint": {"playlistId": "RDEM1"}}}},
            "subscriptionButton": {"subscribeButtonRenderer": {"channelId": "UC9", "subscribed": true}}}});
        let a = artist(&v).unwrap();
        assert_eq!((a.name.as_str(), a.known_by.as_str(), a.mix.as_deref()), ("Nora Vale", "1.2M listeners each month", Some("RDEM1")));
        assert_eq!((a.songs.len(), a.all_songs.as_deref(), a.shelves.len()), (1, Some("OLAK1"), 1));
        assert_eq!((a.about.as_str(), a.from_wikipedia, a.channel.as_deref(), a.followed), ("Born by the sea.", true, Some("UC9"), true));
        assert!(artist(&json!({})).is_none());
    }

    #[test]
    fn songs_of_an_album_get_its_name_and_artist() {
        let row = song("One", "", "v1", "ATV");
        let v = json!({"contents": {"twoColumnBrowseResultsRenderer": {
            "tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [{"musicResponsiveHeaderRenderer": {
                "title": words("Low Tide"), "subtitle": words("Album • 2026"),
                "straplineTextOne": {"runs": [{"text": "Nora Vale", "navigationEndpoint": page("UC1", "ARTIST")}]},
                "buttons": [{"musicPlayButtonRenderer": {"playNavigationEndpoint": {"watchEndpoint": {"playlistId": "OLAK1"}}}}]}}]}}}}],
            "secondaryContents": {"sectionListRenderer": {"contents": [{"musicShelfRenderer": {"contents": [row]}}]}}}}});
        let a = album(&v, "MPRE1").unwrap();
        assert_eq!((a.title.as_str(), a.about.as_str(), a.list.as_deref()), ("Low Tide", "Album, 2026", Some("OLAK1")));
        let t = &a.songs[0];
        assert_eq!((t.artists[0].id.as_deref(), t.album.as_ref().unwrap().id.as_deref()), (Some("UC1"), Some("MPRE1")));
    }

    #[test]
    fn a_search_is_sorted_by_kind() {
        let best = json!({"musicCardShelfRenderer": {"title": words("Nora Vale"), "subtitle": words("Artist • 1.2M monthly audience"), "onTap": page("UC1", "ARTIST"),
            "contents": [song("Harbor", "Song • 3:54", "v1", "ATV")]}});
        let section = |i: Value| json!({"itemSectionRenderer": {"contents": [i]}});
        let v = json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [
            best,
            section(song("Paper Boats", "Song • Nora Vale", "v2", "ATV")),
            section(song("Paper Boats", "Song • Nora Vale", "v2", "ATV")),
            section(song("Live", "Video • Nora Vale • 61M views", "v3", "OMV")),
            section(song("Talk", "Episode • Somebody", "v4", "PODCAST_EPISODE")),
            section(list_row(&["Low Tide", "Album • Nora Vale • 2026"], page("MPRE1", "ALBUM"))),
            section(list_row(&["Nora", "Profile • @nora"], page("UC2", "USER_CHANNEL"))),
        ]}}}}]}}});
        let f = found(&v);
        assert_eq!(f.best.as_ref().map(|b| (b.kind, b.subtitle.as_str())), Some((Kind::Artist, "1.2M listeners each month")));
        assert_eq!(f.songs.iter().map(|t| (t.id.as_str(), t.artist_names())).collect::<Vec<_>>(), [("v1", "Nora Vale".into()), ("v2", "Nora Vale".into())]);
        assert_eq!((f.videos.len(), f.albums.len(), f.artists.len()), (1, 1, 0));
    }

    /// Answers saved with `probe raw`, where somebody has some: LYRIVO_ANSWERS=FOLDER.
    #[test]
    #[ignore = "needs saved answers"]
    fn reads_saved_answers() {
        let dir = std::path::PathBuf::from(std::env::var("LYRIVO_ANSWERS").unwrap());
        let read = |f: &str| -> Value { serde_json::from_slice(&std::fs::read(dir.join(f)).unwrap()).unwrap() };
        for f in ["home.json", "home2.json"] {
            let (shelves, more) = home(&read(f));
            shelves.iter().for_each(|s| println!("{f} {}: {} cards", s.title, s.cards.len()));
            assert!(shelves.len() > 1 && more.is_some());
        }
        for f in ["charts.json", "charts2.json"] {
            let c = charts(&read(f));
            println!("{} of {}: {:?}, {} albums, {} artists", c.country, c.countries.len(), c.lists.iter().map(|c| &c.title).collect::<Vec<_>>(), c.albums.len(), c.artists.len());
            assert!(c.countries.len() > 50 && !c.lists.is_empty());
        }
        println!("history {:?}", history(&read("history.json")).iter().map(|(t, s)| (t.clone(), s.len())).collect::<Vec<_>>());
        let a = artist(&read("artist.json")).unwrap();
        println!("{} {} {:?} {:?} {} {:?}", a.name, a.known_by, a.all_songs, a.mix, a.from_wikipedia, a.shelves.iter().map(|s| (&s.title, s.cards.len())).collect::<Vec<_>>());
        let b = album(&read("album.json"), "MPRE").unwrap();
        println!("{} {} {:?} {} songs, {:?}", b.title, b.about, b.list, b.songs.len(), b.songs[0]);
        for f in ["search.json", "mood.json"] {
            let f = found(&read(f));
            println!("{:?} | {} songs, {} videos, {} artists, {} albums, {} playlists", f.best.map(|b| b.title), f.songs.len(), f.videos.len(), f.artists.len(), f.albums.len(), f.playlists.len());
            assert!(f.songs.iter().chain(&f.videos).all(|t| !t.artists.is_empty()));
        }
    }
}
