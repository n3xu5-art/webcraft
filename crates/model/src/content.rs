//! What each element may hold (WC-10a). The rules live here, once: `file` applies them to every
//! site it reads, `edit` applies them after every command, and `export` applies them before it
//! writes, so a site that HTML would rebuild into another page never gets in. The rules are the
//! WHATWG HTML content models, cut to the tags the model has:
//!
//! - **Phrasing only:** `p`, `h1`–`h6` hold text, links, buttons and images; a `button` holds text
//!   and images.
//! - **Interactive:** no `a` or `button` inside an `a` or a `button`, at any depth.
//! - **`a`** is transparent: it holds what the element it sits in could hold (a link may wrap a
//!   card, but a link in a paragraph holds only an image), never a list item, table part or
//!   figure caption, which need their own parent.
//! - **`img`** holds nothing, not even text.
//! - **Lists:** `ul` and `ol` hold only `li`, and no text; an `li` sits directly in a list.
//! - **Tables:** a `table` holds one `caption` (first), one `thead`, then `tbody`s or `tr`s (not
//!   both), and no text; `thead` and `tbody` hold only `tr`; a `tr` holds only `th` and `td`; each
//!   sits directly in the parent its name says; a `caption` holds no `table` at any depth; a `th`
//!   holds no `header`, `footer`, `section`, `article`, `aside`, `nav` or heading at any depth.
//! - **Figures:** a `figcaption` sits directly in a `figure`, at most one, first or last.
//! - **Disclosures:** a `details` starts with exactly one `summary` and then holds what a `section` holds; it has no
//!   text of its own and can't be inside a link or button (it is interactive). A `summary` goes directly inside a
//!   `details` and holds text and images (it is the toggle, so no link or button in it). `docs/design.md` §15, WC-17b.
//! - **Forms** (WC-13a): a `form` holds what a `div` holds, and never another `form`. A `label`, a field (`input`,
//!   `textarea`, `select`) and a submit button stand only inside a form, and not inside a link or button (they are
//!   interactive); a label holds text, images and at most one field, text area or select; fields hold nothing and
//!   have no text; a `select` holds only `option`s, which stand nowhere else. The values and the references between
//!   them are `form.rs`.
//! - **Videos** (WC-17c) hold nothing, no text. A video is flow content, so it stands where a `div` may, not in a
//!   paragraph or heading (the poster-first form is a `figure`, which HTML would pull out of one), and never inside a
//!   link (it has links and buttons of its own).
//! - **Audio and video of the site's own** (issue #196) are flow content too: written as a `figure`, they stand where a `div` may,
//!   hold only their title as text, and never stand inside a link or button (the player has controls of its own).
//! - **Carousels** (issue #206) are flow content that holds flow content, its slides. A carousel has buttons of its own, so it never
//!   stands inside a link or button, and never inside another carousel.
//! - **A month grid** (issue #206, #206f) is flow content that holds nothing and has no text: `serve` fills it with a table of the
//!   month's days and links to each event, so it never stands inside a link or button.
//! - **Markdown** (issue #185) is flow content, like a video: it stands where a `div` may, holds only its own text (the Markdown
//!   source), no elements, and never stands inside a link or button, since what it writes can hold links.
//! - **Landmarks:** one `main` per page, with nothing but the page and `div`s around it (HTML's
//!   "hierarchically correct" main); no `header` or `footer` inside a `header` or `footer`, at any
//!   depth.
//! - **Code islands** may stand wherever any element may (a loop that makes list items, rows or
//!   cells included), except inside an image, and hold nothing: what is in one is its source, and
//!   the check treats it as opaque.
//! - **Holes and repeats** (WC-28a): a hole is inline text, so it stands where text does (a paragraph, heading, button, summary, label
//!   or any flow place) and holds nothing; a repeat is a container that holds what a `div` holds and stands where a `div` does.
//! - Every other element (`header`, `nav`, `main`, `section`, `article`, `aside`, `footer`, `div`,
//!   `blockquote`, `li`, `td`, `th`, `figure`, `figcaption`, `caption`) holds text and any element
//!   that isn't a list item, table part or figure caption. So does the page body.
//!
//! [`content_ok`] checks a site, [`may_hold`] and [`Place`] answer for one place in a tree.
//! Nothing here recurses over the tree, so a deep one can't overflow the stack.

