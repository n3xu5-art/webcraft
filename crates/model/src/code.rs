//! Code islands and page code (`docs/design.md` §12.5): what a framework page holds that WebCraft
//! can't draw, kept as text.
//!
//! An island is an element ([`crate::Tag::Island`]) whose `source` is all of it; page code
//! ([`PageCode`]) is the rest of a component file, with the page's markup replaced by one marker
//! line. WebCraft never parses or runs either: they are text here and in every crate that reads the
//! model, and they run only when an exported project is built. The size caps and the marker rule are
//! one definition, [`code_ok`], which `file` applies to every site it reads and `edit` and `export`
//! apply to every site they make. Nothing here recurses over the tree.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Element, Page, Site, Tag};

/// The longest source an island may hold, in bytes.
pub const MAX_ISLAND_BYTES: usize = 64 * 1024;
/// The longest page code, in bytes.
pub const MAX_PAGE_CODE_BYTES: usize = 1024 * 1024;
/// The longest stylesheet island, in bytes. Separate from [`MAX_ISLAND_BYTES`]: a real sheet is larger
/// than one element of code.
pub const MAX_STYLE_ISLAND_BYTES: usize = 256 * 1024;

/// The most inline-script hashes one page's policy may carry when [`IslandScripts::Hashed`] lets island scripts run under
/// `webcraft-cli serve` (issue #85, `docs/design.md` §29). Past it the page is a problem while editing and `serve` refuses the site.
pub const MAX_ISLAND_SCRIPT_HASHES: usize = 32;

/// Whether the inline scripts an HTML island holds may run when `webcraft-cli serve` serves the site (issue #85, `docs/design.md` §29).
/// `serve`'s page policy lets only the site's own script files run; with [`IslandScripts::Hashed`] each page's policy also names the
/// SHA-256 of each inline script its islands hold, so exactly that text runs and nothing else. Other hosts send no policy and are not
/// affected either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IslandScripts {
    /// The policy is left as it is, so island scripts don't run under `serve`. The default, and left out of the file.
    #[default]
    Blocked,
    /// Each page's policy allows the inline scripts of its islands, by hash.
    Hashed,
}

impl IslandScripts {
    /// Both settings, in the order the editor lists them.
    pub const ALL: [IslandScripts; 2] = [IslandScripts::Blocked, IslandScripts::Hashed];

    /// Whether this is [`IslandScripts::Blocked`] (serde leaves it out of the file).
    pub fn is_blocked(&self) -> bool {
        matches!(self, IslandScripts::Blocked)
    }

    /// The word this setting has in a `.webcraft` file and in a command (`blocked`, `hashed`).
    pub const fn word(self) -> &'static str {
        match self {
            IslandScripts::Blocked => "blocked",
            IslandScripts::Hashed => "hashed",
        }
    }
}

/// The language an island's source, or a page's code, is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IslandSyntax {
    /// JSX for React and Preact.
    Jsx,
    /// JSX for Solid.
    SolidJsx,
    /// TSX for React and Preact: JSX in a TypeScript file.
    Tsx,
    /// TSX for Solid.
    SolidTsx,
    /// A Vue template.
    Vue,
    Svelte,
    Astro,
    /// Nunjucks (Eleventy).
    Nunjucks,
    /// Liquid (Jekyll).
    Liquid,
    /// Go templates (Hugo).
    GoTemplate,
    /// Jinja, and askama's templates, which read the same.
    Jinja,
    /// Plain HTML: an element, or a `<script>`, that a hand-written page holds and the model can't
    /// draw. An element only — never a page's code ([`IslandSyntax::for_page`]).
    Html,
}

impl IslandSyntax {
    /// Every syntax, in the order the editor lists them. HTML is last: it is the plain-page syntax,
    /// and the framework and template syntaxes keep the order they had.
    pub const ALL: [IslandSyntax; 12] = [
        IslandSyntax::Jsx,
        IslandSyntax::Tsx,
        IslandSyntax::SolidJsx,
        IslandSyntax::SolidTsx,
        IslandSyntax::Vue,
        IslandSyntax::Svelte,
        IslandSyntax::Astro,
        IslandSyntax::Nunjucks,
        IslandSyntax::Liquid,
        IslandSyntax::GoTemplate,
        IslandSyntax::Jinja,
        IslandSyntax::Html,
    ];

