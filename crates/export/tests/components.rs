//! The component targets (`export::targets`: React, Solid, Vue, Svelte, Web Components): golden folders
//! for the test site, what each target writes, how designers' text is kept from being read as code in
//! each syntax, and renders with the frameworks' own renderers (ignored unless
//! `WEBCRAFT_BUILD_TARGETS=1`; they need `node` and `npm`, which install what the generated projects name).
//!
//! To update the golden folders after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p
//! webcraft-export --test components` and read every file before committing.

use std::path::{Path, PathBuf};

use webcraft_export::html::Syntax;
use webcraft_export::targets::{Target, export_target};
use webcraft_export::{OutFile, export, write_target_to};
use webcraft_model::{Element, Tag};

mod common;
use common::{banner, build_sites, files_under, golden_dir, have, hostile_site, normalise, page, paths, run, site, slice, wanted};

/// The component targets, and the targets that build with Vite.
const COMPONENTS: [Target; 5] = [Target::React, Target::Solid, Target::Vue, Target::Svelte, Target::WebComponents];
const VITE: [Target; 4] = [Target::React, Target::Solid, Target::Vue, Target::Svelte];

fn contents<'a>(files: &'a [OutFile], path: &str) -> &'a str {
    files.iter().find(|f| f.path == path).map_or_else(|| panic!("no file {path} in {:?}", paths(files)), |f| f.contents.as_str())
}

// ---- golden folders ----

