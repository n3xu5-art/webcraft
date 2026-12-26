//! WC-24a: the commands that change a site's sign-in providers, roles and `access`. Each is shown applied (and undone), refused
//! (leaving the site, its history and its revision as they were) with the model's sentence, and written as data. The example is
//! `docs/examples/wc24a/members.webcraft`.

use std::path::PathBuf;

use serde_json::json;
use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{Access, Element, Every, Page, Provider, ProviderKind, Tag, Trigger, backend_ok};

fn members() -> Document {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc24a/members.webcraft");
    Document::open_json(&std::fs::read_to_string(path).expect("the example")).expect("opens")
}

fn provider(id: &str, kind: ProviderKind) -> Provider {
    Provider { id: id.into(), kind, label: format!("Sign in with {id}") }
}

fn editor() -> Access {
    Access::Role { name: "editor".into() }
}

/// Applies the command, checks the backend is still valid, and that undo brings back exactly what was.
fn done(doc: &mut Document, command: Command) {
    let before = doc.site().clone();
    doc.apply(command.clone()).unwrap_or_else(|why| panic!("{command:?}: {why}"));
    assert_eq!(backend_ok(doc.site()), Ok(()));
    assert_ne!(*doc.site(), before, "it changed something");
    assert!(doc.undo(), "one undo step");
    assert_eq!(*doc.site(), before, "undo brings back what was");
    assert!(doc.redo());
}

/// Refuses the command with a sentence holding `says`, and changes nothing: not the site, not the history, not the revision.
fn refused(doc: &mut Document, command: Command, says: &str) {
    let (site, revision, undoable) = (doc.site().clone(), doc.revision(), doc.can_undo());
    let err = doc.apply(command).expect_err("refused");
    assert!(matches!(err, EditError::Backend(_)), "{err:?}");
    assert!(err.to_string().contains(says), "{err} should say {says:?}");
    assert_eq!(*doc.site(), site, "nothing changed");
    assert_eq!((doc.revision(), doc.can_undo()), (revision, undoable), "no history was made");
}

#[test]
fn a_provider_is_added_set_and_removed() {
    let mut doc = members();
    let corp = provider("corp", ProviderKind::OpenId { issuer: "https://id.example.org".into() });
    done(&mut doc, Command::AddProvider { provider: corp.clone() });
    done(&mut doc, Command::AddProvider { provider: provider("google", ProviderKind::Google) });
    refused(&mut doc, Command::AddProvider { provider: provider("github", ProviderKind::Google) }, "two providers are called \"github\"");
    refused(&mut doc, Command::AddProvider { provider: provider("Bad Id", ProviderKind::Google) }, "provider id");
    let bad_issuer = provider("plain", ProviderKind::OpenId { issuer: "http://id.example.org".into() });
    refused(&mut doc, Command::AddProvider { provider: bad_issuer }, "https://");
    let mut no_label = provider("quiet", ProviderKind::Google);
    no_label.label = String::new();
    refused(&mut doc, Command::AddProvider { provider: no_label }, "label");
    let mut changed = corp;
    changed.label = "Sign in at work".into();
    done(&mut doc, Command::SetProvider { provider: changed.clone() });
    doc.apply(Command::AddProvider { provider: changed }).expect_err("an id twice");
    refused(&mut doc, Command::SetProvider { provider: provider("ghost", ProviderKind::Google) }, "there is no provider \"ghost\"");
    refused(
        &mut doc,
        Command::SetProvider { provider: provider("corp", ProviderKind::OpenId { issuer: "https://id.example.org?x".into() }) },
        "query or a fragment",
    );
    done(&mut doc, Command::RemoveProvider { id: "corp".into() });
    refused(&mut doc, Command::RemoveProvider { id: "ghost".into() }, "there is no provider \"ghost\"");
}

#[test]
fn the_ninth_provider_is_refused() {
    let mut doc = members();
    for i in 0..6 {
        doc.apply(Command::AddProvider { provider: provider(&format!("p{i}"), ProviderKind::Google) }).expect("added");
    }
    assert_eq!(doc.site().backend.auth.len(), 8);
    refused(&mut doc, Command::AddProvider { provider: provider("p6", ProviderKind::Google) }, "at most 8");
}

#[test]
fn the_last_provider_stays_while_an_access_needs_one() {
    let mut doc = members();
    done(&mut doc, Command::RemoveProvider { id: "github".into() });
    refused(&mut doc, Command::RemoveProvider { id: "n3xu5".into() }, "no way to sign in");
    // With nothing needing sign-in, the last goes: the two flows that read who is asking, then the page.
    doc.apply(Command::RemoveFlow { id: "me".into() }).expect("removed");
    doc.apply(Command::RemoveFlow { id: "write".into() }).expect("removed");
    refused(&mut doc, Command::RemoveProvider { id: "n3xu5".into() }, "no way to sign in");
    doc.apply(Command::SetPageAccess { index: 1, access: Access::Anyone }).expect("set");
    done(&mut doc, Command::RemoveProvider { id: "n3xu5".into() });
}

