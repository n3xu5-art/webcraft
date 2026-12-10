//! WC-24d: sign-in in the editor, all by keyboard: the Backend area's Sign-in and Roles groups, a flow's and a page's "who may
//! ask", the lock beside a page that isn't for everyone, and the Sign out element. Every harness checks that each widget has a
//! name.

mod common;

use std::path::PathBuf;

use common::slice::slice_site;
use common::{editor, focused_role, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Access, Backend, Element, Provider, ProviderKind, SignUp, Site, Tag, Trigger};
use webcraft_ui::{App, CommandRef};

fn example() -> Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc13b1/contact.webcraft");
    Document::open_json(&std::fs::read_to_string(path).expect("the example")).expect("opens").site().clone()
}

fn n3xu5() -> Provider {
    Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in with n3xu5".into() }
}

/// The contact site, with these providers and roles; the keyboard is in the Backend list.
fn loaded(auth: Vec<Provider>, roles: &[&str]) -> Harness<'static, App> {
    let mut site = example();
    site.backend.auth = auth;
    site.backend.roles = roles.iter().map(|r| (*r).to_owned()).collect();
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 1100.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.backend"));
    harness.run_steps(4);
    press(&mut harness, Key::Tab);
    assert!(in_list(&harness));
    harness
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn backend(harness: &Harness<'_, App>) -> Backend {
    harness.state().document().site().backend.clone()
}

fn labels(harness: &Harness<'_, App>) -> Vec<(String, bool)> {
    harness
        .get_by_role_and_label(Role::Tree, "Backend list")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::TreeItem)
        .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.accesskit_node().is_selected().unwrap_or(false)))
        .collect()
}

fn selected(harness: &Harness<'_, App>) -> Option<String> {
    labels(harness).into_iter().find(|r| r.1).map(|r| r.0)
}

fn in_list(harness: &Harness<'_, App>) -> bool {
    match focused_role(harness) {
        Some((Role::Tree, name)) => name == "Backend list",
        Some((Role::TreeItem, name)) => labels(harness).iter().any(|r| r.0 == name),
        _ => false,
    }
}

/// Moves the list's selection to the row whose words start with `name`, by arrow keys.
fn walk_to(harness: &mut Harness<'_, App>, name: &str) {
    assert!(in_list(harness), "the keyboard is in the list: {:?}", focused_role(harness));
    press(harness, Key::Home);
    for _ in 0..80 {
        if selected(harness).is_some_and(|s| s == name || s.starts_with(&format!("{name}:")) || s.starts_with(&format!("{name},"))) {
            return;
        }
        press(harness, Key::ArrowDown);
    }
    panic!("never reached {name:?}: {:?}", labels(harness));
}

fn has(harness: &Harness<'_, App>, role: Role, label: &str) -> bool {
    harness.query_by_role_and_label(role, label).is_some()
}

fn type_over(harness: &mut Harness<'_, App>, role: Role, label: &str, text: &str) {
    assert_eq!(focused_role(harness), Some((role, label.to_owned())), "the keyboard is in the field");
    press(harness, Key::End);
    for _ in 0..harness.get_by_role_and_label(role, label).value().unwrap_or_default().chars().count() {
        press(harness, Key::Backspace);
    }
    harness.get_by_role_and_label(role, label).type_text(text);
    harness.run();
}

fn tab_to(harness: &mut Harness<'_, App>, role: Role, label: &str) {
    for _ in 0..12 {
        if focused_role(harness) == Some((role, label.to_owned())) {
            return;
        }
        press(harness, Key::Tab);
    }
    // A change redraws the form, and the keyboard may be somewhere else when it does: the control is then given it, as the
    // accessibility tree's own Focus action does, and the keys that follow are the person's.
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    assert_eq!(focused_role(harness), Some((role, label.to_owned())));
}

/// Opens the combo box, chooses `item` in it with the arrow keys and Enter, and puts the keyboard back on the combo box (the list
/// it opened stays on screen until it is dismissed, and what follows is another choice in the same box or a Tab on from it).
fn choose(harness: &mut Harness<'_, App>, combo: &str, item: &str) {
    tab_to(harness, Role::ComboBox, combo);
    press(harness, Key::Enter);
    for _ in 0..16 {
        if focused_role(harness) == Some((Role::Button, item.to_owned())) {
            press(harness, Key::Enter);
            press(harness, Key::Escape);
            harness.get_by_role_and_label(Role::ComboBox, combo).focus();
            harness.run();
            return;
        }
        press(harness, Key::ArrowDown);
    }
    panic!("the keyboard never reached {item:?} in {combo:?}: {:?}", focused_role(harness));
}

