//! Tailwind's utility classes instead of WebCraft's semantic classes and stylesheet
//! (`docs/design.md` §11.3, WC-12d).
//!
//! **One table, both ways.** A declaration WebCraft writes (`display: flex`, `gap: 16px`) is one or
//! more utility classes ([`utilities`]); a utility class is the declarations it means
//! ([`declarations`]). Both directions are in this file, side by side, so a row cannot be changed in
//! one and forgotten in the other; `tests/tailwind.rs` checks that every form export writes comes back
//! unchanged. The importer (`webcraft-import`) reads classes through [`declarations`] too.
//!
//! The rules the table follows (Tailwind 4, checked against its documentation and by building):
//!
//! - **Exact utilities** where Tailwind has one that means the same: `flex`, `flex-col`, `flex-wrap`,
//!   `justify-between`, `items-center`, `grid`, `grid-cols-N` (only for N columns of `minmax(0, 1fr)`,
//!   what it means), `w-full`, `max-w-none`, `flex-initial`. `flex-1` is *not* `flex: 1 1 0`
//!   (it is `1 1 0%`, which differs when the container's size is not known), so that is `flex-[1_1_0]`.
//! - **The spacing scale** (`--spacing: 0.25rem`, so a step is 4px at the default text size) for gaps
//!   and padding, when the value is a whole number of steps: `gap-4`, `px-8`, `p-0`. Any other value
//!   is an arbitrary one: `gap-[13px]`, `pt-[1px]`. A width or a height is not spacing and stays
//!   arbitrary (`w-[300px]`, `max-w-[640px]`).
//! - **Arbitrary values** for the rest: `grid-cols-[200px_minmax(0,1fr)]`, `flex-[0_1_100px]`,
//!   `text-[1.5rem]` (never a named size such as `text-lg`, which also sets the line height).
//!   Where Tailwind has no utility for a value that WebCraft writes (`align-items: normal`,
//!   `display: revert`) the class is an arbitrary property: `[align-items:normal]`.
//! - **Colours** from `@theme` (`--color-<id>`): `bg-brand`, `text-brand`; a hex is `bg-[#1d2a3a]`. A
//!   colour whose name Tailwind also uses for something else (`text-lg` is a size) is written
//!   `text-(color:--color-lg)`, which only means a colour.
//! - **Breakpoints** are variants named by the site's breakpoint ids (`wide:flex-row`, with
//!   `--breakpoint-wide: 768px` in `@theme`). An id Tailwind already uses for another variant, or one
//!   that is not a name, is written `min-[768px]:` instead.
//!
//! A declaration with no utility at all is written as an arbitrary property and *reported* in
//! [`Unmapped`]: never dropped, never silent.
//!
//! Spacing steps are `rem` in Tailwind and `px` in the plain export, so they are equal at the browser's
//! default text size (16px) and differ when a person sets another: that is what Tailwind's scale is, and
//! the real-build test names it.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::ir::{ClassRules, ElementIr, Node, SiteIr};
use crate::targets::quoted;
use crate::{ExportError, base_rules, fmt_num, read_px, stem_of};

/// How the classes of the exported elements are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Styles {
    /// WebCraft's semantic classes and one stylesheet.
    #[default]
    Plain,
    /// Tailwind's utility classes, and the stylesheet as Tailwind's input.
    Tailwind,
}

impl Styles {
    pub const ALL: [Styles; 2] = [Styles::Plain, Styles::Tailwind];

    /// The name the command line takes.
    pub fn id(self) -> &'static str {
        match self {
            Styles::Plain => "plain",
            Styles::Tailwind => "tailwind",
        }
    }

    /// The styles an id names (ignoring case), if any.
    pub fn parse(id: &str) -> Option<Styles> {
        Styles::ALL.into_iter().find(|s| s.id().eq_ignore_ascii_case(id.trim()))
    }
}

/// The major versions the projects name, as on npm when this was written (2026-11-20: 4.3.5).
pub const TAILWIND_RANGE: &str = "^4.3.0";

/// A declaration the table has no utility for, written as an arbitrary property (or, when even that
/// cannot hold it, not written): what export tells the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmapped {
    /// The page of the first element with the class; empty when it is in a shared part.
    pub page: String,
    /// The element's path.
    pub path: Vec<usize>,
    pub property: String,
    pub value: String,
    /// Whether it was written as an arbitrary property.
    pub written: bool,
}

impl std::fmt::Display for Unmapped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let how = if self.written { "written as an arbitrary property" } else { "not written" };
        write!(f, "`{}: {}` has no Tailwind utility ({how})", self.property, self.value)
    }
}

// ---------------------------------------------------------------------------------------------
// Out: a declaration to utilities.

