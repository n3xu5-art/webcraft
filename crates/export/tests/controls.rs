//! Fields and buttons are big enough to read and tap with no size of their own (`docs/design.md` §41): by one set of rules, which every class
//! wins over, in the plain stylesheet and in Tailwind's input.

use webcraft_export::tailwind::input_css;
use webcraft_export::{control_rules, export, site_ir};
use webcraft_model::{Element, InputKind, Length, Site, Tag};

mod common;
use common::slice;

fn field(kind: InputKind) -> Element {
    let tag = Tag::Input {
        kind,
        name: "f".into(),
        id: None,
        required: false,
        placeholder: None,
        value: (!kind.is_visible()).then(|| "1".into()),
        min: None,
        max: None,
        from: None,
    };
    Element::new(tag, "Field")
}

fn with(elements: Vec<Element>) -> Site {
    let mut site = slice::slice_site();
    site.pages[1].body.push(Element::new(Tag::Form { action: "/send".into(), flow: None }, "Form").with_children(elements));
    site
}

fn css(site: &Site) -> String {
    export(site).expect("exports").into_iter().find(|f| f.path == "style.css").expect("a stylesheet").contents
}

#[test]
fn a_site_with_a_field_or_a_button_has_the_rules_once_before_its_classes() {
    assert!(!css(&with(Vec::new())).contains("font: inherit"), "a site with neither has none");
    assert!(!css(&with(vec![field(InputKind::Hidden)])).contains("font: inherit"), "nobody sees a hidden field");
    let mut tall = field(InputKind::Text);
    tall.height = Length::Px(60.0);
    let label = Element::new(Tag::Label { control: None }, "Label").with_text("Name").with_children(vec![tall]);
    for site in [with(vec![label.clone()]), with(vec![Element::new(Tag::Button, "Go").with_text("Go"), label])] {
        let css = css(&site);
        assert_eq!(css.matches(&control_rules()).count(), 1, "{css}");
        let (rules, class) = (css.find("height: 44px").expect("the rule"), css.find("height: 60px").expect("the designer's height"));
        assert!(rules < class);
    }
}

#[test]
fn every_rule_weighs_nothing_so_a_size_of_the_designers_wins() {
    let rules = control_rules();
    let selectors: Vec<&str> = rules.lines().filter(|l| l.ends_with('{')).collect();
    assert!(selectors.len() == 5 && selectors.iter().all(|s| s.starts_with(":where(") && s.ends_with(") {")), "{selectors:?}");
    assert!(!rules.contains("min-"), "a smaller height of the designer's would run into it: {rules}");
}

#[test]
fn tailwinds_input_has_the_rules_of_what_the_site_holds_after_what_puts_the_browsers_own_back() {
    let slide = |words: &str| Element::new(Tag::Div, "Slide").with_text(words);
    let carousel = Element::new(Tag::Carousel, "Slides").with_text("Slides").with_children(vec![slide("One"), slide("Two")]);
    let css = input_css(&site_ir(&with(vec![field(InputKind::Text), carousel])).expect("a tree"));
    // `:where` would lose to preflight's own rules for a button.
    assert!(!css.contains(":where(") && css.contains("height: 44px") && css.contains(":is([data-slides])"), "{css}");
    assert!(css.find("all: revert-layer") < css.find("font: inherit"));
}
