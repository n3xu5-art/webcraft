//! Warnings a designer should see about a site. They don't stop export: a page with a problem is
//! still written, as the designer drew it.
//!
//! The checks walk each page in document order (an element before its children), skipping
//! elements deeper than [`MAX_DEPTH`] the same way export does. Per page, `NoMain` comes first,
//! then `NoH1` or `SeveralH1`, then the rest in document order.

use std::collections::BTreeSet;

use webcraft_model::{Alt, Colour, Element, Idle, IslandSyntax, Layout, Length, Mode, Page, ReviewMark, ServedPart, Site, Tag, Theme, contrast};
use webcraft_style::{default_font_size, default_weight};

use crate::MAX_DEPTH;

/// One thing on a page that a designer should look at. `page` is the page's slug. `path` is the
/// element's place on its page, as in `webcraft-edit`: child indices from the page body down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The page has no `main` element.
    NoMain { page: String },
    /// The page has no `h1` heading.
    NoH1 { page: String },
    /// The page has more than one `h1` heading. It is reported once, however many there are; `path`
    /// is the second `h1`.
    SeveralH1 { page: String, path: Vec<usize> },
    /// A heading is more than one level deeper than the heading before it (an `h2` then an `h4`).
    SkippedHeading { page: String, path: Vec<usize>, from: u8, to: u8 },
    /// A link with no text and no image with alt text inside it.
    EmptyLink { page: String, path: Vec<usize> },
    /// A button with no text inside it. Images don't count here.
    EmptyButton { page: String, path: Vec<usize> },
    /// An element is a drawing (`Free`) that hasn't been laid out. One per such element; `path` is
    /// the drawing itself.
    NotLaidOut { page: String, path: Vec<usize> },
    /// An element with text whose text colour against its background is under 4.5:1 (3:1 at 24 px
    /// and up) in `mode`. `ratio` is the contrast in hundredths, rounded down, so `Problem` stays `Eq`.
    LowContrast { page: String, path: Vec<usize>, mode: Mode, ratio: u32 },
    /// A code island: WebCraft keeps its source as text and can't check what it makes. One per
    /// island; `path` is the island; `syntax` is the language it is written in.
    Island { page: String, path: Vec<usize>, syntax: IslandSyntax },
    /// The site holds code (islands, a page's code) that runs when an exported project is built, never
    /// in WebCraft. Once per site that has any: `islands` counts the islands and `pages` the pages that
    /// have code of their own.
    CodeRuns { islands: usize, pages: usize },
    /// A review mark on an element it doesn't fit (`docs/design.md` §14.3): a blank to fill with no text
    /// to start from, a picture slot on an element with text, a question with things inside it, a
    /// comment button on something that isn't a section. One per element; `path` is the element.
    MarkMisplaced { page: String, path: Vec<usize>, mark: MarkKind },
    /// A section that asks for comments under a name another section on the page already uses
    /// (`docs/design.md` §14.4): the layer keeps comments by that name, so the reader's answers
    /// would be mixed up. One per section after the first; `path` is that section.
    NoteLabelRepeated { page: String, path: Vec<usize>, label: String },
    /// The site names no language (`<html lang>` would be empty). AX-10.
    NoLang { page: String },
    /// The page has no title, and the site has no name to fall back on. AX-11.
    NoTitle { page: String },
    /// An image whose alt text is blank: it says nothing, but isn't marked decorative either. AX-12.
    BlankAlt { page: String, path: Vec<usize> },
    /// Audio or a video of the site's own lacks what WCAG asks of it, or plays nowhere by default (issue #196, `docs/design.md` §35.2).
    Media { page: String, path: Vec<usize>, fault: MediaFault },
    /// A carousel's slide that shows nothing: no text, and nothing in it (issue #206, `docs/design.md` §36.3). `path` is the slide.
    EmptySlide { page: String, path: Vec<usize> },
    /// A link whose whole text is one of the phrases that say nothing about where it goes ("click here",
    /// "read more"). AX-14.
    VagueLink { page: String, path: Vec<usize> },
    /// A Markdown element has a link whose target would run script (`javascript:`, `vbscript:`, `data:`): it is written as its
    /// words, not as a link (issue #185, `docs/design.md` §34.2). One per such link; `path` is the Markdown element.
    MarkdownLinkRefused { page: String, path: Vec<usize> },
    /// A `summary` with no text and no image with alt text in it: the control that opens a disclosure
    /// has no name. AX-13 (a control needs a name).
    EmptySummary { page: String, path: Vec<usize> },
    /// An element with a fixed width over 320 CSS px at the smallest screen, and no breakpoint at or under
    /// 320 px that gives it another: it can't reflow (WCAG 1.4.10, which `docs/design.md` §15.4 uses to cap its
    /// rating at A3). `px` is the width, rounded down.
    TooWide { page: String, path: Vec<usize>, px: u32 },
    /// A field, text area or select that no label names: not wrapped by a label and pointed at by none. A placeholder is not a
    /// label. AX-13 (a control needs a name). Hidden fields are never reported.
    UnlabelledControl { page: String, path: Vec<usize> },
    /// A label with no text: it names nothing. AX-13.
    EmptyLabel { page: String, path: Vec<usize> },
    /// A `select` with no `option`: there is nothing to choose.
    EmptySelect { page: String, path: Vec<usize> },
    /// A form with no action: it posts to the page it is on, which a plain server doesn't take. Set its action (a path like
    /// `/contact`).
    FormNoAction { page: String, path: Vec<usize> },
    /// A form with no submit button: without script it can't be sent (a lone text field can, with Enter, which nobody is told).
    FormNoSubmit { page: String, path: Vec<usize> },
    /// A form names a flow that isn't there, or one a form doesn't trigger. Export and serve refuse the site until it is mended;
    /// while editing it is only reported, so the flow and the form can be made in either order.
    FormFlow { page: String, path: Vec<usize>, flow: String, fault: webcraft_model::FormFlowFault },
    /// A `Send` node whose message no flow takes (WC-26a, `docs/design.md` §22). Export refuses the site until a flow is triggered by that
    /// message; while editing it is only reported, so the node and the flow can be made in either order. One per node; not on a page.
    MessageNotTaken { flow: String, node: String, message: String },
    /// A Sign out button on a site with no way to sign in. Export refuses the site until a provider is added; while editing it
    /// is only reported, so the button and the provider can be made in either order.
    SignOutNoProvider { page: String, path: Vec<usize> },
    /// A part that `serve` draws (WC-36) and that the site gives nothing to do, reported for the same reason.
    ServedIdle { page: String, path: Vec<usize>, part: ServedPart, why: Idle },
    /// A local file a page (or the site's fonts) names can't be published with the site: it isn't in the site's folder, it
    /// leaves the folder, it is a link, or it is too big. `page` is empty and `path` is empty for a font file. Found by
    /// [`crate::check_files`] when a draft is made, not by [`check`], which reads no folder.
    FileUnusable { page: String, path: Vec<usize>, file: String, fault: crate::FileFault },
    /// The page has a hole, a repeat or is an item page (WC-28a, `docs/design.md` §24.1): a static export writes it with the holes
    /// empty and a repeat's children once, and only `webcraft-cli serve` fills it. Once per such page.
    DataPage { page: String },
    /// Something breaks a rule of the site's profile (WC-25a, `docs/design.md` §21): one per thing. `what` follows "page {page} has".
    /// `page` and `path` are empty for what belongs to the site (a font file, a sign-in provider). A site with no profile has none.
    /// Export and `serve` refuse a site that has any; while editing it is only reported.
    Profile { rule: webcraft_model::RuleId, page: String, path: Vec<usize>, what: String },
    /// The site holds stylesheet code WebCraft can't check. Once per site. It runs nothing, so it is not
    /// counted in [`Problem::CodeRuns`].
    StyleIsland,
    /// A class named by that stylesheet code, which no element is written with. The names are read from
    /// the selectors, and compared with the classes export writes.
    StyleIslandClass { class: String },
    /// A component node (WC-27a, `docs/design.md` §23): WebAssembly WebCraft can't look inside, which runs on the server with what it was
    /// granted. One per component node. Like a code island, it is reported, never refused, and the rating counts it as `X`. `grants` is what
    /// the designer gave it; the sentence lists them in words.
    Component { flow: String, node: String, grants: webcraft_model::Grants },
    /// A flow seals a value that is readable anyway (WC-35a, `docs/design.md` §27): it goes to another node unsealed, or it was written down
    /// before it was sealed. Export refuses the site; while editing it is only reported, so a flow can be built in any order.
    Unsealed(webcraft_model::SealFault),
    /// The site lets island scripts run under `serve` ([`webcraft_model::IslandScripts::Hashed`], issue #85, `docs/design.md` §29) and
    /// this page's islands hold more different inline scripts than one page policy may allow
    /// ([`webcraft_model::MAX_ISLAND_SCRIPT_HASHES`]). `serve` refuses the site until it has no more; while editing it is only reported.
    TooManyIslandScripts { page: String, count: usize },
    /// A problem one mirror has and the main version doesn't (WC-34, `docs/design.md` §26). Its path is in the site, as every problem's is.
    Mirror { mirror: String, problem: Box<Problem> },
    /// A mirror that can't be exported or served, when that isn't said by a problem of its own (a rule of its profile) and the main
    /// version doesn't fail the same way; `why` is export's sentence.
    MirrorRefused { mirror: String, why: String },
}

