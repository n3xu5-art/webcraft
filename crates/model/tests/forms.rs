//! WC-13a: the form tags. Each rule is shown allowed and refused, with its sentence: where a form's parts may stand (the content
//! rules), what their fields may hold, and the references between them (`forms_ok`). A file is refused for the same reasons.

use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{
    Element, InputKind, Page, Place, Site, Tag, action_ok, content_ok, forms_ok, ident_ok, may_follow, may_have_text, may_hold, why_not_here,
};

fn site(body: Vec<Element>) -> Site {
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: "S".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn input(kind: InputKind, name: &str) -> Tag {
    Tag::Input { kind, name: name.into(), id: None, required: false, placeholder: None, value: None, min: None, max: None, from: None }
}

fn with_id(mut tag: Tag, to: &str) -> Tag {
    if let Tag::Input { id, .. } | Tag::Textarea { id, .. } | Tag::Select { id, .. } = &mut tag {
        *id = Some(to.into());
    }
    tag
}

fn form(kids: Vec<Element>) -> Element {
    Element::new(Tag::Form { action: "/contact".into(), flow: None }, "Form").with_children(kids)
}

fn label(words: &str, kids: Vec<Element>) -> Element {
    Element::new(Tag::Label { control: None }, "").with_text(words).with_children(kids)
}

fn pointing(words: &str, at: &str) -> Element {
    Element::new(Tag::Label { control: Some(at.into()) }, "").with_text(words)
}

fn field(tag: Tag) -> Element {
    Element::new(tag, "")
}

fn text_field() -> Element {
    field(input(InputKind::Text, "a"))
}

fn why(body: Vec<Element>) -> String {
    content_ok(&site(body)).expect_err("refused").why
}

fn forms_why(body: Vec<Element>) -> String {
    let s = site(body);
    content_ok(&s).expect("the content rules hold");
    forms_ok(&s).expect_err("refused").why
}

#[test]
fn a_form_holds_labelled_fields_and_a_submit_button() {
    let body = vec![form(vec![
        label("Name", vec![text_field()]),
        pointing("Email", "e"),
        field(with_id(input(InputKind::Email, "e"), "e")),
        label(
            "Topic",
            vec![
                field(Tag::Select { name: "t".into(), id: None, required: false, from: None, rows: None })
                    .with_children(vec![Element::new(Tag::SelectOption { value: "a".into() }, "").with_text("A")]),
            ],
        ),
        field(Tag::Textarea { name: "m".into(), id: None, required: false, placeholder: None, value: None, from: None }),
        field(Tag::Submit).with_text("Send"),
    ])];
    let s = site(body);
    assert_eq!(content_ok(&s), Ok(()));
    assert_eq!(forms_ok(&s), Ok(()));
    // And it is a file that opens again as it was.
    assert_eq!(from_json(&to_json(&s).expect("saves")).expect("opens"), s);
}

#[test]
fn fields_labels_and_buttons_stand_only_inside_a_form() {
    for tag in [
        input(InputKind::Text, "a"),
        Tag::Label { control: None },
        Tag::Submit,
        Tag::Textarea { name: "m".into(), id: None, required: false, placeholder: None, value: None, from: None },
    ] {
        let sentence = why(vec![Element::new(Tag::Main, "").with_children(vec![field(tag)])]);
        assert!(sentence.contains("inside a form"), "{sentence}");
    }
    assert!(!may_hold(None, &input(InputKind::Text, "a")));
    assert!(Place::body().inside(&Tag::Form { action: String::new(), flow: None }).holds(&input(InputKind::Text, "a")));
}

#[test]
fn a_form_is_never_inside_a_form() {
    let sentence = why(vec![form(vec![form(vec![])])]);
    assert!(sentence.contains("never inside another form"), "{sentence}");
    // Not even a few boxes down.
    let deep =
        why(vec![form(vec![Element::new(Tag::Div, "").with_children(vec![Element::new(Tag::Section, "").with_children(vec![form(vec![])])])])]);
    assert!(deep.contains("never inside another form"), "{deep}");
}

#[test]
fn an_option_stands_only_in_a_select_and_a_select_holds_only_options() {
    let sentence = why(vec![form(vec![Element::new(Tag::SelectOption { value: "a".into() }, "").with_text("A")])]);
    assert!(sentence.contains("an option goes directly inside a select"), "{sentence}");
    let select = || field(Tag::Select { name: "t".into(), id: None, required: false, from: None, rows: None });
    let sentence = why(vec![form(vec![label("T", vec![select().with_children(vec![Element::new(Tag::P, "")])])])]);
    assert!(sentence.contains("a select holds only options"), "{sentence}");
}

#[test]
fn a_label_names_one_control() {
    let two = why(vec![form(vec![label("Both", vec![text_field(), field(input(InputKind::Email, "b"))])])]);
    assert!(two.contains("a label names one field"), "{two}");
    assert!(!may_follow(Some(&Tag::Label { control: None }), &[text_field()], &input(InputKind::Email, "b")));
    assert!(may_follow(Some(&Tag::Label { control: None }), &[], &input(InputKind::Email, "b")));
    // A label holds no button, link or hidden value.
    let button = why(vec![form(vec![label("B", vec![Element::new(Tag::Button, "")])])]);
    assert!(button.contains("a label holds only"), "{button}");
}

#[test]
fn controls_are_interactive_so_a_link_or_button_cannot_hold_them() {
    let link = Element::new(Tag::A { href: webcraft_model::Href::Url("/x".into()) }, "");
    let sentence = why(vec![form(vec![link.with_children(vec![text_field()])])]);
    assert!(sentence.contains("a link or button can't hold another link or button"), "{sentence}");
    let in_summary = why(vec![Element::new(Tag::Details, "").with_children(vec![Element::new(Tag::Summary, "").with_children(vec![text_field()])])]);
    assert!(in_summary.contains("a summary"), "{in_summary}");
}

#[test]
fn fields_and_selects_hold_no_text_and_no_children() {
    for tag in [
        input(InputKind::Text, "a"),
        Tag::Textarea { name: "m".into(), id: None, required: false, placeholder: None, value: None, from: None },
        Tag::Select { name: "s".into(), id: None, required: false, from: None, rows: None },
    ] {
        assert!(!may_have_text(&tag));
    }
    assert!(may_have_text(&Tag::SelectOption { value: "a".into() }) && may_have_text(&Tag::Label { control: None }) && may_have_text(&Tag::Submit));
    let sentence = why(vec![form(vec![field(input(InputKind::Text, "a")).with_text("hi")])]);
    assert!(sentence.contains("can't have text of its own"), "{sentence}");
    let sentence = why(vec![form(vec![field(input(InputKind::Text, "a")).with_children(vec![Element::new(Tag::P, "")])])]);
    assert!(sentence.contains("holds nothing"), "{sentence}");
    let _ = why_not_here;
}

#[test]
fn names_and_ids_are_plain_and_an_action_is_a_path() {
    for ok in ["a", "first_name", "a-b", "X9", &"x".repeat(64)] {
        assert_eq!(ident_ok("name", ok), Ok(()), "{ok}");
    }
    for bad in ["", "two words", "a\"b", "a<b", "é", &"x".repeat(65), "a=b"] {
        assert!(ident_ok("name", bad).is_err(), "{bad:?}");
    }
    for ok in ["", "/", "/contact", "/api/v1/send"] {
        assert_eq!(action_ok(ok), Ok(()), "{ok:?}");
    }
    for bad in ["contact", "https://example.com/x", "//evil.example/x", "javascript:alert(1)", "/a b", "/a?x=1", "/a#b", "/a\"b", "/a\\b", "\n/x"] {
        assert!(action_ok(bad).is_err(), "{bad:?}");
    }
    assert!(action_ok(&format!("/{}", "x".repeat(2100))).is_err());
}

#[test]
fn fields_belong_to_the_kinds_that_have_them() {
    let bad = |tag: Tag, wants: &str| {
        let sentence = forms_why(vec![form(vec![label("L", vec![field(tag)])])]);
        assert!(sentence.contains(wants), "{wants:?} in {sentence:?}");
    };
    let with = |kind: InputKind, f: &dyn Fn(&mut Tag)| {
        let mut t = input(kind, "a");
        f(&mut t);
        t
    };
    // A placeholder is for text; a range for numbers and days; a radio and a hidden field send a value.
    bad(with(InputKind::Checkbox, &|t| set(t, |p, _, _, _| *p = Some("x".into()))), "no placeholder");
    bad(with(InputKind::Text, &|t| set(t, |_, _, mn, _| *mn = Some("1".into()))), "no smallest or largest");
    bad(with(InputKind::Number, &|t| set(t, |_, _, mn, _| *mn = Some("one".into()))), "isn't a number");
    bad(with(InputKind::Number, &|t| set(t, |_, _, mn, mx| (*mn, *mx) = (Some("5".into()), Some("1".into())))), "smallest is over the largest");
    bad(with(InputKind::Date, &|t| set(t, |_, _, mn, _| *mn = Some("2026-02-30".into()))), "YYYY-MM-DD");
    bad(with(InputKind::Date, &|t| set(t, |_, _, mn, _| *mn = Some("2026-1-5".into()))), "YYYY-MM-DD");
    bad(input(InputKind::Radio, "a"), "has a value");
    bad(with(InputKind::Text, &|t| set(t, |p, _, _, _| *p = Some("two\nlines".into()))), "one line");
    bad(with(InputKind::Number, &|t| set(t, |_, v, _, _| *v = Some("abc".into()))), "doesn't fit");
    // Good ones.
    let ok = with(InputKind::Date, &|t| {
        set(t, |_, v, mn, mx| (*v, *mn, *mx) = (Some("2026-02-28".into()), Some("2026-01-01".into()), Some("2028-02-29".into())))
    });
    assert_eq!(forms_ok(&site(vec![form(vec![label("D", vec![field(ok)])])])), Ok(()));
}

/// Gives a closure the optional fields of an input: placeholder, value, min and max.
fn set(tag: &mut Tag, f: impl FnOnce(&mut Option<String>, &mut Option<String>, &mut Option<String>, &mut Option<String>)) {
    if let Tag::Input { placeholder, value, min, max, .. } = tag {
        f(placeholder, value, min, max);
    }
}

#[test]
fn a_hidden_field_has_a_value_is_never_required_and_has_no_id() {
    let mut hidden = input(InputKind::Hidden, "h");
    set(&mut hidden, |_, v, _, _| *v = Some("1".into()));
    assert_eq!(forms_ok(&site(vec![form(vec![field(hidden.clone())])])), Ok(()));
    if let Tag::Input { required, .. } = &mut hidden {
        *required = true;
    }
    assert!(forms_why(vec![form(vec![field(hidden)])]).contains("can't be required"));
    let mut with_an_id = input(InputKind::Hidden, "h");
    set(&mut with_an_id, |_, v, _, _| *v = Some("1".into()));
    let with_an_id = with_id(with_an_id, "x");
    assert!(forms_why(vec![form(vec![field(with_an_id)])]).contains("no id"));
}

#[test]
fn a_field_starts_from_a_value_of_its_own_or_from_the_sites_data_and_not_from_both() {
    let from_data = |kind, value: Option<&str>| {
        let mut tag = input(kind, "h");
        if let Tag::Input { from, value: v, .. } = &mut tag {
            (*from, *v) = (Some("id".into()), value.map(str::to_owned));
        }
        vec![form(vec![field(tag)])]
    };
    assert!(forms_why(from_data(InputKind::Picture, None)).contains("a picture field starts empty"));
    for kind in InputKind::ALL.into_iter().filter(|k| *k != InputKind::Picture) {
        // What a radio or checkbox sends is its own; the site's data only says whether it is ticked.
        let sends = matches!(kind, InputKind::Radio | InputKind::Checkbox);
        assert_eq!(forms_ok(&site(from_data(kind, sends.then_some("1")))), Ok(()), "{kind:?}");
        assert_eq!(forms_ok(&site(from_data(kind, Some("1")))).is_ok(), sends, "{kind:?}");
    }
    assert!(forms_why(from_data(InputKind::Radio, None)).contains("a radio field has a value"));
    let area =
        |value: Option<String>| Tag::Textarea { name: "m".into(), id: None, required: false, placeholder: None, value, from: Some("id".into()) };
    assert_eq!(forms_ok(&site(vec![form(vec![field(area(None))])])), Ok(()));
    assert!(forms_why(vec![form(vec![field(area(Some("Hello".into())))])]).contains("not both"));
}

#[test]
fn a_label_points_at_a_control_of_its_form_or_at_nothing() {
    // It does.
    let ok = site(vec![form(vec![pointing("A", "a"), field(with_id(input(InputKind::Text, "a"), "a"))])]);
    assert_eq!(forms_ok(&ok), Ok(()));
    // At an id that isn't there.
    assert!(forms_why(vec![form(vec![pointing("A", "nope"), text_field()])]).contains("no control of its form"));
    // At a control of another form.
    let other = vec![form(vec![pointing("A", "a")]), form(vec![field(with_id(input(InputKind::Text, "a"), "a"))])];
    assert!(forms_why(other).contains("no control of its form"));
    // At a hidden field (which has no id), a button, or a choice.
    assert!(forms_why(vec![form(vec![pointing("A", "x"), field(Tag::Submit).with_text("Go")])]).contains("no control of its form"));
    // At a control while wrapping one.
    let both = Element::new(Tag::Label { control: Some("a".into()) }, "")
        .with_text("A")
        .with_children(vec![field(with_id(input(InputKind::Text, "a"), "a"))]);
    assert!(forms_why(vec![form(vec![both])]).contains("does one or the other"));
    // An id that is no id.
    assert!(forms_why(vec![form(vec![pointing("A", "a b")])]).contains("can only use letters"));
}

#[test]
fn an_id_is_used_once_on_a_page() {
    let body = vec![form(vec![field(with_id(input(InputKind::Text, "a"), "same"))]), form(vec![field(with_id(input(InputKind::Text, "b"), "same"))])];
    assert!(forms_why(body).contains("used twice"));
}

#[test]
fn radios_with_one_name_form_a_group_and_nothing_else_shares_a_name() {
    let radio = |name: &str, value: &str| {
        let mut t = input(InputKind::Radio, name);
        set(&mut t, |_, v, _, _| *v = Some(value.into()));
        label(value, vec![field(t)])
    };
    let checkbox = |name: &str, value: Option<&str>| {
        let mut t = input(InputKind::Checkbox, name);
        set(&mut t, |_, v, _, _| *v = value.map(str::to_owned));
        label("c", vec![field(t)])
    };
    assert_eq!(forms_ok(&site(vec![form(vec![radio("seat", "a"), radio("seat", "b"), radio("other", "a")])])), Ok(()));
    assert_eq!(forms_ok(&site(vec![form(vec![checkbox("like", Some("tea")), checkbox("like", Some("cake"))])])), Ok(()));
    // The same value twice is no group: the form would send the same thing for either.
    assert!(forms_why(vec![form(vec![radio("seat", "a"), radio("seat", "a")])]).contains("only radios, or only checkboxes"));
    // A radio and a checkbox, or a field and a field.
    assert!(forms_why(vec![form(vec![radio("seat", "a"), checkbox("seat", Some("b"))])]).contains("only radios"));
    assert!(forms_why(vec![form(vec![label("a", vec![text_field()]), label("b", vec![text_field()])])]).contains("only radios"));
    // The same name in two forms is two forms' own business.
    assert_eq!(forms_ok(&site(vec![form(vec![label("a", vec![text_field()])]), form(vec![label("a", vec![text_field()])])])), Ok(()));
    // Two checkboxes that both send "on".
    assert!(forms_why(vec![form(vec![checkbox("like", None), checkbox("like", Some("on"))])]).contains("only radios"));
}

#[test]
fn an_option_has_a_value_and_words_on_one_line() {
    let select = |option: Element| {
        form(vec![label(
            "S",
            vec![field(Tag::Select { name: "s".into(), id: None, required: false, from: None, rows: None }).with_children(vec![option])],
        )])
    };
    let option = |value: &str| Element::new(Tag::SelectOption { value: value.into() }, "");
    assert_eq!(forms_ok(&site(vec![select(option("a").with_text("A"))])), Ok(()));
    assert!(forms_why(vec![select(option("a"))]).contains("needs the words a reader sees"));
    assert!(forms_why(vec![select(option("a").with_text(" A "))]).contains("needs the words a reader sees"));
    assert!(forms_why(vec![select(option("a\nb").with_text("A"))]).contains("option's value"));
    // An empty value is no choice made, and only the first can be that.
    assert_eq!(forms_ok(&site(vec![select(option("").with_text("Choose one"))])), Ok(()));
    let mut late = select(option("a").with_text("A"));
    late.children[0].children[0].children.push(option("").with_text("None"));
    assert!(forms_why(vec![late]).contains("stands first"));
}

#[test]
fn a_text_areas_starting_text_survives_html() {
    let area = |value: &str| {
        form(vec![label(
            "M",
            vec![field(Tag::Textarea { name: "m".into(), id: None, required: false, placeholder: None, value: Some(value.into()), from: None })],
        )])
    };
    assert_eq!(forms_ok(&site(vec![area("a\nb\n\nc")])), Ok(()));
    // HTML drops a first line break, and reads a carriage return as a line break.
    assert!(forms_why(vec![area("\nA")]).contains("no line break first"));
    assert!(forms_why(vec![area("a\rb")]).contains("no control characters"));
}

#[test]
fn a_file_with_a_form_that_breaks_a_rule_is_refused_with_its_sentence() {
    let broken = site(vec![form(vec![pointing("A", "nope"), text_field()])]);
    let text = to_json(&broken).expect_err("a site that couldn't be opened again isn't saved");
    assert!(matches!(text, FileError::WouldNotReopen(_)), "{text}");
    // A hand-written file with the same break.
    let good = to_json(&site(vec![form(vec![pointing("A", "a"), field(with_id(input(InputKind::Text, "a"), "a"))])])).expect("saves");
    let hostile = good.replace("\"value\": \"a\"\n", "\"value\": \"b\"\n").replacen("\"for\": \"a\"", "\"for\": \"zzz\"", 1);
    match from_json(&hostile) {
        Err(FileError::BadForm(why)) => assert!(why.contains("no control of its form"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_old_file_reads_as_it_did_and_a_new_one_names_its_tags_plainly() {
    // The format version stays 1: the form tags are new variants, so no file that exists holds one.
    let s = site(vec![form(vec![label("Name", vec![text_field()])])]);
    let text = to_json(&s).expect("saves");
    assert!(text.contains("\"version\": 1"));
    for tag in ["\"type\": \"form\"", "\"type\": \"label\"", "\"type\": \"input\"", "\"kind\": \"text\""] {
        assert!(text.contains(tag), "{tag}");
    }
    assert!(
        !text.contains("\"id\"") && !text.contains("\"required\"") && !text.contains("\"for\""),
        "optional fields are left out when empty: {text}"
    );
}
