//! Review hooks read back as marks (`docs/design.md` §14.4, WC-16b): a review draft opened gives back the marked
//! site, a page written with the prototype's hooks opens with its marks, and a hook that breaks a rule of marks is
//! reported and left out.

mod common;

use common::same::normalised;
use proptest::prelude::*;
use webcraft_export::{ReviewOptions, export, review};
use webcraft_import::{ImportReport, import};
use webcraft_model::{Alt, Element, Page, ReviewMark, Site, Tag};

#[path = "../../ui/tests/common/slice.rs"]
mod slice;

fn ask(id: &str, question: &str) -> Element {
    let mut el = Element::new(Tag::Div, "Question");
    el.review = Some(ReviewMark::Ask { id: id.into(), question: question.into() });
    el
}

/// The slice site with a mark of each kind on its first page, two questions, and a blank on the second.
fn marked_site() -> Site {
    let mut site = slice::slice_site();
    let home = &mut site.pages[0].body;
    home[0].review = Some(ReviewMark::Note { label: "Comment on the header".into() });
    let main = &mut home[1];
    main.children[0].review = Some(ReviewMark::Fill { id: "headline".into(), label: "Your headline".into() });
    main.children[2].review = Some(ReviewMark::Slot { id: "hero".into(), label: "A better picture".into(), ratio: Some((16, 9)) });
    let mut spot = Element::new(Tag::Div, "Photo spot");
    spot.review = Some(ReviewMark::Slot { id: "shop-front".into(), label: "The shop front".into(), ratio: None });
    main.children.push(spot);
    let cards = main.children.iter_mut().find(|c| c.name == "Cards").expect("the cards");
    cards.children.push(ask("closing-time", "What time do you close?\nAnd on Sundays?"));
    home.push(ask("opening-time", "  What is your opening time?  "));
    site.pages[1].body[1].children[0].review = Some(ReviewMark::Fill { id: "about-title".into(), label: "The page's title".into() });
    site
}

fn files(site: &Site, options: &ReviewOptions) -> (Vec<(String, String)>, String) {
    let out = review(site, options).expect("a marked site exports as a draft");
    let mut pages = Vec::new();
    let mut css = String::new();
    for f in out {
        if f.path == webcraft_export::STYLESHEET {
            css = f.contents;
        } else if f.path.ends_with(".html") {
            pages.push((f.path, f.contents));
        }
    }
    (pages, css)
}

/// Every mark of the site with the page and place it is on, in document order.
fn marks(site: &Site) -> Vec<(String, Vec<usize>, ReviewMark)> {
    let mut out = Vec::new();
    for page in &site.pages {
        let mut stack: Vec<(Vec<usize>, &Element)> = page.body.iter().enumerate().rev().map(|(i, e)| (vec![i], e)).collect();
        while let Some((path, el)) = stack.pop() {
            if let Some(mark) = &el.review {
                out.push((page.slug.clone(), path.clone(), mark.clone()));
            }
            for (i, child) in el.children.iter().enumerate().rev() {
                let mut at = path.clone();
                at.push(i);
                stack.push((at, child));
            }
        }
    }
    out
}

fn said(report: &ImportReport) -> Vec<String> {
    report.items.iter().map(|i| format!("{} {:?}: {}: {}", i.page, i.path, i.what, i.why)).collect()
}

#[test]
fn a_review_draft_opened_again_gives_back_the_marked_site() {
    let site = marked_site();
    for options in [
        ReviewOptions::default(),
        ReviewOptions { gate: Some("open sesame".into()), notes: Some("/_n3xu5/notes".into()), uploads: Some("/_n3xu5/uploads".into()) },
    ] {
        let (pages, css) = files(&site, &options);
        let (back, report) = import(&pages, &css);
        assert_eq!(said(&report), Vec::<String>::new(), "the layer's link and script, and the body's attributes, are dropped without a word");
        assert_eq!(normalised(&back), normalised(&site));
        assert_eq!(marks(&back), marks(&site));
    }
}

#[test]
fn a_question_comes_back_as_an_element_that_holds_nothing_but_the_mark() {
    let (pages, css) = files(&marked_site(), &ReviewOptions::default());
    let (back, _) = import(&pages, &css);
    let last = back.pages[0].body.last().expect("the question");
    assert_eq!((last.text.clone(), last.children.len()), (None, 0));
    assert_eq!(last.review, Some(ReviewMark::Ask { id: "opening-time".into(), question: "  What is your opening time?  ".into() }));
}

