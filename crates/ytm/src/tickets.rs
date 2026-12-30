//! The concerts YouTube shows under a song: a shelf of them, the nearest one first and told
//! in another way than the others.

use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::parse::{arr, find_all};

/// Who has tickets: "Ticketmaster", and the page with them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seller {
    pub name: String,
    pub url: String,
}

/// A concert as YouTube tells of it, which leaves out the year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    /// 1 is January.
    pub month: u32,
    pub day: u32,
    /// "Thu", which tells the year.
    pub weekday: String,
    /// "8:00 PM".
    pub time: String,
    /// "Miami Beach, FL", "Oslo, Norway", or a large city alone.
    pub city: String,
    pub venue: String,
    pub sellers: Vec<Seller>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Events {
    pub all: Vec<Event>,
    /// It is as many as YouTube shows at most: there can be later ones.
    pub cut: bool,
}

const DOT: &str = " · ";
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// The seller's address, out of YouTube's own that leads there. Only what a browser may open.
fn address(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let theirs = url.host_str()?.strip_prefix("www.") == Some("youtube.com") && url.path() == "/redirect";
    let url = if theirs { Url::parse(&url.query_pairs().find(|(k, _)| k == "q")?.1).ok()? } else { url };
    (url.scheme() == "https" && url.has_host()).then(|| url.into())
}

/// "São Paulo - SP, Brazil" without the letters of the state.
fn city(s: &str) -> String {
    match s.split_once(" - ") {
        Some((name, rest)) => {
            let (state, land) = rest.split_once(", ").unwrap_or((rest, ""));
            let letters = state.len() <= 3 && state.chars().all(|c| c.is_ascii_uppercase());
            if letters && !land.is_empty() { format!("{name}, {land}") } else { s.to_owned() }
        }
        None => s.to_owned(),
    }
}

/// One seller stands on the button itself; several are in a menu it opens.
fn sellers(e: &Value) -> Vec<Seller> {
    let button = &e["buttonCommand"];
    let at = |to: &Value| address(to["urlEndpoint"]["url"].as_str()?);
    if let Some(url) = at(button) {
        return vec![Seller { name: e["linkText"].as_str().unwrap_or("Tickets").to_owned(), url }];
    }
    let menu = arr(&button["openPopupAction"]["popup"]["menuPopupRenderer"]["items"]).iter().map(|i| &i["menuCustomIconItemRenderer"]);
    let one = |i: &Value| {
        let name = i["actionText"]["simpleText"].as_str().unwrap_or("Tickets");
        Some(Seller { name: name.strip_prefix("Find on ").unwrap_or(name).to_owned(), url: at(&i["command"])? })
    };
    menu.filter_map(one).collect()
}

fn event(e: &Value, nearest: &str) -> Option<Event> {
    let text = |k: &str| e[k].as_str().unwrap_or_default().replace(['\u{202f}', '\u{a0}'], " ").trim().to_owned();
    let (one, two) = (text("subtitle1"), text("subtitle2"));
    // The nearest one says only its venue; its city stands above them all.
    let (place, venue) = if e["title"].is_null() {
        two.split_once(DOT).unwrap_or((&two, ""))
    } else {
        (nearest, one.split_once(DOT).map_or("", |(_, v)| v))
    };
    Some(Event {
        month: MONTHS.iter().position(|m| text("timeMonth").starts_with(m))? as u32 + 1,
        day: text("timeDay").parse().ok()?,
        weekday: text("timeWeekday"),
        time: text("timeTime"),
        city: city(place),
        venue: venue.to_owned(),
        sellers: sellers(e),
    })
}

