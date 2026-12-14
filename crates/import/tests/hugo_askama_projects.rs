//! Opening Hugo, askama and Zola sites from their source (WC-14e2, issue 18): the hand-written projects under `tests/projects/`, the
//! way Go templates and Jinja are read, what each refusal and cap does, the hostile files, and that nothing panics on
//! any text.
//!
//! The round trip of what WebCraft itself writes is in `project_roundtrip.rs`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use proptest::prelude::*;
use webcraft_import::{FolderError, ImportReport, Opened, Skip, open_folder};
use webcraft_model::{Element, Page, Site, Tag};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/projects").join(name)
}

fn read_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

fn open(name: &str) -> Opened {
    open_folder(&fixture(name), read_file).expect("opens")
}

/// The tree of a page, one line per element: its tag (islands with their language and source), its name and text,
/// indented by depth.
fn outline(page: &Page) -> Vec<String> {
    fn line(el: &Element, depth: usize, out: &mut Vec<String>) {
        let tag = match &el.tag {
            Tag::Island { syntax, source } => format!("island {} {source:?}", syntax.name()),
            other => format!("{other:?}"),
        };
        let name = if el.name.is_empty() { String::new() } else { format!(" [{}]", el.name) };
        let text = el.text.as_ref().map_or(String::new(), |t| format!(" {t:?}"));
        out.push(format!("{}{tag}{name}{text}", "  ".repeat(depth)));
        for kid in &el.children {
            line(kid, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    for el in &page.body {
        line(el, 0, &mut out);
    }
    out
}

fn page<'s>(site: &'s Site, slug: &str) -> &'s Page {
    site.pages.iter().find(|p| p.slug == slug).unwrap_or_else(|| panic!("no page {slug}"))
}

fn slugs(site: &Site) -> Vec<&str> {
    site.pages.iter().map(|p| p.slug.as_str()).collect()
}

fn notes(report: &ImportReport) -> Vec<String> {
    report
        .items
        .iter()
        .filter(|i| !i.why.starts_with("kept as code") && !i.what.contains("on the page body") && !i.what.starts_with("the layout of"))
        .map(|i| format!("{}: {} ({})", i.page, i.what, i.why))
        .collect()
}

fn has(report: &ImportReport, what: &str) -> bool {
    report.items.iter().any(|i| format!("{} {} {}", i.page, i.what, i.why).contains(what))
}

// ---- the fixture projects ----

#[test]
fn a_hugo_site_opens_with_its_templates_read_and_its_code_kept() {
    let (site, report, skipped) = open("hugo-site");
    assert_eq!(skipped, Vec::new());
    // The title of the config, and the language it names (`locale`), which the base document has no `lang` for.
    assert_eq!((site.name.as_str(), site.lang.as_str()), ("Hugo fixture", "fr"));
    // `_index.html` is the top page and a folder's; `blog/post.html` is flattened to one name; Markdown is not a page.
    assert_eq!(slugs(&site), ["index", "about", "blog-post", "docs"]);
    assert_eq!(
        notes(&report),
        [
            "content/notes.md: the Markdown files, the first is \"content/notes.md\" (Markdown isn't read as a page of the site; its files were skipped)",
            "content/blog/post.html: the route of \"content/blog/post.html\" (a page name has no parts, so the route was flattened to \"blog-post\")",
            "content/about.html: the front matter \"weight\" (export writes its own front matter; it is not kept)",
        ]
    );
    // The home page's template is its own: its page code, with the marker where `define "main"` holds the markup, and
    // the loop kept as an island.
    let home = page(&site, "index");
    assert_eq!(home.title, "Home");
    assert_eq!(home.code.as_ref().map(|c| c.source.as_str()), Some("{{ define \"main\" }}\n{{/* webcraft:content */}}\n{{ end }}\n"));
    assert_eq!(
        outline(home),
        [
            "Main",
            "  Heading(1) \"Hugo fixture\"",
            "  P \"Welcome to the fixture.\"",
            "  Ul",
            "    island Go template \"{{ range slice \\\"One\\\" \\\"Two\\\" \\\"Three\\\" }}<li>{{ . }}</li>{{ end }}\""
        ]
    );
    // A page with a `layout` of its own: its template is its code, with a `with` and a partial as islands.
    let post = page(&site, "blog-post");
    assert_eq!(post.title, "A post");
    assert!(post.code.is_some());
    assert_eq!(
        outline(post),
        [
            "Article",
            "  Heading(1) \"A post\"",
            "  island Go template \"{{ with \\\"Noted\\\" }}<p>{{ . }}</p>{{ end }}\"",
            "  island Go template \"{{ partial \\\"note.html\\\" . }}\"",
            "  P \"The end.\""
        ]
    );
    // A page whose template is `{{ .Content }}` alone is its content file.
    let about = page(&site, "about");
    assert!(about.code.is_none());
    assert_eq!(outline(about), ["Main", "  Heading(1) \"About\"", "  P \"A plain page, with {{ braces }} as text.\""]);
    assert_eq!(page(&site, "docs").title, "Docs");
}

#[test]
fn an_askama_site_opens_with_its_pages_found_by_what_extends_and_what_is_used() {
    let (site, report, skipped) = open("askama-site");
    assert_eq!(skipped, Vec::new());
    assert_eq!((site.name.as_str(), site.lang.as_str()), ("askama-fixture", "en"));
    // The base, the parts, the macros and a template nothing uses are not pages: only templates that extend another.
    assert_eq!(slugs(&site), ["index", "about", "blog-post"]);
    assert_eq!(
        notes(&report),
        [
            "templates/blog/post.html: the route of \"templates/blog/post.html\" (a page name has no parts, so the route was flattened to \"blog-post\")"
        ]
    );
    // A page that is nothing but its blocks has no code, and its base is followed (the shared header and footer).
    let home = page(&site, "index");
    assert_eq!(home.title, "Home");
    assert!(home.code.is_none());
    assert_eq!(outline(home)[0], "Nav [Nav]");
    assert_eq!(outline(home).last().map(String::as_str), Some("  P \"Made by hand\""));
    // A page with a `let`, an `import`, a `match` and a `call` is code: the whole template, the marker where the
    // content block holds the markup; the base is followed around it, so what it draws is read once and not written
    // twice.
    let about = page(&site, "about");
    assert_eq!(
        about.code.as_ref().map(|c| c.source.as_str()),
        Some(
            "{% extends \"base.html\" %}\n{% import \"macros.html\" as m %}\n{% block title %}About{% endblock %}\n{% block content %}\n{% let year = 2026 %}\n{# webcraft:content #}\n{% endblock %}\n"
        )
    );
    assert_eq!(about.title, "About");
    assert_eq!(
        outline(about),
        [
            "Nav [Nav]",
            "  A { href: Page(\"index\") } \"Home\"",
            "  A { href: Page(\"about\") } \"About\"",
            "Main",
            "  Heading(1) \"About\"",
            "  island Jinja \"{% match year %}\\n  {% when 2026 %}<p>This year.</p>\\n  {% when _ %}<p>Another year.</p>\\n{% endmatch %}\"",
            "  P",
            "    island Jinja \"{% call m::badge(\\\"New\\\") %}\"",
            "Footer [Footer]",
            "  P \"Made by hand\""
        ]
    );
}

// ---- a project made on the spot ----

struct Scratch(PathBuf);

/// WebCraft's own base document and the one-line templates, which most of the tests below build on.
const BASEOF: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n<title>{{ .Title }}</title>\n<link rel=\"stylesheet\" href=\"style.css\">\n</head>\n<body>\n{{ block \"main\" . }}{{ end }}\n</body>\n</html>\n";
const ONE_LINE: &str = "{{ define \"main\" }}{{ .Content }}{{ end }}\n";
const BASE_HTML: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n<title>{% block title %}{% endblock %}</title>\n<link rel=\"stylesheet\" href=\"style.css\">\n</head>\n<body>\n{% block content %}{% endblock %}\n</body>\n</html>\n";

impl Scratch {
    fn new(name: &str) -> Scratch {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hugo-askama-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("makes the folder");
        Scratch(dir)
    }

    /// A Hugo site with WebCraft's base and one-line templates, and one page that is fine.
    fn hugo(name: &str) -> Scratch {
        let scratch = Scratch::new(name);
        scratch.file("hugo.toml", "title = \"Scratch\"\nlocale = \"de\"\n");
        scratch.file("layouts/_default/baseof.html", BASEOF);
        scratch.file("layouts/_default/single.html", ONE_LINE);
        scratch.file("layouts/index.html", ONE_LINE);
        scratch.file("content/ok.html", "+++\ntitle = \"Ok\"\n+++\n<p>Fine</p>\n");
        scratch
    }

    /// An askama crate with a base and one page that is fine.
    fn askama(name: &str) -> Scratch {
        let scratch = Scratch::new(name);
        scratch.file("Cargo.toml", "[package]\nname = \"scratch\"\n\n[dependencies]\naskama = \"0.14\"\n");
        scratch.file("templates/base.html", BASE_HTML);
        scratch.file(
            "templates/ok.html",
            "{% extends \"base.html\" %}\n{% block title %}Ok{% endblock %}\n{% block content %}\n<p>Fine</p>\n{% endblock %}\n",
        );
        scratch
    }

    fn file(&self, rel: &str, text: &str) {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folders");
        std::fs::write(path, text).expect("writes the file");
    }

    fn open(&self) -> Result<Opened, FolderError> {
        open_folder(&self.0, read_file)
    }

    fn opened(&self) -> Opened {
        self.open().expect("opens")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `body` as the content file `p.html` of a Hugo site (no front matter given means a title only): the page's outline,
/// the report, the site.
fn go(body: &str) -> (Vec<String>, ImportReport, Site) {
    let scratch = Scratch::hugo("go");
    scratch.file("content/p.html", &format!("+++\ntitle = \"P\"\n+++\n{body}"));
    let (site, report, _) = scratch.opened();
    (site.pages.iter().find(|p| p.slug == "p").map(outline).unwrap_or_default(), report, site)
}

/// `body` as the content block of the page `p.html` of an askama crate.
fn jinja(body: &str) -> (Vec<String>, ImportReport, Site) {
    let scratch = Scratch::askama("jinja");
    scratch.file(
        "templates/p.html",
        &format!("{{% extends \"base.html\" %}}\n{{% block title %}}P{{% endblock %}}\n{{% block content %}}\n{body}\n{{% endblock %}}\n"),
    );
    let (site, report, _) = scratch.opened();
    (site.pages.iter().find(|p| p.slug == "p").map(outline).unwrap_or_default(), report, site)
}

// ---- Go templates ----

#[test]
fn a_go_action_ends_at_its_closing_delimiter_outside_a_string() {
    let (lines, _, _) = go(
        "<p>{{ if gt 2 1 }}x{{ end }}</p>\n<p>{{ \"}}\" }}</p>\n<p>{{ `a}}b` }}</p>\n<p>{{ printf \"%c\" '}' }}</p>\n<p>{{ \"a\\\"}}\" | safeHTML }}</p>\n",
    );
    assert_eq!(
        lines,
        [
            "P",
            "  island Go template \"{{ if gt 2 1 }}x{{ end }}\"",
            // A string literal alone is that text.
            "P \"}}\"",
            "P \"a}}b\"",
            "P",
            "  island Go template \"{{ printf \\\"%c\\\" '}' }}\"",
            "P",
            "  island Go template \"{{ \\\"a\\\\\\\"}}\\\" | safeHTML }}\"",
        ]
    );
    // A character constant is a number, not text; a string with something that may be escaped stays code.
    let (lines, _, _) = go("<p>{{ 'a' }}</p>\n<p>{{ \"<b>\" }}</p>\n");
    assert_eq!(lines, ["P", "  island Go template \"{{ 'a' }}\"", "P", "  island Go template \"{{ \\\"<b>\\\" }}\""]);
    // A `>` in an action doesn't end the start tag, and the element is code as a whole.
    let (lines, _, _) = go("<a href=\"{{ \"x>\" }}\">go</a>\n<p {{ if gt 2 1 }}hidden{{ end }}>y</p>\n");
    assert_eq!(
        lines,
        ["island Go template \"<a href=\\\"{{ \\\"x>\\\" }}\\\">go</a>\"", "island Go template \"<p {{ if gt 2 1 }}hidden{{ end }}>y</p>\""]
    );
}

#[test]
fn go_comments_with_or_without_trim_markers_are_dropped_and_hold_anything() {
    let (lines, _, site) = go("<p>a{{/* it's \"}} */}}b</p>\n<p>c{{- /* x */ -}}d</p>\n");
    assert_eq!(lines, ["P \"ab\"", "P \"cd\""]);
    assert!(page(&site, "p").code.is_none());
    // A comment before the markup is dropped with it, not left behind as code.
    let (_, _, site) = go("{{/* only a comment */}}\n<p>x</p>\n");
    assert!(page(&site, "p").code.is_none());
}

#[test]
fn go_blocks_are_islands_whole_and_other_actions_are_islands_of_their_own() {
    let (lines, report, site) = go(
        "<h1>t</h1>\n{{ $x := 1 }}\n{{ range .Items }}<i>{{ . }}</i>{{ else }}<b>none</b>{{ end }}\n{{ with .A }}a{{ else with .B }}b{{ end }}\n{{ if .A }}a{{ else if .B }}b{{ else }}c{{ end }}\n{{ block \"x\" . }}d{{ end }}\n{{ template \"y\" . }}\n{{ .Content }}\n{{ partial \"z.html\" . }}\n",
    );
    assert_eq!(
        lines,
        [
            "Heading(1) \"t\"",
            "island Go template \"{{ $x := 1 }}\"",
            "island Go template \"{{ range .Items }}<i>{{ . }}</i>{{ else }}<b>none</b>{{ end }}\"",
            "island Go template \"{{ with .A }}a{{ else with .B }}b{{ end }}\"",
            "island Go template \"{{ if .A }}a{{ else if .B }}b{{ else }}c{{ end }}\"",
            "island Go template \"{{ block \\\"x\\\" . }}d{{ end }}\"",
            "island Go template \"{{ template \\\"y\\\" . }}\"",
            // Outside a layout `{{ .Content }}` and a partial are code.
            "island Go template \"{{ .Content }}\"",
            "island Go template \"{{ partial \\\"z.html\\\" . }}\"",
        ]
    );
    assert!(page(&site, "p").code.is_none(), "{:?}", notes(&report));
}

#[test]
fn a_go_block_whose_elements_do_not_balance_makes_the_smallest_element_around_it_code() {
    let (lines, report, _) =
        go("<section>\n{{ if .A }}<div class=\"a\">{{ else }}<div class=\"b\">{{ end }}\n<p>x</p></div>\n</section>\n<p>after</p>\n");
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.first().is_some_and(|l| l.starts_with("island Go template \"<section>")), "{lines:?}");
    assert_eq!(lines.get(1).map(String::as_str), Some("P \"after\""));
    assert!(has(&report, "a block leaves elements open that close after it"), "{:?}", notes(&report));
}

#[test]
fn go_text_that_holds_a_comparison_or_an_apostrophe_outside_an_action_is_text() {
    let (lines, _, _) = go("<p>it's 5 &lt; 6 {{ \"ok\" }}</p>\n");
    assert_eq!(lines, ["P \"it's 5 < 6 ok\""]);
}

// ---- Jinja ----

#[test]
fn jinja_whitespace_marks_comments_and_raw_blocks_are_read_as_askama_has_them() {
    let (lines, _, _) =
        jinja("<p>a{#- it's -#}b{{~ \"c\" ~}}d{{+ \"e\" +}}f</p>\n<div>{% raw %}<b>{{ x }}</b>{% endraw %}</div>\n<p>{%+ if a ~%}x{%~ endif +%}</p>");
    assert_eq!(lines, ["P \"abcdef\"", "Div \"{{ x }}\"", "P", "  island Jinja \"{%+ if a ~%}x{%~ endif +%}\""]);
}

#[test]
fn jinja_blocks_matches_macros_and_calls_are_islands_and_let_is_one_tag() {
    let (lines, report, site) = jinja(
        "<h1>t</h1>\n{% for a in b %}<i>{{ a }}</i>{% else %}<b>none</b>{% endfor %}\n{% match x %}{% when Some with (y) %}<i>{{ y }}</i>{% when None %}none{% endmatch %}\n{% call m(1) %}\n{% foo %}{% bar %}{% endfoo %}\n{% include \"a.html\" %}\n{% if a == 'b' %}c{% elif d %}e{% else %}f{% endif %}\n",
    );
    assert_eq!(
        lines,
        [
            "Heading(1) \"t\"",
            "island Jinja \"{% for a in b %}<i>{{ a }}</i>{% else %}<b>none</b>{% endfor %}\"",
            "island Jinja \"{% match x %}{% when Some with (y) %}<i>{{ y }}</i>{% when None %}none{% endmatch %}\"",
            // askama's `call` is a single tag; Jinja's has an `endcall`, and is a block when one comes.
            "island Jinja \"{% call m(1) %}\"",
            "island Jinja \"{% foo %}{% bar %}{% endfoo %}\"",
            // An include of a file that isn't there is code.
            "island Jinja \"{% include \\\"a.html\\\" %}\"",
            "island Jinja \"{% if a == 'b' %}c{% elif d %}e{% else %}f{% endif %}\"",
        ]
    );
    assert!(page(&site, "p").code.is_none(), "{:?}", notes(&report));
    // `let` sets something and outputs nothing: before the markup it is the page's code, between pieces an island.
    let (lines, _, site) = jinja("{% let a = 1 %}\n<h1>t</h1>\n{% let b = 2 %}\n<p>u</p>");
    assert_eq!(lines, ["Heading(1) \"t\"", "island Jinja \"{% let b = 2 %}\"", "P \"u\""]);
    let code = page(&site, "p").code.as_ref().expect("code");
    assert!(code.source.contains("{% let a = 1 %}\n{# webcraft:content #}\n{% endblock %}"), "{}", code.source);
}

#[test]
fn a_jinja_page_with_only_its_blocks_has_no_code_and_a_title_that_holds_markup_is_code() {
    let (_, _, site) = jinja("<p>x</p>");
    assert!(page(&site, "p").code.is_none());
    assert_eq!(page(&site, "p").title, "P");
    let scratch = Scratch::askama("title-code");
    scratch.file(
        "templates/p.html",
        "{% extends \"base.html\" %}\n{% block title %}{{ name }}{% endblock %}\n{% block content %}<p>x</p>{% endblock %}\n",
    );
    let (site, ..) = scratch.opened();
    // The title block holds code, so it is kept as code and the page has no title of its own.
    let code = page(&site, "p").code.as_ref().expect("code");
    assert!(code.source.contains("{% block title %}{{ name }}{% endblock %}"), "{}", code.source);
    assert_ne!(page(&site, "p").title, "P");
}

#[test]
fn a_jinja_template_with_a_title_that_has_entities_gives_its_text() {
    let scratch = Scratch::askama("title-entities");
    scratch.file(
        "templates/p.html",
        "{% extends \"base.html\" %}\n{% block title %}A &quot;q&quot; &amp; &#123;&#123;x&#125;&#125;{% endblock %}\n{% block content %}<p>x</p>{% endblock %}\n",
    );
    let (site, ..) = scratch.opened();
    assert_eq!(page(&site, "p").title, "A \"q\" & {{x}}");
}

// ---- front matter ----

#[test]
fn hugo_front_matter_in_toml_or_yaml_gives_a_title_and_a_layout_and_says_what_else_it_dropped() {
    let scratch = Scratch::hugo("front");
    scratch.file(
        "content/toml.html",
        "+++\ntitle = 'It'\ntitle = \"Twice\"\ndraft = true\ntags = [\n  \"a\",\n  \"b\"\n]\nbio = \"\"\"\ntitle = \"inside\"\n\"\"\"\n[params]\ntitle = \"in a table\"\n+++\n<p>x</p>\n",
    );
    scratch.file("content/yaml.html", "---\ntitle: \"Y\"\nweight: 3\n---\n<p>y</p>\n");
    scratch.file("content/quoted.html", "+++\ntitle = \"Q \\\"x\\\" \\\\ \\u00e9\" # a comment\nlayout = missing\n+++\n<p>q</p>\n");
    let (site, report, _) = scratch.opened();
    assert_eq!(page(&site, "yaml").title, "Y");
    assert_eq!(page(&site, "quoted").title, "Q \"x\" \\ é");
    // The first title wins, a key given twice is said, nothing inside a multi-line string or a table is a key.
    let toml = page(&site, "toml");
    assert_eq!(toml.title, "It");
    for what in ["\"draft\"", "\"tags\"", "\"bio\"", "\"title\" it is given twice", "[params]", "\"weight\"", "\"layout\" it isn't a quoted string"] {
        assert!(has(&report, what), "{what}: {:?}", notes(&report));
    }
    assert!(!has(&report, "in a table") && !has(&report, "inside"), "{:?}", notes(&report));
}

#[test]
fn a_front_matter_that_never_closes_skips_the_file() {
    for (text, why) in [("+++\ntitle = \"x\"\n<p>y</p>\n", "no closing `+++`"), ("---\ntitle: x\n<p>y</p>\n", "no closing `---`")] {
        let scratch = Scratch::hugo("front-open");
        scratch.file("content/p.html", text);
        let (site, report, _) = scratch.opened();
        assert_eq!(slugs(&site), ["ok"]);
        assert!(has(&report, why) && has(&report, "it was skipped"), "{:?}", notes(&report));
    }
}

// ---- refusals ----

#[test]
fn a_go_action_that_never_closes_a_string_that_never_ends_and_blocks_out_of_order_skip_the_file() {
    for (text, why) in [
        ("<p>{{ .A </p>", "is never closed"),
        ("<p>{{ \"}}\" </p>", "is never closed"),
        ("<p>{{ \"a\nb\" }}</p>", "never ends on its line"),
        ("<p>{{ \"a\\\nb\" }}</p>", "never ends on its line"),
        ("<p>{{ `}} </p>", "never ends on its line"),
        ("<p>{{ '}} </p>", "never ends on its line"),
        ("<p>{{/* }} </p>", "comment (at byte"),
        ("<p>{{/* c */ x }}</p>", "is followed by more than"),
        ("{{ end }}<p>x</p>", "an `{{ end }}` has no block to close"),
        ("{{ else }}<p>x</p>", "an `{{ else }}` stands outside a block"),
        ("<p>x</p>{{ if .A }}", "an `{{ if }}` is never closed"),
        ("<p>x</p>{{ range .A }}{{ if .B }}{{ end }}", "an `{{ range }}` is never closed"),
        ("<p>x</p><{{ .Tag }}>", "a tag name holds template code"),
        ("<p {{ if .A }}x>y</p>{{ end }}", "ends outside the tag"),
        ("<!-- {{ if .A }} --><p>x</p>{{ end }}", "starts at byte"),
    ] {
        let (_, report, site) = go(text);
        assert_eq!(slugs(&site), ["ok"], "{text}");
        assert!(has(&report, why), "{text}: {:?}", notes(&report));
        assert!(has(&report, "it was skipped"), "{text}");
    }
}

#[test]
fn a_jinja_tag_that_never_closes_and_blocks_out_of_order_skip_the_file() {
    for (text, why) in [
        ("<p>{{ a </p>", "is never closed"),
        ("<p>{{ \"}}\" </p>", "is never closed"),
        ("<p>{% if \"%}\" %}x</p>", "{% endblock %} doesn't close the {% if %} it stands in"),
        ("<p>{# </p>", "comment is never closed"),
        ("{% endif %}<p>x</p>", "{% endif %} doesn't close the {% block %} it stands in"),
        ("{% match a %}x{% endif %}", "{% endif %} doesn't close the {% match %} it stands in"),
        ("<p>x</p>{% match a %}", "{% endblock %} doesn't close the {% match %} it stands in"),
        ("{% endmatch %}<p>x</p>", "{% endmatch %} doesn't close the {% block %} it stands in"),
        ("{% raw %}<p>x</p>", "{% raw %} is never closed"),
        ("<p>x</p><{{ tag }}>", "a tag name holds template code"),
    ] {
        let (_, report, site) = jinja(text);
        assert_eq!(slugs(&site), ["ok"], "{text}");
        assert!(has(&report, why), "{text}: {:?}", notes(&report));
        assert!(has(&report, "it was skipped"), "{text}");
    }
}

#[test]
fn nesting_too_deep_in_blocks_or_elements_skips_the_file_in_each_dialect() {
    let (_, report, site) = go(&"{{if}}".repeat(20_000));
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "blocks nest more than 256 deep"), "{:?}", notes(&report));
    let (_, report, site) = go(&"<a>".repeat(20_000));
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "nests more than 256 elements and blocks deep"), "{:?}", notes(&report));
    let (_, report, site) = go(&format!("{}{}", "<a>{{if .A}}".repeat(200), "{{end}}</a>".repeat(200)));
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "nests more than 256"), "{:?}", notes(&report));
    let (_, report, site) = jinja(&"{%match%}".repeat(14_000));
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "blocks nest more than 256 deep"), "{:?}", notes(&report));
    let (_, report, site) = jinja(&"<a>".repeat(20_000));
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "nests more than 256 elements and blocks deep"), "{:?}", notes(&report));
}