/// The page a problem is on and, when it is about one element, the element's path. One list for `Problem::place` and
/// `Problem::path_mut`; a new problem fails to compile here until someone has said where it is.
macro_rules! place_of {
    ($problem:expr) => {
        match $problem {
            Problem::NoMain { page }
            | Problem::NoH1 { page }
            | Problem::NoLang { page }
            | Problem::NoTitle { page }
            | Problem::DataPage { page }
            | Problem::TooManyIslandScripts { page, .. } => (page.as_str(), None),
            Problem::SeveralH1 { page, path }
            | Problem::SkippedHeading { page, path, .. }
            | Problem::EmptyLink { page, path }
            | Problem::EmptyButton { page, path }
            | Problem::BlankAlt { page, path }
            | Problem::Media { page, path, .. }
            | Problem::EmptySlide { page, path }
            | Problem::VagueLink { page, path }
            | Problem::MarkdownLinkRefused { page, path }
            | Problem::NotLaidOut { page, path }
            | Problem::Island { page, path, .. }
            | Problem::MarkMisplaced { page, path, .. }
            | Problem::NoteLabelRepeated { page, path, .. }
            | Problem::EmptySummary { page, path }
            | Problem::UnlabelledControl { page, path }
            | Problem::EmptyLabel { page, path }
            | Problem::EmptySelect { page, path }
            | Problem::FormNoAction { page, path }
            | Problem::FormNoSubmit { page, path }
            | Problem::FormFlow { page, path, .. }
            | Problem::SignOutNoProvider { page, path }
            | Problem::ServedIdle { page, path, .. }
            | Problem::TooWide { page, path, .. }
            | Problem::LowContrast { page, path, .. } => (page.as_str(), Some(path)),
            Problem::FileUnusable { page, path, .. } | Problem::Profile { page, path, .. } => {
                (page.as_str(), if path.is_empty() { None } else { Some(path) })
            }
            Problem::Unsealed(_) => ("", None),
            Problem::CodeRuns { .. } | Problem::MessageNotTaken { .. } | Problem::Component { .. } | Problem::MirrorRefused { .. } => ("", None),
            Problem::Mirror { .. } => ("", None),
            Problem::StyleIsland | Problem::StyleIslandClass { .. } => ("", None),
        }
    };
}

