//! A reader's notes in the editor (WC-16c): File → Open Notes…, the Notes area by keyboard (roles, names, Accept, Dismiss,
//! focus moving on, announcements), pictures saved through `Files` and placed as one undo step, a handed-over site's
//! refusals, and the agents' tools `review_notes`, `accept_note` and `dismiss_note`.

mod common;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{Log, editor, focused_role, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};
use webcraft_edit::Document;
use webcraft_model::{Alt, Element, Page, ReviewMark, Role as Who, Site, Tag, Theme};
use webcraft_ui::{Answer, App, CommandRef, NotesFolder};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nthe picture";
const SITE_FILE: &str = "/site/chairs.webcraft";

fn marked(mut el: Element, mark: ReviewMark) -> Element {
    el.review = Some(mark);
    el
}

/// One page, "index": a blank, a question, a comment button, a slot on an image, a slot on a box.
fn site() -> Site {
    let main = Element::new(Tag::Main, "Page").with_children(vec![
        marked(
            Element::new(Tag::Heading(1), "Headline").with_text("Placeholder"),
            ReviewMark::Fill { id: "headline".into(), label: "Headline".into() },
        ),
        marked(Element::new(Tag::Div, "Question"), ReviewMark::Ask { id: "name".into(), question: "What do you call it?".into() }),
        marked(Element::new(Tag::Section, "Hero"), ReviewMark::Note { label: "Hero".into() }),
        marked(
            Element::new(Tag::Img { src: "old.png".into(), alt: Alt::Decorative }, "Cover"),
            ReviewMark::Slot { id: "cover".into(), label: "Cover picture".into(), ratio: None },
        ),
        marked(Element::new(Tag::Div, "Gallery"), ReviewMark::Slot { id: "gallery".into(), label: "Gallery picture".into(), ratio: None }),
    ]);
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
        name: "Chairs".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![main],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        theme: Theme::default(),
    }
}

fn snapshot(sent_at: &str, name: &str) -> Value {
    json!({
        "format": "webcraft-review-notes", "version": 1, "site": "chairs", "page": "index", "sentAt": sent_at, "name": name,
        "general": "", "fills": {}, "answers": {}, "notes": {}, "uploads": []
    })
}

fn data_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(bytes))
}

/// A reader's notes with a blank, an answer, a comment and a photo for the image slot.
fn notes() -> Value {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["fills"] = json!({"headline": "Pages you keep"});
    v["answers"] = json!({"name": "Chairs for all"});
    v["notes"] = json!({"Hero": "Make it bigger"});
    v["uploads"] = json!([{"name": "me.png", "note": "for the cover", "slot": "cover", "data": data_url(PNG)}]);
    v
}

/// The editor with the site open as `/site/chairs.webcraft` (or unsaved) and the notes files in the fake's file system.
fn open(site: Site, saved: bool, files: &[(&str, Value)]) -> (Harness<'static, App>, Rc<RefCell<Log>>) {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(Document::new(site), saved.then(|| PathBuf::from(SITE_FILE)));
    for (path, value) in files {
        log.borrow_mut().files.insert(PathBuf::from(path), value.to_string());
    }
    harness.run();
    (harness, log)
}

