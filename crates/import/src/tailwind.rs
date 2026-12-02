//! Tailwind's utility classes read as declarations (`docs/design.md` §11.3, WC-12d).
//!
//! Two things come in with a page styled with Tailwind:
//!
//! - **Its input stylesheet** (`@import "tailwindcss"`, `@theme`, `@layer base`), which WebCraft writes
//!   and a person may write by hand. This file reads it by the constructs it knows, as text, and hands
//!   the stylesheet reader what that means as the plain stylesheet it already reads: the `@theme`
//!   colours (`--color-brand`) are `:root` colours (`--brand`), the `@theme` breakpoints are kept as
//!   the names of variants, and what is inside `@layer base` is read as an ordinary stylesheet. There
//!   is no CSS parser here: the blocks are found by their braces, and every other construct is left
//!   for the stylesheet reader to say it does not read.
//! - **Utility classes on the elements**, read through the one table in `webcraft_export::tailwind`
//!   ([`Utilities`]): each class a table row names is the declarations it means, at the widths its
//!   variant names, put *before* what the stylesheet says for the element, so the stylesheet wins.
//!   A class the table does not know is reported.
//!
//! A class the stylesheet has a rule for is the stylesheet's, never read as a utility: a plain export's
//! class `flex` (a layer someone called "Flex") keeps meaning what its rule says.

use std::borrow::Cow;
use std::collections::BTreeSet;

use webcraft_export::tailwind::{declarations, fold, split_variant, variant_width};
use webcraft_htmlread::css::{Decl, Sheet};
use webcraft_htmlread::{Node, Tree};

use crate::report::Report;
use crate::sheet::TOKEN_MARK;
use crate::typeface::FONT_MARK;

/// What reading a Tailwind input stylesheet gives.
pub(crate) struct Input {
    /// The stylesheet as plain CSS: `@theme` colours as `:root` colours, `@layer base` unwrapped.
    pub(crate) css: String,
    /// The `@theme` breakpoints: variant name and width in px.
    pub(crate) breakpoints: Vec<(String, f64)>,
}

/// Whether `text` ends the item that starts at `from`, and where. An item is a statement (`@import …;`)
/// or a block (`… { … }`), at the top level. Strings and comments are skipped, so a brace in either is
/// not one.
pub(crate) fn items(css: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    let mut chars = css.char_indices().peekable();
    let mut quote: Option<char> = None;
    while let Some((i, c)) = chars.next() {
        if let Some(q) = quote {
            if c == '\\' {
                chars.next();
            } else if c == q || c == '\n' {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '/' if matches!(chars.peek(), Some((_, '*'))) => {
                chars.next();
                let mut prev = '\0';
                for (_, d) in chars.by_ref() {
                    if prev == '*' && d == '/' {
                        break;
                    }
                    prev = d;
                }
            }
            '{' => depth = depth.saturating_add(1),
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    out.push((start, i.saturating_add(1)));
                    start = i.saturating_add(1);
                }
            }
            ';' if depth == 0 => {
                out.push((start, i.saturating_add(1)));
                start = i.saturating_add(1);
            }
            _ => {}
        }
    }
    if start < css.len() {
        out.push((start, css.len()));
    }
    out
}

/// `text` without its `/* */` comments.
pub(crate) fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("/*") {
        out.push_str(rest.get(..i).unwrap_or_default());
        let after = rest.get(i.saturating_add(2)..).unwrap_or_default();
        rest = after.split_once("*/").map_or("", |(_, r)| r);
    }
    out.push_str(rest);
    out
}

/// A width in px from `768px`, `48rem` or `48em` (16px to the `rem`).
fn read_width(v: &str) -> Option<f64> {
    let v = v.trim();
    let (number, scale) = match v.strip_suffix("px") {
        Some(n) => (n, 1.0),
        None => (v.strip_suffix("rem").or_else(|| v.strip_suffix("em"))?, 16.0),
    };
    let dots = number.bytes().filter(|b| *b == b'.').count();
    if number.is_empty() || dots > 1 || !number.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    number.parse::<f64>().ok().map(|n| n * scale).filter(|w| w.is_finite() && *w > 0.0)
}

