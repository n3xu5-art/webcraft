//! File → New from a Sample… (WC-38h1, `docs/design.md` §39.7): every site in `samples/` is on the list, a copy opens as a new site, unsaved changes are
//! asked about first, and a sample's pictures are put beside it when it is saved.

mod common;

use std::path::{Path, PathBuf};

use common::{editor, press};
use craft_menu::CommandRef;
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_ui::{Answer, App};

fn open_list(harness: &mut Harness<'_, App>) {
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("file.new_from_sample"));
    harness.run();
}

fn rows(harness: &Harness<'_, App>) -> Vec<String> {
    let list = harness.get_by_role_and_label(Role::ListBox, "Samples");
    list.children_recursive().filter(|n| n.accesskit_node().role() == Role::ListBoxOption).filter_map(|n| n.accesskit_node().label()).collect()
}

fn choose(harness: &mut Harness<'_, App>, name: &str) {
    open_list(harness);
    let at = rows(harness).iter().position(|r| r.starts_with(name)).expect("on the list");
    for _ in 0..at {
        press(harness, Key::ArrowDown);
    }
    press(harness, Key::Enter);
    harness.run();
}

#[test]
fn every_sample_in_the_folder_is_on_the_list_and_opens_as_the_same_site() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    let mut there: Vec<String> = std::fs::read_dir(&folder)
        .expect("samples/")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.is_dir())
        .map(|dir| {
            let file = dir.join(dir.file_name().expect("a name")).with_extension("webcraft");
            let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            webcraft_model::file::from_json(&text).expect("opens").name
        })
        .collect();
    let (mut harness, log) = editor();
    log.borrow_mut().script.insert("confirm_discard", Default::default());
    open_list(&mut harness);
    let count = rows(&harness).len();
    press(&mut harness, Key::Escape);
    let mut listed = Vec::new();
    for at in 0..count {
        open_list(&mut harness);
        for _ in 0..at {
            press(&mut harness, Key::ArrowDown);
        }
        press(&mut harness, Key::Enter);
        harness.run();
        assert!(harness.state().status().starts_with("A new site from the sample"), "{}", harness.state().status());
        assert!(!harness.state().dialog_open(), "nothing to ask: a sample just opened has no changes");
        listed.push(harness.state().document().site().name.clone());
    }
    there.sort();
    listed.sort();
    assert_eq!(listed, there, "a new folder in samples/ goes on the list in crates/ui/src/samples.rs");
}

#[test]
fn a_samples_pictures_are_put_beside_it_when_it_is_saved_and_never_over_a_file_that_is_there() {
    let (mut harness, log) = editor();
    log.borrow_mut().script.entry("save_as").or_default().push_back(Answer::Path(PathBuf::from("/sites/mine/zine.webcraft")));
    log.borrow_mut().files.insert(PathBuf::from("/sites/mine/art/rain.svg"), "mine".to_owned());
    choose(&mut harness, "Zine");
    assert!(harness.state().status().ends_with("the files that go with it are put beside it."), "{}", harness.state().status());
    assert!(log.borrow().written.is_empty(), "opening writes nothing");
    let ctx = harness.ctx.clone();
    for _ in 0..2 {
        harness.state_mut().run_command(&ctx, &CommandRef::new("file.save"));
        harness.run();
    }
    let written: Vec<PathBuf> = log.borrow().written.iter().map(|(path, _)| path.strip_prefix("/sites/mine").unwrap().to_owned()).collect();
    let expected = ["zine.webcraft", "art/cover.svg", "art/mist.svg", "art/night.svg", "art/wind.svg", "zine.webcraft"];
    assert_eq!(written, expected.map(PathBuf::from), "the pictures go with the first save only");
}

#[test]
fn changes_that_are_not_saved_are_asked_about_and_escape_changes_nothing() {
    let (mut harness, log) = editor();
    let before = harness.state().document().site().clone();
    open_list(&mut harness);
    press(&mut harness, Key::Escape);
    assert_eq!((harness.state().document().site(), harness.state().status()), (&before, "Cancelled."));
    let rename = webcraft_edit::Command::SetName { path: vec![0], name: "Mine".to_owned(), group: None };
    harness.state_mut().document_mut().apply(rename).expect("renames");
    log.borrow_mut().script.entry("confirm_discard").or_default().push_back(Answer::Cancelled);
    choose(&mut harness, "Blog");
    assert_eq!(log.borrow().asks, ["confirm_discard"]);
    assert_eq!(harness.state().document().site().pages[0].body[0].name, "Mine");
}