#[test]
fn each_component_target_matches_its_golden_folder() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for target in COMPONENTS {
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

// ---- what each target writes ----

#[test]
fn every_component_target_writes_its_files_for_the_test_site() {
    let site = slice::slice_site();
    let vite = |ext: &str| -> Vec<String> {
        [
            "src/Layout.EXT",
            "src/components/SiteHeader.EXT",
            "src/pages/Index.EXT",
            "src/pages/About.EXT",
            "package.json",
            "vite.config.js",
            "index.html",
            "about.html",
            "src/style.css",
        ]
        .iter()
        .map(|p| p.replace("EXT", ext))
        .collect()
    };
    let want: [(Target, Vec<String>); 5] = [
        (Target::React, vite("jsx")),
        (Target::Solid, vite("jsx")),
        (Target::Vue, vite("vue")),
        (Target::Svelte, vite("svelte")),
        (Target::WebComponents, ["components.js", "index.html", "about.html", "style.css"].map(String::from).to_vec()),
    ];
    let css = export(&site).expect("exports").last().expect("a stylesheet").contents.clone();
    for (target, expected) in want {
        let files = export_target(&site, target).expect("exports");
        assert_eq!(paths(&files), expected, "{}", target.id());
        let sheet = files.iter().find(|f| f.path.ends_with("style.css")).expect("a stylesheet");
        assert_eq!(sheet.contents, css, "{}: the one stylesheet, as the plain export writes it", target.id());
    }
}

#[test]
fn the_shared_header_is_a_component_the_layout_places_and_pages_hold_only_their_content() {
    let site = slice::slice_site();
    let react = export_target(&site, Target::React).expect("exports");
    assert_eq!(
        contents(&react, "src/Layout.jsx"),
        "import SiteHeader from \"./components/SiteHeader.jsx\";\n\nexport default function Layout({ children }) {\n  return (\n    <>\n      <SiteHeader />\n      {children}\n    </>\n  );\n}\n"
    );
    assert!(contents(&react, "src/components/SiteHeader.jsx").contains("<header className=\"site-header\">"));
    assert!(
        contents(&react, "src/pages/About.jsx")
            .starts_with("import Layout from \"../Layout.jsx\";\n\nexport default function About() {\n  return (\n    <Layout>\n      <main")
    );
    assert!(!contents(&react, "src/pages/About.jsx").contains("<header"));
    assert!(contents(&react, "src/pages/Index.jsx").contains("<img src=\"hero.png\" alt=\"A page being drawn on a canvas\" />"));
    let package = contents(&react, "package.json");
    for want in
        ["\"private\": true", "\"react\": \"^19.0.0\"", "\"react-dom\": \"^19.0.0\"", "\"vite\": \"^8.0.0\"", "\"@vitejs/plugin-react\": \"^6.0.0\""]
    {
        assert!(package.contains(want), "{want}: {package}");
    }
    let config = contents(&react, "vite.config.js");
    assert!(config.contains("\"index\": \"index.html\"") && config.contains("\"about\": \"about.html\""), "{config}");
    let shell = contents(&react, "about.html");
    assert!(shell.contains("<title>About</title>") && shell.contains("href=\"/src/style.css\"") && shell.contains("/src/pages/About.jsx"), "{shell}");

    // Solid keeps `class` and reads `props.children`.
    let solid = export_target(&site, Target::Solid).expect("exports");
    assert!(contents(&solid, "src/components/SiteHeader.jsx").contains("<header class=\"site-header\">"));
    assert!(
        contents(&solid, "src/Layout.jsx").contains("export default function Layout(props) {")
            && contents(&solid, "src/Layout.jsx").contains("{props.children}")
    );
    let package = contents(&solid, "package.json");
    assert!(package.contains("\"solid-js\": \"^2.0.0\"") && package.contains("\"@solidjs/vite-plugin\": \"^3.0.0\""), "{package}");

    let vue = export_target(&site, Target::Vue).expect("exports");
    assert_eq!(
        contents(&vue, "src/Layout.vue"),
        "<script setup>\nimport SiteHeader from \"./components/SiteHeader.vue\";\n</script>\n\n<template>\n  <SiteHeader />\n  <slot />\n</template>\n"
    );
    assert!(contents(&vue, "src/components/SiteHeader.vue").starts_with("<template>\n  <header v-pre class=\"site-header\">"));
    assert!(contents(&vue, "src/pages/About.vue").contains("<Layout>\n    <main v-pre"));
    assert!(contents(&vue, "package.json").contains("\"@vitejs/plugin-vue\": \"^6.0.0\""));

    let svelte = export_target(&site, Target::Svelte).expect("exports");
    assert!(contents(&svelte, "src/Layout.svelte").contains("<SiteHeader />\n{@render children?.()}\n"));
    assert!(contents(&svelte, "src/Layout.svelte").contains("let { children } = $props();"));
    assert!(contents(&svelte, "src/pages/Index.svelte").contains("<img src=\"hero.png\" alt=\"A page being drawn on a canvas\" />"));
    assert!(contents(&svelte, "package.json").contains("\"@sveltejs/vite-plugin-svelte\": \"^7.0.0\""));

    let wc = export_target(&site, Target::WebComponents).expect("exports");
    let js = contents(&wc, "components.js");
    assert!(js.contains("part(\"site-header\", `<header class=\"site-header\">"), "{js}");
    assert!(js.contains("this.replaceWith(document.createElement(\"site-header\"), ...this.childNodes);"), "{js}");
    let about = contents(&wc, "about.html");
    assert!(about.contains("<script type=\"module\" src=\"components.js\"></script>\n</head>\n<body>\n<site-layout>\n  <main"), "{about}");
    assert!(about.contains("<link rel=\"stylesheet\" href=\"style.css\">") && !about.contains("<header"), "{about}");
}

#[test]
fn every_project_names_only_what_it_builds_with() {
    let site = slice::slice_site();
    for target in VITE {
        let files = export_target(&site, target).expect("exports");
        let package = contents(&files, "package.json");
        assert!(package.contains("\"private\": true"), "{}", target.id());
        let (deps, dev) = package.split_once("devDependencies").expect("both lists");
        let count = |text: &str| text.matches("\": \"^").count();
        let (n_deps, n_dev) = (count(deps), count(dev));
        let want = match target {
            Target::React | Target::Solid => (2, 2),
            _ => (1, 2),
        };
        assert_eq!((n_deps, n_dev), want, "{}: {package}", target.id());
    }
    let wc = export_target(&site, Target::WebComponents).expect("exports");
    assert!(!paths(&wc).contains(&"package.json"), "Web Components have no build");
}

#[test]
fn a_footer_shared_by_every_page_goes_after_the_content_in_every_component_target() {
    let both = |text: &str| vec![banner(Tag::Header, "Top", "Site"), Element::new(Tag::Main, "").with_text(text), banner(Tag::Footer, "", "End")];
    let s = site(vec![page("index", "One", both("one")), page("two", "Two", both("two"))]);
    let react = export_target(&s, Target::React).expect("exports");
    assert!(contents(&react, "src/Layout.jsx").contains("      <Top />\n      {children}\n      <Footer />\n"));
    assert!(contents(&react, "src/pages/Two.jsx").contains("<Layout>\n      <main>two</main>\n    </Layout>"));
    let solid = export_target(&s, Target::Solid).expect("exports");
    assert!(contents(&solid, "src/Layout.jsx").contains("      <Top />\n      {props.children}\n      <Footer />\n"));
    let vue = export_target(&s, Target::Vue).expect("exports");
    assert!(contents(&vue, "src/Layout.vue").contains("  <Top />\n  <slot />\n  <Footer />\n"));
    let svelte = export_target(&s, Target::Svelte).expect("exports");
    assert!(contents(&svelte, "src/Layout.svelte").contains("<Top />\n{@render children?.()}\n<Footer />\n"));
    let wc = export_target(&s, Target::WebComponents).expect("exports");
    assert!(
        contents(&wc, "components.js")
            .contains("this.replaceWith(document.createElement(\"top\"), ...this.childNodes, document.createElement(\"footer\"));")
            || contents(&wc, "components.js")
                .contains("document.createElement(\"wc-top\"), ...this.childNodes, document.createElement(\"wc-footer\")"),
        "{}",
        contents(&wc, "components.js")
    );
}

#[test]
fn a_site_with_nothing_shared_gets_a_layout_that_only_holds_the_page() {
    let s = site(vec![page("index", "Only", vec![banner(Tag::Header, "Top", "Site"), Element::new(Tag::Main, "").with_text("x")])]);
    for target in COMPONENTS {
        let files = export_target(&s, target).expect("exports");
        assert!(!files.iter().any(|f| f.path.contains("components/")), "{}: {:?}", target.id(), paths(&files));
        assert!(files.iter().any(|f| f.contents.contains("<header")), "{}", target.id());
    }
    let react = export_target(&s, Target::React).expect("exports");
    assert!(contents(&react, "src/Layout.jsx").starts_with("export default function Layout({ children }) {\n  return (\n    <>\n      {children}\n"));
    let vue = export_target(&s, Target::Vue).expect("exports");
    assert_eq!(contents(&vue, "src/Layout.vue"), "<template>\n  <slot />\n</template>\n");
    let wc = export_target(&s, Target::WebComponents).expect("exports");
    assert!(contents(&wc, "components.js").contains("this.replaceWith(...this.childNodes);"));
}

#[test]
fn a_page_with_only_shared_content_is_the_layout_alone() {
    // Every element is shared: the pages have no content of their own.
    let same = || vec![banner(Tag::Header, "Top", "a")];
    let s = site(vec![page("index", "One", same()), page("two", "Two", same())]);
    let svelte = export_target(&s, Target::Svelte).expect("exports");
    assert!(contents(&svelte, "src/pages/Two.svelte").ends_with("<Layout />\n"), "{}", contents(&svelte, "src/pages/Two.svelte"));
    let react = export_target(&s, Target::React).expect("exports");
    assert!(contents(&react, "src/pages/Two.jsx").contains("    <Layout />\n"));
}

#[test]
fn component_names_are_distinct_safe_and_never_the_ones_the_project_uses() {
    let both = |text: &str| {
        vec![
            banner(Tag::Header, "Top", "a"),
            banner(Tag::Footer, "Top", "b"),
            Element::new(Tag::Main, "").with_text(text),
            banner(Tag::Aside, "Layout", "c"),
            banner(Tag::Nav, "Основа", "d"),
            banner(Tag::Section, "../x", "e"),
            banner(Tag::Article, "Transition", "f"),
        ]
    };
    let s = site(vec![
        page("index", "One", both("one")),
        page("layout", "Two", both("two")),
        page("a-b", "Three", both("t")),
        page("ab", "Four", both("f")),
    ]);
    // Leading run: Top, Top; trailing run: Layout, Основа, ../x, Transition.
    for (target, ext) in [(Target::React, "jsx"), (Target::Solid, "jsx"), (Target::Vue, "vue"), (Target::Svelte, "svelte")] {
        let files = export_target(&s, target).expect("exports");
        let names: Vec<&str> = paths(&files).into_iter().filter(|p| p.starts_with("src/components/")).collect();
        let layout_part = format!("src/components/LayoutPart.{ext}");
        assert!(names.contains(&layout_part.as_str()), "{}: {names:?}", target.id());
        assert!(names.contains(&format!("src/components/Top2.{ext}").as_str()), "{}: {names:?}", target.id());
        assert!(names.contains(&format!("src/components/X.{ext}").as_str()), "{}: {names:?}", target.id());
        let pages: Vec<&str> = paths(&files).into_iter().filter(|p| p.starts_with("src/pages/")).collect();
        assert!(pages.contains(&format!("src/pages/LayoutPage.{ext}").as_str()), "{}: {pages:?}", target.id());
        assert_eq!(pages.len(), 4, "{}: {pages:?}", target.id());
        if target == Target::Vue {
            assert!(names.contains(&"src/components/TransitionPart.vue"), "{names:?}");
        }
        for f in &files {
            assert!(!f.path.contains("..") && !f.path.starts_with('/') && !f.path.contains('\\'), "{}: {}", target.id(), f.path);
        }
    }
    // Custom elements: a hyphen, lower case, none of the standard's reserved names, none twice.
    let wc = export_target(&s, Target::WebComponents).expect("exports");
    let js = contents(&wc, "components.js");
    for name in ["wc-top", "top-2", "wc-layout", "wc-nav", "wc-x", "wc-transition"] {
        assert!(js.contains(&format!("part(\"{name}\", ")), "{name}: {js}");
    }
    assert!(js.contains("\"site-layout\""), "{js}");
}

#[test]
fn a_part_that_is_named_like_the_layout_element_leaves_it_alone() {
    let both = |text: &str| vec![banner(Tag::Header, "Site layout", "a"), Element::new(Tag::Main, "").with_text(text)];
    let s = site(vec![page("index", "One", both("one")), page("two", "Two", both("two"))]);
    let wc = export_target(&s, Target::WebComponents).expect("exports");
    let js = contents(&wc, "components.js");
    assert!(js.contains("part(\"site-layout\", ") && js.contains("customElements.define(\n  \"site-layout-2\","), "{js}");
    assert!(contents(&wc, "two.html").contains("<site-layout-2>\n  <main>two</main>\n</site-layout-2>"));
}

#[test]
fn a_component_target_refuses_what_the_plain_export_refuses() {
    let mut s = slice::slice_site();
    s.pages[1].slug = "../etc".into();
    for target in COMPONENTS {
        assert!(matches!(export_target(&s, target), Err(webcraft_export::ExportError::BadSlug(_))), "{}", target.id());
    }
}

#[test]
fn the_new_ids_are_found_and_the_older_ones_still_are() {
    for id in ["react", "solid", "vue", "svelte", "web-components", "html", "eleventy", "hugo", "jekyll", "astro", "askama"] {
        assert_eq!(Target::parse(id).map(Target::id), Some(id));
    }
    assert_eq!(Target::parse("Web-Components"), Some(Target::WebComponents));
    assert_eq!(Target::parse("webcomponents"), None);
}

#[test]
fn write_target_to_writes_every_component_project() {
    for target in COMPONENTS {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("components-write-{}-{}", target.id(), std::process::id()));
        let written = write_target_to(&slice::slice_site(), &dir, target).expect("writes");
        for f in &written {
            assert_eq!(std::fs::read_to_string(dir.join(&f.path)).expect("reads back"), f.contents, "{}", f.path);
        }
    }
}

