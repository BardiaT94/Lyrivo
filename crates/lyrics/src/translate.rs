//! A song's words in another language, from Google Translate's address without a key. It is
//! not official and may be limited some day. The words go to Google, and nothing else.
//!
//! A sentence often runs over two lines, and a line by itself then means something else. So the
//! lines of a verse go together, each between marks that come back around its translation. In
//! another language words may change places from one line to the next; where they do, a verse is
//! taken in smaller pieces, down to single lines. All of them are asked for at once.

use std::collections::HashMap;
use std::ops::Range;

use anyhow::Context;
use model::{Line, Translation};
use serde_json::Value;

const ADDRESS: &str = "https://translate.googleapis.com/translate_a/t";
/// Letters in one request; almost every song fits.
const MOST: usize = 12_000;
/// Lines that go together, at most: Google loses its way in more.
const TOGETHER: usize = 8;

/// The languages on offer: Google's code, the language's own name, and the English one.
pub const LANGUAGES: [(&str, &str, &str); 42] = [
    ("fa", "فارسی", "Persian"),
    ("en", "English", "English"),
    ("es", "Español", "Spanish"),
    ("de", "Deutsch", "German"),
    ("fr", "Français", "French"),
    ("ar", "العربية", "Arabic"),
    ("tr", "Türkçe", "Turkish"),
    ("it", "Italiano", "Italian"),
    ("pt", "Português", "Portuguese"),
    ("ru", "Русский", "Russian"),
    ("ja", "日本語", "Japanese"),
    ("ko", "한국어", "Korean"),
    ("zh-CN", "简体中文", "Chinese"),
    ("zh-TW", "繁體中文", "Chinese"),
    ("hi", "हिन्दी", "Hindi"),
    ("ur", "اردو", "Urdu"),
    ("az", "Azərbaycanca", "Azerbaijani"),
    ("ku", "Kurdî", "Kurdish"),
    ("ckb", "کوردی", "Kurdish"),
    ("ps", "پښتو", "Pashto"),
    ("tg", "Тоҷикӣ", "Tajik"),
    ("hy", "Հայերեն", "Armenian"),
    ("ka", "ქართული", "Georgian"),
    ("iw", "עברית", "Hebrew"),
    ("el", "Ελληνικά", "Greek"),
    ("uk", "Українська", "Ukrainian"),
    ("pl", "Polski", "Polish"),
    ("nl", "Nederlands", "Dutch"),
    ("sv", "Svenska", "Swedish"),
    ("no", "Norsk", "Norwegian"),
    ("da", "Dansk", "Danish"),
    ("fi", "Suomi", "Finnish"),
    ("cs", "Čeština", "Czech"),
    ("hu", "Magyar", "Hungarian"),
    ("ro", "Română", "Romanian"),
    ("bg", "Български", "Bulgarian"),
    ("hr", "Hrvatski", "Croatian"),
    ("sr", "Српски", "Serbian"),
    ("id", "Bahasa Indonesia", "Indonesian"),
    ("vi", "Tiếng Việt", "Vietnamese"),
    ("th", "ไทย", "Thai"),
    ("bn", "বাংলা", "Bengali"),
];

/// The language's own name, or its code when we do not know it.
pub fn name(code: &str) -> &str {
    LANGUAGES.iter().find(|l| l.0 == code).map_or(code, |l| l.1)
}

pub struct Google {
    http: reqwest::Client,
}

impl Google {
    pub fn new() -> anyhow::Result<Google> {
        // To HTTP/2 from this library Google answers 429 and a page about automated traffic,
        // whatever name it gives; to HTTP/1.1 it translates (2026-12-29).
        Ok(Google { http: crate::client().user_agent(crate::WHO).http1_only().build()? })
    }

