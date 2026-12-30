//! The site IR (`webcraft_export::ir`): what export builds before the HTML writer renders it, and the
//! parts the pages share. The golden files and the line map (`slice.rs`, `map.rs`) are the proof that
//! rendering the IR writes what export always wrote; the property test at the end checks it again on
//! generated sites against a copy of the old writer.

use std::fmt::Write as _;

use craft_html::escape_dq;
use proptest::prelude::*;
use proptest::sample::select;
use webcraft_export::ir::{ElementIr, Node, same};
use webcraft_export::{PageMap, export_with_map, html, site_ir};
use webcraft_model::{Alt, Direction, Element, Grid, Href, Layout, Length, Page, Scope, Site, Stack, Tag, Track};

#[path = "../../ui/tests/common/slice.rs"]
mod slice;

fn page(slug: &str, body: Vec<Element>) -> Page {
    Page { slug: slug.into(), title: slug.into(), body, code: None, access: Default::default(), inputs: Vec::new(), item: None, feed: None }
}

fn site(pages: Vec<Page>) -> Site {
    Site { pages, ..slice::slice_site() }
}

fn p(text: &str) -> Element {
    Element::new(Tag::P, "").with_text(text)
}

fn banner(tag: Tag, name: &str, text: &str) -> Element {
    Element::new(tag, name).with_children(vec![p(text)])
}

fn element(node: &Node) -> &ElementIr {
    match node {
        Node::Element(el) => el,
        Node::Text(t) => panic!("expected an element, found text {t:?}"),
        Node::Island { .. } => panic!("expected an element, found an island"),
    }
}

#[test]
fn the_test_sites_ir_shares_its_header() {
    let ir = site_ir(&slice::slice_site()).expect("exports");
    assert_eq!(ir.lang, "en");
    assert_eq!(ir.pages.len(), 2);
    assert_eq!((ir.pages[0].slug.as_str(), ir.pages[0].file.as_str(), ir.pages[0].title.as_str()), ("index", "index.html", "Home"));
    assert_eq!((ir.pages[1].slug.as_str(), ir.pages[1].file.as_str(), ir.pages[1].title.as_str()), ("about", "about.html", "About"));
    // One part, the header: both pages start with it, only `index` has a footer.
    assert_eq!(ir.parts.len(), 1);
    assert_eq!(ir.parts[0].name, "Site header");
    assert_eq!(element(&ir.parts[0].node).tag, "header");
    let layout = ir.layout.as_ref().expect("a layout");
    assert_eq!(layout.before, vec![0]);
    assert_eq!(layout.after, Vec::<usize>::new());
    // Each page keeps all its elements; the content starts after the header.
    assert_eq!(ir.pages[0].body.len(), 3);
    assert_eq!(ir.pages[0].content, 1..3);
    assert_eq!(ir.pages[1].body.len(), 2);
    assert_eq!(ir.pages[1].content, 1..2);
    for page in &ir.pages {
        assert!(same(&page.body[0], &ir.parts[0].node));
        assert_eq!(element(&page.body[0]).path, vec![0]);
    }
    assert_eq!(element(&ir.pages[0].body[1]).tag, "main");
    assert_eq!(element(&ir.pages[0].body[2]).tag, "footer");
    assert!(ir.stylesheet.contains(".site-header {"));
    assert!(ir.css_map.contains_key("site-header"));
}

#[test]
fn the_ir_writes_the_files_export_writes() {
    let site = slice::slice_site();
    let ir = site_ir(&site).expect("exports");
    let (files, map) = html::render(&ir).expect("renders");
    let (exported, exported_map) = export_with_map(&site).expect("exports");
    assert_eq!(files, exported);
    assert_eq!(map, exported_map);
}

#[test]
fn shared_runs_at_both_ends() {
    let page =
        |slug: &str, middle: &str| page(slug, vec![banner(Tag::Header, "Top", "Site"), p("A note"), p(middle), banner(Tag::Footer, "", "Bottom")]);
    let ir = site_ir(&site(vec![page("index", "one"), page("two", "two"), page("three", "three")])).expect("exports");
    // The note is the same on every page and follows the header, so it is shared too.
    let names: Vec<&str> = ir.parts.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(names, ["Top", "p", "footer"]);
    let layout = ir.layout.as_ref().expect("a layout");
    assert_eq!((layout.before.as_slice(), layout.after.as_slice()), (&[0, 1][..], &[2][..]));
    for page in &ir.pages {
        assert_eq!(page.body.len(), 4);
        assert_eq!(page.content, 2..3);
    }
    // The part keeps the model path of the first page it was found on.
    assert_eq!(element(&ir.parts[2].node).path, vec![3]);
}