#[test]
fn a_file_over_the_size_read_is_skipped_and_one_over_the_project_cap_is_not_opened_in_each_kind_of_site() {
    let scratch = Scratch::hugo("big");
    scratch.file("content/big.html", &format!("+++\n+++\n<p>{}</p>", "a".repeat(200 * 1024)));
    scratch.file("content/huge.html", &format!("+++\n+++\n<p>{}</p>", "a".repeat(2 * 1024 * 1024)));
    let (site, report, skipped) = scratch.opened();
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "it is over 128 KiB"), "{:?}", notes(&report));
    assert!(skipped.iter().any(|s| s.name == "content/huge.html" && s.why == Skip::FileTooBig), "{skipped:?}");
    let scratch = Scratch::askama("big");
    scratch
        .file("templates/big.html", &format!("{{% extends \"base.html\" %}}{{% block content %}}<p>{}</p>{{% endblock %}}", "a".repeat(200 * 1024)));
    scratch.file(
        "templates/huge.html",
        &format!("{{% extends \"base.html\" %}}{{% block content %}}<p>{}</p>{{% endblock %}}", "a".repeat(2 * 1024 * 1024)),
    );
    let (site, report, skipped) = scratch.opened();
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "it is over 128 KiB"), "{:?}", notes(&report));
    assert!(skipped.iter().any(|s| s.name == "templates/huge.html" && s.why == Skip::FileTooBig), "{skipped:?}");
}

