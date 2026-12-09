//! Hand-written HTML that the model can't hold, kept as an island of syntax `html`.
//!
//! A `<script>` is lifted out of the text before `webcraft-htmlread` reads the page: that reader drops
//! scripts, and the island needs the tag as it was written. A script this program or the feedback
//! layer wrote (`mode.js`, `video.js`, `review/review.js`, `/shared/draft.js`) is left for the reader
//! to drop, so a site this program exported doesn't gain an island. Anything else the model can't
//! draw — an inline element, a tag it has no element for — becomes an island when the page is read,
//! its source the element's markup. An inline element that carries a review hook stays flattened,
//! so its words and the note about the hook are kept as they were.

use craft_html::escape_dq;
use webcraft_htmlread::{Element as HtmlEl, Node as HtmlNode, is_void};

/// The element a lifted script is replaced with. A name HTML doesn't use, so a hand-written page
/// doesn't already have one, and the reader can tell it from a tag it should keep.
pub(crate) const PLACEHOLDER: &str = "x-wc-island";

/// What the import report says about an HTML island, including that the site rates X. The check
/// reports every island, and a `<script>` is code that runs when a project is built, so the rating
/// counts it as X until it is replaced. The line says so, rather than only listing what was kept.
pub(crate) const WHY: &str = "kept as code: WebCraft can't draw it, so it is kept as written. The check reports it, and a site that holds this code rates X until the code is replaced";

/// `html` with each hand-written `<script>` replaced by a [`PLACEHOLDER`], and the scripts in the
/// order those placeholders number. A script this program wrote is copied through unchanged.
pub(crate) fn lift_scripts(html: &str) -> (String, Vec<String>) {
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len());
    let mut sources = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            let next = bytes[i..].iter().position(|b| *b == b'<').map_or(bytes.len(), |p| i.saturating_add(p));
            out.push_str(html.get(i..next).unwrap_or(""));
            i = next;
            continue;
        }
        if bytes.get(i..i.saturating_add(4)) == Some(b"<!--") {
            let end = html
                .get(i.saturating_add(4)..)
                .and_then(|rest| rest.find("-->"))
                .map_or(bytes.len(), |p| i.saturating_add(4).saturating_add(p).saturating_add(3));
            out.push_str(html.get(i..end).unwrap_or(""));
            i = end;
            continue;
        }
        if let Some(name) = raw_at(bytes, i) {
            let end = element_end(html, i, name);
            out.push_str(html.get(i..end).unwrap_or(""));
            i = end;
            continue;
        }
        if script_at(bytes, i) {
            let end = element_end(html, i, b"script");
            let tag_end = start_tag_end(html, i).unwrap_or(end);
            let source = html.get(i..end).unwrap_or("");
            let tag = html.get(i..tag_end).unwrap_or("");
            if script_we_drop(tag) {
                out.push_str(source);
            } else {
                let n = sources.len();
                sources.push(source.to_owned());
                out.push('<');
                out.push_str(PLACEHOLDER);
                out.push_str(" data-i=\"");
                out.push_str(&n.to_string());
                out.push_str("\"></");
                out.push_str(PLACEHOLDER);
                out.push('>');
            }
            i = end;
            continue;
        }
        if tag_at(bytes, i) {
            let end = start_tag_end(html, i).unwrap_or(bytes.len());
            out.push_str(html.get(i..end).unwrap_or(""));
            i = end;
            continue;
        }
        out.push('<');
        i = i.saturating_add(1);
    }
    (out, sources)
}