#[test]
fn a_page_whose_first_element_differs_shares_no_start() {
    let page = |slug: &str, head: &str, last: &str| page(slug, vec![banner(Tag::Header, "Top", head), p("Same"), banner(Tag::Footer, "Foot", last)]);
    // The start differs on one page, so the start shares nothing; the end is still the same everywhere.
    let ir = site_ir(&site(vec![page("index", "Site", "End"), page("two", "Site", "End"), page("three", "Other", "End")])).expect("exports");
    let names: Vec<&str> = ir.parts.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(names, ["p", "Foot"], "the run at the end, and no header");
    let layout = ir.layout.as_ref().expect("a layout");
    assert!(layout.before.is_empty());
    assert_eq!(layout.after, vec![0, 1]);
    for page in &ir.pages {
        assert_eq!(page.content, 0..1);
    }
    // With nothing the same at the end either, nothing at all is shared.
    let ir = site_ir(&site(vec![page("index", "Site", "End"), page("two", "Site", "End"), page("three", "Other", "Last")])).expect("exports");
    let names: Vec<&str> = ir.parts.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(names, Vec::<&str>::new());
    assert_eq!(ir.layout, None);
    for page in &ir.pages {
        assert_eq!(page.content, 0..3);
    }
}

#[test]
fn nothing_shared_when_both_ends_differ() {
    let a = page("index", vec![banner(Tag::Header, "", "One"), p("x"), banner(Tag::Footer, "", "Two")]);
    let b = page("two", vec![banner(Tag::Header, "", "Other"), p("x"), banner(Tag::Footer, "", "Different")]);
    let ir = site_ir(&site(vec![a, b])).expect("exports");
    assert!(ir.parts.is_empty());
    assert_eq!(ir.layout, None);
    for page in &ir.pages {
        assert_eq!(page.content, 0..page.body.len());
    }
}

#[test]
fn elements_that_differ_in_an_attribute_or_in_text_are_not_shared() {
    let link = |to: &str| Element::new(Tag::A { href: Href::Url(to.into()) }, "").with_text("Home");
    let ir = site_ir(&site(vec![page("index", vec![link("/a")]), page("two", vec![link("/b")])])).expect("exports");
    assert!(ir.parts.is_empty() && ir.layout.is_none(), "different href");
    let ir = site_ir(&site(vec![page("index", vec![link("/a")]), page("two", vec![link("/a").with_text("Start")])])).expect("exports");
    assert!(ir.parts.is_empty() && ir.layout.is_none(), "different text");
    let ir = site_ir(&site(vec![page("index", vec![link("/a")]), page("two", vec![link("/a")])])).expect("exports");
    assert_eq!(ir.parts.len(), 1, "the same everywhere");
}

#[test]
fn one_page_shares_nothing() {
    let ir = site_ir(&site(vec![page("index", vec![banner(Tag::Header, "", "Site"), p("x")])])).expect("exports");
    assert!(ir.parts.is_empty());
    assert_eq!(ir.layout, None);
    assert_eq!(ir.pages[0].content, 0..2);
}

#[test]
fn identical_pages_share_each_element_once() {
    let body = || vec![banner(Tag::Header, "", "Site"), p("x"), banner(Tag::Footer, "", "End")];
    let ir = site_ir(&site(vec![page("index", body()), page("two", body())])).expect("exports");
    assert_eq!(ir.parts.len(), 3, "the runs never overlap");
    let layout = ir.layout.as_ref().expect("a layout");
    assert_eq!((layout.before.as_slice(), layout.after.as_slice()), (&[0, 1, 2][..], &[][..]));
    assert_eq!(ir.pages[0].content, 3..3);
}

#[test]
fn an_element_in_the_middle_of_a_page_is_never_a_part() {
    let a = page("index", vec![p("first"), p("shared"), p("last")]);
    let b = page("two", vec![p("other"), p("shared"), p("end")]);
    let ir = site_ir(&site(vec![a, b])).expect("exports");
    assert!(ir.parts.is_empty());
    assert_eq!(ir.layout, None);
}

