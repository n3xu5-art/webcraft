//! A stylesheet reader and a cascade over a [`Tree`], without any document model behind them.
//!
//! [`Sheet::parse`] reads CSS text into [`Rule`]s in source order. It reads what a page written by
//! a design tool is made of and says what it left out:
//!
//! - **Selectors** are a type (`p`, or `*`), classes (`.note.wide`) and `:root`, in one compound.
//!   A selector list is split on top-level commas, and each selector is read on its own: one that
//!   uses anything else (ids, attributes, other pseudo-classes, pseudo-elements, combinators) is
//!   left out and listed in [`Sheet::skipped`] with the reason, and the rest of its list still
//!   applies.
//! - **At-rules**: `@media (min-width: Npx)` (also after `screen and`), `@media
//!   (prefers-color-scheme: dark)` and the two joined by `and` become a [`Media`] on the rules
//!   inside. Every other at-rule, and every other media query, is left out whole and listed. A
//!   `@media` inside a `@media` is listed too.
//! - **Declarations** have their name in lower case (custom properties, `--name`, keep their case),
//!   their value trimmed and `!important` taken off it. A declaration without a name, a colon or a
//!   value is dropped, as a browser drops it, and is not listed.
//! - Comments, and the `<!--` and `-->` old pages wrap their styles in, are removed. A string
//!   (`"…"` or `'…'`) and a backslash escape never end a block or a declaration, and a string
//!   that is not closed ends at its line.
//!
//! [`Sheet::cascade`] says which declarations each element of a [`Tree`] ends up with at a
//! width and in light or dark mode, and resolves `var()` from the root element's custom
//! properties. It matches and orders; it does not compute inherited or initial values, and it does
//! not read what a value means (lengths, colours, shorthands): that is the caller's.
//!
//! Input is hostile. Nothing here panics on any string. Reading a sheet is linear in its size, uses
//! an explicit stack instead of recursion (a `@media` block is one frame, and the block it holds
//! can't open another), and stops at the first cap in [`CssLimits`], setting [`Sheet::truncated`]:
//! the rule that was being read when it was hit is not kept. A cascade indexes the rules by their
//! first class and by their type, so an element is only compared with rules that could match it;
//! the work of one call is capped too, and what is not done is reported in the second list it
//! returns. `var()` is resolved with an explicit stack that is at most [`CssLimits::var_depth`]
//! deep, and no value grows beyond [`CssLimits::value_len`].
//!
//! ```
//! use webcraft_htmlread::css::{At, CssLimits, Sheet};
//! use webcraft_htmlread::{Limits, parse};
//!
//! let tree = parse("<p class=note>Hi</p>", Limits::default());
//! let sheet = Sheet::parse("p { margin: 0 } .note { color: red } p.note { color: blue }", CssLimits::default());
//! let (declared, unresolved) = sheet.cascade(&tree, At { width: 1024.0, dark: false });
//! assert!(unresolved.is_empty());
//! let value = |name: &str| declared.first().and_then(|d| d.get(name)).map(|d| d.value.as_str());
//! assert_eq!(value("margin"), Some("0"));
//! assert_eq!(value("color"), Some("blue")); // `p.note` is more specific than `.note`
//! ```

use std::collections::HashMap;

use crate::{Element, Node, Tree};

/// Caps on reading a sheet. The first one hit stops the read and sets [`Sheet::truncated`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CssLimits {
    /// Most rules kept, and, separately, most entries in [`Sheet::skipped`]. Default 10 000.
    pub rules: usize,
    /// Most declarations in one block (also in one `style` attribute). Default 512.
    pub decls_per_rule: usize,
    /// Most selectors in one list. Default 256.
    pub selectors_per_rule: usize,
    /// Longest value, in bytes, as written or after `var()` substitution. Default 64 KiB.
    pub value_len: usize,
    /// Most `var()` references open inside one another when resolving a value. Default 32.
    pub var_depth: usize,
    /// Most of an element's classes looked at by [`Sheet::cascade`]. Default 32.
    pub classes: usize,
    /// What one [`Sheet::cascade`] call may spend: selectors compared, rules ordered, declarations merged and bytes written by
    /// `var()` substitution. Default 16 Mi. (craft-html's `MAX_CSS_WORK` is 64 MiB of a cheaper unit.)
    pub cascade_work: usize,
}

impl CssLimits {
    pub const DEFAULT: CssLimits = CssLimits {
        rules: 10_000,
        decls_per_rule: 512,
        selectors_per_rule: 256,
        value_len: 64 * 1024,
        var_depth: 32,
        classes: 32,
        cascade_work: 16 << 20,
    };
}

impl Default for CssLimits {
    fn default() -> CssLimits {
        CssLimits::DEFAULT
    }
}

/// When a rule applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Media {
    /// Always: a rule outside any `@media`.
    All,
    /// `@media (min-width: Npx)`: when the width is at least N.
    MinWidth(f64),
    /// `@media (prefers-color-scheme: dark)`.
    Dark,
    /// Both, joined by `and`.
    MinWidthDark(f64),
}

