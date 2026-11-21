//! The template targets (`export::targets`): golden folders for the test site, what each target
//! writes, how delimiters in the designer's text are made inert, and builds with the targets' own
//! tools where they are installed (ignored unless `WEBCRAFT_BUILD_TARGETS=1`).
//!
//! To update the golden folders after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p
//! webcraft-export --test targets` and read every file before committing.

use std::path::{Path, PathBuf};

use webcraft_export::html::Syntax;
use webcraft_export::targets::{Target, export_target};
use webcraft_export::{OutFile, export, write_target_to};
use webcraft_model::{Alt, Element, Href, Page, Site, Tag};

#[path = "../../ui/tests/common/slice.rs"]
mod slice;

fn paths(files: &[OutFile]) -> Vec<&str> {
    files.iter().map(|f| f.path.as_str()).collect()
}

fn contents<'a>(files: &'a [OutFile], path: &str) -> &'a str {
    files.iter().find(|f| f.path == path).map_or_else(|| panic!("no file {path} in {:?}", paths(files)), |f| f.contents.as_str())
}

fn page(slug: &str, title: &str, body: Vec<Element>) -> Page {
    Page { slug: slug.into(), title: title.into(), body }
}

fn banner(tag: Tag, name: &str, text: &str) -> Element {
    Element::new(tag, name).with_children(vec![Element::new(Tag::P, "").with_text(text)])
}

fn site(pages: Vec<Page>) -> Site {
    Site { pages, ..slice::slice_site() }
}

// ---- golden folders ----

fn golden_dir(target: Target) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(target.id())
}

/// Every file under `dir`, by path relative to it with `/`.
fn files_under(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, found: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            if entry.path().is_dir() {
                walk(&entry.path(), &path, found);
            } else {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, "", &mut found);
    found.sort();
    found
}

#[test]
fn each_target_matches_its_golden_folder() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for target in Target::ALL.into_iter().filter(|t| *t != Target::Html) {
        let dir = golden_dir(target);
        if bless {
            write_target_to(&slice::slice_site(), &dir, target).expect("writes the golden files");
            continue;
        }
        let files = export_target(&slice::slice_site(), target).expect("exports");
        for f in &files {
            let want = std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("{}/{}: {e}", target.id(), f.path));
            assert_eq!(f.contents, want, "{}/{} differs from its golden file", target.id(), f.path);
        }
        let mut written: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        written.sort();
        assert_eq!(written, files_under(&dir), "{} writes the files its golden folder holds", target.id());
    }
}

#[test]
fn the_plain_target_is_the_plain_export() {
    let site = slice::slice_site();
    assert_eq!(export_target(&site, Target::Html).expect("exports"), export(&site).expect("exports"));
}

// ---- what each target writes ----

#[test]
fn every_target_writes_its_files_for_the_test_site() {
    let site = slice::slice_site();
    let want: [(Target, &[&str]); 5] = [
        (
            Target::Eleventy,
            &["_includes/layouts/base.njk", "_includes/parts/site-header.njk", "index.html", "about.html", "style.css", "eleventy.config.mjs"],
        ),
        (
            Target::Hugo,
            &[
                "hugo.toml",
                "layouts/_default/baseof.html",
                "layouts/_default/single.html",
                "layouts/index.html",
                "layouts/partials/site-header.html",
                "content/_index.html",
                "content/about.html",
                "static/style.css",
            ],
        ),
        (Target::Jekyll, &["_config.yml", "_layouts/default.html", "_includes/site-header.html", "index.html", "about.html", "style.css"]),
        (
            Target::Astro,
            &[
                "package.json",
                "astro.config.mjs",
                "src/layouts/Base.astro",
                "src/components/SiteHeader.astro",
                "src/pages/index.astro",
                "src/pages/about.astro",
                "public/style.css",
            ],
        ),
        (
            Target::Askama,
            &[
                "templates/base.html",
                "templates/parts/site-header.html",
                "templates/index.html",
                "templates/about.html",
                "static/style.css",
                "README.md",
            ],
        ),
    ];
    let plain = export(&site).expect("exports");
    let css = plain.last().expect("a stylesheet").contents.clone();
    for (target, expected) in want {
        let files = export_target(&site, target).expect("exports");
        assert_eq!(paths(&files), expected, "{}", target.id());
        let sheet = files.iter().find(|f| f.path.ends_with("style.css")).expect("a stylesheet");
        assert_eq!(sheet.contents, css, "{}: the one stylesheet, as the plain export writes it", target.id());
    }
}