#[test]
fn text_and_attributes_are_raw_and_the_html_escapes_them() {
    let a = Element::new(Tag::A { href: Href::Url("https://example.com/?a=1&b=2".into()) }, "").with_text("Fish & chips <now>");
    let img = Element::new(Tag::Img { src: "a&b.png".into(), alt: Alt::Text("say \"hi\"".into()) }, "");
    let mut s = site(vec![page("index", vec![a, img])]);
    s.name = "Q&A".into();
    s.pages[0].title = String::new();
    let ir = site_ir(&s).expect("exports");
    assert_eq!(ir.pages[0].title, "Q&A", "the site's name stands in for a missing title, raw");
    let link = element(&ir.pages[0].body[0]);
    assert_eq!(link.tag, "a");
    assert_eq!(link.attrs, vec![("href".to_owned(), "https://example.com/?a=1&b=2".to_owned())]);
    assert_eq!(link.children, vec![Node::Text("Fish & chips <now>".into())]);
    let img = element(&ir.pages[0].body[1]);
    assert!(img.void && img.children.is_empty());
    assert_eq!(img.attrs, vec![("src".to_owned(), "a&b.png".to_owned()), ("alt".to_owned(), "say \"hi\"".to_owned())]);
    let (files, _) = html::render(&ir).expect("renders");
    let html = &files[0].contents;
    assert!(html.contains("<title>Q&amp;A</title>"), "{html}");
    assert!(html.contains("Fish &amp; chips &lt;now&gt;"), "{html}");
    assert!(html.contains("a=1&amp;b=2"), "{html}");
    assert!(!html.contains("Fish & chips"), "{html}");
}

// ---- The property test: rendering the IR is what the old writer wrote ----

/// The writer export had before the IR (its `put`, `element`, `write` and `tag`, copied), working
/// from the model. The classes are not part of what changed, so they come from the map export made.
struct Old<'a> {
    classes: &'a PageMap,
    html: String,
    lines: usize,
    path: Vec<usize>,
    map: std::collections::BTreeMap<Vec<usize>, (usize, usize)>,
}

impl Old<'_> {
    fn put(&mut self, line: std::fmt::Arguments<'_>) {
        let before = self.html.len();
        let _ = writeln!(self.html, "{line}");
        self.lines += self.html[before..].matches('\n').count();
    }

    fn element(&mut self, el: &Element, depth: usize, index: usize) {
        self.path.push(index);
        self.write(el, depth);
        self.path.pop();
    }

    fn write(&mut self, el: &Element, depth: usize) {
        let (name, attrs) = old_tag(el);
        let class = self.classes.class.get(&self.path).cloned();
        let first = self.lines + 1;
        let indent = "  ".repeat(depth - 1);
        let mut open = format!("<{name}");
        if let Some(c) = &class {
            let _ = write!(open, " class=\"{c}\"");
        }
        open.push_str(&attrs);
        open.push('>');
        if name == "img" {
            self.put(format_args!("{indent}{open}"));
            self.map.insert(self.path.clone(), (first, self.lines));
            return;
        }
        let text = el.text.as_deref().map(escape_dq);
        if el.children.is_empty() {
            self.put(format_args!("{indent}{open}{}</{name}>", text.unwrap_or_default()));
            self.map.insert(self.path.clone(), (first, self.lines));
            return;
        }
        self.put(format_args!("{indent}{open}"));
        if let Some(t) = text {
            self.put(format_args!("{indent}  {t}"));
        }
        for (index, child) in el.children.iter().enumerate() {
            self.element(child, depth + 1, index);
        }
        self.put(format_args!("{indent}</{name}>"));
        self.map.insert(self.path.clone(), (first, self.lines));
    }
}