#[test]
fn a_role_is_added_and_removed_unless_an_access_names_it() {
    let mut doc = members();
    done(&mut doc, Command::AddRole { name: "admin".into() });
    refused(&mut doc, Command::AddRole { name: "editor".into() }, "two roles are called \"editor\"");
    refused(&mut doc, Command::AddRole { name: "Not A Name".into() }, "role name");
    done(&mut doc, Command::RemoveRole { name: "admin".into() });
    refused(&mut doc, Command::RemoveRole { name: "editor".into() }, "the flow \"write\" is for the role \"editor\"");
    refused(&mut doc, Command::RemoveRole { name: "ghost".into() }, "there is no role \"ghost\"");
    doc.apply(Command::SetFlowAccess { flow: "write".into(), access: Access::SignedIn }).expect("set");
    doc.apply(Command::SetPageAccess { index: 1, access: editor() }).expect("set");
    refused(&mut doc, Command::RemoveRole { name: "editor".into() }, "the page \"members\" is for the role \"editor\"");
    doc.apply(Command::SetPageAccess { index: 1, access: Access::SignedIn }).expect("set");
    done(&mut doc, Command::RemoveRole { name: "editor".into() });
}

#[test]
fn a_role_kept_apart_from_another_follows_its_name_and_is_let_go_before_it_goes() {
    let mut doc = members();
    let apart = |role: &str, not: &[&str]| Command::KeepRoleApart { role: role.into(), not_with: not.iter().map(|r| (*r).into()).collect() };
    doc.apply(Command::AddRole { name: "admin".into() }).expect("added");
    done(&mut doc, apart("editor", &["admin"]));
    doc.apply(Command::RenameRole { from: "admin".into(), to: "boss".into() }).expect("renamed");
    assert_eq!(doc.site().backend.roles_held(&["editor".into(), "boss".into()]), ["boss"]);
    refused(&mut doc, Command::RemoveRole { name: "boss".into() }, "kept apart from another");
    refused(&mut doc, apart("ghost", &["boss"]), "there is no role \"ghost\"");
    refused(&mut doc, apart("editor", &["ghost"]), "isn't one of the site's roles");
    refused(&mut doc, apart("editor", &["editor"]), "apart from itself");
    refused(&mut doc, apart("editor", &["boss", "boss"]), "each once");
    done(&mut doc, apart("editor", &[]));
    assert!(doc.site().backend.roles_apart.is_empty());
    done(&mut doc, Command::RemoveRole { name: "boss".into() });
}

#[test]
fn renaming_a_role_reaches_every_access() {
    let mut doc = members();
    doc.apply(Command::SetPageAccess { index: 1, access: editor() }).expect("set");
    done(&mut doc, Command::RenameRole { from: "editor".into(), to: "writer".into() });
    let site = doc.site();
    assert_eq!(site.backend.roles, ["writer"]);
    assert_eq!(site.backend.flow("write").expect("flow").access, Access::Role { name: "writer".into() });
    assert_eq!(site.pages[1].access, Access::Role { name: "writer".into() });
    assert_eq!(site.backend.flow("me").expect("flow").access, Access::SignedIn, "an access that names no role is left alone");
    assert!(doc.undo());
    assert_eq!(doc.site().backend.flow("write").expect("flow").access, editor(), "one undo step brings every access back");
    assert_eq!(doc.site().pages[1].access, editor());
    refused(&mut doc, Command::RenameRole { from: "ghost".into(), to: "x".into() }, "there is no role \"ghost\"");
    doc.apply(Command::AddRole { name: "admin".into() }).expect("added");
    refused(&mut doc, Command::RenameRole { from: "admin".into(), to: "editor".into() }, "two roles are called");
    refused(&mut doc, Command::RenameRole { from: "admin".into(), to: "Bad Name".into() }, "role name");
}

#[test]
fn who_may_ask_for_a_flow_or_a_page_is_set() {
    let mut doc = members();
    done(&mut doc, Command::SetFlowAccess { flow: "me".into(), access: editor() });
    // A flow that reads who is asking can't be for anyone: nobody is signed in.
    refused(
        &mut doc,
        Command::SetFlowAccess { flow: "me".into(), access: Access::Anyone },
        "\"trigger\"'s output \"person.id\", which it doesn't have",
    );
    refused(&mut doc, Command::SetFlowAccess { flow: "me".into(), access: Access::Role { name: "ghost".into() } }, "isn't one of the site's roles");
    refused(&mut doc, Command::SetFlowAccess { flow: "ghost".into(), access: Access::SignedIn }, "there is no flow \"ghost\"");
    done(&mut doc, Command::SetPageAccess { index: 0, access: Access::SignedIn });
    done(&mut doc, Command::SetPageAccess { index: 1, access: Access::Anyone });
    refused(&mut doc, Command::SetPageAccess { index: 9, access: Access::SignedIn }, "there is no page at 9");
    refused(&mut doc, Command::SetPageAccess { index: 0, access: Access::Role { name: "ghost".into() } }, "isn't one of the site's roles");
}

