//! Profiles (WC-25a, `docs/design.md` §21): a site's promise about what it writes, as rules the checks apply.
//!
//! A profile is one field of the site, [`Site::profile`]: [`Profile::None`] (every site today, left out of the file) or
//! [`Profile::Onion`] (a hidden service for Tor, with no script and no other origin). Its rules are data here: each [`Rule`] has an
//! id, a sentence saying what it allows, and a check that finds what breaks it. A later profile is more data, not another code
//! path. Under a profile, breaking a rule is a problem while editing, and export and `serve` refuse the site.
//!
//! A profile proves what WebCraft writes and serves. It can't prove the operator's Tor, server or habits ([`ONION_LIMIT`]).
//!
//! Nothing here recurses over the tree: elements are visited with a stack, in document order.

use serde::{Deserialize, Serialize};

use crate::{Element, IslandSyntax, Site, Tag};

/// The Content-Security-Policy the onion profile writes into each page and `webcraft-cli serve` sends (§21.1 rule 4): nothing is
/// allowed but the site's own styles, pictures and fonts, and forms post to the site itself.
pub const ONION_CSP: &str =
    "default-src 'none'; style-src 'self'; img-src 'self'; font-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

/// What a profile can't promise, in the one sentence its description ends with (§21.1).
pub const ONION_LIMIT: &str = "It proves what WebCraft writes and serves; it can't prove your Tor, your server or your habits.";

/// The longest address a finding repeats, in characters.
const MAX_SHOWN: usize = 80;

/// Which profile a site holds itself to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Profile {
    /// No profile: the site is held to nothing beyond its own checks. The default, and left out of the file.
    #[default]
    None,
    /// A hidden service for Tor: no script, no other origin loaded, no sign-in on another origin, and the page's own policy.
    Onion,
}

impl Profile {
    /// Every profile, in the order the editor lists them.
    pub const ALL: [Profile; 2] = [Profile::None, Profile::Onion];

    /// Whether this is [`Profile::None`] (serde leaves it out of the file).
    pub fn is_none(&self) -> bool {
        matches!(self, Profile::None)
    }

    /// The word this profile has in a `.webcraft` file and in a command (`none`, `onion`).
    pub const fn word(self) -> &'static str {
        match self {
            Profile::None => "none",
            Profile::Onion => "onion",
        }
    }

    /// What the editor calls it.
    pub const fn name(self) -> &'static str {
        match self {
            Profile::None => "None",
            Profile::Onion => "Onion (Tor, no script)",
        }
    }

    /// The rules of this profile, in the order they are checked and shown. None has none.
    pub fn rules(self) -> &'static [Rule] {
        match self {
            Profile::None => &[],
            Profile::Onion => &ONION_RULES,
        }
    }
}

/// The id of a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuleId {
    /// No script is written, and none can run.
    NoScript,
    /// Nothing is loaded from another origin.
    NoOtherOrigin,
    /// No sign-in provider on another origin.
    NoClearnetSignIn,
}

impl RuleId {
    /// The id as it is written in a sentence and a file: `noScript`.
    pub const fn word(self) -> &'static str {
        match self {
            RuleId::NoScript => "noScript",
            RuleId::NoOtherOrigin => "noOtherOrigin",
            RuleId::NoClearnetSignIn => "noClearnetSignIn",
        }
    }
}

/// One rule of a profile: an id, what it allows, and the check that finds what breaks it.
#[derive(Clone, Copy)]
pub struct Rule {
    pub id: RuleId,
    /// What the rule allows, as one plain sentence.
    pub allows: &'static str,
    /// Adds a [`Finding`] for each thing in the site that breaks the rule, in document order.
    pub check: fn(&Site, &mut Vec<Finding>),
}

impl std::fmt::Debug for Rule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rule").field("id", &self.id).field("allows", &self.allows).finish()
    }
}

