//! The Publish area (WC-16d) by keyboard: connecting a host, making a draft, going live and putting a version back (each only
//! through its confirmation), getting notes, disconnecting; with the folder provider on a real folder and the Cloudflare
//! provider against a stand-in server. The keychain is in memory. No test reaches the real Cloudflare.

mod common;

#[path = "../../publish/tests/common/mod.rs"]
mod stand_in;

// The in-memory git repository and the GitHub and Forgejo APIs of it, and the server they run on (WC-16f2), as the publish crate's own tests use them.
#[path = "../../publish/tests/gitrepo/mod.rs"]
mod gitrepo;
#[path = "../../publish/tests/standin/mod.rs"]
mod standin;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use common::{Log, editor, focused_role, press};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Element, HostRef, Page, Site, Tag, Theme};
use webcraft_publish::{Memory, Secret, TokenStore, secrets};
use webcraft_ui::{App, CommandRef, TOOLS};

fn site() -> Site {
    Site {
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: "Chair Co.".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Heading(1), "Headline").with_text("Chairs")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        theme: Theme::default(),
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("webcraft-ui-publish-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn open(host: Option<HostRef>) -> (Harness<'static, App>, Rc<RefCell<Log>>) {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(Document::new(Site { host, ..site() }), None);
    harness.run();
    (harness, log)
}

fn view_publish(harness: &mut Harness<'_, App>) {
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.publish"));
    harness.run();
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn button(harness: &Harness<'_, App>, label: &str) -> bool {
    harness.query_by_role_and_label(Role::Button, label).is_some()
}

fn click(harness: &mut Harness<'_, App>, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).click();
    harness.run_steps(4);
}

fn enabled(harness: &Harness<'_, App>, label: &str) -> bool {
    !harness.get_by_role_and_label(Role::Button, label).accesskit_node().is_disabled()
}

fn type_in(harness: &mut Harness<'_, App>, label: &str, text: &str) {
    let role = if label == "API token" { Role::PasswordInput } else { Role::TextInput };
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run();
}

/// A folder host as Connect a host leaves it: the folder marked as this host's.
fn folder_host(dir: &Path) -> HostRef {
    webcraft_publish::folder::Folder::claim(dir, "chairs").expect("claim the folder");
    HostRef::Folder { id: "chairs".into(), path: dir.display().to_string(), gate: false, live_at_top: false, public: None }
}

/// The text of every node in the accessibility tree: labels, values and descriptions.
fn tree_text(harness: &Harness<'_, App>) -> String {
    let mut out = String::new();
    for node in harness.root().children_recursive() {
        let n = node.accesskit_node();
        out.push_str(&n.label().unwrap_or_default());
        out.push('\n');
        out.push_str(&n.value().unwrap_or_default());
        out.push('\n');
        out.push_str(&n.description().unwrap_or_default());
        out.push('\n');
    }
    out
}

fn rows(harness: &Harness<'_, App>) -> Vec<String> {
    harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .filter_map(|n| n.accesskit_node().label())
        .collect()
}

/// The version rows: "1: live (…)" with the time cut off, so the tests don't depend on the clock.
fn versions(harness: &Harness<'_, App>) -> Vec<String> {
    rows(harness)
        .into_iter()
        .filter(|r| r.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(|r| r.split(" (").next().unwrap_or("").to_owned())
        .collect()
}

/// Clicks the version row whose name starts with `prefix` (the time after it changes).
fn click_row(harness: &mut Harness<'_, App>, prefix: &str) {
    harness
        .root()
        .children_recursive()
        .find(|n| n.accesskit_node().role() == Role::ListBoxOption && n.accesskit_node().label().is_some_and(|l| l.starts_with(prefix)))
        .unwrap_or_else(|| panic!("no row starts with {prefix:?}: {:?}", rows(harness)))
        .click();
    harness.run();
}

fn into_versions_list(harness: &mut Harness<'_, App>) {
    for _ in 0..12 {
        press(harness, Key::F6);
        if focused_role(harness).is_some_and(|(role, name)| role == Role::Heading && name == "Publish") {
            break;
        }
    }
    for _ in 0..12 {
        press(harness, Key::Tab);
        if focused_role(harness).is_some_and(|(role, _)| role == Role::ListBoxOption) {
            return;
        }
    }
    panic!("the versions list never had the keyboard: {:?}", focused_role(harness));
}

#[test]
fn the_area_is_hidden_until_chosen_and_with_no_host_it_offers_to_connect_one() {
    let (mut harness, _log) = open(None);
    assert!(harness.query_by_role_and_label(Role::Region, "Publish").is_none());
    view_publish(&mut harness);
    harness.get_by_role_and_label(Role::Region, "Publish");
    harness.get_by_role_and_label(Role::Heading, "Publish");
    harness.get_by_label("No host is connected. A host is where the site is published: a folder, a server over SFTP, a WebDAV folder, an S3-style bucket, or Cloudflare.");
    assert!(button(&harness, "Connect a host…"));
    assert!(!button(&harness, "Make a draft"), "nothing to make a draft on");
    // F6 reaches it.
    for _ in 0..8 {
        press(&mut harness, Key::F6);
        if focused_role(&harness) == Some((Role::Heading, "Publish".to_owned())) {
            return;
        }
    }
    panic!("F6 never reached the Publish area");
}

#[test]
fn the_connect_dialog_takes_the_keyboard_and_gives_it_back_on_escape() {
    let (mut harness, _log) = open(None);
    view_publish(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Connect a host…").focus();
    harness.run();
    press(&mut harness, Key::Enter);
    harness.get_by_role_and_label(Role::Dialog, "Connect a host");
    assert_eq!(focused_role(&harness), Some((Role::RadioButton, "A folder".to_owned())), "focus moves into the dialog");
    assert!(harness.state().dialog_open());
    assert!(!enabled(&harness, "Connect"), "Connect waits for a passing test");
    press(&mut harness, Key::Escape);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Connect a host").is_none());
    assert_eq!(focused_role(&harness), Some((Role::Heading, "Publish".to_owned())), "focus goes back to the area");
    assert_eq!(status(&harness), "Cancelled.");
    assert!(harness.state().document().site().host.is_none());
}

#[test]
fn a_folder_is_connected_by_testing_it_first() {
    let dir = scratch("connect");
    let (mut harness, log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    type_in(&mut harness, "Folder", &dir.display().to_string());
    click(&mut harness, "Test the connection");
    assert!(status(&harness).starts_with("The folder can be used."), "{}", status(&harness));
    assert!(enabled(&harness, "Connect"));
    assert_eq!(log.borrow().published, ["connect"]);
    assert!(harness.state().document().site().host.is_none(), "not kept until Connect");
    click(&mut harness, "Connect");
    assert!(harness.query_by_role_and_label(Role::Dialog, "Connect a host").is_none());
    let host = harness.state().document().site().host.clone().expect("host");
    assert!(matches!(&host, HostRef::Folder { path, .. } if *path == dir.display().to_string()));
    assert!(harness.state().is_edited(), "the site file holds the host");
    assert!(status(&harness).starts_with("Connected to the folder"), "{}", status(&harness));
    harness.get_by_label(&format!("Published to the folder {}", dir.display()));
    assert_eq!(focused_role(&harness), Some((Role::Heading, "Publish".to_owned())));
    assert_eq!(log.borrow().published, ["connect", "versions"], "the versions are asked for once it is connected");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_that_is_not_there_is_a_sentence_in_the_dialog_and_connect_stays_off() {
    let (mut harness, log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    type_in(&mut harness, "Folder", "/no/such/folder/for/webcraft");
    click(&mut harness, "Test the connection");
    assert!(status(&harness).starts_with("The folder can't be used"), "{}", status(&harness));
    assert!(!enabled(&harness, "Connect"));
    assert_eq!(log.borrow().keychain.count(), 0);
}

#[test]
fn a_draft_goes_live_only_through_its_confirmation_and_an_older_version_comes_back_the_same_way() {
    let dir = scratch("flow");
    let (mut harness, log) = open(Some(folder_host(&dir)));
    view_publish(&mut harness);
    click(&mut harness, "Make a draft");
    assert!(status(&harness).starts_with("Made draft 1. Its link:"), "{}", status(&harness));
    assert!(dir.join("drafts/1/index.html").exists());
    assert!(!dir.join("live").exists(), "a draft is not live");
    harness.get_by_label_contains("Draft 1 link: ");
    assert!(button(&harness, "Copy link"));
    assert_eq!(versions(&harness), ["1: draft, waiting for approval"]);
    assert!(enabled(&harness, "Make live") && !enabled(&harness, "Put back"), "a draft can go live, and was never live to be put back");

    // By keyboard: Enter on the draft asks first. The question names what goes live, and the keyboard starts on Cancel.
    into_versions_list(&mut harness);
    press(&mut harness, Key::Enter);
    harness.get_by_role_and_label(Role::AlertDialog, "Make live");
    harness.get_by_label("Make draft 1 of Chair Co. the live site?");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())));
    press(&mut harness, Key::Enter);
    assert!(harness.query_by_role_and_label(Role::AlertDialog, "Make live").is_none());
    assert!(!log.borrow().published.contains(&"promote"), "Cancel promotes nothing");
    assert!(!dir.join("live").exists());
    assert_eq!(focused_role(&harness), Some((Role::Heading, "Publish".to_owned())), "the keyboard goes back to the area");

    // Esc cancels too.
    into_versions_list(&mut harness);
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::Escape);
    assert!(!log.borrow().published.contains(&"promote"));
    assert_eq!(status(&harness), "Cancelled.");

    // Tab to the confirming button, Enter: it goes live.
    into_versions_list(&mut harness);
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Make draft 1 live".to_owned())));
    press(&mut harness, Key::Enter);
    harness.run_steps(4);
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "promote").count(), 1);
    assert_eq!(status(&harness), "Draft 1 is now the live site.");
    assert!(std::fs::read_to_string(dir.join("live/index.html")).expect("live").contains("Chairs"));
    assert!(!std::fs::read_to_string(dir.join("live/index.html")).expect("live").contains("data-review"), "the live site has no review layer");
    assert_eq!(versions(&harness), ["1: live"]);
    assert!(!enabled(&harness, "Make live") && !enabled(&harness, "Put back"), "the live version has nothing to ask");

    // A second draft, with other words, made live; then the first put back.
    harness
        .state_mut()
        .document_mut()
        .apply(webcraft_edit::Command::SetText { path: vec![0], text: Some("Better chairs".into()), group: None })
        .expect("edit");
    harness.run();
    click(&mut harness, "Make a draft");
    assert_eq!(versions(&harness), ["2: draft, waiting for approval", "1: live"]);
    click_row(&mut harness, "2: draft, waiting for approval");
    click(&mut harness, "Make live");
    harness.get_by_label("Make draft 2 of Chair Co. the live site?");
    click(&mut harness, "Make draft 2 live");
    assert_eq!(versions(&harness), ["2: live", "1: was live"]);
    assert!(std::fs::read_to_string(dir.join("live/index.html")).expect("live").contains("Better chairs"));

    click_row(&mut harness, "1: was live");
    assert!(enabled(&harness, "Put back") && !enabled(&harness, "Make live"));
    click(&mut harness, "Put back");
    harness.get_by_role_and_label(Role::AlertDialog, "Put back");
    harness.get_by_label("Put version 1 of Chair Co. back as the live site?");
    assert!(!log.borrow().published.contains(&"restore"), "asking restores nothing");
    click(&mut harness, "Put version 1 back");
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "restore").count(), 1);
    assert_eq!(versions(&harness), ["2: was live", "1: live"]);
    let live = std::fs::read_to_string(dir.join("live/index.html")).expect("live");
    assert!(live.contains("Chairs") && !live.contains("Better"));
    assert_eq!(status(&harness), "Version 1 is back as the live site.");
    let _ = std::fs::remove_dir_all(&dir);
}

