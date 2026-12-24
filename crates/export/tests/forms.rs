//! WC-13a: forms are written as plain HTML that posts without script, in every target. To update the golden folders after a
//! deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test forms` and read the diff before committing.

use std::path::PathBuf;

use webcraft_export::targets::{Target, export_target};
use webcraft_export::{ExportError, Problem, check, export};
use webcraft_model::{Element, InputKind, Page, Site, Tag};

fn input(kind: InputKind, name: &str) -> Tag {
    Tag::Input { kind, name: name.into(), id: None, required: false, placeholder: None, value: None, min: None, max: None, from: None }
}

fn labelled(words: &str, control: Tag) -> Element {
    Element::new(Tag::Label { control: None }, words).with_text(words).with_children(vec![Element::new(control, "Field")])
}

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
        name: "Contact".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Contact".into(),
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

fn form(action: &str, kids: Vec<Element>) -> Element {
    Element::new(Tag::Form { action: action.into(), flow: None }, "Contact form").with_children(kids)
}

fn page_of(form_el: Element) -> Site {
    site(vec![Element::new(Tag::Main, "Content").with_children(vec![Element::new(Tag::Heading(1), "").with_text("Contact us"), form_el])])
}

/// Every control the model has, labelled both ways: a label that wraps, and a label that points.
fn every_control() -> Site {
    let mut name = input(InputKind::Text, "name");
    if let Tag::Input { required, placeholder, .. } = &mut name {
        *required = true;
        *placeholder = Some("Your full name".into());
    }
    let mut email = input(InputKind::Email, "email");
    if let Tag::Input { id, .. } = &mut email {
        *id = Some("email".into());
    }
    let mut guests = input(InputKind::Number, "guests");
    if let Tag::Input { min, max, value, .. } = &mut guests {
        *min = Some("1".into());
        *max = Some("12".into());
        *value = Some("2".into());
    }
    let mut day = input(InputKind::Date, "day");
    if let Tag::Input { min, max, .. } = &mut day {
        *min = Some("2026-12-01".into());
        *max = Some("2027-12-31".into());
    }
    let mut hidden = input(InputKind::Hidden, "source");
    if let Tag::Input { value, .. } = &mut hidden {
        *value = Some("contact-page".into());
    }
    let radio = |value: &str| {
        let mut t = input(InputKind::Radio, "seat");
        if let Tag::Input { value: v, .. } = &mut t {
            *v = Some(value.into());
        }
        labelled(value, t)
    };
    let option = |value: &str, words: &str| Element::new(Tag::SelectOption { value: value.into() }, "Choice").with_text(words);
    let mut message = Tag::Textarea {
        name: "message".into(),
        id: Some("message".into()),
        required: true,
        placeholder: None,
        value: Some("Hello,\nI would like".into()),
        from: None,
    };
    if let Tag::Textarea { placeholder, .. } = &mut message {
        *placeholder = Some("What can we do?".into());
    }
    page_of(form(
        "/contact",
        vec![
            labelled("Name", name),
            Element::new(Tag::Label { control: Some("email".into()) }, "Email label").with_text("Email address"),
            Element::new(email, "Email"),
            labelled("Guests", guests),
            labelled("Day", day),
            labelled("Subscribe to the newsletter", input(InputKind::Checkbox, "subscribe")),
            radio("Window"),
            radio("Counter"),
            labelled("Topic", Tag::Select { name: "topic".into(), id: None, required: false, from: None, rows: None }).with_children(vec![
                Element::new(Tag::Select { name: "topic".into(), id: None, required: false, from: None, rows: None }, "Field")
                    .with_children(vec![option("booking", "A booking"), option("other", "Something else")]),
            ]),
            Element::new(Tag::Label { control: Some("message".into()) }, "Message label").with_text("Message"),
            Element::new(message, "Message"),
            Element::new(hidden, "Source"),
            Element::new(Tag::Submit, "Send").with_text("Send"),
        ],
    ))
}