impl Media {
    /// Whether a rule with this media applies at `at`.
    pub fn applies(self, at: At) -> bool {
        match self {
            Media::All => true,
            Media::MinWidth(n) => at.width >= n,
            Media::Dark => at.dark,
            Media::MinWidthDark(n) => at.dark && at.width >= n,
        }
    }
}

/// The conditions a cascade is run under.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    /// The viewport width in CSS pixels.
    pub width: f64,
    /// `prefers-color-scheme: dark`.
    pub dark: bool,
}

/// A declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decl {
    /// In lower case; a custom property (`--name`) keeps its case.
    pub name: String,
    /// Trimmed, without `!important`, otherwise as written.
    pub value: String,
    pub important: bool,
}

/// A selector this crate reads: a compound of an optional type, classes and `:root`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selector {
    /// The element name in lower case. `None` for `*` and when only classes or `:root` are written.
    pub ty: Option<String>,
    /// Class names with escapes decoded, in the order written.
    pub classes: Vec<String>,
    /// `:root` was written: the selector matches only the root element, the top-level `html`.
    pub root: bool,
}

impl Selector {
    /// The specificity as the cascade orders it: `:root` and each class 10, a type 1, `*` 0.
    pub fn specificity(&self) -> u32 {
        let tens = u32::try_from(self.classes.len()).unwrap_or(u32::MAX).saturating_add(u32::from(self.root));
        tens.saturating_mul(10).saturating_add(u32::from(self.ty.is_some()))
    }

    fn matches(&self, name: &str, classes: &[&str], is_root: bool) -> bool {
        (!self.root || is_root) && self.ty.as_deref().is_none_or(|t| t == name) && self.classes.iter().all(|c| classes.contains(&c.as_str()))
    }
}

/// A rule: selectors sharing declarations, and when they apply.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// The selectors of the list that were read; never empty.
    pub selectors: Vec<Selector>,
    pub decls: Vec<Decl>,
    pub media: Media,
}

/// Something left out of a sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The selector, or the at-rule's name and condition, as written (comments removed).
    pub text: String,
    /// Why: `"id"`, `"attribute"`, `"pseudo-class"`, `"pseudo-element"`, `"combinator"`,
    /// `"namespace"`, `"invalid class name"`, `"unsupported selector"`, `"empty selector"`,
    /// `"at-rule"`, `"media query"`, `"nested at-rule"` or `"malformed"`.
    pub reason: &'static str,
}

/// A stylesheet, read by [`Sheet::parse`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    /// The rules in source order.
    pub rules: Vec<Rule>,
    /// What was not read, in source order.
    pub skipped: Vec<Skipped>,
    /// A cap in [`CssLimits`] was hit: the sheet holds what came before it, and the rest of the
    /// text was not read.
    pub truncated: bool,
    limits: CssLimits,
}

/// The declarations an element ends up with: one per property, the winner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Declared {
    /// In the order each property first appears in the cascade, lowest priority first.
    pub decls: Vec<Decl>,
}

impl Declared {
    /// The winning declaration of the property `name` (lower case; custom properties as written).
    pub fn get(&self, name: &str) -> Option<&Decl> {
        self.decls.iter().find(|d| d.name == name)
    }
}

/// A declaration the cascade could not give an element, or something it does not support.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unresolved {
    /// The element's position in [`Tree::elements`] order.
    pub element: usize,
    /// The property; empty when the entry is about the element as a whole.
    pub property: String,
    pub reason: String,
}

// ---------------------------------------------------------------------------------------------
// Reading a sheet.

impl Sheet {
    /// Reads `css`. Never fails: what can't be read is listed in [`Sheet::skipped`], and
    /// [`Sheet::truncated`] says when a cap in `limits` stopped the read early.
    pub fn parse(css: &str, limits: CssLimits) -> Sheet {
        let text = strip_comments(css);
        let mut sheet = Sheet { limits, ..Sheet::default() };
        let mut frames = vec![Frame { rest: text.as_str(), media: Media::All, nested: false }];
        while let Some(frame) = frames.last_mut() {
            let rest = trim_prelude(frame.rest);
            let (media, nested) = (frame.media, frame.nested);
            if rest.is_empty() {
                frames.pop();
                continue;
            }
            let stop = scan_to(rest, 0, b"{;}");
            let prelude = trim_prelude(slice(rest, 0, stop));
            let (block, after) = match rest.as_bytes().get(stop) {
                Some(b'{') => {
                    let end = block_end(rest, stop);
                    (Some(slice(rest, stop + 1, end)), slice(rest, end + 1, rest.len()))
                }
                // A statement (`@import …;`) or a stray `}`: nothing follows the prelude.
                Some(_) => (None, slice(rest, stop + 1, rest.len())),
                None => (None, ""),
            };
            frame.rest = after;
            match block {
                None => {
                    // A statement (`@import …;`), a stray `}` or text that never opens a block.
                    if !prelude.is_empty() && !sheet.skip(prelude, if prelude.starts_with('@') { "at-rule" } else { "malformed" }) {
                        break;
                    }
                }
                Some(body) if prelude.starts_with('@') => {
                    let after_at = slice(prelude, 1, prelude.len());
                    let name_len = after_at.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(after_at.len());
                    let name = slice(after_at, 0, name_len).to_ascii_lowercase();
                    let skipped = if name != "media" {
                        Some("at-rule")
                    } else if nested {
                        Some("nested at-rule")
                    } else if let Some(m) = parse_media(slice(after_at, name_len, after_at.len())) {
                        frames.push(Frame { rest: body, media: m, nested: true });
                        None
                    } else {
                        Some("media query")
                    };
                    if skipped.is_some_and(|reason| !sheet.skip(prelude, reason)) {
                        break;
                    }
                }
                Some(body) => {
                    if !sheet.rule(prelude, body, media) {
                        break;
                    }
                }
            }
        }
        sheet
    }

