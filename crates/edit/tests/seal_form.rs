//! WC-35d: "Seal what this form sends", the command `sealForm`. On the contact example a `Validate` passes the form's values to a `Store` and a
//! `Notify`; on the shop a `Send` passes them to another service. Each comes out with nothing given away unsealed, in one step that one undo
//! takes back, and an agent may do it.

use std::path::PathBuf;

use webcraft_edit::{Command, Document, EditError, agent_keeps_sealing};
use webcraft_model::{FieldKind, Input, NodeKind, Trigger, backend_ok, seal_faults};

fn example(path: &str) -> Document {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(path);
    Document::open_json(&std::fs::read_to_string(path).expect("the example")).expect("opens")
}

fn seal(flow: &str, to: &str) -> Command {
    Command::SealForm { flow: flow.into(), to: to.into() }
}

fn sealed() -> Input {
    Input::wire("seal", "sealed")
}

#[test]
fn the_contact_form_is_sealed_before_anything_is_written() {
    let mut doc = example("wc13b1/contact.webcraft");
    let before = doc.site().clone();
    doc.apply(seal("contact", "tips")).expect("sealed");
    let site = doc.site();
    assert_eq!(backend_ok(site), Ok(()));
    assert_eq!(seal_faults(site), vec![], "nothing gives the values away unsealed");

    let flow = site.backend.flow("contact").expect("the flow");
    assert_eq!(flow.start.as_deref(), Some("seal"), "the seal runs first");
    let first = flow.node("seal").expect("the seal");
    let NodeKind::Seal { to, fields } = &first.kind else { panic!("{:?}", first.kind) };
    assert_eq!(to, "tips");
    let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    for name in ["name", "email", "message"] {
        assert!(names.contains(&name), "{name} is sealed: {names:?}");
        assert_eq!(first.inputs.get(name), Some(&Input::wire("trigger", name)));
    }
    assert_eq!(first.next.values().next().map(String::as_str), Some("validate"), "then the flow goes on as it did");

    let store = flow.node("store").expect("the store");
    assert_eq!(store.inputs.len(), 1, "{:?}", store.inputs);
    assert_eq!(store.inputs.get("sealed"), Some(&sealed()));
    let notify = flow.node("notify").expect("the notify");
    assert_eq!(notify.inputs.get("message"), Some(&sealed()), "the mail is sealed too");
    let validate = flow.node("validate").expect("the validate");
    assert_eq!(validate.inputs.len(), 3, "a validate keeps its inputs, as sealing allows");

    let messages = site.backend.collection("messages").expect("the collection");
    let field = messages.field("sealed").expect("a sealed field was added");
    assert!(field.kind == FieldKind::Sealed && field.required);
    for name in ["name", "email", "message"] {
        assert!(!messages.field(name).expect("kept, for pages that show it").required, "{name} isn't required any more");
    }

    assert_eq!(agent_keeps_sealing(&before, doc.site()), Ok(()), "an agent may seal more");
    assert!(doc.undo());
    assert_eq!(*doc.site(), before, "one undo takes it all back");
}

#[test]
fn a_form_whose_flow_sends_a_message_seals_it_into_the_message() {
    let mut doc = example("wc26a/shop.webcraft");
    doc.apply(seal("place_order", "orders")).expect("sealed");
    let site = doc.site();
    assert_eq!(backend_ok(site), Ok(()));
    let flow = site.backend.flow("place_order").expect("the flow");
    let placed = flow.node("placed").expect("the send");
    assert_eq!(placed.inputs.len(), 1, "{:?}", placed.inputs);
    assert_eq!(placed.inputs.get("sealed"), Some(&sealed()));
    let taker = site.backend.flow("take_order").expect("the flow that takes it");
    let Trigger::Message { fields, .. } = &taker.trigger else { panic!("{:?}", taker.trigger) };
    assert!(fields.iter().any(|f| f.name == "sealed" && f.kind == FieldKind::Sealed && f.required));
    assert!(fields.iter().filter(|f| f.name != "sealed").all(|f| !f.required), "the plain fields aren't required any more");
    assert!(seal_faults(site).iter().all(|f| f.flow != "place_order"), "{:?}", seal_faults(site));
}

