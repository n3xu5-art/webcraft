//! Fonts and the text properties (`docs/design.md` §13). A [`Font`] is chosen once and used by id,
//! as a colour [`crate::Token`] is: an element names a font, never a family. [`type_ok`] is the one
//! rule for every font, text property and light/dark switch in a site; `file`, `edit` and `export`
//! apply it to every site they read or make. Nothing here recurses over the tree.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Element, Site, Tag, valid_slug};

/// The most families a font may list before its generic family.
pub const MAX_FAMILIES: usize = 8;
/// The longest family name, in characters.
pub const MAX_FAMILY_CHARS: usize = 64;
/// The most font files a font may have.
pub const MAX_FONT_FILES: usize = 32;
/// The longest label of a light/dark switch, in characters.
pub const MAX_SWITCH_LABEL_CHARS: usize = 80;
/// The longest key a reader's light/dark choice is saved under.
pub const MAX_REMEMBER_CHARS: usize = 64;

/// A font chosen once: what to try in order, always ending in a generic family. Its `id` is the CSS
/// custom property `--id`, in the same id space as the colours.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Font {
    /// `a-z`, `0-9` and `-`, as a page name; not the id of a colour.
    pub id: String,
    /// What the editor shows.
    pub name: String,
    /// Family names to try in order; may be empty.
    #[serde(default)]
    pub families: Vec<String>,
    /// The generic family that ends the stack.
    pub generic: Generic,
    /// Files of the site's own folder that hold the families' faces, written as `@font-face`. Never
    /// an address on another server (`docs/design.md` §13).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FontFile>,
}

/// One face of a family, from a file in the site's folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontFile {
    /// Which of the font's families this face is of.
    pub family: String,
    /// The file, relative to the page: `fonts/Barlow-600.woff2`. Ends in `.woff2`, `.woff`, `.ttf`
    /// or `.otf`.
    pub src: String,
    /// 1–1000.
    pub weight: u16,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
}

/// A CSS generic font family, serialised as its keyword.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Generic {
    #[serde(rename = "serif")]
    Serif,
    #[serde(rename = "sans-serif")]
    SansSerif,
    #[serde(rename = "monospace")]
    Monospace,
    #[serde(rename = "cursive")]
    Cursive,
    #[serde(rename = "fantasy")]
    Fantasy,
    #[serde(rename = "system-ui")]
    SystemUi,
    #[serde(rename = "ui-serif")]
    UiSerif,
    #[serde(rename = "ui-sans-serif")]
    UiSansSerif,
    #[serde(rename = "ui-monospace")]
    UiMonospace,
    #[serde(rename = "ui-rounded")]
    UiRounded,
    #[serde(rename = "math")]
    Math,
    #[serde(rename = "emoji")]
    Emoji,
    #[serde(rename = "fangsong")]
    Fangsong,
}

impl Generic {
    /// Every generic family, in the order the editor lists them.
    pub const ALL: [Generic; 13] = [
        Generic::SansSerif,
        Generic::Serif,
        Generic::Monospace,
        Generic::SystemUi,
        Generic::UiSansSerif,
        Generic::UiSerif,
        Generic::UiMonospace,
        Generic::UiRounded,
        Generic::Cursive,
        Generic::Fantasy,
        Generic::Math,
        Generic::Emoji,
        Generic::Fangsong,
    ];

    /// The CSS keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            Generic::Serif => "serif",
            Generic::SansSerif => "sans-serif",
            Generic::Monospace => "monospace",
            Generic::Cursive => "cursive",
            Generic::Fantasy => "fantasy",
            Generic::SystemUi => "system-ui",
            Generic::UiSerif => "ui-serif",
            Generic::UiSansSerif => "ui-sans-serif",
            Generic::UiMonospace => "ui-monospace",
            Generic::UiRounded => "ui-rounded",
            Generic::Math => "math",
            Generic::Emoji => "emoji",
            Generic::Fangsong => "fangsong",
        }
    }

    /// The generic family of a CSS keyword, ignoring case.
    pub fn from_keyword(word: &str) -> Option<Generic> {
        Generic::ALL.into_iter().find(|g| g.keyword().eq_ignore_ascii_case(word))
    }

    /// Whether text in it is drawn in a fixed-width face.
    pub fn is_monospace(self) -> bool {
        matches!(self, Generic::Monospace | Generic::UiMonospace)
    }
}

