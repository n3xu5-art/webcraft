//! Hand-written pages: read as far as the model goes, with a report item for each thing left out.

use webcraft_import::{ImportReport, import};
use webcraft_model::{Alt, Href, Layout, Length, Paint, Site, Tag};

fn read(html: &str, css: &str) -> (Site, ImportReport) {
    import(&[("index.html".to_owned(), html.to_owned())], css)
}

fn mentions(report: &ImportReport, what: &str, why: &str) -> bool {
    report.items.iter().any(|i| i.what.contains(what) && i.why.contains(why))
}

#[test]
fn an_em_in_a_paragraph_is_kept_as_html_and_the_text_after_it_is_reported() {
    let (site, report) = read("<p class=intro>Hello <em>big</em> world</p>", "");
    let p = &site.pages[0].body[0];
    assert_eq!(p.text.as_deref(), Some("Hello"));
    assert_eq!(p.name, "Intro");
    match &p.children[0].tag {
        Tag::Island { syntax: webcraft_model::IslandSyntax::Html, source } => assert_eq!(source, "<em>big</em>"),
        other => panic!("em should be an island, got {other:?}"),
    }
    assert!(mentions(&report, "HTML code", "rates X"), "{:?}", report.items);
    assert!(mentions(&report, "world", "text after"), "{:?}", report.items);
}

#[test]
fn text_after_a_child_is_reported() {
    let (site, report) = read("<div>Before<p>child</p>after</div>", "");
    let div = &site.pages[0].body[0];
    assert_eq!(div.text.as_deref(), Some("Before"));
    assert_eq!(div.children.len(), 1);
    assert!(mentions(&report, "after a child", "text after"), "{:?}", report.items);
}

#[test]
fn a_margin_is_reported_and_the_rest_of_the_rule_is_kept() {
    let (site, report) = read("<div class=box>x</div>", ".box { margin: 8px; display: flex; gap: 4px }");
    assert!(matches!(site.pages[0].body[0].layout, Layout::Stack(_)));
    assert!(mentions(&report, "`margin: 8px`", "doesn't hold"), "{:?}", report.items);
    assert_eq!(report.items.len(), 1);
}

#[test]
fn an_em_unit_is_refused_by_name_and_the_other_declarations_are_read() {
    let (site, report) = read("<div class=box>x</div>", ".box { display: flex; padding: 1em; width: 200px }");
    let el = &site.pages[0].body[0];
    assert!(matches!(el.layout, Layout::Stack(_)));
    assert_eq!(el.width, Length::Px(200.0));
    assert!(mentions(&report, "`padding: 1em`", "`1em`"), "{:?}", report.items);
}

#[test]
fn an_unknown_tag_is_kept_as_an_html_island() {
    let (site, report) = read("<marquee><p>kept</p></marquee>", "");
    match &site.pages[0].body[0].tag {
        Tag::Island { syntax: webcraft_model::IslandSyntax::Html, source } => assert_eq!(source, "<marquee><p>kept</p></marquee>"),
        other => panic!("marquee should be an island, got {other:?}"),
    }
    assert!(mentions(&report, "HTML code", "rates X"), "{:?}", report.items);
    assert_eq!(site.pages[0].body[0].children.len(), 0, "what the island holds is its source");
}

#[test]
fn a_missing_alt_is_reported_and_the_image_is_decorative() {
    let (site, report) = read("<img src=a.png><img src=b.png alt=''><img src=c.png alt='A cat'>", "");
    let tags: Vec<_> = site.pages[0].body.iter().map(|e| e.tag.clone()).collect();
    assert_eq!(tags[0], Tag::Img { src: "a.png".into(), alt: Alt::Decorative });
    assert_eq!(tags[1], Tag::Img { src: "b.png".into(), alt: Alt::Decorative });
    assert_eq!(tags[2], Tag::Img { src: "c.png".into(), alt: Alt::Text("A cat".into()) });
    assert_eq!(report.items.len(), 1);
    assert_eq!(report.items[0].path, vec![0]);
    assert!(report.items[0].why.contains("no `alt`"));
}

#[test]
fn links_name_a_page_of_the_files_read_or_an_address() {
    let pages = vec![
        (
            "index.html".to_owned(),
            "<a href='about.html'>a</a><a href='gone.html'>g</a><a href='https://x.org/'>x</a><a href='javascript:alert(1)'>j</a><a>n</a>".to_owned(),
        ),
        ("about.html".to_owned(), "<p>About</p>".to_owned()),
    ];
    let (site, report) = import(&pages, "");
    let tags: Vec<_> = site.pages[0].body.iter().map(|e| e.tag.clone()).collect();
    assert_eq!(tags[0], Tag::A { href: Href::Page("about".into()) });
    assert_eq!(tags[1], Tag::A { href: Href::Url("gone.html".into()) });
    assert_eq!(tags[2], Tag::A { href: Href::Url("https://x.org/".into()) });
    assert_eq!(tags.len(), 3, "the script link and the target-less one are left out");
    assert!(mentions(&report, "\"gone.html\"", "no file of that name"));
    assert!(mentions(&report, "`a`", "would run script"));
    assert!(mentions(&report, "`a`", "needs a target"));
    assert_eq!(site.pages[0].slug, "index");
}

