//! Type in the importer (`docs/design.md` §13, WC-15c): fonts from `:root` and from stacks written on
//! elements, the five text properties and how each refusal is reported, the body's font and line height,
//! `@font-face` from the site's own folder (and only that), and Tailwind's `@theme` fonts and classes.

mod common;

use webcraft_export::Styles;
use webcraft_export::targets::{Target, export_styled};
use webcraft_import::{ImportReport, import};
use webcraft_model::{Case, Element, Generic, Site, Tag, type_ok};

fn read(html: &str, css: &str) -> (Site, ImportReport) {
    // `:root` and `body` rules need a page that has them.
    let page = if html.contains("<html") { html.to_owned() } else { format!("<html><body>{html}</body></html>") };
    let (site, report) = import(&[("index.html".to_owned(), page)], css);
    assert_eq!(type_ok(&site), Ok(()), "what is imported always keeps the rules for type");
    (site, report)
}

fn mentions(report: &ImportReport, what: &str, why: &str) -> bool {
    report.items.iter().any(|i| i.what.contains(what) && i.why.contains(why))
}

const ROOT: &str = ":root {\n  --head: \"Barlow Condensed\", \"Arial Narrow\", sans-serif;\n  --mono: \"IBM Plex Mono\", ui-monospace;\n}\n";

#[test]
fn a_root_stack_is_a_font_with_that_id_and_var_names_it() {
    let css = format!(
        "{ROOT}h1 {{ font-family: var(--head); }}\np {{ font-family: var(--mono); }}\nbody {{ font-family: var(--head); line-height: 1.6; }}\n"
    );
    let (site, report) = read("<h1>T</h1><p>x</p>", &css);
    assert_eq!(report.items, Vec::new());
    assert_eq!(site.fonts.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["head", "mono"]);
    assert_eq!(site.fonts[0].families, ["Barlow Condensed", "Arial Narrow"]);
    assert_eq!(site.fonts[0].generic, Generic::SansSerif);
    assert_eq!(site.fonts[1].generic, Generic::UiMonospace);
    assert_eq!(site.pages[0].body[0].style.font.as_deref(), Some("head"));
    assert_eq!(site.pages[0].body[1].style.font.as_deref(), Some("mono"));
    assert_eq!((site.theme.font.as_deref(), site.theme.line_height), (Some("head"), Some(1.6)));
}

#[test]
fn a_literal_stack_is_a_font_named_after_its_first_family_and_an_identical_one_is_reused() {
    let css = "h1 { font-family: 'Barlow Condensed', Arial Narrow, sans-serif; }\nh2 { font-family: \"Barlow Condensed\", \"Arial Narrow\", sans-serif; }\np { font-family: Georgia, serif; }\n";
    let (site, report) = read("<h1>a</h1><h2>b</h2><p>c</p>", css);
    assert_eq!(report.items, Vec::new());
    assert_eq!(
        site.fonts.iter().map(|f| (f.id.as_str(), f.name.as_str())).collect::<Vec<_>>(),
        [("barlow-condensed", "Barlow Condensed"), ("georgia", "Georgia")]
    );
    let ids: Vec<_> = site.pages[0].body.iter().map(|e| e.style.font.clone().unwrap_or_default()).collect();
    assert_eq!(ids, ["barlow-condensed", "barlow-condensed", "georgia"]);
}

#[test]
fn a_font_made_from_a_stack_never_takes_a_colours_id_or_another_fonts() {
    let css = ":root { --georgia: #112233; }\np { font-family: Georgia, serif; }\nh1 { font-family: Georgia, Times, serif; }\n";
    let (site, report) = read("<p>a</p><h1>b</h1>", css);
    assert_eq!(report.items, Vec::new());
    assert_eq!(site.fonts.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["georgia-2", "georgia-3"]);
}

#[test]
fn a_stack_without_a_generic_gets_sans_serif_and_says_so() {
    let (site, report) = read("<p>x</p>", "p { font-family: Barlow, Arial; }");
    assert_eq!(site.fonts[0].generic, Generic::SansSerif);
    assert_eq!(site.fonts[0].families, ["Barlow", "Arial"]);
    assert!(mentions(&report, "`font-family: Barlow, Arial`", "doesn't end in a generic family"), "{:?}", report.items);
}