impl Font {
    /// The stack as CSS writes it: each family quoted, then the generic family
    /// (`"Barlow Condensed", "Arial Narrow", sans-serif`). The one place that quotes.
    pub fn css(&self) -> String {
        let mut parts: Vec<String> = self.families.iter().map(|f| format!("\"{f}\"")).collect();
        parts.push(self.generic.keyword().to_owned());
        parts.join(", ")
    }
}

/// Which side the lines of a text stand against (`text-align`), by the way the page is read: the start is the left on a page read from
/// the left. Not both sides at once: the uneven gaps that makes between words are hard to read for some people.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextAlign {
    Start,
    Center,
    End,
}

impl TextAlign {
    pub const ALL: [TextAlign; 3] = [TextAlign::Start, TextAlign::Center, TextAlign::End];

    /// The CSS keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            TextAlign::Start => "start",
            TextAlign::Center => "center",
            TextAlign::End => "end",
        }
    }
}

/// How text is cased when shown (`text-transform`). The model keeps the text as typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Case {
    /// As typed (`none`).
    AsWritten,
    Upper,
    Lower,
    /// The first letter of each word upper case.
    Capitalize,
}

impl Case {
    pub const ALL: [Case; 4] = [Case::AsWritten, Case::Upper, Case::Lower, Case::Capitalize];

    /// The CSS keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            Case::AsWritten => "none",
            Case::Upper => "uppercase",
            Case::Lower => "lowercase",
            Case::Capitalize => "capitalize",
        }
    }

    /// The text as a browser shows it, near enough to measure and draw it.
    pub fn apply(self, text: &str) -> String {
        match self {
            Case::AsWritten => text.to_owned(),
            Case::Upper => text.to_uppercase(),
            Case::Lower => text.to_lowercase(),
            Case::Capitalize => {
                let mut out = String::with_capacity(text.len());
                let mut start = true;
                for c in text.chars() {
                    if start && c.is_alphanumeric() {
                        out.extend(c.to_uppercase());
                        start = false;
                    } else {
                        if c.is_whitespace() {
                            start = true;
                        }
                        out.push(c);
                    }
                }
                out
            }
        }
    }
}

/// The lowest and highest font weights.
pub const WEIGHTS: (u16, u16) = (1, 1000);
/// Line height, as a multiple of the font size: above the first, at most the second.
pub const LINE_HEIGHTS: (f64, f64) = (0.0, 10.0);
/// Letter spacing in `em`, both ends included.
pub const LETTER_SPACINGS: (f64, f64) = (-1.0, 1.0);

/// Why a family name can't be used, as a sentence, or `Ok`.
pub fn family_ok(name: &str) -> Result<(), String> {
    let chars = name.chars().count();
    if name.trim().is_empty() {
        return Err("a font family needs a name".to_owned());
    }
    if name.trim() != name {
        return Err(format!("the font family {name:?} starts or ends with a space"));
    }
    if chars > MAX_FAMILY_CHARS {
        return Err(format!("a font family name is at most {MAX_FAMILY_CHARS} characters; {name:?} is {chars}"));
    }
    if let Some(c) = name.chars().find(|c| c.is_control() || "\"'\\;,{}<>".contains(*c)) {
        return Err(format!("the font family {name:?} has {c:?}, which a family name can't have"));
    }
    let lower = name.to_ascii_lowercase();
    if Generic::from_keyword(name).is_some() || ["inherit", "initial", "unset", "revert", "revert-layer", "default"].contains(&lower.as_str()) {
        return Err(format!("{name:?} is a CSS keyword, not a family name; choose it as the generic family"));
    }
    Ok(())
}

