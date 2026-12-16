//! What an agent's tool call does in the open window (WC-11b): each tool through `App::control` on
//! the slice site, in the editor's own harness. The tools act through the same document the menus
//! use, so what an agent sees and does is what the person sees and can undo.

mod common;

use common::slice::slice_site;
use common::{editor, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};
use webcraft_edit::{Command, Document};
use webcraft_model::{Element, Tag};
use webcraft_ui::{App, MAX_COMMANDS, TOOLS};

/// The slice site (Home and About) in the editor, nothing selected.
fn open() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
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

fn command(c: &Command) -> Value {
    serde_json::to_value(c).expect("a command is JSON")
}

fn add_box(index: usize, name: &str) -> Command {
    Command::Add { parent: vec![1], index, element: Element::new(Tag::Div, name) }
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

const INTRO: [usize; 2] = [1, 1];

#[test]
fn outline_lists_the_pages_the_open_page_and_every_element_with_its_path() {
    let mut harness = open();
    let outline = ok(&mut harness, "outline", json!({}));
    assert_eq!(outline["site"]["lang"], "en");
    let slugs: Vec<&str> = outline["pages"].as_array().unwrap().iter().map(|p| p["slug"].as_str().unwrap()).collect();
    assert_eq!(slugs, ["index", "about"]);
    assert_eq!(outline["openPage"], 0);
    assert_eq!(outline["selection"], Value::Null);
    let top: Vec<(&str, &str)> =
        outline["elements"].as_array().unwrap().iter().map(|e| (e["tag"].as_str().unwrap(), e["name"].as_str().unwrap())).collect();
    assert_eq!(top[0], ("header", "Site header"));
    assert_eq!(top[1].0, "main");
    let main = &outline["elements"][1];
    let title = &main["children"][0];
    assert_eq!(title["path"], json!([1, 0]));
    assert_eq!(title["tag"], "h1");
    assert_eq!(title["text"], "Plain files you own", "the text, as an excerpt");
    assert_eq!(main["children"][1]["path"], json!(INTRO));
    assert_eq!(outline["truncated"], false);

    // Another page, without moving the person's view.
    let about = ok(&mut harness, "outline", json!({"page": 1}));
    assert_eq!(about["page"], 1);
    assert_eq!(about["openPage"], 0);
    assert_eq!(harness.state().document().page(), 0);
    assert!(call(&mut harness, "outline", json!({"page": 9})).unwrap_err().contains("no page number 9"));
}

#[test]
fn outline_cuts_an_excerpt_of_long_text() {
    let mut harness = open();
    let long = "word ".repeat(200);
    ok(&mut harness, "apply", json!({"commands": [command(&Command::SetText { path: INTRO.to_vec(), text: Some(long.clone()), group: None })]}));
    let outline = ok(&mut harness, "outline", json!({}));
    let text = outline["elements"][1]["children"][1]["text"].as_str().unwrap();
    assert!(text.chars().count() < long.len() / 4, "an excerpt, not the whole text: {} characters", text.chars().count());
}

#[test]
fn get_element_is_the_models_json() {
    let mut harness = open();
    let got = ok(&mut harness, "get_element", json!({"path": INTRO}));
    let want = serde_json::to_value(&harness.state().document().site().pages[0].body[1].children[1]).unwrap();
    assert_eq!(got, want);
    assert_eq!(got["name"], "Intro");
    let other = ok(&mut harness, "get_element", json!({"page": 1, "path": [0]}));
    assert_eq!(other, serde_json::to_value(&harness.state().document().site().pages[1].body[0]).unwrap());
    assert!(call(&mut harness, "get_element", json!({"path": [7, 7]})).unwrap_err().contains("no element at [7, 7]"));
    assert!(call(&mut harness, "get_element", json!({})).is_err(), "a path is required");
}

/// WC-24d: an agent's sign-in commands are said as the Backend area says them, not by one generic sentence.
#[test]
fn an_agents_sign_in_commands_are_said_in_the_words_the_editor_uses() {
    let mut harness = open();
    let provider = webcraft_model::Provider { id: "n3xu5".into(), kind: webcraft_model::ProviderKind::N3xu5, label: "Sign in with n3xu5".into() };
    let commands = [
        Command::AddProvider { provider },
        Command::AddRole { name: "editor".into() },
        Command::SetPageAccess { index: 1, access: webcraft_model::Access::Role { name: "editor".into() } },
    ];
    ok(&mut harness, "apply", json!({"commands": commands.iter().map(command).collect::<Vec<_>>()}));
    assert_eq!(status(&harness), "An agent: Added the provider n3xu5; Added the role editor; The page About is now for people with the role editor");
}

#[test]
fn apply_changes_the_document_as_one_undo_step_per_command_and_says_an_agent_did() {
    let mut harness = open();
    let before = harness.state().document().site().clone();
    let commands = [add_box(2, "Box"), Command::SetName { path: vec![1, 2], name: "Panel".into(), group: None }];
    let result = ok(&mut harness, "apply", json!({"commands": commands.iter().map(command).collect::<Vec<_>>()}));
    assert_eq!(result["applied"], 2);

    // The same commands, sent straight to a document: one judge, one answer.
    let mut direct = Document::new(slice_site());
    for c in commands.clone() {
        direct.apply(c).unwrap();
    }
    assert_eq!(harness.state().document().site(), direct.site());
    assert_eq!(harness.state().document().selection(), direct.selection());
    assert!(harness.state().is_edited());
    assert_eq!(status(&harness), "An agent: Added: Box (after Intro); Renamed Box to Panel");

    // Two commands, two undo steps, as the editor makes them.
    assert_eq!(ok(&mut harness, "undo", json!({}))["changed"], true);
    assert_eq!(harness.state().document().site().pages[0].body[1].children[2].name, "Box");
    assert_eq!(status(&harness), "An agent: Undone.");
    assert_eq!(ok(&mut harness, "undo", json!({}))["changed"], true);
    assert_eq!(harness.state().document().site(), &before);
    assert_eq!(ok(&mut harness, "undo", json!({}))["changed"], false, "nothing left to undo");
    assert_eq!(status(&harness), "An agent: Nothing to undo.");
    assert_eq!(ok(&mut harness, "redo", json!({}))["changed"], true);
    assert_eq!(status(&harness), "An agent: Redone.");
    assert_eq!(harness.state().document().site().pages[0].body[1].children[2].name, "Box");
}

#[test]
fn a_single_change_is_said_the_way_the_insert_menu_says_it() {
    let mut harness = open();
    ok(&mut harness, "apply", json!({"commands": [command(&add_box(2, "Box"))]}));
    assert_eq!(status(&harness), "An agent: Added: Box (after Intro)");
    // What an agent did is in the live region the person hears.
    harness.get_by_role_and_label(Role::Status, "An agent: Added: Box (after Intro)");
}

#[test]
fn a_refused_command_changes_nothing_and_says_why() {
    let mut harness = open();
    let before = harness.state().document().clone();
    let good = add_box(2, "Box");
    let bad = Command::Delete { path: vec![9, 9] };
    let why = call(&mut harness, "apply", json!({"commands": [command(&good), command(&bad)]})).unwrap_err();
    assert!(why.contains("Command 1 (delete) was refused:"), "{why}");
    assert!(why.contains("there is no element at [9, 9]"), "the document's own sentence: {why}");
    assert!(why.ends_with("nothing was changed."), "{why}");
    assert_eq!(harness.state().document().site(), before.site(), "the first command was put back");
    assert_eq!(harness.state().document().revision(), before.revision());
    assert!(!harness.state().document().can_undo(), "and left no undo step");
    assert!(!harness.state().is_edited());
    assert!(status(&harness).starts_with("An agent: Couldn't change the page:"), "{}", status(&harness));
}

#[test]
fn a_command_the_document_refuses_for_its_content_rules_is_refused_whole() {
    let mut harness = open();
    let before = harness.state().document().site().clone();
    // A list item goes only in a list: the same rule that greys out Insert → List item.
    let item = Command::Add { parent: vec![1], index: 0, element: Element::new(Tag::Li, "Item") };
    let why = call(&mut harness, "apply", json!({"commands": [command(&item)]})).unwrap_err();
    assert!(why.contains("was refused"), "{why}");
    assert_eq!(harness.state().document().site(), &before);
}

#[test]
fn apply_refuses_what_is_not_a_list_of_commands() {
    let mut harness = open();
    for args in [
        json!({}),
        json!({"commands": []}),
        json!({"commands": "delete"}),
        json!({"commands": [{"command": "format the disk"}]}),
        json!({"commands": [{"command": "delete"}]}),
        json!({"commands": [{"command": "delete", "path": [-1]}]}),
        json!({"commands": [], "extra": true}),
    ] {
        let why = call(&mut harness, "apply", args.clone()).unwrap_err();
        assert!(!why.is_empty(), "{args}");
        assert!(!harness.state().is_edited(), "{args} changed something");
    }
    let many: Vec<Value> = (0..=MAX_COMMANDS).map(|_| command(&Command::Delete { path: vec![0] })).collect();
    let why = call(&mut harness, "apply", json!({"commands": many})).unwrap_err();
    assert!(why.contains("At most 500 commands"), "{why}");
    assert!(!harness.state().is_edited());
}

#[test]
fn select_moves_the_selection_and_the_page_so_the_person_sees_it() {
    let mut harness = open();
    let said = ok(&mut harness, "select", json!({"path": INTRO}));
    assert_eq!(said["selection"], json!(INTRO));
    assert_eq!(harness.state().document().selection(), Some(&INTRO.to_vec()));
    assert_eq!(status(&harness), "An agent: Selected: paragraph, Intro");

    // Another page, then an element on it.
    ok(&mut harness, "select", json!({"page": 1, "path": [0]}));
    assert_eq!(harness.state().document().page(), 1);
    assert_eq!(harness.state().document().selection(), Some(&vec![0]));

    // Nothing at all clears the selection.
    ok(&mut harness, "select", json!({}));
    assert_eq!(harness.state().document().selection(), None);
    assert_eq!(status(&harness), "An agent: Nothing selected.");

    let why = call(&mut harness, "select", json!({"path": [8, 8]})).unwrap_err();
    assert!(why.contains("Couldn't select that:"), "{why}");
    assert!(call(&mut harness, "select", json!({"page": 5})).unwrap_err().contains("no page number 5"));
}

#[test]
fn what_an_agent_selects_is_in_the_layer_tree_the_person_sees() {
    let mut harness = open();
    ok(&mut harness, "select", json!({"path": INTRO}));
    let row = harness
        .query_all_by_role(Role::TreeItem)
        .find(|n| n.accesskit_node().label().is_some_and(|l| l.contains("Intro")))
        .expect("the layer tree lists Intro");
    assert_eq!(row.accesskit_node().is_selected(), Some(true), "and shows it selected");
}

#[test]
fn fits_matches_what_the_insert_menu_offers() {
    let mut harness = open();
    ok(&mut harness, "select", json!({"path": INTRO}));
    let fits = ok(&mut harness, "fits", json!({}));
    assert_eq!(fits["selection"], json!(INTRO));
    let insert = fits["insert"].as_array().unwrap();
    let find = |name: &str| insert.iter().find(|c| c["name"] == name).unwrap_or_else(|| panic!("no {name}")).clone();
    assert_eq!(find("Box")["fits"], true);
    assert_eq!(find("Box")["place"], "after");
    assert_eq!(find("List item")["fits"], false);
    assert!(find("List item")["why"].as_str().is_some_and(|w| !w.is_empty()), "the document says why");

    // The menu the person opens says the same, item by item.
    for choice in insert {
        let name = choice["name"].as_str().unwrap();
        assert_eq!(common::insert_item_enabled(&mut harness, name), choice["fits"].as_bool().unwrap(), "Insert → {name}");
    }

    // The element commands and the tags.
    let element: Vec<(&str, bool)> =
        fits["element"].as_array().unwrap().iter().map(|c| (c["name"].as_str().unwrap(), c["fits"].as_bool().unwrap())).collect();
    assert_eq!(element[0], ("Delete", true));
    assert_eq!(element.len(), 6);
    assert!(fits["tag"].as_array().unwrap().iter().any(|c| c["tag"] == "h2" && c["fits"] == true));

    // Another element, without selecting it.
    let list = ok(&mut harness, "fits", json!({"path": [0]}));
    assert_eq!(list["selection"], json!([0]));
    assert_eq!(harness.state().document().selection(), Some(&INTRO.to_vec()), "the selection stayed");
    assert!(call(&mut harness, "fits", json!({"path": [5, 5]})).unwrap_err().contains("no element at"));
}

#[test]
fn fits_with_nothing_selected_offers_the_end_of_the_page() {
    let mut harness = open();
    let fits = ok(&mut harness, "fits", json!({}));
    assert_eq!(fits["selection"], Value::Null);
    assert_eq!(fits["element"], json!([]));
    assert_eq!(fits["tag"], json!([]));
    let insert = fits["insert"].as_array().unwrap();
    let found = insert.iter().find(|c| c["name"] == "Box").unwrap();
    assert_eq!((found["fits"].clone(), found["place"].clone()), (json!(true), json!("end")));
}

#[test]
fn check_lists_what_the_problems_area_lists_with_paths() {
    let mut harness = open();
    // A paragraph with unreadable colours and a page without main give two sorts of problem.
    let pale = {
        let mut p = Element::new(Tag::P, "Pale").with_text("Hard to read");
        p.style.background = Some(webcraft_model::Paint::Colour(webcraft_model::Colour::rgb(0xcc, 0xcc, 0xcc)));
        p.style.color = Some(webcraft_model::Paint::Colour(webcraft_model::Colour::WHITE));
        p
    };
    ok(&mut harness, "apply", json!({"commands": [command(&Command::Add { parent: vec![1], index: 0, element: pale })]}));
    let checked = ok(&mut harness, "check", json!({}));
    let rows = checked["problems"].as_array().unwrap();
    assert_eq!(checked["count"], rows.len());
    assert!(!rows.is_empty());
    let contrast = rows.iter().find(|r| r["problem"].as_str().unwrap().contains("contrast")).expect("the contrast problem");
    assert_eq!(contrast["page"], "index");
    assert_eq!(contrast["path"], json!([1, 0]));
    // Each sentence is a row of the list the person reads.
    for row in rows {
        harness.get_by_role_and_label(Role::ListItem, row["problem"].as_str().unwrap());
    }
}

#[test]
fn page_html_is_what_export_writes_from_memory() {
    let mut harness = open();
    ok(&mut harness, "apply", json!({"commands": [command(&add_box(2, "Box"))]}));
    let files = webcraft_export::export(harness.state().document().site()).unwrap();
    let got = ok(&mut harness, "page_html", json!({}));
    assert_eq!(got["page"], "index");
    assert_eq!(got["htmlFile"], "index.html");
    assert_eq!(got["html"], files[0].contents);
    assert_eq!(got["cssFile"], "style.css");
    assert_eq!(got["css"], files.last().unwrap().contents);

    let about = ok(&mut harness, "page_html", json!({"page": 1}));
    assert_eq!(about["page"], "about");
    assert_eq!(about["html"], files[1].contents);
    assert!(call(&mut harness, "page_html", json!({"page": 3})).is_err());
}

#[test]
fn the_reading_tools_change_nothing() {
    let mut harness = open();
    let before = harness.state().document().clone();
    for (tool, args) in
        [("outline", json!({})), ("get_element", json!({"path": [0]})), ("check", json!({})), ("fits", json!({})), ("page_html", json!({}))]
    {
        ok(&mut harness, tool, args);
    }
    assert_eq!(harness.state().document().site(), before.site());
    assert_eq!(harness.state().document().revision(), before.revision());
    assert!(!harness.state().is_edited());
    assert_eq!(status(&harness), "Ready.");
}

#[test]
fn every_tool_is_answered_and_an_unknown_one_is_refused() {
    let mut harness = open();
    for tool in TOOLS {
        let why = harness.state_mut().control(tool, &json!({"unknown_argument": 1})).unwrap_err();
        assert!(why.contains("arguments"), "{tool}: {why}");
    }
    let why = call(&mut harness, "open_file", json!({"path": "/etc/passwd"})).unwrap_err();
    assert!(why.contains("no tool called open_file"), "{why}");
    for tool in ["save", "export", "import", "open", "control.subscribe"] {
        assert!(call(&mut harness, tool, json!({})).is_err(), "{tool}");
    }
    // No arguments at all (null) is the same as an empty object.
    assert!(harness.state_mut().control("outline", &Value::Null).is_ok());
}

#[test]
fn tools_that_change_things_wait_while_the_person_has_a_dialog_open() {
    let mut harness = open();
    press(&mut harness, Key::F10);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowDown);
    harness.get_by_role_and_label(Role::MenuItem, "Site settings…").click();
    harness.run();
    assert!(harness.state().dialog_open());
    for (tool, args) in
        [("apply", json!({"commands": [command(&add_box(2, "Box"))]})), ("undo", json!({})), ("redo", json!({})), ("select", json!({"path": [0]}))]
    {
        let why = call(&mut harness, tool, args).unwrap_err();
        assert!(why.contains("dialog open"), "{tool}: {why}");
    }
    assert!(!harness.state().is_edited());
    // Reading is fine.
    ok(&mut harness, "outline", json!({}));
}