impl Problem {
    /// The rule of the Vault's accessibility standard (`n3xu5.accessibility`, `AX-NN`) this problem is a
    /// failure of, when it is one of those the standard states; `None` for the rest (a missing `main`, a
    /// button with no name, a drawing, code WebCraft can't check). Contrast is `AX-03` whatever the size:
    /// `AX-04` is the same measure at a lower bar for large text, and a ratio under 3:1 fails both.
    ///
    /// The rating run (`docs/design.md` §15.2, level A1) asks each rule by this name.
    pub fn ax(&self) -> Option<&'static str> {
        match self {
            Problem::Mirror { problem, .. } => problem.ax(),
            Problem::NoH1 { .. } | Problem::SeveralH1 { .. } => Some("AX-08"),
            Problem::SkippedHeading { .. } => Some("AX-09"),
            Problem::NoLang { .. } => Some("AX-10"),
            Problem::NoTitle { .. } => Some("AX-11"),
            Problem::BlankAlt { .. } => Some("AX-12"),
            Problem::EmptyLink { .. } | Problem::VagueLink { .. } => Some("AX-14"),
            Problem::LowContrast { .. } => Some("AX-03"),
            Problem::EmptySummary { .. } | Problem::UnlabelledControl { .. } | Problem::EmptyLabel { .. } => Some("AX-13"),
            // The standard has no rule for media yet; WCAG's own criteria are named in the sentence.
            Problem::NoMain { .. }
            | Problem::Media { .. }
            | Problem::EmptySlide { .. }
            | Problem::MarkdownLinkRefused { .. }
            | Problem::EmptyButton { .. }
            | Problem::NotLaidOut { .. }
            | Problem::Island { .. }
            | Problem::CodeRuns { .. }
            | Problem::MarkMisplaced { .. }
            | Problem::NoteLabelRepeated { .. }
            | Problem::TooWide { .. }
            | Problem::EmptySelect { .. }
            | Problem::FormNoAction { .. }
            | Problem::FormNoSubmit { .. }
            | Problem::FormFlow { .. }
            | Problem::SignOutNoProvider { .. }
            | Problem::ServedIdle { .. }
            | Problem::MessageNotTaken { .. }
            | Problem::Profile { .. }
            | Problem::FileUnusable { .. }
            | Problem::StyleIsland
            | Problem::StyleIslandClass { .. }
            | Problem::DataPage { .. }
            | Problem::TooManyIslandScripts { .. }
            | Problem::Component { .. }
            | Problem::MirrorRefused { .. }
            | Problem::Unsealed(_) => None,
        }
    }

    /// The page this problem is on (empty when it is on none) and the path of the element it is about, when it is about one.
    pub fn place(&self) -> (&str, Option<&Vec<usize>>) {
        match self {
            Problem::Mirror { problem, .. } => problem.place(),
            other => place_of!(other),
        }
    }

    fn place_mut(&mut self) -> (&str, Option<&mut Vec<usize>>) {
        match self {
            Problem::Mirror { problem, .. } => problem.place_mut(),
            other => place_of!(other),
        }
    }
}

/// What a [`Problem::Media`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaFault {
    /// No title: the player has no name for people who can't see it.
    NoTitle,
    /// A video with speech and no captions track (WCAG 1.2.2).
    NoCaptions,
    /// Audio with speech and no transcript (WCAG 1.2.1).
    NoTranscript,
    /// A video with speech and neither a descriptions track nor a transcript (WCAG 1.2.3, 1.2.5).
    NoDescriptions,
    /// No source in a format every current browser plays: MP4 for a video, MP3 or M4A for audio. Advice; it lowers no rating.
    NotEverywhere,
}

impl MediaFault {
    /// What the element lacks, after "has".
    pub fn words(self) -> &'static str {
        match self {
            MediaFault::NoTitle => "audio or a video with no title; the player needs a name for people who can't see it",
            MediaFault::NoCaptions => "a video with speech and no captions track, for people who can't hear it (WCAG 1.2.2)",
            MediaFault::NoTranscript => "audio with speech and no transcript, for people who can't hear it (WCAG 1.2.1)",
            MediaFault::NoDescriptions => {
                "a video with speech and neither a descriptions track nor a transcript, for people who can't see it (WCAG 1.2.3, 1.2.5)"
            }
            MediaFault::NotEverywhere => "audio or a video with no file every browser plays; add an MP4 for a video, an MP3 or M4A for audio",
        }
    }
}

