//! Opening Eleventy and Jekyll sites from their source (WC-14e1): the hand-written projects under
//! `tests/projects/`, what each refusal and cap does, the hostile files, and that nothing panics on any text.
//!
//! The round trip of what WebCraft itself writes is in `project_roundtrip.rs`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use webcraft_import::{FolderError, ImportReport, Opened, Skip, open_folder};
use webcraft_model::{IslandSyntax, Site};

mod common;
use common::folders::*;

// ---- the fixture projects ----

#[test]
fn an_eleventy_site_opens_with_its_layouts_followed_and_its_code_kept() {
    let (site, report, skipped) = open("eleventy-site");
    assert_eq!(skipped, Vec::new());
    assert_eq!((site.name.as_str(), site.lang.as_str()), ("eleventy-site", "en"));
    // The Markdown file and the paginated page are said; the folder's `index` takes its name.
    assert_eq!(slugs(&site), ["index", "about", "blog", "blog-post", "legacy"]);
    // The stylesheet the layout links (from the top of the folder) was read.
    assert!(has(&report, "`margin: 0` on the page body"));
    assert_eq!(
        notes(&report),
        [
            "notes/readme.md: the Markdown file \"notes/readme.md\" (it has no front matter (a title or a layout), so it isn't read as a page; it was skipped)",
            "blog/post.njk: the route of \"blog/post.njk\" (a page name has no parts, so the route was flattened to \"blog-post\")",
            "about.njk: the front matter \"author\" (export writes its own front matter; it is not kept)",
            "about.njk: the permalink \"/somewhere-else/\" (export writes its own permalink; it is not kept)",
            "index.njk: the element <section> (a block leaves elements open that close after it, so it is kept as code as a whole)",
            "tags.njk: the file \"tags.njk\" (its front matter has `pagination`, so it stands for many pages; it was skipped)",
        ]
    );
    // A page that extends its layout keeps the `extends` and the blocks as its code; its markup is the content block.
    let home = page(&site, "index");
    assert_eq!(home.title, "Home");
    let code = home.code.as_ref().expect("code");
    assert_eq!(code.syntax, IslandSyntax::Nunjucks);
    assert_eq!(
        code.source,
        "{% extends \"layouts/base.njk\" %}\n{% block head %}{% endblock %}\n{% block content %}\n{# webcraft:content #}\n{% endblock %}\n"
    );
    assert_eq!(
        outline(home),
        [
            "Main [Home]",
            "  Heading(1) \"Eleventy fixture\"",
            "  Nav [Nav]",
            "    A { href: Page(\"index\") } \"Home\"",
            "  P \"Plain text\"",
            "  Ul [List]",
            "    island Nunjucks \"{% for item in [\\\"One\\\", \\\"Two\\\"] %}<li>{{ item }}</li>{% endfor %}\"",
            // Blocks whose divs don't balance: the smallest element around them is code as a whole.
            "  island Nunjucks \"<section class=\\\"pair\\\">\\n  {% if true %}<div class=\\\"a\\\">{% else %}<div class=\\\"b\\\">{% endif %}\\n    <p>Inside the pair</p>\\n  </div>\\n</section>\"",
            // A region in a start tag makes the element code; a filter makes `{{ }}` code.
            "  island Nunjucks \"<p class=\\\"{{ \\\"shout\\\" | upper }}\\\">Class from code</p>\"",
            "  P",
            "    island Nunjucks \"{{ \\\"loud\\\" | upper }}\"",
        ]
    );
    // A page in a layout in a layout: both are followed, the include in the outer one too; the page has no code.
    let about = page(&site, "about");
    assert_eq!(about.title, "About");
    assert!(about.code.is_none());
    assert_eq!(
        outline(about),
        [
            "Nav [Nav]",
            "  A { href: Page(\"index\") } \"Home\"",
            "Article [Post]",
            "  Heading(1) \"About\"",
            "  P \"A page in a layout in a layout.\"",
            // A raw block shows its inside as written.
            "  P \"{{ not code }} and {% not a tag %}\"",
        ]
    );
    // A Liquid page, and `blog/index.njk` is `blog`.
    assert_eq!(page(&site, "legacy").title, "Legacy");
    assert!(outline(page(&site, "legacy")).contains(&"  P \"A Liquid page\"".to_owned()));
    assert_eq!(page(&site, "blog").title, "Blog");
}

