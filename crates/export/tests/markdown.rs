//! Markdown elements (issue #185, `docs/design.md` §34): what export writes for each construct, what it refuses from hostile
//! input, that every target takes one, what the checks see, and the file rules (version 2, the length cap, where one stands).

mod common;

use webcraft_export::targets::{Target, export_target};
use webcraft_export::{Problem, check, export};
use webcraft_model::file::{FileError, file_version, from_json, to_json};
use webcraft_model::{Element, Href, MAX_MARKDOWN_BYTES, MarkdownFlavour, Site, Tag, content_ok};

fn md(source: &str) -> Element {
    Element::new(Tag::Markdown { flavour: MarkdownFlavour::Gfm, from: None }, "Notes").with_text(source)
}

/// A page with an `h1` and `main`, and the Markdown after the heading.
fn md_site(source: &str) -> Site {
    common::site(vec![common::page(
        "index",
        "Home",
        vec![Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Home"), md(source)])],
    )])
}

/// The Markdown element's markup in the plain export: from its `<div` to the end of `main`.
fn written(source: &str) -> String {
    let files = export(&md_site(source)).unwrap_or_else(|e| panic!("export: {e}"));
    let html = &files.iter().find(|f| f.path == "index.html").expect("index.html").contents;
    let start = html.find("<div").expect("the Markdown element's div");
    let end = html.rfind("</main>").expect("main");
    html[start..end].split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn each_construct_is_written_as_the_element_html_has_for_it() {
    let source = "## Opening hours\n\nWe open *early*, close **late**, never ~~sell~~ `rent`.\nA [map](https://example.com/map) helps.  \nAsk us.\n\n\
                  - tea\n  - green\n- coffee\n\n3. third\n4. fourth\n\n> Quoted words.\n\n```\nlet a = 1;\nlet b = 2;\n```\n\n---\n\n\
                  | Day | Hours |\n|---|---|\n| Mon | 9-5 |\n";
    let html = written(source);
    for part in [
        "<h2>Opening hours</h2>",
        "<em>early</em>",
        "<strong>late</strong>",
        "<del>sell</del>",
        "<code>rent</code>",
        "<a href=\"https://example.com/map\">map</a>",
        "<br>",
        "<ul> <li> tea <ul> <li>green</li> </ul> </li> <li>coffee</li> </ul>",
        "<ol start=\"3\"> <li>third</li> <li>fourth</li> </ol>",
        "<blockquote> <p>Quoted words.</p> </blockquote>",
        "<hr>",
        "<thead> <tr> <th scope=\"col\">Day</th> <th scope=\"col\">Hours</th> </tr> </thead>",
        "<td>Mon</td>",
    ] {
        assert!(html.contains(part), "{part:?} not in {html}");
    }
    // Runs of text are written as they are: nothing added between a tag and the punctuation after it.
    assert!(html.contains("<strong>late</strong>, never"), "{html}");
    assert!(html.contains("helps.<br>Ask us."), "{html}");
    // A code block keeps its lines, as `&#10;`, so JSX targets keep them too.
    let files = export(&md_site("```\nlet a = 1;\nlet b = 2;\n```\n")).expect("export");
    let page = &files.iter().find(|f| f.path == "index.html").expect("index.html").contents;
    assert!(page.contains("<pre><code>let a = 1;&#10;let b = 2;</code></pre>"), "{page}");
}

#[test]
fn raw_html_and_script_addresses_never_reach_the_page() {
    let source = "<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\n[a](javascript:alert(1)) [b](JaVa\tScRiPt:alert(1)) \
                  [c](vbscript:x) [d](data:text/html,<script>alert(1)</script>)\n\n![e](data:image/png;base64,iVBORw0KGgo=) \
                  ![f](https://tracker.example/pixel.gif) <a href=\"javascript:alert(1)\">g</a>\n";
    let html = written(source);
    // Everything that isn't Markdown is text: no element but the paragraphs, and no address anywhere.
    assert!(!html.contains("<script") && !html.contains("<img") && !html.contains("<a "), "{html}");
    assert!(!html.contains("href=\"") && !html.contains("src=\""), "{html}");
    assert!(!html.contains("tracker.example"), "a picture from elsewhere is never fetched: {html}");
    // Refused links are their words (`b`'s target has a tab, so Markdown never read it as a link).
    assert!(html.contains("<p>a [b](JaVa ScRiPt:alert(1)) c d</p>"), "{html}");
    assert!(html.contains("<p>e f &lt;a href=&quot;javascript:alert(1)&quot;&gt;g&lt;/a&gt;</p>"), "{html}");
}

#[test]
fn hostile_shapes_are_bounded() {
    let deep_quote = ">".repeat(10_000) + " deep\n";
    let deep_list: String = (0..300).map(|n| format!("{}- {n}\n", "  ".repeat(n))).collect();
    let emphasis = "*a ".repeat(20_000);
    let brackets = "[".repeat(20_000) + &"]".repeat(20_000);
    let wide: String = format!("|{}\n|{}\n", "a|".repeat(5_000), "-|".repeat(5_000));
    for source in [deep_quote, deep_list, emphasis, brackets, wide] {
        let html = written(&source);
        assert!(html.len() < source.len().saturating_mul(40).max(4_096), "output grew to {} from {}", html.len(), source.len());
    }
}

#[test]
fn every_target_writes_a_markdown_element() {
    let site = md_site("# {{ title }} {% if x %} ${y} `{z}`\n\n<b>&amp;</b> & \"q\"\n\n- {a}\n");
    for target in Target::ALL {
        let files = export_target(&site, target).unwrap_or_else(|e| panic!("{target:?}: {e}"));
        let all: String = files.iter().map(|f| f.contents.as_str()).collect();
        assert!(!all.contains("<b>&amp;</b>"), "{target:?} passed raw HTML through");
    }
}

#[test]
fn the_checks_see_the_headings_and_links_markdown_writes() {
    let problems = |source: &str| check(&md_site(source));
    let has = |ps: &[Problem], f: &dyn Fn(&Problem) -> bool| ps.iter().any(f);

    let ps = problems("### Too deep\n");
    assert!(has(&ps, &|p| matches!(p, Problem::SkippedHeading { from: 1, to: 3, .. })), "{ps:?}");

    let ps = problems("# A second h1\n");
    assert!(has(&ps, &|p| matches!(p, Problem::SeveralH1 { .. })), "{ps:?}");

    let ps = problems("## Fine\n\nA [timetable](https://example.com/times).\n");
    assert!(ps.is_empty(), "{ps:#?}");

    let ps = problems("[click here](https://example.com)\n");
    assert!(has(&ps, &|p| matches!(p, Problem::VagueLink { .. })), "{ps:?}");

    // A link with no words makes nothing (craft-markdown drops it), so there is no empty link on the page to report.
    let ps = problems("[](https://example.com)\n");
    assert!(!has(&ps, &|p| matches!(p, Problem::EmptyLink { .. })), "{ps:?}");
    assert!(!written("[](https://example.com)\n").contains("<a "));

    let ps = problems("[run](javascript:alert(1))\n");
    assert!(has(&ps, &|p| matches!(p, Problem::MarkdownLinkRefused { .. })), "{ps:?}");

    // A page whose only h1 is in Markdown has one.
    let only = common::site(vec![common::page("index", "Home", vec![Element::new(Tag::Main, "Main").with_children(vec![md("# Home\n\nWords.\n")])])]);
    let ps = check(&only);
    assert!(!has(&ps, &|p| matches!(p, Problem::NoH1 { .. })), "{ps:?}");
}

#[test]
fn a_site_with_markdown_is_file_version_2_and_round_trips() {
    let site = md_site("Some *words*.\n\n| a |\n|---|\n| b |\n");
    assert_eq!(file_version(&site), 2);
    assert_eq!(
        file_version(&md_site("x").pipe(|mut s| {
            s.pages[0].body[0].children.pop();
            s
        })),
        1,
        "the same site without the element stays version 1"
    );
    let text = to_json(&site).expect("save");
    assert!(text.contains("\"version\": 2") || text.contains("\"version\":2"), "{text}");
    assert_eq!(from_json(&text).expect("open"), site);
}

#[test]
fn markdown_over_the_cap_is_refused_on_open() {
    let site = md_site(&"a".repeat(MAX_MARKDOWN_BYTES + 1));
    // Saving checks it reopens, so the cap stops it there; a file written by hand is refused on open.
    assert!(to_json(&site).is_err());
    let at_cap = md_site(&"a".repeat(MAX_MARKDOWN_BYTES));
    let text = to_json(&at_cap).expect("save at the cap");
    let over = text.replacen(&"a".repeat(MAX_MARKDOWN_BYTES), &"a".repeat(MAX_MARKDOWN_BYTES + 1), 1);
    assert!(matches!(from_json(&over), Err(FileError::BadMarkdown(_))), "{:?}", from_json(&over).err());
}

#[test]
fn markdown_stands_where_a_div_may_and_holds_no_elements() {
    // Inside a link: refused (what it writes can hold links).
    let in_link = Element::new(Tag::A { href: Href::Url("https://example.com".into()) }, "Link").with_children(vec![md("x")]);
    let site = common::site(vec![common::page("index", "Home", vec![in_link])]);
    assert!(content_ok(&site).is_err());
    // Inside a paragraph: refused (it is flow content).
    let in_p = Element::new(Tag::P, "").with_children(vec![md("x")]);
    assert!(content_ok(&common::site(vec![common::page("index", "Home", vec![in_p])])).is_err());
    // Holding an element: refused.
    let holding = md("x").with_children(vec![Element::new(Tag::P, "").with_text("y")]);
    assert!(content_ok(&common::site(vec![common::page("index", "Home", vec![holding])])).is_err());
    // In a section: fine.
    let ok = Element::new(Tag::Section, "").with_children(vec![md("x")]);
    assert!(content_ok(&common::site(vec![common::page("index", "Home", vec![ok])])).is_ok());
}

/// `value.pipe(f)`: a small helper so a changed copy reads in one expression.
trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
impl<T> Pipe for T {}

#[test]
fn only_plain_markdown_may_go_to_a_generators_own_markdown() {
    use webcraft_export::markdown::plain_for_generators as plain;
    for fine in ["# Hours\n\n- Monday\n- **Tuesday**\n\nSee [us](https://example.com).", "| a | b |\n|---|---|\n| 1 | 2 |", "```\nlet x = 1;\n```"] {
        assert!(plain(fine), "{fine:?}");
    }
    for not in [
        "<b>raw</b>",
        "<https://example.com>",
        "{{ site.title }}",
        "{% include x.html %}",
        "Words\n{: .class}",
        "$$ x^2 $$",
        "Note[^1]\n\n[^1]: here",
        "[x](javascript:alert(1))",
        "[x](JaVa\tScRiPt:alert(1))",
    ] {
        assert!(!plain(not), "{not:?}");
    }
}

#[test]
fn a_folder_generator_takes_only_absolute_links_and_fragments() {
    use webcraft_export::markdown::plain_for_folders;
    assert!(plain_for_folders("See [us](https://example.com), [mail](mailto:a@example.com) and [top](#top)."));
    for relative in ["[about](about.html)", "[root](/about.html)", "[up](../x)"] {
        assert!(!plain_for_folders(relative), "{relative:?}");
    }
    assert!(!plain_for_folders("<b>raw</b>"), "and plain, as for the others");
}