/// Insert, then the name, then Enter, with the keyboard in the list on the Sign-in or Roles group.
fn add(harness: &mut Harness<'_, App>, name: &str) {
    press(harness, Key::Insert);
    assert!(has(harness, Role::Dialog, "Add to the backend"));
    type_over(harness, Role::TextInput, "Name", name);
    press(harness, Key::Enter);
    assert!(!has(harness, Role::Dialog, "Add to the backend"), "{}", status(harness));
}

fn rename(harness: &mut Harness<'_, App>, name: &str) {
    press(harness, Key::F2);
    assert!(has(harness, Role::Dialog, "Rename"));
    type_over(harness, Role::TextInput, "New name", name);
    press(harness, Key::Enter);
}

#[test]
fn a_provider_and_a_role_are_added_renamed_and_removed_by_keyboard() {
    let mut harness = loaded(vec![], &[]);
    walk_to(&mut harness, "Sign-in");
    // The first name suggested is a fresh one; the person types their own.
    press(&mut harness, Key::Insert);
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Name").value().as_deref(), Some("provider"));
    type_over(&mut harness, Role::TextInput, "Name", "corp");
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Added the provider corp");
    assert_eq!(backend(&harness).auth, [Provider { id: "corp".into(), kind: ProviderKind::N3xu5, label: "Sign in with n3xu5".into() }]);
    assert_eq!(selected(&harness).as_deref(), Some("Sign in with n3xu5, n3xu5"), "listed by its label, with its kind in words");
    // A second one's suggested name is another.
    press(&mut harness, Key::Insert);
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Name").value().as_deref(), Some("provider"));
    press(&mut harness, Key::Escape);
    // F2 changes the id.
    rename(&mut harness, "work");
    assert_eq!(status(&harness), "Renamed the provider corp to work");
    assert_eq!(backend(&harness).auth.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["work"]);
    // A name the model refuses stays in the question, with its sentence.
    press(&mut harness, Key::F2);
    type_over(&mut harness, Role::TextInput, "New name", "Bad-Name");
    press(&mut harness, Key::Enter);
    assert!(status(&harness).starts_with("Couldn't rename it:"), "{}", status(&harness));
    press(&mut harness, Key::Escape);

    walk_to(&mut harness, "Roles");
    add(&mut harness, "editor");
    assert_eq!(status(&harness), "Added the role editor");
    assert_eq!(backend(&harness).roles, ["editor"]);
    rename(&mut harness, "chief");
    assert_eq!(status(&harness), "Renamed the role editor to chief");
    assert_eq!(backend(&harness).roles, ["chief"]);
    assert_eq!(selected(&harness).as_deref(), Some("chief"));
    press(&mut harness, Key::Delete);
    assert_eq!(status(&harness), "Removed the role chief");
    assert!(backend(&harness).roles.is_empty());
    // One Ctrl+Z brings it back.
    harness.key_press_modifiers(egui::Modifiers::CTRL, Key::Z);
    harness.run();
    assert_eq!(backend(&harness).roles, ["chief"]);
    walk_to(&mut harness, "Sign in with n3xu5");
    press(&mut harness, Key::Delete);
    assert_eq!(status(&harness), "Removed the provider work");
    assert!(backend(&harness).auth.is_empty());
}

#[test]
fn a_removal_refused_while_something_uses_it_is_said_in_the_status_line() {
    let mut harness = loaded(vec![n3xu5()], &["editor"]);
    harness
        .state_mut()
        .document_mut()
        .apply(webcraft_edit::Command::SetFlowAccess { flow: "contact".into(), access: Access::Role { name: "editor".into() } })
        .expect("the flow is for the role");
    harness.run();
    walk_to(&mut harness, "editor");
    press(&mut harness, Key::Delete);
    assert!(status(&harness).starts_with("Couldn't change the backend:"), "{}", status(&harness));
    assert!(status(&harness).contains("editor"), "{}", status(&harness));
    assert_eq!(backend(&harness).roles, ["editor"], "a refusal changes nothing");
    walk_to(&mut harness, "Sign in with n3xu5");
    press(&mut harness, Key::Delete);
    assert!(status(&harness).starts_with("Couldn't change the backend:"), "{}", status(&harness));
    assert_eq!(backend(&harness).auth.len(), 1);
}

