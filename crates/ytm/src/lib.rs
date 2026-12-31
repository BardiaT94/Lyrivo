//! YouTube Music, as its own web page talks to it. Nothing here knows of a UI or of a
//! desktop, so a phone app can use it too. What YouTube changes often is in `rules`.

mod comments;
mod pages;
mod parse;
pub mod rules;
mod session;
mod solver;
mod stream;
mod tickets;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::RwLock;
use std::time::Duration;

use model::{Account, Address, Album, Artist, Card, Charts, Credit, Found, Lyrics, MoodGroup, Playlist, Rating, Release, Shelf, Stream, Track};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use rules::{Client, InUse, Rules};
pub use comments::Talk;
pub use session::Session;
use solver::Solver;
pub use solver::{Prepare, prepare_player};
pub use tickets::{Event, Events, Seller};

const MUSIC: &str = "https://music.youtube.com";
const YOUTUBE: &str = "https://www.youtube.com";
/// Answers the cookie question of European connections before it is asked.
const CONSENT: &str = "SOCS=CAI";
const PAGES_AT_MOST: usize = 100;
/// YouTube says which playlists take songs only when asked for a song. Any does.
const ANY_SONG: &str = "dQw4w9WgXcQ";
/// Where YouTube cuts off a file it wants a token for.
const CUT: u64 = 1024 * 1024;

/// Who we are to YouTube without an account. Kept between runs, as a browser keeps it: a
/// new visitor at every start looks like a robot, and is soon asked to sign in.
#[derive(Clone, Serialize, Deserialize)]
struct Web {
    version: String,
    visitor: String,
    /// When it was read, in seconds since 1970.
    at: u64,
}

const WEB_FILE: &str = "visitor.json";
/// After this long the page is read again, for the client version on it.
const WEB_FOR: u64 = 7 * 24 * 3600;

/// Some songs of a playlist.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub tracks: Vec<Track>,
    /// For [`YouTube::playlist_next`]; `None` on the last page.
    pub next: Option<String>,
}

/// A playlist as its first page tells of it.
pub struct Start {
    pub title: String,
    pub cover: Option<String>,
    /// How many songs it says it has.
    pub count: Option<usize>,
    /// The first hundred or so.
    pub page: Page,
}

pub struct YouTube {
    http: reqwest::Client,
    rules: InUse,
    solver: Solver,
    web: tokio::sync::OnceCell<Web>,
    cache: PathBuf,
    session: RwLock<Option<Session>>,
    premium: tokio::sync::Mutex<Option<bool>>,
    /// A file has been cut off in this session, so segments are taken.
    files_cut: AtomicBool,
}

/// With Mozilla's list of certificates on Android, where the system's is only for Java.
fn trusting(b: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    #[cfg(target_os = "android")]
    let b = b.tls_certs_only(webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().filter_map(|c| reqwest::Certificate::from_der(c).ok()));
    b
}

/// Whether an error only says that YouTube could not be reached.
pub fn offline(e: &anyhow::Error) -> bool {
    e.chain().filter_map(|c| c.downcast_ref::<reqwest::Error>()).any(|e| e.is_connect() || e.is_timeout())
}

fn between<'a>(s: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let rest = &s[s.find(from)? + from.len()..];
    Some(&rest[..rest.find(to)?])
}

/// `"<page>||<user>"` for a brand channel, `"<user>||"` for the account's own.
fn brand_channel(datasync: &str) -> Option<String> {
    let (page, user) = datasync.split_once("||")?;
    (!user.is_empty()).then(|| page.to_owned())
}

impl YouTube {
    /// `cache`: where prepared player scripts are kept. `rules`: where newer rules may be.
    pub fn new(cache: &Path, rules: &Path) -> anyhow::Result<Self> {
        let rules = InUse::new(Rules::load(rules));
        let http = trusting(reqwest::Client::builder()).connect_timeout(Duration::from_secs(10)).read_timeout(Duration::from_secs(20)).build()?;
        let cache: PathBuf = cache.to_owned();
        Ok(Self { http, solver: Solver::new(&cache, rules.clone()), rules, web: Default::default(), cache, session: RwLock::new(None), premium: Default::default(), files_cut: AtomicBool::new(false) })
    }

    /// Has the player script prepared by `f`, instead of here.
    pub fn prepare_with(&mut self, f: Prepare) {
        self.solver.prepare_with(f);
    }

    /// How new the rules in use are.
    pub fn rules_version(&self) -> u32 {
        self.rules.now().version
    }

    /// Takes the rules in this folder if they are newer, without a new start.
    pub async fn take_rules(&self, dir: &Path) -> bool {
        let new = self.rules.exchange(Rules::load(dir));
        if new {
            self.solver.begin_anew().await;
        }
        new
    }