#[test]
fn a_jekyll_site_opens_with_its_layouts_followed_and_its_code_kept() {
    let (site, report, skipped) = open("jekyll-site");
    assert_eq!(skipped, Vec::new());
    assert_eq!((site.name.as_str(), site.lang.as_str()), ("Jekyll fixture", "en"));
    assert_eq!(slugs(&site), ["index", "about", "docs", "static"]);
    assert_eq!(
        notes(&report),
        [
            ": the collections (_posts) (collections aren't read; their files were skipped)",
            "about.html: the front matter \"author\" (export writes its own front matter; it is not kept)",
        ]
    );
    let home = page(&site, "index");
    assert!(home.code.is_none());
    assert_eq!(
        outline(home),
        [
            "Nav [Nav]",
            "  A { href: Page(\"index\") } \"Home\"",
            "Div [Wrap]",
            "  Heading(1) \"Jekyll fixture\"",
            "  island Liquid \"{% assign count = 3 %}\"",
            "  island Liquid \"<p>Count {{ count }}</p>\"",
            "  island Liquid \"{% capture shout %}loud{% endcapture %}\"",
            "  Ul [List]",
            "    island Liquid \"{% assign items = \\\"One,Two\\\" | split: \\\",\\\" %}\"",
            "    island Liquid \"{% for item in items %}<li>{{ item }}</li>{% endfor %}\"",
            "  island Liquid \"{% include note.html text=\\\"Noted\\\" %}\"",
            "  P \"{{ not code }}\"",
            "  island Liquid \"{% highlight ruby %}\\nputs \\\"hi\\\"\\n{% endhighlight %}\"",
            "  island Liquid \"<p class=\\\"{{ \\\"shout\\\" | upcase }}\\\">Class from code</p>\"",
        ]
    );
    // A page with no front matter is copied by Jekyll as it is: its braces are text.
    assert_eq!(outline(page(&site, "static")), ["P \"Copied as it is: {{ not code }}\""]);
    assert_eq!(outline(page(&site, "docs")), ["Nav [Nav]", "  A { href: Page(\"index\") } \"Home\"", "Div [Wrap]", "  Heading(1) \"Docs\""]);
}

