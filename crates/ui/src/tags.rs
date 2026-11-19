//! The tags a person can choose, in plain words: the list behind both the Insert menu and the
//! Tag box of the properties. One list, so the two never disagree.

use webcraft_model::{Alt, Href, Scope, Tag};

use crate::tr;

/// Every tag, in the order of `Tag`'s variants: the words people read and the tag an element
/// starts as. `slug` is the open page's, which a new link points at. An image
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
    ]
}

/// Whether two tags are the same kind of element: the same variant, and for a heading the same
/// level. What a link points at, an image's alt text and a header cell's scope don't count.
pub fn same_kind(a: &Tag, b: &Tag) -> bool {
    match (a, b) {
        (Tag::Heading(x), Tag::Heading(y)) => x.clamp(&1, &6) == y.clamp(&1, &6),
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}