#[test]
fn more_pages_than_the_cap_are_not_read_in_each_kind_of_site() {
    let scratch = Scratch::hugo("many");
    for i in 0..502 {
        scratch.file(&format!("content/p{i:03}.html"), "+++\n+++\n<p>x</p>");
    }
    let (site, _, skipped) = scratch.opened();
    assert_eq!(site.pages.len(), 500);
    assert!(skipped.iter().any(|s| s.why == Skip::TooManyPages), "{:?}", skipped.len());
    let scratch = Scratch::askama("many");
    for i in 0..502 {
        scratch.file(&format!("templates/p{i:03}.html"), "{% extends \"base.html\" %}{% block content %}<p>x</p>{% endblock %}");
    }
    let (site, _, skipped) = scratch.opened();
    assert_eq!(site.pages.len(), 500);
    assert!(skipped.iter().any(|s| s.why == Skip::TooManyPages), "{:?}", skipped.len());
}

#[test]
fn names_that_stand_for_many_pages_and_other_content_formats_are_said() {
    let scratch = Scratch::hugo("names");
    scratch.file("content/{{ slug }}.html", "<p>x</p>");
    scratch.file("content/a.md", "# a");
    scratch.file("content/b.markdown", "# b");
    scratch.file("content/c.adoc", "= c");
    scratch.file("content/d.org", "* d");
    scratch.file("content/[id].html", "<p>x</p>");
    scratch.file("content/.hidden/x.html", "<p>x</p>");
    scratch.file("content/node_modules/m/x.html", "<p>x</p>");
    let (site, report, _) = scratch.opened();
    assert_eq!(slugs(&site), ["ok"]);
    let said = notes(&report);
    assert!(said.iter().any(|n| n.contains("its name holds template code")), "{said:?}");
    // Each kind once.
    assert_eq!(said.iter().filter(|n| n.contains("Markdown")).count(), 1, "{said:?}");
    for kind in ["AsciiDoc", "Org mode", "dynamic route"] {
        assert!(said.iter().any(|n| n.contains(kind)), "{kind}: {said:?}");
    }
    let scratch = Scratch::askama("names");
    scratch.file("templates/a.jinja", "{% extends \"base.html\" %}");
    scratch.file("templates/b.txt", "text");
    scratch.file("templates/c.xml", "<a/>");
    scratch.file("templates/Bad Name.html", "{% extends \"base.html\" %}{% block content %}x{% endblock %}");
    let (site, report, _) = scratch.opened();
    assert_eq!(slugs(&site), ["ok"]);
    let said = notes(&report);
    assert!(said.iter().any(|n| n.contains("Jinja (`.jinja`)")), "{said:?}");
    assert_eq!(said.iter().filter(|n| n.contains("templates that aren't HTML")).count(), 1, "{said:?}");
}

