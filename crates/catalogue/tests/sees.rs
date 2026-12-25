//! Who gets to see a visitor's data (`docs/design.md` §15.9): the answer for each entry, for what a file says that no record can, and for a
//! page and a site as the worst of their parts, with the part named.

mod common;

use common::page_with;
use webcraft_catalogue::words::{details_header, sees_line, site_sees_line, widget_row};
use webcraft_catalogue::{Item, PartKind, Sees, element_sees, get, items, page_sees, site_sees};
use webcraft_model::{
    Alt, Backend, Collection, Element, Field, FieldKind, Flow, Grants, Href, Input, IslandSyntax, Node, NodeKind, Provider, ProviderKind, SignUp,
    Site, Tag, Trigger, VideoHost, VideoLoad,
};

fn seen(site: &Site) -> (Sees, String) {
    let seen = site_sees(site);
    (seen.sees, site_sees_line(site, &seen))
}

fn image(src: &str) -> Element {
    Element::new(Tag::Img { src: src.into(), alt: Alt::Text("A lamp".into()) }, "Lamp")
}

fn video() -> Element {
    let tag = Tag::Video { host: VideoHost::YouTube, id: "YbJOTdZBX1g".into(), poster: None, title: "Tour".into(), load: VideoLoad::PosterFirst };
    Element::new(tag, "Tour")
}

#[test]
fn every_entry_has_the_answer_its_record_and_its_own_parts_give() {
    let fills = ["contact-form", "form", "input", "textarea", "select", "submit"];
    for item in items() {
        let id = item.entry.id.as_str();
        let expected = match id {
            "youtube-player" | "youtube-poster-first" => Sees::Who,
            // An option and a label hold words; the list and the form round them hold what a visitor gives.
            _ if fills.contains(&id) => Sees::Site,
            _ if item.fragment.iter().any(|e| e.children.iter().any(|c| matches!(c.tag, Tag::Form { .. }))) => Sees::Site,
            _ if matches!(id, "label" | "option") => continue,
            _ => Sees::Nobody,
        };
        assert_eq!(item.sees(), expected, "{id}");
    }
    // The switch keeps a choice on the visitor's own device, which nobody gets.
    assert_eq!(get("mode-switch").map(|i| (i.sees(), i.rating().letters.d)), Some((Sees::Nobody, true)));
    // An entry that wasn't run is not known, however plain it looks.
    assert_eq!(Item { record: None, ..get("card").expect("a card").clone() }.sees(), Sees::Unknown);
    // Another party that is contacted and keeps nothing the run couldn't see learns of a visit, and no more.
    let mut plain = get("youtube-player").expect("the player").clone();
    let record = plain.record.as_mut().expect("a record");
    record.letters = record.letters.replace('D', "");
    assert_eq!(plain.sees(), Sees::Visit);
}

#[test]
fn an_entrys_row_says_it_and_whether_it_waits_and_its_details_say_who_made_it() {
    let row = |id: &str| widget_row(get(id).expect("an entry"));
    assert!(row("card").ends_with("Visitors' data: nobody gets any"), "{}", row("card"));
    assert!(row("contact-form").ends_with("only this site gets what they give"), "{}", row("contact-form"));
    assert!(row("youtube-player").ends_with("others can learn who they are"), "it contacts them as the page opens: {}", row("youtube-player"));
    assert!(row("youtube-poster-first").ends_with("others can learn who they are, once they press something"), "{}", row("youtube-poster-first"));
    assert_eq!(details_header(get("youtube-player").expect("an entry"))[1], "Made by YouTube.");
    assert_eq!(details_header(get("card").expect("an entry"))[1], "Made by WebCraft.");
}