use std::fmt;

use crate::{Element, InputKind, Page, Site, Tag};

/// A tag without its data, so rules can be written as plain matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum K {
    Header,
    Nav,
    Main,
    Section,
    Article,
    Aside,
    Footer,
    Div,
    Heading,
    P,
    Ul,
    Ol,
    Li,
    A,
    Button,
    Img,
    Figure,
    Figcaption,
    Blockquote,
    Table,
    Caption,
    Thead,
    Tbody,
    Tr,
    Th,
    Td,
    Details,
    Summary,
    Video,
    Markdown,
    Media,
    Carousel,
    MonthGrid,
    /// A part that `serve` draws.
    Served,
    Form,
    Label,
    /// An input a reader fills in.
    Input,
    /// A hidden input.
    Hidden,
    Textarea,
    Select,
    Option,
    Submit,
    /// The sign-out button: a button that is its own form.
    SignOut,
    Island,
    /// A hole: inline text that `serve` fills.
    Hole,
    /// A repeat: a container drawn once for each row.
    Repeat,
}

fn kind(tag: &Tag) -> K {
    match tag {
        Tag::Header => K::Header,
        Tag::Nav => K::Nav,
        Tag::Main => K::Main,
        Tag::Section => K::Section,
        Tag::Article => K::Article,
        Tag::Aside => K::Aside,
        Tag::Footer => K::Footer,
        Tag::Div => K::Div,
        Tag::Heading(_) => K::Heading,
        Tag::P => K::P,
        Tag::Ul => K::Ul,
        Tag::Ol => K::Ol,
        Tag::Li => K::Li,
        Tag::A { .. } => K::A,
        Tag::Button | Tag::ModeSwitch { .. } => K::Button,
        Tag::Img { .. } => K::Img,
        Tag::Figure => K::Figure,
        Tag::Figcaption => K::Figcaption,
        Tag::Blockquote => K::Blockquote,
        Tag::Table => K::Table,
        Tag::Caption => K::Caption,
        Tag::Thead => K::Thead,
        Tag::Tbody => K::Tbody,
        Tag::Tr => K::Tr,
        Tag::Th { .. } => K::Th,
        Tag::Td => K::Td,
        Tag::Details => K::Details,
        Tag::Summary => K::Summary,
        Tag::Video { .. } => K::Video,
        Tag::Markdown { .. } => K::Markdown,
        Tag::Media { .. } => K::Media,
        Tag::Carousel => K::Carousel,
        Tag::MonthGrid { .. } => K::MonthGrid,
        Tag::Served { .. } => K::Served,
        Tag::Form { .. } => K::Form,
        Tag::Label { .. } => K::Label,
        Tag::Input { kind: InputKind::Hidden, .. } => K::Hidden,
        Tag::Input { .. } => K::Input,
        Tag::Textarea { .. } => K::Textarea,
        Tag::Select { .. } => K::Select,
        Tag::SelectOption { .. } => K::Option,
        Tag::Submit => K::Submit,
        Tag::SignOut => K::SignOut,
        Tag::Island { .. } => K::Island,
        // A total is text from the data too, and stands where a hole does.
        Tag::Hole { .. } | Tag::Total { .. } => K::Hole,
        Tag::Repeat { .. } => K::Repeat,
    }
}