/// File → Open Notes… (the fifth item of File, after Open Site Folder…), answered with `paths`.
fn open_notes(harness: &mut Harness<'_, App>, log: &Rc<RefCell<Log>>, paths: &[&str]) {
    log.borrow_mut().answer("open_notes", Answer::Paths(paths.iter().map(PathBuf::from).collect()));
    press(harness, Key::F10);
    for _ in 0..5 {
        press(harness, Key::ArrowDown);
    }
    harness.get_by_role_and_label(Role::MenuItem, "Open Notes…");
    press(harness, Key::Enter);
    harness.run_steps(4);
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn text_of(harness: &Harness<'_, App>, path: &[usize]) -> Option<String> {
    let mut els = &harness.state().document().site().pages[0].body;
    let mut found = None;
    for index in path {
        let el = els.get(*index)?;
        found = Some(el);
        els = &el.children;
    }
    found.and_then(|e| e.text.clone())
}

fn tag_of(harness: &Harness<'_, App>, path: &[usize]) -> Tag {
    let mut els = &harness.state().document().site().pages[0].body;
    let mut found = None;
    for index in path {
        let el = &els[*index];
        found = Some(el);
        els = &el.children;
    }
    found.expect("an element").tag.clone()
}

/// The names of the notes in the list, in order.
fn rows(harness: &Harness<'_, App>) -> Vec<String> {
    harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .filter_map(|n| n.accesskit_node().label())
        .filter(|l| l.contains(": Blank:") || l.contains(": Answer:") || l.contains(": Comment:") || l.contains(": Photo:") || l.contains(": File:"))
        .collect()
}

/// The list is one widget; what has the keyboard is reported as its active note, a list item named with its kind and state.
fn list_has_the_keyboard(harness: &Harness<'_, App>) -> bool {
    focused_role(harness).is_some_and(|(role, name)| role == Role::ListBoxOption && name.starts_with("Home: "))
}

/// F6 to the Notes area's heading, then Tab into its list.
fn into_the_list(harness: &mut Harness<'_, App>) {
    for _ in 0..8 {
        press(harness, Key::F6);
        if focused_role(harness).is_some_and(|(role, name)| role == Role::Heading && name.starts_with("Notes")) {
            break;
        }
    }
    press(harness, Key::Tab);
    assert!(list_has_the_keyboard(harness), "Tab from the heading enters the list: {:?}", focused_role(harness));
}

#[test]
fn opening_notes_shows_the_area_with_a_count_and_one_row_per_note() {
    let (mut harness, log) = open(site(), true, &[("/n/ana.json", notes())]);
    assert!(harness.query_by_role_and_label(Role::Region, "Notes").is_none(), "the area is hidden until notes are opened");
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    assert_eq!(log.borrow().asks, ["open_notes"]);
    assert_eq!(status(&harness), "Opened 1 file of notes. 4 notes are waiting.");
    harness.get_by_role_and_label(Role::Region, "Notes");
    harness.get_by_role_and_label(Role::Heading, "Notes (4)");
    harness.get_by_role_and_label(Role::ListBox, "Notes");
    assert_eq!(
        rows(&harness),
        [
            "Home: Blank: Headline: Pages you keep (proposal)",
            "Home: Answer: What do you call it?: Chairs for all (to read, then dismiss)",
            "Home: Comment: Hero: Make it bigger (to read, then dismiss)",
            "Home: Photo: Cover: me.png, 19 bytes: for the cover (proposal)",
        ]
    );
    // Opening the same file again changes nothing: the newest of each reader and page is the one.
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    harness.get_by_role_and_label(Role::Heading, "Notes (4)");
}

#[test]
fn a_folder_of_mixed_files_skips_what_is_not_notes_and_says_so() {
    let (mut harness, log) = open(site(), true, &[("/n/a.json", notes()), ("/n/b.json", json!("not notes"))]);
    log.borrow_mut().files.insert(PathBuf::from("/n/c.json"), "{{{".to_owned());
    log.borrow_mut().notes_folders.insert(
        PathBuf::from("/n"),
        Ok(NotesFolder {
            files: ["/n/a.json", "/n/b.json", "/n/c.json"].map(PathBuf::from).to_vec(),
            skipped: vec!["readme.txt: isn't a .json file".to_owned()],
        }),
    );
    log.borrow_mut().answer("open_notes_folder", Answer::Path(PathBuf::from("/n")));
    press(&mut harness, Key::F10);
    for _ in 0..6 {
        press(&mut harness, Key::ArrowDown);
    }
    harness.get_by_role_and_label(Role::MenuItem, "Open Notes Folder…");
    press(&mut harness, Key::Enter);
    harness.run_steps(4);
    let said = status(&harness);
    assert!(said.starts_with("Opened 1 file of notes. 4 notes are waiting."), "{said}");
    assert!(said.contains("Skipped: readme.txt: isn't a .json file"), "{said}");
    assert!(said.contains("Skipped: b.json: The file isn't a WebCraft review notes file"), "{said}");
    assert!(said.contains("Skipped: c.json: The file isn't JSON"), "{said}");
}

#[test]
fn a_file_that_isnt_notes_is_refused_with_its_sentence_and_nothing_opens() {
    let (mut harness, log) = open(site(), true, &[("/n/x.json", json!({"hello": 1}))]);
    open_notes(&mut harness, &log, &["/n/x.json"]);
    let said = status(&harness);
    assert!(said.starts_with("No notes were opened."), "{said}");
    assert!(said.contains("x.json: The file isn't a WebCraft review notes file"), "{said}");
    assert!(harness.query_by_role_and_label(Role::Region, "Notes").is_none());
}

#[test]
fn the_area_says_when_no_notes_are_open() {
    let (mut harness, _log) = open(site(), true, &[]);
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.notes"));
    harness.run();
    harness.get_by_role_and_label(Role::Heading, "Notes (0)");
    harness.get_by_label("No notes open. File, Open Notes… reads the notes a reader sent or saved.");
}

#[test]
fn by_keyboard_a_note_is_accepted_and_the_next_one_gets_the_keyboard() {
    let (mut harness, log) = open(site(), true, &[("/n/ana.json", notes())]);
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    into_the_list(&mut harness);
    // Enter on the blank accepts it: the text changes and the status line (a live region) says so, and what is next.
    press(&mut harness, Key::Enter);
    assert_eq!(text_of(&harness, &[0, 0]).as_deref(), Some("Pages you keep"));
    assert_eq!(
        status(&harness),
        "Changed Headline to “Pages you keep”. Next: Home: Answer: What do you call it?: Chairs for all (to read, then dismiss)"
    );
    harness.get_by_role_and_label(Role::Heading, "Notes (3)");
    // The keyboard stays in the list, on the note that moved up.
    assert!(list_has_the_keyboard(&harness), "{:?}", focused_role(&harness));
    // Enter on an answer has nothing to apply; Delete puts it away.
    press(&mut harness, Key::Enter);
    assert_eq!(rows(&harness).len(), 3);
    press(&mut harness, Key::Delete);
    assert!(status(&harness).starts_with("Dismissed: Home: Answer: What do you call it?: Chairs for all"), "{}", status(&harness));
    assert!(status(&harness).ends_with("Next: Home: Comment: Hero: Make it bigger (to read, then dismiss)"), "{}", status(&harness));
    assert_eq!(rows(&harness).len(), 2);
    assert!(list_has_the_keyboard(&harness), "{:?}", focused_role(&harness));
    // Undo takes the blank back: it is open again.
    harness.state_mut().document_mut().undo();
    harness.run();
    assert_eq!(text_of(&harness, &[0, 0]).as_deref(), Some("Placeholder"));
    assert_eq!(rows(&harness).len(), 3, "the blank is open again; the answer stays dismissed");
}

#[test]
fn the_buttons_work_and_accept_is_off_for_a_note_with_nothing_to_apply() {
    let (mut harness, log) = open(site(), true, &[("/n/ana.json", notes())]);
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    into_the_list(&mut harness);
    press(&mut harness, Key::ArrowDown);
    assert!(harness.get_by_role_and_label(Role::Button, "Accept").accesskit_node().is_disabled(), "an answer can't be accepted");
    assert!(!harness.get_by_role_and_label(Role::Button, "Dismiss").accesskit_node().is_disabled());
    harness.get_by_role_and_label(Role::Button, "Dismiss").click();
    harness.run();
    assert_eq!(rows(&harness).len(), 3);
    // The pointer took the keyboard to the button; the list gets it back, on the next note.
    assert!(list_has_the_keyboard(&harness), "{:?}", focused_role(&harness));
    press(&mut harness, Key::ArrowUp);
    assert!(!harness.get_by_role_and_label(Role::Button, "Accept").accesskit_node().is_disabled());
    harness.get_by_role_and_label(Role::Button, "Accept").click();
    harness.run();
    assert_eq!(text_of(&harness, &[0, 0]).as_deref(), Some("Pages you keep"));
}

#[test]
fn choosing_a_note_selects_its_element() {
    let (mut harness, log) = open(site(), true, &[("/n/ana.json", notes())]);
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    into_the_list(&mut harness);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(harness.state().document().selection(), Some(&vec![0, 1]));
    press(&mut harness, Key::ArrowDown);
    assert_eq!(harness.state().document().selection(), Some(&vec![0, 2]), "the comment's section");
}

#[test]
fn accepting_a_photo_on_an_image_saves_the_file_and_places_it_in_one_undo_step() {
    let (mut harness, log) = open(site(), true, &[("/n/ana.json", notes())]);
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    into_the_list(&mut harness);
    for _ in 0..3 {
        press(&mut harness, Key::ArrowDown);
    }
    press(&mut harness, Key::Enter);
    let log = log.borrow();
    assert_eq!(log.images.len(), 1, "{:?}", status(&harness));
    let (dir, name, size) = &log.images[0];
    assert_eq!((dir, *size), (&PathBuf::from("/site"), PNG.len()));
    assert!(name.starts_with("images/cover-") && name.ends_with(".png"), "{name}");
    assert_eq!(tag_of(&harness, &[0, 3]), Tag::Img { src: name.clone(), alt: Alt::Text("Cover picture".into()) });
    assert!(status(&harness).starts_with(&format!("Showed the picture in Cover. Saved as {name}.")), "{}", status(&harness));
    // It is done now, so it is not listed again, even after the same notes are opened again.
    assert_eq!(rows(&harness).len(), 3);
    drop(log);
    harness.state_mut().document_mut().undo();
    harness.run();
    assert_eq!(tag_of(&harness, &[0, 3]), Tag::Img { src: "old.png".into(), alt: Alt::Decorative });
}

#[test]
fn accepting_a_photo_on_a_box_adds_an_image_as_its_first_child_and_a_taken_name_is_numbered() {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["uploads"] = json!([{"name": "me.png", "note": "n", "slot": "gallery", "data": data_url(PNG)}]);
    let (mut harness, log) = open(site(), true, &[("/n/g.json", v)]);
    // Whatever name the picture would get is already in the folder.
    open_notes(&mut harness, &log, &["/n/g.json"]);
    let first = harness.state_mut().control("review_notes", &json!({})).expect("lists");
    let id = first["notes"][0]["note_id"].as_str().expect("an id").to_owned();
    log.borrow_mut().taken.insert(format!("images/{}.png", saved_stem(&harness)));
    let done = harness.state_mut().control("accept_note", &json!({"note_id": id})).expect("accepts");
    harness.run();
    let saved = done["saved"].as_str().expect("saved").to_owned();
    assert!(saved.ends_with("-2.png"), "never over an existing file: {saved}");
    assert_eq!(tag_of(&harness, &[0, 4, 0]), Tag::Img { src: saved, alt: Alt::Text("Gallery picture".into()) });
    harness.state_mut().document_mut().undo();
    harness.run();
    assert!(harness.state().document().site().pages[0].body[0].children[4].children.is_empty());
}

/// The stem the notes' picture for the gallery would be saved under, as the fake's first save would show it.
fn saved_stem(harness: &Harness<'_, App>) -> String {
    let notes = {
        let mut open = webcraft_edit::notes::OpenNotes::new();
        let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
        v["uploads"] = json!([{"name": "me.png", "note": "n", "slot": "gallery", "data": data_url(PNG)}]);
        open.add(webcraft_edit::notes::read_snapshot(&v.to_string()).expect("good")).expect("room");
        open
    };
    let items = notes.items(harness.state().document().site());
    items[0].proposal.as_ref().and_then(|p| p.file()).map(|f| f.stem.clone()).expect("a stem")
}

#[test]
fn an_unsaved_site_has_no_folder_so_a_picture_is_refused_and_nothing_is_written() {
    let (mut harness, log) = open(site(), false, &[("/n/ana.json", notes())]);
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    into_the_list(&mut harness);
    for _ in 0..3 {
        press(&mut harness, Key::ArrowDown);
    }
    press(&mut harness, Key::Enter);
    assert!(log.borrow().images.is_empty());
    let said = status(&harness);
    assert!(said.starts_with("Save the site first, so it has a folder to keep the picture in."), "{said}");
    assert!(rows(&harness)[3].ends_with("(refused: Save the site first, so it has a folder to keep the picture in.)"), "{:?}", rows(&harness));
    assert_eq!(rows(&harness).len(), 4, "a refused note stays");
}

#[test]
fn a_file_that_cannot_be_saved_leaves_the_site_alone() {
    let (mut harness, log) = open(site(), true, &[("/n/ana.json", notes())]);
    log.borrow_mut().image_fails = Some("the disk is full".to_owned());
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    let before = harness.state().document().site().clone();
    let why = harness.state_mut().control("review_notes", &json!({})).expect("lists");
    let id = why["notes"][3]["note_id"].as_str().expect("an id").to_owned();
    let why = harness.state_mut().control("accept_note", &json!({"note_id": id})).unwrap_err();
    assert_eq!(why, "Couldn't save the file: the disk is full");
    assert_eq!(harness.state().document().site(), &before);
}

#[test]
fn a_handed_over_site_refuses_a_locked_fill_with_its_sentence_and_a_locked_slot_writes_no_file() {
    let mut s = site();
    s.handover = true;
    s.pages[0].body[0].children[0].role = Who::Locked;
    s.pages[0].body[0].children[3].role = Who::Locked;
    // A handed-over site opens in simple mode, whose File menu has fewer items; this test counts the full menu's, so it
    // turns simple mode off before the first frame.
    let (mut harness, log) = editor();
    harness.state_mut().open_document(Document::new(s), Some(PathBuf::from(SITE_FILE)));
    harness.state_mut().set_simple_mode(false);
    log.borrow_mut().files.insert(PathBuf::from("/n/ana.json"), notes().to_string());
    harness.run();
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    into_the_list(&mut harness);
    press(&mut harness, Key::Enter);
    let said = status(&harness);
    assert!(said.starts_with("The site wouldn't take that:") && said.contains("designer"), "{said}");
    assert_eq!(text_of(&harness, &[0, 0]).as_deref(), Some("Placeholder"));
    assert!(rows(&harness)[0].contains("(refused: The site wouldn't take that:"), "{:?}", rows(&harness));
    // The picture's slot is locked too: refused before anything is saved.
    for _ in 0..3 {
        press(&mut harness, Key::ArrowDown);
    }
    press(&mut harness, Key::Enter);
    assert!(log.borrow().images.is_empty(), "a refusal leaves no file behind");
    assert!(status(&harness).contains("The site wouldn't take that:"), "{}", status(&harness));
}

#[test]
fn a_video_is_saved_and_not_placed() {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    let mp4 = b"\0\0\0\x1cftypisom\0\0\0\0clip";
    v["uploads"] = json!([{"name": "clip.mp4", "note": "n", "slot": "gallery", "data": format!("data:video/mp4;base64,{}", STANDARD.encode(mp4))}]);
    let (mut harness, log) = open(site(), true, &[("/n/v.json", v)]);
    open_notes(&mut harness, &log, &["/n/v.json"]);
    let before = harness.state().document().site().clone();
    let list = harness.state_mut().control("review_notes", &json!({})).expect("lists");
    let id = list["notes"][0]["note_id"].as_str().expect("an id").to_owned();
    let done = harness.state_mut().control("accept_note", &json!({"note_id": id})).expect("accepts");
    assert!(done["saved"].as_str().is_some_and(|s| s.ends_with(".mp4")));
    assert!(done["said"].as_str().is_some_and(|s| s.contains("no video element")), "{done}");
    assert_eq!(harness.state().document().site(), &before, "nothing in the site changed");
    assert_eq!(log.borrow().images.len(), 1);
    let again = harness.state_mut().control("review_notes", &json!({})).expect("lists");
    assert_eq!(again["count"], 0, "it is not offered again this session");
}

#[test]
fn the_agents_tools_list_accept_and_dismiss_what_a_person_opened() {
    let (mut harness, log) = open(site(), true, &[("/n/ana.json", notes())]);
    // Nothing is open: the answer says a person opens notes, and no tool takes a path.
    let none = harness.state_mut().control("review_notes", &json!({})).expect("lists");
    assert_eq!((none["count"].clone(), none["notes"].clone()), (json!(0), json!([])));
    assert!(none["said"].as_str().is_some_and(|s| s.contains("A person opens them")), "{none}");
    assert!(harness.state_mut().control("review_notes", &json!({"path": "/n/ana.json"})).unwrap_err().contains("arguments"));
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    let list = harness.state_mut().control("review_notes", &json!({})).expect("lists");
    assert_eq!(list["count"], 4);
    let notes = list["notes"].as_array().expect("a list");
    let kinds: Vec<&str> = notes.iter().map(|n| n["kind"].as_str().expect("a kind")).collect();
    assert_eq!(kinds, ["blank", "answer", "comment", "photo"]);
    let blank = &notes[0];
    assert_eq!((blank["page"].clone(), blank["path"].clone(), blank["layer"].clone()), (json!("index"), json!([0, 0]), json!("Headline")));
    assert_eq!(
        (blank["words"].clone(), blank["has_proposal"].clone(), blank["state"].clone()),
        (json!("Pages you keep"), json!(true), json!("open"))
    );
    assert_eq!(blank["proposal"], "Change Headline to “Pages you keep”");
    assert_eq!(notes[1]["has_proposal"], false);
    assert_eq!(notes[3]["file"], json!({"name": "me.png", "size": 19, "kind": "png"}));
    let ids: Vec<String> = notes.iter().map(|n| n["note_id"].as_str().expect("an id").to_owned()).collect();
    // The ids are the same the next time.
    let again = harness.state_mut().control("review_notes", &json!({})).expect("lists");
    assert_eq!(again["notes"][0]["note_id"], ids[0].as_str());

    // Accept a blank: one undo step, said as the agent's.
    let done = harness.state_mut().control("accept_note", &json!({"note_id": ids[0]})).expect("accepts");
    harness.run();
    assert_eq!(done["said"], "An agent: Changed Headline to “Pages you keep”.");
    assert_eq!(text_of(&harness, &[0, 0]).as_deref(), Some("Pages you keep"));
    assert_eq!(status(&harness), "An agent: Changed Headline to “Pages you keep”.");
    // The same note again: it is done, so there is no such note open.
    assert_eq!(harness.state_mut().control("accept_note", &json!({"note_id": ids[0]})).unwrap_err(), "There is no such note open.");
    // A refused accept: an answer has nothing to apply.
    let refused = harness.state_mut().control("accept_note", &json!({"note_id": ids[1]})).unwrap_err();
    assert!(refused.starts_with("That note has nothing to apply"), "{refused}");
    // Dismiss it.
    let said = harness.state_mut().control("dismiss_note", &json!({"note_id": ids[1]})).expect("dismisses");
    assert!(said["said"].as_str().is_some_and(|s| s.starts_with("An agent: Dismissed: Home: Answer:")), "{said}");
    assert_eq!(harness.state_mut().control("review_notes", &json!({})).expect("lists")["count"], 2);
    assert!(harness.state_mut().control("dismiss_note", &json!({"note_id": "nope"})).unwrap_err().contains("no such note"));
    assert!(harness.state_mut().control("accept_note", &json!({})).unwrap_err().contains("arguments"));
    // One undo takes the agent's accept back.
    harness.state_mut().control("undo", &json!({})).expect("undoes");
    assert_eq!(text_of(&harness, &[0, 0]).as_deref(), Some("Placeholder"));
}

#[test]
fn the_tools_that_change_things_wait_while_the_person_has_a_dialog_open() {
    let (mut harness, log) = open(site(), true, &[("/n/ana.json", notes())]);
    open_notes(&mut harness, &log, &["/n/ana.json"]);
    let list = harness.state_mut().control("review_notes", &json!({})).expect("lists");
    let id = list["notes"][0]["note_id"].as_str().expect("an id").to_owned();
    // A question to the person is open (the File menu's Open… asks which file).
    log.borrow_mut().asks.clear();
    press(&mut harness, Key::F10);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    harness.run();
    assert!(harness.state().dialog_open());
    let why = harness.state_mut().control("accept_note", &json!({"note_id": id})).unwrap_err();
    assert!(why.contains("dialog open"), "{why}");
    assert_eq!(text_of(&harness, &[0, 0]).as_deref(), Some("Placeholder"));
}

/// A site that seals what its one form sends, with a blank for the client in the form's label.
fn sealing_site() -> Site {
    let mut site = site();
    let textarea = Element::new(Tag::Textarea { name: "msg".into(), required: true, id: None, placeholder: None, value: None, from: None }, "Tip");
    let label = marked(
        Element::new(Tag::Label { control: None }, "Label").with_text("Your tip"),
        ReviewMark::Fill { id: "ask".into(), label: "What the form asks".into() },
    )
    .with_children(vec![textarea]);
    let form = Element::new(Tag::Form { action: "/tip".into(), flow: Some("tip".into()) }, "Tip form")
        .with_children(vec![label, Element::new(Tag::Submit, "Send").with_text("Send")]);
    site.pages[0].body[0].children.push(form);
    site.backend = serde_json::from_value(json!({"flows": [{"id": "tip", "trigger": {"type": "form"}, "start": "seal", "nodes": [
        {"id": "seal", "kind": {"type": "seal", "to": "tips", "fields": [{"name": "msg", "kind": {"type": "longText", "max": 10000}, "required": true}]},
         "inputs": {"msg": {"node": "trigger", "output": "msg"}}}]}]}))
    .expect("a backend");
    site
}

#[test]
fn on_a_site_that_seals_an_agent_cant_accept_a_note_that_changes_a_form() {
    let mut v = snapshot("2026-12-11T10:00:00Z", "Ana");
    v["fills"] = json!({"ask": "Your full name and your tip"});
    let (mut harness, log) = open(sealing_site(), true, &[("/n/s.json", v)]);
    log.borrow_mut().answer("open_notes", Answer::Paths(vec![PathBuf::from("/n/s.json")]));
    let before = harness.state().document().site().clone();
    press(&mut harness, Key::F10);
    for _ in 0..5 {
        press(&mut harness, Key::ArrowDown);
    }
    press(&mut harness, Key::Enter);
    harness.run_steps(4);
    let listed = harness.state_mut().control("review_notes", &json!({})).expect("lists");
    let id = listed["notes"][0]["note_id"].as_str().expect("the blank's note").to_owned();
    assert_eq!(listed["notes"][0]["kind"], "blank");
    let why = harness.state_mut().control("accept_note", &json!({"note_id": id})).unwrap_err();
    assert!(why.contains("only the designer can do that"), "{why}");
    assert_eq!(harness.state().document().site(), &before);
}
