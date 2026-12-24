//! WC-25a: the onion profile's output rules. Each rule has a shape that breaks it and one that is allowed beside it; a site with no
//! profile reports none of them; export refuses a site that breaks one, naming the first; and under the profile the light and dark
//! switch has no button, no `mode.js` and no `data-theme` rules, and every page carries the policy of `docs/design.md` §21.1.
//!
//! To update the golden folder after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test profile` and
//! read the diff.

use std::path::PathBuf;

use webcraft_export::targets::{Target, export_target};
use webcraft_export::{ExportError, Problem, check, export};
use webcraft_model::{
    Alt, Backend, Colour, Element, Font, FontFile, Generic, Href, IslandSyntax, Page, PageCode, Paint, Profile, Provider, ProviderKind, RuleId, Site,
    Tag, Theme, Token, VideoHost, VideoLoad,
};

fn island(source: &str) -> Element {
    Element::new(Tag::Island { syntax: IslandSyntax::Html, source: source.to_owned() }, "Island")
}

fn site_with(profile: Profile, body: Vec<Element>) -> Site {
    let tokens = vec![
        Token {
            id: "page".into(),
            name: "Page".into(),
            light: Colour::rgb(0xff, 0xff, 0xff),
            dark: Some(Colour::rgb(0x12, 0x12, 0x12)),
            role: Default::default(),
        },
        Token {
            id: "text".into(),
            name: "Text".into(),
            light: Colour::rgb(0x1a, 0x1a, 0x1a),
            dark: Some(Colour::rgb(0xe8, 0xe8, 0xe8)),
            role: Default::default(),
        },
    ];
    let mut main = vec![Element::new(Tag::Heading(1), "Title").with_text("Home")];
    main.extend(body);
    Site {
        style_island: None,
        name: "Hidden".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Main, "Main").with_children(main)],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens,
        fonts: vec![],
        theme: Theme { font: None, line_height: None, remember: None, page: Paint::Token("page".into()), text: Paint::Token("text".into()) },
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile,
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
    }
}

fn onion(body: Vec<Element>) -> Site {
    site_with(Profile::Onion, body)
}

/// The profile's problems, as (rule, path).
fn found(site: &Site) -> Vec<(RuleId, Vec<usize>)> {
    check(site)
        .into_iter()
        .filter_map(|p| match p {
            Problem::Profile { rule, path, .. } => Some((rule, path)),
            _ => None,
        })
        .collect()
}

fn img(src: &str) -> Element {
    Element::new(Tag::Img { src: src.to_owned(), alt: Alt::Text("A picture".into()) }, "Picture")
}

fn video() -> Element {
    Element::new(
        Tag::Video { host: VideoHost::YouTube, id: "YbJOTdZBX1g".into(), title: "Clip".into(), poster: None, load: VideoLoad::Player },
        "Clip",
    )
}

fn form(action: &str) -> Element {
    Element::new(Tag::Form { action: action.to_owned(), flow: None }, "Contact")
        .with_children(vec![Element::new(Tag::Submit, "Send").with_text("Send")])
}

#[test]
fn an_html_island_with_a_script_or_a_handler_breaks_no_script_and_a_plain_one_does_not() {
    for broken in [
        "<script>alert(1)</script>",
        "<p>x</p><SCRIPT src=\"a.js\"></SCRIPT>",
        "<button onclick=\"go()\">Go</button>",
        "<img src=a.png ONERROR = x()>",
        "<a href=\"javascript:alert(1)\">x</a>",
        "<a href=\" java\nscript:alert(1)\">x</a>",
    ] {
        assert_eq!(found(&onion(vec![island(broken)])), [(RuleId::NoScript, vec![0, 1])], "{broken}");
    }
    for allowed in [
        "<p>Come on = fun, once = twice</p>",
        "<p class=\"one\">A <a href=\"https://other.example/x\">link</a> and <a href=\"/about\">another</a></p>",
        "<ul><li>One</li></ul><img src=\"images/a.png\" alt=\"A\">",
    ] {
        assert_eq!(found(&onion(vec![island(allowed)])), [], "{allowed}");
    }
}

#[test]
fn code_in_another_syntax_and_page_code_break_no_script() {
    let jsx = Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: "<Counter />".into() }, "Counter");
    assert_eq!(found(&onion(vec![jsx])), [(RuleId::NoScript, vec![0, 1])]);
    let mut site = onion(vec![]);
    site.pages[0].code = Some(PageCode { syntax: IslandSyntax::Astro, source: "---\n---\n<!-- webcraft:content -->".into() });
    assert_eq!(found(&site), [(RuleId::NoScript, vec![])]);
    site.pages[0].code = None;
    assert_eq!(found(&site), []);
}