#[test]
fn the_shared_header_is_in_the_layout_once_and_not_in_the_pages() {
    let site = slice::slice_site();
    let eleventy = export_target(&site, Target::Eleventy).expect("exports");
    assert!(contents(&eleventy, "_includes/layouts/base.njk").contains("{% include \"parts/site-header.njk\" %}"));
    assert!(contents(&eleventy, "_includes/layouts/base.njk").contains("{{ content | safe }}"));
    assert!(contents(&eleventy, "_includes/parts/site-header.njk").starts_with("<header class=\"site-header\">"));
    let about = contents(&eleventy, "about.html");
    assert!(about.starts_with("---\nlayout: layouts/base.njk\ntitle: \"About\"\npermalink: /about.html\n---\n<main>"), "{about}");
    assert!(!about.contains("<header"), "{about}");

    let hugo = export_target(&site, Target::Hugo).expect("exports");
    assert!(contents(&hugo, "layouts/_default/baseof.html").contains("{{ partial \"site-header.html\" . }}\n{{ block \"main\" . }}{{ end }}"));
    assert!(contents(&hugo, "hugo.toml").contains("uglyURLs = true"));
    assert!(contents(&hugo, "hugo.toml").contains("title = \"Slice\""));
    assert!(contents(&hugo, "content/about.html").starts_with("+++\ntitle = \"About\"\n+++\n<main>"));
    assert!(contents(&hugo, "content/_index.html").starts_with("+++\ntitle = \"Home\"\n+++\n<main"));
    assert_eq!(contents(&hugo, "layouts/index.html"), "{{ define \"main\" }}{{ .Content }}{{ end }}\n");

    let jekyll = export_target(&site, Target::Jekyll).expect("exports");
    assert!(contents(&jekyll, "_layouts/default.html").contains("{% include site-header.html %}\n{{ content }}"));
    assert!(contents(&jekyll, "about.html").starts_with("---\nlayout: default\ntitle: \"About\"\n---\n<main>"));

    let astro = export_target(&site, Target::Astro).expect("exports");
    let base = contents(&astro, "src/layouts/Base.astro");
    assert!(base.contains("import SiteHeader from '../components/SiteHeader.astro';"), "{base}");
    assert!(base.contains("<SiteHeader />\n<slot />"), "{base}");
    assert!(base.contains("<title>{title}</title>"), "{base}");
    assert!(contents(&astro, "astro.config.mjs").contains("format: 'file'"));
    assert!(contents(&astro, "package.json").contains("\"astro\": \"^"));
    assert!(contents(&astro, "src/pages/about.astro").contains("<Base title={title}>\n<main>"));

    let askama = export_target(&site, Target::Askama).expect("exports");
    let about = contents(&askama, "templates/about.html");
    assert!(about.starts_with("{% extends \"base.html\" %}\n{% block title %}About{% endblock %}\n{% block content %}\n<main>"), "{about}");
    let base = contents(&askama, "templates/base.html");
    assert!(base.contains("{% include \"parts/site-header.html\" %}\n{% block content %}{% endblock %}"), "{base}");
    let readme = contents(&askama, "README.md");
    assert!(readme.contains("#[template(path = \"about.html\")]\nstruct About;"), "{readme}");
    assert!(readme.contains("struct Index;"), "{readme}");
}

