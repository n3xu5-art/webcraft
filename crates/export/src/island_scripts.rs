//! The inline scripts a site's HTML islands hold, as `webcraft-cli serve`'s page policy allows them when the site sets
//! [`IslandScripts::Hashed`] (issue #85, `docs/design.md` §29).
//!
//! The scripts come from the islands of the model and nothing else, so a script that reached a page some other way is never
//! allowed. Each one is hashed as the page file has it: the HTML writer re-indents an island to its place in the page, which changes
//! the text between a script's tags, so the island's lines are read back from the very text [`crate::export_with_map`] writes, by
//! the line map the writer keeps as it writes. A test exports the test sites and checks each hash against its page's file.
//!
//! What still doesn't run under the policy is listed too, once per island and kind: a script loaded by a full address, an
//! event-handler attribute, and a `javascript:` address. They are listed by island, never by quoting the script.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use craft_html::{Lexer, Options, Token};
use sha2::{Digest, Sha256};
use webcraft_model::{IslandScripts, IslandSyntax, MAX_ISLAND_SCRIPT_HASHES, Site, Tag};

use crate::ExportError;
use crate::ir::Node;

/// One inline script of one island, allowed by its hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IslandScript {
    /// The island's path on its page, as every problem's is.
    pub path: Vec<usize>,
    /// The policy source that allows it, without quotes: `sha256-` and the base64 of the SHA-256 of its text.
    pub hash: String,
}

/// What an island holds that the policy doesn't let run, even with [`IslandScripts::Hashed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotRun {
    /// A `<script src>` with a full address (`https://…`, `//…`): the policy names no other origin. A script file of the site's own,
    /// by a path, already runs.
    Address,
    /// An event-handler attribute (`onclick="…"`), which would need `'unsafe-hashes'`.
    Handler,
    /// A `javascript:` address in a link, a form or a frame.
    ScriptUrl,
}

impl NotRun {
    /// What the island holds, in words, to follow "an island holds".
    pub const fn words(self) -> &'static str {
        match self {
            NotRun::Address => "a script loaded from a full address, which the page policy doesn't name",
            NotRun::Handler => "an event-handler attribute (like onclick), which the page policy doesn't let run",
            NotRun::ScriptUrl => "a javascript: address, which the page policy doesn't let run",
        }
    }
}

/// One island's thing that doesn't run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IslandNotRun {
    pub path: Vec<usize>,
    pub kind: NotRun,
}

/// The inline scripts of one page's islands, and what of theirs won't run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageScripts {
    /// The page's slug.
    pub slug: String,
    /// The file the page is written to, like `about.html`.
    pub file: String,
    /// Every inline script that would run with its hash allowed, in document order. Two scripts with the same text have the same hash.
    pub scripts: Vec<IslandScript>,
    /// What won't run, in document order, once per island and kind.
    pub not_run: Vec<IslandNotRun>,
}

impl PageScripts {
    /// The page's policy sources, each once, in the order the scripts first appear.
    pub fn hashes(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for script in &self.scripts {
            if !out.contains(&script.hash.as_str()) {
                out.push(&script.hash);
            }
        }
        out
    }

    /// Whether the page carries more hashes than one policy may ([`MAX_ISLAND_SCRIPT_HASHES`]).
    pub fn too_many(&self) -> bool {
        self.hashes().len() > MAX_ISLAND_SCRIPT_HASHES
    }
}

/// The inline scripts of every page's HTML islands, page by page in site order, as the plain export writes them. Whatever
/// [`Site::island_scripts`] says: the caller decides whether to allow them. A site with mirrors is its main version, as export writes.
pub fn island_scripts(site: &Site) -> Result<Vec<PageScripts>, ExportError> {
    let ir = crate::site_ir(site)?;
    let (files, map) = crate::html::render(&ir)?;
    let mut out = Vec::with_capacity(ir.pages.len());
    for (i, page) in ir.pages.iter().enumerate() {
        let mut found = PageScripts { slug: page.slug.clone(), file: page.file.clone(), ..PageScripts::default() };
        let (Some(file), Some(lines)) = (files.get(i), map.pages.get(i)) else {
            out.push(found);
            continue;
        };
        let text: Vec<&str> = file.contents.split('\n').collect();
        for path in html_islands(&page.body) {
            let Some(at) = lines.html.get(&path) else { continue };
            let written = text.get(at.first.saturating_sub(1)..at.last.min(text.len())).map(|l| l.join("\n")).unwrap_or_default();
            read_island(&written, &path, &mut found);
        }
        out.push(found);
    }
    Ok(out)
}

