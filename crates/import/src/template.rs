//! Vue single-file components, Svelte components and Astro components read into the tree `jsx` makes
//! (`docs/design.md` §12.1 item 3, WC-14d1 and WC-14d2).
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
//!   `<slot />` or `{@render children?.()}` is the slot (`Jx::Slot`);
//! - Astro (WC-14d2): the front matter between two lines `---` is the script; `{…}` in text and in attributes is
//!   JavaScript with JSX inside, so the scanner that finds the end of one enters markup where an expression may
//!   start; an attribute that is not static text (`attr={…}`, `{…spread}`, `class:list`, `set:html`, `client:*`)
//!   makes the element an island as a whole; a `<script>` is an island and a top-level `<style>` is read into
//!   the stylesheet (scoped unless `is:global`). A component whose markup is a whole document is a layout
//!   ([`Sfc::layout`]): the project follows it for a page that is nothing but the layout's tag.
//!
//! Input is hostile. A file over [`MAX_PARSE_BYTES`] isn't read; elements and blocks nest at most
//! [`MAX_NESTING`] deep; no walk recurses, every loop advances, and the whole read runs on the thread `oxc`
//! needs (`jsx::sized`), since each expression is checked by it. Nothing is run or evaluated.

use std::collections::HashMap;

use crate::jsx::{self, Import, Jx, MAX_NESTING, MAX_PARSE_BYTES, Span, slice};

/// The most notes (what couldn't be kept, and why) one file gives.
const MAX_NOTES: usize = 64;

/// The language of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dialect {
    Vue,
    Svelte,
    Astro,
    /// Eleventy's Nunjucks (WC-14e1).
    Nunjucks,
    /// Liquid, as Jekyll and Eleventy read it (WC-14e1).
    Liquid,
    /// Markup with no delimiters at all: a Jekyll page with no front matter, which Jekyll copies as it is.
    Static,
    /// Hugo's Go templates (WC-14e2): `{{ … }}` with `{{-` and `-}}`, strings `"…"`, `` `…` `` and `'c'`.
    GoTemplate,
    /// Jinja, as askama reads it (WC-14e2): Nunjucks' rules, and `match`, `let`, the whitespace marks `+` and `~`.
    Jinja,
}

impl Dialect {
    /// The languages of the template systems, whose files are layouts and pages with front matter.
    pub(crate) fn is_template(self) -> bool {
        matches!(self, Dialect::Nunjucks | Dialect::Liquid | Dialect::Static | Dialect::GoTemplate | Dialect::Jinja)
    }

    /// Whether `{{`, `{%` (and `{#`) mean something.
    fn delimited(self) -> bool {
        matches!(self, Dialect::Nunjucks | Dialect::Liquid | Dialect::GoTemplate | Dialect::Jinja)
    }

    /// Nunjucks and Jinja: `{% extends %}` and `{% block %}`, `{# #}` comments, strings that take a backslash.
    fn jinja_like(self) -> bool {
        matches!(self, Dialect::Nunjucks | Dialect::Jinja)
    }
}

/// One `<script>` block.
#[derive(Clone, Debug)]
pub(crate) struct Script {
    /// From `<script` to the end of `</script>`; for Astro's front matter, from the first `---` to the end of
    /// the closing one.
    pub whole: Span,
    /// What the block holds: between the tags (Astro: between the two lines `---`).
    pub content: Span,
    pub imports: Vec<Import>,
    /// Astro's front matter: the `const name = "text";` statements it opens with, after its imports.
    pub consts: Vec<ConstDecl>,
    /// Astro's front matter: the `const { … } = Astro.props;` statements it opens with.
    pub props: Vec<PropsDecl>,
}

/// `const name = "text";` in Astro's front matter.
#[derive(Clone, Debug)]
pub(crate) struct ConstDecl {
    pub name: String,
    pub value: String,
    /// The statement, without the line break after it.
    pub span: Span,
}

/// `const { a, b } = Astro.props;` in Astro's front matter, where an entry may rename its prop (`title: heading`).
#[derive(Clone, Debug)]
pub(crate) struct PropsDecl {
    /// The props it takes, as the tag that uses the file names them.
    pub names: Vec<String>,
    /// What the file calls each of [`PropsDecl::names`], in the same order: the name itself, or the new name
    /// after `:`.
    pub locals: Vec<String>,
    pub span: Span,
}

/// What a tag gives a component as one attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PropValue {
    /// A string: `title="Home"`.
    Text(String),
    /// A name: `title={title}`.
    Ident(String),
    /// Anything else.
    Other,
}

/// One attribute of a component's tag.
#[derive(Clone, Debug)]
pub(crate) struct Prop {
    pub name: String,
    pub value: PropValue,
}

/// What is read of a layout: an Astro component whose markup is a whole document.
#[derive(Clone, Debug)]
pub(crate) struct Layout {
    pub lang: Option<String>,
    /// The `href`s of the stylesheets its head links, in order.
    pub links: Vec<String>,
    pub title: Title,
    /// What its `<body>` holds.
    pub body: Vec<Jx>,
    /// The props it takes, as the tag names them.
    pub takes: Vec<String>,
}

/// What a layout's `<title>` holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Title {
    None,
    Text(String),
    /// `{name}`, a prop the layout takes.
    Prop(String),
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
    /// Astro: when the markup is one component's tag, the attributes it was given.
    pub root_props: Option<Vec<Prop>>,
    /// Astro: when the markup is one component's tag with a closing tag, its opening tag and its closing tag.
    pub root_tag: Option<(Span, Span)>,
    /// The template languages: the front matter.
    pub front: Option<Front>,
    /// Nunjucks and Jinja: the layout a page `{% extends %}`, when it names one as a string.
    pub extends: Option<String>,
    /// Jinja: the files its `{% include %}` tags name as strings.
    pub includes: Vec<String>,
    /// Jinja and Go: the tags that frame the markup and are no code (`{% extends %}`, the title block, the tags of
    /// the content block; `{{ define "main" }}` and its `{{ end }}`), whole.
    pub skeleton: Vec<Span>,
    /// The markup is what the file's content container holds (Jinja's `{% block content %}` of a page that
    /// extends, Go's `{{ define "main" }}`), not the whole file.
    pub container: bool,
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
    pub(crate) fn line_start(&self, at: usize) -> usize {
        let before = self.text.get(..at).unwrap_or("");
        let line = before.rfind('\n').map_or(0, |i| i.saturating_add(1));
        if before.get(line..).is_some_and(|lead| lead.bytes().all(|b| b == b' ' || b == b'\t')) { line } else { at }
    }

    /// What the file holds besides its markup. `drops_import` says which imports need no code (components that
    /// were followed, stylesheets); `drops_style` which style blocks were read; `drops_const` which of Astro's
    /// `const name = "text";` statements are no code (a prop that went to a layout, and nothing else). A script
    /// left with nothing is dropped whole; for Svelte a component that takes its children
    /// (`let { children } = $props();`) and for Astro one that takes `const { … } = Astro.props;` is code-free too
    /// when `allow_props`.
    pub(crate) fn plan(
        &self,
        drops_import: &dyn Fn(&Import) -> bool,
        drops_style: &dyn Fn(usize) -> bool,
        allow_props: bool,
        drops_const: &dyn Fn(&str) -> bool,
    ) -> Plan {
        let mut dropped: Vec<Span> = Vec::new();
        if let Some(front) = self.front.as_ref().filter(|f| f.whole.0 < f.whole.1) {
            dropped.push(front.whole);
        }
        for script in &self.scripts {
            let mut parts: Vec<Span> = script.imports.iter().filter(|i| drops_import(i)).map(|i| i.span).collect();
            if self.dialect == Dialect::Astro {
                parts.extend(script.consts.iter().filter(|c| drops_const(&c.name)).map(|c| c.span));
                if allow_props {
                    parts.extend(script.props.iter().map(|p| p.span));
                }
            }
            parts.sort_unstable();
            let rest = crate::project::without(&self.text, script.content.0, script.content.1, &parts);
            let squashed: String = rest.split_whitespace().collect();
            let props =
                allow_props && self.dialect == Dialect::Svelte && (squashed == "let{children}=$props();" || squashed == "let{children}=$props()");
            if rest.trim().is_empty() || props {
                dropped.push(script.whole);
            } else {
                // A statement on a line of its own goes with the indentation before it.
                dropped.extend(parts.into_iter().map(|(start, end)| (self.line_start(start), end)));
            }
        }
        for (i, style) in self.styles.iter().enumerate() {
            if drops_style(i) {
                dropped.push(style.whole);
            }
        }
        dropped.sort_unstable();
        let mut cuts = dropped.clone();
        cuts.extend(self.skeleton.iter().copied());
        cuts.push(self.markup);
        cuts.sort_unstable();
        let rest = crate::project::without(&self.text, 0, self.text.len(), &cuts);
        Plan { dropped, code: !rest.trim().is_empty() }
    }

    /// Whether the markup of an Astro file is a whole document: a layout, or a page that is no component.
    pub(crate) fn is_document(&self) -> bool {
        (self.dialect == Dialect::Astro || self.dialect.is_template())
            && self.nodes.iter().any(|n| matches!(n, Jx::El { name, .. } if name == "html"))
    }

    /// What an Astro layout is, when everything its markup holds can be read: `<html>` with at most a `lang`,
    /// a `<head>` and a `<body>` with no attribute; in the head only elements with static attributes, a
    /// `<title>` that is text or `{name}` of a prop the file takes, and the stylesheets it links. Anything else
    /// there (a script, a component, an expression) is code, and `None`: the layout can't be followed without
    /// losing it. What `<body>` holds is left for the project to expand.
    pub(crate) fn layout(&self) -> Option<Layout> {
        self.layout_why().ok()
    }

    /// [`Sfc::layout`], with the reason when the markup isn't one a layout can be followed from.
    pub(crate) fn layout_why(&self) -> Result<Layout, String> {
        let shape = || "its markup isn't `<html>` (with at most a `lang`) holding a `<head>` and a `<body>` with no attributes".to_owned();
        let code = || "its head holds code or an element that isn't read".to_owned();
        let [Jx::El { name, attrs, kids, .. }] = self.nodes.as_slice() else { return Err(shape()) };
        if name != "html" || attrs.iter().any(|(k, _)| k != "lang") {
            return Err(shape());
        }
        let lang = attrs.iter().find(|(k, _)| k == "lang").map(|(_, v)| v.clone());
        let parts: Vec<&Jx> = kids.iter().filter(|k| !is_blank(k)).collect();
        let [Jx::El { name: head_name, attrs: head_attrs, kids: head, .. }, Jx::El { name: body_name, attrs: body_attrs, kids: body, .. }] =
            parts.as_slice()
        else {
            return Err(shape());
        };
        if head_name != "head" || body_name != "body" || !head_attrs.is_empty() || !body_attrs.is_empty() {
            return Err(shape());
        }
        let takes = self.takes();
        let mut links = Vec::new();
        let mut title = None;
        let mut todo: Vec<&Jx> = head.iter().rev().collect();
        while let Some(node) = todo.pop() {
            match node {
                Jx::Text(_) => {}
                Jx::El { name, attrs, kids, .. } => match name.as_str() {
                    "title" => {
                        if title.is_some() {
                            return Err("it has more than one <title>".to_owned());
                        }
                        title = Some(self.title_of(kids, &takes).ok_or_else(|| {
                            if self.mentions_a_prop(kids, &takes) {
                                "a prop it takes stands somewhere other than alone in its <title>".to_owned()
                            } else {
                                "its <title> holds more than the page's title".to_owned()
                            }
                        })?);
                    }
                    "link" => {
                        let value = |wanted: &str| attrs.iter().find(|(k, _)| k == wanted).map(|(_, v)| v.as_str());
                        if value("rel").is_some_and(|r| r.split_ascii_whitespace().any(|t| t.eq_ignore_ascii_case("stylesheet")))
                            && let Some(href) = value("href")
                        {
                            links.push(href.to_owned());
                        }
                    }
                    _ => todo.extend(kids.iter().rev()),
                },
                Jx::Frag(kids) => todo.extend(kids.iter().rev()),
                Jx::Island { .. } | Jx::Slot { .. } | Jx::Use { .. } => return Err(code()),
            }
        }
        let takes = takes.iter().map(|(name, _)| (*name).to_owned()).collect();
        Ok(Layout { lang, links, title: title.unwrap_or(Title::None), body: body.clone(), takes })
    }

    /// Whether any expression among `kids` names a prop the file takes, by the file's name for it.
    pub(crate) fn mentions_a_prop(&self, kids: &[Jx], takes: &[(&str, &str)]) -> bool {
        let mut todo: Vec<&Jx> = kids.iter().collect();
        while let Some(node) = todo.pop() {
            match node {
                Jx::Island { span, .. } => {
                    let code = slice(&self.text, *span);
                    if takes.iter().any(|(_, local)| names_word(code, local)) {
                        return true;
                    }
                }
                Jx::El { kids, .. } | Jx::Frag(kids) => todo.extend(kids.iter()),
                Jx::Use { kids, .. } => todo.extend(kids.iter()),
                Jx::Text(_) | Jx::Slot { .. } => {}
            }
        }
        false
    }

    /// The props the file takes, as (the tag's name for each, the file's name for it).
    pub(crate) fn takes(&self) -> Vec<(&str, &str)> {
        self.scripts
            .iter()
            .flat_map(|s| s.props.iter())
            .flat_map(|p| p.names.iter().zip(&p.locals))
            .map(|(name, local)| (name.as_str(), local.as_str()))
            .collect()
    }

    /// What a `<title>` holds, when it is text or one `{name}` of a prop the file takes.
    fn title_of(&self, kids: &[Jx], takes: &[(&str, &str)]) -> Option<Title> {
        let parts: Vec<&Jx> = kids.iter().filter(|k| !is_blank(k)).collect();
        match parts.as_slice() {
            [] => Some(Title::None),
            [Jx::Island { span, expr: true }] if self.dialect.is_template() => {
                title_expr(self.dialect, slice(&self.text, *span)).then(|| Title::Prop("title".to_owned()))
            }
            [Jx::Island { span, expr: true }] => {
                let name = slice(&self.text, *span).strip_prefix('{')?.strip_suffix('}')?.trim();
                takes.iter().find(|(_, local)| *local == name).map(|(prop, _)| Title::Prop((*prop).to_owned()))
            }
            many if many.iter().all(|k| matches!(k, Jx::Text(_))) => {
                Some(Title::Text(kids.iter().filter_map(|k| if let Jx::Text(t) = k { Some(t.as_str()) } else { None }).collect()))
            }
            _ => None,
        }
    }
}

