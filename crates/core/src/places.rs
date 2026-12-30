//! Where cities are, from a table inside the program: how far a concert is from somebody is
//! worked out here, and nobody is told where they are. The table is made by `tools/places.py`
//! from GeoNames (CC BY 4.0). It is unpacked only while something is looked for.

use std::io::Read as _;

const PACKED: &[u8] = include_bytes!("../assets/places.gz");

/// Degrees north and east.
pub type Spot = (f32, f32);

/// The regions the table knows by their letters.
const REGIONS: [(&str, &str, &str); 73] = [
    ("US", "AL", "alabama"), ("US", "AK", "alaska"), ("US", "AZ", "arizona"), ("US", "AR", "arkansas"), ("US", "CA", "california"), ("US", "CO", "colorado"),
    ("US", "CT", "connecticut"), ("US", "DE", "delaware"), ("US", "DC", "district of columbia"), ("US", "FL", "florida"), ("US", "GA", "georgia"),
    ("US", "HI", "hawaii"), ("US", "ID", "idaho"), ("US", "IL", "illinois"), ("US", "IN", "indiana"), ("US", "IA", "iowa"), ("US", "KS", "kansas"),
    ("US", "KY", "kentucky"), ("US", "LA", "louisiana"), ("US", "ME", "maine"), ("US", "MD", "maryland"), ("US", "MA", "massachusetts"), ("US", "MI", "michigan"),
    ("US", "MN", "minnesota"), ("US", "MS", "mississippi"), ("US", "MO", "missouri"), ("US", "MT", "montana"), ("US", "NE", "nebraska"), ("US", "NV", "nevada"),
    ("US", "NH", "new hampshire"), ("US", "NJ", "new jersey"), ("US", "NM", "new mexico"), ("US", "NY", "new york"), ("US", "NC", "north carolina"),
    ("US", "ND", "north dakota"), ("US", "OH", "ohio"), ("US", "OK", "oklahoma"), ("US", "OR", "oregon"), ("US", "PA", "pennsylvania"), ("US", "RI", "rhode island"),
    ("US", "SC", "south carolina"), ("US", "SD", "south dakota"), ("US", "TN", "tennessee"), ("US", "TX", "texas"), ("US", "UT", "utah"), ("US", "VT", "vermont"),
    ("US", "VA", "virginia"), ("US", "WA", "washington"), ("US", "WV", "west virginia"), ("US", "WI", "wisconsin"), ("US", "WY", "wyoming"),
    ("CA", "AB", "alberta"), ("CA", "BC", "british columbia"), ("CA", "MB", "manitoba"), ("CA", "NB", "new brunswick"), ("CA", "NL", "newfoundland and labrador"),
    ("CA", "NS", "nova scotia"), ("CA", "NT", "northwest territories"), ("CA", "NU", "nunavut"), ("CA", "ON", "ontario"), ("CA", "PE", "prince edward island"),
    ("CA", "QC", "quebec"), ("CA", "SK", "saskatchewan"), ("CA", "YT", "yukon"),
    ("AU", "ACT", "australian capital territory"), ("AU", "NSW", "new south wales"), ("AU", "NT", "northern territory"), ("AU", "QLD", "queensland"),
    ("AU", "SA", "south australia"), ("AU", "TAS", "tasmania"), ("AU", "VIC", "victoria"), ("AU", "WA", "western australia"), ("US", "PR", "puerto rico"),
];

/// Letters as they are compared: small, without their marks, with one way to write "Saint".
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'a'..='z' | '0'..='9' => out.push(c),
            'à'..='å' | 'ā' | 'ă' | 'ą' => out.push('a'),
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => out.push('c'),
            'ď' | 'đ' | 'ð' => out.push('d'),
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => out.push('e'),
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => out.push('g'),
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => out.push('i'),
            'ķ' => out.push('k'),
            'ĺ' | 'ļ' | 'ľ' | 'ł' => out.push('l'),
            'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => out.push('o'),
            'ŕ' | 'ř' => out.push('r'),
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => out.push('s'),
            'ţ' | 'ť' | 'ț' => out.push('t'),
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ß' => out.push_str("ss"),
            // The marks alone, and what is left out or not between two words.
            '\u{300}'..='\u{36f}' | '\'' | '’' | '.' => {}
            _ => {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
            }
        }
    }
    out.truncate(out.trim_end().len());
    match out.split_once(' ') {
        Some(("saint", rest)) => format!("st {rest}"),
        Some(("ft", rest)) => format!("fort {rest}"),
        Some(("mt", rest)) => format!("mount {rest}"),
        _ => out,
    }
}

struct Row<'a> {
    names: &'a str,
    region: &'a str,
    land: &'a str,
    at: Spot,
}

struct Table(String);

impl Table {
    fn open() -> Table {
        let mut text = String::new();
        if let Err(e) = flate2::read::GzDecoder::new(PACKED).read_to_string(&mut text) {
            log::error!("the table of cities cannot be read: {e}");
        }
        Table(text)
    }

