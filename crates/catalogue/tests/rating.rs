//! The rating of what is on a page: widgets intact and changed, plain elements and the caps on them, islands, letters,
//! the site as its weakest page, and the catalogue as embedded.

mod common;

use common::{WIDGET, item, link, page_with, site_of, widget_mut, with_widget};
use webcraft_catalogue::{Basis, Kind, PartKind, Rating, errors, get, items, place, rate_element, rate_page, rate_site, widgets};
use webcraft_model::{Colour, Element, IslandSyntax, Layout, Length, PageCode, Paint, Stack, Tag};

fn code(rated: &webcraft_catalogue::Rated) -> String {
    rated.rating.to_string()
}

// ---- the catalogue as embedded ----

#[test]
fn every_embedded_entry_reads_and_the_widgets_are_rated_and_placeable() {
    assert_eq!(errors(), &[] as &[String]);
    assert!(items().len() >= 32, "the element entries and the widgets: {}", items().len());
    let ids: Vec<&str> = widgets().map(|w| w.entry.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "audio-playlist",
            "canary",
            "card",
            "contact-form",
            "navigation-bar",
            "password",
            "questions",
            "recover",
            "recovery-code",
            "sealed",
            "sealed-keys",
            "sessions",
            "sign-in",
            "sign-up"
        ]
    );
    for w in widgets() {
        assert_eq!(w.fragment.len(), 1, "{}", w.entry.id);
        let record = w.record.as_ref().unwrap_or_else(|| panic!("{} has a record", w.entry.id));
        assert_eq!(record.rating().to_string(), record.code, "{}", w.entry.id);
        assert_eq!(w.signature.len(), 64);
        assert!(w.rating().a.is_some_and(|a| a >= 3), "{} reaches A3: {}", w.entry.id, record.code);
    }
    for i in items().iter().filter(|i| i.entry.kind == Kind::Element) {
        assert!(i.record.is_some(), "{} is rated", i.entry.id);
    }
}

#[test]
fn the_embedded_record_is_the_committed_file() {
    for dir in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalogue")).expect("the catalogue").flatten() {
        let path = dir.path().join("rating.json");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let id = dir.file_name().to_string_lossy().into_owned();
        let record = webcraft_catalogue::Record::from_json(&text).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(get(&id).and_then(|i| i.record.clone()), Some(record), "{id}");
    }
}

#[test]
fn a_record_that_disagrees_with_itself_is_not_read() {
    let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalogue/navigation-bar/rating.json"))
        .expect("the record");
    assert!(webcraft_catalogue::Record::from_json(&text).is_ok());
    let lie = text.replacen("\"code\": \"AS54\"", "\"code\": \"AS55\"", 1);
    assert!(webcraft_catalogue::Record::from_json(&lie).unwrap_err().0.contains("isn't what its digits"));
    let off = text.replacen("\"accessibility\": 5", "\"accessibility\": 9", 1);
    assert!(webcraft_catalogue::Record::from_json(&off).unwrap_err().0.contains("off its ladder"));
    assert!(webcraft_catalogue::Record::from_json("{").is_err());
}

// ---- the code ----