/// Text that is only white space.
fn is_blank(node: &Jx) -> bool {
    matches!(node, Jx::Text(t) if t.bytes().all(is_ws))
}

/// Reads a file. The error is why it can't be read as a component, as a sentence fragment.
pub(crate) fn read(text: &str, dialect: Dialect) -> Result<Sfc, String> {
    if text.len() > MAX_PARSE_BYTES {
        return Err(format!("it is over {} KiB, more than is read as code", MAX_PARSE_BYTES / 1024));
    }
    jsx::sized(text.len(), || build(text, dialect))
}

/// A Nunjucks, Liquid or static markup file: its front matter, its delimited regions (all found and paired in
/// one pass), then the markup.
fn build_template(text: &str, dialect: Dialect) -> Result<Sfc, String> {
    let front = match dialect {
        Dialect::Nunjucks | Dialect::Liquid => read_front(text, dialect == Dialect::Nunjucks)?,
        Dialect::GoTemplate => read_hugo_front(text)?,
        _ => None,
    };
    let start = front.as_ref().map_or(0, |f| f.whole.1);
    let mut regions = if dialect.delimited() { lex(text, dialect, start)? } else { Vec::new() };
    if dialect.delimited() {
        match_blocks(text, dialect, &mut regions)?;
    }
    // A page that extends a layout shows only its blocks: its markup is what `{% block content %}` holds. A Go
    // template's is what `{{ define "main" }}` holds.
    let mut limit = text.len();
    let mut from = start;
    let mut extends = None;
    let mut skeleton: Vec<Span> = Vec::new();
    let mut container = false;
    let mut front = front;
    let block_named = |r: &Region, word: &str, arg: &str| r.depth == 0 && slice(text, r.name) == word && block_argument(text, r) == arg;
    if dialect.jinja_like()
        && let Some(tag) = regions.iter().find(|r| r.role == Role::Setup && r.depth == 0 && slice(text, r.name) == "extends")
    {
        extends = quoted_argument(slice(text, (tag.name.1, tag.end.saturating_sub(2))));
        let content = regions.iter().find_map(|r| match r.role {
            Role::Open(close) if block_named(r, "block", "content") => regions.get(close).map(|c| (*r, *c)),
            _ => None,
        });
        if let Some((open, close)) = content {
            (from, limit) = (open.end, close.start);
            container = true;
        }
        if dialect == Dialect::Jinja && extends.is_some() {
            skeleton.push((tag.start, tag.end));
            if let Some((open, close)) = content {
                skeleton.push((open.start, open.end));
                skeleton.push((close.start, close.end));
            }
            // The title block, when it holds only text, is the page's title.
            let title = regions.iter().find_map(|r| match r.role {
                Role::Open(close) if block_named(r, "block", "title") => regions.get(close).map(|c| (*r, *c)),
                _ => None,
            });
            if let Some((open, close)) = title {
                let plain = !regions.iter().any(|r| r.start >= open.end && r.end <= close.start);
                let inside = slice(text, (open.end, close.start));
                if plain && !inside.contains('<') {
                    skeleton.push((open.start, close.end));
                    let value = craft_html::unescape(inside.trim());
                    front = Some(Front { title: Some(value).filter(|t| !t.is_empty()), ..Front::default() });
                }
            }
            skeleton.sort_unstable();
        }
    }
    if dialect == Dialect::GoTemplate {
        let main = regions.iter().find_map(|r| match r.role {
            Role::Open(close)
                if r.depth == 0 && slice(text, r.name) == "define" && block_argument(text, r).replace(char::is_whitespace, "") == "\"main\"" =>
            {
                regions.get(close).map(|c| (*r, *c))
            }
            _ => None,
        });
        if let Some((open, close)) = main {
            (from, limit) = (open.end, close.start);
            container = true;
            skeleton = vec![(open.start, open.end), (close.start, close.end)];
        }
    }
    let includes: Vec<String> = if dialect == Dialect::Jinja {
        regions
            .iter()
            .filter(|r| r.role == Role::Single && slice(text, r.name) == "include")
            .filter_map(|r| quoted_argument(block_argument(text, r)))
            .collect()
    } else {
        Vec::new()
    };
    let regions_have_extends =
        dialect == Dialect::Jinja && regions.iter().any(|r| r.role == Role::Setup && r.depth == 0 && slice(text, r.name) == "extends");
    let mut read = scan(text, dialect, &[], from, regions, limit)?;
    if dialect == Dialect::Jinja && extends.is_none() && regions_have_extends {
        read.notes.push((
            "the `{% extends %}`".to_owned(),
            "it doesn't name its template in quotes, so the template can't be told from a part and is not read as a page".to_owned(),
        ));
    }
    if container && read.region.0 >= read.region.1 {
        // A container with no markup holds the marker where it is empty, not at the end of the file.
        (read.region, read.markup) = ((from, from), (from, from));
    }
    Ok(Sfc {
        text: text.to_owned(),
        dialect,
        scripts: Vec::new(),
        styles: Vec::new(),
        nodes: read.nodes,
        region: read.region,
        markup: read.markup,
        lone: read.lone,
        notes: read.notes,
        root_props: None,
        root_tag: None,
        front,
        extends,
        includes,
        skeleton,
        container,
    })
}

/// `"text"` or `'text'`, alone, as what a tag is given: the text.
fn quoted_argument(rest: &str) -> Option<String> {
    let rest = rest.trim().trim_end_matches(['-', '+', '~']).trim();
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let inner = rest.strip_prefix(quote)?.strip_suffix(quote)?;
    (!inner.contains([quote, '\\'])).then(|| inner.to_owned())
}

/// The word after the name of a tag: `content` in `{% block content %}`.
fn block_argument<'t>(text: &'t str, r: &Region) -> &'t str {
    slice(text, (r.name.1, r.end.saturating_sub(2))).trim().trim_end_matches(['-', '+', '~']).trim()
}

fn build(text: &str, dialect: Dialect) -> Result<Sfc, String> {
    if dialect.is_template() {
        return build_template(text, dialect);
    }
    // Astro's front matter is its one script; the markup follows it.
    let front = if dialect == Dialect::Astro { front_matter(text)? } else { None };
    let start = front.map_or(0, |(whole, _)| whole.1);
    // First read: where the blocks are. Second: the same read, now knowing which names the scripts import, so
    // that a hyphenated tag can be the component of that name.
    let first = scan(text, dialect, &[], start, Vec::new(), text.len())?;
    let mut scripts = Vec::new();
    if let Some((whole, content)) = front {
        let parsed = jsx::parse(slice(text, content), true).map_err(|why| format!("its front matter can't be read ({why})"))?;
        let imports = shifted(parsed.imports, content.0);
        let (consts, props) = front_statements(text, content, &imports);
        scripts.push(Script { whole, content, imports, consts, props });
    }
    for raw in first.blocks.iter().filter(|b| b.kind == BlockKind::Script) {
        let lang = raw.attr("lang");
        let tsx = matches!(lang, Some("ts" | "tsx"));
        let parsed = jsx::parse(slice(text, raw.content), tsx).map_err(|why| format!("a <script> block can't be read ({why})"))?;
        let imports = shifted(parsed.imports, raw.content.0);
        scripts.push(Script { whole: raw.whole, content: raw.content, imports, consts: Vec::new(), props: Vec::new() });
    }
    let read = if dialect == Dialect::Astro {
        first
    } else {
        let bindings: Vec<(String, String)> = scripts
            .iter()
            .flat_map(|s| s.imports.iter())
            .flat_map(|i| i.bindings.iter())
            .filter(|b| b.imported.as_deref() != Some("*"))
            .map(|b| (crate::project::kebab(&b.local), b.local.clone()))
            .collect();
        scan(text, dialect, &bindings, start, Vec::new(), text.len())?
    };
    let styles = read
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Style)
        .map(|raw| {
            let why_not = style_problem(raw, slice(text, raw.content));
            let scoped = match dialect {
                Dialect::Vue => raw.attr("scoped").is_some(),
                Dialect::Svelte => true,
                Dialect::Astro => raw.attr("is:global").is_none(),
                Dialect::Nunjucks | Dialect::Liquid | Dialect::Static | Dialect::GoTemplate | Dialect::Jinja => false,
            };
            Style { whole: raw.whole, content: raw.content, readable: why_not.is_none(), why_not, scoped }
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
        root_props: read.root_props,
        root_tag: read.root_tag,
        front: None,
        extends: None,
        includes: Vec::new(),
        skeleton: Vec::new(),
        container: false,
    })
}

/// `imports`, parsed from a piece of the file that starts at `shift`, as spans of the whole file.
fn shifted(imports: Vec<Import>, shift: usize) -> Vec<Import> {
    imports
        .into_iter()
        .map(|mut i| {
            i.span = (i.span.0.saturating_add(shift), i.span.1.saturating_add(shift));
            i
        })
        .collect()
}

/// The front matter of an Astro file: the whole of it (both fences, without the line break after the closing
/// one) and what lies between them. `None` when the file doesn't open with a line `---`; an error when the
/// fence is never closed.
fn front_matter(text: &str) -> Result<Option<(Span, Span)>, String> {
    fenced(text, "---")
}

/// [`front_matter`] for any fence (`+++` for Hugo's TOML).
fn fenced(text: &str, fence: &str) -> Result<Option<(Span, Span)>, String> {
    let first_end = text.find('\n').unwrap_or(text.len());
    if text.get(..first_end).map(str::trim_end) != Some(fence) {
        return Ok(None);
    }
    let content_start = first_end.saturating_add(1).min(text.len());
    let mut line = content_start;
    loop {
        let end = text.get(line..).and_then(|t| t.find('\n')).map_or(text.len(), |e| line.saturating_add(e));
        let this = text.get(line..end).unwrap_or("").trim_end();
        if this == fence {
            return Ok(Some(((0, line.saturating_add(fence.len())), (content_start, line))));
        }
        if end >= text.len() {
            return Err(format!("its front matter has no closing `{fence}`"));
        }
        line = end.saturating_add(1);
    }
}

/// The statements Astro's front matter opens with that say nothing a page needs code for: its imports (spans
/// known), `const name = "text";` and `const { a, b } = Astro.props;`. It stops at the first statement that is
/// anything else. Must run on a thread made by [`jsx::sized`].
fn front_statements(text: &str, content: Span, imports: &[Import]) -> (Vec<ConstDecl>, Vec<PropsDecl>) {
    let (mut consts, mut props) = (Vec::new(), Vec::new());
    let mut i = content.0;
    loop {
        while i < content.1 && text.as_bytes().get(i).copied().is_some_and(is_ws) {
            i = i.saturating_add(1);
        }
        if i >= content.1 {
            break;
        }
        if let Some(import) = imports.iter().find(|m| m.span.0 == i && m.span.1 > i) {
            i = import.span.1;
            continue;
        }
        match const_statement(text, i, content.1) {
            Some(Statement::Const(decl)) => {
                i = decl.span.1;
                consts.push(decl);
            }
            Some(Statement::Props(decl)) => {
                i = decl.span.1;
                props.push(decl);
            }
            None => break,
        }
    }
    (consts, props)
}

enum Statement {
    Const(ConstDecl),
    Props(PropsDecl),
}