// ---- escaping per syntax ----

#[test]
fn each_syntax_escapes_for_the_language_its_markup_sits_in() {
    let text = "{{ a }} {% b %} { } ` ${x} \\ $ &<>\"'";
    // HTML escaping first, always.
    let html = "{{ a }} {% b %} { } ` ${x} \\ $ &amp;&lt;&gt;&quot;'";
    assert_eq!(Syntax::Html.escape(text), html);
    // JSX (both) and Svelte: braces as references, which the compiler decodes.
    let braces = "&#123;&#123; a &#125;&#125; &#123;% b %&#125; &#123; &#125; ` $&#123;x&#125; \\ $ &amp;&lt;&gt;&quot;'";
    for syntax in [Syntax::Jsx, Syntax::SolidJsx, Syntax::Svelte] {
        assert_eq!(syntax.escape(text), braces, "{syntax:?}");
    }
    // Vue: v-pre does the work, so the text is only escaped as HTML.
    assert_eq!(Syntax::Vue.escape(text), html);
    // Web Components: a template literal, so `, \ and ${ on top of HTML.
    assert_eq!(Syntax::WebComponent.escape(text), "{{ a }} {% b %} { } \\` \\${x} \\\\ $ &amp;&lt;&gt;&quot;'");
    assert_eq!(Syntax::WebComponent.escape("\\`\\${"), "\\\\\\`\\\\\\${");
    // A reference typed by the designer stays text.
    for syntax in [Syntax::Jsx, Syntax::SolidJsx, Syntax::Svelte] {
        assert_eq!(syntax.escape("&#123;"), "&amp;#123;", "{syntax:?}");
    }
}