/// The element's name for people, with its article.
fn phrase(k: K) -> &'static str {
    match k {
        K::Header => "a header",
        K::Nav => "a nav",
        K::Main => "a main",
        K::Section => "a section",
        K::Article => "an article",
        K::Aside => "an aside",
        K::Footer => "a footer",
        K::Div => "a div",
        K::Heading => "a heading",
        K::P => "a paragraph",
        K::Ul | K::Ol => "a list",
        K::Li => "a list item",
        K::A => "a link",
        K::Button => "a button",
        K::Img => "an image",
        K::Figure => "a figure",
        K::Figcaption => "a figure caption",
        K::Blockquote => "a quotation",
        K::Table => "a table",
        K::Caption => "a table caption",
        K::Thead => "a table header",
        K::Tbody => "a table body",
        K::Tr => "a table row",
        K::Th => "a table header cell",
        K::Td => "a table cell",
        K::Details => "a details",
        K::Summary => "a summary",
        K::Video => "a video",
        K::Markdown => "Markdown",
        K::Media => "audio or a video",
        K::Carousel => "a carousel",
        K::MonthGrid => "a month grid",
        K::Served => "a part that serve draws",
        K::Form => "a form",
        K::Label => "a label",
        K::Input => "a field",
        K::Hidden => "a hidden field",
        K::Textarea => "a text area",
        K::Select => "a select",
        K::Option => "an option",
        K::Submit => "a submit button",
        K::SignOut => "a sign-out button",
        K::Island => "a piece of code",
        K::Hole => "a hole",
        K::Repeat => "a repeat",
    }
}

/// The HTML name, for an element that has no layer name.
fn word(k: K) -> &'static str {
    match k {
        K::Header => "header",
        K::Nav => "nav",
        K::Main => "main",
        K::Section => "section",
        K::Article => "article",
        K::Aside => "aside",
        K::Footer => "footer",
        K::Div => "div",
        K::Heading => "heading",
        K::P => "p",
        K::Ul => "ul",
        K::Ol => "ol",
        K::Li => "li",
        K::A => "a",
        K::Button => "button",
        K::Img => "img",
        K::Figure => "figure",
        K::Figcaption => "figcaption",
        K::Blockquote => "blockquote",
        K::Table => "table",
        K::Caption => "caption",
        K::Thead => "thead",
        K::Tbody => "tbody",
        K::Tr => "tr",
        K::Th => "th",
        K::Td => "td",
        K::Details => "details",
        K::Summary => "summary",
        K::Video => "video",
        K::Markdown => "markdown",
        K::Media => "media",
        K::Carousel => "carousel",
        K::MonthGrid => "month grid",
        K::Served => "served part",
        K::Form => "form",
        K::Label => "label",
        K::Input | K::Hidden => "input",
        K::Textarea => "textarea",
        K::Select => "select",
        K::Option => "option",
        K::Submit | K::SignOut => "button",
        K::Island => "code",
        K::Hole => "hole",
        K::Repeat => "repeat",
    }
}

/// `a div`, or `an image`, for the tag: for sentences, and for the importer's report.
pub fn tag_phrase(tag: &Tag) -> &'static str {
    phrase(kind(tag))
}

/// What the sentence calls an element: `"Card" (a div)`, or `A div` when it has no name.
fn subject(name: &str, k: K) -> String {
    if name.is_empty() {
        let mut chars = phrase(k).chars();
        chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
    } else {
        format!("{name:?} ({})", phrase(k))
    }
}

/// Flow content, as far as the model goes: everything but the parts that need their own parent.
fn is_flow(k: K) -> bool {
    !matches!(k, K::Li | K::Figcaption | K::Caption | K::Summary | K::Thead | K::Tbody | K::Tr | K::Th | K::Td | K::Option)
}

fn is_phrasing(k: K) -> bool {
    matches!(k, K::A | K::Button | K::Img | K::Hole | K::Label | K::Input | K::Hidden | K::Textarea | K::Select | K::Submit | K::SignOut)
}

/// A control a label can name: a field a reader fills in.
fn is_control(k: K) -> bool {
    matches!(k, K::Input | K::Textarea | K::Select)
}

/// What can't stand inside a link or a button: other interactive content.
fn is_interactive(k: K) -> bool {
    matches!(k, K::A | K::Button | K::Submit | K::SignOut | K::Label | K::Input | K::Textarea | K::Select)
}