#[test]
fn a_type_rule_that_is_not_the_base_is_read_for_what_it_says_and_reported() {
    let base = webcraft_export::base_rules();
    let (site, report) = read("<h2>Title</h2><h1>One</h1>", &format!("{base}\nh2 {{ color: red }}"));
    assert_eq!(site.pages[0].body[0].style.color, None);
    assert_eq!(report.items.len(), 1, "{:?}", report.items);
    assert!(report.items[0].what.contains("`color: red`"));
    assert!(report.items[0].why.contains("isn't a colour"));
}

#[test]
fn webcrafts_own_base_rules_are_not_the_designers() {
    let base = webcraft_export::base_rules();
    let (site, report) = read("<h1>One</h1><ul><li>x</li></ul>", &base);
    assert_eq!(report.items, Vec::new());
    assert_eq!(site.pages[0].body[0].style.font_size, None);
}

#[test]
fn a_sheet_over_the_limits_is_reported() {
    let mut css = String::new();
    for i in 0..10_050 {
        css.push_str(&format!(".c{i} {{ gap: 1px }}\n"));
    }
    let (_, report) = read("<p class=c1>x</p>", &css);
    assert!(mentions(&report, "end of the stylesheet", "over the reader's limits"), "{:?}", report.items.len());
}

#[test]
fn a_page_over_the_depth_limit_is_reported_and_nothing_panics() {
    let html = "<div>".repeat(5000);
    let (site, report) = read(&html, "");
    assert!(mentions(&report, "end of the page", "over the reader's limits"));
    let mut depth = 0;
    let mut cur = site.pages[0].body.first();
    while let Some(e) = cur {
        depth += 1;
        cur = e.children.first();
    }
    assert!(depth > 200 && depth <= 256, "{depth}");
}

#[test]
fn pages_are_named_by_their_files_and_other_files_are_reported() {
    let pages = vec![
        ("zeta.html".to_owned(), "<title>Z</title><p>z</p>".to_owned()),
        ("About Us.html".to_owned(), "<p>no</p>".to_owned()),
        ("index.html".to_owned(), "<html lang=fr><title>Home</title><p>h</p></html>".to_owned()),
        ("notes.txt".to_owned(), String::new()),
    ];
    let (site, report) = import(&pages, "");
    assert_eq!(site.pages.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(), ["index", "zeta"]);
    assert_eq!((site.name.as_str(), site.lang.as_str(), site.pages[1].title.as_str()), ("Home", "fr", "Z"));
    assert_eq!(report.items.len(), 2);
    assert!(report.items.iter().all(|i| i.why.contains("a-z, 0-9 and -")));
}

#[test]
fn layer_names_come_from_the_first_class_without_the_suffix_export_adds() {
    let (site, _) = read("<div class='site-header-2 other'>x</div><div class=card-10>y</div><div>z</div>", "");
    let names: Vec<_> = site.pages[0].body.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Site header", "Card", ""]);
}

#[test]
fn inline_styles_and_other_attributes_are_reported_not_read() {
    let (site, report) = read("<p style='color:#112233' id=x>t</p>", "");
    assert_eq!(site.pages[0].body[0].style.color, None);
    assert!(mentions(&report, "`style` attribute", "inline styles"));
    assert!(mentions(&report, "`id` attribute", "doesn't hold"));
}

#[test]
fn colours_become_tokens_and_the_theme_and_references_stay_references() {
    let css = ":root { color-scheme: light dark; --brand: #112233; --space: 4px }\n@media (prefers-color-scheme: dark) { :root { --brand: #ddeeff } }\nbody { background-color: var(--brand); color: #000000 }\n.a { color: var(--brand); background-color: #ffffff80 }";
    let (site, report) = read("<html><body><p class=a>x</p></body></html>", css);
    assert_eq!(site.tokens.len(), 1);
    let t = &site.tokens[0];
    assert_eq!((t.id.as_str(), t.name.as_str()), ("brand", "brand"));
    assert!(t.dark.is_some());
    assert_eq!(site.theme.page, Paint::Token("brand".into()));
    assert_eq!(site.pages[0].body[0].style.color, Some(Paint::Token("brand".into())));
    assert_eq!(report.items.len(), 1, "{:?}", report.items);
    assert!(report.items[0].what.contains("--space"));
}

#[test]
fn min_widths_become_breakpoints_and_a_changed_height_is_reported() {
    let css = ".a { display: flex; flex-direction: column; height: 100px }\n@media (min-width: 700px) { .a { flex-direction: row; height: 200px; width: 300px } }";
    let (site, report) = read("<div class=a>x</div>", css);
    assert_eq!(site.breakpoints.len(), 1);
    assert_eq!(site.breakpoints[0].id, "from-700");
    let o = site.pages[0].body[0].at.get("from-700").expect("an override");
    assert!(matches!(o.layout, Some(Layout::Stack(_))));
    assert_eq!(o.width, Some(Length::Px(300.0)));
    assert!(mentions(&report, "the height", "only change layout and width"), "{:?}", report.items);
}

#[test]
fn a_page_with_no_html_head_or_body_still_reads() {
    let (site, report) = read("<p>just this</p>", "");
    assert_eq!(site.pages[0].body[0].text.as_deref(), Some("just this"));
    assert_eq!(report.items, Vec::new());
}
