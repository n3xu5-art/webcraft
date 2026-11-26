//! Vue single-file components and Svelte components read into the tree `jsx` makes (`docs/design.md` §12.1
//! item 3, WC-14d1).
//!
//! `webcraft-htmlread` isn't used for the markup of these files: it lowercases tag names, reads `<Card />` as an
//! open `card` that swallows what follows, and keeps no offsets, and an island's source must be the file's own
//! text. [`read`] reads a whole file instead and keeps, as owned data and offsets into the file: its `<script>`
//! blocks (parsed by `jsx::parse` for their imports), its `<style>` blocks, and its markup as [`Jx`], so that
//! components, islands and page code stay one way (`jsx::expand`, `project.rs`).
//!
//! What the markup becomes, in each syntax:
//!
//! - an element with static attributes is an element (`Jx::El`); any other attribute makes the element an island
//!   as a whole (a Vue directive, `:x`, `@x`, `#x`; a Svelte `{…}`, `bind:`, `class:` and the like);
//! - Vue's `{{ … }}` and Svelte's `{…}` in text are expression islands, and one that is only a string literal is
//!   its text; a Svelte block (`{#if}…{/if}`) is one expression island from its opening to its closing tag;
//! - a capitalised tag, or a hyphenated one that matches an import, is a component (`Jx::Use`), and a plain
//!   `<slot />` or `{@render children?.()}` is the slot (`Jx::Slot`).
//!
//! Input is hostile. A file over [`MAX_PARSE_BYTES`] isn't read; elements and blocks nest at most
//! [`MAX_NESTING`] deep; no walk recurses, every loop advances, and the whole read runs on the thread `oxc`
//! needs (`jsx::sized`), since each expression is checked by it. Nothing is run or evaluated.

use crate::jsx::{self, Import, Jx, MAX_NESTING, MAX_PARSE_BYTES, Span, slice};

/// The most notes (what couldn't be kept, and why) one file gives.
const MAX_NOTES: usize = 64;

/// The language of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dialect {
    Vue,
    Svelte,
}

/// One `<script>` block.
#[derive(Clone, Debug)]
pub(crate) struct Script {
    /// From `<script` to the end of `</script>`.
    pub whole: Span,
    pub imports: Vec<Import>,
}

/// One `<style>` block.
#[derive(Clone, Debug)]
pub(crate) struct Style {
    pub whole: Span,
    pub content: Span,
    /// Plain CSS that the site's stylesheet can take as it is; otherwise [`Style::why_not`] says why not.
    pub readable: bool,
    pub why_not: Option<String>,
    /// Its rules are for the elements of its own file (a Vue `scoped` block, any Svelte block): in the
    /// stylesheet they apply to the whole site.
    pub scoped: bool,
}

/// A file, read.
#[derive(Clone, Debug)]
pub(crate) struct Sfc {
    pub text: String,
    pub dialect: Dialect,
    pub scripts: Vec<Script>,
    pub styles: Vec<Style>,
    /// The markup: what the `<template>` holds (Vue), or the file's markup (Svelte).
    pub nodes: Vec<Jx>,
    /// What the page code's marker replaces: the markup, trimmed.
    pub region: Span,
    /// The whole `<template>` element (Vue), or the markup (Svelte): what is no code.
    pub markup: Span,
    /// When the markup is one `div` with no attribute, what it holds.
    pub lone: Option<Span>,
    /// What couldn't be kept in reading it: what, and why.
    pub notes: Vec<(String, String)>,
}

/// What a file's text is, once what the page doesn't need is taken out.
pub(crate) struct Plan {
    /// The spans left out of the page's code, sorted.
    pub dropped: Vec<Span>,
    /// The file holds code beyond the markup and what was dropped.
    pub code: bool,
}

impl Sfc {
    pub(crate) fn imports(&self) -> impl Iterator<Item = &Import> {
        self.scripts.iter().flat_map(|s| s.imports.iter())
    }

    /// `at`, moved back over the spaces and tabs before it when only they stand before it on its line.
    fn line_start(&self, at: usize) -> usize {
        let before = self.text.get(..at).unwrap_or("");
        let line = before.rfind('\n').map_or(0, |i| i.saturating_add(1));
        if before.get(line..).is_some_and(|lead| lead.bytes().all(|b| b == b' ' || b == b'\t')) { line } else { at }
    }

    /// What the file holds besides its markup. `drops_import` says which imports need no code (components that
    /// were followed, stylesheets); `drops_style` which style blocks were read. A script left with nothing is
    /// dropped whole; for Svelte a component that takes its children (`let { children } = $props();`) is
    /// code-free too when `allow_props`.
    pub(crate) fn plan(&self, drops_import: &dyn Fn(&Import) -> bool, drops_style: &dyn Fn(usize) -> bool, allow_props: bool) -> Plan {
        let mut dropped: Vec<Span> = Vec::new();
        for script in &self.scripts {
            let imports: Vec<Span> = script.imports.iter().filter(|i| drops_import(i)).map(|i| i.span).collect();
            let rest = crate::project::without(&self.text, script.whole.0, script.whole.1, &imports);
            let rest = script_content(&rest);
            let squashed: String = rest.split_whitespace().collect();
            let props =
                allow_props && self.dialect == Dialect::Svelte && (squashed == "let{children}=$props();" || squashed == "let{children}=$props()");
            if rest.trim().is_empty() || props {
                dropped.push(script.whole);
            } else {
                // An import on a line of its own goes with the indentation before it.
                dropped.extend(imports.into_iter().map(|(start, end)| (self.line_start(start), end)));
            }
        }
        for (i, style) in self.styles.iter().enumerate() {
            if drops_style(i) {
                dropped.push(style.whole);
            }
        }
        dropped.sort_unstable();
        let mut cuts = dropped.clone();
        cuts.push(self.markup);
        cuts.sort_unstable();
        let rest = crate::project::without(&self.text, 0, self.text.len(), &cuts);
        Plan { dropped, code: !rest.trim().is_empty() }
    }
}