#[test]
fn the_title_says_while_agents_are_connected() {
    let mut harness = open();
    let plain = harness.state().title();
    harness.state_mut().set_agents_connected(true);
    assert_eq!(harness.state().title(), format!("{plain} — Agents connected"));
    harness.state_mut().set_agents_connected(false);
    assert_eq!(harness.state().title(), plain);
}

/// An agent's `apply` goes to the document like any command, and the designer's say-so is not something it can
/// send: a handed-over design stays as it was, and the refusal is a sentence for the person watching.
#[test]
fn an_agent_cannot_unlock_a_handed_over_design_through_apply() {
    let (mut harness, _log) = editor();
    let mut site = slice_site();
    site.handover = true;
    site.pages[0].body[0].role = webcraft_model::Role::Locked;
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    for sent in [
        json!({"command": "setHandover", "on": false, "designer": true}),
        json!({"command": "setRole", "path": [0], "role": "free", "designer": true}),
        json!({"command": "setStyle", "path": [0], "style": {"fontSize": 40}}),
    ] {
        let why = call(&mut harness, "apply", json!({"commands": [sent.clone()]})).unwrap_err();
        assert!(why.contains("designer") && why.contains("nothing was changed"), "{sent}: {why}");
        assert!(harness.state().document().site().handover, "{sent} took the handover back");
        assert_eq!(harness.state().document().site().pages[0].body[0].role, webcraft_model::Role::Locked, "{sent} unlocked the header");
        assert_eq!(harness.state().document().site().pages[0].body[0].style.font_size, None, "{sent} restyled it");
    }
}