// ---- a project made on the spot ----

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("template-projects-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("makes the folder");
        Scratch(dir)
    }

    fn eleventy(name: &str) -> Scratch {
        let scratch = Scratch::new(name);
        scratch.file("package.json", "{ \"name\": \"scratch\", \"devDependencies\": { \"@11ty/eleventy\": \"^3.0.0\" } }");
        scratch.file("ok.njk", "<p>Fine</p>\n");
        scratch
    }

    fn jekyll(name: &str) -> Scratch {
        let scratch = Scratch::new(name);
        scratch.file("_config.yml", "title: \"Scratch\"\n");
        scratch.file("ok.html", "---\ntitle: Ok\n---\n<p>Fine</p>\n");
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

/// `text` as `p.njk` in an Eleventy project: the page's outline, and the report.
fn nunjucks(text: &str) -> (Vec<String>, ImportReport, Site) {
    let scratch = Scratch::eleventy("njk");
    scratch.file("p.njk", text);
    let (site, report, _) = scratch.opened();
    (site.pages.iter().find(|p| p.slug == "p").map(outline).unwrap_or_default(), report, site)
}

#[test]
fn a_region_ends_at_its_closing_delimiter_outside_a_string() {
    let (lines, _, _) = nunjucks("<p>{% if a > b %}x{% endif %}</p>\n<p>{{ \"}}\" }}</p>\n<p>{{ 'a' ~ \"}}\" }}</p>\n<p>{{ c < d }}</p>\n");
    assert_eq!(
        lines,
        [
            "P",
            "  island Nunjucks \"{% if a > b %}x{% endif %}\"",
            // A string literal alone is that text.
            "P \"}}\"",
            "P",
            "  island Nunjucks \"{{ 'a' ~ \\\"}}\\\" }}\"",
            // A `<` in a region starts no tag.
            "P",
            "  island Nunjucks \"{{ c < d }}\"",
        ]
    );
    // A `>` in a region doesn't end the start tag, and the element is code as a whole.
    let (lines, _, _) = nunjucks("<a href=\"{{ \"x>\" }}\">go</a>\n<p {% if a > b %}hidden{% endif %}>y</p>\n");
    assert_eq!(
        lines,
        ["island Nunjucks \"<a href=\\\"{{ \\\"x>\\\" }}\\\">go</a>\"", "island Nunjucks \"<p {% if a > b %}hidden{% endif %}>y</p>\""]
    );
}

#[test]
fn comments_and_raw_blocks_are_read_as_each_dialect_has_them() {
    // `{# #}` ends at the first `#}`, whatever quotes it holds; a raw block shows its inside as written.
    let (lines, _, _) =
        nunjucks("<p>a{# it's #}b</p>\n<div>{% raw %}<b>{{ x }}</b>{% endraw %}</div>\n<p>{% verbatim %}{% y %}{% endverbatim %}</p>\n");
    assert_eq!(lines, ["P \"ab\"", "Div \"{{ x }}\"", "P \"{% y %}\""]);
    // A comment before the markup is dropped with it, not left behind as code.
    let (_, _, site) = nunjucks("{# only a comment #}\n<p>x</p>\n");
    assert!(page(&site, "p").code.is_none());
    // Liquid: `{% comment %}` holds anything, raw too.
    let scratch = Scratch::eleventy("liquid-comment");
    scratch.file("p.liquid", "<p>a</p>{% comment %}it's {% if %} never read{% endcomment %}\n<p>{% raw %}{{ b }}{% endraw %}</p>\n");
    let (site, ..) = scratch.opened();
    assert_eq!(outline(page(&site, "p")), ["P \"a\"", "P \"{{ b }}\""]);
}

#[test]
fn blocks_are_islands_whole_and_other_tags_are_islands_of_their_own() {
    let (lines, report, site) = nunjucks(
        "<h1>t</h1>\n{% set x = 1 %}\n{% for a in b %}<i>{{ a }}</i>{% else %}<b>none</b>{% endfor %}\n{% call m() %}x{% endcall %}\n{% foo %}{% bar %}{% endfoo %}\n{% include \"a.njk\" arg %}\n",
    );
    assert_eq!(
        lines,
        [
            "Heading(1) \"t\"",
            "island Nunjucks \"{% set x = 1 %}\"",
            "island Nunjucks \"{% for a in b %}<i>{{ a }}</i>{% else %}<b>none</b>{% endfor %}\"",
            "island Nunjucks \"{% call m() %}x{% endcall %}\"",
            // A tag no end tag closes is a tag; one that an end tag closes is a block, with what is inside.
            "island Nunjucks \"{% foo %}{% bar %}{% endfoo %}\"",
            // An include with arguments is code.
            "island Nunjucks \"{% include \\\"a.njk\\\" arg %}\"",
        ]
    );
    assert!(page(&site, "p").code.is_none(), "{:?}", notes(&report));
    // Tags that set something and stand before or after the markup are the page's code, not part of it.
    let (_, _, site) = nunjucks("{% set x = 1 %}\n<h1>t</h1>\n{% set y = 2 %}\n");
    let code = page(&site, "p").code.as_ref().expect("code");
    assert_eq!(code.source, "{% set x = 1 %}\n{# webcraft:content #}\n{% set y = 2 %}\n");
}

#[test]
fn a_block_whose_elements_do_not_balance_makes_the_smallest_element_around_it_code() {
    // Around a `<section>`: it alone is code.
    let (lines, report, _) = nunjucks("<p>a</p><section>{% if a %}<div class=\"x\">{% else %}<div class=\"y\">{% endif %}t</div></section><p>b</p>");
    assert_eq!(lines.len(), 3);
    assert!(lines[1].starts_with("island Nunjucks \"<section>"), "{lines:?}");
    assert!(notes(&report).iter().any(|n| n.contains("the element <section>")), "{:?}", notes(&report));
    // A `</div>` inside the block that closes an element outside it.
    let (lines, ..) = nunjucks("<article><div>{% if a %}</div><div>{% endif %}</div></article>");
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("island Nunjucks \"<article>"), "{lines:?}");
    // At the top level, all the markup is one piece of code, and the report says so.
    let (lines, report, site) = nunjucks("<h1>x</h1>{% if a %}<div class=\"x\">{% else %}<div class=\"y\">{% endif %}<p>t</p></div>");
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("island Nunjucks \"<h1>x</h1>"), "{lines:?}");
    assert!(notes(&report).iter().any(|n| n.starts_with("p.njk: the page's markup")), "{:?}", notes(&report));
    assert!(page(&site, "p").code.is_none());
}

