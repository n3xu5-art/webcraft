//! Opening Vue and Svelte projects from their source (WC-14d1): hand-written projects under `tests/projects/`,
//! what each refusal and cap does, and that nothing panics on any text.
//!
//! The round trip of what WebCraft itself writes is in `project_roundtrip.rs`.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use webcraft_import::{FolderError, ImportReport, Opened, open_folder};
use webcraft_model::{Element, IslandSyntax, Page, Tag};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/projects").join(name)
}

fn read_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

fn open(name: &str) -> Opened {
    open_folder(&fixture(name), read_file).expect("opens")
}

/// The tree of a page, one line per element: its tag (islands with their language and source), its name
/// and text, indented by depth.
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

fn whats(report: &ImportReport) -> Vec<String> {
    report.items.iter().map(|i| format!("{}: {}", i.page, i.what)).collect()
}

/// The report's lines that are not the one every island gets.
fn other_than_code(report: &ImportReport) -> Vec<String> {
    report.items.iter().filter(|i| !i.why.starts_with("kept as code")).map(|i| format!("{}: {} ({})", i.page, i.what, i.why)).collect()
}

fn slugs(site: &webcraft_model::Site) -> Vec<&str> {
    site.pages.iter().map(|p| p.slug.as_str()).collect()
}

// ---- the fixture projects ----

#[test]
fn a_vite_vue_app_opens_with_its_code_kept() {
    let (site, report, skipped) = open("vite-vue-ts");
    assert_eq!(skipped, Vec::new());
    // The name is the package's; the title and language are the shell's `index.html`.
    assert_eq!((site.name.as_str(), site.lang.as_str()), ("vite-vue-ts", "en"));
    assert_eq!(slugs(&site), ["index"]);
    let page = &site.pages[0];
    assert_eq!(page.title, "Vue fixture");
    assert_eq!(
        outline(page),
        [
            "Main [Home]",
            "  Heading(1) [Title] \"Vue fixture\"",
            "  P [Intro] \"A page with code in it.\"",
            // `<Card>` was followed: its section is here, holding what the tag held where its `<slot />` is.
            "  Section [Card]",
            "    P \"Inside a card.\"",
            // A directive on the element: the element as a whole, with `{{ }}` inside it.
            "  island Vue template \"<button class=\\\"counter\\\" @click=\\\"count++\\\">Clicked {{ count }} times</button>\"",
            "  Ul [Tips]",
            "    island Vue template \"<li v-for=\\\"tip in tips\\\" :key=\\\"tip\\\">{{ tip }}</li>\"",
            "  island Vue template \"<p v-if=\\\"open\\\" class=\\\"more\\\">More.</p>\"",
            "  island Vue template \"<button @click=\\\"open = !open\\\">Toggle</button>\"",
            // `{{ "…" }}` is a string: its text, braces and all.
            "  P [Note] \"A { brace and a } brace\"",
        ]
    );
    // The page's code is the file without the import of what was followed, the read style block and the markup,
    // which the marker replaces inside `<template>`.
    let code = page.code.as_ref().expect("page code");
    assert_eq!(code.syntax, IslandSyntax::Vue);
    assert_eq!(
        code.source,
        "<script setup lang=\"ts\">\nimport { ref } from \"vue\";\n\nconst count = ref<number>(0);\nconst open = ref<boolean>(false);\nconst tips: string[] = [\"Draw\", \"Export\", \"Own\"];\n</script>\n\n<template>\n  <!-- webcraft:content -->\n</template>\n\n"
    );
    assert_eq!(code.marker_lines(), 1);
    // The scoped block of the page and the plain block of `Card.vue` are in the stylesheet.
    let home = &page.body[0];
    assert!(matches!(&home.layout, webcraft_model::Layout::Stack(s) if s.gap == 16.0 && s.padding == [24.0; 4]), "{:?}", home.layout);
    assert_eq!(home.children[0].style.font_size, Some(32.0));
    assert_eq!(home.children[2].style.background, Some(webcraft_model::Paint::Colour(webcraft_model::Colour::rgb(0xee, 0xf2, 0xf7))));
    let rest = other_than_code(&report);
    assert_eq!(rest.iter().filter(|w| w.contains("its styles now apply to the whole site")).count(), 1, "{rest:?}");
    assert_eq!(report.items.iter().filter(|i| i.what.contains("Vue template code")).count(), 4, "{:?}", whats(&report));
    assert!(report.items.iter().all(|i| i.page == "src/pages/index.vue"), "{:?}", whats(&report));
    assert!(webcraft_model::content_ok(&site).is_ok() && webcraft_model::code_ok(&site).is_ok());
}

