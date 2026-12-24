//! Undo and redo: exact round trips, the history limit, redo being cleared, and typing merges.

use webcraft_edit::{Command, Document, HISTORY_LIMIT};
use webcraft_model::{Breakpoint, Element, Page, Site, Tag};

fn site() -> Site {
    let home = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Main, "Content").with_children(vec![
            Element::new(Tag::Heading(1), "Title").with_text("Hello"),
            Element::new(Tag::Section, "Box").with_children(vec![Element::new(Tag::P, "Para").with_text("One")]),
            Element::new(Tag::P, "Last").with_text("Two"),
        ])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let about = Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![Element::new(Tag::Main, "Main")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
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
        name: "Test".into(),
        lang: "en".into(),
        pages: vec![home, about],
        breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

fn text_of_title(doc: &Document) -> Option<String> {
    doc.site().pages[0].body[0].children[0].text.clone()
}

fn set_text(text: &str, group: Option<u64>) -> Command {
    Command::SetText { path: vec![0, 0], text: Some(text.into()), group }
}

#[test]
fn undo_and_redo_round_trip_several_commands_exactly() {
    let mut doc = Document::new(site());
    let mut states = vec![doc.site().clone()];
    let commands = vec![
        Command::SetName { path: vec![0, 1], name: "Card".into(), group: None },
        Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::P, "New") },
        Command::Move { path: vec![0, 3], parent: vec![0, 2], index: 0 },
        Command::SetTag { path: vec![0, 2], tag: Tag::Article },
        Command::Duplicate { path: vec![0, 0] },
        Command::Delete { path: vec![0, 1] },
    ];
    for command in commands {
        doc.apply(command).unwrap();
        states.push(doc.site().clone());
    }
    for (expected, state) in states.iter().enumerate().take(states.len() - 1).rev() {
        assert!(doc.undo());
        assert_eq!(doc.site(), state, "undo step {expected}");
    }
    assert!(!doc.undo(), "nothing is left to undo");
    assert_eq!(doc.site(), &states[0]);
    for (expected, state) in states.iter().enumerate().skip(1) {
        assert!(doc.redo());
        assert_eq!(doc.site(), state, "redo step {expected}");
    }
    assert!(!doc.redo(), "nothing is left to redo");
}

#[test]
fn undo_and_redo_restore_the_page_and_the_selection() {
    let mut doc = Document::new(site());
    doc.select(Some(vec![0, 1])).unwrap();
    doc.apply(Command::Delete { path: vec![0, 1] }).unwrap();
    assert_eq!(doc.selection(), Some(&vec![0]));
    assert!(doc.undo());
    assert_eq!(doc.selection(), Some(&vec![0, 1]));
    assert!(doc.redo());
    assert_eq!(doc.selection(), Some(&vec![0]));
}

#[test]
fn undo_and_redo_set_dirty_and_raise_the_revision() {
    let mut doc = Document::new(site());
    doc.apply(Command::SetName { path: vec![0, 0], name: "Head".into(), group: None }).unwrap();
    doc.to_json().unwrap();
    doc.mark_saved();
    assert!(!doc.is_dirty());
    let revision = doc.revision();
    assert!(doc.undo());
    assert!(doc.is_dirty());
    assert_eq!(doc.revision(), revision + 1);
    assert!(doc.redo());
    assert_eq!(doc.revision(), revision + 2);
}

#[test]
fn undo_and_redo_report_false_when_nothing_happened() {
    let mut doc = Document::new(site());
    assert!(!doc.undo());
    assert!(!doc.redo());
    assert!(!doc.is_dirty());
    assert_eq!(doc.revision(), 0);
}

#[test]
fn history_stops_at_the_limit_and_drops_the_oldest() {
    assert_eq!(HISTORY_LIMIT, 200);
    let mut doc = Document::new(site());
    for n in 0..250 {
        doc.apply(Command::SetName { path: vec![0, 1], name: format!("n{n}"), group: None }).unwrap();
    }
    let mut undone = 0;
    while doc.undo() {
        undone += 1;
    }
    assert_eq!(undone, 200);
    // The oldest snapshot kept is the one from before command 50, which had the name "n49".
    assert_eq!(doc.site().pages[0].body[0].children[1].name, "n49");
}

