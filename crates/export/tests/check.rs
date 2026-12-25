//! The page checks: each one fires on the problem it names and on nothing else, problems come in
//! the documented order, and a very deep tree is handled without a crash.

use webcraft_export::{Problem, check};
use webcraft_model::{Alt, Colour, Element, Href, Layout, Length, Mode, Page, Paint, Rect, Site, Tag, Theme, Token};

fn heading(level: u8, text: &str) -> Element {
    Element::new(Tag::Heading(level), "").with_text(text)
}

fn paragraph(text: &str) -> Element {
    Element::new(Tag::P, "").with_text(text)
}

fn main_with(children: Vec<Element>) -> Element {
    Element::new(Tag::Main, "Content").with_children(children)
}

fn link_to(to: &str, children: Vec<Element>) -> Element {
    Element::new(Tag::A { href: Href::Page(to.into()) }, "Link").with_children(children)
}

fn page(slug: &str, body: Vec<Element>) -> Page {
    Page { slug: slug.into(), title: slug.into(), body, code: None, access: Default::default(), inputs: Vec::new(), item: None, feed: None }
}

fn site(pages: Vec<Page>) -> Site {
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
        name: "Check".into(),
        lang: "en".into(),
        pages,
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

fn checked(body: Vec<Element>) -> Vec<Problem> {
    check(&site(vec![page("about", body)]))
}

#[test]
fn a_clean_page_has_no_problems() {
    let nav = Element::new(Tag::Nav, "")
        .with_children(vec![link_to("index", vec![Element::new(Tag::Img { src: "logo.png".into(), alt: Alt::Text("Home".into()) }, "Logo")])]);
    let body = vec![
        nav,
        main_with(vec![
            heading(1, "Title"),
            Element::new(Tag::Section, "").with_children(vec![heading(2, "Card"), paragraph("Text")]),
            Element::new(Tag::Button, "Open").with_text("Open"),
        ]),
    ];
    assert_eq!(checked(body), vec![]);
}

#[test]
fn a_page_without_main_is_reported() {
    let body = vec![heading(1, "Title"), paragraph("No main here")];
    assert_eq!(checked(body), vec![Problem::NoMain { page: "about".into() }]);
}

#[test]
fn a_page_without_h1_is_reported() {
    assert_eq!(checked(vec![main_with(vec![paragraph("Text")])]), vec![Problem::NoH1 { page: "about".into() }]);
}

#[test]
fn a_page_with_several_h1s_is_reported_once() {
    let body = vec![main_with(vec![heading(1, "One"), heading(1, "Two"), heading(1, "Three")])];
    assert_eq!(checked(body), vec![Problem::SeveralH1 { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn a_repeat_grouped_by_month_is_a_heading_of_its_level_before_its_rows() {
    let grouped = |level| {
        let group = webcraft_model::RepeatGroup { field: "start".into(), by: webcraft_model::GroupBy::Month, level };
        Element::new(
            Tag::Repeat { collection: "events".into(), filter: None, order: None, limit: Some(10), group: Some(group), empty: None },
            "Events",
        )
        .with_children(vec![heading(4, "Event")])
    };
    let skipped = |body| checked(body).into_iter().filter(|p| matches!(p, Problem::SkippedHeading { .. })).collect::<Vec<_>>();
    // h2, then the month headings (h3), then each event (h4): nothing is skipped.
    assert_eq!(skipped(vec![main_with(vec![heading(1, "Title"), heading(2, "Events"), grouped(3)])]), vec![]);
    // Month headings at h4 after an h2 skip a level, as they would on the page.
    assert_eq!(
        skipped(vec![main_with(vec![heading(1, "Title"), heading(2, "Events"), grouped(4)])]),
        vec![Problem::SkippedHeading { page: "about".into(), path: vec![0, 2], from: 2, to: 4 }]
    );
}

#[test]
fn an_h2_then_an_h4_is_a_skipped_heading() {
    let body = vec![main_with(vec![heading(1, "Title"), heading(2, "Part"), heading(4, "Detail")])];
    assert_eq!(checked(body), vec![Problem::SkippedHeading { page: "about".into(), path: vec![0, 2], from: 2, to: 4 }]);
}

#[test]
fn going_back_up_and_a_first_deep_heading_are_not_skips() {
    // h4 first is not a skip (there is nothing before it); h1 after it goes back up.
    let body = vec![main_with(vec![heading(4, "Detail"), heading(1, "Title"), heading(2, "Part")])];
    assert_eq!(checked(body), vec![]);
}

#[test]
fn a_link_with_no_text_is_an_empty_link() {
    let body = vec![main_with(vec![heading(1, "Title"), link_to("index", vec![])])];
    assert_eq!(checked(body), vec![Problem::EmptyLink { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn a_link_with_only_blank_text_is_an_empty_link() {
    let body = vec![main_with(vec![heading(1, "Title"), link_to("index", vec![Element::new(Tag::P, "").with_text("  \n ")])])];
    assert_eq!(checked(body), vec![Problem::EmptyLink { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn a_link_named_by_the_sites_data_is_not_an_empty_link() {
    let body = vec![link_to("index", vec![Element::new(Tag::Hole { name: "title".into(), needed: false, when: None }, "")])];
    assert!(!checked(body).iter().any(|p| matches!(p, Problem::EmptyLink { .. })));
}

#[test]
fn a_link_with_a_decorative_image_is_an_empty_link() {
    let image = Element::new(Tag::Img { src: "rule.png".into(), alt: Alt::Decorative }, "Rule");
    let body = vec![main_with(vec![heading(1, "Title"), link_to("index", vec![image])])];
    assert_eq!(checked(body), vec![Problem::EmptyLink { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn a_link_with_an_image_that_has_alt_text_is_not_empty() {
    let image = Element::new(Tag::Img { src: "home.png".into(), alt: Alt::Text("Home".into()) }, "Home");
    let body = vec![main_with(vec![heading(1, "Title"), link_to("index", vec![image])])];
    assert_eq!(checked(body), vec![]);
}

#[test]
fn a_button_with_no_text_is_an_empty_button() {
    let body = vec![main_with(vec![heading(1, "Title"), Element::new(Tag::Button, "")])];
    assert_eq!(checked(body), vec![Problem::EmptyButton { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn a_button_with_only_an_image_is_still_empty() {
    let image = Element::new(Tag::Img { src: "close.png".into(), alt: Alt::Text("Close".into()) }, "Close");
    let body = vec![main_with(vec![heading(1, "Title"), Element::new(Tag::Button, "").with_children(vec![image])])];
    assert_eq!(checked(body), vec![Problem::EmptyButton { page: "about".into(), path: vec![0, 1] }]);
}

#[test]
fn page_problems_come_first_then_document_order() {
    // No main; a skip from h1 to h4; an empty link; an empty button, in that order in the body.
    let body = vec![heading(1, "Title"), link_to("index", vec![]), heading(4, "Detail"), Element::new(Tag::Button, "")];
    assert_eq!(
        checked(body),
        vec![
            Problem::NoMain { page: "about".into() },
            Problem::EmptyLink { page: "about".into(), path: vec![1] },
            Problem::SkippedHeading { page: "about".into(), path: vec![2], from: 1, to: 4 },
            Problem::EmptyButton { page: "about".into(), path: vec![3] },
        ]
    );
}

#[test]
fn a_very_deep_tree_is_skipped_not_recursed_into() {
    // The empty link sits about 300 levels down, past MAX_DEPTH, so it is not visited.
    let mut deep = Element::new(Tag::A { href: Href::Url("https://example.com/".into()) }, "Deep");
    for _ in 0..300 {
        deep = Element::new(Tag::Div, "Box").with_children(vec![deep]);
    }
    let body = vec![main_with(vec![heading(1, "Title"), deep])];
    assert_eq!(checked(body), vec![]);
}

#[test]
fn problems_read_as_sentences() {
    let page = "about".to_owned();
    assert_eq!(Problem::NoMain { page: page.clone() }.to_string(), r#"page "about" has no main element"#);
    assert_eq!(
        Problem::SkippedHeading { page: page.clone(), path: vec![0], from: 2, to: 4 }.to_string(),
        r#"page "about" goes from an h2 to an h4, skipping a level"#
    );
    assert_eq!(Problem::EmptyButton { page, path: vec![0] }.to_string(), r#"page "about" has a button with no text"#);
}

#[test]
fn problems_point_at_their_element_by_its_path_on_the_page() {
    // body: [0] header with an empty link inside a nav at [0, 0, 0]; [1] main with h1, h1 (the
    // second is the one reported), an h4 that skips, and an empty button nested in a section.
    let nav = Element::new(Tag::Nav, "").with_children(vec![link_to("index", vec![])]);
    let header = Element::new(Tag::Header, "").with_children(vec![nav]);
    let section = Element::new(Tag::Section, "").with_children(vec![paragraph("x"), Element::new(Tag::Button, "")]);
    let body = vec![header, main_with(vec![heading(1, "One"), heading(1, "Two"), heading(4, "Deep"), section])];
    assert_eq!(
        checked(body),
        vec![
            Problem::SeveralH1 { page: "about".into(), path: vec![1, 1] },
            Problem::EmptyLink { page: "about".into(), path: vec![0, 0, 0] },
            Problem::SkippedHeading { page: "about".into(), path: vec![1, 2], from: 1, to: 4 },
            Problem::EmptyButton { page: "about".into(), path: vec![1, 3, 1] },
        ]
    );
}

#[test]
fn each_drawing_that_is_not_laid_out_is_a_problem_at_its_path() {
    let rect = Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
    let mut dot = Element::new(Tag::Div, "Dot");
    dot.drawn = Some(rect.clone());
    let mut inner = Element::new(Tag::Div, "Inner").with_layout(Layout::Free).with_children(vec![dot]);
    inner.drawn = Some(rect);
    let outer = Element::new(Tag::Section, "Outer").with_layout(Layout::Free).with_children(vec![inner]);
    let found: Vec<Problem> =
        checked(vec![main_with(vec![heading(1, "T"), outer])]).into_iter().filter(|p| matches!(p, Problem::NotLaidOut { .. })).collect();
    assert_eq!(
        found,
        vec![Problem::NotLaidOut { page: "about".into(), path: vec![0, 1] }, Problem::NotLaidOut { page: "about".into(), path: vec![0, 1, 0] },]
    );
    assert_eq!(found[0].to_string(), "page \"about\" has a drawing that isn't laid out yet");
}

// ---- contrast ------------------------------------------------------------------------------

fn painted(text: &str, background: Option<Paint>, color: Option<Paint>, font_size: Option<f64>) -> Element {
    let mut el = paragraph(text);
    el.style.background = background;
    el.style.color = color;
    el.style.font_size = font_size;
    el
}

fn rgb(r: u8, g: u8, b: u8) -> Paint {
    Paint::Colour(Colour::rgb(r, g, b))
}

fn low_contrast(problems: &[Problem]) -> Vec<(Vec<usize>, Mode, u32)> {
    problems
        .iter()
        .filter_map(|p| match p {
            Problem::LowContrast { path, mode, ratio, .. } => Some((path.clone(), *mode, *ratio)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_default_theme_has_no_contrast_problem() {
    let problems = checked(vec![main_with(vec![heading(1, "Title"), paragraph("Body text")])]);
    assert_eq!(low_contrast(&problems), vec![]);
}

#[test]
fn white_text_on_light_grey_is_reported_with_its_ratio() {
    let body = vec![main_with(vec![heading(1, "Title"), painted("Pale", Some(rgb(0xcc, 0xcc, 0xcc)), Some(rgb(255, 255, 255)), None)])];
    let problems = checked(body);
    assert_eq!(low_contrast(&problems), vec![(vec![0, 1], Mode::Light, 160)]);
    let sentence = problems.iter().find(|p| matches!(p, Problem::LowContrast { .. })).map(ToString::to_string);
    assert_eq!(
        sentence.as_deref(),
        Some("page \"about\" has text at 1.6:1 contrast in light mode; it needs 4.5:1, or 3:1 for text of 24 px and up, or 18.66 px and up in bold")
    );
}

#[test]
fn the_sentence_names_the_one_limit_that_applies_above_three_to_one() {
    let low = Problem::LowContrast { page: "index".into(), path: vec![0], mode: Mode::Dark, ratio: 310 };
    assert_eq!(low.to_string(), "page \"index\" has text at 3.1:1 contrast in dark mode; it needs 4.5:1");
}

#[test]
fn large_text_needs_three_to_one_and_small_text_four_and_a_half() {
    // #858585 on white is 3.69:1.
    let grey = Some(rgb(0x85, 0x85, 0x85));
    let big = checked(vec![main_with(vec![heading(1, "T"), painted("Big", None, grey.clone(), Some(24.0))])]);
    assert_eq!(low_contrast(&big), vec![], "24 px at 3.69:1 is enough");
    let small = checked(vec![main_with(vec![heading(1, "T"), painted("Small", None, grey.clone(), Some(23.0))])]);
    assert_eq!(low_contrast(&small), vec![(vec![0, 1], Mode::Light, 369)]);
    let plain = checked(vec![main_with(vec![heading(1, "T"), painted("Plain", None, grey, None)])]);
    assert_eq!(low_contrast(&plain).len(), 1, "16 px");
}

#[test]
fn a_heading_is_large_by_its_default_size_and_children_inherit_colour_and_size() {
    let grey = Some(rgb(0x85, 0x85, 0x85));
    let mut h2 = heading(2, "Big by default");
    h2.style.color = grey.clone();
    let mut h3 = heading(3, "Smaller");
    h3.style.color = grey.clone();
    // An h3 is bold by default, and 18.72 px bold is large; at weight 400 it isn't.
    h3.style.weight = Some(400);
    // The box sets the colour and size; its text inherits both.
    let mut wrap = Element::new(Tag::Div, "Wrap").with_children(vec![paragraph("Inherits")]);
    wrap.style.color = grey;
    wrap.style.font_size = Some(30.0);
    let problems = checked(vec![main_with(vec![heading(1, "T"), h2, h3, wrap])]);
    assert_eq!(low_contrast(&problems), vec![(vec![0, 2], Mode::Light, 369)], "an h2 is 24 px; an h3 at 400 is 18.72; the wrapped text is 30 px");
}

#[test]
fn bold_text_from_18_66_px_is_large() {
    // #858585 on white is 3.69:1: enough for large text only.
    let grey = Some(rgb(0x85, 0x85, 0x85));
    let mut bold = painted("Bold", None, grey.clone(), Some(20.0));
    bold.style.weight = Some(700);
    let mut regular = painted("Regular", None, grey.clone(), Some(20.0));
    regular.style.weight = Some(400);
    let mut small_bold = painted("Small bold", None, grey, Some(18.0));
    small_bold.style.weight = Some(800);
    let problems = checked(vec![main_with(vec![heading(1, "T"), bold, regular, small_bold])]);
    assert_eq!(low_contrast(&problems), vec![(vec![0, 2], Mode::Light, 369), (vec![0, 3], Mode::Light, 369)]);
    // An h3 (18.72 px) is bold by default, and its children inherit the weight.
    let mut h3 = heading(3, "Bold by default");
    h3.style.color = Some(rgb(0x85, 0x85, 0x85));
    let mut wrap = Element::new(Tag::Div, "Wrap").with_children(vec![paragraph("Inherits bold")]);
    wrap.style.color = Some(rgb(0x85, 0x85, 0x85));
    wrap.style.font_size = Some(19.0);
    wrap.style.weight = Some(700);
    let problems = checked(vec![main_with(vec![heading(1, "T"), h3, wrap])]);
    assert_eq!(low_contrast(&problems), vec![]);
}

#[test]
fn a_mode_switch_label_is_checked_for_contrast() {
    let mut switch = Element::new(Tag::ModeSwitch { to_dark: "Dark".into(), to_light: "Light".into() }, "Switch");
    switch.style.color = Some(rgb(0xcc, 0xcc, 0xcc));
    let problems = checked(vec![main_with(vec![heading(1, "T"), switch])]);
    assert_eq!(low_contrast(&problems).len(), 1);
}

#[test]
fn an_element_without_text_is_not_checked() {
    let empty = Element::new(Tag::Div, "Swatch");
    let mut swatch = empty;
    swatch.style.background = Some(rgb(255, 255, 255));
    swatch.style.color = Some(rgb(255, 255, 255));
    assert_eq!(low_contrast(&checked(vec![main_with(vec![heading(1, "T"), swatch])])), vec![]);
}

#[test]
fn a_half_transparent_background_is_composited_over_the_page_colour() {
    // Half-opaque black over the white page is #7f7f7f: white text is 4.0:1 there, not 21:1.
    let half_black = Paint::Colour(Colour { r: 0, g: 0, b: 0, a: 128 });
    let body = vec![main_with(vec![heading(1, "T"), painted("Veiled", Some(half_black), Some(rgb(255, 255, 255)), None)])];
    assert_eq!(low_contrast(&checked(body)), vec![(vec![0, 1], Mode::Light, 400)]);
}

#[test]
fn the_background_is_the_nearest_ancestors() {
    let mut dark = Element::new(Tag::Section, "Dark").with_children(vec![paragraph("On dark")]);
    dark.style.background = Some(rgb(0, 0, 0));
    // Text in the default #1a1a1a on black is unreadable; on the white page it was fine.
    let problems = checked(vec![main_with(vec![heading(1, "T"), dark])]);
    let found = low_contrast(&problems);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, vec![0, 1, 0]);
}

fn with_tokens(body: Vec<Element>, tokens: Vec<Token>, theme: Theme) -> Site {
    let mut site = site(vec![page("index", body)]);
    site.tokens = tokens;
    site.theme = theme;
    site
}

#[test]
fn a_dark_token_that_fails_only_in_dark_mode_is_reported_once_for_dark() {
    // Dark text #333333 on the dark page #121212 is 1.48:1.
    let ink = Token {
        id: "ink".into(),
        name: "Ink".into(),
        light: Colour::rgb(0, 0, 0),
        dark: Some(Colour::rgb(0x33, 0x33, 0x33)),
        role: Default::default(),
    };
    let page_colour =
        Token { id: "page".into(), name: "Page".into(), light: Colour::WHITE, dark: Some(Colour::rgb(0x12, 0x12, 0x12)), role: Default::default() };
    let theme = Theme { font: None, line_height: None, remember: None, page: Paint::Token("page".into()), text: Paint::Token("ink".into()) };
    let site = with_tokens(vec![main_with(vec![heading(1, "T")])], vec![ink, page_colour], theme);
    let found = low_contrast(&check(&site));
    assert_eq!(found, vec![(vec![0, 0], Mode::Dark, 148)]);
}

#[test]
fn dark_mode_is_only_checked_when_the_site_has_it() {
    // The same dark-only colours, but no token has a dark value: only light mode is checked.
    let ink = Token { id: "ink".into(), name: "Ink".into(), light: Colour::rgb(0, 0, 0), dark: None, role: Default::default() };
    let theme = Theme { font: None, line_height: None, remember: None, page: Paint::Colour(Colour::WHITE), text: Paint::Token("ink".into()) };
    let site = with_tokens(vec![main_with(vec![heading(1, "T")])], vec![ink], theme);
    assert_eq!(low_contrast(&check(&site)), vec![]);
}

#[test]
fn a_token_that_fails_in_both_modes_is_reported_in_each() {
    let pale = Token {
        id: "pale".into(),
        name: "Pale".into(),
        light: Colour::rgb(0xee, 0xee, 0xee),
        dark: Some(Colour::rgb(0xdd, 0xdd, 0xdd)),
        role: Default::default(),
    };
    let theme = Theme { font: None, line_height: None, remember: None, page: Paint::Colour(Colour::WHITE), text: Paint::Token("pale".into()) };
    let site = with_tokens(vec![main_with(vec![heading(1, "T")])], vec![pale], theme);
    let found = low_contrast(&check(&site));
    assert_eq!(found.iter().map(|(_, mode, _)| *mode).collect::<Vec<_>>(), [Mode::Light, Mode::Dark]);
}

fn island(syntax: webcraft_model::IslandSyntax) -> Element {
    Element::new(Tag::Island { syntax, source: "{x}".into() }, "Code")
}

#[test]
fn each_island_is_one_problem_and_the_site_says_once_that_code_runs() {
    use webcraft_model::IslandSyntax::{Jsx, Vue};
    let body = vec![main_with(vec![heading(1, "Title"), island(Jsx), Element::new(Tag::Ul, "List").with_children(vec![island(Vue)])])];
    assert_eq!(
        checked(body),
        vec![
            Problem::Island { page: "about".into(), path: vec![0, 1], syntax: Jsx },
            Problem::Island { page: "about".into(), path: vec![0, 2, 0], syntax: Vue },
            Problem::CodeRuns { islands: 2, pages: 0 },
        ]
    );
}

#[test]
fn page_code_alone_says_the_site_holds_code_and_a_site_without_code_says_nothing() {
    use webcraft_model::{IslandSyntax, PageCode};
    let mut site = Site {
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
        name: "Code".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![main_with(vec![heading(1, "Title")])],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    };
    assert_eq!(check(&site), vec![]);
    site.pages[0].code = Some(PageCode { syntax: IslandSyntax::Astro, source: "<!-- webcraft:content -->".into() });
    assert_eq!(check(&site), vec![Problem::CodeRuns { islands: 0, pages: 1 }]);
}

#[test]
fn an_island_is_not_checked_inside_and_reads_as_a_sentence() {
    use webcraft_model::IslandSyntax::Jsx;
    // A drawn island, or one with a style that would fail contrast, adds nothing but its own problem.
    let mut el = island(Jsx);
    el.layout = Layout::Free;
    let body = vec![main_with(vec![heading(1, "Title"), el])];
    assert_eq!(
        checked(body),
        vec![Problem::Island { page: "about".into(), path: vec![0, 1], syntax: Jsx }, Problem::CodeRuns { islands: 1, pages: 0 }]
    );
    assert_eq!(
        Problem::Island { page: "about".into(), path: vec![0, 1], syntax: Jsx }.to_string(),
        r#"page "about" holds JSX code WebCraft can't check"#
    );
    assert_eq!(
        Problem::CodeRuns { islands: 3, pages: 1 }.to_string(),
        "this site holds 4 pieces of code; they run when an exported project is built"
    );
    assert_eq!(Problem::CodeRuns { islands: 1, pages: 0 }.to_string(), "this site holds 1 piece of code; it runs when an exported project is built");
}

// ---- the rules of the accessibility standard (docs/design.md §15.2, level A1) ----

fn rules(problems: &[Problem]) -> Vec<Option<&'static str>> {
    problems.iter().map(Problem::ax).collect()
}

#[test]
fn each_problem_the_standard_states_names_its_rule() {
    // The standard's rules AX-08 to AX-12, AX-14 and AX-03 are what the rating's first level asks by name.
    let two_h1 = checked(vec![main_with(vec![heading(1, "A"), heading(1, "B")])]);
    assert_eq!(rules(&two_h1), vec![Some("AX-08")]);
    let none = checked(vec![main_with(vec![paragraph("x")])]);
    assert_eq!(rules(&none), vec![Some("AX-08")]);
    let skipped = checked(vec![main_with(vec![heading(1, "A"), heading(3, "B")])]);
    assert_eq!(rules(&skipped), vec![Some("AX-09")]);
    let empty = checked(vec![main_with(vec![heading(1, "A"), link_to("about", vec![])])]);
    assert_eq!(rules(&empty), vec![Some("AX-14")]);
    let low = checked(vec![main_with(vec![heading(1, "A"), painted("Faint", None, Some(rgb(0xcc, 0xcc, 0xcc)), None)])]);
    assert_eq!(rules(&low), vec![Some("AX-03")]);
}

#[test]
fn what_the_standard_does_not_state_has_no_rule() {
    let no_main = checked(vec![heading(1, "A")]);
    assert_eq!(rules(&no_main), vec![None]);
    let button = checked(vec![main_with(vec![heading(1, "A"), Element::new(Tag::Button, "")])]);
    assert_eq!(rules(&button), vec![None]);
}

#[test]
fn a_site_with_no_language_is_reported_once_per_page_as_ax_10() {
    let mut s = site(vec![page("about", vec![main_with(vec![heading(1, "A")])]), page("two", vec![main_with(vec![heading(1, "B")])])]);
    s.lang = "  ".into();
    let problems = check(&s);
    assert_eq!(problems, vec![Problem::NoLang { page: "about".into() }, Problem::NoLang { page: "two".into() }]);
    assert_eq!(rules(&problems), vec![Some("AX-10"), Some("AX-10")]);
    assert_eq!(problems[0].to_string(), "page \"about\" doesn't say what language it is written in");
}

#[test]
fn a_page_with_no_title_and_no_site_name_has_no_title_but_the_site_name_stands_in() {
    let mut s = site(vec![Page {
        slug: "about".into(),
        title: " ".into(),
        body: vec![main_with(vec![heading(1, "A")])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }]);
    assert_eq!(check(&s), vec![], "export writes the site's name as the title");
    s.name = String::new();
    let problems = check(&s);
    assert_eq!(problems, vec![Problem::NoTitle { page: "about".into() }]);
    assert_eq!(rules(&problems), vec![Some("AX-11")]);
    assert_eq!(problems[0].to_string(), "page \"about\" has no title");
}

#[test]
fn an_image_with_blank_alt_text_is_reported_but_a_decorative_one_is_not() {
    let img = |alt: Alt| Element::new(Tag::Img { src: "a.png".into(), alt }, "Pic");
    let body = |alt| vec![main_with(vec![heading(1, "A"), img(alt)])];
    assert_eq!(checked(body(Alt::Decorative)), vec![]);
    assert_eq!(checked(body(Alt::Text("A cat".into()))), vec![]);
    let problems = checked(body(Alt::Text("  ".into())));
    assert_eq!(problems, vec![Problem::BlankAlt { page: "about".into(), path: vec![0, 1] }]);
    assert_eq!(rules(&problems), vec![Some("AX-12")]);
}

#[test]
fn a_link_that_says_click_here_is_vague_in_any_case_and_a_link_that_says_where_it_goes_is_not() {
    let link = |text: &str| Element::new(Tag::A { href: Href::Page("about".into()) }, "").with_text(text);
    for vague in ["Click here", "HERE", "read more.", " more ", "link", "This"] {
        let problems = checked(vec![main_with(vec![heading(1, "A"), link(vague)])]);
        assert_eq!(problems, vec![Problem::VagueLink { page: "about".into(), path: vec![0, 1] }], "{vague:?}");
        assert_eq!(rules(&problems), vec![Some("AX-14")]);
    }
    for fine in ["Read more about our team", "Contact us", "here and there"] {
        assert_eq!(checked(vec![main_with(vec![heading(1, "A"), link(fine)])]), vec![], "{fine:?}");
    }
}

// ---- WC-17b: a summary's name, and a width that can't reflow ----

fn details_with(summary: Element) -> Element {
    Element::new(Tag::Details, "Question").with_children(vec![summary, paragraph("Answer")])
}

#[test]
fn a_summary_with_no_text_is_a_control_without_a_name() {
    let named = details_with(Element::new(Tag::Summary, "").with_text("When do you open?"));
    assert_eq!(checked(vec![main_with(vec![heading(1, "T"), named])]), vec![]);
    let empty = details_with(Element::new(Tag::Summary, ""));
    let found = checked(vec![main_with(vec![heading(1, "T"), empty])]);
    assert_eq!(found, vec![Problem::EmptySummary { page: "about".into(), path: vec![0, 1, 0] }]);
    assert_eq!(found[0].ax(), Some("AX-13"));
    assert!(found[0].to_string().contains("summary has no text"));
    // Spaces are no name; an image with alt text is one.
    let blank = details_with(Element::new(Tag::Summary, "").with_text("   "));
    assert_eq!(checked(vec![main_with(vec![heading(1, "T"), blank])]).len(), 1);
    let image = Element::new(Tag::Img { src: "q.png".into(), alt: Alt::Text("Questions".into()) }, "");
    let pictured = details_with(Element::new(Tag::Summary, "").with_children(vec![image]));
    assert_eq!(checked(vec![main_with(vec![heading(1, "T"), pictured])]), vec![]);
}

fn wide(width: Length) -> Element {
    let mut el = paragraph("Wide");
    el.width = width;
    el
}

#[test]
fn a_fixed_width_over_320_px_cannot_reflow() {
    let body = |el: Element| vec![main_with(vec![heading(1, "T"), el])];
    assert_eq!(checked(body(wide(Length::Px(321.9)))), vec![Problem::TooWide { page: "about".into(), path: vec![0, 1], px: 321 }]);
    for width in [Length::Px(320.0), Length::Px(100.0), Length::Auto, Length::Fill, Length::Max(900.0)] {
        assert_eq!(checked(body(wide(width))), vec![], "{width:?}");
    }
    let problem = checked(body(wide(Length::Px(640.0)))).remove(0);
    assert_eq!(problem.ax(), None);
    assert!(problem.to_string().contains("640 px wide") && problem.to_string().contains("320 px"), "{problem}");
}

#[test]
fn a_breakpoint_at_or_under_320_px_changes_the_width_at_the_smallest_screen() {
    use webcraft_model::{Breakpoint, Overrides};
    let with = |base: Length, min: f64, over: Option<Length>| {
        let mut el = wide(base);
        el.at.insert("b".into(), Overrides { layout: None, width: over });
        let mut s = site(vec![page("about", vec![main_with(vec![heading(1, "T"), el])])]);
        s.breakpoints = vec![Breakpoint { id: "b".into(), min_width: min }];
        check(&s)
    };
    // A breakpoint from 0 px up that makes it fill: it reflows at 320 px.
    assert_eq!(with(Length::Px(600.0), 0.0, Some(Length::Fill)), vec![]);
    // One from 320 px up applies at 320 px too (min-width is inclusive).
    assert_eq!(with(Length::Px(600.0), 320.0, Some(Length::Max(500.0))), vec![]);
    // One from 321 px up doesn't reach the smallest screen, so the base width stands.
    assert_eq!(with(Length::Px(600.0), 321.0, Some(Length::Fill)).len(), 1);
    // An override that is itself fixed and wide still can't reflow, and says its own width.
    assert!(matches!(with(Length::Fill, 0.0, Some(Length::Px(700.0))).as_slice(), [Problem::TooWide { px: 700, .. }]));
    // An override that sets no width leaves the base.
    assert_eq!(with(Length::Px(600.0), 0.0, None).len(), 1);
}