/// What an element holds directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kids {
    /// Any flow element.
    Flow,
    /// Any flow element, and a `figcaption`.
    Figure,
    /// Links, buttons and images.
    Phrasing,
    /// Images only (a button: a link or button in it is refused here, with the sentence for it).
    Images,
    /// Text, images and one control (a label).
    Labelled,
    /// Options.
    Options,
    /// A summary first, then any flow element.
    Disclosure,
    /// List items.
    Items,
    /// A caption, a header, bodies or rows.
    Table,
    /// Rows.
    Rows,
    /// Cells.
    Cells,
    /// Nothing.
    Nothing,
}

/// Why an element can't go where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    /// The element it sits in doesn't hold it.
    Direct,
    /// A link or button inside a link or button (the nearest one).
    Interactive(K),
    /// A `main` inside this landmark.
    MainIn(K),
    /// A `header` or `footer` inside this one.
    InHeaderFooter(K),
    TableInCaption,
    InHeaderCell,
    /// A visitor's Markdown inside a table's caption or header cell.
    WrittenInHead,
    /// A `details` inside a link or button (the nearest one).
    DetailsInInteractive(K),
    /// A video inside a link (the nearest one).
    VideoInLink(K),
    /// A field, label or submit button outside a form.
    OutsideForm,
    /// A form inside a form.
    FormInForm,
    /// A sign-out button, which is a form of its own, inside a form.
    SignOutInForm,
    /// A carousel inside another carousel.
    CarouselInCarousel,
}

/// A place in a tree: what an element would sit in. It remembers the parts of its ancestors that
/// any rule needs, so a walk down a tree asks one question per element, whatever the depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    kids: Kids,
    parent: Option<K>,
    /// The nearest ancestor that isn't a link: what a link in this place is transparent to.
    holder: Option<K>,
    /// The nearest `a` or `button` above.
    interactive: Option<K>,
    /// The nearest `article`, `aside`, `footer`, `header` or `nav` above.
    no_main: Option<K>,
    /// The nearest `header` or `footer` above.
    banner: Option<K>,
    in_caption: bool,
    in_header_cell: bool,
    /// Whether a `form` is above.
    in_form: bool,
    /// Whether a carousel is above.
    in_carousel: bool,
}

impl Place {
    /// The page body: the place of the top-level elements.
    pub const fn body() -> Place {
        Place {
            kids: Kids::Flow,
            parent: None,
            holder: None,
            interactive: None,
            no_main: None,
            banner: None,
            in_caption: false,
            in_header_cell: false,
            in_form: false,
            in_carousel: false,
        }
    }

    /// The place of the children of an element with this tag that sits in this place.
    pub fn inside(&self, tag: &Tag) -> Place {
        let k = kind(tag);
        let kids = match k {
            K::Header
            | K::Nav
            | K::Main
            | K::Section
            | K::Article
            | K::Aside
            | K::Footer
            | K::Div
            | K::Repeat
            | K::Carousel
            | K::Blockquote
            | K::Li
            | K::Td
            | K::Th => Kids::Flow,
            K::Figcaption | K::Caption => Kids::Flow,
            K::Figure => Kids::Figure,
            K::Details => Kids::Disclosure,
            K::Summary => Kids::Images,
            K::Form => Kids::Flow,
            K::Label => Kids::Labelled,
            K::Select => Kids::Options,
            K::Input | K::Hidden | K::Textarea | K::Option => Kids::Nothing,
            K::Submit | K::SignOut => Kids::Images,
            K::Heading | K::P => Kids::Phrasing,
            K::Button => Kids::Images,
            // A link holds what the element it sits in holds, but never a part that needs its own parent.
            K::A => match self.kids {
                Kids::Flow | Kids::Figure | Kids::Disclosure => Kids::Flow,
                Kids::Phrasing => Kids::Phrasing,
                Kids::Images | Kids::Labelled | Kids::Options | Kids::Items | Kids::Table | Kids::Rows | Kids::Cells | Kids::Nothing => Kids::Nothing,
            },
            K::Ul | K::Ol => Kids::Items,
            K::Img | K::Video | K::Markdown | K::Media | K::Island | K::Hole | K::MonthGrid | K::Served => Kids::Nothing,
            K::Table => Kids::Table,
            K::Thead | K::Tbody => Kids::Rows,
            K::Tr => Kids::Cells,
        };
        Place {
            kids,
            parent: Some(k),
            holder: if k == K::A { self.holder } else { Some(k) },
            interactive: if matches!(k, K::A | K::Button | K::Submit | K::SignOut) { Some(k) } else { self.interactive },
            // A main is "hierarchically correct" only with the page body and boxes (`div`) around it.
            no_main: if k == K::Div { self.no_main } else { Some(k) },
            banner: if matches!(k, K::Header | K::Footer) { Some(k) } else { self.banner },
            in_caption: self.in_caption || k == K::Caption,
            in_header_cell: self.in_header_cell || k == K::Th,
            in_form: self.in_form || k == K::Form,
            in_carousel: self.in_carousel || k == K::Carousel,
        }
    }