#[test]
fn attribute_names_and_void_endings_are_the_syntaxs_own() {
    assert_eq!(Syntax::Jsx.attr_name("class"), "className");
    assert_eq!(Syntax::Jsx.attr_name("for"), "htmlFor");
    assert_eq!(Syntax::Jsx.attr_name("colspan"), "colSpan");
    assert_eq!(Syntax::Jsx.attr_name("href"), "href");
    for syntax in [Syntax::SolidJsx, Syntax::Vue, Syntax::Svelte, Syntax::WebComponent, Syntax::Html] {
        assert_eq!(syntax.attr_name("class"), "class", "{syntax:?}");
    }
    for syntax in [Syntax::Jsx, Syntax::SolidJsx, Syntax::Vue, Syntax::Svelte] {
        assert_eq!(syntax.void_end(), " />", "{syntax:?}");
    }
    for syntax in [Syntax::WebComponent, Syntax::Html, Syntax::Astro] {
        assert_eq!(syntax.void_end(), ">", "{syntax:?}");
    }
    assert_eq!(Syntax::Vue.root_attribute(), Some("v-pre"));
    assert_eq!(Syntax::Jsx.root_attribute(), None);
}

/// A part's or page's own markup in a component file: the elements the designer chose, as written.
fn own_content(target: Target, path: &str, text: &str) -> Option<String> {
    let between = |from: &str, to: &str| text.split_once(from).and_then(|(_, rest)| rest.rsplit_once(to)).map(|(inside, _)| inside.to_owned());
    match target {
        Target::React | Target::Solid if path.starts_with("src/components/") => between("  return (\n", "  );\n}\n"),
        Target::React | Target::Solid if path.starts_with("src/pages/") => between("    <Layout>\n", "    </Layout>\n"),
        Target::Vue if path.starts_with("src/components/") => between("<template>\n", "</template>\n"),
        Target::Vue if path.starts_with("src/pages/") => between("  <Layout>\n", "  </Layout>\n"),
        Target::Svelte if path.starts_with("src/components/") => Some(text.to_owned()),
        Target::Svelte if path.starts_with("src/pages/") => between("<Layout>\n", "</Layout>\n"),
        _ => None,
    }
}

#[test]
fn designers_text_and_addresses_are_never_code_in_any_component_target() {
    let s = hostile_site();
    for target in VITE {
        let files = export_target(&s, target).expect("exports");
        let mut checked = 0;
        for f in &files {
            let Some(body) = own_content(target, &f.path, &f.contents) else { continue };
            checked += 1;
            match target {
                // `{` `}` are code in JSX and Svelte: none stands raw anywhere in the designer's markup.
                Target::React | Target::Solid | Target::Svelte => {
                    assert!(!body.contains('{') && !body.contains('}'), "{} {}: a raw brace:\n{body}", target.id(), f.path);
                    assert!(body.contains("&#123;&#123; a &#125;&#125;") || body.contains("&#123;&#123;b"), "{} {}", target.id(), f.path);
                }
                // Vue reads `{{` only outside v-pre: every top-level element has it, and nothing deeper needs it.
                _ => {
                    let top = body.lines().filter(|l| l.starts_with(if f.path.starts_with("src/pages/") { "    <" } else { "  <" }));
                    let mut roots = 0;
                    for line in top.filter(|l| !l.trim_start().starts_with("</")) {
                        roots += 1;
                        assert!(line.contains(" v-pre"), "{} {}: a top-level element without v-pre: {line}", target.id(), f.path);
                    }
                    assert!(roots >= 1, "{} {}: {body}", target.id(), f.path);
                    assert_eq!(body.matches("v-pre").count(), roots, "{} {}: v-pre only on the roots", target.id(), f.path);
                    assert!(body.contains("{{ a }}") || body.contains("{{b}}"), "{} {}", target.id(), f.path);
                }
            }
        }
        // Two pages and the parts: a header and a footer.
        assert_eq!(checked, 4, "{}: the pages and the parts were checked", target.id());
    }
}

