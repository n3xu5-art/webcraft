//! WC-24d: the `signOut` element in the editor's commands: adding it is refused on a site with no way to sign in, with the model's
//! sentence and no undo step, and allowed once a provider is added.

use webcraft_edit::{Command, Document};
use webcraft_model::{Element, Page, Provider, ProviderKind, Site, Tag};

fn plain() -> Document {
    let page = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Main, "Content")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    Document::new(Site {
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
        name: "Site".into(),
        lang: "en".into(),
        pages: vec![page],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    })
}

fn add_sign_out() -> Command {
    Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::SignOut, "Sign out").with_text("Sign out") }
}

#[test]
fn it_may_be_made_before_the_provider_and_the_provider_may_go_after_it() {
    let mut doc = plain();
    doc.apply(add_sign_out()).expect("allowed: publishing judges it, not editing");
    let provider = Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in with n3xu5".into() };
    doc.apply(Command::AddProvider { provider }).expect("a provider");
    doc.apply(Command::RemoveProvider { id: "n3xu5".into() }).expect("allowed too");
    assert!(webcraft_model::sign_out_ok(doc.site()).is_err());
}
