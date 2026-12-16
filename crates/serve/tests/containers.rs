//! WC-26d: the variables `deploy/.env.example` lists are the ones `serve` refuses to start without. Each is left out in turn and the
//! start is refused naming it, so the list can't miss one or hold one `serve` doesn't read. No network: every refusal comes before a
//! provider is contacted.

use std::sync::Arc;

use webcraft_export::containers::{CLUSTER_KEY, PUBLIC_URL, variables};
use webcraft_model::file::from_json;
use webcraft_model::{Provider, ProviderKind, Site};
use webcraft_serve::{Options, start};

const SHOP: &str = include_str!("../../../docs/examples/wc26a/shop.webcraft");

fn site() -> Site {
    let mut site = from_json(SHOP).expect("the example opens");
    for (id, kind) in [("n3xu5", ProviderKind::N3xu5), ("my_idp", ProviderKind::OpenId { issuer: "https://idp.example.org".to_owned() })] {
        site.backend.auth.push(Provider { id: id.to_owned(), kind, label: id.to_owned() });
    }
    site
}

#[tokio::test]
async fn each_variable_the_env_file_lists_is_one_serve_needs() {
    use base64::Engine as _;
    let key = base64::engine::general_purpose::STANDARD.encode([9u8; 32]);
    let listed = variables(&site());
    assert!(listed.len() >= 4, "{listed:?}");
    for (n, left_out) in listed.iter().enumerate() {
        let have: Vec<(String, String)> =
            listed.iter().filter(|v| *v != left_out).map(|v| (v.clone(), if v == CLUSTER_KEY { key.clone() } else { "x".to_owned() })).collect();
        let mut options = Options::new(
            "127.0.0.1:0".parse().expect("an address"),
            std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("containers-{}-{n}", std::process::id())),
        );
        options.service = Some("web".to_owned());
        options.private_network = true;
        options.peers = vec![("orders".to_owned(), "http://orders:8080".to_owned())];
        options.env = Arc::new(move |name| have.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()));
        // What compose.yaml passes: the front service's --public-url comes from PUBLIC_URL.
        if left_out != PUBLIC_URL {
            options.public_url = Some("https://example.org".to_owned());
        }
        // A listener that isn't loopback, as in the container, makes --public-url needed.
        options.listen = "0.0.0.0:0".parse().expect("an address");
        let e = start(site(), options).await.err().unwrap_or_else(|| panic!("it started without {left_out}")).to_string();
        let needle = if left_out == PUBLIC_URL { "--public-url" } else { left_out.as_str() };
        assert!(e.contains(needle), "without {left_out}: {e}");
    }
}
