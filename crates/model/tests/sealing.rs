//! WC-35a: the `Seal` node and the `Sealed` kind (`docs/design.md` §27.3): what may be wired to what, and where a sealed value may not go.

use serde_json::{Value, json};
use webcraft_model::file::{from_json, to_json};
use webcraft_model::{FieldKind, SealWhy, Site, seal_faults, sealed_ok, sealing_ok, unsealing};

const LEDGER: &str = include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft");

fn file() -> Value {
    serde_json::from_str(LEDGER).expect("json")
}

/// The flow `id` of the file, to change.
fn flow<'a>(file: &'a mut Value, id: &str) -> &'a mut Value {
    let flows = file["site"]["backend"]["flows"].as_array_mut().expect("flows");
    flows.iter_mut().find(|f| f["id"] == id).expect("the flow")
}

fn opened(file: &Value) -> Result<Site, String> {
    from_json(&file.to_string()).map_err(|e| e.to_string())
}

#[test]
fn the_ledger_seals_its_tips_and_gives_nothing_away() {
    let site = opened(&file()).expect("opens");
    assert_eq!(seal_faults(&site), []);
    assert!(sealing_ok(&site).is_ok());
    assert_eq!(site.backend.collection("tips").and_then(|c| c.field("tip")).map(|f| &f.kind), Some(&FieldKind::Sealed));
    assert_eq!(unsealing(&site, &site), None);
    assert_eq!(opened(&serde_json::from_str(&to_json(&site).expect("saves")).expect("json")).expect("opens"), site);
}

/// One thing done to the ledger's file that breaks a rule.
type Change = Box<dyn Fn(&mut Value)>;

#[test]
fn nothing_but_a_seal_fits_a_sealed_field() {
    let cases: Vec<(Change, &str)> = vec![
        (Box::new(|f| flow(f, "tip_form")["nodes"][1]["inputs"]["tip"] = json!({"node": "trigger", "output": "message"})), "takes a sealed value"),
        (Box::new(|f| flow(f, "tip_form")["nodes"][1]["inputs"]["tip"] = json!("-----BEGIN PGP MESSAGE-----")), "can't be written as a literal"),
        (
            Box::new(|f| flow(f, "take_tip")["trigger"]["fields"][0]["kind"] = json!({"type": "longText", "max": 10000})),
            "seal.sealed is a sealed value",
        ),
        (
            Box::new(|f| {
                let backend = &mut f["site"]["backend"];
                let sealed = json!([{"name": "tip", "kind": {"type": "sealed"}}]);
                let api = json!({"id": "api", "trigger": {"type": "request", "method": "post", "path": "/api/tip", "fields": sealed}});
                backend["flows"].as_array_mut().expect("flows").push(api);
                backend["services"][0]["flows"].as_array_mut().expect("flows").push(json!("api"));
            }),
            "a request can't carry",
        ),
        (
            Box::new(|f| {
                let nodes = flow(f, "take_tip")["nodes"].as_array_mut().expect("nodes");
                nodes.push(json!({"id": "v", "kind": {"type": "validate", "fields": [{"name": "tip", "kind": {"type": "sealed"}}]}}));
            }),
            "a validate can't check",
        ),
        (
            Box::new(|f| {
                let nodes = flow(f, "take_tip")["nodes"].as_array_mut().expect("nodes");
                let tip = json!({"node": "trigger", "output": "tip"});
                nodes.push(json!({"id": "i", "kind": {"type": "if", "op": "eq"}, "inputs": {"left": tip, "right": tip}}));
            }),
            "can't be compared",
        ),
        (
            Box::new(|f| {
                let nodes = flow(f, "take_tip")["nodes"].as_array_mut().expect("nodes");
                nodes.push(json!({"id": "l", "kind": {"type": "list", "collection": "tips", "filter": "tip", "limit": 5}}));
            }),
            "nothing can be found by it",
        ),
        (
            Box::new(|f| f["site"]["backend"]["collections"][0]["fields"][0]["kind"] = json!({"type": "list", "of": {"type": "sealed"}})),
            "isn't kept in a list",
        ),
        (Box::new(|f| flow(f, "tip_form")["nodes"][0]["kind"]["fields"] = json!([])), "needs a field to seal"),
        (Box::new(|f| flow(f, "tip_form")["nodes"][0]["kind"]["to"] = json!("../../etc/x")), "list of keys"),
        (Box::new(|f| flow(f, "tip_form")["nodes"][0]["kind"]["fields"][0]["kind"] = json!({"type": "sealed"})), "doesn't seal again"),
    ];
    for (change, says) in cases {
        let mut file = file();
        change(&mut file);
        let why = opened(&file).expect_err(says);
        assert!(why.contains(says), "wanted {says:?}: {why}");
    }
}