#[test]
fn a_flow_a_schedule_or_a_message_starts_cannot_be_restricted() {
    let mut doc = members();
    let job = webcraft_model::Flow {
        id: "job".into(),
        trigger: Trigger::Schedule { every: Every::Day },
        start: None,
        nodes: vec![],
        access: Access::Anyone,
    };
    done(&mut doc, Command::AddFlow { flow: job });
    refused(&mut doc, Command::SetFlowAccess { flow: "job".into(), access: Access::SignedIn }, "a schedule or a message starts is for anyone");
    // Nor can a trigger that nobody asks be set on a flow that is restricted.
    refused(
        &mut doc,
        Command::SetTrigger { flow: "me".into(), trigger: Trigger::Schedule { every: Every::Hour } },
        "a schedule or a message starts is for anyone",
    );
}

#[test]
fn a_page_cannot_take_the_reserved_name_and_an_added_page_is_judged() {
    let mut doc = members();
    let page = |slug: &str, access: Access| Page {
        slug: slug.into(),
        title: "T".into(),
        body: vec![Element::new(Tag::Main, "Content")],
        code: None,
        access,
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    assert!(doc.apply(Command::AddPage { index: 2, page: page("_webcraft", Access::Anyone) }).is_err());
    assert!(doc.apply(Command::EditPage { index: 1, slug: "_webcraft".into(), title: "T".into() }).is_err());
    assert!(doc.apply(Command::AddPage { index: 2, page: page("secret", Access::Role { name: "ghost".into() }) }).is_err());
    done(&mut doc, Command::AddPage { index: 2, page: page("secret", editor()) });
}

#[test]
fn under_a_handover_sign_in_is_the_designers_alone() {
    let mut doc = members();
    doc.apply(Command::AddRole { name: "admin".into() }).expect("added");
    doc.apply(Command::SetHandover { on: true, designer: true }).expect("handed over");
    let commands = vec![
        Command::AddProvider { provider: provider("google", ProviderKind::Google) },
        Command::RemoveProvider { id: "github".into() },
        Command::SetProvider { provider: provider("github", ProviderKind::Github) },
        Command::AddRole { name: "admin".into() },
        Command::RemoveRole { name: "admin".into() },
        Command::RenameRole { from: "editor".into(), to: "writer".into() },
        Command::SetFlowAccess { flow: "me".into(), access: Access::SignedIn },
        Command::SetPageAccess { index: 1, access: Access::Anyone },
        Command::AddPage {
            index: 2,
            page: Page {
                slug: "secret".into(),
                title: "S".into(),
                body: vec![Element::new(Tag::Main, "")],
                code: None,
                access: Access::SignedIn,
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
        },
    ];
    for command in commands {
        let before = doc.site().clone();
        let err = doc.apply(command.clone()).expect_err(&format!("{command:?} should be refused"));
        assert!(matches!(err, EditError::Protected(_)), "{command:?}: {err}");
        assert_eq!(*doc.site(), before);
    }
}

#[test]
fn every_sign_in_command_writes_json_and_reads_back_as_itself() {
    let all = vec![
        (
            Command::AddProvider { provider: provider("corp", ProviderKind::OpenId { issuer: "https://id.example.org".into() }) },
            json!({"command": "addProvider", "provider": {"id": "corp", "kind": {"type": "openId", "issuer": "https://id.example.org"}, "label": "Sign in with corp"}}),
        ),
        (Command::RemoveProvider { id: "corp".into() }, json!({"command": "removeProvider", "id": "corp"})),
        (
            Command::SetProvider { provider: provider("n3xu5", ProviderKind::N3xu5) },
            json!({"command": "setProvider", "provider": {"id": "n3xu5", "kind": {"type": "n3xu5"}, "label": "Sign in with n3xu5"}}),
        ),
        (Command::AddRole { name: "admin".into() }, json!({"command": "addRole", "name": "admin"})),
        (Command::RemoveRole { name: "admin".into() }, json!({"command": "removeRole", "name": "admin"})),
        (Command::RenameRole { from: "a".into(), to: "b".into() }, json!({"command": "renameRole", "from": "a", "to": "b"})),
        (Command::KeepRoleApart { role: "a".into(), not_with: vec!["b".into()] }, json!({"command": "keepRoleApart", "role": "a", "notWith": ["b"]})),
        (
            Command::SetFlowAccess { flow: "f".into(), access: editor() },
            json!({"command": "setFlowAccess", "flow": "f", "access": {"type": "role", "name": "editor"}}),
        ),
        (
            Command::SetPageAccess { index: 1, access: Access::SignedIn },
            json!({"command": "setPageAccess", "index": 1, "access": {"type": "signedIn"}}),
        ),
        (Command::SetPageAccess { index: 0, access: Access::Anyone }, json!({"command": "setPageAccess", "index": 0, "access": {"type": "anyone"}})),
    ];
    for (command, value) in all {
        assert_eq!(serde_json::to_value(&command).expect("json"), value);
        let back: Command = serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
        assert_eq!(back, command);
    }
}