    /// These lines in the language `to`, each in its place.
    pub async fn translate(&self, lines: &[Line], to: &str) -> anyhow::Result<Translation> {
        let words: Vec<String> = lines.iter().map(|l| l.text.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        let kana = words.iter().flat_map(|w| w.chars()).any(|c| script(c) == Some(Script::Kana));
        let runs = runs(&words, verses(lines), to, kana);
        let mut asked = vec![];
        for (at, from) in &runs {
            asked.extend(pieces(at).into_iter().map(|p| Asked { from, text: marked(&words[p.clone()]), at: p }));
        }
        let got = self.ask(&asked, to).await?;
        let mut langs: Vec<(&str, usize)> = vec![];
        let mut found: HashMap<Range<usize>, Vec<String>> = HashMap::new();
        for (a, (text, lang)) in asked.iter().zip(&got) {
            match langs.iter_mut().find(|l| l.0 == lang) {
                Some(l) => l.1 += a.at.len(),
                None => langs.push((lang, a.at.len())),
            }
            if let Some(new) = apart(text, &words[a.at.clone()]) {
                found.insert(a.at.clone(), new);
            }
        }
        let alone: Vec<String> = (0..words.len()).map(|k| found.get(&(k..k + 1)).map_or(String::new(), |l| l[0].clone())).collect();
        let mut done = alone.clone();
        for (at, _) in &runs {
            let good = |p: &Range<usize>| p.len() == 1 || found.get(p).is_some_and(|new| in_place(new, &alone[p.clone()]));
            for p in fewest(at, pieces(at).into_iter().filter(good).collect()) {
                if let Some(new) = found.get(&p) {
                    done[p].clone_from_slice(new);
                }
            }
        }
        anyhow::ensure!(words.iter().all(String::is_empty) || done.iter().any(|l| !l.is_empty()), "Google's answer is empty");
        if to == "fa" {
            done.iter_mut().for_each(|l| *l = half_spaces(l));
        }
        // Of a song in two languages, the one that had to be translated.
        let from = langs.iter().filter(|l| l.0 != to).max_by_key(|l| l.1).map_or(to, |l| l.0).to_owned();
        Ok(Translation { lang: to.to_owned(), from, lines: done })
    }

    /// The answers in the order of what was asked, each with the language it was made from.
    async fn ask(&self, all: &[Asked], to: &str) -> anyhow::Result<Vec<(String, String)>> {
        let mut got: Vec<Option<(String, String)>> = vec![None; all.len()];
        // A chorus comes several times, and is asked for once.
        let first: Vec<usize> = all.iter().map(|a| all.iter().position(|b| (a.from, &a.text) == (b.from, &b.text)).unwrap_or(0)).collect();
        for part in parts(all, |k| first[k] == k) {
            let from = all[part[0]].from;
            let words: Vec<(&str, &str)> = part.iter().map(|k| ("q", all[*k].text.as_str())).collect();
            let ask = self.http.post(ADDRESS).query(&[("client", "gtx"), ("sl", from), ("tl", to), ("format", "html"), ("v", "1.0")]).form(&words);
            let answer: Value = ask.send().await?.error_for_status()?.json().await?;
            let new = read(&answer, from, part.len()).context("Google's answer is not a translation")?;
            part.into_iter().zip(new).for_each(|(k, n)| got[k] = Some(n));
        }
        first.into_iter().map(|k| got[k].clone()).collect::<Option<_>>().context("a part of the translation is missing")
    }
}

/// Lines that go to Google together.
struct Asked {
    /// The language they are in, or "auto".
    from: &'static str,
    /// As HTML.
    text: String,
    at: Range<usize>,
}

/// What goes into one request: of one language, and not too long.
fn parts(all: &[Asked], wanted: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
    let mut parts: Vec<(Vec<usize>, usize)> = vec![];
    for (k, a) in all.iter().enumerate().filter(|a| wanted(a.0)) {
        let n = a.text.chars().count();
        match parts.iter_mut().find(|p| all[p.0[0]].from == a.from && p.1 + n <= MOST) {
            Some(p) => {
                p.0.push(k);
                p.1 += n;
            }
            None => parts.push((vec![k], n)),
        }
    }
    parts.into_iter().map(|p| p.0).collect()
}

/// The verses again, cut where the language changes, each with what [`source`] says of it.
fn runs(words: &[String], verses: Vec<Range<usize>>, to: &str, kana: bool) -> Vec<(Range<usize>, &'static str)> {
    let mut all: Vec<(Range<usize>, &str)> = vec![];
    for v in verses {
        for k in v.clone() {
            let from = source(&words[k], to, kana);
            match all.last_mut().filter(|l| k > v.start && l.1 == from) {
                Some(last) => last.0.end = k + 1,
                None => all.push((k..k + 1, from)),
            }
        }
    }
    all
}

/// What is asked for of a run of lines: all of it, fours, pairs, and each line alone.
fn pieces(at: &Range<usize>) -> Vec<Range<usize>> {
    let mut all = vec![at.clone()];
    for (size, step) in [(4, 2), (2, 1), (1, 1)] {
        if size < at.len() {
            all.extend((at.start..=at.end - size).step_by(step).map(|k| k..k + size));
        }
    }
    all
}

/// The run out of as few of these pieces as can be: so many lines were seen together. The
/// pieces of one line are always among them.
fn fewest(at: &Range<usize>, pieces: Vec<Range<usize>>) -> Vec<Range<usize>> {
    // For each place the best way there from the start.
    let mut best: Vec<Option<Vec<Range<usize>>>> = vec![None; at.len() + 1];
    best[0] = Some(vec![]);
    for end in at.start + 1..=at.end {
        let ways = pieces.iter().filter(|p| p.end == end).filter_map(|p| {
            let mut way = best[p.start - at.start].clone()?;
            way.push(p.clone());
            Some(way)
        });
        best[end - at.start] = ways.min_by_key(Vec::len);
    }
    best.pop().flatten().unwrap_or_default()
}

/// Whether the lines still say what each says `alone`, as far as their lengths tell: a line of
/// which much is gone gave its words to the one beside it.
fn in_place(new: &[String], alone: &[String]) -> bool {
    let letters = |l: &String| l.chars().filter(|c| c.is_alphanumeric()).count();
    new.iter().zip(alone).all(|(n, a)| (letters(n), letters(a)) == (0, 0) || letters(n) * 5 >= letters(a) * 3 && letters(n) * 3 <= letters(a) * 5 + 12)
}

/// The verses of a song. A very short one goes with the next, a long one in halves.
fn verses(lines: &[Line]) -> Vec<Range<usize>> {
    const SHORT: usize = 3;
    let mut all: Vec<Range<usize>> = vec![];
    let starts = (0..lines.len()).filter(|k| *k == 0 || lines[*k].verse).chain([lines.len()]).collect::<Vec<_>>();
    for v in starts.windows(2).map(|w| w[0]..w[1]) {
        match all.last_mut().filter(|l| l.len() < SHORT && l.len() + v.len() <= TOGETHER) {
            Some(last) => last.end = v.end,
            None => {
                let pieces = v.len().div_ceil(TOGETHER);
                // Lines often come in pairs, so an even number stays together.
                let size = v.len().div_ceil(pieces).next_multiple_of(2);
                all.extend(v.clone().step_by(size).map(|from| from..(from + size).min(v.end)));
            }
        }
    }
    all
}

#[derive(Clone, Copy, PartialEq)]
enum Script {
    Latin,
    Arabic,
    Cyrillic,
    Hangul,
    Kana,
    Han,
}

fn script(c: char) -> Option<Script> {
    match c {
        '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7a3}' => Some(Script::Hangul),
        '\u{3041}'..='\u{30fa}' => Some(Script::Kana),
        '\u{3400}'..='\u{9fff}' => Some(Script::Han),
        '\u{0620}'..='\u{06d3}' => Some(Script::Arabic),
        '\u{0400}'..='\u{052f}' => Some(Script::Cyrillic),
        'a'..='z' | 'A'..='Z' | '\u{00c0}'..='\u{024f}' => Some(Script::Latin),
        _ => None,
    }
}

/// The language a line is said to be in. By itself Google takes the one of most words, and
/// leaves the others as they are; said to be Korean, a line has its English translated too.
fn source(line: &str, to: &str, kana: bool) -> &'static str {
    let has = |s: Script| line.chars().any(|c| script(c) == Some(s));
    let own = match to {
        "fa" | "ar" | "ur" | "ckb" | "ps" => Some(Script::Arabic),
        "ru" | "uk" | "bg" | "sr" | "tg" => Some(Script::Cyrillic),
        "ko" => Some(Script::Hangul),
        "ja" => Some(Script::Kana),
        "zh-CN" | "zh-TW" => Some(Script::Han),
        _ => None,
    };
    if own.is_some_and(has) {
        // What is in their language already is not what they need.
        return if has(Script::Latin) { "en" } else { "auto" };
    }
    if has(Script::Hangul) {
        "ko"
    } else if has(Script::Kana) || kana && has(Script::Han) {
        "ja"
    } else if has(Script::Han) {
        "zh-CN"
    } else {
        "auto"
    }
}