#[test]
fn designers_text_cannot_leave_the_template_literal_of_a_web_component() {
    let nasty = "` ${alert(1)} \\` \\${ </script> `";
    let both = |text: &str| vec![banner(Tag::Header, "Top", nasty), Element::new(Tag::Main, "").with_text(text)];
    let mut s = site(vec![page("index", "One", both("one")), page("two", "Two", both("two"))]);
    s.name = nasty.into();
    let files = export_target(&s, Target::WebComponents).expect("exports");
    let js = contents(&files, "components.js");
    let literal = js.split_once("part(\"top\", `").or_else(|| js.split_once("part(\"wc-top\", `")).expect("the part").1;
    let literal = literal.split_once("`);\n").expect("the literal ends").0;
    // Read it as JavaScript does: a backslash takes the next character, and neither a backtick nor `${`
    // may stand bare.
    let mut chars = literal.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '`' => panic!("a bare backtick ends the literal: {literal}"),
            '$' => assert_ne!(chars.peek(), Some(&'{'), "a bare interpolation: {literal}"),
            _ => {}
        }
    }
    assert!(literal.contains("\\`") && literal.contains("\\${alert(1)}") && literal.contains("\\\\\\`"), "{literal}");
    // The page files are plain HTML: nothing in them is script.
    assert!(!contents(&files, "two.html").contains("alert"), "pages hold only their own content");
}

// ---- renders with the real renderers (ignored: they need node, npm and the network) ----

/// The body of an HTML document, as the plain export writes one.
fn body_of(html: &str) -> &str {
    let after = html.split_once("<body>\n").map_or("", |(_, rest)| rest);
    after.rsplit_once("</body>").map_or(after, |(body, _)| body)
}

/// `html` with every ` name="…"` attribute removed.
fn strip_attribute(html: &str, name: &str) -> String {
    let marker = format!(" {name}=\"");
    let mut out = String::new();
    let mut rest = html;
    while let Some((before, after)) = rest.split_once(&marker) {
        out.push_str(before);
        rest = after.split_once('"').map_or("", |(_, tail)| tail);
    }
    out.push_str(rest);
    out
}