/// The markup of `el`, with a lifted script put back as it was written. Iterative: a deep tree
/// doesn't recurse.
pub(crate) fn outer_html(el: &HtmlEl, scripts: &[String]) -> String {
    enum Job<'a> {
        Open(&'a HtmlEl),
        Close(String),
        Text(&'a str),
    }
    let mut out = String::new();
    let mut stack = vec![Job::Open(el)];
    while let Some(job) = stack.pop() {
        match job {
            Job::Close(name) => {
                out.push_str("</");
                out.push_str(&name);
                out.push('>');
            }
            Job::Text(text) => out.push_str(&escape_text(text)),
            Job::Open(el) => {
                if el.name == PLACEHOLDER {
                    if let Some(source) = el.attr("data-i").and_then(|i| i.parse::<usize>().ok()).and_then(|i| scripts.get(i)) {
                        out.push_str(source);
                    }
                    continue;
                }
                out.push('<');
                out.push_str(&el.name);
                for (name, value) in &el.attrs {
                    out.push(' ');
                    out.push_str(name);
                    out.push_str("=\"");
                    out.push_str(&escape_dq(value));
                    out.push('"');
                }
                if is_void(&el.name) {
                    out.push('>');
                    continue;
                }
                out.push('>');
                stack.push(Job::Close(el.name.clone()));
                for child in el.children.iter().rev() {
                    match child {
                        HtmlNode::Text(text) => stack.push(Job::Text(text)),
                        HtmlNode::Element(child) => stack.push(Job::Open(child)),
                    }
                }
            }
        }
    }
    out
}

fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// A script the reader already drops, which must not become an island: the light/dark switch, the
/// poster-first video, and the feedback layer (this program's `review/review.js`, and the
/// prototype's `/shared/draft.js`). A hand-written script is not one of these.
fn script_we_drop(start_tag: &str) -> bool {
    let Some(src) = attr_value(start_tag, "src") else { return false };
    let path = src.split(['?', '#']).next().unwrap_or("").trim();
    let path = path.trim_start_matches('/');
    let path = path.strip_prefix("./").unwrap_or(path);
    matches!(path, "mode.js" | "video.js" | "review/review.js" | "shared/draft.js")
}

fn attr_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut search = 0;
    while let Some(rel) = lower.get(search..).and_then(|rest| rest.find(name)) {
        let at = search.saturating_add(rel);
        let before = at.checked_sub(1).and_then(|i| lower.as_bytes().get(i)).copied();
        let before_ok = before.is_none_or(|b| b.is_ascii_whitespace() || b == b'<');
        let after = at.saturating_add(name.len());
        if before_ok && let Some(rest) = tag.get(after..) {
            let rest = rest.trim_start();
            if let Some(value) = rest.strip_prefix('=') {
                return Some(unquote(value.trim_start()));
            }
        }
        search = after;
        if search <= at {
            break;
        }
    }
    None
}

fn unquote(value: &str) -> &str {
    let Some(q) = value.chars().next() else { return "" };
    if q == '"' || q == '\'' {
        let rest = value.get(q.len_utf8()..).unwrap_or("");
        let end = rest.find(q).unwrap_or(rest.len());
        return rest.get(..end).unwrap_or("");
    }
    let end = value.find(|c: char| c.is_ascii_whitespace() || c == '>').unwrap_or(value.len());
    value.get(..end).unwrap_or("")
}

fn script_at(bytes: &[u8], i: usize) -> bool {
    tag_named(bytes, i, b"script")
}

fn raw_at(bytes: &[u8], i: usize) -> Option<&'static [u8]> {
    [b"textarea".as_slice(), b"title".as_slice(), b"style".as_slice()].into_iter().find(|name| tag_named(bytes, i, name))
}

fn tag_at(bytes: &[u8], i: usize) -> bool {
    match bytes.get(i.saturating_add(1)).copied() {
        Some(b'/') => bytes.get(i.saturating_add(2)).is_some_and(|b| b.is_ascii_alphabetic()),
        Some(b) => b.is_ascii_alphabetic(),
        None => false,
    }
}

fn tag_named(bytes: &[u8], i: usize, name: &[u8]) -> bool {
    let start = i.saturating_add(1);
    let Some(got) = bytes.get(start..start.saturating_add(name.len())) else { return false };
    if !got.eq_ignore_ascii_case(name) {
        return false;
    }
    matches!(bytes.get(start.saturating_add(name.len())).copied(), Some(b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r' | 0x0c))
}

/// The index just after the `>` that ends the start tag at `i`, or the end of `html` when it never comes.
fn start_tag_end(html: &str, i: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut j = i.saturating_add(1);
    let mut quote = 0u8;
    while let Some(b) = bytes.get(j).copied() {
        j = j.saturating_add(1);
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = b;
            continue;
        }
        if b == b'>' {
            return Some(j);
        }
    }
    None
}

/// Where the element that opened at `open` (a start tag) ends, including its close tag. An element
/// that is never closed runs to the end of the text, which is what a `<script>` does.
fn element_end(html: &str, open: usize, name: &[u8]) -> usize {
    let Some(tag_end) = start_tag_end(html, open) else { return html.len() };
    let self_close = tag_end >= 2 && html.as_bytes().get(tag_end.saturating_sub(2)) == Some(&b'/');
    if self_close { tag_end } else { close_from(html, tag_end, name) }
}

fn close_from(html: &str, from: usize, name: &[u8]) -> usize {
    let bytes = html.as_bytes();
    let mut j = from;
    while j < bytes.len() {
        if bytes.get(j) == Some(&b'<')
            && bytes.get(j.saturating_add(1)) == Some(&b'/')
            && let Some(got) = bytes.get(j.saturating_add(2)..j.saturating_add(2).saturating_add(name.len()))
            && got.eq_ignore_ascii_case(name)
        {
            let mut k = j.saturating_add(2).saturating_add(name.len());
            while bytes.get(k).is_some_and(|b| b.is_ascii_whitespace()) {
                k = k.saturating_add(1);
            }
            if bytes.get(k) == Some(&b'>') {
                return k.saturating_add(1);
            }
        }
        j = j.saturating_add(1);
    }
    html.len()
}
