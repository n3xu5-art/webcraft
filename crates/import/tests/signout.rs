//! WC-24d: the form export writes for a sign-out button reads back as the `signOut` element, and only that exact form does.

use webcraft_export::export;
use webcraft_import::import;
use webcraft_model::{Access, Backend, Element, Page, Provider, ProviderKind, Site, Tag, backend_ok, content_ok, forms_ok};

fn site() -> Site {
    let body =
        vec![Element::new(Tag::Main, "Content").with_children(vec![
            Element::new(Tag::Heading(1), "").with_text("Members"),
            Element::new(Tag::SignOut, "Sign out").with_text("Sign out"),
        ])];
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
        backend: Backend {
            auth: vec![Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in with n3xu5".into() }],
            ..Default::default()
        },
        host: None,
        name: "Members".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Members".into(),
            body,
            code: None,
            access: Access::Anyone,
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn read(html: &str) -> Site {
    let (site, _) = import(&[("index.html".to_owned(), html.to_owned())], "");
    assert_eq!(content_ok(&site), Ok(()));
    assert_eq!(forms_ok(&site), Ok(()));
    assert_eq!(backend_ok(&site), Ok(()), "what is read passes the model's check");
    site
}

#[test]
fn what_export_writes_reads_back_as_the_element() {
    let written = site();
    let files = export(&written).expect("exports");
    let pages: Vec<(String, String)> = files.iter().filter(|f| f.path.ends_with(".html")).map(|f| (f.path.clone(), f.contents.clone())).collect();
    let css = files.iter().find(|f| f.path == "style.css").map(|f| f.contents.clone()).unwrap_or_default();
    let (read_back, report) = import(&pages, &css);
    let body = &read_back.pages[0].body[0].children;
    assert_eq!(body.len(), 2, "{body:?}");
    assert_eq!(body[1].tag, Tag::SignOut);
    assert_eq!(body[1].text.as_deref(), Some("Sign out"));
    // HTML names no provider, and none is invented: the report says the site needs one before it can be published.
    assert!(read_back.backend.auth.is_empty());
    assert!(
        report.items.iter().any(|i| i.what.contains("sign-out button") && i.why.contains("add one under Backend, Sign-in")),
        "{:?}",
        report.items
    );
    assert_eq!(backend_ok(&read_back), Ok(()));
    assert!(webcraft_model::sign_out_ok(&read_back).is_err());
    assert_eq!(forms_ok(&read_back), Ok(()));
}

#[test]
fn only_that_exact_form_is_the_element() {
    let exact = r#"<main><form method="post" action="/_webcraft/auth/sign-out"><button type="submit">Out</button></form></main>"#;
    assert_eq!(read(exact).pages[0].body[0].children[0].tag, Tag::SignOut);
    // Another action, another method, a second child or text beside the button: an ordinary form.
    for other in [
        r#"<main><form method="post" action="/leave"><button type="submit">Out</button></form></main>"#,
        r#"<main><form method="get" action="/_webcraft/auth/sign-out"><button type="submit">Out</button></form></main>"#,
        r#"<main><form method="post" action="/_webcraft/auth/sign-out"><button type="submit">Out</button><button type="submit">Again</button></form></main>"#,
        r#"<main><form method="post" action="/_webcraft/auth/sign-out">Leave <button type="submit">Out</button></form></main>"#,
        r#"<main><form method="post" action="/_webcraft/auth/sign-out" class="x"><button type="submit">Out</button></form></main>"#,
    ] {
        let (site, _) = import(&[("index.html".to_owned(), other.to_owned())], "");
        let tags: Vec<Tag> = {
            let mut out = Vec::new();
            let mut todo: Vec<&Element> = site.pages[0].body.iter().collect();
            while let Some(el) = todo.pop() {
                out.push(el.tag.clone());
                todo.extend(el.children.iter());
            }
            out
        };
        assert!(!tags.contains(&Tag::SignOut), "{other}: {tags:?}");
    }
}
