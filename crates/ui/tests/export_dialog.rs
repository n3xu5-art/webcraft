//! File → Export…: the format is chosen first, from the keyboard, with the accessibility check on;
//! then the folder is asked for and the site is written in that format.

mod common;

use std::path::PathBuf;

use common::slice::slice_site;
use common::{editor, focused_role, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_ui::{Answer, Styles, Target};

#[test]
fn export_opens_a_dialog_with_a_choice_of_formats_and_a_sentence_each() {
    let (mut harness, log) = editor();
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    assert!(harness.state().dialog_open());
    harness.get_by_role_and_label(Role::Dialog, "Export");
    common::fits_a_phone(&mut harness);
    harness.get_by_role_and_label(Role::RadioGroup, "Write the site as:");
    for name in [
        "Plain HTML and CSS",
        "Nunjucks templates (.njk)",
        "Go templates with content files",
        "Liquid templates with front matter",
        "Astro components (.astro)",
        "Jinja-style templates for Rust",
        "Tera templates with content files",
        "JSX components (.jsx)",
        "Solid JSX components (.jsx)",
        "Vue single-file components (.vue)",
        "Svelte components (.svelte)",
        "Web Components (custom elements)",
    ] {
        harness.get_by_role_and_label(Role::RadioButton, name);
    }
    assert!(harness.query_by_label_contains("Builds with Eleventy").is_some(), "each choice says what it writes");
    assert!(harness.query_by_label_contains("Builds with Zola.").is_some());
    for tool in ["React", "Solid", "Vue", "Svelte"] {
        assert!(harness.query_by_label_contains(&format!("Builds with {tool}.")).is_some(), "{tool}");
    }
    assert!(harness.query_by_label_contains("Needs no build.").is_some());
    // The first control has the keyboard, named by its visible label, and the plain files are chosen.
    assert_eq!(focused_role(&harness), Some((Role::RadioButton, "Plain HTML and CSS".to_owned())));
    let plain = harness.get_by_role_and_label(Role::RadioButton, "Plain HTML and CSS");
    assert_eq!(plain.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    assert!(log.borrow().asks.is_empty(), "no folder is asked for yet");
}

#[test]
fn a_chosen_format_is_the_one_written_into_the_chosen_folder() {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(webcraft_edit::Document::new(slice_site()), None);
    harness.run();
    log.borrow_mut().answer("export_folder", Answer::Path(PathBuf::from("/out/hugo")));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::RadioButton, "Go templates with content files").click();
    harness.run();
    let hugo = harness.get_by_role_and_label(Role::RadioButton, "Go templates with content files");
    assert_eq!(hugo.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "the choice is a state of the control");
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(3);
    assert_eq!(log.borrow().asks, ["export_folder"]);
    assert_eq!(log.borrow().targets, [Target::Hugo]);
    assert_eq!(log.borrow().styles, [Styles::Plain], "plain classes unless Tailwind is chosen");
    assert_eq!(log.borrow().exports, [PathBuf::from("/out/hugo")]);
    assert!(!harness.state().dialog_open());
    assert!(log.borrow().told[0].ends_with(" files written"), "{:?}", log.borrow().told);
}

#[test]
fn the_classes_are_chosen_beside_the_format_and_the_choice_is_what_is_written() {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(webcraft_edit::Document::new(slice_site()), None);
    harness.run();
    log.borrow_mut().answer("export_folder", Answer::Path(PathBuf::from("/out/tw")));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::RadioGroup, "Write the classes as:");
    let plain = harness.get_by_role_and_label(Role::RadioButton, "Semantic classes and a stylesheet");
    assert_eq!(plain.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "plain classes are the default");
    assert!(harness.query_by_label_contains("one stylesheet holds the rules").is_some(), "the choice says what it writes");
    harness.get_by_role_and_label(Role::RadioButton, "Utility classes").click();
    harness.run();
    assert!(harness.query_by_label_contains("Builds with Tailwind CSS").is_some(), "and says it again when it changes");
    let tailwind = harness.get_by_role_and_label(Role::RadioButton, "Utility classes");
    assert_eq!(tailwind.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    harness.get_by_role_and_label(Role::RadioButton, "Vue single-file components (.vue)").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(3);
    assert_eq!(log.borrow().targets, [Target::Vue]);
    assert_eq!(log.borrow().styles, [Styles::Tailwind]);
    assert_eq!(log.borrow().exports, [PathBuf::from("/out/tw")]);
}

#[test]
fn escape_and_cancel_close_the_dialog_and_write_nothing() {
    let (mut harness, log) = editor();
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    press(&mut harness, Key::Escape);
    assert!(!harness.state().dialog_open());
    assert_eq!(harness.state().status(), "Cancelled.");
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::Button, "Cancel").click();
    harness.run();
    assert!(!harness.state().dialog_open());
    assert!(log.borrow().asks.is_empty());
    assert!(log.borrow().exports.is_empty());
}