#[test]
fn a_site_exported_live_is_not_a_draft_and_has_no_marks_to_read() {
    let (pages, css) = {
        let out = export(&marked_site()).expect("exports");
        (
            out.iter().filter(|f| f.path.ends_with(".html")).map(|f| (f.path.clone(), f.contents.clone())).collect::<Vec<_>>(),
            out.last().expect("css").contents.clone(),
        )
    };
    let (back, _) = import(&pages, &css);
    assert_eq!(marks(&back), Vec::new());
}

const PROTOTYPE: &str = include_str!("review/prototype-page.html");

#[test]
fn a_page_written_with_the_prototypes_hooks_opens_with_its_marks() {
    let (site, report) = import(&[("index.html".to_owned(), PROTOTYPE.to_owned())], "");
    let got = marks(&site);
    let page = &site.pages[0];
    // The header and section are comment buttons; the blank on the heading, the question and both slots are marks.
    assert_eq!(
        got,
        vec![
            ("index".to_owned(), vec![0], ReviewMark::Note { label: "The opening banner".into() }),
            ("index".to_owned(), vec![1, 0], ReviewMark::Note { label: "About the ovens".into() }),
            ("index".to_owned(), vec![1, 0, 0], ReviewMark::Fill { id: "oven-title".into(), label: "Heading for the ovens".into() }),
            (
                "index".to_owned(),
                vec![1, 0, 1],
                ReviewMark::Ask { id: "starter".into(), question: "How old is the starter, and who looks after it?".into() }
            ),
            ("index".to_owned(), vec![1, 0, 3], ReviewMark::Slot { id: "loaf".into(), label: "A loaf photo".into(), ratio: Some((4, 5)) }),
            ("index".to_owned(), vec![1, 0, 4], ReviewMark::Slot { id: "shopfront".into(), label: "The shop front".into(), ratio: None }),
        ]
    );
    // The hooks' classes are not kept as classes: a hook names nothing; `banner`, which is not a hook, names its element.
    let section = &page.body[1].children[0];
    assert_eq!(section.children[0].name, "");
    assert_eq!(section.children[4].name, "Banner");
    // The question is its words and nothing else.
    assert_eq!((section.children[1].text.clone(), section.children[1].children.len()), (None, 0));
    // What was left out says why, and what the layer added is not mentioned.
    let items = said(&report);
    let has = |needle: &str| items.iter().any(|i| i.contains(needle));
    assert!(has("the review hook on the `span`"), "{items:#?}");
    assert!(has("the id \"Bad Id\"") || has("id must be"), "{items:#?}");
    assert!(has("already has the id \"loaf\""), "{items:#?}");
    assert!(has("the picture shape \"4:5\""), "{items:#?}");
    assert!(!has("draft.css") && !has("stylesheet") && !has("script") && !has("data-site") && !has("data-note") && !has("data-id"), "{items:#?}");
    // A class named `slot` with no `data-id` is not a hook.
    assert!(!items.iter().any(|i| i.contains("A time slot")));
    assert_eq!(page.body[1].children[0].children[7].text.as_deref(), Some("A time slot in the diary"));
    // The blank inside the heading is inline text, which the model doesn't have yet: its words stay with the heading.
    assert_eq!(page.body[0].children[0].text.as_deref(), Some("Fresh bread every morning"));
}

/// An element that carries `attrs` as hooks, read on its own.
fn read_hook(tag: &str, attrs: &str, inside: &str) -> (Vec<ReviewMark>, Vec<String>) {
    let html =
        format!("<!doctype html><html lang=\"en\"><head><title>t</title></head><body><main><{tag} {attrs}>{inside}</{tag}></main></body></html>");
    let (site, report) = import(&[("index.html".to_owned(), html)], "");
    (marks(&site).into_iter().map(|(_, _, m)| m).collect(), said(&report))
}

#[test]
fn a_hook_that_breaks_a_rule_of_marks_is_reported_and_left_out() {
    let long = "x".repeat(501);
    for (attrs, why) in [
        ("data-review=\"fill\" data-review-id=\"Upper\" data-review-label=\"x\"", "id must be"),
        ("data-review=\"fill\" data-review-id=\"\" data-review-label=\"x\"", "id must be"),
        ("data-review=\"fill\" data-review-label=\"x\"", "id must be"),
        ("data-review=\"fill\" data-review-id=\"ok\" data-review-label=\"   \"", "not only spaces"),
        ("data-review=\"fill\" data-review-id=\"ok\" data-review-label=\"\"", "not only spaces"),
        (&format!("data-review=\"fill\" data-review-id=\"ok\" data-review-label=\"{long}\""), "1 to 500 characters"),
        ("data-review=\"slot\" data-review-id=\"ok\" data-review-label=\"x\" data-review-ratio=\"0/5\"", "shape needs"),
        ("data-review=\"slot\" data-review-id=\"ok\" data-review-label=\"x\" data-review-ratio=\"70000/5\"", "two whole numbers"),
        ("data-review=\"slot\" data-review-id=\"ok\" data-review-label=\"x\" data-review-ratio=\"wide\"", "two whole numbers"),
        ("data-review=\"banner\" data-review-id=\"ok\"", "not one of fill, ask and slot"),
        ("data-review-note=\"\"", "not only spaces"),
        ("data-review-note=\"   \"", "not only spaces"),
    ] {
        let (found, report) = read_hook("p", attrs, "Words");
        assert_eq!(found, Vec::new(), "{attrs}");
        assert!(report.iter().any(|r| r.contains(why) && r.contains("it was left out")), "{attrs}: {report:#?}");
    }
}