#[test]
fn the_kind_is_a_choice_and_the_issuer_is_judged_while_it_is_typed() {
    let mut harness = loaded(vec![n3xu5()], &[]);
    walk_to(&mut harness, "Sign in with n3xu5");
    press(&mut harness, Key::Enter);
    // The client id and secret are said to be set where the site is served, with the id written in.
    harness.get_by_label_contains("WEBCRAFT_AUTH_N3XU5_CLIENT_ID");
    harness.get_by_label_contains("WEBCRAFT_AUTH_N3XU5_SECRET");
    choose(&mut harness, "Kind", "Another OpenID provider");
    assert_eq!(status(&harness), "The provider n3xu5 now signs people in through another OpenID provider");
    assert!(matches!(&backend(&harness).auth[0].kind, ProviderKind::OpenId { .. }));
    // The issuer is judged as each key is pressed, and said in words under the field.
    tab_to(&mut harness, Role::TextInput, "Issuer");
    harness.get_by_label_contains("This address can be used.");
    type_over(&mut harness, Role::TextInput, "Issuer", "http://id.example.org");
    harness.get_by_label_contains("It can't be used yet:");
    harness.get_by_label_contains("isn't an https:// address");
    type_over(&mut harness, Role::TextInput, "Issuer", "https://id.example.org/realm");
    harness.get_by_label_contains("This address can be used.");
    // A bad one that is left is not applied, and the status line says why.
    type_over(&mut harness, Role::TextInput, "Issuer", "id.example.org");
    press(&mut harness, Key::Enter);
    assert!(status(&harness).starts_with("Couldn't change the issuer:"), "{}", status(&harness));
    tab_to(&mut harness, Role::TextInput, "Issuer");
    type_over(&mut harness, Role::TextInput, "Issuer", "https://id.example.org/realm");
    press(&mut harness, Key::Enter);
    assert_eq!(backend(&harness).auth[0].kind, ProviderKind::OpenId { issuer: "https://id.example.org/realm".into() });
    // GitHub can be chosen, and the editor says what serve does with it.
    choose(&mut harness, "Kind", "GitHub");
    assert_eq!(backend(&harness).auth[0].kind, ProviderKind::Github);
    harness.get_by_label_contains("webcraft-cli serve refuses to start with it");
}

#[test]
fn a_flow_is_set_to_signed_in_people_and_then_to_a_role() {
    let mut harness = loaded(vec![n3xu5()], &["editor"]);
    walk_to(&mut harness, "contact");
    press(&mut harness, Key::Enter);
    choose(&mut harness, "Who may ask", "Signed-in people");
    assert_eq!(status(&harness), "The flow contact is now for signed-in people");
    assert_eq!(backend(&harness).flow("contact").map(|f| f.access.clone()), Some(Access::SignedIn));
    choose(&mut harness, "Who may ask", "The role editor");
    assert_eq!(status(&harness), "The flow contact is now for people with the role editor");
    assert_eq!(backend(&harness).flow("contact").map(|f| f.access.clone()), Some(Access::Role { name: "editor".into() }));
    // The role's own settings link back to the flow.
    walk_back_to_list(&mut harness);
    walk_to(&mut harness, "editor");
    press(&mut harness, Key::Enter);
    let link = harness.get_by_role_and_label(Role::Link, "Flow contact");
    link.click();
    harness.run();
    assert_eq!(status(&harness), "Picked the flow contact");
    assert_eq!(selected(&harness).as_deref(), Some("contact: a form is sent"));
    harness.state_mut().document_mut().undo();
}

/// Gets the keyboard from wherever it is back into the Backend list.
fn walk_back_to_list(harness: &mut Harness<'_, App>) {
    for _ in 0..16 {
        if in_list(harness) {
            return;
        }
        if focused_role(harness) == Some((Role::Heading, "Backend".to_owned())) {
            press(harness, Key::Tab);
        } else {
            press(harness, Key::F6);
        }
    }
    panic!("never back in the list: {:?}", focused_role(harness));
}