    /// What the language is called, as a sentence says it ("JSX", "Vue template").
    pub fn name(self) -> &'static str {
        match self {
            IslandSyntax::Jsx => "JSX",
            IslandSyntax::Tsx => "TSX",
            IslandSyntax::SolidJsx => "Solid JSX",
            IslandSyntax::SolidTsx => "Solid TSX",
            IslandSyntax::Vue => "Vue template",
            IslandSyntax::Svelte => "Svelte",
            IslandSyntax::Astro => "Astro",
            IslandSyntax::Nunjucks => "Nunjucks",
            IslandSyntax::Liquid => "Liquid",
            IslandSyntax::GoTemplate => "Go template",
            IslandSyntax::Jinja => "Jinja",
            IslandSyntax::Html => "HTML",
        }
    }

    /// The word this syntax has in a `.webcraft` file (`jsx`, `goTemplate`, `html`).
    pub const fn word(self) -> &'static str {
        match self {
            IslandSyntax::Jsx => "jsx",
            IslandSyntax::Tsx => "tsx",
            IslandSyntax::SolidJsx => "solidJsx",
            IslandSyntax::SolidTsx => "solidTsx",
            IslandSyntax::Vue => "vue",
            IslandSyntax::Svelte => "svelte",
            IslandSyntax::Astro => "astro",
            IslandSyntax::Nunjucks => "nunjucks",
            IslandSyntax::Liquid => "liquid",
            IslandSyntax::GoTemplate => "goTemplate",
            IslandSyntax::Jinja => "jinja",
            IslandSyntax::Html => "html",
        }
    }

    /// Whether a page's code may be written in this syntax. HTML islands are elements only: a page
    /// has no HTML code around its markup, so [`PageCode::marker_lines`] is 0 for HTML whatever the
    /// source holds, and [`page_code_error`] refuses it.
    pub const fn for_page(self) -> bool {
        !matches!(self, IslandSyntax::Html)
    }

    /// The line page code holds where the page's markup goes: the language's own comment, holding
    /// `webcraft:content`.
    ///
    /// HTML is never page code, so it has no marker line. The HTML comment returned here is not
    /// counted by [`PageCode::marker_lines`] and does not make HTML page code valid.
    pub fn marker(self) -> &'static str {
        match self {
            IslandSyntax::Jsx | IslandSyntax::Tsx | IslandSyntax::SolidJsx | IslandSyntax::SolidTsx => "{/* webcraft:content */}",
            IslandSyntax::Vue | IslandSyntax::Svelte | IslandSyntax::Astro | IslandSyntax::Html => "<!-- webcraft:content -->",
            IslandSyntax::Nunjucks | IslandSyntax::Jinja => "{# webcraft:content #}",
            IslandSyntax::Liquid => "{% comment %}webcraft:content{% endcomment %}",
            IslandSyntax::GoTemplate => "{{/* webcraft:content */}}",
        }
    }
}

/// The rest of a component file: what is around a page's markup. `source` holds the text with the
/// markup replaced by one line, [`IslandSyntax::marker`], so export can put the markup back exactly
/// where it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageCode {
    pub syntax: IslandSyntax,
    pub source: String,
}

impl PageCode {
    /// How many lines of the source hold only the marker (spaces around it don't count). A page's
    /// code needs exactly one. HTML is never page code, so this is 0 for it even when the source
    /// holds the HTML comment [`IslandSyntax::marker`] returns: there is no marker to count.
    pub fn marker_lines(&self) -> usize {
        if !self.syntax.for_page() {
            return 0;
        }
        let marker = self.syntax.marker();
        self.source.split('\n').filter(|line| line.trim() == marker).count()
    }
}

/// An island, or page code, that breaks a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeError {
    /// The page's file name (its slug).
    pub page: String,
    /// The element's layer name, or `code` if it has none; empty for a page's code.
    pub element: String,
    /// A sentence.
    pub why: String,
}

impl fmt::Display for CodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (on page {:?})", self.why, self.page)
    }
}

impl std::error::Error for CodeError {}

/// The sentence for an island source that is too long, or `None`.
pub fn island_source_error(source: &str) -> Option<String> {
    (source.len() > MAX_ISLAND_BYTES).then(|| format!("a piece of code holds {} bytes; the limit is {MAX_ISLAND_BYTES}", source.len()))
}

