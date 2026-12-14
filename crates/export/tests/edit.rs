//! The edit build (WC-20a, `docs/design.md` §33): the plain export plus a path and a tab stop on each element whose words are its own,
//! and the editing layer. The paths are the model's, the rest is byte for byte the live export, and the onion profile is refused.

use webcraft_export::{EDIT_CSS, EDIT_JS, ExportError, OutFile, edit_build, export};
use webcraft_model::{Element, Profile, Site, Tag};

mod common;
use common::slice::slice_site;
use common::{banner, page, site};

/// Every `data-wce-path="…"` in a page, in the order written.
fn marked(html: &str) -> Vec<String> {
    html.split("data-wce-path=\"").skip(1).map(|rest| rest.split('"').next().unwrap_or_default().to_owned()).collect()
}

/// The element at `path` in a page's body.
fn at<'a>(body: &'a [Element], path: &str) -> &'a Element {
    let mut indexes = path.split('/').map(|i| i.parse::<usize>().expect("a path is numbers"));
    let mut el = &body[indexes.next().expect("a path has a first index")];
    for i in indexes {
        el = &el.children[i];
    }
    el
}

/// The elements of `body` the edit build should mark: words of their own and no elements inside.
fn own_words(body: &[Element], path: &mut Vec<usize>, out: &mut Vec<String>) {
    for (i, el) in body.iter().enumerate() {
        path.push(i);
        if el.text.is_some() && el.children.is_empty() {
            out.push(path.iter().map(usize::to_string).collect::<Vec<_>>().join("/"));
        }
        own_words(&el.children, path, out);
        path.pop();
    }
}

/// A page of the edit build with the layer's marks taken out again.
fn unmarked(html: &str, slug: &str) -> String {
    let mut out = html
        .replace("<link rel=\"stylesheet\" href=\"edit/edit.css\">\n<script defer src=\"edit/edit.js\"></script>\n", "")
        .replace(&format!(" data-wce-page=\"{slug}\""), "");
    while let Some(at) = out.find(" data-wce-path=\"") {
        let end = out[at + 16..].find('"').map(|e| at + 16 + e + 1).expect("the attribute ends");
        out.replace_range(at..end, "");
        out = out.replacen(" tabindex=\"0\"", "", 1);
    }
    out
}

fn pages(files: &[OutFile]) -> impl Iterator<Item = &OutFile> {
    files.iter().filter(|f| f.path.ends_with(".html"))
}

#[test]
fn every_element_with_words_of_its_own_carries_its_path_in_the_model() {
    let site = slice_site();
    let files = edit_build(&site).expect("the slice site builds for editing");
    for page in &site.pages {
        let file = files.iter().find(|f| f.path == format!("{}.html", page.slug)).expect("each page is written");
        let found = marked(&file.contents);
        let mut want = Vec::new();
        own_words(&page.body, &mut Vec::new(), &mut want);
        let (mut found_sorted, mut want_sorted) = (found.clone(), want.clone());
        found_sorted.sort();
        want_sorted.sort();
        assert_eq!(found_sorted, want_sorted, "{}: the marked elements are those with words of their own", page.slug);
        assert!(!found.is_empty(), "{}: the slice site has words to edit", page.slug);
        for path in &found {
            let el = at(&page.body, path);
            let text = el.text.as_deref().expect("a marked element has words");
            let html = webcraft_export::html::Syntax::Html.escape(text);
            let mark = format!("data-wce-path=\"{path}\" tabindex=\"0\"");
            let start = file.contents.find(&mark).unwrap_or_else(|| panic!("{path} has its tab stop beside it"));
            let after = &file.contents[start..];
            assert!(after[after.find('>').expect("the tag ends") + 1..].starts_with(&html), "{path}: the element shows the model's words");
        }
        assert!(file.contents.contains(&format!("data-wce-page=\"{}\"", page.slug)));
    }
}

#[test]
fn without_its_marks_an_edit_build_is_the_live_export() {
    let site = slice_site();
    let live = export(&site).expect("exports");
    let edit = edit_build(&site).expect("builds for editing");
    assert_eq!(edit.len(), live.len() + 2, "the live files and the two of the layer");
    for (e, l) in edit.iter().zip(&live) {
        assert_eq!(e.path, l.path, "the same files, in the same order");
        if e.path.ends_with(".html") {
            let slug = e.path.trim_end_matches(".html");
            assert_eq!(unmarked(&e.contents, slug), l.contents, "{}", e.path);
        } else {
            assert_eq!(e.contents, l.contents, "{}", e.path);
        }
    }
    let layer: Vec<(&str, &str)> = edit[live.len()..].iter().map(|f| (f.path.as_str(), f.contents.as_str())).collect();
    assert_eq!(layer, [("edit/edit.css", EDIT_CSS), ("edit/edit.js", EDIT_JS)]);
    for file in pages(&edit) {
        assert!(file.contents.contains("<script defer src=\"edit/edit.js\"></script>"), "{} links the layer", file.path);
    }
    for file in pages(&live) {
        assert!(!file.contents.contains("wce"), "{}: the live export says nothing of editing", file.path);
    }
}

#[test]
fn an_element_that_holds_elements_is_not_offered_and_hostile_words_stay_text() {
    let mut holder = Element::new(Tag::Div, "Holder").with_text("Before the link");
    holder.children.push(Element::new(Tag::P, "Inside").with_text("<b>inside</b> & \"quoted\""));
    let site = site(vec![page("index", "Home", vec![banner(Tag::Header, "Top", "<script>alert(1)</script>"), holder])]);
    let files = edit_build(&site).expect("builds");
    let index = &files.iter().find(|f| f.path == "index.html").expect("the page").contents;
    assert_eq!(marked(index), ["0/0", "1/0"], "the words in the header and in the paragraph; not the box that holds the paragraph");
    assert!(!index.contains("<script>alert"), "words are written as text");
}

#[test]
fn the_onion_profile_has_no_edit_build_since_the_layer_is_script() {
    let mut site: Site = slice_site();
    site.profile = Profile::Onion;
    match edit_build(&site) {
        Err(ExportError::Profile(finding)) => assert!(finding.what.contains("edit build"), "{}", finding.what),
        other => panic!("refused under the onion profile, not {other:?}"),
    }
}

#[test]
fn the_layer_sends_json_to_its_own_server_and_never_html() {
    assert!(EDIT_JS.contains("new URL(\"../\", script.src)"), "the server is found from the script's own address");
    assert!(EDIT_JS.contains("\"Content-Type\": \"application/json\""));
    for never in ["innerHTML", "outerHTML", "insertAdjacentHTML", "eval(", "new Function", "document.write"] {
        assert!(!EDIT_JS.contains(never), "the layer never uses {never}");
    }
    assert!(EDIT_CSS.contains("forced-colors: active"));
    for line in EDIT_CSS.lines().filter(|l| l.trim_start().starts_with('.')) {
        assert!(line.trim_start().starts_with(".wce-"), "every class is wce-: {line}");
    }
}