// ---- the second step, and exporting into an existing project (WC-14a) ----

use std::path::Path;

use common::Log;
use webcraft_export::into;

/// A scratch folder, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ui-into-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("creates the scratch folder");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Presses Tab until the keyboard is on the control with this role and name.
fn tab_to(harness: &mut egui_kittest::Harness<'_, webcraft_ui::App>, role: Role, name: &str) {
    for _ in 0..60 {
        if focused_role(harness) == Some((role, name.to_owned())) {
            return;
        }
        press(harness, Key::Tab);
    }
    panic!("Tab never reached {role:?} {name:?}; the keyboard is on {:?}", focused_role(harness));
}

fn files_of(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, here: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(here).expect("reads") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(path.strip_prefix(root).expect("inside").to_string_lossy().into_owned(), std::fs::read(&path).expect("reads"));
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// The editor with the slice site open, the Export dialog open, and the answer to the folder question given.
fn export_open(answer: PathBuf) -> (egui_kittest::Harness<'static, webcraft_ui::App>, std::rc::Rc<std::cell::RefCell<Log>>) {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(webcraft_edit::Document::new(slice_site()), None);
    harness.run();
    log.borrow_mut().answer("export_folder", Answer::Path(answer));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    (harness, log)
}

#[test]
fn the_second_step_offers_a_new_folder_or_an_existing_project_and_goes_back() {
    let (mut harness, log) = editor();
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    harness.get_by_role_and_label(Role::Dialog, "Export");
    common::fits_a_phone(&mut harness);
    harness.get_by_role_and_label(Role::RadioGroup, "Write it into:");
    // The keyboard is on the first choice of the step, named by its visible label, and a new folder is chosen.
    assert_eq!(focused_role(&harness), Some((Role::RadioButton, "A new folder".to_owned())));
    let folder = harness.get_by_role_and_label(Role::RadioButton, "A new folder");
    assert_eq!(folder.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    let project = harness.get_by_role_and_label(Role::RadioButton, "Into an existing project");
    assert_eq!(project.accesskit_node().toggled(), Some(egui::accesskit::Toggled::False));
    assert!(harness.query_by_label_contains("Nothing is deleted").is_some(), "each choice says what it does");
    assert!(harness.query_by_label_contains("Writing: Plain HTML and CSS").is_some(), "and the step says what is being written");
    harness.get_by_role_and_label(Role::Button, "Choose folder…");
    harness.get_by_role_and_label(Role::Button, "Cancel");
    // Back returns to the format, which is still chosen.
    harness.get_by_role_and_label(Role::Button, "Back").click();
    harness.run();
    harness.get_by_role_and_label(Role::RadioGroup, "Write the site as:");
    assert_eq!(focused_role(&harness), Some((Role::RadioButton, "Plain HTML and CSS".to_owned())));
    assert!(log.borrow().asks.is_empty());
    // Esc closes it from the second step too.
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    press(&mut harness, Key::Escape);
    assert!(!harness.state().dialog_open());
    assert_eq!(harness.state().status(), "Cancelled.");
    assert!(log.borrow().asks.is_empty());
}

#[test]
fn into_an_existing_project_by_keyboard_shows_the_plan_then_writes_it_and_reports_what_was_left_alone() {
    let scratch = Scratch::new("keyboard");
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).expect("project");
    // The project has a package.json of its own, then WebCraft exports into it, then a developer edits a component.
    std::fs::write(project.join("package.json"), "{\"mine\": true}").expect("writes");
    let (first, _) = into::plan_site(&slice_site(), &project, Target::React, Styles::Plain).expect("plans");
    into::apply(&first).expect("applies");
    let component = project.join("src/pages/About.jsx");
    let edited = format!("{}// my edit\n", std::fs::read_to_string(&component).expect("component"));
    std::fs::write(&component, &edited).expect("edits");
    let before = files_of(&project);

    let (mut harness, log) = export_open(project.clone());
    // Step 1: the keyboard is on the plain files; walk to React and on to Next.
    tab_to(&mut harness, Role::RadioButton, "JSX components (.jsx)");
    press(&mut harness, Key::Space);
    let react = harness.get_by_role_and_label(Role::RadioButton, "JSX components (.jsx)");
    assert_eq!(react.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    tab_to(&mut harness, Role::Button, "Next");
    press(&mut harness, Key::Enter);
    // Step 2: choose the project.
    assert_eq!(focused_role(&harness), Some((Role::RadioButton, "A new folder".to_owned())));
    tab_to(&mut harness, Role::RadioButton, "Into an existing project");
    press(&mut harness, Key::Space);
    tab_to(&mut harness, Role::Button, "Choose folder…");
    press(&mut harness, Key::Enter);
    harness.run_steps(3);
    // Step 3: the plan, with nothing written yet, and the keyboard on the button that writes.
    assert_eq!(log.borrow().asks, ["export_folder"]);
    assert_eq!(log.borrow().plans.len(), 1);
    assert!(log.borrow().into_writes.is_empty());
    assert!(harness.state().dialog_open());
    harness.get_by_role_and_label(Role::Dialog, "Export");
    common::fits_a_phone(&mut harness);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Write the files".to_owned())));
    harness.get_by_role_and_label(Role::List, "Will be written");
    harness.get_by_role_and_label(Role::List, "Will be left alone");
    harness.get_by_role_and_label(
        Role::ListItem,
        "src/pages/About.jsx: left alone, you changed it after WebCraft wrote it — the new version is beside it as src/pages/About.jsx.webcraft-new",
    );
    harness.get_by_role_and_label(
        Role::ListItem,
        "package.json: left alone, it was in the project already — the new version is already in package.json.webcraft-new",
    );
    harness.get_by_role_and_label(Role::ListItem, "src/pages/About.jsx.webcraft-new: the new version of src/pages/About.jsx");
    assert!(harness.query_by_label_contains("1 file will be written").is_some());
    assert_eq!(files_of(&project), before, "showing the plan writes nothing");
    // Enter writes it.
    press(&mut harness, Key::Enter);
    harness.run_steps(3);
    assert!(!harness.state().dialog_open());
    assert_eq!(std::fs::read_to_string(&component).expect("kept"), edited, "the edit is kept");
    assert!(project.join("src/pages/About.jsx.webcraft-new").is_file());
    assert_eq!(std::fs::read_to_string(project.join("package.json")).expect("p"), "{\"mine\": true}");
    assert_eq!(log.borrow().into_writes.len(), 1);
    let told = log.borrow().told.clone();
    assert!(told[0].contains("1 file written. Left alone:\n- package.json: left alone"), "{told:?}");
    // What was left alone is in Problems, in the style of "not kept".
    harness.get_by_role_and_label(Role::List, "Left alone by the last export");
    assert!(harness.query_by_label_contains("package.json: left alone, it was in the project already").is_some());
}

#[test]
fn cancel_and_escape_on_the_plan_write_nothing() {
    let scratch = Scratch::new("cancel");
    let project = scratch.0.join("project");
    std::fs::create_dir_all(&project).expect("project");
    std::fs::write(project.join("package.json"), "{\"mine\": true}").expect("writes");
    let before = files_of(&project);
    for how in ["cancel", "escape"] {
        let (mut harness, log) = export_open(project.clone());
        harness.get_by_role_and_label(Role::Button, "Next").click();
        harness.run();
        harness.get_by_role_and_label(Role::RadioButton, "Into an existing project").click();
        harness.run();
        harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::Button, "Write the files");
        if how == "cancel" {
            harness.get_by_role_and_label(Role::Button, "Cancel").click();
            harness.run();
        } else {
            press(&mut harness, Key::Escape);
        }
        assert!(!harness.state().dialog_open(), "{how}");
        assert_eq!(harness.state().status(), "Cancelled.", "{how}");
        assert!(log.borrow().into_writes.is_empty(), "{how}");
        assert_eq!(files_of(&project), before, "{how}: nothing written");
    }
}

#[test]
fn a_manifest_that_cannot_be_read_is_told_and_nothing_is_written() {
    let scratch = Scratch::new("broken");
    let project = scratch.0.join("project");
    std::fs::create_dir_all(project.join(".webcraft")).expect("project");
    std::fs::write(project.join(".webcraft/manifest.json"), "not json").expect("writes");
    let before = files_of(&project);
    let (mut harness, log) = export_open(project.clone());
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    harness.get_by_role_and_label(Role::RadioButton, "Into an existing project").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(3);
    assert!(!harness.state().dialog_open(), "there is no plan to show");
    let told = log.borrow().told.clone();
    assert!(told[0].starts_with("Couldn't export the site: .webcraft/manifest.json can't be read"), "{told:?}");
    assert_eq!(files_of(&project), before);
}

#[test]
fn a_new_folder_is_still_one_step_after_the_choice_of_place() {
    let (mut harness, log) = export_open(PathBuf::from("/out/plain"));
    tab_to(&mut harness, Role::Button, "Next");
    press(&mut harness, Key::Enter);
    tab_to(&mut harness, Role::Button, "Choose folder…");
    press(&mut harness, Key::Enter);
    harness.run_steps(3);
    assert_eq!(log.borrow().exports, [PathBuf::from("/out/plain")]);
    assert!(log.borrow().plans.is_empty(), "a new folder is not planned");
    assert!(!harness.state().dialog_open());
}

// ---- the review draft (WC-16b), by keyboard ----

/// Presses Space on the control that has the keyboard.
fn space(harness: &mut egui_kittest::Harness<'_, webcraft_ui::App>) {
    press(harness, Key::Space);
}

/// Types `text` into the field named `label`.
fn type_in(harness: &mut egui_kittest::Harness<'_, webcraft_ui::App>, label: &str, text: &str) {
    harness.get_by_role_and_label(Role::TextInput, label).type_text(text);
    harness.run();
}

const NOTES: &str = "Where notes are sent (optional)";
const FILES: &str = "Where files are put (optional)";
const WORD: &str = "Shared word (optional)";

/// Goes to the second step with the review draft chosen, by keyboard.
fn draft_second_step(harness: &mut egui_kittest::Harness<'_, webcraft_ui::App>) {
    tab_to(harness, Role::RadioButton, "Review draft");
    space(harness);
    tab_to(harness, Role::Button, "Next");
    press(harness, Key::Enter);
}

#[test]
fn a_review_draft_is_a_choice_among_the_formats_with_a_sentence_and_no_choice_of_classes() {
    let (mut harness, _log) = editor();
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    let draft = harness.get_by_role_and_label(Role::RadioButton, "Review draft");
    assert_eq!(draft.accesskit_node().toggled(), Some(egui::accesskit::Toggled::False), "not the default");
    assert!(harness.query_by_label_contains("for a client to read and answer").is_some(), "it says what it writes");
    // By keyboard: Tab to the choice and press Space.
    tab_to(&mut harness, Role::RadioButton, "Review draft");
    space(&mut harness);
    let draft = harness.get_by_role_and_label(Role::RadioButton, "Review draft");
    assert_eq!(draft.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    let plain = harness.get_by_role_and_label(Role::RadioButton, "Plain HTML and CSS");
    assert_eq!(plain.accesskit_node().toggled(), Some(egui::accesskit::Toggled::False), "choosing one format unchooses the others");
    assert!(harness.query_by_role_and_label(Role::RadioGroup, "Write the classes as:").is_none(), "a draft is plain pages: no choice of classes");
    // Choosing a format again takes it back.
    harness.get_by_role_and_label(Role::RadioButton, "Vue single-file components (.vue)").click();
    harness.run();
    let draft = harness.get_by_role_and_label(Role::RadioButton, "Review draft");
    assert_eq!(draft.accesskit_node().toggled(), Some(egui::accesskit::Toggled::False));
    harness.get_by_role_and_label(Role::RadioGroup, "Write the classes as:");
}

#[test]
fn the_second_step_of_a_draft_has_three_named_fields_and_no_choice_of_place_and_back_returns_to_the_choice() {
    let (mut harness, log) = editor();
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    draft_second_step(&mut harness);
    harness.get_by_role_and_label(Role::Dialog, "Export");
    assert!(harness.query_by_label_contains("Writing: Review draft").is_some());
    assert!(harness.query_by_role_and_label(Role::RadioGroup, "Write it into:").is_none(), "a draft has a folder of its own");
    assert!(harness.query_by_role_and_label(Role::RadioButton, "Into an existing project").is_none());
    // The keyboard is on the first control; the fields are reached in reading order, each named by its visible label.
    assert_eq!(focused_role(&harness), Some((Role::Button, "Choose folder…".to_owned())));
    press_with(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::TextInput, WORD.to_owned())), "Shift+Tab goes back through the fields");
    for field in [NOTES, FILES, WORD] {
        tab_to(&mut harness, Role::TextInput, field);
    }
    assert!(harness.query_by_label_contains("a door, not a lock").is_some(), "the designer is told what the word is");
    // Back returns to the choice, which is still the draft and has the keyboard.
    tab_to(&mut harness, Role::Button, "Back");
    press(&mut harness, Key::Enter);
    harness.get_by_role_and_label(Role::RadioGroup, "Write the site as:");
    assert_eq!(focused_role(&harness), Some((Role::RadioButton, "Review draft".to_owned())));
    assert!(log.borrow().asks.is_empty());
}