/// The sentence for page code that is too long, is a syntax that isn't page code, or lacks its
/// marker, or `None`.
pub fn page_code_error(code: &PageCode) -> Option<String> {
    if !code.syntax.for_page() {
        return Some(format!("{} is kept as an element on the page, not as the page's code", code.syntax.name()));
    }
    if code.source.len() > MAX_PAGE_CODE_BYTES {
        return Some(format!("the page's code holds {} bytes; the limit is {MAX_PAGE_CODE_BYTES}", code.source.len()));
    }
    match code.marker_lines() {
        1 => None,
        n => Some(format!(
            "the page's {} code needs exactly one line holding only {}, where the page's content goes; it has {n}",
            code.syntax.name(),
            code.syntax.marker()
        )),
    }
}

/// The sentence for an island that breaks a rule of its own (the content rules say where it may
/// stand), or `None` for any other element.
fn island_error(el: &Element) -> Option<String> {
    let Tag::Island { source, .. } = &el.tag else {
        return None;
    };
    if el.text.is_some() {
        return Some("a piece of code has no text of its own: its source is all of it".to_owned());
    }
    if !el.children.is_empty() {
        return Some("a piece of code holds no elements: its source is all of it".to_owned());
    }
    island_source_error(source)
}

fn element_name(el: &Element) -> String {
    if el.name.is_empty() { "code".to_owned() } else { el.name.clone() }
}

/// Checks one page: its code, then each island in document order; the first break is returned. Walks
/// with its own stack, so a deep tree can't overflow the call stack.
pub fn page_code_ok(page: &Page) -> Result<(), CodeError> {
    if let Some(why) = page.code.as_ref().and_then(page_code_error) {
        return Err(CodeError { page: page.slug.clone(), element: String::new(), why });
    }
    let mut todo: Vec<&Element> = page.body.iter().rev().collect();
    while let Some(el) = todo.pop() {
        if let Some(why) = island_error(el) {
            return Err(CodeError { page: page.slug.clone(), element: element_name(el), why });
        }
        todo.extend(el.children.iter().rev());
    }
    Ok(())
}

/// Checks the rules for code on a site, page by page; the first break is returned.
pub fn code_ok(site: &Site) -> Result<(), CodeError> {
    site.pages.iter().try_for_each(page_code_ok)
}

/// A file that names a code syntax this release doesn't know, as a sentence: the first `syntax` of an
/// island or of page code in `site` (a parsed file's `site`) that isn't one of [`IslandSyntax::ALL`],
/// with the version the file says it is. `None` when every syntax is known.
///
/// An older build has no `html` variant, so serde refuses that word when it reads the syntax (the file
/// does not open, and the island is not read as another syntax). This check is the same refusal, said
/// in a sentence, for a syntax word this build doesn't list. The file version stays 1 either way.
pub fn unknown_syntax(site: &serde_json::Value, version: u64) -> Option<String> {
    let mut todo: Vec<&serde_json::Value> = vec![site];
    while let Some(v) = todo.pop() {
        match v {
            serde_json::Value::Object(map) => {
                // An island's value and a page's code are both `{ syntax, source }`. Nothing else in the
                // file pairs those two keys.
                if map.contains_key("source")
                    && let Some(word) = map.get("syntax").and_then(serde_json::Value::as_str)
                    && !IslandSyntax::ALL.iter().any(|syntax| syntax.word() == word)
                {
                    return Some(format!(
                        "the code syntax {word:?} isn't one this release knows: the file says it is version {version}, and a WebCraft that reads that version, or a newer one, is needed"
                    ));
                }
                todo.extend(map.values());
            }
            serde_json::Value::Array(items) => todo.extend(items),
            _ => {}
        }
    }
    None
}

/// Why `source` can't be kept as stylesheet code, or `None` when it can.
///
/// Longer than [`MAX_STYLE_ISLAND_BYTES`] is refused. So is an `@import`, a CSS escape outside a string or a
/// comment (a browser decodes it before it recognises a name, so it would hide `@import` or `url`), and a
/// `url(...)` or a string argument of `image-set()`, `src()`, or a vendor-prefixed form of either, that is
/// not a file in the site's own folder: no scheme, no leading `/`, no `..`, the same path rule as
/// [`crate::font_src_ok`] without the font-file extension, because a sheet's address may be an image.
/// Nothing is fetched. A comment or a string is not an at-rule.
pub fn style_island_error(source: &str) -> Option<String> {
    if source.len() > MAX_STYLE_ISLAND_BYTES {
        return Some(format!("the stylesheet code holds {} bytes; the limit is {MAX_STYLE_ISLAND_BYTES}", source.len()));
    }
    stylesheet_fetch(source)
}