/// Why a font file address can't be used, as a sentence, or `Ok`. Only a file of the site's own
/// folder: no scheme, no `//`, no `..`, no leading `/`, and a font file extension.
pub fn font_src_ok(src: &str) -> Result<(), String> {
    if src.is_empty() || src.len() > 512 {
        return Err("a font file is a path of 1 to 512 characters".to_owned());
    }
    if src.contains(':') || src.starts_with('/') || src.contains('\\') || src.split('/').any(|seg| seg == ".." || seg.is_empty()) {
        return Err(format!("the font file {src:?} isn't a path inside the site's folder, like fonts/Barlow-400.woff2"));
    }
    if src.chars().any(|c| c.is_control() || c.is_whitespace() || "\"'()<>{}".contains(c)) {
        return Err(format!("the font file {src:?} has a character a path here can't have"));
    }
    if font_format(src).is_none() {
        return Err(format!("the font file {src:?} isn't a .woff2, .woff, .ttf or .otf file"));
    }
    Ok(())
}

/// The CSS `format()` of a font file, by its extension.
pub fn font_format(src: &str) -> Option<&'static str> {
    let lower = src.to_ascii_lowercase();
    [(".woff2", "woff2"), (".woff", "woff"), (".ttf", "truetype"), (".otf", "opentype")]
        .into_iter()
        .find(|(ext, _)| lower.ends_with(ext))
        .map(|(_, f)| f)
}

/// Why a key for saving the reader's light/dark choice can't be used, or `Ok`: 1–64 of `A-Z`,
/// `a-z`, `0-9`, `-`, `_`, `.` and `:`.
pub fn remember_ok(key: &str) -> Result<(), String> {
    let ok = !key.is_empty() && key.len() <= MAX_REMEMBER_CHARS && key.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c));
    if ok { Ok(()) } else { Err(format!("{key:?} isn't a key like site:theme (1 to {MAX_REMEMBER_CHARS} letters, digits, -, _, . or :)")) }
}