    /// Whether an element with this tag may be a child of this place. Doesn't look at siblings
    /// ([`may_follow`] does).
    pub fn holds(&self, child: &Tag) -> bool {
        self.refusal(child).is_none()
    }

    /// The sentence for why `child` may not be here, or `None` if it may. `name` is the child's
    /// layer name (empty if none).
    pub fn why_not(&self, name: &str, child: &Tag) -> Option<String> {
        let k = kind(child);
        self.refusal(child).map(|why| self.sentence(&subject(name, k), k, why))
    }

    fn refusal(&self, child: &Tag) -> Option<Why> {
        let c = kind(child);
        let direct = match self.kids {
            Kids::Flow => is_flow(c),
            Kids::Figure => is_flow(c) || c == K::Figcaption,
            Kids::Disclosure => is_flow(c) || c == K::Summary,
            // Code stands wherever an element does: what it makes is not for WebCraft to check.
            Kids::Phrasing => is_phrasing(c) || c == K::Island,
            Kids::Images => matches!(c, K::Img | K::Hole | K::Island),
            Kids::Labelled => matches!(c, K::Img | K::Hole | K::Island) || is_control(c),
            Kids::Options => c == K::Option || c == K::Island,
            Kids::Items => c == K::Li || c == K::Island,
            Kids::Table => matches!(c, K::Caption | K::Thead | K::Tbody | K::Tr | K::Island),
            Kids::Rows => matches!(c, K::Tr | K::Island),
            Kids::Cells => matches!(c, K::Th | K::Td | K::Island),
            Kids::Nothing => false,
        };
        if !direct {
            return Some(Why::Direct);
        }
        if is_interactive(c)
            && let Some(outer) = self.interactive
        {
            return Some(Why::Interactive(outer));
        }
        if matches!(c, K::Label | K::Input | K::Hidden | K::Textarea | K::Select | K::Submit) && !self.in_form {
            return Some(Why::OutsideForm);
        }
        if c == K::SignOut && self.in_form {
            return Some(Why::SignOutInForm);
        }
        if matches!(c, K::Form | K::Served) && self.in_form {
            return Some(Why::FormInForm);
        }
        if c == K::Details
            && let Some(outer) = self.interactive
        {
            return Some(Why::DetailsInInteractive(outer));
        }
        if c == K::Carousel && self.in_carousel {
            return Some(Why::CarouselInCarousel);
        }
        if matches!(c, K::Video | K::Markdown | K::Media | K::Carousel | K::MonthGrid | K::Served)
            && let Some(outer) = self.interactive
        {
            return Some(Why::VideoInLink(outer));
        }
        if c == K::Main
            && let Some(outer) = self.no_main
        {
            return Some(Why::MainIn(outer));
        }
        if matches!(c, K::Header | K::Footer)
            && let Some(outer) = self.banner
        {
            return Some(Why::InHeaderFooter(outer));
        }
        if c == K::Table && self.in_caption {
            return Some(Why::TableInCaption);
        }
        if self.in_header_cell && matches!(c, K::Header | K::Footer | K::Section | K::Article | K::Aside | K::Nav | K::Heading) {
            return Some(Why::InHeaderCell);
        }
        // What a visitor writes may be a heading or a table, whatever the designer meant to stand here.
        if (self.in_header_cell || self.in_caption) && matches!(child, Tag::Markdown { from: Some(_), .. }) {
            return Some(Why::WrittenInHead);
        }
        None
    }

