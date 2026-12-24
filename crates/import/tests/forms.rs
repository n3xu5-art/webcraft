//! WC-13a: forms read from HTML. What export writes reads back as the same tags (`roundtrip.rs` makes forms among its sites);
//! here a hand-written contact form, then the hostile and the loose: every result obeys the model's rules for forms, and what
//! was changed to make it so is in the report.

use webcraft_import::{ImportReport, import};
use webcraft_model::{Element, InputKind, Site, Tag, content_ok, forms_ok};

fn read(html: &str) -> (Site, ImportReport) {
    let (site, report) = import(&[("index.html".to_owned(), html.to_owned())], "");
    assert_eq!(content_ok(&site), Ok(()), "what is read obeys the content rules");
    assert_eq!(forms_ok(&site), Ok(()), "what is read obeys the rules for forms");
    (site, report)
}

fn mentions(report: &ImportReport, what: &str, why: &str) -> bool {
    report.items.iter().any(|i| i.what.contains(what) && i.why.contains(why))
}

fn all(site: &Site) -> Vec<&Element> {
    let mut out = Vec::new();
    let mut todo: Vec<&Element> = site.pages[0].body.iter().rev().collect();
    while let Some(el) = todo.pop() {
        out.push(el);
        todo.extend(el.children.iter().rev());
    }
    out
}

const CONTACT: &str = r#"<main><form method="post" action="/contact">
<label>Name <input type="text" name="name" required placeholder="Your name"></label>
<label for="e">Email</label><input type="email" name="email" id="e">
<label>Message <textarea name="message">Hi,

there</textarea></label>
<label>Topic <select name="topic"><option value="a">A</option><option>Other</option></select></label>
<input type="hidden" name="source" value="page">
<button type="submit">Send</button></form></main>"#;

#[test]
fn a_contact_form_is_read_into_the_form_tags() {
    let (site, report) = read(CONTACT);
    assert_eq!(report.items, vec![], "{:?}", report.items);
    let tags: Vec<&Tag> = all(&site).into_iter().map(|e| &e.tag).collect();
    assert!(tags.iter().any(|t| matches!(t, Tag::Form { action, .. } if action == "/contact")));
    assert!(tags.iter().any(
        |t| matches!(t, Tag::Input { kind: InputKind::Text, name, required: true, placeholder: Some(p), .. } if name == "name" && p == "Your name")
    ));
    assert!(tags.iter().any(|t| matches!(t, Tag::Label { control: Some(c) } if c == "e")));
    assert!(tags.iter().any(|t| matches!(t, Tag::Input { kind: InputKind::Email, id: Some(id), .. } if id == "e")));
    assert!(tags.iter().any(|t| matches!(t, Tag::Input { kind: InputKind::Hidden, value: Some(v), .. } if v == "page")));
    assert!(tags.iter().any(|t| matches!(t, Tag::Submit)));
    // A text area keeps its line breaks, and a choice with no value sends its words.
    let area = all(&site).into_iter().find(|e| matches!(e.tag, Tag::Textarea { .. })).expect("a text area");
    assert!(matches!(&area.tag, Tag::Textarea { value: Some(v), .. } if v == "Hi,\n\nthere"), "{:?}", area.tag);
    let other = all(&site).into_iter().find(|e| e.text.as_deref() == Some("Other")).expect("a choice");
    assert!(matches!(&other.tag, Tag::SelectOption { value } if value == "Other"));
}

#[test]
fn a_button_in_a_form_is_a_submit_button_as_html_reads_it() {
    let (site, _) = read("<main><form action=\"/x\"><button>Go</button><button type=\"button\">Not</button></form><button>Alone</button></main>");
    let tags: Vec<&Tag> = all(&site).into_iter().map(|e| &e.tag).collect();
    assert_eq!(tags.iter().filter(|t| matches!(t, Tag::Submit)).count(), 1);
    assert_eq!(tags.iter().filter(|t| matches!(t, Tag::Button)).count(), 2, "the typed button and the one outside any form");
}

#[test]
fn an_input_of_type_submit_is_a_submit_button_with_its_value_for_words() {
    let (site, report) =
        read("<main><form action=\"/x\" method=\"post\"><label>A <input name=\"a\"></label><input type=\"submit\" value=\"Send it\"></form></main>");
    let send = all(&site).into_iter().find(|e| matches!(e.tag, Tag::Submit)).expect("a submit button");
    assert_eq!(send.text.as_deref(), Some("Send it"));
    assert_eq!(report.items, vec![], "{:?}", report.items);
}