/// The utility classes (without a variant) for one declaration of the table: `None` when the table
/// has no row for it. A padding gives one to four.
pub fn utilities(property: &str, value: &str) -> Option<Vec<String>> {
    let one = |c: &str| Some(vec![c.to_owned()]);
    match (property, value) {
        ("display", "flex") => one("flex"),
        ("display", "grid") => one("grid"),
        ("display", "block") => one("block"),
        ("display", "revert") => one("[display:revert]"),
        ("flex-direction", "column") => one("flex-col"),
        ("flex-direction", "row") => one("flex-row"),
        ("flex-wrap", "wrap") => one("flex-wrap"),
        ("flex-wrap", "nowrap") => one("flex-nowrap"),
        ("justify-content", v) => one(&format!("justify-{}", main_word(v)?)),
        ("align-items", "normal") => one("[align-items:normal]"),
        ("align-items", v) => one(&format!("items-{}", cross_word(v)?)),
        ("gap", "normal") => one("gap-[normal]"),
        ("gap", v) => one(&format!("gap-{}", spacing(read_px(v).ok()?))),
        ("padding", v) => padding_utilities(v),
        ("grid-template-columns", "none") => one("grid-cols-none"),
        ("grid-template-columns", v) => columns_class(v).and_then(|c| one(&c)),
        ("width", v) => size_class("w", v),
        ("height", v) => size_class("h", v),
        ("max-width", v) => max_class("max-w", v),
        ("max-height", v) => max_class("max-h", v),
        ("flex", "0 1 auto") => one("flex-initial"),
        ("flex", "1 1 0") => one("flex-[1_1_0]"),
        ("flex", v) => {
            // What export writes for a size with a basis: `0 1 Npx`.
            let basis = v.strip_prefix("0 1 ")?;
            read_px(basis).ok()?;
            one(&format!("flex-[0_1_{basis}]"))
        }
        ("background-color", v) => colour_class("bg", v),
        ("color", v) => colour_class("text", v),
        ("font-size", v) => {
            v.strip_suffix("rem").filter(|n| is_number(n))?;
            one(&format!("text-[{v}]"))
        }
        ("font-family", v) => {
            let id = v.strip_prefix("var(--").and_then(|r| r.strip_suffix(')')).filter(|id| valid_id(id))?;
            one(&if font_ambiguous(id) { format!("font-(family-name:--font-{id})") } else { format!("font-{id}") })
        }
        ("font-weight", v) => {
            let weight: u16 = v.parse().ok().filter(|w: &u16| (1..=1000).contains(w) && w.to_string() == v)?;
            one(&match weight_word(weight) {
                Some(word) => format!("font-{word}"),
                None => format!("font-[{weight}]"),
            })
        }
        // Always arbitrary: a named `leading-*` of Tailwind 4 is a multiple of the spacing step, not of the font size.
        ("line-height", v) if is_number(v) => one(&format!("leading-[{v}]")),
        ("letter-spacing", v) => {
            let n = v.strip_suffix("em")?;
            is_number(n.strip_prefix('-').unwrap_or(n)).then(|| vec![format!("tracking-[{v}]")])
        }
        ("text-transform", "uppercase") => one("uppercase"),
        ("text-transform", "lowercase") => one("lowercase"),
        ("text-transform", "capitalize") => one("capitalize"),
        ("text-transform", "none") => one("normal-case"),
        ("text-align", "start") => one("text-start"),
        ("text-align", "center") => one("text-center"),
        ("text-align", "end") => one("text-end"),
        _ => None,
    }
}

/// Tailwind's names for the weights 100, 200, … 900.
const WEIGHT_WORDS: [&str; 9] = ["thin", "extralight", "light", "normal", "medium", "semibold", "bold", "extrabold", "black"];

/// The Tailwind word of a weight (`font-bold` is 700), when it is a hundred from 100 to 900.
fn weight_word(weight: u16) -> Option<&'static str> {
    if !weight.is_multiple_of(100) {
        return None;
    }
    WEIGHT_WORDS.get(usize::from(weight / 100).checked_sub(1)?).copied()
}

/// A font id as it can follow `--font-` and `font-`: what the model's names are made of.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether Tailwind reads `font-<id>` as something other than a family: a weight (`font-bold`), a number,
/// or one of the other `font-*` families of utilities (`font-stretch-…`). A font with such an id is written
/// `font-(family-name:--font-<id>)`, which only means a family, as [`ambiguous`] does for colours.
fn font_ambiguous(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_digit())
        || WEIGHT_WORDS.contains(&id)
        || ["weight-", "stretch-", "features-", "variation-", "variant-", "size-", "smoothing-"].iter().any(|p| id.starts_with(p))
        || ["stretch", "features", "variation", "variant", "smoothing"].contains(&id)
}

/// The Tailwind word of a `justify-content` value.
fn main_word(v: &str) -> Option<&'static str> {
    Some(match v {
        "flex-start" => "start",
        "center" => "center",
        "flex-end" => "end",
        "space-between" => "between",
        "stretch" => "stretch",
        "normal" => "normal",
        _ => return None,
    })
}