#[test]
fn a_page_and_a_site_are_as_their_worst_part_and_name_it() {
    let link = Element::new(Tag::A { href: Href::Page("index".into()) }, "Home link").with_text("Back");
    let plain = page_with(vec![link.clone(), image("lamp.png")]);
    assert_eq!(seen(&plain), (Sees::Nobody, "Visitors' data: nobody gets any.".to_owned()));
    let form = Element::new(Tag::Form { action: "/ask".into(), flow: None }, "Ask us");
    let asks = page_with(vec![form.clone(), link]);
    assert_eq!(seen(&asks).1, "Visitors' data: only this site gets what they give, because of the form \u{201c}Ask us\u{201d} on Home.");
    // A picture kept elsewhere tells that place of each visit.
    let far = page_with(vec![form.clone(), image("https://pictures.example/lamp.png")]);
    assert_eq!(seen(&far).1, "Visitors' data: others see them visit, because of the image \u{201c}Lamp\u{201d} on Home.");
    let tour = page_with(vec![form, image("//pictures.example/lamp.png"), video()]);
    assert_eq!(seen(&tour).0, Sees::Who);
    let code = page_with(vec![video(), Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: "{x}".into() }, "Loop")]);
    assert_eq!((seen(&code).0, page_sees(&code.pages[0]).by.map(|p| p.kind)), (Sees::Unknown, Some(PartKind::Island)));
    // An element's answer covers what it holds.
    assert_eq!(element_sees(&tour, 0, &[0]), Some(Sees::Who));
    assert_eq!(element_sees(&tour, 0, &[0, 9]), None);
    assert_eq!(sees_line(Sees::Does), "Visitors' data: others learn what they do.");
    // The first of two that are as bad is the one that is named.
    let two = page_with(vec![image("https://a.example/1.png"), image("https://b.example/2.png")]);
    assert_eq!(site_sees(&two).by.expect("a part").path.last(), page_sees(&two.pages[0]).by.expect("a part").path.last());
}

#[test]
fn signing_in_through_someone_else_tells_them_who_a_visitor_is() {
    let with = |kind: ProviderKind| {
        let mut site = page_with(vec![]);
        site.backend.auth = vec![Provider { id: "way".into(), kind, label: "Sign in with Example".into() }];
        seen(&site)
    };
    assert_eq!(with(ProviderKind::Local { sign_up: SignUp::Open }).0, Sees::Nobody);
    let (sees, line) = with(ProviderKind::Github);
    assert_eq!(sees, Sees::Who);
    assert_eq!(line, "Visitors' data: others can learn who they are, because of the way to sign in \u{201c}Sign in with Example\u{201d}.");
}

/// A component is judged by where it may send, by what is wired into it and by what it may read.
#[test]
fn a_component_tells_others_only_what_it_gets_and_only_if_it_may_send() {
    let with = |grants: Grants, output: &str| {
        let kind = NodeKind::Component { file: "components/a.wasm".into(), sha256: "0".repeat(64), inputs: vec![], outputs: vec![], grants };
        let mut site = page_with(vec![]);
        site.backend = Backend {
            collections: vec![
                Collection { name: "orders".into(), fields: vec![Field::new("buyer", FieldKind::Person)], shown_to: None },
                Collection { name: "prices".into(), fields: vec![Field::new("price", FieldKind::Text { max: 9 })], shown_to: None },
            ],
            flows: vec![Flow {
                id: "f".into(),
                trigger: Trigger::Form,
                start: None,
                nodes: vec![Node::new("quote", kind).with_input("x", Input::wire("trigger", output))],
                access: Default::default(),
            }],
            ..Backend::default()
        };
        seen(&site)
    };
    let sends = || Grants { http: vec!["https://api.example.org".into()], ..Grants::default() };
    assert_eq!(with(Grants::default(), "person.id").0, Sees::Site, "with nowhere to send to, it stays");
    assert_eq!(with(sends(), "price").0, Sees::Does);
    for who in ["person.id", "person.name", "buyer"] {
        assert_eq!(with(sends(), who).0, Sees::Who, "{who}");
    }
    assert_eq!(with(Grants { read: vec!["prices".into()], ..sends() }, "price").0, Sees::Does);
    let (sees, line) = with(Grants { read: vec!["orders".into()], ..sends() }, "price");
    assert_eq!((sees, line.as_str()), (Sees::Who, "Visitors' data: others can learn who they are, because of the component \u{201c}quote\u{201d}."));
}
