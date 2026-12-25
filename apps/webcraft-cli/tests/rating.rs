//! `webcraft-cli rating`: how a site rates, in the words the editor's Problems area uses.

mod common;

use common::{fresh_folder, run};
use serde_json::Value;
use webcraft_model::file::to_json;
use webcraft_model::{Element, Href, Page, Site, Tag};

fn site_with(body: Vec<Element>) -> Site {
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: "Rated".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn written(name: &str, site: &Site) -> (std::path::PathBuf, std::path::PathBuf) {
    let folder = fresh_folder(name);
    let file = folder.join("site.webcraft");
    std::fs::write(&file, to_json(site).expect("saves")).expect("writes");
    (folder, file)
}

#[test]
fn it_prints_the_code_the_words_and_the_part_that_sets_the_digit() {
    let link = Element::new(Tag::A { href: Href::Page("index".into()) }, "Home link").with_text("Back to the start");
    let main = Element::new(Tag::Main, "Content").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Welcome"), link]);
    let (folder, file) = written("rating-text", &site_with(vec![main]));
    let out = run(&["rating".as_ref(), file.as_ref()]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).expect("text");
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("AS24: structure and colour contrast checked; works with no script at all"));
    assert_eq!(lines.next(), Some("This site rates AS24 because of the link \u{201c}Home link\u{201d} on Home."));
    assert_eq!(lines.next(), Some("Visitors' data: nobody gets any."));
    assert_eq!(lines.next(), None);
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn json_has_the_code_the_words_the_parts_and_each_pages_code() {
    let main = Element::new(Tag::Main, "Content").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Welcome")]);
    let (folder, file) = written("rating-json", &site_with(vec![main]));
    let out = run(&["rating".as_ref(), file.as_ref(), "--json".as_ref()]);
    let value: Value = serde_json::from_slice(&out.stdout).expect("json");
    assert_eq!(value["code"], "AS54");
    assert!(value["meaning"].as_str().is_some_and(|m| m.contains("keyboard and screen reader names checked")), "{value}");
    assert_eq!(value["pages"][0], serde_json::json!({"page": "index", "code": "AS54", "visitorsData": "nobody gets any"}));
    assert_eq!(value["parts"][0]["sets"], "accessibility");
    assert_eq!(value["visitorsData"], serde_json::json!({"sees": "nobody gets any", "said": "Visitors' data: nobody gets any.", "by": null}));
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_site_with_nothing_on_it_says_so_and_a_file_that_is_not_a_site_is_an_error() {
    let (folder, file) = written("rating-empty", &site_with(vec![]));
    let out = run(&["rating".as_ref(), file.as_ref(), "--json".as_ref()]);
    let value: Value = serde_json::from_slice(&out.stdout).expect("json");
    assert_eq!((value["code"].clone(), value["said"].as_str()), (Value::Null, Some("There is nothing on this site to rate yet.")));
    let bad = folder.join("bad.webcraft");
    std::fs::write(&bad, "{").expect("writes");
    let out = run(&["rating".as_ref(), bad.as_ref()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("webcraft-cli: "));
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}