#[test]
fn a_video_breaks_no_script_and_a_picture_does_not() {
    assert_eq!(found(&onion(vec![video()])), [(RuleId::NoScript, vec![0, 1])]);
    assert_eq!(found(&onion(vec![img("images/a.png")])), []);
}

#[test]
fn another_origin_breaks_no_other_origin_in_images_forms_fonts_and_islands() {
    for src in ["https://other.example/a.png", "//other.example/a.png", "data:image/png;base64,AAAA", "HTTP://x.example/a.png"] {
        assert_eq!(found(&onion(vec![img(src)])), [(RuleId::NoOtherOrigin, vec![0, 1])], "{src}");
    }
    for src in ["a.png", "images/a.png", "/images/a.png", "./a.png"] {
        assert_eq!(found(&onion(vec![img(src)])), [], "{src}");
    }
    assert_eq!(found(&onion(vec![form("https://other.example/send")])), [(RuleId::NoOtherOrigin, vec![0, 1])]);
    assert_eq!(found(&onion(vec![form("//other.example/send")])), [(RuleId::NoOtherOrigin, vec![0, 1])]);
    assert_eq!(found(&onion(vec![form("/contact")])), []);
    assert_eq!(found(&onion(vec![island("<link rel=\"stylesheet\" href=\"https://other.example/a.css\">")])), [(RuleId::NoOtherOrigin, vec![0, 1])]);
    assert_eq!(found(&onion(vec![island("<img src=\"//other.example/a.png\">")])), [(RuleId::NoOtherOrigin, vec![0, 1])]);
    assert_eq!(found(&onion(vec![island("<link rel=\"stylesheet\" href=\"a.css\"><img src=\"a.png\">")])), []);
    let mut site = onion(vec![]);
    site.fonts = vec![Font {
        id: "body".into(),
        name: "Body".into(),
        families: vec!["Barlow".into()],
        generic: Generic::SansSerif,
        files: vec![FontFile { family: "Barlow".into(), src: "https://fonts.example/b.woff2".into(), weight: 400, italic: false }],
    }];
    assert_eq!(found(&site), [(RuleId::NoOtherOrigin, vec![])]);
    site.fonts[0].files[0].src = "fonts/b.woff2".into();
    assert_eq!(found(&site), []);
}