#[test]
fn what_is_sealed_may_go_nowhere_else() {
    let message = json!({"node": "trigger", "output": "message"});
    let field = json!({"name": "message", "kind": {"type": "longText", "max": 10000}});
    // Each way out of the flow, wired to the value itself and to it after a validate has passed it on.
    let ways = [
        json!({"id": "out", "kind": {"type": "notify", "subject": "A tip"}}),
        json!({"id": "out", "kind": {"type": "respond", "response": {"type": "json", "fields": [field]}}}),
        json!({"id": "out", "kind": {"type": "component", "file": "components/x.wasm", "sha256": "0".repeat(64), "inputs": [field]}}),
        json!({"id": "out", "kind": {"type": "send", "message": "tip_copy"}}),
        json!({"id": "out", "kind": {"type": "store", "collection": "copies"}}),
    ];
    for way in ways {
        for through in [false, true] {
            let mut file = file();
            // A service's flow stores only in its own collections, so this is one service; the copies have somewhere to go.
            let backend = &mut file["site"]["backend"];
            backend["services"] = json!([]);
            backend.as_object_mut().expect("an object").remove("front");
            backend["collections"].as_array_mut().expect("collections").push(json!({"name": "copies", "fields": [field]}));
            backend["flows"]
                .as_array_mut()
                .expect("flows")
                .push(json!({"id": "take_copy", "trigger": {"type": "message", "name": "tip_copy", "fields": [field]}}));
            let nodes = flow(&mut file, "tip_form")["nodes"].as_array_mut().expect("nodes");
            nodes.push(json!({"id": "check", "kind": {"type": "validate", "fields": [field]}, "inputs": {"message": message}}));
            let mut node = way.clone();
            let from = if through { json!({"node": "check", "output": "message"}) } else { message.clone() };
            node["inputs"] = json!({"message": from});
            // A notify takes a text of up to 2000 characters: it is the kinds that would refuse a long one.
            if node["kind"]["type"] == "notify" {
                let nodes_ok = json!({"id": "short", "kind": {"type": "validate", "fields": [{"name": "message", "kind": {"type": "longText", "max": 500}}]}, "inputs": {"message": from}});
                nodes.push(nodes_ok);
                node["inputs"] = json!({"message": {"node": "short", "output": "message"}});
            }
            nodes.push(node);
            let site = opened(&file).unwrap_or_else(|why| panic!("{way}: {why}"));
            let faults = seal_faults(&site);
            assert_eq!(faults.len(), 1, "{way}: {faults:?}");
            assert_eq!((faults[0].node.as_str(), faults[0].value.as_str(), faults[0].why), ("out", "message", SealWhy::GoesElsewhere));
            let why = sealing_ok(&site).expect_err("refused").to_string();
            assert!(why.contains("is given the same value unsealed"), "{why}");
        }
    }
}

#[test]
fn looking_at_a_value_and_sealing_it_twice_are_allowed() {
    let mut file = file();
    let message = json!({"node": "trigger", "output": "message"});
    let seal = flow(&mut file, "tip_form")["nodes"][0].clone();
    let nodes = flow(&mut file, "tip_form")["nodes"].as_array_mut().expect("nodes");
    nodes.push(json!({"id": "look", "kind": {"type": "if", "op": "eq"}, "inputs": {"left": message, "right": "test"}}));
    let mut again = seal;
    again["id"] = json!("again");
    again["kind"]["to"] = json!("editors");
    nodes.push(again);
    assert_eq!(seal_faults(&opened(&file).expect("opens")), []);
}

#[test]
fn sealing_what_was_already_written_down_is_too_late() {
    // The mistake found first: the form's flow sends the tip as it is, and the service that takes it seals it.
    let mut file = file();
    let long = json!({"type": "longText", "max": 10000});
    let seal = flow(&mut file, "tip_form")["nodes"][0].clone();
    let form = flow(&mut file, "tip_form");
    form["start"] = json!("send");
    form["nodes"].as_array_mut().expect("nodes").remove(0);
    form["nodes"][0]["inputs"] = json!({"tip": {"node": "trigger", "output": "message"}});
    let take = flow(&mut file, "take_tip");
    take["trigger"]["fields"][0]["kind"] = long.clone();
    let mut late = seal;
    late["kind"]["fields"] = json!([{"name": "message", "kind": long, "required": true}]);
    late["inputs"] = json!({"message": {"node": "trigger", "output": "tip"}});
    late["next"] = json!({"next": "store"});
    take["start"] = json!("seal");
    take["nodes"][0]["inputs"]["tip"] = json!({"node": "seal", "output": "sealed"});
    take["nodes"].as_array_mut().expect("nodes").push(late);
    let site = opened(&file).expect("opens: it is a problem, not a broken file");
    let faults = seal_faults(&site);
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert_eq!((faults[0].flow.as_str(), faults[0].node.as_str(), faults[0].why), ("take_tip", "seal", SealWhy::AlreadyStored));
    assert!(faults[0].to_string().contains("Seal it in the flow that takes the form"), "{}", faults[0]);
}