#[test]
fn a_liquid_page_in_an_eleventy_site_has_liquid_islands() {
    let scratch = Scratch::eleventy("liquid");
    scratch.file("p.liquid", "<h1>x</h1>{% if a %}<b>1</b>{% else %}<i>2</i>{% endif %}{% assign y = 1 %}<p>z</p>");
    let (site, ..) = scratch.opened();
    assert_eq!(
        outline(page(&site, "p")),
        ["Heading(1) \"x\"", "island Liquid \"{% if a %}<b>1</b>{% else %}<i>2</i>{% endif %}\"", "island Liquid \"{% assign y = 1 %}\"", "P \"z\""]
    );
    // `.html` is Liquid unless the config says `njk`, which is read as text.
    scratch.file("h.html", "<p>{% if a %}1{% endif %}</p>");
    let (site, ..) = scratch.opened();
    assert!(outline(page(&site, "h")).iter().any(|l| l.contains("island Liquid")));
    scratch.file("eleventy.config.mjs", "export default function () { return { htmlTemplateEngine: 'njk', dir: { input: 'src' } }; }\n");
    let (site, report, _) = scratch.opened();
    assert!(outline(page(&site, "h")).iter().any(|l| l.contains("island Nunjucks")));
    assert!(has(&report, "the settings `dir` or layout aliases"));
}

#[test]
fn front_matter_gives_a_title_and_a_layout_and_says_what_else_it_dropped() {
    let scratch = Scratch::eleventy("front");
    for (name, front) in [
        ("a.njk", "title: \"Say \\\"hi\\\" \\\\ now\"\n"),
        ("b.njk", "title: 'it''s'\n"),
        ("c.njk", "title: Bare # text\ntags: [a, b]\nlist:\n  - x\n  - y\n"),
        ("d.njk", "title: [not, a scalar]\npermalink: /d.html\n"),
    ] {
        scratch.file(name, &format!("---\n{front}---\n<p>x</p>\n"));
    }
    let (site, report, _) = scratch.opened();
    let title = |slug: &str| page(&site, slug).title.clone();
    assert_eq!((title("a").as_str(), title("b").as_str(), title("c").as_str()), ("Say \"hi\" \\ now", "it's", "Bare # text"));
    let said = notes(&report);
    assert!(said.contains(&"c.njk: the front matter \"tags\" (export writes its own front matter; it is not kept)".to_owned()), "{said:?}");
    assert!(said.contains(&"c.njk: the front matter \"list\" (export writes its own front matter; it is not kept)".to_owned()), "{said:?}");
    assert!(said.contains(&"d.njk: the front matter \"title\" (it isn't a plain value; it is not kept)".to_owned()), "{said:?}");
    // The permalink WebCraft writes itself is no news.
    assert!(!said.iter().any(|n| n.contains("permalink")), "{said:?}");
}

#[test]
fn a_front_matter_that_never_closes_skips_the_file() {
    let scratch = Scratch::eleventy("front-open");
    scratch.file("p.njk", "---\ntitle: x\n<p>y</p>\n");
    let (site, report, _) = scratch.opened();
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "its front matter has no closing `---`"), "{:?}", notes(&report));
}

#[test]
fn a_region_that_never_closes_an_end_tag_without_an_opener_and_a_block_that_never_ends_skip_the_file() {
    for (text, why) in [
        ("<p>{{ a </p>", "is never closed"),
        // The closing delimiter is only inside a string.
        ("<p>{{ \"}}\" </p>", "is never closed"),
        ("<p>{% if \"%}\" %}x</p>", "is never closed"),
        ("<!-- {# -->", "comment is never closed"),
        ("{% endif %}<p>x</p>", "{% endif %} has no block to close"),
        ("{% if a %}x{% endfor %}", "{% endfor %} doesn't close the {% if %} it stands in"),
        ("<p>x</p>{% if a %}", "{% if %} is never closed"),
        ("{% else %}<p>x</p>", "{% else %} stands outside a block"),
        ("{% raw %}<p>x</p>", "{% raw %} is never closed"),
        ("<p>x</p><{{ tag }}>", "a tag name holds template code"),
        ("<p {% if a %}x>y</p>{% endif %}", "ends outside the tag"),
    ] {
        let (_, report, site) = nunjucks(text);
        assert_eq!(slugs(&site), ["ok"], "{text}");
        assert!(has(&report, why), "{text}: {:?}", notes(&report));
        assert!(has(&report, "it was skipped"), "{text}");
    }
}

#[test]
fn nesting_too_deep_in_blocks_or_elements_skips_the_file() {
    // 20,000 deep, in a file under the size read.
    let (_, report, site) = nunjucks(&"{%if%}".repeat(20_000));
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "blocks nest more than 256 deep"), "{:?}", notes(&report));
    let (_, report, site) = nunjucks(&"<a>".repeat(20_000));
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "nests more than 256 elements and blocks deep"), "{:?}", notes(&report));
    // Blocks and elements count together.
    let (_, report, site) = nunjucks(&format!("{}{}", "<a>{%if%}".repeat(200), "{%endif%}</a>".repeat(200)));
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "nests more than 256"), "{:?}", notes(&report));
}

