//! The review draft (`docs/design.md` §14.4): the site as plain pages that carry its review marks as
//! `data-review` attributes, a feedback layer that makes them work, and the options that say where the
//! reader's notes go.
//!
//! A draft is for reading and answering, not for building, so it is plain HTML whatever the site's
//! final target. The layer is two files written exactly as they are in `assets/review/`: they are
//! output, not the app. Every address and the shared word are checked here, since they are written into
//! the pages and a script reads them.

use webcraft_model::{ReviewMark, Site};

use crate::{Build, ExportError, OutFile, STATUS_PATH, StatusFacts, html, ir, site_ir_for, status_file};

/// The stylesheet of the feedback layer, as it is written to `review/review.css`.
pub const LAYER_CSS: &str = include_str!("../assets/review/review.css");
/// The script of the feedback layer, as it is written to `review/review.js`.
pub const LAYER_JS: &str = include_str!("../assets/review/review.js");

const LAYER_CSS_PATH: &str = "review/review.css";
const LAYER_JS_PATH: &str = "review/review.js";

/// The longest address a draft is built with.
const MAX_ADDRESS: usize = 2000;
/// The longest shared word.
const MAX_GATE: usize = 64;
/// The longest site name the draft's notes carry (a slug).
const MAX_SITE_SLUG: usize = 64;

/// What a review draft is built with. Each address is where the layer sends to; with no `notes` the
/// draft saves a reader's notes as a file instead.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReviewOptions {
    /// The shared word the draft asks for before it shows. A door, not a lock: it is in the page.
    pub gate: Option<String>,
    /// Where a snapshot of the notes is posted (`POST`, JSON, answered with `{ "ok": true }`).
    pub notes: Option<String>,
    /// Where a file is put (`PUT <uploads>?name=…&note=…`, answered with `{ "key": "…" }`). Needs `notes`.
    pub uploads: Option<String>,
}

/// Exports the site as a review draft: the plain pages and stylesheet, every review mark as `data-review`
/// attributes (a question for the client stays, in the place its mark holds), and the feedback layer as
/// `review/review.css` and `review/review.js`, linked from every page. The pages come first, then
/// `style.css`, then the layer.
///
/// An address must be an `https:` URL, an `http:` URL on this machine (`localhost` or `127.0.0.1`), or a
/// path on the draft's own site (`/…`); `uploads` needs `notes`; a shared word is 1 to 64 printable ASCII
/// characters with no space at either end. Anything else is an [`ExportError::Review`].
pub fn review(site: &Site, options: &ReviewOptions) -> Result<Vec<OutFile>, ExportError> {
    build(site, options, None)
}

/// [`review`], with the client's status page (`review/status.html`, see [`StatusFacts`]) written last and linked from the
/// layer's bar through `data-review-status` on every page's `<body>`.
pub fn review_with_status(site: &Site, options: &ReviewOptions, status: &StatusFacts) -> Result<Vec<OutFile>, ExportError> {
    build(site, options, Some(status))
}

fn build(site: &Site, options: &ReviewOptions, status: Option<&StatusFacts>) -> Result<Vec<OutFile>, ExportError> {
    let gate = options.gate.as_deref().map(gate_ok).transpose()?;
    let notes = options.notes.as_deref().map(|a| address_ok("notes", a)).transpose()?;
    let uploads = options.uploads.as_deref().map(|a| address_ok("uploads", a)).transpose()?;
    if uploads.is_some() && notes.is_none() {
        return Err(ExportError::Review("an uploads address needs a notes address too: files are kept with the notes they belong to".to_owned()));
    }
    let mut draft = site_ir_for(site, Build::Review, false)?;
    draft.head.push_str(&format!("<link rel=\"stylesheet\" href=\"{LAYER_CSS_PATH}\">\n<script defer src=\"{LAYER_JS_PATH}\"></script>\n"));
    let slug = site_slug(&site.name);
    for page in &mut draft.pages {
        page.body_attrs = body_attrs(&slug, page, gate, notes, uploads, status.is_some());
    }
    let (mut files, _) = html::render(&draft)?;
    files.push(OutFile { path: LAYER_CSS_PATH.to_owned(), contents: LAYER_CSS.to_owned() });
    files.push(OutFile { path: LAYER_JS_PATH.to_owned(), contents: LAYER_JS.to_owned() });
    if let Some(facts) = status {
        let page = status_file(facts, &files)?;
        files.push(page);
    }
    Ok(files)
}