#[test]
fn a_provider_breaks_no_clearnet_sign_in_and_none_does_not() {
    let mut site = onion(vec![]);
    assert_eq!(found(&site), []);
    site.backend =
        Backend { auth: vec![Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in with n3xu5".into() }], ..Default::default() };
    assert_eq!(found(&site), [(RuleId::NoClearnetSignIn, vec![])]);
    let text = check(&site).into_iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n");
    assert!(text.contains("the site has the sign-in \"Sign in with n3xu5\" on another origin"), "{text}");
    // Local accounts (WC-25d) are the site's own, so the onion profile takes them.
    site.backend.auth =
        vec![Provider { id: "here".into(), kind: ProviderKind::Local { sign_up: webcraft_model::SignUp::Open }, label: "Sign in here".into() }];
    assert_eq!(found(&site), []);
}

#[test]
fn a_site_without_a_profile_reports_none_of_them() {
    let body = vec![island("<script>alert(1)</script>"), video(), img("https://other.example/a.png"), form("https://other.example/send")];
    let mut site = site_with(Profile::None, body);
    site.backend = Backend { auth: vec![Provider { id: "g".into(), kind: ProviderKind::Google, label: "Sign in".into() }], ..Default::default() };
    assert!(!check(&site).iter().any(|p| matches!(p, Problem::Profile { .. })));
    // The same site under the profile has one for each thing.
    site.profile = Profile::Onion;
    assert_eq!(found(&site).len(), 5);
}

#[test]
fn a_problem_says_its_rule_and_its_place() {
    let site = onion(vec![island("<script>x</script>")]);
    let problem = check(&site).into_iter().find(|p| matches!(p, Problem::Profile { .. })).expect("a profile problem");
    assert_eq!(problem.to_string(), "page \"index\" has an HTML island that holds a script, which the onion profile doesn't allow (noScript)");
}

#[test]
fn links_to_other_sites_are_not_problems_and_are_listed() {
    let link = |url: &str| Element::new(Tag::A { href: Href::Url(url.to_owned()) }, "Link").with_text("A mirror");
    let site = onion(vec![link("https://other.example/x"), link("/about"), link("//mirror.example/"), link("#top"), link("mailto:a@b.example")]);
    assert_eq!(found(&site), []);
    let outside: Vec<(String, Vec<usize>)> = site.outside_links().into_iter().map(|l| (l.url, l.path)).collect();
    assert_eq!(
        outside,
        [
            ("https://other.example/x".to_owned(), vec![0, 1]),
            ("//mirror.example/".to_owned(), vec![0, 3]),
            ("mailto:a@b.example".to_owned(), vec![0, 5]),
        ]
    );
}

#[test]
fn export_refuses_a_site_that_breaks_a_rule_and_names_the_first() {
    let site = onion(vec![img("https://other.example/a.png"), island("<script>x</script>")]);
    let why = export(&site).expect_err("refused");
    assert!(matches!(&why, ExportError::Profile(f) if f.rule == RuleId::NoScript), "{why}");
    assert_eq!(why.to_string(), "the site's profile doesn't allow this: page \"index\" has an HTML island that holds a script (noScript)");
    // Every target refuses it, since the refusal is made while the model is walked.
    for target in Target::ALL {
        assert!(export_target(&site, target).is_err(), "{}", target.id());
    }
    // Without the profile the same site is written as it always was.
    let mut plain = site.clone();
    plain.profile = Profile::None;
    assert!(export(&plain).is_ok());
}

#[test]
fn a_review_draft_of_an_onion_site_is_refused() {
    let site = onion(vec![]);
    let why = webcraft_export::review(&site, &Default::default()).expect_err("refused").to_string();
    assert!(why.contains("review draft") && why.contains("noScript"), "{why}");
}

fn switch_site(profile: Profile) -> Site {
    let switch = Element::new(Tag::ModeSwitch { to_dark: "Dark".into(), to_light: "Light".into() }, "Switch");
    site_with(profile, vec![switch, Element::new(Tag::P, "Words").with_text("Words")])
}

#[test]
fn the_switch_has_no_button_no_mode_js_and_no_data_theme_rules_under_the_profile() {
    let files = export(&switch_site(Profile::Onion)).expect("exports");
    let html = &files.iter().find(|f| f.path == "index.html").expect("page").contents;
    let css = &files.iter().find(|f| f.path == "style.css").expect("css").contents;
    assert!(!html.contains("<button") && !html.contains("data-mode-switch") && !html.contains("<script"), "{html}");
    assert!(files.iter().all(|f| f.path != "mode.js"));
    assert!(!css.contains("data-theme") && !css.contains("data-mode"), "{css}");
    // Dark mode is unchanged: it follows the reader's setting alone.
    assert!(css.contains("@media (prefers-color-scheme: dark) {\n  :root {\n    --page: #121212;"), "{css}");
    // And the same site with no profile still has all of it.
    let plain = export(&switch_site(Profile::None)).expect("exports");
    assert!(plain.iter().any(|f| f.path == "mode.js"));
    assert!(plain.iter().find(|f| f.path == "index.html").expect("page").contents.contains("data-mode-switch"));
}

#[test]
fn every_page_carries_the_onion_policy_before_its_links() {
    let files = export(&switch_site(Profile::Onion)).expect("exports");
    let html = &files.iter().find(|f| f.path == "index.html").expect("page").contents;
    let meta = format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{}\">", webcraft_model::ONION_CSP);
    assert!(html.contains(&meta), "{html}");
    let plain = export(&switch_site(Profile::None)).expect("exports");
    assert!(!plain.iter().find(|f| f.path == "index.html").expect("page").contents.contains("Content-Security-Policy"));
}

fn golden_dir(target: Target) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/profile").join(target.id())
}

/// The HTML target with the profile, and with none, as two golden folders.
#[test]
fn the_html_target_matches_its_golden_folders_with_and_without_the_profile() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for (name, profile) in [("onion", Profile::Onion), ("none", Profile::None)] {
        let dir = golden_dir(Target::Html).join(name);
        let files = export_target(&switch_site(profile), Target::Html).expect("exports");
        if bless {
            let _ = std::fs::remove_dir_all(&dir);
            for f in &files {
                let path = dir.join(&f.path);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).expect("makes the folder");
                }
                std::fs::write(&path, &f.contents).expect("writes");
            }
            continue;
        }
        for f in &files {
            let want = std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("{name}/{}: {e}; bless with WEBCRAFT_BLESS=1", f.path));
            assert_eq!(f.contents, want, "{name}/{} differs from its golden file", f.path);
        }
        let mut written: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        written.sort();
        let mut have: Vec<String> = std::fs::read_dir(&dir).expect("folder").filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
        have.sort();
        assert_eq!(written, have, "{name}: the golden folder holds exactly the files written");
    }
}