/// The site's stylesheet island, when it has one, follows [`style_island_error`].
pub fn style_island_ok(site: &Site) -> Result<(), String> {
    match site.style_island.as_deref().and_then(style_island_error) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

/// What an open parenthesis belongs to, so a string is judged only when it is an argument of a function that fetches it.
#[derive(Clone, Copy)]
enum CssFrame {
    /// `image-set(` or `src(`, including a vendor prefix: a string argument is fetched, like `url()`.
    Fetch,
    /// Any other function. Its strings are not addresses (`type("image/png")` inside `image-set`).
    Other,
    /// A parenthesis that is not a function call. It groups an argument; it does not hide it.
    Group,
}

/// `@import`, a CSS escape outside a string or a comment, or an address that isn't a file of the site's folder.
fn stylesheet_fetch(source: &str) -> Option<String> {
    let b = source.as_bytes();
    let mut i = 0usize;
    let mut frames: Vec<CssFrame> = Vec::new();
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i.saturating_add(1)) == Some(&b'*') => {
                i = i.saturating_add(2);
                while i < b.len() && !(b[i] == b'*' && b.get(i.saturating_add(1)) == Some(&b'/')) {
                    i = i.saturating_add(1);
                }
                i = i.saturating_add(2);
            }
            b'"' | b'\'' => {
                let raw = quoted_raw(b, &mut i);
                if in_fetch(&frames)
                    && let Some(why) = local_css_url(raw.trim())
                {
                    return Some(why);
                }
            }
            // A browser decodes this before it recognises a function or at-rule, so `\75 rl(...)` is `url(...)`
            // and `@\69mport` is `@import`. Refusing the backslash, rather than decoding it, is enough.
            b'\\' => return Some("stylesheet code can't use CSS escapes outside quotes".to_owned()),
            b'@' => {
                let end = ident_end(b, i.saturating_add(1));
                if eq_ascii(&b[i.saturating_add(1)..end], b"import") {
                    return Some("stylesheet code can't use @import; nothing is fetched".to_owned());
                }
                i = end;
            }
            b'(' => {
                frames.push(CssFrame::Group);
                i = i.saturating_add(1);
            }
            b')' => {
                frames.pop();
                i = i.saturating_add(1);
            }
            c if ident_start(c) || c == b'-' => {
                let end = css_ident_end(b, i);
                if end == i {
                    i = i.saturating_add(1);
                } else {
                    let name = &b[i..end];
                    // A comment between the name and `(` does not hide the call.
                    i = skip_gap(b, end);
                    if b.get(i) == Some(&b'(') && eq_ascii(name, b"url") {
                        i = i.saturating_add(1);
                        if let Some(why) = url_argument(b, &mut i) {
                            return Some(why);
                        }
                    } else if b.get(i) == Some(&b'(') {
                        frames.push(if fetches_by_string(name) { CssFrame::Fetch } else { CssFrame::Other });
                        i = i.saturating_add(1);
                    }
                }
            }
            _ => i = i.saturating_add(1),
        }
    }
    None
}

/// Whether the innermost function (skipping grouping parentheses) fetches a string argument.
fn in_fetch(frames: &[CssFrame]) -> bool {
    for frame in frames.iter().rev() {
        match frame {
            CssFrame::Fetch => return true,
            CssFrame::Other => return false,
            CssFrame::Group => {}
        }
    }
    false
}

/// `image-set` and `src`, including a vendor prefix (`-webkit-image-set`). Case-insensitive.
fn fetches_by_string(name: &[u8]) -> bool {
    let bare = vendor_stripped(name);
    eq_ascii(bare, b"image-set") || eq_ascii(bare, b"src")
}

