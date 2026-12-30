//! WC-17b, the agents' side: `list_widgets`, `insert_widget` and `site_rating` answer in the window's words, place a
//! widget through the same `Command::Add` the document judges, and never place what brings another party in.

mod common;

use common::editor;
use egui_kittest::Harness;
use serde_json::{Value, json};
use webcraft_edit::{Command, Document};
use webcraft_model::{Element, Page, Role, Tag};
use webcraft_ui::{App, TOOLS};

fn open_with(site: webcraft_model::Site) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    harness
}

fn open() -> Harness<'static, App> {
    let mut doc = Document::new(webcraft_ui::blank_site());
    doc.apply(Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::Heading(1), "Title").with_text("Welcome") }).unwrap();
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(doc, None);
    harness.run();
    harness
}

fn call(harness: &mut Harness<'_, App>, tool: &str, args: Value) -> Result<Value, String> {
    let answer = harness.state_mut().control(tool, &args);
    harness.run();
    answer
}

fn ok(harness: &mut Harness<'_, App>, tool: &str, args: Value) -> Value {
    call(harness, tool, args).unwrap_or_else(|why| panic!("{tool} was refused: {why}"))
}

fn ids(listed: &Value) -> Vec<String> {
    listed["widgets"].as_array().expect("a list").iter().map(|w| w["id"].as_str().expect("an id").to_owned()).collect()
}

#[test]
fn the_three_tools_are_among_the_windows_tools() {
    for tool in ["list_widgets", "insert_widget", "site_rating"] {
        assert!(TOOLS.contains(&tool), "{tool}");
    }
}

#[test]
fn list_widgets_gives_each_widgets_code_words_and_day_and_min_keeps_those_at_or_above_it() {
    let mut harness = open();
    let all = ok(&mut harness, "list_widgets", json!({}));
    let every: Vec<&str> = webcraft_catalogue::widgets().map(|w| w.entry.id.as_str()).collect();
    assert_eq!(ids(&all), every);
    let nav = &all["widgets"][every.iter().position(|id| *id == "navigation-bar").expect("it is there")];
    assert_eq!(nav["name"], "Navigation bar");
    assert_eq!(nav["code"], "AS54");
    assert_eq!(
        nav["meaning"], "keyboard and screen reader names checked, and the extra checks of WCAG 2.2; works with no script at all",
        "the same words the window shows"
    );
    assert!(nav["rated"].as_str().is_some_and(|d| d.len() == 10 && d.starts_with("20")), "{nav}");
    // What a part protects is said in words beside its rating, and only for the parts that take a secret.
    assert!(nav.get("protection").is_none(), "{nav}");
    let signs = all["widgets"].as_array().and_then(|w| w.iter().find(|w| w["id"] == "sign-in")).expect("the sign-in part");
    assert!(signs["protection"][1].as_str().is_some_and(|p| p.starts_with("Doesn't protect: ")), "{signs}");
    // The ladder: a part that signs people in keeps a cookie, so it is at S2, and every other widget rates AS54 today; AS35 asks for a digit the
    // ladder doesn't have.
    let every = &every[..];
    let plain = &["audio-playlist", "canary", "card", "contact-form", "navigation-bar", "questions", "sealed", "sealed-keys"][..];
    for (min, want) in
        [("AS00", every), ("AS52", every), ("AS34", plain), ("AS35", &[][..]), ("AS44", plain), ("AS54", plain), ("AS4X", every), ("ASX4", plain)]
    {
        let got = match call(&mut harness, "list_widgets", json!({"min": min})) {
            Ok(listed) => ids(&listed),
            Err(why) => {
                assert_eq!(min, "AS35", "{why}");
                continue;
            }
        };
        assert_eq!(got, want, "min {min}");
    }
    for bad in ["", "AS", "AS3", "AS55", "AS64", "as32", "AS32-J", "IP54", "AS343"] {
        let why = call(&mut harness, "list_widgets", json!({"min": bad})).unwrap_err();
        assert!(why.contains("min is a code of two digits"), "{bad:?}: {why}");
    }
}

#[test]
fn x_is_below_every_digit_for_min() {
    // No widget is unrated today, so an `X` floor asks nothing and a digit floor is met only by a rated one: the rule is
    // `Rating::at_least`'s, tested there; here, that asking for nothing on an axis keeps every widget.
    let mut harness = open();
    assert_eq!(ids(&ok(&mut harness, "list_widgets", json!({"min": "ASXX"}))).len(), webcraft_catalogue::widgets().count());
}

#[test]
fn insert_widget_places_it_selects_it_says_so_and_is_one_undo_step() {
    let mut harness = open();
    let revision = harness.state().document().revision();
    let placed = ok(&mut harness, "insert_widget", json!({"id": "questions"}));
    assert_eq!(placed["changed"], true);
    assert_eq!(placed["code"], "AS54");
    assert!(placed["said"].as_str().is_some_and(|s| s.starts_with("An agent: Added: Questions")), "{placed}");
    let path: Vec<usize> = serde_json::from_value(placed["path"].clone()).expect("a path");
    assert_eq!(harness.state().document().selection(), Some(&path));
    let el = &harness.state().document().open_page().unwrap().body[path[0]];
    let el = path.iter().skip(1).fold(el, |el, i| &el.children[*i]);
    assert_eq!(el.entry.as_ref().map(|e| e.id.as_str()), Some("questions"));
    assert_eq!(el.tag, Tag::Section);
    assert!(harness.state().document().revision() > revision);
    // One undo step, as for any command.
    assert_eq!(ok(&mut harness, "undo", json!({}))["changed"], true);
    assert!(harness.state().document().open_page().unwrap().body[0].children.iter().all(|e| e.entry.is_none()));
    // And it rates as what it was rated.
    ok(&mut harness, "redo", json!({}));
    let rated = ok(&mut harness, "site_rating", json!({}));
    // The widget rates AS54, as the page's plain elements do, so the site's code is AS54.
    assert!(rated["said"].as_str().is_some_and(|s| s.starts_with("This site rates AS54")), "{rated}");
    assert_eq!(rated["code"], "AS54");
}

