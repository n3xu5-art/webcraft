//! Why a command or a file operation is refused. Each refusal is a sentence the app can show.

use std::fmt;

use webcraft_model::file::FileError;
use webcraft_model::{BackendError, CodeError, ContentError, DrawingError, FormError, MAX_DRAWN, ReviewError, TokenError, TypeError, VideoError};

use crate::ElementPath;

/// A refused command, a page or element that doesn't exist, or a file that won't open or save.
#[derive(Clone, Debug, PartialEq)]
pub enum EditError {
    /// There is no page with this index.
    NoPage(usize),
    /// There is no element at this path.
    NoElement(ElementPath),
    /// The path is `[]`, the page body, and this command needs an element.
    BodyPath,
    /// A position in a list of children or pages is past the end; `len` is how many there are.
    NoPosition { index: usize, len: usize },
    /// An element can't be moved into itself or one of its own children.
    MoveIntoItself,
    /// A page name that is empty or uses anything but `a-z`, `0-9` and `-`.
    BadSlug(String),
    /// Another page already has this name.
    DuplicateSlug(String),
    /// A site needs at least one page.
    LastPage,
    /// A breakpoint with this id already exists.
    BreakpointExists(String),
    /// A breakpoint id that is empty or uses anything but `a-z`, `0-9` and `-`.
    BadBreakpointId(String),
    /// The site's name is empty once trimmed.
    EmptySiteName,
    /// The language is not a plausible BCP 47 tag.
    BadLanguage(String),
    /// There is no breakpoint with this id.
    NoBreakpoint(String),
    /// A breakpoint's width is not a finite number of zero or more.
    BadWidth,
    /// The breakpoint can't be removed: this element, on this page, still overrides it.
    Overridden { breakpoint: String, element: String, page: String },
    /// A page still has links to it: the first one found, by the linking element's name and its page.
    Linked { page: String, element: String, from: String },
    /// A colour or font id that is empty or uses anything but `a-z`, `0-9` and `-`.
    BadTokenId(String),
    /// A colour or font with this id already exists.
    TokenExists(String),
    /// There is no colour with this id (also: a paint names one the site doesn't have).
    NoToken(String),
    /// A colour's or font's name is empty once trimmed.
    EmptyTokenName,
    /// There is no font with this id (also: an element or the theme names one the site doesn't have).
    NoFont(String),
    /// A font's families or files break the rule; holds the sentence.
    BadFont(String),
    /// The font can't be removed: this element, on this page, still uses it; for the page theme
    /// `element` is "the page theme" and `page` is empty.
    FontUsed { font: String, element: String, page: String },
    /// A text property or a light/dark switch breaks the rule; holds the sentence.
    BadType(String),
    /// The colour can't be removed: this element, on this page, still uses it. For the page theme
    /// `element` is "the page theme" and `page` is empty (a page's name is never empty).
    TokenUsed { token: String, element: String, page: String },
    /// `Unlayout` needs one rectangle per child.
    WrongCount { expected: usize, got: usize },
    /// A drawn rectangle that isn't finite, is empty, or is out of range.
    BadRect,
    /// The element has a layout at this breakpoint, so it can't become a drawing until that is cleared.
    HasLayoutOverrides(String),
    /// A drawing is made with `Unlayout`, which has the rectangles to give the children.
    FreeNeedsRects,
    /// A drawing is only an element's own layout, never one at a breakpoint.
    FreeAtBreakpoint,
    /// A drawing can't have a layout at a breakpoint; names the breakpoint.
    DrawingAtBreakpoint(String),
    /// The element, or its parent, isn't a drawing (`Free`).
    NotDrawn,
    /// A reflow proposal that doesn't match the element's children any more.
    StaleProposal,
    /// The command would leave the site breaking the rule for drawn elements.
    Drawing(DrawingError),
    /// The command would leave an element where HTML doesn't allow it (a `div` in a `p`).
    Content(ContentError),
    /// The command would leave code that breaks its rules: an island or page code that is too long,
    /// an island with children or text, page code without its one marker line.
    Code(CodeError),
    /// `SetIsland` was given an element that is not a code island.
    NotAnIsland(ElementPath),
    /// The command would leave a review mark that breaks its rule (a bad id, words or shape, or an id used
    /// twice on a page).
    Review(ReviewError),
    /// The site has been handed over and the command would change something the designer keeps: holds
    /// the sentence, in plain words, naming what is protected and who to ask.
    Protected(String),
    /// The designer's line or note to the client breaks its rule; holds the sentence.
    Handover(String),
    /// The number of days after which the canary is called stale is out of range; holds the sentence.
    Canary(String),
    /// The command would leave the site's mirrors, or what an element is shown on, breaking a rule (`webcraft_model::mirrors_ok`), or names a
    /// mirror that isn't there; holds the sentence.
    Mirror(String),
    /// The parts that pages share would break their rule (`webcraft_model::parts_ok`); holds the sentence.
    Part(String),
    /// The command would leave a video that breaks its rule (its id, title or poster).
    Video(VideoError),
    /// A Markdown element is longer than one may be (`webcraft_model::markdown_ok`); holds the sentence.
    Markdown(String),
    /// The command would leave audio or a video that breaks its rule (`webcraft_model::media_ok`); holds the sentence.
    Media(String),
    /// The command would leave a carousel that breaks its rule (`webcraft_model::carousel_ok`); holds the sentence.
    Carousel(String),
    /// A form, label or control breaks its rule (`webcraft_model::forms_ok`): a name or id that can't be used, a label that points
    /// at no control, an id used twice, a name shared that may not be.
    Form(FormError),
    /// The command would leave the backend breaking a rule (`webcraft_model::backend_ok`), or names a collection, field, flow
    /// or node that isn't there.
    Backend(BackendError),
    /// The command would bring another party into the site, which only the designer, in WebCraft's window, may do;
    /// holds the sentence.
    ThirdParty(String),
    /// `SetVideo` was given an element that is not a video.
    NotAVideo(ElementPath),
    /// The file could not be read or written.
    File(FileError),
    /// The stylesheet code breaks its rule; holds the sentence.
    Style(String),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::NoPage(index) => write!(f, "there is no page number {index}"),
            EditError::NoElement(path) => write!(f, "there is no element at {path:?}"),
            EditError::BodyPath => write!(f, "this needs an element, and the page body is not one"),
            EditError::NoPosition { index, len } => write!(f, "position {index} is out of range; there are {len} places"),
            EditError::MoveIntoItself => write!(f, "an element can't be moved into itself or into one of its own children"),
            EditError::BadSlug(slug) => write!(f, "page name {slug:?} is empty or uses characters other than a-z, 0-9 and -"),
            EditError::DuplicateSlug(slug) => write!(f, "another page is already called {slug:?}"),
            EditError::LastPage => write!(f, "a site needs at least one page, so the last page can't be removed"),
            EditError::BreakpointExists(id) => write!(f, "a breakpoint called {id:?} already exists"),
            EditError::BadBreakpointId(id) => write!(f, "breakpoint name {id:?} is empty or uses characters other than a-z, 0-9 and -"),
            EditError::EmptySiteName => write!(f, "a site needs a name"),
            EditError::BadLanguage(lang) => write!(f, "{lang:?} isn't a language tag like en, fr-CA or zh-Hant"),
            EditError::NoBreakpoint(id) => write!(f, "there is no breakpoint called {id:?}"),
            EditError::BadWidth => write!(f, "a breakpoint's width must be a number of zero or more"),
            EditError::Overridden { breakpoint, element, page } => {
                write!(f, "breakpoint {breakpoint:?} can't be removed: element {element:?} on page {page:?} still overrides it")
            }
            EditError::Linked { page, element, from } => {
                write!(f, "page {page:?} can't be removed while {element:?} on page {from:?} links to it")
            }
            EditError::BadTokenId(id) => write!(f, "the id {id:?} is empty or uses characters other than a-z, 0-9 and -"),
            EditError::TokenExists(id) => write!(f, "a colour or font with the id {id:?} already exists"),
            EditError::NoToken(id) => write!(f, "there is no colour with the id {id:?}"),
            EditError::EmptyTokenName => write!(f, "a colour or font needs a name"),
            EditError::NoFont(id) => write!(f, "there is no font with the id {id:?}"),
            EditError::BadFont(why) | EditError::BadType(why) => f.write_str(why),
            EditError::FontUsed { font, element, page } if page.is_empty() => write!(f, "the font {font:?} can't be removed: {element} uses it"),
            EditError::FontUsed { font, element, page } => {
                write!(f, "the font {font:?} can't be removed: {element:?} on page {page:?} uses it")
            }
            EditError::TokenUsed { token, element, page } if page.is_empty() => {
                write!(f, "colour {token:?} can't be removed: {element} still uses it")
            }
            EditError::TokenUsed { token, element, page } => {
                write!(f, "colour {token:?} can't be removed: element {element:?} on page {page:?} still uses it")
            }
            EditError::WrongCount { expected, got } => {
                write!(f, "the element has {expected} children, so it needs {expected} drawn rectangles, not {got}")
            }
            EditError::BadRect => write!(f, "a drawn rectangle must be a size above 0, with every value a number within {MAX_DRAWN} pixels"),
            EditError::HasLayoutOverrides(bp) => write!(f, "clear its layout at {bp:?} first"),
            EditError::FreeNeedsRects => write!(f, "a drawing needs a rectangle for each child, so it can't be chosen as a layout"),
            EditError::FreeAtBreakpoint => write!(f, "a drawing can't be the layout at a breakpoint"),
            EditError::DrawingAtBreakpoint(bp) => write!(f, "a drawing has no layout at {bp:?}; lay it out first"),
            EditError::NotDrawn => write!(f, "this works only inside a drawing, and this isn't one"),
            EditError::StaleProposal => write!(f, "the drawing changed since this proposal was made; lay it out again"),
            EditError::Drawing(err) => write!(f, "{err}"),
            EditError::Content(err) => write!(f, "{err}"),
            EditError::Code(err) => write!(f, "{err}"),
            EditError::NotAnIsland(path) => write!(f, "the element at {path:?} is not a piece of code, so it has no source to set"),
            EditError::Review(err) => write!(f, "{err}"),
            EditError::Protected(why)
            | EditError::Handover(why)
            | EditError::Canary(why)
            | EditError::Mirror(why)
            | EditError::Part(why)
            | EditError::ThirdParty(why) => f.write_str(why),
            EditError::Video(err) => write!(f, "{err}"),
            EditError::Markdown(why) => write!(f, "{why}"),
            EditError::Media(why) => write!(f, "{why}"),
            EditError::Carousel(why) => write!(f, "{why}"),
            EditError::Form(err) => write!(f, "{err}"),
            EditError::Backend(err) => write!(f, "{err}"),
            EditError::NotAVideo(path) => write!(f, "the element at {path:?} is not a video, so it has no video to set"),
            EditError::File(err) => write!(f, "{err}"),
            EditError::Style(why) => f.write_str(why),
        }
    }
}

impl From<TokenError> for EditError {
    fn from(err: TokenError) -> Self {
        match err {
            TokenError::BadId(id) => EditError::BadTokenId(id),
            TokenError::Duplicate(id) => EditError::TokenExists(id),
            TokenError::Missing(id) => EditError::NoToken(id),
        }
    }
}

impl From<TypeError> for EditError {
    fn from(err: TypeError) -> Self {
        match err {
            TypeError::BadId(id) => EditError::BadTokenId(id),
            TypeError::Duplicate(id) => EditError::TokenExists(id),
            TypeError::EmptyName(_) => EditError::EmptyTokenName,
            TypeError::Missing(id) => EditError::NoFont(id),
            e @ TypeError::BadFont { .. } => EditError::BadFont(e.to_string()),
            TypeError::BadValue(why) | TypeError::BadSwitch(why) => EditError::BadType(why),
        }
    }
}

impl std::error::Error for EditError {}
