//! Adapted from Aeri (GPL-3.0), src/webmusic.rs at 730d6a0.
//! The signed-in Google session: its cookies, and how requests are signed with them.

use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::RequestBuilder;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    cookie: String,
    index: u32,
    /// The brand channel to act as, when it isn't the account's own.
    page_id: Option<String>,
    pub(crate) visitor: Option<String>,
}

/// Says nothing of the cookies, whatever prints it.
impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Session(hidden)")
    }
}

pub(crate) fn unix_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Session {
    pub(crate) fn new(cookie: String, index: u32, page_id: Option<String>, visitor: Option<String>) -> Self {
        Self { cookie, index, page_id, visitor }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.cookie.split(';').find_map(|kv| kv.trim().strip_prefix(name)?.strip_prefix('=')).filter(|v| !v.is_empty())
    }

    /// Whether both came from one sign-in, however old their other cookies are.
    pub(crate) fn same_sign_in(&self, other: &Self) -> bool {
        self.get("SAPISID") == other.get("SAPISID") && self.index == other.index && self.page_id == other.page_id
    }

    pub(crate) fn can_sign(&self) -> bool {
        self.get("SAPISID").or(self.get("__Secure-1PAPISID")).is_some()
    }

    /// `SAPISIDHASH`, as YouTube's own pages send it.
    fn authorization(&self, origin: &str, at: u64) -> anyhow::Result<String> {
        let parts: Vec<String> = [("SAPISIDHASH", "SAPISID"), ("SAPISID1PHASH", "__Secure-1PAPISID"), ("SAPISID3PHASH", "__Secure-3PAPISID")]
            .iter()
            .filter_map(|(scheme, cookie)| {
                let hash = Sha1::digest(format!("{at} {} {origin}", self.get(cookie)?));
                Some(format!("{scheme} {at}_{hash:x}"))
            })
            .collect();
        anyhow::ensure!(!parts.is_empty(), "the session has no key cookie");
        Ok(parts.join(" "))
    }

    pub(crate) fn sign(&self, req: RequestBuilder, origin: &str) -> anyhow::Result<RequestBuilder> {
        let mut req = req
            .header("Cookie", &self.cookie)
            .header("Authorization", self.authorization(origin, unix_secs())?)
            .header("X-Goog-AuthUser", self.index.to_string());
        if let Some(page) = &self.page_id {
            req = req.header("X-Goog-PageId", page);
        }
        Ok(req)
    }

    /// The session with a response's `Set-Cookie` lines taken in, when they change it.
    /// Google replaces the cookies as they are used, and ends a session that keeps sending
    /// the old ones. Deletions are left out: a dead session shows in the answers.
    pub(crate) fn updated<'a>(&self, set_cookies: impl IntoIterator<Item = &'a str>) -> Option<Self> {
        let year = 1970 + unix_secs() / 31_556_952;
        let mut jar: Vec<(String, String)> =
            self.cookie.split(';').filter_map(|kv| kv.trim().split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect();
        let mut changed = false;
        for line in set_cookies {
            let mut parts = line.split(';');
            let Some((name, value)) = parts.next().and_then(|kv| kv.trim().split_once('=')) else { continue };
            let attr = |key: &str| parts.clone().find_map(|a| a.trim().split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.trim()));
            let wide = attr("domain").is_some_and(|d| d.trim_start_matches('.').eq_ignore_ascii_case("youtube.com"));
            let gone = value.is_empty()
                || attr("max-age").is_some_and(|a| a.parse::<i64>().is_ok_and(|a| a <= 0))
                || attr("expires")
                    .and_then(|e| e.split(|c: char| !c.is_ascii_digit()).find(|t| t.len() == 4)?.parse::<u64>().ok())
                    .is_some_and(|y| y < year);
            if !wide || gone {
                continue;
            }
            match jar.iter_mut().find(|(k, _)| k == name) {
                Some((_, v)) if v == value => {}
                Some((_, v)) => {
                    *v = value.to_owned();
                    changed = true;
                }
                None => {
                    jar.push((name.to_owned(), value.to_owned()));
                    changed = true;
                }
            }
        }
        changed.then(|| Self { cookie: jar.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; "), ..self.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(cookie: &str) -> Session {
        Session::new(cookie.into(), 0, None, None)
    }

    #[test]
    fn signs_with_the_key_cookie_and_the_origin() {
        let s = session("A=1; SAPISID=key; B=2");
        // sha1("100 key https://music.youtube.com")
        let want = format!("SAPISIDHASH 100_{:x}", Sha1::digest("100 key https://music.youtube.com"));
        assert_eq!(s.authorization("https://music.youtube.com", 100).unwrap(), want);
        assert!(session("A=1; SAPISID=").authorization("x", 1).is_err());
        assert!(!session("NOTSAPISID=key").can_sign());
    }

    #[test]
    fn takes_replaced_cookies_but_not_deletions_or_other_domains() {
        let s = session("SAPISID=key; SIDCC=old");
        let new = s
            .updated([
                "SIDCC=new; Domain=.youtube.com; Path=/; Expires=Wed, 01 Jan 2098 00:00:00 GMT",
                "SAPISID=; Domain=.youtube.com; Max-Age=0",
                "OTHER=x; Domain=.google.com",
            ])
            .unwrap();
        assert_eq!(new.cookie, "SAPISID=key; SIDCC=new");
        assert!(new.updated(["SIDCC=new; Domain=.youtube.com"]).is_none());
    }

    #[test]
    fn never_prints_its_cookies() {
        assert!(!format!("{:?}", session("SAPISID=secret")).contains("secret"));
    }
}
