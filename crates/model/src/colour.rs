//! Colours, tokens and the theme (`docs/design.md` §9).
//!
//! A [`Colour`] is sRGB with alpha, written as `#rrggbb` (or `#rrggbbaa` when it isn't opaque) and
//! read only in that form, through `craft-color`; a colour is never free text. A [`Paint`] is a
//! colour or a [`Token`] of the site, and [`Site::paint`] is the one place that says what a paint is
//! in a [`Mode`]. [`contrast`] is the one contrast formula.

use std::collections::BTreeSet;
use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{Element, Role, Site, valid_slug};

/// A colour in sRGB with alpha, 8 bits each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colour {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    /// 255 is opaque.
    pub a: u8,
}

/// A text that is not `#rrggbb` or `#rrggbbaa`. It holds the text as typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotAColour(pub String);

impl fmt::Display for NotAColour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} isn't a colour like #1d2a3a", self.0)
    }
}

impl std::error::Error for NotAColour {}

/// A channel of 0..1 as 0..=255.
fn byte(v: f32) -> u8 {
    // `as` saturates, and the value is clamped first, so nothing is lost but the rounding.
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Colour {
    pub const WHITE: Colour = Colour { r: 255, g: 255, b: 255, a: 255 };

    pub const fn rgb(r: u8, g: u8, b: u8) -> Colour {
        Colour { r, g, b, a: 255 }
    }

    /// Reads `#rrggbb` or `#rrggbbaa` (any case, surrounding spaces ignored). Names, `#rgb` and
    /// anything else are refused: `craft-color` reads neither, and if we want them they belong there.
    pub fn parse(text: &str) -> Result<Colour, NotAColour> {
        let hex = text.trim();
        if !hex.starts_with('#') {
            return Err(NotAColour(text.to_owned()));
        }
        let [r, g, b, a] = craft_color::parse_hex(hex).ok_or_else(|| NotAColour(text.to_owned()))?;
        Ok(Colour { r: byte(r), g: byte(g), b: byte(b), a: byte(a) })
    }

    /// `#rrggbb`, or `#rrggbbaa` when the colour isn't opaque.
    pub fn hex(&self) -> String {
        craft_color::to_hex([f32::from(self.r) / 255.0, f32::from(self.g) / 255.0, f32::from(self.b) / 255.0, f32::from(self.a) / 255.0])
    }

    /// This colour drawn over `below` (the usual "over" operator, in sRGB values as CSS does).
    pub fn over(self, below: Colour) -> Colour {
        let a = f32::from(self.a) / 255.0;
        let b = f32::from(below.a) / 255.0;
        let out = a + b * (1.0 - a);
        if out <= 0.0 {
            return Colour { r: 0, g: 0, b: 0, a: 0 };
        }
        let mix = |top: u8, bottom: u8| byte((f32::from(top) / 255.0 * a + f32::from(bottom) / 255.0 * b * (1.0 - a)) / out);
        Colour { r: mix(self.r, below.r), g: mix(self.g, below.g), b: mix(self.b, below.b), a: byte(out) }
    }
}

impl fmt::Display for Colour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.hex())
    }
}

impl Serialize for Colour {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Colour {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Colour, D::Error> {
        let text = String::deserialize(deserializer)?;
        Colour::parse(&text).map_err(D::Error::custom)
    }
}

/// The relative luminance of a colour's red, green and blue (WCAG 2.2), alpha ignored.
fn luminance(c: Colour) -> f64 {
    let lin = |v: u8| f64::from(craft_color::srgb_to_linear(f32::from(v) / 255.0));
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// The WCAG 2.2 contrast ratio of two colours, from 1 to 21. Alpha is ignored: composite with
/// [`Colour::over`] first.
pub fn contrast(a: Colour, b: Colour) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// What fills a background or text: a colour, or a token of the site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Paint {
    Colour(Colour),
    /// A token's id.
    Token(String),
}

/// How a paint is written: the hex string, or `{"token": id}`.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum PaintText {
    Colour(String),
    Token { token: String },
}

impl Serialize for Paint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Paint::Colour(c) => PaintText::Colour(c.hex()).serialize(serializer),
            Paint::Token(id) => PaintText::Token { token: id.clone() }.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Paint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Paint, D::Error> {
        match PaintText::deserialize(deserializer)? {
            PaintText::Colour(text) => Colour::parse(&text).map(Paint::Colour).map_err(D::Error::custom),
            PaintText::Token { token } => Ok(Paint::Token(token)),
        }
    }
}

impl From<Colour> for Paint {
    fn from(c: Colour) -> Paint {
        Paint::Colour(c)
    }
}

