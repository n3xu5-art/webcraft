//! Renders a [`SiteIr`] as HTML files: one per page, then the stylesheet. It writes what the IR holds
//! and decides nothing about the site; every check was made when the IR was built.

use std::fmt::Write as _;

use craft_html::escape_dq;

use crate::ir::{ElementIr, Node, PageIr, SiteIr};
use crate::{ExportError, Lines, MAX_DEPTH, OutFile, PageMap, STYLESHEET, SiteMap};

/// The files of the site, pages first in site order and the stylesheet last, and where each element
/// and rule is in them. The line counts are made as the text is written, so the map is of the very
/// text returned.
pub fn render(ir: &SiteIr) -> Result<(Vec<OutFile>, SiteMap), ExportError> {
    let mut files = Vec::with_capacity(ir.pages.len().saturating_add(1));
    let mut pages = Vec::with_capacity(ir.pages.len());
    for page in &ir.pages {
        let head = document_head(ir, page);
        let mut out = Writer { html: String::new(), lines: head.matches('\n').count(), map: PageMap::default() };
        for node in &page.body {
            out.node(node, 1, &page.slug)?;
        }
        let (body, map) = (out.html, out.map);
        pages.push(map);
        files.push(OutFile { path: page.file.clone(), contents: document(head, &body) });
    }
    files.push(OutFile { path: STYLESHEET.to_owned(), contents: ir.stylesheet.clone() });
    Ok((files, SiteMap { pages, css: ir.css_map.clone() }))
}

/// The document up to and including `<body>`.
fn document_head(ir: &SiteIr, page: &PageIr) -> String {
    let mut s = String::new();
    s.push_str("<!doctype html>\n");
    let _ = writeln!(s, "<html lang=\"{}\">", escape_dq(&ir.lang));
    s.push_str("<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    let _ = writeln!(s, "<title>{}</title>", escape_dq(&page.title));
    let _ = writeln!(s, "<link rel=\"stylesheet\" href=\"{STYLESHEET}\">");
    s.push_str("</head>\n<body>\n");
    s
}

/// The whole document: its head, the body and the closing tags.
fn document(head: String, body: &str) -> String {
    let mut s = head;
    s.push_str(body);
    s.push_str("</body>\n</html>\n");
    s
}

struct Writer {
    html: String,
    /// The lines of the file written so far, the document head's included: the line the next write ends on.
    lines: usize,
    map: PageMap,
}

impl Writer {
    /// Writes one line (or more, if the text holds a newline) and counts the newlines written.
    fn put(&mut self, line: std::fmt::Arguments<'_>) {
        let before = self.html.len();
        let _ = writeln!(self.html, "{line}");
        self.lines = self.lines.saturating_add(self.html.get(before..).map_or(0, |written| written.matches('\n').count()));
    }

    fn node(&mut self, node: &Node, depth: usize, page: &str) -> Result<(), ExportError> {
        let indent = "  ".repeat(depth.saturating_sub(1));
        match node {
            Node::Text(t) => {
                self.put(format_args!("{indent}{}", escape_dq(t)));
                Ok(())
            }
            Node::Element(el) => self.element(el, depth, page),
        }
    }

    /// Writes an element and records its lines, from its opening tag's line to its closing tag's.
    fn element(&mut self, el: &ElementIr, depth: usize, page: &str) -> Result<(), ExportError> {
        if depth > MAX_DEPTH {
            return Err(ExportError::TooDeep(page.to_owned()));
        }
        let first = self.lines.saturating_add(1);
        let indent = "  ".repeat(depth.saturating_sub(1));
        let mut open = format!("<{}", el.tag);
        for (name, value) in &el.attrs {
            let _ = write!(open, " {name}=\"{}\"", escape_dq(value));
        }
        open.push('>');
        if let Some((name, value)) = el.attrs.first()
            && name == "class"
        {
            self.map.class.insert(el.path.clone(), value.clone());
        }
        if el.void {
            self.put(format_args!("{indent}{open}"));
        } else if let [] | [Node::Text(_)] = el.children.as_slice() {
            let text = match el.children.first() {
                Some(Node::Text(t)) => escape_dq(t),
                _ => String::new(),
            };
            self.put(format_args!("{indent}{open}{text}</{}>", el.tag));
        } else {
            self.put(format_args!("{indent}{open}"));
            for child in &el.children {
                self.node(child, depth.saturating_add(1), page)?;
            }
            self.put(format_args!("{indent}</{}>", el.tag));
        }
        self.map.html.insert(el.path.clone(), Lines { first, last: self.lines });
        Ok(())
    }
}