    /// The name of this place, for a sentence.
    fn name(&self) -> String {
        match (self.parent, self.holder) {
            (None, _) => "the page body".to_owned(),
            (Some(K::A), None) => "a link in the page body".to_owned(),
            (Some(K::A), Some(h)) => format!("a link in {}", phrase(h)),
            (Some(p), _) => phrase(p).to_owned(),
        }
    }

    fn sentence(&self, subject: &str, child: K, why: Why) -> String {
        match why {
            Why::Direct => {
                let rule = match child {
                    K::Li => "a list item goes directly inside a list",
                    K::Figcaption => "a figure caption goes directly inside a figure",
                    K::Caption => "a table caption goes directly inside a table",
                    K::Thead => "a table header goes directly inside a table",
                    K::Tbody => "a table body goes directly inside a table",
                    K::Tr => "a table row goes inside a table, a table header or a table body",
                    K::Th | K::Td => "a table cell goes directly inside a table row",
                    K::Summary => "a summary goes directly inside a details",
                    K::Option => "an option goes directly inside a select",
                    _ => self.holder.map_or("the page body holds only what a page holds", holds),
                };
                format!("{subject} can't be inside {}: {rule}", self.name())
            }
            Why::Interactive(outer) => {
                format!("{subject} can't be inside {}: a link or button can't hold another link or button", phrase(outer))
            }
            Why::DetailsInInteractive(outer) => {
                format!("{subject} can't be inside {}: a link or button can't hold a details, which opens and closes itself", phrase(outer))
            }
            Why::VideoInLink(outer) => {
                let what = match child {
                    K::Markdown => "Markdown can hold links",
                    K::Media => "a player has controls of its own",
                    K::Carousel => "a carousel has buttons of its own",
                    K::MonthGrid => "a month grid has links of its own",
                    K::Served => "a part that serve draws has fields and buttons of its own",
                    _ => "a video has links and buttons of its own",
                };
                format!("{subject} can't be inside {}: {what}, and a link or button can't hold them", phrase(outer))
            }
            Why::MainIn(outer) => {
                format!("{subject} can't be inside {}: the main content sits in the page itself, or only in boxes", phrase(outer))
            }
            Why::InHeaderFooter(outer) => {
                format!("{subject} can't be inside {}: a header or footer can't hold another header or footer", phrase(outer))
            }
            Why::OutsideForm => {
                format!("{subject} can't be here: fields, labels and submit buttons go inside a form, so there is something to send them to")
            }
            Why::FormInForm => format!("{subject} can't be inside a form: a form is never inside another form"),
            Why::SignOutInForm => format!("{subject} can't be inside a form: it is a form of its own, and a form is never inside another form"),
            Why::TableInCaption => format!("{subject} can't be inside a table caption: a caption holds no table"),
            Why::CarouselInCarousel => {
                format!("{subject} can't be inside another carousel: slides within slides can't be followed by keyboard or screen reader")
            }
            Why::WrittenInHead => {
                format!("{subject} can't be inside a table's caption or header cell when visitors write it: they may write a heading or a table")
            }
            Why::InHeaderCell => {
                format!(
                    "{subject} can't be inside a table header cell: a header cell holds no header, footer, section, article, aside, nav or heading"
                )
            }
        }
    }
}