/// The name without one leading `-vendor-` prefix, or `name` when it has none.
fn vendor_stripped(name: &[u8]) -> &[u8] {
    let Some(rest) = name.strip_prefix(b"-") else {
        return name;
    };
    let Some(dash) = rest.iter().position(|c| *c == b'-') else {
        return name;
    };
    if dash == 0 || !rest[..dash].iter().all(u8::is_ascii_alphabetic) {
        return name;
    }
    rest.get(dash.saturating_add(1)..).unwrap_or(name)
}

fn ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}

/// The end of a CSS identifier at `i`, or `i` when there isn't one. A leading `-` belongs to it
/// (`-webkit-image-set`). A `\` does not: that escape is refused before this runs.
fn css_ident_end(b: &[u8], i: usize) -> usize {
    let Some(&first) = b.get(i) else {
        return i;
    };
    if first == b'-' {
        let mut j = i.saturating_add(1);
        if b.get(j) == Some(&b'-') {
            j = j.saturating_add(1);
        }
        if b.get(j).is_some_and(|c| ident_start(*c)) { ident_end(b, j) } else { i }
    } else if ident_start(first) {
        ident_end(b, i)
    } else {
        i
    }
}

fn ident_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c >= 0x80 {
            i = i.saturating_add(1);
        } else {
            break;
        }
    }
    i
}

fn eq_ascii(text: &[u8], word: &[u8]) -> bool {
    text.len() == word.len() && text.iter().zip(word).all(|(a, b)| a.to_ascii_lowercase() == *b)
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while b.get(i).is_some_and(u8::is_ascii_whitespace) {
        i = i.saturating_add(1);
    }
    i
}

/// Whitespace and comments. A `/* */` between a function name and its `(` is not a different function.
fn skip_gap(b: &[u8], mut i: usize) -> usize {
    loop {
        i = skip_ws(b, i);
        if b.get(i) == Some(&b'/') && b.get(i.saturating_add(1)) == Some(&b'*') {
            i = i.saturating_add(2);
            while i < b.len() && !(b[i] == b'*' && b.get(i.saturating_add(1)) == Some(&b'/')) {
                i = i.saturating_add(1);
            }
            i = i.saturating_add(2);
        } else {
            return i;
        }
    }
}

/// The quoted string `i` points at, without its quotes. `i` moves past it. A backslash inside is kept:
/// escapes outside a string are already refused, and one inside a string is not an at-rule.
fn quoted_raw(b: &[u8], i: &mut usize) -> String {
    let quote = b.get(*i).copied().unwrap_or(b'"');
    *i = i.saturating_add(1);
    let start = *i;
    while *i < b.len() && b[*i] != quote && b[*i] != b'\n' {
        if b[*i] == b'\\' {
            *i = i.saturating_add(2);
        } else {
            *i = i.saturating_add(1);
        }
    }
    let raw = std::str::from_utf8(b.get(start..*i).unwrap_or_default()).unwrap_or("").to_owned();
    *i = i.saturating_add(1);
    raw
}

/// The argument of one `url(`, and a sentence when it isn't a file in the site's folder.
fn url_argument(b: &[u8], i: &mut usize) -> Option<String> {
    *i = skip_gap(b, *i);
    let raw = if matches!(b.get(*i), Some(b'"' | b'\'')) {
        quoted_raw(b, i)
    } else {
        let start = *i;
        while *i < b.len() && b[*i] != b')' && !b[*i].is_ascii_whitespace() && !(b[*i] == b'/' && b.get(i.saturating_add(1)) == Some(&b'*')) {
            *i = i.saturating_add(1);
        }
        std::str::from_utf8(b.get(start..*i).unwrap_or_default()).unwrap_or("").to_owned()
    };
    *i = skip_gap(b, *i);
    if b.get(*i) == Some(&b')') {
        *i = i.saturating_add(1);
    }
    local_css_url(raw.trim())
}

/// `None` when `src` is a file in the site's folder. A scheme, a leading `/`, `..` or an empty
/// segment is a fetch or a path that leaves the folder.
fn local_css_url(src: &str) -> Option<String> {
    let bad = src.is_empty()
        || src.len() > 512
        || src.contains(':')
        || src.starts_with('/')
        || src.contains('\\')
        || src.split('/').any(|seg| seg == ".." || seg.is_empty())
        || src.chars().any(|c| c.is_control() || c.is_whitespace() || "\"'()<>{}".contains(c));
    bad.then(|| format!("the address {src:?} isn't a file in the site's folder, and nothing is fetched"))
}
