//! What a visitor writes as Markdown (WC-48, `docs/design.md` §47), as `serve` writes it into a page: the headings that keep to the page's
//! order, the links it may hold, and what hostile text comes to. The page is the export's own, filled with one row's text.

mod common;

use proptest::prelude::*;
use webcraft_export::fill::{Judge, PageFill, Rows, Shown, render_filled};
use webcraft_export::site_ir_served;
use webcraft_model::{Access, Collection, Element, Field, FieldKind, MarkdownFlavour, Page, Site, Tag};

/// Takes any address with a host, read as `serve`'s URL reader does for the plain ones: what else must hold is this crate's to see to.
struct Any;

impl Judge for Any {
    fn host(&self, value: &str) -> Option<String> {
        let authority = value.split_once("://")?.1.split(['/', '?', '#', '\\']).next()?;
        let host = authority.rsplit('@').next()?.split(':').next()?;
        (!host.is_empty()).then(|| host.to_lowercase())
    }
    fn file_ok(&self, _: &str) -> bool {
        false
    }
}

/// A page with an `h1`, a heading of `level`, and `text` in a Markdown element that `depth` boxes hold.
fn page(level: u8, depth: usize) -> Site {
    let mut md = Element::new(Tag::Markdown { flavour: MarkdownFlavour::Gfm, from: Some("body".into()) }, "Words").with_text("An example.");
    for _ in 0..depth {
        md = Element::new(Tag::Div, "Box").with_children(vec![md]);
    }
    let heading = |level| Element::new(Tag::Heading(level), "Heading").with_text("Heading");
    let main = Element::new(Tag::Main, "Main").with_children(vec![heading(1), heading(level), md]);
    let mut page: Page = common::page("index", "Home", vec![main]);
    page.inputs = vec![Field::new("body", FieldKind::LongText { max: 5000 })];
    common::site(vec![page])
}

/// The whole page with `text` in it.
fn filled(site: &Site, text: &str) -> String {
    let ir = site_ir_served(site).expect("builds");
    let mut fill = PageFill::default();
    fill.page.insert("body".into(), Shown { text: text.to_owned(), long: true, ..Shown::default() });
    render_filled(&ir, 0, &fill, &Any).expect("the page").expect("is written").html
}

/// What stands in the Markdown element's box, its line breaks and indents gone; nothing when there is no box.
fn written(text: &str) -> String {
    let html = filled(&page(2, 0), text);
    let Some((_, inner)) = html.split_once("data-written") else { return String::new() };
    let inner = inner.split_once('>').expect("the box").1.split("</main>").next().unwrap_or_default().trim();
    inner.strip_suffix("</div>").expect("the end of the box").lines().map(str::trim).collect()
}

#[test]
fn a_visitors_headings_go_under_the_pages_and_skip_no_level() {
    let levels = |site: &Site, text: &str| -> Vec<String> {
        let html = filled(site, text);
        let rest = html.split_once("data-written").map(|(_, r)| r.to_owned()).unwrap_or_default();
        rest.match_indices("<h").map(|(at, _)| rest[at + 1..at + 3].to_owned()).collect()
    };
    let under_h2 = page(2, 0);
    assert_eq!(levels(&under_h2, "# a\n\n## b\n\n## c\n\n# d"), ["h3", "h4", "h4", "h3"]);
    assert_eq!(levels(&under_h2, "### a\n\n###### b\n\n## c"), ["h3", "h4", "h3"], "from the first, whatever it was, and one at a time");
    assert_eq!(levels(&page(5, 0), "# a\n\n## b\n\n### c"), ["h6", "h6", "h6"], "there is no seventh");
    assert_eq!(levels(&under_h2, "#\n\n# \n\nwords"), Vec::<String>::new(), "a heading with no words is none");
}

