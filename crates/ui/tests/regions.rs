//! The six areas: named regions with headings, and F6.

mod common;

use common::{editor, focused, focused_role, has, press, press_with, region_names};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};

#[test]
fn f6_visits_the_regions_in_order_and_shift_f6_goes_back() {
    let (mut harness, _log) = editor();
    assert_eq!(region_names(), ["Pages", "Layers", "Canvas", "Properties", "Code", "Problems", "Notes", "Publish", "Files", "Backend"]);
    // The Notes area is shown once a person opens notes (or chooses View, Notes), and the Publish and Files areas once a person
    // chooses View, Publish or connects a host, and the Files and Backend areas once a person chooses View, Files or View, Backend, so F6 skips them until then.
    let names: Vec<&str> = region_names().into_iter().filter(|n| *n != "Notes" && *n != "Publish" && *n != "Files" && *n != "Backend").collect();
    for name in &names {
        assert!(has(&harness, Role::Region, name), "region {name} is in the tree");
        assert!(has(&harness, Role::Heading, name), "heading {name} is in the tree");
    }
    assert_eq!(focused(&harness), None, "nothing has the keyboard to begin with");
    for name in &names {
        press(&mut harness, Key::F6);
        assert_eq!(focused_role(&harness), Some((Role::Heading, (*name).to_owned())), "F6 moves to {name}");
    }
    press(&mut harness, Key::F6);
    assert_eq!(focused(&harness).as_deref(), Some("Pages"), "F6 wraps from the last area to the first");
    press_with(&mut harness, Modifiers::SHIFT, Key::F6);
    assert_eq!(focused(&harness).as_deref(), Some("Problems"), "Shift+F6 wraps back to the last");
    for name in names.iter().rev().skip(1) {
        press_with(&mut harness, Modifiers::SHIFT, Key::F6);
        assert_eq!(focused(&harness).as_deref(), Some(*name), "Shift+F6 moves back to {name}");
    }
}

#[test]
fn the_pages_region_lists_the_pages_and_the_open_one_is_selected() {
    let (harness, _log) = editor();
    let page = harness.get_by_role_and_label(Role::ListBoxOption, "Home (index)");
    assert_eq!(page.accesskit_node().is_selected(), Some(true));
    assert!(has(&harness, Role::ListBox, "Site pages"));
}

#[test]
fn escape_in_the_canvas_clears_the_selection_and_focuses_layers() {
    let (mut harness, _log) = editor();
    harness.state_mut().document_mut().select(Some(vec![0])).unwrap();
    for _ in 0..3 {
        press(&mut harness, Key::F6);
    }
    assert_eq!(focused(&harness).as_deref(), Some("Canvas"));
    press(&mut harness, Key::Escape);
    assert_eq!(harness.state().document().selection(), None);
    assert_eq!(focused_role(&harness), Some((Role::Heading, "Layers".to_owned())));
}

#[test]
fn the_view_menu_commands_hide_an_area_and_f6_skips_it() {
    let (mut harness, _log) = editor();
    press_with(&mut harness, Modifiers::CTRL | Modifiers::SHIFT, Key::K);
    assert!(!has(&harness, Role::Region, "Code"), "Code is hidden");
    assert!(harness.state().status().starts_with("Code"));
    for _ in 0..4 {
        press(&mut harness, Key::F6);
    }
    assert_eq!(focused(&harness).as_deref(), Some("Properties"));
    press(&mut harness, Key::F6);
    assert_eq!(focused(&harness).as_deref(), Some("Problems"), "F6 skips the hidden area");
}
