//! The way back: the pages before this one.

use crate::app::Page;

const MOST: usize = 50;

#[derive(Debug, Default)]
pub struct Way(Vec<Page>);

impl Way {
    /// Goes from one page to another. Settings are only looked into: they are never on the
    /// way back, and what was before them still is.
    pub fn go(&mut self, from: Page, to: &Page) {
        if from != Page::Settings {
            self.0.push(from);
        }
        if self.0.last() == Some(to) {
            self.0.pop();
        }
        if self.0.len() > MOST {
            self.0.remove(0);
        }
    }

    /// A page from the side begins a new way: it leads Home.
    pub fn begin(&mut self) {
        self.0 = vec![Page::Home];
    }

    /// The page before; Home where there is none.
    pub fn back(&mut self) -> Page {
        self.0.pop().unwrap_or(Page::Home)
    }

    /// A page that is gone is no longer on the way.
    pub fn forget(&mut self, page: &Page) {
        self.0.retain(|p| p != page);
        self.0.dedup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(id: &str) -> Page {
        Page::List(id.into())
    }

    /// Goes to each of these in turn, then back until Home; what is seen on the way back.
    fn back(way: &mut Way, pages: &[Page]) -> Vec<Page> {
        for p in pages.windows(2) {
            way.go(p[0].clone(), &p[1]);
        }
        let mut seen = vec![];
        while seen.last() != Some(&Page::Home) {
            seen.push(way.back());
        }
        seen
    }

    #[test]
    fn settings_lead_back_and_are_never_led_to() {
        assert_eq!(back(&mut Way::default(), &[Page::Home, list("a"), Page::Settings]), [list("a"), Page::Home]);
        assert_eq!(back(&mut Way::default(), &[Page::Home, list("a"), Page::Settings, Page::Recent]), [list("a"), Page::Home]);
        // From a page to Settings and to the same page again.
        assert_eq!(back(&mut Way::default(), &[Page::Home, list("a"), Page::Settings, list("a")]), [Page::Home]);
        assert_eq!(back(&mut Way::default(), &[Page::Settings, Page::Settings]), [Page::Home]);
    }

    #[test]
    fn a_playlist_from_the_side_leads_home() {
        let mut way = Way::default();
        way.go(Page::Home, &Page::Search);
        way.go(Page::Search, &Page::Settings);
        way.begin();
        let artist = Page::Artist("n".into());
        assert_eq!(back(&mut way, &[list("a"), artist.clone(), Page::Album("m".into())]), [artist, list("a"), Page::Home]);
    }

    #[test]
    fn a_deleted_playlist_is_not_on_the_way() {
        let mut way = Way::default();
        for (from, to) in [(Page::Recent, list("a")), (list("a"), Page::Recent), (Page::Recent, list("b"))] {
            way.go(from, &to);
        }
        way.forget(&list("a"));
        assert_eq!((way.back(), way.back()), (Page::Recent, Page::Home));
    }
}
