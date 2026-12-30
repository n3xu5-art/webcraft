//! WC-36a: where a part that `serve` draws may stand (`docs/design.md` §48). Each rule is shown refused, with its sentence, and its allowed
//! shape beside it; a file with a part is version 2, and one without is as it was.

use webcraft_model::file::{file_version, from_json, to_json};
use webcraft_model::{
    Access, Backend, Collection, Element, Field, FieldKind, Href, IslandSyntax, Page, PageCode, Provider, ProviderKind, ServedPart, SignUp, Site,
    Tag, backend_ok, content_ok, may_have_text, page_has_data, sealed_to, served_fault, served_parts, unsealing,
};

fn el(tag: Tag) -> Element {
    Element::new(tag, "")
}

fn served(part: ServedPart) -> Element {
    el(Tag::Served { part })
}

fn page(slug: &str, access: Access, children: Vec<Element>) -> Page {
    Page {
        slug: slug.into(),
        title: slug.into(),
        body: vec![el(Tag::Main).with_children(children)],
        code: None,
        access,
        inputs: Vec::new(),
        item: None,
        feed: None,
    }
}

/// A site with its own accounts and n3xu5, a collection anyone may see, and these pages.
fn site(pages: Vec<Page>) -> Site {
    let posts = Collection {
        name: "posts".into(),
        fields: vec![Field::new("title", FieldKind::Text { max: 80 }).required()],
        shown_to: Some(Access::Anyone),
    };
    let provider = |id: &str, kind| Provider { id: id.into(), kind, label: id.into() };
    let auth = vec![provider("local", ProviderKind::Local { sign_up: SignUp::Open }), provider("n3xu5", ProviderKind::N3xu5)];
    let mut site = from_json(include_str!("../../../docs/examples/wc28a/blog.webcraft")).expect("the example");
    site.backend = Backend { collections: vec![posts], auth, ..Default::default() };
    site.pages = pages;
    site
}

fn refused(site: &Site) -> String {
    backend_ok(site).expect_err("refused").to_string()
}

#[test]
fn both_parts_may_stand_on_one_page_that_anyone_sees() {
    let site = site(vec![page("index", Access::Anyone, vec![served(ServedPart::SignIn), served(ServedPart::SignUp)])]);
    backend_ok(&site).expect("allowed");
    content_ok(&site).expect("where a div may stand");
    served_fault(&site).expect("both work here");
    assert_eq!(served_parts(&site.pages[0]), vec![(vec![0, 0], ServedPart::SignIn), (vec![0, 1], ServedPart::SignUp)]);
    assert!(page_has_data(&site.pages[0]), "it is written anew for each visit");
    assert_eq!(file_version(&site), 2, "an older WebCraft says it can't open it");
    assert_eq!(from_json(&to_json(&site).expect("saves")).expect("opens again"), site);
}

#[test]
fn a_part_stands_once_on_a_page_and_never_among_rows() {
    let twice =
        site(vec![page("index", Access::Anyone, vec![served(ServedPart::SignIn), el(Tag::Div).with_children(vec![served(ServedPart::SignIn)])])]);
    assert!(refused(&twice).contains("sign-in part is on the page twice"), "{}", refused(&twice));
    let rows = Tag::Repeat { collection: "posts".into(), filter: None, order: None, limit: Some(5), group: None, empty: None };
    let details = el(Tag::Details).with_children(vec![el(Tag::Div).with_children(vec![served(ServedPart::SignUp)])]);
    let closed = site(vec![page("index", Access::Anyone, vec![details])]);
    assert!(refused(&closed).contains("opens and closes"), "a recovery code would be out of sight: {}", refused(&closed));
    let deep = el(rows).with_children(vec![el(Tag::Div).with_children(vec![served(ServedPart::SignUp)])]);
    let among = site(vec![page("index", Access::Anyone, vec![deep])]);
    assert!(refused(&among).contains("sign-up part stands inside a repeat"), "{}", refused(&among));
    let mut item = page("post", Access::Anyone, vec![served(ServedPart::SignIn)]);
    item.item = Some("posts".into());
    let item = site(vec![item]);
    assert!(refused(&item).contains("shows one row"), "{}", refused(&item));
}

