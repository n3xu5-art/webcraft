//! The structural signature: unchanged by words, changed by structure.

mod common;

use common::item;
use webcraft_catalogue::signature;
use webcraft_model::{Align, Alt, Colour, Element, Href, Layout, Length, Overrides, Paint, Role, Stack, Tag};

fn card() -> Element {
    item("card").fragment[0].clone()
}

fn same(a: &Element, b: &Element) {
    assert_eq!(signature(a), signature(b));
}

fn differ(a: &Element, b: &Element, why: &str) {
    assert_ne!(signature(a), signature(b), "{why}");
}

#[test]
fn it_is_64_lowercase_hex_digits_and_stable() {
    let s = signature(&card());
    assert_eq!(s.len(), 64);
    assert!(s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    assert_eq!(s, signature(&card()));
}

#[test]
fn words_are_left_out() {
    let base = card();
    // Text and layer names, anywhere in the subtree.
    let mut changed = base.clone();
    changed.name = "A different layer name".into();
    changed.children[2].text = Some("Other words entirely".into());
    changed.children[1].name = "Renamed".into();
    same(&base, &changed);
    // A link's address (its words), as long as it is still a link of the same kind.
    let mut link = base.clone();
    if let Tag::A { href } = &mut link.children[1].children[0].tag {
        *href = Href::Page("somewhere-else".into());
    }
    same(&base, &link);
    // An image's source and the words of its alt text.
    let mut image = base.clone();
    image.children[0].tag = Tag::Img { src: "other.png".into(), alt: Alt::Text("Something quite different".into()) };
    same(&base, &image);
    // A mode switch's labels.
    let a = Element::new(Tag::ModeSwitch { to_dark: "Dark".into(), to_light: "Light".into() }, "Switch");
    let b = Element::new(Tag::ModeSwitch { to_dark: "Sombre".into(), to_light: "Clair".into() }, "Bouton");
    same(&a, &b);
}

#[test]
fn what_is_not_the_output_is_left_out() {
    let base = card();
    let mut other = base.clone();
    other.role = Role::Locked;
    other.children[0].role = Role::Content;
    same(&base, &other);
    let mut entry = base.clone();
    entry.entry = Some(webcraft_model::EntryRef { id: "card".into(), hash: "0".repeat(64) });
    same(&base, &entry);
}

#[test]
fn structure_is_kept() {
    let base = card();
    let mut retagged = base.clone();
    retagged.tag = Tag::Section;
    differ(&base, &retagged, "a tag");
    let mut heading = base.clone();
    heading.children[1].tag = Tag::Heading(3);
    differ(&base, &heading, "a heading's level");
    let mut added = base.clone();
    added.children.push(Element::new(Tag::P, "More").with_text("More"));
    differ(&base, &added, "an added child");
    let mut removed = base.clone();
    removed.children.pop();
    differ(&base, &removed, "a removed child");
    let mut moved = base.clone();
    moved.children.swap(1, 2);
    differ(&base, &moved, "the order of the children");
    let mut layout = base.clone();
    layout.layout = Layout::Stack(Stack { gap: 8.0, ..Stack::default() });
    differ(&base, &layout, "a layout");
    let mut padded = base.clone();
    padded.layout = Layout::Stack(Stack { padding: [4.0, 4.0, 4.0, 4.0], cross: Align::Start, ..Stack::default() });
    differ(&layout, &padded, "a padding");
    let mut width = base.clone();
    width.width = Length::Px(300.0);
    differ(&base, &width, "a width");
    let mut height = base.clone();
    height.height = Length::Fill;
    differ(&base, &height, "a height");
    let mut size = base.clone();
    size.style.font_size = Some(30.0);
    differ(&base, &size, "a font size");
    let mut at = base.clone();
    at.at.insert("wide".into(), Overrides { layout: None, width: Some(Length::Fill) });
    differ(&base, &at, "a breakpoint override");
    let mut decorative = base.clone();
    decorative.children[0].tag = Tag::Img { src: "a.png".into(), alt: Alt::Decorative };
    differ(&base, &decorative, "an image that is decorative instead of described");
    let mut external = base.clone();
    if let Tag::A { href } = &mut external.children[1].children[0].tag {
        *href = Href::Url("https://example.com".into());
    }
    differ(&base, &external, "a link to a page that became a link to an address");
}

#[test]
fn a_colour_set_through_a_token_is_kept_as_the_tokens_name() {
    let base = card();
    let mut a = base.clone();
    a.style.color = Some(Paint::Token("brand".into()));
    let mut b = base.clone();
    b.style.color = Some(Paint::Token("brand".into()));
    same(&a, &b);
    let mut other = base.clone();
    other.style.color = Some(Paint::Token("accent".into()));
    differ(&a, &other, "another token");
    let mut raw = base.clone();
    raw.style.color = Some(Paint::Colour(Colour::rgb(1, 2, 3)));
    differ(&a, &raw, "a colour typed in instead of a token");
    differ(&base, &a, "a colour where there was none");
    // What the token's own colour is lives in the site, not in the element: nothing here can see it.
}

#[test]
fn a_deep_tree_costs_no_stack() {
    let mut el = Element::new(Tag::Div, "");
    for _ in 0..50_000 {
        el = Element::new(Tag::Div, "").with_children(vec![el]);
    }
    let s = signature(&el);
    assert_eq!(s.len(), 64);
    // Taking it down without recursing, as dropping it would.
    let mut roots = vec![el];
    while let Some(mut e) = roots.pop() {
        roots.append(&mut e.children);
    }
}