/// Which kind of review mark a [`Problem::MarkMisplaced`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Fill,
    Ask,
    Note,
    Slot,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::NoMain { page } => write!(f, "page {page:?} has no main element"),
            Problem::NoH1 { page } => write!(f, "page {page:?} has no h1 heading"),
            Problem::SeveralH1 { page, .. } => write!(f, "page {page:?} has more than one h1 heading"),
            Problem::SkippedHeading { page, from, to, .. } => {
                write!(f, "page {page:?} goes from an h{from} to an h{to}, skipping a level")
            }
            Problem::EmptyLink { page, .. } => write!(f, "page {page:?} has a link with no text and no image alt text"),
            Problem::EmptyButton { page, .. } => write!(f, "page {page:?} has a button with no text"),
            Problem::NotLaidOut { page, .. } => write!(f, "page {page:?} has a drawing that isn't laid out yet"),
            Problem::Island { page, syntax, .. } => {
                write!(f, "page {page:?} holds {} code WebCraft can't check", syntax.name())
            }
            Problem::CodeRuns { islands, pages } => {
                let n = islands.saturating_add(*pages);
                let (pieces, run) = if n == 1 { ("piece", "it runs") } else { ("pieces", "they run") };
                write!(f, "this site holds {n} {pieces} of code; {run} when an exported project is built")
            }
            Problem::MarkMisplaced { page, mark, .. } => match mark {
                MarkKind::Fill => write!(
                    f,
                    "page {page:?} has a blank to fill on something with no text; a blank is a guess to confirm, so it needs text to start from"
                ),
                MarkKind::Slot => write!(f, "page {page:?} has a slot for a picture on something with text; put it on an image or an empty box"),
                MarkKind::Ask => write!(
                    f,
                    "page {page:?} has a question for the client with things inside it; the question is all it holds, and nothing inside is shown or published"
                ),
                MarkKind::Note => write!(
                    f,
                    "page {page:?} has a comment button on something that isn't a section; put it on a section, header, footer, main, article, aside, nav or box"
                ),
            },
            Problem::NoteLabelRepeated { page, .. } => {
                write!(f, "page {page:?}: two sections on this page ask for comments with the same name; clients' answers would be mixed up")
            }
            Problem::NoLang { page } => write!(f, "page {page:?} doesn't say what language it is written in"),
            Problem::NoTitle { page } => write!(f, "page {page:?} has no title"),
            Problem::BlankAlt { page, .. } => {
                write!(f, "page {page:?} has an image whose alt text is blank; describe it, or mark it decorative")
            }
            Problem::Media { page, fault, .. } => write!(f, "page {page:?} has {}", fault.words()),
            Problem::EmptySlide { page, .. } => write!(f, "page {page:?} has a carousel slide with nothing in it"),
            Problem::VagueLink { page, .. } => {
                write!(f, "page {page:?} has a link whose text doesn't say where it goes (\"click here\", \"read more\")")
            }
            Problem::MarkdownLinkRefused { page, .. } => {
                write!(f, "page {page:?} has Markdown with a link that would run script; it is shown as plain words, not a link")
            }
            Problem::EmptySummary { page, .. } => {
                write!(f, "page {page:?} has a disclosure whose summary has no text; it is the control that opens it, so it needs a name")
            }
            Problem::UnlabelledControl { page, .. } => {
                write!(f, "page {page:?} has a form field with no label; a placeholder isn't one, so put it in a label or point a label at it")
            }
            Problem::EmptyLabel { page, .. } => write!(f, "page {page:?} has a label with no text, so it names nothing"),
            Problem::EmptySelect { page, .. } => write!(f, "page {page:?} has a choice list with no choices"),
            Problem::FormNoAction { page, .. } => {
                write!(f, "page {page:?} has a form with no action; it posts to the page it is on. Set its action, a path like /contact")
            }
            Problem::FormNoSubmit { page, .. } => write!(f, "page {page:?} has a form with no send button; without script it can't be sent"),
            Problem::FormFlow { page, flow, fault: webcraft_model::FormFlowFault::Missing, .. } => {
                write!(f, "page {page:?} has a form that sends to the flow {flow:?}, which doesn't exist; the site can't be published until it does")
            }
            Problem::FormFlow { page, flow, fault: webcraft_model::FormFlowFault::NotForm, .. } => {
                write!(
                    f,
                    "page {page:?} has a form that sends to the flow {flow:?}, which a form doesn't start; the site can't be published until it does"
                )
            }
            Problem::SignOutNoProvider { page, .. } => write!(f, "page {page:?} has {}", webcraft_model::SIGN_OUT_NO_PROVIDER),
            Problem::ServedIdle { page, part, why, .. } => write!(f, "page {page:?} has {}", why.said_of(*part)),
            Problem::DataPage { page } => write!(f, "{}", crate::targets::DataPage { page: page.clone() }),
            Problem::TooManyIslandScripts { page, count } => write!(
                f,
                "page {page:?} has {count} different island scripts, more than the {} one page policy may allow; serve refuses the site until it has fewer",
                webcraft_model::MAX_ISLAND_SCRIPT_HASHES
            ),
            Problem::MessageNotTaken { flow, node, message } => write!(
                f,
                "the node {node:?} of the flow {flow:?} sends the message {message:?}, which no flow takes; the site can't be published until a flow is triggered by it"
            ),
            Problem::Profile { rule, page, what, .. } if page.is_empty() => {
                write!(f, "the site has {what}, which the onion profile doesn't allow ({})", rule.word())
            }
            Problem::Profile { rule, page, what, .. } => {
                write!(f, "page {page:?} has {what}, which the onion profile doesn't allow ({})", rule.word())
            }
            Problem::Mirror { mirror, problem } => write!(f, "on the mirror {mirror:?}, {problem}"),
            Problem::Unsealed(fault) => write!(f, "{fault}; the site can't be published until then"),
            Problem::MirrorRefused { mirror, why } => write!(f, "the mirror {mirror:?} can't be published: {why}"),
            Problem::Component { flow, node, grants } => write!(
                f,
                "the node {node:?} of the flow {flow:?} is a component: code WebCraft can't check, which runs on the server and {}",
                grants.words()
            ),
            Problem::TooWide { page, px, .. } => write!(
                f,
                "page {page:?} has an element fixed at {px} px wide, more than the {SMALLEST_SCREEN} px of the smallest screen; it can't reflow, so use Fill or a maximum width"
            ),
            Problem::FileUnusable { page, file, fault, .. } => {
                let whose = if page.is_empty() { "the site's fonts".to_owned() } else { format!("page {page:?}") };
                let why = match fault {
                    crate::FileFault::Missing => "which isn't in the site's folder; add it there, or change the reference".to_owned(),
                    crate::FileFault::Outside => "which is outside the site's folder; only files inside it are published".to_owned(),
                    crate::FileFault::NotPlain => "which isn't a plain file (a link or a folder, which WebCraft doesn't follow)".to_owned(),
                    crate::FileFault::TooBig => "which is too big to publish (25 MB at most)".to_owned(),
                    crate::FileFault::Unreadable(why) => format!("which can't be read: {why}"),
                };
                write!(f, "{whose} refers to the file {file}, {why}")
            }
            Problem::StyleIsland => {
                write!(f, "this site has stylesheet code WebCraft can't check: what it does to contrast, focus or layout")
            }
            Problem::StyleIslandClass { class } => {
                write!(f, "stylesheet code names the class {class}, and no element is written with it")
            }
            Problem::LowContrast { page, mode, ratio, .. } => {
                let mode = match mode {
                    Mode::Light => "light",
                    Mode::Dark => "dark",
                };
                // Under 3:1 is short for text of any size; the sentence says both only then.
                let needs = if *ratio < LARGE_RATIO { "4.5:1, or 3:1 for text of 24 px and up, or 18.66 px and up in bold" } else { "4.5:1" };
                write!(f, "page {page:?} has text at {}.{}:1 contrast in {mode} mode; it needs {needs}", ratio / 100, ratio % 100 / 10)
            }
        }
    }
}

/// The width of the smallest screen a page has to work on (WCAG 1.4.10's 320 CSS px).
pub const SMALLEST_SCREEN: u32 = 320;

/// The contrast text needs: 4.5:1, or 3:1 for large text, 24 px and up or 18.66 px (14 pt) and up
/// at weight 700 or more (WCAG 2.2 AA).
const TEXT_RATIO: f64 = 4.5;
const LARGE_RATIO: u32 = 300;
const LARGE_TEXT_PX: f64 = 24.0;
const LARGE_BOLD_TEXT_PX: f64 = 18.66;
const BOLD: u16 = 700;

/// Every problem in the site, page by page. With mirrors (WC-34): the main version's, then what each mirror adds to them, so one thing wrong
/// with the design is said once.
pub fn check(site: &Site) -> Vec<Problem> {
    if site.mirrors.is_empty() {
        return check_plain(site);
    }
    let of = |id: &str| {
        let version = site.version(id)?;
        let mut found = check_plain(&version);
        for problem in &mut found {
            let (page, path) = problem.place_mut();
            if let Some(path) = path {
                *path = site.path_in_all(id, page, path);
            }
        }
        Some((found, crate::site_ir(&version).err()))
    };
    let (mut out, refused) = of(webcraft_model::MAIN).unwrap_or_default();
    let main = out.len();
    for mirror in &site.mirrors {
        let Some((found, why)) = of(&mirror.id) else { continue };
        for problem in found {
            if !out.iter().take(main).any(|p| *p == problem) {
                out.push(Problem::Mirror { mirror: mirror.id.clone(), problem: Box::new(problem) });
            }
        }
        // What breaks its profile is a problem above, one for each thing.
        if let Some(why) = why.filter(|w| !matches!(w, crate::ExportError::Profile(_)) && refused.as_ref() != Some(w)) {
            out.push(Problem::MirrorRefused { mirror: mirror.id.clone(), why: why.to_string() });
        }
    }
    out
}