/// The stylesheet as plain CSS and the theme's breakpoints, when `css` is a Tailwind input (it imports
/// `tailwindcss`); `None` for any other stylesheet.
pub(crate) fn read_input(css: &str, report: &mut Report) -> Option<Input> {
    let found = items(css);
    let is_import = |text: &str| {
        let clean = without_comments(text);
        let t = clean.trim_start();
        t.starts_with("@import") && (t.contains("\"tailwindcss\"") || t.contains("'tailwindcss'"))
    };
    if !found.iter().any(|(a, b)| css.get(*a..*b).is_some_and(is_import)) {
        return None;
    }
    let mut plain = String::with_capacity(css.len());
    let mut breakpoints: Vec<(String, f64)> = Vec::new();
    for (a, b) in found {
        let Some(item) = css.get(a..b) else { continue };
        if is_import(item) {
            continue;
        }
        let clean = without_comments(item);
        let text = clean.trim_start();
        let body = text.split_once('{').and_then(|(_, r)| r.rsplit_once('}')).map(|(body, _)| body);
        let header = text.split_once('{').map_or(text, |(h, _)| h).trim();
        if header.starts_with("@theme") {
            let Some(body) = body else { continue };
            plain.push_str(":root {\n");
            for declaration in without_comments(body).split(';') {
                let Some((name, value)) = declaration.split_once(':') else { continue };
                let (name, value) = (name.trim(), value.trim());
                if let Some(id) = name.strip_prefix("--color-") {
                    plain.push_str(&format!("--{id}: {value};\n"));
                } else if let Some(id) = name.strip_prefix("--font-") {
                    // A font of the theme is a stack that ends in a generic family; the `:root` reading does the rest.
                    if crate::typeface::parse_stack(value).is_ok_and(|s| s.generic.is_some()) {
                        plain.push_str(&format!("--{id}: {value};\n"));
                    } else {
                        report.add_once(
                            "",
                            format!("theme {name} {value}"),
                            &[],
                            format!("`{name}: {value}` in the theme"),
                            "a font in the theme is a list of families that ends in a generic family, like sans-serif".to_owned(),
                        );
                    }
                } else if let Some(id) = name.strip_prefix("--breakpoint-") {
                    match read_width(value) {
                        Some(width) => breakpoints.push((id.to_owned(), width)),
                        None => report.add_once(
                            "",
                            format!("theme {name} {value}"),
                            &[],
                            format!("`{name}: {value}` in the theme"),
                            "only a width in px or rem is read as a breakpoint".to_owned(),
                        ),
                    }
                } else if !name.is_empty() {
                    report.add_once(
                        "",
                        format!("theme {name}"),
                        &[],
                        format!("`{name}: {value}` in the theme"),
                        "only the theme's colours, fonts and breakpoints are read".to_owned(),
                    );
                }
            }
            plain.push_str("}\n");
        } else if header == "@layer base" {
            if let Some(body) = body {
                plain.push_str(body);
                plain.push('\n');
            }
        } else {
            plain.push_str(item);
            plain.push('\n');
        }
    }
    // The input names a colour `--color-id`, what the plain stylesheet calls `--id`.
    Some(Input { css: plain.replace("--color-", "--").replace("var(--font-", "var(--"), breakpoints })
}

/// What Tailwind's classes mean on this site: its theme's breakpoints and colours, and which classes the
/// stylesheet has rules for.
pub(crate) struct Utilities {
    pub(crate) breakpoints: Vec<(String, f64)>,
    pub(crate) tokens: BTreeSet<String>,
    /// The ids of the fonts of the theme: `font-<id>` means one of these and nothing else.
    pub(crate) fonts: BTreeSet<String>,
    /// The classes some rule of the stylesheet names.
    pub(crate) in_sheet: BTreeSet<String>,
    /// The stylesheet is a Tailwind input: every class is a utility class or is reported.
    pub(crate) input: bool,
}

