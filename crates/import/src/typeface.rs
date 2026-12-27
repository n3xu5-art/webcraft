//! Type: fonts, `@font-face` and the five text properties (`docs/design.md` §13, WC-15c).
//!
//! The reading is the inverse of what export writes (`webcraft_export`'s `style_decls` and `:root`
//! block), and of what a person writes by hand as far as the model holds it. A font is a stack of
//! families ending in a generic family. Every value this file refuses comes back as a sentence the
//! caller puts in the import report: nothing is dropped without one.
//!
//! No walk here recurses, and every loop is over the length of one value or one list the reader caps.

use std::collections::BTreeSet;

use webcraft_model::{
    Case, Font, FontFile, Generic, MAX_FAMILIES, MAX_FONT_FILES, TextAlign, family_ok, font_src_ok, letter_spacing_ok, line_height_ok, weight_ok,
};

/// What a `:root` font's value is rewritten to in the copy of the sheet the cascade runs on, so that
/// `var(--id)` comes out of the cascade as a reference to the font (as [`crate::sheet::TOKEN_MARK`] does
/// for colours). Text that writes this itself as a font stack is read as naming that font.
pub(crate) const FONT_MARK: &str = "webcraft-font(";

/// The most fonts the importer makes: every different stack a page writes is one, and a hostile page
/// may write any number of them.
pub(crate) const MAX_FONTS: usize = 64;

/// A stack read from CSS: its families in order, and the generic family it ends with, if it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stack {
    pub(crate) families: Vec<String>,
    pub(crate) generic: Option<Generic>,
}

impl Stack {
    /// The sentence for the first thing the model refuses in the stack, if anything.
    fn refusal(&self) -> Option<String> {
        if self.families.len() > MAX_FAMILIES {
            return Some(format!("a font lists at most {MAX_FAMILIES} families before its generic one"));
        }
        self.families.iter().find_map(|f| family_ok(f).err())
    }
}

/// A character an unquoted family name is made of (CSS identifiers, and spaces between them).
fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '-' || c == '_' || !c.is_ascii()
}

/// The items of a comma-separated list, outside quotes, trimmed. `Err` for a quote that never closes.
fn split_commas(value: &str) -> Result<Vec<String>, String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                current.push(c);
                if c == '\\' {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                } else if c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                    current.push(c);
                }
                ',' => items.push(std::mem::take(&mut current).trim().to_owned()),
                _ => current.push(c),
            },
        }
    }
    if quote.is_some() {
        return Err("a quote in the font list is never closed".to_owned());
    }
    items.push(current.trim().to_owned());
    Ok(items)
}

/// One item of a family list: a quoted name, or plain words, or a generic family. `Ok(None)` is never
/// returned; the generic family of a stack is told from a name by the caller.
fn item_name(item: &str) -> Result<(String, bool), String> {
    if item.is_empty() {
        return Err("the font list has an empty place between commas".to_owned());
    }
    if let Some(q) = item.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let inner = item.get(1..).unwrap_or_default();
        let Some(inner) = inner.strip_suffix(q) else {
            return Err(format!("`{item}` is not one quoted family name"));
        };
        // A quote of the same kind inside is the end of the name: more text after it is not one name.
        if inner.contains(q) && !inner.contains('\\') {
            return Err(format!("`{item}` is not one quoted family name"));
        }
        return Ok((inner.to_owned(), true));
    }
    if !item.chars().all(|c| ident_char(c) || c == ' ' || c.is_whitespace()) {
        return Err(format!("`{item}` isn't a family name (write one in quotes, or use letters, digits and - only)"));
    }
    Ok((item.split_whitespace().collect::<Vec<_>>().join(" "), false))
}

/// A font stack: families, then (when the value ends with one) a generic family. The families are
/// checked by [`Stack::refusal`] by whoever makes a font of it, so a refusal can name the family.
pub(crate) fn parse_stack(value: &str) -> Result<Stack, String> {
    let items = split_commas(value.trim())?;
    let mut families = Vec::with_capacity(items.len());
    let mut generic = None;
    let last = items.len().saturating_sub(1);
    for (i, item) in items.iter().enumerate() {
        let (name, quoted) = item_name(item)?;
        if i == last
            && !quoted
            && let Some(g) = Generic::from_keyword(&name)
        {
            generic = Some(g);
        } else {
            families.push(name);
        }
    }
    Ok(Stack { families, generic })
}

/// The id a font named `name` gets: its letters and digits, lower case, joined with `-`.
fn slug_of(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out.truncate(32);
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() { "font".to_owned() } else { out }
}

