//! Renders a [`SiteIr`] as HTML files: one per page, then the stylesheet. It writes what the IR holds
//! and decides nothing about the site; every check was made when the IR was built.

use std::fmt::Write as _;

use craft_html::escape_dq;
use webcraft_model::IslandSyntax;

use crate::fill::{self, Filled, Filling, Judge, PageFill};
use crate::ir::{Attr, Data, ElementIr, Node, PageIr, SiteIr};
use crate::{ExportError, Lines, MAX_DEPTH, OutFile, PageMap, STYLESHEET, SiteMap};

/// The files of the site, pages first in site order and the stylesheet last, and where each element
/// and rule is in them. The line counts are made as the text is written, so the map is of the very
/// text returned.
pub fn render(ir: &SiteIr) -> Result<(Vec<OutFile>, SiteMap), ExportError> {
    let mut files = Vec::with_capacity(ir.pages.len().saturating_add(1));
    let mut pages = Vec::with_capacity(ir.pages.len());
    for page in &ir.pages {
        let head = page_head(ir, page, &page.title);
        let mut out = Writer {
            html: String::new(),
            lines: head.matches('\n').count(),
            map: PageMap::default(),
            syntax: Syntax::Html,
            extra: 0,
            pre: false,
            fill: None,
            here: Some(&page.file),
        };
        for node in &page.body {
            out.node(node, 1, &page.slug)?;
        }
        let (body, map) = (out.html, out.map);
        pages.push(map);
        files.push(OutFile { path: page.file.clone(), contents: document(head, &body) });
    }
    files.push(OutFile { path: STYLESHEET.to_owned(), contents: ir.stylesheet.clone() });
    files.extend(crate::targets::script_files(ir, STYLESHEET));
    Ok((files, SiteMap { pages, css: ir.css_map.clone() }))
}

/// The head of a page's document, the attributes of its `<body>` included.
fn page_head(ir: &SiteIr, page: &PageIr, title: &str) -> String {
    let mut extra = ir.head.clone();
    if let Some((media_type, ending)) = page.feed {
        let _ = writeln!(
            extra,
            "<link rel=\"alternate\" type=\"{media_type}\" title=\"{}\" href=\"/{}.{ending}\">",
            Syntax::Html.escape(&page.title),
            Syntax::Html.escape(&page.slug)
        );
    }
    let mut head = document_head_with(&Syntax::Html.escape(&ir.lang), &Syntax::Html.escape(title), ir.stylesheet_href, &extra);
    if !page.body_attrs.is_empty() {
        // The head ends with the line `<body>`; the attributes go in its tag, so no line is added.
        head.truncate(head.len().saturating_sub("<body>\n".len()));
        head.push_str("<body");
        for (name, value) in &page.body_attrs {
            let _ = write!(head, " {name}=\"{}\"", Syntax::Html.escape(value));
        }
        head.push_str(">\n");
    }
    head
}

/// One page of a site built by [`crate::site_ir_fill`], filled and written as a whole document (see [`crate::fill`]).
pub(crate) fn render_page_filled(ir: &SiteIr, page: &PageIr, with: &PageFill, judge: &dyn Judge) -> Result<Filled, ExportError> {
    let head = page_head(ir, page, if with.title.is_empty() { &page.title } else { &with.title });
    let mut out = Writer {
        html: String::new(),
        lines: head.matches('\n').count(),
        map: PageMap::default(),
        syntax: Syntax::Html,
        extra: 0,
        pre: false,
        fill: Some(Filling::new(with, judge)),
        here: Some(&page.file),
    };
    for node in &page.body {
        out.node(node, 1, &page.slug)?;
    }
    let (cut, refused_addresses) = out.fill.as_ref().map_or((false, 0), |f| (f.cut, f.refused));
    let mut body = out.html;
    if cut {
        let _ = writeln!(body, "  <p>{}</p>", Syntax::Html.escape(fill::CUT_SHORT));
    }
    Ok(Filled { html: document(head, &body), cut, refused_addresses })
}

/// The document up to and including `<body>`. `lang` and `title` are markup already: escaped text, or
/// for a template layout the engine's own tag that prints the title; `head` is whole lines of markup
/// the head ends with ([`crate::ir::SiteIr::head`]).
pub(crate) fn document_head(lang: &str, title: &str, head: &str) -> String {
    document_head_with(lang, title, STYLESHEET, head)
}

