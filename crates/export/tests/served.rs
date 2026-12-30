//! WC-36a: a part that `serve` draws, in what WebCraft writes. A static host can't draw it, so an export holds an empty box, no script and no
//! password field, and the report names the page. A site that gives the part nothing to do is refused, and the check says so first.

use webcraft_export::targets::{Target, export_report, export_target};
use webcraft_export::{Problem, Styles, check, export};
use webcraft_model::file::from_json;
use webcraft_model::{Access, Backend, Element, Page, Provider, ProviderKind, ServedPart, SignUp, Site, Tag};

fn site(auth: Vec<Provider>) -> Site {
    let mut site = from_json(include_str!("../../../docs/examples/wc28a/blog.webcraft")).expect("the example");
    site.backend = Backend::default();
    let parts = ServedPart::ALL.into_iter().filter(|p| p.is_about_signing_in()).map(|part| Element::new(Tag::Served { part }, "Part"));
    let mut children = vec![Element::new(Tag::Heading(1), "").with_text("Members")];
    children.extend(parts);
    site.pages = vec![Page {
        slug: "index".into(),
        title: "Members".into(),
        body: vec![Element::new(Tag::Main, "Content").with_children(children)],
        code: None,
        access: Access::Anyone,
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
    site.backend.auth = auth;
    site
}

fn n3xu5() -> Provider {
    Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in with n3xu5".into() }
}

fn local() -> Provider {
    Provider { id: "local".into(), kind: ProviderKind::Local { sign_up: SignUp::Open }, label: "An account on this site".into() }
}

#[test]
fn no_target_writes_a_password_field_or_a_script_for_a_part() {
    let site = site(vec![local(), n3xu5()]);
    for target in Target::ALL {
        let files = export_target(&site, target).unwrap_or_else(|e| panic!("{target:?}: {e}"));
        assert!(files.iter().all(|f| !f.contents.contains("type=\"password\"")), "{target:?}");
    }
    let out = export(&site).expect("exports");
    let html = &out.iter().find(|p| p.path == "index.html").expect("the page").contents;
    assert!(html.contains("data-served=\"sign-in\"") && html.contains("data-served=\"sign-up\""), "{html}");
    assert!(!html.contains("<script") && !html.contains("<form"), "{html}");
}

#[test]
fn every_static_target_reports_the_page_whose_parts_only_serve_draws() {
    for target in Target::ALL {
        let (_, report) = export_report(&site(vec![local()]), target, Styles::Plain).unwrap_or_else(|e| panic!("{target:?}: {e}"));
        assert!(format!("{report:?}").contains("index"), "{target:?}: {report:?}");
    }
}

#[test]
fn a_part_with_nothing_to_do_is_a_problem_and_isn_t_published() {
    for (auth, idle) in [
        (vec![], ServedPart::ALL.into_iter().filter(|p| p.is_about_signing_in()).collect()),
        (vec![n3xu5()], ServedPart::ALL.into_iter().filter(|p| p.is_of_the_site_s_accounts()).collect()),
        (vec![local()], vec![]),
    ] {
        let site = site(auth);
        let found: Vec<ServedPart> =
            check(&site).iter().filter_map(|p| if let Problem::ServedIdle { part, .. } = p { Some(*part) } else { None }).collect();
        assert_eq!(found, idle);
        match export(&site) {
            Ok(_) => assert!(idle.is_empty()),
            Err(why) => assert!(!idle.is_empty() && why.to_string().contains("before publishing"), "{why}"),
        }
    }
}

#[test]
fn a_file_for_a_static_host_never_says_that_a_form_is_sealed() {
    let site = from_json(include_str!("../../../samples/tipline/tipline.webcraft")).expect("the sample");
    let out = export(&site).expect("exports");
    let html = &out.iter().find(|p| p.contents.contains("data-served=\"sealed\"")).expect("the page of the form").contents;
    assert!(!html.contains("locked before"), "{html}");
}