const QUOTES: [char; 5] = ['"', '“', '”', '«', '»'];
const COMMAS: [char; 4] = [',', '،', '、', '，'];

/// The lines as one text, each between marks. Lines of songs end without a comma, and with
/// one Google sees where a thought goes on.
fn marked(lines: &[String]) -> String {
    let mut all = String::from("<pre>");
    for (k, l) in lines.iter().enumerate() {
        if k > 0 {
            all.push(' ');
        }
        let goes_on = k + 1 < lines.len() && l.ends_with(char::is_alphanumeric);
        let comma = match l.chars().next_back().and_then(script) {
            _ if !goes_on => "",
            Some(Script::Arabic) => "،",
            Some(Script::Kana | Script::Han) => "、",
            _ => ",",
        };
        all.push_str(&format!("<a i={k}>{}{comma}</a>", escaped(l)));
    }
    all + "</pre>"
}

/// The lines back out of the marks, or `None` where one of them has nothing.
fn apart(answer: &str, lines: &[String]) -> Option<Vec<String>> {
    let mut got = vec![String::new(); lines.len()];
    for piece in answer.split("<a i=").skip(1) {
        let (k, words) = piece.split_once('>')?;
        let line = got.get_mut(k.trim_matches('"').parse::<usize>().ok()?)?;
        // Word order may bring a line in two pieces.
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(plain(words).trim());
    }
    for (new, old) in got.iter_mut().zip(lines) {
        // Marks that no line had: they belonged to a whole sentence.
        if !old.contains(QUOTES) {
            new.retain(|c| !QUOTES.contains(&c));
        }
        let mut l = new.trim_start_matches(|c: char| COMMAS.contains(&c) || c == '.' || c.is_whitespace()).trim_end();
        if !old.ends_with(COMMAS) {
            l = l.trim_end_matches(COMMAS).trim_end();
        }
        if !old.ends_with('.') && !l.ends_with("..") {
            l = l.trim_end_matches('.');
        }
        *new = l.to_owned();
        if old.contains(char::is_alphanumeric) && !new.contains(char::is_alphanumeric) {
            return None;
        }
    }
    Some(got)
}