    /// Lists something left out. False (and `truncated`) when the list is full.
    fn skip(&mut self, text: &str, reason: &'static str) -> bool {
        if self.skipped.len() >= self.limits.rules {
            self.truncated = true;
            return false;
        }
        self.skipped.push(Skipped { text: text.to_string(), reason });
        true
    }

    /// Reads one qualified rule. False when a cap stopped the read.
    fn rule(&mut self, prelude: &str, body: &str, media: Media) -> bool {
        let mut selectors = Vec::new();
        let mut rest = prelude;
        let mut count = 0usize;
        loop {
            let end = scan_selector_end(rest);
            let piece = slice(rest, 0, end).trim_matches(is_ws);
            count += 1;
            if count > self.limits.selectors_per_rule {
                self.truncated = true;
                return false;
            }
            match parse_selector(piece) {
                Ok(sel) => selectors.push(sel),
                Err(reason) => {
                    if !self.skip(piece, reason) {
                        return false;
                    }
                }
            }
            if end >= rest.len() {
                break;
            }
            rest = slice(rest, end + 1, rest.len());
        }
        if selectors.is_empty() {
            return true;
        }
        let (decls, capped) = parse_decls(body, &self.limits);
        if capped || self.rules.len() >= self.limits.rules {
            self.truncated = true;
            return false;
        }
        self.rules.push(Rule { selectors, decls, media });
        true
    }
}

/// A block of text still to read, and what applies to the rules in it.
struct Frame<'a> {
    rest: &'a str,
    media: Media,
    /// Inside a `@media`, where another at-rule is listed, not entered.
    nested: bool,
}

fn is_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{C}')
}

/// `s[a..b]`, or `""` when that is not a range of `s` on character boundaries.
fn slice(s: &str, a: usize, b: usize) -> &str {
    s.get(a..b).unwrap_or("")
}

/// Trims white space and the `<!--` and `-->` that old pages wrap their styles in.
fn trim_prelude(mut s: &str) -> &str {
    loop {
        s = s.trim_matches(is_ws);
        match s.strip_prefix("<!--").or_else(|| s.strip_prefix("-->")) {
            Some(r) => s = r,
            None => return s,
        }
    }
}

/// The index after the string that starts at `b[i]`: after its closing quote, or at the line break
/// or end of the text that ends it unclosed.
fn string_end(b: &[u8], i: usize) -> usize {
    let quote = b.get(i).copied().unwrap_or(b'"');
    let mut j = i + 1;
    loop {
        match b.get(j) {
            None => return b.len(),
            Some(b'\\') => {
                j += if b.get(j + 1) == Some(&b'\r') && b.get(j + 2) == Some(&b'\n') { 3 } else { 2 };
            }
            Some(&c) if c == quote => return j + 1,
            Some(b'\n' | b'\r' | 0x0C) => return j,
            Some(_) => j += 1,
        }
    }
}

/// `css` without comments (each becomes one space). Strings and escapes are respected.
fn strip_comments(css: &str) -> String {
    let b = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let (mut i, mut run) = (0usize, 0usize);
    while let Some(&c) = b.get(i) {
        match c {
            b'"' | b'\'' => i = string_end(b, i),
            b'\\' => i += 2,
            b'/' if b.get(i + 1) == Some(&b'*') => {
                out.push_str(slice(css, run, i));
                out.push(' ');
                i = css.get(i + 2..).and_then(|r| r.find("*/")).map_or(b.len(), |j| i + 2 + j + 2);
                run = i;
            }
            _ => i += 1,
        }
    }
    out.push_str(slice(css, run, b.len()));
    out
}

/// The index of the first of `stops` in `t` at or after `from`, outside strings and not escaped;
/// the length of `t` when there is none.
fn scan_to(t: &str, from: usize, stops: &[u8]) -> usize {
    let b = t.as_bytes();
    let mut i = from;
    while let Some(&c) = b.get(i) {
        match c {
            b'"' | b'\'' => i = string_end(b, i),
            b'\\' => i += 2,
            _ if stops.contains(&c) => return i,
            _ => i += 1,
        }
    }
    b.len()
}