#[test]
fn an_element_with_two_marks_keeps_the_one_and_says_so() {
    let (found, report) = read_hook("p", "data-review=\"fill\" data-review-id=\"a\" data-review-label=\"x\" data-review-note=\"Section\"", "Words");
    assert_eq!(found, vec![ReviewMark::Fill { id: "a".into(), label: "x".into() }]);
    assert!(report.iter().any(|r| r.contains("a comment button") && r.contains("one review mark")), "{report:#?}");
}

#[test]
fn a_question_does_not_read_what_is_inside_it() {
    let (found, report) = read_hook(
        "div",
        "data-review=\"ask\" data-review-id=\"q\"",
        "Ready? <h2 data-review=\"fill\" data-review-id=\"inner\" data-review-label=\"x\">Inside</h2><img src=\"x.png\">",
    );
    assert_eq!(found, vec![ReviewMark::Ask { id: "q".into(), question: "Ready? Inside".into() }]);
    assert_eq!(report, Vec::<String>::new());
}

#[test]
fn hooks_with_no_hostile_effect_on_the_reader() {
    // A pile of odd attributes never panics and never makes a mark that breaks a rule.
    for attrs in [
        "data-review data-review-id data-review-label",
        "data-review=\"ask\"",
        "data-review=\"ask\" data-review-id=\"a\" data-review-id=\"b\"",
        "class=\"fill ask slot\" data-id=\"a\"",
        "class=\"ask\" data-id=\"a\" data-label=\"\"",
        "data-note",
    ] {
        let (found, _) = read_hook("div", attrs, "");
        for mark in found {
            assert_eq!(mark.error(), None, "{attrs}");
        }
    }
}

/// Plain text a person could type as a label or a question: no control characters, not only spaces,
/// 1 to 500 characters.
fn words() -> impl Strategy<Value = String> {
    "\\PC{1,60}".prop_filter("not only spaces", |t| !t.trim().is_empty())
}

fn site_with(fill: &str, question: &str, note: &str, slot: &str, ratio: Option<(u16, u16)>) -> Site {
    let mut title = Element::new(Tag::Heading(1), "").with_text("Hello");
    title.review = Some(ReviewMark::Fill { id: "title".into(), label: fill.into() });
    let mut picture = Element::new(Tag::Img { src: "p.png".into(), alt: Alt::Text("A picture".into()) }, "");
    picture.review = Some(ReviewMark::Slot { id: "picture".into(), label: slot.into(), ratio });
    let mut header = Element::new(Tag::Header, "").with_children(vec![Element::new(Tag::P, "").with_text("Top")]);
    header.review = Some(ReviewMark::Note { label: note.into() });
    Site {
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![header, Element::new(Tag::Main, "").with_children(vec![title, picture, ask("q", question)])],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        ..slice::slice_site()
    }
}

proptest! {
    #[test]
    fn any_text_as_a_label_or_a_question_exports_and_imports_back_the_same(
        fill in words(), question in words(), note in words(), slot in words(),
        ratio in proptest::option::of((1u16.., 1u16..)),
    ) {
        let site = site_with(&fill, &question, &note, &slot, ratio);
        let (pages, css) = files(&site, &ReviewOptions::default());
        let (back, report) = import(&pages, &css);
        prop_assert_eq!(said(&report), Vec::<String>::new());
        prop_assert_eq!(marks(&back), marks(&site));
    }
}

#[test]
fn a_sites_own_draft_css_is_not_taken_for_the_feedback_layer() {
    let page = "<!doctype html><html><head><link rel=\"stylesheet\" href=\"css/draft.css\"></head><body><main><p>Hi</p></main></body></html>";
    let (_, report) = webcraft_import::import(&[("index.html".to_owned(), page.to_owned())], "");
    assert!(report.items.iter().any(|i| i.what.contains("another stylesheet")), "{:#?}", report.items);
}