#[test]
fn a_link_leads_only_to_the_web_and_the_site() {
    for (link, want) in [
        ("[a](https://example.org/x)", "<p><a href=\"https://example.org/x\" rel=\"nofollow ugc\">a (example.org)</a></p>"),
        ("[a](http://example.onion/)", "<p><a href=\"http://example.onion/\" rel=\"nofollow ugc\">a (example.onion)</a></p>"),
        ("[a](/post/12)", "<p><a href=\"/post/12\">a</a></p>"),
        (
            "[a](https://example.org/?a=\"onclick=b)",
            "<p><a href=\"https://example.org/?a=&quot;onclick=b\" rel=\"nofollow ugc\">a (example.org)</a></p>",
        ),
    ] {
        assert_eq!(written(link), want, "{link}");
    }
    for to in [
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        "java&#115;cript:alert(1)",
        "&#x6A;avascript:alert(1)",
        "data:text/html,x",
        "vbscript:x",
        "file:///etc/passwd",
        "mailto:a@example.org",
        "//example.org/x",
        "/\\example.org",
        "\\\\example.org",
        "relative.html",
        "#top",
        "?after=1",
    ] {
        let html = written(&format!("[words]({to})"));
        assert!(!html.contains("<a") && !html.contains("href"), "{to}: {html}");
        assert!(html.contains("words"), "{to}: its words stay: {html}");
    }
}

#[test]
fn a_link_to_another_site_says_which_unless_its_words_do() {
    let html = |words: &str, to: &str| written(&format!("[{words}]({to})"));
    for words in [
        "our notes",
        "bank.example",
        "https://bank.example/login",
        "bank.example/://evil.example",
        "Go:bank.example",
        "bank.exam\u{200B}ple",
        "bank\u{FF0E}example",
        "&#x202E;nigol/elpmaxe.knab&#x202C;",
        "evil.example.",
    ] {
        for to in ["https://evil.example/bank.example", "https://bank.example@evil.example/", "http://bank.example:pw@evil.example"] {
            assert!(html(words, to).contains(" (evil.example)</a>"), "{words} to {to}: {}", html(words, to));
        }
    }
    let whole = "https://bank.example@evil.example/";
    assert!(html(whole, whole).contains(" (evil.example)</a>"), "a name before an @ is not the site's");
    for (words, to) in [
        ("evil.example", "https://www.evil.example/x"),
        ("www.Evil.example/", "http://evil.example/"),
        ("https://evil.example/x?y=1", "https://evil.example/x?y=1"),
        ("the front page", "/index.html"),
    ] {
        assert!(!html(words, to).contains(" ("), "{words} to {to}: {}", html(words, to));
    }
    assert!(!written("[a](https:///evil.example/)").contains("<a"), "an address with no host is none");
    let turned = written("a\u{202E}b &#x2066;c [d&#8238;e](https://evil.example/) `f\u{2069}`");
    assert!(!turned.contains(['\u{202E}', '\u{2066}', '\u{2069}']), "nothing turns the letters round: {turned}");
}

#[test]
fn a_small_text_never_comes_to_a_large_page() {
    let refs = |address: usize, times: usize| format!("[a]: /{}\n\n{}", "&".repeat(address), "[a].".repeat(times));
    let cells = |columns: usize| format!("|{}\n|{}\n{}", "a|".repeat(columns), "-|".repeat(columns), "|a\n".repeat(20_000));
    let long = "long ".repeat(1000);
    let on_its_own_line = format!("> [a]:\n> </{}>\n\n{}", "& ".repeat(15_000), "[a].".repeat(8_000));
    for text in [on_its_own_line, refs(2040, 2_000), refs(2040, 15_000), refs(30_000, 8_000), cells(4), cells(16), cells(300)] {
        let html = filled(&page(2, 0), &text);
        assert!(html.len() < text.len() * 17 + 128 * 1024, "{} bytes came to {}", text.len(), html.len());
        assert!(!html.contains("<table") && !html.contains("<a "), "it is shown as it was typed");
    }
    // What people write is far from it: a long page with many links to one address, and a table of a thousand rows.
    let links = format!("[a]: https://example.org/some/page\n\n{long}\n\n{}", "See [our notes][a] on it.\n\n".repeat(300));
    assert_eq!(filled(&page(2, 0), &links).matches("<a ").count(), 300);
    let rows = format!("| Day | Hours |\n|---|---|\n{}", "| Monday | 9 to 5 |\n".repeat(1000));
    assert_eq!(filled(&page(2, 0), &rows).matches("<td>").count(), 2000);
}