    /// A small file of Lyrivo's own from its page on GitHub. Nothing about anybody goes there.
    pub async fn project_file(&self, path: &str) -> anyhow::Result<String> {
        const MOST: u64 = 1 << 20;
        let resp = self.http.get(format!("https://raw.githubusercontent.com/BardiaT94/Lyrivo/{path}")).header("User-Agent", "Lyrivo").send().await?.error_for_status()?;
        anyhow::ensure!(resp.content_length().is_none_or(|n| n <= MOST), "{path} is too large");
        Ok(resp.text().await?)
    }

    // ---- account

    /// The session as it is now. Its cookies change with use, so it has to be saved again.
    pub fn session(&self) -> Option<Session> {
        self.session.read().unwrap().clone()
    }

    pub async fn set_session(&self, session: Option<Session>) {
        *self.session.write().unwrap() = session;
        *self.premium.lock().await = None;
    }

    /// Signs in with the cookies a sign-in window gave.
    pub async fn sign_in(&self, cookie: &str) -> anyhow::Result<Account> {
        let (account, session) = self.check(cookie).await?;
        self.set_session(Some(session)).await;
        Ok(account)
    }

    /// Whose cookies these are. Whoever is signed in stays, and nothing is asked in the
    /// name of the new one but who it is.
    pub async fn check(&self, cookie: &str) -> anyhow::Result<(Account, Session)> {
        let resp = self.http.get(format!("{YOUTUBE}/results?search_query=")).header("User-Agent", &self.rules.now().browser_ua).header("Cookie", cookie).send().await?;
        let replaced = set_cookies(&resp);
        let html = resp.error_for_status()?.text().await?;
        let index = between(&html, "\"SESSION_INDEX\":\"", "\"").and_then(|s| s.parse().ok()).unwrap_or(0);
        let page = between(&html, "\"datasyncId\":\"", "\"").and_then(brand_channel);
        let visitor = between(&html, "\"VISITOR_DATA\":\"", "\"").filter(|v| !v.is_empty()).map(str::to_owned);
        let session = Session::new(cookie.to_owned(), index, page, visitor);
        anyhow::ensure!(session.can_sign(), "the sign-in did not finish: Google's key cookie is missing");
        let session = session.updated(replaced.iter().map(String::as_str)).unwrap_or(session);
        // The page does not always say that it is signed in; the account menu does.
        Ok((self.account_of(&session).await?, session))
    }

    pub async fn account(&self) -> anyhow::Result<Account> {
        let session = self.session().ok_or_else(|| anyhow::anyhow!("not signed in"))?;
        let account = self.account_of(&session).await?;
        *self.premium.lock().await = Some(account.premium);
        Ok(account)
    }

    async fn account_of(&self, session: &Session) -> anyhow::Result<Account> {
        let menu = self.call_as(Some(session.clone()), "account/account_menu", json!({}), true).await?;
        let name = parse::account_name(&menu).ok_or_else(|| anyhow::anyhow!("YouTube does not know this sign-in"))?;
        // Either plan is enough: YouTube Premium, or YouTube Music Premium alone.
        let premium = parse::music_premium(&menu) || self.youtube_premium(session).await?;
        let (handle, picture) = parse::account_face(&menu);
        Ok(Account { name, premium, handle, picture })
    }

    async fn youtube_premium(&self, session: &Session) -> anyhow::Result<bool> {
        let web = &self.rules.now().web;
        let body = json!({"context": {"client": {"clientName": web.name, "clientVersion": web.version, "hl": "en", "gl": "US"}}, "browseId": "FEwhat_to_watch"});
        Ok(parse::youtube_premium(&self.post_signed(session, YOUTUBE, "browse", web, &body).await?))
    }

    async fn is_premium(&self) -> bool {
        if self.session().is_none() {
            return false;
        }
        if let Some(known) = *self.premium.lock().await {
            return known;
        }
        self.account().await.is_ok_and(|a| a.premium)
    }

    // ---- requests