    /// Countries, cities or ZIP codes.
    fn part(&self, n: usize) -> std::str::Lines<'_> {
        self.0.split("\n\n").nth(n).unwrap_or_default().lines()
    }

    /// The largest ones first.
    fn cities(&self) -> impl Iterator<Item = Row<'_>> {
        self.part(1).filter_map(|l| {
            let mut c = l.split('|');
            let (names, region, land) = (c.next()?, c.next()?, c.next()?);
            Some(Row { names, region, land, at: (degrees(c.next()?)?, degrees(c.next()?)?) })
        })
    }

    fn zip(&self, code: u32) -> Option<Spot> {
        let mut now = (0i32, 0i32, 0i32);
        for l in self.part(2) {
            let mut c = l.split('|').map_while(|n| n.parse::<i32>().ok());
            now = (now.0 + c.next()?, now.1 + c.next()?, now.2 + c.next()?);
            if now.0 as u32 >= code {
                break;
            }
        }
        (now.0 as u32 == code).then_some((now.1 as f32 / 100.0, now.2 as f32 / 100.0))
    }

    /// The countries, and the regions of a country, that go by this name.
    fn lands(&self, name: &str) -> Vec<(String, Option<&'static str>)> {
        let name = plain(name);
        let regions = REGIONS.iter().filter(|(_, letters, long)| *long == name || plain(letters) == name);
        let mut all: Vec<_> = regions.map(|(land, letters, _)| ((*land).to_owned(), Some(*letters))).collect();
        let countries = self.part(0).filter_map(|l| l.split_once('|'));
        all.extend(countries.filter(|(_, names)| names.split(';').any(|n| plain(n) == name)).map(|(land, _)| (land.to_owned(), None)));
        all
    }

    fn wanted(&self, name: &str, about: &[&str]) -> Wanted {
        // Letters nobody here knows, as those of a state of Mexico, say nothing.
        Wanted { name: plain(name), lands: about.iter().map(|a| self.lands(a)).filter(|l| !l.is_empty()).collect() }
    }

    fn label(&self, r: &Row) -> String {
        let name = r.names.split(';').next().unwrap_or_default();
        let land = || self.part(0).find_map(|l| l.strip_prefix(r.land)?.strip_prefix('|')?.split(';').next()).unwrap_or(r.land);
        format!("{name}, {}", if r.region.is_empty() { land() } else { r.region })
    }
}

fn degrees(s: &str) -> Option<f32> {
    Some(s.parse::<i32>().ok()? as f32 / 100.0)
}