/// [`document_head`] linking the stylesheet at `href` (a markup-safe address) and with `extra`, whole
/// lines of markup, as the last of the `<head>`.
pub(crate) fn document_head_with(lang: &str, title: &str, href: &str, extra: &str) -> String {
    let mut s = String::new();
    s.push_str("<!doctype html>\n");
    let _ = writeln!(s, "<html lang=\"{lang}\">");
    s.push_str("<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    let _ = writeln!(s, "<title>{title}</title>");
    let _ = writeln!(s, "<link rel=\"stylesheet\" href=\"{href}\">");
    s.push_str(extra);
    s.push_str("</head>\n<body>\n");
    s
}

/// The closing tags of every document.
pub(crate) const DOCUMENT_END: &str = "</body>\n</html>\n";

/// The whole document: its head, the body and the closing tags.
fn document(head: String, body: &str) -> String {
    let mut s = head;
    s.push_str(body);
    s.push_str(DOCUMENT_END);
    s
}

/// Which language the text and attribute values are escaped for. The writer is the one element writer
/// there is: a template target is this writer with another `Syntax`, never a writer of its own.
///
/// Every syntax escapes as HTML does. The template syntaxes also make their own delimiters inert, and
/// they do it the same way: `{` and `}` are written as the character references `&#123;` and
/// `&#125;`, which a browser shows as `{` and `}` and no template engine reads as a delimiter. Both
/// braces, not only `{`: Nunjucks refuses a stray `#}` ("unexpected end of comment"), found by
/// building the Eleventy target for real, and Astro reads `}` as the end of an expression. A reference
/// works in text and in an attribute value alike, where `{% raw %}` could not go, and it needs no
/// engine-specific quoting that would itself need escaping.
///
/// The component syntaxes do the same where braces mean code (JSX for React and Solid, Svelte), and
/// otherwise as their language needs: Vue puts `v-pre` on the topmost elements that hold no Vue island
/// and writes braces as references in text outside them, and a Web Component's markup, which sits in a JavaScript template literal, has `` ` ``, `\` and `${` escaped. Beyond escaping,
/// a syntax decides only an attribute's name, how a void element ends and an attribute every top-level
/// element carries; the writer does the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    /// Plain HTML: no delimiters.
    Html,
    /// Nunjucks (Eleventy): `{{`, `{%`, `{#`.
    Nunjucks,
    /// Liquid (Jekyll): `{{`, `{%`.
    Liquid,
    /// Go templates (Hugo): `{{`.
    Hugo,
    /// Astro: `{` and `}` hold expressions.
    Astro,
    /// Askama: `{{`, `{%`, `{#`.
    Askama,
    /// Tera (Zola): `{{`, `{%`, `{#`.
    Tera,
    /// JSX for React: `{` and `}` hold expressions, `class` is `className`, void elements close with `/>`.
    Jsx,
    /// TSX for React: written exactly as [`Syntax::Jsx`]. It differs in what it writes as it is
    /// (see [`Syntax::writes`]): JSX is valid TSX.
    Tsx,
    /// JSX for Solid: as [`Syntax::Jsx`], but `class` stays `class`.
    SolidJsx,
    /// TSX for Solid: written exactly as [`Syntax::SolidJsx`].
    SolidTsx,
    /// A Vue template: the topmost elements that hold no Vue island carry `v-pre`, so nothing inside
    /// them is read as Vue syntax and their text needs no more than HTML escaping. An element that holds
    /// an island has none (Vue must compile the island), and the rule applies again to its children;
    /// text outside every `v-pre` element has its braces written as references, as the template
    /// syntaxes do.
    Vue,
    /// Svelte: `{` and `}` hold expressions, in text and in attribute values.
    Svelte,
    /// Markup inside a JavaScript template literal: `` ` ``, `\` and `${` are escaped on top of HTML.
    WebComponent,
}