#[test]
fn a_jinja_call_with_an_end_tag_is_a_block() {
    let (lines, ..) = jinja("<p>a</p>\n{% call n() %}x{% endcall %}\n<p>b</p>");
    assert_eq!(lines, ["P \"a\"", "island Jinja \"{% call n() %}x{% endcall %}\"", "P \"b\""]);
}

// ---- Hugo's templates ----

/// A Hugo site (WebCraft's base and one-line templates) with `files` on top of them.
fn hugo_with(files: &[(&str, &str)]) -> (Site, ImportReport) {
    let scratch = Scratch::hugo("with");
    for (rel, text) in files {
        scratch.file(rel, text);
    }
    let (site, report, _) = scratch.opened();
    (site, report)
}

const BODY_BASE: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n<title>{{ .Title }}</title>\n<link rel=\"stylesheet\" href=\"/style.css\">\n</head>\n<body>\n{{ partial \"nav.html\" . }}\n{{ block \"main\" . }}{{ end }}\n{{ partial \"foot.html\" . }}\n</body>\n</html>\n";

#[test]
fn a_base_template_is_followed_with_its_partials_its_title_its_language_and_its_stylesheet_from_static() {
    let (site, report) = hugo_with(&[
        ("layouts/_default/baseof.html", BODY_BASE),
        ("layouts/partials/nav.html", "<nav>\n  <a href=\"p.html\">P</a>\n</nav>\n"),
        ("layouts/partials/foot.html", "<footer>\n  <p>Feet</p>\n</footer>\n"),
        ("static/style.css", "body { margin: 0 }\n"),
        ("content/p.html", "+++\ntitle = \"The P\"\n+++\n<main>\n  <p>Body</p>\n</main>\n"),
    ]);
    assert_eq!(site.lang, "en");
    let p = page(&site, "p");
    assert_eq!(p.title, "The P");
    assert!(p.code.is_none());
    assert_eq!(outline(p), ["Nav [Nav]", "  A { href: Page(\"p\") } \"P\"", "Main", "  P \"Body\"", "Footer [Foot]", "  P \"Feet\""]);
    // The stylesheet the base links is read from `static/`.
    assert!(has(&report, "`margin: 0` on the page body"), "{:?}", notes(&report));
}