#[test]
fn an_older_build_says_what_it_is_missing_and_the_shape_of_a_sealed_value_is_judged() {
    // What a build that doesn't know the word says of it; this one's lists hold both.
    assert!(webcraft_model::NODE_KINDS.contains(&"seal") && webcraft_model::FIELD_KINDS.contains(&"sealed"));
    let good = "-----BEGIN PGP MESSAGE-----\n\nwV4DAQ==\n=abcd\n-----END PGP MESSAGE-----\n";
    assert!(sealed_ok(good));
    for bad in [
        "",
        "hello",
        "-----BEGIN PGP MESSAGE-----",
        "-----BEGIN PGP MESSAGE-----my tip-----END PGP MESSAGE-----",
        "x-----BEGIN PGP MESSAGE-----\nAA\n-----END PGP MESSAGE-----",
        "-----BEGIN PGP MESSAGE-----\nAA\n-----END PGP MESSAGE-----\nand my tip",
        "-----BEGIN PGP MESSAGE-----\nComment: my tip\nAA\n-----END PGP MESSAGE-----",
    ] {
        assert!(!sealed_ok(bad), "{bad:?}");
    }
    assert!(!sealed_ok(&good.replace("wV4DAQ==", &"A".repeat(128 * 1024))));
}

#[test]
fn a_value_in_a_requests_address_cant_be_sealed_in_time() {
    for (method, faults) in [("get", 1), ("delete", 1), ("post", 0), ("put", 0)] {
        let mut file = file();
        let fields = json!([{"name": "message", "kind": {"type": "text", "max": 100}, "required": true}]);
        let seal = json!({"id": "seal", "kind": {"type": "seal", "to": "tips", "fields": fields}, "inputs": {"message": {"node": "trigger", "output": "message"}}});
        let backend = &mut file["site"]["backend"];
        let trigger = json!({"type": "request", "method": method, "path": "/api/tip", "fields": fields});
        backend["flows"].as_array_mut().expect("flows").push(json!({"id": "api", "trigger": trigger, "start": "seal", "nodes": [seal]}));
        backend["services"][0]["flows"].as_array_mut().expect("flows").push(json!("api"));
        let found = seal_faults(&opened(&file).expect("opens"));
        assert_eq!(found.len(), faults, "{method}: {found:?}");
        assert!(found.iter().all(|f| f.why == SealWhy::InAddress && f.to_string().contains("take it by post")));
    }
}

#[test]
fn a_rows_reference_may_be_sealed_beside_a_tip_and_rows_alone_are_too_late() {
    for beside in [true, false] {
        let mut file = file();
        let backend = &mut file["site"]["backend"];
        backend["services"] = json!([]);
        backend.as_object_mut().expect("an object").remove("front");
        let note = json!({"name": "note", "kind": {"type": "text", "max": 1000}});
        let nodes = flow(&mut file, "tip_form")["nodes"].as_array_mut().expect("nodes");
        nodes.push(json!({"id": "row", "kind": {"type": "get", "collection": "checkins"}}));
        let mut inputs = json!({"note": {"node": "row", "output": "note"}});
        let mut fields = vec![note];
        if beside {
            fields.push(json!({"name": "message", "kind": {"type": "longText", "max": 10000}}));
            inputs["message"] = json!({"node": "trigger", "output": "message"});
        }
        nodes.push(json!({"id": "other", "kind": {"type": "seal", "to": "tips", "fields": fields}, "inputs": inputs}));
        let found = seal_faults(&opened(&file).expect("opens"));
        assert_eq!(found.len(), usize::from(!beside), "{found:?}");
    }
}