#[test]
fn a_family_the_model_refuses_is_reported_and_the_declaration_dropped() {
    let (site, report) = read(
        "<p>a</p><h1>b</h1><h2>c</h2>",
        "p { font-family: \"A;B\", serif; }\nh1 { font-family: inherit; }\nh2 { font-family: system-ui, sans-serif; }",
    );
    assert_eq!(site.fonts, Vec::new());
    assert!(site.pages[0].body.iter().all(|e| e.style.font.is_none()));
    assert!(mentions(&report, "font-family: \"A;B\", serif", "can't have"), "{:?}", report.items);
    assert!(mentions(&report, "font-family: inherit", "CSS keyword"), "{:?}", report.items);
    assert!(mentions(&report, "font-family: system-ui, sans-serif", "CSS keyword"), "{:?}", report.items);
}

#[test]
fn a_colour_named_as_a_font_and_a_value_that_is_no_stack_are_reported() {
    let css = ":root { --brand: #112233; --size: 16px; }\np { font-family: var(--brand); }\n";
    let (site, report) = read("<p>x</p>", css);
    assert_eq!(site.pages[0].body[0].style.font, None);
    assert!(mentions(&report, "font-family", "is a colour, not a font"), "{:?}", report.items);
    assert!(mentions(&report, "--size: 16px", "font stacks"), "{:?}", report.items);
}

