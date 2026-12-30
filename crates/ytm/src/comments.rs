//! Adapted from Aeri (GPL-3.0), src/ytm.rs and src/ui/comments.rs at 730d6a0.
//! What people wrote under a song. A comment is told in two places: the list has its keys,
//! and what they stand for comes beside it.

use model::Comment;
use serde_json::Value;

use crate::parse::arr;

/// Some comments, and how to ask for more.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talk {
    /// "1,204": only the first answer says it.
    pub count: Option<String>,
    pub all: Vec<Comment>,
    pub next: Option<String>,
}

/// The token for a song's first comments, from its page. `None`: nobody can write there.
pub(crate) fn first(watch: &Value) -> Option<String> {
    let tabs = &watch["contents"]["singleColumnMusicWatchNextResultsRenderer"]["tabbedRenderer"]["watchNextTabbedResultsRenderer"]["tabs"];
    let list = arr(tabs).iter().map(|t| &t["tabRenderer"]).find(|t| t["title"] == "Comments")?;
    let next = &list["content"]["sectionListRenderer"]["continuations"][0];
    let token = next.as_object()?.values().find_map(|v| v["continuation"].as_str())?;
    Some(token.to_owned())
}

fn token(item: &Value) -> Option<String> {
    let more = &item["continuationItemRenderer"];
    let token = more["continuationEndpoint"]["continuationCommand"]["token"].as_str();
    token.or_else(|| more["button"]["buttonRenderer"]["command"]["continuationCommand"]["token"].as_str()).map(str::to_owned)
}

fn comment(keys: &Value, told: &[Value], answers: Option<String>) -> Option<Comment> {
    let by_key = |k: &str| {
        let key = keys[k].as_str()?;
        told.iter().find(|m| m["entityKey"] == key).map(|m| &m["payload"])
    };
    let c = &by_key("commentKey")?["commentEntityPayload"];
    let text = |v: &Value| v.as_str().unwrap_or_default().trim().to_owned();
    // An answer begins with whom it is for, after a sign that cannot be seen.
    let words = c["properties"]["content"]["content"].as_str()?.trim_start_matches('\u{200b}').trim();
    Some(Comment {
        id: keys["commentId"].as_str()?.to_owned(),
        by: text(&c["author"]["displayName"]),
        face: c["author"]["avatarThumbnailUrl"].as_str().map(str::to_owned),
        artist: c["author"]["isCreator"] == true || c["author"]["isArtist"] == true,
        when: text(&c["properties"]["publishedTime"]),
        text: words.to_owned(),
        likes: text(&c["toolbar"]["likeCountNotliked"]),
        loved: by_key("toolbarStateKey").is_some_and(|t| t["engagementToolbarStateEntityPayload"]["heartState"] == "TOOLBAR_HEART_STATE_HEARTED"),
        count: text(&c["toolbar"]["replyCount"]),
        answered: answers.is_some(),
        answers,
    })
}

/// Answers to answers come inside of them: here all stand under the first comment.
fn take(items: &[Value], told: &[Value], inside: bool, to: &mut Talk) {
    for item in items {
        let thread = &item["commentThreadRenderer"];
        if thread.is_null() {
            let alone = &item["commentViewModel"];
            let keys = if alone["commentViewModel"].is_null() { alone } else { &alone["commentViewModel"] };
            to.all.extend(comment(keys, told, None));
            if let Some(t) = token(item) {
                to.next = Some(t);
            }
            continue;
        }
        let under = arr(&thread["replies"]["commentRepliesRenderer"]["subThreads"]);
        let answers = if inside { None } else { under.iter().find_map(token) };
        to.all.extend(comment(&thread["commentViewModel"]["commentViewModel"], told, answers));
        if inside {
            let comments: Vec<Value> = under.iter().filter(|u| token(u).is_none()).cloned().collect();
            take(&comments, told, true, to);
        }
    }
}

