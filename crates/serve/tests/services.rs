//! WC-26a: `serve` refuses a site that sends messages between services, until WC-26b runs them (`docs/design.md` §22). A site
//! without a `Send` starts as it did, with or without services.

use std::path::PathBuf;

use webcraft_model::Site;
use webcraft_model::file::from_json;
use webcraft_serve::{Options, start};

const SHOP: &str = include_str!("../../../docs/examples/wc26a/shop.webcraft");

fn data(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("services-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn options(name: &str) -> Options {
    Options::new("127.0.0.1:0".parse().expect("an address"), data(name))
}

#[tokio::test]
async fn a_site_that_sends_messages_is_refused_with_a_sentence() {
    let site: Site = from_json(SHOP).expect("the example opens");
    let err = match start(site, options("shop")).await {
        Ok(running) => {
            running.stop().await;
            panic!("the shop started")
        }
        Err(err) => err,
    };
    assert_eq!(err.to_string(), "this site sends messages between services; webcraft-cli serve runs them from WC-26b");
}

#[tokio::test]
async fn a_site_with_services_and_no_send_still_starts() {
    let mut site: Site = from_json(SHOP).expect("the example opens");
    // Take the sends away: the flows that took messages are still there, and nothing sends to them yet.
    for flow in &mut site.backend.flows {
        flow.nodes.retain(|n| !matches!(n.kind, webcraft_model::NodeKind::Send { .. }));
        flow.start = flow.nodes.first().map(|n| n.id.clone());
        flow.nodes.iter_mut().for_each(|n| n.next.clear());
    }
    webcraft_model::backend_ok(&site).expect("valid");
    let running = start(site, options("quiet")).await.expect("starts");
    running.stop().await;
}