#[test]
fn texts_that_take_long_to_read_end_a_page_before_the_rows_do() {
    let mut repeat =
        Element::new(Tag::Repeat { collection: "posts".into(), filter: None, order: None, limit: None, group: None, empty: None }, "Posts");
    repeat.children = vec![Element::new(Tag::Markdown { flavour: MarkdownFlavour::Gfm, from: Some("body".into()) }, "Words")];
    let mut site = common::site(vec![common::page("index", "Home", vec![Element::new(Tag::Main, "Main").with_children(vec![repeat])])]);
    let fields = vec![Field::new("body", FieldKind::LongText { max: 20_000 })];
    site.backend.collections = vec![Collection { name: "posts".into(), fields, shown_to: Some(Access::Anyone) }];
    let ir = site_ir_served(&site).expect("builds");
    // Pictures in pictures, which come to no words at all.
    let nested = format!("{}{}", "![".repeat(31), "](x)".repeat(31)).repeat(100);
    let row = |n: usize| (format!("{n:032x}"), [("body".to_owned(), Shown { text: nested.clone(), long: true, ..Shown::default() })].into());
    let mut fill = PageFill::default();
    fill.repeats.insert(vec![0, 0], Rows { rows: (0..1000).map(row).collect(), param: "after".into(), ..Rows::default() });
    let page = render_filled(&ir, 0, &fill, &Any).expect("the page").expect("is written");
    assert!(page.cut && page.html.contains("?after="), "the rest is a link away");
}

#[test]
fn a_picture_and_raw_html_are_words() {
    let html = written("![A kettle](https://example.org/k.png) <script>alert(1)</script> <img src=x onerror=alert(1)>");
    assert!(html.contains("A kettle"), "{html}");
    assert!(!html.contains("<img") && !html.contains("<script") && !html.contains("k.png"), "{html}");
}

#[test]
fn no_words_draw_no_box_and_plain_words_need_no_marks() {
    assert_eq!(written(" \n\n"), "");
    assert_eq!(written("One.\n\nTwo & <three>."), "<p>One.</p><p>Two &amp; &lt;three&gt;.</p>");
}

/// A deep page still takes the deepest text a visitor can nest. (Not the very deepest: a page of 256 levels fills most of a test thread's
/// stack by itself, in a build that isn't optimised.)
#[test]
fn a_deep_text_on_a_deep_page_is_written() {
    let list: String = (0..200).map(|n| format!("{}- a\n", " ".repeat(n * 2))).collect();
    let quote = format!("{} a", ">".repeat(2000));
    for text in [list, quote] {
        let html = filled(&page(2, webcraft_export::MAX_DEPTH - 60), &text);
        assert!(html.contains("data-written"), "{}", html.len());
    }
}

/// The names of the tags of `html` and the attributes in them, read as a browser would, since every `<`, `>` and `"` of a value is escaped.
fn tags(html: &str) -> Vec<String> {
    html.split('<').skip(1).filter_map(|t| t.split('>').next()).map(str::to_owned).collect()
}

proptest! {
    /// Whatever is written, only these elements come out, only a link has attributes a visitor filled, and each leads somewhere allowed.
    #[test]
    fn whatever_is_written_only_the_known_elements_come_out(
        text in proptest::collection::vec(
            prop_oneof![
                Just("<script>"), Just("\" onload=\"x"), Just("](javascript:x)"), Just("](https://e.example/"), Just("["), Just("]"), Just("("),
                Just(")"), Just("!["), Just("<a id=\"x\">"), Just("<https://e.example>"), Just("&lt;"), Just("&#60;"), Just("\n"), Just("\n\n"),
                Just("# "), Just("> "), Just("- "), Just("1. "), Just("| a | b |\n|---|---|\n"), Just("```"), Just("`"), Just("**"), Just("*"),
                Just("~~"), Just("<!--"), Just("-->"), Just("<br>"), Just("words"), Just("\\"), Just("    "), Just("\u{0}"), Just("'"),
            ],
            0..60,
        ).prop_map(|parts| parts.concat()),
    ) {
        const KNOWN: [&str; 24] = [
            "h3", "h4", "h5", "h6", "p", "ul", "ol", "li", "blockquote", "pre", "code", "hr", "table", "thead", "tbody", "tr", "th", "td", "strong", "em",
            "del", "a", "br", "wbr",
        ];
        for tag in tags(&written(&text)) {
            let (name, attrs) = tag.split_once(' ').unwrap_or((&tag, ""));
            prop_assert!(KNOWN.contains(&name.trim_start_matches('/')), "{tag:?} from {text:?}");
            let ok = match name {
                "a" => attrs.starts_with("href=\"https://e.example"),
                "ol" => attrs.is_empty() || attrs.starts_with("start=\""),
                "th" => attrs == "scope=\"col\"",
                _ => attrs.is_empty(),
            };
            prop_assert!(ok, "{tag:?} from {text:?}");
        }
    }
}
