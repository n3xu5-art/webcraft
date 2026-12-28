//! The bar of WC-14c2, WC-14d1 and WC-14d2: a project WebCraft writes for React, Solid, Vue, Svelte or Astro opens as a site that
//! exports again byte for byte the same. Each site the export tests build is written as a project, opened with `open_folder` and
//! exported again to the same target.

use std::path::{Path, PathBuf};

use webcraft_export::OutFile;
use webcraft_export::targets::{Target, export_target};
use webcraft_import::open_folder;
use webcraft_model::{Element, IslandSyntax, Page, Site, Tag};

#[path = "../../export/tests/common/mod.rs"]
mod export_common;
use export_common::{hostile_site, island_site, slice, themed_site, tsx_site};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("project-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn read_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

/// The crate an askama site belongs to: WebCraft writes the templates, and the Rust is the developer's own, which
/// is what tells a folder of templates from any other.
fn crate_of(dir: &Path, target: Target) {
    if target == Target::Askama {
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"site\"\nversion = \"0.0.0\"\n\n[dependencies]\naskama = \"0.14\"\n")
            .expect("writes Cargo.toml");
    }
}

/// The files `site` is exported as for `target`, written to a folder, opened, and exported again.
fn again(site: &Site, target: Target, name: &str) -> (Vec<OutFile>, Vec<OutFile>, Site, webcraft_import::ImportReport) {
    let first = export_target(site, target).expect("exports");
    let dir = scratch(name);
    webcraft_export::write_target_to(site, &dir, target).expect("writes the project");
    crate_of(&dir, target);
    let (back, report, skipped) = open_folder(&dir, read_file).expect("opens as a project");
    assert!(skipped.is_empty(), "{skipped:?}");
    let second = export_target(&back, target).expect("exports again");
    let _ = std::fs::remove_dir_all(&dir);
    (first, second, back, report)
}

fn same(first: &[OutFile], second: &[OutFile], what: &str) {
    let paths = |files: &[OutFile]| files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    assert_eq!(paths(first), paths(second), "{what}: the same files");
    for (a, b) in first.iter().zip(second) {
        assert_eq!(a.contents, b.contents, "{what}: {} differs after opening", a.path);
    }
}

/// The islands and page code `target` writes as they are: what a project can hold and open again. (The
/// others are comments in it, which are not code to keep.)
fn only_own(mut site: Site, own: &[IslandSyntax]) -> Site {
    for page in &mut site.pages {
        let mut todo: Vec<&mut webcraft_model::Element> = page.body.iter_mut().collect();
        while let Some(el) = todo.pop() {
            el.children.retain(|k| !matches!(&k.tag, Tag::Island { syntax, .. } if !own.contains(syntax)));
            todo.extend(el.children.iter_mut());
        }
    }
    site
}

const TARGETS: [Target; 10] = [
    Target::React,
    Target::Solid,
    Target::Vue,
    Target::Svelte,
    Target::Astro,
    Target::Eleventy,
    Target::Jekyll,
    Target::Hugo,
    Target::Askama,
    Target::Zola,
];

#[test]
fn the_test_sites_open_and_export_again_the_same() {
    for target in TARGETS {
        for (i, site) in [slice::slice_site(), hostile_site(), themed_site()].into_iter().enumerate() {
            let (first, second, _, report) = again(&site, target, &format!("plain-{}-{i}", target.id()));
            same(&first, &second, &format!("{} site {i}", target.id()));
            assert_eq!(report.items, Vec::new(), "{} site {i}", target.id());
        }
    }
}