#[test]
fn a_code_is_written_and_read_back() {
    for code in ["AS53-JD", "AS54", "AS5X", "ASX0-T", "ASXX", "AS00-JTDM"] {
        assert_eq!(Rating::parse(code).map(|r| r.to_string()).as_deref(), Some(code));
    }
    for bad in ["", "AS", "AS5", "AS6X", "AS55", "AS543", "IP54", "AS54-", "AS54-DJ", "AS54-JJ", "AS54-Q", "as54", "AS54 "] {
        assert_eq!(Rating::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn x_is_below_every_digit() {
    let at = |code: &str| Rating::parse(code).expect("a code");
    assert!(at("AS54").at_least(&at("AS32")));
    assert!(at("AS32").at_least(&at("AS32")));
    assert!(!at("AS31").at_least(&at("AS32")));
    assert!(!at("AS5X").at_least(&at("AS32")), "a security digit that isn't rated is not 2");
    assert!(!at("ASX4").at_least(&at("AS32")));
    assert!(at("ASXX").at_least(&at("ASXX")), "nothing asked, nothing missed");
    assert!(at("AS00").at_least(&at("AS00")), "0 is a result, not a gap");
    assert!(!at("ASXX").at_least(&at("AS00")), "X is below 0");
}

// ---- widgets: intact and changed ----

#[test]
fn an_intact_widget_rates_as_its_record() {
    for id in ["navigation-bar", "card", "questions"] {
        let site = with_widget(id);
        let page = rate_page(&site, 0).expect("a page");
        assert_eq!(page.rated.rating, item(id).rating(), "{id}");
        // The h1 and the main around it are plain elements, which rate AS54 and hold nothing back.
        assert_eq!(page.parts, 3, "the main, the heading and the widget");
        let by = page.rated.a_by.as_ref().expect("a part set the digit");
        if item(id).rating().a != Some(5) {
            assert!(matches!(&by.kind, PartKind::Widget { id: set, .. } if set == id), "{id}: {by:?}");
            assert_eq!(by.path, WIDGET.to_vec());
            assert_eq!(by.page, "index");
        }
        let el = rate_element(&site, 0, &WIDGET).expect("an element");
        assert_eq!(el.rating, item(id).rating());
        assert!(matches!(el.basis, Basis::Widget { .. }));
    }
    // And for an element inside it.
    let site = with_widget("questions");
    let inside = rate_element(&site, 0, &[0, 1, 1, 0]).expect("the first summary");
    assert_eq!(inside.rating, item("questions").rating());
    assert!(matches!(inside.basis, Basis::Widget { id, root, .. } if id == "questions" && root == WIDGET));
}

#[test]
fn words_and_token_colours_keep_the_link() {
    let mut site = with_widget("card");
    let card = widget_mut(&mut site);
    card.children[2].text = Some("Entirely different words".into());
    card.children[1].children[0].text = Some("Another heading".into());
    card.name = "My card".into();
    let page = rate_page(&site, 0).expect("a page");
    assert_eq!(page.rated.rating, item("card").rating());
    assert!(matches!(rate_element(&site, 0, &WIDGET).expect("rated").basis, Basis::Widget { .. }));
}

#[test]
fn a_tokens_colour_changing_keeps_the_link_but_a_new_token_on_the_element_does_not() {
    use webcraft_model::Token;
    let token = |light: Colour| Token { id: "brand".into(), name: "Brand".into(), light, dark: None, role: Default::default() };
    // The element uses a token, and its link was made with it: the signature keeps the token's name.
    let mut site = with_widget("card");
    widget_mut(&mut site).children[1].style.color = Some(Paint::Token("brand".into()));
    let sig = webcraft_catalogue::signature(widget_mut(&mut site));
    widget_mut(&mut site).entry.as_mut().expect("placed").hash = sig;
    site.tokens = vec![token(Colour::rgb(0x11, 0x11, 0x66))];
    // The catalogue's own structure doesn't have the token, so the link isn't the entry's: it was the entry plus a style.
    assert!(matches!(rate_element(&site, 0, &WIDGET).expect("rated").basis, Basis::Changed { .. }), "a style the entry doesn't have");
    // And with the entry's own structure, the token colours of the site change nothing about the link.
    let mut site = with_widget("card");
    site.tokens = vec![token(Colour::rgb(0x11, 0x11, 0x66))];
    assert!(matches!(rate_element(&site, 0, &WIDGET).expect("rated").basis, Basis::Widget { .. }));
    site.tokens = vec![token(Colour::rgb(0xff, 0xcc, 0x00))];
    assert!(matches!(rate_element(&site, 0, &WIDGET).expect("rated").basis, Basis::Widget { .. }));
}

#[test]
fn a_padding_breaks_the_link_and_the_copy_rates_as_plain_elements() {
    let mut site = with_widget("navigation-bar");
    assert_eq!(rate_site(&site).rated.rating.to_string(), "AS54");
    widget_mut(&mut site).layout = Layout::Stack(Stack { padding: [8.0; 4], ..Stack::default() });
    let rated = rate_site(&site);
    // Plain: a nav, a list, items and three links; a link is operable, so A2.
    assert_eq!(rated.rated.rating.to_string(), "AS24");
    let by = rated.rated.a_by.expect("a part set A");
    assert_eq!(by.kind, PartKind::Element { id: "link".into() });
    assert_eq!(by.name, "Home link", "the first link is named by its layer");
    let el = rate_element(&site, 0, &[0, 1, 0, 0, 0]).expect("a link");
    assert_eq!(el.rating.to_string(), "AS24");
    assert!(matches!(&el.basis, Basis::Changed { id, name, root } if id == "navigation-bar" && name == "Navigation bar" && root == &WIDGET.to_vec()));
}

#[test]
fn an_added_child_a_retag_or_a_removed_one_each_break_it() {
    for change in [
        (|e: &mut Element| e.children.push(Element::new(Tag::P, "").with_text("x"))) as fn(&mut Element),
        |e| e.tag = Tag::Section,
        |e| {
            e.children.pop();
        },
        |e| e.width = Length::Px(200.0),
    ] {
        let mut site = with_widget("card");
        change(widget_mut(&mut site));
        assert!(matches!(rate_element(&site, 0, &WIDGET).expect("rated").basis, Basis::Changed { .. }));
    }
}

#[test]
fn an_entry_that_names_nothing_or_the_wrong_structure_is_not_trusted() {
    let mut site = with_widget("card");
    widget_mut(&mut site).entry.as_mut().expect("placed").id = "no-such-widget".into();
    assert!(matches!(rate_element(&site, 0, &WIDGET).expect("rated").basis, Basis::Changed { .. }));
    let mut site = with_widget("card");
    widget_mut(&mut site).entry.as_mut().expect("placed").hash = "0".repeat(64);
    assert!(matches!(rate_element(&site, 0, &WIDGET).expect("rated").basis, Basis::Changed { .. }));
    // An element entry isn't a widget: it can't be claimed to lend its rating to a subtree.
    let mut site = with_widget("card");
    let mut el = widget_mut(&mut site).clone();
    el.entry = Some(webcraft_model::EntryRef { id: "paragraph".into(), hash: item("paragraph").signature.clone() });
    *widget_mut(&mut site) = el;
    assert!(matches!(rate_element(&site, 0, &WIDGET).expect("rated").basis, Basis::Changed { .. }));
}

#[test]
fn a_hand_set_entry_on_a_copy_of_the_same_structure_is_the_same_structure() {
    let mut site = page_with(vec![]);
    let mut el = item("navigation-bar").fragment[0].clone();
    el.children[0].children[1].children[0].text = Some("Other".into());
    el.entry = Some(webcraft_model::EntryRef { id: "navigation-bar".into(), hash: item("navigation-bar").signature.clone() });
    // Its links go to the fixture's `index`, which this site has.
    site.pages[0].body[0].children.push(el);
    assert_eq!(rate_site(&site).rated.rating, item("navigation-bar").rating());
}

#[test]
fn what_a_site_does_to_an_intact_widget_lowers_it_by_the_same_rules() {
    // A link whose words were taken away has no name.
    let mut site = with_widget("navigation-bar");
    widget_mut(&mut site).children[0].children[0].children[0].text = Some(String::new());
    let el = rate_element(&site, 0, &WIDGET).expect("rated");
    assert!(matches!(el.basis, Basis::Widget { .. }), "the structure is what it was");
    assert_eq!(el.rating.a, Some(0), "but a link with no name is a level-1 failure");
    assert_eq!(rate_site(&site).rated.rating.to_string(), "AS04");
    // Text nobody can read.
    let mut site = with_widget("card");
    widget_mut(&mut site).children[2].style.color = Some(Paint::Colour(Colour::WHITE));
    assert_eq!(rate_element(&site, 0, &WIDGET).expect("rated").rating.a, Some(1));
}

// ---- plain elements ----

#[test]
fn a_page_of_words_and_pictures_rates_well_and_a_link_holds_it_at_a2() {
    let site = page_with(vec![Element::new(Tag::P, "Text").with_text("Some words"), common::picture()]);
    assert_eq!(rate_site(&site).rated.rating.to_string(), "AS54");
    let site = page_with(vec![Element::new(Tag::P, "Text").with_text("Some words"), link("Read the story of the shop")]);
    let rated = rate_site(&site);
    assert_eq!(rated.rated.rating.to_string(), "AS24");
    let by = rated.rated.a_by.expect("a part");
    assert_eq!((by.kind, by.path), (PartKind::Element { id: "link".into() }, vec![0, 2]));
    // A button and the light/dark switch are operable too; so is a summary.
    for tag in [Tag::Button, Tag::ModeSwitch { to_dark: "Dark".into(), to_light: "Light".into() }] {
        let site = page_with(vec![Element::new(tag, "Control").with_text("Go")]);
        assert_eq!(rate_site(&site).rated.rating.a, Some(2));
    }
    let site = page_with(vec![Element::new(Tag::Details, "").with_children(vec![Element::new(Tag::Summary, "").with_text("Open")])]);
    assert_eq!(rate_site(&site).rated.rating.a, Some(2));
}

#[test]
fn a_fixed_width_that_cannot_reflow_caps_a_plain_element_at_a3() {
    let mut wide = Element::new(Tag::P, "Wide").with_text("Words");
    wide.width = Length::Px(640.0);
    let rated = rate_site(&page_with(vec![wide]));
    assert_eq!(rated.rated.rating.to_string(), "AS34");
    assert_eq!(rated.rated.a_by.expect("a part").path, vec![0, 1]);
    let mut fine = Element::new(Tag::P, "Narrow").with_text("Words");
    fine.width = Length::Px(300.0);
    assert_eq!(rate_site(&page_with(vec![fine])).rated.rating.to_string(), "AS54");
}

#[test]
fn text_nobody_can_read_is_a1_and_a_missing_name_is_a0() {
    let mut pale = Element::new(Tag::P, "Pale").with_text("Words");
    pale.style.color = Some(Paint::Colour(Colour::WHITE));
    assert_eq!(rate_site(&page_with(vec![pale])).rated.rating.a, Some(1));
    let nameless = Element::new(Tag::Button, "Nameless");
    assert_eq!(rate_site(&page_with(vec![nameless])).rated.rating.a, Some(0));
    let vague = link("click here");
    assert_eq!(rate_site(&page_with(vec![vague])).rated.rating.a, Some(0));
}

#[test]
fn a_page_with_no_main_or_h1_is_not_lowered_by_it() {
    // A problem of a whole page belongs to no element; Problems lists it, and the rating is of the parts.
    let site = site_of(vec![Element::new(Tag::P, "Text").with_text("Words")]);
    assert!(!webcraft_export::check(&site).is_empty());
    assert_eq!(rate_site(&site).rated.rating.to_string(), "AS54");
}

#[test]
fn a_code_island_or_a_pages_code_is_x_on_both_axes_and_says_which() {
    let island = Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: "{items.map(x => <li>{x}</li>)}".into() }, "Loop");
    let site = page_with(vec![Element::new(Tag::P, "Text").with_text("Words"), island]);
    let rated = rate_site(&site);
    assert_eq!(rated.rated.rating.to_string(), "ASXX");
    assert_eq!(rated.rated.a_by.as_ref().map(|p| p.kind.clone()), Some(PartKind::Island));
    assert_eq!(rated.rated.s_by.as_ref().map(|p| p.path.clone()), Some(vec![0, 2]));
    assert_eq!(rate_element(&site, 0, &[0, 2]).expect("rated").basis, Basis::Island);
    let mut site = page_with(vec![]);
    site.pages[1].code = Some(PageCode { syntax: IslandSyntax::Jsx, source: "const a = 1;".into() });
    let rated = rate_site(&site);
    assert_eq!(rated.rated.rating.to_string(), "ASXX");
    assert_eq!(rated.rated.a_by.expect("a part").kind, PartKind::PageCode);
    assert_eq!(rated.pages[0].rated.rating.to_string(), "AS54", "the other page is what it was");
}

#[test]
fn letters_are_joined_and_a_site_is_its_weakest_page() {
    let switch = Element::new(Tag::ModeSwitch { to_dark: "Dark".into(), to_light: "Light".into() }, "Switch").with_text("Go");
    let mut site = page_with(vec![switch]);
    let rated = rate_site(&site);
    assert_eq!(rated.rated.rating.letters.text(), "JD", "the switch needs script and stores a choice");
    assert!(rated.rated.rating.to_string().ends_with("-JD"), "{}", rated.rated.rating);
    // A second page that rates lower sets the site's digits; the letters of both pages are joined.
    let mut weak = Element::new(Tag::P, "Wide").with_text("Words");
    weak.width = Length::Px(900.0);
    site.pages[1].body = vec![Element::new(Tag::Main, "Content").with_children(vec![Element::new(Tag::Heading(1), "T").with_text("About"), weak])];
    let rated = rate_site(&site);
    assert_eq!(rated.pages.iter().map(|p| code(&p.rated)).collect::<Vec<_>>(), ["AS23-JD", "AS34"]);
    assert_eq!(rated.rated.rating.to_string(), "AS23-JD", "A from the switch's page, which is weaker; both pages' letters");
    assert_eq!(rated.rated.a_by.expect("a part").page, "index");
    assert_eq!(rated.parts, rated.pages.iter().map(|p| p.parts).sum::<usize>());
}

#[test]
fn nothing_to_rate_is_the_best_rating_and_no_part() {
    let site = site_of(vec![]);
    let rated = rate_site(&site);
    assert_eq!((rated.parts, rated.rated.a_by, rated.rated.s_by), (0, None, None));
    assert_eq!(rated.rated.rating, Rating::top());
    assert!(rate_page(&site, 9).is_none());
    assert!(rate_element(&site, 0, &[0]).is_none());
    assert!(rate_element(&site, 7, &[]).is_none());
}

#[test]
fn a_deep_tree_is_rated_without_recursion() {
    let mut el = Element::new(Tag::Div, "");
    for _ in 0..3_000 {
        el = Element::new(Tag::Div, "").with_children(vec![el]);
    }
    let site = site_of(vec![el]);
    let rated = rate_site(&site);
    assert!(rated.parts > 0);
    let mut roots = site.pages.into_iter().flat_map(|p| p.body).collect::<Vec<_>>();
    while let Some(mut e) = roots.pop() {
        roots.append(&mut e.children);
    }
}

// ---- placing ----

#[test]
fn place_sets_the_entry_and_points_links_at_pages_the_site_has() {
    let site = page_with(vec![]);
    let nav = place(item("navigation-bar"), &site, 0).expect("places");
    let entry = nav.entry.as_ref().expect("an entry");
    assert_eq!((entry.id.as_str(), entry.hash.as_str()), ("navigation-bar", item("navigation-bar").signature.as_str()));
    // A site with no `index` page: the links go to the open page, and the rating is kept.
    let mut other = site.clone();
    other.pages[0].slug = "home".into();
    other.pages.truncate(1);
    let nav = place(item("navigation-bar"), &other, 0).expect("places");
    let mut stack = vec![&nav];
    let mut links = 0;
    while let Some(el) = stack.pop() {
        if let Tag::A { href: webcraft_model::Href::Page(slug) } = &el.tag {
            assert_eq!(slug, "home");
            links += 1;
        }
        stack.extend(el.children.iter());
    }
    assert_eq!(links, 3);
    other.pages[0].body = vec![Element::new(Tag::Main, "Content").with_children(vec![Element::new(Tag::Heading(1), "T").with_text("x"), nav])];
    assert_eq!(rate_site(&other).rated.rating, item("navigation-bar").rating());
    assert!(webcraft_export::export(&other).is_ok(), "the placed widget exports");
}

#[test]
fn a_stylesheet_island_sets_accessibility_to_x_and_leaves_security() {
    let site = page_with(vec![Element::new(Tag::P, "Text").with_text("Words")]);
    let before = rate_site(&site);
    let mut with = site;
    with.style_island = Some("a:hover { color: red; }\n".into());
    let rated = rate_site(&with);
    assert_eq!(rated.rated.rating.a, None, "accessibility is X");
    assert_eq!(rated.rated.rating.s, before.rated.rating.s, "security is unchanged");
    assert!(matches!(rated.rated.a_by.as_ref().map(|p| &p.kind), Some(PartKind::StyleIsland)));
    assert_ne!(rated.rated.s_by.as_ref().map(|p| &p.kind), Some(&PartKind::StyleIsland));
}

#[test]
fn only_a_widget_is_placed() {
    let site = page_with(vec![]);
    assert!(place(item("paragraph"), &site, 0).unwrap_err().0.contains("is an element"));
}

// ---- components (WC-27a) ----

#[test]
fn a_component_node_makes_the_site_x_and_names_itself() {
    use webcraft_model::{Backend, Flow, Grants, Method, Node, NodeKind, Trigger};
    let mut site = site_of(vec![]);
    let plain = rate_site(&site);
    let node = Node::new(
        "make",
        NodeKind::Component { file: "components/a.wasm".into(), sha256: "0".repeat(64), inputs: vec![], outputs: vec![], grants: Grants::default() },
    );
    site.backend = Backend {
        flows: vec![Flow {
            id: "f".into(),
            trigger: Trigger::Request { method: Method::Post, path: "/a".into(), fields: vec![] },
            start: None,
            nodes: vec![node],
            access: Default::default(),
        }],
        ..Backend::default()
    };
    let rated = rate_site(&site);
    assert_eq!((rated.rated.rating.a, rated.rated.rating.s), (None, None), "X on both axes: {}", code(&rated.rated));
    assert_ne!(code(&plain.rated), code(&rated.rated));
    assert_eq!(rated.rated.a_by.as_ref().map(|p| p.kind.clone()), Some(PartKind::Component { flow: "f".into(), node: "make".into() }));
    let said = webcraft_catalogue::words::site_line(&site, &rated);
    assert!(said.contains("component") && said.contains("make"), "{said}");
}