impl Syntax {
    /// `text` as it may stand in element content or in a double-quoted attribute value of this syntax.
    pub fn escape(self, text: &str) -> String {
        let html = escape_dq(text);
        match self {
            Syntax::Html | Syntax::Vue => html,
            Syntax::WebComponent => {
                // After HTML escaping, so the backslashes added here are not escaped again.
                let mut out = String::with_capacity(html.len());
                let mut chars = html.chars().peekable();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => out.push_str("\\\\"),
                        '`' => out.push_str("\\`"),
                        '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
                        c => out.push(c),
                    }
                }
                out
            }
            Syntax::Nunjucks
            | Syntax::Liquid
            | Syntax::Hugo
            | Syntax::Askama
            | Syntax::Tera
            | Syntax::Astro
            | Syntax::Jsx
            | Syntax::Tsx
            | Syntax::SolidJsx
            | Syntax::SolidTsx
            | Syntax::Svelte => {
                let mut out = String::with_capacity(html.len());
                for c in html.chars() {
                    match c {
                        '{' => out.push_str("&#123;"),
                        '}' => out.push_str("&#125;"),
                        c => out.push(c),
                    }
                }
                out
            }
        }
    }

    /// The name of attribute `name` in this syntax: React's `className` for `class`, and the like.
    pub fn attr_name(self, name: &str) -> &str {
        match self {
            Syntax::Jsx | Syntax::Tsx => match name {
                "class" => "className",
                "for" => "htmlFor",
                "tabindex" => "tabIndex",
                "colspan" => "colSpan",
                "rowspan" => "rowSpan",
                "srcset" => "srcSet",
                "datetime" => "dateTime",
                "readonly" => "readOnly",
                "maxlength" => "maxLength",
                "autocomplete" => "autoComplete",
                "crossorigin" => "crossOrigin",
                "allowfullscreen" => "allowFullScreen",
                "referrerpolicy" => "referrerPolicy",
                "enctype" => "encType",
                "srclang" => "srcLang",
                "playsinline" => "playsInline",
                other => other,
            },
            _ => name,
        }
    }

    /// How a void element's tag ends.
    pub fn void_end(self) -> &'static str {
        match self {
            Syntax::Jsx | Syntax::Tsx | Syntax::SolidJsx | Syntax::SolidTsx | Syntax::Vue | Syntax::Svelte => " />",
            _ => ">",
        }
    }

    /// Whether code of `syntax` is written as it is in this syntax, rather than kept as a comment: the
    /// one rule the writer, the page code and the report share. Plain HTML writes an HTML island as
    /// it is, and so do the template targets (Nunjucks, Liquid, Hugo, askama, Tera), which pass HTML
    /// through. The framework targets, including Web Components, write none of it: a comment stands
    /// where the island was. A TSX syntax writes its JSX twin's code too, since JSX is valid TSX;
    /// the reverse is not so.
    pub fn writes(self, syntax: IslandSyntax) -> bool {
        match self {
            Syntax::Html => syntax == IslandSyntax::Html,
            Syntax::WebComponent => false,
            Syntax::Nunjucks => matches!(syntax, IslandSyntax::Nunjucks | IslandSyntax::Html),
            Syntax::Liquid => matches!(syntax, IslandSyntax::Liquid | IslandSyntax::Html),
            Syntax::Hugo => matches!(syntax, IslandSyntax::GoTemplate | IslandSyntax::Html),
            Syntax::Astro => syntax == IslandSyntax::Astro,
            Syntax::Askama => matches!(syntax, IslandSyntax::Jinja | IslandSyntax::Html),
            // Tera reads most of Jinja but not all of it, so a Jinja island is kept as a comment, not passed on.
            Syntax::Tera => syntax == IslandSyntax::Html,
            Syntax::Jsx => syntax == IslandSyntax::Jsx,
            Syntax::Tsx => matches!(syntax, IslandSyntax::Jsx | IslandSyntax::Tsx),
            Syntax::SolidJsx => syntax == IslandSyntax::SolidJsx,
            Syntax::SolidTsx => matches!(syntax, IslandSyntax::SolidJsx | IslandSyntax::SolidTsx),
            Syntax::Vue => syntax == IslandSyntax::Vue,
            Syntax::Svelte => syntax == IslandSyntax::Svelte,
        }
    }

    /// The comment an island of another syntax is replaced by: valid wherever an element may stand in
    /// this syntax (a JSX comment in JSX, an HTML comment elsewhere). Its words are fixed, so nothing
    /// of the island reaches it.
    pub fn island_placeholder(self, island: IslandSyntax) -> String {
        let text = self.escape(&format!("webcraft: {} code kept in the site file", island.name()));
        match self {
            Syntax::Jsx | Syntax::Tsx | Syntax::SolidJsx | Syntax::SolidTsx => format!("{{/* {text} */}}"),
            _ => format!("<!-- {text} -->"),
        }
    }

    /// The attribute the topmost elements of a fragment carry, if any: those that hold no island of this
    /// syntax (an element that holds one gets none, and the rule applies again to its children).
    pub fn root_attribute(self) -> Option<&'static str> {
        match self {
            Syntax::Vue => Some("v-pre"),
            _ => None,
        }
    }
}