#[test]
fn a_review_draft_is_written_into_the_chosen_folder_with_the_typed_fields_all_by_keyboard() {
    let (mut harness, log) = export_open(PathBuf::from("/out/draft"));
    draft_second_step(&mut harness);
    tab_to(&mut harness, Role::TextInput, NOTES);
    type_in(&mut harness, NOTES, "/_n3xu5/notes");
    tab_to(&mut harness, Role::TextInput, FILES);
    type_in(&mut harness, FILES, " https://files.example.com/put ");
    tab_to(&mut harness, Role::TextInput, WORD);
    type_in(&mut harness, WORD, "open sesame");
    tab_to(&mut harness, Role::Button, "Choose folder…");
    press(&mut harness, Key::Enter);
    harness.run_steps(3);
    assert_eq!(log.borrow().asks, ["export_folder"]);
    assert_eq!(log.borrow().exports, Vec::<PathBuf>::new(), "a draft is not one of the formats");
    let options = webcraft_export::ReviewOptions {
        gate: Some("open sesame".into()),
        notes: Some("/_n3xu5/notes".into()),
        uploads: Some("https://files.example.com/put".into()),
    };
    assert_eq!(log.borrow().reviews, [(PathBuf::from("/out/draft"), options)]);
    assert!(!harness.state().dialog_open());
    assert!(log.borrow().told[0].starts_with("5 files written"), "{:?}", log.borrow().told);
    assert_eq!(harness.state().status(), "5 files written");
}