#[test]
fn a_new_command_clears_redo() {
    let mut doc = Document::new(site());
    doc.apply(Command::SetTag { path: vec![0, 2], tag: Tag::Button }).unwrap();
    assert!(doc.undo());
    doc.apply(Command::SetTag { path: vec![0, 2], tag: Tag::Blockquote }).unwrap();
    assert!(!doc.redo());
}

#[test]
fn a_refused_command_does_not_clear_redo() {
    let mut doc = Document::new(site());
    doc.apply(Command::SetTag { path: vec![0, 2], tag: Tag::Button }).unwrap();
    assert!(doc.undo());
    assert!(doc.apply(Command::Delete { path: vec![9] }).is_err());
    assert!(doc.redo());
}

#[test]
fn typing_with_one_group_is_one_undo_step() {
    let mut doc = Document::new(site());
    doc.apply(set_text("H", Some(1))).unwrap();
    doc.apply(set_text("He", Some(1))).unwrap();
    doc.apply(set_text("Hel", Some(1))).unwrap();
    doc.apply(set_text("Hell", Some(1))).unwrap();
    assert!(doc.undo());
    assert_eq!(text_of_title(&doc).as_deref(), Some("Hello"));
    assert!(!doc.undo());
    assert!(doc.redo());
    assert_eq!(text_of_title(&doc).as_deref(), Some("Hell"));
}

#[test]
fn a_different_group_starts_a_new_undo_step() {
    let mut doc = Document::new(site());
    doc.apply(set_text("H", Some(1))).unwrap();
    doc.apply(set_text("He", Some(1))).unwrap();
    doc.apply(set_text("Hel", Some(2))).unwrap();
    assert!(doc.undo());
    assert_eq!(text_of_title(&doc).as_deref(), Some("He"));
    assert!(doc.undo());
    assert_eq!(text_of_title(&doc).as_deref(), Some("Hello"));
}

#[test]
fn typing_without_a_group_never_merges() {
    let mut doc = Document::new(site());
    doc.apply(set_text("H", None)).unwrap();
    doc.apply(set_text("He", None)).unwrap();
    assert!(doc.undo());
    assert_eq!(text_of_title(&doc).as_deref(), Some("H"));
    assert!(doc.undo());
    assert_eq!(text_of_title(&doc).as_deref(), Some("Hello"));
}

#[test]
fn a_merge_needs_the_same_path() {
    let mut doc = Document::new(site());
    doc.apply(set_text("H", Some(1))).unwrap();
    doc.apply(Command::SetText { path: vec![0, 2], text: Some("T".into()), group: Some(1) }).unwrap();
    assert!(doc.undo());
    assert_eq!(doc.site().pages[0].body[0].children[2].text.as_deref(), Some("Two"));
    assert_eq!(text_of_title(&doc).as_deref(), Some("H"));
    assert!(doc.undo());
    assert_eq!(text_of_title(&doc).as_deref(), Some("Hello"));
}

#[test]
fn a_merge_needs_the_same_kind_of_edit() {
    let mut doc = Document::new(site());
    doc.apply(set_text("H", Some(1))).unwrap();
    doc.apply(Command::SetName { path: vec![0, 0], name: "Head".into(), group: Some(1) }).unwrap();
    assert!(doc.undo());
    assert_eq!(doc.site().pages[0].body[0].children[0].name, "Title");
    assert_eq!(text_of_title(&doc).as_deref(), Some("H"));
    assert!(doc.undo());
    assert_eq!(text_of_title(&doc).as_deref(), Some("Hello"));
}

#[test]
fn a_command_in_between_breaks_the_merge() {
    let mut doc = Document::new(site());
    doc.apply(set_text("H", Some(1))).unwrap();
    doc.apply(Command::SetTag { path: vec![0, 2], tag: Tag::Button }).unwrap();
    doc.apply(set_text("He", Some(1))).unwrap();
    assert!(doc.undo());
    assert_eq!(text_of_title(&doc).as_deref(), Some("H"));
    assert!(doc.undo());
    assert_eq!(doc.site().pages[0].body[0].children[2].tag, Tag::P);
    assert!(doc.undo());
    assert_eq!(text_of_title(&doc).as_deref(), Some("Hello"));
}