#[test]
fn a_footer_shared_by_every_page_goes_after_the_content() {
    let both = || vec![banner(Tag::Header, "Top", "Site"), Element::new(Tag::Main, "").with_text("x"), banner(Tag::Footer, "", "End")];
    let mut a = both();
    a[1] = Element::new(Tag::Main, "").with_text("one");
    let mut b = both();
    b[1] = Element::new(Tag::Main, "").with_text("two");
    let s = site(vec![page("index", "One", a), page("two", "Two", b)]);
    let eleventy = export_target(&s, Target::Eleventy).expect("exports");
    let layout = contents(&eleventy, "_includes/layouts/base.njk");
    assert!(
        layout.contains("<body>\n{% include \"parts/top.njk\" %}\n{{ content | safe }}\n{% include \"parts/footer.njk\" %}\n</body>"),
        "{layout}"
    );
    assert_eq!(contents(&eleventy, "two.html").lines().last(), Some("<main>two</main>"));
    let astro = export_target(&s, Target::Astro).expect("exports");
    assert!(contents(&astro, "src/layouts/Base.astro").contains("<Top />\n<slot />\n<Footer />\n</body>"));
}

#[test]
fn a_site_with_nothing_shared_still_gets_a_layout_holding_the_whole_body() {
    let s = site(vec![page("index", "Only", vec![banner(Tag::Header, "Top", "Site"), Element::new(Tag::Main, "").with_text("x")])]);
    for target in Target::ALL.into_iter().filter(|t| *t != Target::Html) {
        let files = export_target(&s, target).expect("exports");
        assert!(
            files.iter().any(|f| f.contents.contains("<header>") && !f.path.contains("parts/") && !f.path.contains("components/")),
            "{}",
            target.id()
        );
        assert!(
            !files.iter().any(|f| f.path.contains("parts/") || f.path.contains("components/") || f.path.contains("partials/")),
            "{}",
            target.id()
        );
    }
    let eleventy = export_target(&s, Target::Eleventy).expect("exports");
    assert!(contents(&eleventy, "_includes/layouts/base.njk").contains("<body>\n{{ content | safe }}\n</body>"));
}

#[test]
fn parts_with_the_same_or_unusable_names_get_distinct_safe_file_names() {
    let both = |text: &str| {
        vec![
            banner(Tag::Header, "Top", "a"),
            banner(Tag::Footer, "Top", "b"),
            Element::new(Tag::Main, "").with_text(text),
            banner(Tag::Aside, "Astro", "c"),
            banner(Tag::Nav, "Основа", "d"),
            banner(Tag::Section, "../x", "e"),
        ]
    };
    let s = site(vec![page("index", "One", both("one")), page("two", "Two", both("two"))]);
    let ir = webcraft_export::site_ir(&s).expect("exports");
    // Leading run: Top, Top; trailing run: Astro, Основа, ../x.
    assert_eq!(ir.parts.len(), 5);
    let astro = export_target(&s, Target::Astro).expect("exports");
    let names: Vec<&str> = paths(&astro).into_iter().filter(|p| p.starts_with("src/components/")).collect();
    assert_eq!(
        names,
        [
            "src/components/Top.astro",
            "src/components/Top2.astro",
            "src/components/AstroPart.astro",
            "src/components/Nav.astro",
            "src/components/X.astro"
        ]
    );
    let hugo = export_target(&s, Target::Hugo).expect("exports");
    let names: Vec<&str> = paths(&hugo).into_iter().filter(|p| p.starts_with("layouts/partials/")).collect();
    assert_eq!(
        names,
        [
            "layouts/partials/top.html",
            "layouts/partials/top-2.html",
            "layouts/partials/astro.html",
            "layouts/partials/nav.html",
            "layouts/partials/x.html"
        ]
    );
    for target in Target::ALL {
        for f in export_target(&s, target).expect("exports") {
            assert!(!f.path.contains("..") && !f.path.starts_with('/') && !f.path.contains('\\'), "{}: {}", target.id(), f.path);
        }
    }
}

#[test]
fn a_page_called_base_does_not_replace_askamas_base_template() {
    let s = site(vec![
        page("base", "Base", vec![Element::new(Tag::Main, "").with_text("a")]),
        page("index", "Home", vec![Element::new(Tag::Main, "").with_text("b")]),
    ]);
    let files = export_target(&s, Target::Askama).expect("exports");
    assert!(paths(&files).contains(&"templates/base-layout.html"));
    assert!(contents(&files, "templates/base.html").starts_with("{% extends \"base-layout.html\" %}"));
    assert!(contents(&files, "templates/index.html").starts_with("{% extends \"base-layout.html\" %}"));
    assert!(contents(&files, "templates/base-layout.html").contains("{% block content %}"));
}