/// The index of the `}` closing the `{` at `open`, or the length of `t` when it is never closed.
fn block_end(t: &str, open: usize) -> usize {
    let b = t.as_bytes();
    let (mut depth, mut i) = (1usize, open + 1);
    while let Some(&c) = b.get(i) {
        match c {
            b'"' | b'\'' => i = string_end(b, i),
            b'\\' => i += 2,
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    b.len()
}

/// The index of the first comma in `list` that is not in a string, parentheses or brackets, or
/// its length.
fn scan_selector_end(list: &str) -> usize {
    let b = list.as_bytes();
    let (mut depth, mut i) = (0usize, 0usize);
    while let Some(&c) = b.get(i) {
        match c {
            b'"' | b'\'' => {
                i = string_end(b, i);
                continue;
            }
            b'\\' => i += 1,
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    b.len()
}

/// The end of the CSS identifier that starts at `from`, if one does: letters, digits, `-`, `_`,
/// non-ASCII and escapes; it can't start with a digit, or with a hyphen and a digit.
fn read_ident(s: &str, from: usize) -> Option<usize> {
    let b = s.as_bytes();
    let starts = |i: usize| match b.get(i) {
        Some(&c) => c.is_ascii_alphabetic() || c == b'_' || c >= 0x80 || (c == b'\\' && escape_len(b, i).is_some()),
        None => false,
    };
    let first = b.get(from).copied();
    let ok = starts(from) || (first == Some(b'-') && (b.get(from + 1) == Some(&b'-') || starts(from + 1)));
    if !ok {
        return None;
    }
    let mut i = from;
    while let Some(&c) = b.get(i) {
        if c == b'\\' {
            match escape_len(b, i) {
                Some(n) => i += n,
                None => break,
            }
        } else if c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c >= 0x80 {
            i += 1;
        } else {
            break;
        }
    }
    Some(i)
}

/// The length of the escape at `b[i]` (a backslash), or `None` when it is not one: a backslash at
/// the end or before a line break.
fn escape_len(b: &[u8], i: usize) -> Option<usize> {
    match b.get(i + 1)? {
        b'\n' | b'\r' | 0x0C => None,
        c if c.is_ascii_hexdigit() => {
            let mut n = 1;
            while n < 7 && b.get(i + n).is_some_and(u8::is_ascii_hexdigit) {
                n += 1;
            }
            // One white space ends the escape; CR LF counts as one.
            match b.get(i + n) {
                Some(b'\r') if b.get(i + n + 1) == Some(&b'\n') => n += 2,
                Some(b' ' | b'\t' | b'\n' | b'\r' | 0x0C) => n += 1,
                _ => {}
            }
            Some(n)
        }
        _ => Some(2),
    }
}

/// Decodes CSS escapes (CSS Syntax 4.3.7): a backslash and up to six hex digits, with one white
/// space after them, is that code point (U+FFFD when it is not one); a backslash and any other
/// character is that character.
fn css_unescape(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.peek().copied() {
            None | Some('\n' | '\r' | '\u{C}') => {}
            Some(h) if h.is_ascii_hexdigit() => {
                let (mut cp, mut n) = (0u32, 0);
                while n < 6 {
                    match it.peek().and_then(|c| c.to_digit(16)) {
                        Some(d) => {
                            cp = cp * 16 + d;
                            n += 1;
                            it.next();
                        }
                        None => break,
                    }
                }
                match it.peek() {
                    Some('\r') => {
                        it.next();
                        it.next_if_eq(&'\n');
                    }
                    Some(' ' | '\t' | '\n' | '\u{C}') => {
                        it.next();
                    }
                    _ => {}
                }
                out.push(char::from_u32(cp).filter(|c| *c != '\0').unwrap_or('\u{FFFD}'));
            }
            Some(_) => out.extend(it.next()),
        }
    }
    out
}

/// `s` without the keyword `k` and the white space after it, when `k` is followed by white space
/// or a parenthesis.
fn keyword<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    let r = s.strip_prefix(k)?;
    r.starts_with(|c: char| is_ws(c) || c == '(').then(|| r.trim_start_matches(is_ws))
}

/// Reads one selector of a list. The error is the reason it is left out.
fn parse_selector(s: &str) -> Result<Selector, &'static str> {
    if s.is_empty() {
        return Err("empty selector");
    }
    let b = s.as_bytes();
    let mut sel = Selector::default();
    let mut i = 0;
    if b.first() == Some(&b'*') {
        i = 1;
    } else if let Some(end) = read_ident(s, 0) {
        sel.ty = Some(css_unescape(slice(s, 0, end)).to_ascii_lowercase());
        i = end;
    }
    while let Some(&c) = b.get(i) {
        match c {
            b'.' => {
                let end = read_ident(s, i + 1).ok_or("invalid class name")?;
                sel.classes.push(css_unescape(slice(s, i + 1, end)));
                i = end;
            }
            b'#' => return Err("id"),
            b'[' => return Err("attribute"),
            b':' => {
                if b.get(i + 1) == Some(&b':') {
                    return Err("pseudo-element");
                }
                let end = read_ident(s, i + 1).ok_or("pseudo-class")?;
                let name = css_unescape(slice(s, i + 1, end)).to_ascii_lowercase();
                match name.as_str() {
                    "before" | "after" | "first-line" | "first-letter" => return Err("pseudo-element"),
                    "root" if b.get(end) != Some(&b'(') => sel.root = true,
                    _ => return Err("pseudo-class"),
                }
                i = end;
            }
            b' ' | b'\t' | b'\n' | b'\r' | 0x0C | b'>' | b'+' | b'~' => return Err("combinator"),
            b'|' => return Err("namespace"),
            _ => return Err("unsupported selector"),
        }
    }
    Ok(sel)
}

/// `@media`'s condition (what follows the name): `(min-width: Npx)`, `(prefers-color-scheme: dark)`
/// or both joined by `and`, after an optional `screen and`.
fn parse_media(condition: &str) -> Option<Media> {
    let lower = condition.trim_matches(is_ws).to_ascii_lowercase();
    let mut rest = lower.as_str();
    if rest.starts_with("screen") {
        rest = keyword(rest, "screen").and_then(|r| keyword(r, "and"))?;
    }
    let (mut min, mut dark) = (None, false);
    loop {
        let inner = rest.strip_prefix('(')?;
        let close = inner.find(')')?;
        let (name, value) = slice(inner, 0, close).split_once(':')?;
        let value = value.trim_matches(is_ws);
        match name.trim_matches(is_ws) {
            "min-width" if min.is_none() => {
                let n = value.strip_suffix("px")?;
                if n.is_empty() || n.bytes().any(|c| !(c.is_ascii_digit() || c == b'.')) {
                    return None;
                }
                min = Some(n.parse::<f64>().ok().filter(|n| n.is_finite())?);
            }
            "prefers-color-scheme" if !dark && value == "dark" => dark = true,
            _ => return None,
        }
        rest = slice(inner, close + 1, inner.len()).trim_start_matches(is_ws);
        if rest.is_empty() {
            break;
        }
        let after = rest.strip_prefix("and")?;
        if !after.starts_with(|c: char| is_ws(c) || c == '(') {
            return None;
        }
        rest = after.trim_start_matches(is_ws);
    }
    Some(match (min, dark) {
        (Some(n), false) => Media::MinWidth(n),
        (None, true) => Media::Dark,
        (Some(n), true) => Media::MinWidthDark(n),
        (None, false) => return None,
    })
}

/// Reads a block of declarations. The flag says a cap in `limits` stopped it; the declarations
/// are those before it.
fn parse_decls(block: &str, limits: &CssLimits) -> (Vec<Decl>, bool) {
    let b = block.as_bytes();
    let mut out = Vec::new();
    let (mut start, mut i, mut depth) = (0usize, 0usize, 0usize);
    loop {
        let piece_end = loop {
            match b.get(i) {
                None => break None,
                Some(b'"' | b'\'') => i = string_end(b, i),
                Some(b'\\') => i += 2,
                Some(b'(') => {
                    depth += 1;
                    i += 1;
                }
                Some(b')') => {
                    depth = depth.saturating_sub(1);
                    i += 1;
                }
                Some(b';') if depth == 0 => break Some(i),
                Some(_) => i += 1,
            }
        };
        let end = piece_end.unwrap_or(b.len());
        if let Some(decl) = parse_decl(slice(block, start, end)) {
            if out.len() >= limits.decls_per_rule || decl.value.len() > limits.value_len {
                return (out, true);
            }
            out.push(decl);
        }
        match piece_end {
            Some(e) => {
                start = e + 1;
                i = start;
            }
            None => return (out, false),
        }
    }
}

/// One declaration: `name: value` with an optional `!important`.
fn parse_decl(piece: &str) -> Option<Decl> {
    let (name, value) = piece.split_once(':')?;
    let name = name.trim_matches(is_ws);
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    let custom = name.starts_with("--");
    if custom && name.len() == 2 {
        return None;
    }
    let value = value.trim_matches(is_ws);
    let (value, important) = match value.rfind('!') {
        Some(p) if slice(value, p + 1, value.len()).trim_matches(is_ws).eq_ignore_ascii_case("important") => {
            (slice(value, 0, p).trim_matches(is_ws), true)
        }
        _ => (value, false),
    };
    if value.is_empty() && !custom {
        return None;
    }
    let name = if custom { name.to_string() } else { name.to_ascii_lowercase() };
    Some(Decl { name, value: value.to_string(), important })
}

// ---------------------------------------------------------------------------------------------
// Where sheets come from.

/// The text of every `style` element, in order, one per line break.
///
/// Reading the result as one sheet means an unclosed block in one `style` element swallows the
/// start of the next; read them one by one when that matters.
pub fn style_text(tree: &Tree) -> String {
    let mut out = String::new();
    for el in tree.elements().filter(|e| e.name == "style") {
        let before = out.len();
        if !out.is_empty() {
            out.push('\n');
        }
        for child in &el.children {
            if let Node::Text(t) = child {
                out.push_str(t);
            }
        }
        if out.len() == before + usize::from(before > 0) {
            out.truncate(before); // an empty `style` adds nothing, not even a line break
        }
    }
    out
}

/// The `href` of every `link` whose `rel` includes `stylesheet`, in order, for the caller to read.
/// An empty `href` is left out.
pub fn stylesheet_links(tree: &Tree) -> Vec<String> {
    tree.elements()
        .filter(|e| e.name == "link" && e.attr("rel").is_some_and(|r| r.split_ascii_whitespace().any(|t| t.eq_ignore_ascii_case("stylesheet"))))
        .filter_map(|e| e.attr("href"))
        .map(|h| h.trim_matches(is_ws))
        .filter(|h| !h.is_empty())
        .map(str::to_string)
        .collect()
}

/// The declarations of an element's `style` attribute, read as one block with the default
/// [`CssLimits`]. Empty when there is no attribute.
pub fn inline(el: &Element) -> Vec<Decl> {
    el.attr("style").map(|s| parse_decls(s, &CssLimits::DEFAULT).0).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// The cascade.

/// One selector of a rule that is in the index.
struct Entry<'a> {
    rule: usize,
    selector: &'a Selector,
    specificity: u32,
}

/// The rules that apply at one width and mode, found by the first class or the type they need.
#[derive(Default)]
struct Index<'a> {
    by_class: HashMap<&'a str, Vec<Entry<'a>>>,
    by_type: HashMap<&'a str, Vec<Entry<'a>>>,
    /// Neither: `*` and `:root` alone.
    any: Vec<Entry<'a>>,
}