#[test]
fn a_page_where_people_sign_in_is_for_anyone() {
    for part in ServedPart::ALL {
        let members = site(vec![page("index", Access::SignedIn, vec![served(part)])]);
        if part.is_before_sign_in() {
            assert!(refused(&members).contains("whom nobody could join"), "{}", refused(&members));
        } else {
            backend_ok(&members).expect("it is for someone who is signed in");
        }
    }
}

#[test]
fn no_code_stands_on_a_page_where_a_password_is_typed() {
    for part in ServedPart::ALL.into_iter().filter(|p| !matches!(p, ServedPart::Sessions | ServedPart::Canary)) {
        let island = Element::new(Tag::Island { syntax: IslandSyntax::Html, source: "<p>Hi</p>".into() }, "Code");
        let mut with_island = site(vec![page("index", Access::Anyone, vec![served(part)]), page("about", Access::Anyone, vec![island.clone()])]);
        backend_ok(&with_island).expect("code on another page is no matter");
        with_island.pages[0].body[0].children.push(el(Tag::Div).with_children(vec![island]));
        assert!(refused(&with_island).contains("also holds code"), "{}", refused(&with_island));
        let mut with_code = site(vec![page("index", Access::Anyone, vec![served(part)])]);
        with_code.pages[0].code = Some(PageCode { syntax: IslandSyntax::Astro, source: String::new() });
        assert!(refused(&with_code).contains("also holds code"), "{}", refused(&with_code));
    }
}

#[test]
fn a_part_holds_nothing_and_stands_in_no_form_link_or_button() {
    let part = ServedPart::SignIn;
    assert!(!may_have_text(&Tag::Served { part }));
    for outer in [el(Tag::Form { action: String::new(), flow: None }), el(Tag::A { href: Href::Page("index".into()) })] {
        let within = site(vec![page("index", Access::Anyone, vec![outer.with_children(vec![served(part)])])]);
        content_ok(&within).expect_err("refused");
    }
    let full = site(vec![page("index", Access::Anyone, vec![served(part).with_children(vec![el(Tag::P)])])]);
    content_ok(&full).expect_err("it has no children");
}

#[test]
fn a_part_that_the_site_can_t_use_is_found_before_publishing_but_may_be_made_first() {
    let mut site = site(vec![page("index", Access::Anyone, vec![served(ServedPart::SignIn), served(ServedPart::SignUp)])]);
    site.backend.auth.remove(0);
    backend_ok(&site).expect("a design may come before its accounts");
    let why = served_fault(&site).expect_err("no accounts of its own").to_string();
    assert!(why.contains("sign-up part") && why.contains("accounts on this site"), "{why}");
    site.backend.auth.clear();
    let why = served_fault(&site).expect_err("no way to sign in").to_string();
    assert!(why.contains("sign-in part") && why.contains("no way to sign in"), "{why}");
}

#[test]
fn a_part_in_a_question_for_the_client_is_judged_but_isn_t_there_to_sign_in_with() {
    let mut asked = el(Tag::Div).with_children(vec![served(ServedPart::SignIn)]);
    asked.review = Some(webcraft_model::ReviewMark::Ask { id: "q1".into(), question: "Members?".into() });
    let site = site(vec![page("index", Access::Anyone, vec![asked, served(ServedPart::SignUp)])]);
    assert_eq!(served_parts(&site.pages[0]), vec![(vec![0, 1], ServedPart::SignUp)]);
}

