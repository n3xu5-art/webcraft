//! WC-30, "Take the tour": offered on first run after the agents question, in Help at any time, seven steps that notice what
//! the person does with the editor's own commands, skip, and pick up again.

mod common;

use std::path::PathBuf;

use common::{editor, has, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use webcraft_edit::Command;
use webcraft_model::{Page, Tag};
use webcraft_ui::{Answer, App, CommandRef, Prefs, TourProgress};

fn run_command(harness: &mut Harness<'_, App>, id: &str) {
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new(id));
    harness.run_steps(4);
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

/// A desktop's first run: the agents question and the tour offer both not yet answered.
fn first_run() -> (Harness<'static, App>, std::rc::Rc<std::cell::RefCell<common::Log>>) {
    let (mut harness, log) = editor();
    let prefs = Prefs::default();
    harness.state_mut().set_agent_settings(prefs.agents);
    harness.state_mut().consider_agents_question(false);
    harness.state_mut().consider_tour(TourProgress { offered: prefs.tour_offered, step: prefs.tour_step });
    harness.run_steps(3);
    (harness, log)
}

/// An editor with the tour running from step `step` (0 is the first).
fn touring(step: u8) -> (Harness<'static, App>, std::rc::Rc<std::cell::RefCell<common::Log>>) {
    let (mut harness, log) = editor();
    harness.set_size(egui::vec2(1500.0, 1100.0));
    harness.state_mut().consider_tour(TourProgress { offered: true, step });
    run_command(&mut harness, "help.tour");
    (harness, log)
}

/// The panel says step `n`. (The status line says it too when a step begins, until something else is announced.)
fn step_line(harness: &Harness<'_, App>, n: usize) -> bool {
    harness.state().tour_active() && harness.query_by_label(&format!("Step {n} of 7")).is_some()
}

fn status_says_step(harness: &Harness<'_, App>, n: usize) -> bool {
    status(harness).starts_with(&format!("Tour, step {n} of 7: "))
}

fn home_body(harness: &Harness<'_, App>) -> Vec<webcraft_model::Element> {
    harness.state().document().site().pages[0].body.clone()
}

// ---- The offer ----------------------------------------------------------------------------------------------------------------

#[test]
fn the_offer_comes_after_the_agents_question_and_not_on_top_of_it() {
    let (mut harness, _log) = first_run();
    assert!(has(&harness, Role::Dialog, "Let AI agents use WebCraft?"));
    common::fits_a_phone(&mut harness);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Take a short tour?").is_none(), "one question at a time");
    harness.get_by_role_and_label(Role::Button, "No").click();
    harness.run();
    assert!(has(&harness, Role::Dialog, "Take a short tour?"), "the offer follows the answer");
    assert_eq!(common::focused_role(&harness), Some((Role::Button, "Take the tour".to_owned())), "the offer takes the keyboard");
    assert!(harness.state().dialog_open());
}

#[test]
fn not_now_is_remembered_and_the_offer_does_not_come_back() {
    let (mut harness, _log) = first_run();
    press(&mut harness, Key::Escape);
    harness.run();
    assert!(has(&harness, Role::Dialog, "Take a short tour?"));
    common::fits_a_phone(&mut harness);
    press(&mut harness, Key::Escape);
    harness.run();
    assert!(!harness.state().dialog_open());
    assert!(!harness.state().tour_active());
    assert_eq!(harness.state_mut().take_tour_change(), Some(TourProgress { offered: true, step: 0 }), "the answer is saved");
    assert_eq!(harness.state_mut().take_tour_change(), None, "once");

    let (mut again, _log) = editor();
    again.state_mut().consider_tour(TourProgress { offered: true, step: 0 });
    again.run_steps(3);
    assert!(again.query_by_role(Role::Dialog).is_none(), "a saved answer is not asked again");
}

#[test]
fn taking_the_offer_opens_the_sample_and_its_first_step() {
    let (mut harness, _log) = first_run();
    press(&mut harness, Key::Escape);
    harness.run();
    press(&mut harness, Key::Enter);
    harness.run();
    assert!(harness.state().tour_active());
    assert_eq!(harness.state().document().site().name, "Tour sample", "a site built in code, not a file");
    assert_eq!(harness.state().path(), None);
    harness.get_by_role_and_label(Role::Heading, "Tour");
    assert!(step_line(&harness, 1) && status_says_step(&harness, 1), "{}", status(&harness));
    assert!(status(&harness).contains("(F6)"), "the key of the step is read from the keymap: {}", status(&harness));
    assert_eq!(harness.query_all_by_label_contains("Pick the heading").count(), 2, "the panel and the status line both say it");
}

#[test]
fn help_has_take_the_tour_and_skip_the_tour_which_waits_for_a_tour() {
    let (harness, _log) = editor();
    let bar = harness.state().menu_bar(webcraft_ui::Platform::Linux);
    let help = bar.menus.iter().find(|m| m.title == "Help").expect("the Help menu");
    let labels: Vec<String> = help
        .children
        .iter()
        .filter_map(|n| match n {
            craft_menu::Node::Item(i) => Some(i.label.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(labels, ["Take the tour", "Skip the tour", "About WebCraft"]);
}

/// A nightly is told from a release by its version, which its build sets (`docs/nightly.md`).
#[test]
fn about_says_the_version() {
    let (mut harness, log) = editor();
    run_command(&mut harness, "help.about");
    let said = log.borrow().told.join(" ");
    assert!(said.starts_with(&format!("WebCraft {}. ", env!("CARGO_PKG_VERSION"))), "{said}");
}

// ---- The steps ----------------------------------------------------------------------------------------------------------------

#[test]
fn each_step_advances_when_its_action_happens() {
    let (mut harness, log) = touring(0);
    assert!(step_line(&harness, 1));

    // 1. Pick the heading.
    let before = status(&harness);
    harness.state_mut().document_mut().select(Some(vec![0, 1])).unwrap();
    harness.run_steps(2);
    assert!(step_line(&harness, 1), "the paragraph is not the heading: {before}");
    harness.state_mut().document_mut().select(Some(vec![0, 0])).unwrap();
    harness.run_steps(2);
    assert!(step_line(&harness, 2), "{}", status(&harness));
    assert!(status_says_step(&harness, 2), "the status line says the step that begins: {}", status(&harness));

    // 2. Change its words.
    harness.state_mut().document_mut().apply(Command::SetText { path: vec![0, 0], text: Some("My words".into()), group: None }).unwrap();
    harness.run_steps(2);
    assert!(step_line(&harness, 3), "{}", status(&harness));

    // 3. Add a page.
    let page = Page {
        slug: "contact".into(),
        title: "Contact".into(),
        body: vec![webcraft_model::Element::new(Tag::Main, "")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    harness.state_mut().document_mut().apply(Command::AddPage { index: 1, page }).unwrap();
    harness.run_steps(2);
    assert!(step_line(&harness, 4), "{}", status(&harness));

    // 4. Add a form, through Insert, as a person would.
    harness.state_mut().document_mut().select(Some(vec![0, 1])).unwrap();
    harness.state_mut().document_mut().set_page(0).unwrap();
    harness.run_steps(2);
    common::insert_item(&mut harness, "Form");
    harness.run_steps(2);
    assert!(step_line(&harness, 5), "{}", status(&harness));

    // 5. Send it to a flow, in Properties.
    harness.get_by_role_and_label(Role::ComboBox, "Sends to flow").focus();
    harness.run();
    common::choose_by_keys(&mut harness, "Sends to flow", "A new flow…", Key::ArrowDown);
    harness.run_steps(3);
    assert!(step_line(&harness, 6), "{}", status(&harness));

    // 6. See the flow as blocks, then as nodes. Nodes first does not count: blocks has to have been seen.
    run_command(&mut harness, "view.backend");
    assert!(step_line(&harness, 6), "the blocks are shown but nodes have not been: {}", status(&harness));
    press_with(&mut harness, Modifiers::CTRL, Key::Num2);
    harness.run_steps(3);
    assert!(step_line(&harness, 7), "{}", status(&harness));

    // 7. Export: writing the files finishes the tour.
    log.borrow_mut().answer("export_folder", Answer::Path(PathBuf::from("/out/site")));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    assert!(harness.state().tour_active(), "choosing Export is not exporting");
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(4);
    assert_eq!(log.borrow().exports, [PathBuf::from("/out/site")]);
    assert!(!harness.state().tour_active(), "the last step ends the tour");
    assert!(status(&harness).starts_with("That was the tour."), "{}", status(&harness));
    assert_eq!(harness.state_mut().take_tour_change(), Some(TourProgress { offered: true, step: 0 }), "a finished tour starts over next time");
}

// ---- Skip and resume ----------------------------------------------------------------------------------------------------------

#[test]
fn skip_closes_the_panel_remembers_the_step_and_help_picks_it_up_there() {
    let (mut harness, _log) = touring(0);
    harness.state_mut().document_mut().select(Some(vec![0, 0])).unwrap();
    harness.run_steps(2);
    harness.state_mut().document_mut().apply(Command::SetText { path: vec![0, 0], text: Some("Mine".into()), group: None }).unwrap();
    harness.run_steps(2);
    assert!(step_line(&harness, 3));
    let _ = harness.state_mut().take_tour_change();

    // Skip is a button in the panel, and a command in Help.
    harness.get_by_role_and_label(Role::Button, "Skip the tour").click();
    harness.run_steps(3);
    assert!(!harness.state().tour_active());
    assert!(harness.query_by_role_and_label(Role::Heading, "Tour").is_none(), "the panel is gone");
    assert!(status(&harness).contains("step 3"), "{}", status(&harness));
    assert_eq!(harness.state_mut().take_tour_change(), Some(TourProgress { offered: true, step: 2 }));

    // Another run of the program: the saved step is where Help picks it up, on a sample that has what the first steps made.
    let (mut again, _log) = editor();
    again.set_size(egui::vec2(1500.0, 1100.0));
    again.state_mut().consider_tour(TourProgress { offered: true, step: 2 });
    run_command(&mut again, "help.tour");
    assert!(again.state().tour_active());
    assert!(step_line(&again, 3), "{}", status(&again));
    assert_eq!(again.state().document().site().pages.len(), 1, "step 3 is the one that adds the page");
    assert_eq!(home_body(&again)[0].children[0].text.as_deref(), Some("Hello from the tour"), "the heading step is already done");

    let (mut later, _log) = editor();
    later.set_size(egui::vec2(1500.0, 1100.0));
    later.state_mut().consider_tour(TourProgress { offered: true, step: 5 });
    run_command(&mut later, "help.tour");
    assert!(step_line(&later, 6), "{}", status(&later));
    let site = later.state().document().site();
    assert_eq!(site.pages.len(), 2);
    assert!(site.backend.flows.iter().any(|f| f.trigger == webcraft_model::Trigger::Form), "the form has its flow");
}

#[test]
fn skip_the_tour_in_help_works_from_the_keyboard_and_does_nothing_without_a_tour() {
    let (mut harness, _log) = editor();
    run_command(&mut harness, "help.tour_skip");
    assert!(!harness.state().tour_active());
    assert_eq!(harness.state_mut().take_tour_change(), None);
    let (mut harness, _log) = touring(0);
    run_command(&mut harness, "help.tour_skip");
    assert!(!harness.state().tour_active());
}

// ---- The open document --------------------------------------------------------------------------------------------------------

#[test]
fn the_tour_asks_before_it_replaces_a_document_with_unsaved_changes() {
    let (mut harness, log) = editor();
    log.borrow_mut().in_window = true;
    harness.state_mut().document_mut().apply(Command::SetName { path: vec![0], name: "Mine".into(), group: None }).unwrap();
    harness.run();
    run_command(&mut harness, "help.tour");
    assert!(has(&harness, Role::Dialog, "Unsaved changes"), "the existing question");
    assert!(!harness.state().tour_active(), "nothing happens before the person chooses");
    assert_eq!(harness.state().document().site().pages[0].body[0].name, "Mine");

    harness.get_by_role_and_label(Role::Button, "Cancel").click();
    harness.run_steps(3);
    assert!(!harness.state().tour_active());
    assert_eq!(harness.state().document().site().pages[0].body[0].name, "Mine", "Cancel keeps their site");
    assert!(log.borrow().written.is_empty());

    run_command(&mut harness, "help.tour");
    harness.get_by_role_and_label(Role::Button, "Don't save").click();
    harness.run_steps(4);
    assert!(harness.state().tour_active(), "then the tour opens");
    assert!(log.borrow().written.is_empty(), "their file is never written");
}

#[test]
fn opening_another_site_pauses_the_tour_where_it_was() {
    let (mut harness, _log) = touring(0);
    harness.state_mut().document_mut().select(Some(vec![0, 0])).unwrap();
    harness.run_steps(2);
    assert!(step_line(&harness, 2));
    let _ = harness.state_mut().take_tour_change();
    run_command(&mut harness, "file.new");
    harness.run_steps(2);
    assert!(!harness.state().tour_active(), "a site of their own ends the sample");
    assert!(status(&harness).starts_with("The tour is paused"), "{}", status(&harness));
    assert_eq!(harness.state_mut().take_tour_change(), Some(TourProgress { offered: true, step: 1 }));
}