/// `nodes` written as the body of a document is, in `syntax`, `levels` levels further in than one level.
/// The files of a template or component target are made of these: a page's own content, and each shared
/// part. `page` names the page in a depth error.
pub(crate) fn fragment(nodes: &[Node], syntax: Syntax, page: &str, levels: usize) -> Result<String, ExportError> {
    let mut out = Writer { html: String::new(), lines: 0, map: PageMap::default(), syntax, extra: levels, pre: false, fill: None, here: None };
    for node in nodes {
        out.node(node, 1, page)?;
    }
    Ok(out.html)
}

/// The attributes written bare when they have no value.
const BARE: [&str; 12] = [
    "hidden",
    "allowfullscreen",
    "data-video-play",
    "required",
    "controls",
    "playsinline",
    "loop",
    "default",
    "data-carousel",
    "data-slides",
    "data-slide",
    "data-written",
];

struct Writer<'f> {
    html: String,
    /// The lines of the file written so far, the document head's included: the line the next write ends on.
    lines: usize,
    map: PageMap,
    syntax: Syntax,
    /// Levels of indentation added to every line, for a fragment written inside a component.
    extra: usize,
    /// The element being written stands inside one that carries the syntax's root attribute (`v-pre`).
    pre: bool,
    /// Filling a page that shows data (WC-28b, [`crate::fill`]); `None` for every static target.
    fill: Option<Filling<'f>>,
    /// The file of the page being written, in plain HTML: a link to it is marked. `None` for a template target, where pages share the menu.
    here: Option<&'f str>,
}