const ONION_RULES: [Rule; 3] = [
    Rule {
        id: RuleId::NoScript,
        allows: "No script runs: no code in the pages, no video player, no review layer, and the light and dark switch follows the reader's own setting with no button.",
        check: check_no_script,
    },
    Rule {
        id: RuleId::NoOtherOrigin,
        allows: "Nothing is loaded from another origin: pictures, fonts and styles come from the site's own files, and forms post to the site itself. Links to other sites are allowed, and listed.",
        check: check_no_other_origin,
    },
    Rule {
        id: RuleId::NoClearnetSignIn,
        allows: "No sign-in on another origin, which would send readers off Tor. Signing in needs an account kept on the site itself, which comes later.",
        check: check_no_clearnet_sign_in,
    },
];

/// One thing that breaks a rule of the site's profile. `page` is the page's slug, and `path` the element's place on it, as in
/// the checks; both are empty for what belongs to the site (a font, a sign-in provider).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub rule: RuleId,
    pub page: String,
    pub path: Vec<usize>,
    /// What breaks the rule, as a phrase that follows "page {page} has": `an HTML island that holds a script`.
    pub what: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.page.is_empty() {
            write!(f, "the site has {} ({})", self.what, self.rule.word())
        } else {
            write!(f, "page {:?} has {} ({})", self.page, self.what, self.rule.word())
        }
    }
}

/// Every finding of the site's profile, rule by rule, each rule's in document order; none for a site with no profile.
pub fn check(site: &Site) -> Vec<Finding> {
    let mut out = Vec::new();
    for rule in site.profile.rules() {
        (rule.check)(site, &mut out);
    }
    out
}

/// The first finding, which export and `serve` name when they refuse the site.
pub fn first(site: &Site) -> Option<Finding> {
    check(site).into_iter().next()
}

/// A link to another origin: it loads nothing until it is followed, so it is never a finding, but the editor lists each one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutsideLink {
    pub page: String,
    pub path: Vec<usize>,
    /// The address as the link has it.
    pub url: String,
}

impl Site {
    /// The links of the site's pages to other origins (an address with a scheme, or one that starts `//`), in page and document
    /// order. A link to a page of the site, or to a path on it, isn't one.
    pub fn outside_links(&self) -> Vec<OutsideLink> {
        let mut out = Vec::new();
        for page in &self.pages {
            walk(&page.body, &mut |el, path| {
                if let Tag::A { href: crate::Href::Url(url) } = &el.tag
                    && other_origin(url)
                {
                    out.push(OutsideLink { page: page.slug.clone(), path: path.to_vec(), url: url.clone() });
                }
            });
        }
        out
    }
}

/// Visits every element of `body` in document order with its path. A question for the client is not published, so it and what is
/// inside it are skipped.
fn walk<'a>(body: &'a [Element], visit: &mut dyn FnMut(&'a Element, &[usize])) {
    let mut stack: Vec<(&Element, Vec<usize>)> = body.iter().enumerate().rev().map(|(i, el)| (el, vec![i])).collect();
    while let Some((el, path)) = stack.pop() {
        if matches!(el.review, Some(crate::ReviewMark::Ask { .. })) {
            continue;
        }
        visit(el, &path);
        for (i, child) in el.children.iter().enumerate().rev() {
            let mut at = path.clone();
            at.push(i);
            stack.push((child, at));
        }
    }
}

fn finding(rule: RuleId, page: &str, path: &[usize], what: impl Into<String>) -> Finding {
    Finding { rule, page: page.to_owned(), path: path.to_vec(), what: what.into() }
}

/// An address, cut to a length a sentence can carry.
fn shown(address: &str) -> String {
    let mut out: String = address.chars().take(MAX_SHOWN).collect();
    if address.chars().count() > MAX_SHOWN {
        out.push('\u{2026}');
    }
    out
}

