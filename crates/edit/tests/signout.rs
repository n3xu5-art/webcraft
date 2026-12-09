//! WC-24d: the `signOut` element in the editor's commands: adding it is refused on a site with no way to sign in, with the model's
//! sentence and no undo step, and allowed once a provider is added.

use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{Element, Page, Provider, ProviderKind, Site, Tag};

fn plain() -> Document {
    let page =
        Page { slug: "index".into(), title: "Home".into(), body: vec![Element::new(Tag::Main, "Content")], code: None, access: Default::default() };
    Document::new(Site {
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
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
fn it_is_refused_without_a_provider_and_allowed_with_one() {
    let mut doc = plain();
    let (revision, undoable) = (doc.revision(), doc.can_undo());
    let err = doc.apply(add_sign_out()).expect_err("refused");
    assert!(matches!(err, EditError::Backend(_)), "{err:?}");
    assert!(err.to_string().contains("add a provider first, or remove the button"), "{err}");
    assert_eq!((doc.revision(), doc.can_undo()), (revision, undoable), "no history was made");
    let provider = Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in with n3xu5".into() };
    doc.apply(Command::AddProvider { provider }).expect("a provider");
    doc.apply(add_sign_out()).expect("now allowed");
    // The last provider can't go while the button needs one.
    let err = doc.apply(Command::RemoveProvider { id: "n3xu5".into() }).expect_err("refused");
    assert!(err.to_string().contains("sign-out button"), "{err}");
}
