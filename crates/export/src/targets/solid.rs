//! Solid. The same project as [`super::react`], written for Solid: `solid-js` and `@solidjs/web`, the
//! plugin `@solidjs/vite-plugin`, `class` kept as `class` ([`Syntax::SolidJsx`]) and the layout reading
//! `props.children`. Files are `src/components/<Part>.jsx`, `src/Layout.jsx`, `src/pages/<Page>.jsx`,
//! `src/style.css`, one HTML file per page and the Vite configuration.

use super::react::jsx_files;
use super::vite::Stack;
use crate::html::Syntax;
use crate::ir::SiteIr;
use crate::{ExportError, OutFile};

const STACK: Stack = Stack {
    dependencies: &[("@solidjs/web", "^2.0.0"), ("solid-js", "^2.0.0")],
    dev_dependencies: &[("@solidjs/vite-plugin", "^3.0.0"), ("vite", "^8.0.0")],
    plugin_import: "import solid from \"@solidjs/vite-plugin\";",
    plugin: "solid()",
    extension: "jsx",
    mount: "import { render } from \"@solidjs/web\";\nimport Page from \"{page}\";\nrender(Page, document.getElementById(\"root\"));\n",
};

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    jsx_files(ir, Syntax::SolidJsx, &STACK, "props")
}