fn check_no_script(site: &Site, out: &mut Vec<Finding>) {
    let id = RuleId::NoScript;
    for page in &site.pages {
        if let Some(code) = &page.code {
            out.push(finding(
                id,
                &page.slug,
                &[],
                format!("{} code around its markup, which runs when the page is built into a project", code.syntax.name()),
            ));
        }
        walk(&page.body, &mut |el, path| match &el.tag {
            Tag::Island { syntax: IslandSyntax::Html, source } => {
                if let Some(why) = html_script(source) {
                    out.push(finding(id, &page.slug, path, format!("an HTML island that {why}")));
                }
            }
            // Code in any other language is turned into pages by a build, and nothing here can say it writes no script.
            Tag::Island { syntax, .. } => {
                out.push(finding(id, &page.slug, path, format!("{} code WebCraft can't check, which may write script", syntax.name())))
            }
            Tag::Video { .. } => out.push(finding(id, &page.slug, path, "a video, whose player is another origin's script")),
            _ => {}
        });
    }
}

fn check_no_other_origin(site: &Site, out: &mut Vec<Finding>) {
    let id = RuleId::NoOtherOrigin;
    for page in &site.pages {
        walk(&page.body, &mut |el, path| match &el.tag {
            Tag::Img { src, .. } if other_origin(src) => {
                out.push(finding(id, &page.slug, path, format!("an image loaded from another origin ({})", shown(src))));
            }
            Tag::Form { action, .. } if other_origin(action) => {
                out.push(finding(id, &page.slug, path, format!("a form that posts to another origin ({})", shown(action))));
            }
            Tag::Island { syntax: IslandSyntax::Html, source } => {
                for what in html_other_origin(source) {
                    out.push(finding(id, &page.slug, path, format!("an HTML island that loads {what}")));
                }
            }
            _ => {}
        });
    }
    for font in &site.fonts {
        for file in &font.files {
            if other_origin(&file.src) {
                out.push(finding(id, "", &[], format!("the font file {} on another origin", shown(&file.src))));
            }
        }
    }
}

fn check_no_clearnet_sign_in(site: &Site, out: &mut Vec<Finding>) {
    // Local accounts are kept on the site itself (§21.3); every other kind signs in on another origin.
    for provider in site.backend.auth.iter().filter(|p| !p.is_local()) {
        out.push(finding(
            RuleId::NoClearnetSignIn,
            "",
            &[],
            format!("the sign-in {:?} on another origin, which would send readers off Tor", provider.label),
        ));
    }
}

/// Whether `address` names another origin: it has a scheme (a `:` before any `/`, `?` or `#`, so `data:` counts), or starts `//`
/// (or `\\`, which a browser reads the same). A path or a bare file name is the site's own.
pub(crate) fn other_origin(address: &str) -> bool {
    // A browser skips these inside an address, so `java\nscript:` and ` //host` are what they look like.
    let text: String = address.trim_start().chars().filter(|c| !c.is_ascii_whitespace() && !c.is_control()).collect();
    if text.starts_with("//") || text.starts_with("\\\\") || text.starts_with("/\\") || text.starts_with("\\/") {
        return true;
    }
    let head = text.find(['/', '?', '#', '\\']).unwrap_or(text.len());
    text.get(..head).is_some_and(|h| h.contains(':'))
}

/// Why an HTML island's source writes script, as a phrase, or `None`.
fn html_script(source: &str) -> Option<&'static str> {
    if source.to_ascii_lowercase().contains("<script") {
        return Some("holds a script");
    }
    for tag in tags(source) {
        for (name, value) in &tag.attrs {
            if name.len() > 2 && name.starts_with("on") {
                return Some("has an event handler attribute");
            }
            let value: String = value.trim_start().chars().filter(|c| !c.is_ascii_whitespace() && !c.is_control()).collect();
            if value.to_ascii_lowercase().starts_with("javascript:") {
                return Some("has an address that runs script");
            }
        }
    }
    None
}

/// What an HTML island loads from another origin, as a phrase for each.
fn html_other_origin(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for tag in tags(source) {
        // A link to another site loads nothing until it is followed; `link` loads a stylesheet or the like, so it is judged.
        let loads = |name: &str| match name {
            "src" | "poster" | "data" | "action" | "formaction" => tag.name != "a" && tag.name != "area",
            "href" => tag.name == "link",
            _ => false,
        };
        for (name, value) in &tag.attrs {
            if loads(name) && other_origin(value) {
                out.push(format!("{} from another origin ({})", tag.name, shown(value)));
            } else if name == "srcset" && value.split(',').filter_map(|c| c.split_whitespace().next()).any(other_origin) {
                out.push(format!("{} pictures from another origin", tag.name));
            }
        }
    }
    out
}