/// [`check`] for a site with no mirrors.
fn check_plain(site: &Site) -> Vec<Problem> {
    let mut out = Vec::new();
    for page in &site.pages {
        check_page(site, page, &mut out);
    }
    // A message sent that no flow takes: a fact about a node, not a page, after the pages' problems.
    out.extend(webcraft_model::untaken_messages(site).into_iter().map(|u| Problem::MessageNotTaken {
        flow: u.flow,
        node: u.node,
        message: u.message,
    }));
    // What a flow seals and gives away anyway (WC-35a).
    out.extend(webcraft_model::seal_faults(site).into_iter().map(Problem::Unsealed));
    // A component node: code WebCraft can't see inside, one problem for each, with what it was granted (WC-27a).
    for flow in &site.backend.flows {
        for node in &flow.nodes {
            if let webcraft_model::NodeKind::Component { grants, .. } = &node.kind {
                out.push(Problem::Component { flow: flow.id.clone(), node: node.id.clone(), grants: grants.clone() });
            }
        }
    }
    // A site that holds itself to a profile (WC-25a): what breaks one of its rules, after the page's own problems.
    out.extend(webcraft_model::profile::check(site).into_iter().map(|f| Problem::Profile { rule: f.rule, page: f.page, path: f.path, what: f.what }));
    // Island scripts allowed by hash (issue #85): a page past the limit of one policy.
    out.extend(crate::island_scripts::over_limit(site).into_iter().map(|(page, count)| Problem::TooManyIslandScripts { page, count }));
    let islands = out.iter().filter(|p| matches!(p, Problem::Island { .. })).count();
    let pages = site.pages.iter().filter(|p| p.code.is_some()).count();
    if islands > 0 || pages > 0 {
        out.push(Problem::CodeRuns { islands, pages });
    }
    // Stylesheet code is site-wide. Its classes are compared with what export writes, not with the
    // names the importer saw.
    if site.style_island.as_ref().is_some_and(|text| !text.is_empty()) {
        out.push(Problem::StyleIsland);
        if let Ok(ir) = crate::site_ir(site) {
            let written = classes_written(&ir);
            for class in classes_in_stylesheet(site.style_island.as_deref().unwrap_or("")) {
                if !written.contains(&class) {
                    out.push(Problem::StyleIslandClass { class });
                }
            }
        }
    }
    out
}

/// The class names export writes on elements.
fn classes_written(ir: &crate::ir::SiteIr) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for page in &ir.pages {
        for node in &page.body {
            classes_of_node(node, &mut names);
        }
    }
    for part in &ir.parts {
        classes_of_node(&part.node, &mut names);
    }
    names
}

fn classes_of_node(node: &crate::ir::Node, names: &mut BTreeSet<String>) {
    let crate::ir::Node::Element(el) = node else { return };
    if let Some((_, value)) = el.attrs.iter().find(|(name, _)| name == "class") {
        names.extend(value.split_ascii_whitespace().map(str::to_owned));
    }
    for child in &el.children {
        classes_of_node(child, names);
    }
}

/// Class names in `css`, from selectors the reader accepts and from selectors it skips. A class is
/// whatever the reader returns for that `.name`, so escapes are its, not a pattern's.
fn classes_in_stylesheet(css: &str) -> BTreeSet<String> {
    use webcraft_htmlread::css::{CssLimits, Sheet};
    let sheet = Sheet::parse(css, CssLimits::default());
    let mut names = BTreeSet::new();
    for rule in &sheet.rules {
        for selector in &rule.selectors {
            names.extend(selector.classes.iter().cloned());
        }
    }
    for skipped in &sheet.skipped {
        names.extend(classes_in_selector(&skipped.text));
    }
    names
}

/// `.class` tokens in one selector, outside strings and attribute brackets. Each token is given to
/// the reader; the class is the one it reads back.
fn classes_in_selector(selector: &str) -> Vec<String> {
    use webcraft_htmlread::css::{CssLimits, Sheet};
    let b = selector.as_bytes();
    let mut i = 0usize;
    let mut bracket = 0usize;
    let mut out = Vec::new();
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                let quote = b[i];
                i = i.saturating_add(1);
                while i < b.len() && b[i] != quote && b[i] != b'\n' {
                    i = if b[i] == b'\\' { i.saturating_add(2) } else { i.saturating_add(1) };
                }
                i = i.saturating_add(1);
            }
            b'[' => {
                bracket = bracket.saturating_add(1);
                i = i.saturating_add(1);
            }
            b']' => {
                bracket = bracket.saturating_sub(1);
                i = i.saturating_add(1);
            }
            b'.' if bracket == 0 => {
                let start = i;
                i = i.saturating_add(1);
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'-' || b[i] >= 0x80 || b[i] == b'\\') {
                    i = if b[i] == b'\\' { i.saturating_add(2) } else { i.saturating_add(1) };
                }
                if let Some(piece) = selector.get(start..i) {
                    let sheet = Sheet::parse(&format!("{piece} {{}}"), CssLimits::default());
                    if let Some(class) = sheet.rules.first().and_then(|rule| rule.selectors.first()).and_then(|sel| sel.classes.first()) {
                        out.push(class.clone());
                    }
                }
            }
            _ => i = i.saturating_add(1),
        }
    }
    out
}

