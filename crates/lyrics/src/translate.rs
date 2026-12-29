//! A song's words in another language, from Google Translate's address without a key. It is
//! not official and may be limited some day. The words go to Google, and nothing else.

use anyhow::Context;
use model::Translation;
use serde_json::Value;

const ADDRESS: &str = "https://translate.googleapis.com/translate_a/single";
/// Letters in one request; almost every song fits.
const MOST: usize = 4_000;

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
    pub async fn translate(&self, lines: &[&str], to: &str) -> anyhow::Result<Translation> {
        let mut all = Translation { lang: to.to_owned(), from: String::new(), lines: Vec::with_capacity(lines.len()) };
        for part in parts(lines) {
            let words = part.iter().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n");
            let ask = self.http.post(ADDRESS).query(&[("client", "gtx"), ("sl", "auto"), ("tl", to), ("dt", "t")]).form(&[("q", &words)]);
            let answer: Value = ask.send().await?.error_for_status()?.json().await?;
            let (from, done) = read(&answer, part.len()).context("Google's answer is not a translation")?;
            if all.from.is_empty() {
                all.from = from;
            }
            all.lines.extend(done.into_iter().map(|l| if to == "fa" { half_spaces(&l) } else { l }));
        }
        Ok(all)
    }
}

/// The lines in as many requests as they need.
fn parts<'a>(lines: &'a [&'a str]) -> Vec<&'a [&'a str]> {
    let (mut all, mut from, mut letters) = (vec![], 0, 0);
    for (k, l) in lines.iter().enumerate() {
        let n = l.chars().count() + 1;
        if letters + n > MOST && k > from {
            all.push(&lines[from..k]);
            (from, letters) = (k, 0);
        }
        letters += n;
    }
    if from < lines.len() {
        all.push(&lines[from..]);
    }
    all
}

/// The language it was, and `count` lines. The answer is in pieces, each with the words it
/// was made from: their line breaks say which line a piece belongs to, even where Google
/// made one sentence of two lines.
fn read(answer: &Value, count: usize) -> Option<(String, Vec<String>)> {
    let mut lines = vec![String::new(); count];
    let mut at = 0;
    for piece in answer[0].as_array()? {
        let (Some(new), Some(old)) = (piece[0].as_str(), piece[1].as_str()) else { continue };
        let breaks = old.matches('\n').count();
        if new.matches('\n').count() == breaks {
            for (k, l) in new.split('\n').enumerate() {
                if let Some(line) = lines.get_mut(at + k) {
                    line.push_str(l);
                }
            }
        } else if let Some(line) = lines.get_mut(at) {
            line.push_str(&new.replace('\n', " "));
        }
        at += breaks;
    }
    let lines: Vec<String> = lines.iter().map(|l| l.trim().to_owned()).collect();
    let whole = at + 1 >= count && at <= count && lines.iter().any(|l| !l.is_empty());
    whole.then(|| (answer[2].as_str().unwrap_or_default().to_owned(), lines))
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

    #[test]
    fn each_line_keeps_its_place() {
        let v = json!([[["یک\n", "one\n"], ["دو. ", "two. "], ["سه\n", "three\n"], ["چهار", "four"], [null, null, null, "chahar"]], null, "en"]);
        let lines = ["یک", "دو. سه", "چهار"].map(str::to_owned).to_vec();
        assert_eq!(read(&v, 3), Some(("en".into(), lines)));
        // Two lines became one sentence: the second one stays without a translation.
        let v = json!([[["both", "a\nb\n"], ["c", "c"]], null, "de"]);
        assert_eq!(read(&v, 3).unwrap().1, ["both", "", "c"]);
        assert_eq!(read(&v, 9), None, "lines are missing");
        assert_eq!(read(&json!({"error": 1}), 1), None);
        assert_eq!(read(&json!([[["", "a"]], null, "en"]), 1), None);
    }

    #[test]
    fn long_songs_go_in_parts() {
        let line = "x".repeat(999);
        let lines = vec![line.as_str(); 9];
        assert_eq!(parts(&lines).iter().map(|p| p.len()).collect::<Vec<_>>(), [4, 4, 1]);
        let long = "x".repeat(MOST * 2);
        assert_eq!(parts(&[&long, "a"]).len(), 2);
        assert!(parts(&[]).is_empty());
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
        let lines: Vec<String> = (1..=40).map(|k| format!("The river never asked my name, and I walked {k} miles")).collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let t = Google::new().unwrap().translate(&lines, "fa").await.unwrap();
        println!("{} from {}: {}", t.lines.len(), t.from, t.lines[0]);
        assert_eq!((t.lines.len(), t.from.as_str()), (40, "en"));
        assert!(t.lines.iter().all(|l| !l.is_empty()));
    }
}
