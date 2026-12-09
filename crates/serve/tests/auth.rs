//! WC-24a: until `serve` signs people in (WC-24b), a site with a provider, or a page or flow that isn't for anyone, is refused at
//! start, so nothing meant for signed-in people is served to everyone.

use std::path::PathBuf;

use webcraft_model::file::from_json;
use webcraft_model::{Access, Site};
use webcraft_serve::{Options, start};

const MEMBERS: &str = include_str!("../../../docs/examples/wc24a/members.webcraft");
const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");
const SAYS: &str =
    "this site has pages or flows for signed-in people; webcraft-cli serve can't sign people in yet (WC-24b), so it won't serve them to everyone";

fn options(name: &str) -> Options {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("serve-auth-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Options::new("127.0.0.1:0".parse().expect("an address"), dir)
}

async fn refused(site: Site, name: &str) {
    let err = start(site, options(name)).await.err().expect("refused");
    assert_eq!(err.to_string(), SAYS);
}

#[tokio::test]
async fn a_site_with_sign_in_is_refused() {
    refused(from_json(MEMBERS).expect("opens"), "members").await;
}

#[tokio::test]
async fn a_provider_alone_or_a_page_alone_is_refused() {
    let mut only_provider = from_json(MEMBERS).expect("opens");
    only_provider.backend.flows.clear();
    only_provider.pages.iter_mut().for_each(|p| p.access = Access::Anyone);
    refused(only_provider, "provider").await;

    let mut page = from_json(CONTACT).expect("opens");
    page.backend.auth.push(webcraft_model::Provider { id: "p".into(), kind: webcraft_model::ProviderKind::Google, label: "G".into() });
    page.pages[1].access = Access::SignedIn;
    refused(page, "page").await;
}

#[tokio::test]
async fn a_site_without_sign_in_still_starts() {
    let running = start(from_json(CONTACT).expect("opens"), options("contact")).await.expect("starts");
    running.stop().await;
}