#[test]
fn a_nuxt_style_pages_folder_routes_by_file_and_keeps_auto_imported_components_as_code() {
    let (site, report, skipped) = open("nuxt-pages");
    assert_eq!(skipped, Vec::new());
    assert_eq!(slugs(&site), ["index", "about"]);
    // No script: the lone `div` stays an element. `<SiteHeader />` and `<NuxtLink>` import nothing, so they are
    // components the project doesn't name: kept as code.
    assert_eq!(
        outline(&site.pages[0]),
        [
            "Div",
            "  island Vue template \"<SiteHeader />\"",
            "  Main",
            "    Heading(1) \"Nuxt-style app\"",
            "    P \"The home page of a Nuxt-style app.\"",
            "    island Vue template \"<NuxtLink to=\\\"/about\\\">About</NuxtLink>\"",
        ]
    );
    assert!(site.pages.iter().all(|p| p.code.is_none()));
    let rest = other_than_code(&report);
    assert_eq!(rest.len(), 1, "{rest:?}");
    assert!(rest[0].starts_with("pages/blog/[slug].vue: the file") && rest[0].contains("dynamic route"), "{rest:?}");
}

#[test]
fn a_vite_svelte_app_opens_with_its_code_kept() {
    let (site, report, skipped) = open("vite-svelte");
    assert_eq!(skipped, Vec::new());
    assert_eq!((site.name.as_str(), site.lang.as_str()), ("vite-svelte", "en"));
    let page = &site.pages[0];
    assert_eq!(page.title, "Svelte fixture");
    assert_eq!(
        outline(page),
        [
            "Main [Home]",
            "  Heading(1) [Title] \"Svelte fixture\"",
            "  P [Intro] \"A page with code in it.\"",
            // `{@render children?.()}` of `Card.svelte` took the tag's children.
            "  Section [Card]",
            "    P \"Inside a card.\"",
            "  island Svelte \"<button class=\\\"counter\\\" onclick={() => count++}>Clicked {count} times</button>\"",
            "  Ul [Tips]",
            // A block is one island, from `{#` to the end of its `{/…}`.
            "    island Svelte \"{#each tips as tip}\\n  <li>{tip}</li>\\n{/each}\"",
            "  island Svelte \"{#if open}\\n  <p class=\\\"more\\\">More.</p>\\n{/if}\"",
            "  island Svelte \"<button onclick={() => (open = !open)}>Toggle</button>\"",
            "  P [Note] \"A { brace and a } brace\"",
        ]
    );
    let code = page.code.as_ref().expect("page code");
    assert_eq!(code.syntax, IslandSyntax::Svelte);
    assert_eq!(
        code.source,
        "<script>\n\n  let count = $state(0);\n  let open = $state(false);\n  const tips = [\"Draw\", \"Export\", \"Own\"];\n</script>\n\n<!-- webcraft:content -->\n\n"
    );
    let home = &page.body[0];
    assert!(matches!(&home.layout, webcraft_model::Layout::Stack(s) if s.gap == 16.0 && s.padding == [24.0; 4]), "{:?}", home.layout);
    let rest = other_than_code(&report);
    assert_eq!(rest.iter().filter(|w| w.contains("its styles now apply to the whole site")).count(), 1, "{rest:?}");
    assert!(webcraft_model::content_ok(&site).is_ok() && webcraft_model::code_ok(&site).is_ok());
}

#[test]
fn a_sveltekit_routes_folder_routes_by_folder_and_says_the_layout_is_not_read() {
    let (site, report, skipped) = open("sveltekit-routes");
    assert_eq!(skipped, Vec::new());
    // The root is `index`; `(marketing)` is no part of a route; `blog/[slug]` is dynamic.
    assert_eq!(slugs(&site), ["index", "about", "pricing"]);
    assert_eq!(outline(&site.pages[2]), ["Main", "  Heading(1) \"Pricing\""]);
    let rest = other_than_code(&report);
    assert_eq!(rest.len(), 2, "{rest:?}");
    assert!(rest[0].starts_with("src/routes: the layout files") && rest[0].contains("aren't read yet"), "{rest:?}");
    assert!(rest[1].starts_with("src/routes/blog/[slug]/+page.svelte") && rest[1].contains("dynamic route"), "{rest:?}");
}