#[test]
fn a_file_over_the_size_read_is_skipped_and_one_over_the_project_cap_is_not_opened() {
    let scratch = Scratch::eleventy("big");
    scratch.file("big.njk", &format!("<p>{}</p>", "a".repeat(200 * 1024)));
    scratch.file("huge.njk", &format!("<p>{}</p>", "a".repeat(2 * 1024 * 1024)));
    let (site, report, skipped) = scratch.opened();
    assert_eq!(slugs(&site), ["ok"]);
    assert!(has(&report, "it is over 128 KiB"), "{:?}", notes(&report));
    assert!(skipped.iter().any(|s| s.name == "huge.njk" && s.why == Skip::FileTooBig), "{skipped:?}");
}

#[test]
fn more_pages_than_the_cap_are_not_read() {
    let scratch = Scratch::eleventy("many");
    for i in 0..502 {
        scratch.file(&format!("p{i:03}.njk"), "<p>x</p>");
    }
    let (site, _, skipped) = scratch.opened();
    assert_eq!(site.pages.len(), 500);
    assert!(skipped.iter().any(|s| s.why == Skip::TooManyPages), "{:?}", skipped.len());
}

#[test]
fn names_that_stand_for_many_pages_and_other_template_languages_are_said() {
    let scratch = Scratch::eleventy("names");
    scratch.file("{{ slug }}.njk", "<p>x</p>");
    scratch.file("a.md", "# a");
    scratch.file("b.md", "# b");
    scratch.file("c.11ty.js", "export default {}");
    scratch.file("d.webc", "<p>d</p>");
    scratch.file("e.hbs", "<p>e</p>");
    scratch.file("_includes/part.njk", "<p>part</p>");
    scratch.file("_data/x.json", "{}");
    scratch.file("_site/old.html", "<p>old</p>");
    scratch.file(".hidden/x.njk", "<p>x</p>");
    scratch.file("node_modules/m/x.njk", "<p>x</p>");
    let (site, report, _) = scratch.opened();
    assert_eq!(slugs(&site), ["ok"]);
    let said = notes(&report);
    assert_eq!(said.len(), 6, "{said:?}");
    assert!(said.iter().any(|n| n.contains("its name holds template code")));
    // A Markdown file is a page when it has front matter (#185c); these have none, and each says so.
    assert_eq!(said.iter().filter(|n| n.contains("Markdown file") && n.contains("no front matter")).count(), 2);
    for kind in ["JavaScript (`.11ty.js`)", "WebC", "Handlebars"] {
        assert!(said.iter().any(|n| n.contains(kind)), "{kind}");
    }
}

// ---- layouts and includes ----

fn eleventy_with_layout(layout: &str, page: &str) -> (Vec<String>, ImportReport, Site) {
    let scratch = Scratch::eleventy("layout");
    scratch.file("_includes/l.njk", layout);
    scratch.file("p.njk", page);
    let (site, report, _) = scratch.opened();
    (site.pages.iter().find(|p| p.slug == "p").map(outline).unwrap_or_default(), report, site)
}

const DOC: &str =
    "<!doctype html>\n<html lang=\"fr\">\n<head>\n<title>{{ title }}</title>\n<link rel=\"stylesheet\" href=\"/s.css\">\n</head>\n<body>\n";

#[test]
fn a_layout_is_followed_when_its_head_and_body_hold_no_code_but_a_title_a_slot_and_parts() {
    let scratch = Scratch::eleventy("shell");
    scratch.file("_includes/l.njk", &format!("{DOC}{{% include \"parts/h.njk\" %}}\n{{{{ content | safe }}}}\n</body>\n</html>\n"));
    scratch.file("_includes/parts/h.njk", "<header><p>Head</p></header>\n");
    scratch.file("s.css", "p { color: red; }");
    scratch.file("index.njk", "---\ntitle: Mine\nlayout: l.njk\n---\n<main><p>Body</p></main>\n");
    let (site, report, _) = scratch.opened();
    assert_eq!(site.lang, "fr");
    let p = page(&site, "index");
    assert_eq!(p.title, "Mine");
    assert_eq!(outline(p), ["Header [H]", "  P \"Head\"", "Main", "  P \"Body\""]);
    assert!(!notes(&report).iter().any(|n| n.contains("layout")), "{:?}", notes(&report));
}