#[test]
fn a_form_that_gets_or_has_an_address_for_an_action_is_reported() {
    let (site, report) = read("<main><form method=\"get\" action=\"https://example.com/s\"><label>Q <input name=\"q\"></label></form></main>");
    assert!(mentions(&report, "the method", "post"), "{:?}", report.items);
    assert!(mentions(&report, "the form's action", "isn't a path on this site's server"), "{:?}", report.items);
    assert!(all(&site).iter().any(|e| matches!(&e.tag, Tag::Form { action, .. } if action.is_empty())));
    // No method at all is a get in HTML, and is said too.
    let (_, report) = read("<main><form action=\"/x\"><label>Q <input name=\"q\"></label></form></main>");
    assert!(mentions(&report, "method", "post"), "{:?}", report.items);
}

#[test]
fn what_the_model_has_no_field_for_is_left_out_with_a_sentence() {
    let (site, report) = read(
        "<main><form action=\"/x\" method=\"post\"><label>P <input type=\"password\" name=\"p\"></label>\
         <label>N <input name=\"\"></label><label>M <input name=\"m y\"></label><input type=\"file\" name=\"f\">\
         <label>K <input name=\"k\" autocomplete=\"off\" maxlength=\"4\"></label></form></main>",
    );
    assert!(mentions(&report, "input", "no `password` field"), "{:?}", report.items);
    assert!(mentions(&report, "input", "no `file` field"), "{:?}", report.items);
    assert!(report.items.iter().filter(|i| i.why.contains("a field was left out")).count() >= 2, "{:?}", report.items);
    assert!(mentions(&report, "`autocomplete` attribute", "doesn't hold"), "{:?}", report.items);
    let kept: Vec<&Element> = all(&site).into_iter().filter(|e| matches!(e.tag, Tag::Input { .. })).collect();
    assert_eq!(kept.len(), 1, "only the field named k is a field");
}

#[test]
fn a_field_outside_a_form_is_left_out() {
    let (site, report) = read("<main><label>Q <input name=\"q\"></label><p>Hi</p></main>");
    assert!(all(&site).iter().all(|e| !matches!(e.tag, Tag::Input { .. } | Tag::Label { .. })));
    assert!(mentions(&report, "inside the page body", "form") || mentions(&report, "main", "form") || !report.items.is_empty(), "{:?}", report.items);
}

#[test]
fn a_form_inside_a_form_is_moved_out_after_it() {
    let (site, report) = read("<main><form action=\"/a\"><form action=\"/b\"><label>Q <input name=\"q\"></label></form></form></main>");
    let forms = all(&site).iter().filter(|e| matches!(e.tag, Tag::Form { .. })).count();
    // The second is moved out after the first, as a browser would, with the field it holds.
    assert_eq!(forms, 2);
    assert!(mentions(&report, "form", "never inside another form"), "{:?}", report.items);
}

#[test]
fn ids_labels_and_names_that_break_the_rules_are_repaired_and_said() {
    let (site, report) = read(
        "<main><form action=\"/x\" method=\"post\">\
         <label for=\"same\">One</label><input name=\"a\" id=\"same\">\
         <label for=\"same\">Two</label><input name=\"b\" id=\"same\">\
         <label for=\"nothing\">Three</label>\
         <label>Four <input name=\"a\"></label>\
         <label for=\"w\">Five <input name=\"w\" id=\"w\"></label>\
         <button>Go</button></form></main>",
    );
    assert!(mentions(&report, "the id \"same\"", "another control of the page has this id"), "{:?}", report.items);
    assert!(mentions(&report, "`for` \"nothing\"", "points at nothing"), "{:?}", report.items);
    assert!(mentions(&report, "the name \"a\"", "it was given another"), "{:?}", report.items);
    assert!(mentions(&report, "`for` \"w\"", "wraps its control already"), "{:?}", report.items);
    let names: Vec<String> =
        all(&site).into_iter().filter_map(|e| if let Tag::Input { name, .. } = &e.tag { Some(name.clone()) } else { None }).collect();
    assert_eq!(names.len(), 4);
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "{names:?}");
}