/// Whether `code` holds `name` as a whole word: not part of a longer name, and not a property (`a.name`).
fn names_word(code: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let bytes = code.as_bytes();
    let mut from = 0usize;
    while let Some(at) = code.get(from..).and_then(|rest| rest.find(name)).map(|i| i.saturating_add(from)) {
        let end = at.saturating_add(name.len());
        let before = at.checked_sub(1).and_then(|i| bytes.get(i)).copied();
        let after = bytes.get(end).copied();
        if !before.is_some_and(|b| is_ident(b) || b == b'.') && !after.is_some_and(is_ident) {
            return true;
        }
        from = end;
    }
    false
}

/// Whether `name` is a plain name: letters, digits, `_` and `$`, not starting with a digit.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(is_ident) && !name.starts_with(|c: char| c.is_ascii_digit())
}

/// The statement of Astro's front matter that starts at `start`, if it is `const name = "text";` or
/// `const { a, b } = Astro.props;`, written plainly: an entry may rename its prop (`a: b`), but has no type,
/// default or computed value.
fn const_statement(text: &str, start: usize, end: usize) -> Option<Statement> {
    let at = |p: usize| if p < end { text.as_bytes().get(p).copied().unwrap_or(0) } else { 0 };
    let skip = |mut p: usize| {
        while p < end && is_ws(at(p)) {
            p = p.saturating_add(1);
        }
        p
    };
    // Where the statement ends: a `;`, or a line break that the next statement follows.
    let stop = |mut p: usize| -> Option<usize> {
        while matches!(at(p), b' ' | b'\t') {
            p = p.saturating_add(1);
        }
        if at(p) == b';' {
            return Some(p.saturating_add(1));
        }
        let next = skip(p);
        if next >= end {
            return Some(p);
        }
        (matches!(at(p), b'\n' | b'\r') && (is_ident(at(next)) || at(next) == b'}')).then_some(p)
    };
    if !text.get(start..end)?.starts_with("const") {
        return None;
    }
    let mut p = start.saturating_add(5);
    if !(is_ws(at(p)) || at(p) == b'{') {
        return None;
    }
    p = skip(p);
    if at(p) == b'{' {
        let close = text.get(p..end)?.find('}')?.saturating_add(p);
        let inner = text.get(p.saturating_add(1)..close)?;
        let mut entries: Vec<&str> = inner.split(',').map(str::trim).collect();
        if entries.last().is_some_and(|e| e.is_empty()) {
            entries.pop();
        }
        let mut names = Vec::new();
        let mut locals = Vec::new();
        for entry in &entries {
            let (name, local) = match entry.split_once(':') {
                Some((name, local)) => (name.trim(), local.trim()),
                None => (*entry, *entry),
            };
            if !is_plain_name(name) || !is_plain_name(local) {
                return None;
            }
            names.push(name.to_owned());
            locals.push(local.to_owned());
        }
        if names.is_empty() {
            return None;
        }
        p = skip(close.saturating_add(1));
        if at(p) != b'=' {
            return None;
        }
        p = skip(p.saturating_add(1));
        let source = "Astro.props";
        if !text.get(p..end)?.starts_with(source) {
            return None;
        }
        p = p.saturating_add(source.len());
        if is_ident(at(p)) || at(p) == b'.' {
            return None;
        }
        return Some(Statement::Props(PropsDecl { names, locals, span: (start, stop(p)?) }));
    }
    let name_start = p;
    while is_ident(at(p)) {
        p = p.saturating_add(1);
    }
    let name = text.get(name_start..p)?;
    if !is_plain_name(name) {
        return None;
    }
    p = skip(p);
    if at(p) != b'=' {
        return None;
    }
    p = skip(p.saturating_add(1));
    let quote = at(p);
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let mut k = p.saturating_add(1);
    loop {
        match at(k) {
            0 | b'\n' => return None,
            b'\\' => k = k.saturating_add(2),
            c if c == quote => break,
            _ => k = k.saturating_add(1),
        }
    }
    let literal = text.get(p..=k)?;
    let value = jsx::expression(literal, false).ok()??;
    Some(Statement::Const(ConstDecl { name: name.to_owned(), value, span: (start, stop(k.saturating_add(1))?) }))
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
    // Astro: the block is written into the page as it stands, or takes values from the page's code.
    if raw.attr("is:inline").is_some() {
        return Some("it is written into the page as it stands (`is:inline`)".to_owned());
    }
    if raw.attrs.iter().any(|(name, _)| name == "define:vars") {
        return Some("it takes values from the page's code (`define:vars`)".to_owned());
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
    root_props: Option<Vec<Prop>>,
    root_tag: Option<(Span, Span)>,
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
    /// Astro's `<>…</>`: its children stand where it stood.
    Frag,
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
    /// What a component's tag gives it, for Astro.
    props: Vec<Prop>,
}

struct RawAttr {
    name: String,
    value: Option<String>,
    dynamic: bool,
    /// Astro: the value is `{name}`, one plain name.
    ident: Option<String>,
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

/// Astro's attribute prefixes that make an attribute code: `class:list`, `set:html`, `define:vars`,
/// `client:load`, `transition:name`, `server:defer`, `is:inline` and the like.
const ASTRO_DIRECTIVES: [&str; 7] = ["class:", "set:", "define:", "client:", "transition:", "server:", "is:"];

fn astro_directive(name: &str) -> bool {
    ASTRO_DIRECTIVES.iter().any(|p| name.starts_with(p))
}

/// `text` is one plain name.
fn bare_name(text: &str) -> Option<String> {
    let name = text.trim();
    is_plain_name(name).then(|| name.to_owned())
}

/// `{/* … */}`: braces that hold nothing but comments, which is no code and no content.
fn only_comments(inner: &str) -> bool {
    let mut rest = inner.trim_start();
    let mut any = false;
    loop {
        if let Some(after) = rest.strip_prefix("/*") {
            let Some(end) = after.find("*/") else { return false };
            rest = after.get(end.saturating_add(2)..).unwrap_or("").trim_start();
        } else if let Some(after) = rest.strip_prefix("//") {
            rest = after.split_once('\n').map_or("", |(_, next)| next).trim_start();
        } else {
            return any && rest.is_empty();
        }
        any = true;
    }
}

/// The code between braces (or a template literal) that a scan of an expression is in.
struct Code {
    /// Open `{`, the one that started the code included.
    depth: usize,
    /// The depths at which a `${` of a template literal was opened.
    templates: Vec<usize>,
    in_template: bool,
    /// The last byte that isn't white space, outside strings; `)` stands for any operand.
    prev: u8,
    /// The word `prev` ends.
    word: Span,
    /// A template literal that is an attribute's value: it ends at its closing backtick, not at a `}`.
    tick: bool,
}

impl Code {
    fn braces() -> Code {
        Code { depth: 1, templates: Vec::new(), in_template: false, prev: b'{', word: (0, 0), tick: false }
    }

    fn template() -> Code {
        Code { depth: 0, templates: Vec::new(), in_template: true, prev: b'(', word: (0, 0), tick: true }
    }
}

/// What an Astro expression's scan is in.
enum Level {
    Code(Code),
    /// The attributes of an open tag; its name.
    Tag {
        name: Span,
    },
    /// The children of an open element; its name (empty for a fragment).
    Children {
        name: Span,
    },
}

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
    /// Svelte and Astro: where the markup starts and ends.
    first: Option<usize>,
    last: usize,
    /// What the last explicitly closed top-level element held.
    root_inner: Option<Span>,
    /// Where the markup starts being read: after Astro's front matter.
    start: usize,
    /// Astro: what the last top-level component's tag was given.
    root_props: Option<Vec<Prop>>,
    root_tag: Option<(Span, Span)>,
    /// The template languages: the delimited regions of the file, in order, and where the scan stops.
    regions: Vec<Region>,
    limit: usize,
    /// The blocks open at this point of the scan.
    open_blocks: Vec<OpenBlock>,
    /// Tags that set something, at the top level, that no markup has followed yet.
    held: Vec<Span>,
    /// A block's elements didn't balance at the top level: the whole markup is one piece of code.
    whole: bool,
}

/// A block of a template language, open.
struct OpenBlock {
    /// Its region.
    index: usize,
    start: usize,
    /// How many elements were open around it.
    elem_depth: usize,
    /// How many children the element around it held.
    kids_len: usize,
    /// Its elements didn't balance, and what holds it was made code as a whole.
    broken: bool,
}

fn scan(text: &str, dialect: Dialect, bindings: &[(String, String)], start: usize, regions: Vec<Region>, limit: usize) -> Result<Scanned, String> {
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
        start,
        root_props: None,
        root_tag: None,
        regions,
        limit,
        open_blocks: Vec::new(),
        held: Vec::new(),
        whole: false,
    };
    s.run()?;
    let (markup, region) = match dialect {
        Dialect::Vue => match s.template {
            Some((whole, content)) => (whole, trimmed(text, content)),
            None => return Err("it has no <template>".to_owned()),
        },
        Dialect::Svelte | Dialect::Astro | Dialect::Nunjucks | Dialect::Liquid | Dialect::Static | Dialect::GoTemplate | Dialect::Jinja => {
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
    if s.whole {
        s.nodes = if region.0 < region.1 { vec![Jx::Island { span: region, expr: false }] } else { Vec::new() };
    }
    let lone = match s.nodes.as_slice() {
        [Jx::El { name, attrs, .. }] if name == "div" && attrs.is_empty() => s.root_inner,
        _ => None,
    };
    // Only a file that is one component's tag, and nothing else, has props for the project to look at.
    let root_props = s.root_props.take().filter(|_| matches!(s.nodes.as_slice(), [Jx::Use { .. }]));
    let root_tag = s.root_tag.take().filter(|_| matches!(s.nodes.as_slice(), [Jx::Use { .. }]));
    Ok(Scanned { nodes: s.nodes, region, markup, lone, blocks: s.blocks, notes: s.notes, root_props, root_tag })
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

    /// The index of the delimited region that holds `pos`, if one does (template languages).
    fn region_index(&self, pos: usize) -> Option<usize> {
        let k = self.regions.partition_point(|r| r.end <= pos);
        self.regions.get(k).filter(|r| r.start <= pos).map(|_| k)
    }

    /// The delimited region that starts at `pos`.
    fn region_starting(&self, pos: usize) -> Option<(usize, Region)> {
        let k = self.region_index(pos)?;
        self.regions.get(k).copied().filter(|r| r.start == pos).map(|r| (k, r))
    }

    /// Where `needle` first stands from `from`, outside every delimited region: a `>` or `-->` inside `{{ "-->" }}`
    /// ends nothing. Each region is jumped over, so the search never goes back.
    fn find_outside(&self, from: usize, needle: &str) -> Option<usize> {
        let mut at = from;
        loop {
            let found = at.saturating_add(self.text.get(at..)?.find(needle)?);
            match self.region_index(found).and_then(|k| self.regions.get(k)) {
                Some(r) => at = r.end.max(found.saturating_add(1)),
                None => return Some(found),
            }
        }
    }

    /// The regions that lie in `from..to`, a piece the scan took whole (a tag, a comment, a script): whether any
    /// holds code, and an error if a block starts or ends inside without its other end.
    fn unit(&self, from: usize, to: usize) -> Result<bool, String> {
        if self.regions.is_empty() {
            return Ok(false);
        }
        let first = self.regions.partition_point(|r| r.end <= from);
        let last = self.regions.partition_point(|r| r.start < to);
        let mut code = false;
        for r in self.regions.get(first..last).unwrap_or(&[]) {
            match r.role {
                Role::Open(close) if close >= last => {
                    return Err(format!("a block starts at byte {} and ends outside the tag or comment it starts in", r.start));
                }
                Role::Close(open) if open < first => {
                    return Err(format!("a block ends at byte {} and starts outside the tag or comment it ends in", r.start));
                }
                Role::Comment | Role::RawOpen | Role::RawClose => {}
                _ => code = true,
            }
        }
        Ok(code)
    }

    /// The end of the closing tag `</name>` that follows `from`, and where it starts: for the content of
    /// elements that hold text (`script`, `style`) and are read to their closing tag.
    fn find_close(&self, from: usize, name: &str) -> Option<(usize, usize)> {
        let mut at = from;
        while let Some(start) = self.find_outside(at, "</") {
            let after = start.saturating_add(2);
            let candidate = self.text.get(after..after.saturating_add(name.len())).unwrap_or("");
            if candidate.eq_ignore_ascii_case(name) {
                let next = self.at(after.saturating_add(name.len()));
                if next == b'>' || next == b'/' || is_ws(next) {
                    let gt = self.find_outside(after, ">")?;
                    return Some((start, gt.saturating_add(1)));
                }
            }
            at = after;
        }
        None
    }

    /// The `}` that ends the `{` just before `from`, knowing strings, template literals with nested `${}`,
    /// comments and the places a regular expression may start. For Astro, whose expressions hold markup, also
    /// the places an element may start (see [`Scanner::scan_code`]).
    fn scan_expr(&self, from: usize) -> Result<usize, String> {
        let mut i = from;
        let mut code = Code::braces();
        // `{#if`, `{/if`, `{:else`, `{@html`: the word is the tag's, not JavaScript, so a `/` after it starts a
        // regular expression and `{/each}` doesn't.
        if self.dialect == Dialect::Svelte && matches!(self.at(from), b'#' | b'/' | b':' | b'@') {
            i = i.saturating_add(1);
            while is_ident(self.at(i)) {
                i = i.saturating_add(1);
            }
            code.prev = b'(';
        }
        self.scan_code(i, code)
    }

    /// The backtick that ends the template literal that starts just before `from` (an Astro attribute's value).
    fn scan_template(&self, from: usize) -> Result<usize, String> {
        self.scan_code(from, Code::template())
    }

    /// Whether a `/` or a `<` after the last token starts a regular expression or an element, not a division
    /// or a comparison: `prev` is the last byte that isn't white space (outside strings), `word` the word it
    /// ends, if any.
    fn operand_expected(&self, prev: u8, word: Span) -> bool {
        let keyword = is_ident(prev) && REGEX_KEYWORDS.contains(&slice(self.text, word));
        keyword || (!is_ident(prev) && b"(,=:[!&|?{};+-*%<>~^".contains(&prev))
    }

    /// Whether an element starts at the `<` at `i`: a name, or `>` for a fragment.
    fn starts_element(&self, i: usize) -> bool {
        let next = self.at(i.saturating_add(1));
        next.is_ascii_alphabetic() || matches!(next, b'_' | b'$' | b'>')
    }

    /// What follows the `<` at `i`: the level that reads the rest of the element, and where. Call only where
    /// [`Scanner::starts_element`] holds.
    fn open_element(&self, i: usize) -> (Level, usize) {
        let start = i.saturating_add(1);
        if self.at(start) == b'>' {
            return (Level::Children { name: (start, start) }, start.saturating_add(1));
        }
        let mut end = start;
        while is_name(self.at(end)) {
            end = end.saturating_add(1);
        }
        (Level::Tag { name: (start, end) }, end)
    }

    /// The scanner behind [`Scanner::scan_expr`]: reads from `i`, in the code `first` stands for, to the `}` (or,
    /// for a template literal, the backtick) that ends it. It keeps its own stack of what is open, so nothing
    /// recurses: a level is code between braces, the attributes of an open tag, or the children of an open
    /// element. Inside children, quotes are text and a `{` is code again.
    fn scan_code(&self, mut i: usize, first: Code) -> Result<usize, String> {
        let n = self.bytes.len();
        let jsx = self.dialect == Dialect::Astro;
        let mut stack: Vec<Level> = Vec::new();
        let mut level = Level::Code(first);
        while i < n {
            let c = self.at(i);
            match &mut level {
                Level::Code(code) if code.in_template => match c {
                    b'\\' => i = i.saturating_add(2),
                    b'`' => {
                        code.in_template = false;
                        code.prev = b')';
                        i = i.saturating_add(1);
                        if code.tick && code.templates.is_empty() {
                            match stack.pop() {
                                None => return Ok(i.saturating_sub(1)),
                                Some(up) => level = up,
                            }
                        }
                    }
                    b'$' if self.at(i.saturating_add(1)) == b'{' => {
                        code.depth = code.depth.saturating_add(1);
                        if code.depth > MAX_NESTING {
                            return Err(format!("a `{{` holds more than {MAX_NESTING} levels of braces"));
                        }
                        code.templates.push(code.depth);
                        code.in_template = false;
                        code.prev = b'{';
                        i = i.saturating_add(2);
                    }
                    _ => i = i.saturating_add(1),
                },
                Level::Code(code) => match c {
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
                        code.prev = b')';
                    }
                    b'`' => {
                        code.in_template = true;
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
                            if self.operand_expected(code.prev, code.word) {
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
                                code.prev = b')';
                            } else {
                                code.prev = b'/';
                                i = i.saturating_add(1);
                            }
                        }
                    },
                    b'<' if jsx && self.starts_element(i) && self.operand_expected(code.prev, code.word) => {
                        if stack.len() >= MAX_NESTING {
                            return Err(format!("elements in braces nest more than {MAX_NESTING} deep"));
                        }
                        let (next, at) = self.open_element(i);
                        stack.push(std::mem::replace(&mut level, next));
                        i = at;
                    }
                    b'{' => {
                        code.depth = code.depth.saturating_add(1);
                        if code.depth > MAX_NESTING {
                            return Err(format!("a `{{` holds more than {MAX_NESTING} levels of braces"));
                        }
                        code.prev = b'{';
                        i = i.saturating_add(1);
                    }
                    b'}' => {
                        i = i.saturating_add(1);
                        if code.templates.last() == Some(&code.depth) {
                            code.templates.pop();
                            code.depth = code.depth.saturating_sub(1);
                            code.in_template = true;
                        } else {
                            code.depth = code.depth.saturating_sub(1);
                            if code.depth == 0 {
                                match stack.pop() {
                                    None => return Ok(i.saturating_sub(1)),
                                    Some(up) => level = up,
                                }
                            } else {
                                code.prev = b'}';
                            }
                        }
                    }
                    _ => {
                        if is_ident(c) {
                            if is_ident(code.prev) && code.word.1 == i {
                                code.word.1 = i.saturating_add(1);
                            } else {
                                code.word = (i, i.saturating_add(1));
                            }
                        }
                        code.prev = c;
                        i = i.saturating_add(1);
                    }
                },
                Level::Tag { name } => match c {
                    _ if is_ws(c) => i = i.saturating_add(1),
                    b'>' => {
                        let name = *name;
                        i = i.saturating_add(1);
                        // A void element (`<br>`, `<img src={x}>`) holds nothing and has no closing tag.
                        if VOID.iter().any(|v| v.eq_ignore_ascii_case(slice(self.text, name))) {
                            level = self.finish_element(&mut stack)?;
                        } else {
                            level = Level::Children { name };
                        }
                    }
                    b'/' if self.at(i.saturating_add(1)) == b'>' => {
                        i = i.saturating_add(2);
                        level = self.finish_element(&mut stack)?;
                    }
                    b'{' | b'`' => {
                        if stack.len() >= MAX_NESTING {
                            return Err(format!("elements in braces nest more than {MAX_NESTING} deep"));
                        }
                        let next = if c == b'{' { Code::braces() } else { Code::template() };
                        stack.push(std::mem::replace(&mut level, Level::Code(next)));
                        i = i.saturating_add(1);
                    }
                    b'"' | b'\'' => {
                        let close =
                            self.text.get(i.saturating_add(1)..).and_then(|t| t.find(c as char)).ok_or("an attribute's value is never closed")?;
                        i = i.saturating_add(1).saturating_add(close).saturating_add(1);
                    }
                    _ => i = i.saturating_add(1),
                },
                Level::Children { name } => match c {
                    b'{' => {
                        if stack.len() >= MAX_NESTING {
                            return Err(format!("elements in braces nest more than {MAX_NESTING} deep"));
                        }
                        stack.push(std::mem::replace(&mut level, Level::Code(Code::braces())));
                        i = i.saturating_add(1);
                    }
                    b'<' if self.text.get(i..).is_some_and(|t| t.starts_with("<!--")) => {
                        let end = self.text.get(i.saturating_add(4)..).and_then(|t| t.find("-->")).ok_or("a comment in braces is never closed")?;
                        i = i.saturating_add(4).saturating_add(end).saturating_add(3);
                    }
                    b'<' if self.at(i.saturating_add(1)) == b'/' => {
                        let wanted = slice(self.text, *name);
                        let start = i.saturating_add(2);
                        let mut end = start;
                        while is_name(self.at(end)) {
                            end = end.saturating_add(1);
                        }
                        let found = slice(self.text, (start, end));
                        let gt = self.skip_ws(end);
                        if self.at(gt) != b'>' {
                            return Err("a closing tag in braces is never finished".to_owned());
                        }
                        if found != wanted {
                            return Err(format!("a </{found}> in braces doesn't close the <{wanted}> it stands in"));
                        }
                        i = gt.saturating_add(1);
                        level = self.finish_element(&mut stack)?;
                    }
                    b'<' if self.starts_element(i) => {
                        if stack.len() >= MAX_NESTING {
                            return Err(format!("elements in braces nest more than {MAX_NESTING} deep"));
                        }
                        let (next, at) = self.open_element(i);
                        stack.push(std::mem::replace(&mut level, next));
                        i = at;
                    }
                    _ => i = i.saturating_add(1),
                },
            }
        }
        Err("a `{` is never closed".to_owned())
    }

    /// An element in braces is over: the level it stood in, which sees an operand where the element was.
    fn finish_element(&self, stack: &mut Vec<Level>) -> Result<Level, String> {
        let mut up = stack.pop().ok_or("an element in braces is never opened")?;
        if let Level::Code(code) = &mut up {
            code.prev = b')';
        }
        Ok(up)
    }

    /// Checks the expression in `{…}` (`inner`, between the braces) with `oxc`.
    fn check(&self, inner: &str) -> Result<Option<String>, String> {
        let expr = inner.trim();
        let expr = expr.strip_prefix("...").unwrap_or(expr);
        jsx::expression(expr, self.dialect == Dialect::Astro).map_err(|why| format!("an expression ({}) can't be read: {why}", excerpt(expr)))
    }

    /// The attributes of the tag whose name ends at `i`: them, whether the tag ends itself, and where it ends.
    fn read_attrs(&self, mut i: usize) -> Result<(Vec<RawAttr>, bool, usize), String> {
        let n = self.bytes.len();
        let svelte = self.dialect == Dialect::Svelte;
        let astro = self.dialect == Dialect::Astro;
        let tpl = self.dialect.delimited();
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
                b'{' if tpl && self.region_starting(i).is_some() => {
                    // A region among the attributes (`{% if a %}hidden{% endif %}`): the element is code.
                    let end = self.region_starting(i).map_or(i.saturating_add(1), |(_, r)| r.end);
                    attrs.push(RawAttr { name: String::new(), value: None, dynamic: true, ident: None });
                    i = end;
                }
                b'{' if svelte || astro => {
                    let close = self.scan_expr(i.saturating_add(1))?;
                    self.check(slice(self.text, (i.saturating_add(1), close)))?;
                    attrs.push(RawAttr { name: String::new(), value: None, dynamic: true, ident: None });
                    i = close.saturating_add(1);
                }
                _ => {
                    let start = i;
                    let mut in_name = false;
                    while i < n
                        && !is_ws(self.at(i))
                        && self.at(i) != b'='
                        && self.at(i) != b'>'
                        && !(self.at(i) == b'/' && self.at(i.saturating_add(1)) == b'>')
                    {
                        match self.region_starting(i).filter(|_| tpl && self.at(i) == b'{') {
                            Some((_, r)) => {
                                in_name = true;
                                i = r.end;
                            }
                            None => i = i.saturating_add(1),
                        }
                    }
                    if i == start {
                        i = i.saturating_add(1);
                        continue;
                    }
                    let name = slice(self.text, (start, i)).to_owned();
                    let mut dynamic =
                        in_name || (svelte && SVELTE_DIRECTIVES.iter().any(|p| name.starts_with(p))) || (astro && astro_directive(&name));
                    let mut ident = None;
                    let after = self.skip_ws(i);
                    if self.at(after) != b'=' {
                        attrs.push(RawAttr { name, value: None, dynamic, ident });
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
                            // In a template language a quoted value may hold regions, which hold quotes of their own.
                            if let Some((_, r)) = self.region_starting(k).filter(|_| tpl && self.at(k) == b'{') {
                                dynamic = true;
                                k = r.end;
                            // In Svelte a quoted value holds `{…}`; in Astro it is text.
                            } else if svelte && self.at(k) == b'{' {
                                let close = self.scan_expr(k.saturating_add(1))?;
                                self.check(slice(self.text, (k.saturating_add(1), close)))?;
                                dynamic = true;
                                k = close.saturating_add(1);
                            } else {
                                k = k.saturating_add(1);
                            }
                        }
                        (slice(self.text, (from, k)), k.saturating_add(1))
                    } else if astro && quote == b'{' {
                        let close = self.scan_expr(vstart.saturating_add(1))?;
                        let inner = slice(self.text, (vstart.saturating_add(1), close));
                        self.check(inner)?;
                        dynamic = true;
                        ident = bare_name(inner);
                        ("", close.saturating_add(1))
                    } else if astro && quote == b'`' {
                        let close = self.scan_template(vstart.saturating_add(1))?;
                        dynamic = true;
                        ("", close.saturating_add(1))
                    } else {
                        let mut k = vstart;
                        while k < n && !is_ws(self.at(k)) && self.at(k) != b'>' && !(self.at(k) == b'/' && self.at(k.saturating_add(1)) == b'>') {
                            if let Some((_, r)) = self.region_starting(k).filter(|_| tpl && self.at(k) == b'{') {
                                dynamic = true;
                                k = r.end;
                            } else if svelte && self.at(k) == b'{' {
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
                    attrs.push(RawAttr { name, value: Some(craft_html::unescape_attr(raw)), dynamic, ident });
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

    /// Reads the Astro `{…}` that starts at `i`: where it ends and what it is. A string literal is its text,
    /// braces of comments only are nothing, and anything else is an expression island.
    fn astro_tag(&self, i: usize) -> Result<(usize, Jx), String> {
        let open = i.saturating_add(1);
        let close = self.scan_expr(open)?;
        let inner = slice(self.text, (open, close));
        let end = close.saturating_add(1);
        if only_comments(inner) {
            return Ok((end, Jx::Text(String::new())));
        }
        match self.check(inner)? {
            Some(text) => Ok((end, Jx::Text(text))),
            None => Ok((end, Jx::Island { span: (i, end), expr: true })),
        }
    }

    /// What kind of element the tag is.
    fn kind_of(&self, name: &str, attrs: &[RawAttr], inherited_pre: bool) -> (Kind, bool) {
        // The template languages have no components: an element, or code as a whole when its tag holds a region.
        if self.dialect.is_template() {
            return (if attrs.iter().any(|a| a.dynamic) || name.contains('.') { Kind::Whole } else { Kind::El }, false);
        }
        let lower = name.to_ascii_lowercase();
        let capital = name.starts_with(|c: char| c.is_ascii_uppercase());
        let own_pre = match self.dialect {
            Dialect::Vue => attrs.iter().any(|a| a.name == "v-pre"),
            // `is:raw`: what the element holds is text.
            Dialect::Astro => attrs.iter().any(|a| a.name == "is:raw") && !capital && !name.contains('-'),
            Dialect::Svelte | Dialect::Nunjucks | Dialect::Liquid | Dialect::Static | Dialect::GoTemplate | Dialect::Jinja => false,
        };
        if inherited_pre || own_pre {
            return (Kind::El, true);
        }
        let dynamic = match self.dialect {
            Dialect::Vue => attrs.iter().any(|a| a.name.starts_with("v-") || a.name.starts_with([':', '@', '#'])),
            Dialect::Svelte | Dialect::Astro | Dialect::Nunjucks | Dialect::Liquid | Dialect::Static | Dialect::GoTemplate | Dialect::Jinja => {
                attrs.iter().any(|a| a.dynamic)
            }
        };
        // An Astro component whose attributes are text and plain names stays a component, so that a layout's
        // tag can be looked at; the project follows it only when it has none (`Jx::Use::plain`).
        let names_only = self.dialect == Dialect::Astro
            && capital
            && !name.contains('.')
            && attrs.iter().all(|a| !a.dynamic || (a.ident.is_some() && !a.name.is_empty() && !astro_directive(&a.name)));
        let builtin = self.dialect == Dialect::Vue && VUE_BUILTINS.contains(&name);
        let kind = if names_only {
            Kind::Use { local: name.to_owned(), plain: attrs.is_empty() }
        } else if dynamic
            || builtin
            || (self.dialect != Dialect::Astro && lower == "component")
            || name.starts_with("svelte:")
            || (self.dialect != Dialect::Vue && name.contains('.'))
        {
            Kind::Whole
        } else if lower == "slot" {
            if attrs.is_empty() { Kind::Slot } else { Kind::Whole }
        } else if capital {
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
        // Tags that set something and stand before any markup are code outside it; between pieces of markup, they
        // are pieces of it.
        if at_root && self.open_blocks.is_empty() && !self.held.is_empty() {
            let held = std::mem::take(&mut self.held);
            if let Some(top) = stack.last_mut()
                && !top.drop
                && !top.kids.is_empty()
            {
                top.kids.extend(held.into_iter().map(|span| Jx::Island { span, expr: true }));
            }
        }
        if let Some(top) = stack.last_mut()
            && !top.drop
        {
            top.kids.push(node);
        }
        if at_root && self.dialect != Dialect::Vue {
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

    /// An element that stood open around blocks was closed (`stack` is what is left): each block that started
    /// inside it and ends outside is broken, and the element that holds them, the smallest, is code as a whole.
    fn break_blocks(&mut self, stack: &mut [Frame]) {
        let popped = stack.len();
        let mut broke = false;
        for b in self.open_blocks.iter_mut().rev() {
            if b.elem_depth <= popped {
                break;
            }
            broke |= !b.broken;
            b.broken = true;
        }
        if broke {
            self.poison(stack, popped.saturating_sub(1), "a block that opens inside an element closes outside it");
        }
    }

    /// The frame `at` (the nearest element that holds a block whose elements don't balance, or the markup itself
    /// when `at` is 0) is kept as code as a whole: what it held is dropped, and what follows in it is read only to
    /// find where it ends.
    fn poison(&mut self, stack: &mut [Frame], at: usize, why: &str) {
        if at == 0 {
            if !self.whole {
                self.whole = true;
                self.note("the page's markup".to_owned(), &format!("{why}, so all of it is kept as one piece of code"));
            }
        } else if let Some(f) = stack.get_mut(at)
            && !matches!(f.kind, Kind::Whole)
        {
            let what = format!("the element <{}>", f.name);
            f.kind = Kind::Whole;
            self.note(what, &format!("{why}, so it is kept as code as a whole"));
        }
        for f in stack.get_mut(at..).unwrap_or(&mut []) {
            f.drop = true;
            f.kids.clear();
        }
    }

    /// Closes the top frame at `end`; `close` is where its closing tag starts when it had one.
    fn close_top(&mut self, stack: &mut Vec<Frame>, end: usize, close: Option<usize>) {
        let Some(f) = stack.pop() else { return };
        self.break_blocks(stack);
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
            Kind::Use { local, plain } => {
                if stack.len() == 1 {
                    self.root_props = Some(f.props);
                    self.root_tag = close.map(|c| ((f.start, f.open_end), (c, span.1)));
                }
                Jx::Use { local, plain, kids: f.kids, span, expr: false }
            }
            Kind::Frag => Jx::Frag(f.kids),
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
            if let Some(f) = stack.last().filter(|f| !f.drop) {
                let what = format!("the tag <{}>", f.name);
                self.note(what, "it has no closing tag, so it was closed at the end of its parent");
            }
            self.close_top(stack, end, None);
        }
    }

    /// Whether any delimited region starts in `from..to`.
    fn has_region(&self, from: usize, to: usize) -> bool {
        let k = self.regions.partition_point(|r| r.end <= from);
        self.regions.get(k).is_some_and(|r| r.start < to)
    }

    /// The node a `{{ … }}` is: the page's content (a layout's slot), a part a Go layout draws, a string literal that
    /// is plain text, or an expression island.
    fn expr_node(&self, r: Region) -> Option<Jx> {
        let span = (r.start, r.end);
        let source = slice(self.text, span);
        if content_expr(self.dialect, source) {
            return Some(Jx::Slot { span });
        }
        let inner = expr_inner(source);
        if self.dialect == Dialect::GoTemplate
            && let Some(spec) = partial_spec(inner)
        {
            return Some(Jx::Use { local: format!("partial:{spec}"), plain: true, kids: Vec::new(), span, expr: true });
        }
        // Go's `'c'` is a number, not text.
        let quotes: &[char] = if self.dialect == Dialect::GoTemplate { &['"', '`'] } else { &['"', '\''] };
        if let Some(quote) = inner.chars().next().filter(|c| quotes.contains(c))
            && inner.len() > 1
            && inner.ends_with(quote)
        {
            let literal = inner.get(1..inner.len().saturating_sub(1)).unwrap_or("");
            // A literal with a character that an engine may escape, or that reads as markup, stays code.
            if !literal.contains([quote, '\\', '<', '>', '&']) {
                return if literal.is_empty() { None } else { Some(Jx::Text(literal.to_owned())) };
            }
        }
        Some(Jx::Island { span, expr: true })
    }

    /// What `{% include … %}` names, when it names a file and nothing else (no arguments).
    fn include_spec(&self, r: Region) -> Option<String> {
        let rest = block_argument(self.text, &r);
        if let Some(spec) = quoted_argument(rest) {
            return Some(spec);
        }
        let bare = self.dialect == Dialect::Liquid
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'-'));
        bare.then(|| rest.to_owned())
    }

    /// Reads the region `r` (number `index`) that starts where the scan is; where it goes on.
    fn template_region(&mut self, stack: &mut [Frame], index: usize, r: Region) -> Result<usize, String> {
        let span = (r.start, r.end);
        // What is dropped (a comment, the tags of a raw block) belongs to the markup it stands in or next to, so
        // that it is not left behind as code.
        if stack.len() == 1 && self.open_blocks.is_empty() && matches!(r.role, Role::Comment | Role::RawOpen | Role::RawClose) {
            self.first.get_or_insert(r.start);
            self.last = self.last.max(r.end);
        }
        match r.role {
            Role::Comment | Role::RawOpen | Role::RawClose | Role::Middle => {}
            Role::Expr => {
                if let Some(node) = self.expr_node(r) {
                    self.emit(stack, node, span);
                }
            }
            Role::Setup if stack.len() == 1 && self.open_blocks.is_empty() => self.held.push(span),
            Role::Setup => self.emit(stack, Jx::Island { span, expr: true }, span),
            Role::Single => {
                let node = match self.include_spec(r).filter(|_| slice(self.text, r.name) == "include") {
                    Some(spec) => Jx::Use { local: format!("include:{spec}"), plain: true, kids: Vec::new(), span, expr: true },
                    None => Jx::Island { span, expr: true },
                };
                self.emit(stack, node, span);
            }
            Role::Open(close) => return self.open_block(stack, index, r, close),
            Role::Close(open) => self.close_block(stack, open, r)?,
        }
        Ok(r.end)
    }

    /// Where the block that opens at region `index` ends, when it is the place a layout puts a page's content:
    /// Nunjucks' `{% block content %}{{ content | safe }}{% endblock %}`, askama's `{% block content %}{% endblock %}`,
    /// Hugo's `{{ block "main" . }}{{ end }}`.
    fn slot_block(&self, index: usize, r: Region, close: usize) -> Option<usize> {
        if slice(self.text, r.name) != "block" {
            return None;
        }
        let name = "block";
        let arg: String = block_argument(self.text, &r).split_whitespace().collect();
        let end = self.regions.get(close)?;
        match self.dialect {
            Dialect::Nunjucks if name == "block" && arg == "content" && close == index.saturating_add(2) => {
                let mid = self.regions.get(index.saturating_add(1))?;
                (mid.role == Role::Expr
                    && mid.start == r.end
                    && end.start == mid.end
                    && content_expr(self.dialect, slice(self.text, (mid.start, mid.end))))
                .then_some(end.end)
            }
            Dialect::Jinja if name == "block" && arg == "content" && close == index.saturating_add(1) => {
                slice(self.text, (r.end, end.start)).trim().is_empty().then_some(end.end)
            }
            Dialect::GoTemplate if name == "block" && arg == "\"main\"." && close == index.saturating_add(1) => {
                slice(self.text, (r.end, end.start)).trim().is_empty().then_some(end.end)
            }
            _ => None,
        }
    }

    /// A block opens. Its end is found already; whether its elements balance is known when it closes. The one
    /// block that is no code is a layout's `{% block content %}{{ content | safe }}{% endblock %}`: the slot.
    fn open_block(&mut self, stack: &mut [Frame], index: usize, r: Region, close: usize) -> Result<usize, String> {
        if self.open_blocks.len().saturating_add(stack.len()) > MAX_NESTING {
            return Err(format!("blocks and elements nest more than {MAX_NESTING} deep"));
        }
        if let Some(end) = self.slot_block(index, r, close) {
            let span = (r.start, end);
            self.emit(stack, Jx::Slot { span }, span);
            return Ok(end);
        }
        if stack.len() == 1 && self.open_blocks.is_empty() {
            self.first.get_or_insert(r.start);
        }
        let kids_len = stack.last().map_or(0, |f| f.kids.len());
        self.open_blocks.push(OpenBlock { index, start: r.start, elem_depth: stack.len(), kids_len, broken: false });
        Ok(r.end)
    }

    /// A block closes: one expression island from its opening tag to the end of this one, when the elements
    /// inside balance; otherwise the element that holds it is code as a whole.
    fn close_block(&mut self, stack: &mut [Frame], open: usize, r: Region) -> Result<(), String> {
        let Some(block) = self.open_blocks.pop() else { return Err(format!("a block ends at byte {} and none is open", r.start)) };
        if block.index != open {
            return Err(format!("a block ends at byte {} where another is open", r.start));
        }
        if block.broken {
            return Ok(());
        }
        if stack.len() != block.elem_depth {
            self.poison(stack, block.elem_depth.saturating_sub(1), "a block leaves elements open that close after it");
            return Ok(());
        }
        if let Some(top) = stack.last_mut().filter(|top| !top.drop) {
            top.kids.truncate(block.kids_len);
        }
        let span = (block.start, r.end);
        self.emit(stack, Jx::Island { span, expr: true }, span);
        Ok(())
    }

    fn run(&mut self) -> Result<(), String> {
        let n = self.limit.min(self.bytes.len());
        let root = Frame {
            name: String::new(),
            kind: Kind::El,
            attrs: Vec::new(),
            kids: Vec::new(),
            start: 0,
            open_end: 0,
            pre: false,
            drop: false,
            props: Vec::new(),
        };
        let mut stack: Vec<Frame> = vec![root];
        let mut i = self.start;
        let mut pending = self.start;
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
                let literal = if quoted { jsx::expression(inner, false).ok().flatten() } else { None };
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
            if c == b'{' && (self.dialect == Dialect::Svelte || (self.dialect == Dialect::Astro && !pre)) {
                self.flush(&mut stack, pending, i);
                let (end, node) = if self.dialect == Dialect::Astro { self.astro_tag(i)? } else { self.svelte_tag(i)? };
                if !matches!(&node, Jx::Text(t) if t.is_empty()) {
                    self.emit(&mut stack, node, (i, end));
                }
                i = end;
                pending = i;
                continue;
            }
            if c == b'{'
                && self.dialect.delimited()
                && let Some((index, region)) = self.region_starting(i)
            {
                self.flush(&mut stack, pending, i);
                i = self.template_region(&mut stack, index, region)?;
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
                let end = self.find_outside(i.saturating_add(4), "-->").map_or(n, |e| e.saturating_add(3));
                // A comment that holds code (`<!-- {{ x }} -->`) is code; any other is dropped.
                if self.dialect.delimited() && self.unit(i, end)? {
                    self.emit(&mut stack, Jx::Island { span: (i, end), expr: true }, (i, end));
                }
                i = end;
                pending = i;
            } else if next == b'!' || next == b'?' {
                self.flush(&mut stack, pending, i);
                let end = self.find_outside(i, ">").map_or(n, |e| e.saturating_add(1));
                if (self.dialect == Dialect::Astro || self.dialect.is_template()) && stack.len() == 1 && next == b'!' {
                    // `<!doctype html>` is part of the markup: a layout holds no code beyond it.
                    self.first.get_or_insert(i);
                    self.last = self.last.max(end);
                }
                i = end;
                pending = i;
            } else if next == b'/' {
                self.flush(&mut stack, pending, i);
                let name_start = i.saturating_add(2);
                let mut j = name_start;
                while j < n && !is_ws(self.at(j)) && self.at(j) != b'>' && self.at(j) != b'/' {
                    j = j.saturating_add(1);
                }
                let name = slice(self.text, (name_start, j)).to_owned();
                if self.has_region(name_start, j) {
                    return Err("a tag name holds template code".to_owned());
                }
                let gt = self.find_outside(j, ">").ok_or("a closing tag is never finished")?;
                let end = gt.saturating_add(1);
                // `</>` closes Astro's `<>`.
                let wanted = if name.is_empty() && self.dialect == Dialect::Astro { FRAGMENT } else { name.as_str() };
                match stack.iter().rposition(|f| !f.name.is_empty() && f.name.eq_ignore_ascii_case(wanted)) {
                    Some(k) => {
                        self.close_unclosed(&mut stack, k.saturating_add(1), i);
                        self.close_top(&mut stack, end, Some(i));
                    }
                    None => self.note(format!("the closing tag </{name}>"), "no open tag matches it, so it was left out"),
                }
                i = end;
                pending = i;
            } else if next == b'{' && self.region_starting(i.saturating_add(1)).is_some() {
                return Err("a tag name holds template code".to_owned());
            } else if next.is_ascii_alphabetic() || (next == b'>' && self.dialect == Dialect::Astro) {
                self.flush(&mut stack, pending, i);
                i = self.open_tag(&mut stack, i)?;
                pending = i;
            } else {
                i = i.saturating_add(1);
            }
        }
        self.flush(&mut stack, pending, n);
        self.close_unclosed(&mut stack, 1, n);
        if !self.open_blocks.is_empty() {
            return Err("a block is never closed".to_owned());
        }
        if self.dialect != Dialect::Vue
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
        // The template languages have HTML's elements, whose names are not case sensitive.
        let name = if self.dialect.is_template() { lower.clone() } else { name };
        let (attrs, self_close, tag_end) = self.read_attrs(j)?;
        self.unit(i, tag_end)?;
        let value = |a: &str| attrs.iter().find(|x| x.name == a).map(|x| x.value.clone().unwrap_or_default());
        let at_root = stack.len() == 1;
        let raw_text = lower == "script" || lower == "style";
        // A block of the file, which is not markup: Vue's non-template parts, Svelte's `<script>` and `<style>`,
        // Astro's top-level `<style>` (its `<script>` is markup, an island).
        let block = at_root
            && match self.dialect {
                Dialect::Vue => lower != "template",
                Dialect::Svelte => raw_text,
                Dialect::Astro => lower == "style",
                Dialect::Nunjucks | Dialect::Liquid | Dialect::Static | Dialect::GoTemplate | Dialect::Jinja => false,
            };
        if block || raw_text {
            // A block, or a raw-text element: read to its closing tag.
            let (content, end) = if self_close {
                ((tag_end, tag_end), tag_end)
            } else {
                let (close_start, close_end) = self.find_close(tag_end, &lower).ok_or_else(|| format!("a <{lower}> is never closed"))?;
                ((tag_end, close_start), close_end)
            };
            if !block {
                self.unit(i, end)?;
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
        let (kind, pre, attrs_out): (Kind, bool, Vec<(String, String)>) = if name.is_empty() {
            // Astro's `<>`.
            (Kind::Frag, parent_pre, Vec::new())
        } else if at_root && self.dialect == Dialect::Vue {
            if self.template.is_some() {
                return Err("it has more than one <template>".to_owned());
            }
            if let Some(lang) = value("lang").filter(|l| l != "html") {
                return Err(format!("its <template> is written in {lang}, which isn't read"));
            }
            (Kind::Template, false, Vec::new())
        } else {
            let (kind, pre) = self.kind_of(&name, &attrs, parent_pre);
            let keep = |a: &RawAttr| !((self.dialect == Dialect::Vue && a.name == "v-pre") || (self.dialect == Dialect::Astro && a.name == "is:raw"));
            let out = if matches!(kind, Kind::El) {
                attrs.iter().filter(|a| keep(a)).map(|a| (attr_name(&a.name), a.value.clone().unwrap_or_default())).collect()
            } else {
                Vec::new()
            };
            (kind, pre || parent_pre, out)
        };
        if stack.len().saturating_add(self.open_blocks.len()) > MAX_NESTING {
            let what = if self.dialect.delimited() { "elements and blocks" } else { "elements" };
            return Err(format!("it nests more than {MAX_NESTING} {what} deep"));
        }
        let void = matches!(kind, Kind::El | Kind::Whole) && VOID.contains(&name.as_str());
        let drop = parent_drop || matches!(kind, Kind::Whole);
        let props = match kind {
            Kind::Use { .. } if at_root => attrs.iter().map(prop_of).collect(),
            _ => Vec::new(),
        };
        let name = if name.is_empty() { FRAGMENT.to_owned() } else { name };
        stack.push(Frame { name, kind, attrs: attrs_out, kids: Vec::new(), start: i, open_end: tag_end, pre, drop, props });
        if self_close || void {
            self.close_top(stack, tag_end, None);
        }
        Ok(tag_end)
    }
}

/// What a component's tag gives it with one attribute.
fn prop_of(attr: &RawAttr) -> Prop {
    let value = match (&attr.value, &attr.ident) {
        (_, Some(name)) if attr.dynamic => PropValue::Ident(name.clone()),
        (Some(text), None) if !attr.dynamic => PropValue::Text(text.clone()),
        _ => PropValue::Other,
    };
    Prop { name: attr.name.clone(), value }
}

/// The name Astro's `<>` has as an open element, which no tag can have.
const FRAGMENT: &str = "<>";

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

// ---- Nunjucks and Liquid (WC-14e1) ----

/// What a delimited region of a template file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// `{{ … }}`.
    Expr,
    /// `{# … #}` (Nunjucks), or Liquid's `{% comment %}…{% endcomment %}` as a whole: dropped.
    Comment,
    /// `{% raw %}` and `{% endraw %}`: dropped; what lies between them has no delimiters.
    RawOpen,
    RawClose,
    /// A tag that opens no block and closes none.
    Single,
    /// A tag that sets something and outputs nothing (`{% assign %}`, `{% set x = 1 %}`, `{% extends %}`).
    Setup,
    /// A tag that opens a block; the index of the region that closes it.
    Open(usize),
    /// `else`, `elif` and the like.
    Middle,
    /// A tag that closes a block; the index of the region that opened it.
    Close(usize),
}

/// A delimited region: from its opening delimiter to the end of its closing one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Region {
    pub start: usize,
    pub end: usize,
    pub role: Role,
    /// The tag's name (empty for anything but a tag).
    pub name: Span,
    /// How many blocks are open around it.
    pub depth: usize,
}

/// Where the closing delimiter of the region that opens at `start` (`{{` or `{%`) ends: the first `}}` (`%}`)
/// outside a string literal. Nunjucks' and Jinja's strings take a backslash; Liquid's don't. (Go's own rules are
/// [`go_end`]'s.)
fn code_end(text: &str, dialect: Dialect, start: usize, close: u8) -> Result<usize, String> {
    let bytes = text.as_bytes();
    let mut i = start.saturating_add(2);
    while i < bytes.len() {
        let c = bytes.get(i).copied().unwrap_or(0);
        if c == b'"' || c == b'\'' {
            let mut k = i.saturating_add(1);
            loop {
                match bytes.get(k) {
                    None => return Err(never_closed(start, close)),
                    Some(&b) if b == c => break,
                    Some(b'\\') if dialect.jinja_like() => k = k.saturating_add(2),
                    Some(_) => k = k.saturating_add(1),
                }
            }
            i = k.saturating_add(1);
        } else if c == close && bytes.get(i.saturating_add(1)) == Some(&b'}') {
            return Ok(i.saturating_add(2));
        } else {
            i = i.saturating_add(1);
        }
    }
    Err(never_closed(start, close))
}

/// Where the action that opens at `start` (`{{`) ends in a Go template, and whether it is a comment: after the
/// trim marker `- ` and white space, a comment is `/* … */` and nothing else but a trim marker before `}}`;
/// anything else ends at the first `}}` outside a string literal. Go's strings: `"…"` and `'c'` take a backslash
/// and end before a line break, `` `…` `` is raw and may span lines.
fn go_end(text: &str, start: usize) -> Result<(usize, bool), String> {
    let bytes = text.as_bytes();
    let at = |i: usize| bytes.get(i).copied().unwrap_or(0);
    let unfinished = |i: usize| format!("a string literal at byte {i} in a `{{{{` action (at byte {start}) never ends on its line");
    let mut i = start.saturating_add(2);
    if at(i) == b'-' && is_ws(at(i.saturating_add(1))) {
        i = i.saturating_add(1);
    }
    while is_ws(at(i)) {
        i = i.saturating_add(1);
    }
    if at(i) == b'/' && at(i.saturating_add(1)) == b'*' {
        let from = i.saturating_add(2);
        let found = text.get(from..).and_then(|t| t.find("*/")).ok_or_else(|| format!("a `{{{{/*` comment (at byte {start}) is never closed"))?;
        let mut k = from.saturating_add(found).saturating_add(2);
        while is_ws(at(k)) {
            k = k.saturating_add(1);
        }
        if at(k) == b'-' {
            k = k.saturating_add(1);
        }
        if at(k) == b'}' && at(k.saturating_add(1)) == b'}' {
            return Ok((k.saturating_add(2), true));
        }
        return Err(format!("a comment (at byte {start}) is followed by more than `}}}}`"));
    }
    while i < bytes.len() {
        match at(i) {
            c @ (b'"' | b'\'') => {
                let mut k = i.saturating_add(1);
                loop {
                    match bytes.get(k) {
                        None | Some(b'\n') => return Err(unfinished(i)),
                        Some(&b) if b == c => break,
                        Some(b'\\') if bytes.get(k.saturating_add(1)) == Some(&b'\n') => return Err(unfinished(i)),
                        Some(b'\\') => k = k.saturating_add(2),
                        Some(_) => k = k.saturating_add(1),
                    }
                }
                i = k.saturating_add(1);
            }
            b'`' => {
                let found = text.get(i.saturating_add(1)..).and_then(|t| t.find('`')).ok_or_else(|| unfinished(i))?;
                i = i.saturating_add(1).saturating_add(found).saturating_add(1);
            }
            b'}' if at(i.saturating_add(1)) == b'}' => return Ok((i.saturating_add(2), false)),
            _ => i = i.saturating_add(1),
        }
    }
    Err(never_closed(start, b'}'))
}

fn never_closed(start: usize, close: u8) -> String {
    let (open, end) = if close == b'}' { ("{{", "}}") } else { ("{%", "%}") };
    format!("a `{open}` (at byte {start}) is never closed: its `{end}` is missing, or stands only inside a string")
}

/// The name of the tag whose region is `from..end` (`from` is just after `{%`): after one of `-+~` and white space.
fn tag_name(text: &str, from: usize, end: usize) -> Span {
    let bytes = text.as_bytes();
    let mut i = from;
    if matches!(bytes.get(i), Some(b'-' | b'+' | b'~')) {
        i = i.saturating_add(1);
    }
    while i < end && bytes.get(i).copied().is_some_and(is_ws) {
        i = i.saturating_add(1);
    }
    let start = i;
    while i < end && bytes.get(i).copied().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
        i = i.saturating_add(1);
    }
    (start, i)
}

/// The tag `{% word %}` (with the white-space marks) first found from `from`: where it starts and ends. No
/// delimiter or string is looked at before it: what is searched is raw text.
fn find_end_tag(text: &str, from: usize, word: &str) -> Option<Span> {
    let mut at = from;
    while let Some(found) = text.get(at..).and_then(|t| t.find("{%")) {
        let start = at.saturating_add(found);
        let name = tag_name(text, start.saturating_add(2), text.len());
        if slice(text, name) == word {
            let mut k = name.1;
            while text.as_bytes().get(k).copied().is_some_and(is_ws) {
                k = k.saturating_add(1);
            }
            if matches!(text.as_bytes().get(k), Some(b'-' | b'+' | b'~')) {
                k = k.saturating_add(1);
            }
            if text.get(k..).is_some_and(|t| t.starts_with("%}")) {
                return Some((start, k.saturating_add(2)));
            }
        }
        at = start.saturating_add(2);
    }
    None
}

/// The word that ends a block whose own text isn't read: `{% raw %}`, Nunjucks' `{% verbatim %}`, Liquid's
/// `{% comment %}`.
fn raw_closer(dialect: Dialect, word: &str) -> Option<&'static str> {
    match (dialect, word) {
        (_, "raw") => Some("endraw"),
        (Dialect::Nunjucks, "verbatim") => Some("endverbatim"),
        (Dialect::Liquid, "comment") => Some("endcomment"),
        _ => None,
    }
}

/// Every delimited region of `text` from `from` on, in order, with a one-pass read: no region is searched for
/// again. A region that never closes is an error.
fn lex(text: &str, dialect: Dialect, from: usize) -> Result<Vec<Region>, String> {
    let bytes = text.as_bytes();
    let mut out: Vec<Region> = Vec::new();
    let mut i = from;
    let region = |start: usize, end: usize, role: Role, name: Span| Region { start, end, role, name, depth: 0 };
    while i < bytes.len() {
        let Some(rel) = bytes.get(i..).and_then(|s| s.iter().position(|&b| b == b'{')) else { break };
        let start = i.saturating_add(rel);
        let next = bytes.get(start.saturating_add(1)).copied().unwrap_or(0);
        i = if dialect == Dialect::GoTemplate {
            if next != b'{' {
                start.saturating_add(1)
            } else {
                let (end, comment) = go_end(text, start)?;
                if comment {
                    out.push(region(start, end, Role::Comment, (0, 0)));
                } else {
                    // The actions that open, middle and close blocks are tags; the rest are expressions.
                    let name = tag_name(text, start.saturating_add(2), end);
                    if GO_TAGS.contains(&slice(text, name)) {
                        out.push(region(start, end, Role::Single, name));
                    } else {
                        out.push(region(start, end, Role::Expr, (0, 0)));
                    }
                }
                end
            }
        } else {
            match next {
                b'{' => {
                    let end = code_end(text, dialect, start, b'}')?;
                    out.push(region(start, end, Role::Expr, (0, 0)));
                    end
                }
                b'%' => {
                    let end = code_end(text, dialect, start, b'%')?;
                    let name = tag_name(text, start.saturating_add(2), end);
                    let word = slice(text, name);
                    if let Some(closer) = raw_closer(dialect, word) {
                        let (close_start, close_end) = find_end_tag(text, end, closer).ok_or_else(|| format!("a {{% {word} %}} is never closed"))?;
                        if word == "comment" {
                            out.push(region(start, close_end, Role::Comment, (0, 0)));
                        } else {
                            out.push(region(start, end, Role::RawOpen, name));
                            out.push(region(close_start, close_end, Role::RawClose, (0, 0)));
                        }
                        close_end
                    } else {
                        out.push(region(start, end, Role::Single, name));
                        end
                    }
                }
                b'#' if dialect.jinja_like() => {
                    let found = text.get(start.saturating_add(2)..).and_then(|t| t.find("#}")).ok_or("a `{#` comment is never closed")?;
                    let end = start.saturating_add(2).saturating_add(found).saturating_add(2);
                    out.push(region(start, end, Role::Comment, (0, 0)));
                    end
                }
                _ => start.saturating_add(1),
            }
        };
    }
    Ok(out)
}

/// The actions of a Go template that open a block (`if`, `range`, `with`, `define`, `block`), continue one
/// (`else`), close one (`end`) or leave a loop (`break`, `continue`).
const GO_TAGS: [&str; 9] = ["if", "range", "with", "define", "block", "else", "end", "break", "continue"];

const MIDDLE_TAGS: [&str; 6] = ["else", "elif", "elsif", "elseif", "when", "empty"];

/// What the end tag of the block `name` opens is called after `end`, when `name` opens a block of its own
/// dialect: Nunjucks' `if`, `for`, `asyncEach`, `asyncAll`, `macro`, `call`, `filter`, `block`, and `set` with no
/// `=`; Liquid's `if`, `unless`, `case`, `for`, `tablerow`, `capture`, `highlight`; Jinja's (askama's) `if`, `for`,
/// `macro`, `filter`, `block`, `match`, and `set` with no `=`.
fn opener_key(dialect: Dialect, name: &str, has_equals: bool) -> Option<&str> {
    match dialect {
        Dialect::Nunjucks => match name {
            "if" | "for" | "macro" | "call" | "filter" | "block" => Some(name),
            "asyncEach" => Some("each"),
            "asyncAll" => Some("all"),
            "set" if !has_equals => Some(name),
            _ => None,
        },
        Dialect::Liquid => matches!(name, "if" | "unless" | "case" | "for" | "tablerow" | "capture" | "highlight").then_some(name),
        // `call` is a block in Jinja and a single tag in askama: it is one when an `endcall` is still to come.
        Dialect::Jinja => match name {
            "if" | "for" | "macro" | "filter" | "block" | "match" => Some(name),
            "set" if !has_equals => Some(name),
            _ => None,
        },
        _ => None,
    }
}

/// Whether the tag `name` sets something and outputs nothing.
fn is_setup(dialect: Dialect, name: &str, has_equals: bool) -> bool {
    match dialect {
        Dialect::Nunjucks => matches!(name, "extends" | "import" | "from") || (name == "set" && has_equals),
        Dialect::Liquid => name == "assign",
        Dialect::Jinja => matches!(name, "extends" | "import" | "from" | "let") || (name == "set" && has_equals),
        _ => false,
    }
}

/// Pairs the block tags of `regions` and sets their roles, with one stack and counts of the end tags (so a tag
/// that no end tag closes is a tag of its own, and nothing is searched for). An end tag with no opener, a
/// middle tag outside a block, or a block that never closes is an error.
fn match_blocks(text: &str, dialect: Dialect, regions: &mut [Region]) -> Result<(), String> {
    if dialect == Dialect::GoTemplate {
        return match_go(text, regions);
    }
    let mut remaining: HashMap<&str, usize> = HashMap::new();
    for r in regions.iter().filter(|r| r.role == Role::Single) {
        if let Some(rest) = slice(text, r.name).strip_prefix("end").filter(|rest| !rest.is_empty()) {
            let count = remaining.entry(rest).or_insert(0);
            *count = count.saturating_add(1);
        }
    }
    // `(region, what its end tag is called after "end")`.
    let mut stack: Vec<(usize, &str)> = Vec::new();
    let mut open_unknown: HashMap<&str, usize> = HashMap::new();
    for index in 0..regions.len() {
        let Some(r) = regions.get(index).copied() else { break };
        if r.role != Role::Single {
            continue;
        }
        let name = slice(text, r.name);
        let has_equals = slice(text, (r.start, r.end)).contains('=');
        if let Some(rest) = name.strip_prefix("end").filter(|rest| !rest.is_empty()) {
            if let Some(count) = remaining.get_mut(rest) {
                *count = count.saturating_sub(1);
            }
            let Some((open, key)) = stack.pop() else { return Err(format!("a {{% {name} %}} has no block to close")) };
            if key != rest {
                let opener = regions.get(open).map_or("", |o| slice(text, o.name));
                return Err(format!("a {{% {name} %}} doesn't close the {{% {opener} %}} it stands in"));
            }
            if let Some(count) = open_unknown.get_mut(rest) {
                *count = count.saturating_sub(1);
            }
            if let Some(o) = regions.get_mut(open) {
                o.role = Role::Open(index);
            }
            if let Some(c) = regions.get_mut(index) {
                c.role = Role::Close(open);
                c.depth = stack.len();
            }
            continue;
        }
        if let Some(c) = regions.get_mut(index) {
            c.depth = stack.len();
        }
        if MIDDLE_TAGS.contains(&name) {
            if stack.is_empty() {
                return Err(format!("a {{% {name} %}} stands outside a block"));
            }
            if let Some(c) = regions.get_mut(index) {
                c.role = Role::Middle;
            }
            continue;
        }
        let key = match opener_key(dialect, name, has_equals) {
            Some(key) => Some(key),
            None if !name.is_empty() => {
                // Any other tag opens a block when an end tag still to come closes it, after the ones the open
                // blocks of its name need.
                let coming = remaining.get(name).copied().unwrap_or(0);
                let open = open_unknown.get(name).copied().unwrap_or(0);
                (coming > open).then(|| {
                    open_unknown.insert(name, open.saturating_add(1));
                    name
                })
            }
            None => None,
        };
        match key {
            Some(key) => {
                if stack.len() >= MAX_NESTING {
                    return Err(format!("blocks nest more than {MAX_NESTING} deep"));
                }
                stack.push((index, key));
            }
            None if is_setup(dialect, name, has_equals) => {
                if let Some(c) = regions.get_mut(index) {
                    c.role = Role::Setup;
                }
            }
            None => {}
        }
    }
    match stack.pop() {
        Some((open, _)) => Err(format!("a {{% {} %}} is never closed", regions.get(open).map_or("", |o| slice(text, o.name)))),
        None => Ok(()),
    }
}

/// Pairs the actions of a Go template: `if`, `range`, `with`, `define` and `block` open a block, and one `{{ end }}`
/// closes the innermost; `else` stands in a block. The same stack as [`match_blocks`], and the same errors.
fn match_go(text: &str, regions: &mut [Region]) -> Result<(), String> {
    let mut stack: Vec<usize> = Vec::new();
    for index in 0..regions.len() {
        let Some(r) = regions.get(index).copied() else { break };
        if r.role != Role::Single {
            continue;
        }
        let name = slice(text, r.name);
        match name {
            "end" => {
                let Some(open) = stack.pop() else { return Err("an `{{ end }}` has no block to close".to_owned()) };
                if let Some(o) = regions.get_mut(open) {
                    o.role = Role::Open(index);
                }
                if let Some(c) = regions.get_mut(index) {
                    c.role = Role::Close(open);
                    c.depth = stack.len();
                }
            }
            "else" => {
                if stack.is_empty() {
                    return Err("an `{{ else }}` stands outside a block".to_owned());
                }
                if let Some(c) = regions.get_mut(index) {
                    c.role = Role::Middle;
                    c.depth = stack.len();
                }
            }
            "break" | "continue" => {
                if let Some(c) = regions.get_mut(index) {
                    c.depth = stack.len();
                }
            }
            _ => {
                if stack.len() >= MAX_NESTING {
                    return Err(format!("blocks nest more than {MAX_NESTING} deep"));
                }
                if let Some(c) = regions.get_mut(index) {
                    c.depth = stack.len();
                }
                stack.push(index);
            }
        }
    }
    match stack.pop() {
        Some(open) => Err(format!("an `{{{{ {} }}}}` is never closed", regions.get(open).map_or("", |o| slice(text, o.name)))),
        None => Ok(()),
    }
}

/// What the front matter of a Nunjucks or Liquid file says: the scalar keys that are read, and what isn't.
#[derive(Clone, Debug, Default)]
pub(crate) struct Front {
    /// Both fences, without the line break after the closing one.
    pub whole: Span,
    pub title: Option<String>,
    pub layout: Option<String>,
    pub permalink: Option<String>,
    /// The keys not kept (or lines that are no key), and why.
    pub unread: Vec<(String, String)>,
    pub pagination: bool,
}

/// A front matter value that is a scalar on one line: `"…"` (with `\\"`, `\\\\` and the escapes WebCraft's own
/// quoting writes: `\\n`, `\\t`, `\\uXXXX`), `'…'` (with `''`) or bare text to the end of the line.
pub(crate) fn scalar(rest: &str) -> Result<String, &'static str> {
    let rest = rest.trim();
    let mut chars = rest.chars();
    match chars.next() {
        None => Err("it isn't a value on one line"),
        Some('"') => {
            let mut out = String::new();
            let mut done = false;
            while let Some(c) = chars.next() {
                match c {
                    '"' => {
                        done = true;
                        break;
                    }
                    '\\' => match chars.next() {
                        Some('"') => out.push('"'),
                        Some('\\') => out.push('\\'),
                        Some('n') => out.push('\n'),
                        Some('t') => out.push('\t'),
                        Some('u') => {
                            let hex: String = chars.by_ref().take(4).collect();
                            let c = u32::from_str_radix(&hex, 16).ok().filter(|_| hex.len() == 4).and_then(char::from_u32);
                            out.push(c.ok_or("it holds an escape that isn't read")?);
                        }
                        _ => return Err("it holds an escape that isn't read"),
                    },
                    c => out.push(c),
                }
            }
            if !done {
                return Err("its quote never closes on the line");
            }
            if !chars.as_str().trim().is_empty() {
                return Err("something follows its closing quote");
            }
            Ok(out)
        }
        Some('\'') => {
            let mut out = String::new();
            let mut done = false;
            while let Some(c) = chars.next() {
                if c == '\'' {
                    if chars.as_str().starts_with('\'') {
                        chars.next();
                        out.push('\'');
                    } else {
                        done = true;
                        break;
                    }
                } else {
                    out.push(c);
                }
            }
            if !done {
                return Err("its quote never closes on the line");
            }
            if !chars.as_str().trim().is_empty() {
                return Err("something follows its closing quote");
            }
            Ok(out)
        }
        Some(c) if "[{|>&*!%@`".contains(c) => Err("it isn't a plain value"),
        Some(_) => Ok(rest.to_owned()),
    }
}