#[test]
fn a_base_template_that_cannot_be_followed_leaves_the_page_its_own_markup_and_the_report_says_why() {
    for (base, why) in [
        // A partial that holds code.
        (BODY_BASE.to_owned(), "they can't be followed (something they hold is code"),
        // Two places for the page's content.
        (BODY_BASE.replace("{{ partial \"foot.html\" . }}", "{{ block \"main\" . }}{{ end }}"), "has 2 places for the page's content, not one"),
        // A title that is more than the page's.
        (BODY_BASE.replace("{{ .Title }}", "{{ .Title }} | {{ .Site.Title }}"), "its <title> holds more than the page's title"),
        // A head that holds a script.
        (BODY_BASE.replace("</head>", "<script src=\"a.js\"></script>\n</head>"), "its head holds code or an element that isn't read"),
        // A block with a default of its own.
        (
            BODY_BASE.replace("{{ block \"main\" . }}{{ end }}", "{{ block \"main\" . }}<p>x</p>{{ end }}"),
            "has 0 places for the page's content, not one",
        ),
        // Something besides the document.
        (format!("{{{{ define \"x\" }}}}y{{{{ end }}}}\n{BODY_BASE}"), "its markup isn't `<html>`"),
        // A language that is code.
        (BODY_BASE.replace("lang=\"en\"", "lang=\"{{ .Site.Language }}\""), "isn't a whole document"),
    ] {
        let (site, report) = hugo_with(&[
            ("layouts/_default/baseof.html", &base),
            ("layouts/partials/nav.html", "{{ range .Items }}<a>x</a>{{ end }}\n"),
            ("layouts/partials/foot.html", "<footer>Feet</footer>\n"),
            ("content/p.html", "+++\ntitle = \"The P\"\n+++\n<main>\n  <p>Body</p>\n</main>\n"),
        ]);
        let p = page(&site, "p");
        assert_eq!(outline(p), ["Main", "  P \"Body\""], "{why}");
        assert!(has(&report, why), "{why}: {:?}", notes(&report));
    }
}

#[test]
fn a_page_with_no_base_template_is_its_own_markup_and_the_language_comes_from_the_config() {
    let scratch = Scratch::hugo("no-base");
    std::fs::remove_file(scratch.0.join("layouts/_default/baseof.html")).expect("removes");
    let (site, report, _) = scratch.opened();
    assert_eq!(slugs(&site), ["ok"]);
    assert_eq!(site.lang, "de");
    assert!(has(&report, "there is no file for \"baseof\""), "{:?}", notes(&report));
}

#[test]
fn the_language_is_the_locale_or_the_deprecated_language_code_of_the_config_when_the_base_has_none() {
    for config in ["locale = \"it\"\n", "languageCode = \"it\"\n", "locale: it\n"] {
        let scratch = Scratch::hugo("lang");
        scratch.file("hugo.toml", config);
        scratch.file("layouts/_default/baseof.html", &BASEOF.replace(" lang=\"en\"", ""));
        let (site, ..) = scratch.opened();
        assert_eq!(site.lang, "it", "{config}");
    }
    // The base's own language wins.
    let scratch = Scratch::hugo("lang-base");
    scratch.file("hugo.toml", "locale = \"it\"\n");
    let (site, ..) = scratch.opened();
    assert_eq!(site.lang, "en");
    // A table's keys are not the site's.
    let scratch = Scratch::hugo("lang-table");
    scratch.file("hugo.toml", "[params]\nlocale = \"it\"\ntitle = \"in a table\"\n");
    scratch.file("layouts/_default/baseof.html", &BASEOF.replace(" lang=\"en\"", ""));
    let (site, ..) = scratch.opened();
    assert_ne!(site.lang, "it");
    assert_ne!(site.name, "in a table");
}

#[test]
fn a_page_with_a_layout_of_its_own_has_that_template_as_its_code_and_the_base_is_read_for_its_shell_only() {
    let (site, report) = hugo_with(&[
        ("layouts/_default/baseof.html", BODY_BASE),
        ("layouts/partials/nav.html", "<nav>Nav</nav>\n"),
        ("layouts/partials/foot.html", "<footer>Feet</footer>\n"),
        (
            "layouts/_default/big.html",
            "{{/* the page */}}\n{{ define \"main\" }}\n  {{ $n := 3 }}\n  <p>Count {{ $n }}</p>\n  <h1>Big</h1>\n{{ end }}\n{{ define \"extra\" }}x{{ end }}\n",
        ),
        ("content/p.html", "+++\ntitle = \"The P\"\nlayout = \"big\"\n+++\n"),
    ]);
    let p = page(&site, "p");
    assert_eq!(p.title, "The P");
    // The whole template, the marker where `main` holds the markup; the base is followed around the template, as it is
    // around every page, so the shared parts are read once and export draws them from the base.
    assert_eq!(
        p.code.as_ref().map(|c| c.source.as_str()),
        Some("{{/* the page */}}\n{{ define \"main\" }}\n  {{/* webcraft:content */}}\n{{ end }}\n{{ define \"extra\" }}x{{ end }}\n")
    );
    assert_eq!(
        outline(p),
        [
            "Nav [Nav] \"Nav\"",
            "island Go template \"{{ $n := 3 }}\"",
            "island Go template \"<p>Count {{ $n }}</p>\"",
            "Heading(1) \"Big\"",
            "Footer [Foot] \"Feet\""
        ]
    );
    assert!(notes(&report).iter().all(|n| !n.contains("template")), "{:?}", notes(&report));
}

#[test]
fn a_template_that_wraps_the_content_once_is_followed_around_a_body_and_one_that_holds_code_keeps_the_template_and_not_the_body() {
    let (site, report) = hugo_with(&[
        ("layouts/_default/single.html", "{{ define \"main\" }}\n<article>\n  <h2>Wrapped</h2>\n  {{ .Content }}\n</article>\n{{ end }}\n"),
        (
            "layouts/_default/loop.html",
            "{{ define \"main\" }}\n<ul>\n  {{ range .Items }}<li>{{ . }}</li>{{ end }}\n</ul>\n{{ .Content }}\n{{ end }}\n",
        ),
        ("content/wrapped.html", "+++\ntitle = \"W\"\n+++\n<p>Body</p>\n"),
        ("content/loop.html", "+++\ntitle = \"L\"\nlayout = \"loop\"\n+++\n<p>Lost</p>\n"),
        ("content/empty.html", "+++\ntitle = \"E\"\n+++\n"),
    ]);
    // A plain wrapper is the page's markup around its body: no code.
    assert_eq!(outline(page(&site, "wrapped")), ["Article", "  Heading(2) \"Wrapped\"", "  P \"Body\""]);
    assert!(page(&site, "wrapped").code.is_none());
    // A wrapper with nothing to wrap is the page's code, with the `.Content` it holds.
    let empty = page(&site, "empty");
    assert!(empty.code.as_ref().is_some_and(|c| c.source.contains("{{/* webcraft:content */}}")));
    assert_eq!(outline(empty)[0], "Article");
    // A template that holds code and a body: the template stays, as one piece of code, and the body is said to be left out.
    let looped = page(&site, "loop");
    assert!(looped.code.is_none());
    assert_eq!(outline(looped), ["island Go template \"<ul>\\n  {{ range .Items }}<li>{{ . }}</li>{{ end }}\\n</ul>\\n{{ .Content }}\""]);
    assert!(has(&report, "it has a body and a template of its own that holds code"), "{:?}", notes(&report));
    assert!(has(&report, "the body is not kept"), "{:?}", notes(&report));
}

#[test]
fn a_template_that_is_missing_or_unreadable_or_has_no_main_is_said_and_the_page_is_its_content() {
    for (files, why) in [
        (vec![("content/p.html", "+++\nlayout = \"nope\"\n+++\n<p>x</p>")], "there is no file \"layouts/_default/nope.html\""),
        (vec![("content/p.html", "+++\nlayout = \"../../x\"\n+++\n<p>x</p>"), ("layouts/_default/x.html", "")], "isn't a file of `layouts/`"),
        (vec![("layouts/_default/single.html", "<p>no define</p>")], "has no `{{ define \"main\" }}`"),
        (vec![("layouts/_default/single.html", "{{ define \"main\" }}{{ if .A }}{{ end }}")], "can't be read as a template"),
        (vec![("layouts/_default/single.html", "{{ define \"main\" }}{{ .Content }}{{ end }}{{ end }}")], "can't be read as a template"),
    ] {
        let (site, report) = hugo_with(&files);
        let p = site.pages.iter().find(|p| p.slug == "p").unwrap_or_else(|| page(&site, "ok"));
        assert!(p.code.is_none(), "{why}");
        assert!(has(&report, why), "{why}: {:?}", notes(&report));
    }
}