/// The most classes of one element that are looked at: a hostile page may give it any number, and each
/// is looked at once for every width.
const MAX_CLASSES: usize = 64;

/// The classes of an `attr` value, at most [`MAX_CLASSES`].
pub(crate) fn classes(attr: &str) -> impl Iterator<Item = &str> {
    attr.split_ascii_whitespace().take(MAX_CLASSES)
}

/// What a class is to the importer.
pub(crate) enum Class {
    /// Not a utility: a class of the stylesheet, or a name nothing says is Tailwind's.
    Other,
    /// A utility the table reads: its width (0 for none) and its declarations.
    Known(f64, Vec<(String, String)>),
    /// Looks like a utility and is not in the table; the sentence says why.
    Unknown(&'static str),
}

/// Families of Tailwind classes, to tell a class it does not know from a name of the page's own.
const FAMILIES: &[&str] = &[
    "p-",
    "px-",
    "py-",
    "pt-",
    "pr-",
    "pb-",
    "pl-",
    "ps-",
    "pe-",
    "m-",
    "mx-",
    "my-",
    "mt-",
    "mr-",
    "mb-",
    "ml-",
    "w-",
    "h-",
    "size-",
    "min-w-",
    "min-h-",
    "max-w-",
    "max-h-",
    "gap-",
    "space-",
    "text-",
    "bg-",
    "font-",
    "flex-",
    "grid-",
    "col-",
    "row-",
    "justify-",
    "items-",
    "content-",
    "self-",
    "place-",
    "order-",
    "border",
    "rounded",
    "shadow",
    "ring",
    "outline",
    "opacity-",
    "z-",
    "overflow-",
    "object-",
    "leading-",
    "tracking-",
    "inset-",
    "top-",
    "left-",
    "right-",
    "bottom-",
    "basis-",
    "grow",
    "shrink",
    "aspect-",
    "columns-",
    "divide-",
    "fill-",
    "stroke-",
    "transition",
    "duration-",
    "ease-",
    "cursor-",
    "list-",
    "decoration-",
    "underline",
    "line-through",
    "no-underline",
    "uppercase",
    "lowercase",
    "capitalize",
    "truncate",
    "italic",
    "antialiased",
    "sr-only",
];
const WORDS: &[&str] = &[
    "flex",
    "grid",
    "block",
    "inline",
    "inline-block",
    "inline-flex",
    "inline-grid",
    "hidden",
    "contents",
    "table",
    "flow-root",
    "relative",
    "absolute",
    "fixed",
    "sticky",
    "static",
    "container",
    "visible",
    "invisible",
    "isolate",
];

/// A class that applies at a width: its width, its place among Tailwind's padding utilities, where it
/// was written and what it means.
type Found = (f64, u8, usize, Vec<(String, String)>);

impl Utilities {
    pub(crate) fn new(
        sheet: &Sheet,
        tokens: BTreeSet<String>,
        fonts: BTreeSet<String>,
        breakpoints: Vec<(String, f64)>,
        input: bool,
    ) -> Utilities {
        let in_sheet = sheet.rules.iter().flat_map(|r| r.selectors.iter()).flat_map(|s| s.classes.iter().cloned()).collect();
        Utilities { breakpoints, tokens, fonts, in_sheet, input }
    }