/// The attributes of a page's `<body>`: which site and page it is, and where its notes go.
fn body_attrs(site: &str, page: &ir::PageIr, gate: Option<&str>, notes: Option<&str>, uploads: Option<&str>, status: bool) -> Vec<(String, String)> {
    let mut attrs = vec![("data-review-site".to_owned(), site.to_owned()), ("data-review-page".to_owned(), page.slug.clone())];
    for (name, value) in [("data-review-notes", notes), ("data-review-uploads", uploads), ("data-review-gate", gate)] {
        if let Some(value) = value {
            attrs.push((name.to_owned(), value.to_owned()));
        }
    }
    if status {
        attrs.push(("data-review-status".to_owned(), STATUS_PATH.to_owned()));
    }
    attrs
}

/// The attributes that write `mark` on its element, raw.
pub(crate) fn mark_attrs(mark: &ReviewMark) -> Vec<(String, String)> {
    let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    match mark {
        ReviewMark::Fill { id, label } => vec![pair("data-review", "fill"), pair("data-review-id", id), pair("data-review-label", label)],
        ReviewMark::Ask { id, .. } => vec![pair("data-review", "ask"), pair("data-review-id", id)],
        ReviewMark::Note { label } => vec![pair("data-review-note", label)],
        ReviewMark::Slot { id, label, ratio } => {
            let mut attrs = vec![pair("data-review", "slot"), pair("data-review-id", id), pair("data-review-label", label)];
            if let Some((w, h)) = ratio {
                attrs.push(pair("data-review-ratio", &format!("{w}/{h}")));
            }
            attrs
        }
    }
}

/// The site's name as the notes call it: `a-z`, `0-9` and `-`, at most 64 characters, or `site`.
pub(crate) fn site_slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_end_matches('-').chars().take(MAX_SITE_SLUG).collect();
    let slug = slug.trim_end_matches('-').to_owned();
    if slug.is_empty() { "site".to_owned() } else { slug }
}

/// `gate` when it can be typed into a box and sent in a header: 1 to 64 printable ASCII characters with no
/// space at either end.
fn gate_ok(gate: &str) -> Result<&str, ExportError> {
    let printable = gate.bytes().all(|b| (0x20..0x7f).contains(&b));
    if gate.is_empty() || gate.len() > MAX_GATE || !printable || gate.trim() != gate {
        return Err(ExportError::Review(format!(
            "the shared word must be 1 to {MAX_GATE} letters, digits or symbols of the basic keyboard, with no space at either end"
        )));
    }
    Ok(gate)
}

/// `address` when a draft may send to it: an `https:` URL, an `http:` URL on this machine, or a path on
/// the draft's own site. `what` names it in the sentence.
fn address_ok<'a>(what: &str, address: &'a str) -> Result<&'a str, ExportError> {
    let refuse = |why: &str| {
        Err(ExportError::Review(format!(
            "the {what} address {address:?} {why}; use an https address, an http address on this machine (localhost or 127.0.0.1), or a path on the draft's own site starting with /"
        )))
    };
    if address.is_empty() || address.len() > MAX_ADDRESS {
        return refuse("is empty or too long");
    }
    if address.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\' || c == '"' || c == '<' || c == '>') {
        return refuse("has a space, a backslash or a character that can't be in an address");
    }
    let lower = address.to_ascii_lowercase();
    let ok = if let Some(rest) = lower.strip_prefix("https://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        !host.is_empty() && !host.starts_with('@') && !host.starts_with(':')
    } else if let Some(rest) = lower.strip_prefix("http://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        let name = host.split(':').next().unwrap_or("");
        let port_ok = host.split_once(':').is_none_or(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()));
        (name == "localhost" || name == "127.0.0.1") && port_ok
    } else {
        address.starts_with('/') && !address.starts_with("//")
    };
    if ok { Ok(address) } else { refuse("is not one a draft may send to") }
}