#[test]
fn the_home_page_is_shown_with_its_own_index_template_and_a_page_in_a_folder_may_have_a_section_template_that_is_said() {
    let (site, report) = hugo_with(&[
        ("layouts/index.html", "{{ define \"main\" }}<h1>Home</h1>{{ end }}\n"),
        ("content/_index.html", "+++\ntitle = \"Home\"\n+++\n"),
        ("layouts/blog/single.html", "{{ define \"main\" }}<p>section</p>{{ end }}\n"),
        ("content/blog/entry.html", "+++\ntitle = \"Entry\"\n+++\n<p>e</p>\n"),
    ]);
    assert!(page(&site, "index").code.is_some());
    assert_eq!(outline(page(&site, "index")), ["Heading(1) \"Home\""]);
    assert_eq!(outline(page(&site, "blog-entry")), ["P \"e\""]);
    assert!(has(&report, "templates of a section aren't looked for"), "{:?}", notes(&report));
}

#[test]
fn a_partial_is_followed_only_where_a_layout_draws_it() {
    let scratch = Scratch::hugo("partial");
    scratch.file("layouts/partials/x.html", "<p>X</p>\n");
    scratch.file("layouts/_default/loose.html", "{{ define \"main\" }}{{ partial \"x.html\" . }}<p>after</p>{{ end }}\n");
    scratch.file("content/p.html", "+++\nlayout = \"loose\"\n+++\n");
    let (site, ..) = scratch.opened();
    assert_eq!(outline(page(&site, "p")), ["island Go template \"{{ partial \\\"x.html\\\" . }}\"", "P \"after\""]);
    // A partial that names a file outside `layouts/partials`, or draws another partial, is not followed out of place.
    let (site, report) = hugo_with(&[
        ("layouts/_default/baseof.html", &BODY_BASE.replace("{{ partial \"nav.html\" . }}", "{{ partial \"../x.html\" . }}")),
        ("layouts/partials/foot.html", "<footer>Feet</footer>\n"),
        ("layouts/x.html", "<p>outside</p>\n"),
        ("content/p.html", "+++\n+++\n<p>Body</p>\n"),
    ]);
    assert_eq!(outline(page(&site, "p")), ["P \"Body\""]);
    assert!(has(&report, "they can't be followed"), "{:?}", notes(&report));
}

#[test]
fn a_hugo_config_that_moves_files_or_is_json_is_said() {
    let scratch = Scratch::hugo("config");
    scratch.file("hugo.toml", "title = \"S\"\ncontentDir = \"pages\"\ntheme = \"t\"\n");
    let (_, report, _) = scratch.opened();
    assert!(has(&report, "name other folders"), "{:?}", notes(&report));
    let scratch = Scratch::hugo("config-json");
    std::fs::remove_file(scratch.0.join("hugo.toml")).expect("removes");
    scratch.file("hugo.json", "{\"title\": \"S\"}");
    let (site, report, _) = scratch.opened();
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "JSON config isn't read"), "{:?}", notes(&report));
}

// ---- finding a site ----

#[test]
fn a_hugo_site_is_a_config_beside_a_content_or_layouts_folder_and_only_then() {
    for config in ["hugo.toml", "hugo.yaml", "hugo.json", "config.toml"] {
        let scratch = Scratch::new("hugo-config");
        scratch.file(config, "");
        scratch.file("layouts/_default/single.html", ONE_LINE);
        scratch.file("content/p.html", "+++\n+++\n<p>x</p>");
        assert_eq!(slugs(&scratch.opened().0), ["p"], "{config}");
    }
    // A config and no folder is no site.
    let scratch = Scratch::new("hugo-none");
    scratch.file("hugo.toml", "title = \"x\"\n");
    scratch.file("index.html", "<p>x</p>");
    let (site, ..) = scratch.opened();
    assert_eq!(slugs(&site), ["index"]);
    // A Hugo project whose folders hold no page is an error of its own.
    let scratch = Scratch::new("hugo-empty");
    scratch.file("hugo.toml", "");
    scratch.file("layouts/x.html", "");
    assert!(matches!(scratch.open(), Err(FolderError::NoProjectPages)));
    // A Zola site has a `config.toml` beside `content/` too, with `templates/` and no `layouts/`: it opens as Zola,
    // which reads `p.md` (Hugo would skip it as Markdown).
    let scratch = Scratch::new("zola");
    scratch.file("config.toml", "base_url = \"/\"\n");
    scratch.file("templates/page.html", ZOLA_PAGE);
    scratch.file("content/p.md", "+++\n+++\n");
    assert_eq!(slugs(&scratch.opened().0), ["p"]);
}

/// A Zola base template as WebCraft writes it (Tera's blocks end with their names) and a page that extends it.
const ZOLA_BASE: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n<title>{% block title %}{% endblock title %}</title>\n<link rel=\"stylesheet\" href=\"/style.css\">\n</head>\n<body>\n{% block content %}{% endblock content %}\n</body>\n</html>\n";
const ZOLA_PAGE: &str =
    "{% extends \"base.html\" %}\n{% block title %}Page{% endblock title %}\n{% block content %}\n<p>Page</p>\n{% endblock content %}\n";

#[test]
fn a_zola_site_reads_its_pages_from_content_and_says_what_it_leaves() {
    let scratch = Scratch::new("zola-pages");
    scratch.file("config.toml", "base_url = \"/\"\ntitle = \"Scratch Site\"\n");
    scratch.file("static/style.css", "body { margin: 0 }\n");
    scratch.file("templates/base.html", ZOLA_BASE);
    scratch.file("templates/page.html", ZOLA_PAGE);
    scratch.file(
        "templates/index.html",
        "{% extends \"base.html\" %}\n{% block title %}Home{% endblock title %}\n{% block content %}\n<main>\
         <a href=\"/about/\">About</a> <a href=\"/#top\">Top</a> <a href=\"/about/?a=1#b\">Deep</a> <a href=\"/notes/\">Notes</a>\
         <a href=\"//cdn.example/x\">Cdn</a> <a href=\"https://example.com/\">Out</a> <a href=\"mail.html\">Mail</a>\
         <img src=\"/hero.png\" alt=\"\"></main>\n{% endblock content %}\n",
    );
    scratch.file("content/_index.md", "+++\ntitle = \"Welcome\"\n+++\n");
    scratch.file("content/about.md", "+++\ntitle = \"About us\"\n+++\n");
    scratch.file("content/blog/_index.md", "+++\n+++\n");
    scratch.file("content/draft.md", "+++\ntitle = \"Draft\"\ndate = 2026-01-01\n+++\n");
    scratch.file("content/old.md", "No front matter.\n");
    scratch.file("content/team/index.md", "+++\ntitle = \"Team\"\n+++\nSome *Markdown*.\n");
    scratch.file("content/team/photo.png", "not a picture");
    let (site, report, skipped) = scratch.opened();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(site.name, "Scratch Site");
    assert_eq!(slugs(&site), ["index", "about", "draft", "team"]);
    assert_eq!(page(&site, "index").title, "Welcome", "the content file's title");
    assert_eq!(page(&site, "about").title, "About us");
    assert_eq!(outline(page(&site, "about")), ["P \"Page\""], "the default template, `page.html`");
    for said in [
        "the file \"content/blog/_index.md\" (its template \"section.html\" isn't a file of `templates/`",
        "the file \"content/old.md\" (it has no front matter between two lines `+++`",
        "the front matter \"date\"",
        "the Markdown text of \"content/team/index.md\" (Markdown isn't read",
        "the 1 files of `content/` that aren't Markdown, the first is \"content/team/photo.png\"",
    ] {
        assert!(notes(&report).iter().any(|n| n.contains(said)), "{said}: {:#?}", notes(&report));
    }
    // The addresses come back as the site holds them, and the stylesheet the base links is read.
    let files = webcraft_export::targets::export_target(&site, webcraft_export::targets::Target::Html).expect("exports");
    let index = files.iter().find(|f| f.path == "index.html").map(|f| f.contents.clone()).unwrap_or_default();
    for address in [
        "href=\"about.html\"",
        "href=\"index.html#top\"",
        "href=\"about.html?a=1#b\"",
        "href=\"notes/\"",
        "href=\"//cdn.example/x\"",
        "href=\"https://example.com/\"",
        "href=\"mail.html\"",
        "src=\"hero.png\"",
    ] {
        assert!(index.contains(address), "{address}: {index}");
    }
    assert!(has(&report, "`margin: 0` on the page body"), "{:?}", notes(&report));
}