fn check_page(site: &Site, page: &Page, out: &mut Vec<Problem>) {
    let mut walk = Walk {
        site,
        page: &page.slug,
        mains: 0,
        h1s: 0,
        second_h1: None,
        previous: None,
        labels: BTreeSet::new(),
        pointed_at: pointed_at(&page.body),
        finds: webcraft_model::search_inputs(page),
        in_label: 0,
        found: Vec::new(),
    };
    // Light mode always; dark mode when the site has it. Each starts from the theme.
    let modes: &[Mode] = if site.has_dark_mode() { &[Mode::Light, Mode::Dark] } else { &[Mode::Light] };
    let root = Inherited {
        size: default_font_size(&Tag::P),
        weight: default_weight(&Tag::P),
        modes: modes
            .iter()
            .map(|mode| {
                let page_colour = site.paint(&site.theme.page, *mode).unwrap_or(Theme::PAGE).over(Colour::WHITE);
                (*mode, site.paint(&site.theme.text, *mode).unwrap_or(Theme::TEXT), page_colour)
            })
            .collect(),
    };
    let mut path = Vec::new();
    for (index, el) in page.body.iter().enumerate() {
        path.push(index);
        walk.element(el, 1, &mut path, &root);
        path.pop();
    }
    if walk.mains == 0 {
        out.push(Problem::NoMain { page: page.slug.clone() });
    }
    if site.lang.trim().is_empty() {
        out.push(Problem::NoLang { page: page.slug.clone() });
    }
    // Export writes the site's name when a page has no title of its own.
    if page.title.trim().is_empty() && site.name.trim().is_empty() {
        out.push(Problem::NoTitle { page: page.slug.clone() });
    }
    match walk.h1s {
        0 => out.push(Problem::NoH1 { page: page.slug.clone() }),
        1 => {}
        _ => out.push(Problem::SeveralH1 { page: page.slug.clone(), path: walk.second_h1.take().unwrap_or_default() }),
    }
    out.append(&mut walk.found);
    if webcraft_model::page_has_data(page) {
        out.push(Problem::DataPage { page: page.slug.clone() });
    }
}

/// What an element inherits: the font size and weight, and per mode the text colour and the opaque colour
/// behind it.
struct Inherited {
    size: f64,
    /// The font weight, as CSS inherits it.
    weight: u16,
    modes: Vec<(Mode, Colour, Colour)>,
}

/// The state of one page's walk.
struct Walk<'a> {
    site: &'a Site,
    page: &'a str,
    mains: usize,
    h1s: usize,
    /// The path of the second `h1`, once seen.
    second_h1: Option<Vec<usize>>,
    /// The level of the last heading seen, clamped to 1–6.
    previous: Option<u8>,
    /// The labels of the comment buttons seen so far on the page.
    labels: BTreeSet<&'a str>,
    /// The ids of the controls a label on the page points at.
    pointed_at: BTreeSet<&'a str>,
    /// The inputs the page is searched by (WC-38f).
    finds: BTreeSet<&'a str>,
    /// How many labels the element being visited is inside.
    in_label: usize,
    found: Vec<Problem>,
}

impl<'a> Walk<'a> {
    /// A heading of `level` at `path`: counts an `h1`, and reports a level skipped since the heading before.
    fn heading(&mut self, level: u8, path: &[usize]) {
        let level = level.clamp(1, 6);
        if level == 1 {
            self.h1s = self.h1s.saturating_add(1);
            if self.h1s == 2 {
                self.second_h1 = Some(path.to_vec());
            }
        }
        match self.previous {
            Some(from) if level > from.saturating_add(1) => {
                self.found.push(Problem::SkippedHeading { page: self.page.to_owned(), path: path.to_vec(), from, to: level });
            }
            _ => {}
        }
        self.previous = Some(level);
    }