/// A city by its name, and in which lands it may be: one of each list.
struct Wanted {
    name: String,
    lands: Vec<Vec<(String, Option<&'static str>)>>,
}

impl Wanted {
    fn is(&self, r: &Row) -> bool {
        !self.name.is_empty()
            && self.lands.iter().all(|any| any.iter().any(|(land, region)| land == r.land && region.is_none_or(|g| g == r.region)))
            && r.names.split(';').any(|n| plain(n) == self.name)
    }
}

/// A city as the sellers of tickets write it. Some put the letters of its state or the number
/// of its district behind the name: "Melbourne VIC, Australia", "Milano MI, Italy", "Praha 9".
fn told(table: &Table, city: &str) -> Wanted {
    let parts: Vec<&str> = city.split(',').map(str::trim).collect();
    let all = table.wanted(parts[0], &parts[1..]);
    let Some((name, last)) = parts[0].rsplit_once(' ') else { return all };
    let letters = (2..=3).contains(&last.len()) && last.bytes().all(|b| b.is_ascii_uppercase());
    if !letters && !last.bytes().all(|b| b.is_ascii_digit()) {
        return all;
    }
    let mut cut = Wanted { name: plain(name), ..all };
    // Only where that country has such a state.
    let mut state = table.lands(last);
    state.retain(|(land, region)| region.is_some() && cut.lands.iter().all(|any| any.iter().any(|(l, _)| l == land)));
    if letters && !state.is_empty() {
        cut.lands.push(state);
    }
    cut
}

/// Where these cities are, as "Miami Beach, FL" or "Montréal, QC, Canada". It takes some
/// hundredths of a second, for one as for many.
pub fn spots(cities: &[&str]) -> Vec<Option<Spot>> {
    let mut found = vec![None; cities.len()];
    if cities.is_empty() {
        return found;
    }
    let table = Table::open();
    let wanted: Vec<Wanted> = cities.iter().map(|c| told(&table, c)).collect();
    for r in table.cities() {
        for (w, to) in wanted.iter().zip(&mut found) {
            if to.is_none() && w.is(&r) {
                *to = Some(r.at);
            }
        }
        if found.iter().all(Option::is_some) {
            break;
        }
    }
    found
}

/// The place somebody typed, a city or a ZIP code, with its whole name.
pub fn place(typed: &str) -> Option<(String, Spot)> {
    let typed = typed.trim();
    let table = Table::open();
    // The longer form of a ZIP code has four more digits.
    let digits = typed.split('-').next().unwrap_or_default();
    if digits.len() == 5 && digits.bytes().all(|b| b.is_ascii_digit()) {
        let at = table.zip(digits.parse().ok()?)?;
        let far = |r: &Row| miles(at, r.at);
        let town = table.cities().filter(|r| r.land == "US").min_by(|a, b| far(a).total_cmp(&far(b)))?;
        return Some((format!("{} {digits}", table.label(&town)), at));
    }
    let find = |w: Wanted| table.cities().find(|r| w.is(r)).map(|r| (table.label(&r), r.at));
    let mut parts = typed.split(',').map(str::trim);
    let name = parts.next()?;
    let about: Vec<&str> = parts.filter(|p| !p.is_empty()).collect();
    // Somebody who names a land that is not known means another place than any found here.
    if about.iter().any(|a| table.lands(a).is_empty()) {
        return None;
    }
    find(table.wanted(name, &about)).or_else(|| {
        // "tampa fl", "paris united states".
        let cuts: Vec<usize> = name.char_indices().filter(|(_, c)| *c == ' ').map(|(k, _)| k).rev().take(3).collect();
        cuts.into_iter().filter(|_| about.is_empty()).filter(|k| !table.lands(&name[*k..]).is_empty()).find_map(|k| find(table.wanted(&name[..k], &[&name[k..]])))
    })
}

/// From one place to another over the ground.
pub fn miles(a: Spot, b: Spot) -> f32 {
    const EARTH: f32 = 3958.8;
    let (lat_a, lat_b) = (a.0.to_radians(), b.0.to_radians());
    let (dy, dx) = ((lat_b - lat_a) / 2.0, (b.1 - a.1).to_radians() / 2.0);
    let h = dy.sin().powi(2) + lat_a.cos() * lat_b.cos() * dx.sin().powi(2);
    2.0 * EARTH * h.sqrt().min(1.0).asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_found_as_people_type_it() {
        let name = |s: &str| place(s).map(|p| p.0);
        assert_eq!(name("miami beach").as_deref(), Some("Miami Beach, FL"));
        assert_eq!(name("Tampa, FL").as_deref(), Some("Tampa, FL"));
        assert_eq!(name("tampa fl").as_deref(), Some("Tampa, FL"));
        assert_eq!(name("Portland, Maine").as_deref(), Some("Portland, ME"));
        assert_eq!(name("St. Paul, MN").as_deref(), Some("Saint Paul, MN"));
        assert_eq!(name("new york").as_deref(), Some("New York City, NY"));
        assert_eq!(name("Paris").as_deref(), Some("Paris, France"));
        assert_eq!(name("paris texas").as_deref(), Some("Paris, TX"));
        assert_eq!(name("Tbilisi, Georgia").as_deref(), Some("Tbilisi, Georgia"));
        assert_eq!(name("Atlanta, Georgia").as_deref(), Some("Atlanta, GA"));
        assert_eq!(name("33139").as_deref(), Some("Miami Beach, FL 33139"));
        for nothing in ["", "  ", "Xyzzyville", "Tampa, Nowhere", "00000", "99999", ",", "نشد"] {
            assert_eq!(name(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn the_cities_of_concerts_are_found() {
        let all = [
            "Miami Beach, FL", "São Paulo, Brazil", "Santiago, Chile", "Ciudad de México, CDMX, Mexico", "Daytona Beach, FL", "New York", "Montréal, QC, Canada", "Columbus, OH",
            "Oslo, Norway", "Frederiksberg, Denmark", "Amsterdam, Netherlands", "Manchester, United Kingdom", "Antwerpen, Belgium", "Zürich, Switzerland", "Madrid, Spain",
            "Morrison, CO", "Uncasville, CT", "Brooklyn, NY", "Las Vegas, NV", "Köln, Germany", "Washington, DC",
            "Melbourne VIC, Australia", "Perth WA, Australia", "Milano MI, Italy", "Praha 9, Czechia", "Dublin 1, Ireland", "Austin TX",
        ];
        for (city, at) in all.iter().zip(spots(&all)) {
            assert!(at.is_some(), "{city}");
        }
        assert_eq!(spots(&["Xyzzyville, FL"]), [None]);
        let far = |a: &str, b: &str| match spots(&[a, b])[..] {
            [Some(a), Some(b)] => miles(a, b).round() as i32,
            _ => -1,
        };
        assert!((195..=215).contains(&far("Miami, FL", "Tampa, FL")));
        assert!((3440..=3480).contains(&far("New York", "London, United Kingdom")));
        assert_eq!(far("Perth WA, Australia", "Perth, Australia"), 0);
        assert_eq!(far("Milano MI, Italy", "Milan, Italy"), 0);
    }
}