#[test]
fn without_a_provider_the_choice_is_there_but_greyed_out_and_says_what_to_do_first() {
    let mut harness = loaded(vec![], &[]);
    walk_to(&mut harness, "contact");
    press(&mut harness, Key::Enter);
    let who = harness.get_by_role_and_label(Role::ComboBox, "Who may ask");
    assert!(who.accesskit_node().is_disabled(), "greyed out");
    assert!(harness.query_all_by_label("Add a way to sign in first").count() >= 1);
    // A schedule is asked by nobody.
    walk_back_to_list(&mut harness);
    walk_to(&mut harness, "Flows");
    press(&mut harness, Key::Insert);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Tab);
    type_over(&mut harness, Role::TextInput, "Name", "tick");
    press(&mut harness, Key::Enter);
    assert!(matches!(backend(&harness).flow("tick").map(|f| &f.trigger), Some(Trigger::Schedule { .. })), "{}", status(&harness));
    press(&mut harness, Key::Enter);
    let who = harness.get_by_role_and_label(Role::ComboBox, "Who may ask");
    assert!(who.accesskit_node().is_disabled());
    assert!(who.accesskit_node().value().is_some_and(|v| v == "Anyone (nobody is asking)"), "{:?}", who.accesskit_node().value());
}

fn open_site(site: Site) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 1100.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    harness
}

fn two_pages() -> Site {
    let mut site = slice_site();
    site.backend.auth = vec![n3xu5()];
    site.backend.roles = vec!["editor".into()];
    site
}

fn page_names(harness: &Harness<'_, App>) -> Vec<String> {
    harness
        .get_by_role_and_label(Role::ListBox, "Site pages")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .collect()
}

#[test]
fn a_page_is_set_to_a_role_and_the_lock_beside_it_says_so_in_its_name() {
    let mut harness = open_site(two_pages());
    let before = page_names(&harness);
    assert_eq!(before.len(), 2);
    assert!(before.iter().all(|n| !n.contains("members only") && !n.contains("for ")), "{before:?}");
    choose(&mut harness, "Who may see this page", "Signed-in people");
    let open = harness.state().document().page();
    assert_eq!(harness.state().document().site().pages[open].access, Access::SignedIn);
    let title = harness.state().document().site().pages[open].title.clone();
    assert_eq!(status(&harness), format!("The page {title} is now for signed-in people"));
    let names = page_names(&harness);
    assert!(names[open].ends_with(", members only"), "{names:?}");
    choose(&mut harness, "Who may see this page", "The role editor");
    assert_eq!(status(&harness), format!("The page {title} is now for people with the role editor"));
    let names = page_names(&harness);
    assert!(names[open].ends_with(", for editor"), "{names:?}");
    assert_ne!(names[open], before[open], "the accessible name changed");
    choose(&mut harness, "Who may see this page", "Anyone");
    assert_eq!(page_names(&harness), before);
}

#[test]
fn a_page_with_no_provider_has_the_choice_greyed_out() {
    let harness = open_site(slice_site());
    let who = harness.get_by_role_and_label(Role::ComboBox, "Who may see this page");
    assert!(who.accesskit_node().is_disabled(), "greyed out");
    assert!(harness.query_all_by_label("Add a way to sign in first").count() >= 1);
}

const INSERT: usize = 2;

fn open_insert(harness: &mut Harness<'_, App>) {
    press(harness, Key::F10);
    for _ in 0..INSERT {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
}

/// Chooses `item` from Insert by keyboard: Down past the enabled items before it, then Enter.
fn insert(harness: &mut Harness<'_, App>, item: &str) {
    open_insert(harness);
    let mut labels: Vec<(String, bool)> = harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::MenuItem)
        .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.accesskit_node().is_disabled()))
        .collect();
    let start = labels.iter().position(|(label, _)| label == "Insert").expect("the menu title is in the bar") + 1;
    let labels = labels.split_off(start);
    let first = labels.iter().position(|(label, _)| label == item).expect("the item is in the open menu");
    assert!(!labels[first].1, "{item} is enabled");
    for _ in 0..labels[..first].iter().filter(|(_, disabled)| !disabled).count() {
        press(harness, Key::ArrowDown);
    }
    press(harness, Key::Enter);
}

