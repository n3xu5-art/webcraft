//! WC-17c in the editor: the "From another party" list in Insert → Widget… by keyboard, the confirmation (an alert dialog that
//! says what is sent and to whom before anything is added), Cancel and Escape changing nothing and returning the keyboard, Add
//! placing the video, Duplicate asking the same question, and Properties changing the fields. The accessibility check is on.

mod common;

use common::{editor, focused_role, has, press, tree_text};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_model::{Element, Tag, VideoHost, VideoLoad};
use webcraft_ui::{App, CommandRef};

/// The code a third-party entry carries in the catalogue now, so these tests follow a re-rating instead of repeating it.
fn code(id: &str) -> String {
    webcraft_catalogue::get(id).expect("the entry").rating().to_string()
}

const DIALOG: &str = "Add a video from another party";

fn editor_with_heading() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1100.0, 1700.0));
    let mut doc = Document::new(webcraft_ui::blank_site());
    doc.apply(Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::Heading(1), "Title").with_text("Welcome") }).unwrap();
    harness.state_mut().open_document(doc, None);
    harness.run();
    harness
}

fn open_widget_dialog(harness: &mut Harness<'_, App>) {
    press(harness, Key::F10);
    press(harness, Key::ArrowRight);
    press(harness, Key::ArrowRight);
    press(harness, Key::ArrowDown);
    for _ in 0..4 {
        press(harness, Key::ArrowUp);
        if focused_role(harness) == Some((Role::MenuItem, "Widget…".to_owned())) {
            break;
        }
    }
    press(harness, Key::Enter);
}

/// Opens the confirmation by keyboard: the widget list, Tab to the third-party list, Enter on its first row.
fn open_confirmation(harness: &mut Harness<'_, App>) {
    open_widget_dialog(harness);
    press(harness, Key::Tab);
    press(harness, Key::Enter);
}

fn says(harness: &Harness<'_, App>, text: &str) -> bool {
    harness.query_all_by_role(Role::Label).any(|n| n.accesskit_node().value().is_some_and(|v| v.contains(text)))
}

fn videos(harness: &Harness<'_, App>) -> usize {
    webcraft_model::third_party_count(harness.state().document().site())
}

fn type_in(harness: &mut Harness<'_, App>, label: &str, text: &str) {
    // Typing goes to the field that has the keyboard, so choose the field first, as a person would.
    harness.get_by_role_and_label(Role::TextInput, label).focus();
    harness.run();
    harness.get_by_role_and_label(Role::TextInput, label).type_text(text);
    harness.run();
}

fn click(harness: &mut Harness<'_, App>, role: Role, label: &str) {
    harness.get_by_role_and_label(role, label).click();
    harness.run();
}

#[test]
fn the_widget_dialog_has_a_group_of_its_own_for_third_party_features_with_their_codes_and_words() {
    let mut harness = editor_with_heading();
    open_widget_dialog(&mut harness);
    assert!(has(&harness, Role::Dialog, "Insert a widget"));
    assert!(harness.query_all_by_role(Role::Label).any(|n| n.accesskit_node().value().is_some_and(|v| v == "From another party")));
    let rows: Vec<String> = harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .filter(|l| l.starts_with("YouTube video"))
        .collect();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows[0].starts_with(&format!("YouTube video, poster first \u{2014} {}: ", code("youtube-poster-first"))),
        "poster first comes first: {}",
        rows[0]
    );
    assert!(rows[1].starts_with(&format!("YouTube video, plain player \u{2014} {}: ", code("youtube-player"))), "{}", rows[1]);
    assert!(rows[0].contains("contacts another origin at some point"), "the letters are in words too: {}", rows[0]);
    // Tab leaves the widgets for this list, and Enter on a row asks; it never inserts.
    press(&mut harness, Key::Tab);
    assert!(
        matches!(focused_role(&harness), Some((Role::ListBoxOption, name)) if name.starts_with("YouTube video, poster first")),
        "{:?}",
        focused_role(&harness)
    );
    press(&mut harness, Key::Enter);
    assert!(!has(&harness, Role::Dialog, "Insert a widget"));
    assert!(has(&harness, Role::AlertDialog, DIALOG));
    assert_eq!(videos(&harness), 0, "nothing was added by choosing it");
}