#[test]
fn a_merged_edit_still_changes_the_site_and_the_revision() {
    let mut doc = Document::new(site());
    doc.apply(set_text("H", Some(1))).unwrap();
    let revision = doc.revision();
    doc.apply(set_text("He", Some(1))).unwrap();
    assert_eq!(doc.revision(), revision + 1);
    assert_eq!(text_of_title(&doc).as_deref(), Some("He"));
}

#[test]
fn can_undo_and_can_redo_say_what_undo_and_redo_would_do() {
    let mut doc = Document::new(site());
    assert!(!doc.can_undo() && !doc.can_redo());
    doc.apply(Command::SetName { path: vec![0, 0], name: "Head".into(), group: None }).unwrap();
    assert!(doc.can_undo() && !doc.can_redo());
    assert!(doc.undo());
    assert!(!doc.can_undo() && doc.can_redo());
}

fn drawing() -> Document {
    let mut doc = Document::new(site());
    // "Content" has three children; draw them in a column.
    let rects = (0..3).map(|i| webcraft_model::Rect { x: 0.0, y: f64::from(i) * 60.0, w: 100.0, h: 40.0 }).collect();
    doc.apply(Command::Unlayout { path: vec![0], rects }).unwrap();
    doc
}

fn rect_at(x: f64) -> webcraft_model::Rect {
    webcraft_model::Rect { x, y: 0.0, w: 100.0, h: 40.0 }
}

fn first_x(doc: &Document) -> f64 {
    doc.site().pages[0].body[0].children[0].drawn.as_ref().unwrap().x
}

#[test]
fn drawing_moves_with_one_group_are_one_undo_step() {
    let mut doc = drawing();
    for x in [1.0, 2.0, 3.0] {
        doc.apply(Command::SetDrawn { path: vec![0, 0], rect: rect_at(x), group: Some(7) }).unwrap();
    }
    assert_eq!(first_x(&doc), 3.0);
    assert!(doc.undo());
    assert_eq!(first_x(&doc), 0.0, "one undo takes the whole gesture back");
    assert!(doc.undo(), "the next step is the Unlayout");
    assert_eq!(doc.site().pages[0].body[0].layout, webcraft_model::Layout::Flow);
}

#[test]
fn drawing_moves_with_different_groups_are_separate_undo_steps() {
    let mut doc = drawing();
    for (x, group) in [(1.0, 1), (2.0, 2), (3.0, 3)] {
        doc.apply(Command::SetDrawn { path: vec![0, 0], rect: rect_at(x), group: Some(group) }).unwrap();
    }
    for want in [2.0, 1.0, 0.0] {
        assert!(doc.undo());
        assert_eq!(first_x(&doc), want);
    }
}

#[test]
fn drawing_moves_merge_only_on_the_same_element_and_without_other_commands_between() {
    let mut doc = drawing();
    doc.apply(Command::SetDrawn { path: vec![0, 0], rect: rect_at(1.0), group: Some(1) }).unwrap();
    doc.apply(Command::SetDrawn { path: vec![0, 1], rect: rect_at(1.0), group: Some(1) }).unwrap();
    doc.apply(Command::SetDrawn { path: vec![0, 0], rect: rect_at(2.0), group: Some(1) }).unwrap();
    assert!(doc.undo());
    assert_eq!(first_x(&doc), 1.0, "the second element's move came between, so this is its own step");
    let mut doc = drawing();
    doc.apply(Command::SetDrawn { path: vec![0, 0], rect: rect_at(1.0), group: None }).unwrap();
    doc.apply(Command::SetDrawn { path: vec![0, 0], rect: rect_at(2.0), group: None }).unwrap();
    assert!(doc.undo());
    assert_eq!(first_x(&doc), 1.0, "no group never merges");
}
