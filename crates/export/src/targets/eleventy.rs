//! Eleventy (Nunjucks). Writes:
//!
//! - `_includes/layouts/base.njk`: the head, the parts before the content, `{{ content | safe }}`, the
//!   parts after it;
//! - `_includes/parts/<part>.njk`: one per shared part;
//! - `<slug>.html` per page: front matter (`layout`, `title`, `permalink: /<slug>.html`) and the page's
//!   own content;
//! - `style.css`, copied through by `eleventy.config.mjs`, which also says that `.html` files are
//!   Nunjucks (Eleventy's default for them is Liquid).
//!
//! Delimiters in the designer's text are neutralised by [`Syntax::Nunjucks`].

use super::{AtMarker, coded, content, extends, file, framing, layout, lines, part_stems, parts, quoted, stylesheet};
use crate::html::Syntax;
use crate::ir::SiteIr;
use crate::{ExportError, OutFile};

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let syntax = Syntax::Nunjucks;
    let stems = part_stems(ir);
    let (before, after) = framing(ir);
    let include = |stem: &str| ["{% include \"parts/", stem, ".njk\" %}"].concat();
    let base = layout(
        &syntax.escape(&ir.lang),
        "{{ title | escape }}",
        &ir.head,
        &lines(before, &stems, include),
        "{% block content %}{{ content | safe }}{% endblock %}",
        &lines(after, &stems, include),
    );
    let mut out = vec![file("_includes/layouts/base.njk", base)];
    for (stem, text) in parts(ir, syntax)? {
        out.push(file(["_includes/parts/", &stem, ".njk"].concat(), text));
    }
    for page in &ir.pages {
        if let Some(code) = coded(page, syntax, AtMarker::Own)? {
            // The layout draws the shared parts, and the code holds the page's own content at its marker.
            // Code that `extends` names its own layout; Eleventy would apply a front-matter one as well.
            let own = page.code.as_ref().is_some_and(|c| extends(&c.source));
            let mut text = String::from(if own { "---\n" } else { "---\nlayout: layouts/base.njk\n" });
            text.push_str(&["title: ", &quoted(&page.title), "\n"].concat());
            text.push_str(&["permalink: /", &page.file, "\n---\n"].concat());
            text.push_str(&code);
            out.push(file(page.file.clone(), text));
            continue;
        }
        let mut text = String::from("---\nlayout: layouts/base.njk\n");
        text.push_str(&["title: ", &quoted(&page.title), "\n"].concat());
        text.push_str(&["permalink: /", &page.file, "\n---\n"].concat());
        text.push_str(&content(page, syntax)?);
        out.push(file(page.file.clone(), text));
    }
    out.push(stylesheet(ir, "style.css"));
    out.extend(super::script_files(ir, "style.css"));
    let mut config = CONFIG.to_owned();
    let mut copied: Vec<&str> = Vec::new();
    for (script, name) in [(&ir.mode_js, crate::MODE_JS), (&ir.video_js, crate::video::VIDEO_JS)] {
        if !script.is_empty() {
            copied.push(name);
        }
    }
    if !ir.backend_files.is_empty() {
        // The backend's description of itself is data to Eleventy, not a page: copy it through as it is.
        copied.extend([crate::backend::OPENAPI, crate::backend::SCHEMAS, "migrations"]);
        if ir.backend_files.iter().any(|f| f.path == crate::backend::ASYNCAPI) {
            copied.push(crate::backend::ASYNCAPI);
        }
        if ir.backend_files.iter().any(|f| f.path.starts_with("services/")) {
            copied.push(crate::backend::SERVICES);
        }
        if ir.backend_files.iter().any(|f| f.path.starts_with("deploy/")) {
            // Its README is not a page.
            copied.push(crate::containers::DIR);
        }
    }
    for name in copied {
        // A site's scripts and data are copied through like the stylesheet.
        config = config.replace("  return {", &format!("  eleventyConfig.addPassthroughCopy(\"{name}\");\n  return {{"));
    }
    out.push(file("eleventy.config.mjs", config));
    Ok(out)
}

const CONFIG: &str = "// Written by WebCraft. Builds the same pages as its plain export: about.html, not about/.
export default function (eleventyConfig) {
  eleventyConfig.addPassthroughCopy(\"style.css\");
  return { htmlTemplateEngine: \"njk\" };
}
";