/// The fonts of the site being read, with the ids they share with the colours.
pub(crate) struct Fonts {
    pub(crate) list: Vec<Font>,
    /// Every id taken by a colour or a font.
    taken: BTreeSet<String>,
}

/// A font a stylesheet value names, and what to tell the person about it.
pub(crate) struct Named {
    pub(crate) id: String,
    /// Said once to the person, without being a refusal: the stack had no generic family.
    pub(crate) note: Option<String>,
}

impl Fonts {
    pub(crate) fn new(colours: &BTreeSet<String>, list: Vec<Font>) -> Fonts {
        let mut taken = colours.clone();
        taken.extend(list.iter().map(|f| f.id.clone()));
        Fonts { list, taken }
    }

    /// Ids the colours have, which no font made later may take.
    pub(crate) fn reserve(&mut self, colours: &BTreeSet<String>) {
        self.taken.extend(colours.iter().cloned());
    }

    pub(crate) fn has(&self, id: &str) -> bool {
        self.list.iter().any(|f| f.id == id)
    }

    /// A font by its stack; made when no font has the same one, with an id no colour or font has.
    fn find_or_make(&mut self, stack: &Stack, generic: Generic) -> Result<String, String> {
        if let Some(f) = self.list.iter().find(|f| f.families == stack.families && f.generic == generic) {
            return Ok(f.id.clone());
        }
        if self.list.len() >= MAX_FONTS {
            return Err(format!("only the first {MAX_FONTS} different fonts are read"));
        }
        let name = stack.families.first().cloned().unwrap_or_else(|| generic.keyword().to_owned());
        let stem = slug_of(&name);
        let mut id = stem.clone();
        let mut n: u32 = 2;
        while self.taken.contains(&id) {
            id = format!("{stem}-{n}");
            n = n.saturating_add(1);
        }
        self.taken.insert(id.clone());
        self.list.push(Font { id: id.clone(), name, families: stack.families.clone(), generic, files: Vec::new() });
        Ok(id)
    }

    /// The font a `font-family` value names: a reference to a font of the site (`var(--id)`, which the
    /// cascade turned into [`FONT_MARK`]), or a stack, which is a font named after its first family.
    pub(crate) fn read(&mut self, value: &str, colours: &BTreeSet<String>) -> Result<Named, String> {
        let value = value.trim();
        if let Some(id) = value.strip_prefix(FONT_MARK).and_then(|r| r.strip_suffix(')')) {
            return if self.has(id) { Ok(Named { id: id.to_owned(), note: None }) } else { Err(format!("`{id}` isn't a font of the site")) };
        }
        if let Some(id) = value.strip_prefix(crate::sheet::TOKEN_MARK).and_then(|r| r.strip_suffix(')'))
            && colours.contains(id)
        {
            return Err(format!("`--{id}` is a colour, not a font"));
        }
        let stack = parse_stack(value)?;
        if let Some(why) = stack.refusal() {
            return Err(why);
        }
        let (generic, note) = match stack.generic {
            Some(g) => (g, None),
            None => (Generic::SansSerif, Some("the font list doesn't end in a generic family, so sans-serif was added".to_owned())),
        };
        let id = self.find_or_make(&stack, generic)?;
        Ok(Named { id, note })
    }

    /// The font a `:root` custom property holds, when its value is a stack ending in a generic family:
    /// the font has the property's name as its id and its name. `Ok(None)` when the value is not one;
    /// `Err` when it is one and the model refuses it.
    pub(crate) fn root(&mut self, id: &str, value: &str, colours: &BTreeSet<String>) -> Result<Option<()>, String> {
        let Ok(stack) = parse_stack(value) else { return Ok(None) };
        let Some(generic) = stack.generic else { return Ok(None) };
        if let Some(why) = stack.refusal() {
            return Err(why);
        }
        if colours.contains(id) {
            return Err(format!("`--{id}` is also a colour, and a colour and a font can't share a name"));
        }
        match self.list.iter_mut().find(|f| f.id == id) {
            Some(f) => {
                f.families = stack.families;
                f.generic = generic;
            }
            None => {
                if self.list.len() >= MAX_FONTS {
                    return Err(format!("only the first {MAX_FONTS} different fonts are read"));
                }
                self.taken.insert(id.to_owned());
                self.list.push(Font { id: id.to_owned(), name: id.to_owned(), families: stack.families, generic, files: Vec::new() });
            }
        }
        Ok(Some(()))
    }
}

// ---------------------------------------------------------------------------------------------
// The text properties.