/// The front matter of a template file: `Ok(None)` when it has none, an error when it never closes. `permalink` is
/// a key that is read (Eleventy's).
pub(crate) fn read_front(text: &str, permalink: bool) -> Result<Option<Front>, String> {
    let Some((whole, content)) = front_matter(text)? else { return Ok(None) };
    let mut front = Front { whole, ..Front::default() };
    // The key whose value the line being read continues, if any.
    let mut last: Option<String> = None;
    for line in slice(text, content).split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with([' ', '\t']) || line.starts_with("- ") || line == "-" {
            if last.is_none() && front.unread.len() < MAX_NOTES {
                front.unread.push((excerpt(line.trim()), "it belongs to no key".to_owned()));
            }
            continue;
        }
        let key_ok = |k: &str| !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
        let Some((key, rest)) = line.split_once(':').filter(|(k, _)| key_ok(k)) else {
            last = None;
            if front.unread.len() < MAX_NOTES {
                front.unread.push((excerpt(line.trim()), "it isn't `key: value`".to_owned()));
            }
            continue;
        };
        last = Some(key.to_owned());
        let read = matches!(key, "title" | "layout") || (permalink && key == "permalink");
        if key == "pagination" {
            front.pagination = true;
        }
        let mut unread = |why: &str| {
            if front.unread.len() < MAX_NOTES {
                front.unread.push((key.to_owned(), why.to_owned()));
            }
        };
        if !read {
            unread("export writes its own front matter");
            continue;
        }
        match scalar(rest) {
            Ok(value) => {
                let slot = match key {
                    "title" => &mut front.title,
                    "layout" => &mut front.layout,
                    _ => &mut front.permalink,
                };
                if slot.is_some() {
                    unread("it is given twice");
                } else {
                    *slot = Some(value);
                }
            }
            Err(why) => unread(why),
        }
    }
    front.title = front.title.filter(|t| !t.is_empty());
    Ok(Some(front))
}