/// What a `<script …>…</script>` block holds, given the block's text (as `without` leaves it).
fn script_content(block: &str) -> &str {
    let after_open = block.find('>').map_or("", |i| block.get(i.saturating_add(1)..).unwrap_or(""));
    after_open.rfind("</").map_or(after_open, |i| after_open.get(..i).unwrap_or(""))
}

/// Reads a file. The error is why it can't be read as a component, as a sentence fragment.
pub(crate) fn read(text: &str, dialect: Dialect) -> Result<Sfc, String> {
    if text.len() > MAX_PARSE_BYTES {
        return Err(format!("it is over {} KiB, more than is read as code", MAX_PARSE_BYTES / 1024));
    }
    jsx::sized(text.len(), || build(text, dialect))
}

fn build(text: &str, dialect: Dialect) -> Result<Sfc, String> {
    // First read: where the blocks are. Second: the same read, now knowing which names the scripts import, so
    // that a hyphenated tag can be the component of that name.
    let first = scan(text, dialect, &[])?;
    let mut scripts = Vec::new();
    for raw in first.blocks.iter().filter(|b| b.kind == BlockKind::Script) {
        let lang = raw.attr("lang");
        let tsx = matches!(lang, Some("ts" | "tsx"));
        let parsed = jsx::parse(slice(text, raw.content), tsx).map_err(|why| format!("a <script> block can't be read ({why})"))?;
        let shift = raw.content.0;
        let imports = parsed.imports.into_iter().map(|mut i| {
            i.span = (i.span.0.saturating_add(shift), i.span.1.saturating_add(shift));
            i
        });
        scripts.push(Script { whole: raw.whole, imports: imports.collect() });
    }
    let bindings: Vec<(String, String)> = scripts
        .iter()
        .flat_map(|s| s.imports.iter())
        .flat_map(|i| i.bindings.iter())
        .filter(|b| b.imported.as_deref() != Some("*"))
        .map(|b| (crate::project::kebab(&b.local), b.local.clone()))
        .collect();
    let read = scan(text, dialect, &bindings)?;
    let styles = read
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Style)
        .map(|raw| {
            let why_not = style_problem(raw, slice(text, raw.content));
            Style {
                whole: raw.whole,
                content: raw.content,
                readable: why_not.is_none(),
                why_not,
                scoped: dialect == Dialect::Svelte || raw.attr("scoped").is_some(),
            }
        })
        .collect();
    Ok(Sfc {
        text: text.to_owned(),
        dialect,
        scripts,
        styles,
        nodes: read.nodes,
        region: read.region,
        markup: read.markup,
        lone: read.lone,
        notes: read.notes,
    })
}

