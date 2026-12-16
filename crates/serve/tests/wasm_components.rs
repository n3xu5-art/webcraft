//! WC-27a: `serve` refuses a site with a component node until WC-27b runs them.

use webcraft_model::file::from_json;
use webcraft_model::{Field, FieldKind, Grants, Node, NodeKind};
use webcraft_serve::{Options, start};

const SHOP: &str = include_str!("../../../docs/examples/wc26a/shop.webcraft");

#[tokio::test]
async fn a_site_with_a_component_is_refused_at_start_and_one_without_is_not() {
    let options = |n: &str| {
        Options::new(
            "127.0.0.1:0".parse().expect("an address"),
            std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("wasm-{}-{n}", std::process::id())),
        )
    };
    let mut site = from_json(SHOP).expect("opens");
    site.backend.services.clear();
    site.backend.front = None;
    let kind = NodeKind::Component {
        file: "components/x.wasm".into(),
        sha256: "0".repeat(64),
        inputs: vec![Field::new("a", FieldKind::Bool)],
        outputs: vec![],
        grants: Grants::default(),
    };
    site.backend.flows[0].nodes.push(Node::new("wasm", kind));
    let why = start(site, options("with")).await.err().expect("refused").to_string();
    assert!(why.contains("component nodes") && why.contains("WC-27b"), "{why}");
    let plain = from_json(SHOP).expect("opens");
    let started = start(plain, options("without")).await;
    if let Err(e) = &started {
        assert!(!e.to_string().contains("component"), "{e}");
    }
    if let Ok(running) = started {
        running.stop().await;
    }
}