/// What an element that can't hold everything holds.
fn holds(k: K) -> &'static str {
    match k {
        K::P => "a paragraph holds only text, links, buttons and images",
        K::Heading => "a heading holds only text, links, buttons and images",
        K::Button => "a button holds only text and images",
        K::Ul | K::Ol => "a list holds only list items",
        K::Table => "a table holds only a caption, a header, bodies and rows",
        K::Thead => "a table header holds only table rows",
        K::Tbody => "a table body holds only table rows",
        K::Tr => "a table row holds only table cells",
        K::Img => "an image holds nothing",
        K::Summary => "a summary holds only text and images",
        K::Submit => "a submit button holds only text and images",
        K::SignOut => "a sign-out button holds only text and images",
        K::Label => "a label holds only text, images and one field, text area or select",
        K::Select => "a select holds only options",
        K::Input | K::Hidden | K::Textarea | K::Option => "it holds nothing",
        K::Island => "a piece of code holds nothing but its source",
        K::Hole => "a hole holds nothing",
        K::Video => "a video holds nothing",
        K::Markdown => "Markdown holds only its own text",
        K::Media => "audio or a video holds only its title",
        K::MonthGrid => "a month grid holds nothing: serve fills it",
        K::Served => "it holds nothing: serve draws it",
        K::Header
        | K::Nav
        | K::Main
        | K::Section
        | K::Article
        | K::Aside
        | K::Footer
        | K::Div
        | K::Repeat
        | K::Carousel
        | K::Li
        | K::A
        | K::Figure
        | K::Figcaption
        | K::Blockquote
        | K::Details
        | K::Caption
        | K::Th
        | K::Td
        | K::Form => "it doesn't hold this",
    }
}

/// Whether an element with this tag may be a child of `parent` (`None` is the page body), by the
/// rules that depend on the parent alone: its content model, and the rules that name it (a link or
/// button inside a link or button, a `main` inside a landmark, a `header` or `footer` inside a
/// `header` or `footer`, a `table` inside a `caption`, a heading or landmark inside a `th`).
///
/// A link is transparent, so what one holds depends on what it sits in; here it is taken to sit
/// where flow content goes. [`Place`] is exact: [`Place::body`] and [`Place::inside`] walk down a
/// tree.
pub fn may_hold(parent: Option<&Tag>, child: &Tag) -> bool {
    match parent {
        None => Place::body().holds(child),
        Some(p) => Place::body().inside(p).holds(child),
    }
}

/// Whether an element with this tag may come after `before`, the children already in `parent`, by
/// the rules about order: a table's caption first, then a header, then bodies or rows (not both);
/// a figure's caption at most once, first or last. `before` is taken to be in order already, so
/// only its first and last elements are looked at.
pub fn may_follow(parent: Option<&Tag>, before: &[Element], child: &Tag) -> bool {
    !out_of_order(parent.map(kind), before, kind(child))
}

fn out_of_order(parent: Option<K>, before: &[Element], child: K) -> bool {
    let last = before.last().map(|e| kind(&e.tag));
    match (parent, child) {
        (Some(K::Table), K::Caption) => !before.is_empty(),
        (Some(K::Table), K::Thead) => matches!(last, Some(K::Thead | K::Tbody | K::Tr)),
        (Some(K::Table), K::Tbody) => last == Some(K::Tr),
        (Some(K::Table), K::Tr) => last == Some(K::Tbody),
        (Some(K::Label), c) if is_control(c) => before.iter().any(|e| is_control(kind(&e.tag))),
        (Some(K::Details), K::Summary) => !before.is_empty(),
        (Some(K::Details), _) => before.is_empty(),
        (Some(K::Figure), K::Figcaption) => last == Some(K::Figcaption) || before.first().map(|e| kind(&e.tag)) == Some(K::Figcaption),
        (Some(K::Figure), _) => last == Some(K::Figcaption) && before.len() > 1,
        _ => false,
    }
}

fn order_sentence(parent: K, subject: &str) -> String {
    match parent {
        K::Table => {
            format!("{subject} is out of place in its table: a table has one caption, then one header, then bodies or rows but not both")
        }
        K::Label => format!("{subject} is out of place in its label: a label names one field, text area or select"),
        K::Details => format!("{subject} is out of place in its details: a details starts with exactly one summary, and has no other"),
        _ => format!("{subject} is out of place in its figure: a figure has at most one caption, first or last"),
    }
}

/// Whether an element with this tag may have text of its own. A list, a table, its header, body
/// and rows hold only elements, and an image holds nothing.
pub fn may_have_text(tag: &Tag) -> bool {
    !matches!(
        kind(tag),
        K::Details
            | K::Ul
            | K::Ol
            | K::Table
            | K::Thead
            | K::Tbody
            | K::Tr
            | K::Img
            | K::Video
            | K::Island
            | K::Hole
            | K::MonthGrid
            | K::Served
            | K::Input
            | K::Hidden
            | K::Textarea
            | K::Select
    )
}

