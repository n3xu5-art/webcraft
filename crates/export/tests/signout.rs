//! WC-24d: the sign-out element is written as a plain form that posts to `/_webcraft/auth/sign-out`, with the button inside it and
//! no script, in the HTML export and in a framework target; a page that holds one is in the export report. To update the golden
//! folders after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test signout` and read the diff.

use std::path::PathBuf;

use webcraft_export::targets::{Target, export_report, export_target};
use webcraft_export::{Styles, check, export};
use webcraft_model::{Access, Backend, Element, Page, Paint, Provider, ProviderKind, Site, Tag};

fn site(auth: bool) -> Site {
    let mut styled = Element::new(Tag::SignOut, "Sign out").with_text("Leave");
    styled.style.background = Some(Paint::Colour(webcraft_model::Colour::parse("#e0e0ff").expect("a colour")));
    let body = vec![Element::new(Tag::Main, "Content").with_children(vec![
        Element::new(Tag::Heading(1), "").with_text("Members"),
        Element::new(Tag::SignOut, "Sign out").with_text("Sign out"),
        styled,
    ])];
    let provider = Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in with n3xu5".into() };
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        backend: Backend { auth: if auth { vec![provider] } else { vec![] }, roles: vec![], ..Default::default() },
        host: None,
        name: "Members".into(),
        lang: "en".into(),
        pages: vec![
            Page {
                slug: "index".into(),
                title: "Members".into(),
                body,
                code: None,
                access: if auth { Access::SignedIn } else { Access::Anyone },
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
            Page {
                slug: "about".into(),
                title: "About".into(),
                body: vec![Element::new(Tag::Main, "")],
                code: None,
                access: Access::Anyone,
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
        ],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn golden_dir(target: Target) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/signout").join(target.id())
}

#[test]
fn html_and_a_framework_target_match_their_golden_folders() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for target in [Target::Html, Target::Vue] {
        let dir = golden_dir(target);
        let files = export_target(&site(true), target).expect("exports");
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
            let want =
                std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("{}/{}: {e}; bless with WEBCRAFT_BLESS=1", target.id(), f.path));
            assert_eq!(f.contents, want, "{}/{} differs from its golden file", target.id(), f.path);
        }
    }
}

#[test]
fn the_html_is_a_form_with_the_button_inside_and_no_script() {
    let out = export(&site(true)).expect("exports");
    let html = &out.iter().find(|p| p.path == "index.html").expect("the page").contents;
    assert_eq!(html.matches("<form method=\"post\" action=\"/_webcraft/auth/sign-out\">").count(), 2, "{html}");
    assert!(html.contains("<button type=\"submit\">Sign out</button>"), "{html}");
    assert!(html.contains("Leave</button></form>") || html.contains("Leave</button>"), "{html}");
    assert!(!html.contains("<script"), "{html}");
}

#[test]
fn a_site_without_a_provider_is_refused() {
    let why = export(&site(false)).expect_err("refused").to_string();
    assert!(why.contains("sign-out button"), "{why}");
    assert!(why.contains("the site has no way to sign in: add one in Backend \u{203a} Sign-in before publishing"), "{why}");
}

#[test]
fn the_check_reports_a_sign_out_button_on_a_site_with_no_provider() {
    let problems = check(&site(false));
    let found: Vec<_> = problems.iter().filter(|p| matches!(p, webcraft_export::Problem::SignOutNoProvider { .. })).collect();
    assert_eq!(found.len(), 2, "{problems:?}");
    assert_eq!(
        found[0].to_string(),
        "page \"index\" has a Sign out button, and the site has no way to sign in: add one in Backend \u{203a} Sign-in before publishing"
    );
    assert!(!check(&site(true)).iter().any(|p| matches!(p, webcraft_export::Problem::SignOutNoProvider { .. })));
}

#[test]
fn the_check_names_an_empty_sign_out_button_like_any_button() {
    let mut s = site(true);
    s.pages[0].body[0].children[1].text = None;
    let problems = check(&s);
    assert!(problems.iter().any(|p| matches!(p, webcraft_export::Problem::EmptyButton { .. })), "{problems:?}");
}

#[test]
fn every_static_target_reports_the_page_whose_sign_out_nobody_can_use() {
    for target in Target::ALL {
        let (_, report) = export_report(&site(true), target, Styles::Plain).unwrap_or_else(|e| panic!("{target:?}: {e}"));
        assert_eq!(report.sign_out_pages.len(), 1, "{target:?}");
        assert_eq!(report.sign_out_pages[0].page, "index");
        assert_eq!(
            report.sign_out_pages[0].to_string(),
            "page \"index\" has 2 sign-out buttons, but nobody signs in to a static export: only webcraft-cli serve signs people out"
        );
    }
}
