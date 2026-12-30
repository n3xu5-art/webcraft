//! What can be read from exported text without a browser: the facts the first levels decide from.
//! It is a scan with craft-html's tokenizer (rule 16: no second HTML reader) and mirrors the structure audit of
//! the Vault's `check_accessibility.py` (language, title, headings, images, inputs, links), plus what the
//! rating asks of exports: positive `tabindex`, scripts and the other origins they come from, inline event
//! handlers and `javascript:` addresses.

use craft_html::{Lexer, Options, Token};

/// A script element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptTag {
    /// Its `src`, when it has one.
    pub src: Option<String>,
    /// Whether it has an `integrity` attribute.
    pub integrity: bool,
}

/// What a scan found in one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub lang: Option<String>,
    pub title: Option<String>,
    /// The levels of the headings, in order.
    pub headings: Vec<u8>,
    /// The `src` of each image with no `alt` attribute.
    pub images_without_alt: Vec<String>,
    /// A description of each input, select or textarea with no label of any kind.
    pub unlabelled: Vec<String>,
    /// Each link's address and its text (an image's alt text inside it counts as text).
    pub links: Vec<(String, String)>,
    /// A description of each `tabindex` above zero.
    pub positive_tabindex: Vec<String>,
    pub scripts: Vec<ScriptTag>,
    /// Each event-handler attribute (`button onclick`).
    pub handlers: Vec<String>,
    /// Each attribute whose value is a `javascript:` address.
    pub script_urls: Vec<String>,
    /// How many `webcraft-hostile` elements the file opens: the marker the escaping check plants.
    pub hostile_elements: usize,
    /// How many fields a reader types into: inputs (but not buttons or hidden ones), selects, textareas and
    /// anything marked `contenteditable`. Password fields are counted apart, because what is typed in one must not come
    /// back.
    pub reader_fields: usize,
    pub password_fields: usize,
    /// How many password fields the page's own text fills in. It should be none.
    pub filled_passwords: usize,
    /// Carousels (`aria-roledescription="carousel"`), and polite live regions (`aria-live="polite"`): the carousel pattern's
    /// slides, when nothing rotates by itself, are one (WAI-ARIA APG).
    pub carousels: usize,
    pub polite_live: usize,
}

/// The phrases the standard's checker calls link text that says nothing (`VAGUE` in `check_accessibility.py`).
pub const VAGUE: [&str; 6] = ["click here", "here", "read more", "more", "link", "this"];

/// Whether link text is one of [`VAGUE`], as that checker decides it.
pub fn vague(text: &str) -> bool {
    let t = text.trim_matches(|c: char| c == ' ' || c == '.' || c.is_whitespace()).to_lowercase();
    VAGUE.contains(&t.as_str())
}

/// Scans `html`.
pub fn scan(html: &str) -> Scan {
    let mut out = Scan::default();
    let opts = Options { raw_text: &["script", "style", "title", "textarea"], ..Options::default() };
    let mut link: Option<(String, String)> = None;
    let mut in_title = false;
    // How many `label`s are open: a field inside one is named by it.
    let mut in_label = 0usize;
    let mut label_for: Vec<String> = Vec::new();
    let mut pending_inputs: Vec<(String, Option<String>)> = Vec::new();
    for token in Lexer::with(html, opts) {
        match token {
            Token::Start(tag) => {
                let name = tag.name.as_str();
                for (attr, value) in tag.attributes() {
                    let lower = attr.to_ascii_lowercase();
                    if lower.len() > 2 && lower.starts_with("on") && lower.bytes().all(|b| b.is_ascii_alphabetic()) {
                        out.handlers.push(format!("{name} {lower}"));
                    }
                    if value.trim_start_matches(|c: char| c.is_whitespace() || c.is_control()).to_ascii_lowercase().starts_with("javascript:") {
                        out.script_urls.push(format!("{name} {lower}"));
                    }
                }
                if let Some(index) = tag.attr("tabindex").and_then(|v| v.trim().parse::<i64>().ok())
                    && index > 0
                {
                    out.positive_tabindex.push(format!("{name} tabindex={index}"));
                }
                let kind = tag.attr("type").unwrap_or_default().to_ascii_lowercase();
                let typed = match name {
                    "input" => !["hidden", "submit", "button", "reset", "image", "password"].contains(&kind.as_str()),
                    "select" | "textarea" => true,
                    _ => false,
                };
                if typed || tag.attr("contenteditable").is_some_and(|v| !v.eq_ignore_ascii_case("false")) {
                    out.reader_fields += 1;
                }
                if name == "input" && kind == "password" {
                    out.password_fields += 1;
                    out.filled_passwords += usize::from(tag.attr("value").is_some_and(|v| !v.is_empty()));
                }
                if tag.attr("aria-roledescription").is_some_and(|v| v.trim().eq_ignore_ascii_case("carousel")) {
                    out.carousels += 1;
                }
                if tag.attr("aria-live").is_some_and(|v| v.trim().eq_ignore_ascii_case("polite")) {
                    out.polite_live += 1;
                }
                if name == "webcraft-hostile" {
                    out.hostile_elements += 1;
                }
                match name {
                    "html" => out.lang = tag.attr("lang").filter(|l| !l.trim().is_empty()),
                    "title" => in_title = true,
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => out.headings.push(name.as_bytes()[1] - b'0'),
                    "img" => match tag.attr("alt") {
                        None => out.images_without_alt.push(tag.attr("src").unwrap_or_default()),
                        Some(alt) => {
                            if let Some((_, text)) = link.as_mut() {
                                text.push_str(&alt);
                            }
                        }
                    },
                    "a" => link = Some((tag.attr("href").unwrap_or_default(), String::new())),
                    "label" => {
                        in_label += 1;
                        if let Some(f) = tag.attr("for") {
                            label_for.push(f);
                        }
                    }
                    "input" | "select" | "textarea" => {
                        let kind = tag.attr("type").unwrap_or_default().to_ascii_lowercase();
                        if !["hidden", "submit", "button", "reset"].contains(&kind.as_str())
                            && in_label == 0
                            && tag.attr("aria-label").is_none()
                            && tag.attr("aria-labelledby").is_none()
                            && tag.attr("title").is_none()
                        {
                            pending_inputs.push((format!("{name} {}", tag.attr("name").unwrap_or_default()), tag.attr("id")));
                        }
                    }
                    "script" => out.scripts.push(ScriptTag { src: tag.attr("src"), integrity: tag.has("integrity") }),
                    _ => {}
                }
            }
            Token::End(name) => match name.as_str() {
                "a" => {
                    if let Some(l) = link.take() {
                        out.links.push(l);
                    }
                }
                "title" => in_title = false,
                "label" => in_label = in_label.saturating_sub(1),
                _ => {}
            },
            Token::Text(text) => {
                let decoded = craft_html::unescape(text);
                if in_title {
                    out.title = Some(format!("{}{}", out.title.clone().unwrap_or_default(), decoded.trim()));
                }
                if let Some((_, t)) = link.as_mut() {
                    t.push_str(&decoded);
                }
            }
        }
    }
    for (what, id) in pending_inputs {
        if !id.is_some_and(|id| label_for.contains(&id)) {
            out.unlabelled.push(what);
        }
    }
    out.title = out.title.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    out
}

/// Whether an address is on another origin: it has a scheme and host, or starts with `//`.
pub fn other_origin(src: &str) -> bool {
    let s = src.trim();
    s.starts_with("//") || s.split_once("://").is_some_and(|(scheme, _)| !scheme.is_empty() && scheme.bytes().all(|b| b.is_ascii_alphabetic()))
}