/// Whether text is more than the spaces HTML ignores.
fn has_text(el: &Element) -> bool {
    el.text.as_deref().is_some_and(|t| t.bytes().any(|b| !b.is_ascii_whitespace()))
}

/// The first element of a site that is where it may not be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentError {
    /// The page's file name (its slug).
    pub page: String,
    /// The element's layer name, or its HTML name if it has none.
    pub element: String,
    /// A sentence: which element, where it is, and what that place holds.
    pub why: String,
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (on page {:?})", self.why, self.page)
    }
}

impl std::error::Error for ContentError {}

/// One element to check: where it sits, and what is before it.
struct Visit<'a> {
    el: &'a Element,
    place: Place,
    parent: Option<&'a Tag>,
    before: &'a [Element],
}

/// The sentence for why an element may not be where it is, or `None` if it may: `place` is what it
/// sits in, `parent` the element that is, and `before` the children already in it (see
/// [`may_follow`]). `name` is the element's layer name (empty if none). The one check, used for
/// every element of every tree: [`content_ok`] walks a site with it, and the importer asks it
/// before it places each element it has read.
pub fn why_not_here(place: &Place, parent: Option<&Tag>, before: &[Element], name: &str, child: &Tag) -> Option<String> {
    if let Some(why) = place.why_not(name, child) {
        return Some(why);
    }
    match parent {
        Some(parent) if !may_follow(Some(parent), before, child) => Some(order_sentence(kind(parent), &subject(name, kind(child)))),
        _ => None,
    }
}

fn check(page: &str, v: &Visit<'_>) -> Result<(), ContentError> {
    let k = kind(&v.el.tag);
    let fail =
        |why: String| ContentError { page: page.to_owned(), element: if v.el.name.is_empty() { word(k).to_owned() } else { v.el.name.clone() }, why };
    if let Some(why) = why_not_here(&v.place, v.parent, v.before, &v.el.name, &v.el.tag) {
        return Err(fail(why));
    }
    if k == K::Details && v.el.children.first().map(|c| kind(&c.tag)) != Some(K::Summary) {
        return Err(fail(format!("{} doesn't start with a summary: a details starts with exactly one summary, its label", subject(&v.el.name, k))));
    }
    if has_text(v.el) && !may_have_text(&v.el.tag) {
        return Err(fail(format!("{} can't have text of its own: {}", subject(&v.el.name, k), holds(k))));
    }
    Ok(())
}

/// Checks one page, in document order (an element before its children); the first break is
/// returned. Walks with its own stack, so a deep tree can't overflow the call stack.
pub fn page_content_ok(page: &Page) -> Result<(), ContentError> {
    let mut todo: Vec<Visit<'_>> = Vec::new();
    for (i, el) in page.body.iter().enumerate().rev() {
        todo.push(Visit { el, place: Place::body(), parent: None, before: page.body.get(..i).unwrap_or_default() });
    }
    let mut mains = 0usize;
    while let Some(v) = todo.pop() {
        check(&page.slug, &v)?;
        if v.el.tag == Tag::Main {
            mains += 1;
            if mains > 1 {
                let element = if v.el.name.is_empty() { "main".to_owned() } else { v.el.name.clone() };
                let why = format!("{} can't be on this page: a page has one main content, and it has one already", subject(&v.el.name, K::Main));
                return Err(ContentError { page: page.slug.clone(), element, why });
            }
        }
        let inner = v.place.inside(&v.el.tag);
        for (i, child) in v.el.children.iter().enumerate().rev() {
            todo.push(Visit { el: child, place: inner, parent: Some(&v.el.tag), before: v.el.children.get(..i).unwrap_or_default() });
        }
    }
    Ok(())
}

/// Checks the whole rule on a site, page by page; the first break is returned.
pub fn content_ok(site: &Site) -> Result<(), ContentError> {
    site.pages.iter().try_for_each(page_content_ok)
}