/// One start tag of an HTML island: its name and attributes, both lowercased names, values as written.
struct HtmlTag {
    name: String,
    attrs: Vec<(String, String)>,
}

/// The start tags of `source`, in order. Tag soup is read as a browser would near enough for these checks: a name of letters,
/// digits and `-`, attributes with quoted or bare values, anything unterminated ending at the end of the text. It is bounded
/// by the island's own cap ([`crate::MAX_ISLAND_BYTES`]).
fn tags(source: &str) -> Vec<HtmlTag> {
    let bytes = source.as_bytes();
    let text = |from: usize, to: usize| String::from_utf8_lossy(bytes.get(from..to).unwrap_or_default()).into_owned();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes.get(i) != Some(&b'<') || !bytes.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
            i += 1;
            continue;
        }
        i += 1;
        let start = i;
        while bytes.get(i).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-') {
            i += 1;
        }
        let mut tag = HtmlTag { name: text(start, i).to_ascii_lowercase(), attrs: Vec::new() };
        loop {
            while bytes.get(i).is_some_and(|b| b.is_ascii_whitespace() || *b == b'/') {
                i += 1;
            }
            match bytes.get(i) {
                None => break,
                Some(b'>') => {
                    i += 1;
                    break;
                }
                Some(_) => {}
            }
            let start = i;
            while bytes.get(i).is_some_and(|b| !b.is_ascii_whitespace() && !matches!(b, b'=' | b'>' | b'/')) {
                i += 1;
            }
            let name = text(start, i).to_ascii_lowercase();
            while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
                i += 1;
            }
            let mut value = String::new();
            if bytes.get(i) == Some(&b'=') {
                i += 1;
                while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
                    i += 1;
                }
                match bytes.get(i) {
                    Some(&q) if q == b'"' || q == b'\'' => {
                        i += 1;
                        let start = i;
                        while bytes.get(i).is_some_and(|b| *b != q) {
                            i += 1;
                        }
                        value = text(start, i);
                        i += 1;
                    }
                    _ => {
                        let start = i;
                        while bytes.get(i).is_some_and(|b| !b.is_ascii_whitespace() && *b != b'>') {
                            i += 1;
                        }
                        value = text(start, i);
                    }
                }
            }
            if name.is_empty() {
                // A stray `=` or quote: step over it so the loop always moves.
                i += 1;
            } else {
                tag.attrs.push((name, value));
            }
        }
        out.push(tag);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_with_a_scheme_or_slashes_is_another_origin_and_a_path_is_not() {
        for other in [
            "https://a.example/x.png",
            "//a.example/x",
            "data:image/png;base64,AAAA",
            "  HTTP://a",
            "java\nscript:alert(1)",
            "\\\\a\\x",
            "mailto:a@b",
        ] {
            assert!(other_origin(other), "{other}");
        }
        for own in ["", "x.png", "images/x.png", "/x.png", "./x.png", "../x.png", "x.png?v=1:2", "#top", "?q=a:b", "a/b:c"] {
            assert!(!other_origin(own), "{own}");
        }
    }

    #[test]
    fn the_tag_reader_finds_names_and_values_in_tag_soup() {
        let found = tags("<p>hi <IMG SRC=a.png alt='x y'/><a href=\"u\" onclick = go()>t</a> <b");
        let names: Vec<&str> = found.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["p", "img", "a", "b"]);
        assert_eq!(found[1].attrs, [("src".to_owned(), "a.png".to_owned()), ("alt".to_owned(), "x y".to_owned())]);
        assert_eq!(found[2].attrs[1].0, "onclick");
    }

    #[test]
    fn a_broken_tag_never_loops_or_panics() {
        for text in ["<", "<a", "<a =", "<a b=\"", "<a b='c", "<a >>= =\"", "<<<a<a<a", "<a/ / ="] {
            let _ = tags(text);
        }
    }
}