/// A plain number: an optional sign, digits, and at most one `.` with digits around it. No exponent,
/// no unit.
pub(crate) fn number(text: &str) -> Option<f64> {
    let body = text.strip_prefix(['-', '+']).unwrap_or(text);
    let dots = body.bytes().filter(|b| *b == b'.').count();
    let digits = body.bytes().filter(u8::is_ascii_digit).count();
    if digits == 0 || dots > 1 || digits.saturating_add(dots) != body.len() {
        return None;
    }
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// `font-weight`: a number from 1 to 1000 (whole), `normal` or `bold`.
pub(crate) fn weight(value: &str) -> Result<u16, String> {
    let v = value.trim().to_ascii_lowercase();
    let n = match v.as_str() {
        "normal" => 400.0,
        "bold" => 700.0,
        "lighter" | "bolder" => return Err(format!("`{value}` is relative to the parent's weight; only a number, `normal` or `bold` is read")),
        other => number(other).ok_or_else(|| format!("`{value}` isn't a weight; only a number from 1 to 1000, `normal` or `bold` is read"))?,
    };
    if n.fract() != 0.0 {
        return Err(format!("`{value}` isn't a whole weight"));
    }
    if !(1.0..=1000.0).contains(&n) {
        return Err(format!("a font weight is 1 to 1000, not {value}"));
    }
    let w = u16::try_from(n.trunc() as u32).map_err(|_| format!("a font weight is 1 to 1000, not {value}"))?;
    weight_ok(w)?;
    Ok(w)
}

/// `line-height`: a number, a multiple of the font size. A length, a percentage and `normal` are
/// refused (WebCraft holds a multiple of the font size only).
pub(crate) fn line_height(value: &str) -> Result<f64, String> {
    let v = value.trim();
    let n = number(v)
        .ok_or_else(|| format!("`{value}` isn't a plain number; only a line height that is a multiple of the font size (like 1.6) is read"))?;
    line_height_ok(n)?;
    Ok(n)
}

/// `letter-spacing` in `em`: `em` as it is; `px` divided by the element's font size (`size`, in px),
/// rounded to 4 places; a bare `0`. Anything else is refused.
pub(crate) fn letter_spacing(value: &str, size: f64) -> Result<f64, String> {
    let v = value.trim().to_ascii_lowercase();
    let n = if let Some(em) = v.strip_suffix("em") {
        number(em)
    } else if let Some(px) = v.strip_suffix("px") {
        number(px).filter(|_| size.is_finite() && size > 0.0).map(|px| (px / size * 10_000.0).round() / 10_000.0)
    } else if v == "0" {
        Some(0.0)
    } else {
        None
    };
    let n = n.ok_or_else(|| format!("`{value}` isn't in em or px; only those are read as letter spacing"))?;
    letter_spacing_ok(n)?;
    // `-0` is written as `0`.
    Ok(if n == 0.0 { 0.0 } else { n })
}

/// `text-transform`.
pub(crate) fn case(value: &str) -> Result<Case, String> {
    let v = value.trim().to_ascii_lowercase();
    Case::ALL
        .into_iter()
        .find(|c| c.keyword() == v)
        .ok_or_else(|| format!("`{value}` isn't `none`, `uppercase`, `lowercase` or `capitalize`; the others aren't read"))
}

/// `text-align`. A side by name is the start or the end: WebCraft writes every page as read from the left.
pub(crate) fn align(value: &str) -> Result<TextAlign, String> {
    Ok(match value.trim().to_ascii_lowercase().as_str() {
        "start" | "left" => TextAlign::Start,
        "center" => TextAlign::Center,
        "end" | "right" => TextAlign::End,
        _ => return Err(format!("`{value}` isn't a side WebCraft holds: the start, the middle or the end")),
    })
}

// ---------------------------------------------------------------------------------------------
// `@font-face`.

/// One face read from an `@font-face` rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Face {
    pub(crate) file: FontFile,
}