#[test]
fn the_confirmation_says_what_is_sent_and_to_whom_before_anything_is_added() {
    let mut harness = editor_with_heading();
    open_confirmation(&mut harness);
    assert!(has(&harness, Role::AlertDialog, DIALOG));
    for words in [
        "Provided by: YouTube",
        "www.youtube-nocookie.com: ",
        "fonts.gstatic.com: ",
        "IP address",
        "Your page stores nothing itself.",
        "rated ",
        "frame-src https://www.youtube-nocookie.com",
        "Nothing leaves your site until the reader presses Play here.",
    ] {
        assert!(says(&harness, words), "the confirmation doesn't say {words:?}");
    }
    assert!(says(&harness, &format!("{}: ", code("youtube-poster-first"))), "the rating in code and words");
    assert!(harness.query_all_by_role(Role::Link).any(|n| n.accesskit_node().label().is_some_and(|l| l.contains("https://www.youtube.com/t/terms"))));
    // The keyboard starts in the first field.
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Video address or id".to_owned())));
    // Nothing can be added until the fields say what it is.
    assert!(says(&harness, "Give the video's address, or its 11-character id."));
}

#[test]
fn escape_and_cancel_change_nothing_and_give_the_keyboard_back() {
    let mut harness = editor_with_heading();
    let before = harness.state().document().site().clone();
    open_confirmation(&mut harness);
    press(&mut harness, Key::Escape);
    assert!(!has(&harness, Role::AlertDialog, DIALOG));
    assert!(tree_text(&harness).contains("Cancelled."));
    assert_eq!(harness.state().document().site(), &before);
    assert_eq!(focused_role(&harness).map(|f| f.0), Some(Role::TreeItem), "{:?}", focused_role(&harness));
    open_confirmation(&mut harness);
    click(&mut harness, Role::Button, "Cancel");
    assert!(!has(&harness, Role::AlertDialog, DIALOG));
    assert_eq!(harness.state().document().site(), &before);
    assert_eq!(focused_role(&harness).map(|f| f.0), Some(Role::TreeItem));
}

#[test]
fn add_places_the_video_after_the_fields_are_read() {
    let mut harness = editor_with_heading();
    open_confirmation(&mut harness);
    type_in(&mut harness, "Video address or id", "https://www.youtube.com/watch?v=YbJOTdZBX1g&t=4");
    type_in(&mut harness, "Title", "A test video");
    type_in(&mut harness, "Poster: a picture in your site's folder, like images/poster.jpg (optional)", "images/poster.jpg");
    click(&mut harness, Role::Button, "Add");
    assert!(!has(&harness, Role::AlertDialog, DIALOG), "{}", tree_text(&harness));
    assert_eq!(videos(&harness), 1);
    let doc = harness.state().document();
    let path = doc.selection().expect("the video is selected").clone();
    let mut list = &doc.open_page().unwrap().body;
    let (last, parents) = path.split_last().unwrap();
    for index in parents {
        list = &list[*index].children;
    }
    assert_eq!(
        list[*last].tag,
        Tag::Video {
            host: VideoHost::YouTube,
            id: "YbJOTdZBX1g".into(),
            title: "A test video".into(),
            poster: Some("images/poster.jpg".into()),
            load: VideoLoad::PosterFirst
        }
    );
    assert!(tree_text(&harness).contains("Added: Video (YouTube)"), "{}", tree_text(&harness));
    assert_eq!(focused_role(&harness).map(|f| f.0), Some(Role::TreeItem));
}