/// A colour chosen once and used by name. Its `id` is the CSS custom property `--id`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Token {
    /// `a-z`, `0-9` and `-`, as a page name.
    pub id: String,
    /// What the editor shows.
    pub name: String,
    pub light: Colour,
    /// The value in dark mode; `None` is the same as `light`.
    pub dark: Option<Colour>,
    /// Who may change this colour once the site is handed over (`docs/design.md` §14.6).
    #[serde(default, skip_serializing_if = "Role::is_free")]
    pub role: Role,
}

/// The page's own paints: what is behind everything and the text colour everything inherits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    pub page: Paint,
    pub text: Paint,
    /// The body's font, by id; without one the base rules' `system-ui` stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// The body's line height; without one the base rules' 1.2 stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
    /// Where a light/dark switch saves the reader's choice (a `localStorage` key, like
    /// `site:theme`), so it holds on every page and the next visit. Without one the choice lasts
    /// until the page is left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remember: Option<String>,
}

impl Theme {
    /// The page colour of a site with no theme of its own.
    pub const PAGE: Colour = Colour::WHITE;
    /// The text colour of a site with no theme of its own.
    pub const TEXT: Colour = Colour::rgb(0x1a, 0x1a, 0x1a);
}

impl Default for Theme {
    fn default() -> Theme {
        Theme { page: Paint::Colour(Theme::PAGE), text: Paint::Colour(Theme::TEXT), font: None, line_height: None, remember: None }
    }
}

/// Light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

impl Site {
    /// What `paint` is in `mode`, or `None` for a token the site doesn't have. A token with no dark
    /// value is its light value in dark mode.
    pub fn paint(&self, paint: &Paint, mode: Mode) -> Option<Colour> {
        match paint {
            Paint::Colour(c) => Some(*c),
            Paint::Token(id) => {
                let token = self.tokens.iter().find(|t| &t.id == id)?;
                Some(match mode {
                    Mode::Light => token.light,
                    Mode::Dark => token.dark.unwrap_or(token.light),
                })
            }
        }
    }

    /// Whether any token has a dark value.
    pub fn has_dark_mode(&self) -> bool {
        self.tokens.iter().any(|t| t.dark.is_some())
    }
}

/// Where a paint is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintPlace<'a> {
    /// The site's theme.
    Theme,
    /// An element, by name, on a page, by slug.
    Element { page: &'a str, element: &'a str },
}

/// Every paint in the site with where it is, in order: the theme's page then text paint, then each
/// page's elements in document order (an element's background, its text colour, then its children).
/// Walks without recursion, so a deep tree costs no stack.
pub fn paints(site: &Site) -> Vec<(PaintPlace<'_>, &Paint)> {
    let mut out = vec![(PaintPlace::Theme, &site.theme.page), (PaintPlace::Theme, &site.theme.text)];
    for page in &site.pages {
        let mut stack: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = stack.pop() {
            let place = PaintPlace::Element { page: &page.slug, element: &el.name };
            out.extend(el.style.background.iter().chain(el.style.color.iter()).map(|p| (place, p)));
            stack.extend(el.children.iter().rev());
        }
    }
    out
}

/// Which part of the token rules a site breaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenError {
    /// An id that is empty or uses anything but `a-z`, `0-9` and `-`.
    BadId(String),
    /// Two tokens with this id.
    Duplicate(String),
    /// A paint names a token the site doesn't have.
    Missing(String),
}

impl fmt::Display for TokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenError::BadId(id) => write!(f, "colour id {id:?} is empty or uses characters other than a-z, 0-9 and -"),
            TokenError::Duplicate(id) => write!(f, "two colours have the id {id:?}"),
            TokenError::Missing(id) => write!(f, "a colour is used that the site doesn't have: {id:?}"),
        }
    }
}

impl std::error::Error for TokenError {}

/// The rule for tokens, in one place like [`crate::drawing_ok`]: ids follow the page-name rule and
/// aren't repeated, and every token a paint names exists. `file` applies it to every site it reads
/// or writes and `edit` to every command.
pub fn tokens_ok(site: &Site) -> Result<(), TokenError> {
    let mut ids = BTreeSet::new();
    for token in &site.tokens {
        if !valid_slug(&token.id) {
            return Err(TokenError::BadId(token.id.clone()));
        }
        if !ids.insert(token.id.as_str()) {
            return Err(TokenError::Duplicate(token.id.clone()));
        }
    }
    for (_, paint) in paints(site) {
        if let Paint::Token(id) = paint
            && !ids.contains(id.as_str())
        {
            return Err(TokenError::Missing(id.clone()));
        }
    }
    Ok(())
}