#[test]
fn an_agent_can_add_sealing_and_neither_take_it_away_nor_undo_the_designers() {
    let mut harness = open();
    let site = webcraft_model::file::from_json(include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft")).expect("opens");
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    let before = harness.state().document().site().clone();
    let remove = json!({"command": "setNodeKind", "flow": "tip_form", "node": "seal", "kind": {"type": "seal", "to": "tips", "fields": [{"name": "message", "kind": {"type": "longText", "max": 10000}, "required": true}]}});
    let unwire = json!({"command": "wireInput", "flow": "tip_form", "node": "seal", "input": "contact", "from": null});
    let why = call(&mut harness, "apply", json!({"commands": [unwire, remove]})).unwrap_err();
    assert!(why.contains("only the designer can do that") && why.contains("Nothing was changed"), "{why}");
    assert_eq!(harness.state().document().site(), &before);
    // The designer seals something more; an agent's undo doesn't take that back.
    let field = webcraft_model::Field::new("secret", webcraft_model::FieldKind::Sealed);
    harness.state_mut().document_mut().apply(Command::AddField { collection: "checkins".into(), field }).expect("the designer may");
    let sealed = harness.state().document().site().clone();
    let why = call(&mut harness, "undo", json!({})).unwrap_err();
    assert!(why.contains("only the designer can do that"), "{why}");
    assert_eq!(harness.state().document().site(), &sealed);
}