#[test]
fn the_islands_site_without_page_code_opens_and_exports_again_the_same() {
    for (target, own) in [
        (Target::React, IslandSyntax::Jsx),
        (Target::Solid, IslandSyntax::SolidJsx),
        (Target::Vue, IslandSyntax::Vue),
        (Target::Svelte, IslandSyntax::Svelte),
        (Target::Astro, IslandSyntax::Astro),
        (Target::Eleventy, IslandSyntax::Nunjucks),
        (Target::Jekyll, IslandSyntax::Liquid),
        (Target::Hugo, IslandSyntax::GoTemplate),
        (Target::Askama, IslandSyntax::Jinja),
    ] {
        let mut site = only_own(island_site(own), &[own]);
        for page in &mut site.pages {
            page.code = None;
        }
        let (first, second, back, report) = again(&site, target, &format!("islands-{}", target.id()));
        same(&first, &second, &format!("{} islands", target.id()));
        // The one island is reported once, and nothing else is.
        assert_eq!(report.items.len(), 1, "{:?}", report.items);
        assert!(back.pages[0].code.is_none());
    }
}

#[test]
fn a_zola_site_with_html_islands_opens_and_exports_again_the_same() {
    // Zola's templates are Tera, which WebCraft writes no code in: its islands are HTML, which is markup to read
    // again, so nothing is reported.
    let mut site = only_own(island_site(IslandSyntax::Html), &[IslandSyntax::Html]);
    for page in &mut site.pages {
        page.code = None;
    }
    let (first, second, _, report) = again(&site, Target::Zola, "islands-zola");
    same(&first, &second, "zola islands");
    assert_eq!(report.items, Vec::new());
}

#[test]
fn the_tsx_site_opens_and_exports_again() {
    for (target, tsx) in [(Target::React, IslandSyntax::Tsx), (Target::Solid, IslandSyntax::SolidTsx)] {
        let mut site = tsx_site(tsx);
        // A layer name that is not in the markup (no class) can't come back from the code of a page that holds
        // its markup inline, here the name of the shared header, which is the name of its component file.
        for page in &mut site.pages {
            for el in &mut page.body {
                el.name.clear();
            }
        }
        let (first, second, back, report) = again(&site, target, &format!("tsx-{}", target.id()));
        assert_eq!(report.items.len(), 2, "the two pieces of code: {:?}", report.items);
        same(&first, &second, &format!("{} tsx", target.id()));
        assert!(back.pages[0].code.is_some());
    }
}