#[test]
fn what_cant_be_sealed_is_refused_with_its_sentence() {
    let refused = |doc: &mut Document, command: Command, says: &str| {
        let (site, revision) = (doc.site().clone(), doc.revision());
        let err = doc.apply(command).expect_err("refused");
        assert!(matches!(err, EditError::Backend(_)), "{err:?}");
        assert!(err.to_string().contains(says), "{err} should say {says:?}");
        assert_eq!((doc.site(), doc.revision()), (&site, revision), "nothing changed");
    };
    let mut doc = example("wc26a/shop.webcraft");
    refused(&mut doc, seal("take_order", "orders"), "only a flow a form starts");
    refused(&mut doc, seal("ghost", "orders"), "there is no flow");
    refused(&mut doc, seal("place_order", "Not A Name"), "list of keys");
    doc.apply(seal("place_order", "orders")).expect("sealed");
    refused(&mut doc, seal("place_order", "orders"), "already seals what its form sends");
}

#[test]
fn the_command_is_json_like_any_other() {
    let command: Command = serde_json::from_str(r#"{"command": "sealForm", "flow": "contact", "to": "tips"}"#).expect("reads");
    assert_eq!(command, seal("contact", "tips"));
}

#[test]
fn a_photo_is_sealed_as_itself_and_the_page_shows_no_plain_one() {
    let file = r##"{"format": "webcraft", "version": 4, "site": {"name": "Ads", "lang": "en", "breakpoints": [], "tokens": [],
      "theme": {"page": "#ffffff", "text": "#1a1a1a"}, "pages": [{"slug": "index", "title": "Send", "body": []}],
      "backend": {"collections": [{"name": "ads", "fields": [{"name": "title", "kind": {"type": "text", "max": 1000}, "required": true},
        {"name": "photo", "kind": {"type": "picture", "side": 800}, "required": true}, {"name": "extra", "kind": {"type": "picture"}}]}],
        "flows": [{"id": "add", "trigger": {"type": "form"}, "start": "check", "nodes": [
          {"id": "check", "kind": {"type": "validate", "fields": [{"name": "photo", "kind": {"type": "picture"}, "required": true}]},
            "inputs": {"photo": {"node": "trigger", "output": "photo"}}, "next": {"next": "store"}},
          {"id": "store", "kind": {"type": "store", "collection": "ads"}, "inputs": {"title": {"node": "trigger", "output": "title"},
            "photo": {"node": "check", "output": "photo"}, "extra": {"node": "trigger", "output": "extra"}}, "next": {"next": "copy"}},
          {"id": "copy", "kind": {"type": "store", "collection": "ads"}, "inputs": {"title": {"node": "trigger", "output": "title"},
            "photo": {"node": "trigger", "output": "photo"}}}]}]}}}"##;
    let mut site: serde_json::Value = serde_json::from_str(file).expect("JSON");
    let control = |kind: &str, name: &str, required: bool| {
        serde_json::json!({"tag": {"type": "input", "value": {"kind": kind, "name": name, "required": required}}, "name": "", "layout": {"type": "flow"},
          "width": {"type": "auto"}, "height": {"type": "auto"}, "style": {}, "at": {}, "children": []})
    };
    let mut form = control("text", "form", false);
    form["tag"] = serde_json::json!({"type": "form", "value": {"action": "/add", "flow": "add"}});
    form["children"] = serde_json::json!([control("text", "title", true), control("picture", "photo", true), control("picture", "extra", false)]);
    site["site"]["pages"][0]["body"] = serde_json::json!([form]);
    let mut doc = Document::open_json(&site.to_string()).expect("opens");

    doc.apply(seal("add", "tips")).expect("sealed");
    let site = doc.site();
    assert_eq!((backend_ok(site), seal_faults(site)), (Ok(()), Vec::new()));
    let store = site.backend.flow("add").and_then(|f| f.node("store")).expect("the store");
    let wired: Vec<(&str, &Input)> = store.inputs.iter().map(|(name, input)| (name.as_str(), input)).collect();
    assert_eq!(wired, [("sealed", &sealed()), ("sealed_extra", &Input::wire("seal", "extra")), ("sealed_photo", &Input::wire("seal", "photo"))]);
    let copy = site.backend.flow("add").and_then(|f| f.node("copy")).expect("the other store");
    assert_eq!(copy.inputs.get("sealed_photo"), Some(&Input::wire("seal", "photo")), "both stores fill the one field");
    let ads = site.backend.collection("ads").expect("the collection");
    let field = |name: &str| ads.field(name).map(|f| (f.kind.clone(), f.required)).expect("the field");
    assert_eq!(field("sealed_photo"), (FieldKind::SealedPicture, true), "as required as it was");
    assert_eq!(field("sealed_extra"), (FieldKind::SealedPicture, false));
    assert_eq!(field("photo"), (FieldKind::Picture { side: Some(800) }, false));
}
