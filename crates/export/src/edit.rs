//! The edit build (WC-20a, `docs/design.md` §33): the site as the plain export, plus a layer that lets the person change an element's
//! words in their own browser. Each element whose words are its own (`Element.text`) carries [`PATH_ATTR`], its path in the page, and
//! `tabindex="0"`; every page links `edit/edit.css` and `edit/edit.js`, written exactly as they are in `assets/edit/`. Nothing else
//! differs from [`crate::export`], so what the person edits is what publishes.
//!
//! The pages name no address: the layer finds the editor's server from its own script's address (WC-20b). What it sends back is the
//! page, the path, the version it saw and the new words, as JSON, and the editor applies them as a command; nothing it sends is HTML.

use webcraft_model::Site;

use crate::{Build, ExportError, OutFile, html, ir, site_ir_for};

/// The stylesheet of the editing layer, as it is written to `edit/edit.css`.
pub const EDIT_CSS: &str = include_str!("../assets/edit/edit.css");
/// The script of the editing layer, as it is written to `edit/edit.js`.
pub const EDIT_JS: &str = include_str!("../assets/edit/edit.js");

const EDIT_CSS_PATH: &str = "edit/edit.css";
const EDIT_JS_PATH: &str = "edit/edit.js";

/// The attribute that holds an editable element's path in its page: the indexes from the body down, joined by `/` (`0/2/1`).
pub const PATH_ATTR: &str = "data-wce-path";

/// The attributes an element whose words are its own gets while the tree is built; the path is filled in by [`edit_build`].
pub(crate) fn marks() -> [(String, String); 2] {
    [(PATH_ATTR.to_owned(), String::new()), ("tabindex".to_owned(), "0".to_owned())]
}

/// Exports the site as an edit build: the plain pages and stylesheet, each element whose words are its own marked with its path and
/// reachable with Tab, every page's `<body>` naming its page (`data-wce-page`), and the layer as `edit/edit.css` and `edit/edit.js`,
/// linked from every page. The pages come first, then `style.css`, then the layer.
///
/// The checks are the export's. A site with the onion profile is refused, since the layer is script.
pub fn edit_build(site: &Site) -> Result<Vec<OutFile>, ExportError> {
    let mut build = site_ir_for(site, Build::Edit, false)?;
    build.head.push_str(&format!("<link rel=\"stylesheet\" href=\"{EDIT_CSS_PATH}\">\n<script defer src=\"{EDIT_JS_PATH}\"></script>\n"));
    for page in &mut build.pages {
        page.body_attrs.push(("data-wce-page".to_owned(), page.slug.clone()));
        let mut todo: Vec<&mut ir::Node> = page.body.iter_mut().collect();
        while let Some(node) = todo.pop() {
            if let ir::Node::Element(el) = node {
                let path = el.path.iter().map(usize::to_string).collect::<Vec<_>>().join("/");
                for (name, value) in &mut el.attrs {
                    if name == PATH_ATTR {
                        value.clone_from(&path);
                    }
                }
                todo.extend(el.children.iter_mut());
            }
        }
    }
    let (mut files, _) = html::render(&build)?;
    files.push(OutFile { path: EDIT_CSS_PATH.to_owned(), contents: EDIT_CSS.to_owned() });
    files.push(OutFile { path: EDIT_JS_PATH.to_owned(), contents: EDIT_JS.to_owned() });
    Ok(files)
}