impl Sheet {
    /// The declarations each element of `tree` ends up with at `at`, one [`Declared`] per element in
    /// [`Tree::elements`] order, and what could not be given.
    ///
    /// For each property the winner is picked by importance, then (for the same importance) the
    /// `style` attribute over rules, then specificity, then source order. A rule applies when one of
    /// its selectors matches (at the highest specificity of those that do) and its media applies at
    /// `at`. A selector matches by lower-case type and exact class names from the `class` attribute
    /// (split on ASCII white space, at most 32 looked at); `:root` matches the top-level `html`
    /// element and nothing when there is none.
    ///
    /// Custom properties (`--name`) that the root element ends up with are substituted into every
    /// value's `var(--name)` and `var(--name, fallback)`, a fallback being resolved the same way.
    /// As in CSS, a custom property in a cycle, or using an undefined one with no fallback, is
    /// invalid, and a `var()` naming it uses its fallback. A value with no fallback to use, or that
    /// nests deeper than [`CssLimits::var_depth`] or grows beyond [`CssLimits::value_len`], is left
    /// out of its element and listed with the reason. A custom
    /// property on any other element is kept as it is and listed once, as not supported. A `style`
    /// attribute that hit the limits is listed too.
    ///
    /// If the call spends more than it may (see the module docs), the elements it did not reach have
    /// no declarations, and one entry with an empty property says where it stopped.
    pub fn cascade(&self, tree: &Tree, at: At) -> (Vec<Declared>, Vec<Unresolved>) {
        let mut index = Index::default();
        for (ri, rule) in self.rules.iter().enumerate().filter(|(_, r)| r.media.applies(at)) {
            for selector in &rule.selectors {
                let entry = Entry { rule: ri, selector, specificity: selector.specificity() };
                match (selector.classes.first(), &selector.ty) {
                    (Some(c), _) => index.by_class.entry(c.as_str()).or_default().push(entry),
                    (None, Some(t)) => index.by_type.entry(t.as_str()).or_default().push(entry),
                    (None, None) => index.any.push(entry),
                }
            }
        }
        let root = tree.children.iter().find_map(|n| match n {
            Node::Element(e) if e.name == "html" => Some(e),
            _ => None,
        });
        let mut work = 0usize;
        let mut declared: Vec<Declared> = Vec::new();
        let mut unresolved: Vec<Unresolved> = Vec::new();
        let mut root_at = None;
        let mut custom_listed = false;
        let mut stopped = false;
        for (n, el) in tree.elements().enumerate() {
            if work > self.limits.cascade_work {
                if !stopped {
                    stopped = true;
                    unresolved.push(Unresolved { element: n, property: String::new(), reason: "work limit reached".into() });
                }
                declared.push(Declared::default());
                continue;
            }
            let is_root = root.is_some_and(|r| std::ptr::eq(r, el));
            if is_root {
                root_at = Some(n);
            }
            let (decls, capped) = self.declared_for(el, &index, is_root, &mut work);
            if capped {
                unresolved.push(Unresolved { element: n, property: "style".into(), reason: "style attribute over the limits".into() });
            }
            if !is_root
                && !custom_listed
                && let Some(d) = decls.iter().find(|d| d.name.starts_with("--"))
            {
                custom_listed = true;
                let reason = "a custom property outside the root element is kept but not substituted".to_string();
                unresolved.push(Unresolved { element: n, property: d.name.clone(), reason });
            }
            declared.push(Declared { decls });
        }
        let vars: HashMap<String, String> = root_at
            .and_then(|n| declared.get(n))
            .map(|d| d.decls.iter().filter(|d| d.name.starts_with("--")).map(|d| (d.name.clone(), d.value.clone())).collect())
            .unwrap_or_default();
        let mut memo = HashMap::new();
        for (n, element) in declared.iter_mut().enumerate() {
            if !element.decls.iter().any(|d| find_var(&d.value, 0).is_some()) {
                continue;
            }
            let mut kept = Vec::with_capacity(element.decls.len());
            for mut decl in std::mem::take(&mut element.decls) {
                if find_var(&decl.value, 0).is_none() {
                    kept.push(decl);
                    continue;
                }
                let value = std::mem::take(&mut decl.value);
                let result = if work > self.limits.cascade_work {
                    Err("work limit reached".to_string())
                } else {
                    expand(&vars, &mut memo, &value, &self.limits, &mut work)
                };
                match result {
                    Ok(v) => {
                        decl.value = v;
                        kept.push(decl);
                    }
                    Err(reason) => unresolved.push(Unresolved { element: n, property: decl.name, reason }),
                }
            }
            element.decls = kept;
        }
        (declared, unresolved)
    }