fn sign_outs(harness: &Harness<'_, App>) -> Vec<Element> {
    let mut todo: Vec<&Element> = harness.state().document().open_page().expect("a page").body.iter().collect();
    let mut found = Vec::new();
    while let Some(el) = todo.pop() {
        if el.tag == Tag::SignOut {
            found.push(el.clone());
        }
        todo.extend(el.children.iter());
    }
    found
}

#[test]
fn sign_out_is_in_the_insert_menu_and_is_not_offered_without_a_provider() {
    let mut harness = open_site(slice_site());
    harness.state_mut().document_mut().select(Some(vec![1, 1])).expect("selects");
    harness.run();
    open_insert(&mut harness);
    assert!(harness.get_by_role_and_label(Role::MenuItem, "Sign out button").accesskit_node().is_disabled(), "no way to sign in yet");
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::Escape);
    assert!(sign_outs(&harness).is_empty());
    let mut site = slice_site();
    site.backend.auth = vec![n3xu5()];
    let mut harness = open_site(site);
    harness.state_mut().document_mut().select(Some(vec![1, 1])).expect("selects");
    harness.run();
    insert(&mut harness, "Sign out button");
    let found = sign_outs(&harness);
    assert_eq!(found.len(), 1, "{}", status(&harness));
    assert_eq!(found[0].text.as_deref(), Some("Sign out"));
}

fn here() -> Provider {
    Provider { id: "here".into(), kind: ProviderKind::Local { sign_up: SignUp::Closed }, label: "Sign in here".into() }
}

#[test]
fn accounts_on_this_site_and_who_may_make_one_are_chosen_by_keyboard() {
    let mut harness = loaded(vec![n3xu5()], &[]);
    walk_to(&mut harness, "Sign in with n3xu5");
    press(&mut harness, Key::Enter);
    choose(&mut harness, "Kind", "Accounts on this site (name and password)");
    assert_eq!(status(&harness), "The provider n3xu5 now signs people in through accounts on this site (name and password)");
    assert_eq!(backend(&harness).auth[0].kind, ProviderKind::Local { sign_up: SignUp::Closed });
    // The choice, its three sentences, how the codes are made, and the loss that can't be undone, all in words.
    harness.get_by_role_and_label(Role::ComboBox, "Who may make an account");
    harness.get_by_label_contains("Only people I give a code to: I make a code for one name");
    harness.get_by_label_contains("Anyone with an invite code: I make invite codes");
    harness.get_by_label_contains("Anyone: anyone who finds the site can make an account");
    harness.get_by_label_contains("webcraft-cli people add <name>");
    harness.get_by_label_contains("webcraft-cli people invite");
    harness.get_by_label_contains("There is no email");
    // No client id or secret: a local provider has none.
    assert!(harness.query_by_label_contains("WEBCRAFT_AUTH_N3XU5_SECRET").is_none());
    choose(&mut harness, "Who may make an account", "Anyone with an invite code");
    assert_eq!(backend(&harness).auth[0].kind, ProviderKind::Local { sign_up: SignUp::Invite });
    choose(&mut harness, "Who may make an account", "Anyone");
    assert_eq!(backend(&harness).auth[0].kind, ProviderKind::Local { sign_up: SignUp::Open });
    choose(&mut harness, "Who may make an account", "Only people I give a code to");
    assert_eq!(backend(&harness).auth[0].kind, ProviderKind::Local { sign_up: SignUp::Closed });
}

#[test]
fn a_second_provider_of_accounts_is_greyed_out_with_the_reason() {
    let mut harness = loaded(vec![here(), n3xu5()], &[]);
    walk_to(&mut harness, "Sign in with n3xu5");
    press(&mut harness, Key::Enter);
    let who = harness.get_by_role_and_label(Role::ComboBox, "Who may make an account");
    assert!(who.accesskit_node().is_disabled(), "greyed out");
    harness.get_by_label_contains("already has accounts on this site");
    // And the kind can't be chosen: the entry isn't there, so nothing is refused after the fact.
    tab_to(&mut harness, Role::ComboBox, "Kind");
    press(&mut harness, Key::Enter);
    assert!(!has(&harness, Role::Button, "Accounts on this site (name and password)"));
    press(&mut harness, Key::Escape);
    assert_eq!(backend(&harness).auth.iter().filter(|p| p.is_local()).count(), 1);
}
