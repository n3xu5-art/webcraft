//! Review marks and roles in the output (`docs/design.md` §14.3): live export writes no mark and no role,
//! leaves out an element that is a question for the client and says so in its report, and the check says
//! when a mark sits where it doesn't fit.

use webcraft_export::targets::{LeftOut, Target, export_report};
use webcraft_export::{MarkKind, Problem, Styles, check, export_with_map};
use webcraft_model::{Alt, Element, Page, ReviewMark, Role, Site, Tag, Theme};

mod common;
use common::slice::slice_site;

fn ask(id: &str, children: Vec<Element>) -> Element {
    let mut el = Element::new(Tag::Div, "Question").with_children(children);
    el.review = Some(ReviewMark::Ask { id: id.into(), question: "What is your opening time?".into() });
    el
}

/// The slice site with a mark of each kind and roles on elements that stay, and two questions: one at the
/// end of the page, and one at the end of the cards, each holding things that would count against the page if
/// they were written (more than one `h1`). And the same site without any of it.
fn with_and_without() -> (Site, Site) {
    let plain = slice_site();
    let mut marked = plain.clone();
    marked.handover = true;
    marked.tokens.iter_mut().for_each(|t| t.role = Role::Locked);
    let body = &mut marked.pages[0].body;
    body[0].review = Some(ReviewMark::Note { label: "Comment on the header".into() });
    body[0].role = Role::Locked;
    let main = &mut body[1];
    main.children[0].review = Some(ReviewMark::Fill { id: "headline".into(), label: "Your headline".into() });
    main.children[0].role = Role::Content;
    main.children[1].role = Role::Locked;
    assert!(matches!(main.children[2].tag, Tag::Img { .. }), "the slice site's third child is the hero image");
    main.children[2].review = Some(ReviewMark::Slot { id: "hero".into(), label: "A better picture".into(), ratio: Some((16, 9)) });
    let cards = main.children.iter_mut().find(|c| c.name == "Cards").expect("the cards");
    cards.children.push(ask("closing-time", vec![Element::new(Tag::Heading(1), "Second title").with_text("Never shown")]));
    body.push(ask("opening-time", vec![Element::new(Tag::Heading(1), "Third title").with_text("Never shown")]));
    (marked, plain)
}

#[test]
fn live_export_of_a_site_full_of_marks_is_the_site_without_them() {
    let (marked, plain) = with_and_without();
    for target in Target::ALL {
        for styles in [Styles::Plain, Styles::Tailwind] {
            let (files, report) = export_report(&marked, target, styles).unwrap_or_else(|e| panic!("{target:?} {styles:?}: {e}"));
            let (want, _) = export_report(&plain, target, styles).expect("the plain site exports");
            assert_eq!(files, want, "{target:?} {styles:?} wrote something for a mark, a role or a question");
            assert_eq!(report.kept_code, Vec::new());
        }
    }
    // Not even where the elements are in the files.
    let (files, map) = export_with_map(&marked).expect("exports");
    let (want_files, want_map) = export_with_map(&plain).expect("exports");
    assert_eq!(files, want_files);
    assert_eq!(map, want_map);
    for file in &files {
        for word in ["review", "closing-time", "opening-time", "headline", "Never shown", "What is your opening time", "role", "handover", "locked"] {
            assert!(!file.contents.contains(word), "{} says {word:?}", file.path);
        }
    }
}

#[test]
fn the_report_lists_each_question_left_out() {
    let (marked, plain) = with_and_without();
    let (_, report) = export_report(&marked, Target::Html, Styles::Plain).expect("exports");
    let cards = marked.pages[0].body[1].children.iter().position(|c| c.name == "Cards").expect("the cards");
    assert_eq!(
        report.left_out,
        vec![
            LeftOut { page: "index".into(), path: vec![1, cards, 2], id: "closing-time".into() },
            LeftOut { page: "index".into(), path: vec![marked.pages[0].body.len() - 1], id: "opening-time".into() },
        ]
    );
    assert!(report.left_out[0].to_string().contains("a question for the client (\"closing-time\"), not published"), "{}", report.left_out[0]);
    let (_, plain_report) = export_report(&plain, Target::Html, Styles::Plain).expect("exports");
    assert_eq!(plain_report.left_out, Vec::new());
}

