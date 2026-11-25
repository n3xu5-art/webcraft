//! Solid. The same project as [`super::react`], written for Solid: `solid-js` and `@solidjs/web`, the
//! plugin `@solidjs/vite-plugin`, `class` kept as `class` ([`Syntax::SolidJsx`]) and the layout reading
//! `props.children`. Files are `src/components/<Part>.jsx`, `src/Layout.jsx`, `src/pages/<Page>.jsx`,
//! `src/style.css`, one HTML file per page and the Vite configuration. A site holding Solid TSX code is a
//! TypeScript project, as for React: `.tsx` files, a `tsconfig.json` and `typescript` in the dev dependencies.

use super::react::jsx_files;
use super::vite::{Stack, TypeScript};
use super::{Target, typescript};
use crate::html::Syntax;
use crate::ir::SiteIr;
use crate::{ExportError, OutFile};

const STACK: Stack = Stack {
    dependencies: &[("@solidjs/web", "^2.0.0"), ("solid-js", "^2.0.0")],
    dev_dependencies: &[("@solidjs/vite-plugin", "^3.0.0"), ("vite", "^8.0.0")],
    plugin_import: "import solid from \"@solidjs/vite-plugin\";",
    plugin: "solid()",
    extension: "jsx",
    typescript: Some(TypeScript {
        extension: "tsx",
        dev_dependencies: &[],
        jsx_options: "    \"jsx\": \"preserve\",\n    \"jsxImportSource\": \"@solidjs/web\",\n",
        children_import: "import type { JSX } from \"@solidjs/web\";\n",
        children_type: "{ children?: JSX.Element }",
    }),
    mount: "import { render } from \"@solidjs/web\";\nimport Page from \"{page}\";\nrender(Page, document.getElementById(\"root\"));\n",
};

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let ts = typescript(ir, Target::Solid);
    jsx_files(ir, if ts { Syntax::SolidTsx } else { Syntax::SolidJsx }, &STACK, "props", ts)
}