impl Writer<'_> {
    /// What a link to the page it is on says besides its address, so a screen reader can tell which link of a menu that is: looks tell only
    /// the people who see them.
    fn current(&self, el: &ElementIr) -> &'static str {
        let to = el.attrs.iter().find(|(name, _)| el.tag == "a" && name == "href").map(|(_, to)| to.strip_prefix('/').unwrap_or(to));
        let to = to.map(|to| if to.is_empty() { "index.html" } else { to });
        if to.is_some() && to == self.here { " aria-current=\"page\"" } else { "" }
    }

    fn indent(&self, depth: usize) -> String {
        "  ".repeat(depth.saturating_sub(1).saturating_add(self.extra))
    }

    /// `text` as it stands in element content: escaped as the syntax does, and for Vue, outside every
    /// `v-pre` element (`pre` false), with `{` and `}` as references so no `{{` is ever an interpolation.
    fn text(&self, text: &str, pre: bool) -> String {
        let escaped = self.syntax.escape(text);
        if self.syntax != Syntax::Vue || pre {
            return escaped;
        }
        let mut out = String::with_capacity(escaped.len());
        for c in escaped.chars() {
            match c {
                '{' => out.push_str("&#123;"),
                '}' => out.push_str("&#125;"),
                c => out.push(c),
            }
        }
        out
    }

    /// Writes one line (or more, if the text holds a newline) and counts the newlines written.
    fn put(&mut self, line: std::fmt::Arguments<'_>) {
        let before = self.html.len();
        let _ = writeln!(self.html, "{line}");
        self.lines = self.lines.saturating_add(self.html.get(before..).map_or(0, |written| written.matches('\n').count()));
    }

    fn node(&mut self, node: &Node, depth: usize, page: &str) -> Result<(), ExportError> {
        let indent = self.indent(depth);
        match node {
            Node::Text(t) => {
                self.put(format_args!("{indent}{}", self.text(t, self.pre)));
                Ok(())
            }
            Node::Element(el) => self.element(el, depth, page),
            Node::Island { syntax, source, path } => {
                self.island(*syntax, source, path, depth, page)?;
                Ok(())
            }
        }
    }

    /// Writes an island: its source as it is when this syntax is its own, re-indented to `depth` (the
    /// lines lose the indentation they all share and gain this one; nothing else changes), and
    /// otherwise the comment saying where it stayed. Never read, only copied.
    fn island(&mut self, syntax: IslandSyntax, source: &str, path: &[usize], depth: usize, page: &str) -> Result<(), ExportError> {
        if depth > MAX_DEPTH {
            return Err(ExportError::TooDeep(page.to_owned()));
        }
        let first = self.lines.saturating_add(1);
        let indent = self.indent(depth);
        if self.syntax.writes(syntax) {
            for line in reindent(source) {
                if line.is_empty() {
                    self.put(format_args!(""));
                } else {
                    self.put(format_args!("{indent}{line}"));
                }
            }
        } else {
            self.put(format_args!("{indent}{}", self.syntax.island_placeholder(syntax)));
        }
        if self.lines >= first {
            self.map.html.insert(path.to_vec(), Lines { first, last: self.lines });
        }
        Ok(())
    }

    /// The name `name` is written as on `el`: the syntax's own, except that React reads `value` on a field a reader types into as a
    /// field only the program may change, so a starting value is `defaultValue` there. A checkbox, a radio button and a hidden
    /// field keep `value`: it is what they send.
    fn attr_name<'a>(&self, el: &'a ElementIr, name: &'a str) -> &'a str {
        let react = matches!(self.syntax, Syntax::Jsx | Syntax::Tsx);
        let typed = el.attrs.iter().any(|(n, v)| n == "type" && !matches!(v.as_str(), "checkbox" | "radio" | "hidden"));
        if react && name == "value" && el.tag == "input" && typed { "defaultValue" } else { self.syntax.attr_name(name) }
    }

    /// React warns when a textarea's starting text is its children, and reads that text as a field only the program may change.
    /// The starting text is `defaultValue`, as a typed input's `value` is ([`Self::attr_name`]). Every other syntax writes it as
    /// the element's content, which is what HTML does.
    fn react_textarea_text<'a>(&self, el: &'a ElementIr) -> Option<&'a str> {
        if !matches!(self.syntax, Syntax::Jsx | Syntax::Tsx) || el.tag != "textarea" {
            return None;
        }
        match el.children.as_slice() {
            [Node::Text(text)] => Some(text.as_str()),
            _ => None,
        }
    }

    /// Sets whether the element being written holds raw text (`script`, `style`), where no hole may stand; returns what it was.
    fn raw_text(&mut self, now: bool) -> bool {
        self.fill.as_mut().is_some_and(|f| std::mem::replace(&mut f.raw_text, now))
    }

    /// When `el`'s only child is a hole of a page being filled, or it is a text area that starts from one, the value as markup, so the
    /// element is written on one line.
    fn lone_hole(&self, el: &ElementIr) -> Result<Option<String>, ExportError> {
        if let (Some(fill), Some(Data::Text(name))) = (self.fill.as_ref(), &el.data) {
            return Ok(Some(fill.starting_text(name)));
        }
        let (Some(fill), [Node::Element(only)]) = (self.fill.as_ref(), el.children.as_slice()) else { return Ok(None) };
        fill.in_place(only).transpose()
    }

    /// Writes the children of a repeat once for each of its rows, then the link to the rows after them (WC-28b). Stops at
    /// the judge's [`fill::Judge::most_bytes`] (by default [`fill::MAX_OUTPUT`]): the rows left are a "More" link away.
    fn repeat(&mut self, el: &ElementIr, depth: usize, page: &str) -> Result<(), ExportError> {
        let Some(fill) = self.fill.as_ref().map(|f| f.fill) else { return Ok(()) };
        let Some(rows) = fill.repeats.get(&el.path) else { return Ok(()) };
        let inner = depth.saturating_add(1);
        let mut last: Option<&str> = None;
        let mut cut = false;
        let mut heads = rows.heads.iter().peekable();
        let level = rows.level.clamp(2, 6);
        if let (true, Some(words)) = (rows.rows.is_empty(), &rows.empty) {
            let indent = self.indent(inner);
            self.put(format_args!("{indent}<p>{}</p>", craft_html::escape(words)));
        }
        for (index, (id, row)) in rows.rows.iter().enumerate() {
            if self.fill.as_ref().is_some_and(|f| self.html.len().saturating_add(f.read) >= f.judge.most_bytes()) {
                cut = true;
                break;
            }
            // A grouped repeat's heading for the group this row starts (#206e): text-escaped, like every value.
            while let Some((_, text)) = heads.next_if(|(at, _)| *at <= index) {
                let indent = self.indent(inner);
                self.put(format_args!("{indent}<h{level}>{}</h{level}>", craft_html::escape(text)));
            }
            if let Some(f) = self.fill.as_mut() {
                f.row = Some(row);
            }
            let written = el.children.iter().try_for_each(|child| self.node(child, inner, page));
            if let Some(f) = self.fill.as_mut() {
                f.row = None;
            }
            written?;
            last = Some(id);
        }
        if cut && let Some(f) = self.fill.as_mut() {
            f.cut = true;
        }
        if (rows.more || cut)
            && let Some(id) = last
        {
            let indent = self.indent(inner);
            self.put(format_args!("{indent}<a href=\"{}\">{}</a>", fill::more_href(&rows.param, id, &fill.page), fill::MORE));
        }
        Ok(())
    }

    /// What a visitor wrote as Markdown (WC-48), in the element opened by `open`; nothing at all when they wrote nothing. Not inlined, so
    /// that `element`, which recurses, keeps a small frame.
    #[inline(never)]
    fn written(&mut self, el: &ElementIr, open: &str, depth: usize, page: &str) -> Result<(), ExportError> {
        let (Some(fill), Some(Data::Markdown { name, under })) = (self.fill.as_mut(), &el.data) else { return Ok(()) };
        let source = fill.value(name).map_or("", |v| v.text.as_str());
        fill.read = fill.read.saturating_add(source.len().saturating_mul(fill::MARKDOWN_COST));
        let nodes = fill.markdown(source, *under, &el.path);
        if nodes.is_empty() {
            return Ok(());
        }
        // Written from the top, not from here: how deep a visitor nests is bounded by the reader, and never fails a deep page.
        let levels = depth.saturating_add(self.extra);
        let mut text = fragment(&nodes, self.syntax, page, levels)?;
        // A text that comes to much more than itself, such as a table of empty cells, isn't worth it: it is shown as it was typed.
        let indents = text.matches('\n').count().saturating_mul(levels).saturating_mul(2);
        if text.len().saturating_sub(indents) > source.len().saturating_mul(16).saturating_add(64 * 1024) {
            text = fragment(&crate::markdown::as_typed(source, &el.path), self.syntax, page, levels)?;
        }
        let indent = self.indent(depth);
        self.put(format_args!("{indent}{open}"));
        self.put(format_args!("{}", text.trim_end_matches('\n')));
        self.put(format_args!("{indent}</{}>", el.tag));
        Ok(())
    }

    /// Writes an element and records its lines, from its opening tag's line to its closing tag's.
    fn element(&mut self, el: &ElementIr, depth: usize, page: &str) -> Result<(), ExportError> {
        if depth > MAX_DEPTH {
            return Err(ExportError::TooDeep(page.to_owned()));
        }
        let first = self.lines.saturating_add(1);
        let indent = self.indent(depth);
        // A hole stands for its value alone: no element is written (WC-28b).
        if let Some(text) = self.fill.as_ref().and_then(|fill| fill.in_place(el)) {
            let text = text?;
            if !text.is_empty() {
                self.put(format_args!("{indent}{text}"));
            }
            return Ok(());
        }
        if self.fill.as_ref().is_some_and(|fill| fill.lacks(el)) {
            return Ok(());
        }
        let mut open = format!("<{}", el.tag);
        // The topmost element that holds no island of this syntax carries the root attribute; below it
        // nothing needs one.
        let mut marked = false;
        if !self.pre
            && let Some(attr) = self.syntax.root_attribute()
            && !holds_island(el, self.syntax)
        {
            let _ = write!(open, " {attr}");
            marked = true;
        }
        let inside = self.pre || marked;
        for (name, value) in &el.attrs {
            let written = self.attr_name(el, name);
            if value.is_empty() && BARE.contains(&name.as_str()) {
                // A boolean attribute: its being there is the whole of it (JSX would read `=""` as false).
                let _ = write!(open, " {written}");
            } else {
                let _ = write!(open, " {written}=\"{}\"", self.syntax.escape(value));
            }
        }
        open.push_str(self.current(el));
        // The address or value a hole gives, checked by the rule of `crate::fill` (WC-28b): written only if it passes.
        if let (Some(fill), Some(Data::Attr(hole))) = (self.fill.as_mut(), &el.data)
            && let Some(value) = fill.attr(hole)
        {
            let _ = match hole.attr {
                Attr::Checked | Attr::Selected => write!(open, " {}", hole.attr.name()),
                _ => write!(open, " {}=\"{value}\"", hole.attr.name()),
            };
        }
        if let (Some(fill), Some(Data::Attr(hole))) = (self.fill.as_ref(), &el.data)
            && let Some(alt) = &hole.alt
        {
            if let Some((width, height)) = fill.value(&hole.name).and_then(|v| v.size) {
                let _ = write!(open, " width=\"{width}\" height=\"{height}\"");
            }
            let _ = write!(open, " alt=\"{}\"", fill.alt(alt));
        }
        // A textarea's starting text is a child in the IR (HTML's content). React gets it as an attribute and no children.
        let starting = self.react_textarea_text(el);
        if let Some(text) = starting {
            let _ = write!(open, " defaultValue=\"{}\"", self.syntax.escape(text));
        }
        let childless = el.void || starting.is_some();
        open.push_str(if childless { self.syntax.void_end() } else { ">" });
        if let Some((name, value)) = el.attrs.first()
            && name == "class"
        {
            self.map.class.insert(el.path.clone(), value.clone());
        }
        let repeat = self.fill.is_some() && el.data == Some(Data::Repeat);
        // A month grid (#206f) or a part that serve draws (WC-36): its box, holding lines whose every text is escaped where they are written.
        let drawn = self.fill.as_ref().and_then(|f| match el.data {
            Some(Data::MonthGrid) => f.fill.grids.get(&el.path).map(fill::grid_lines),
            Some(Data::Served) => f.fill.served.get(&el.path).map(|blocks| crate::served::lines(blocks)),
            _ => None,
        });
        if let Some(lines) = drawn {
            self.put(format_args!("{indent}{open}"));
            let inner = self.indent(depth.saturating_add(1));
            for line in lines {
                self.put(format_args!("{inner}{line}"));
            }
            self.put(format_args!("{indent}</{}>", el.tag));
        } else if self.fill.is_some() && matches!(el.data, Some(Data::Markdown { .. })) {
            self.written(el, &open, depth, page)?;
        } else if let (Some(fill), Some(Data::Options(from))) = (self.fill.as_ref(), &el.data) {
            let lines = fill.option_lines(&el.path, from.as_deref());
            self.put(format_args!("{indent}{open}"));
            el.children.iter().try_for_each(|child| self.node(child, depth.saturating_add(1), page))?;
            let inner = self.indent(depth.saturating_add(1));
            for line in lines {
                self.put(format_args!("{inner}{line}"));
            }
            self.put(format_args!("{indent}</{}>", el.tag));
        } else if childless {
            self.put(format_args!("{indent}{open}"));
        } else if repeat {
            self.put(format_args!("{indent}{open}"));
            self.repeat(el, depth, page)?;
            self.put(format_args!("{indent}</{}>", el.tag));
        } else if let Some(inline) = self.lone_hole(el)? {
            self.put(format_args!("{indent}{open}{inline}</{}>", el.tag));
        } else if let [] | [Node::Text(_)] = el.children.as_slice() {
            let text = match el.children.first() {
                Some(Node::Text(t)) => self.text(t, inside),
                _ => String::new(),
            };
            self.put(format_args!("{indent}{open}{text}</{}>", el.tag));
        } else if el.inline {
            self.inline_element(el, &open, inside, depth, page)?;
        } else {
            self.put(format_args!("{indent}{open}"));
            let outer = std::mem::replace(&mut self.pre, inside);
            let raw = self.raw_text(matches!(el.tag, "script" | "style"));
            let written = el.children.iter().try_for_each(|child| self.node(child, depth.saturating_add(1), page));
            self.raw_text(raw);
            self.pre = outer;
            written?;
            self.put(format_args!("{indent}</{}>", el.tag));
        }
        self.map.html.insert(el.path.clone(), Lines { first, last: self.lines });
        Ok(())
    }
}