    pub(crate) fn classify(&self, class: &str) -> Class {
        if self.in_sheet.contains(class) {
            return Class::Other;
        }
        let Some((variant, base)) = split_variant(class) else { return Class::Unknown("more than one variant isn't read") };
        let width = match variant {
            None => 0.0,
            Some(v) => match variant_width(v, &self.breakpoints) {
                Some(w) => w,
                None => return Class::Unknown("this variant isn't a width WebCraft reads"),
            },
        };
        let is_token = |id: &str| self.tokens.contains(id);
        let is_font = |id: &str| self.fonts.contains(id);
        if let Some(found) = declarations(base, &is_token, &is_font) {
            return Class::Known(width, found);
        }
        let looks = variant.is_some() || self.input || WORDS.contains(&base) || FAMILIES.iter().any(|f| base.starts_with(f));
        if looks { Class::Unknown("WebCraft has no setting that means the same") } else { Class::Other }
    }

    /// Whether `class` is Tailwind's (read or not), so it is not a name for the element.
    pub(crate) fn is_utility(&self, class: &str) -> bool {
        !matches!(self.classify(class), Class::Other)
    }

    /// The widths the classes of `tree` name with variants, for the page's breakpoints.
    pub(crate) fn widths_in(&self, tree: &Tree) -> Vec<f64> {
        let mut widths = Vec::new();
        let mut stack: Vec<&[Node]> = vec![&tree.children];
        while let Some(list) = stack.pop() {
            for node in list {
                if let Node::Element(el) = node {
                    for class in classes(el.attr("class").unwrap_or_default()) {
                        if let Class::Known(w, _) = self.classify(class)
                            && w > 0.0
                        {
                            widths.push(w);
                        }
                    }
                    stack.push(&el.children);
                }
            }
        }
        widths
    }

    /// The declarations of the classes in `attr` at `width`, in the order they take effect, and the
    /// classes that looked like utilities and were not read, with why.
    pub(crate) fn at(&self, attr: &str, width: f64) -> Vec<Decl> {
        let mut found: Vec<Found> = Vec::new();
        for (order, class) in classes(attr).enumerate() {
            if let Class::Known(w, decls) = self.classify(class)
                && w <= width
            {
                // Tailwind writes `p-` before `px-`/`py-` before `pt-`…, whatever the class order.
                let rank = match class.split_once(':').map_or(class, |(_, b)| b) {
                    c if c.starts_with("px-") || c.starts_with("py-") => 1,
                    c if ["pt-", "pr-", "pb-", "pl-"].iter().any(|p| c.starts_with(p)) => 2,
                    _ => 0,
                };
                found.push((w, rank, order, decls));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut merged: Vec<(String, String)> = Vec::new();
        for (_, _, _, decls) in found {
            for (name, value) in decls {
                match merged.iter_mut().find(|(n, _)| *n == name) {
                    Some(slot) => slot.1 = value,
                    None => merged.push((name, value)),
                }
            }
        }
        fold(merged)
            .into_iter()
            .map(|(name, value)| {
                // A colour or a font of the site is the stylesheet's own marker, as `var(--id)` is in the cascade.
                let mark = if name == "font-family" { FONT_MARK } else { TOKEN_MARK };
                let value = match value.strip_prefix("var(--").and_then(|r| r.strip_suffix(')')) {
                    Some(id) => format!("{mark}{id})"),
                    None => value,
                };
                Decl { name, value, important: false }
            })
            .collect()
    }

    /// The classes of `attr` that look like utilities and were not read, with why.
    pub(crate) fn unknown<'a>(&self, attr: &'a str) -> Vec<(&'a str, &'static str)> {
        classes(attr)
            .filter_map(|class| match self.classify(class) {
                Class::Unknown(why) => Some((class, why)),
                _ => None,
            })
            .collect()
    }
}

/// `declared` after `utilities`, where a property the stylesheet sets replaces the utility's.
pub(crate) fn merge<'a>(utilities: Vec<Decl>, declared: &'a [Decl]) -> Cow<'a, [Decl]> {
    if utilities.is_empty() {
        return Cow::Borrowed(declared);
    }
    let mut out: Vec<Decl> = utilities.into_iter().filter(|u| !declared.iter().any(|d| d.name == u.name)).collect();
    out.extend(declared.iter().cloned());
    Cow::Owned(out)
}