/// Opens the project `files` (written to a folder) and exports it again to `target`.
fn reopen(files: &[OutFile], target: Target, name: &str) -> Vec<OutFile> {
    let dir = scratch(name);
    for f in files {
        let path = dir.join(&f.path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folders");
        std::fs::write(path, &f.contents).expect("writes the file");
    }
    crate_of(&dir, target);
    let (back, _, skipped) = open_folder(&dir, read_file).expect("opens as a project");
    assert!(skipped.is_empty(), "{skipped:?}");
    let out = export_target(&back, target).expect("exports again");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn a_page_whose_code_holds_markup_of_its_own_settles_after_one_round_and_keeps_its_code() {
    // Code beside the marker (here a button with a handler) comes back as an island among the markup, which
    // the exporter then writes where it was: the page file is what it was, and from then on nothing changes.
    for (target, own, ext) in [
        (Target::React, IslandSyntax::Jsx, "jsx"),
        (Target::Solid, IslandSyntax::SolidJsx, "jsx"),
        (Target::Vue, IslandSyntax::Vue, "vue"),
        (Target::Svelte, IslandSyntax::Svelte, "svelte"),
        (Target::Astro, IslandSyntax::Astro, "astro"),
        (Target::Eleventy, IslandSyntax::Nunjucks, ""),
        (Target::Jekyll, IslandSyntax::Liquid, ""),
        (Target::Hugo, IslandSyntax::GoTemplate, ""),
        (Target::Askama, IslandSyntax::Jinja, ""),
    ] {
        let site = only_own(island_site(own), &[own]);
        let first = export_target(&site, target).expect("exports");
        let once = reopen(&first, target, &format!("settle-1-{}", target.id()));
        let twice = reopen(&once, target, &format!("settle-2-{}", target.id()));
        same(&once, &twice, &format!("{} again", target.id()));
        let page = if ext.is_empty() { "index.html".to_owned() } else { format!("src/pages/Index.{ext}") };
        let (a, b) = (first.iter().find(|f| f.path == page), once.iter().find(|f| f.path == page));
        assert_eq!(a.map(|f| &f.contents), b.map(|f| &f.contents), "{} page file", target.id());
    }
}

/// Page code with no markup of its own, only what a developer writes around the marker (WC-14e3).
fn bare_code(syntax: IslandSyntax) -> webcraft_model::PageCode {
    let source = match syntax {
        IslandSyntax::Astro => "---\nconst count = 5;\n---\n<!-- webcraft:content -->\n",
        IslandSyntax::Nunjucks => {
            "{% extends \"layouts/base.njk\" %}\n{% set count = 5 %}\n{% block content %}\n{# webcraft:content #}\n{% endblock %}\n"
        }
        IslandSyntax::Liquid => "{% assign count = 5 %}\n{% comment %}webcraft:content{% endcomment %}\n",
        IslandSyntax::GoTemplate => "{{/* a page of its own */}}\n{{ define \"main\" }}\n{{/* webcraft:content */}}\n{{ end }}\n",
        _ => "{% extends \"base.html\" %}\n{% import \"macros.html\" as m %}\n{% block content %}\n{# webcraft:content #}\n{% endblock %}\n",
    };
    webcraft_model::PageCode { syntax, source: source.to_owned() }
}

#[test]
fn a_page_with_shared_parts_and_code_opens_and_exports_again_the_same_in_the_five_template_targets() {
    for (target, own) in [
        (Target::Astro, IslandSyntax::Astro),
        (Target::Eleventy, IslandSyntax::Nunjucks),
        (Target::Jekyll, IslandSyntax::Liquid),
        (Target::Hugo, IslandSyntax::GoTemplate),
        (Target::Askama, IslandSyntax::Jinja),
    ] {
        let mut site = only_own(island_site(own), &[own]);
        // No islands: the page is its shared header and its own content, with code around the marker.
        for page in &mut site.pages {
            for el in &mut page.body {
                el.children.retain(|k| !matches!(k.tag, Tag::Ul));
                for kid in &mut el.children {
                    kid.children.retain(|k| !matches!(k.tag, Tag::Island { .. }));
                }
            }
        }
        site.pages[0].code = Some(bare_code(own));
        let (first, second, back, _) = again(&site, target, &format!("coded-{}", target.id()));
        same(&first, &second, &format!("{} with shared parts and page code", target.id()));
        assert!(back.pages[0].code.is_some(), "{}: the page keeps its code", target.id());
        // The shared header is drawn once, by the layout.
        let header = first.iter().filter(|f| !f.path.ends_with(".css")).map(|f| f.contents.matches("Shared header").count()).sum::<usize>();
        assert_eq!(header, 1, "{}: the header's text is in the part once and nowhere else", target.id());
    }
}

#[test]
fn the_islands_golden_site_exports_again_the_same_in_the_five_template_targets_after_one_round() {
    // The page's own markup beside the marker (`<p>Count</p>`) comes back as an element, so the file settles after one
    // round; every file but the page's own is the same at once.
    for (target, own, page) in [
        (Target::Astro, IslandSyntax::Astro, "src/pages/index.astro"),
        (Target::Eleventy, IslandSyntax::Nunjucks, "index.html"),
        (Target::Jekyll, IslandSyntax::Liquid, "index.html"),
        (Target::Hugo, IslandSyntax::GoTemplate, "layouts/index.html"),
        (Target::Askama, IslandSyntax::Jinja, "templates/index.html"),
    ] {
        let site = only_own(island_site(own), &[own]);
        let first = export_target(&site, target).expect("exports");
        let once = reopen(&first, target, &format!("golden-{}", target.id()));
        for (a, b) in first.iter().zip(&once) {
            assert_eq!(a.path, b.path, "{}", target.id());
            if a.path != page {
                assert_eq!(a.contents, b.contents, "{}: {} differs after opening", target.id(), a.path);
            }
        }
        let text = |files: &[OutFile]| files.iter().find(|f| f.path == page).map(|f| f.contents.clone()).unwrap_or_default();
        if target == Target::Askama {
            // The fixture's code has no `{% block title %}`, so the page's title has nowhere to be read from and the
            // file gains one: it settles after one round.
            let twice = reopen(&once, target, "golden-askama-2");
            assert_eq!(text(&once), text(&twice), "askama: the page's own file settles");
        } else {
            assert_eq!(text(&first), text(&once), "{}: the page's own file", target.id());
        }
    }
}

/// A labelled form whose text area has a starting value, including a line break.
fn textarea_site() -> Site {
    let area = Tag::Textarea {
        name: "message".into(),
        id: None,
        required: false,
        placeholder: None,
        value: Some("Hello,\nI would like".into()),
        from: None,
    };
    let form = Element::new(Tag::Form { action: "/contact".into(), flow: None }, "Contact form").with_children(vec![
        Element::new(Tag::Label { control: None }, "Message").with_text("Message").with_children(vec![Element::new(area, "Message")]),
        Element::new(Tag::Submit, "Send").with_text("Send"),
    ]);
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
        name: "Contact".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Contact".into(),
            body: vec![Element::new(Tag::Main, "Content").with_children(vec![form])],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn textarea_value(site: &Site) -> Option<String> {
    let mut todo: Vec<&Element> = site.pages.iter().flat_map(|page| page.body.iter()).collect();
    while let Some(el) = todo.pop() {
        if let Tag::Textarea { value, .. } = &el.tag {
            return value.clone();
        }
        todo.extend(el.children.iter());
    }
    None
}

#[test]
fn a_react_textarea_writes_its_starting_text_as_default_value_and_reads_it_back() {
    let site = textarea_site();
    let (first, second, back, report) = again(&site, Target::React, "textarea-default");
    let page = first.iter().find(|f| f.path == "src/pages/Index.jsx").expect("the page");
    assert!(page.contents.contains("defaultValue=\"Hello,\nI would like\""), "React writes the starting text as defaultValue:\n{}", page.contents);
    assert!(!page.contents.contains("</textarea>"), "the textarea is self-closing:\n{}", page.contents);
    assert_eq!(textarea_value(&back).as_deref(), Some("Hello,\nI would like"), "import reads defaultValue as the starting text");
    assert_eq!(report.items, Vec::new(), "{:?}", report.items);
    same(&first, &second, "react textarea");
}

/// The slice site with a page `notes` whose main content is one Markdown element (#185c).
fn markdown_site() -> Site {
    let mut site = slice::slice_site();
    let mut notes = site.pages[0].clone();
    notes.slug = "notes".to_owned();
    notes.title = "Notes".to_owned();
    notes.code = None;
    // Its own content is the main alone: what follows it isn't shared by every page, so it would be content too.
    let at = notes.body.iter().position(|el| matches!(el.tag, Tag::Main)).expect("a main");
    notes.body.truncate(at + 1);
    let main = notes.body.iter_mut().find(|el| matches!(el.tag, Tag::Main)).expect("a main");
    let mut md = Element::new(Tag::Markdown { flavour: webcraft_model::MarkdownFlavour::Gfm, from: None }, "");
    md.text = Some("## Opening hours\n\n- Monday to Friday\n- **Closed** on Sunday\n\nSee [the map](https://example.com/map).".to_owned());
    main.children = vec![md];
    site.pages.push(notes);
    site
}

#[test]
fn a_markdown_page_is_written_as_markdown_in_a_layout_of_its_wrapper_and_opens_again_the_same() {
    for (target, page, layout, slot, own) in [
        (Target::Jekyll, "notes.md", "_layouts/markdown.html", "{{ content }}", "layout: markdown\ntitle: \"Notes\"\nrender_with_liquid: false\n"),
        (
            Target::Eleventy,
            "notes.md",
            "_includes/layouts/markdown.njk",
            "{% block content %}{{ content | safe }}{% endblock %}",
            "templateEngineOverride: md\n",
        ),
        (Target::Hugo, "content/notes.md", "layouts/_default/markdown.html", "{{ .Content }}", "layout = \"markdown\"\n"),
        (Target::Zola, "content/notes.md", "templates/pages/notes.html", "{{ page.content | safe }}", "template = \"pages/notes.html\"\n"),
    ] {
        let (first, second, back, report) = again(&markdown_site(), target, &format!("markdown-{}", target.id()));
        same(&first, &second, target.id());
        assert_eq!(report.items, Vec::new(), "{}", target.id());
        let file = |path: &str| first.iter().find(|f| f.path == path).map(|f| f.contents.clone());
        assert!(file("notes.html").is_none() && file("content/notes.html").is_none(), "{}: no HTML page beside the Markdown one", target.id());
        let text = file(page).unwrap_or_else(|| panic!("{}: {page}", target.id()));
        assert!(
            text.ends_with("\n## Opening hours\n\n- Monday to Friday\n- **Closed** on Sunday\n\nSee [the map](https://example.com/map).\n"),
            "{text}"
        );
        assert!(text.contains(own), "{}: {own:?} in {text}", target.id());
        let wrapper = file(layout).unwrap_or_else(|| panic!("{}: {layout}", target.id()));
        assert!(wrapper.contains("<main") && wrapper.contains(slot), "{wrapper}");
        // The page reads back as the Markdown element in its main.
        let notes = back.pages.iter().find(|p| p.slug == "notes").expect("notes");
        let main = notes.body.iter().find(|el| matches!(el.tag, Tag::Main)).expect("a main");
        let wanted = "## Opening hours\n\n- Monday to Friday\n- **Closed** on Sunday\n\nSee [the map](https://example.com/map).";
        assert!(
            matches!(main.children.as_slice(), [md] if matches!(md.tag, Tag::Markdown { .. }) && md.text.as_deref() == Some(wanted)),
            "{:?}",
            main.children
        );
    }
}

#[test]
fn markdown_that_another_reader_would_read_differently_stays_an_html_page() {
    let mut site = markdown_site();
    let notes = site.pages.iter_mut().find(|p| p.slug == "notes").expect("notes");
    let main = notes.body.iter_mut().find(|el| matches!(el.tag, Tag::Main)).expect("a main");
    main.children[0].text = Some("Hello <b>raw</b> {{ site.title }}".to_owned());
    for target in [Target::Jekyll, Target::Eleventy, Target::Hugo, Target::Zola] {
        let files = export_target(&site, target).expect("exports");
        let notes_md = files.iter().find(|f| f.path.ends_with("notes.md")).map(|f| f.contents.clone()).unwrap_or_default();
        assert!(!notes_md.contains("raw"), "{}: {notes_md}", target.id());
        assert!(!files.iter().any(|f| f.path.contains("layouts/markdown")), "{}", target.id());
    }
}

#[test]
fn zola_keeps_markdown_with_a_relative_link_in_its_template_since_it_can_t_rewrite_it() {
    // Zola serves `about/`, so export rewrites `about.html` in HTML; inside Markdown it can't, so the page stays HTML.
    let mut site = markdown_site();
    let notes = site.pages.iter_mut().find(|p| p.slug == "notes").expect("notes");
    let main = notes.body.iter_mut().find(|el| matches!(el.tag, Tag::Main)).expect("a main");
    main.children[0].text = Some("See [about us](about.html).".to_owned());
    let zola = export_target(&site, Target::Zola).expect("exports");
    let front = zola.iter().find(|f| f.path == "content/notes.md").expect("notes").contents.clone();
    assert!(front.ends_with("+++\n"), "front matter only: {front}");
    let hugo = export_target(&site, Target::Hugo).expect("exports");
    let page = hugo.iter().find(|f| f.path == "content/notes.md").expect("Hugo keeps its .html addresses").contents.clone();
    assert!(page.ends_with("See [about us](about.html).\n"), "{page}");
}