    /// The winners for one element before `var()` is resolved, and whether its `style` attribute
    /// hit the limits.
    fn declared_for(&self, el: &Element, index: &Index<'_>, is_root: bool, work: &mut usize) -> (Vec<Decl>, bool) {
        let classes: Vec<&str> = el.attr("class").map(|c| c.split_ascii_whitespace().take(self.limits.classes).collect()).unwrap_or_default();
        let mut matched: Vec<(usize, u32)> = Vec::new();
        let mut consider = |bucket: &[Entry<'_>]| {
            *work += bucket.len();
            for e in bucket {
                if e.selector.matches(&el.name, &classes, is_root) {
                    matched.push((e.rule, e.specificity));
                }
            }
        };
        for c in &classes {
            if let Some(bucket) = index.by_class.get(c) {
                consider(bucket);
            }
        }
        if let Some(bucket) = index.by_type.get(el.name.as_str()) {
            consider(bucket);
        }
        consider(&index.any);
        // A rule applies once, at the highest specificity of its selectors that match; then the rules
        // go lowest priority first.
        matched.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        matched.dedup_by_key(|m| m.0);
        *work += matched.len();
        matched.sort_by_key(|&(rule, specificity)| (specificity, rule));
        let (inline, capped) = el.attr("style").map(|s| parse_decls(s, &self.limits)).unwrap_or_default();
        let mut winners: Vec<&Decl> = Vec::new();
        let mut at_pos: HashMap<&str, usize> = HashMap::new();
        for important in [false, true] {
            let rules = matched.iter().filter_map(|&(r, _)| self.rules.get(r)).flat_map(|r| r.decls.iter());
            // The rules' declarations, then the `style` attribute's, which beats them.
            for d in rules.chain(inline.iter()).filter(|d| d.important == important) {
                *work += 1;
                match at_pos.get(d.name.as_str()) {
                    Some(&i) => {
                        if let Some(w) = winners.get_mut(i) {
                            *w = d;
                        }
                    }
                    None => {
                        at_pos.insert(d.name.as_str(), winners.len());
                        winners.push(d);
                    }
                }
            }
        }
        (winners.into_iter().cloned().collect(), capped)
    }
}