/// Letters and digits only, small.
fn bare(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether the shelf is about this artist: under some videos it is about somebody else.
/// Names in two scripts cannot be compared, and are taken for the same.
fn is_of(shelf: &[Value], artist: &str) -> bool {
    let Some(title) = shelf.iter().find_map(|e| e["ticketEventRenderer"]["title"].as_str()) else { return true };
    let (title, artist) = (bare(title.strip_suffix(" - Event Tickets").unwrap_or(title)), bare(artist));
    title.is_ascii() != artist.is_ascii() || title.contains(&artist) || artist.contains(&title)
}

/// The concerts on the page of a song. `None`: it is no such page.
pub(crate) fn events(v: &Value, artist: &str, most: usize) -> Option<Events> {
    let page = find_all(v, "results").into_iter().find(|r| r["contents"].is_array())?;
    let Some(shelf) = find_all(page, "ticketShelfRenderer").first().copied() else { return Some(Events::default()) };
    let told = arr(&shelf["events"]);
    if !is_of(told, artist) {
        return Some(Events::default());
    }
    let nearest = shelf["title"].as_str().and_then(|t| t.split_once(DOT)).map_or("", |(_, city)| city);
    let mut all: Vec<Event> = vec![];
    let same = |a: &Event, b: &Event| (a.month, a.day, &a.time, &a.venue) == (b.month, b.day, &b.time, &b.venue);
    for e in told.iter().filter_map(|e| event(&e["ticketEventRenderer"], nearest)) {
        match all.iter_mut().find(|o| same(o, &e)) {
            Some(o) => o.sellers.extend(e.sellers),
            None => all.push(e),
        }
    }
    Some(Events { all, cut: told.len() >= most })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn told(day: &str, place: &str, seller: &str) -> Value {
        json!({"ticketEventRenderer": {"timeMonth": "Apr", "timeDay": day, "timeWeekday": "Fri", "timeTime": "9:00\u{202f}PM", "linkText": seller,
            "subtitle1": format!("Apr {day}, Fri 9:00\u{202f}PM"), "subtitle2": place,
            "buttonCommand": {"urlEndpoint": {"url": "https://www.youtube.com/redirect?event=ticket_shelf&redir_token=NONE&q=https%3A%2F%2Ftickets.example%2Ft%2F1%3Fa%3D2"}}}})
    }

    fn page(events: Vec<Value>) -> Value {
        json!({"contents": {"twoColumnWatchNextResults": {"results": {"results": {"contents": [
            {"ticketShelfRenderer": {"title": "Nearest event · Miami Beach, FL", "events": events}}, {}]}}}}})
    }

    fn nearest(name: &str) -> Value {
        let mut e = told("6", "Apr 6, Fri 9:00\u{202f}PM", "Ticketmaster");
        let r = &mut e["ticketEventRenderer"];
        r["title"] = json!(format!("{name} - Event Tickets"));
        r["subtitle1"] = json!("Fri 9:00\u{202f}PM · The Blue Hall");
        e
    }

    #[test]
    fn concerts_are_read_with_their_places() {
        let mut several = told("16", "São Paulo - SP, Brazil · Harbor Hall", "View tickets");
        let button = &mut several["ticketEventRenderer"]["buttonCommand"];
        let seller = |name: &str| json!({"menuCustomIconItemRenderer": {"actionText": {"simpleText": format!("Find on {name}")}, "command": button.clone()}});
        *button = json!({"openPopupAction": {"popup": {"menuPopupRenderer": {"items": [seller("Eventim"), seller("DICE")]}}}});
        let v = page(vec![nearest("Nora Vale"), several, told("17", "New York · Pier 9", "Ticketmaster"), told("17", "New York · Pier 9", "Bandsintown")]);
        let all = events(&v, "Nora Vale", 4).unwrap();
        assert!(all.cut, "as many as it ever shows");
        let place = |k: usize| (all.all[k].day, all.all[k].city.as_str(), all.all[k].venue.as_str(), all.all[k].sellers.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "));
        assert_eq!(place(0), (6, "Miami Beach, FL", "The Blue Hall", "Ticketmaster".into()));
        assert_eq!(place(1), (16, "São Paulo, Brazil", "Harbor Hall", "Eventim, DICE".into()));
        assert_eq!(place(2), (17, "New York", "Pier 9", "Ticketmaster, Bandsintown".into()));
        assert_eq!(all.all.len(), 3, "one concert with two sellers is one");
        let e = &all.all[0];
        assert_eq!((e.month, e.weekday.as_str(), e.time.as_str(), e.sellers[0].url.as_str()), (4, "Fri", "9:00 PM", "https://tickets.example/t/1?a=2"));
    }

    #[test]
    fn those_of_somebody_else_are_left_out() {
        let v = page(vec![nearest("Mira Sol")]);
        assert_eq!(events(&v, "Nora Vale", 21).unwrap().all.len(), 0);
        assert_eq!(events(&v, "Mira Sol & The Floors", 21).unwrap().all.len(), 1);
        assert_eq!(events(&v, "میرا سل", 21).unwrap().all.len(), 1);
    }

    #[test]
    fn no_concerts_are_told_from_no_page() {
        let none = json!({"contents": {"twoColumnWatchNextResults": {"results": {"results": {"contents": [{}, {}]}}}}});
        assert_eq!(events(&none, "Nora Vale", 21), Some(Events::default()));
        assert_eq!(events(&json!({}), "Nora Vale", 21), None);
    }

    #[test]
    fn only_a_page_in_the_browser_is_opened() {
        assert_eq!(address("https://www.youtube.com/redirect?q=file%3A%2F%2F%2Fetc%2Fpasswd"), None);
        assert_eq!(address("https://www.youtube.com/redirect?q=javascript%3Aalert(1)"), None);
        assert_eq!(address("https://tickets.example/a").as_deref(), Some("https://tickets.example/a"));
    }
}