fn old_tag(el: &Element) -> (String, String) {
    let name = match &el.tag {
        Tag::Header => "header",
        Tag::Nav => "nav",
        Tag::Main => "main",
        Tag::Section => "section",
        Tag::Article => "article",
        Tag::Aside => "aside",
        Tag::Footer => "footer",
        Tag::Div => "div",
        Tag::Heading(level) => return (format!("h{}", level.clamp(&1, &6)), String::new()),
        Tag::P => "p",
        Tag::Ul => "ul",
        Tag::Ol => "ol",
        Tag::Li => "li",
        Tag::A { href } => {
            let to = match href {
                Href::Page(slug) => format!("{slug}.html"),
                Href::Url(u) => u.clone(),
                // The sites this test builds show no data (`tests/data_pages.rs`).
                Href::Hole(_) | Href::Row { .. } => String::new(),
            };
            return ("a".to_owned(), format!(" href=\"{}\"", escape_dq(&to)));
        }
        Tag::Button => return ("button".to_owned(), " type=\"button\"".to_owned()),
        Tag::ModeSwitch { .. } => return ("button".to_owned(), " type=\"button\" data-mode-switch=\"\"".to_owned()),
        Tag::Img { src, alt } => {
            let alt = match alt {
                Alt::Text(t) => escape_dq(t),
                Alt::Decorative => String::new(),
            };
            return ("img".to_owned(), format!(" src=\"{}\" alt=\"{alt}\"", escape_dq(src)));
        }
        // This writer is the one the IR replaced, kept to show they agree on the sites the tests build; none holds a video.
        Tag::Video { .. } => return ("iframe".to_owned(), String::new()),
        // Nor Markdown, which the old writer predates.
        Tag::Markdown { .. } => "div",
        Tag::Media { .. } => "figure",
        Tag::Carousel => "section",
        Tag::MonthGrid { .. } | Tag::Served { .. } => "div",
        Tag::Figure => "figure",
        Tag::Figcaption => "figcaption",
        Tag::Blockquote => "blockquote",
        Tag::Table => "table",
        Tag::Caption => "caption",
        Tag::Thead => "thead",
        Tag::Tbody => "tbody",
        Tag::Tr => "tr",
        Tag::Th { scope } => {
            let scope = match scope {
                Scope::Col => "col",
                Scope::Row => "row",
            };
            return ("th".to_owned(), format!(" scope=\"{scope}\""));
        }
        Tag::Td => "td",
        Tag::Details => "details",
        Tag::Summary => "summary",
        // The sites this test builds hold no form: the form tags are written by `tests/forms.rs`.
        Tag::Form { .. }
        | Tag::Label { .. }
        | Tag::Input { .. }
        | Tag::Textarea { .. }
        | Tag::Select { .. }
        | Tag::SelectOption { .. }
        | Tag::Submit
        | Tag::SignOut => "div",
        Tag::Island { .. } => "code",
        Tag::Hole { .. } | Tag::Total { .. } => "span",
        Tag::Repeat { .. } => "div",
    };
    (name.to_owned(), String::new())
}

const TEXT: &str = "[A-Za-z0-9&<>\"'.,;é\n]{0,8}( [A-Za-z0-9&<>\"'.,;é]{1,6}){0,2}";

fn layout() -> impl Strategy<Value = Layout> {
    prop_oneof![
        3 => Just(Layout::Flow),
        2 => (select(vec![Direction::Row, Direction::Column]), select(vec![0.0, 8.0, 16.5]))
            .prop_map(|(direction, gap)| Layout::Stack(Stack { direction, gap, ..Stack::default() })),
        1 => Just(Layout::Grid(Grid { columns: vec![Track::Fr(1.0), Track::Auto], gap: 8.0, padding: [0.0; 4] })),
    ]
}

fn width() -> impl Strategy<Value = Length> {
    select(vec![Length::Auto, Length::Fill, Length::Px(120.0), Length::Max(640.0)])
}

fn decorate(tag: Tag, text: Option<String>, layout: Layout, width: Length, children: Vec<Element>) -> Element {
    let mut el = Element::new(tag, "").with_layout(layout).with_children(children);
    el.text = text;
    el.width = width;
    el
}

fn leaf() -> impl Strategy<Value = Element> {
    let tag = prop_oneof![
        Just(Tag::P),
        Just(Tag::Button),
        (1u8..=7).prop_map(Tag::Heading),
        select(vec!["https://example.com/?a=1&b=2", "#top", "/x"]).prop_map(|u| Tag::A { href: Href::Url(u.into()) }),
        Just(Tag::A { href: Href::Page("index".into()) }),
        "[a-z&]{1,5}".prop_map(|src| Tag::Img { src, alt: Alt::Decorative }),
        TEXT.prop_map(|t| Tag::Img { src: "x.png".into(), alt: Alt::Text(t) }),
    ];
    (tag, prop::option::weighted(0.8, TEXT), layout(), width()).prop_map(|(tag, text, layout, width)| {
        // An image holds nothing: text on one is refused (`content_ok`).
        let text = if matches!(tag, Tag::Img { .. }) { None } else { text };
        decorate(tag, text, layout, width, Vec::new())
    })
}

fn block(depth: u32) -> BoxedStrategy<Element> {
    if depth == 0 {
        return leaf().boxed();
    }
    let kids = prop::collection::vec(block(depth - 1), 0..4);
    let list = prop::collection::vec(leaf(), 0..3).prop_map(|items| {
        let items = items.into_iter().map(|item| Element::new(Tag::Li, "").with_children(vec![item])).collect();
        Element::new(Tag::Ul, "").with_children(items)
    });
    let div = (select(vec![Tag::Div, Tag::Section, Tag::Article, Tag::Aside]), prop::option::of(TEXT), layout(), width(), kids)
        .prop_map(|(tag, text, layout, width, kids)| decorate(tag, text, layout, width, kids));
    prop_oneof![3 => leaf(), 3 => div, 1 => list].boxed()
}