#[test]
fn a_layout_that_cannot_be_followed_leaves_the_page_its_own_markup_and_the_report_says_why() {
    for (layout, why) in [
        (format!("{DOC}{{{{ content }}}}{{% if a %}}x{{% endif %}}\n</body>\n</html>\n"), "something they hold is code"),
        (format!("{DOC}<p>{{{{ name }}}}</p>{{{{ content }}}}\n</body>\n</html>\n"), "something they hold is code"),
        (format!("{DOC}{{{{ content }}}}{{{{ content }}}}\n</body>\n</html>\n"), "has 2 places for the page's content, not one"),
        (format!("{DOC}<p>none</p>\n</body>\n</html>\n"), "has 0 places for the page's content, not one"),
        ("{% set a = 1 %}<div>{{ content }}</div>".to_owned(), "holds code besides its markup"),
        ("<html><body class=\"x\">{{ content }}</body></html>".to_owned(), "its markup isn't `<html>`"),
    ] {
        let (lines, report, _) = eleventy_with_layout(&layout, "---\nlayout: l.njk\n---\n<p>Mine</p>\n");
        assert_eq!(lines, ["P \"Mine\""], "{layout}");
        assert!(has(&report, why), "{layout}: {:?}", notes(&report));
        assert!(has(&report, "the page is read as its own markup"), "{layout}");
    }
    // No such file.
    let (lines, report, _) = eleventy_with_layout("<div>{{ content }}</div>", "---\nlayout: missing\n---\n<p>Mine</p>\n");
    assert_eq!(lines, ["P \"Mine\""]);
    assert!(has(&report, "there is no file for \"missing\""), "{:?}", notes(&report));
}

#[test]
fn layouts_that_lead_back_to_themselves_or_chain_too_far_are_refused() {
    let scratch = Scratch::eleventy("cycle");
    scratch.file("_includes/a.njk", "---\nlayout: b.njk\n---\n<div>{{ content }}</div>");
    scratch.file("_includes/b.njk", "---\nlayout: a.njk\n---\n<div>{{ content }}</div>");
    scratch.file("p.njk", "---\nlayout: a.njk\n---\n<p>Mine</p>\n");
    let (site, report, _) = scratch.opened();
    assert_eq!(outline(page(&site, "p")), ["P \"Mine\""]);
    assert!(has(&report, "the layouts lead back to one of themselves"), "{:?}", notes(&report));
    // A chain of 17.
    let scratch = Scratch::eleventy("chain");
    for i in 0..17 {
        scratch.file(&format!("_includes/c{i}.njk"), &format!("---\nlayout: c{}.njk\n---\n<div>{{{{ content }}}}</div>", i + 1));
    }
    scratch.file("p.njk", "---\nlayout: c0.njk\n---\n<p>Mine</p>\n");
    let (site, report, _) = scratch.opened();
    assert_eq!(outline(page(&site, "p")), ["P \"Mine\""]);
    assert!(has(&report, "chained more than 16 deep"), "{:?}", notes(&report));
}

#[test]
fn an_include_is_followed_when_it_has_no_arguments_and_holds_no_code() {
    let scratch = Scratch::eleventy("include");
    scratch.file("_includes/plain.njk", "<aside class=\"note\"><p>Plain</p></aside>");
    scratch.file("_includes/coded.njk", "{% set a = 1 %}<p>{{ a }}</p>");
    scratch.file("_includes/deep.njk", "<div class=\"deep\">{% include \"plain.njk\" %}</div>");
    scratch.file("p.njk", "<h1>t</h1>\n{% include \"plain.njk\" %}\n{% include \"coded.njk\" %}\n{% include \"deep.njk\" %}\n{% include \"nothing.njk\" %}\n{% include \"../up.njk\" %}\n");
    let (site, ..) = scratch.opened();
    assert_eq!(
        outline(page(&site, "p")),
        [
            "Heading(1) \"t\"",
            "Aside [Note]",
            "  P \"Plain\"",
            "island Nunjucks \"{% include \\\"coded.njk\\\" %}\"",
            "Div [Deep]",
            "  Aside [Note]",
            "    P \"Plain\"",
            "island Nunjucks \"{% include \\\"nothing.njk\\\" %}\"",
            "island Nunjucks \"{% include \\\"../up.njk\\\" %}\"",
        ]
    );
}

#[test]
fn a_page_that_extends_a_layout_keeps_its_blocks_as_code_and_a_layout_that_is_a_document_is_its_shell() {
    let scratch = Scratch::eleventy("extends");
    scratch.file("_includes/l.njk", &format!("{DOC}{{% block content %}}{{{{ content | safe }}}}{{% endblock %}}\n</body>\n</html>\n"));
    scratch.file("index.njk", "---\ntitle: T\n---\n{% extends \"l.njk\" %}\n{% block content %}\n  <p>Mine</p>\n{% endblock %}\n");
    let (site, report, _) = scratch.opened();
    assert_eq!(site.lang, "fr");
    let p = page(&site, "index");
    assert_eq!(outline(p), ["P \"Mine\""]);
    assert_eq!(
        p.code.as_ref().map(|c| c.source.as_str()),
        Some("{% extends \"l.njk\" %}\n{% block content %}\n  {# webcraft:content #}\n{% endblock %}\n")
    );
    assert!(!notes(&report).iter().any(|n| n.contains("layout")), "{:?}", notes(&report));
}