    /// Visits `el` (at `path`) at `depth` (body children are at depth 1), then its children.
    fn element(&mut self, el: &'a Element, depth: usize, path: &mut Vec<usize>, from: &Inherited) {
        if depth > MAX_DEPTH {
            return;
        }
        if let Tag::Island { syntax, .. } = &el.tag {
            // Opaque: what it holds is source, so no layout, text or contrast rule applies to it.
            self.found.push(Problem::Island { page: self.page.to_owned(), path: path.clone(), syntax: *syntax });
            return;
        }
        if let Some(mark) = &el.review
            && let Some(kind) = misplaced(el, mark)
        {
            self.found.push(Problem::MarkMisplaced { page: self.page.to_owned(), path: path.clone(), mark: kind });
        }
        if let Some(ReviewMark::Note { label }) = &el.review
            && !self.labels.insert(label.as_str())
        {
            self.found.push(Problem::NoteLabelRepeated { page: self.page.to_owned(), path: path.clone(), label: label.clone() });
        }
        if matches!(el.review, Some(ReviewMark::Ask { .. })) {
            // A question for the client is never published: no landmark, heading or contrast of it counts.
            return;
        }
        if let Some(px) = self.too_wide(el) {
            self.found.push(Problem::TooWide { page: self.page.to_owned(), path: path.clone(), px });
        }
        let here = self.inherit(el, from, path);
        if el.layout == Layout::Free {
            self.found.push(Problem::NotLaidOut { page: self.page.to_owned(), path: path.clone() });
        }
        match &el.tag {
            Tag::Main => self.mains = self.mains.saturating_add(1),
            Tag::Heading(level) => self.heading(*level, path),
            // A repeat grouped by month writes a heading of its level before each month's rows (#206e): it is in the outline the
            // visitor gets, before what the repeat holds.
            Tag::Repeat { group: Some(g), .. } => self.heading(g.level, path),
            Tag::Markdown { .. } => {
                // What the visitor gets: the headings and links Markdown writes, each reported at the Markdown element.
                let outline = crate::markdown::outline(el.text.as_deref().unwrap_or(""));
                for level in outline.headings {
                    self.heading(level, path);
                }
                for link in outline.links {
                    let problem = if link.refused {
                        Problem::MarkdownLinkRefused { page: self.page.to_owned(), path: path.clone() }
                    } else if link.text.trim().is_empty() {
                        Problem::EmptyLink { page: self.page.to_owned(), path: path.clone() }
                    } else if is_vague(&link.text) {
                        Problem::VagueLink { page: self.page.to_owned(), path: path.clone() }
                    } else {
                        continue;
                    };
                    self.found.push(problem);
                }
            }
            Tag::A { .. } if !has_name(el, true, depth) => {
                self.found.push(Problem::EmptyLink { page: self.page.to_owned(), path: path.clone() });
            }
            Tag::A { .. } if is_vague(&text_of(el, depth)) => {
                self.found.push(Problem::VagueLink { page: self.page.to_owned(), path: path.clone() });
            }
            Tag::Img { alt: Alt::Text(t), .. } if t.trim().is_empty() => {
                self.found.push(Problem::BlankAlt { page: self.page.to_owned(), path: path.clone() });
            }
            Tag::Media { kind, sources, tracks, transcript, speech, .. } => {
                for fault in media_faults(el, *kind, sources, tracks, transcript.is_some(), *speech) {
                    self.found.push(Problem::Media { page: self.page.to_owned(), path: path.clone(), fault });
                }
            }
            Tag::Carousel => {
                for (i, _) in el.children.iter().enumerate().filter(|(_, s)| empty_slide(s)) {
                    let mut at = path.clone();
                    at.push(i);
                    self.found.push(Problem::EmptySlide { page: self.page.to_owned(), path: at });
                }
            }
            Tag::Served { part } => {
                let page = self.site.pages.iter().find(|p| p.slug == self.page);
                if let Some(why) = page.and_then(|page| part.idle(self.site, page)) {
                    self.found.push(Problem::ServedIdle { page: self.page.to_owned(), path: path.clone(), part: *part, why });
                }
            }
            Tag::SignOut if self.site.backend.auth.is_empty() => {
                self.found.push(Problem::SignOutNoProvider { page: self.page.to_owned(), path: path.clone() });
                if !has_name(el, false, depth) {
                    self.found.push(Problem::EmptyButton { page: self.page.to_owned(), path: path.clone() });
                }
            }
            Tag::Button | Tag::Submit | Tag::SignOut if !has_name(el, false, depth) => {
                self.found.push(Problem::EmptyButton { page: self.page.to_owned(), path: path.clone() });
            }
            Tag::Summary if !has_name(el, true, depth) => {
                self.found.push(Problem::EmptySummary { page: self.page.to_owned(), path: path.clone() });
            }
            Tag::Label { .. } if !names_itself(el) => {
                self.found.push(Problem::EmptyLabel { page: self.page.to_owned(), path: path.clone() });
            }
            Tag::Input { kind, id, .. } if kind.is_visible() && !self.labelled(id.as_deref()) => {
                self.found.push(Problem::UnlabelledControl { page: self.page.to_owned(), path: path.clone() });
            }
            Tag::Textarea { id, .. } if !self.labelled(id.as_deref()) => {
                self.found.push(Problem::UnlabelledControl { page: self.page.to_owned(), path: path.clone() });
            }
            Tag::Select { id, rows, .. } => {
                if !self.labelled(id.as_deref()) {
                    self.found.push(Problem::UnlabelledControl { page: self.page.to_owned(), path: path.clone() });
                }
                if rows.is_none() && !el.children.iter().any(|c| matches!(c.tag, Tag::SelectOption { .. })) {
                    self.found.push(Problem::EmptySelect { page: self.page.to_owned(), path: path.clone() });
                }
            }
            Tag::Form { action, flow } => {
                if let Some(flow) = flow
                    && let Some(fault) = webcraft_model::form_flow_fault(self.site, flow)
                {
                    self.found.push(Problem::FormFlow { page: self.page.to_owned(), path: path.clone(), flow: flow.clone(), fault });
                }
                if action.is_empty() && !webcraft_model::is_search_form(el, &self.finds) {
                    self.found.push(Problem::FormNoAction { page: self.page.to_owned(), path: path.clone() });
                }
                if !holds_submit(el, depth) {
                    self.found.push(Problem::FormNoSubmit { page: self.page.to_owned(), path: path.clone() });
                }
            }
            _ => {}
        }
        let in_label = matches!(el.tag, Tag::Label { .. });
        self.in_label = self.in_label.saturating_add(usize::from(in_label));
        for (index, child) in el.children.iter().enumerate() {
            path.push(index);
            self.element(child, depth.saturating_add(1), path, &here);
            path.pop();
        }
        self.in_label = self.in_label.saturating_sub(usize::from(in_label));
    }

    /// Whether a control with this `id` is named by a label: it is inside one, or a label on the page points at its id.
    fn labelled(&self, id: Option<&str>) -> bool {
        self.in_label > 0 || id.is_some_and(|id| self.pointed_at.contains(id))
    }

    /// The element's fixed width when it is over [`SMALLEST_SCREEN`] at the smallest screen: its own width, as the
    /// breakpoints at or under that width (in order, the narrowest first) change it. `Fill`, `Max` and `Auto`
    /// reflow, so they are never too wide.
    fn too_wide(&self, el: &Element) -> Option<u32> {
        let mut applying: Vec<(f64, &Length)> = el
            .at
            .iter()
            .filter_map(|(id, over)| {
                let at = self.site.breakpoints.iter().find(|b| &b.id == id)?;
                (at.min_width <= f64::from(SMALLEST_SCREEN)).then_some((at.min_width, over.width.as_ref()?))
            })
            .collect();
        applying.sort_by(|a, b| a.0.total_cmp(&b.0));
        let width = applying.last().map_or(&el.width, |(_, w)| *w);
        match width {
            Length::Px(px) if px.is_finite() && *px > f64::from(SMALLEST_SCREEN) => Some(*px as u32),
            _ => None,
        }
    }

    /// What the element's children inherit; and, when it has text, reports the modes in which the
    /// text can't be read. The background is the element's own or the nearest ancestor's, composited
    /// over what is behind it (the theme's page colour at the top).
    fn inherit(&mut self, el: &Element, from: &Inherited, path: &[usize]) -> Inherited {
        let size = match (el.style.font_size, &el.tag) {
            (Some(size), _) => size,
            (None, Tag::Heading(_)) => default_font_size(&el.tag),
            (None, _) => from.size,
        };
        let weight = match (el.style.weight, &el.tag) {
            (Some(w), _) => w,
            (None, Tag::Heading(_) | Tag::Th { .. }) => default_weight(&el.tag),
            (None, _) => from.weight,
        };
        // A light/dark switch shows one of its labels.
        let has_text = el.text.as_deref().is_some_and(|t| !t.trim().is_empty()) || matches!(el.tag, Tag::ModeSwitch { .. });
        let large = size >= LARGE_TEXT_PX || (size >= LARGE_BOLD_TEXT_PX && weight >= BOLD);
        let needs = if large { 3.0 } else { TEXT_RATIO };
        let mut modes = Vec::with_capacity(from.modes.len());
        for (mode, text, behind) in &from.modes {
            let text = el.style.color.as_ref().and_then(|p| self.site.paint(p, *mode)).unwrap_or(*text);
            let behind = el.style.background.as_ref().and_then(|p| self.site.paint(p, *mode)).map_or(*behind, |c| c.over(*behind));
            modes.push((*mode, text, behind));
        }
        if has_text {
            for (mode, text, behind) in &modes {
                let ratio = contrast(text.over(*behind), *behind);
                if ratio < needs {
                    let hundredths = (ratio * 100.0).floor() as u32;
                    self.found.push(Problem::LowContrast { page: self.page.to_owned(), path: path.to_vec(), mode: *mode, ratio: hundredths });
                }
            }
        }
        Inherited { size, weight, modes }
    }
}