#[test]
fn insert_widget_goes_after_the_element_at_path_or_inside_it_when_it_cannot_go_after() {
    let mut harness = open();
    let placed = ok(&mut harness, "insert_widget", json!({"id": "navigation-bar", "path": [0, 0]}));
    assert_eq!(placed["path"], json!([0, 1]), "after the heading, inside the main");
    // A paragraph holds only words and links: a widget can't go inside one, and after it is the main's list.
    let mut doc = Document::new(webcraft_ui::blank_site());
    doc.apply(Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::P, "Para").with_text("Words") }).unwrap();
    let mut harness = open_with(doc.site().clone());
    let placed = ok(&mut harness, "insert_widget", json!({"id": "card", "path": [0, 0]}));
    assert_eq!(placed["path"], json!([0, 1]));
}

#[test]
fn insert_widget_is_refused_with_a_sentence_for_what_is_not_a_widget_or_not_there() {
    let mut harness = open();
    let before = harness.state().document().revision();
    for (args, says) in [
        (json!({"id": "no-such-widget"}), "no catalogue entry called"),
        (json!({"id": "paragraph"}), "is an element, not a widget"),
        (json!({"id": "card", "path": [9, 9]}), "There is no element at"),
        (json!({"id": "card", "unknown": 1}), "arguments"),
        (json!({}), "arguments"),
    ] {
        let why = call(&mut harness, "insert_widget", args.clone()).unwrap_err();
        assert!(why.contains(says), "{args}: {why}");
    }
    assert_eq!(harness.state().document().revision(), before, "nothing changed");
}

#[test]
fn a_part_the_designer_locked_refuses_a_widget_with_the_documents_own_sentence() {
    let mut locked = Element::new(Tag::Header, "Banner").with_children(vec![Element::new(Tag::Heading(1), "Shop name").with_text("The Daily Bean")]);
    locked.role = Role::Locked;
    let mut site = webcraft_ui::blank_site();
    site.pages = vec![Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![locked, Element::new(Tag::Main, "Main")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
    site.handover = true;
    site.designer = Some("Nova".into());
    let mut harness = open_with(site);
    let before = harness.state().document().revision();
    let why = call(&mut harness, "insert_widget", json!({"id": "card", "path": [0, 0]})).unwrap_err();
    assert!(why.contains("locked") || why.contains("designer"), "{why}");
    assert_eq!(harness.state().document().revision(), before);
    // Where nothing is locked it goes in, handed over or not.
    ok(&mut harness, "insert_widget", json!({"id": "card", "path": [1]}));
}

#[test]
fn insert_widget_waits_while_the_person_has_a_dialog_open() {
    let mut harness = open();
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &webcraft_ui::CommandRef::new("insert.widget"));
    harness.run();
    let why = call(&mut harness, "insert_widget", json!({"id": "card"})).unwrap_err();
    assert!(why.contains("dialog open"), "{why}");
    // Reading is allowed meanwhile.
    ok(&mut harness, "list_widgets", json!({}));
    ok(&mut harness, "site_rating", json!({}));
}

#[test]
fn site_rating_says_the_code_the_words_the_part_that_sets_each_digit_and_each_pages_code() {
    let mut harness = open();
    let rated = ok(&mut harness, "site_rating", json!({}));
    assert_eq!(rated["code"], "AS54");
    assert!(rated["meaning"].as_str().is_some_and(|m| m.starts_with("keyboard and screen reader names checked")), "{rated}");
    assert!(rated["said"].as_str().is_some_and(|s| s.starts_with("This site rates AS54 because of ")), "{rated}");
    assert_eq!(rated["pages"], json!([{"page": "index", "code": "AS54"}]));
    // A link holds it at A2, and the part says which.
    ok(
        &mut harness,
        "apply",
        json!({"commands": [{"command": "add", "parent": [0], "index": 1, "element": serde_json::to_value(
        Element::new(Tag::A { href: webcraft_model::Href::Page("index".into()) }, "Home link").with_text("Back to the start")).unwrap()}]}),
    );
    let rated = ok(&mut harness, "site_rating", json!({}));
    assert_eq!(rated["code"], "AS24");
    assert_eq!(rated["parts"][0]["sets"], "accessibility");
    assert_eq!(rated["parts"][0]["path"], json!([0, 1]));
    assert_eq!(rated["parts"][0]["name"], "Home link");
    assert!(rated["said"].as_str().is_some_and(|s| s.contains("the link \u{201c}Home link\u{201d} on Home")), "{rated}");
    // An empty site has nothing to rate, and says so instead of a code.
    let mut empty = webcraft_ui::blank_site();
    empty.pages[0].body.clear();
    let mut harness = open_with(empty);
    let rated = ok(&mut harness, "site_rating", json!({}));
    assert_eq!(rated["code"], Value::Null);
    assert_eq!(rated["said"], "There is nothing on this site to rate yet.");
}