// ---- Jekyll ----

#[test]
fn jekyll_pages_are_the_html_files_outside_the_underscore_folders_and_pages_with_no_front_matter_are_copied_as_they_are() {
    let scratch = Scratch::jekyll("pages");
    scratch.file("blog/index.html", "---\ntitle: Blog\n---\n<p>b</p>");
    scratch.file("blog/post.html", "---\ntitle: Post\n---\n<p>p</p>");
    scratch.file("_drafts/d.html", "---\n---\n<p>d</p>");
    scratch.file("_books/b.html", "---\n---\n<p>d</p>");
    scratch.file("vendor/v.html", "---\n---\n<p>v</p>");
    scratch.file("n.md", "# n");
    scratch.file("raw.html", "<p>{% if a %}one{% endif %}</p>");
    let (site, report, _) = scratch.opened();
    assert_eq!(slugs(&site), ["blog", "blog-post", "ok", "raw"]);
    assert_eq!(outline(page(&site, "raw")), ["P \"{% if a %}one{% endif %}\""]);
    let said = notes(&report);
    assert!(said.iter().any(|n| n.contains("the collections (_books, _drafts)")), "{said:?}");
    assert!(said.iter().any(|n| n.contains("Markdown")), "{said:?}");
}

#[test]
fn a_jekyll_site_is_found_by_its_config_and_a_toml_config_gives_the_name() {
    let scratch = Scratch::new("toml");
    scratch.file("_config.toml", "title = \"From toml\"\n");
    scratch.file("a.html", "---\n---\n<p>x</p>");
    let (site, ..) = scratch.opened();
    assert_eq!(site.name, "From toml");
}

#[test]
fn liquid_includes_are_followed_with_a_bare_name_and_nothing_else() {
    let scratch = Scratch::jekyll("include");
    scratch.file("_includes/a.html", "<p class=\"a\">A</p>");
    scratch.file("p.html", "---\n---\n<h1>t</h1>\n{% include a.html %}\n{% include a.html x=1 %}\n{%- include 'a.html' -%}\n");
    let (site, ..) = scratch.opened();
    assert_eq!(outline(page(&site, "p")), ["Heading(1) \"t\"", "P [A] \"A\"", "island Liquid \"{% include a.html x=1 %}\"", "P [A] \"A\""]);
}

// ---- hostile files ----

/// Opens `text` as a page of each dialect and says how long it took.
fn timed(what: &str, text: &str) -> Duration {
    let started = Instant::now();
    let eleventy = Scratch::eleventy("hostile");
    eleventy.file("p.njk", text);
    let _ = eleventy.opened();
    let jekyll = Scratch::jekyll("hostile");
    jekyll.file("p.html", &format!("---\n---\n{text}"));
    let _ = jekyll.opened();
    let took = started.elapsed();
    eprintln!("{what}: {} bytes, both dialects in {took:?}", text.len());
    took
}