/// The policy sources of the page `page` (a slug): [`PageScripts::hashes`], or none for a page the site doesn't have.
pub fn island_script_hashes(site: &Site, page: &str) -> Result<Vec<String>, ExportError> {
    Ok(island_scripts(site)?.into_iter().find(|p| p.slug == page).map(|p| p.hashes().into_iter().map(str::to_owned).collect()).unwrap_or_default())
}

/// Whether any HTML island of the site holds something that looks like a script tag: a quick test before the site is rendered,
/// so a site with none costs nothing.
pub fn may_hold_scripts(site: &Site) -> bool {
    let mut todo: Vec<&webcraft_model::Element> = site.pages.iter().flat_map(|p| p.body.iter()).collect();
    while let Some(el) = todo.pop() {
        if let Tag::Island { syntax: IslandSyntax::Html, source } = &el.tag
            && source.to_ascii_lowercase().contains("<script")
        {
            return true;
        }
        todo.extend(el.children.iter());
    }
    false
}

/// Whether the setting is on and a page holds more than [`MAX_ISLAND_SCRIPT_HASHES`]: the pages that do, with their count.
pub fn over_limit(site: &Site) -> Vec<(String, usize)> {
    if site.island_scripts != IslandScripts::Hashed || !may_hold_scripts(site) {
        return Vec::new();
    }
    island_scripts(site)
        .map_or_else(|_| Vec::new(), |pages| pages.iter().filter(|p| p.too_many()).map(|p| (p.slug.clone(), p.hashes().len())).collect())
}

/// The paths of the HTML islands in a page's tree, in document order. Islands of other syntaxes are written as a comment by the
/// plain export, so they hold nothing that runs.
fn html_islands(body: &[Node]) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut todo: Vec<&Node> = body.iter().rev().collect();
    while let Some(node) = todo.pop() {
        match node {
            Node::Island { syntax: IslandSyntax::Html, path, .. } => out.push(path.clone()),
            Node::Element(el) => todo.extend(el.children.iter().rev()),
            Node::Island { .. } | Node::Text(_) => {}
        }
    }
    out
}

/// The attributes that hold an address a `javascript:` scheme would run from.
const URL_ATTRS: [&str; 7] = ["href", "src", "action", "formaction", "xlink:href", "data", "poster"];

/// Reads one island as written and adds its scripts and what won't run to `found`.
fn read_island(written: &str, path: &[usize], found: &mut PageScripts) {
    let options = Options { raw_text: &["textarea", "title", "xmp"], ..Options::default() };
    let mut lexer = Lexer::with(written, options);
    let mut kinds: Vec<NotRun> = Vec::new();
    while let Some(token) = lexer.next() {
        let Token::Start(tag) = token else { continue };
        if tag.attrs.iter().any(|(name, _)| name.len() > 2 && name.get(..2).is_some_and(|on| on.eq_ignore_ascii_case("on"))) {
            kinds.push(NotRun::Handler);
        }
        if tag.attributes().any(|(name, value)| URL_ATTRS.iter().any(|u| u.eq_ignore_ascii_case(name)) && is_script_url(&value)) {
            kinds.push(NotRun::ScriptUrl);
        }
        match tag.name.as_str() {
            "script" => {
                let src = tag.attr("src");
                let runs = runs_as_script(tag.attr("type").as_deref(), tag.attr("language").as_deref());
                let text = lexer.raw_content("script");
                match src {
                    Some(src) if is_full_address(&src) => kinds.push(NotRun::Address),
                    // A script file of the site's own: `'self'` already lets it run.
                    Some(_) => {}
                    None if runs => found.scripts.push(IslandScript { path: path.to_vec(), hash: hash(text) }),
                    // A data block (`application/ld+json` and the like) never runs.
                    None => {}
                }
            }
            "style" => {
                lexer.raw_content("style");
            }
            _ => {}
        }
    }
    kinds.sort_unstable();
    kinds.dedup();
    found.not_run.extend(kinds.into_iter().map(|kind| IslandNotRun { path: path.to_vec(), kind }));
}