/// The Tailwind word of an `align-items` value (`normal` has none).
fn cross_word(v: &str) -> Option<&'static str> {
    Some(match v {
        "flex-start" => "start",
        "center" => "center",
        "flex-end" => "end",
        "stretch" => "stretch",
        _ => return None,
    })
}

/// A number: digits and at most one `.`.
fn is_number(s: &str) -> bool {
    let dots = s.bytes().filter(|b| *b == b'.').count();
    let digits = s.bytes().filter(u8::is_ascii_digit).count();
    digits > 0 && dots <= 1 && digits.saturating_add(dots) == s.len()
}

/// The most steps of the spacing scale written as a step; more is an arbitrary value.
const MAX_STEPS: f64 = 1_000_000.0;

/// What follows `gap-` or `p-` for `px` pixels: the number of steps of the scale when `px` is a whole
/// number of them, else an arbitrary value.
fn spacing(px: f64) -> String {
    let steps = px / 4.0;
    if px >= 0.0 && steps.fract() == 0.0 && steps <= MAX_STEPS { fmt_num(steps) } else { format!("[{}px]", fmt_num(px)) }
}

/// The pixels a `gap-`/`p-` suffix means: a number of steps (a multiple of a quarter step, as Tailwind
/// reads them) or an arbitrary `[Npx]`.
fn read_spacing(s: &str) -> Option<f64> {
    if let Some(inner) = s.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        return inner.strip_suffix("px").filter(|n| is_number(n)).and_then(|n| n.parse().ok());
    }
    if !is_number(s) {
        return None;
    }
    let steps: f64 = s.parse().ok()?;
    let px = steps * 4.0;
    (px.is_finite() && steps <= MAX_STEPS && (px * 4.0).fract() == 0.0).then_some(px)
}

/// A padding value's four sides, top, right, bottom, left.
fn read_padding_sides(v: &str) -> Option<[f64; 4]> {
    let parts: Vec<&str> = v.split_ascii_whitespace().collect();
    let mut n = [0.0; 4];
    for (slot, p) in n.iter_mut().zip(&parts) {
        *slot = read_px(p).ok()?;
    }
    match parts.len() {
        1 => Some([n[0]; 4]),
        2 => Some([n[0], n[1], n[0], n[1]]),
        3 => Some([n[0], n[1], n[2], n[1]]),
        4 => Some(n),
        _ => None,
    }
}

/// The padding shorthand for four sides: the shortest form, as `padding_decl` writes it.
pub fn padding_value(p: [f64; 4]) -> String {
    let [t, r, b, l] = p;
    let px = |v: f64| if v == 0.0 { "0".to_owned() } else { format!("{}px", fmt_num(v)) };
    if t == b && r == l && t == r {
        px(t)
    } else if t == b && r == l {
        format!("{} {}", px(t), px(r))
    } else {
        format!("{} {} {} {}", px(t), px(r), px(b), px(l))
    }
}

fn padding_utilities(v: &str) -> Option<Vec<String>> {
    let [t, r, b, l] = read_padding_sides(v)?;
    Some(if t == b && r == l && t == r {
        vec![format!("p-{}", spacing(t))]
    } else if t == b && r == l {
        vec![format!("py-{}", spacing(t)), format!("px-{}", spacing(r))]
    } else {
        vec![format!("pt-{}", spacing(t)), format!("pr-{}", spacing(r)), format!("pb-{}", spacing(b)), format!("pl-{}", spacing(l))]
    })
}

/// The most columns `grid-cols-N` is written for and read for.
const MAX_COLUMNS: usize = 100;

fn columns_class(v: &str) -> Option<String> {
    let tracks: Vec<&str> = split_tracks(v);
    if tracks.is_empty() || !tracks.iter().all(|t| track_ok(t)) {
        return None;
    }
    if tracks.len() <= MAX_COLUMNS && tracks.iter().all(|t| *t == "minmax(0, 1fr)") {
        return Some(format!("grid-cols-{}", tracks.len()));
    }
    Some(format!("grid-cols-[{}]", v.replace(", ", ",").replace(' ', "_")))
}

/// A column the importer reads: `Npx`, `auto`, `Nfr` or `minmax(0, Nfr)`.
fn track_ok(t: &str) -> bool {
    let fr = |s: &str| s.strip_suffix("fr").is_some_and(is_number);
    if let Some(inner) = t.strip_prefix("minmax(").and_then(|r| r.strip_suffix(')')) {
        return inner.split_once(", ").is_some_and(|(lo, hi)| lo == "0" && fr(hi));
    }
    t == "auto" || fr(t) || read_px(t).is_ok()
}