/// Why a style block isn't plain CSS for the site's stylesheet, if it isn't.
fn style_problem(raw: &RawBlock, css: &str) -> Option<String> {
    if let Some(lang) = raw.attr("lang").filter(|l| !l.eq_ignore_ascii_case("css")) {
        return Some(format!("it is written in {lang}"));
    }
    if raw.attr("module").is_some() {
        return Some("its class names are made for its own file (`module`)".to_owned());
    }
    if raw.attr("src").is_some() {
        return Some("it names a file instead of holding rules".to_owned());
    }
    ["v-bind(", ":global", ":deep", "::v-deep", ":slotted", ":root"].into_iter().find(|t| css.contains(t)).map(|t| format!("it uses `{t}`"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockKind {
    Script,
    Style,
}

/// A top-level `<script>` or `<style>` block, before its content is read.
struct RawBlock {
    kind: BlockKind,
    whole: Span,
    content: Span,
    attrs: Vec<(String, String)>,
}

impl RawBlock {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

struct Scanned {
    nodes: Vec<Jx>,
    region: Span,
    markup: Span,
    lone: Option<Span>,
    blocks: Vec<RawBlock>,
    notes: Vec<(String, String)>,
}

/// What an element is, from its tag and attributes.
enum Kind {
    /// The `<template>` of a Vue file.
    Template,
    El,
    Use {
        local: String,
        plain: bool,
    },
    /// An island as a whole: what it holds is read only to find where it ends.
    Whole,
    /// `<slot />`, unless it turns out to hold something.
    Slot,
}

struct Frame {
    name: String,
    kind: Kind,
    attrs: Vec<(String, String)>,
    kids: Vec<Jx>,
    start: usize,
    open_end: usize,
    /// Everything inside is text and static markup (Vue's `v-pre`).
    pre: bool,
    /// What it holds isn't kept.
    drop: bool,
}

struct RawAttr {
    name: String,
    value: Option<String>,
    dynamic: bool,
}

const VOID: [&str; 14] = ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

fn is_name(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':') || b >= 0x80
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$')
}

/// Vue's own components that are written as lowercase tags: not elements.
const VUE_BUILTINS: [&str; 3] = ["transition", "teleport", "suspense"];

/// A first word before a `/` that makes it a regular expression's start, not a division.
const REGEX_KEYWORDS: [&str; 14] =
    ["return", "typeof", "instanceof", "in", "of", "new", "delete", "void", "throw", "case", "do", "else", "yield", "await"];

/// Svelte's attribute prefixes that make an attribute code.
const SVELTE_DIRECTIVES: [&str; 10] = ["bind:", "class:", "style:", "use:", "on:", "transition:", "in:", "out:", "animate:", "let:"];

struct Scanner<'t> {
    text: &'t str,
    bytes: &'t [u8],
    dialect: Dialect,
    /// `(kebab-case name, local name)` of what the scripts import.
    bindings: &'t [(String, String)],
    blocks: Vec<RawBlock>,
    notes: Vec<(String, String)>,
    template: Option<(Span, Span)>,
    nodes: Vec<Jx>,
    /// Svelte: where the markup starts and ends.
    first: Option<usize>,
    last: usize,
    /// What the last explicitly closed top-level element held.
    root_inner: Option<Span>,
}

fn scan(text: &str, dialect: Dialect, bindings: &[(String, String)]) -> Result<Scanned, String> {
    let mut s = Scanner {
        text,
        bytes: text.as_bytes(),
        dialect,
        bindings,
        blocks: Vec::new(),
        notes: Vec::new(),
        template: None,
        nodes: Vec::new(),
        first: None,
        last: 0,
        root_inner: None,
    };
    s.run()?;
    let (markup, region) = match dialect {
        Dialect::Vue => match s.template {
            Some((whole, content)) => (whole, trimmed(text, content)),
            None => return Err("it has no <template>".to_owned()),
        },
        Dialect::Svelte => {
            let region = match s.first {
                Some(first) => (first, s.last.max(first)),
                None => (text.len(), text.len()),
            };
            if let Some(first) = s.first
                && let Some(block) = s.blocks.iter().find(|b| b.whole.0 >= first && b.whole.1 <= s.last)
            {
                let what = if block.kind == BlockKind::Script { "<script>" } else { "<style>" };
                return Err(format!("a {what} block stands between two pieces of markup"));
            }
            (region, region)
        }
    };
    let lone = match s.nodes.as_slice() {
        [Jx::El { name, attrs, .. }] if name == "div" && attrs.is_empty() => s.root_inner,
        _ => None,
    };
    Ok(Scanned { nodes: s.nodes, region, markup, lone, blocks: s.blocks, notes: s.notes })
}

/// `span` without the white space at its ends.
pub(crate) fn trimmed(text: &str, span: Span) -> Span {
    let inner = slice(text, span);
    let start = span.0.saturating_add(inner.len().saturating_sub(inner.trim_start().len()));
    let end = span.1.saturating_sub(inner.len().saturating_sub(inner.trim_end().len()));
    if start < end { (start, end) } else { (span.0, span.0) }
}

impl Scanner<'_> {
    fn at(&self, i: usize) -> u8 {
        self.bytes.get(i).copied().unwrap_or(0)
    }

    fn skip_ws(&self, mut i: usize) -> usize {
        while i < self.bytes.len() && is_ws(self.at(i)) {
            i = i.saturating_add(1);
        }
        i
    }

    fn note(&mut self, what: String, why: &str) {
        if self.notes.len() < MAX_NOTES {
            self.notes.push((what, why.to_owned()));
        }
    }

    /// The end of the closing tag `</name>` that follows `from`, and where it starts: for the content of
    /// elements that hold text (`script`, `style`) and are read to their closing tag.
    fn find_close(&self, from: usize, name: &str) -> Option<(usize, usize)> {
        let mut at = from;
        while let Some(found) = self.text.get(at..).and_then(|t| t.find("</")) {
            let start = at.saturating_add(found);
            let after = start.saturating_add(2);
            let candidate = self.text.get(after..after.saturating_add(name.len())).unwrap_or("");
            if candidate.eq_ignore_ascii_case(name) {
                let next = self.at(after.saturating_add(name.len()));
                if next == b'>' || next == b'/' || is_ws(next) {
                    let gt = self.text.get(after..).and_then(|t| t.find('>'))?;
                    return Some((start, after.saturating_add(gt).saturating_add(1)));
                }
            }
            at = after;
        }
        None
    }

    /// The `}` that ends the `{` just before `from`, knowing strings, template literals with nested `${}`,
    /// comments and the places a regular expression may start.
    fn scan_expr(&self, from: usize) -> Result<usize, String> {
        let n = self.bytes.len();
        let mut i = from;
        let mut depth = 1usize;
        let mut templates: Vec<usize> = Vec::new();
        let mut in_template = false;
        // The last byte that isn't white space, outside strings; `)` stands for any operand.
        let mut prev = b'{';
        let mut word = (0usize, 0usize);
        // `{#if`, `{/if`, `{:else`, `{@html`: the word is the tag's, not JavaScript, so a `/` after it starts a
        // regular expression and `{/each}` doesn't.
        if matches!(self.at(from), b'#' | b'/' | b':' | b'@') {
            i = i.saturating_add(1);
            while is_ident(self.at(i)) {
                i = i.saturating_add(1);
            }
            prev = b'(';
        }
        while i < n {
            let c = self.at(i);
            if in_template {
                match c {
                    b'\\' => i = i.saturating_add(2),
                    b'`' => {
                        in_template = false;
                        prev = b')';
                        i = i.saturating_add(1);
                    }
                    b'$' if self.at(i.saturating_add(1)) == b'{' => {
                        depth = depth.saturating_add(1);
                        if depth > MAX_NESTING {
                            return Err(format!("a `{{` holds more than {MAX_NESTING} levels of braces"));
                        }
                        templates.push(depth);
                        in_template = false;
                        prev = b'{';
                        i = i.saturating_add(2);
                    }
                    _ => i = i.saturating_add(1),
                }
                continue;
            }
            match c {
                _ if is_ws(c) => i = i.saturating_add(1),
                b'\'' | b'"' => {
                    let mut k = i.saturating_add(1);
                    loop {
                        if k >= n || self.at(k) == b'\n' {
                            return Err("a string in braces is never closed".to_owned());
                        }
                        if self.at(k) == b'\\' {
                            k = k.saturating_add(2);
                        } else if self.at(k) == c {
                            break;
                        } else {
                            k = k.saturating_add(1);
                        }
                    }
                    i = k.saturating_add(1);
                    prev = b')';
                }
                b'`' => {
                    in_template = true;
                    i = i.saturating_add(1);
                }
                b'/' => match self.at(i.saturating_add(1)) {
                    b'/' => {
                        let line = self.text.get(i..).and_then(|t| t.find('\n')).unwrap_or(n.saturating_sub(i));
                        i = i.saturating_add(line);
                    }
                    b'*' => {
                        let end = self.text.get(i.saturating_add(2)..).and_then(|t| t.find("*/")).ok_or("a comment in braces is never closed")?;
                        i = i.saturating_add(2).saturating_add(end).saturating_add(2);
                    }
                    _ => {
                        let keyword = is_ident(prev) && REGEX_KEYWORDS.contains(&slice(self.text, word));
                        let regex = keyword || (!is_ident(prev) && b"(,=:[!&|?{};+-*%<>~^".contains(&prev));
                        if regex {
                            let mut k = i.saturating_add(1);
                            let mut class = false;
                            loop {
                                if k >= n || self.at(k) == b'\n' {
                                    return Err("a regular expression in braces is never closed".to_owned());
                                }
                                match self.at(k) {
                                    b'\\' => k = k.saturating_add(1),
                                    b'[' => class = true,
                                    b']' => class = false,
                                    b'/' if !class => break,
                                    _ => {}
                                }
                                k = k.saturating_add(1);
                            }
                            k = k.saturating_add(1);
                            while self.at(k).is_ascii_alphabetic() {
                                k = k.saturating_add(1);
                            }
                            i = k;
                            prev = b')';
                        } else {
                            prev = b'/';
                            i = i.saturating_add(1);
                        }
                    }
                },
                b'{' => {
                    depth = depth.saturating_add(1);
                    if depth > MAX_NESTING {
                        return Err(format!("a `{{` holds more than {MAX_NESTING} levels of braces"));
                    }
                    prev = b'{';
                    i = i.saturating_add(1);
                }
                b'}' => {
                    if templates.last() == Some(&depth) {
                        templates.pop();
                        depth = depth.saturating_sub(1);
                        in_template = true;
                    } else {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            return Ok(i);
                        }
                        prev = b'}';
                    }
                    i = i.saturating_add(1);
                }
                _ => {
                    if is_ident(c) {
                        if is_ident(prev) && word.1 == i {
                            word.1 = i.saturating_add(1);
                        } else {
                            word = (i, i.saturating_add(1));
                        }
                    }
                    prev = c;
                    i = i.saturating_add(1);
                }
            }
        }
        Err("a `{` is never closed".to_owned())
    }

    /// Checks the expression in `{…}` (`inner`, between the braces) with `oxc`.
    fn check(&self, inner: &str) -> Result<Option<String>, String> {
        let expr = inner.trim();
        let expr = expr.strip_prefix("...").unwrap_or(expr);
        jsx::expression(expr).map_err(|why| format!("an expression ({}) can't be read: {why}", excerpt(expr)))
    }

    /// The attributes of the tag whose name ends at `i`: them, whether the tag ends itself, and where it ends.
    fn read_attrs(&self, mut i: usize) -> Result<(Vec<RawAttr>, bool, usize), String> {
        let n = self.bytes.len();
        let svelte = self.dialect == Dialect::Svelte;
        let mut attrs = Vec::new();
        loop {
            i = self.skip_ws(i);
            if i >= n {
                return Err("a tag is never finished".to_owned());
            }
            match self.at(i) {
                b'>' => return Ok((attrs, false, i.saturating_add(1))),
                b'/' => {
                    if self.at(i.saturating_add(1)) == b'>' {
                        return Ok((attrs, true, i.saturating_add(2)));
                    }
                    i = i.saturating_add(1);
                }
                b'{' if svelte => {
                    let close = self.scan_expr(i.saturating_add(1))?;
                    self.check(slice(self.text, (i.saturating_add(1), close)))?;
                    attrs.push(RawAttr { name: String::new(), value: None, dynamic: true });
                    i = close.saturating_add(1);
                }
                _ => {
                    let start = i;
                    while i < n
                        && !is_ws(self.at(i))
                        && self.at(i) != b'='
                        && self.at(i) != b'>'
                        && !(self.at(i) == b'/' && self.at(i.saturating_add(1)) == b'>')
                    {
                        i = i.saturating_add(1);
                    }
                    if i == start {
                        i = i.saturating_add(1);
                        continue;
                    }
                    let name = slice(self.text, (start, i)).to_owned();
                    let mut dynamic = svelte && SVELTE_DIRECTIVES.iter().any(|p| name.starts_with(p));
                    let after = self.skip_ws(i);
                    if self.at(after) != b'=' {
                        attrs.push(RawAttr { name, value: None, dynamic });
                        continue;
                    }
                    let vstart = self.skip_ws(after.saturating_add(1));
                    let quote = self.at(vstart);
                    let (raw, next) = if quote == b'"' || quote == b'\'' {
                        let from = vstart.saturating_add(1);
                        let mut k = from;
                        loop {
                            if k >= n {
                                return Err("an attribute's value is never closed".to_owned());
                            }
                            if self.at(k) == quote {
                                break;
                            }
                            if svelte && self.at(k) == b'{' {
                                let close = self.scan_expr(k.saturating_add(1))?;
                                self.check(slice(self.text, (k.saturating_add(1), close)))?;
                                dynamic = true;
                                k = close.saturating_add(1);
                            } else {
                                k = k.saturating_add(1);
                            }
                        }
                        (slice(self.text, (from, k)), k.saturating_add(1))
                    } else {
                        let mut k = vstart;
                        while k < n && !is_ws(self.at(k)) && self.at(k) != b'>' && !(self.at(k) == b'/' && self.at(k.saturating_add(1)) == b'>') {
                            if svelte && self.at(k) == b'{' {
                                let close = self.scan_expr(k.saturating_add(1))?;
                                self.check(slice(self.text, (k.saturating_add(1), close)))?;
                                dynamic = true;
                                k = close.saturating_add(1);
                            } else {
                                k = k.saturating_add(1);
                            }
                        }
                        (slice(self.text, (vstart, k)), k)
                    };
                    attrs.push(RawAttr { name, value: Some(craft_html::unescape_attr(raw)), dynamic });
                    i = next;
                }
            }
        }
    }

    /// Reads the Svelte tag that starts at `i` (a `{`): where it ends and what it is.
    fn svelte_tag(&self, i: usize) -> Result<(usize, Jx), String> {
        let open = i.saturating_add(1);
        let close = self.scan_expr(open)?;
        let inner = slice(self.text, (open, close));
        let whole = (i, close.saturating_add(1));
        let island = |end: usize| Jx::Island { span: (i, end), expr: true };
        match inner.as_bytes().first().copied().unwrap_or(0) {
            b'#' => {
                let (kind, rest) = tag_word(inner.get(1..).unwrap_or(""));
                if matches!(kind, "if" | "key") {
                    self.check(rest)?;
                }
                let mut kinds: Vec<String> = vec![kind.to_owned()];
                let mut p = whole.1;
                while !kinds.is_empty() {
                    let Some(rel) = self.text.get(p..).and_then(|t| t.find(['{', '<'])) else {
                        return Err(format!("a {{#{kind}}} block is never closed"));
                    };
                    p = p.saturating_add(rel);
                    if self.text.get(p..).is_some_and(|t| t.starts_with("<!--")) {
                        let end = self
                            .text
                            .get(p.saturating_add(4)..)
                            .and_then(|t| t.find("-->"))
                            .map_or(self.bytes.len(), |e| p.saturating_add(4).saturating_add(e).saturating_add(3));
                        p = end;
                        continue;
                    }
                    if self.at(p) != b'{' {
                        p = p.saturating_add(1);
                        continue;
                    }
                    let end = self.scan_expr(p.saturating_add(1))?;
                    let part = slice(self.text, (p.saturating_add(1), end));
                    match part.as_bytes().first().copied().unwrap_or(0) {
                        b'#' => {
                            kinds.push(tag_word(part.get(1..).unwrap_or("")).0.to_owned());
                            if kinds.len() > MAX_NESTING {
                                return Err(format!("blocks nest more than {MAX_NESTING} deep"));
                            }
                        }
                        b'/' => {
                            let name = tag_word(part.get(1..).unwrap_or("")).0;
                            if kinds.last().map(String::as_str) != Some(name) {
                                return Err(format!("a {{/{name}}} doesn't close the block it stands in"));
                            }
                            kinds.pop();
                        }
                        b':' => {
                            let (word, rest) = tag_word(part.get(1..).unwrap_or(""));
                            if word == "else"
                                && let Some(cond) = rest.trim_start().strip_prefix("if")
                            {
                                self.check(cond)?;
                            }
                        }
                        _ => {}
                    }
                    p = end.saturating_add(1);
                }
                Ok((p, island(p)))
            }
            b'/' => Err(format!("a {{{}}} has no block to close", inner.trim())),
            b':' => Err(format!("a {{{}}} stands outside a block", inner.trim())),
            b'@' => {
                let (kind, rest) = tag_word(inner.get(1..).unwrap_or(""));
                if matches!(kind, "html" | "render") {
                    self.check(rest)?;
                }
                let arg: String = rest.split_whitespace().collect();
                if kind == "render" && (arg == "children()" || arg == "children?.()") {
                    return Ok((whole.1, Jx::Slot { span: whole }));
                }
                Ok((whole.1, island(whole.1)))
            }
            _ => match self.check(inner)? {
                Some(text) => Ok((whole.1, Jx::Text(text))),
                None => Ok((whole.1, island(whole.1))),
            },
        }
    }

    /// What kind of element the tag is.
    fn kind_of(&self, name: &str, attrs: &[RawAttr], inherited_pre: bool) -> (Kind, bool) {
        let lower = name.to_ascii_lowercase();
        let own_pre = self.dialect == Dialect::Vue && attrs.iter().any(|a| a.name == "v-pre");
        if inherited_pre || own_pre {
            return (Kind::El, true);
        }
        let dynamic = match self.dialect {
            Dialect::Vue => attrs.iter().any(|a| a.name.starts_with("v-") || a.name.starts_with([':', '@', '#'])),
            Dialect::Svelte => attrs.iter().any(|a| a.dynamic),
        };
        let builtin = self.dialect == Dialect::Vue && VUE_BUILTINS.contains(&name);
        let kind =
            if dynamic || builtin || lower == "component" || name.starts_with("svelte:") || (self.dialect == Dialect::Svelte && name.contains('.')) {
                Kind::Whole
            } else if lower == "slot" {
                if attrs.is_empty() { Kind::Slot } else { Kind::Whole }
            } else if name.starts_with(|c: char| c.is_ascii_uppercase()) {
                Kind::Use { local: name.to_owned(), plain: attrs.is_empty() }
            } else if name.contains('-') {
                match self.bindings.iter().find(|(kebab, _)| *kebab == lower) {
                    Some((_, local)) => Kind::Use { local: local.clone(), plain: attrs.is_empty() },
                    None => Kind::Whole,
                }
            } else {
                Kind::El
            };
        (kind, false)
    }

    fn emit(&mut self, stack: &mut [Frame], node: Jx, span: Span) {
        let at_root = stack.len() == 1;
        if let Some(top) = stack.last_mut()
            && !top.drop
        {
            top.kids.push(node);
        }
        if at_root && self.dialect == Dialect::Svelte {
            self.first.get_or_insert(span.0);
            self.last = self.last.max(span.1);
        }
    }

    /// Takes the text from `from` to `to` as the content of the open element.
    fn flush(&mut self, stack: &mut [Frame], from: usize, to: usize) {
        if from >= to || (self.dialect == Dialect::Vue && stack.len() == 1) {
            return;
        }
        let raw = slice(self.text, (from, to));
        if raw.bytes().all(is_ws) {
            // Between two tags, a line break is only layout; a lone space may be a space between words.
            if !raw.contains('\n') && stack.len() > 1 {
                self.emit(stack, Jx::Text(raw.to_owned()), (from, from));
            }
            return;
        }
        let lead = raw.len().saturating_sub(raw.trim_start().len());
        let trail = raw.len().saturating_sub(raw.trim_end().len());
        self.emit(stack, Jx::Text(craft_html::unescape(raw)), (from.saturating_add(lead), to.saturating_sub(trail)));
    }

    /// Closes the top frame at `end`; `close` is where its closing tag starts when it had one.
    fn close_top(&mut self, stack: &mut Vec<Frame>, end: usize, close: Option<usize>) {
        let Some(f) = stack.pop() else { return };
        let span = (f.start, end.max(f.open_end));
        let level = if self.dialect == Dialect::Vue { 2 } else { 1 };
        let node = match f.kind {
            Kind::Template => {
                self.template = Some((span, (f.open_end, close.unwrap_or(span.1))));
                self.nodes = f.kids;
                return;
            }
            Kind::El => {
                if let Some(close) = close
                    && f.name == "div"
                    && f.attrs.is_empty()
                    && stack.len() == level
                {
                    self.root_inner = Some((f.open_end, close));
                }
                Jx::El { name: f.name, attrs: f.attrs, kids: f.kids, span }
            }
            Kind::Use { local, plain } => Jx::Use { local, plain, kids: f.kids, span },
            Kind::Whole => Jx::Island { span, expr: false },
            Kind::Slot if f.kids.is_empty() => Jx::Slot { span },
            Kind::Slot => Jx::Island { span, expr: true },
        };
        self.emit(stack, node, span);
    }

    /// Closes the frames above index `keep` at `at` (the start of a closing tag, or the end of the text): the
    /// elements that had no closing tag of their own.
    fn close_unclosed(&mut self, stack: &mut Vec<Frame>, keep: usize, at: usize) {
        let mut end = at;
        while end > 0 && is_ws(self.at(end.saturating_sub(1))) {
            end = end.saturating_sub(1);
        }
        while stack.len() > keep {
            if let Some(f) = stack.last() {
                let what = format!("the tag <{}>", f.name);
                self.note(what, "it has no closing tag, so it was closed at the end of its parent");
            }
            self.close_top(stack, end, None);
        }
    }

    fn run(&mut self) -> Result<(), String> {
        let n = self.bytes.len();
        let root = Frame { name: String::new(), kind: Kind::El, attrs: Vec::new(), kids: Vec::new(), start: 0, open_end: 0, pre: false, drop: false };
        let mut stack: Vec<Frame> = vec![root];
        let mut i = 0usize;
        let mut pending = 0usize;
        while i < n {
            let c = self.at(i);
            let pre = stack.last().is_some_and(|f| f.pre);
            if c == b'{' && self.dialect == Dialect::Vue && self.at(i.saturating_add(1)) == b'{' && !pre && stack.len() > 1 {
                let Some(rel) = self.text.get(i.saturating_add(2)..).and_then(|t| t.find("}}")) else {
                    // An unclosed `{{` is text.
                    i = i.saturating_add(2);
                    continue;
                };
                let end = i.saturating_add(2).saturating_add(rel).saturating_add(2);
                self.flush(&mut stack, pending, i);
                let inner = slice(self.text, (i.saturating_add(2), end.saturating_sub(2))).trim();
                let quoted = inner.len() > 1 && (inner.starts_with('\'') || inner.starts_with('"')) && inner.ends_with(inner.get(..1).unwrap_or("'"));
                let literal = if quoted { jsx::expression(inner).ok().flatten() } else { None };
                let node = match literal {
                    Some(text) if text.is_empty() => None,
                    Some(text) => Some(Jx::Text(text)),
                    None => Some(Jx::Island { span: (i, end), expr: true }),
                };
                if let Some(node) = node {
                    self.emit(&mut stack, node, (i, end));
                }
                i = end;
                pending = i;
                continue;
            }
            if c == b'{' && self.dialect == Dialect::Svelte {
                self.flush(&mut stack, pending, i);
                let (end, node) = self.svelte_tag(i)?;
                if !matches!(&node, Jx::Text(t) if t.is_empty()) {
                    self.emit(&mut stack, node, (i, end));
                }
                i = end;
                pending = i;
                continue;
            }
            if c != b'<' {
                i = i.saturating_add(1);
                continue;
            }
            let next = self.at(i.saturating_add(1));
            if self.text.get(i..).is_some_and(|t| t.starts_with("<!--")) {
                self.flush(&mut stack, pending, i);
                let end = self
                    .text
                    .get(i.saturating_add(4)..)
                    .and_then(|t| t.find("-->"))
                    .map_or(n, |e| i.saturating_add(4).saturating_add(e).saturating_add(3));
                i = end;
                pending = i;
            } else if next == b'!' || next == b'?' {
                self.flush(&mut stack, pending, i);
                i = self.text.get(i..).and_then(|t| t.find('>')).map_or(n, |e| i.saturating_add(e).saturating_add(1));
                pending = i;
            } else if next == b'/' {
                self.flush(&mut stack, pending, i);
                let name_start = i.saturating_add(2);
                let mut j = name_start;
                while j < n && !is_ws(self.at(j)) && self.at(j) != b'>' && self.at(j) != b'/' {
                    j = j.saturating_add(1);
                }
                let name = slice(self.text, (name_start, j)).to_owned();
                let gt = self.text.get(j..).and_then(|t| t.find('>')).ok_or("a closing tag is never finished")?;
                let end = j.saturating_add(gt).saturating_add(1);
                match stack.iter().rposition(|f| !f.name.is_empty() && f.name.eq_ignore_ascii_case(&name)) {
                    Some(k) => {
                        self.close_unclosed(&mut stack, k.saturating_add(1), i);
                        self.close_top(&mut stack, end, Some(i));
                    }
                    None => self.note(format!("the closing tag </{name}>"), "no open tag matches it, so it was left out"),
                }
                i = end;
                pending = i;
            } else if next.is_ascii_alphabetic() {
                self.flush(&mut stack, pending, i);
                i = self.open_tag(&mut stack, i)?;
                pending = i;
            } else {
                i = i.saturating_add(1);
            }
        }
        self.flush(&mut stack, pending, n);
        self.close_unclosed(&mut stack, 1, n);
        if self.dialect == Dialect::Svelte
            && let Some(root) = stack.pop()
        {
            self.nodes = root.kids;
        }
        Ok(())
    }

    /// The start tag at `i`; where the text goes on.
    fn open_tag(&mut self, stack: &mut Vec<Frame>, i: usize) -> Result<usize, String> {
        let name_start = i.saturating_add(1);
        let mut j = name_start;
        while j < self.bytes.len() && is_name(self.at(j)) {
            j = j.saturating_add(1);
        }
        let name = slice(self.text, (name_start, j)).to_owned();
        let lower = name.to_ascii_lowercase();
        let (attrs, self_close, tag_end) = self.read_attrs(j)?;
        let value = |a: &str| attrs.iter().find(|x| x.name == a).map(|x| x.value.clone().unwrap_or_default());
        let at_root = stack.len() == 1;
        let raw_text = lower == "script" || lower == "style";
        if (at_root && (raw_text || self.dialect == Dialect::Vue && lower != "template")) || (!at_root && raw_text) {
            // A block, or a raw-text element: read to its closing tag.
            let (content, end) = if self_close {
                ((tag_end, tag_end), tag_end)
            } else {
                let (close_start, close_end) = self.find_close(tag_end, &lower).ok_or_else(|| format!("a <{lower}> is never closed"))?;
                ((tag_end, close_start), close_end)
            };
            if !at_root {
                self.emit(stack, Jx::Island { span: (i, end), expr: false }, (i, end));
            } else if raw_text {
                let kind = if lower == "script" { BlockKind::Script } else { BlockKind::Style };
                let attrs = attrs.into_iter().map(|a| (a.name, a.value.unwrap_or_default())).collect();
                self.blocks.push(RawBlock { kind, whole: (i, end), content, attrs });
            }
            return Ok(end);
        }
        let parent_pre = stack.last().is_some_and(|f| f.pre);
        let parent_drop = stack.last().is_some_and(|f| f.drop);
        let (kind, pre, attrs_out): (Kind, bool, Vec<(String, String)>) = if at_root && self.dialect == Dialect::Vue {
            if self.template.is_some() {
                return Err("it has more than one <template>".to_owned());
            }
            if let Some(lang) = value("lang").filter(|l| l != "html") {
                return Err(format!("its <template> is written in {lang}, which isn't read"));
            }
            (Kind::Template, false, Vec::new())
        } else {
            let (kind, pre) = self.kind_of(&name, &attrs, parent_pre);
            let keep = |a: &RawAttr| !(self.dialect == Dialect::Vue && a.name == "v-pre");
            let out = if matches!(kind, Kind::El) {
                attrs.iter().filter(|a| keep(a)).map(|a| (attr_name(&a.name), a.value.clone().unwrap_or_default())).collect()
            } else {
                Vec::new()
            };
            (kind, pre || parent_pre, out)
        };
        if stack.len() > MAX_NESTING {
            return Err(format!("it nests more than {MAX_NESTING} elements deep"));
        }
        let void = matches!(kind, Kind::El | Kind::Whole) && VOID.contains(&name.as_str());
        let drop = parent_drop || matches!(kind, Kind::Whole);
        stack.push(Frame { name, kind, attrs: attrs_out, kids: Vec::new(), start: i, open_end: tag_end, pre, drop });
        if self_close || void {
            self.close_top(stack, tag_end, None);
        }
        Ok(tag_end)
    }
}

