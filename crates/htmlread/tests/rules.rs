//! The tree rules one by one: void elements, end tags, each implicit close, whitespace, decoding.

use webcraft_htmlread::{Element, Limits, Node, Tree, parse};

fn tree(html: &str) -> Tree {
    parse(html, Limits::default())
}

/// The tree as a compact string: `a(b,"text",c)`, attributes left out.
fn shape(html: &str) -> String {
    fn nodes(list: &[Node], out: &mut String) {
        // Test-only recursion, over small trees.
        for (i, node) in list.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            match node {
                Node::Text(t) => out.push_str(&format!("{t:?}")),
                Node::Element(e) => {
                    out.push_str(&e.name);
                    if !e.children.is_empty() {
                        out.push('(');
                        nodes(&e.children, out);
                        out.push(')');
                    }
                }
            }
        }
    }
    let mut out = String::new();
    nodes(&tree(html).children, &mut out);
    out
}

fn first(html: &str) -> Element {
    match tree(html).children.first() {
        Some(Node::Element(e)) => e.clone(),
        Some(other) => panic!("no element first: {other:?}"),
        None => panic!("empty"),
    }
}

#[test]
fn names_are_lower_case_and_nothing_is_invented() {
    assert_eq!(shape("<DIV><P>Hi</P></DIV>"), "div(p(\"Hi\"))");
    assert_eq!(shape("<p>Hi"), "p(\"Hi\")");
    assert_eq!(shape("text"), "\"text\"");
    assert_eq!(shape(""), "");
    assert_eq!(shape("<html><body><p>x</p></body></html>"), "html(body(p(\"x\")))");
    assert_eq!(shape("<html><p>x</p></html>"), "html(p(\"x\"))");
}

#[test]
fn void_elements_never_take_children() {
    assert_eq!(shape("<p>a<br>b</p>"), "p(\"a\",br,\"b\")");
    assert_eq!(shape("<img src=x>after"), "img,\"after\"");
    assert_eq!(shape("<div><hr>text<input><meta></div>"), "div(hr,\"text\",input,meta)");
    assert_eq!(shape("<br></br>x"), "br,\"x\"");
    for name in ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"] {
        assert_eq!(shape(&format!("<{name}>x</{name}>")), format!("{name},\"x\""), "{name}");
    }
    // A self-closing slash on a void element changes nothing; on another one it is an open tag.
    assert_eq!(shape("<br/>x"), "br,\"x\"");
    assert_eq!(shape("<div/>x"), "div(\"x\")");
}

#[test]
fn an_end_tag_closes_up_to_the_nearest_match_or_is_ignored() {
    assert_eq!(shape("<div><span><b>x</div>y"), "div(span(b(\"x\"))),\"y\"");
    assert_eq!(shape("<div><span>x</b>y</span>z</div>"), "div(span(\"xy\"),\"z\")");
    assert_eq!(shape("</div>x"), "\"x\"");
    assert_eq!(shape("<div><div>a</div>b</div>"), "div(div(\"a\"),\"b\")");
    // The nearest one, not the farthest.
    assert_eq!(shape("<div id=a><div id=b>x</div>y"), "div(div(\"x\"),\"y\")");
    // It doesn't reach out of a table cell for an element outside.
    assert_eq!(shape("<p><table><tr><td>a</p>b</td></tr></table>"), "p,table(tr(td(\"ab\")))");
}

#[test]
fn a_block_closes_an_open_p() {
    for block in ["div", "ul", "ol", "table", "h1", "section", "p", "pre", "blockquote", "form", "nav", "header", "footer", "main", "hr"] {
        let got = shape(&format!("<p>a<{block}>b"));
        assert!(got.starts_with("p(\"a\"),"), "{block}: {got}");
    }
    // Inline elements don't.
    assert_eq!(shape("<p>a<span>b</span><a>c</a></p>"), "p(\"a\",span(\"b\"),a(\"c\"))");
    // A p in a list item or cell is not closed by what is outside it.
    assert_eq!(shape("<p>a<ul><li>b<div>c</div></li></ul>"), "p(\"a\"),ul(li(\"b\",div(\"c\")))");
    assert_eq!(shape("<table><tr><td><p>a<p>b</td></tr></table>"), "table(tr(td(p(\"a\"),p(\"b\"))))");
}

#[test]
fn headings_close_an_open_heading() {
    assert_eq!(shape("<h1>a<h2>b"), "h1(\"a\"),h2(\"b\")");
    assert_eq!(shape("<h1>a<span><h2>b"), "h1(\"a\",span(h2(\"b\")))");
}

#[test]
fn li_closes_an_open_li_but_not_across_a_nested_list() {
    assert_eq!(shape("<ul><li>a<li>b<li>c</ul>"), "ul(li(\"a\"),li(\"b\"),li(\"c\"))");
    assert_eq!(shape("<ol><li>a<li>b</ol>"), "ol(li(\"a\"),li(\"b\"))");
    assert_eq!(shape("<ul><li>a<ul><li>b<li>c</ul><li>d</ul>"), "ul(li(\"a\",ul(li(\"b\"),li(\"c\"))),li(\"d\"))");
    assert_eq!(shape("<ul><li><p>a<li>b</ul>"), "ul(li(p(\"a\")),li(\"b\"))");
}

#[test]
fn dt_and_dd_close_each_other() {
    assert_eq!(shape("<dl><dt>a<dd>b<dt>c<dd>d</dl>"), "dl(dt(\"a\"),dd(\"b\"),dt(\"c\"),dd(\"d\"))");
    assert_eq!(shape("<dl><dd>a<dd>b</dl>"), "dl(dd(\"a\"),dd(\"b\"))");
}