fn generated_site() -> impl Strategy<Value = Site> {
    // Pages draw their first and last elements from a small pool, so that some sites share parts.
    let pool = prop::collection::vec(block(1), 1..4);
    let page = (prop::collection::vec(block(3), 0..4), prop::collection::vec(0usize..2, 0..3), prop::collection::vec(0usize..2, 0..3));
    (pool, prop::collection::vec(page, 1..4), prop::option::of(TEXT)).prop_map(|(pool, pages, name)| {
        let mut slugs = ["index", "about", "more"].into_iter();
        let pages = pages
            .into_iter()
            .map(|(middle, start, end)| {
                let pick = |ids: Vec<usize>| ids.into_iter().filter_map(|i| pool.get(i % pool.len()).cloned()).collect::<Vec<_>>();
                let mut body = pick(start);
                body.extend(middle);
                body.extend(pick(end));
                let slug = slugs.next().unwrap_or("last");
                Page {
                    slug: slug.into(),
                    title: name.clone().unwrap_or_default(),
                    body,
                    code: None,
                    access: Default::default(),
                    inputs: Vec::new(),
                    item: None,
                    feed: None,
                }
            })
            .collect();
        let mut site = slice::slice_site();
        site.pages = pages;
        site
    })
}

proptest! {
    #[test]
    fn rendering_the_ir_is_what_the_old_writer_wrote(site in generated_site()) {
        // Sites the model refuses (a `p` holding a block, say) don't export at all; the ones that do must match.
        let Ok(ir) = site_ir(&site) else { return Ok(()); };
        let (files, map) = html::render(&ir).expect("renders");
        let (exported, exported_map) = export_with_map(&site).expect("exports");
        prop_assert_eq!(&files, &exported);
        prop_assert_eq!(&map, &exported_map);
        for (i, page) in site.pages.iter().enumerate() {
            let mut old = Old { classes: &map.pages[i], html: String::new(), lines: 0, path: Vec::new(), map: Default::default() };
            for (index, el) in page.body.iter().enumerate() {
                old.element(el, 1, index);
            }
            let title = if page.title.is_empty() { &site.name } else { &page.title };
            let mut expected = format!(
                "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<link rel=\"stylesheet\" href=\"style.css\">\n</head>\n<body>\n",
                escape_dq(&site.lang),
                escape_dq(title)
            );
            let head = expected.matches('\n').count();
            // Newer than the old writer: a link to the page it is on says so.
            let here = format!(" href=\"{}.html\"", page.slug);
            expected.push_str(&old.html.replace(&here, &format!("{here} aria-current=\"page\"")));
            expected.push_str("</body>\n</html>\n");
            prop_assert_eq!(&files[i].contents, &expected);
            let got: std::collections::BTreeMap<Vec<usize>, (usize, usize)> = map.pages[i].html.iter().map(|(k, l)| (k.clone(), (l.first, l.last))).collect();
            let want: std::collections::BTreeMap<Vec<usize>, (usize, usize)> = old.map.iter().map(|(k, (a, b))| (k.clone(), (a + head, b + head))).collect();
            prop_assert_eq!(got, want);
        }
        // The parts are runs that are equal on every page, at the ends and nowhere else.
        let layout_len = ir.layout.as_ref().map_or(0, |l| l.before.len() + l.after.len());
        prop_assert_eq!(ir.parts.len(), layout_len);
        prop_assert_eq!(ir.layout.is_none(), ir.parts.is_empty());
        if let Some(layout) = &ir.layout {
            for page in &ir.pages {
                prop_assert_eq!(page.content.start, layout.before.len());
                prop_assert_eq!(page.content.end, page.body.len() - layout.after.len());
                for (n, &part) in layout.before.iter().enumerate() {
                    prop_assert!(same(&page.body[n], &ir.parts[part].node));
                }
                for (n, &part) in layout.after.iter().enumerate() {
                    prop_assert!(same(&page.body[page.content.end + n], &ir.parts[part].node));
                }
            }
        } else {
            for page in &ir.pages {
                prop_assert_eq!(page.content.clone(), 0..page.body.len());
            }
        }
    }
}