#[test]
fn a_bad_address_title_or_poster_leaves_add_greyed_and_says_why() {
    let poster = "Poster: a picture in your site's folder, like images/poster.jpg (optional)";
    for (address, title, poster_text, why) in [
        ("https://example.com/watch?v=YbJOTdZBX1g", "Fine", "", "Give the video's address, or its 11-character id."),
        ("YbJOTdZBX1g", "", "", "needs a title"),
        ("YbJOTdZBX1g", "Fine", "../outside.jpg", "isn't a path inside the site's folder"),
        ("YbJOTdZBX1g", "Fine", "poster.gif", "isn't a .jpg, .jpeg, .png, .webp or .avif file"),
    ] {
        let mut harness = editor_with_heading();
        open_confirmation(&mut harness);
        type_in(&mut harness, "Video address or id", address);
        if !title.is_empty() {
            type_in(&mut harness, "Title", title);
        }
        if !poster_text.is_empty() {
            type_in(&mut harness, poster, poster_text);
        }
        assert!(says(&harness, why), "{address:?} {title:?} {poster_text:?}: {why}");
        assert!(harness.get_by_role_and_label(Role::Button, "Add").accesskit_node().is_disabled());
        assert_eq!(videos(&harness), 0);
    }
}

#[test]
fn duplicating_a_video_asks_the_same_question_and_properties_changes_its_fields() {
    let mut harness = editor_with_heading();
    let mut doc = harness.state().document().clone();
    let video = Element::new(
        Tag::Video { host: VideoHost::YouTube, id: "YbJOTdZBX1g".into(), title: "First".into(), poster: None, load: VideoLoad::Player },
        "Clip",
    );
    doc.apply(Command::AddThirdParty { parent: vec![0], index: 1, element: video, designer: true }).unwrap();
    doc.select(Some(vec![0, 1])).unwrap();
    harness.state_mut().open_document(doc, None);
    harness.run();
    // Properties lists its fields and the rating line says how old it is.
    assert!(says(&harness, "YouTube video: YbJOTdZBX1g"));
    assert!(says(&harness, "Title: First"));
    assert!(
        harness
            .query_all_by_role(Role::Label)
            .any(|n| n.accesskit_node().value().is_some_and(|v| v.contains(&code("youtube-player")) && v.contains("rated ")))
    );
    // Duplicate copies; for a video it asks.
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("element.duplicate"));
    harness.run();
    assert!(has(&harness, Role::AlertDialog, DIALOG), "Duplicate on a video asks");
    assert_eq!(videos(&harness), 1);
    click(&mut harness, Role::Button, "Add");
    assert_eq!(videos(&harness), 2);
    // Change the video… in Properties.
    click(&mut harness, Role::Button, "Change the video…");
    assert!(has(&harness, Role::AlertDialog, "Change a video from another party"));
    type_in(&mut harness, "Title", " changed");
    click(&mut harness, Role::Button, "Change");
    let doc = harness.state().document();
    let selected = doc.selection().unwrap().clone();
    let mut list = &doc.open_page().unwrap().body;
    let (last, parents) = selected.split_last().unwrap();
    for index in parents {
        list = &list[*index].children;
    }
    assert!(matches!(&list[*last].tag, Tag::Video { title, .. } if title.ends_with("changed")), "{:?}", list[*last].tag);
    assert_eq!(videos(&harness), 2);
}

#[test]
fn an_agent_is_refused_every_road_to_a_video_with_the_one_sentence() {
    let mut harness = editor_with_heading();
    let element = serde_json::to_value(Element::new(
        Tag::Video { host: VideoHost::YouTube, id: "YbJOTdZBX1g".into(), title: "T".into(), poster: None, load: VideoLoad::Player },
        "Clip",
    ))
    .unwrap();
    let before = harness.state().document().site().clone();
    for command in [
        serde_json::json!({"command": "add", "parent": [0], "index": 0, "element": element}),
        serde_json::json!({"command": "addThirdParty", "parent": [0], "index": 0, "element": element, "designer": true}),
    ] {
        let why = harness.state_mut().control("apply", &serde_json::json!({"commands": [command]})).expect_err("refused");
        assert!(why.contains("Third-party features are added in WebCraft's window"), "{why}");
        assert_eq!(harness.state().document().site(), &before);
    }
}