/// What one island's own source holds, for the editor's inspector (#85c): how many different inline scripts would run with their hash
/// allowed, and each kind of thing that won't run, once. Read from the source as stored; the hashes `serve` sends are read from the
/// page as written ([`island_scripts`]), which can differ in indentation but never in what runs.
pub fn island_summary(source: &str) -> (usize, Vec<NotRun>) {
    let mut found = PageScripts::default();
    read_island(source, &[], &mut found);
    let distinct: std::collections::BTreeSet<&str> = found.scripts.iter().map(|s| s.hash.as_str()).collect();
    (distinct.len(), found.not_run.into_iter().map(|n| n.kind).collect())
}

/// The policy source for a script's text: CR LF and lone CR made LF, as the HTML parser makes them before the script exists, then
/// SHA-256 as base64.
pub fn hash(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    format!("sha256-{}", STANDARD.encode(Sha256::digest(text.as_bytes())))
}

/// The JavaScript MIME type essences HTML runs a classic script for.
const JS_TYPES: [&str; 16] = [
    "application/ecmascript",
    "application/javascript",
    "application/x-ecmascript",
    "application/x-javascript",
    "text/ecmascript",
    "text/javascript",
    "text/javascript1.0",
    "text/javascript1.1",
    "text/javascript1.2",
    "text/javascript1.3",
    "text/javascript1.4",
    "text/javascript1.5",
    "text/jscript",
    "text/livescript",
    "text/x-ecmascript",
    "text/x-javascript",
];

/// Whether a `<script>` with these `type` and `language` attributes is run by the browser, as HTML decides: no type and no
/// language, an empty type, a JavaScript MIME type (no parameters), `module`, or `importmap` (an inline import map is governed by
/// `script-src` too). Anything else is a data block.
fn runs_as_script(kind: Option<&str>, language: Option<&str>) -> bool {
    let essence = match (kind, language) {
        (Some(kind), _) => kind.trim_matches(|c: char| c.is_ascii_whitespace()).to_ascii_lowercase(),
        (None, Some(language)) if !language.is_empty() => format!("text/{}", language.to_ascii_lowercase()),
        (None, _) => String::new(),
    };
    essence.is_empty() || essence == "module" || essence == "importmap" || JS_TYPES.contains(&essence.as_str())
}

/// Whether a `src` is a full address, with a scheme or starting `//`, rather than a path on the site.
fn is_full_address(src: &str) -> bool {
    let src = src.trim();
    if src.starts_with("//") || src.starts_with("\\\\") {
        return true;
    }
    let scheme_end = src.find(':');
    let path_start = src.find(['/', '?', '#']);
    match (scheme_end, path_start) {
        (Some(colon), Some(slash)) => colon < slash,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// Whether an address runs script: `javascript:`, ignoring case, spaces and control characters a browser would skip.
fn is_script_url(value: &str) -> bool {
    let scheme: String = value.trim_start().chars().filter(|c| !c.is_ascii_whitespace() && !c.is_control()).take(11).collect();
    scheme.to_ascii_lowercase().starts_with("javascript:")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_that_run() {
        for (kind, language) in [(None, None), (Some(""), None), (Some(" text/javascript "), None), (Some("MODULE"), None), (Some("importmap"), None)]
        {
            assert!(runs_as_script(kind, language), "{kind:?}");
        }
        assert!(runs_as_script(None, Some("JavaScript")));
        for kind in ["application/ld+json", "text/javascript; charset=utf-8", "text/template", "speculationrules"] {
            assert!(!runs_as_script(Some(kind), None), "{kind}");
        }
    }

    #[test]
    fn addresses() {
        for full in ["https://cdn.example/x.js", "//cdn.example/x.js", "http:x.js", "data:text/javascript,1"] {
            assert!(is_full_address(full), "{full}");
        }
        for own in ["/app.js", "app.js", "js/a:b.js", "?v=1:2"] {
            assert!(!is_full_address(own), "{own}");
        }
        assert!(is_script_url(" JaVa\tScript:alert(1)"));
        assert!(!is_script_url("/javascript:"));
    }

    #[test]
    fn line_endings_do_not_change_the_hash() {
        assert_eq!(hash("a\r\nb\rc"), hash("a\nb\nc"));
        // The SHA-256 of the empty string, as CSP spells it.
        assert_eq!(hash(""), "sha256-47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=");
    }
}