/// `html` with `>` and `"` written as references where HTML lets a renderer leave them bare: both in
/// text, `>` in a double-quoted attribute value.
fn escape_bare_characters(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let (mut in_tag, mut in_quote) = (false, false);
    for c in html.chars() {
        match (c, in_tag, in_quote) {
            ('<', false, _) => in_tag = true,
            ('>', true, false) => in_tag = false,
            ('"', true, _) => in_quote = !in_quote,
            ('>', _, _) => {
                out.push_str("&gt;");
                continue;
            }
            ('"', false, _) => {
                out.push_str("&quot;");
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

/// What a framework's renderer writes that is not content, and what each target's differs in:
/// - React: `<!-- -->` between adjacent text nodes; `/>` ending a void element; `&#x27;` for `'`; and the
///   `<link rel="preload" as="image" href="…">` that React 19 puts before the markup for each `img` it
///   renders (a hint to load the image early, not part of the page).
/// - Solid: `data-hk="…"` hydration keys on elements; `<!--$-->` and `<!--/-->` around dynamic parts; and an
///   empty attribute written bare (`alt`), which HTML reads as `alt=""`: `=""` is dropped on both sides;
///   and a `>` left unescaped inside an attribute value, which HTML allows: written as `&gt;` on both sides.
/// - Vue: `<!--[-->` and `<!--]-->` around a fragment.
/// - Svelte: `/>` ending a void element; `>` and `"` left bare in text and `>` in attribute values (written
///   as references on both sides); `<!---->`, `<!--[-->`, `<!--]-->` and `<!--[!-->` hydration markers.
fn normalise_render(target: Target, html: &str) -> String {
    let mut text = html.to_owned();
    let markers: &[&str] = match target {
        Target::React => &["<!-- -->"],
        Target::Solid => &["<!--$-->", "<!--/-->"],
        Target::Vue => &["<!--[-->", "<!--]-->"],
        Target::Svelte => &["<!---->", "<!--[-->", "<!--]-->", "<!--[!-->"],
        _ => &[],
    };
    for marker in markers {
        text = text.replace(marker, "");
    }
    if target == Target::Solid {
        text = strip_attribute(&text, "data-hk");
    }
    if matches!(target, Target::React | Target::Svelte) {
        text = text.replace("/>", ">").replace("&#x27;", "'");
        while let Some((before, after)) = text.split_once("<link rel=\"preload\" as=\"image\"") {
            let rest = after.split_once('>').map_or("", |(_, tail)| tail).to_owned();
            text = [before, &rest].concat();
        }
    }
    if target == Target::Solid {
        text = text.replace("=\"\"", "");
    }
    if matches!(target, Target::Solid | Target::Svelte) {
        text = escape_bare_characters(&text);
    }
    normalise(&text)
}

/// Writes `site` as a project for `target` into a fresh folder of its own (the `n`th of [`build_sites`]).
fn project(target: Target, site: &webcraft_model::Site, n: usize) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("components-build-{}-{}-{n}", target.id(), std::process::id()));
    write_target_to(site, &dir, target).expect("writes the project");
    dir
}

/// Compares the page bodies in `rendered` with the plain export's.
fn compare(target: Target, rendered: &Path, site: &webcraft_model::Site) {
    for f in export(site).expect("exports").iter().filter(|f| f.path.ends_with(".html")) {
        let got = std::fs::read_to_string(rendered.join(&f.path)).unwrap_or_else(|e| panic!("{} did not render {}: {e}", target.id(), f.path));
        assert_eq!(
            normalise_render(target, &got),
            normalise_render(target, body_of(&f.contents)),
            "{}: {} differs from the plain export",
            target.id(),
            f.path
        );
    }
}

/// The script that renders each page's component with the framework's own server renderer. Vite loads the
/// component with the project's own plugin and compiles it for the server, as a build of the site would.
fn render_script(imports: &str, render: &str) -> String {
    format!(
        "import {{ createServer }} from \"vite\";\nimport {{ mkdirSync, writeFileSync }} from \"node:fs\";\n{imports}\n\
const pages = JSON.parse(process.argv[2]);\n\
const server = await createServer({{ server: {{ middlewareMode: true }}, appType: \"custom\", logLevel: \"error\" }});\n\
mkdirSync(\"rendered\", {{ recursive: true }});\n\
try {{\n  for (const [file, module] of pages) {{\n    const {{ default: Page }} = await server.ssrLoadModule(module);\n    writeFileSync(\"rendered/\" + file, {render});\n  }}\n}} finally {{\n  await server.close();\n}}\n"
    )
}

/// Installs, builds and renders `target` for the test site and the hostile site.
fn vite_check(target: Target, imports: &str, render: &str) {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` on the PATH are needed");
        return;
    }
    for (n, site) in build_sites().into_iter().enumerate() {
        let dir = project(target, &site, n);
        run(&dir, "npm", &["install", "--no-audit", "--no-fund"]);
        run(&dir, "npm", &["run", "build"]);
        for f in export(&site).expect("exports").iter().filter(|f| f.path.ends_with(".html")) {
            assert!(dir.join("dist").join(&f.path).is_file(), "{}: the build wrote no {}", target.id(), f.path);
        }
        let files = export_target(&site, target).expect("exports");
        let modules: Vec<String> =
            files.iter().filter(|f| f.path.starts_with("src/pages/")).map(|f| format!("{:?}", format!("/{}", f.path))).collect();
        let pages: Vec<String> = export(&site)
            .expect("exports")
            .iter()
            .filter(|f| f.path.ends_with(".html"))
            .zip(&modules)
            .map(|(f, module)| format!("[{:?}, {module}]", f.path))
            .collect();
        std::fs::write(dir.join("render.mjs"), render_script(imports, render)).expect("writes the render script");
        run(&dir, "node", &["render.mjs", &format!("[{}]", pages.join(", "))]);
        compare(target, &dir.join("rendered"), &site);
    }
}

#[test]
#[ignore = "builds and renders with React, which npm installs; set WEBCRAFT_BUILD_TARGETS=1"]
fn react_renders_the_plain_pages() {
    vite_check(
        Target::React,
        "import { createElement } from \"react\";\nimport { renderToString } from \"react-dom/server\";",
        "renderToString(createElement(Page))",
    );
}

#[test]
#[ignore = "builds and renders with Solid, which npm installs; set WEBCRAFT_BUILD_TARGETS=1"]
fn solid_renders_the_plain_pages() {
    vite_check(Target::Solid, "import { renderToString } from \"@solidjs/web\";", "renderToString(() => Page({}))");
}

#[test]
#[ignore = "builds and renders with Vue, which npm installs; set WEBCRAFT_BUILD_TARGETS=1"]
fn vue_renders_the_plain_pages() {
    vite_check(
        Target::Vue,
        "import { createSSRApp } from \"vue\";\nimport { renderToString } from \"@vue/server-renderer\";",
        "await renderToString(createSSRApp(Page))",
    );
}

#[test]
#[ignore = "builds and renders with Svelte, which npm installs; set WEBCRAFT_BUILD_TARGETS=1"]
fn svelte_renders_the_plain_pages() {
    // Loaded through Vite, like the components, so both use one copy of Svelte's server runtime.
    vite_check(Target::Svelte, "", "(await server.ssrLoadModule(\"svelte/server\")).render(Page).body");
}

#[test]
#[ignore = "loads the Web Components in jsdom, which npm installs; set WEBCRAFT_BUILD_TARGETS=1"]
fn web_components_render_the_plain_pages() {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` on the PATH are needed");
        return;
    }
    // The DOM library goes in a folder of the test's own, not in the site (it has no package.json).
    let tools = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("components-build-web-components-tools-{}", std::process::id()));
    std::fs::create_dir_all(&tools).expect("folder");
    std::fs::write(
        tools.join("package.json"),
        "{\n  \"private\": true,\n  \"type\": \"module\",\n  \"dependencies\": {\n    \"jsdom\": \"^31.0.0\"\n  }\n}\n",
    )
    .expect("writes package.json");
    run(&tools, "npm", &["install", "--no-audit", "--no-fund"]);
    // Each page is loaded twice into jsdom, so one serialiser writes both: as the site is, with
    // `components.js` run on it, and as the plain export is.
    std::fs::write(
        tools.join("render.mjs"),
        "import { JSDOM } from \"jsdom\";\nimport { mkdirSync, readFileSync, writeFileSync } from \"node:fs\";\n\
const [dir, plainDir, ...files] = process.argv.slice(2);\n\
const script = readFileSync(dir + \"/components.js\", \"utf8\");\n\
mkdirSync(dir + \"/rendered\", { recursive: true });\n\
mkdirSync(dir + \"/rendered-plain\", { recursive: true });\n\
for (const file of files) {\n\
  const dom = new JSDOM(readFileSync(dir + \"/\" + file, \"utf8\"), { runScripts: \"outside-only\" });\n\
  dom.window.eval(script);\n\
  writeFileSync(dir + \"/rendered/\" + file, dom.window.document.body.innerHTML);\n\
  const plain = new JSDOM(readFileSync(plainDir + \"/\" + file, \"utf8\"));\n\
  writeFileSync(dir + \"/rendered-plain/\" + file, plain.window.document.body.innerHTML);\n\
}\n",
    )
    .expect("writes the render script");
    for (n, site) in build_sites().into_iter().enumerate() {
        let dir = project(Target::WebComponents, &site, n);
        let plain_dir = dir.join("plain");
        write_target_to(&site, &plain_dir, Target::Html).expect("writes the plain export");
        let names: Vec<String> = export(&site).expect("exports").iter().filter(|f| f.path.ends_with(".html")).map(|f| f.path.clone()).collect();
        let mut args = vec!["render.mjs".to_owned(), dir.display().to_string(), plain_dir.display().to_string()];
        args.extend(names.clone());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        run(&tools, "node", &args);
        for name in names {
            let got = std::fs::read_to_string(dir.join("rendered").join(&name)).expect("rendered");
            let want = std::fs::read_to_string(dir.join("rendered-plain").join(&name)).expect("rendered");
            assert_eq!(normalise(&got), normalise(&want), "web-components: {name} differs from the plain export");
        }
    }
}