#[test]
fn a_site_without_an_index_page_writes_no_home_content() {
    let s = site(vec![page("start", "Start", vec![Element::new(Tag::Main, "").with_text("a")])]);
    let hugo = export_target(&s, Target::Hugo).expect("exports");
    assert!(paths(&hugo).contains(&"content/start.html"));
    assert!(!paths(&hugo).contains(&"content/_index.html"));
}

#[test]
fn a_target_refuses_what_the_plain_export_refuses() {
    let mut s = slice::slice_site();
    s.pages[1].slug = "../etc".into();
    for target in Target::ALL {
        assert!(matches!(export_target(&s, target), Err(webcraft_export::ExportError::BadSlug(_))), "{}", target.id());
    }
}

#[test]
fn targets_are_found_by_their_ids() {
    for target in Target::ALL {
        assert_eq!(Target::parse(target.id()), Some(target));
        assert_eq!(Target::parse(&target.id().to_uppercase()), Some(target));
    }
    assert_eq!(Target::parse("jekyl"), None);
    assert_eq!(Target::parse(""), None);
}

// ---- quoting in front matter and configuration ----

#[test]
fn front_matter_values_are_quoted_so_no_title_can_end_its_string_or_start_a_line() {
    let hostile = "A \"q\" \\ {{x}} {% y %}\n---\n+++\r\u{0}\u{2028}\u{feff}é";
    let want = "\"A \\\"q\\\" \\\\ {{x}} {% y %}\\n---\\n+++\\u000d\\u0000\\u2028\\ufeffé\"";
    let mut s = slice::slice_site();
    s.name = hostile.into();
    s.pages[1].title = hostile.into();
    for (target, path, line) in [
        (Target::Eleventy, "about.html", format!("title: {want}\n")),
        (Target::Jekyll, "about.html", format!("title: {want}\n")),
        (Target::Hugo, "content/about.html", format!("title = {want}\n")),
        (Target::Astro, "src/pages/about.astro", format!("const title = {want};\n")),
        (Target::Jekyll, "_config.yml", format!("title: {want}\n")),
        (Target::Hugo, "hugo.toml", format!("title = {want}\n")),
    ] {
        let files = export_target(&s, target).expect("exports");
        let text = contents(&files, path);
        assert!(text.contains(&line), "{} {path}: {text}", target.id());
        // The raw newline of the title never starts a line of its own.
        assert!(
            !text.lines().any(|l| l == "---" || l == "+++") || text.lines().filter(|l| *l == "---" || *l == "+++").count() == 2,
            "{path}: {text}"
        );
    }
    // The askama title is text in a template, so it is escaped as text.
    let askama = export_target(&s, Target::Askama).expect("exports");
    assert!(
        contents(&askama, "templates/about.html").contains("{% block title %}A &quot;q&quot; \\ &#123;&#123;x&#125;&#125; &#123;% y %&#125;\n---")
    );
    // package.json takes a stem of the name, not the name.
    let astro = export_target(&s, Target::Astro).expect("exports");
    assert!(contents(&astro, "package.json").contains("\"name\": \"a-q-x-y\""), "{}", contents(&astro, "package.json"));
}

// ---- delimiters in text and addresses ----

