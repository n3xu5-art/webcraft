//! Standard Web Components, with no build. Writes:
//!
//! - `components.js`: a custom element for each shared part and one for the layout;
//! - `<page>.html` per page: the plain page, its own content inside `<site-layout>`, loading
//!   `components.js` as a module;
//! - `style.css`, which every page links.
//!
//! The elements use the light DOM, so the one stylesheet applies, and each replaces itself with what it
//! stands for when it connects: a part with the element the designer chose, the layout with the parts
//! around the page's own content. The page the browser ends up with holds no element the designer
//! didn't choose. The markup of a part sits in a JavaScript template literal, so [`Syntax::WebComponent`]
//! escapes `` ` ``, `\` and `${` on top of HTML.
//!
//! Names follow the custom-element rule: lower case, with a hyphen, and not one the HTML standard
//! reserves. A part named `header` becomes `wc-header`.

use std::collections::BTreeSet;

use super::{content_in, file, framing, part_stems, parts, quoted, stylesheet, unique};
use crate::ExportError;
use crate::OutFile;
use crate::html::{DOCUMENT_END, Syntax, document_head_with};
use crate::ir::SiteIr;

/// Names with a hyphen that the HTML standard keeps from custom elements.
const RESERVED: &[&str] =
    &["annotation-xml", "color-profile", "font-face", "font-face-src", "font-face-uri", "font-face-format", "font-face-name", "missing-glyph"];

/// The custom-element name for a file stem: the stem when it is a valid one, else behind `wc-`; distinct.
fn element_name(stem: &str, used: &mut BTreeSet<String>) -> String {
    let name = if stem.contains('-') && !RESERVED.contains(&stem) { stem.to_owned() } else { format!("wc-{stem}") };
    unique(name, used)
}

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let mut used = BTreeSet::new();
    let names: Vec<String> = part_stems(ir).iter().map(|stem| element_name(stem, &mut used)).collect();
    let layout = element_name("site-layout", &mut used);
    let (before, after) = framing(ir);
    let mut js = String::from(
        "// Written by WebCraft. Each element replaces itself with the markup it stands for, so the page holds\n\
// only the elements the designer chose. Define the parts first: the layout inserts them.\n\
function part(name, markup) {\n\
  customElements.define(\n\
    name,\n\
    class extends HTMLElement {\n\
      connectedCallback() {\n\
        const template = document.createElement(\"template\");\n\
        template.innerHTML = markup;\n\
        this.replaceWith(template.content);\n\
      }\n\
    },\n\
  );\n\
}\n\n",
    );
    for ((_, text), name) in parts(ir, Syntax::WebComponent)?.into_iter().zip(&names) {
        js.push_str(&["part(", &quoted(name), ", `", &text, "`);\n\n"].concat());
    }
    let element = |i: &usize| names.get(*i).map(|n| ["document.createElement(", &quoted(n), ")"].concat());
    let mut around: Vec<String> = before.iter().filter_map(element).collect();
    around.push("...this.childNodes".to_owned());
    around.extend(after.iter().filter_map(element));
    js.push_str(
        &[
            "customElements.define(\n  ",
            &quoted(&layout),
            ",\n  class extends HTMLElement {\n    connectedCallback() {\n      this.replaceWith(",
            &around.join(", "),
            ");\n    }\n  },\n);\n",
        ]
        .concat(),
    );
    let mut out = vec![file("components.js", js)];
    for page in &ir.pages {
        let head = document_head_with(
            &Syntax::Html.escape(&ir.lang),
            &Syntax::Html.escape(&page.title),
            "style.css",
            &[ir.head.as_str(), "<script type=\"module\" src=\"components.js\"></script>\n"].concat(),
        );
        let own = content_in(page, Syntax::Html, 1)?;
        out.push(file(page.file.clone(), [&head, "<", &layout, ">\n", &own, "</", &layout, ">\n", DOCUMENT_END].concat()));
    }
    out.push(stylesheet(ir, "style.css"));
    out.extend(super::script_files(ir, "style.css"));
    Ok(out)
}