/// `value` split at the spaces outside parentheses.
fn split_tracks(value: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0usize, None);
    for (i, c) in value.char_indices() {
        match c {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if c.is_whitespace() && depth == 0 {
            if let Some(s) = start.take() {
                parts.push(value.get(s..i).unwrap_or_default());
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        parts.push(value.get(s..).unwrap_or_default());
    }
    parts
}

fn size_class(prefix: &str, v: &str) -> Option<Vec<String>> {
    let class = match v {
        "100%" => format!("{prefix}-full"),
        "auto" => format!("{prefix}-auto"),
        _ => {
            read_px(v).ok()?;
            format!("{prefix}-[{v}]")
        }
    };
    Some(vec![class])
}

fn max_class(prefix: &str, v: &str) -> Option<Vec<String>> {
    if v == "none" {
        return Some(vec![format!("{prefix}-none")]);
    }
    read_px(v).ok()?;
    Some(vec![format!("{prefix}-[{v}]")])
}

/// Names Tailwind gives a meaning to after `bg-` or `text-` besides a colour (a size, an alignment, a
/// position, a gradient direction…): a colour of the site with one of these ids is written in the form
/// that can only mean a colour.
fn ambiguous(id: &str) -> bool {
    const NAMES: &[&str] = &[
        "inherit",
        "current",
        "transparent",
        "auto",
        "none",
        "cover",
        "contain",
        "fixed",
        "local",
        "scroll",
        "left",
        "right",
        "top",
        "bottom",
        "center",
        "start",
        "end",
        "justify",
        "wrap",
        "nowrap",
        "balance",
        "pretty",
        "ellipsis",
        "clip",
        "base",
        "xs",
        "sm",
        "md",
        "lg",
        "xl",
        "repeat",
        "round",
        "space",
        "size",
        "origin",
        "position",
        "gradient",
        "opacity",
        "shadow",
        "indent",
        "underline",
        "overline",
        "line",
        "through",
        "decoration",
        "wavy",
        "dotted",
        "dashed",
        "double",
        "solid",
        "normal",
        "initial",
        "revert",
        "unset",
        "black",
        "white",
    ];
    const PREFIXES: &[&str] = &[
        "linear-",
        "radial-",
        "conic-",
        "clip-",
        "origin-",
        "blend-",
        "repeat-",
        "no-",
        "position-",
        "size-",
        "left-",
        "right-",
        "top-",
        "bottom-",
        "from-",
        "via-",
        "to-",
        "decoration-",
        "wrap-",
        "shadow-",
        "indent-",
        "opacity-",
        "bg-",
        "text-",
        "line-",
        "center-",
    ];
    id.starts_with(|c: char| c.is_ascii_digit()) || NAMES.contains(&id) || PREFIXES.iter().any(|p| id.starts_with(p))
}

fn colour_class(prefix: &str, v: &str) -> Option<Vec<String>> {
    if let Some(id) = v.strip_prefix("var(--").and_then(|r| r.strip_suffix(')')) {
        return Some(vec![if ambiguous(id) { format!("{prefix}-(color:--color-{id})") } else { format!("{prefix}-{id}") }]);
    }
    is_hex(v).then(|| vec![format!("{prefix}-[{v}]")])
}

/// `#` and six or eight hex digits.
fn is_hex(v: &str) -> bool {
    v.strip_prefix('#').is_some_and(|h| matches!(h.len(), 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// An arbitrary property for a declaration the table has no row for, when it can be written as one.
fn arbitrary_property(property: &str, value: &str) -> Option<String> {
    let name_ok = !property.is_empty() && property.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
    let value_ok = !value.is_empty()
        && value.bytes().all(|b| (b.is_ascii_graphic() || b == b' ') && !matches!(b, b'_' | b'[' | b']' | b'"' | b'\'' | b'\\' | b'{' | b'}'));
    (name_ok && value_ok).then(|| format!("[{property}:{}]", value.replace(' ', "_")))
}

// ---------------------------------------------------------------------------------------------
// In: a utility class to declarations.

/// A class split into its variant and the utility: `wide:flex-row` is `(Some("wide"), "flex-row")`.
/// `None` for a class with more than one variant, which the table does not read.
pub fn split_variant(class: &str) -> Option<(Option<&str>, &str)> {
    let mut depth = 0usize;
    let mut colon = None;
    for (i, c) in class.char_indices() {
        match c {
            '[' | '(' => depth = depth.saturating_add(1),
            ']' | ')' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => {
                if colon.is_some() {
                    return None;
                }
                colon = Some(i);
            }
            _ => {}
        }
    }
    match colon {
        None => Some((None, class)),
        Some(i) => Some((class.get(..i), class.get(i.saturating_add(1)..)?)),
    }
}

/// Tailwind's default breakpoints, in px (their rem at 16px).
pub const DEFAULT_BREAKPOINTS: [(&str, f64); 5] = [("sm", 640.0), ("md", 768.0), ("lg", 1024.0), ("xl", 1280.0), ("2xl", 1536.0)];

/// The width in px a variant means: a breakpoint of the site's `@theme` (`custom`), one of Tailwind's
/// defaults, or `min-[Npx]`. `None` for any other variant.
pub fn variant_width(variant: &str, custom: &[(String, f64)]) -> Option<f64> {
    if let Some((_, w)) = custom.iter().find(|(id, _)| id == variant) {
        return Some(*w);
    }
    if let Some((_, w)) = DEFAULT_BREAKPOINTS.iter().find(|(id, _)| *id == variant) {
        return Some(*w);
    }
    let px = variant.strip_prefix("min-[")?.strip_suffix("px]")?;
    if is_number(px) { px.parse().ok().filter(|w: &f64| w.is_finite() && *w > 0.0) } else { None }
}

/// The declarations a utility class (without its variant) means, as `(property, value)` in WebCraft's
/// forms: the inverse of [`utilities`]. A padding is in its sides (`padding-top`, …; [`fold`] joins
/// them). `is_token` says whether a colour id is one of the site's. `None` when the table does not
/// know the class.
pub fn declarations(class: &str, is_token: &dyn Fn(&str) -> bool, is_font: &dyn Fn(&str) -> bool) -> Option<Vec<(String, String)>> {
    let one = |p: &str, v: &str| Some(vec![(p.to_owned(), v.to_owned())]);
    match class {
        "flex" => return one("display", "flex"),
        "grid" => return one("display", "grid"),
        "block" => return one("display", "block"),
        "flex-col" => return one("flex-direction", "column"),
        "flex-row" => return one("flex-direction", "row"),
        "flex-wrap" => return one("flex-wrap", "wrap"),
        "flex-nowrap" => return one("flex-wrap", "nowrap"),
        "flex-initial" => return one("flex", "0 1 auto"),
        "w-full" => return one("width", "100%"),
        "w-auto" => return one("width", "auto"),
        "h-full" => return one("height", "100%"),
        "h-auto" => return one("height", "auto"),
        "max-w-none" => return one("max-width", "none"),
        "max-h-none" => return one("max-height", "none"),
        "grid-cols-none" => return one("grid-template-columns", "none"),
        "uppercase" => return one("text-transform", "uppercase"),
        "lowercase" => return one("text-transform", "lowercase"),
        "capitalize" => return one("text-transform", "capitalize"),
        "normal-case" => return one("text-transform", "none"),
        "text-start" => return one("text-align", "start"),
        "text-center" => return one("text-align", "center"),
        "text-end" => return one("text-align", "end"),
        // The sides by name are what the importer reads as the start and the end of a language read from the left.
        "text-left" => return one("text-align", "left"),
        "text-right" => return one("text-align", "right"),
        _ => {}
    }
    if let Some(inner) = class.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        // An arbitrary property: its name and value as written. The importer reports a property it
        // does not read.
        let (property, value) = inner.split_once(':')?;
        let name_ok = !property.is_empty() && property.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
        return (name_ok && !value.is_empty()).then(|| vec![(property.to_owned(), value.replace('_', " "))]);
    }
    if let Some(word) = class.strip_prefix("justify-") {
        let v = match word {
            "start" => "flex-start",
            "center" => "center",
            "end" => "flex-end",
            "between" => "space-between",
            "stretch" => "stretch",
            "normal" => "normal",
            _ => return None,
        };
        return one("justify-content", v);
    }
    if let Some(word) = class.strip_prefix("items-") {
        let v = match word {
            "start" => "flex-start",
            "center" => "center",
            "end" => "flex-end",
            "stretch" => "stretch",
            _ => return None,
        };
        return one("align-items", v);
    }
    if let Some(rest) = class.strip_prefix("gap-") {
        if rest == "[normal]" {
            return one("gap", "normal");
        }
        return one("gap", &format!("{}px", fmt_num(read_spacing(rest)?)));
    }
    for (prefix, sides) in [
        ("p-", &["padding-top", "padding-right", "padding-bottom", "padding-left"][..]),
        ("px-", &["padding-right", "padding-left"][..]),
        ("py-", &["padding-top", "padding-bottom"][..]),
        ("pt-", &["padding-top"][..]),
        ("pr-", &["padding-right"][..]),
        ("pb-", &["padding-bottom"][..]),
        ("pl-", &["padding-left"][..]),
    ] {
        if let Some(rest) = class.strip_prefix(prefix) {
            let px = read_spacing(rest)?;
            let value = if px == 0.0 { "0".to_owned() } else { format!("{}px", fmt_num(px)) };
            return Some(sides.iter().map(|side| ((*side).to_owned(), value.clone())).collect());
        }
    }
    for (prefix, property) in [("w-", "width"), ("h-", "height"), ("max-w-", "max-width"), ("max-h-", "max-height")] {
        if let Some(inner) = class.strip_prefix(prefix).and_then(|r| r.strip_prefix('[')).and_then(|r| r.strip_suffix(']')) {
            read_px(inner).ok()?;
            return one(property, inner);
        }
    }
    if let Some(rest) = class.strip_prefix("font-") {
        if let Some(position) = WEIGHT_WORDS.iter().position(|w| *w == rest) {
            return one("font-weight", &position.saturating_add(1).saturating_mul(100).to_string());
        }
        if let Some(inner) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            let weight: u16 = inner.parse().ok().filter(|w: &u16| (1..=1000).contains(w) && w.to_string() == inner)?;
            return one("font-weight", &weight.to_string());
        }
        let id = rest.strip_prefix("(family-name:--font-").and_then(|r| r.strip_suffix(')')).or_else(|| (!font_ambiguous(rest)).then_some(rest))?;
        return (valid_id(id) && is_font(id)).then(|| vec![("font-family".to_owned(), format!("var(--{id})"))]);
    }
    if let Some(inner) = class.strip_prefix("leading-[").and_then(|r| r.strip_suffix(']')) {
        return is_number(inner).then(|| vec![("line-height".to_owned(), inner.to_owned())]);
    }
    if let Some(inner) = class.strip_prefix("tracking-[").and_then(|r| r.strip_suffix(']')) {
        let n = inner.strip_suffix("em")?;
        return is_number(n.strip_prefix('-').unwrap_or(n)).then(|| vec![("letter-spacing".to_owned(), inner.to_owned())]);
    }
    if let Some(rest) = class.strip_prefix("grid-cols-") {
        if let Some(inner) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            let value = inner.replace('_', " ").replace(',', ", ");
            return split_tracks(&value).iter().all(|t| track_ok(t)).then(|| vec![("grid-template-columns".to_owned(), value)]);
        }
        if rest.bytes().all(|b| b.is_ascii_digit()) && !rest.is_empty() {
            let n: usize = rest.parse().ok().filter(|n| (1..=MAX_COLUMNS).contains(n))?;
            return one("grid-template-columns", &vec!["minmax(0, 1fr)"; n].join(" "));
        }
        return None;
    }
    if let Some(inner) = class.strip_prefix("flex-[").and_then(|r| r.strip_suffix(']')) {
        return one("flex", &inner.replace('_', " "));
    }
    for (prefix, property) in [("bg-", "background-color"), ("text-", "color")] {
        let Some(rest) = class.strip_prefix(prefix) else { continue };
        if let Some(inner) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            if is_hex(inner) {
                return one(property, inner);
            }
            if prefix == "text-" && inner.strip_suffix("rem").is_some_and(is_number) {
                return one("font-size", inner);
            }
            return None;
        }
        if let Some(id) = rest.strip_prefix("(color:--color-").and_then(|r| r.strip_suffix(')')) {
            return is_token(id).then(|| vec![(property.to_owned(), format!("var(--{id})"))]);
        }
        return (!ambiguous(rest) && is_token(rest)).then(|| vec![(property.to_owned(), format!("var(--{rest})"))]);
    }
    None
}

/// `declarations` with the padding sides joined into one `padding` (the place of the first side), as
/// export writes it. Sides nothing set are 0.
pub fn fold(declarations: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut sides = [0.0; 4];
    let mut at: Option<usize> = None;
    let mut out: Vec<(String, String)> = Vec::with_capacity(declarations.len());
    for (property, value) in declarations {
        let index = ["padding-top", "padding-right", "padding-bottom", "padding-left"].iter().position(|s| *s == property);
        match index {
            Some(i) => {
                if let Some(slot) = sides.get_mut(i) {
                    *slot = read_px(&value).unwrap_or(0.0);
                }
                if at.is_none() {
                    at = Some(out.len());
                    out.push(("padding".to_owned(), String::new()));
                }
            }
            None => out.push((property, value)),
        }
    }
    if let Some(slot) = at.and_then(|i| out.get_mut(i)) {
        slot.1 = padding_value(sides);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Breakpoints as variants.

/// Names of Tailwind's own variants, and the starts of the families of them: a breakpoint with one of
/// these as its id would be a second meaning of a word, so it is written `min-[…px]:` instead.
fn reserved_variant(id: &str) -> bool {
    const NAMES: &[&str] = &[
        "hover",
        "focus",
        "active",
        "visited",
        "disabled",
        "enabled",
        "checked",
        "first",
        "last",
        "only",
        "odd",
        "even",
        "empty",
        "open",
        "dark",
        "print",
        "portrait",
        "landscape",
        "rtl",
        "ltr",
        "motion-safe",
        "motion-reduce",
        "contrast-more",
        "contrast-less",
        "forced-colors",
        "inert",
        "starting",
        "required",
        "optional",
        "valid",
        "invalid",
        "placeholder",
        "file",
        "selection",
        "marker",
        "backdrop",
        "before",
        "after",
        "first-line",
        "first-letter",
        "group",
        "peer",
        "container",
        "min",
        "max",
        "has",
        "aria",
        "data",
        "supports",
        "not",
        "in",
        "nth",
        "default",
        "indeterminate",
        "target",
        "autofill",
        "focus-within",
        "focus-visible",
        "read-only",
        "details-content",
        "user-valid",
        "user-invalid",
        "popover-open",
        "pointer-fine",
        "pointer-coarse",
        "any-pointer-fine",
        "any-pointer-coarse",
        "noscript",
        "inverted-colors",
        "pointer-none",
        "any-pointer-none",
        "hover-none",
        "any-hover",
        "any-hover-none",
        "nth-last",
        "of-type",
        "dir",
    ];
    const PREFIXES: &[&str] = &[
        "min-",
        "max-",
        "group-",
        "peer-",
        "has-",
        "aria-",
        "data-",
        "supports-",
        "not-",
        "in-",
        "nth-",
        "first-",
        "last-",
        "only-",
        "container-",
        "focus-",
        "hover-",
        "any-",
        "pointer-",
        "inert-",
        "dir-",
    ];
    NAMES.contains(&id) || PREFIXES.iter().any(|p| id.starts_with(p))
}

/// Whether a breakpoint's id can be a variant name, `wide:`.
fn variant_name_ok(id: &str) -> bool {
    !id.is_empty() && id.split('-').all(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())) && !reserved_variant(id)
}

/// What stands before the `:` for a breakpoint.
fn variant_for(id: &str, width: f64) -> String {
    if variant_name_ok(id) { id.to_owned() } else { format!("min-[{}px]", fmt_num(width)) }
}

// ---------------------------------------------------------------------------------------------
// The pass over the IR.

/// What a class becomes: its utilities in order, and what the table could not give a utility.
struct Classed {
    classes: Vec<String>,
    unmapped: Vec<(String, String, bool)>,
}

fn classed(rules: &ClassRules, widths: &BTreeMap<&str, f64>) -> Classed {
    let mut out = Classed { classes: Vec::new(), unmapped: Vec::new() };
    let mut add = |variant: Option<&str>, property: &str, value: &str| {
        let found = utilities(property, value);
        let (list, mapped) = match found {
            Some(list) => (list, true),
            None => match arbitrary_property(property, value) {
                Some(class) => (vec![class], false),
                None => {
                    out.unmapped.push((property.to_owned(), value.to_owned(), false));
                    return;
                }
            },
        };
        if !mapped {
            out.unmapped.push((property.to_owned(), value.to_owned(), true));
        }
        for class in list {
            let class = match variant {
                Some(v) => format!("{v}:{class}"),
                None => class,
            };
            if !out.classes.contains(&class) {
                out.classes.push(class);
            }
        }
    };
    for (property, value) in &rules.base {
        add(None, property, value);
    }
    for (id, declarations) in &rules.at {
        let variant = variant_for(id, widths.get(id.as_str()).copied().unwrap_or(0.0));
        for (property, value) in declarations {
            add(Some(&variant), property, value);
        }
    }
    out
}

/// `ir` with each element's class replaced by the utilities its rules come to, the stylesheet replaced
/// by Tailwind's input ([`input_css`]) and [`SiteIr::styles`] set. Nothing else changes. What the table
/// could not give a utility is in the second part.
pub fn restyle(ir: &SiteIr) -> Result<(SiteIr, Vec<Unmapped>), ExportError> {
    let widths: BTreeMap<&str, f64> = ir.theming.breakpoints.iter().map(|(id, w)| (id.as_str(), *w)).collect();
    let mut done: BTreeMap<String, Classed> = BTreeMap::new();
    for (class, rules) in &ir.rules {
        done.insert(class.clone(), classed(rules, &widths));
    }
    let mut out = ir.clone();
    let mut unmapped = Vec::new();
    let mut reported: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for page in &mut out.pages {
        for node in &mut page.body {
            restyle_node(node, &done, &page.slug, &mut reported, &mut unmapped);
        }
    }
    for part in &mut out.parts {
        restyle_node(&mut part.node, &done, "", &mut reported, &mut unmapped);
    }
    out.stylesheet = input_css(ir);
    if !ir.style_island.is_empty() {
        if !out.stylesheet.ends_with('\n') {
            out.stylesheet.push('\n');
        }
        out.stylesheet.push_str(&ir.style_island);
        if !out.stylesheet.ends_with('\n') {
            out.stylesheet.push('\n');
        }
    }
    out.styles = Styles::Tailwind;
    Ok((out, unmapped))
}

fn restyle_node(
    node: &mut Node,
    done: &BTreeMap<String, Classed>,
    page: &str,
    reported: &mut std::collections::BTreeSet<String>,
    out: &mut Vec<Unmapped>,
) {
    let Node::Element(el) = node else { return };
    restyle_element(el, done, page, reported, out);
}

fn restyle_element(
    el: &mut ElementIr,
    done: &BTreeMap<String, Classed>,
    page: &str,
    reported: &mut std::collections::BTreeSet<String>,
    out: &mut Vec<Unmapped>,
) {
    if let Some((name, value)) = el.attrs.first_mut()
        && name == "class"
        && let Some(classed) = done.get(value.as_str())
    {
        if reported.insert(value.clone()) {
            for (property, v, written) in &classed.unmapped {
                out.push(Unmapped { page: page.to_owned(), path: el.path.clone(), property: property.clone(), value: v.clone(), written: *written });
            }
        }
        if classed.classes.is_empty() {
            el.attrs.remove(0);
        } else {
            *value = classed.classes.join(" ");
        }
    }
    for child in &mut el.children {
        restyle_node(child, done, page, reported, out);
    }
}

// ---------------------------------------------------------------------------------------------
// The input stylesheet and the project files.

/// The name of the input stylesheet of a target that builds it with the command line.
pub const INPUT: &str = "tailwind.css";

/// A colour value as the input stylesheet writes it: `var(--id)` is `var(--color-id)`.
fn theme_value(v: &str) -> String {
    match v.strip_prefix("var(--") {
        Some(rest) => format!("var(--color-{rest}"),
        None => v.to_owned(),
    }
}

/// What preflight takes from the plain export and this puts back, so headings, lists, links, images,
/// tables and buttons look as they do there: the browser's own styles for them. It is `revert-layer`
/// (back to what the layers before this one say, which is the browser's), not `revert`: Chromium gives a
/// table cell's padding `0` for `revert` and its own `1px` for `revert-layer`, found by comparing.
pub fn restore_rules() -> String {
    "\nh1, h2, h3, h4, h5, h6 {\n  font-weight: revert-layer;\n}\n\
\na {\n  text-decoration: revert-layer;\n}\n\
\nul, ol {\n  list-style: revert-layer;\n}\n\
\nimg {\n  display: revert-layer;\n  vertical-align: revert-layer;\n}\n\
\ntable {\n  border-collapse: revert-layer;\n  border-color: revert-layer;\n  text-indent: revert-layer;\n}\n\
\nth, td {\n  padding: revert-layer;\n}\n\
\nbutton {\n  all: revert-layer;\n}\n"
        .to_owned()
}

/// Tailwind's input: `@import`, the theme (colours, fonts, breakpoints), the `@font-face` rules, the dark values, and WebCraft's base
/// rules in `@layer base` after preflight.
pub fn input_css(ir: &SiteIr) -> String {
    let t = &ir.theming;
    let mut s =
        String::from("/* Written by WebCraft. Tailwind builds this into style.css: npm install, then npm run css. */\n@import \"tailwindcss\";\n");
    s.push_str("\n@theme {\n");
    for (id, width) in &t.breakpoints {
        if variant_name_ok(id) {
            let _ = writeln!(s, "  --breakpoint-{id}: {}px;", fmt_num(*width));
        }
    }
    for token in &t.tokens {
        let _ = writeln!(s, "  --color-{}: {};", token.id, token.light);
    }
    for font in &t.fonts {
        let _ = writeln!(s, "  --font-{}: {};", font.id, font.stack);
    }
    s.push_str("}\n");
    s.push_str(&t.faces);
    if t.dark {
        s.push_str("\n@media (prefers-color-scheme: dark) {\n  :root {\n");
        for token in &t.tokens {
            if let Some(dark) = &token.dark {
                let _ = writeln!(s, "    --color-{}: {dark};", token.id);
            }
        }
        s.push_str("  }\n}\n");
    }
    s.push_str("\n@layer base {\n");
    let mut inner = base_rules();
    inner.push_str(&restore_rules());
    let scheme = if t.dark { "light dark" } else { "light" };
    let _ = write!(inner, "\n:root {{\n  color-scheme: {scheme};\n}}\n");
    let _ = write!(inner, "\nbody {{\n  background-color: {};\n  color: {};\n", theme_value(&t.page), theme_value(&t.text));
    if let Some(id) = &t.body_font {
        let _ = writeln!(inner, "  font-family: var(--font-{id});");
    }
    if let Some(v) = &t.body_line_height {
        let _ = writeln!(inner, "  line-height: {v};");
    }
    inner.push_str("}\n");
    // Preflight and what puts back the browser's own name the elements themselves, which `:where` would lose to. A utility is in a later
    // layer, so it wins over these whatever they weigh.
    inner.push_str(&t.kind_rules.replace(":where(", ":is("));
    for line in inner.lines() {
        if line.is_empty() {
            s.push('\n');
        } else {
            let _ = writeln!(s, "  {line}");
        }
    }
    s.push_str("}\n");
    s
}

/// The `package.json` of a project that builds [`INPUT`] into the stylesheet at `output` with
/// Tailwind's command line.
pub fn package_json(ir: &SiteIr, output: &str) -> String {
    [
        "{\n  \"name\": ",
        &quoted(&stem_of(&ir.name, "site")),
        ",\n  \"private\": true,\n  \"scripts\": {\n    \"css\": ",
        &quoted(&format!("tailwindcss -i {INPUT} -o {output}")),
        "\n  },\n  \"devDependencies\": {\n    \"@tailwindcss/cli\": \"",
        TAILWIND_RANGE,
        "\",\n    \"tailwindcss\": \"",
        TAILWIND_RANGE,
        "\"\n  }\n}\n",
    ]
    .concat()
}