#[test]
fn each_syntax_escapes_html_and_makes_its_own_delimiters_inert() {
    let text = "{{ a }} {% b %} {# c #} { } &<>\"'";
    assert_eq!(Syntax::Html.escape(text), "{{ a }} {% b %} {# c #} { } &amp;&lt;&gt;&quot;'");
    // Both braces in every template syntax: Nunjucks refuses a stray `#}`, found by a real build.
    for syntax in [Syntax::Nunjucks, Syntax::Liquid, Syntax::Hugo, Syntax::Askama, Syntax::Astro] {
        assert_eq!(
            syntax.escape(text),
            "&#123;&#123; a &#125;&#125; &#123;% b %&#125; &#123;# c #&#125; &#123; &#125; &amp;&lt;&gt;&quot;'",
            "{syntax:?}"
        );
    }
    // An escape of an escape is not what a second pass would write: `&` in a reference is escaped, so
    // text that already looks like a reference stays text.
    assert_eq!(Syntax::Nunjucks.escape("&#123;"), "&amp;#123;");
    for syntax in [Syntax::Nunjucks, Syntax::Liquid, Syntax::Hugo, Syntax::Askama, Syntax::Astro] {
        let out = syntax.escape("{{{{%%{#}}{{");
        assert!(!out.contains('{'), "{syntax:?}: {out}");
    }
    for syntax in [Syntax::Nunjucks, Syntax::Liquid, Syntax::Hugo, Syntax::Askama, Syntax::Astro] {
        assert!(!syntax.escape("}}}#}%}").contains('}'), "{syntax:?}");
    }
}

/// What a browser makes of the references the escapes write.
fn decode(text: &str) -> String {
    text.replace("&#123;", "{").replace("&#125;", "}").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

fn hostile_site() -> Site {
    let nasty = "{{ a }} {% b %} {# c #} { } & < > \"";
    let body = |text: &str| {
        vec![
            banner(Tag::Header, "Top", nasty),
            Element::new(Tag::Main, "").with_children(vec![
                Element::new(Tag::P, "").with_text(nasty),
                Element::new(Tag::A { href: Href::Url("https://example.com/?a={{b}}&c={%d%}#{#e#}{f}".into()) }, "").with_text(text),
                Element::new(Tag::Img { src: "{{x}}.png".into(), alt: Alt::Text(nasty.into()) }, ""),
            ]),
            banner(Tag::Footer, "", nasty),
        ]
    };
    site(vec![page("index", nasty, body("one {{")), page("two", "Two", body("two {%"))])
}

/// The part of a page file that is the page's own content, as the designer's elements, and the files
/// that are nothing else (the parts).
fn own_content(target: Target, path: &str, text: &str) -> Option<String> {
    let after = |marker: &str| text.split_once(marker).map(|(_, rest)| rest.to_owned());
    match target {
        Target::Eleventy | Target::Jekyll if path.ends_with(".html") && !path.contains('/') => text.splitn(3, "---\n").nth(2).map(str::to_owned),
        Target::Eleventy if path.starts_with("_includes/parts/") => Some(text.to_owned()),
        Target::Jekyll if path.starts_with("_includes/") => Some(text.to_owned()),
        Target::Hugo if path.starts_with("content/") => text.splitn(3, "+++\n").nth(2).map(str::to_owned),
        Target::Hugo if path.starts_with("layouts/partials/") => Some(text.to_owned()),
        Target::Astro if path.starts_with("src/pages/") => {
            after("<Base title={title}>\n").and_then(|rest| rest.strip_suffix("</Base>\n").map(str::to_owned))
        }
        Target::Astro if path.starts_with("src/components/") => Some(text.to_owned()),
        Target::Askama if path.starts_with("templates/parts/") => Some(text.to_owned()),
        Target::Askama if path.starts_with("templates/") && path != "templates/base.html" => {
            after("{% block content %}\n").and_then(|rest| rest.strip_suffix("{% endblock %}\n").map(str::to_owned))
        }
        _ => None,
    }
}

#[test]
fn designers_text_and_addresses_reach_every_engine_as_inert_text() {
    let s = hostile_site();
    let plain = export(&s).expect("exports");
    let plain_pages: Vec<String> = plain.iter().filter(|f| f.path.ends_with(".html")).map(|f| decode(&f.contents)).collect();
    for target in Target::ALL.into_iter().filter(|t| *t != Target::Html) {
        let files = export_target(&s, target).expect("exports");
        let mut checked = 0;
        for f in &files {
            let Some(body) = own_content(target, &f.path, &f.contents) else { continue };
            checked += 1;
            assert!(!body.contains('{') && !body.contains('}'), "{} {}: an unescaped brace:\n{body}", target.id(), f.path);
            assert!(body.contains("&#123;&#123; a &#125;&#125;") || body.contains("&#123;&#123;b"), "{} {}", target.id(), f.path);
            // What a browser reads is what the plain export says: the text, the address and the alt.
            let want = decode(&body);
            assert!(plain_pages.iter().any(|page| page.contains(&want)), "{} {}: not what the plain export writes:\n{want}", target.id(), f.path);
        }
        // Two pages and the parts: three parts (header, footer: two parts) plus two pages.
        assert_eq!(checked, 4, "{}: the pages and the parts were checked", target.id());
    }
}

#[test]
fn text_that_looks_like_front_matter_or_a_fence_stays_text() {
    let mut s = slice::slice_site();
    s.pages[1].body.push(Element::new(Tag::P, "").with_text("---"));
    s.pages[1].body.push(Element::new(Tag::P, "").with_text("+++"));
    for target in [Target::Eleventy, Target::Jekyll, Target::Hugo, Target::Astro, Target::Askama] {
        assert!(export_target(&s, target).is_ok(), "{}", target.id());
    }
    // A `---` line in a page's content is a paragraph's own text, indented by its element.
    let jekyll = export_target(&s, Target::Jekyll).expect("exports");
    assert!(contents(&jekyll, "about.html").contains("<p>---</p>"));
}

// ---- files on disk ----

#[test]
fn write_target_to_creates_the_folders_of_the_files() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("targets-write-{}", std::process::id()));
    let written = write_target_to(&slice::slice_site(), &dir, Target::Astro).expect("writes");
    for f in &written {
        assert_eq!(std::fs::read_to_string(dir.join(&f.path)).expect("reads back"), f.contents, "{}", f.path);
    }
    assert!(dir.join("src/components/SiteHeader.astro").is_file());
}

