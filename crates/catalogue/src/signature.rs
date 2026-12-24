//! The structural signature (`docs/design.md` §15.4): what a placed entry's link to the catalogue is compared by.
//!
//! It is SHA-256 over a canonical text of an element and everything in it, with **the words left out** and everything
//! else kept, so that changing a word keeps the link and changing the structure breaks it:
//!
//! - **Left out (the words):** an element's text and layer name; a link's address (the string, not whether it is a page of
//!   the site or an address: that stays); an image's source and the words of its alt text (whether it has alt text or is
//!   decorative stays, since that is how the image is exposed); a mode switch's two labels.
//! - **Left out (not part of the output or the structure):** `entry` itself (it is what is being compared), `role` (who may
//!   change the element once the site is handed over), `review` (a mark for the client, which live export doesn't write).
//! - **Kept:** the tag and, for a heading its level, for a header cell its scope, for a code island its language and
//!   source; the order and number of children; the layout; the width and height; every style field; every breakpoint
//!   override; where a drawn element was drawn. A colour set through a theme token is kept as the token's id, never as the
//!   colour the token has, so a token whose colour changes keeps the link (the contrast check runs on the real values).
//!
//! The canonical text is written with an explicit stack, so a deep tree costs no call stack, and each piece is one JSON
//! value, whose keys the model's types write in a fixed order and `at`'s are sorted.

use sha2::{Digest, Sha256};
use webcraft_model::{Alt, Element, Href, Tag};

/// The signature of `element`: 64 lowercase hex digits.
pub fn signature(element: &Element) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"webcraft-structure-1\n");
    // (element, next child to visit). A frame is written when entered, and its close when its children are done.
    let mut stack: Vec<(&Element, usize)> = Vec::new();
    open(&mut hasher, element);
    stack.push((element, 0));
    while let Some((el, next)) = stack.pop() {
        match el.children.get(next) {
            Some(child) => {
                stack.push((el, next.saturating_add(1)));
                open(&mut hasher, child);
                stack.push((child, 0));
            }
            None => hasher.update(b")"),
        }
    }
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The words of a tag taken out, its kind kept.
fn without_words(tag: &Tag) -> Tag {
    match tag {
        Tag::A { href } => Tag::A {
            href: match href {
                Href::Page(_) => Href::Page(String::new()),
                Href::Url(_) => Href::Url(String::new()),
                Href::Hole(_) => Href::Hole(String::new()),
                Href::Row { .. } => Href::Row { page: String::new(), row: String::new() },
            },
        },
        Tag::Img { alt, .. } => Tag::Img {
            src: String::new(),
            alt: match alt {
                Alt::Text(_) => Alt::Text(String::new()),
                Alt::Decorative => Alt::Decorative,
            },
        },
        Tag::ModeSwitch { .. } => Tag::ModeSwitch { to_dark: String::new(), to_light: String::new() },
        other => other.clone(),
    }
}

fn open(hasher: &mut Sha256, el: &Element) {
    // One JSON value per field, so no value can run into the next. A value that can't be written (it always can) writes
    // nothing, which can only make two signatures equal that should not be: so it writes its own marker instead.
    let piece = |value: Result<String, serde_json::Error>| value.unwrap_or_else(|_| "?".to_owned());
    hasher.update(b"(");
    for text in [
        piece(serde_json::to_string(&without_words(&el.tag))),
        piece(serde_json::to_string(&el.layout)),
        piece(serde_json::to_string(&el.width)),
        piece(serde_json::to_string(&el.height)),
        piece(serde_json::to_string(&el.style)),
        piece(serde_json::to_string(&el.at)),
        piece(serde_json::to_string(&el.drawn)),
        el.children.len().to_string(),
    ] {
        hasher.update(text.as_bytes());
        hasher.update(b"\n");
    }
}
