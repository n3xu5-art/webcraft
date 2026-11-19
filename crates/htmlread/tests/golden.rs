//! The exporter's golden files read back: the elements, in order, are the tags it wrote.

use std::fs;
use std::path::PathBuf;

use craft_html::{Lexer, Options, Token};
use webcraft_htmlread::{Limits, Node, parse};

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../export/tests/golden")
}

/// Every start tag in the file, in order, read straight off the tokenizer.
fn written_tags(html: &str) -> Vec<String> {
    let options = Options { drop: &["script"], raw_text: &["textarea", "title"], ..Options::default() };
    Lexer::with(html, options)
        .filter_map(|t| match t {
            Token::Start(tag) => Some(tag.name),
            _ => None,
        })
        .collect()
}

#[test]
fn every_golden_page_parses_to_the_tags_the_exporter_wrote() {
    let mut seen = 0;
    for entry in fs::read_dir(golden_dir()).expect("the golden directory") {
        let path = entry.expect("an entry").path();
        if path.extension().is_none_or(|e| e != "html") {
            continue;
        }
        let html = fs::read_to_string(&path).expect("a readable file");
        let tree = parse(&html, Limits::default());
        assert!(!tree.truncated, "{path:?}");
        let names: Vec<String> = tree.elements().map(|e| e.name.clone()).collect();
        assert_eq!(names, written_tags(&html), "{path:?}");
        assert!(names.len() > 10, "{path:?} read as {names:?}");
        seen += 1;
    }
    assert!(seen >= 2, "found {seen} golden pages");
}

#[test]
fn the_index_page_has_the_shape_the_exporter_wrote() {
    let html = fs::read_to_string(golden_dir().join("index.html")).expect("index.html");
    let tree = parse(&html, Limits::default());
    // No doctype node, and the pretty-printing whitespace is gone: `html` is the one top node.
    let [Node::Element(root)] = tree.children.as_slice() else { panic!("expected one root: {:?}", tree.children.len()) };
    assert_eq!(root.name, "html");
    assert_eq!(root.attr("lang"), Some("en"));
    let kids: Vec<&str> = root.children.iter().filter_map(|n| if let Node::Element(e) = n { Some(e.name.as_str()) } else { None }).collect();
    assert_eq!(kids, ["head", "body"]);
    assert!(root.children.iter().all(|n| matches!(n, Node::Element(_))));
    let img = tree.elements().find(|e| e.name == "img").expect("an img");
    assert_eq!(img.attr("alt"), Some("A page being drawn on a canvas"));
    assert!(img.children.is_empty());
    // `&amp;` in the intro was decoded.
    let intro = tree.elements().find(|e| e.attr("class") == Some("intro")).expect("the intro");
    assert!(matches!(intro.children.as_slice(), [Node::Text(t)] if t == "Draw a page, get HTML & CSS that reflows."));
}