#[test]
fn table_parts_close_as_html_does() {
    assert_eq!(shape("<table><tr><td>a<td>b<tr><td>c</table>"), "table(tr(td(\"a\"),td(\"b\")),tr(td(\"c\")))");
    assert_eq!(shape("<table><tr><th>a<th>b<tr><td>c</table>"), "table(tr(th(\"a\"),th(\"b\")),tr(td(\"c\")))");
    assert_eq!(
        shape("<table><thead><tr><th>a<tbody><tr><td>b<tfoot><tr><td>c</table>"),
        "table(thead(tr(th(\"a\"))),tbody(tr(td(\"b\"))),tfoot(tr(td(\"c\"))))"
    );
    // A cell is not closed by one in a table nested inside it.
    assert_eq!(shape("<table><tr><td><table><tr><td>a</table><td>b</table>"), "table(tr(td(table(tr(td(\"a\")))),td(\"b\")))");
}

#[test]
fn option_closes_an_open_option() {
    assert_eq!(
        shape("<select><option>a<option>b<optgroup><option>c<optgroup><option>d</select>"),
        "select(option(\"a\"),option(\"b\"),optgroup(option(\"c\")),optgroup(option(\"d\")))"
    );
}

#[test]
fn body_content_closes_an_omitted_head() {
    assert_eq!(shape("<html><head><title>T</title><meta charset=utf-8><p>x"), "html(head(title(\"T\"),meta),p(\"x\"))");
    assert_eq!(shape("<head><title>T</title><body><p>x"), "head(title(\"T\")),body(p(\"x\"))");
    assert_eq!(shape("<head><link><style>p{}</style><div>x"), "head(link,style(\"p{}\")),div(\"x\")");
    assert_eq!(shape("<head><title>T</title>loose text"), "head(title(\"T\")),\"loose text\"");
    // With its end tag there is nothing to close.
    assert_eq!(shape("<head><meta></head><body>x</body>"), "head(meta),body(\"x\")");
}

#[test]
fn whitespace_next_to_blocks_is_dropped_and_other_text_kept() {
    assert_eq!(shape("<div>\n  <p>a</p>\n  <p>b</p>\n</div>"), "div(p(\"a\"),p(\"b\"))");
    assert_eq!(shape("\n<html>\n<head>\n<title>T</title>\n</head>\n<body>\n<p>x</p>\n</body>\n</html>\n"), "html(head(title(\"T\")),body(p(\"x\")))");
    assert_eq!(shape("<ul>\n<li>a</li>\n<li>b</li>\n</ul>"), "ul(li(\"a\"),li(\"b\"))");
    // Between inline content it matters.
    assert_eq!(shape("<p><b>a</b> <i>b</i></p>"), "p(b(\"a\"),\" \",i(\"b\"))");
    assert_eq!(shape("<p>a  b\n c</p>"), "p(\"a  b\\n c\")");
    assert_eq!(shape("<p> a </p>"), "p(\" a \")");
    // Non-breaking space is content.
    assert_eq!(shape("<div>&nbsp;</div>"), "div(\"\\u{a0}\")");
    // Preformatted text keeps all of it.
    assert_eq!(shape("<pre>\n  a\n\n</pre>"), "pre(\"\\n  a\\n\\n\")");
    assert_eq!(shape("<pre><b>a</b> <i>b</i> </pre>"), "pre(b(\"a\"),\" \",i(\"b\"),\" \")");
    assert_eq!(shape("<textarea> </textarea>"), "textarea(\" \")");
}

#[test]
fn text_and_attributes_are_decoded() {
    let e = first("<a href=\"?a=1&amp;b=2\" TITLE='T &lt;x&gt;' data-x hidden=>Tom &amp; Jerry &#65;</a>");
    assert_eq!(e.name, "a");
    assert_eq!(e.attrs, [("href", "?a=1&b=2"), ("title", "T <x>"), ("data-x", ""), ("hidden", "")].map(|(n, v)| (n.to_string(), v.to_string())));
    assert_eq!(e.attr("href"), Some("?a=1&b=2"));
    assert_eq!(e.attr("missing"), None);
    assert!(matches!(e.children.as_slice(), [Node::Text(t)] if t == "Tom & Jerry A"));
}

#[test]
fn the_first_of_a_repeated_attribute_wins() {
    let e = first("<p class=a CLASS=b id=x>");
    assert_eq!(e.attrs, [("class", "a"), ("id", "x")].map(|(n, v)| (n.to_string(), v.to_string())));
}

#[test]
fn comments_doctypes_and_scripts_are_dropped_and_style_is_kept() {
    assert_eq!(shape("<!doctype html><!-- c --><p>a<script>if (a<b) { document.write('<p>') }</script>b</p>"), "p(\"ab\")");
    assert_eq!(
        shape("<style>p > a { color: red }\n.x::before { content: '&amp;<b>' }</style>"),
        "style(\"p > a { color: red }\\n.x::before { content: '&amp;<b>' }\")"
    );
    assert_eq!(shape("<STYLE>a{}</STYLE>x"), "style(\"a{}\"),\"x\"");
    assert_eq!(shape("<style>never closed"), "style(\"never closed\")");
    assert_eq!(shape("<title>a &amp; <b></title>"), "title(\"a & <b>\")");
}

#[test]
fn elements_walk_in_document_order() {
    let t = tree("<div><p>a<b>c</b></p><ul><li>d</ul></div><img>");
    let names: Vec<&str> = t.elements().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["div", "p", "b", "ul", "li", "img"]);
}
