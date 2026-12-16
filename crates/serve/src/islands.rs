//! Island scripts under the page policy (issue #85b, `docs/design.md` §29): when the site sets `islandScripts: hashed`, each page whose
//! HTML islands hold inline scripts is served with a policy whose `script-src` also names the hash of each of them, and every other
//! answer keeps the site's one policy. The hashes are worked out once, at start, from the islands of the site as it was loaded
//! (`webcraft_export::island_scripts`): a site saved later is served with new hashes when `serve` loads it again.
//!
//! A page whose islands hold more than one policy may allow is refused at start, naming the page. What still doesn't run (a script by a
//! full address, an event-handler attribute, a `javascript:` address) is said at start, by page and island, never by quoting it.

use std::collections::{BTreeSet, HashMap};

use axum::http::HeaderValue;
use webcraft_export::PageScripts;
use webcraft_model::{Element, IslandScripts, IslandSyntax, MAX_ISLAND_SCRIPT_HASHES, Profile, Site, Tag};

use crate::ServeError;

/// Which page file an answer is, so [`crate::app`] can give it that page's policy. Set on the answers that are pages: the static page
/// files, and the pages drawn per request.
#[derive(Clone, Debug)]
pub(crate) struct PageFile(pub String);

/// The policies of the pages whose island scripts are allowed, and the counts the status and the start-up lines give.
#[derive(Default)]
pub(crate) struct IslandPolicy {
    /// The whole header value of each such page, by its file name (`about.html`).
    pub by_file: HashMap<String, HeaderValue>,
    /// Different inline scripts allowed, across the site.
    pub allowed: usize,
    /// Different inline scripts that don't run because the setting is `blocked`, and each thing an island holds that the policy
    /// can't allow.
    pub blocked: usize,
    /// What is said at start, one line each.
    pub lines: Vec<String>,
}

/// `base` with `hashes` added to its `script-src`. `base` is the site's policy, which always has `script-src 'self'`.
pub(crate) fn with_hashes(base: &str, hashes: &[&str]) -> String {
    let sources: String = hashes.iter().map(|h| format!(" '{h}'")).collect();
    base.split("; ")
        .map(|directive| if directive.starts_with("script-src ") { format!("{directive}{sources}") } else { directive.to_owned() })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The policy for each page of `site` whose island scripts may run, given the site's own policy `base`. An onion site has none: rule
/// 1 of its profile already refuses an island holding a script.
pub(crate) fn policy(site: &Site, base: &str) -> Result<IslandPolicy, ServeError> {
    let mut out = IslandPolicy::default();
    if site.profile == Profile::Onion || !has_html_islands(site) {
        return Ok(out);
    }
    let pages = webcraft_export::island_scripts(site).map_err(|e| ServeError::new(e.to_string()))?;
    let hashed = site.island_scripts == IslandScripts::Hashed;
    if hashed && let Some(over) = pages.iter().find(|p| p.too_many()) {
        return Err(ServeError::new(format!(
            "page {:?} has {} different island scripts, more than the {MAX_ISLAND_SCRIPT_HASHES} one page policy may allow; give it fewer, or set island scripts to blocked",
            over.slug,
            over.hashes().len()
        )));
    }
    let mut every: BTreeSet<&str> = BTreeSet::new();
    let mut on_pages = 0usize;
    for page in &pages {
        let hashes = page.hashes();
        if hashes.is_empty() {
            continue;
        }
        on_pages = on_pages.saturating_add(1);
        every.extend(hashes.iter().copied());
        if hashed {
            let value = HeaderValue::try_from(with_hashes(base, &hashes)).map_err(|_| ServeError::new("a page policy isn't a header"))?;
            out.by_file.insert(page.file.clone(), value);
        }
    }
    let scripts = every.len();
    let (n, s) = (scripts, if scripts == 1 { "script" } else { "scripts" });
    let (p, ps) = (on_pages, if on_pages == 1 { "page" } else { "pages" });
    if hashed {
        out.allowed = scripts;
        if scripts > 0 {
            out.lines.push(format!("{n} island {s} on {p} {ps} may run (allowed by hash)"));
        }
    } else {
        out.blocked = scripts;
        if scripts > 0 {
            let are = if scripts == 1 { "is" } else { "are" };
            out.lines.push(format!("{n} island {s} {are} blocked by the page policy; the site setting can allow them"));
        }
    }
    for page in &pages {
        out.blocked = out.blocked.saturating_add(page.not_run.len());
        out.lines.extend(not_run_lines(site, page));
    }
    Ok(out)
}

/// One line for each island's thing that doesn't run: the page, the island by its name (or its place), and what it is.
fn not_run_lines(site: &Site, page: &PageScripts) -> Vec<String> {
    let body = site.pages.iter().find(|p| p.slug == page.slug).map(|p| p.body.as_slice()).unwrap_or_default();
    page.not_run
        .iter()
        .map(|n| {
            let island = match element_at(body, &n.path).map(|el| el.name.trim()).filter(|name| !name.is_empty()) {
                Some(name) => format!("the island {name:?}"),
                None => format!("the island at {}", n.path.iter().map(usize::to_string).collect::<Vec<_>>().join(".")),
            };
            format!("page {:?}: {island} holds {}", page.slug, n.kind.words())
        })
        .collect()
}

/// Whether the site has an HTML island at all: a site with none isn't rendered again at start.
fn has_html_islands(site: &Site) -> bool {
    let mut todo: Vec<&Element> = site.pages.iter().flat_map(|p| p.body.iter()).collect();
    while let Some(el) = todo.pop() {
        if matches!(el.tag, Tag::Island { syntax: IslandSyntax::Html, .. }) {
            return true;
        }
        todo.extend(el.children.iter());
    }
    false
}

/// The element at `path` (child indices from the page body down), when there is one.
fn element_at<'a>(body: &'a [Element], path: &[usize]) -> Option<&'a Element> {
    let (first, rest) = path.split_first()?;
    let mut el = body.get(*first)?;
    for i in rest {
        el = el.children.get(*i)?;
    }
    Some(el)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_go_into_script_src_and_nowhere_else() {
        let got = with_hashes(crate::app::PAGE_CSP, &["sha256-A", "sha256-B"]);
        assert!(got.contains("script-src 'self' 'sha256-A' 'sha256-B'; style-src"), "{got}");
        assert_eq!(got.matches("sha256-").count(), 2, "{got}");
        assert_eq!(got.replace(" 'sha256-A' 'sha256-B'", ""), crate::app::PAGE_CSP, "the rest is unchanged");
    }
}