/// The front matter of a Hugo content file: TOML between two lines `+++`, or YAML between two lines `---` (read as
/// Eleventy's and Jekyll's is). `Ok(None)` when it has none, an error when it never closes. `title` and `layout` are
/// read, and every other key is said.
pub(crate) fn read_hugo_front(text: &str) -> Result<Option<Front>, String> {
    if fenced(text, "+++")?.is_none() {
        return read_front(text, false);
    }
    read_toml_front(text, "layout")
}

/// The front matter of a Zola content file, TOML between two lines `+++`: `title` and `template` (kept as the
/// layout) are read, and every other key is said. `Ok(None)` when it has none, an error when it never closes.
pub(crate) fn read_zola_front(text: &str) -> Result<Option<Front>, String> {
    read_toml_front(text, "template")
}

/// TOML front matter between two lines `+++`, with `title` and the key `layout_key` read into the title and layout.
fn read_toml_front(text: &str, layout_key: &str) -> Result<Option<Front>, String> {
    let Some((whole, content)) = fenced(text, "+++")? else { return Ok(None) };
    let mut front = Front { whole, ..Front::default() };
    let mut lines = slice(text, content).split('\n');
    let mut in_table = false;
    let note = |front: &mut Front, key: &str, why: &str| {
        if front.unread.len() < MAX_NOTES {
            front.unread.push((key.to_owned(), why.to_owned()));
        }
    };
    while let Some(line) = lines.next() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && !in_table {
            // A table: the keys after it belong to it.
            in_table = true;
            note(&mut front, &excerpt(trimmed), "export writes its own front matter");
            continue;
        }
        if in_table {
            continue;
        }
        let key_ok = |k: &str| !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
        let Some((key, rest)) = trimmed.split_once('=').map(|(k, r)| (k.trim(), r.trim())).filter(|(k, _)| key_ok(k)) else {
            note(&mut front, &excerpt(trimmed), "it isn't `key = value`");
            continue;
        };
        // A value that goes on over more lines: a multi-line string, an array or an inline table.
        let mut value = rest.to_owned();
        let triple = ["\"\"\"", "'''"].into_iter().find(|t| rest.starts_with(t));
        if let Some(t) = triple {
            let mut closed = rest.get(3..).is_some_and(|r| r.contains(t));
            while !closed {
                let Some(more) = lines.next() else { break };
                closed = more.contains(t);
            }
            value.clear();
        } else if rest.starts_with(['[', '{']) {
            let mut depth = bracket_depth(rest);
            while depth > 0 {
                let Some(more) = lines.next() else { break };
                depth = depth.saturating_add(bracket_depth(more));
            }
            value.clear();
        }
        if key != "title" && key != layout_key {
            note(&mut front, key, "export writes its own front matter");
            continue;
        }
        let result = if value.starts_with(['"', '\'']) { toml_string(&value) } else { Err("it isn't a quoted string on one line") };
        match result {
            Ok(v) => {
                let slot = if key == "title" { &mut front.title } else { &mut front.layout };
                if slot.is_some() {
                    note(&mut front, key, "it is given twice");
                } else {
                    *slot = Some(v);
                }
            }
            Err(why) => note(&mut front, key, why),
        }
    }
    front.title = front.title.filter(|t| !t.is_empty());
    Ok(Some(front))
}