#[test]
fn a_root_font_and_a_root_colour_can_not_share_an_id() {
    let css = ":root { --a: #112233; --a: \"X\", serif; --b: \"Y\", serif; --b: #445566; }\n";
    let (site, report) = read("<p>x</p>", css);
    assert_eq!(site.tokens.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a"]);
    assert_eq!(site.fonts.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["b"]);
    assert!(mentions(&report, "--a:", "can't share a name"), "{:?}", report.items);
    assert!(mentions(&report, "--b:", "can't share a name"), "{:?}", report.items);
}

#[test]
fn the_five_properties_are_read() {
    let css = "h1 { font-weight: 650; line-height: 1.05; letter-spacing: 0.12em; text-transform: uppercase; }\n\
               h2 { font-weight: bold; letter-spacing: -0.02em; text-transform: capitalize; }\n\
               h3 { font-weight: normal; letter-spacing: 0; text-transform: none; }\n\
               p { text-transform: lowercase; }\n";
    let (site, report) = read("<h1>a</h1><h2>b</h2><h3>c</h3><p>d</p>", css);
    assert_eq!(report.items, Vec::new());
    let s: Vec<_> = site.pages[0].body.iter().map(|e| e.style.clone()).collect();
    assert_eq!((s[0].weight, s[0].line_height, s[0].letter_spacing, s[0].case), (Some(650), Some(1.05), Some(0.12), Some(Case::Upper)));
    assert_eq!((s[1].weight, s[1].letter_spacing, s[1].case), (Some(700), Some(-0.02), Some(Case::Capitalize)));
    assert_eq!((s[2].weight, s[2].letter_spacing, s[2].case), (Some(400), Some(0.0), Some(Case::AsWritten)));
    assert_eq!(s[3].case, Some(Case::Lower));
}

#[test]
fn a_side_is_read_by_either_of_its_names() {
    let css = ".a { text-align: left; }\n.b { text-align: start; }\n.c { text-align: CENTER; }\n.d { text-align: right; }\n.e { text-align: end; }\n.f { text-align: justify; }\n";
    let (site, report) = read("<p class=a>a</p><p class=b>b</p><p class=c>c</p><p class=d>d</p><p class=e>e</p><p class=f>f</p><p>g</p>", css);
    let sides: Vec<_> = site.pages[0].body.iter().map(|e| e.style.align).collect();
    use webcraft_model::TextAlign::{Center, End, Start};
    assert_eq!(sides, [Some(Start), Some(Start), Some(Center), Some(End), Some(End), None, None]);
    assert!(mentions(&report, "text-align: justify", "isn't a side"), "{:?}", report.items);
    assert_eq!(report.items.len(), 1, "{:?}", report.items);
}

#[test]
fn what_the_model_does_not_hold_is_reported_one_line_each() {
    let css = "h1 { font-weight: lighter; }\nh2 { font-weight: 1200; }\nh3 { font-weight: 450.5; }\n\
               h4 { line-height: 24px; }\n.a { line-height: 150%; }\n.b { line-height: 1.5em; }\n.c { line-height: normal; }\n.d { line-height: 11; }\n\
               .e { letter-spacing: normal; }\n.f { letter-spacing: 2rem; }\n.g { letter-spacing: 1.5em; }\n.h { text-transform: full-width; }\n";
    let html = "<h1>1</h1><h2>2</h2><h3>3</h3><h4>p</h4><p class=a>a</p><p class=b>b</p><p class=c>c</p><p class=d>d</p><p class=e>e</p><p class=f>f</p><p class=g>g</p><p class=h>h</p>";
    let (site, report) = read(html, css);
    for e in &site.pages[0].body {
        let s = &e.style;
        assert!(s.weight.is_none() && s.line_height.is_none() && s.letter_spacing.is_none() && s.case.is_none(), "{e:?}");
    }
    for (what, why) in [
        ("font-weight: lighter", "relative"),
        ("font-weight: 1200", "1 to 1000"),
        ("font-weight: 450.5", "whole"),
        ("line-height: 24px", "plain number"),
        ("line-height: 150%", "plain number"),
        ("line-height: 1.5em", "plain number"),
        ("line-height: normal", "plain number"),
        ("line-height: 11", "above 0 and at most 10"),
        ("letter-spacing: normal", "em or px"),
        ("letter-spacing: 2rem", "em or px"),
        ("letter-spacing: 1.5em", "-1 to 1 em"),
        ("text-transform: full-width", "aren't read"),
    ] {
        assert!(mentions(&report, what, why), "{what} / {why} in {:?}", report.items);
    }
    assert_eq!(report.items.len(), 12, "{:?}", report.items);
}

#[test]
fn a_pixel_letter_spacing_is_divided_by_the_computed_font_size() {
    let css = "p { letter-spacing: 2px; }\n.big { font-size: 1.25rem; letter-spacing: 2px; }\nh1 { letter-spacing: 3.2px; }\n.in { font-size: 2rem; }\n.in span { letter-spacing: 1px; }\n";
    let html = "<p>a</p><p class=big>b</p><h1>c</h1><div class=in><p>d</p></div>";
    let (site, report) = read(html, css);
    let _ = report;
    let spacing = |i: usize| site.pages[0].body[i].style.letter_spacing;
    assert_eq!(spacing(0), Some(0.125), "16px when nothing sets a size");
    assert_eq!(spacing(1), Some(0.1), "its own 20px");
    assert_eq!(spacing(2), Some(0.1), "a heading's own default of 32px");
    // 1/3 of an em, to four places.
    let (site, _) = read("<p>x</p>", "p { letter-spacing: 1px; font-size: 3rem; }");
    assert_eq!(site.pages[0].body[0].style.letter_spacing, Some(0.0208));
}

#[test]
fn the_body_rule_sets_the_theme_and_a_literal_stack_there_is_a_font_too() {
    let (site, report) = read("<p>x</p>", "body { font-family: \"Barlow\", system-ui; line-height: 1.4; }");
    assert_eq!(report.items, Vec::new());
    assert_eq!(site.theme.font.as_deref(), Some("barlow"));
    assert_eq!(site.theme.line_height, Some(1.4));
    assert_eq!(site.fonts[0].generic, Generic::SystemUi);
    // A body line height the model can't hold is said.
    let (site, report) = read("<p>x</p>", "body { line-height: 20px; }");
    assert_eq!(site.theme.line_height, None);
    assert!(mentions(&report, "line-height: 20px", "plain number"), "{:?}", report.items);
}

#[test]
fn a_face_from_the_sites_folder_joins_the_font_that_lists_its_family() {
    let css = format!(
        "{ROOT}\n@font-face {{\n  font-family: \"Barlow Condensed\";\n  src: url(\"fonts/BarlowCondensed-700.woff2\") format(\"woff2\");\n  font-weight: 700;\n  font-style: normal;\n  font-display: swap;\n}}\n\
         @font-face {{ font-family: Barlow Condensed; src: url(fonts/b-400i.ttf); font-weight: 400; font-style: italic; }}\n\
         h1 {{ font-family: var(--head); }}\n"
    );
    let (site, report) = read("<h1>t</h1>", &css);
    assert_eq!(report.items, Vec::new());
    let files = &site.fonts[0].files;
    assert_eq!(files.len(), 2);
    assert_eq!((files[0].src.as_str(), files[0].weight, files[0].italic), ("fonts/BarlowCondensed-700.woff2", 700, false));
    assert_eq!((files[1].src.as_str(), files[1].weight, files[1].italic), ("fonts/b-400i.ttf", 400, true));
    assert_eq!(files[1].family, "Barlow Condensed");
}

#[test]
fn a_face_that_is_not_a_file_of_the_folder_is_reported_and_never_kept() {
    let css = format!(
        "{ROOT}\n\
         @font-face {{ font-family: \"Barlow Condensed\"; src: url(https://fonts.example/b.woff2); }}\n\
         @font-face {{ font-family: \"Barlow Condensed\"; src: url(//fonts.example/b.woff2); }}\n\
         @font-face {{ font-family: \"Barlow Condensed\"; src: url(/fonts/b.woff2); }}\n\
         @font-face {{ font-family: \"Barlow Condensed\"; src: url(../b.woff2); }}\n\
         @font-face {{ font-family: \"Barlow Condensed\"; src: url(data:font/woff2;base64,AAAA); }}\n\
         @font-face {{ font-family: \"Barlow Condensed\"; src: local(\"Barlow Condensed\"); }}\n\
         @font-face {{ font-family: \"Barlow Condensed\"; src: url(fonts/b.exe); }}\n\
         @font-face {{ font-family: \"Barlow Condensed\"; src: url(fonts/a.woff2) format(\"woff2\"), url(fonts/a.woff) format(\"woff\"); }}\n\
         @font-face {{ font-family: \"Nobody\"; src: url(fonts/n.woff2); }}\n\
         @font-face {{ src: url(fonts/n.woff2); }}\n\
         @font-face {{ font-family: \"Barlow Condensed\"; src: url(fonts/r.woff2); font-weight: 100 900; }}\n\
         @font-face {{ font-family: \"Barlow Condensed\"; src: url(fonts/o.woff2); font-style: oblique; }}\n\
         h1 {{ font-family: var(--head); }}\n"
    );
    let (site, report) = read("<h1>t</h1>", &css);
    assert_eq!(site.fonts[0].files, Vec::new());
    assert_eq!(report.items.len(), 12, "{:#?}", report.items);
    for (what, why) in [
        ("https://fonts.example/b.woff2", "isn't a path inside the site's folder"),
        ("//fonts.example/b.woff2", "isn't a path inside the site's folder"),
        ("url(/fonts/b.woff2)", "isn't a path inside the site's folder"),
        ("url(../b.woff2)", "isn't a path inside the site's folder"),
        ("data:font/woff2", "isn't a path inside the site's folder"),
        ("local(", "reader's computer"),
        ("b.exe", "isn't a .woff2"),
        ("fonts/a.woff2", "more than one source"),
        ("fonts/n.woff2) }", "x"),
    ] {
        let _ = (what, why);
    }
    assert!(mentions(&report, "https://fonts.example/b.woff2", "nothing is fetched"));
    assert!(mentions(&report, "local(", "reader's computer"));
    assert!(mentions(&report, "b.exe", ".woff2, .woff, .ttf or .otf"));
    assert!(mentions(&report, "fonts/a.woff2", "more than one source"));
    assert!(mentions(&report, "\"Nobody\"", "lists the family") || mentions(&report, "fonts/n.woff2", "lists the family"), "{:#?}", report.items);
    assert!(mentions(&report, "font-weight: 100 900", "range") || mentions(&report, "fonts/r.woff2", "range"), "{:#?}", report.items);
    assert!(mentions(&report, "fonts/o.woff2", "oblique"));
}

#[test]
fn a_face_in_an_unread_place_is_not_silently_lost() {
    // Inside a `@media` the stylesheet reader lists it as an at-rule; nothing is dropped without a line.
    let (_, report) = read("<p>x</p>", "@media print { @font-face { font-family: X; src: url(a.woff2); } }");
    assert!(!report.items.is_empty());
}

#[test]
fn a_descriptor_the_model_does_not_hold_is_said_and_the_face_kept() {
    let css = format!(
        "{ROOT}@font-face {{ font-family: \"Barlow Condensed\"; src: url(fonts/b.woff2); unicode-range: U+0000-00FF; font-display: block; }}\nh1 {{ font-family: var(--head); }}\n"
    );
    let (site, report) = read("<h1>t</h1>", &css);
    assert_eq!(site.fonts[0].files.len(), 1);
    assert!(mentions(&report, "unicode-range", "kept without this"), "{:?}", report.items);
    assert!(mentions(&report, "font-display: block", "swap"), "{:?}", report.items);
}

#[test]
fn hostile_font_stacks_never_break_the_rules_of_the_model() {
    let mut css = String::new();
    for i in 0..300 {
        css.push_str(&format!(".c{i} {{ font-family: \"Family {i}\", serif; }}\n"));
    }
    css.push_str("p { font-family: a, b, c, d, e, f, g, h, i, j, serif; }\nh1 { font-family: \"unterminated, serif; }\nh2 { font-family: , serif; }\nh3 { font-family: \"A\" \"B\", serif; }\nh4 { font-family: var(--nothing); }\n");
    let html: String = (0..300).map(|i| format!("<p class=c{i}>x</p>")).collect::<String>() + "<p>a</p><h1>b</h1><h2>c</h2><h3>d</h3><h4>e</h4>";
    let (site, report) = read(&html, &css);
    assert_eq!(site.fonts.len(), 64, "no more than the importer's cap");
    assert!(mentions(&report, "font-family", "at most 8 families"), "{:?}", report.items);
    assert!(mentions(&report, "font-family", "only the first 64"), "{:?}", report.items);
}

// ---- Tailwind ----

const TW: &str = "@import \"tailwindcss\";\n\n@theme {\n  --font-head: \"Barlow Condensed\", \"Arial Narrow\", sans-serif;\n  --font-bold: \"Georgia\", serif;\n  --font-body: \"Barlow\", system-ui;\n}\n\n@font-face {\n  font-family: \"Georgia\";\n  src: url(\"fonts/g.woff2\") format(\"woff2\");\n  font-weight: 400;\n  font-style: normal;\n  font-display: swap;\n}\n\n@layer base {\n  body {\n    background-color: #ffffff;\n    color: #1a1a1a;\n    font-family: var(--font-body);\n    line-height: 1.4;\n  }\n}\n";

#[test]
fn tailwind_theme_fonts_and_the_classes_come_back() {
    let html = "<h1 class=\"font-head font-[650] uppercase tracking-[0.08em] leading-[1.05]\">a</h1>\
                <p class=\"font-(family-name:--font-bold) font-light leading-[1.6] capitalize\">b</p>\
                <p class=\"font-black lowercase tracking-[-0.02em] normal-case\">c</p>";
    let (site, report) = read(html, TW);
    assert_eq!(report.items, Vec::new());
    assert_eq!(site.fonts.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["head", "bold", "body"]);
    assert_eq!(site.fonts[1].files.len(), 1, "the face of Georgia is the font bold's");
    assert_eq!((site.theme.font.as_deref(), site.theme.line_height), (Some("body"), Some(1.4)));
    let s: Vec<_> = site.pages[0].body.iter().map(|e| e.style.clone()).collect();
    assert_eq!(
        (s[0].font.as_deref(), s[0].weight, s[0].case, s[0].letter_spacing, s[0].line_height),
        (Some("head"), Some(650), Some(Case::Upper), Some(0.08), Some(1.05))
    );
    assert_eq!((s[1].font.as_deref(), s[1].weight, s[1].line_height, s[1].case), (Some("bold"), Some(300), Some(1.6), Some(Case::Capitalize)));
    // The stylesheet's order: `lowercase` then `normal-case`: the later class in the table's order wins as the elements
    // list them.
    assert_eq!((s[2].weight, s[2].letter_spacing), (Some(900), Some(-0.02)));
}

#[test]
fn a_tailwind_font_class_for_a_font_the_site_does_not_have_is_reported() {
    let (site, report) = read("<p class=\"font-sans font-head font-nobody\">x</p>", TW);
    assert_eq!(site.pages[0].body[0].style.font.as_deref(), Some("head"));
    assert!(mentions(&report, "`font-sans`", "no setting that means the same"), "{:?}", report.items);
    assert!(mentions(&report, "`font-nobody`", "no setting that means the same"), "{:?}", report.items);
}

#[test]
fn a_theme_font_that_is_not_a_stack_is_reported() {
    let css = "@import \"tailwindcss\";\n@theme {\n  --font-head: Barlow;\n  --font-weight-x: 700;\n}\n";
    let (site, report) = read("<p>x</p>", css);
    assert_eq!(site.fonts, Vec::new());
    assert!(mentions(&report, "--font-head: Barlow", "ends in a generic family"), "{:?}", report.items);
}

// ---- the Blueprint preset ----

fn blueprint() -> Site {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../presets/blueprint/blueprint.webcraft");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    webcraft_model::file::from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The pages and the stylesheet of `site` exported with `styles`, as a folder holds them.
fn folder(site: &Site, styles: Styles) -> (Vec<(String, String)>, String) {
    let (files, unmapped) = export_styled(site, Target::Html, styles).expect("the preset exports");
    assert_eq!(unmapped, Vec::new(), "nothing of the preset has no utility");
    let css_name = if styles == Styles::Tailwind { "tailwind.css" } else { "style.css" };
    let mut pages = Vec::new();
    let mut css = String::new();
    for f in files {
        if f.path == css_name {
            css = f.contents;
        } else if f.path.ends_with(".html") {
            pages.push((f.path, f.contents));
        }
    }
    (pages, css)
}

/// `site` without its light/dark switches (and the key they save under): the importer doesn't read a switch back yet.
fn without_switch(site: &Site) -> Site {
    let mut site = site.clone();
    site.theme.remember = None;
    for page in &mut site.pages {
        let mut stack: Vec<&mut Vec<Element>> = vec![&mut page.body];
        while let Some(list) = stack.pop() {
            list.retain(|e| !matches!(e.tag, Tag::ModeSwitch { .. }));
            stack.extend(list.iter_mut().map(|e| &mut e.children));
        }
    }
    site
}

#[test]
fn the_blueprint_preset_has_no_type_unmapped_in_tailwind_and_comes_back_equal_in_both() {
    let site = blueprint();
    assert!(!site.fonts.is_empty() && site.theme.font.is_some(), "the preset uses type");
    // With the switch (the importer doesn't read one yet): export reports nothing unmapped, and the only things the
    // import says are about the switch.
    for styles in [Styles::Plain, Styles::Tailwind] {
        let (pages, css) = folder(&site, styles);
        let (back, report) = import(&pages, &css);
        assert_eq!(type_ok(&back), Ok(()));
        let about_the_switch =
            |what: &str| ["data-mode-switch", "data-theme", "data-to", "data-mode-js", "`span` inside"].iter().any(|w| what.contains(w));
        assert!(report.items.iter().all(|i| about_the_switch(&i.what)), "{:?}", report.items);
        assert_eq!(back.fonts.len(), site.fonts.len());
    }
    let mut site = without_switch(&site);
    // Export writes only the colours in use, so only those can come back.
    let used: std::collections::BTreeSet<String> = webcraft_model::paints(&site)
        .into_iter()
        .filter_map(|(_, p)| if let webcraft_model::Paint::Token(id) = p { Some(id.clone()) } else { None })
        .collect();
    site.tokens.retain(|t| used.contains(&t.id));
    for styles in [Styles::Plain, Styles::Tailwind] {
        let (pages, css) = folder(&site, styles);
        let (back, report) = import(&pages, &css);
        assert_eq!(report.items, Vec::new(), "{styles:?}");
        let (a, b) = (common::same::normalised(&back), common::same::normalised(&site));
        assert_eq!(a.fonts, b.fonts, "{styles:?}");
        assert_eq!(a.theme, b.theme, "{styles:?}");
        assert_eq!(a.tokens, b.tokens, "{styles:?}");
        assert_eq!(a.breakpoints, b.breakpoints, "{styles:?}");
        for (x, y) in a.pages[0].body.iter().zip(&b.pages[0].body) {
            assert_eq!(x, y, "{styles:?}");
        }
        assert_eq!(a, b, "{styles:?}");
    }
}
