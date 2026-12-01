//! The rating in the editor: the lines Properties and Problems show and the cache they are worked out into. The words
//! themselves are `webcraft_catalogue::words`, which the command line and the agent tools use too.

use webcraft_catalogue::words::{element_line, site_line};
use webcraft_catalogue::{ElementRating, SiteRating};

/// What the rating's lines were last worked out for, so a frame doesn't rate the site again (it runs the check on all of
/// it) until the document changes.
#[derive(Default)]
pub struct RatingState {
    site: Option<((u64, u64), SiteRating)>,
    element: Option<(ElementKey, Option<ElementRating>)>,
}

/// The generation and revision of the document, the page, and the element's path.
type ElementKey = (u64, u64, usize, Vec<usize>);

impl crate::App {
    /// The site's rating as of this revision of the document.
    pub(crate) fn site_rating(&mut self) -> SiteRating {
        let key = (self.generation, self.doc.revision());
        if self.rating.site.as_ref().is_none_or(|(k, _)| *k != key) {
            self.rating.site = Some((key, webcraft_catalogue::rate_site(self.doc.site())));
        }
        self.rating.site.as_ref().map_or_else(|| webcraft_catalogue::rate_site(self.doc.site()), |(_, rated)| rated.clone())
    }

    /// The line for the site, at the top of Problems.
    pub(crate) fn site_rating_line(&mut self) -> String {
        let rated = self.site_rating();
        site_line(self.doc.site(), &rated)
    }

    /// The line Properties shows for the element at `path` of the open page.
    pub(crate) fn element_rating_line(&mut self, path: &[usize]) -> Option<String> {
        let page = self.doc.page();
        let key = (self.generation, self.doc.revision(), page, path.to_vec());
        if self.rating.element.as_ref().is_none_or(|(k, _)| *k != key) {
            let rated = webcraft_catalogue::rate_element(self.doc.site(), page, path);
            self.rating.element = Some((key, rated));
        }
        self.rating.element.as_ref().and_then(|(_, r)| r.as_ref()).map(element_line)
    }
}