#[test]
fn a_question_is_not_checked_as_a_page_and_its_insides_never_count() {
    let (marked, _) = with_and_without();
    // The `h1`s inside the questions are never written, so they don't count. What is left is the problem
    // that the questions hold things at all, once for each.
    let problems = check(&marked);
    let (own, rest): (Vec<_>, Vec<_>) = problems.into_iter().partition(|p| matches!(p, Problem::MarkMisplaced { .. }));
    assert_eq!(rest, check(&slice_site()));
    assert_eq!(own.len(), 2);
}

fn page_with(body: Vec<Element>) -> Site {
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
        name: "Marks".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Main, "Content").with_children(body)],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        theme: Theme::default(),
    }
}

fn marked(mut el: Element, mark: ReviewMark) -> Element {
    el.review = Some(mark);
    el
}

fn misplaced(site: &Site) -> Vec<(Vec<usize>, MarkKind)> {
    check(site)
        .into_iter()
        .filter_map(|p| match p {
            Problem::MarkMisplaced { path, mark, .. } => Some((path, mark)),
            _ => None,
        })
        .collect()
}

fn fill() -> ReviewMark {
    ReviewMark::Fill { id: "f".into(), label: "Confirm".into() }
}

fn slot() -> ReviewMark {
    ReviewMark::Slot { id: "s".into(), label: "A picture".into(), ratio: None }
}

fn note() -> ReviewMark {
    ReviewMark::Note { label: "Comment".into() }
}

#[test]
fn a_blank_to_fill_needs_text() {
    let ok = marked(Element::new(Tag::P, "").with_text("A guess"), fill());
    assert_eq!(misplaced(&page_with(vec![ok])), vec![]);
    for empty in [Element::new(Tag::P, ""), Element::new(Tag::P, "").with_text("   "), Element::new(Tag::Div, "")] {
        let site = page_with(vec![marked(empty, fill())]);
        assert_eq!(misplaced(&site), vec![(vec![0, 0], MarkKind::Fill)]);
        let sentence = check(&site).iter().find(|p| matches!(p, Problem::MarkMisplaced { .. })).expect("a problem").to_string();
        assert!(sentence.contains("blank to fill") && sentence.contains("needs text"), "{sentence}");
    }
}

#[test]
fn a_slot_sits_on_an_image_or_on_something_with_no_text() {
    let image = Element::new(Tag::Img { src: "a.png".into(), alt: Alt::Text("A thing".into()) }, "Photo");
    let with_text_image = Element::new(Tag::Img { src: "a.png".into(), alt: Alt::Decorative }, "Photo").with_text("ignored on an image");
    let empty = Element::new(Tag::Div, "Box");
    for ok in [image, with_text_image, empty] {
        assert_eq!(misplaced(&page_with(vec![marked(ok, slot())])), vec![]);
    }
    let texty = Element::new(Tag::P, "").with_text("Words");
    assert_eq!(misplaced(&page_with(vec![marked(texty, slot())])), vec![(vec![0, 0], MarkKind::Slot)]);
}

#[test]
fn a_question_has_nothing_inside_it() {
    let q = |children| marked(Element::new(Tag::Div, "Q").with_children(children), ReviewMark::Ask { id: "q".into(), question: "Why?".into() });
    assert_eq!(misplaced(&page_with(vec![q(vec![])])), vec![]);
    assert_eq!(misplaced(&page_with(vec![q(vec![Element::new(Tag::P, "").with_text("x")])])), vec![(vec![0, 0], MarkKind::Ask)]);
}

#[test]
fn a_comment_sits_on_a_section_like_element() {
    for tag in [Tag::Section, Tag::Header, Tag::Footer, Tag::Main, Tag::Article, Tag::Aside, Tag::Nav, Tag::Div] {
        assert_eq!(misplaced(&page_with(vec![marked(Element::new(tag.clone(), "Part"), note())])), vec![], "{tag:?}");
    }
    for tag in [Tag::P, Tag::Heading(2), Tag::Ul, Tag::Li, Tag::Button, Tag::Figure, Tag::Table] {
        assert_eq!(
            misplaced(&page_with(vec![marked(Element::new(tag.clone(), "Part").with_text("x"), note())])),
            vec![(vec![0, 0], MarkKind::Note)],
            "{tag:?}"
        );
    }
}

#[test]
fn a_site_without_marks_has_none_of_these_problems() {
    assert_eq!(misplaced(&slice_site()), vec![]);
}