// ---- a React project with an island and page code (WC-14b1) ----

/// A site whose first page holds page code (a `useState` counter) and a JSX island (a loop that makes
/// list items), and a Vue island that React can only keep as a comment; the second page is plain.
fn react_island_site() -> webcraft_model::Site {
    let loop_ = "{[1, 2, 3].map((n) => (\n  <li key={n}>Item {n}</li>\n))}";
    let list = Element::new(Tag::Ul, "List").with_children(vec![
        Element::new(Tag::Island { syntax: webcraft_model::IslandSyntax::Jsx, source: loop_.into() }, "Loop"),
        Element::new(Tag::Island { syntax: webcraft_model::IslandSyntax::Vue, source: "<li v-for=\"n in 3\">{{ n }}</li>".into() }, "Vue loop"),
    ]);
    let main = Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::Heading(1), "").with_text("Counting"), list]);
    let mut index = page("index", "Home", vec![main]);
    index.code = Some(webcraft_model::PageCode {
        syntax: webcraft_model::IslandSyntax::Jsx,
        source: "import { useState } from \"react\";\n\nexport default function Page() {\n  const [count, setCount] = useState(5);\n  return (\n    <div>\n      <button onClick={() => setCount(count + 1)}>Count {count}</button>\n      {/* webcraft:content */}\n    </div>\n  );\n}\n".into(),
    });
    let about = page("about", "About", vec![Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::P, "").with_text("Plain.")])]);
    site(vec![index, about])
}