/// Why a site breaks the rules for fonts, text properties and the light/dark switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeError {
    /// A font id breaks the page-name rule.
    BadId(String),
    /// A font id is used twice, or is also a colour's id.
    Duplicate(String),
    /// A font has no name.
    EmptyName(String),
    /// A font has a bad family, too many families or a bad file; holds the sentence.
    BadFont { font: String, why: String },
    /// Something names a font the site doesn't have.
    Missing(String),
    /// A text property is out of range; holds the sentence.
    BadValue(String),
    /// A light/dark switch has text, children or a bad label, or the saved-choice key is bad.
    BadSwitch(String),
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TypeError::BadId(id) => write!(f, "font id {id:?} is empty or uses characters other than a-z, 0-9 and -"),
            TypeError::Duplicate(id) => write!(f, "the id {id:?} is used by more than one colour or font"),
            TypeError::EmptyName(id) => write!(f, "the font {id:?} needs a name"),
            TypeError::BadFont { font, why } => write!(f, "font {font:?}: {why}"),
            TypeError::Missing(id) => write!(f, "there is no font with the id {id:?}"),
            TypeError::BadValue(why) | TypeError::BadSwitch(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for TypeError {}

/// Why one font breaks the rules, or `Ok` (the id is checked by [`type_ok`], against the others).
pub fn font_ok(font: &Font) -> Result<(), TypeError> {
    let bad = |why: String| TypeError::BadFont { font: font.id.clone(), why };
    if !valid_slug(&font.id) {
        return Err(TypeError::BadId(font.id.clone()));
    }
    if font.name.trim().is_empty() {
        return Err(TypeError::EmptyName(font.id.clone()));
    }
    if font.families.len() > MAX_FAMILIES {
        return Err(bad(format!("at most {MAX_FAMILIES} families before the generic one")));
    }
    for family in &font.families {
        family_ok(family).map_err(bad)?;
    }
    if font.files.len() > MAX_FONT_FILES {
        return Err(bad(format!("at most {MAX_FONT_FILES} files")));
    }
    for file in &font.files {
        if !font.families.contains(&file.family) {
            return Err(bad(format!("the file {:?} is of {:?}, which isn't one of its families", file.src, file.family)));
        }
        font_src_ok(&file.src).map_err(bad)?;
        weight_ok(file.weight).map_err(TypeError::BadValue)?;
    }
    Ok(())
}

/// A weight is 1–1000.
pub fn weight_ok(weight: u16) -> Result<(), String> {
    if (WEIGHTS.0..=WEIGHTS.1).contains(&weight) { Ok(()) } else { Err(format!("a font weight is 1 to 1000, not {weight}")) }
}

/// A line height is above 0 and at most 10.
pub fn line_height_ok(value: f64) -> Result<(), String> {
    if value.is_finite() && value > LINE_HEIGHTS.0 && value <= LINE_HEIGHTS.1 {
        Ok(())
    } else {
        Err(format!("a line height is a multiple of the font size above 0 and at most 10, not {value}"))
    }
}

/// Letter spacing is −1 to 1 em.
pub fn letter_spacing_ok(value: f64) -> Result<(), String> {
    if value.is_finite() && (LETTER_SPACINGS.0..=LETTER_SPACINGS.1).contains(&value) {
        Ok(())
    } else {
        Err(format!("letter spacing is -1 to 1 em, not {value}"))
    }
}

/// Why a switch's labels can't be used, or `Ok`.
pub fn switch_labels_ok(to_dark: &str, to_light: &str) -> Result<(), String> {
    for label in [to_dark, to_light] {
        if label.trim().is_empty() {
            return Err("a light/dark switch needs a label for each mode".to_owned());
        }
        if label.chars().count() > MAX_SWITCH_LABEL_CHARS || label.chars().any(char::is_control) {
            return Err(format!("a light/dark switch label is at most {MAX_SWITCH_LABEL_CHARS} characters on one line"));
        }
    }
    Ok(())
}

/// The text properties of one element, checked.
fn element_type_ok(el: &Element, fonts: &BTreeSet<&str>) -> Result<(), TypeError> {
    let s = &el.style;
    if let Some(id) = &s.font
        && !fonts.contains(id.as_str())
    {
        return Err(TypeError::Missing(id.clone()));
    }
    if let Some(w) = s.weight {
        weight_ok(w).map_err(TypeError::BadValue)?;
    }
    if let Some(v) = s.line_height {
        line_height_ok(v).map_err(TypeError::BadValue)?;
    }
    if let Some(v) = s.letter_spacing {
        letter_spacing_ok(v).map_err(TypeError::BadValue)?;
    }
    if let Tag::ModeSwitch { to_dark, to_light } = &el.tag {
        switch_labels_ok(to_dark, to_light).map_err(TypeError::BadSwitch)?;
        if el.text.is_some() || !el.children.is_empty() {
            return Err(TypeError::BadSwitch("a light/dark switch holds its two labels and nothing else".to_owned()));
        }
    }
    Ok(())
}

/// Whether the site keeps the rules for fonts, text properties and the light/dark switch: font ids
/// follow the page-name rule and are unique among colours and fonts; families and files are good;
/// every font named exists; every value is in range; every switch has two labels and nothing else.
pub fn type_ok(site: &Site) -> Result<(), TypeError> {
    let mut ids: BTreeSet<&str> = site.tokens.iter().map(|t| t.id.as_str()).collect();
    let mut fonts = BTreeSet::new();
    for font in &site.fonts {
        font_ok(font)?;
        if !ids.insert(font.id.as_str()) {
            return Err(TypeError::Duplicate(font.id.clone()));
        }
        fonts.insert(font.id.as_str());
    }
    if let Some(id) = &site.theme.font
        && !fonts.contains(id.as_str())
    {
        return Err(TypeError::Missing(id.clone()));
    }
    if let Some(v) = site.theme.line_height {
        line_height_ok(v).map_err(TypeError::BadValue)?;
    }
    if let Some(key) = &site.theme.remember {
        remember_ok(key).map_err(TypeError::BadSwitch)?;
    }
    for page in &site.pages {
        let mut stack: Vec<&Element> = page.body.iter().collect();
        while let Some(el) = stack.pop() {
            element_type_ok(el, &fonts)?;
            stack.extend(el.children.iter());
        }
    }
    Ok(())
}

/// Whether any page has a light/dark switch.
pub fn has_mode_switch(site: &Site) -> bool {
    site.pages.iter().any(|page| {
        let mut stack: Vec<&Element> = page.body.iter().collect();
        while let Some(el) = stack.pop() {
            if matches!(el.tag, Tag::ModeSwitch { .. }) {
                return true;
            }
            stack.extend(el.children.iter());
        }
        false
    })
}
