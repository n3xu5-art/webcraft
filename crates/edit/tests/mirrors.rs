//! WC-34: the commands for mirrors and for what an element is shown on (`docs/design.md` §26).

use serde_json::json;
use webcraft_edit::{Command, Document, EditError};
use webcraft_model::file::from_json;
use webcraft_model::{Mirror, Profile};

const LEDGER: &str = include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft");

fn doc() -> Document {
    Document::new(from_json(LEDGER).expect("opens"))
}

fn mirror(id: &str) -> Mirror {
    Mirror { id: id.into(), name: None, profile: Profile::None, sign_in: None, address: None }
}

#[test]
fn a_mirror_is_added_shown_on_and_undone_a_step_at_a_time() {
    let mut doc = doc();
    let before = doc.site().clone();
    doc.apply(Command::AddMirror { mirror: mirror("print") }).expect("adds");
    doc.apply(Command::SetShownOn { path: vec![1, 0], on: vec!["print".into(), "main".into()] }).expect("applies");
    assert_eq!(doc.site().pages[0].body[1].children[0].shown_on, ["print", "main"]);
    assert!(doc.undo() && doc.undo());
    assert_eq!(*doc.site(), before);
}

#[test]
fn a_new_id_follows_into_the_elements_and_a_mirror_still_shown_on_alone_stays() {
    let mut doc = doc();
    let onion = doc.site().mirrors[0].clone();
    doc.apply(Command::EditMirror { id: "onion".into(), mirror: Mirror { id: "tor".into(), ..onion } }).expect("renames");
    assert_eq!(doc.site().pages[0].body[1].children[2].shown_on, ["tor"]);
    let before = doc.site().clone();
    let err = doc.apply(Command::RemoveMirror { id: "tor".into() }).expect_err("refused");
    assert!(err.to_string().contains("is shown only on the mirror \"tor\""), "{err}");
    assert_eq!(*doc.site(), before);
    // Shown on both, then gone from the one: main is left.
    for page in [0, 2] {
        doc.set_page(page).expect("opens the page");
        doc.apply(Command::SetShownOn { path: vec![1, 2], on: vec!["main".into(), "tor".into()] }).expect("applies");
    }
    doc.apply(Command::RemoveMirror { id: "tor".into() }).expect("removes");
    assert!(doc.site().mirrors.is_empty());
    assert_eq!(doc.site().pages[0].body[1].children[2].shown_on, ["main"]);
}

#[test]
fn what_breaks_a_rule_is_refused_and_nothing_is_changed() {
    let mut doc = doc();
    let before = doc.site().clone();
    for (command, says) in [
        (Command::AddMirror { mirror: mirror("onion") }, "two mirrors are called"),
        (Command::AddMirror { mirror: mirror("main") }, "that is the site itself"),
        (Command::EditMirror { id: "nope".into(), mirror: mirror("x") }, "there is no mirror called"),
        (Command::RemoveMirror { id: "nope".into() }, "there is no mirror called"),
        (Command::SetShownOn { path: vec![1], on: vec!["nope".into()] }, "isn't a mirror of the site"),
        (Command::AddMirror { mirror: Mirror { address: Some("ftp://print.example.org".into()), ..mirror("print") } }, "public address must start"),
        (
            Command::AddMirror { mirror: Mirror { address: Some("https://a@print.example.org".into()), ..mirror("print") } },
            "public address must start",
        ),
    ] {
        let err = doc.apply(command).expect_err(says);
        assert!(matches!(err, EditError::Mirror(_)) && err.to_string().contains(says), "{err}");
        assert_eq!(*doc.site(), before);
    }
    assert!(matches!(doc.apply(Command::SetShownOn { path: vec![1, 99], on: vec![] }), Err(EditError::NoElement(_))));
}

#[test]
fn they_are_data_and_the_designers_while_the_site_is_handed_over() {
    let commands = [
        json!({"command": "addMirror", "mirror": {"id": "print", "profile": "onion"}}),
        json!({"command": "editMirror", "id": "onion", "mirror": {"id": "onion", "name": "Ledger"}}),
        json!({"command": "removeMirror", "id": "onion"}),
        json!({"command": "setShownOn", "path": [1], "on": ["main"]}),
        json!({"command": "setSitemap", "on": false}),
    ];
    let mut doc = doc();
    doc.apply(Command::SetHandover { on: true, designer: true }).expect("handed over");
    for value in commands {
        let command: Command = serde_json::from_value(value.clone()).expect("reads");
        let err = doc.apply(command).expect_err("refused");
        // Removing one that is still used is refused for that first.
        assert!(matches!(err, EditError::Protected(_)) || value["command"] == "removeMirror", "{err:?}");
    }
}

#[test]
fn a_mirrors_address_and_the_sitemap_setting_are_saved_and_undone() {
    let mut doc = doc();
    let before = doc.site().clone();
    let onion = doc.site().mirrors[0].clone();
    let address = Some("http://ledgerexample.onion".to_owned());
    doc.apply(Command::EditMirror { id: "onion".into(), mirror: Mirror { address: address.clone(), ..onion } }).expect("applies");
    doc.apply(Command::SetSitemap { on: false }).expect("applies");
    assert_eq!((doc.site().mirrors[0].address.clone(), doc.site().sitemap), (address.clone(), false));
    let saved = webcraft_model::file::to_json(doc.site()).expect("saves");
    assert!(saved.contains("\"address\": \"http://ledgerexample.onion\"") && saved.contains("\"sitemap\": false"), "{saved}");
    let again = from_json(&saved).expect("opens");
    assert_eq!(
        (again.mirrors[0].address.clone(), again.sitemap, again.version("onion").and_then(|v| v.public_address())),
        (address.clone(), false, address)
    );
    assert!(doc.undo() && doc.undo());
    assert_eq!(*doc.site(), before);
    // On is the default, and is left out of the file.
    assert!(!webcraft_model::file::to_json(doc.site()).expect("saves").contains("\"sitemap\""));
}
