//! WC-10a, the importer's side: what is read is always where it may be, and what was moved or left
//! out is reported.

use webcraft_import::{ImportReport, import};
use webcraft_model::{Element, Site, Tag, content_ok};

fn read(html: &str) -> (Site, ImportReport) {
    let (site, report) = import(&[("index.html".to_owned(), html.to_owned())], "");
    assert_eq!(content_ok(&site), Ok(()), "what is read always obeys the rules");
    (site, report)
}

fn tags(els: &[Element]) -> Vec<Tag> {
    els.iter().map(|e| e.tag.clone()).collect()
}

fn mentions(report: &ImportReport, what: &str, why: &str) -> bool {
    report.items.iter().any(|i| i.what.contains(what) && i.why.contains(why))
}

#[test]
fn a_block_in_a_paragraph_is_moved_to_just_after_it() {
    // The reader closes the paragraph itself, as a browser does, so the importer is never shown the
    // `div` inside it and has nothing to report; the rule is the same.
    let (site, _) = read("<p>a<div>b</div></p>");
    let body = &site.pages[0].body;
    assert_eq!(tags(body), [Tag::P, Tag::Div]);
    assert!(body[0].children.is_empty());
    assert_eq!(body[1].text.as_deref(), Some("b"));
}

#[test]
fn what_follows_a_moved_block_follows_it_not_the_paragraph() {
    let (site, _) = read("<p>a<div>b</div><a href=\"x.html\">c</a></p><p>d</p>");
    let body = &site.pages[0].body;
    assert_eq!(body.len(), 4);
    assert_eq!((body[0].tag.clone(), body[1].tag.clone(), body[3].tag.clone()), (Tag::P, Tag::Div, Tag::P));
    assert!(matches!(body[2].tag, Tag::A { .. }), "the link after the div is in the body, in order: {:?}", body[2].tag);
}

#[test]
fn a_block_deep_in_a_heading_goes_after_the_nearest_element_that_may_hold_it() {
    let (site, report) = read("<section><h2>a<a href=\"x.html\"><div>b</div></a></h2></section>");
    let section = &site.pages[0].body[0];
    assert_eq!(tags(&section.children), [Tag::Heading(2), Tag::Div], "{:?}", section.children);
    assert_eq!(section.children[0].children.len(), 1, "the heading keeps the link, now empty");
    assert!(section.children[0].children[0].children.is_empty());
    assert!(mentions(&report, "a div inside a link", "moved out"), "{:?}", report.items);
}

#[test]
fn a_link_in_a_link_is_moved_out() {
    let (site, report) = read("<div><a href=\"a.html\">x<a href=\"b.html\">y</a></a></div>");
    let div = &site.pages[0].body[0];
    assert_eq!(div.children.len(), 2);
    assert!(mentions(&report, "a link inside a link", "moved out"), "{:?}", report.items);
}

#[test]
fn a_div_straight_in_a_list_is_put_in_a_new_item_and_the_list_stays_whole() {
    let (site, report) = read("<ul><li>a</li><div>b</div><li>c</li></ul>");
    let ul = &site.pages[0].body[0];
    assert_eq!(tags(&site.pages[0].body), [Tag::Ul]);
    assert_eq!(tags(&ul.children), [Tag::Li, Tag::Li, Tag::Li], "the item after it stays in the list");
    assert_eq!(tags(&ul.children[1].children), [Tag::Div]);
    assert_eq!(ul.children[2].text.as_deref(), Some("c"));
    assert!(mentions(&report, "a div inside a list", "put in a list item of its own"), "{:?}", report.items);
}

#[test]
fn a_paragraph_straight_in_a_row_is_put_in_a_new_cell() {
    let (site, report) = read("<table><tr><td>a</td><p>b</p></tr></table>");
    let tr = &site.pages[0].body[0].children[0];
    assert_eq!(tags(&tr.children), [Tag::Td, Tag::Td]);
    assert_eq!(tags(&tr.children[1].children), [Tag::P]);
    assert!(mentions(&report, "a paragraph inside a table row", "put in a table cell of its own"), "{:?}", report.items);
}

#[test]
fn a_list_item_outside_a_list_is_left_out_and_what_it_holds_stays() {
    let (site, report) = read("<div><li><p>kept</p></li></div>");
    let div = &site.pages[0].body[0];
    assert_eq!(tags(&div.children), [Tag::P]);
    assert!(mentions(&report, "a list item inside a div", "left out"), "{:?}", report.items);
}

#[test]
fn the_text_of_a_left_out_element_goes_to_what_it_was_in_when_that_has_none() {
    let (site, _) = read("<div><li>words</li></div>");
    assert_eq!(site.pages[0].body[0].text.as_deref(), Some("words"));
    // When it has children already, the text is kept as a paragraph of its own.
    let (site, _) = read("<div>first<p>x</p><li>words</li></div>");
    let div = &site.pages[0].body[0];
    assert_eq!(div.text.as_deref(), Some("first"));
    assert_eq!(tags(&div.children), [Tag::P, Tag::P]);
    assert_eq!(div.children[1].text.as_deref(), Some("words"));
}

#[test]
fn table_parts_outside_their_parents_are_left_out() {
    let (site, report) = read("<div><tr><td><p>x</p></td></tr></div><table><td>y</td></table>");
    let body = &site.pages[0].body;
    assert_eq!(tags(body), [Tag::Div, Tag::Table]);
    assert_eq!(tags(&body[0].children), [Tag::P], "the row and cell are gone, the paragraph is where they were");
    assert!(body[1].children.is_empty(), "a cell straight in a table is left out");
    assert!(mentions(&report, "a table row inside a div", "left out"), "{:?}", report.items);
    assert!(mentions(&report, "a table cell inside a table", "left out"), "{:?}", report.items);
}

