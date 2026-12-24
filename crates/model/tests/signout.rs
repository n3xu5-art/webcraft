//! WC-24d: the `signOut` element in the model (`docs/design.md` §20.1): a button that stands where a button does, not inside a form
//! (it is one), holds text and images, and is allowed only on a site with a way to sign in. Each refusal is shown with its sentence.

use webcraft_model::file::{from_json, to_json};
use webcraft_model::{Access, Backend, Element, Page, Provider, ProviderKind, Site, Tag, backend_ok, content_ok};

fn provider() -> Provider {
    Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in with n3xu5".into() }
}

fn site(auth: Vec<Provider>, body: Vec<Element>) -> Site {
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
        backend: Backend { auth, ..Default::default() },
        host: None,
        name: "Members".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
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

fn sign_out() -> Element {
    Element::new(Tag::SignOut, "Sign out").with_text("Sign out")
}

fn main_with(kids: Vec<Element>) -> Vec<Element> {
    vec![Element::new(Tag::Main, "Content").with_children(kids)]
}

#[test]
fn a_site_with_a_provider_may_have_a_sign_out_button() {
    let site = site(vec![provider()], main_with(vec![sign_out()]));
    assert_eq!(content_ok(&site), Ok(()));
    assert_eq!(backend_ok(&site), Ok(()));
}

#[test]
fn a_site_with_no_way_to_sign_in_may_have_it_while_editing_and_publishing_says_what_to_do() {
    let site = site(vec![], main_with(vec![sign_out()]));
    assert_eq!(backend_ok(&site), Ok(()), "the button can be made before the provider");
    let why = webcraft_model::sign_out_ok(&site).expect_err("refused").to_string();
    assert!(why.contains("sign-out button \"Sign out\" on page \"index\""), "{why}");
    assert!(why.contains("the site has no way to sign in: add one in Backend \u{203a} Sign-in before publishing"), "{why}");
}

#[test]
fn it_stands_where_a_button_does_and_never_inside_a_form_or_another_button() {
    let in_form = Element::new(Tag::Form { action: "/x".into(), flow: None }, "Form").with_children(vec![sign_out()]);
    let why = content_ok(&site(vec![provider()], main_with(vec![in_form]))).expect_err("refused").to_string();
    assert!(why.contains("it is a form of its own, and a form is never inside another form"), "{why}");
    let in_button = Element::new(Tag::Button, "Menu").with_children(vec![sign_out()]);
    let why = content_ok(&site(vec![provider()], main_with(vec![in_button]))).expect_err("refused").to_string();
    assert!(why.contains("a button holds only text and images"), "{why}");
    // In a paragraph, as a button is.
    let in_paragraph = Element::new(Tag::P, "Line").with_children(vec![sign_out()]);
    assert_eq!(content_ok(&site(vec![provider()], main_with(vec![in_paragraph]))), Ok(()));
    // It holds text and images, as a button does, and no link.
    let link = Element::new(Tag::A { href: webcraft_model::Href::Url("https://example.org".into()) }, "Link").with_text("x");
    let holding = Element::new(Tag::SignOut, "Sign out").with_children(vec![link]);
    assert!(content_ok(&site(vec![provider()], main_with(vec![holding]))).is_err());
}

#[test]
fn it_is_written_as_signout_and_opens_again() {
    let site = site(vec![provider()], main_with(vec![sign_out()]));
    let text = to_json(&site).expect("saves");
    assert!(text.contains("\"type\": \"signOut\""), "{text}");
    assert_eq!(from_json(&text).expect("opens"), site);
}
