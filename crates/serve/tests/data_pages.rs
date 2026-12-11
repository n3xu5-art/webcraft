//! WC-28a: `serve` refuses to start a site with a page that shows data, until WC-28b draws it; a site whose collections are hidden
//! or whose pages show nothing starts as before.

use webcraft_model::file::from_json;
use webcraft_serve::{Options, start};

const BLOG: &str = include_str!("../../../docs/examples/wc28a/blog.webcraft");

#[tokio::test]
async fn a_site_with_a_data_page_is_refused_at_start_naming_the_page() {
    let site = from_json(BLOG).expect("opens");
    let data = std::env::temp_dir().join("webcraft-serve-data-pages-never-made");
    let options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    let err = start(site, options).await.err().expect("refused");
    let why = err.to_string();
    assert!(why.contains("pages that show data") && why.contains("\"index\"") && why.contains("WC-28b"), "{why}");
    assert!(!data.exists(), "nothing was made before the refusal");
}