#[test]
fn a_draft_with_every_field_empty_is_written_to_save_notes_as_a_file() {
    let (mut harness, log) = export_open(PathBuf::from("/out/bare"));
    draft_second_step(&mut harness);
    press(&mut harness, Key::Enter);
    harness.run_steps(3);
    assert_eq!(log.borrow().reviews, [(PathBuf::from("/out/bare"), webcraft_export::ReviewOptions::default())]);
}

#[test]
fn a_refused_address_is_said_under_the_fields_and_in_the_status_line_and_no_folder_is_asked_for() {
    let (mut harness, log) = export_open(PathBuf::from("/out/draft"));
    draft_second_step(&mut harness);
    // Files with no place for notes are refused, with a sentence.
    tab_to(&mut harness, Role::TextInput, FILES);
    type_in(&mut harness, FILES, "/_n3xu5/uploads");
    tab_to(&mut harness, Role::Button, "Choose folder…");
    press(&mut harness, Key::Enter);
    assert!(harness.state().dialog_open(), "the dialog stays where it is");
    assert!(harness.query_all_by_label_contains("needs a notes address").count() >= 1, "the sentence is under the fields");
    assert!(harness.state().status().contains("needs a notes address"), "and in the status line, which is read out: {}", harness.state().status());
    assert!(log.borrow().asks.is_empty(), "no folder is asked for");
    // So is an address a draft may not send to.
    tab_to(&mut harness, Role::TextInput, NOTES);
    type_in(&mut harness, NOTES, "http://example.com/notes");
    tab_to(&mut harness, Role::Button, "Choose folder…");
    press(&mut harness, Key::Enter);
    assert!(harness.query_all_by_label_contains("the notes address \"http://example.com/notes\"").count() >= 1);
    assert!(harness.state().status().starts_with("the notes address"), "{}", harness.state().status());
    harness.get_by_role_and_label(Role::TextInput, NOTES);
    assert!(log.borrow().asks.is_empty());
}

#[test]
fn escape_closes_the_dialog_from_a_field_and_writes_nothing() {
    let (mut harness, log) = editor();
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    draft_second_step(&mut harness);
    tab_to(&mut harness, Role::TextInput, WORD);
    press(&mut harness, Key::Escape);
    assert!(!harness.state().dialog_open());
    assert_eq!(harness.state().status(), "Cancelled.");
    assert!(log.borrow().asks.is_empty() && log.borrow().reviews.is_empty());
}