/// The path in `src: url(...)` when the value is exactly one `url()` (quoted or not), optionally
/// followed by `format(...)`. `Err` says what else it holds.
fn src_path(value: &str) -> Result<String, String> {
    let v = value.trim();
    if v.to_ascii_lowercase().contains("local(") {
        return Err("a `local()` source names a font on the reader's computer, not a file of the site".to_owned());
    }
    let parts = split_commas(v)?;
    if parts.len() > 1 {
        return Err("it lists more than one source, and a face here is one file".to_owned());
    }
    let lower = v.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("url(").map(|_| v.get(4..).unwrap_or_default()) else {
        return Err("its source isn't a `url()`".to_owned());
    };
    // The address ends at the `)` that closes `url(`: after a quoted one, at the quote's end.
    let rest = rest.trim_start();
    let (path, after) = match rest.chars().next() {
        Some(q @ ('"' | '\'')) => {
            let inner = rest.get(1..).unwrap_or_default();
            let Some(end) = inner.find(q) else { return Err("the quote in its `url()` is never closed".to_owned()) };
            let after = inner.get(end.saturating_add(1)..).unwrap_or_default().trim_start();
            let Some(after) = after.strip_prefix(')') else { return Err("its `url()` holds more than one address".to_owned()) };
            (inner.get(..end).unwrap_or_default().to_owned(), after)
        }
        _ => {
            let Some(end) = rest.find(')') else { return Err("its `url()` is never closed".to_owned()) };
            (rest.get(..end).unwrap_or_default().trim().to_owned(), rest.get(end.saturating_add(1)..).unwrap_or_default())
        }
    };
    let after = after.trim();
    let after_lower = after.to_ascii_lowercase();
    if !after.is_empty() && !(after_lower.starts_with("format(") && after_lower.ends_with(')')) {
        return Err("its source has something besides the file and its format".to_owned());
    }
    Ok(path)
}

/// A face from the declarations of an `@font-face` rule, and the notes on what in it isn't kept.
pub(crate) fn read_face(decls: &[(String, String)]) -> Result<(Face, Vec<String>), String> {
    let get = |name: &str| decls.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.trim());
    let family = get("font-family").ok_or_else(|| "it names no family".to_owned())?;
    let stack = parse_stack(family)?;
    let [name] = stack.families.as_slice() else {
        return Err("`font-family` isn't one family name".to_owned());
    };
    if stack.generic.is_some() {
        return Err("`font-family` isn't one family name".to_owned());
    }
    family_ok(name)?;
    let src = src_path(get("src").ok_or_else(|| "it has no `src`".to_owned())?)?;
    font_src_ok(&src)?;
    let weight = match get("font-weight") {
        None => 400,
        Some(w) if w.contains(' ') => return Err(format!("`font-weight: {w}` is a range, and a face here has one weight")),
        Some(w) => weight(w)?,
    };
    let italic = match get("font-style").map(str::to_ascii_lowercase).as_deref() {
        None | Some("normal") => false,
        Some("italic") => true,
        Some(other) => return Err(format!("`font-style: {other}` isn't `normal` or `italic`")),
    };
    let mut notes = Vec::new();
    for (n, v) in decls {
        match n.as_str() {
            "font-family" | "src" | "font-weight" | "font-style" => {}
            "font-display" if v.trim().eq_ignore_ascii_case("swap") => {}
            "font-display" => notes.push(format!("`{n}: {v}`")),
            _ => notes.push(format!("`{n}: {v}`")),
        }
    }
    Ok((Face { file: FontFile { family: name.clone(), src, weight, italic } }, notes))
}

/// Puts each face in the first font that lists its family, once, at most [`MAX_FONT_FILES`] to a font.
/// Returns what was not kept: the face's file and why.
pub(crate) fn attach(fonts: &mut [Font], faces: Vec<Face>) -> Vec<(String, String)> {
    let mut left_out = Vec::new();
    for Face { file } in faces {
        let Some(font) = fonts.iter_mut().find(|f| f.families.contains(&file.family)) else {
            left_out.push((file.src.clone(), format!("no font of the site lists the family {:?}", file.family)));
            continue;
        };
        if font.files.contains(&file) {
            continue;
        }
        if font.files.len() >= MAX_FONT_FILES {
            left_out.push((file.src.clone(), format!("a font has at most {MAX_FONT_FILES} files")));
            continue;
        }
        font.files.push(file);
    }
    left_out
}

/// The last check: a site that breaks the model's rule for type (`type_ok`) loses all its type and says
/// so, so what the importer returns always passes it. Each value is checked where it is read, so this
/// should never find anything.
pub(crate) fn guard(site: &mut webcraft_model::Site, report: &mut crate::report::Report) {
    let Err(why) = webcraft_model::type_ok(site) else { return };
    report.add("", &[], "the site's fonts and text properties".to_owned(), format!("{why}; they were left out"));
    site.fonts.clear();
    site.theme.font = None;
    site.theme.line_height = None;
    for page in &mut site.pages {
        let mut stack: Vec<&mut webcraft_model::Element> = page.body.iter_mut().collect();
        while let Some(el) = stack.pop() {
            el.style.font = None;
            el.style.weight = None;
            el.style.line_height = None;
            el.style.letter_spacing = None;
            el.style.case = None;
            stack.extend(el.children.iter_mut());
        }
    }
}