// ---- builds with the real tools (ignored: none is installed here) ----

/// Whether `tool` runs. A test that needs it says so and passes when it doesn't. `--version` or, as
/// Hugo has it (it has no `--version` flag), `version`.
fn have(tool: &str) -> bool {
    ["--version", "version"].iter().any(|arg| {
        std::process::Command::new(tool)
            .arg(arg)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

fn wanted() -> bool {
    std::env::var_os("WEBCRAFT_BUILD_TARGETS").is_some()
}

fn run(dir: &Path, program: &str, args: &[&str]) {
    let status = std::process::Command::new(program).args(args).current_dir(dir).status().unwrap_or_else(|e| panic!("{program}: {e}"));
    assert!(status.success(), "{program} {args:?} failed in {}", dir.display());
}

/// Whitespace between tags dropped, runs of it folded, the references the escapes write decoded, and
/// the doctype in one case: what two builds of one page may differ in without showing differently.
fn normalise(html: &str) -> String {
    // `&#34;` is how Hugo writes `"`; it is the same character as `&quot;`.
    let decoded = html.replace("&#123;", "{").replace("&#125;", "}").replace("&#34;", "&quot;");
    let folded = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    folded.replace("> <", "><").replace("> ", ">").replace(" <", "<").replace("<!DOCTYPE", "<!doctype")
}

/// The files the tool built for the test site and the hostile site, compared with the plain export.
fn compare(target: Target, built: &Path, site: &Site) {
    for f in export(site).expect("exports").iter().filter(|f| f.path.ends_with(".html")) {
        let got = std::fs::read_to_string(built.join(&f.path)).unwrap_or_else(|e| panic!("{} did not build {}: {e}", target.id(), f.path));
        assert_eq!(normalise(&got), normalise(&f.contents), "{}: {} differs from the plain export", target.id(), f.path);
    }
    assert!(built.join("style.css").is_file(), "{} did not copy style.css", target.id());
}

/// A fresh folder for building `site` (the `n`th of [`build_sites`]) with `target`: one per site, so a
/// second build never meets the first one's output.
fn project(target: Target, site: &Site, n: usize) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("targets-build-{}-{}-{n}", target.id(), std::process::id()));
    write_target_to(site, &dir, target).expect("writes the project");
    dir
}

fn build_sites() -> [Site; 2] {
    [slice::slice_site(), hostile_site()]
}

#[test]
#[ignore = "builds with Eleventy, which must be on the PATH; set WEBCRAFT_BUILD_TARGETS=1"]
fn eleventy_builds_the_plain_pages() {
    if !wanted() || !have("eleventy") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `eleventy` on the PATH are needed");
        return;
    }
    for (n, site) in build_sites().into_iter().enumerate() {
        let dir = project(Target::Eleventy, &site, n);
        run(&dir, "eleventy", &[]);
        compare(Target::Eleventy, &dir.join("_site"), &site);
    }
}