#[test]
fn a_table_keeps_its_order_and_a_second_caption_or_a_mix_of_bodies_and_rows_is_left_out() {
    let html = "<table><caption>one</caption><caption>two</caption><thead><tr><th scope=col>h</th></tr></thead>\\
                <tbody><tr><td>a</td></tr></tbody><tr><td>b</td></tr></table>";
    let (site, report) = read(html);
    let table = &site.pages[0].body[0];
    assert_eq!(tags(&table.children), [Tag::Caption, Tag::Thead, Tag::Tbody]);
    assert!(mentions(&report, "a table caption inside a table", "out of place"), "{:?}", report.items);
    assert!(mentions(&report, "a table row inside a table", "out of place"), "{:?}", report.items);
}

#[test]
fn a_figure_caption_is_first_or_last_and_nothing_follows_a_last_one() {
    let (site, report) = read("<figure><img src=a.png alt=x><figcaption>c</figcaption><p>after</p></figure>");
    let body = &site.pages[0].body;
    assert_eq!(tags(body), [Tag::Figure, Tag::P], "what follows a last caption goes after the figure");
    assert_eq!(body[0].children.len(), 2);
    assert!(mentions(&report, "a paragraph inside a figure", "out of place"), "{:?}", report.items);
    let (site, _) = read("<figure><figcaption>c</figcaption><p>after</p><figcaption>d</figcaption></figure>");
    let kids = &site.pages[0].body[0].children;
    assert_eq!(tags(kids), [Tag::Figcaption, Tag::P, Tag::P], "a caption first stays, a second is left out and its text kept");
    assert_eq!(kids[2].text.as_deref(), Some("d"));
}

#[test]
fn a_main_in_a_landmark_and_a_header_in_a_footer_are_moved_out() {
    let (site, report) = read("<header><main>m</main><footer>f</footer></header>");
    assert_eq!(tags(&site.pages[0].body), [Tag::Header, Tag::Main, Tag::Footer]);
    assert!(mentions(&report, "a main inside a header", "moved out"), "{:?}", report.items);
}

#[test]
fn a_heading_in_a_header_cell_is_moved_out_of_the_table() {
    let (site, report) = read("<table><tr><th scope=col><h2>t</h2></th></tr></table>");
    assert_eq!(tags(&site.pages[0].body), [Tag::Table, Tag::Heading(2)]);
    assert!(mentions(&report, "a heading inside a table header cell", "moved out"), "{:?}", report.items);
}

#[test]
fn text_on_a_list_or_table_is_left_out_and_reported() {
    let (site, report) = read("<ul>loose<li>a</li></ul>");
    assert_eq!(site.pages[0].body[0].text, None);
    assert!(mentions(&report, "the text \"loose\" of a list", "holds only elements"), "{:?}", report.items);
}

#[test]
fn already_valid_pages_report_nothing() {
    let (site, report) = read("<ul><li><a href=\"x.html\"><div>card</div></a></li></ul><p>a <a href=\"x.html\">b</a></p>");
    assert_eq!(report.items.iter().filter(|i| i.why.contains("moved") || i.why.contains("left out")).count(), 0, "{:?}", report.items);
    assert_eq!(site.pages[0].body.len(), 2);
}

#[test]
fn a_hostile_page_of_nonsense_is_still_valid_and_does_not_recurse() {
    let mut html = String::new();
    for _ in 0..200 {
        html.push_str("<p><a href=\"x.html\"><li><div><td><ul><div>");
    }
    let (_site, report) = read(&html);
    assert!(!report.items.is_empty());
}

#[test]
fn a_details_is_read_with_its_summary_first() {
    let (site, report) = read("<details><summary>When?</summary><p>At nine.</p></details>");
    let details = &site.pages[0].body[0];
    assert_eq!(details.tag, Tag::Details);
    assert_eq!(tags(&details.children), [Tag::Summary, Tag::P]);
    assert_eq!(details.children[0].text.as_deref(), Some("When?"));
    assert!(report.items.is_empty(), "{:?}", report.items);
}

#[test]
fn a_details_without_a_summary_is_given_one_and_keeps_what_it_held() {
    let (site, report) = read("<details><p>At nine.</p></details>");
    let details = &site.pages[0].body[0];
    assert_eq!(tags(&details.children), [Tag::Summary, Tag::P], "the paragraph stays inside the details");
    assert_eq!(details.children[0].text.as_deref(), Some("Details"));
    assert!(mentions(&report, "details has no summary", "One was added"), "{:?}", report.items);
}

#[test]
fn a_summary_outside_a_details_and_a_second_one_are_left_out() {
    let (site, report) = read("<div><summary>Lonely</summary></div><details><summary>One</summary><summary>Two</summary></details>");
    let body = &site.pages[0].body;
    assert_eq!(tags(&body[0].children), Vec::<Tag>::new(), "{:?}", body[0]);
    assert!(mentions(&report, "a summary inside a div", "left out"), "{:?}", report.items);
    assert!(mentions(&report, "a summary inside a details", "out of place"), "{:?}", report.items);
    assert_eq!(tags(&body[1].children), [Tag::Summary, Tag::P], "the second summary's words are kept in a paragraph");
    assert_eq!(body[1].children[1].text.as_deref(), Some("Two"));
}