#[test]
fn the_plain_export_is_a_form_that_posts_without_script() {
    let files = export(&every_control()).expect("exports");
    let html = &files.iter().find(|f| f.path == "index.html").expect("a page").contents;
    assert!(html.contains("<form method=\"post\" action=\"/contact\">"), "{html}");
    assert!(html.contains("<button type=\"submit\">Send</button>"), "{html}");
    // A label that points writes `for`, and only a control a label points at gets an id.
    assert!(html.contains("<label for=\"email\">Email address</label>"), "{html}");
    assert!(html.contains("id=\"email\"") && html.contains("id=\"message\""), "{html}");
    assert_eq!(html.matches(" id=").count(), 2, "no id nothing points at: {html}");
    // The text area's starting text is its content.
    assert!(html.contains(">Hello,\nI would like</textarea>"), "{html}");
    assert!(html.contains("<input type=\"hidden\" name=\"source\" value=\"contact-page\">"), "{html}");
    assert!(html.contains("<input type=\"number\" name=\"guests\" value=\"2\" min=\"1\" max=\"12\" step=\"any\">"), "{html}");
    assert!(html.contains("required"), "{html}");
    // No script, no handler, no wrapper the designer didn't draw.
    assert!(!html.contains("<script") && !html.contains("onsubmit") && !html.contains("<div"), "{html}");
    // Nothing is left for the check: every control is labelled and the form can be sent.
    assert_eq!(check(&every_control()), vec![], "a labelled form with an action has no problems");
}

#[test]
fn a_form_with_no_action_posts_to_its_own_page_and_the_check_says_so() {
    let s = page_of(form("", vec![labelled("Name", input(InputKind::Text, "name")), Element::new(Tag::Submit, "").with_text("Send")]));
    let files = export(&s).expect("exports");
    let html = &files.iter().find(|f| f.path == "index.html").expect("a page").contents;
    assert!(html.contains("<form method=\"post\">") && !html.contains("action"), "{html}");
    assert!(check(&s).iter().any(|p| matches!(p, Problem::FormNoAction { .. })), "{:?}", check(&s));
}

