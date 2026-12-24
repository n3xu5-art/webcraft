//! WC-10a: what each element may hold. Each rule is shown allowed and refused, with its sentence.

use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{Alt, Element, Href, Page, Place, Scope, Site, Tag, content_ok, may_follow, may_have_text, may_hold, why_not_here};

fn site(body: Vec<Element>) -> Site {
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: "S".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn el(tag: Tag, name: &str, kids: Vec<Element>) -> Element {
    Element::new(tag, name).with_children(kids)
}

fn a() -> Tag {
    Tag::A { href: Href::Url("https://example.com".into()) }
}

fn img() -> Tag {
    Tag::Img { src: "a.png".into(), alt: Alt::Decorative }
}

fn th() -> Tag {
    Tag::Th { scope: Scope::Col }
}

fn ok(body: Vec<Element>) {
    assert_eq!(content_ok(&site(body)), Ok(()));
}

/// The sentence of the refusal; the error names the page and the element.
fn refused(body: Vec<Element>) -> String {
    let err = content_ok(&site(body)).expect_err("refused");
    assert_eq!(err.page, "index");
    assert!(err.to_string().ends_with("(on page \"index\")"), "{err}");
    err.why
}

// The rules, one by one.

#[test]
fn a_paragraph_holds_only_text_links_buttons_and_images() {
    ok(vec![el(Tag::P, "", vec![el(a(), "", vec![el(img(), "", vec![])]), el(Tag::Button, "", vec![]), el(img(), "", vec![])]).with_text("x")]);
    assert_eq!(
        refused(vec![el(Tag::P, "", vec![el(Tag::Div, "Card", vec![])])]),
        "\"Card\" (a div) can't be inside a paragraph: a paragraph holds only text, links, buttons and images"
    );
    assert_eq!(
        refused(vec![el(Tag::Heading(2), "", vec![el(Tag::P, "", vec![])])]),
        "A paragraph can't be inside a heading: a heading holds only text, links, buttons and images"
    );
    assert_eq!(
        refused(vec![el(Tag::Button, "Go", vec![el(Tag::Div, "", vec![])])]),
        "A div can't be inside a button: a button holds only text and images"
    );
    let err = content_ok(&site(vec![el(Tag::P, "", vec![el(Tag::Div, "Card", vec![])])])).expect_err("refused");
    assert_eq!(err.element, "Card");
    let err = content_ok(&site(vec![el(Tag::P, "", vec![el(Tag::Div, "", vec![])])])).expect_err("refused");
    assert_eq!(err.element, "div", "an element with no layer name is named by its tag");
}

#[test]
fn a_link_or_button_holds_no_link_or_button_at_any_depth() {
    ok(vec![el(a(), "", vec![el(Tag::Div, "", vec![el(Tag::P, "", vec![])])])]);
    assert_eq!(
        refused(vec![el(a(), "", vec![el(Tag::Div, "", vec![el(Tag::Button, "Buy", vec![])])])]),
        "\"Buy\" (a button) can't be inside a link: a link or button can't hold another link or button"
    );
    assert_eq!(
        refused(vec![el(Tag::Button, "", vec![el(a(), "", vec![])])]),
        "A link can't be inside a button: a button holds only text and images",
        "directly in a button, the button's own rule says it"
    );
    assert!(refused(vec![el(a(), "", vec![el(a(), "", vec![])])]).ends_with("a link or button can't hold another link or button"));
}

#[test]
fn a_link_holds_what_the_element_it_sits_in_holds() {
    // A link may wrap a card where flow goes, and the figure's caption is not flow.
    ok(vec![el(Tag::Div, "", vec![el(a(), "", vec![el(Tag::Section, "", vec![el(Tag::Ul, "", vec![el(Tag::Li, "", vec![])])])])])]);
    ok(vec![el(a(), "", vec![el(Tag::Div, "", vec![])])]); // in the page body
    // In a paragraph it holds only what the paragraph holds.
    assert_eq!(
        refused(vec![el(Tag::P, "", vec![el(a(), "", vec![el(Tag::Div, "Card", vec![])])])]),
        "\"Card\" (a div) can't be inside a link in a paragraph: a paragraph holds only text, links, buttons and images"
    );
    ok(vec![el(Tag::P, "", vec![el(a(), "", vec![el(img(), "", vec![])])])]);
    // A link never holds a part that needs its own parent.
    assert_eq!(
        refused(vec![el(a(), "", vec![el(Tag::Li, "", vec![])])]),
        "A list item can't be inside a link in the page body: a list item goes directly inside a list"
    );
    // And a link can't be where its parent holds no links.
    assert_eq!(refused(vec![el(Tag::Ul, "", vec![el(a(), "", vec![])])]), "A link can't be inside a list: a list holds only list items");
}

#[test]
fn an_image_holds_nothing_and_has_no_text() {
    ok(vec![el(img(), "", vec![])]);
    assert_eq!(refused(vec![el(img(), "", vec![el(Tag::P, "", vec![])])]), "A paragraph can't be inside an image: an image holds nothing");
    assert_eq!(refused(vec![el(img(), "Logo", vec![]).with_text("words")]), "\"Logo\" (an image) can't have text of its own: an image holds nothing");
    ok(vec![el(img(), "", vec![]).with_text(" \n\t ")]);
}

#[test]
fn lists_hold_only_list_items_and_no_text() {
    ok(vec![el(Tag::Ol, "", vec![el(Tag::Li, "", vec![el(Tag::Ul, "", vec![el(Tag::Li, "", vec![])])]).with_text("x")])]);
    assert_eq!(refused(vec![el(Tag::Ul, "", vec![el(Tag::Div, "", vec![])])]), "A div can't be inside a list: a list holds only list items");
    assert_eq!(
        refused(vec![el(Tag::Div, "Row", vec![el(Tag::Li, "Item", vec![])])]),
        "\"Item\" (a list item) can't be inside a div: a list item goes directly inside a list"
    );
    assert_eq!(refused(vec![el(Tag::Li, "", vec![])]), "A list item can't be inside the page body: a list item goes directly inside a list");
    assert_eq!(
        refused(vec![el(Tag::Ul, "Menu", vec![]).with_text("loose")]),
        "\"Menu\" (a list) can't have text of its own: a list holds only list items"
    );
    ok(vec![el(Tag::Ul, "", vec![]).with_text("  ")]);
}

#[test]
fn tables_have_their_parts_in_their_places() {
    let cell = || el(Tag::Td, "", vec![el(Tag::P, "", vec![])]);
    let row = || el(Tag::Tr, "", vec![el(th(), "", vec![]), cell()]);
    ok(vec![el(
        Tag::Table,
        "",
        vec![el(Tag::Caption, "", vec![]), el(Tag::Thead, "", vec![row()]), el(Tag::Tbody, "", vec![row()]), el(Tag::Tbody, "", vec![row()])],
    )]);
    ok(vec![el(Tag::Table, "", vec![row(), row()])]);
    ok(vec![el(Tag::Table, "", vec![])]);
    assert_eq!(
        refused(vec![el(Tag::Table, "", vec![el(Tag::Div, "", vec![])])]),
        "A div can't be inside a table: a table holds only a caption, a header, bodies and rows"
    );
    assert_eq!(
        refused(vec![el(Tag::Table, "", vec![el(Tag::Td, "", vec![])])]),
        "A table cell can't be inside a table: a table cell goes directly inside a table row"
    );
    assert_eq!(
        refused(vec![el(Tag::Thead, "", vec![])]),
        "A table header can't be inside the page body: a table header goes directly inside a table"
    );
    assert_eq!(
        refused(vec![el(Tag::Tr, "", vec![el(Tag::Div, "", vec![])])]),
        "A table row can't be inside the page body: a table row goes inside a table, a table header or a table body"
    );
    assert_eq!(
        refused(vec![el(Tag::Table, "", vec![el(Tag::Tr, "", vec![el(Tag::Div, "", vec![])])])]),
        "A div can't be inside a table row: a table row holds only table cells"
    );
    assert_eq!(
        refused(vec![el(Tag::Table, "", vec![el(Tag::Tbody, "", vec![el(Tag::Td, "", vec![])])])]),
        "A table cell can't be inside a table body: a table cell goes directly inside a table row"
    );
    assert_eq!(
        refused(vec![el(Tag::Table, "T", vec![]).with_text("x")]),
        "\"T\" (a table) can't have text of its own: a table holds only a caption, a header, bodies and rows"
    );
    assert!(refused(vec![el(Tag::Tr, "R", vec![]).with_text("x")]).contains("can't be inside the page body"), "the place is the first break");
    assert_eq!(
        refused(vec![el(Tag::Table, "", vec![el(Tag::Tr, "R", vec![]).with_text("x")])]),
        "\"R\" (a table row) can't have text of its own: a table row holds only table cells"
    );
}

#[test]
fn a_tables_parts_come_in_order() {
    let order = "is out of place in its table: a table has one caption, then one header, then bodies or rows but not both";
    let t = |kids: Vec<Element>| vec![el(Tag::Table, "", kids)];
    let (cap, head, body, row) =
        (|| el(Tag::Caption, "", vec![]), || el(Tag::Thead, "", vec![]), || el(Tag::Tbody, "", vec![]), || el(Tag::Tr, "", vec![]));
    assert_eq!(refused(t(vec![cap(), cap()])), format!("A table caption {order}"));
    assert_eq!(refused(t(vec![head(), cap()])), format!("A table caption {order}"));
    assert_eq!(refused(t(vec![head(), head()])), format!("A table header {order}"));
    assert_eq!(refused(t(vec![body(), head()])), format!("A table header {order}"));
    assert_eq!(refused(t(vec![row(), head()])), format!("A table header {order}"));
    assert_eq!(refused(t(vec![row(), body()])), format!("A table body {order}"));
    assert_eq!(refused(t(vec![body(), row()])), format!("A table row {order}"));
    ok(t(vec![cap(), head(), body(), body()]));
    ok(t(vec![head(), row(), row()]));
}

#[test]
fn a_caption_holds_no_table_and_a_header_cell_holds_no_heading_or_section_at_any_depth() {
    ok(vec![el(Tag::Table, "", vec![el(Tag::Caption, "", vec![el(Tag::P, "", vec![])])])]);
    assert_eq!(
        refused(vec![el(Tag::Table, "", vec![el(Tag::Caption, "", vec![el(Tag::Div, "", vec![el(Tag::Table, "", vec![])])])])]),
        "A table can't be inside a table caption: a caption holds no table"
    );
    let cell = |kid: Element| vec![el(Tag::Table, "", vec![el(Tag::Tr, "", vec![el(th(), "", vec![el(Tag::Div, "", vec![kid])])])])];
    ok(cell(el(Tag::P, "", vec![])));
    ok(vec![el(Tag::Table, "", vec![el(Tag::Tr, "", vec![el(Tag::Td, "", vec![el(Tag::Heading(2), "", vec![])])])])]);
    for tag in [Tag::Header, Tag::Footer, Tag::Section, Tag::Article, Tag::Aside, Tag::Nav, Tag::Heading(3)] {
        assert_eq!(
            refused(cell(el(tag, "", vec![]))).split_once(": ").map(|x| x.1),
            Some("a header cell holds no header, footer, section, article, aside, nav or heading")
        );
    }
}

#[test]
fn a_figure_has_at_most_one_caption_first_or_last() {
    let (cap, p) = (|| el(Tag::Figcaption, "", vec![]), || el(Tag::P, "", vec![]));
    let fig = |kids: Vec<Element>| vec![el(Tag::Figure, "", kids)];
    ok(fig(vec![]));
    ok(fig(vec![cap(), p(), p()]));
    ok(fig(vec![p(), p(), cap()]));
    ok(fig(vec![cap()]));
    let order = "is out of place in its figure: a figure has at most one caption, first or last";
    assert_eq!(refused(fig(vec![cap(), cap()])), format!("A figure caption {order}"));
    assert_eq!(refused(fig(vec![cap(), p(), cap()])), format!("A figure caption {order}"));
    assert_eq!(refused(fig(vec![p(), cap(), p()])), format!("A paragraph {order}"));
    assert_eq!(refused(fig(vec![p(), cap(), cap()])), format!("A figure caption {order}"));
    assert_eq!(
        refused(vec![el(Tag::Div, "", vec![cap()])]),
        "A figure caption can't be inside a div: a figure caption goes directly inside a figure"
    );
    // A caption holds flow content.
    ok(fig(vec![el(Tag::Figcaption, "", vec![el(Tag::Div, "", vec![])]).with_text("x")]));
}

#[test]
fn a_details_starts_with_exactly_one_summary() {
    let summary = || el(Tag::Summary, "", vec![]).with_text("Opening times");
    let details = |kids: Vec<Element>| vec![el(Tag::Details, "", kids)];
    ok(details(vec![summary()]));
    ok(details(vec![summary(), el(Tag::P, "", vec![]), el(Tag::Div, "", vec![el(Tag::Ul, "", vec![])])]));
    // A summary's label may hold an image, and a details may hold another details (after its own summary).
    ok(details(vec![el(Tag::Summary, "", vec![el(img(), "", vec![])]), el(Tag::Details, "", vec![summary()])]));
    let order = "is out of place in its details: a details starts with exactly one summary, and has no other";
    let none = "doesn't start with a summary: a details starts with exactly one summary, its label";
    assert_eq!(refused(details(vec![el(Tag::P, "", vec![]), summary()])), format!("A details {none}"));
    assert_eq!(refused(details(vec![summary(), summary()])), format!("A summary {order}"));
    assert_eq!(refused(details(vec![summary(), el(Tag::P, "", vec![]), summary()])), format!("A summary {order}"));
    assert_eq!(refused(vec![el(Tag::Details, "Questions", vec![])]), format!("\"Questions\" (a details) {none}"));
    assert_eq!(refused(details(vec![])), format!("A details {none}"));
}

#[test]
fn a_summary_stands_only_in_a_details_and_holds_text_and_images() {
    assert_eq!(
        refused(vec![el(Tag::Div, "", vec![el(Tag::Summary, "", vec![])])]),
        "A summary can't be inside a div: a summary goes directly inside a details"
    );
    assert_eq!(refused(vec![el(Tag::Summary, "", vec![])]), "A summary can't be inside the page body: a summary goes directly inside a details");
    let inside = |kid: Element| vec![el(Tag::Details, "", vec![el(Tag::Summary, "", vec![kid])])];
    ok(inside(el(img(), "", vec![])));
    assert_eq!(refused(inside(el(Tag::P, "", vec![]))), "A paragraph can't be inside a summary: a summary holds only text and images");
    assert_eq!(refused(inside(el(a(), "", vec![]))), "A link can't be inside a summary: a summary holds only text and images");
    assert_eq!(refused(inside(el(Tag::Button, "", vec![]))), "A button can't be inside a summary: a summary holds only text and images");
}

#[test]
fn a_details_holds_no_text_of_its_own_and_is_not_inside_a_link_or_button() {
    let mut text = el(Tag::Details, "", vec![el(Tag::Summary, "", vec![]).with_text("Label")]);
    text.text = Some("loose words".into());
    assert_eq!(refused(vec![text]), "A details can't have text of its own: it doesn't hold this");
    let in_link = vec![el(a(), "", vec![el(Tag::Details, "", vec![el(Tag::Summary, "", vec![]).with_text("L")])])];
    assert_eq!(refused(in_link), "A details can't be inside a link: a link or button can't hold a details, which opens and closes itself");
    // The reverse is the ordinary case: a link inside what a details opens.
    ok(vec![el(Tag::Details, "", vec![el(Tag::Summary, "", vec![]).with_text("L"), el(a(), "", vec![]).with_text("Home")])]);
}

#[test]
fn landmarks_nest_only_as_html_allows() {
    ok(vec![
        el(Tag::Header, "", vec![el(Tag::Nav, "", vec![]), el(Tag::Div, "", vec![])]),
        el(Tag::Main, "", vec![el(Tag::Header, "", vec![]), el(Tag::Footer, "", vec![])]),
    ]);
    for outer in [Tag::Article, Tag::Aside, Tag::Footer, Tag::Header, Tag::Nav] {
        let why = refused(vec![el(outer, "", vec![el(Tag::Div, "", vec![el(Tag::Main, "M", vec![])])])]);
        assert!(why.starts_with("\"M\" (a main) can't be inside"), "{why}");
        assert!(why.ends_with("the main content sits in the page itself, or only in boxes"), "{why}");
    }
    // HTML's "hierarchically correct" main: only the page and boxes around it.
    ok(vec![el(Tag::Div, "", vec![el(Tag::Div, "", vec![el(Tag::Main, "", vec![])])])]);
    for outer in [Tag::Main, Tag::Section, Tag::Blockquote, Tag::Figure] {
        let why = refused(vec![el(outer, "", vec![el(Tag::Main, "M", vec![])])]);
        assert!(why.ends_with("the main content sits in the page itself, or only in boxes"), "{why}");
    }
    // One main per page.
    assert_eq!(
        refused(vec![el(Tag::Main, "", vec![]), el(Tag::Div, "", vec![el(Tag::Main, "M", vec![])])]),
        "\"M\" (a main) can't be on this page: a page has one main content, and it has one already"
    );
    assert_eq!(
        refused(vec![el(Tag::Header, "", vec![el(Tag::Div, "", vec![el(Tag::Footer, "F", vec![])])])]),
        "\"F\" (a footer) can't be inside a header: a header or footer can't hold another header or footer"
    );
    assert_eq!(
        refused(vec![el(Tag::Footer, "", vec![el(Tag::Section, "", vec![el(Tag::Header, "", vec![])])])]),
        "A header can't be inside a footer: a header or footer can't hold another header or footer"
    );
    ok(vec![
        el(Tag::Section, "", vec![el(Tag::Header, "", vec![]), el(Tag::Footer, "", vec![])]),
        el(Tag::Article, "", vec![el(Tag::Header, "", vec![])]),
    ]);
}

#[test]
fn the_first_break_in_document_order_is_the_one_reported() {
    let body =
        vec![el(Tag::Div, "fine", vec![]), el(Tag::P, "", vec![el(Tag::Div, "first", vec![])]), el(Tag::P, "", vec![el(Tag::Div, "second", vec![])])];
    assert!(refused(body).starts_with("\"first\""));
    let err = content_ok(&Site {
        pages: vec![
            Page {
                slug: "a".into(),
                title: "A".into(),
                body: vec![],
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
            Page {
                slug: "b".into(),
                title: "B".into(),
                body: vec![el(Tag::Li, "x", vec![])],
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
        ],
        ..site(vec![])
    });
    assert_eq!(err.expect_err("refused").page, "b");
}

#[test]
fn an_element_with_children_deep_inside_is_found_wherever_it_is() {
    let tree = el(Tag::Div, "", vec![el(Tag::Ul, "", vec![el(Tag::Li, "", vec![el(Tag::P, "", vec![el(Tag::Section, "Deep", vec![])])])])]);
    assert_eq!(refused(vec![tree]), "\"Deep\" (a section) can't be inside a paragraph: a paragraph holds only text, links, buttons and images");
}

// The file, and the API.

#[test]
fn a_file_that_breaks_a_rule_is_refused_and_a_site_that_does_is_not_saved() {
    let bad = site(vec![el(Tag::P, "", vec![el(Tag::Div, "Card", vec![])])]);
    // `to_json` reads back what it writes, so a site that breaks a rule can't be saved either.
    let text = serde_json::to_string(&serde_json::json!({ "format": "webcraft", "version": 1, "site": bad })).expect("json");
    match from_json(&text) {
        Err(FileError::BadContent(why)) => assert!(why.contains("\"Card\" (a div) can't be inside a paragraph"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(to_json(&bad), Err(FileError::WouldNotReopen(_))));
    let message = FileError::BadContent("x".into()).to_string();
    assert_eq!(message, "the file has elements in places HTML doesn't allow: x");
    let fine = site(vec![el(Tag::P, "", vec![el(img(), "", vec![])])]);
    assert_eq!(from_json(&to_json(&fine).expect("saves")), Ok(fine));
}

fn every_tag() -> Vec<(&'static str, Tag)> {
    vec![
        ("header", Tag::Header),
        ("nav", Tag::Nav),
        ("main", Tag::Main),
        ("section", Tag::Section),
        ("article", Tag::Article),
        ("aside", Tag::Aside),
        ("footer", Tag::Footer),
        ("div", Tag::Div),
        ("h1", Tag::Heading(1)),
        ("h6", Tag::Heading(6)),
        ("p", Tag::P),
        ("ul", Tag::Ul),
        ("ol", Tag::Ol),
        ("li", Tag::Li),
        ("a", a()),
        ("button", Tag::Button),
        ("img", img()),
        ("figure", Tag::Figure),
        ("figcaption", Tag::Figcaption),
        ("blockquote", Tag::Blockquote),
        ("table", Tag::Table),
        ("caption", Tag::Caption),
        ("thead", Tag::Thead),
        ("tbody", Tag::Tbody),
        ("tr", Tag::Tr),
        ("th", th()),
        ("td", Tag::Td),
        ("details", Tag::Details),
        ("summary", Tag::Summary),
    ]
}

const FLOW: [&str; 21] = [
    "header",
    "nav",
    "main",
    "section",
    "article",
    "aside",
    "footer",
    "div",
    "h1",
    "h6",
    "p",
    "ul",
    "ol",
    "a",
    "button",
    "img",
    "figure",
    "blockquote",
    "table",
    "ul",
    "details",
];

/// What a parent holds, by name, written out here again rather than computed.
fn allowed(parent: Option<&str>, child: &str) -> bool {
    let flow = FLOW.contains(&child);
    // A main sits in the page itself or in boxes, nowhere else.
    if child == "main" {
        return matches!(parent, None | Some("div"));
    }
    match parent {
        None | Some("main" | "section" | "div" | "blockquote" | "li" | "td" | "figcaption") => flow,
        Some("header") => flow && !["main", "header", "footer"].contains(&child),
        Some("footer") => flow && !["main", "header", "footer"].contains(&child),
        Some("nav" | "article" | "aside") => flow && child != "main",
        Some("caption") => flow && child != "table",
        Some("th") => flow && !["header", "footer", "section", "article", "aside", "nav", "h1", "h6"].contains(&child),
        Some("figure") => flow || child == "figcaption",
        Some("details") => flow || child == "summary",
        Some("summary") => child == "img",
        Some("h1" | "h6" | "p") => ["a", "button", "img"].contains(&child),
        Some("button") => child == "img",
        // A link is taken to sit where flow goes.
        Some("a") => flow && !["a", "button", "details"].contains(&child),
        Some("ul" | "ol") => child == "li",
        Some("img") => false,
        Some("table") => ["caption", "thead", "tbody", "tr"].contains(&child),
        Some("thead" | "tbody") => child == "tr",
        Some("tr") => ["th", "td"].contains(&child),
        Some(other) => panic!("no such parent {other}"),
    }
}

#[test]
fn may_hold_says_what_every_pair_of_tags_may_be() {
    let tags = every_tag();
    let mut pairs = 0;
    for (child_name, child) in &tags {
        assert_eq!(may_hold(None, child), allowed(None, child_name), "body holds {child_name}");
        pairs += 1;
        for (parent_name, parent) in &tags {
            assert_eq!(may_hold(Some(parent), child), allowed(Some(parent_name), child_name), "{parent_name} holds {child_name}");
            assert_eq!(Place::body().inside(parent).holds(child), may_hold(Some(parent), child));
            pairs += 1;
        }
    }
    assert_eq!(pairs, 29 * 30);
}

#[test]
fn may_hold_agrees_with_content_ok_for_a_child_in_a_parent() {
    for (_, parent) in every_tag() {
        for (_, child) in every_tag() {
            // Only where the parent itself is somewhere it may be, so only its own rules are in play.
            if !may_hold(None, &parent) {
                continue;
            }
            // A details starts with its summary: a child that isn't one comes after it.
            let label = || el(Tag::Summary, "", vec![]).with_text("Label");
            let child_el = if child == Tag::Details { el(child.clone(), "", vec![label()]) } else { el(child.clone(), "", vec![]) };
            let kids = if parent == Tag::Details && child != Tag::Summary { vec![label(), child_el] } else { vec![child_el] };
            let tree = vec![el(parent.clone(), "", kids)];
            let mut s = site(tree);
            // A table or figure child that is alone is in order.
            s.pages[0].title = "t".into();
            assert_eq!(content_ok(&s).is_ok(), may_hold(Some(&parent), &child), "{parent:?} holds {child:?}");
        }
    }
}

#[test]
fn a_place_walks_down_a_tree_and_remembers_what_it_must() {
    let mut place = Place::body();
    for tag in [Tag::Header, Tag::Div, a(), Tag::Div] {
        place = place.inside(&tag);
    }
    assert!(place.holds(&Tag::P));
    assert!(!place.holds(&Tag::Footer), "a footer in a header, three levels down");
    assert!(!place.holds(&Tag::Main));
    assert!(!place.holds(&Tag::Button), "a button in a link, one level down");
    assert!(!place.holds(&Tag::Li));
    assert_eq!(Place::body().inside(&Tag::P).inside(&a()).why_not("", &Tag::Div).as_deref().map(|s| s.contains("link in a paragraph")), Some(true));
    assert_eq!(place.why_not("", &Tag::P), None);
}

#[test]
fn why_not_here_is_what_content_ok_asks_and_looks_at_the_siblings() {
    let table = Tag::Table;
    let place = Place::body().inside(&table);
    let before = [el(Tag::Tbody, "", vec![])];
    assert_eq!(why_not_here(&place, Some(&table), &[], "", &Tag::Thead), None);
    assert!(why_not_here(&place, Some(&table), &before, "H", &Tag::Thead).is_some_and(|s| s.starts_with("\"H\" (a table header) is out of place")));
    assert!(why_not_here(&place, Some(&table), &before, "", &Tag::Div).is_some_and(|s| s.contains("a table holds only")));
    assert!(may_follow(Some(&table), &before, &Tag::Tbody));
    assert!(!may_follow(Some(&table), &before, &Tag::Tr));
    assert!(may_follow(None, &before, &Tag::Tr), "the body has no order");
}

#[test]
fn only_elements_that_can_hold_text_may_have_it() {
    for (name, tag) in every_tag() {
        let expected = !["ul", "ol", "table", "thead", "tbody", "tr", "img", "details"].contains(&name);
        assert_eq!(may_have_text(&tag), expected, "{name}");
    }
}

// Deep trees.

/// Takes a tree down without recursing, as dropping it would.
fn take_down(mut roots: Vec<Element>) {
    while let Some(mut e) = roots.pop() {
        roots.append(&mut e.children);
    }
}

#[test]
fn a_tree_ten_thousand_deep_is_checked_on_a_small_stack() {
    let outcome = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(|| {
            let mut deepest = el(Tag::Div, "bottom", vec![]);
            for _ in 0..10_000 {
                deepest = el(Tag::Div, "", vec![deepest]);
            }
            let mut s = site(vec![deepest]);
            let first = content_ok(&s);
            // The same tree with a list item at the bottom. (No clones: they recurse too.)
            let mut at = &mut s.pages[0].body[0];
            while !at.children.is_empty() {
                at = &mut at.children[0];
            }
            at.children.push(el(Tag::Li, "Item", vec![]));
            let second = content_ok(&s);
            take_down(std::mem::take(&mut s.pages[0].body));
            (first, second)
        })
        .expect("spawns")
        .join()
        .expect("no overflow");
    assert_eq!(outcome.0, Ok(()));
    let err = outcome.1.expect_err("refused at the bottom");
    assert_eq!(err.element, "Item");
}