fn notes_file(page: &str, reader: &str, fill: &str) -> String {
    serde_json::json!({
        "format": "webcraft-review-notes", "version": 1, "site": "chair-co", "page": page, "sentAt": "2026-11-28T10:00:00Z",
        "name": reader, "general": "", "fills": {"headline": fill}, "answers": {}, "notes": {}, "uploads": []
    })
    .to_string()
}

#[test]
fn get_notes_reads_the_hosts_snapshots_into_the_notes_area() {
    let dir = scratch("notes");
    std::fs::create_dir_all(dir.join("notes")).expect("mkdir");
    std::fs::write(dir.join("notes/sam.json"), notes_file("index", "Sam", "Better chairs")).expect("write");
    std::fs::write(dir.join("notes/bad.json"), "not notes at all").expect("write");
    // A site with a blank to fill, so the note is a proposal.
    let mut with_blank = site();
    with_blank.pages[0].body[0].review = Some(webcraft_model::ReviewMark::Fill { id: "headline".into(), label: "Headline".into() });
    with_blank.host = Some(folder_host(&dir));
    let (mut harness, log) = editor();
    harness.state_mut().open_document(Document::new(with_blank), None);
    harness.run();
    view_publish(&mut harness);
    assert!(harness.query_by_role_and_label(Role::Region, "Notes").is_none());
    click(&mut harness, "Get notes");
    assert_eq!(log.borrow().published, ["notes"]);
    let said = status(&harness);
    assert!(said.starts_with("Opened 1 file of notes. 1 note is waiting."), "{said}");
    harness.get_by_role_and_label(Role::Heading, "Notes (1)");
    assert!(rows(&harness).iter().any(|r| r.contains("Blank: Headline: Better chairs")), "{:?}", rows(&harness));
    // Nothing was applied on its own.
    assert_eq!(harness.state().document().site().pages[0].body[0].text.as_deref(), Some("Chairs"));
    // Asking again changes nothing: the newest of each reader and page is the one.
    click(&mut harness, "Get notes");
    harness.get_by_role_and_label(Role::Heading, "Notes (1)");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_host_with_no_notes_says_so() {
    let dir = scratch("nonotes");
    let (mut harness, _log) = open(Some(folder_host(&dir)));
    view_publish(&mut harness);
    click(&mut harness, "Get notes");
    assert_eq!(status(&harness), "The host has no notes.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disconnecting_asks_first_then_removes_every_secret_and_the_host() {
    let dir = scratch("disconnect");
    let (mut harness, log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    type_in(&mut harness, "Folder", &dir.display().to_string());
    type_in(&mut harness, "Shared word (optional)", "blue-door");
    click(&mut harness, "Test the connection");
    click(&mut harness, "Connect");
    assert_eq!(log.borrow().keychain.count(), 1, "the shared word is in the keychain");
    let host = harness.state().document().site().host.clone().expect("host");
    assert!(log.borrow().keychain.has(&secrets::handle(&host, secrets::GATE)));

    click(&mut harness, "Disconnect");
    harness.get_by_role_and_label(Role::AlertDialog, "Disconnect");
    harness.get_by_label("Disconnect Chair Co. from its host?");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())));
    press(&mut harness, Key::Enter);
    assert!(harness.state().document().site().host.is_some(), "Cancel keeps it");
    assert_eq!(log.borrow().keychain.count(), 1);

    click(&mut harness, "Disconnect");
    click(&mut harness, "Yes, disconnect");
    assert!(harness.state().document().site().host.is_none());
    assert_eq!(log.borrow().keychain.count(), 0, "the keychain entries are gone");
    assert!(status(&harness).starts_with("Disconnected."), "{}", status(&harness));
    harness.get_by_label("No host is connected. A host is where the site is published: a folder, a server over SFTP, a WebDAV folder, an S3-style bucket, or Cloudflare.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_keychain_is_said_plainly_in_the_dialog() {
    let dir = scratch("nokeychain");
    let (mut harness, log) = open(None);
    log.borrow_mut().keychain = Memory::missing("no Secret Service on this machine");
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    type_in(&mut harness, "Folder", &dir.display().to_string());
    // A folder with no shared word needs no keychain, so a machine with none connects it all the same.
    click(&mut harness, "Test the connection");
    assert!(status(&harness).starts_with("The folder can be used."), "{}", status(&harness));
    assert!(enabled(&harness, "Connect"));
    // A shared word has to be kept somewhere, and that is said.
    type_in(&mut harness, "Shared word (optional)", "blue-door");
    click(&mut harness, "Test the connection");
    let said = status(&harness);
    assert!(said.contains("no keychain") && said.contains("no Secret Service on this machine"), "{said}");
    assert!(!enabled(&harness, "Connect"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cloudflare_is_connected_with_a_token_that_is_never_shown_and_removed_on_cancel() {
    let server = stand_in::StandIn::start();
    let (mut harness, log) = open(None);
    log.borrow_mut().endpoints = Some(webcraft_publish::cloudflare::Endpoints::stand_in(&server.base).expect("stand-in"));
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    harness.get_by_role_and_label(Role::RadioButton, "Cloudflare").click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::TextInput, "Worker name");
    type_in(&mut harness, "Account id", stand_in::ACCOUNT);
    // The suggested Worker name comes from the site's name.
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Worker name").accesskit_node().value().as_deref(), Some("chair-co"));
    harness.get_by_label_contains("Workers Scripts Edit, Workers R2 Storage Edit and Account Settings Read");
    type_in(&mut harness, "API token", stand_in::TOKEN);
    assert!(!tree_text(&harness).contains(stand_in::TOKEN), "a password field is not read out");
    click(&mut harness, "Test the connection");
    let said = status(&harness);
    assert!(said.starts_with("Connected to Cloudflare."), "{said}");
    assert_eq!(log.borrow().keychain.count(), 2, "token and read key are kept");
    assert!(!tree_text(&harness).contains(stand_in::TOKEN));
    assert!(!said.contains(stand_in::TOKEN));
    harness.get_by_label("The token is kept in the keychain.");
    assert_eq!(
        harness.get_by_role_and_label(Role::PasswordInput, "API token").accesskit_node().value().unwrap_or_default(),
        "",
        "the field is cleared"
    );

    // Cancel: the tested host's secrets are removed again.
    press(&mut harness, Key::Escape);
    harness.run_steps(2);
    assert_eq!(log.borrow().keychain.count(), 0);
    assert!(harness.state().document().site().host.is_none());

    // Again, kept this time.
    click(&mut harness, "Connect a host…");
    harness.get_by_role_and_label(Role::RadioButton, "Cloudflare").click();
    harness.run_steps(2);
    type_in(&mut harness, "Account id", stand_in::ACCOUNT);
    type_in(&mut harness, "API token", stand_in::TOKEN);
    click(&mut harness, "Test the connection");
    click(&mut harness, "Connect");
    let host = harness.state().document().site().host.clone().expect("host");
    assert!(matches!(&host, HostRef::Cloudflare { account, worker, .. } if account == stand_in::ACCOUNT && worker == "chair-co"));
    let file = harness.state().document().to_json().expect("json");
    assert!(!file.contains(stand_in::TOKEN), "no token in the site file");
    let key = log.borrow().keychain.get(&secrets::handle(&host, secrets::READ_KEY)).expect("get").expect("there");
    assert!(!file.contains(key.expose()), "no read key in the site file");
    assert!(!tree_text(&harness).contains(stand_in::TOKEN) && !tree_text(&harness).contains(key.expose()));
    harness.get_by_label_contains("Published to Cloudflare, Worker chair-co");

    // A draft, made live through its confirmation: the stand-in saw one deployment, at 100%.
    click(&mut harness, "Make a draft");
    assert!(status(&harness).starts_with("Made draft 1. Its link: http://127.0.0.1:"), "{}", status(&harness));
    assert!(status(&harness).ends_with("/_draft/"));
    assert!(server.requests().iter().all(|r| !(r.method == "POST" && r.path().ends_with("/deployments"))), "a draft deploys nothing");
    click(&mut harness, "Make live");
    harness.get_by_label("Make draft 1 of Chair Co. the live site?");
    assert!(server.requests().iter().all(|r| !(r.method == "POST" && r.path().ends_with("/deployments"))), "the question deploys nothing");
    click(&mut harness, "Make draft 1 live");
    let deployments: Vec<_> = server.requests().into_iter().filter(|r| r.method == "POST" && r.path().ends_with("/deployments")).collect();
    assert_eq!(deployments.len(), 1);
    assert_eq!(deployments[0].json()["versions"][0]["percentage"], 100);
    assert_eq!(versions(&harness), ["1: live"]);

    // The Disconnect confirmation names the host's secrets going; confirming removes both.
    click(&mut harness, "Disconnect");
    click(&mut harness, "Yes, disconnect");
    assert_eq!(log.borrow().keychain.count(), 0);
    // No request carried the token anywhere but Authorization.
    for r in server.requests() {
        assert!(!r.all_but_authorization().contains(stand_in::TOKEN), "{} {}", r.method, r.target);
    }
}

#[test]
fn a_worker_that_does_not_exist_is_made_only_after_a_confirmation() {
    let server = stand_in::StandIn::start();
    server.state.lock().expect("lock").worker_exists = false;
    let (mut harness, log) = open(None);
    log.borrow_mut().endpoints = Some(webcraft_publish::cloudflare::Endpoints::stand_in(&server.base).expect("stand-in"));
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    harness.get_by_role_and_label(Role::RadioButton, "Cloudflare").click();
    harness.run_steps(2);
    type_in(&mut harness, "Account id", stand_in::ACCOUNT);
    type_in(&mut harness, "API token", stand_in::TOKEN);
    click(&mut harness, "Test the connection");
    assert!(status(&harness).contains("doesn't exist yet"), "{}", status(&harness));
    click(&mut harness, "Connect");
    click(&mut harness, "Make a draft");
    harness.get_by_role_and_label(Role::AlertDialog, "Make the Worker");
    assert!(server.requests().iter().all(|r| r.method != "PUT"), "nothing is made before the yes");
    press(&mut harness, Key::Escape);
    assert!(server.requests().iter().all(|r| r.method != "PUT"));
    click(&mut harness, "Make a draft");
    click(&mut harness, "Make the Worker");
    assert_eq!(server.requests().iter().filter(|r| r.method == "PUT").count(), 1);
    assert!(status(&harness).starts_with("Made draft 2."), "the placeholder is version 1: {}", status(&harness));
}

#[test]
fn no_command_shortcut_menu_or_tool_goes_live_or_puts_back() {
    let dir = scratch("nopath");
    let (mut harness, log) = open(Some(folder_host(&dir)));
    view_publish(&mut harness);
    click(&mut harness, "Make a draft");
    click(&mut harness, "Refresh versions");
    let ctx = harness.ctx.clone();
    // No command of the menus or shortcuts names them.
    for id in ["publish.promote", "publish.restore", "view.promote", "file.publish", "publish.make_live", "publish.put_back", "view.publish.promote"]
    {
        harness.state_mut().run_command(&ctx, &CommandRef::new(id));
        harness.run();
    }
    // No tool of an agent does.
    // The only tools that name going live or going back are the two that only ask (WC-16e).
    for tool in TOOLS.iter().filter(|t| !matches!(**t, "ask_to_publish" | "ask_to_put_back" | "publish_status")) {
        assert!(!tool.contains("promote") && !tool.contains("restore") && !tool.contains("live") && !tool.contains("publish"), "{tool}");
    }
    let guesses = ["promote", "restore", "make_live", "put_back", "publish", "approve"];
    for tool in TOOLS.iter().copied().chain(guesses) {
        let _ = harness.state_mut().control(tool, &serde_json::json!({"version": "1", "draft": "1", "id": "1"}));
        harness.run();
    }
    for tool in ["promote", "restore", "make_live", "put_back", "publish", "approve"] {
        assert!(harness.state_mut().control(tool, &serde_json::json!({})).is_err(), "{tool} must be unknown");
    }
    // Keys on the area open a question and nothing else: Enter on a row, with no dialog open, asks.
    into_versions_list(&mut harness);
    press(&mut harness, Key::Enter);
    harness.get_by_role_and_label(Role::AlertDialog, "Make live");
    press(&mut harness, Key::Escape);
    let kinds = log.borrow().published.clone();
    assert!(!kinds.contains(&"promote") && !kinds.contains(&"restore") && !kinds.contains(&"set_up"), "{kinds:?}");
    assert!(!dir.join("live").exists());
    // While the question is open, the menus and shortcuts wait.
    into_versions_list(&mut harness);
    press(&mut harness, Key::Enter);
    assert!(harness.state().dialog_open());
    press_with_ctrl(&mut harness, Key::S);
    assert!(harness.state().dialog_open(), "the question stays");
    press(&mut harness, Key::Escape);
    let _ = std::fs::remove_dir_all(&dir);
}

fn press_with_ctrl(harness: &mut Harness<'_, App>, key: Key) {
    harness.key_press_modifiers(Modifiers::CTRL, key);
    harness.run();
}

#[test]
fn another_document_forgets_the_area_and_a_tested_host_is_not_left_in_the_keychain() {
    let dir = scratch("reset");
    let (mut harness, log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    type_in(&mut harness, "Folder", &dir.display().to_string());
    type_in(&mut harness, "Shared word (optional)", "blue-door");
    click(&mut harness, "Test the connection");
    assert_eq!(log.borrow().keychain.count(), 1);
    harness.state_mut().open_document(Document::new(site()), None);
    harness.run_steps(2);
    assert_eq!(log.borrow().keychain.count(), 0, "a host that was only tested is forgotten when the document goes");
    assert!(!harness.state().dialog_open());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn editing_a_field_after_a_test_forgets_the_test() {
    let dir = scratch("edited");
    let (mut harness, log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    type_in(&mut harness, "Folder", &dir.display().to_string());
    type_in(&mut harness, "Shared word (optional)", "blue-door");
    click(&mut harness, "Test the connection");
    assert!(enabled(&harness, "Connect"));
    type_in(&mut harness, "Folder", "x");
    harness.run_steps(2);
    assert!(!enabled(&harness, "Connect"), "what was tested is not what is typed");
    assert_eq!(log.borrow().keychain.count(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nothing_secret_is_in_a_message_or_the_tree_after_an_error() {
    let server = stand_in::StandIn::start();
    server.state.lock().expect("lock").force = Some((
        403,
        format!("{{\"success\":false,\"errors\":[{{\"code\":9109,\"message\":\"bad token {} Bearer {}\"}}]}}", stand_in::TOKEN, stand_in::TOKEN),
    ));
    let (mut harness, log) = open(None);
    log.borrow_mut().endpoints = Some(webcraft_publish::cloudflare::Endpoints::stand_in(&server.base).expect("stand-in"));
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    harness.get_by_role_and_label(Role::RadioButton, "Cloudflare").click();
    harness.run_steps(2);
    type_in(&mut harness, "Account id", stand_in::ACCOUNT);
    type_in(&mut harness, "API token", stand_in::TOKEN);
    click(&mut harness, "Test the connection");
    assert!(status(&harness).contains("didn't accept the token"), "{}", status(&harness));
    assert!(!status(&harness).contains(stand_in::TOKEN));
    assert!(!tree_text(&harness).contains(stand_in::TOKEN));
    assert!(log.borrow().told.iter().all(|t| !t.contains(stand_in::TOKEN)));
    assert_eq!(log.borrow().keychain.count(), 0, "a failed test keeps nothing");
    assert!(!enabled(&harness, "Connect"));
}

#[test]
fn an_older_site_file_without_a_host_opens_and_one_with_a_host_round_trips() {
    let dir = scratch("roundtrip");
    let (harness, _log) = open(Some(folder_host(&dir)));
    let text = harness.state().document().to_json().expect("json");
    assert!(text.contains("\"provider\": \"folder\""));
    let again = Document::open_json(&text).expect("opens");
    assert_eq!(again.site().host, Some(folder_host(&dir)));
    let old = text.replace(
        &format!(
            ",\n    \"host\": {}",
            serde_json::to_string_pretty(&serde_json::json!({"provider": "folder", "id": "chairs", "path": dir.display().to_string()}))
                .expect("json")
                .replace('\n', "\n    ")
        ),
        "",
    );
    assert!(Document::open_json(&old).is_ok());
    let _ = Secret::new("");
    let _: &dyn TokenStore = &Memory::new();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cancel_works_while_a_request_waits_and_what_a_cancelled_test_kept_is_removed() {
    let dir = scratch("slow");
    let (mut harness, log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    type_in(&mut harness, "Folder", &dir.display().to_string());
    type_in(&mut harness, "Shared word (optional)", "blue-door");
    // The keychain (or the host) is slow: the request is held.
    log.borrow_mut().hold_publish = true;
    click(&mut harness, "Test the connection");
    harness.run_steps(5);
    assert_eq!(status(&harness), "Testing the connection…", "the status line says what it waits on, and keeps saying it");
    assert!(!enabled(&harness, "Test the connection"), "no second request while one waits");
    assert!(enabled(&harness, "Cancel"), "Cancel is not held up by the request");

    // Cancel by keyboard: Tab to it, Enter.
    for _ in 0..16 {
        if focused_role(&harness) == Some((Role::Button, "Cancel".to_owned())) {
            break;
        }
        press(&mut harness, Key::Tab);
    }
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())));
    press(&mut harness, Key::Enter);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Connect a host").is_none(), "the dialog closed");
    assert_eq!(status(&harness), "Cancelled.");
    // The keyboard is back in the Publish area, and Connect a host works again at once.
    assert_eq!(focused_role(&harness), Some((Role::Heading, "Publish".to_owned())));
    assert!(enabled(&harness, "Connect a host…"), "a request nobody waits for doesn't hold the area");

    // The slow request finally answers, connected; nobody is waiting, so what it kept is removed again.
    log.borrow_mut().hold_publish = false;
    log.borrow_mut().release_publish();
    harness.run_steps(6);
    assert!(harness.state().document().site().host.is_none(), "a cancelled test connects nothing");
    assert_eq!(log.borrow().keychain.count(), 0, "the shared word it kept is gone");
    assert_eq!(log.borrow().published, ["connect", "disconnect"]);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------------------------------
// WC-16f1: the other hosts that hold files. Each kind is chosen and filled in by keyboard; nothing here reaches another computer
// (the refused connections are to port 1 on this one).

fn choose_kind(harness: &mut Harness<'_, App>, label: &str) {
    harness.get_by_role_and_label(Role::RadioButton, label).focus();
    harness.run();
    press(harness, Key::Space);
    harness.run();
    assert!(
        harness.get_by_role_and_label(Role::RadioButton, label).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True),
        "{label} is chosen"
    );
}

fn type_secret(harness: &mut Harness<'_, App>, label: &str, text: &str) {
    harness.get_by_role_and_label(Role::PasswordInput, label).focus();
    harness.run();
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run();
}

#[test]
fn the_connect_dialog_offers_five_kinds_and_each_says_which_address_shows_the_site() {
    let (mut harness, _log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    for kind in ["A folder", "A server over SFTP", "A WebDAV folder", "An S3-style bucket", "Cloudflare"] {
        harness.get_by_role_and_label(Role::RadioButton, kind);
    }
    for (kind, field) in [("A server over SFTP", "Server"), ("A WebDAV folder", "Folder address"), ("An S3-style bucket", "Bucket")] {
        choose_kind(&mut harness, kind);
        harness.get_by_role_and_label(Role::TextInput, field);
        let text = tree_text(&harness);
        assert!(
            text.contains("shows the site at its live folder")
                && text.contains("drafts/<number>-<random name>")
                && text.contains("anyone you give the link to can see the draft"),
            "{kind}: {text}"
        );
        let top = harness.get_by_role_and_label(Role::CheckBox, "Show the site at the top of the folder");
        top.focus();
        harness.run();
        press(&mut harness, Key::Space);
        harness.run();
        let text = tree_text(&harness);
        assert!(
            text.contains("itself shows the site") && text.contains("_webcraft") && text.contains("anyone you give the link to"),
            "{kind}: {text}"
        );
        press(&mut harness, Key::Space);
        harness.run();
    }
    press(&mut harness, Key::Escape);
}

#[test]
fn a_folder_with_the_site_at_its_top_is_connected_and_remembers_it() {
    let dir = scratch("top");
    let (mut harness, _log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    type_in(&mut harness, "Folder", &dir.display().to_string());
    let top = harness.get_by_role_and_label(Role::CheckBox, "Show the site at the top of the folder");
    top.focus();
    harness.run();
    press(&mut harness, Key::Space);
    harness.run();
    click(&mut harness, "Test the connection");
    assert!(status(&harness).starts_with("The folder can be used."), "{}", status(&harness));
    click(&mut harness, "Connect");
    let host = harness.state().document().site().host.clone().expect("host");
    assert!(matches!(&host, HostRef::Folder { live_at_top: true, .. }), "{host:?}");
    assert!(dir.join("_webcraft/.webcraft-host").exists() && !dir.join(".webcraft-host").exists(), "WebCraft's parts are under _webcraft/");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_webdav_host_that_cannot_be_reached_is_a_sentence_and_its_password_is_never_shown() {
    let (mut harness, log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    choose_kind(&mut harness, "A WebDAV folder");
    type_in(&mut harness, "Folder address", "http://127.0.0.1:1/dav");
    type_in(&mut harness, "User name (empty: none)", "doug");
    type_secret(&mut harness, "Password", "dav-pass-SECRET-123");
    assert!(!tree_text(&harness).contains("dav-pass-SECRET-123"), "a password field shows no text");
    click(&mut harness, "Test the connection");
    let said = status(&harness);
    assert!(said.contains("Couldn't reach the server"), "{said}");
    assert!(!said.contains("dav-pass-SECRET-123") && !tree_text(&harness).contains("dav-pass-SECRET-123"));
    assert!(!enabled(&harness, "Connect"));
    assert_eq!(log.borrow().published, ["connect"]);
    // A password over plain http to another computer is refused before anything is sent.
    type_in(&mut harness, "Folder address", "");
    harness.get_by_role_and_label(Role::TextInput, "Folder address").focus();
    harness.run();
    press_select_all_and_type(&mut harness, "http://dav.example.test/dav");
    click(&mut harness, "Test the connection");
    assert!(status(&harness).contains("https://"), "{}", status(&harness));
    press(&mut harness, Key::Escape);
}

fn press_select_all_and_type(harness: &mut Harness<'_, App>, text: &str) {
    press_with(harness, Modifiers::COMMAND, Key::A);
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run();
}

fn press_with(harness: &mut Harness<'_, App>, modifiers: Modifiers, key: Key) {
    harness.event(egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers });
    harness.event(egui::Event::Key { key, physical_key: Some(key), pressed: false, repeat: false, modifiers });
    harness.run();
}

#[test]
fn an_s3_host_says_what_is_wrong_and_never_shows_its_keys() {
    let (mut harness, _log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    choose_kind(&mut harness, "An S3-style bucket");
    type_in(&mut harness, "Service address", "http://127.0.0.1:1");
    type_in(&mut harness, "Region", "us-east-1");
    type_in(&mut harness, "Bucket", "my-bucket");
    type_secret(&mut harness, "Access key id", "AKIAUITESTKEY");
    type_secret(&mut harness, "Secret access key", "ui-secret-KEY-987");
    click(&mut harness, "Test the connection");
    // An address that is an IP needs path-style addressing, and the sentence says so.
    assert!(status(&harness).contains("path-style"), "{}", status(&harness));
    let checkbox = harness.get_by_role_and_label(Role::CheckBox, "Put the bucket in the address path (for MinIO and servers on an IP address)");
    checkbox.focus();
    harness.run();
    press(&mut harness, Key::Space);
    harness.run();
    click(&mut harness, "Test the connection");
    assert!(status(&harness).contains("Couldn't reach the server"), "{}", status(&harness));
    for secret in ["AKIAUITESTKEY", "ui-secret-KEY-987"] {
        assert!(!status(&harness).contains(secret) && !tree_text(&harness).contains(secret), "{secret}");
    }
    assert!(!enabled(&harness, "Connect"));
    press(&mut harness, Key::Escape);
    assert!(harness.state().document().site().host.is_none());
}

#[test]
fn an_sftp_host_with_a_hostile_name_is_refused_and_one_with_no_secret_never_asks_the_keychain() {
    let (mut harness, log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    choose_kind(&mut harness, "A server over SFTP");
    type_in(&mut harness, "Server", "-oProxyCommand=touch");
    type_in(&mut harness, "User name", "me");
    click(&mut harness, "Test the connection");
    assert!(status(&harness).contains("SFTP host"), "{}", status(&harness));
    assert!(!enabled(&harness, "Connect"));
    assert_eq!(log.borrow().keychain.count(), 0, "an SFTP host holds no secret, so the keychain is never asked");
    // A server on this computer that nobody listens on: sftp (or its absence) is reported in a sentence.
    harness.get_by_role_and_label(Role::TextInput, "Server").focus();
    harness.run();
    press_select_all_and_type(&mut harness, "localhost");
    type_in(&mut harness, "Port", "");
    harness.get_by_role_and_label(Role::TextInput, "Port").focus();
    harness.run();
    press_select_all_and_type(&mut harness, "1");
    click(&mut harness, "Test the connection");
    let said = status(&harness);
    assert!(said.contains("sftp"), "{said}");
    assert_eq!(log.borrow().keychain.count(), 0);
    assert!(!enabled(&harness, "Connect"));
    press(&mut harness, Key::Escape);
}

#[test]
fn a_click_on_a_version_row_only_selects_it_and_leaves_the_keyboard_there_so_enter_then_asks() {
    let dir = scratch("click-then-enter");
    let (mut harness, log) = open(Some(folder_host(&dir)));
    view_publish(&mut harness);
    click(&mut harness, "Make a draft");
    click_row(&mut harness, "1: draft, waiting for approval");
    // The pointer chose the row: nothing is asked yet, and the keyboard is on the row.
    assert!(harness.query_by_role_and_label(Role::AlertDialog, "Make live").is_none(), "a click alone must not open the question");
    assert_eq!(focused_role(&harness).map(|(role, _)| role), Some(Role::ListBoxOption), "{:?}", focused_role(&harness));
    // Enter asks, with the keyboard on Cancel; the same key press must not also answer it.
    press(&mut harness, Key::Enter);
    harness.get_by_role_and_label(Role::AlertDialog, "Make live");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())));
    assert_ne!(status(&harness), "Cancelled.");
    // Tab, Enter: confirms.
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::Enter);
    harness.run_steps(4);
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "promote").count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_folders_help_says_what_is_true_of_the_choice_made() {
    let (mut harness, _log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    choose_kind(&mut harness, "A folder");
    let text = tree_text(&harness);
    assert!(
        text.contains("drafts/<number>.") && text.contains("with no random name") && !text.contains("drafts/<number>-"),
        "a folder kept in its own live folder has no random names: {text}"
    );
    harness.get_by_role_and_label(Role::CheckBox, "Show the site at the top of the folder").focus();
    harness.run();
    press(&mut harness, Key::Space);
    harness.run();
    let text = tree_text(&harness);
    assert!(text.contains("A draft's link has a random name in it") && !text.contains("with no random name"), "{text}");
}

#[test]
fn a_name_that_ends_in_a_stop_gets_no_second_one() {
    assert_eq!(webcraft_ui::stop("Chair Co."), "Chair Co.");
    assert_eq!(webcraft_ui::stop("Chairs"), "Chairs.");
    assert_eq!(webcraft_ui::stop("Wow!"), "Wow!");
    assert_eq!(webcraft_ui::stop("Why?"), "Why?");
}

// ---- WC-16f2: git pages and Netlify ----

fn field_labels(harness: &Harness<'_, App>) -> Vec<String> {
    harness
        .root()
        .children_recursive()
        .filter(|n| matches!(n.accesskit_node().role(), Role::TextInput | Role::PasswordInput))
        .filter_map(|n| n.accesskit_node().label().map(|l| l.to_string()))
        .collect()
}

#[test]
fn the_connect_dialog_offers_the_git_hosts_and_netlify_with_their_steps_and_the_plain_privacy_line() {
    let (mut harness, _log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    for kind in ["A GitHub Pages branch", "A Forgejo or Gitea Pages branch", "Netlify"] {
        harness.get_by_role_and_label(Role::RadioButton, kind);
    }
    choose_kind(&mut harness, "A GitHub Pages branch");
    assert_eq!(
        field_labels(&harness),
        ["Owner", "Repository", "Branch", "Folder in the repository (empty: the top)", "Access token", "Shared word (optional)"]
    );
    let text = tree_text(&harness);
    for wanted in [
        "fine-grained personal access token",
        "this one repository only, with the permission Contents set to Read and write and nothing else",
        "Turning on Pages is your job",
        "WebCraft changes no setting of the repository",
        "never force-pushes and never touches a file it didn't write",
        "anyone with a draft's link can see it, and anyone who can read the repository can find it",
        "Choose a private repository if your plan allows private Pages",
        "Test the connection reads the branch and makes no commit",
    ] {
        assert!(text.contains(wanted), "{wanted}: {text}");
    }
    assert!(!text.contains("Show the site at the top of the folder"), "a branch always shows the site at its top");
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Branch").accesskit_node().value().as_deref(), Some("main"));
    assert!(harness.get_by_role_and_label(Role::PasswordInput, "Access token").accesskit_node().value().unwrap_or_default().is_empty());
    choose_kind(&mut harness, "A Forgejo or Gitea Pages branch");
    assert_eq!(
        field_labels(&harness),
        ["Server address", "Owner", "Repository", "Branch", "Folder in the repository (empty: the top)", "Access token", "Shared word (optional)"]
    );
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Server address").accesskit_node().value().as_deref(), Some("https://codeberg.org"));
    assert!(tree_text(&harness).contains("access token that can read and write repositories"));
    choose_kind(&mut harness, "Netlify");
    assert_eq!(field_labels(&harness), ["Site id or name", "Access token", "Shared word (optional)"]);
    let text = tree_text(&harness);
    for wanted in [
        "Netlify's tokens can't be limited to one site",
        "Make a separate Netlify account for this site",
        "replaces everything on the site",
        "anyone with the address can see it",
    ] {
        assert!(text.contains(wanted), "{wanted}: {text}");
    }
    press(&mut harness, Key::Escape);
    harness.get_by_label_contains("No host is connected");
}

#[test]
fn a_github_branch_is_connected_drafted_and_made_live_by_keyboard_with_the_token_never_shown() {
    let repo = gitrepo::Repo::with_readme("main");
    let server = standin::serve(gitrepo::github(repo.clone(), "doug", "chair-co"));
    let (mut harness, log) = open(None);
    log.borrow_mut().endpoints = Some(webcraft_publish::cloudflare::Endpoints::stand_in(&server.base).expect("stand-in"));
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    choose_kind(&mut harness, "A GitHub Pages branch");
    type_in(&mut harness, "Owner", "doug");
    type_in(&mut harness, "Repository", "chair-co");
    type_secret(&mut harness, "Access token", gitrepo::TOKEN);
    assert!(!tree_text(&harness).contains(gitrepo::TOKEN), "a password field is not read out");
    assert!(!enabled(&harness, "Connect"), "connecting waits for a passing test");
    click(&mut harness, "Test the connection");
    let said = status(&harness);
    assert!(said.contains("doug/chair-co") && said.contains("can be read and written"), "{said}");
    assert!(server.seen().iter().all(|r| r.method == "GET"), "testing commits nothing");
    assert_eq!(repo.lock().expect("lock").commits.len(), 1);
    assert_eq!(log.borrow().keychain.count(), 1, "the token is kept");
    assert!(!tree_text(&harness).contains(gitrepo::TOKEN) && !said.contains(gitrepo::TOKEN));
    harness.get_by_label("The token is kept in the keychain.");
    click(&mut harness, "Connect");
    let host = harness.state().document().site().host.clone().expect("host");
    assert!(matches!(&host, HostRef::GitHub { owner, repo, branch, .. } if owner == "doug" && repo == "chair-co" && branch == "main"), "{host:?}");
    assert!(!harness.state().document().to_json().expect("json").contains(gitrepo::TOKEN), "no token in the site file");
    harness.get_by_label_contains("Published to GitHub, the repository doug/chair-co, branch main");
    // A draft: three commits on the branch, every one by WebCraft, the README untouched.
    click(&mut harness, "Make a draft");
    assert!(status(&harness).starts_with("Made draft 1. Its link:"), "{}", status(&harness));
    click(&mut harness, "Make live");
    harness.get_by_label("Make draft 1 of Chair Co. the live site?");
    assert!(repo.lock().expect("lock").read("index.html").is_none(), "the question changes nothing");
    click(&mut harness, "Make draft 1 live");
    {
        let repo = repo.lock().expect("lock");
        assert!(repo.read("index.html").is_some_and(|h| h.contains("Chairs")), "{:?}", repo.files().keys().collect::<Vec<_>>());
        assert_eq!(repo.read("README.md").as_deref(), Some("# my site\n"));
        assert!(repo.messages().iter().all(|m| m.starts_with("WebCraft: ")) && repo.forces.iter().all(|f| !f));
    }
    assert_eq!(versions(&harness), ["1: live"]);
    for r in server.seen() {
        assert!(!r.everything().replace(&format!("Bearer {}", gitrepo::TOKEN), "").contains(gitrepo::TOKEN));
    }
    click(&mut harness, "Disconnect");
    click(&mut harness, "Yes, disconnect");
    assert_eq!(log.borrow().keychain.count(), 0);
}

#[test]
fn a_netlify_site_that_cannot_be_reached_or_a_token_that_is_refused_is_a_sentence_with_no_token() {
    let (mut harness, log) = open(None);
    log.borrow_mut().endpoints = Some(webcraft_publish::cloudflare::Endpoints::stand_in("http://127.0.0.1:1").expect("stand-in"));
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    choose_kind(&mut harness, "Netlify");
    click(&mut harness, "Test the connection");
    assert!(status(&harness).contains("Invalid site") || status(&harness).contains("site must be"), "{}", status(&harness));
    type_in(&mut harness, "Site id or name", "chair-co");
    type_secret(&mut harness, "Access token", "nfp-ui-token-SECRET-123");
    click(&mut harness, "Test the connection");
    let said = status(&harness);
    assert!(said.contains("Couldn't reach the server"), "{said}");
    assert!(!said.contains("nfp-ui-token-SECRET-123") && !tree_text(&harness).contains("nfp-ui-token-SECRET-123"));
    assert!(!enabled(&harness, "Connect"));
    assert_eq!(log.borrow().keychain.count(), 0, "a host that fails its test keeps nothing");
    press(&mut harness, Key::Escape);
    assert!(harness.state().document().site().host.is_none());
}

#[test]
fn connecting_a_folder_takes_an_optional_public_address_and_refuses_one_with_a_login() {
    let dir = scratch("public");
    let (mut harness, _log) = open(None);
    view_publish(&mut harness);
    click(&mut harness, "Connect a host…");
    type_in(&mut harness, "Folder", &dir.display().to_string());
    // The field is there for a host that can't know, and says what it is for.
    harness.get_by_label_contains("Where people see the site, so Status can check it");
    click(&mut harness, "Test the connection");
    type_in(&mut harness, "Public address (optional)", "https://user:pass@chairs.example.com/");
    click(&mut harness, "Connect");
    assert!(harness.query_by_role_and_label(Role::Dialog, "Connect a host").is_some(), "a refused address keeps the dialog open");
    harness.get_by_label_contains("The public address can't be used");
    assert!(harness.state().document().site().host.is_none());
    // Typing it again, properly: the test stands (the address changes nothing that was tested).
    harness.get_by_role_and_label(Role::TextInput, "Public address (optional)").focus();
    harness.run();
    harness.event(egui::Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(egui::Event::Text("https://chairs.example.com/".to_owned()));
    harness.run();
    click(&mut harness, "Connect");
    let host = harness.state().document().site().host.clone().expect("host");
    assert_eq!(host.public(), Some("https://chairs.example.com/"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_host_details_edit_the_public_address_later() {
    let dir = scratch("details");
    let (mut harness, _log) = open(Some(folder_host(&dir)));
    view_publish(&mut harness);
    harness.get_by_label_contains("Published to the folder");
    click(&mut harness, "Host details…");
    harness.get_by_role_and_label(Role::Dialog, "Host details");
    harness.get_by_label_contains("Where people see the site, so Status can check it");
    // The keyboard is already in the field.
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Public address (optional)".to_owned())));
    harness.event(egui::Event::Text("chairs.example.com".to_owned()));
    harness.run();
    click(&mut harness, "Save address");
    assert!(status(&harness).contains("public address can't be used"), "{}", status(&harness));
    harness.get_by_role_and_label(Role::Dialog, "Host details");
    assert_eq!(harness.state().document().site().host.as_ref().and_then(HostRef::public), None);
    harness.get_by_role_and_label(Role::TextInput, "Public address (optional)").focus();
    harness.run();
    harness.event(egui::Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(egui::Event::Text("https://chairs.example.com/".to_owned()));
    harness.run();
    press(&mut harness, Key::Enter);
    harness.run_steps(2);
    assert!(status(&harness).starts_with("Saved the public address."), "{}", status(&harness));
    assert!(harness.query_by_role_and_label(Role::Dialog, "Host details").is_none());
    assert_eq!(harness.state().document().site().host.as_ref().and_then(HostRef::public), Some("https://chairs.example.com/"));
    assert!(harness.state().is_edited());
    harness.get_by_label_contains("Public address: https://chairs.example.com/");
    // Escape leaves it as it was.
    click(&mut harness, "Host details…");
    press(&mut harness, Key::Escape);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Host details").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_host_that_reports_its_address_shows_it_and_leaves_it_alone_until_another_is_chosen() {
    let github = HostRef::GitHub {
        id: "g1".into(),
        owner: "doug".into(),
        repo: "site".into(),
        branch: "main".into(),
        folder: String::new(),
        gate: false,
        public: Some("https://doug.github.io/site/".into()),
    };
    let (mut harness, _log) = open(Some(github));
    view_publish(&mut harness);
    click(&mut harness, "Host details…");
    harness.get_by_label("Public address: https://doug.github.io/site/");
    assert!(harness.query_by_role_and_label(Role::TextInput, "Public address (optional)").is_none(), "not editable by default");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Use another address".to_owned())));
    click(&mut harness, "Use another address");
    harness.get_by_role_and_label(Role::TextInput, "Public address (optional)");
}

/// The chair picture's bytes: not text, so a draft that went through a string would show.
const PICTURE: [u8; 5] = [0x89, b'P', 0xff, 0x00, 0x80];

fn open_with_picture(dir: &Path) -> (Harness<'static, App>, Rc<RefCell<Log>>) {
    let (mut harness, log) = editor();
    let mut site = Site { host: Some(folder_host(dir)), ..site() };
    site.pages[0].body.push(Element::new(Tag::Img { src: "images/chair.png".into(), alt: webcraft_model::Alt::Text("A chair".into()) }, "Chair"));
    // A site that names a file has a folder: the document was saved beside it.
    harness.state_mut().open_document(Document::new(site), Some(dir.join("elsewhere/site.webcraft")));
    harness.run();
    (harness, log)
}

#[test]
fn a_draft_carries_the_pictures_the_pages_name() {
    let dir = scratch("assets");
    let (mut harness, log) = open_with_picture(&dir);
    log.borrow_mut().site_folder.insert("images/chair.png".to_owned(), PICTURE.to_vec());
    view_publish(&mut harness);
    click(&mut harness, "Make a draft");
    assert!(status(&harness).starts_with("Made draft 1."), "{}", status(&harness));
    assert_eq!(std::fs::read(dir.join("drafts/1/images/chair.png")).expect("review copy"), PICTURE);
    assert_eq!(std::fs::read(dir.join("staged/1/images/chair.png")).expect("plain copy"), PICTURE);
}

#[test]
fn a_missing_picture_stops_the_draft_with_a_problem_before_anything_is_sent() {
    let dir = scratch("assets-missing");
    let (mut harness, log) = open_with_picture(&dir);
    view_publish(&mut harness);
    click(&mut harness, "Make a draft");
    let said = status(&harness);
    assert!(said.contains("Can't make the draft yet"), "{said}");
    assert!(said.contains("images/chair.png isn't in the site's folder"), "{said}");
    assert!(!log.borrow().published.contains(&"draft"), "no request went to the host");
    assert!(!dir.join("drafts").exists());
}
