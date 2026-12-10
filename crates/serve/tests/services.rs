//! WC-26a/b: a site with services starts, with or without a `Send` (`docs/design.md` §22). WC-26a refused one that sends messages
//! until WC-26b ran them; `tests/messages.rs` has the delivery.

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
async fn a_site_that_sends_messages_now_starts_and_makes_a_database_for_each_service() {
    // WC-26b removed the refusal: the shop runs (`tests/messages.rs` runs an order through it).
    let site: Site = from_json(SHOP).expect("the example opens");
    let o = options("shop");
    let data = o.data.clone();
    let running = start(site, o).await.expect("starts");
    for service in ["web", "orders", "mail"] {
        assert!(data.join("services").join(service).join("site.db").is_file(), "{service}");
    }
    running.stop().await;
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