#[test]
fn hostile_files_of_the_largest_size_open_or_are_refused_quickly() {
    let cases = [
        ("40,000 {{ a }}", "{{ a }}".repeat(40_000)),
        ("24,000 {{a}}", "{{a}}".repeat(24_000)),
        ("10,000 distinct tags that never close", (0..10_000).map(|i| format!("{{% x{i} %}}")).collect::<String>()),
        ("10,000 ifs and one endif", format!("{}{{% endif %}}", "{% if %}".repeat(10_000))),
        ("24,000 unclosed elements", "<i>".repeat(40_000)),
        ("10,000 unclosed paragraphs of text", "<p>text ".repeat(15_000)),
        ("20,000 raw blocks", "{%raw%}{%endraw%}".repeat(7_000)),
        ("20,000 comments", "{#c#}".repeat(24_000)),
        ("a string that never closes", format!("{{{{ \"{}", "a".repeat(120_000))),
        ("many blocks, each balanced", "{% if a %}<b>x</b>{% endif %}".repeat(4_000)),
        ("many elements with regions in their tags", "<a href=\"{{x}}\">y</a>".repeat(5_000)),
        ("one start tag holding 24,000 regions", format!("<a {}>x</a>", "{{a}}".repeat(24_000))),
        ("many comments that hold regions", "<!-- {{a}} -->".repeat(8_000)),
        ("200 open blocks around many small elements", format!("{}{}{}", "{%if%}".repeat(200), "<i>x</i>".repeat(10_000), "{%endif%}".repeat(200))),
        ("200 open blocks around closing tags", format!("<b>{}{}{}</b>", "{%if%}".repeat(200), "</i>".repeat(10_000), "{%endif%}".repeat(200))),
        ("many else tags in one block", format!("{{%if a%}}{}{{%endif%}}", "{%else%}".repeat(12_000))),
        ("a long text with one tag per line", "<p>text</p>\n".repeat(10_000)),
    ];
    for (what, text) in cases {
        assert!(text.len() <= 128 * 1024 || what.starts_with("40,000"), "{what}: {}", text.len());
        let took = timed(what, &text);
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
                Just("#}".to_owned()), Just("if a".to_owned()), Just("endif".to_owned()), Just("else".to_owned()),
                Just("for x in y".to_owned()), Just("endfor".to_owned()), Just("raw".to_owned()), Just("endraw".to_owned()),
                Just("comment".to_owned()), Just("endcomment".to_owned()), Just("<div>".to_owned()), Just("</div>".to_owned()),
                Just("<p class=\"".to_owned()), Just("\">".to_owned()), Just("\"".to_owned()), Just("'".to_owned()), Just("-".to_owned()),
                Just("<!--".to_owned()), Just("-->".to_owned()), Just("<script>".to_owned()), Just("</script>".to_owned()),
                Just("include \"a\"".to_owned()), Just("---\n".to_owned()), Just("layout: x\n".to_owned()), Just("<".to_owned()),
                "\\PC{0,6}",
            ],
            0..40,
        ),
    ) {
        let text: String = text.concat();
        for (kind, name) in [(true, "p.njk"), (true, "p.liquid"), (false, "p.html")] {
            let scratch = if kind { Scratch::eleventy("prop-e") } else { Scratch::jekyll("prop-j") };
            scratch.file(name, &text);
            scratch.file("_includes/l.njk", &text);
            scratch.file("_layouts/x.html", &text);
            let _ = scratch.open();
        }
    }
}

#[test]
fn a_jekyll_markdown_page_is_one_markdown_element_in_its_layout_and_what_isnt_plain_is_said() {
    let scratch = Scratch::jekyll("markdown");
    scratch.file("_layouts/default.html", "<!doctype html>\n<html lang=\"en\">\n<head>\n<title>{{ page.title }}</title>\n</head>\n<body>\n<main class=\"page\">\n{{ content }}\n</main>\n</body>\n</html>\n");
    scratch.file("hours.md", "---\nlayout: default\ntitle: Hours\n---\n# Hours\n\n- Monday\n- *Tuesday*\n");
    scratch.file("README.md", "# Not a page\n");
    scratch.file("raw.md", "---\nlayout: default\n---\nHello <b>raw</b>\n");
    scratch.file("liquid.md", "---\nlayout: default\n---\n{{ site.title }}\n");
    let (site, report, skipped) = scratch.opened();
    assert_eq!(skipped, Vec::new());
    assert!(!slugs(&site).iter().any(|s| matches!(*s, "readme" | "raw" | "liquid")), "{:?}", slugs(&site));
    let hours = page(&site, "hours");
    assert_eq!(hours.title, "Hours");
    assert_eq!(outline(hours), ["Main [Page]", "  Markdown { flavour: Gfm, from: None } \"# Hours\\n\\n- Monday\\n- *Tuesday*\""]);
    let said = notes(&report);
    assert!(said.iter().any(|n| n.starts_with("README.md:") && n.contains("no front matter")), "{said:?}");
    assert_eq!(said.iter().filter(|n| n.starts_with("README.md:")).count(), 1, "said once, before its route: {said:?}");
    for file in ["raw.md", "liquid.md"] {
        assert!(said.iter().any(|n| n.starts_with(file) && n.contains("raw HTML, template code")), "{file}: {said:?}");
    }
}

#[test]
fn an_eleventy_markdown_page_is_read_too() {
    let scratch = Scratch::eleventy("markdown");
    scratch.file("notes.md", "---\ntitle: Notes\n---\nSome **bold** words.\n");
    let (site, report, _) = scratch.opened();
    assert_eq!(outline(page(&site, "notes")), ["Markdown { flavour: Gfm, from: None } \"Some **bold** words.\""], "{:?}", notes(&report));
}