/// The kind of `mark` when it sits where it doesn't fit `el`: a blank needs text, a slot an image or an
/// element with none, a question nothing inside it, a comment a section-like element.
fn misplaced(el: &Element, mark: &ReviewMark) -> Option<MarkKind> {
    let has_text = el.text.as_deref().is_some_and(|t| !t.trim().is_empty());
    match mark {
        ReviewMark::Fill { .. } if !has_text => Some(MarkKind::Fill),
        ReviewMark::Slot { .. } if has_text && !matches!(el.tag, Tag::Img { .. }) => Some(MarkKind::Slot),
        ReviewMark::Ask { .. } if !el.children.is_empty() => Some(MarkKind::Ask),
        ReviewMark::Note { .. }
            if !matches!(el.tag, Tag::Section | Tag::Header | Tag::Footer | Tag::Main | Tag::Article | Tag::Aside | Tag::Nav | Tag::Div) =>
        {
            Some(MarkKind::Note)
        }
        _ => None,
    }
}

/// Whether a label has words of its own, or an image with alt text: what is inside a control it wraps (the choices of a select)
/// doesn't name the label.
/// What a media element lacks, in the order a designer would add it.
fn media_faults(
    el: &Element,
    kind: webcraft_model::MediaKind,
    sources: &[String],
    tracks: &[webcraft_model::MediaTrack],
    transcript: bool,
    speech: bool,
) -> Vec<MediaFault> {
    use webcraft_model::{MediaFormat, MediaKind, TrackKind};
    let mut faults = Vec::new();
    if el.text.as_deref().is_none_or(|t| t.trim().is_empty()) {
        faults.push(MediaFault::NoTitle);
    }
    let has = |k: TrackKind| tracks.iter().any(|t| t.kind == k);
    match kind {
        MediaKind::Video if speech => {
            if !has(TrackKind::Captions) {
                faults.push(MediaFault::NoCaptions);
            }
            if !has(TrackKind::Descriptions) && !transcript {
                faults.push(MediaFault::NoDescriptions);
            }
        }
        MediaKind::Audio if speech && !transcript => faults.push(MediaFault::NoTranscript),
        _ => {}
    }
    if !sources.iter().any(|s| MediaFormat::of(kind, s).is_some_and(MediaFormat::plays_everywhere)) {
        faults.push(MediaFault::NotEverywhere);
    }
    faults
}

fn names_itself(label: &Element) -> bool {
    label.text.as_deref().is_some_and(|t| !t.trim().is_empty())
        || label.children.iter().any(|c| matches!(&c.tag, Tag::Img { alt: Alt::Text(t), .. } if !t.trim().is_empty()))
}

/// The ids the labels of a page point at.
fn pointed_at(body: &[Element]) -> BTreeSet<&str> {
    let mut out = BTreeSet::new();
    let mut todo: Vec<&Element> = body.iter().collect();
    while let Some(el) = todo.pop() {
        if let Tag::Label { control: Some(id) } = &el.tag {
            out.insert(id.as_str());
        }
        todo.extend(el.children.iter());
    }
    out
}

/// Whether `el` or anything inside it (up to [`MAX_DEPTH`]) is a submit button.
fn holds_submit(el: &Element, depth: usize) -> bool {
    depth <= MAX_DEPTH && (matches!(el.tag, Tag::Submit) || el.children.iter().any(|c| holds_submit(c, depth.saturating_add(1))))
}

/// Whether `el` or anything inside it (up to [`MAX_DEPTH`]) has text, or an image with alt text
/// when `images` is true.
fn has_name(el: &Element, images: bool, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    if el.text.as_deref().is_some_and(|t| !t.trim().is_empty()) {
        return true;
    }
    match &el.tag {
        Tag::Img { alt: Alt::Text(t), .. } if images && !t.trim().is_empty() => return true,
        // The site's data gives the words when the page is drawn.
        Tag::Hole { .. } | Tag::Total { .. } => return true,
        _ => {}
    }
    el.children.iter().any(|child| has_name(child, images, depth.saturating_add(1)))
}

/// The phrases the standard's checker (`check_accessibility.py`, `VAGUE`) calls link text that says nothing.
const VAGUE: [&str; 6] = ["click here", "here", "read more", "more", "link", "this"];

/// Whether `text` is one of [`VAGUE`], in any case and with spaces and full stops around it dropped.
fn is_vague(text: &str) -> bool {
    let text = text.trim_matches(|c: char| c == ' ' || c == '.' || c.is_whitespace()).to_lowercase();
    VAGUE.contains(&text.as_str())
}

/// The text inside `el`, its own first and then its children's, up to [`MAX_DEPTH`].
fn text_of(el: &Element, depth: usize) -> String {
    let mut out = String::new();
    if depth > MAX_DEPTH {
        return out;
    }
    if let Some(t) = &el.text {
        out.push_str(t);
    }
    for child in &el.children {
        out.push_str(&text_of(child, depth.saturating_add(1)));
    }
    out
}

/// Whether a carousel's slide shows nothing: no words of its own and nothing inside it, and not an element that shows something
/// with neither (a picture, a player, Markdown, code, a field).
fn empty_slide(slide: &Element) -> bool {
    let words = slide.text.as_deref().is_some_and(|t| !t.trim().is_empty());
    let shows_itself = matches!(
        slide.tag,
        Tag::Img { .. }
            | Tag::Video { .. }
            | Tag::Media { .. }
            | Tag::Markdown { .. }
            | Tag::Island { .. }
            | Tag::Hole { .. }
            | Tag::Total { .. }
            | Tag::Input { .. }
            | Tag::Textarea { .. }
            | Tag::Select { .. }
            | Tag::ModeSwitch { .. }
    );
    !words && slide.children.is_empty() && !shows_itself
}