/// What a `var()` frame is resolving.
enum Kind<'v> {
    /// The value the cascade asked about.
    Top,
    /// A custom property's value, by name.
    Var(&'v str),
    /// A fallback.
    Fallback,
}

struct VarFrame<'v> {
    text: &'v str,
    pos: usize,
    out: String,
    kind: Kind<'v>,
    /// For a `Var` frame, the fallback of the `var()` that asked for it: used if the property turns
    /// out invalid.
    fallback: Option<&'v str>,
}

/// What [`expand`] does when a custom property turns out invalid (a cycle, or a `var()` with no
/// fallback naming one that isn't defined): as CSS does, every property on the way is invalid,
/// and the nearest `var()` with a fallback uses it. `Err` when none has one.
fn invalid<'v>(stack: &mut Vec<VarFrame<'v>>, memo: &mut HashMap<String, Result<String, String>>, reason: &str) -> Result<(), String> {
    while let Some(frame) = stack.pop() {
        if let Kind::Var(name) = frame.kind {
            memo.insert(name.to_string(), Err(reason.to_string()));
            if let Some(fallback) = frame.fallback {
                stack.push(VarFrame { text: fallback, pos: 0, out: String::new(), kind: Kind::Fallback, fallback: None });
                return Ok(());
            }
        }
        if matches!(frame.kind, Kind::Top) {
            break;
        }
    }
    Err(reason.to_string())
}