#[test]
fn a_form_that_a_list_is_searched_by_asks_for_its_page_again_and_needs_no_address() {
    let filter: webcraft_model::RepeatFilter = serde_json::from_str(r#"{"field": "name", "finds": {"input": "find"}}"#).expect("a filter");
    let total = Element::new(Tag::Total { collection: "people".into(), filter: Some(filter), sum: None }, "");
    let mut s = page_of(form("", vec![labelled("Name", input(InputKind::Text, "find")), Element::new(Tag::Submit, "").with_text("Find"), total]));
    s.backend.collections = serde_json::from_str(
        r#"[{"name": "people", "shownTo": {"type": "anyone"}, "fields": [{"name": "name", "kind": {"type": "text", "max": 100}}]}]"#,
    )
    .expect("a collection");
    let html = &export(&s).expect("exports").iter().find(|f| f.path == "index.html").expect("a page").contents.clone();
    assert!(html.contains("<form role=\"search\">") && !html.contains("method") && !html.contains("action"), "{html}");
    assert!(!check(&s).iter().any(|p| matches!(p, Problem::FormNoAction { .. })), "{:?}", check(&s));
}

#[test]
fn the_check_reports_what_a_designer_can_be_part_way_through() {
    let unlabelled = page_of(form("/x", vec![Element::new(input(InputKind::Text, "name"), "Name"), Element::new(Tag::Submit, "").with_text("Send")]));
    assert!(
        check(&unlabelled).iter().any(|p| matches!(p, Problem::UnlabelledControl { path, .. } if path == &[0, 1, 0])),
        "{:?}",
        check(&unlabelled)
    );
    let mut placeholder = input(InputKind::Text, "name");
    if let Tag::Input { placeholder: p, .. } = &mut placeholder {
        *p = Some("Your name".into());
    }
    let only_a_placeholder = page_of(form("/x", vec![Element::new(placeholder, "Name"), Element::new(Tag::Submit, "").with_text("Send")]));
    assert!(check(&only_a_placeholder).iter().any(|p| matches!(p, Problem::UnlabelledControl { .. })), "a placeholder is not a label");
    let no_words = page_of(form(
        "/x",
        vec![
            Element::new(Tag::Label { control: None }, "L").with_children(vec![Element::new(input(InputKind::Text, "a"), "")]),
            Element::new(Tag::Submit, "").with_text("Send"),
        ],
    ));
    assert!(check(&no_words).iter().any(|p| matches!(p, Problem::EmptyLabel { .. })), "{:?}", check(&no_words));
    let empty_select = page_of(form(
        "/x",
        vec![
            labelled("Pick", Tag::Select { name: "p".into(), id: None, required: false, from: None, rows: None }),
            Element::new(Tag::Submit, "").with_text("Send"),
        ],
    ));
    assert!(check(&empty_select).iter().any(|p| matches!(p, Problem::EmptySelect { .. })));
    let no_send = page_of(form("/x", vec![labelled("Name", input(InputKind::Text, "name"))]));
    assert!(check(&no_send).iter().any(|p| matches!(p, Problem::FormNoSubmit { .. })));
    // A hidden field is never reported for having no label.
    let mut hidden = input(InputKind::Hidden, "h");
    if let Tag::Input { value, .. } = &mut hidden {
        *value = Some("1".into());
    }
    let hidden_only = page_of(form("/x", vec![Element::new(hidden, ""), Element::new(Tag::Submit, "").with_text("Send")]));
    assert!(!check(&hidden_only).iter().any(|p| matches!(p, Problem::UnlabelledControl { .. })));
    // A submit button with no words is an unnamed button.
    let nameless = page_of(form("/x", vec![Element::new(Tag::Submit, "")]));
    assert!(check(&nameless).iter().any(|p| matches!(p, Problem::EmptyButton { .. })));
}

#[test]
fn export_refuses_a_label_that_points_at_nothing_and_a_name_two_controls_may_not_share() {
    let dangling = page_of(form(
        "/x",
        vec![Element::new(Tag::Label { control: Some("nope".into()) }, "").with_text("Name"), Element::new(Tag::Submit, "").with_text("Send")],
    ));
    assert!(matches!(export(&dangling), Err(ExportError::Form(_))));
    let twice = page_of(form("/x", vec![labelled("A", input(InputKind::Text, "same")), labelled("B", input(InputKind::Text, "same"))]));
    assert!(matches!(export(&twice), Err(ExportError::Form(_))));
    let outside = site(vec![Element::new(Tag::Main, "").with_children(vec![Element::new(input(InputKind::Text, "a"), "")])]);
    assert!(matches!(export(&outside), Err(ExportError::Content(_))));
}

fn golden_dir(target: Target) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/forms").join(target.id())
}

#[test]
fn every_target_matches_its_golden_folder() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for target in Target::ALL {
        let dir = golden_dir(target);
        let files = export_target(&every_control(), target).expect("exports");
        if bless {
            let _ = std::fs::remove_dir_all(&dir);
            for f in &files {
                let path = dir.join(&f.path);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).expect("makes the folder");
                }
                std::fs::write(&path, &f.contents).expect("writes");
            }
            continue;
        }
        for f in &files {
            let want = std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("{}/{}: {e}", target.id(), f.path));
            assert_eq!(f.contents, want, "{}/{} differs from its golden file", target.id(), f.path);
        }
    }
}

#[test]
fn a_form_sent_to_a_flow_that_isnt_there_is_a_problem_and_export_refuses_it() {
    // #61: editing allows the form before the flow; the check says so, and a published site can't have it.
    let ghost = page_of(
        Element::new(Tag::Form { action: "/x".into(), flow: Some("ghost".into()) }, "Contact form")
            .with_children(vec![labelled("Name", input(InputKind::Text, "name")), Element::new(Tag::Submit, "").with_text("Send")]),
    );
    assert!(check(&ghost).iter().any(|p| matches!(p, Problem::FormFlow { flow, .. } if flow == "ghost")), "{:?}", check(&ghost));
    assert!(matches!(export(&ghost), Err(ExportError::Backend(_))));
}