// ---- a project made on the spot ----

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str, manifest: &str) -> Scratch {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("sfc-projects-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("makes the folder");
        let scratch = Scratch(dir);
        scratch.file("package.json", manifest);
        scratch
    }

    fn vue(name: &str) -> Scratch {
        Scratch::new(name, "{ \"name\": \"scratch\", \"dependencies\": { \"vue\": \"^3.5.0\" } }")
    }

    fn svelte(name: &str) -> Scratch {
        Scratch::new(name, "{ \"name\": \"scratch\", \"dependencies\": { \"svelte\": \"^5.0.0\" } }")
    }

    fn file(&self, rel: &str, text: &str) {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folders");
        std::fs::write(path, text).expect("writes the file");
    }

    fn open(&self) -> Result<Opened, FolderError> {
        open_folder(&self.0, read_file)
    }

    fn page(&self, name: &str) -> Page {
        let (site, ..) = self.open().expect("opens");
        site.pages.into_iter().find(|p| p.slug == name).unwrap_or_else(|| panic!("no page {name}"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const VUE_HOME: &str = "<template>\n  <main><p>Hi</p></main>\n</template>\n";
const SVELTE_HOME: &str = "<main><p>Hi</p></main>\n";

// ---- a starter has no pages folder ----

#[test]
fn a_starter_with_only_an_app_file_has_it_as_its_home_page_in_every_flavour() {
    let vue = Scratch::vue("app-vue");
    vue.file("src/App.vue", VUE_HOME);
    vue.file("src/main.js", "import { createApp } from 'vue';\nimport App from './App.vue';\ncreateApp(App).mount('#app');\n");
    assert_eq!(outline(&vue.page("index")), ["Main", "  P \"Hi\""]);

    let svelte = Scratch::svelte("app-svelte");
    svelte.file("src/App.svelte", SVELTE_HOME);
    assert_eq!(outline(&svelte.page("index")), ["Main", "  P \"Hi\""]);

    let react = Scratch::new("app-react", "{ \"name\": \"scratch\", \"dependencies\": { \"react\": \"^19.0.0\" } }");
    react.file("src/App.jsx", "export default function App() {\n  return <main><p>Hi</p></main>;\n}\n");
    react.file("src/main.jsx", "import App from './App';\n");
    assert_eq!(outline(&react.page("index")), ["Main", "  P \"Hi\""]);
    let solid = Scratch::new("app-solid", "{ \"name\": \"scratch\", \"dependencies\": { \"solid-js\": \"^1.9.0\" } }");
    solid.file("src/App.tsx", "export default function App() {\n  return <main><p>Hi</p></main>;\n}\n");
    assert_eq!(outline(&solid.page("index")), ["Main", "  P \"Hi\""]);

    // A pages folder with a page wins; `App` is only the answer when no folder holds one.
    let both = Scratch::vue("app-and-pages");
    both.file("src/App.vue", VUE_HOME);
    both.file("src/pages/about.vue", VUE_HOME);
    assert_eq!(slugs(&both.open().expect("opens").0), ["about"]);
    // No page and no `App`: the error of its own.
    let none = Scratch::vue("no-app");
    none.file("src/main.js", "");
    assert_eq!(none.open().err(), Some(FolderError::NoProjectPages));
}

#[test]
fn the_first_framework_a_manifest_names_is_read_and_the_others_are_said() {
    // Svelte, Vue, Solid, React: the first wins.
    let dir = Scratch::new(
        "frameworks",
        "{ \"name\": \"mixed\", \"dependencies\": { \"react\": \"^19\", \"vue\": \"^3\", \"svelte\": \"^5\", \"solid-js\": \"^1\" } }",
    );
    dir.file("src/pages/index.svelte", SVELTE_HOME);
    dir.file("src/pages/other.vue", VUE_HOME);
    dir.file("src/pages/third.jsx", "export default function P() { return <main />; }\n");
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(slugs(&site), ["index"]);
    assert_eq!(report.items.len(), 1, "{:?}", report.items);
    assert_eq!(report.items[0].page, "package.json");
    assert!(report.items[0].what.contains("Vue, Solid, React") && report.items[0].why.contains("only Svelte source is read"), "{:?}", report.items);
    // Nuxt is Vue and SvelteKit is Svelte.
    let nuxt = Scratch::new("nuxt", "{ \"dependencies\": { \"nuxt\": \"^4\" } }");
    nuxt.file("pages/index.vue", VUE_HOME);
    assert_eq!(nuxt.open().expect("opens").1.items, Vec::new());
}

// ---- what is a page ----

#[test]
fn a_page_of_a_component_that_cannot_be_read_is_skipped_with_the_reason_and_the_rest_open() {
    let dir = Scratch::vue("unreadable");
    dir.file("src/pages/index.vue", VUE_HOME);
    // Pug: the template can't be read.
    dir.file("src/pages/pug.vue", "<template lang=\"pug\">\nmain\n  p Hi\n</template>\n");
    // No template.
    dir.file("src/pages/none.vue", "<script setup>\nconst a = 1;\n</script>\n");
    // A script `oxc` refuses.
    dir.file("src/pages/broken.vue", "<script setup>\nconst = ;\n</script>\n<template><main /></template>\n");
    // Two templates.
    dir.file("src/pages/two.vue", "<template><main /></template>\n<template><main /></template>\n");
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(slugs(&site), ["index"]);
    let by_page = |page: &str| report.items.iter().filter(|i| i.page == page).map(|i| i.why.clone()).collect::<Vec<_>>();
    assert!(by_page("src/pages/pug.vue")[0].contains("pug") && by_page("src/pages/pug.vue")[0].contains("skipped"), "{:?}", report.items);
    assert!(by_page("src/pages/none.vue")[0].contains("no <template>"), "{:?}", report.items);
    assert!(by_page("src/pages/broken.vue")[0].contains("<script> block can't be read"), "{:?}", report.items);
    assert!(by_page("src/pages/two.vue")[0].contains("more than one <template>"), "{:?}", report.items);
}

#[test]
fn a_block_between_two_pieces_of_svelte_markup_is_refused_but_one_before_or_after_is_not() {
    let dir = Scratch::svelte("between");
    dir.file("src/pages/index.svelte", SVELTE_HOME);
    dir.file("src/pages/split.svelte", "<h1>One</h1>\n<script>\n  let a = 1;\n</script>\n<p>Two</p>\n");
    dir.file("src/pages/split-style.svelte", "<h1>One</h1>\n<style>\n  h1 { color: red; }\n</style>\n<p>Two</p>\n");
    dir.file("src/pages/after.svelte", "<script>\n  let a = 1;\n</script>\n<h1>One</h1>\n<p>Two</p>\n<style>\n  h1 { color: red; }\n</style>\n");
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(slugs(&site), ["index", "after"]);
    let why: Vec<&str> = report.items.iter().filter(|i| i.page.contains("split")).map(|i| i.why.as_str()).collect();
    assert_eq!(why.len(), 2, "{why:?}");
    assert!(why.iter().any(|w| w.contains("<script> block stands between two pieces of markup")), "{why:?}");
    assert!(why.iter().any(|w| w.contains("<style> block stands between two pieces of markup")), "{why:?}");
    let after = site.pages.iter().find(|p| p.slug == "after").expect("after");
    assert_eq!(outline(after), ["Heading(1) \"One\"", "P \"Two\""]);
    assert!(after.code.as_ref().is_some_and(|c| c.source.contains("let a = 1;") && c.marker_lines() == 1));
}

#[test]
fn deep_nesting_in_either_syntax_is_refused_and_reported_not_a_crash() {
    let deep = "<div>".repeat(20_000);
    let blocks = "{#if a}".repeat(15_000);
    let braces = "{{{{".repeat(5_000);
    let dir = Scratch::vue("deep-vue");
    dir.file("src/pages/index.vue", VUE_HOME);
    dir.file("src/pages/deep.vue", &format!("<template>{deep}</template>\n"));
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(slugs(&site), ["index"]);
    assert!(report.items.iter().any(|i| i.page == "src/pages/deep.vue" && i.why.contains("nests more than 256 elements deep")), "{:?}", report.items);

    let dir = Scratch::svelte("deep-svelte");
    dir.file("src/pages/index.svelte", SVELTE_HOME);
    dir.file("src/pages/deep.svelte", &deep);
    dir.file("src/pages/blocks.svelte", &blocks);
    dir.file("src/pages/braces.svelte", &format!("<p>{braces}</p>"));
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(slugs(&site), ["index"]);
    for (page, said) in [("deep", "nests more than 256 elements deep"), ("blocks", "blocks nest more than 256 deep"), ("braces", "levels of braces")]
    {
        let file = format!("src/pages/{page}.svelte");
        assert!(report.items.iter().any(|i| i.page == file && i.why.contains(said)), "{page}: {:?}", report.items);
    }
}

// ---- Svelte's braces ----

#[test]
fn svelte_braces_that_do_not_balance_or_hold_no_expression_are_refused_with_the_reason() {
    let dir = Scratch::svelte("braces");
    dir.file("src/pages/index.svelte", SVELTE_HOME);
    for (name, text, said) in [
        ("open", "<p>{a</p>", "never closed"),
        ("block", "{#if a}<p>x</p>", "block is never closed"),
        ("stray", "<p>x</p>{/if}", "has no block to close"),
        ("else", "<p>x</p>{:else}", "stands outside a block"),
        ("wrong", "{#if a}<p>x</p>{/each}", "doesn't close the block"),
        ("string", "<p>{'a}</p>", "never closed"),
        ("attr", "<p class={a>x</p>", "never closed"),
        // `oxc` refuses what the scanner found.
        ("expr", "<p>{a b}</p>", "can't be read"),
        ("empty", "<p>{}</p>", "can't be read"),
        ("attr-expr", "<p title={a +}>x</p>", "can't be read"),
        ("if-expr", "{#if a b}<p>x</p>{/if}", "can't be read"),
    ] {
        dir.file(&format!("src/pages/{name}.svelte"), text);
        let (site, report, _) = dir.open().expect("opens");
        assert_eq!(slugs(&site), ["index"], "{name}");
        let item = report.items.iter().find(|i| i.page == format!("src/pages/{name}.svelte")).unwrap_or_else(|| panic!("{name}: {:?}", report.items));
        assert!(item.why.contains(said) && item.why.contains("skipped"), "{name}: {:?}", item.why);
        // Out of the way for the next one.
        std::fs::remove_file(dir.0.join(format!("src/pages/{name}.svelte"))).expect("removes its own file");
    }
}

#[test]
fn a_brace_in_a_string_a_template_literal_a_comment_or_a_regular_expression_is_part_of_its_expression() {
    let dir = Scratch::svelte("literals");
    dir.file(
        "src/pages/index.svelte",
        concat!(
            "<main>\n",
            "  <p>{a + \"}\"}</p>\n",
            "  <p>{'{' + b}</p>\n",
            "  <p>{`}${ {x: '}'}.x }}`}</p>\n",
            "  <p>{c /* } */ + d}</p>\n",
            "  <p>{ /}/.test(e) ? 1 : 2}</p>\n",
            "  <p>{ /[}]+/.test(e) ? 1 : 2}</p>\n",
            "  <p>{f / 2}</p>\n",
            "  <p>{\"a}b\"}</p>\n",
            "</main>\n",
        ),
    );
    let page = dir.page("index");
    // `<p>` with one expression and nothing else stays an element; the expression is the island.
    assert_eq!(
        outline(&page),
        [
            "Main",
            "  P",
            "    island Svelte \"{a + \\\"}\\\"}\"",
            "  P",
            "    island Svelte \"{'{' + b}\"",
            "  P",
            "    island Svelte \"{`}${ {x: '}'}.x }}`}\"",
            "  P",
            "    island Svelte \"{c /* } */ + d}\"",
            "  P",
            "    island Svelte \"{ /}/.test(e) ? 1 : 2}\"",
            "  P",
            "    island Svelte \"{ /[}]+/.test(e) ? 1 : 2}\"",
            "  P",
            "    island Svelte \"{f / 2}\"",
            // Only a string literal is text.
            "  P \"a}b\"",
        ]
    );
}

#[test]
fn svelte_tags_and_attributes_become_islands_or_stay_elements_as_the_brief_says() {
    let dir = Scratch::svelte("kinds");
    dir.file(
        "src/pages/index.svelte",
        concat!(
            "<main>\n",
            "  <a href=\"/x\" class='k' data-n=3 hidden>static</a>\n",
            "  <input value={v} />\n",
            "  <p {...rest}>spread</p>\n",
            "  <p {id}>shorthand</p>\n",
            "  <p class=\"a {b}\">mixed value</p>\n",
            "  <input bind:value={v} />\n",
            "  <p class:active={on}>directive</p>\n",
            "  <p use:tip>action</p>\n",
            "  <p>{@html raw}</p>\n",
            "  {@const k = 1}\n",
            "  <svelte:head><title>x</title></svelte:head>\n",
            "  <slot />\n",
            "  {@render children()}\n",
            "  <Foo.Bar />\n",
            "</main>\n",
        ),
    );
    let page = dir.page("index");
    let lines = outline(&page);
    assert!(lines[1].starts_with("  A { href: Url(\"/x\") }"), "{lines:?}");
    for (indent, source) in [
        ("  ", "<input value={v} />"),
        ("  ", "<p {...rest}>spread</p>"),
        ("  ", "<p {id}>shorthand</p>"),
        ("  ", "<p class=\\\"a {b}\\\">mixed value</p>"),
        ("  ", "<input bind:value={v} />"),
        ("  ", "<p class:active={on}>directive</p>"),
        ("  ", "<p use:tip>action</p>"),
        // An expression on its own in a `<p>` is its own island; a tag is one too.
        ("    ", "{@html raw}"),
        ("  ", "{@const k = 1}"),
        ("  ", "<svelte:head><title>x</title></svelte:head>"),
        // `<slot />` and `{@render children()}` mean the slot only in a component being followed.
        ("  ", "<slot />"),
        ("  ", "{@render children()}"),
        ("  ", "<Foo.Bar />"),
    ] {
        let want = format!("{indent}island Svelte \"{source}\"");
        assert!(lines.contains(&want), "{want} in {lines:?}");
    }
    assert!(lines.contains(&"  P".to_owned()), "{lines:?}");
}

// ---- Vue's templates ----

#[test]
fn vue_directives_and_special_tags_become_islands_and_v_pre_makes_everything_inside_static() {
    let dir = Scratch::vue("vue-kinds");
    dir.file(
        "src/pages/index.vue",
        concat!(
            "<template>\n",
            "  <main>\n",
            "    <a href=\"/x\" class=\"k\" hidden>static</a>\n",
            "    <p v-show=\"a\">directive</p>\n",
            "    <p :title=\"t\">bound</p>\n",
            "    <p @click=\"go\">event</p>\n",
            "    <p v-bind=\"obj\">object</p>\n",
            "    <template v-if=\"a\"><p>in a template</p></template>\n",
            "    <component :is=\"c\" />\n",
            "    <slot name=\"x\" />\n",
            "    <slot />\n",
            "    <transition><p>t</p></transition>\n",
            "    <my-widget />\n",
            "    <p v-pre>{{ a }} <b :x=\"1\">raw</b></p>\n",
            "    <p>{{ 'one' }} and {{ n }}</p>\n",
            "    <p>{{ \"only\" }}</p>\n",
            "    <p>{{ unclosed</p>\n",
            "  </main>\n",
            "</template>\n",
        ),
    );
    let page = dir.page("index");
    let lines = outline(&page);
    assert!(lines[1].starts_with("  A { href: Url(\"/x\") }"), "{lines:?}");
    for (i, source) in [
        (2, "<p v-show=\\\"a\\\">directive</p>"),
        (3, "<p :title=\\\"t\\\">bound</p>"),
        (4, "<p @click=\\\"go\\\">event</p>"),
        (5, "<p v-bind=\\\"obj\\\">object</p>"),
        (6, "<template v-if=\\\"a\\\"><p>in a template</p></template>"),
        (7, "<component :is=\\\"c\\\" />"),
        (8, "<slot name=\\\"x\\\" />"),
        (9, "<slot />"),
        (10, "<transition><p>t</p></transition>"),
        (11, "<my-widget />"),
    ] {
        assert_eq!(lines[i], format!("  island Vue template \"{source}\""), "{lines:?}");
    }
    // Inside `v-pre` `{{ a }}` is text and `:x` an attribute, so the paragraph is an element.
    assert_eq!(lines[12], "  P \"{{ a }} raw\"", "{lines:?}");
    // Text mixed with code makes the whole element one island; a string literal alone is its text.
    assert_eq!(lines[13], "  island Vue template \"<p>{{ 'one' }} and {{ n }}</p>\"", "{lines:?}");
    assert_eq!(lines[14], "  P \"only\"", "{lines:?}");
    // An unclosed `{{` is text.
    assert_eq!(lines[15], "  P \"{{ unclosed\"", "{lines:?}");
    assert_eq!(lines.len(), 16, "{lines:?}");
}

#[test]
fn an_unclosed_tag_is_closed_at_its_parents_end_and_the_report_says_so() {
    let dir = Scratch::vue("unclosed");
    dir.file("src/pages/index.vue", "<template>\n  <main>\n    <p>One\n    <p>Two\n  </main>\n</template>\n");
    let (site, report, _) = dir.open().expect("opens");
    // A `<p>` doesn't close a `<p>` here: the second is inside the first, and `</main>` closes both (the content
    // rules then make them siblings).
    assert_eq!(outline(&site.pages[0]), ["Main", "  P \"One\"", "  P \"Two\""]);
    let said: Vec<&String> = report.items.iter().filter(|i| i.why.contains("no closing tag")).map(|i| &i.what).collect();
    assert_eq!(said.len(), 2, "{:?}", report.items);
}

// ---- components ----

#[test]
fn a_component_is_followed_only_when_it_holds_no_code_of_its_own() {
    let dir = Scratch::vue("vue-components");
    dir.file(
        "src/pages/index.vue",
        concat!(
            "<script setup>\n",
            "import Shell from \"../Shell.vue\";\n",
            "import MyNote from \"../MyNote.vue\";\n",
            "import Live from \"../Live.vue\";\n",
            "import Props from \"../Props.vue\";\n",
            "import Icon from \"some-icons\";\n",
            "import \"../a.css\";\n",
            "</script>\n",
            "\n",
            "<template>\n",
            "  <Shell>\n",
            "    <my-note />\n",
            "    <Live />\n",
            "    <Props />\n",
            "    <Icon />\n",
            "    <Shell title=\"x\" />\n",
            "  </Shell>\n",
            "</template>\n",
        ),
    );
    dir.file("src/Shell.vue", "<template>\n  <div class=\"shell\"><h1>Shell</h1><slot /></div>\n</template>\n");
    dir.file("src/MyNote.vue", "<template>\n  <aside><p>A note</p></aside>\n</template>\n");
    dir.file("src/Live.vue", "<script setup>\nconst now = Date.now();\n</script>\n<template><p>live</p></template>\n");
    dir.file("src/Props.vue", "<script setup>\ndefineProps(['a']);\n</script>\n<template><p>props</p></template>\n");
    dir.file("src/a.css", ".shell { padding: 8px; }\n");
    let page = dir.page("index");
    assert_eq!(
        outline(&page),
        [
            "Div [Shell]",
            "  Heading(1) \"Shell\"",
            "  Aside [My note]",
            "    P \"A note\"",
            "  island Vue template \"<Live />\"",
            "  island Vue template \"<Props />\"",
            "  island Vue template \"<Icon />\"",
            "  island Vue template \"<Shell title=\\\"x\\\" />\"",
        ]
    );
    // The imports of what was followed and of the stylesheet are gone; the others stay.
    let code = page.code.expect("page code");
    for stays in ["import Live from \"../Live.vue\";", "import Props from \"../Props.vue\";", "import Icon from \"some-icons\";"] {
        assert!(code.source.contains(stays), "{stays} in {}", code.source);
    }
    for gone in ["import Shell", "import MyNote", "a.css"] {
        assert!(!code.source.contains(gone), "{gone} in {}", code.source);
    }
}

#[test]
fn a_svelte_component_that_takes_its_children_is_followed_and_one_with_any_other_prop_is_not() {
    let dir = Scratch::svelte("svelte-components");
    dir.file(
        "src/pages/index.svelte",
        "<script>\n  import Box from \"../Box.svelte\";\n  import Props from \"../Props.svelte\";\n  import Plain from \"../Plain.svelte\";\n</script>\n\n<main>\n  <Box><p>One</p></Box>\n  <Box />\n  <Props />\n  <Plain />\n  <Box title=\"x\" />\n</main>\n",
    );
    dir.file("src/Box.svelte", "<script>\n  let { children } = $props();\n</script>\n\n<div class=\"box\">{@render children?.()}</div>\n");
    dir.file("src/Props.svelte", "<script>\n  let { children, title } = $props();\n</script>\n\n<div>{title}{@render children?.()}</div>\n");
    dir.file("src/Plain.svelte", "<p>Plain</p>\n");
    let page = dir.page("index");
    assert_eq!(
        outline(&page),
        [
            "Main",
            "  Div [Box]",
            "    P \"One\"",
            "  Div [Box]",
            "  island Svelte \"<Props />\"",
            "  P [Plain] \"Plain\"",
            "  island Svelte \"<Box title=\\\"x\\\" />\"",
        ]
    );
    let code = page.code.expect("page code");
    assert!(
        code.source.contains("import Props from \"../Props.svelte\";")
            && !code.source.contains("import Box")
            && !code.source.contains("import Plain")
    );
}

#[test]
fn a_component_of_another_language_or_from_a_package_is_an_island_and_a_cycle_is_one_too() {
    let dir = Scratch::vue("elsewhere");
    dir.file(
        "src/pages/index.vue",
        "<script setup>\nimport Jsx from \"../Jsx.jsx\";\nimport A from \"../A.vue\";\n</script>\n<template><main><Jsx /><A /></main></template>\n",
    );
    dir.file("src/Jsx.jsx", "export default function Jsx() { return <p>jsx</p>; }\n");
    dir.file("src/A.vue", "<script setup>\nimport B from \"./B.vue\";\n</script>\n<template><div><B /></div></template>\n");
    dir.file("src/B.vue", "<script setup>\nimport A from \"./A.vue\";\n</script>\n<template><div><A /></div></template>\n");
    assert_eq!(outline(&dir.page("index")), ["Main", "  island Vue template \"<Jsx />\"", "  island Vue template \"<A />\""]);

    let svelte = Scratch::svelte("cycle");
    svelte.file("src/pages/index.svelte", "<script>\n  import A from \"../A.svelte\";\n</script>\n<main><A /></main>\n");
    svelte.file("src/A.svelte", "<script>\n  import B from \"./B.svelte\";\n</script>\n<div><B /></div>\n");
    svelte.file("src/B.svelte", "<script>\n  import A from \"./A.svelte\";\n</script>\n<div><A /></div>\n");
    assert_eq!(outline(&svelte.page("index")), ["Main", "  island Svelte \"<A />\""]);
}

// ---- styles ----

#[test]
fn style_blocks_are_read_when_they_are_plain_css_and_say_what_they_cannot_be() {
    let dir = Scratch::vue("styles");
    dir.file(
        "src/pages/index.vue",
        concat!(
            "<template><main class=\"a\"><p class=\"b\">x</p></main></template>\n",
            "<style scoped>\n.a { display: flex; gap: 8px; }\n</style>\n",
            "<style lang=\"scss\">\n.b { color: red; }\n</style>\n",
            "<style>\n.b :deep(i) { color: blue; }\n</style>\n",
            "<style>\n.c { color: v-bind(color); }\n</style>\n",
        ),
    );
    let (site, report, _) = dir.open().expect("opens");
    let page = &site.pages[0];
    // Only the first was read; the others stay in the page's code with the marker.
    let code = page.code.as_ref().expect("page code");
    assert!(
        !code.source.contains(".a { display")
            && code.source.contains("lang=\"scss\"")
            && code.source.contains(":deep(i)")
            && code.source.contains("v-bind(color)"),
        "{}",
        code.source
    );
    assert_eq!(code.marker_lines(), 1);
    let rest = other_than_code(&report);
    assert_eq!(rest.iter().filter(|w| w.contains("now apply to the whole site")).count(), 1, "{rest:?}");
    for why in ["it is written in scss", "it uses `:deep`", "it uses `v-bind(`"] {
        assert!(rest.iter().any(|w| w.contains(why) && w.contains("not read")), "{why} in {rest:?}");
    }
    assert!(matches!(&page.body[0].layout, webcraft_model::Layout::Stack(_)), "{:?}", page.body[0].layout);

    let svelte = Scratch::svelte("styles-svelte");
    svelte.file(
        "src/pages/index.svelte",
        "<main class=\"a\"><p>x</p></main>\n<style>\n  .a { padding: 4px; }\n  :global(body) { margin: 0; }\n</style>\n",
    );
    let (site, report, _) = svelte.open().expect("opens");
    assert!(site.pages[0].code.as_ref().is_some_and(|c| c.source.contains(":global(body)")));
    assert!(other_than_code(&report).iter().any(|w| w.contains("it uses `:global`")), "{:?}", report.items);
}

#[test]
fn a_component_whose_style_block_cannot_be_read_is_an_island_so_the_block_is_not_lost() {
    let dir = Scratch::vue("vue-component-scss");
    dir.file(
        "src/pages/index.vue",
        "<script setup>\nimport Plain from \"../Plain.vue\";\nimport Fancy from \"../Fancy.vue\";\n</script>\n<template>\n  <main><Plain /><Fancy /></main>\n</template>\n",
    );
    dir.file("src/Plain.vue", "<template><p class=\"p\">plain</p></template>\n<style>\n.p { color: red; }\n</style>\n");
    dir.file("src/Fancy.vue", "<template><p class=\"f\">fancy</p></template>\n<style lang=\"scss\">\n.f { color: blue; }\n</style>\n");
    let page = dir.page("index");
    assert_eq!(outline(&page), ["Main", "  P [P] \"plain\"", "  island Vue template \"<Fancy />\""]);
    let code = page.code.expect("page code");
    assert!(code.source.contains("import Fancy from \"../Fancy.vue\";"), "{}", code.source);
    assert!(!code.source.contains("import Plain"), "{}", code.source);
}

// ---- nothing panics ----

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn any_text_as_a_vue_page_opens_or_is_skipped_never_a_crash(text in "(?s).{0,400}") {
        let dir = Scratch::vue("any-vue");
        dir.file("src/pages/index.vue", &text);
        match dir.open() {
            Ok((site, ..)) => {
                prop_assert!(webcraft_model::content_ok(&site).is_ok());
                prop_assert!(webcraft_model::code_ok(&site).is_ok());
            }
            Err(e) => prop_assert_eq!(e, FolderError::NoProjectPages),
        }
    }

    #[test]
    fn any_text_as_a_svelte_page_opens_or_is_skipped_never_a_crash(text in "(?s).{0,400}") {
        let dir = Scratch::svelte("any-svelte");
        dir.file("src/pages/index.svelte", &text);
        match dir.open() {
            Ok((site, ..)) => {
                prop_assert!(webcraft_model::content_ok(&site).is_ok());
                prop_assert!(webcraft_model::code_ok(&site).is_ok());
            }
            Err(e) => prop_assert_eq!(e, FolderError::NoProjectPages),
        }
    }

    #[test]
    fn any_markup_ish_text_as_a_page_gives_a_site_that_passes_the_rules(
        body in prop::collection::vec(prop::sample::select(vec![
            "<p>a</p>", "<div>", "</div>", "{x}", "{{ y }}", "{#if a}", "{/if}", "{:else}", "{@html h}", "<A />", "<b @click=\"f\">", "<b onclick={f}>",
            "</b>", "<slot />", "{@render children()}", "<ul>", "</ul>", "<li v-for=\"i in l\">", "</li>", "<img src=\"a.png\" alt=\"\" />",
            "<a href=\"/x\">", "</a>", "<!-- c -->", "<script>", "</script>", "<style>", "</style>", "text &amp; more", "{'}'}", "<br>", "{`${a}`}",
        ]), 0..30)
    ) {
        for (name, ext, wrap) in [("vue", "vue", true), ("svelte", "svelte", false)] {
            let dir = if wrap { Scratch::vue(&format!("ish-{name}")) } else { Scratch::svelte(&format!("ish-{name}")) };
            let markup = body.concat();
            let text = if wrap { format!("<template>{markup}</template>\n") } else { format!("{markup}\n") };
            dir.file(&format!("src/pages/index.{ext}"), &text);
            if let Ok((site, ..)) = dir.open() {
                prop_assert!(webcraft_model::content_ok(&site).is_ok());
                prop_assert!(webcraft_model::code_ok(&site).is_ok());
            }
        }
    }
}