/// `value` with every `var()` replaced. The error is the reason it can't be. `memo` holds what
/// each custom property resolved to, so a property used often is resolved once. No recursion: the
/// frames are on a stack at most `limits.var_depth` deep.
fn expand<'v>(
    vars: &'v HashMap<String, String>,
    memo: &mut HashMap<String, Result<String, String>>,
    value: &'v str,
    limits: &CssLimits,
    work: &mut usize,
) -> Result<String, String> {
    let mut stack = vec![VarFrame { text: value, pos: 0, out: String::new(), kind: Kind::Top, fallback: None }];
    let fail = |stack: &[VarFrame<'_>], memo: &mut HashMap<String, Result<String, String>>, reason: String| {
        for f in stack {
            if let Kind::Var(name) = f.kind {
                memo.insert(name.to_string(), Err(reason.clone()));
            }
        }
        Err(reason)
    };
    let too_long = || format!("a value over {} bytes after var() substitution", limits.value_len);
    loop {
        let Some(top) = stack.last_mut() else { return Err("nothing to resolve".into()) };
        let found = find_var(top.text, top.pos);
        let end = found.unwrap_or(top.text.len());
        let before = slice(top.text, top.pos, end);
        *work += before.len() + 1;
        top.out.push_str(before);
        if top.out.len() > limits.value_len {
            return fail(&stack, memo, too_long());
        }
        let Some(at) = found else {
            let Some(done) = stack.pop() else { return Err("nothing to resolve".into()) };
            if let Kind::Var(name) = done.kind {
                memo.insert(name.to_string(), Ok(done.out.clone()));
            }
            match stack.last_mut() {
                None => return Ok(done.out),
                Some(parent) => {
                    parent.out.push_str(&done.out);
                    if parent.out.len() > limits.value_len {
                        return fail(&stack, memo, too_long());
                    }
                }
            }
            continue;
        };
        let call = match var_call(top.text, at) {
            Ok(call) => call,
            Err(reason) => return fail(&stack, memo, reason.to_string()),
        };
        top.pos = call.end;
        if let Some(known) = memo.get(call.name) {
            match known {
                Ok(v) => {
                    top.out.push_str(v);
                    *work += v.len();
                    if top.out.len() > limits.value_len {
                        return fail(&stack, memo, too_long());
                    }
                }
                Err(reason) => {
                    // Known invalid: its fallback, if this var() gives one, else the property this
                    // is part of is invalid too.
                    match call.fallback {
                        Some(f) => stack.push(VarFrame { text: f, pos: 0, out: String::new(), kind: Kind::Fallback, fallback: None }),
                        None => {
                            let reason = reason.clone();
                            invalid(&mut stack, memo, &reason)?;
                        }
                    }
                }
            }
            continue;
        }
        if stack.iter().any(|f| matches!(f.kind, Kind::Var(n) if n == call.name)) {
            // Every property in the cycle is invalid; a fallback outside it still applies.
            let reason = format!("a cycle through {}", call.name);
            match call.fallback {
                Some(f) => {
                    for frame in stack.iter().rev() {
                        if let Kind::Var(n) = frame.kind {
                            memo.insert(n.to_string(), Err(reason.clone()));
                            if n == call.name {
                                break;
                            }
                        }
                    }
                    stack.push(VarFrame { text: f, pos: 0, out: String::new(), kind: Kind::Fallback, fallback: None });
                }
                None => invalid(&mut stack, memo, &reason)?,
            }
            continue;
        }
        if stack.len() >= limits.var_depth {
            return fail(&stack, memo, format!("var() nested more than {} deep", limits.var_depth));
        }
        match (vars.get(call.name), call.fallback) {
            (Some(raw), fallback) => stack.push(VarFrame { text: raw, pos: 0, out: String::new(), kind: Kind::Var(call.name), fallback }),
            (None, Some(f)) => stack.push(VarFrame { text: f, pos: 0, out: String::new(), kind: Kind::Fallback, fallback: None }),
            (None, None) => invalid(&mut stack, memo, &format!("{} is not defined and var() gives no fallback", call.name))?,
        }
    }
}

/// A `var()` call found in a value.
struct VarCall<'v> {
    name: &'v str,
    fallback: Option<&'v str>,
    /// The index after the closing parenthesis.
    end: usize,
}

/// The index of the next `var(` in `text` at or after `from`, outside strings and not the end of
/// a longer name.
fn find_var(text: &str, from: usize) -> Option<usize> {
    let b = text.as_bytes();
    let mut i = from;
    while let Some(&c) = b.get(i) {
        match c {
            b'"' | b'\'' => i = string_end(b, i),
            b'\\' => i += 2,
            b'v' | b'V' if b.get(i..i + 4).is_some_and(|w| w.eq_ignore_ascii_case(b"var(")) => {
                let prev = i.checked_sub(1).and_then(|p| b.get(p)).copied();
                if !prev.is_some_and(|p| p.is_ascii_alphanumeric() || p == b'-' || p == b'_' || p >= 0x80) {
                    return Some(i);
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    None
}

/// Reads the `var(` at `at`: its name, its fallback (everything after the first comma, trimmed)
/// and where it ends.
fn var_call(text: &str, at: usize) -> Result<VarCall<'_>, &'static str> {
    let b = text.as_bytes();
    let args = at + 4;
    // The matching parenthesis.
    let (mut depth, mut i) = (1usize, args);
    let close = loop {
        match b.get(i) {
            None => return Err("var() is not closed"),
            Some(b'"' | b'\'') => i = string_end(b, i),
            Some(b'\\') => i += 2,
            Some(b'(') => {
                depth += 1;
                i += 1;
            }
            Some(b')') => {
                depth -= 1;
                if depth == 0 {
                    break i;
                }
                i += 1;
            }
            Some(_) => i += 1,
        }
    };
    let inner = slice(text, args, close);
    let (name, fallback) = match inner.find(',') {
        Some(c) => (slice(inner, 0, c), Some(slice(inner, c + 1, inner.len()).trim_matches(is_ws))),
        None => (inner, None),
    };
    let name = name.trim_matches(is_ws);
    if name.len() < 3 || !name.starts_with("--") || read_ident(name, 0) != Some(name.len()) {
        return Err("var() does not name a custom property");
    }
    Ok(VarCall { name, fallback, end: close + 1 })
}