#[test]
fn a_zola_content_file_whose_template_leaves_the_templates_folder_is_skipped() {
    let scratch = Scratch::new("zola-escape");
    scratch.file("config.toml", "");
    scratch.file("templates/page.html", ZOLA_PAGE);
    scratch.file("secret.html", "<p>Secret</p>");
    scratch.file("content/a.md", "+++\ntemplate = \"../secret.html\"\n+++\n");
    scratch.file("content/b.md", "+++\n+++\n");
    let (site, report, _) = scratch.opened();
    assert_eq!(slugs(&site), ["b"]);
    assert!(has(&report, "its template \"../secret.html\" isn't a file of `templates/`"), "{:#?}", notes(&report));
}

#[test]
fn an_askama_crate_is_a_cargo_toml_that_names_askama_beside_its_templates() {
    let page = "{% extends \"base.html\" %}{% block content %}<p>x</p>{% endblock %}";
    for manifest in [
        "[package]\nname = \"a\"\n[dependencies]\naskama = \"0.14\"\n",
        "[dependencies]\naskama = { version = \"0.14\", features = [\"serde_json\"] }\n",
        "[dependencies]\naskama.workspace = true\n",
        "[dependencies.askama]\nversion = \"0.14\"\n",
    ] {
        let scratch = Scratch::new("askama-manifest");
        scratch.file("Cargo.toml", manifest);
        scratch.file("templates/base.html", BASE_HTML);
        scratch.file("templates/p.html", page);
        assert_eq!(slugs(&scratch.opened().0), ["p"], "{manifest}");
    }
    // Named elsewhere, in a comment, or not at all: not a crate of templates.
    for manifest in [
        "[dev-dependencies]\naskama = \"0.14\"\n",
        "[dependencies]\nserde = \"1\"\n# askama = \"0.14\"\n",
        "[dependencies]\naskama_derive = \"0.14\"\n",
    ] {
        let scratch = Scratch::new("askama-not");
        scratch.file("Cargo.toml", manifest);
        scratch.file("templates/base.html", BASE_HTML);
        scratch.file("templates/p.html", page);
        assert!(matches!(scratch.open(), Err(FolderError::NoPages)), "{manifest}");
    }
    // The templates folder an `askama.toml` names; the first of several, said; one outside the project, said.
    let scratch = Scratch::askama("askama-dirs");
    scratch.file("askama.toml", "[general]\ndirs = [\"views\", \"more\"]\n");
    scratch.file("views/base.html", BASE_HTML);
    scratch.file("views/v.html", page);
    let (site, report, _) = scratch.opened();
    assert_eq!(slugs(&site), ["v"]);
    assert!(has(&report, "only the first folder, \"views\", is read"), "{:?}", notes(&report));
    let scratch = Scratch::askama("askama-dirs-bad");
    scratch.file("askama.toml", "dirs = [\"../outside\"]\n");
    let (site, report, _) = scratch.opened();
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "so `templates` is read instead"), "{:?}", notes(&report));
}

// ---- askama's templates ----

#[test]
fn askama_pages_are_the_templates_that_extend_another_and_that_nothing_extends_or_includes() {
    let scratch = Scratch::askama("pages");
    scratch.file("templates/mid.html", "{% extends \"base.html\" %}{% block content %}<div>{% block inner %}{% endblock %}</div>{% endblock %}");
    scratch.file("templates/leaf.html", "{% extends \"mid.html\" %}{% block inner %}<p>leaf</p>{% endblock %}");
    scratch.file("templates/embedded.html", "{% extends \"base.html\" %}{% block content %}<p>embedded</p>{% endblock %}");
    scratch.file("templates/host.html", "{% extends \"base.html\" %}{% block content %}{% include \"embedded.html\" %}{% endblock %}");
    scratch.file("templates/alone.html", "<p>a part, nothing uses it</p>");
    scratch.file("templates/dynamic.html", "{% extends layout %}{% block content %}<p>d</p>{% endblock %}");
    let (site, report, _) = scratch.opened();
    // `mid` is extended and `embedded` included, so neither is a page; `dynamic` names no file, so it is no page either,
    // and is said.
    assert_eq!(slugs(&site), ["host", "leaf", "ok"]);
    assert!(has(&report, "the `{% extends %}` it doesn't name its template in quotes"), "{:?}", notes(&report));
}

#[test]
fn an_askama_page_follows_its_base_and_the_parts_that_hold_no_code_and_says_when_it_cannot() {
    let base = "<!doctype html>\n<html lang=\"fr\">\n<head>\n<title>{% block title %}{% endblock %}</title>\n<link rel=\"stylesheet\" href=\"/style.css\">\n</head>\n<body>\n{% include \"parts/nav.html\" %}\n{% block content %}{% endblock %}\n</body>\n</html>\n";
    let scratch = Scratch::askama("follow");
    scratch.file("templates/base.html", base);
    scratch.file("templates/parts/nav.html", "<nav>\n  <a href=\"ok.html\">Ok</a>\n</nav>\n");
    scratch.file("static/style.css", "body { margin: 0 }\n");
    let (site, report, _) = scratch.opened();
    assert_eq!(site.lang, "fr");
    assert_eq!(outline(page(&site, "ok")), ["Nav [Nav]", "  A { href: Page(\"ok\") } \"Ok\"", "P \"Fine\""]);
    assert!(has(&report, "`margin: 0` on the page body"), "{:?}", notes(&report));
    // A part that holds code, a base that is not a whole document, a base that extends: each is said, and the page is its own.
    for (base, part, why) in [
        (base, "{% for a in b %}<a>x</a>{% endfor %}", "they can't be followed (something they hold is code"),
        (&base.replace("{% block title %}{% endblock %}", "{{ name }}"), "<nav>x</nav>", "its <title> holds more than the page's title"),
        ("{% extends \"root.html\" %}{% block content %}{% block content %}{% endblock %}{% endblock %}", "<nav>x</nav>", "isn't a whole document"),
        (
            &base.replace("{% block content %}{% endblock %}", "{% block content %}{% endblock %}{% block content %}{% endblock %}"),
            "<nav>x</nav>",
            "has 2 places",
        ),
    ] {
        let scratch = Scratch::askama("cannot");
        scratch.file("templates/base.html", base);
        scratch.file("templates/root.html", base);
        scratch.file("templates/parts/nav.html", part);
        let (site, report, _) = scratch.opened();
        assert_eq!(outline(page(&site, "ok")), ["P \"Fine\""], "{why}");
        assert!(has(&report, why), "{why}: {:?}", notes(&report));
    }
}

// ---- hostile files ----

/// Opens `text` as a page of each kind of site (Hugo: the body of a content file and the main of a template of a page's
/// own; askama: the content block of a page and the body of its base) and says how long it took.
fn timed(what: &str, go: &str, jinja: &str) -> Duration {
    let started = Instant::now();
    let hugo = Scratch::hugo("hostile");
    hugo.file("content/p.html", &format!("+++\n+++\n{go}"));
    hugo.file("content/q.html", "+++\nlayout = \"big\"\n+++\n");
    hugo.file("layouts/_default/big.html", &format!("{{{{ define \"main\" }}}}{go}{{{{ end }}}}"));
    let _ = hugo.opened();
    let askama = Scratch::askama("hostile");
    askama.file("templates/p.html", &format!("{{% extends \"base.html\" %}}{{% block content %}}{jinja}{{% endblock %}}"));
    askama.file("templates/base.html", &format!("<html><body>{jinja}{{% block content %}}{{% endblock %}}</body></html>"));
    let _ = askama.opened();
    let took = started.elapsed();
    eprintln!("{what}: {} bytes, both kinds of site in {took:?}", go.len().max(jinja.len()));
    took
}