fn escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Words out of HTML.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    [("&quot;", "\""), ("&#39;", "'"), ("&lt;", "<"), ("&gt;", ">"), ("&nbsp;", " "), ("&amp;", "&")].iter().fold(out, |s, (a, b)| s.replace(a, b))
}

/// The texts, each with its language: Google names it only where it had to find it out.
fn read(answer: &Value, from: &str, count: usize) -> Option<Vec<(String, String)>> {
    let all = answer.as_array().filter(|a| a.len() == count)?;
    all.iter().map(|one| Some(match one.as_str() {
        Some(text) => (text.to_owned(), from.to_owned()),
        None => (one[0].as_str()?.to_owned(), one[1].as_str()?.to_owned()),
    })).collect()
}

/// Google writes Persian with spaces where half-spaces belong: "می شناسم", "قایق های".
fn half_spaces(line: &str) -> String {
    const HALF: char = '\u{200c}';
    const BEFORE: [&str; 2] = ["می", "نمی"];
    const AFTER: [&str; 8] = ["ها", "های", "هایی", "هایم", "هایت", "هایش", "هایمان", "ترین"];
    let persian = |w: &str| w.starts_with(|c: char| ('\u{0620}'..='\u{06cc}').contains(&c) && c.is_alphabetic());
    let mut out = String::with_capacity(line.len());
    let mut last = "";
    for word in line.split(' ') {
        if !last.is_empty() {
            let bare = word.trim_end_matches(|c: char| !c.is_alphabetic());
            let joined = BEFORE.contains(&last) && persian(word) || AFTER.contains(&bare) && last.ends_with(char::is_alphabetic) && persian(last);
            out.push(if joined { HALF } else { ' ' });
        }
        out.push_str(word);
        last = word;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn words(all: &[&str]) -> Vec<String> {
        all.iter().map(|l| (*l).to_owned()).collect()
    }

    /// A verse begins where a line starts with a star.
    fn song(all: &[&str]) -> Vec<Line> {
        all.iter().map(|l| Line { start_ms: 0, end_ms: 0, text: l.trim_start_matches('*').into(), verse: l.starts_with('*') }).collect()
    }

    #[test]
    fn each_line_keeps_its_place() {
        let two = words(&["The tide & I", "went out (oh)", "again"]);
        assert_eq!(marked(&two), "<pre><a i=0>The tide &amp; I,</a> <a i=1>went out (oh)</a> <a i=2>again</a></pre>");
        let answer = "<pre style=\"x\"><a i=0>جزر و مد &amp; من،</a> <a i=2>دوباره</a> <a i=1>بیرون</a> <a i=1>رفتیم (آه)</a></pre>";
        assert_eq!(apart(answer, &two), Some(words(&["جزر و مد & من", "بیرون رفتیم (آه)", "دوباره"])));
        assert_eq!(apart("<pre><a i=0>both</a> <a i=1>,</a> <a i=2>c</a></pre>", &two), None, "the second line has nothing");
        assert_eq!(apart("<a i=7>x</a>", &two), None);
        assert_eq!(plain("it&#39;s &quot;<b>so</b>&quot; &amp;lt;"), "it's \"so\" &lt;");
    }

    #[test]
    fn an_answer_is_read_with_and_without_its_languages() {
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(read(&json!([["یک", "en"], ["دو", "es"]]), "auto", 2), Some(vec![pair("یک", "en"), pair("دو", "es")]));
        assert_eq!(read(&json!(["یک"]), "ko", 1), Some(vec![pair("یک", "ko")]));
        assert_eq!(read(&json!(["یک"]), "ko", 2), None, "one is missing");
        assert_eq!(read(&json!({"error": 1}), "ko", 1), None);
    }

    #[test]
    fn verses_stay_together() {
        let ranges = |all: &[&str]| verses(&song(all)).iter().map(|r| (r.start, r.end)).collect::<Vec<_>>();
        assert_eq!(ranges(&["*a", "b", "c", "*d", "e", "f"]), [(0, 3), (3, 6)]);
        assert_eq!(ranges(&["*a", "*b", "c", "*d", "e", "f"]), [(0, 3), (3, 6)], "a line alone goes with the next verse");
        assert_eq!(ranges(&["a"; 19]), [(0, 8), (8, 16), (16, 19)]);
        assert_eq!(ranges(&["a"; 10]), [(0, 6), (6, 10)]);
        assert!(verses(&[]).is_empty());
    }

    #[test]
    fn a_line_in_two_languages_goes_as_the_one_google_would_leave() {
        let of = |l: &str, to| source(&format!("Hold the light {l}"), to, false);
        assert_eq!((of("끝없이 on stage", "fa"), of("ひかり", "fa"), of("光", "fa"), of("and wait", "fa")), ("ko", "ja", "zh-CN", "auto"));
        assert_eq!(source("光", "fa", true), "ja", "the song has Japanese letters elsewhere");
        assert_eq!((of("끝없이", "ko"), of("نور", "fa"), of("نور", "es")), ("en", "en", "auto"));
        assert_eq!(source("نور", "fa", false), "auto");
    }

    #[test]
    fn a_verse_is_cut_where_its_language_changes() {
        let all = words(&["one", "two", "끝없이", "three", "four"]);
        assert_eq!(runs(&all, vec![0..4, 4..5], "fa", false), [(0..2, "auto"), (2..3, "ko"), (3..4, "auto"), (4..5, "auto")]);
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init, reason = "one piece is one range")]
    fn a_verse_is_made_of_its_largest_good_pieces() {
        assert_eq!(pieces(&(3..4)), [3..4]);
        assert_eq!(pieces(&(0..5)), [0..5, 0..4, 0..2, 1..3, 2..4, 3..5, 0..1, 1..2, 2..3, 3..4, 4..5]);
        assert_eq!(fewest(&(0..5), pieces(&(0..5))), [0..5]);
        assert_eq!(fewest(&(2..5), vec![3..5, 2..3, 3..4, 4..5]), [2..3, 3..5]);
        assert_eq!(fewest(&(7..8), vec![7..8]), [7..8]);
    }

    #[test]
    fn words_that_went_to_another_line_are_seen() {
        let alone = words(&["این دنیای سرد را حس کن", "این لحظه که قرمز می‌شود", ""]);
        assert!(in_place(&words(&["دنیای سرد را حس کن که", "در این لحظه قرمز می‌شود", ""]), &alone));
        assert!(!in_place(&words(&["این دنیای سرد را حس کن در این لحظه", "قرمز", ""]), &alone));
    }

    #[test]
    fn long_songs_go_in_parts() {
        let one = |from, n: usize| Asked { from, text: "x".repeat(n), at: 0..1 };
        let all = [one("auto", 8000), one("ko", 10), one("auto", 3999), one("auto", 9000), one("ko", 5)];
        assert_eq!(parts(&all, |_| true), [vec![0, 2], vec![1, 4], vec![3]]);
        assert_eq!(parts(&all, |k| k > 2), [vec![3], vec![4]]);
    }

    #[test]
    fn persian_gets_its_half_spaces() {
        assert_eq!(half_spaces("جایی که می شناسم"), "جایی که می\u{200c}شناسم");
        assert_eq!(half_spaces("قایق های، کاغذی نمی روند"), "قایق\u{200c}های، کاغذی نمی\u{200c}روند");
        assert_eq!(half_spaces("ها ها می"), "ها\u{200c}ها می");
        assert_eq!(half_spaces("OK های"), "OK های");
    }

    #[test]
    fn languages_have_names() {
        assert_eq!((name("fa"), name("xx")), ("فارسی", "xx"));
    }

    /// Asks Google for real: `cargo test -p lyrics -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "it asks Google"]
    async fn google_answers() {
        let google = Google::new().unwrap();
        let mut all = song(&["*The river never asked my name", "and I walked on", "*You know that we are glowing", "Gonna be, gonna be golden", "느껴봐, set me on fire", "*Nunca me preguntó", "por qué me fui", "ni a dónde"]);
        all.extend((1..=40).map(|k| song(&[&format!("I walked {k} miles")]).remove(0)));
        let t = google.translate(&all, "fa").await.unwrap();
        all.iter().zip(&t.lines).take(9).for_each(|(a, b)| println!("{} = {b}", a.text));
        assert_eq!((t.lines.len(), t.from.as_str()), (48, "en"));
        assert!(t.lines.iter().all(|l| !l.is_empty()));
        assert!(!t.lines[4].contains('느') && t.lines[5].starts_with(|c| script(c) == Some(Script::Arabic)));
    }
}
