//! The words of a rating: a sentence for every digit and every letter, the same wherever a rating is shown.

mod common;

use common::{item, link, page_with};
use webcraft_catalogue::words::{details_header, details_rows, element_line, kind_name, meaning, site_line, told, widget_row};
use webcraft_catalogue::{Item, Kind, Letters, Rating, rate_element, rate_site};
use webcraft_model::{Element, IslandSyntax, Tag};

fn code(text: &str) -> Rating {
    Rating::parse(text).unwrap_or_else(|| panic!("{text} is a code"))
}

#[test]
fn every_accessibility_digit_has_its_own_clause_and_so_does_x() {
    let said: Vec<String> = ["AS0X", "AS1X", "AS2X", "AS3X", "AS4X", "AS5X", "ASXX"].iter().map(|c| meaning(&code(c))).collect();
    let first: Vec<&str> = said.iter().map(|s| s.split("; ").next().expect("a clause")).collect();
    let mut unique = first.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), 7, "{first:?}");
    assert_eq!(first[0], "fails a basic accessibility check");
    assert_eq!(first[4], "keyboard and screen reader names checked");
    assert_eq!(first[6], "accessibility not rated");
}

#[test]
fn every_security_digit_has_its_own_clause_and_so_does_x() {
    let said: Vec<String> = ["ASX0", "ASX1", "ASX2", "ASX3", "ASX4", "ASXX"].iter().map(|c| meaning(&code(c))).collect();
    let second: Vec<&str> = said.iter().map(|s| s.split("; ").nth(1).expect("a clause")).collect();
    let mut unique = second.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), 6, "{second:?}");
    assert_eq!(second[0], "fails a security check");
    assert_eq!(second[3], "nothing leaves the site");
    assert_eq!(second[4], "works with no script at all");
    assert_eq!(second[5], "security not rated");
}

#[test]
fn every_letter_has_a_clause_after_the_digits_in_order() {
    assert_eq!(
        meaning(&code("AS42-JD")),
        "keyboard and screen reader names checked; nothing leaves the site; needs JavaScript for some of what it does; \
         stores something on the reader's device"
            .replace("nothing leaves the site", "contacts no one until the reader acts")
    );
    let all = meaning(&code("AS00-JTDM"));
    let clauses: Vec<&str> = all.split("; ").collect();
    assert_eq!(clauses.len(), 6, "{all}");
    assert_eq!(
        &clauses[2..],
        [
            "needs JavaScript for some of what it does",
            "contacts another origin at some point",
            "stores something on the reader's device",
            "checked by a person with a screen reader",
        ]
    );
    assert_eq!(told(&code("AS53-JD")), format!("AS53-JD: {}", meaning(&code("AS53-JD"))));
    assert_eq!(Letters::from_text("JDM").text(), "JDM");
}

#[test]
fn a_widgets_row_and_details_say_the_code_and_the_words_never_the_code_alone() {
    let nav = item("navigation-bar");
    let row = widget_row(nav);
    assert!(row.starts_with("Navigation bar \u{2014} AS54: "), "{row}");
    assert!(row.contains("works with no script at all"));
    let header = details_header(nav);
    assert_eq!(header[0], row);
    assert!(row.ends_with(". Visitors' data: nobody gets any"), "{row}");
    assert_eq!(header[1], "Made by WebCraft.");
    assert!(header[2].starts_with("Rated on 20") && header[2].contains("Measured in the Blueprint preset"), "{header:?}");
    assert_eq!(header.len(), 3, "no letters, so none spelled out");
    let rows = details_rows(nav);
    assert_eq!(rows.len(), nav.record.as_ref().expect("a record").checks.len());
    assert!(rows.iter().all(|r| r.contains(": passed. ") || r.contains(": failed. ") || r.contains(": couldn't be decided. ")), "{rows:?}");
    // A check that stopped a ladder says what stopped it: the switch can't work with scripts off, so it stops at S4.
    let switch = item("mode-switch");
    let failed: Vec<String> = details_rows(switch).into_iter().filter(|r| r.contains(": failed. ")).collect();
    let stop = failed.iter().find(|r| r.starts_with("Security 4")).expect("a failed S4 check");
    assert!(!stop.ends_with("Above the level reached, so it didn't count."), "the stop counts: {stop}");
}

#[test]
fn an_item_with_letters_spells_each_one_out_and_one_without_a_record_says_so() {
    let switch = item("mode-switch");
    let header = details_header(switch);
    assert_eq!(header.len(), 5, "{header:?}");
    assert_eq!(header[3], "J: needs JavaScript for some of what it does");
    assert_eq!(header[4], "D: stores something on the reader's device");
    let unrated = Item { record: None, ..item("card").clone() };
    assert_eq!(details_header(&unrated)[2], "It hasn't been rated yet.");
    assert!(details_rows(&unrated).is_empty());
    assert_eq!(widget_row(&unrated), "Card \u{2014} ASXX: accessibility not rated; security not rated. Visitors' data: not known who gets it");
}