/// How many brackets (`[`, `{`) `line` opens more than it closes outside its strings.
fn bracket_depth(line: &str) -> i64 {
    let mut depth = 0i64;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => {
                chars.next();
            }
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => break,
            (None, '[' | '{') => depth = depth.saturating_add(1),
            (None, ']' | '}') => depth = depth.saturating_sub(1),
            (None, _) => {}
        }
    }
    depth
}

/// A TOML string on one line: `"…"` (with the escapes `scalar` reads) or `'…'` (no escapes), and perhaps a
/// comment after it.
fn toml_string(rest: &str) -> Result<String, &'static str> {
    let quote = rest.chars().next().ok_or("it isn't a value on one line")?;
    let mut end = None;
    let mut chars = rest.char_indices().skip(1);
    while let Some((i, c)) = chars.next() {
        if c == quote {
            end = Some(i);
            break;
        }
        if c == '\\' && quote == '"' {
            chars.next();
        }
    }
    let end = end.ok_or("its quote never closes on the line")?;
    let after = rest.get(end.saturating_add(1)..).unwrap_or("").trim();
    if !after.is_empty() && !after.starts_with('#') {
        return Err("something follows its closing quote");
    }
    let literal = rest.get(..=end).unwrap_or("");
    if quote == '\'' {
        // A literal string holds a backslash as it is, and no quote.
        return Ok(literal.get(1..end).unwrap_or("").to_owned());
    }
    scalar(literal)
}