#[test]
fn hostile_files_of_the_largest_size_open_or_are_refused_quickly() {
    let both = |text: &str| (text.to_owned(), text.to_owned());
    let cases: Vec<(&str, String, String)> = vec![
        ("40,000 {{ .a }}", "{{ .a }}".repeat(40_000), "{{ a }}".repeat(40_000)),
        ("24,000 {{.a}}", "{{.a}}".repeat(24_000), "{{a}}".repeat(24_000)),
        (
            "10,000 distinct actions that are no block",
            (0..10_000).map(|i| format!("{{{{ .x{i} }}}}")).collect(),
            (0..10_000).map(|i| format!("{{% x{i} %}}")).collect(),
        ),
        ("10,000 openers and one end", format!("{}{{{{ end }}}}", "{{ if }}".repeat(10_000)), format!("{}{{% endif %}}", "{% if %}".repeat(10_000))),
        ("24,000 unclosed elements", "<i>".repeat(40_000), "<i>".repeat(40_000)),
        ("10,000 unclosed paragraphs of text", "<p>text ".repeat(15_000), "<p>text ".repeat(15_000)),
        ("20,000 comments", "{{/**/}}".repeat(16_000), "{#c#}".repeat(24_000)),
        ("a string that never closes", format!("{{{{ \"{}", "a".repeat(120_000)), format!("{{{{ \"{}", "a".repeat(120_000))),
        ("a raw string that never closes", format!("{{{{ `{}", "a".repeat(120_000)), format!("{{% raw %}}{}", "a".repeat(120_000))),
        ("a comment that never closes", format!("{{{{/* {}", "a".repeat(120_000)), format!("{{# {}", "a".repeat(120_000))),
        ("a character constant that never closes", format!("{{{{ '{}", "a".repeat(120_000)), format!("{{% if '{}", "a".repeat(120_000))),
        ("20,000 raw blocks", both("{{ `a` }}{{ `b` }}{{ `c` }}").0.repeat(5_000), "{%raw%}{%endraw%}".repeat(7_000)),
        ("many blocks, each balanced", "{{ if .a }}<b>x</b>{{ end }}".repeat(4_000), "{% if a %}<b>x</b>{% endif %}".repeat(4_000)),
        ("many strings of braces", "{{ \"}}}}}}}}\" }}".repeat(8_000), "{{ \"}}}}}}}}\" }}".repeat(8_000)),
        ("many elements with actions in their tags", "<a href=\"{{ .x }}\">y</a>".repeat(5_000), "<a href=\"{{ x }}\">y</a>".repeat(5_000)),
        ("one start tag holding 24,000 actions", format!("<a {}>x</a>", "{{.a}}".repeat(24_000)), format!("<a {}>x</a>", "{{a}}".repeat(24_000))),
        ("many comments that hold actions", "<!-- {{.a}} -->".repeat(8_000), "<!-- {{a}} -->".repeat(8_000)),
        (
            "200 open blocks around many small elements",
            format!("{}{}{}", "{{if}}".repeat(200), "<i>x</i>".repeat(10_000), "{{end}}".repeat(200)),
            format!("{}{}{}", "{%if%}".repeat(200), "<i>x</i>".repeat(10_000), "{%endif%}".repeat(200)),
        ),
        (
            "200 open blocks around closing tags",
            format!("<b>{}{}{}</b>", "{{if}}".repeat(200), "</i>".repeat(10_000), "{{end}}".repeat(200)),
            format!("<b>{}{}{}</b>", "{%if%}".repeat(200), "</i>".repeat(10_000), "{%endif%}".repeat(200)),
        ),
        (
            "many else tags in one block",
            format!("{{{{if .a}}}}{}{{{{end}}}}", "{{else}}".repeat(12_000)),
            format!("{{%if a%}}{}{{%endif%}}", "{%else%}".repeat(12_000)),
        ),
        (
            "many whens in one match",
            "{{ range . }}{{ . }}{{ end }}".repeat(4_000),
            format!("{{% match a %}}{}{{% endmatch %}}", "{% when 1 %}x".repeat(9_000)),
        ),
        ("many defines and blocks at the top", "{{ define \"x\" }}{{ end }}".repeat(5_000), "{% macro m() %}{% endmacro %}".repeat(4_000)),
        ("many whitespace marks", "{{- .a -}}".repeat(12_000), "{{~ a ~}}{%+ if a ~%}{%~ endif +%}".repeat(3_000)),
        ("a long text with one tag per line", "<p>text</p>\n".repeat(10_000), "<p>text</p>\n".repeat(10_000)),
    ];
    for (what, go, jinja) in cases {
        let took = timed(what, &go, &jinja);
        // In release a file of this size takes well under a second; a debug build is many times slower.
        let limit = if cfg!(debug_assertions) { Duration::from_secs(20) } else { Duration::from_secs(1) };
        assert!(took < limit, "{what} took {took:?}");
    }
}

// ---- nothing panics ----

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn arbitrary_text_as_a_page_of_each_dialect_never_panics(
        text in proptest::collection::vec(
            prop_oneof![
                Just("{{".to_owned()), Just("}}".to_owned()), Just("{%".to_owned()), Just("%}".to_owned()), Just("{#".to_owned()),
                Just("#}".to_owned()), Just("{{/*".to_owned()), Just("*/}}".to_owned()), Just("{{-".to_owned()), Just("-}}".to_owned()),
                Just("if .a".to_owned()), Just("end".to_owned()), Just("else".to_owned()), Just("range .a".to_owned()),
                Just("with .a".to_owned()), Just("define \"main\"".to_owned()), Just("block \"main\" .".to_owned()),
                Just("partial \"a\" .".to_owned()), Just(".Content".to_owned()), Just(".Title".to_owned()), Just("`".to_owned()),
                Just("if a".to_owned()), Just("endif".to_owned()), Just("for x in y".to_owned()), Just("endfor".to_owned()),
                Just("match a".to_owned()), Just("when 1".to_owned()), Just("endmatch".to_owned()), Just("let a = 1".to_owned()),
                Just("macro m()".to_owned()), Just("endmacro".to_owned()), Just("call m()".to_owned()), Just("raw".to_owned()),
                Just("endraw".to_owned()), Just("block content".to_owned()), Just("block title".to_owned()), Just("endblock".to_owned()),
                Just("extends \"base.html\"".to_owned()), Just("include \"a.html\"".to_owned()), Just("<div>".to_owned()),
                Just("</div>".to_owned()), Just("<p class=\"".to_owned()), Just("\">".to_owned()), Just("\"".to_owned()),
                Just("'".to_owned()), Just("\n".to_owned()), Just("-".to_owned()), Just("~".to_owned()), Just("+".to_owned()),
                Just("<!--".to_owned()), Just("-->".to_owned()), Just("<script>".to_owned()), Just("</script>".to_owned()),
                Just("+++\n".to_owned()), Just("---\n".to_owned()), Just("layout = \"x\"\n".to_owned()), Just("<".to_owned()),
                "\\PC{0,6}",
            ],
            0..40,
        ),
    ) {
        let text: String = text.concat();
        let hugo = Scratch::hugo("prop-h");
        hugo.file("content/p.html", &text);
        hugo.file("content/q.html", "+++\nlayout = \"x\"\n+++\n");
        hugo.file("layouts/_default/x.html", &text);
        hugo.file("layouts/_default/baseof.html", &text);
        hugo.file("layouts/partials/a.html", &text);
        hugo.file("hugo.toml", &text);
        let _ = hugo.open();
        let askama = Scratch::askama("prop-a");
        askama.file("templates/p.html", &text);
        askama.file("templates/q.html", &format!("{{% extends \"base.html\" %}}{{% block title %}}{text}{{% endblock %}}{{% block content %}}{text}{{% endblock %}}"));
        askama.file("templates/base.html", &text);
        askama.file("templates/a.html", &text);
        askama.file("askama.toml", &text);
        let _ = askama.open();
    }
}