    async fn web(&self) -> anyhow::Result<&Web> {
        self.web
            .get_or_try_init(|| async {
                let file = self.cache.join(WEB_FILE);
                let now = session::unix_secs();
                let kept = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Web>(&b).ok());
                if let Some(web) = kept.as_ref().filter(|w| now.saturating_sub(w.at) < WEB_FOR) {
                    return Ok(web.clone());
                }
                let req = self.http.get(MUSIC).header("User-Agent", &self.rules.now().browser_ua).header("Cookie", CONSENT).header("Accept-Language", "en");
                let html = req.send().await?.error_for_status()?.text().await?;
                let visitor = between(&html, "\"VISITOR_DATA\":\"", "\"").ok_or_else(|| anyhow::anyhow!("YouTube Music's page has no visitor id"))?;
                let version = between(&html, "\"INNERTUBE_CLIENT_VERSION\":\"", "\"").unwrap_or(&self.rules.now().music.version);
                // The same visitor as before, where there was one.
                let visitor = kept.map_or_else(|| visitor.to_owned(), |w| w.visitor);
                let web = Web { version: version.to_owned(), visitor, at: now };
                let _ = solver::write_whole(&file, &serde_json::to_vec(&web)?);
                Ok(web)
            })
            .await
    }

    async fn call(&self, endpoint: &str, body: Value, must_sign: bool) -> anyhow::Result<Value> {
        self.call_as(self.session(), endpoint, body, must_sign).await
    }

    async fn call_as(&self, session: Option<Session>, endpoint: &str, mut body: Value, must_sign: bool) -> anyhow::Result<Value> {
        anyhow::ensure!(!must_sign || session.is_some(), "not signed in");
        let web = self.web().await?;
        let visitor = session.as_ref().and_then(|s| s.visitor.as_deref()).unwrap_or(&web.visitor);
        let client = Client { version: web.version.clone(), ..self.rules.now().music.clone() };
        body["context"] = json!({"client": {"clientName": client.name, "clientVersion": client.version, "hl": "en", "gl": "US", "visitorData": visitor}});
        let answer = match &session {
            Some(s) => self.post_signed(s, MUSIC, endpoint, &client, &body).await?,
            None => {
                let req = self.request(MUSIC, endpoint, &client).header("Cookie", CONSENT).header("X-Goog-Visitor-Id", visitor);
                req.json(&body).send().await?.error_for_status()?.json().await?
            }
        };
        anyhow::ensure!(session.is_none() || !parse::signed_out(&answer), "the sign-in has ended; sign in again");
        Ok(answer)
    }

    fn request(&self, origin: &str, endpoint: &str, client: &Client) -> reqwest::RequestBuilder {
        self.http
            .post(format!("{origin}/youtubei/v1/{endpoint}?prettyPrint=false"))
            .header("User-Agent", &self.rules.now().browser_ua)
            .header("Origin", origin)
            .header("X-Origin", origin)
            .header("Referer", format!("{origin}/"))
            .header("X-YouTube-Client-Name", &client.id)
            .header("X-YouTube-Client-Version", &client.version)
    }

    async fn post_signed(&self, session: &Session, origin: &str, endpoint: &str, client: &Client, body: &Value) -> anyhow::Result<Value> {
        let mut req = session.sign(self.request(origin, endpoint, client), origin)?;
        if let Some(v) = &session.visitor {
            req = req.header("X-Goog-Visitor-Id", v);
        }
        let resp = req.json(body).send().await?;
        self.keep(session, &set_cookies(&resp));
        Ok(resp.error_for_status()?.json().await?)
    }

    /// Takes replaced cookies in, unless somebody signed out or in meanwhile.
    fn keep(&self, used: &Session, replaced: &[String]) {
        let mut now = self.session.write().unwrap();
        if let Some(current) = now.as_mut()
            && current.same_sign_in(used)
            && let Some(new) = current.updated(replaced.iter().map(String::as_str))
        {
            *current = new;
        }
    }

    /// Any request, for finding out what YouTube answers. The answer can hold private things.
    pub async fn raw(&self, endpoint: &str, body: Value) -> anyhow::Result<Value> {
        self.call(endpoint, body, false).await
    }

    // ---- music

    pub async fn search_songs(&self, words: &str) -> anyhow::Result<Vec<Track>> {
        Ok(parse::search(&self.call("search", json!({"query": words, "params": self.rules.now().search_songs}), false).await?))
    }

    pub async fn search_videos(&self, words: &str) -> anyhow::Result<Vec<Track>> {
        Ok(parse::search(&self.call("search", json!({"query": words, "params": self.rules.now().search_videos}), false).await?))
    }

    /// Songs like this one, the song itself first.
    pub async fn mix(&self, song: &str) -> anyhow::Result<Vec<Track>> {
        self.radio(format!("{}{song}", self.rules.now().mix_prefix)).await
    }

    /// Songs like those of a playlist.
    pub async fn mix_of_list(&self, playlist: &str) -> anyhow::Result<Vec<Track>> {
        self.radio(format!("{}{playlist}", self.rules.now().mix_list_prefix)).await
    }

    /// A mix YouTube names itself, as an artist's.
    pub async fn mix_named(&self, id: &str) -> anyhow::Result<Vec<Track>> {
        self.radio(id.to_owned()).await
    }

    async fn radio(&self, id: String) -> anyhow::Result<Vec<Track>> {
        let body = json!({"playlistId": id, "params": self.rules.now().mix_params, "isAudioOnly": true,
            "enablePersistentPlaylistPanel": true, "tunerSettingValue": "AUTOMIX_SETTING_NORMAL"});
        let tracks = parse::mix(&self.call("next", body, false).await?);
        anyhow::ensure!(!tracks.is_empty(), "YouTube has no mix for this");
        Ok(tracks)
    }

    /// The song's lyrics as YouTube Music has them, with times where it has those. Asked
    /// without the account, which has nothing to do with it.
    pub async fn lyrics(&self, song: &str) -> anyhow::Result<Option<Lyrics>> {
        let watch = self.call_as(None, "next", json!({"videoId": song}), false).await?;
        let Some(page) = parse::lyrics_page(&watch) else { return Ok(None) };
        // Only the phone app gets the times. Most of its answer is the look of the page.
        const LINES: &str = "contents/elementRenderer/newElement/type/componentType/model/timedLyricsModel/lyricsData/timedLyricsData(lyricLine,cueRange)";
        let app = &self.rules.now().android_music;
        let body = json!({"context": {"client": {"clientName": app.client.name, "clientVersion": app.client.version, "hl": "en", "gl": "US"}}, "browseId": page});
        let req = self
            .http
            .post(format!("{MUSIC}/youtubei/v1/browse"))
            .query(&[("prettyPrint", "false"), ("fields", LINES)])
            .header("User-Agent", &app.ua)
            .header("X-YouTube-Client-Name", &app.client.id)
            .header("X-YouTube-Client-Version", &app.client.version);
        let timed = async { anyhow::Ok(req.json(&body).send().await?.error_for_status()?.json::<Value>().await?) }.await;
        let lines = timed.map(|v| parse::timed_lyrics(&v)).unwrap_or_else(|e| {
            log::warn!("no times for the lyrics: {e:#}");
            None
        });
        if let Some(lines) = lines {
            return Ok(Some(Lyrics { lines, timed: true, from: model::LyricsFrom::YouTube }));
        }
        let text = parse::plain_lyrics(&self.call_as(None, "browse", json!({"browseId": page}), false).await?);
        let lines = model::plain_lines(&text);
        Ok((!lines.is_empty()).then_some(Lyrics { lines, timed: false, from: model::LyricsFrom::YouTube }))
    }

    /// What people wrote under a song; `None` where nobody can. Asked without the account.
    pub async fn comments(&self, song: &str) -> anyhow::Result<Option<Talk>> {
        let watch = self.call_as(None, "next", json!({"videoId": song}), false).await?;
        match comments::first(&watch) {
            Some(token) => self.more_comments(&token, false).await.map(Some),
            None => Ok(None),
        }
    }

    /// `answers`: the token leads to those of one comment.
    pub async fn more_comments(&self, token: &str, answers: bool) -> anyhow::Result<Talk> {
        let v = self.call_as(None, "next", json!({"continuation": token}), false).await?;
        comments::talk(&v, answers).ok_or_else(|| anyhow::anyhow!("YouTube answered without comments"))
    }

    /// The concerts of the artist of a song that are to come, anywhere in the world. Asked
    /// without the account.
    pub async fn concerts(&self, song: &str, artist: &str) -> anyhow::Result<Events> {
        let (client, tickets) = (&self.rules.now().web, &self.rules.now().tickets);
        let visitor = &self.web().await?.visitor;
        let body = json!({"context": {"client": {"clientName": client.name, "clientVersion": client.version, "hl": "en", "gl": "US", "visitorData": visitor}}, "videoId": song});
        let req = self.request(YOUTUBE, "next", client).query(&[("fields", &tickets.fields)]).header("Cookie", CONSENT).header("X-Goog-Visitor-Id", visitor);
        let v = req.json(&body).send().await?.error_for_status()?.json().await?;
        tickets::events(&v, artist, tickets.most).ok_or_else(|| anyhow::anyhow!("YouTube answered without a page for this song"))
    }

    /// The artists the account follows.
    pub async fn followed(&self) -> anyhow::Result<Vec<Card>> {
        let (mut all, mut next) = pages::followed(&self.call("browse", json!({"browseId": self.rules.now().followed}), true).await?);
        for _ in 0..PAGES_AT_MOST {
            let Some(token) = next.take() else { break };
            let (more, after) = pages::followed(&self.call("browse", json!({"continuation": token}), true).await?);
            if more.is_empty() {
                break;
            }
            all.extend(more);
            next = after;
        }
        Ok(all)
    }

    // ---- pages

    /// Songs, videos, artists, albums and playlists for some words, in one request.
    pub async fn search(&self, words: &str) -> anyhow::Result<Found> {
        Ok(pages::found(&self.call("search", json!({"query": words}), false).await?))
    }

    /// What YouTube suggests, a few shelves at a time, and how to ask for more.
    pub async fn home(&self, more: Option<&str>) -> anyhow::Result<(Vec<Shelf>, Option<String>)> {
        let body = more.map_or_else(|| json!({"browseId": "FEmusic_home"}), |t| json!({"continuation": t}));
        Ok(pages::home(&self.call("browse", body, false).await?))
    }

    /// The moods and kinds of music YouTube has playlists for.
    pub async fn moods(&self) -> anyhow::Result<Vec<MoodGroup>> {
        Ok(pages::moods(&self.call("browse", json!({"browseId": "FEmusic_moods_and_genres"}), false).await?))
    }

    /// The playlists of one of them, by its id.
    pub async fn mood(&self, id: &str) -> anyhow::Result<Vec<Shelf>> {
        let shelves = pages::mood(&self.call("browse", json!({"browseId": "FEmusic_moods_and_genres_category", "params": id}), false).await?);
        anyhow::ensure!(!shelves.is_empty(), "YouTube has no playlists for this now");
        Ok(shelves)
    }

    /// Playlists people made about something YouTube has no page for, as "Persian rap".
    pub async fn playlists_about(&self, words: &str) -> anyhow::Result<Vec<Shelf>> {
        let v = self.call("search", json!({"query": words, "params": self.rules.now().search_playlists}), false).await?;
        let shelves = pages::on_shelves(pages::found(&v).playlists);
        anyhow::ensure!(!shelves.is_empty(), "YouTube has no playlists for this now");
        Ok(shelves)
    }

    /// The id of a song's music video, or its own if it is one. YouTube names them to Premium
    /// accounts only.
    pub async fn music_video(&self, song: &str) -> anyhow::Result<Option<String>> {
        let body = json!({"videoId": song, "isAudioOnly": true, "enablePersistentPlaylistPanel": true});
        Ok(parse::music_video(&self.call("next", body, false).await?, song))
    }

    /// Who made a song, as far as its label says.
    pub async fn credits(&self, song: &str) -> anyhow::Result<Vec<Credit>> {
        Ok(pages::credits(&self.call("browse", json!({"browseId": format!("MPTC{song}")}), false).await?))
    }

    /// Albums and singles that came out lately, and the id of the playlist with new songs for this
    /// account, if it has one. `all`: some two hundred of them and not two dozen, for one more request.
    pub async fn releases(&self, all: bool) -> anyhow::Result<(Vec<Release>, Option<String>)> {
        let first = self.call("browse", json!({"browseId": "FEmusic_new_releases"}), false).await?;
        let (mut found, mix) = (pages::releases(&first), pages::release_mix(&first));
        if all {
            match self.call("browse", json!({"browseId": "FEmusic_new_releases_albums"}), false).await.map(|v| pages::releases(&v)) {
                Ok(more) if more.len() > found.len() => found = more,
                Ok(_) => log::warn!("the long list of new albums is empty"),
                Err(e) => log::warn!("the long list of new albums was not read: {e:#}"),
            }
        }
        anyhow::ensure!(!found.is_empty() || mix.is_some(), "YouTube shows nothing new");
        Ok((found, mix))
    }

    /// The songs heard with this account anywhere, the last one first, under YouTube's
    /// headings: "Today", "Last week".
    pub async fn history(&self) -> anyhow::Result<Vec<(String, Vec<Track>)>> {
        Ok(pages::history(&self.call("browse", json!({"browseId": "FEmusic_history"}), true).await?))
    }

    /// The charts of a country, by its two letters; `ZZ` is the whole world.
    pub async fn charts(&self, country: Option<&str>) -> anyhow::Result<Charts> {
        let mut body = json!({"browseId": "FEmusic_charts"});
        if let Some(c) = country {
            body["formData"] = json!({"selectedValues": [c]});
        }
        let charts = pages::charts(&self.call("browse", body, false).await?);
        anyhow::ensure!(!charts.lists.is_empty(), "YouTube has no charts for this country");
        Ok(charts)
    }

    pub async fn artist(&self, id: &str) -> anyhow::Result<Artist> {
        pages::artist(&self.call("browse", json!({"browseId": id}), false).await?).ok_or_else(|| anyhow::anyhow!("YouTube has no page for this artist"))
    }

    pub async fn album(&self, id: &str) -> anyhow::Result<Album> {
        pages::album(&self.call("browse", json!({"browseId": id}), false).await?, id).ok_or_else(|| anyhow::anyhow!("YouTube has no page for this album"))
    }

    /// Follows an artist, or stops it. It is the same as subscribing to their channel.
    pub async fn follow(&self, channel: &str, on: bool) -> anyhow::Result<()> {
        let endpoint = if on { "subscription/subscribe" } else { "subscription/unsubscribe" };
        self.call(endpoint, json!({"channelIds": [channel]}), true).await.map(drop)
    }

    pub async fn library_playlists(&self) -> anyhow::Result<Vec<Playlist>> {
        let (mut all, mut next) = parse::library(&self.call("browse", json!({"browseId": "FEmusic_liked_playlists"}), true).await?);
        for _ in 0..PAGES_AT_MOST {
            let Some(token) = next.take() else { break };
            let (more, after) = parse::library(&self.call("browse", json!({"continuation": token}), true).await?);
            if more.is_empty() {
                break;
            }
            all.extend(more);
            next = after;
        }
        // A list somebody shares with the account looks like any other list of theirs. Only the
        // answer to "Save to playlist" tells them apart.
        if all.iter().any(|l| !l.own && l.id.starts_with("PL")) {
            match self.call("playlist/get_add_to_playlist", json!({"videoIds": [ANY_SONG], "excludeWatchLater": true}), true).await {
                Ok(v) => {
                    let open = parse::open_to_songs(&v);
                    all.iter_mut().filter(|l| l.id.starts_with("PL")).for_each(|l| l.adds |= open.contains(&l.id.as_str()));
                }
                Err(e) => log::warn!("which playlists are shared is not known: {e:#}"),
            }
        }
        Ok(all)
    }

    pub async fn playlist_start(&self, id: &str) -> anyhow::Result<Start> {
        let first = self.call("browse", json!({"browseId": format!("VL{id}")}), false).await?;
        let (title, (tracks, next)) = parse::playlist(&first).ok_or_else(|| anyhow::anyhow!("no such playlist, or it is private"))?;
        Ok(Start { title, cover: parse::playlist_cover(&first), count: parse::playlist_count(&first), page: Page { tracks, next } })
    }

    pub async fn playlist_next(&self, token: &str) -> anyhow::Result<Page> {
        let v = self.call("browse", json!({"continuation": token}), false).await?;
        // Taken for the end, a page of another shape would cut the list short.
        let (tracks, next) = parse::playlist_more(&v).ok_or_else(|| anyhow::anyhow!("a playlist page without songs"))?;
        // No songs and yet another page: it would go on forever.
        let next = next.filter(|_| !tracks.is_empty());
        Ok(Page { tracks, next })
    }

    /// A playlist's title and all its songs.
    pub async fn playlist(&self, id: &str) -> anyhow::Result<(String, Vec<Track>)> {
        let Start { title, mut page, .. } = self.playlist_start(id).await?;
        let mut tracks = std::mem::take(&mut page.tracks);
        for _ in 0..PAGES_AT_MOST {
            let Some(token) = page.next.take() else { break };
            page = self.playlist_next(&token).await?;
            tracks.append(&mut page.tracks);
        }
        Ok((title, tracks))
    }

    async fn edit(&self, endpoint: &str, body: Value) -> anyhow::Result<Value> {
        let v = self.call(endpoint, body, true).await?;
        anyhow::ensure!(!v["status"].as_str().is_some_and(|s| !s.contains("SUCCEEDED")), "YouTube Music refused the change");
        Ok(v)
    }

    /// Makes a private playlist and returns its id.
    pub async fn create_playlist(&self, title: &str) -> anyhow::Result<String> {
        // YouTube refuses titles with these.
        let title: String = title.chars().filter(|c| !matches!(c, '<' | '>')).collect();
        let v = self.edit("playlist/create", json!({"title": title, "description": "", "privacyStatus": "PRIVATE"})).await?;
        v["playlistId"].as_str().map(str::to_owned).ok_or_else(|| anyhow::anyhow!("YouTube Music returned no playlist"))
    }

    /// Deletes one of the account's own playlists, for good.
    pub async fn delete_playlist(&self, id: &str) -> anyhow::Result<()> {
        self.edit("playlist/delete", json!({"playlistId": id})).await.map(drop)
    }

    /// Takes somebody else's playlist out of the library. The playlist itself stays.
    pub async fn leave_playlist(&self, id: &str) -> anyhow::Result<()> {
        self.edit("like/removelike", json!({"target": {"playlistId": id}})).await.map(drop)
    }

    /// Adds a song and returns the new entry's id; `None` when the playlist had it already.
    pub async fn add_to_playlist(&self, playlist: &str, song: &str) -> anyhow::Result<Option<String>> {
        let action = json!({"action": "ACTION_ADD_VIDEO", "addedVideoId": song, "dedupeOption": "DEDUPE_OPTION_DROP_DUPLICATE"});
        self.edit("browse/edit_playlist", json!({"playlistId": playlist, "actions": [action]})).await.map(|v| parse::added_entry(&v))
    }

    /// What the account thinks of a song; `None` when YouTube does not say.
    pub async fn rating(&self, song: &str) -> anyhow::Result<Option<Rating>> {
        let v = self.call("next", json!({"videoId": song, "isAudioOnly": true}), true).await?;
        Ok(parse::rating(&v["playerOverlays"], song))
    }

    /// Likes a song, dislikes it, or takes either back. YouTube suggests by it.
    pub async fn rate(&self, song: &str, rating: Rating) -> anyhow::Result<()> {
        let endpoint = match rating {
            Rating::Like => "like/like",
            Rating::Dislike => "like/dislike",
            Rating::None => "like/removelike",
        };
        self.call(endpoint, json!({"target": {"videoId": song}}), true).await.map(drop)
    }

    pub async fn remove_from_playlist(&self, playlist: &str, song: &str, set_id: &str) -> anyhow::Result<()> {
        let action = json!({"action": "ACTION_REMOVE_VIDEO", "removedVideoId": song, "setVideoId": set_id});
        self.edit("browse/edit_playlist", json!({"playlistId": playlist, "actions": [action]})).await.map(drop)
    }

    /// A cover's file. Only from Google's own image servers.
    pub async fn picture(&self, url: &str) -> anyhow::Result<Vec<u8>> {
        const MOST: u64 = 8 << 20;
        let url = reqwest::Url::parse(url)?;
        let host = url.host_str().unwrap_or_default();
        let theirs = ["googleusercontent.com", "ggpht.com", "ytimg.com", "gstatic.com"];
        let known = theirs.iter().any(|h| host == *h || host.strip_suffix(h).is_some_and(|rest| rest.ends_with('.')));
        // Its own mixes have pictures that YouTube Music draws itself.
        let drawn = host == "music.youtube.com" && url.path().starts_with("/image/");
        anyhow::ensure!(url.scheme() == "https" && (known || drawn), "not a cover's address");
        let resp = self.http.get(url).header("User-Agent", &self.rules.now().browser_ua).send().await?.error_for_status()?;
        anyhow::ensure!(resp.content_length().is_none_or(|n| n <= MOST), "the cover is too large");
        Ok(resp.bytes().await?.into())
    }

    // ---- sound

    /// Gets ready what the first song would otherwise wait for.
    pub async fn warm(&self) -> anyhow::Result<()> {
        if self.is_premium().await {
            self.solver.player(&self.http).await?;
        }
        Ok(())
    }

    /// The song's audio. Premium accounts ask as the web player, which has 256 kbps; the
    /// others, and Premium when that fails, as an app that needs no sign-in. `little`: with
    /// less data and a little less to hear, where YouTube has that.
    pub async fn stream(&self, song: &str, little: bool) -> anyhow::Result<Stream> {
        let mut tried = Vec::new();
        if self.is_premium().await {
            match self.premium_stream(song, little).await {
                Ok(s) => return Ok(s),
                Err(e) => tried.push(format!("web player: {e:#}")),
            }
        }
        match self.plain_stream(song, little).await {
            Ok(s) => {
                tried.iter().for_each(|t| log::warn!("{t}"));
                Ok(s)
            }
            // Whoever asks has to be able to tell this from a song that cannot be played.
            Err(e) if offline(&e) => Err(e),
            Err(e) => {
                tried.push(format!("visionOS: {e:#}"));
                anyhow::bail!("the song cannot be played ({})", tried.join("; "))
            }
        }
    }

    fn itags(&self, little: bool) -> &[u64] {
        if little { &self.rules.now().little_itags } else { &self.rules.now().itags }
    }

    /// Whether the account has Premium, as far as that is known without asking anybody.
    pub fn premium_known(&self) -> Option<bool> {
        if self.session().is_none() { Some(false) } else { self.premium.try_lock().ok().and_then(|p| *p) }
    }

    async fn premium_stream(&self, song: &str, little: bool) -> anyhow::Result<Stream> {
        let session = self.session().ok_or_else(|| anyhow::anyhow!("not signed in"))?;
        let player = self.solver.player(&self.http).await?;
        let music = &self.rules.now().music;
        let body = json!({
            "context": {"client": {"clientName": music.name, "clientVersion": music.version, "hl": "en", "gl": "US"}},
            "videoId": song, "contentCheckOk": true, "racyCheckOk": true,
            "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS", "signatureTimestamp": player.sts}},
        });
        let resp = self.post_signed(&session, MUSIC, "player", music, &body).await?;
        let (stream, cipher) = stream::choose(&resp, self.itags(little), &self.rules.now().browser_ua, WEB_PLAYER)?;
        stream::solved(&self.solver, &player, stream, cipher).await
    }

    async fn plain_stream(&self, song: &str, little: bool) -> anyhow::Result<Stream> {
        let visitor = &self.web().await?.visitor;
        let d = &self.rules.now().visionos;
        let body = json!({
            "context": {"client": {"clientName": d.client.name, "clientVersion": d.client.version, "deviceMake": d.device_make, "deviceModel": d.device_model,
                "osName": d.os_name, "osVersion": d.os_version, "userAgent": d.ua, "hl": "en", "gl": "US", "visitorData": visitor}},
            "videoId": song, "contentCheckOk": true, "racyCheckOk": true,
        });
        let req = self
            .http
            .post(format!("{YOUTUBE}/youtubei/v1/player?prettyPrint=false"))
            .header("User-Agent", &d.ua)
            .header("Origin", YOUTUBE)
            .header("X-YouTube-Client-Name", &d.client.id)
            .header("X-YouTube-Client-Version", &d.client.version)
            .header("X-Goog-Visitor-Id", visitor);
        let resp: Value = req.json(&body).send().await?.error_for_status()?.json().await?;
        let (stream, cipher) = stream::choose(&resp, self.itags(little), &d.ua, "visionOS")?;
        anyhow::ensure!(cipher.is_none(), "the address has a challenge, which this client never had");
        // In some sessions YouTube refuses files after the first MiB, but not the same song
        // in segments. Which sessions, it does not say.
        if !self.files_cut.load(Relaxed) {
            let whole = match &stream.address {
                Address::File { size, .. } if *size > CUT => self.bytes(&stream, size - 1, size - 1).await.is_ok(),
                _ => true,
            };
            if whole {
                return Ok(stream);
            }
            log::info!("files are cut off in this session; playing segments");
            self.files_cut.store(true, Relaxed);
        }
        self.segments(&resp, stream).await
    }

    /// Plays segments from now on, as where files are cut off.
    pub fn prefer_segments(&self) {
        self.files_cut.store(true, Relaxed);
    }

    async fn segments(&self, resp: &Value, mut stream: Stream) -> anyhow::Result<Stream> {
        let get = async |url: &str| {
            let req = self.http.get(url).header("User-Agent", &stream.user_agent);
            let resp = req.send().await.and_then(reqwest::Response::error_for_status).map_err(reqwest::Error::without_url)?;
            anyhow::Ok(resp.text().await.map_err(reqwest::Error::without_url)?)
        };
        let (master, track) = stream::hls_master(resp).ok_or_else(|| anyhow::anyhow!("no segments on offer"))?;
        let list = stream::hls_audio(&get(&master).await?, track.as_deref()).ok_or_else(|| anyhow::anyhow!("no AAC among the segments"))?;
        let segments = stream::hls_segments(&get(&list).await?).ok_or_else(|| anyhow::anyhow!("the list of segments is not whole"))?;
        (stream.address, stream.opus, stream.itag, stream.bitrate) = (Address::Segments(segments), false, 234, 128_000);
        Ok(stream)
    }

    /// Segment `i` of a stream made of them.
    pub async fn segment(&self, stream: &Stream, i: usize) -> anyhow::Result<Vec<u8>> {
        let Address::Segments(all) = &stream.address else { anyhow::bail!("the stream is one file") };
        let (_, url) = all.get(i).ok_or_else(|| anyhow::anyhow!("no segment {i}"))?;
        let resp = self.http.get(url).header("User-Agent", &stream.user_agent).send().await.map_err(reqwest::Error::without_url)?;
        anyhow::ensure!(resp.status().is_success(), "YouTube answered {} for segment {i}", resp.status());
        Ok(resp.bytes().await.map_err(reqwest::Error::without_url)?.into())
    }

    /// Bytes `from..=to` of a stream that is one file. Errors never quote the address.
    pub async fn bytes(&self, stream: &Stream, from: u64, to: u64) -> anyhow::Result<Vec<u8>> {
        let Address::File { url, .. } = &stream.address else { anyhow::bail!("the stream is not one file") };
        let req = self.http.get(url).header("User-Agent", &stream.user_agent).header("Range", format!("bytes={from}-{to}"));
        let resp = req.send().await.map_err(reqwest::Error::without_url)?;
        anyhow::ensure!(resp.status() == reqwest::StatusCode::PARTIAL_CONTENT, "YouTube answered {} for bytes {from}-{to}", resp.status());
        Ok(resp.bytes().await.map_err(reqwest::Error::without_url)?.into())
    }

    /// Prepares YouTube's player script and solves a made-up challenge with it. Returns
    /// the result, which has to differ from the input.
    pub async fn check_solver(&self) -> anyhow::Result<String> {
        const CHALLENGE: &str = "ZdZIqFPQK-Ty8wId";
        let player = self.solver.player(&self.http).await?;
        let (n, _) = self.solver.solve(&player, Some(CHALLENGE.into()), None).await?;
        let n = n.unwrap_or_default();
        anyhow::ensure!(!n.is_empty() && n != CHALLENGE && !n.starts_with("enhanced_except"), "the solver no longer works on YouTube's player script");
        Ok(n)
    }
}

/// The client that gives Premium's quality.
pub const WEB_PLAYER: &str = "web player";

fn set_cookies(resp: &reqwest::Response) -> Vec<String> {
    resp.headers().get_all("set-cookie").iter().filter_map(|c| c.to_str().ok().map(str::to_owned)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_connection_is_told_from_other_errors() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        // Nothing listens there, and nothing leaves this computer.
        let refused = rt.block_on(async { reqwest::Client::builder().no_proxy().build().unwrap().get("http://127.0.0.1:9").send().await.unwrap_err() });
        assert!(offline(&anyhow::Error::from(refused).context("reading a list")));
        assert!(!offline(&anyhow::anyhow!("no such song")));
    }

    #[test]
    fn a_brand_channel_is_told_from_the_accounts_own() {
        assert_eq!(brand_channel("123||456").as_deref(), Some("123"));
        assert_eq!(brand_channel("456||"), None);
        assert_eq!(brand_channel("nothing"), None);
    }
}