/// Whether the island `source` is exactly the page's title: `{{ title }}` or `{{ page.title }}`, bare or with
/// `| escape` (Nunjucks, Liquid), `{{ .Title }}` (Go), or an empty `{% block title %}{% endblock %}` (Jinja).
fn title_expr(dialect: Dialect, source: &str) -> bool {
    match dialect {
        Dialect::Jinja => empty_block(source, "title"),
        Dialect::GoTemplate => {
            let squashed: String = expr_inner(source).split_whitespace().collect();
            squashed == ".Title"
        }
        _ => {
            let inner = expr_inner(source);
            let squashed: String = inner.split_whitespace().collect();
            matches!(squashed.as_str(), "title" | "page.title" | "title|escape" | "page.title|escape")
        }
    }
}

/// Whether `source` is `{% block name %}{% endblock %}` and nothing else (white-space marks and space allowed).
fn empty_block(source: &str, name: &str) -> bool {
    let words = |tag: &str| -> Vec<String> {
        tag.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '+' | '~')).split_whitespace().map(str::to_owned).collect()
    };
    let Some(rest) = source.trim().strip_prefix("{%") else { return false };
    let Some((first, rest)) = rest.split_once("%}") else { return false };
    let Some(rest) = rest.trim_start().strip_prefix("{%") else { return false };
    let Some((second, rest)) = rest.split_once("%}") else { return false };
    let (a, b) = (words(first), words(second));
    rest.trim().is_empty()
        && a.len() == 2
        && a.first().is_some_and(|w| w == "block")
        && a.get(1).is_some_and(|w| w == name)
        && (b.len() == 1 || (b.len() == 2 && b.get(1).is_some_and(|w| w == name)))
        && b.first().is_some_and(|w| w == "endblock")
}