#[test]
#[ignore = "builds with Hugo, which must be on the PATH; set WEBCRAFT_BUILD_TARGETS=1"]
fn hugo_builds_the_plain_pages() {
    if !wanted() || !have("hugo") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `hugo` on the PATH are needed");
        return;
    }
    for (n, site) in build_sites().into_iter().enumerate() {
        let dir = project(Target::Hugo, &site, n);
        run(&dir, "hugo", &[]);
        compare(Target::Hugo, &dir.join("public"), &site);
    }
}

#[test]
#[ignore = "builds with Jekyll, which must be on the PATH; set WEBCRAFT_BUILD_TARGETS=1"]
fn jekyll_builds_the_plain_pages() {
    if !wanted() || !have("jekyll") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `jekyll` on the PATH are needed");
        return;
    }
    for (n, site) in build_sites().into_iter().enumerate() {
        let dir = project(Target::Jekyll, &site, n);
        run(&dir, "jekyll", &["build"]);
        compare(Target::Jekyll, &dir.join("_site"), &site);
    }
}

#[test]
#[ignore = "builds with Astro through npm, which must be on the PATH and installs astro; set WEBCRAFT_BUILD_TARGETS=1"]
fn astro_builds_the_plain_pages() {
    if !wanted() || !have("npm") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `npm` on the PATH are needed");
        return;
    }
    for (n, site) in build_sites().into_iter().enumerate() {
        let dir = project(Target::Astro, &site, n);
        run(&dir, "npm", &["install", "--no-audit", "--no-fund"]);
        run(&dir, "npm", &["run", "build"]);
        compare(Target::Astro, &dir.join("dist"), &site);
    }
}

#[test]
#[ignore = "builds a small Rust program with askama from crates.io, which needs cargo and the network; set WEBCRAFT_BUILD_TARGETS=1"]
fn askama_renders_the_plain_pages() {
    if !wanted() || !have("cargo") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `cargo` on the PATH are needed");
        return;
    }
    for (n, site) in build_sites().into_iter().enumerate() {
        let dir = project(Target::Askama, &site, n);
        let mut main = String::from("use askama::Template;\n");
        let mut writes = String::new();
        for (i, page) in site.pages.iter().enumerate() {
            main.push_str(&format!("#[derive(Template)]\n#[template(path = \"{}.html\")]\nstruct P{i};\n", page.slug));
            writes.push_str(&format!("    std::fs::write(\"built/{}.html\", P{i}.render().expect(\"renders\")).expect(\"writes\");\n", page.slug));
        }
        main.push_str("fn main() {\n    std::fs::create_dir_all(\"built\").expect(\"folder\");\n");
        main.push_str(&writes);
        main.push_str("}\n");
        std::fs::create_dir_all(dir.join("src")).expect("folder");
        std::fs::write(dir.join("src/main.rs"), main).expect("writes main");
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"askama-check\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dependencies]\naskama = \"0.14\"\n\n[workspace]\n",
        )
        .expect("writes Cargo.toml");
        // The pages link style.css from the folder they are in, as the plain ones do.
        std::fs::create_dir_all(dir.join("built")).expect("folder");
        std::fs::copy(dir.join("static/style.css"), dir.join("built/style.css")).expect("copies the stylesheet");
        // Its own build folder: a shared one would hand the second site the first one's binary.
        let status = std::process::Command::new("cargo")
            .args(["run", "--quiet"])
            .current_dir(&dir)
            .env("CARGO_TARGET_DIR", dir.join("target"))
            .status()
            .unwrap_or_else(|e| panic!("cargo: {e}"));
        assert!(status.success(), "cargo run failed in {}", dir.display());
        compare(Target::Askama, &dir.join("built"), &site);
    }
}