/// The elements a run of text is written with on one line ([`ElementIr::inline`]): only those Markdown writes inside text.
const PHRASING: [&str; 6] = ["a", "em", "strong", "del", "code", "br"];

/// Whether `node` is text or an element that stands inside a run of text.
fn is_phrasing(node: &Node) -> bool {
    match node {
        Node::Text(_) => true,
        Node::Element(el) => PHRASING.contains(&el.tag) && el.data.is_none() && el.children.iter().all(is_phrasing),
        Node::Island { .. } => false,
    }
}

impl Writer<'_> {
    /// An element whose runs of text are written as they are ([`ElementIr::inline`]): all on one line when it holds only a run,
    /// else each run on a line, and a list inside an item on lines of its own. Not inlined: `element` recurses, and its frame
    /// stays as small as it was without this (a tree at the depth limit runs on a test thread's stack).
    #[inline(never)]
    fn inline_element(&mut self, el: &ElementIr, open: &str, inside: bool, depth: usize, page: &str) -> Result<(), ExportError> {
        let indent = self.indent(depth);
        if el.children.iter().all(is_phrasing) {
            let run = self.run(&el.children, inside);
            self.put(format_args!("{indent}{open}{run}</{}>", el.tag));
            return Ok(());
        }
        self.put(format_args!("{indent}{open}"));
        let outer = std::mem::replace(&mut self.pre, inside);
        let inner = self.indent(depth.saturating_add(1));
        let mut written = Ok(());
        let mut rest = el.children.as_slice();
        while let Some(first) = rest.first() {
            if is_phrasing(first) {
                let n = rest.iter().take_while(|c| is_phrasing(c)).count();
                let run = self.run(&rest[..n], inside);
                self.put(format_args!("{inner}{run}"));
                rest = &rest[n..];
            } else {
                written = self.node(first, depth.saturating_add(1), page);
                if written.is_err() {
                    break;
                }
                rest = &rest[1..];
            }
        }
        self.pre = outer;
        written?;
        self.put(format_args!("{indent}</{}>", el.tag));
        Ok(())
    }

    /// A run of text and phrasing elements as one line: text escaped as everywhere else, a line break in it (a code block's)
    /// as `&#10;` so every syntax keeps it (JSX would fold a real one into a space).
    fn run(&self, nodes: &[Node], pre: bool) -> String {
        let mut out = String::new();
        // An explicit stack of what is left to write, so a deep run can't overflow it.
        enum Step<'a> {
            Node(&'a Node),
            Close(&'static str),
        }
        let mut stack: Vec<Step<'_>> = nodes.iter().rev().map(Step::Node).collect();
        while let Some(step) = stack.pop() {
            match step {
                Step::Close(tag) => {
                    let _ = write!(out, "</{tag}>");
                }
                Step::Node(Node::Text(t)) => out.push_str(&self.text(t, pre).replace('\n', "&#10;")),
                Step::Node(Node::Element(el)) => {
                    let _ = write!(out, "<{}", el.tag);
                    for (name, value) in &el.attrs {
                        let _ = write!(out, " {}=\"{}\"", self.attr_name(el, name), self.syntax.escape(value));
                    }
                    out.push_str(self.current(el));
                    if el.void {
                        out.push_str(self.syntax.void_end());
                    } else {
                        out.push('>');
                        stack.push(Step::Close(el.tag));
                        stack.extend(el.children.iter().rev().map(Step::Node));
                    }
                }
                // Never in a run (`is_phrasing`).
                Step::Node(Node::Island { .. }) => {}
            }
        }
        out
    }
}