/// `inside`: these are the answers to a comment.
pub(crate) fn talk(v: &Value, inside: bool) -> Option<Talk> {
    let told = arr(&v["frameworkUpdates"]["entityBatchUpdate"]["mutations"]);
    let mut to = Talk::default();
    let parts = v["onResponseReceivedEndpoints"].as_array()?;
    for part in parts {
        for k in ["reloadContinuationItemsCommand", "appendContinuationItemsAction"] {
            let items = arr(&part[k]["continuationItems"]);
            let count = items.iter().find_map(|i| i["commentsHeaderRenderer"]["commentsCount"]["runs"][0]["text"].as_str());
            to.count = to.count.or_else(|| count.map(str::to_owned));
            take(items, told, inside, &mut to);
        }
    }
    Some(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn keys(id: &str) -> Value {
        json!({"commentId": id, "commentKey": format!("k-{id}"), "toolbarStateKey": format!("t-{id}")})
    }

    fn told(id: &str, words: &str, replies: &str) -> Value {
        json!({"entityKey": format!("k-{id}"), "payload": {"commentEntityPayload": {
            "author": {"displayName": format!("@{id}"), "avatarThumbnailUrl": "face", "isCreator": id == "a"},
            "properties": {"publishedTime": "1 year ago", "content": {"content": words}},
            "toolbar": {"likeCountNotliked": "29", "replyCount": replies}}}})
    }

    fn more(token: &str) -> Value {
        json!({"continuationItemRenderer": {"continuationEndpoint": {"continuationCommand": {"token": token}}}})
    }

    fn thread(id: &str, under: Value) -> Value {
        json!({"commentThreadRenderer": {"commentViewModel": {"commentViewModel": keys(id)}, "replies": {"commentRepliesRenderer": {"subThreads": under}}}})
    }

    #[test]
    fn a_page_of_comments_is_read_with_its_ways_on() {
        let v = json!({
            "onResponseReceivedEndpoints": [
                {"reloadContinuationItemsCommand": {"continuationItems": [{"commentsHeaderRenderer": {"commentsCount": {"runs": [{"text": "1,204"}]}}}]}},
                {"reloadContinuationItemsCommand": {"continuationItems": [thread("a", json!([more("ANSWERS")])), thread("b", json!([])), thread("gone", json!([])), more("NEXT")]}}],
            "frameworkUpdates": {"entityBatchUpdate": {"mutations": [told("a", "One\nTwo ", "2"), told("b", "🍒", ""),
                {"entityKey": "t-b", "payload": {"engagementToolbarStateEntityPayload": {"heartState": "TOOLBAR_HEART_STATE_HEARTED"}}}]}}});
        let t = talk(&v, false).unwrap();
        assert_eq!((t.count.as_deref(), t.next.as_deref(), t.all.len()), (Some("1,204"), Some("NEXT"), 2));
        let (a, b) = (&t.all[0], &t.all[1]);
        assert_eq!((a.text.as_str(), a.artist, a.loved, a.count.as_str(), a.answers.as_deref()), ("One\nTwo", true, false, "2", Some("ANSWERS")));
        assert_eq!((b.text.as_str(), b.artist, b.loved, b.likes.as_str(), b.answers.as_deref()), ("🍒", false, true, "29", None));
        assert!(talk(&json!({}), false).is_none());
    }

    #[test]
    fn answers_to_answers_stand_with_the_others() {
        let v = json!({
            "onResponseReceivedEndpoints": [{"appendContinuationItemsAction": {"continuationItems": [
                thread("c", json!([thread("d", json!([])), more("DEEPER")])), {"commentViewModel": keys("e")}, more("NEXT")]}}],
            "frameworkUpdates": {"entityBatchUpdate": {"mutations": [told("c", "\u{200b}@a yes", ""), told("d", "no", ""), told("e", "well", "")]}}});
        let t = talk(&v, true).unwrap();
        assert_eq!(t.all.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["@a yes", "no", "well"]);
        assert_eq!(t.next.as_deref(), Some("NEXT"));
    }

    #[test]
    fn a_song_without_comments_has_no_way_to_them() {
        let page = |content: Value| json!({"contents": {"singleColumnMusicWatchNextResultsRenderer": {"tabbedRenderer": {"watchNextTabbedResultsRenderer": {"tabs": [
            {"tabRenderer": {"title": "Up next"}}, {"tabRenderer": {"title": "Comments", "content": content}}]}}}}});
        assert_eq!(first(&page(json!({"sectionListRenderer": {"continuations": [{"reloadContinuationData": {"continuation": "T"}}]}}))), Some("T".into()));
        assert_eq!(first(&page(json!({"messageRenderer": {}}))), None);
        assert_eq!(first(&json!({})), None);
    }
}