#[test]
fn fields_the_model_cannot_keep_as_they_are_keep_what_they_can() {
    let (site, report) = read(
        "<main><form action=\"/x\" method=\"post\"><label>N <input type=\"number\" name=\"n\" min=\"a\" max=\"5\" value=\"x\" placeholder=\"p\"></label>\
         <label>D <input type=\"date\" name=\"d\" min=\"2026-13-40\"></label>\
         <label>C <input type=\"checkbox\" name=\"c\" placeholder=\"no\"></label>\
         <label>R <input type=\"radio\" name=\"r\"></label>\
         <label>H <input type=\"text\" name=\"h\" value=\"a&#10;b\"></label>\
         <button>Go</button></form></main>",
    );
    let inputs: Vec<(&InputKind, &Tag)> =
        all(&site).into_iter().filter_map(|e| if let Tag::Input { kind, .. } = &e.tag { Some((kind, &e.tag)) } else { None }).collect();
    assert_eq!(inputs.len(), 5);
    assert!(matches!(inputs[0].1, Tag::Input { min: None, max: Some(m), value: None, placeholder: Some(_), .. } if m == "5"), "{:?}", inputs[0]);
    assert!(matches!(inputs[1].1, Tag::Input { min: None, .. }));
    assert!(matches!(inputs[2].1, Tag::Input { placeholder: None, .. }));
    assert!(matches!(inputs[3].1, Tag::Input { value: Some(v), .. } if v == "on"), "a radio with no value sends on");
    assert!(matches!(inputs[4].1, Tag::Input { value: None, .. }));
    assert!(mentions(&report, "smallest", "isn't a number"), "{:?}", report.items);
    assert!(mentions(&report, "smallest", "YYYY-MM-DD"), "{:?}", report.items);
    assert!(mentions(&report, "placeholder", "no placeholder"), "{:?}", report.items);
    assert!(mentions(&report, "starting value", "one line"), "{:?}", report.items);
}

#[test]
fn a_choice_with_words_that_html_would_trim_is_tidied_and_a_choice_with_none_is_left_out() {
    let (site, report) = read(
        "<main><form action=\"/x\" method=\"post\"><label>S <select name=\"s\"><option value=\"a\">\u{a0}A\u{a0}</option><option value=\"b\"></option>\
         <optgroup label=\"g\"><option>In group</option></optgroup></select></label><button>Go</button></form></main>",
    );
    let choices: Vec<&Element> = all(&site).into_iter().filter(|e| matches!(e.tag, Tag::SelectOption { .. })).collect();
    assert_eq!(choices.len(), 3, "{choices:?}");
    assert!(choices.iter().all(|c| c.text.as_deref().is_some_and(|t| t.trim() == t && !t.is_empty())));
    assert!(mentions(&report, "optgroup", "groups of choices"), "{:?}", report.items);
}

#[test]
fn a_first_choice_with_no_value_is_no_choice_made_and_a_later_one_sends_its_words() {
    let (site, report) = read(
        "<main><form action=\"/x\" method=\"post\"><label>S <select name=\"s\"><option value=\"\">Choose one</option><option value=\"a\">A</option>\
         <option value=\"\">None of them</option></select></label><button>Go</button></form></main>",
    );
    let values: Vec<String> =
        all(&site).into_iter().filter_map(|e| if let Tag::SelectOption { value } = &e.tag { Some(value.clone()) } else { None }).collect();
    assert_eq!(values, ["", "a", "None of them"]);
    assert!(mentions(&report, "None of them", "only the first choice"), "{:?}", report.items);
}

#[test]
fn hostile_forms_never_panic_and_always_obey_the_rules() {
    let hostile = [
        "<form><form><form><input name=a><textarea name=b></textarea></form></form></form>",
        "<form action='javascript:alert(1)'><input name=a id=a><label for=a><label for=a>x</label></label></form>",
        "<form><select name=s><select name=t><option>1</select></select><option>stray</form>",
        "<form><textarea name=m>\r\n\r\n\n\x01 text</textarea></form>",
        "<form><label for=\"\"><input name=a></label><input name=a><input name=a type=radio><input name=a type=radio value=1></form>",
        "<option>x</option><textarea name=z>q</textarea><label for=q>l</label><button>b</button>",
        "<form><input type=hidden name=h><input type=hidden name=h value=v><input type=hidden name=h value=v></form>",
    ];
    for html in hostile {
        let (site, _) = import(&[("index.html".to_owned(), html.to_owned())], "");
        assert_eq!(content_ok(&site), Ok(()), "{html}");
        assert_eq!(forms_ok(&site), Ok(()), "{html}");
        assert!(!site.pages[0].body.is_empty() || html.starts_with("<option>"), "a bad form doesn't empty the page: {html}");
    }
}

#[test]
fn a_number_field_that_takes_any_number_comes_back_unreported_and_another_step_is_reported() {
    let step = |value: &str| {
        let page =
            format!("<main><form action=\"/x\" method=\"post\"><label>N <input type=\"number\" name=\"n\" step=\"{value}\"></label></form></main>");
        mentions(&read(&page).1, "`step`", "attribute")
    };
    assert_eq!((step("any"), step("0.5")), (false, true));
}

#[test]
fn the_mark_of_a_link_to_the_page_it_is_on_comes_back_unreported_and_any_other_is_reported() {
    let link = |href: &str, current: &str| {
        mentions(&read(&format!("<main><p><a href=\"{href}\" aria-current=\"{current}\">Here</a></p></main>")).1, "`aria-current`", "attribute")
    };
    assert!(!link("index.html", "page"), "export writes it again");
    assert!(link("index.html", "step") && link("https://example.org/", "page"));
}
