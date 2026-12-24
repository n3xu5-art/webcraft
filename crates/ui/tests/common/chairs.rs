//! What several area tests share: the one-page "Chair Co." site, a fresh scratch folder for a test, and the rows a list box
//! shows.

use std::path::PathBuf;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::NodeT;
use webcraft_model::{Element, HostRef, Page, Site, Tag, Theme};
use webcraft_ui::App;

/// "Chair Co.", in English, with one page, Home (`index`), holding one heading, "Chairs".
pub fn chair_site(host: Option<HostRef>) -> Site {
    Site {
        style_island: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        host,
        name: "Chair Co.".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Heading(1), "Headline").with_text("Chairs")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        theme: Theme::default(),
    }
}

/// An empty folder for one test, `webcraft-ui-{area}-{name}-{process}` under the system's temporary folder.
pub fn scratch(area: &str, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("webcraft-ui-{area}-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

/// The label of every list-box row in the tree, in order.
pub fn list_rows(harness: &Harness<'_, App>) -> Vec<String> {
    harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .filter_map(|n| n.accesskit_node().label())
        .collect()
}