/// The text between the delimiters of `{{ … }}`, without the white-space marks.
fn expr_inner(source: &str) -> &str {
    let inner = source.strip_prefix("{{").and_then(|s| s.strip_suffix("}}")).unwrap_or("");
    let inner = inner.strip_prefix(['-', '+', '~']).unwrap_or(inner);
    inner.strip_suffix(['-', '+', '~']).unwrap_or(inner).trim()
}

/// Whether `{{ … }}` is the place a layout puts a page's content: `content` or `content | safe` (Nunjucks, Liquid),
/// `.Content` (Go). Jinja has none: a name there is the page's own.
fn content_expr(dialect: Dialect, source: &str) -> bool {
    let squashed: String = expr_inner(source).split_whitespace().collect();
    match dialect {
        Dialect::GoTemplate => squashed == ".Content",
        Dialect::Jinja => false,
        _ => matches!(squashed.as_str(), "content" | "content|safe"),
    }
}

/// `x.html` in `partial "x.html" .`, the one way a Go layout draws a part: a name in quotes and the context.
fn partial_spec(inner: &str) -> Option<String> {
    let rest = inner.strip_prefix("partial").filter(|r| r.starts_with(|c: char| c.is_ascii_whitespace()))?.trim_start();
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '`'))?;
    let after = rest.strip_prefix(quote)?;
    let end = after.find(quote)?;
    let (spec, tail) = (after.get(..end)?, after.get(end.saturating_add(1)..)?);
    (tail.trim() == "." && !spec.is_empty() && !spec.contains(['\\', '\n'])).then(|| spec.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scanner(text: &str) -> Scanner<'_> {
        scanner_for(text, Dialect::Svelte)
    }

    fn scanner_for(text: &str, dialect: Dialect) -> Scanner<'_> {
        Scanner {
            text,
            bytes: text.as_bytes(),
            dialect,
            bindings: &[],
            blocks: Vec::new(),
            notes: Vec::new(),
            template: None,
            nodes: Vec::new(),
            first: None,
            last: 0,
            root_inner: None,
            start: 0,
            root_props: None,
            root_tag: None,
            regions: Vec::new(),
            limit: text.len(),
            open_blocks: Vec::new(),
            held: Vec::new(),
            whole: false,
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

    #[test]
    fn an_astro_expression_enters_markup_where_an_operand_may_start_and_ignores_quotes_there() {
        let astro = |text: &str| scanner_for(text, Dialect::Astro).scan_expr(1).map(|end| text.get(..end.saturating_add(1)).unwrap_or("").to_owned());
        for (text, want) in [
            ("{a && <p>it's</p>} }", "{a && <p>it's</p>}"),
            ("{a ? <b>x}</b> : 'y'} }", "{a ? <b>x}</b> : 'y'}"),
            ("{<><i>{'}'}</i></>} }", "{<><i>{'}'}</i></>}"),
            ("{a < b} }", "{a < b}"),
            ("{a <b> c} }", "{a <b> c}"),
            ("{x.map(i => <li title=\"}\" {...p}>{i}</li>)} }", "{x.map(i => <li title=\"}\" {...p}>{i}</li>)}"),
            ("{/}/.test(a)} }", "{/}/.test(a)}"),
            ("{a && <br>} }", "{a && <br>}"),
            ("{x.map(i => <li><img src={i} alt=\"\">{i}</li>)} }", "{x.map(i => <li><img src={i} alt=\"\">{i}</li>)}"),
        ] {
            assert_eq!(astro(text).as_deref(), Ok(want), "{text}");
        }
        for text in ["{a && <p>x", "{a && <p>x</b>}", "{<p {a}", "{<>x}"] {
            assert!(astro(text).is_err(), "{text}");
        }
    }
}