#[test]
fn on_a_site_that_seals_only_the_designer_moves_a_part() {
    let plain = site(vec![page("index", Access::Anyone, vec![])]);
    let with = |site: &Site| {
        let mut site = site.clone();
        site.pages[0].body.push(served(ServedPart::SignIn));
        site
    };
    assert_eq!(unsealing(&plain, &with(&plain)), None, "a site that seals nothing");
    let ledger = from_json(include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft")).expect("opens");
    assert!(unsealing(&ledger, &with(&ledger)).is_some(), "a part takes what people type, as a form does");
    assert!(unsealing(&with(&ledger), &ledger).is_some());
}

/// The tipline sample after `change` to its file.
fn tipline(change: impl FnOnce(&mut serde_json::Value)) -> Site {
    let mut file = serde_json::from_str(include_str!("../../../samples/tipline/tipline.webcraft")).expect("json");
    change(&mut file);
    from_json(&file.to_string()).expect("opens")
}

/// What the page of the tip form says of who can read it, or why it can't.
fn tips_to(site: &Site) -> Result<&str, String> {
    let page = site.pages.iter().find(|p| p.slug == "send").expect("the page");
    sealed_to(site, page).map_err(|why| why.said_of(ServedPart::Sealed))
}

#[test]
fn a_page_says_it_is_sealed_only_when_everything_its_forms_send_is() {
    let site = tipline(|_| {});
    assert_eq!(tips_to(&site), Ok("tips"));
    served_fault(&site).expect("the sample has the part");
    let refused = |says: &str, change: &dyn Fn(&mut serde_json::Value)| {
        let site = tipline(|file| change(file));
        let why = tips_to(&site).expect_err(says);
        assert!(why.contains(says), "{why}");
        let whole = served_fault(&site).expect_err(says).to_string();
        assert!(whole.contains(says), "{whole}");
    };
    // The way to reach the sender is no longer sealed with the words.
    refused("sends \"contact\"", &|file| {
        let seal = &mut file["site"]["backend"]["flows"][0]["nodes"][0];
        seal["inputs"].as_object_mut().expect("inputs").remove("contact");
    });
    refused("a form of the page isn't sealed", &|file| {
        let pages = file["site"]["pages"].as_array_mut().expect("pages");
        let send = pages.iter_mut().find(|p| p["slug"] == "send").expect("the page");
        let other = serde_json::json!({"tag": {"type": "form", "value": {"action": "/search"}}});
        let main = &mut send["body"][1]["children"][0]["children"];
        let mut form = main[3].clone();
        form["tag"] = other["tag"].clone();
        main.as_array_mut().expect("the page").push(form);
    });
    let flow = |file: &mut serde_json::Value, change: &dyn Fn(&mut Vec<serde_json::Value>)| {
        change(file["site"]["backend"]["flows"][0]["nodes"].as_array_mut().expect("nodes"));
    };
    let test = |then: &str| {
        serde_json::json!({"id": "which", "kind": {"type": "if", "op": "eq"},
            "inputs": {"left": {"node": "trigger", "output": "contact"}, "right": "x"}, "next": {"then": then, "else": "answer"}})
    };
    // A way to be kept with no seal, and a way that tells what was sent.
    refused("chooses what to do before it seals", &|file| {
        file["site"]["backend"]["flows"][0]["start"] = "which".into();
        flow(file, &|nodes| nodes.push(test("seal")));
    });
    refused("chooses what to do before it seals", &|file| {
        flow(file, &|nodes| {
            nodes[1]["next"]["next"] = "which".into();
            nodes.push(test("tell"));
        });
    });
    // Who sent it, in the clear beside the sealed words.
    refused("keeps or sends who the person is", &|file| {
        file["site"]["backend"]["flows"][0]["access"] = serde_json::json!({"type": "signedIn"});
        flow(file, &|nodes| nodes[2]["inputs"]["message"] = serde_json::json!({"node": "trigger", "output": "person.name"}));
    });
    refused("sealed to different lists", &|file| {
        flow(file, &|nodes| {
            let mut second = nodes[0].clone();
            second["id"] = "again".into();
            second["kind"]["to"] = "others".into();
            second["next"] = serde_json::json!({"next": "store"});
            nodes[0]["next"]["next"] = "again".into();
            nodes.push(second);
        });
    });
    refused("a part for a password", &|file| {
        let pages = file["site"]["pages"].as_array_mut().expect("pages");
        let send = pages.iter_mut().find(|p| p["slug"] == "send").expect("the page");
        let main = send["body"][1]["children"][0]["children"].as_array_mut().expect("the page");
        let mut part = main[2].clone();
        part["tag"]["value"]["part"] = "signIn".into();
        main.push(part);
    });
    let mut empty = site;
    empty.pages.iter_mut().find(|p| p.slug == "send").expect("the page").body[1].children.clear();
    assert!(tips_to(&empty).expect_err("no form").contains("the page has no form"));
}