/// The word that follows `#`, `/`, `:` or `@` in a Svelte tag, and the rest.
fn tag_word(text: &str) -> (&str, &str) {
    let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(text.len());
    (text.get(..end).unwrap_or(""), text.get(end..).unwrap_or(""))
}

/// An attribute's name as HTML spells it in the tree `page::read` takes.
fn attr_name(name: &str) -> String {
    name.to_ascii_lowercase()
}

/// The start of `text`, for a message.
fn excerpt(text: &str) -> String {
    let short: String = text.chars().take(40).collect();
    if short.len() < text.len() { format!("{short}…") } else { short }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scanner(text: &str) -> Scanner<'_> {
        Scanner {
            text,
            bytes: text.as_bytes(),
            dialect: Dialect::Svelte,
            bindings: &[],
            blocks: Vec::new(),
            notes: Vec::new(),
            template: None,
            nodes: Vec::new(),
            first: None,
            last: 0,
            root_inner: None,
        }
    }

    /// The text of the braces that open at the start of `text`.
    fn braces(text: &str) -> Result<String, String> {
        let s = scanner(text);
        s.scan_expr(1).map(|end| text.get(..end.saturating_add(1)).unwrap_or("").to_owned())
    }

    #[test]
    fn a_brace_in_a_string_a_template_a_comment_or_a_regular_expression_does_not_end_the_expression() {
        for (text, want) in [
            ("{a} b}", "{a}"),
            ("{\"}\"} }", "{\"}\"}"),
            ("{'}' + a} }", "{'}' + a}"),
            ("{`}${ {a: '}'}.a }}` } }", "{`}${ {a: '}'}.a }}` }"),
            ("{a /* } */ } }", "{a /* } */ }"),
            ("{a // }\n } }", "{a // }\n }"),
            ("{ /}/.test(a)} }", "{ /}/.test(a)}"),
            ("{ /[}]/.test(a)} }", "{ /[}]/.test(a)}"),
            ("{a / 2 } } }", "{a / 2 }"),
            ("{x ? {a: 1} : {b: 2}} }", "{x ? {a: 1} : {b: 2}}"),
            ("{return_ /x/ }", "{return_ /x/ }"),
            ("{/each} }", "{/each}"),
            ("{#if /}/.test(a)} }", "{#if /}/.test(a)}"),
        ] {
            assert_eq!(braces(text).as_deref(), Ok(want), "{text}");
        }
    }

    #[test]
    fn unbalanced_braces_and_unfinished_literals_are_errors() {
        for text in ["{a", "{a {b}", "{'a}", "{`a}", "{a /* }", "{ /a}", "{a ${b}"] {
            assert!(braces(text).is_err(), "{text}");
        }
        let deep = format!("{{{}", "{".repeat(MAX_NESTING + 10));
        assert!(braces(&deep).is_err());
    }
}