#[test]
fn the_sites_line_names_the_part_the_page_and_when_two_parts_set_two_digits_each() {
    let site = page_with(vec![link("Read the story of the shop")]);
    let rated = rate_site(&site);
    assert_eq!(site_line(&site, &rated), "This site rates AS24 because of the link \u{201c}Read the story of the shop\u{201d} on Home.");
    // Two parts: a link sets A and a code island sets both to X, which wins both digits, so one part.
    let island = Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: "{x}".into() }, "Loop");
    let site = page_with(vec![link("Read the story of the shop"), island]);
    assert_eq!(site_line(&site, &rate_site(&site)), "This site rates ASXX because of the code \u{201c}Loop\u{201d} on Home.");
    // A part that sets one digit and is as low on the other names both: the switch ties the link's A2 and sets S3.
    let mut switch = item("mode-switch").fragment[0].clone();
    switch.name = "Switch".into();
    let site = page_with(vec![link("Read the story of the shop"), switch]);
    assert_eq!(site_line(&site, &rate_site(&site)), "This site rates AS23-JD because of the light and dark switch \u{201c}Switch\u{201d} on Home.");
    // Two parts that set one digit each are both named, with which is which.
    use webcraft_catalogue::{Part, PartKind, Rated, SiteRating};
    let part = |name: &str, path: Vec<usize>| Part {
        page: "index".into(),
        path,
        kind: PartKind::Element { id: "link".into() },
        name: name.into(),
        tag: Some(Tag::A { href: webcraft_model::Href::Page("index".into()) }),
    };
    let hand = SiteRating {
        parts: 2,
        rated: Rated { rating: code("AS23-JD"), a_by: Some(part("Home", vec![0, 1])), s_by: Some(part("Pay", vec![0, 2])) },
        pages: vec![],
    };
    assert_eq!(
        site_line(&site, &hand),
        "This site rates AS23-JD because of the link \u{201c}Home\u{201d} on Home (accessibility) and the link \u{201c}Pay\u{201d} on Home (security)."
    );
    let empty = webcraft_model::Site { pages: vec![], ..page_with(vec![]) };
    assert_eq!(site_line(&empty, &rate_site(&empty)), "There is nothing on this site to rate yet.");
}

#[test]
fn a_properties_line_says_where_the_rating_comes_from() {
    use common::{WIDGET, widget_mut, with_widget};
    let site = with_widget("card");
    let line = element_line(&rate_element(&site, 0, &WIDGET).expect("rated"));
    assert!(line.starts_with("Rating: AS54: keyboard and screen reader names checked, and the extra checks of WCAG 2.2; works with no script at all (the widget Card, rated on 20"), "{line}");
    let mut changed = site.clone();
    widget_mut(&mut changed).width = webcraft_model::Length::Px(200.0);
    let line = element_line(&rate_element(&changed, 0, &WIDGET).expect("rated"));
    assert!(line.starts_with("Changed since it was rated: it now rates as plain elements, AS"), "{line}");
    assert!(line.ends_with("(it was the widget Card)"), "{line}");
    let plain = page_with(vec![Element::new(Tag::P, "Text").with_text("Words")]);
    assert!(element_line(&rate_element(&plain, 0, &[0, 1]).expect("rated")).ends_with("(a plain element)"));
    let island = page_with(vec![Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: "{x}".into() }, "Loop")]);
    let line = element_line(&rate_element(&island, 0, &[0, 1]).expect("rated"));
    assert!(line.starts_with("Rating: ASXX: accessibility not rated; security not rated") && line.ends_with("(code WebCraft can't check)"), "{line}");
}

#[test]
fn every_tag_has_a_name_for_a_sentence() {
    use webcraft_model::{Alt, Href, Scope};
    for tag in [
        Tag::Header,
        Tag::Nav,
        Tag::Main,
        Tag::Section,
        Tag::Article,
        Tag::Aside,
        Tag::Footer,
        Tag::Div,
        Tag::Heading(2),
        Tag::P,
        Tag::Ul,
        Tag::Ol,
        Tag::Li,
        Tag::A { href: Href::Page("x".into()) },
        Tag::Button,
        Tag::Img { src: String::new(), alt: Alt::Decorative },
        Tag::Figure,
        Tag::Figcaption,
        Tag::Blockquote,
        Tag::Table,
        Tag::Caption,
        Tag::Thead,
        Tag::Tbody,
        Tag::Tr,
        Tag::Th { scope: Scope::Col },
        Tag::Td,
        Tag::Details,
        Tag::Summary,
    ] {
        assert!(!kind_name(&tag).is_empty(), "{tag:?}");
    }
}

#[test]
fn a_third_party_entry_is_not_placed_and_says_it_is_added_in_the_window() {
    let site = page_with(vec![]);
    let third = Item { entry: webcraft_catalogue::Entry { kind: Kind::ThirdParty, ..item("card").entry.clone() }, ..item("card").clone() };
    let why = webcraft_catalogue::place(&third, &site, 0).unwrap_err();
    assert_eq!(why.0, "Third-party features are added in WebCraft's window");
}