/// Whether `el` holds an island that `syntax` writes as it is. Walks with its own stack.
fn holds_island(el: &ElementIr, syntax: Syntax) -> bool {
    let mut todo: Vec<&Node> = el.children.iter().collect();
    while let Some(node) = todo.pop() {
        match node {
            Node::Island { syntax: kept, .. } if syntax.writes(*kept) => return true,
            Node::Element(inner) => todo.extend(inner.children.iter()),
            Node::Island { .. } | Node::Text(_) => {}
        }
    }
    false
}

/// The lines of `source` without the leading spaces and tabs every non-blank line shares, and without
/// trailing blank lines: what is left to indent to a depth. Blank lines are kept empty. The common
/// indentation is counted in characters of the same kind (a prefix both lines have), so a tab is never
/// taken for spaces.
pub(crate) fn reindent(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut common: Option<&str> = None;
    for line in lines.iter().filter(|l| !l.trim().is_empty()) {
        let lead = line.get(..line.len().saturating_sub(line.trim_start_matches([' ', '\t']).len())).unwrap_or("");
        common = Some(match common {
            None => lead,
            Some(c) => {
                let n = c.bytes().zip(lead.bytes()).take_while(|(a, b)| a == b).count();
                c.get(..n).unwrap_or("")
            }
        });
    }
    let cut = common.map_or(0, str::len);
    let mut out: Vec<String> = lines.iter().map(|l| if l.trim().is_empty() { String::new() } else { l.get(cut..).unwrap_or(l).to_owned() }).collect();
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}