#[test]
#[ignore = "builds and renders a React project with an island and page code, which npm installs; set WEBCRAFT_BUILD_TARGETS=1"]
fn react_builds_and_renders_a_project_with_an_island_and_page_code() {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` on the PATH are needed");
        return;
    }
    let site = react_island_site();
    let dir = project(Target::React, &site, 2);
    // The page file is the code with the markup where the marker was; the island is written as it is.
    let page_file = std::fs::read_to_string(dir.join("src/pages/Index.jsx")).expect("the page file");
    assert!(page_file.contains("useState(5)") && page_file.contains("<li key={n}>Item {n}</li>"), "{page_file}");
    assert!(page_file.contains("{/* webcraft: Vue template code kept in the site file */}") && !page_file.contains("v-for"), "{page_file}");
    run(&dir, "npm", &["install", "--no-audit", "--no-fund"]);
    run(&dir, "npm", &["run", "build"]);
    for file in ["index.html", "about.html"] {
        assert!(dir.join("dist").join(file).is_file(), "the build wrote no {file}");
    }
    // Rendered by React's own server renderer, through Vite, as a build of the site would load it.
    let script = render_script(
        "import { createElement } from \"react\";\nimport { renderToString } from \"react-dom/server\";",
        "renderToString(createElement(Page))",
    );
    std::fs::write(dir.join("render.mjs"), script).expect("writes the render script");
    run(&dir, "node", &["render.mjs", "[[\"index.html\", \"/src/pages/Index.jsx\"], [\"about.html\", \"/src/pages/About.jsx\"]]"]);
    let index = std::fs::read_to_string(dir.join("rendered/index.html")).expect("rendered index").replace("<!-- -->", "");
    assert!(index.contains("<button>Count 5</button>"), "{index}");
    assert!(index.contains("<h1>Counting</h1>"), "{index}");
    for n in 1..=3 {
        assert!(index.contains(&format!("<li>Item {n}</li>")), "item {n} in {index}");
    }
    assert!(!index.contains("webcraft") && !index.contains("v-for"), "{index}");
    let about = std::fs::read_to_string(dir.join("rendered/about.html")).expect("rendered about");
    assert!(about.contains("<p>Plain.</p>"), "{about}");
}

// ---- a Vue project with an island and page code (WC-14d1) ----

/// A site whose first page holds page code (a counter and a list of items) and a Vue island (a loop over
/// them), next to a heading and a paragraph whose text holds `{{`; the second page is plain.
fn vue_island_site() -> webcraft_model::Site {
    let list = Element::new(Tag::Ul, "List").with_children(vec![Element::new(
        Tag::Island {
            syntax: webcraft_model::IslandSyntax::Vue,
            source: "<li v-for=\"item in items\" :key=\"item.id\">\n  {{ item.name }}\n</li>".into(),
        },
        "Loop",
    )]);
    let main = Element::new(Tag::Main, "").with_children(vec![
        Element::new(Tag::Heading(1), "").with_text("Counting"),
        Element::new(Tag::P, "").with_text("Literal {{ braces }} stay"),
        list,
    ]);
    let mut index = page("index", "Home", vec![main]);
    index.code = Some(webcraft_model::PageCode {
        syntax: webcraft_model::IslandSyntax::Vue,
        source: "<script setup>\nimport { ref } from \"vue\";\nconst count = ref(5);\nconst items = [{ id: 1, name: \"One\" }, { id: 2, name: \"Two\" }, { id: 3, name: \"Three\" }];\n</script>\n\n<template>\n  <div>\n    <button @click=\"count++\">Count {{ count }}</button>\n    <!-- webcraft:content -->\n  </div>\n</template>\n".into(),
    });
    let about = page("about", "About", vec![Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::P, "").with_text("Plain.")])]);
    site(vec![index, about])
}

#[test]
#[ignore = "builds and renders a Vue project with an island and page code, which npm installs; set WEBCRAFT_BUILD_TARGETS=1"]
fn vue_builds_and_renders_a_project_whose_island_is_compiled_and_whose_braces_stay_text() {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` on the PATH are needed");
        return;
    }
    let site = vue_island_site();
    let dir = project(Target::Vue, &site, 3);
    // The island is outside every `v-pre` element, so Vue compiles it; the paragraph is inside one.
    let page_file = std::fs::read_to_string(dir.join("src/pages/Index.vue")).expect("the page file");
    assert!(
        page_file.contains("<main>") && page_file.contains("<p v-pre>Literal {{ braces }} stay</p>") && page_file.contains("<ul>"),
        "{page_file}"
    );
    run(&dir, "npm", &["install", "--no-audit", "--no-fund"]);
    run(&dir, "npm", &["run", "build"]);
    for file in ["index.html", "about.html"] {
        assert!(dir.join("dist").join(file).is_file(), "the build wrote no {file}");
    }
    // Rendered by Vue's own server renderer, through Vite, as a build of the site would load it.
    let script = render_script(
        "import { createSSRApp } from \"vue\";\nimport { renderToString } from \"vue/server-renderer\";",
        "await renderToString(createSSRApp(Page))",
    );
    std::fs::write(dir.join("render.mjs"), script).expect("writes the render script");
    run(&dir, "node", &["render.mjs", "[[\"index.html\", \"/src/pages/Index.vue\"], [\"about.html\", \"/src/pages/About.vue\"]]"]);
    let index = std::fs::read_to_string(dir.join("rendered/index.html")).expect("rendered index");
    let index: String = index.replace("<!--[-->", "").replace("<!--]-->", "");
    assert!(index.contains("<button>Count 5</button>"), "{index}");
    assert_eq!(index.matches("<li").count(), 3, "{index}");
    for name in ["One", "Two", "Three"] {
        assert!(index.contains(name), "{name} in {index}");
    }
    assert!(index.contains("Literal {{ braces }} stay"), "{index}");
    assert!(!index.contains("v-for") && !index.contains("webcraft"), "{index}");
    let about = std::fs::read_to_string(dir.join("rendered/about.html")).expect("rendered about");
    assert!(about.contains("<p>Plain.</p>"), "{about}");
}

// ---- TypeScript projects (WC-14c1) ----

/// Installs and builds the TypeScript project of `target` for [`common::tsx_site`] of `tsx`, and checks it
/// with `tsc --noEmit`: the page code's typed `useState<number>` (or signal) and typed prop, the layout and
/// the part must all type-check. Returns the folder.
fn typescript_project(target: Target, tsx: webcraft_model::IslandSyntax) -> PathBuf {
    let site = common::tsx_site(tsx);
    let dir = project(target, &site, 3);
    assert!(dir.join("tsconfig.json").is_file() && dir.join("src/pages/Index.tsx").is_file(), "{:?}", files_under(&dir));
    run(&dir, "npm", &["install", "--no-audit", "--no-fund"]);
    run(&dir, "npm", &["run", "build"]);
    for file in ["index.html", "about.html"] {
        assert!(dir.join("dist").join(file).is_file(), "{}: the build wrote no {file}", target.id());
    }
    run(&dir, "npx", &["--no-install", "tsc", "--noEmit"]);
    dir
}

#[test]
#[ignore = "builds a React TypeScript project with Vite, type-checks it with tsc and renders it; npm installs them; set WEBCRAFT_BUILD_TARGETS=1"]
fn react_typescript_project_builds_type_checks_and_renders() {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` on the PATH are needed");
        return;
    }
    let dir = typescript_project(Target::React, webcraft_model::IslandSyntax::Tsx);
    let script = render_script(
        "import { createElement } from \"react\";\nimport { renderToString } from \"react-dom/server\";",
        "renderToString(createElement(Page))",
    );
    std::fs::write(dir.join("render.mjs"), script).expect("writes the render script");
    run(&dir, "node", &["render.mjs", "[[\"index.html\", \"/src/pages/Index.tsx\"], [\"about.html\", \"/src/pages/About.tsx\"]]"]);
    let index = std::fs::read_to_string(dir.join("rendered/index.html")).expect("rendered index").replace("<!-- -->", "");
    assert!(index.contains("<button>Clicks 0</button>"), "{index}");
    assert!(index.contains("<h1>Typed</h1>") && index.contains("Shared header"), "{index}");
    for n in 1..=3 {
        assert!(index.contains(&format!("<li>Item {n}</li>")), "item {n} in {index}");
    }
    assert!(!index.contains("webcraft"), "{index}");
    let about = std::fs::read_to_string(dir.join("rendered/about.html")).expect("rendered about");
    assert!(about.contains("<p>Plain.</p>") && about.contains("Shared header"), "{about}");
}

#[test]
#[ignore = "builds a Solid TypeScript project with Vite and type-checks it with tsc; npm installs them; set WEBCRAFT_BUILD_TARGETS=1"]
fn solid_typescript_project_builds_and_type_checks() {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` on the PATH are needed");
        return;
    }
    typescript_project(Target::Solid, webcraft_model::IslandSyntax::SolidTsx);
}