#[test]
fn what_a_component_gives_may_hold_what_it_was_given() {
    // The component reads the tip; its answer is sealed, and the tip itself is stored.
    let mut file = file();
    let backend = &mut file["site"]["backend"];
    backend["services"] = json!([]);
    backend.as_object_mut().expect("an object").remove("front");
    let field = json!({"name": "message", "kind": {"type": "longText", "max": 10000}});
    backend["collections"].as_array_mut().expect("collections").push(json!({"name": "copies", "fields": [field]}));
    let message = json!({"node": "trigger", "output": "message"});
    let nodes = flow(&mut file, "tip_form")["nodes"].as_array_mut().expect("nodes");
    let component = json!({"type": "component", "file": "components/x.wasm", "sha256": "0".repeat(64), "inputs": [field], "outputs": [field]});
    nodes.push(json!({"id": "c", "kind": component, "inputs": {"message": message}}));
    nodes[0]["inputs"] = json!({"message": {"node": "c", "output": "message"}});
    nodes.push(json!({"id": "keep", "kind": {"type": "store", "collection": "copies"}, "inputs": {"message": message}}));
    let found = seal_faults(&opened(&file).expect("opens"));
    assert!(found.iter().any(|f| f.node == "keep" && f.value == "message"), "{found:?}");
}

#[test]
fn a_tip_stored_and_read_back_is_too_late_whatever_is_sealed_beside_it() {
    for how in ["store", "update"] {
        let mut file = file();
        let backend = &mut file["site"]["backend"];
        backend["services"] = json!([]);
        backend.as_object_mut().expect("an object").remove("front");
        let long = json!({"type": "longText", "max": 10000});
        backend["collections"].as_array_mut().expect("collections").push(json!({"name": "copies", "fields": [{"name": "copy", "kind": long}]}));
        let nodes = flow(&mut file, "tip_form")["nodes"].as_array_mut().expect("nodes");
        nodes
            .push(json!({"id": "keep", "kind": {"type": how, "collection": "copies"}, "inputs": {"copy": {"node": "trigger", "output": "message"}}}));
        nodes.push(json!({"id": "back", "kind": {"type": "get", "collection": "copies"}, "inputs": {"id": {"node": "keep", "output": "id"}}}));
        nodes[0]["inputs"]["message"] = json!({"node": "back", "output": "copy"});
        let found = seal_faults(&opened(&file).expect("opens"));
        assert!(found.iter().any(|f| f.node == "seal" && f.value == "back.copy" && f.why == SealWhy::AlreadyStored), "{how}: {found:?}");
    }
}

#[test]
fn as_many_forms_and_fields_as_before_are_not_the_same_ones() {
    // The tip form made to send to the order form's flow, and the order form taken away: as many forms, and as many of each kind.
    let before = opened(&file()).expect("opens");
    let page = |s: &Site, slug: &str| s.pages.iter().position(|p| p.slug == slug).expect("the page");
    let is_form = |e: &webcraft_model::Element| matches!(e.tag, webcraft_model::Tag::Form { .. });
    let mut after = before.clone();
    let (tips, shop) = (page(&after, "tipline"), page(&after, "shop"));
    let copy = after.pages[tips].body[1].children.iter().find(|e| is_form(e)).expect("the form").clone();
    let form = after.pages[tips].body[1].children.iter_mut().find(|e| is_form(e)).expect("the form");
    form.tag = webcraft_model::Tag::Form { action: "/order2".into(), flow: Some("order_form".into()) };
    after.pages[tips].body[1].children.push(copy);
    let orders = after.pages[shop].body[1].children.iter().position(is_form).expect("the order form");
    after.pages[shop].body[1].children.remove(orders);
    assert!(unsealing(&before, &after).is_some_and(|w| w.contains("one of its forms")), "{:?}", unsealing(&before, &after));
    // A field that took only sealed values takes plain text, and another is made elsewhere.
    let mut after = before.clone();
    for c in &mut after.backend.collections {
        match c.name.as_str() {
            "tips" => c.fields[0].kind = FieldKind::LongText { max: 10 },
            "checkins" => c.fields.push(webcraft_model::Field::new("secret", FieldKind::Sealed)),
            _ => {}
        }
    }
    // Refused for the collection the tips are kept in, before the field is looked at.
    let why = unsealing(&before, &after).expect("refused");
    assert!(why.contains("\"tip\" of \"tips\"") || why.contains("the collection \"tips\""), "{why}");
    // Page code, as an island: a form can be in it.
    let mut after = before.clone();
    after.pages[0].code = Some(webcraft_model::PageCode { syntax: webcraft_model::IslandSyntax::Astro, source: "<form />".into() });
    assert!(unsealing(&before, &after).is_some_and(|w| w.contains("code that could send it elsewhere")));
}
