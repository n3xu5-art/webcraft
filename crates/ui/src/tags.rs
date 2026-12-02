//! The tags a person can choose, in plain words: the list behind both the Insert menu and the
//! Tag box of the properties. One list, so the two never disagree.

use webcraft_model::{Alt, Element, Href, IslandSyntax, Scope, Tag};

use crate::tr;

/// Every tag a person can choose, in the order of `Tag`'s variants: the words people read and the tag an element
/// starts as. A code island is not among them: no element turns into one or back (it would lose
/// its text or its source), and Insert → Code island… asks for its syntax first. `slug` is the open page's, which a new link points at. An image
/// starts with a placeholder: it is only inserted once its alt text has been decided.
pub fn all(slug: &str) -> Vec<(&'static str, Tag)> {
    vec![
        (tr("Header"), Tag::Header),
        (tr("Navigation"), Tag::Nav),
        (tr("Main content"), Tag::Main),
        (tr("Section"), Tag::Section),
        (tr("Article"), Tag::Article),
        (tr("Aside"), Tag::Aside),
        (tr("Footer"), Tag::Footer),
        (tr("Box"), Tag::Div),
        (tr("Heading 1"), Tag::Heading(1)),
        (tr("Heading 2"), Tag::Heading(2)),
        (tr("Heading 3"), Tag::Heading(3)),
        (tr("Heading 4"), Tag::Heading(4)),
        (tr("Heading 5"), Tag::Heading(5)),
        (tr("Heading 6"), Tag::Heading(6)),
        (tr("Paragraph"), Tag::P),
        (tr("Bulleted list"), Tag::Ul),
        (tr("Numbered list"), Tag::Ol),
        (tr("List item"), Tag::Li),
        (tr("Link"), Tag::A { href: Href::Page(slug.to_owned()) }),
        (tr("Button"), Tag::Button),
        (tr("Image"), Tag::Img { src: String::new(), alt: Alt::Decorative }),
        (tr("Figure"), Tag::Figure),
        (tr("Caption"), Tag::Figcaption),
        (tr("Quote"), Tag::Blockquote),
        (tr("Table"), Tag::Table),
        (tr("Table caption"), Tag::Caption),
        (tr("Table head"), Tag::Thead),
        (tr("Table body"), Tag::Tbody),
        (tr("Table row"), Tag::Tr),
        (tr("Header cell"), Tag::Th { scope: Scope::Col }),
        (tr("Cell"), Tag::Td),
        (tr("Disclosure"), Tag::Details),
        (tr("Disclosure label"), Tag::Summary),
    ]
}

/// The element Insert places for an entry of [`all`]: named after it, and a disclosure with the label it must
/// start with (a `details` without one is refused), so the label is there to be typed over.
pub fn fresh(label: &str, tag: Tag) -> Element {
    let mut element = Element::new(tag, label);
    if element.tag == Tag::Details {
        element.children.push(Element::new(Tag::Summary, tr("Disclosure label")).with_text(tr("Details")));
    }
    element
}

/// Whether two tags are the same kind of element: the same variant, and for a heading the same
/// level. What a link points at, an image's alt text and a header cell's scope don't count.
pub fn same_kind(a: &Tag, b: &Tag) -> bool {
    match (a, b) {
        (Tag::Heading(x), Tag::Heading(y)) => x.clamp(&1, &6) == y.clamp(&1, &6),
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

/// What a code island is called wherever a kind of element is named (the Tag box, the status line,
/// the selection's label on the canvas).
pub fn island_name() -> &'static str {
    tr("Code island")
}

/// The words for an element's kind: the entry of [`all`] it matches, or "Code island".
pub fn kind_name(tag: &Tag) -> Option<&'static str> {
    if matches!(tag, Tag::Island { .. }) {
        return Some(island_name());
    }
    if matches!(tag, Tag::Video { .. }) {
        return Some(video_name());
    }
    all("").into_iter().find(|(_, t)| same_kind(t, tag)).map(|(name, _)| name)
}

/// What a video from another party is called; it is never one of the tags Insert or the Tag box offers.
pub fn video_name() -> &'static str {
    tr("Video")
}

/// What the language of an island or of a page's code is called: "JSX", "Vue template".
pub fn syntax_name(syntax: IslandSyntax) -> &'static str {
    match syntax {
        IslandSyntax::Jsx => tr("JSX"),
        IslandSyntax::Tsx => tr("TSX"),
        IslandSyntax::SolidJsx => tr("Solid JSX"),
        IslandSyntax::SolidTsx => tr("Solid TSX"),
        IslandSyntax::Vue => tr("Vue template"),
        IslandSyntax::Svelte => tr("Svelte"),
        IslandSyntax::Astro => tr("Astro"),
        IslandSyntax::Nunjucks => tr("Nunjucks"),
        IslandSyntax::Liquid => tr("Liquid"),
        IslandSyntax::GoTemplate => tr("Go template"),
        IslandSyntax::Jinja => tr("Jinja"),
    }
}

/// What an island of this syntax is called on the canvas and in Problems: "JSX code". The one
/// place these words are made, so the box, its node and the sentences never disagree.
pub fn syntax_label(syntax: IslandSyntax) -> &'static str {
    match syntax {
        IslandSyntax::Jsx => tr("JSX code"),
        IslandSyntax::Tsx => tr("TSX code"),
        IslandSyntax::SolidJsx => tr("Solid JSX code"),
        IslandSyntax::SolidTsx => tr("Solid TSX code"),
        IslandSyntax::Vue => tr("Vue template code"),
        IslandSyntax::Svelte => tr("Svelte code"),
        IslandSyntax::Astro => tr("Astro code"),
        IslandSyntax::Nunjucks => tr("Nunjucks code"),
        IslandSyntax::Liquid => tr("Liquid code"),
        IslandSyntax::GoTemplate => tr("Go template code"),
        IslandSyntax::Jinja => tr("Jinja code"),
    }
}
