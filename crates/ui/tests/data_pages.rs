//! WC-28c, pages that show data in the editor (`docs/design.md` §24.4): the canvas draws them with examples, which are never in the document, and
//! a list of rows, a page for each of them and a count are made and changed by choices, with nothing typed that a list can offer.

mod common;

use common::{backend_area, editor, pick_by_pointer, press, press_with};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Access, Collection, Element, Field, FieldKind, FilterBy, Href, Page, RepeatFilter, RepeatOrder, Site, Tag, file};
use webcraft_ui::App;

/// The CRM sample, open on the page with this slug.
fn crm(slug: &str) -> Harness<'static, App> {
    let site = file::from_json(include_str!("../../../samples/crm/crm.webcraft")).expect("the sample opens");
    let page = site.pages.iter().position(|p| p.slug == slug).expect("the page");
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site), None);
    harness.state_mut().document_mut().set_page(page).expect("shows it");
    harness.set_size(egui::vec2(1400.0, 3000.0));
    harness.run();
    harness
}

fn page(harness: &Harness<'_, App>) -> Page {
    harness.state().document().open_page().expect("a page").clone()
}

/// The path of the first element of the open page that `what` picks.
fn find(page: &Page, what: impl Fn(&Element) -> bool) -> Vec<usize> {
    let mut todo: Vec<(Vec<usize>, &Element)> = page.body.iter().enumerate().rev().map(|(i, e)| (vec![i], e)).collect();
    while let Some((path, el)) = todo.pop() {
        if what(el) {
            return path;
        }
        todo.extend(el.children.iter().enumerate().rev().map(|(i, c)| ([path.as_slice(), &[i]].concat(), c)));
    }
    panic!("no such element")
}

fn painted(harness: &Harness<'_, App>) -> Vec<(String, egui::Pos2)> {
    let text = |c: &egui::epaint::ClippedShape| {
        if let egui::epaint::Shape::Text(t) = &c.shape { Some((t.galley.job.text.clone(), t.pos)) } else { None }
    };
    harness.output().shapes.iter().filter_map(text).collect()
}

fn places(harness: &Harness<'_, App>, words: &str) -> Vec<egui::Pos2> {
    painted(harness).into_iter().filter(|(text, _)| text == words).map(|(_, at)| at).collect()
}

#[test]
fn a_repeat_is_drawn_with_three_rows_and_read_out_once() {
    let harness = crm("contacts");
    let names = places(&harness, "Name");
    assert!(names.len() >= 3, "a name in each row: {:?}", painted(&harness));
    let rows: Vec<_> = harness
        .get_all_by_role(Role::GenericContainer)
        .filter(|n| n.accesskit_node().description() == Some("Shown with an example".to_owned()))
        .collect();
    assert!(!rows.is_empty(), "the repeat's node says what is shown");
}

#[test]
fn a_click_on_the_third_row_selects_what_every_row_is_made_from() {
    let mut harness = crm("contacts");
    let shown = page(&harness);
    let repeat = find(&shown, |el| matches!(el.tag, Tag::Repeat { .. }));
    // The fourth is the label of the form under the list.
    let third = places(&harness, "Name")[2];
    harness.input_mut().events.push(egui::Event::PointerMoved(third + egui::vec2(3.0, 3.0)));
    for pressed in [true, false] {
        harness.input_mut().events.push(egui::Event::PointerButton {
            pos: third + egui::vec2(3.0, 3.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }
    let selected = harness.state().document().selection().cloned().expect("a selection");
    assert!(selected.starts_with(&repeat) && selected.len() > repeat.len(), "{selected:?} is in the row the document has");
    assert_eq!(page(&harness), shown, "drawing examples changes nothing");
}

#[test]
fn tab_goes_through_the_page_and_past_the_examples() {
    let mut harness = crm("contacts");
    harness.get_by_role_and_label(Role::Group, "Page at 375 px").focus();
    harness.run();
    let shown = page(&harness);
    let mut elements: Vec<&Element> = shown.body.iter().collect();
    let mut count = 0;
    while let Some(el) = elements.pop() {
        count += 1;
        elements.extend(&el.children);
    }
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..count {
        press(&mut harness, egui::Key::Tab);
        seen.insert(harness.state().document().selection().cloned());
    }
    let last = vec![shown.body.len() - 1];
    assert!(seen.iter().flatten().any(|path| path.starts_with(&last)), "reaches the end of the page: {seen:?}");
}

#[test]
fn values_stand_on_the_line_of_their_words_and_say_their_kind() {
    let harness = crm("contact");
    let all = painted(&harness);
    assert!(all.iter().any(|(text, _)| text == "name@example.org"), "an email's example: {all:?}");

    let harness = crm("contacts");
    let (words, counts) = (places(&harness, "Contacts: ")[0], places(&harness, "12"));
    let after = counts.iter().any(|at| (words.y - at.y).abs() < 1.0 && at.x > words.x);
    assert!(after, "the count is after its words, not under them: {words:?} {counts:?}");
}

#[test]
fn a_month_has_its_days_and_an_entry_named_by_its_title() {
    let harness = crm("calendar");
    assert_eq!((places(&harness, "31").len(), places(&harness, "May 2027").len()), (1, 1));
    assert_eq!(painted(&harness).iter().filter(|(text, _)| text.starts_with("12 ") || text.starts_with("20 ")).count(), 2);
}

/// A site with two pages that hold nothing, `index` and `swim`, and a collection of swims that pages may show to anyone, unless `hidden`.
fn swims(hidden: bool) -> Site {
    let mut site = common::slice::slice_site();
    let page = |slug: &str| {
        let main = Element::new(Tag::Main, "Main");
        Page { slug: slug.to_owned(), title: slug.to_owned(), body: vec![main], ..site.pages[0].clone() }
    };
    site.pages = vec![page("index"), page("swim")];
    let fields = vec![
        Field::new("title", FieldKind::Text { max: 80 }).required(),
        Field::new("day", FieldKind::Date).required(),
        Field::new("how", FieldKind::Choice { options: vec!["Sea".to_owned(), "Pool".to_owned()] }),
        Field::new("metres", FieldKind::Number { min: None, max: None, whole: true }),
    ];
    site.backend.collections = vec![Collection { name: "swims".to_owned(), fields, shown_to: (!hidden).then_some(Access::Anyone) }];
    site
}

/// [`swims`], each with the member who swam it, on a site that people can sign in to.
fn swims_of_members(hidden: bool) -> Site {
    use webcraft_model::{Provider, ProviderKind};
    let mut site = swims(hidden);
    site.backend.auth = vec![Provider { id: "n3xu5".to_owned(), label: "n3xu5".to_owned(), kind: ProviderKind::N3xu5 }];
    site.backend.collections[0].fields.push(Field::new("swimmer", FieldKind::Person).required());
    site
}

fn open(site: Site) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 2400.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    harness
}

fn show(harness: &mut Harness<'_, App>, page: usize, selected: Option<Vec<usize>>) {
    let doc = harness.state_mut().document_mut();
    doc.set_page(page).expect("a page");
    doc.select(selected).expect("an element");
    harness.run();
}

/// Insert…, some of the words, Enter.
fn insert(harness: &mut Harness<'_, App>, words: &str) {
    press_with(harness, egui::Modifiers::COMMAND, egui::Key::I);
    harness.run();
    harness.event(egui::Event::Text(words.to_owned()));
    harness.run();
    press(harness, egui::Key::Enter);
    harness.run();
    assert!(harness.state().status().starts_with(&format!("Added: {words}")), "{}", harness.state().status());
}

fn tag_at(harness: &Harness<'_, App>, path: &[usize]) -> Tag {
    let page = page(harness);
    let mut el = &page.body[path[0]];
    for i in &path[1..] {
        el = &el.children[*i];
    }
    el.tag.clone()
}

#[test]
fn a_collection_is_opened_to_pages_in_the_backend_area_and_by_nobody_else() {
    let mut harness = backend_area::open_backend(swims(true), egui::vec2(1500.0, 1400.0));
    backend_area::walk_to_named(&mut harness, "swims");
    press(&mut harness, egui::Key::Enter);
    pick_by_pointer(&mut harness, "Pages may show its rows to", "Anyone");
    assert_eq!(backend_area::backend(&harness).collections[0].shown_to, Some(Access::Anyone));
    assert_eq!(harness.state().status(), "Pages may show the rows of swims to anyone.");
}

#[test]
fn insert_offers_the_rows_only_of_what_pages_may_show() {
    let mut harness = open(swims(true));
    show(&mut harness, 0, Some(vec![0]));
    press_with(&mut harness, egui::Modifiers::COMMAND, egui::Key::I);
    harness.run();
    harness.event(egui::Event::Text("Site data".to_owned()));
    harness.run();
    assert!(harness.query_by_label("Nothing matches, or nothing fits here.").is_some());
}

#[test]
fn a_page_for_each_row_and_a_list_that_links_to_it_are_made_by_choices() {
    let mut harness = open(swims(false));
    // The page of one row: chosen with nothing selected, then its values are there to add.
    show(&mut harness, 1, None);
    pick_by_pointer(&mut harness, "Shows one row of", "swims");
    assert_eq!(page(&harness).item.as_deref(), Some("swims"), "{}", harness.state().status());
    show(&mut harness, 1, Some(vec![0]));
    insert(&mut harness, "Value: title");
    assert_eq!(tag_at(&harness, &[0, 0, 0]), Tag::Hole { name: "title".to_owned(), needed: false, when: None });
    show(&mut harness, 1, Some(vec![0, 0, 0]));
    pick_by_pointer(&mut harness, "Shows", "metres");
    harness.get_by_role_and_label(Role::CheckBox, "Leave the line out when there is no value").click();
    harness.run();
    assert_eq!(tag_at(&harness, &[0, 0, 0]), Tag::Hole { name: "metres".to_owned(), needed: true, when: None });

    // The list: each row is a link to its page.
    show(&mut harness, 0, Some(vec![0]));
    insert(&mut harness, "Rows of swims");
    assert_eq!(tag_at(&harness, &[0, 0, 0, 0]), Tag::A { href: Href::Row { page: "swim".to_owned(), row: "id".to_owned() } });
    assert_eq!(tag_at(&harness, &[0, 0, 0, 0, 0]), Tag::Hole { name: "title".to_owned(), needed: false, when: None });
    assert_eq!(places(&harness, "Title").len(), 3, "three rows of examples");

    show(&mut harness, 0, Some(vec![0, 0]));
    pick_by_pointer(&mut harness, "In the order", "day, latest first");
    pick_by_pointer(&mut harness, "Which rows", "how is Sea");
    pick_by_pointer(&mut harness, "And of those", "day is before today");
    let Tag::Repeat { filter, order, empty, .. } = tag_at(&harness, &[0, 0]) else { panic!("a repeat") };
    assert_eq!(order, Some(RepeatOrder { field: "day".to_owned(), desc: true }));
    let late = RepeatFilter { field: "day".to_owned(), by: FilterBy::BeforeDay(0), and: None };
    let sea = FilterBy::Is(webcraft_model::Literal::Text("Sea".to_owned()));
    assert_eq!(filter, Some(RepeatFilter { field: "how".to_owned(), by: sea, and: Some(Box::new(late)) }));
    assert_eq!(empty.as_deref(), Some("Nothing here yet."));

    // Every step was one change.
    for _ in 0..4 {
        harness.state_mut().document_mut().undo();
    }
    harness.run();
    assert!(page(&harness).body[0].children.is_empty(), "back to the empty page");
}

#[test]
fn markdown_shows_what_a_row_says_in_place_of_its_own_words() {
    let mut site = swims(false);
    site.backend.collections[0].fields.push(Field::new("notes", FieldKind::LongText { max: 5000 }));
    let mut harness = open(site);
    show(&mut harness, 1, None);
    pick_by_pointer(&mut harness, "Shows one row of", "swims");
    show(&mut harness, 1, Some(vec![0]));
    insert(&mut harness, "Markdown text");
    pick_by_pointer(&mut harness, "Shows", "notes");
    let written = |from: Option<&str>| Tag::Markdown { flavour: webcraft_model::MarkdownFlavour::Gfm, from: from.map(str::to_owned) };
    assert_eq!(tag_at(&harness, &[0, 0]), written(Some("notes")), "{}", harness.state().status());
    assert!(harness.query_by_role_and_label(Role::MultilineTextInput, "Markdown").is_none(), "its words are the visitor's");
    pick_by_pointer(&mut harness, "Shows", "What is written here");
    assert_eq!(tag_at(&harness, &[0, 0]), written(None));
}

#[test]
fn an_image_shows_a_picture_that_a_visitor_sent() {
    let mut site = swims(false);
    site.backend.collections[0].fields.push(webcraft_model::Field::new("photo", webcraft_model::FieldKind::Picture { side: Some(800) }));
    let mut harness = open(site);
    show(&mut harness, 1, None);
    pick_by_pointer(&mut harness, "Shows one row of", "swims");
    show(&mut harness, 1, Some(vec![0]));
    insert(&mut harness, "Picture: photo");
    let image = |src: &str| Tag::Img { src: src.to_owned(), alt: webcraft_model::Alt::Text("{title}".to_owned()) };
    assert_eq!(tag_at(&harness, &[0, 0]), image("hole:photo"), "{}", harness.state().status());
    pick_by_pointer(&mut harness, "Shows", "A picture of its own");
    assert_eq!(tag_at(&harness, &[0, 0]), image(""));
    pick_by_pointer(&mut harness, "Shows", "photo");
    assert_eq!(tag_at(&harness, &[0, 0]), image("hole:photo"));
}

#[test]
fn a_box_to_type_in_searches_a_list() {
    let mut site = swims(false);
    let find = Tag::Input {
        kind: webcraft_model::InputKind::Text,
        name: "find".to_owned(),
        id: None,
        required: false,
        placeholder: None,
        value: None,
        min: None,
        max: None,
        from: None,
    };
    let label = Element::new(Tag::Label { control: None }, "Find").with_text("Find a swim").with_children(vec![Element::new(find, "Find")]);
    let send = Element::new(Tag::Submit, "Send").with_text("Find");
    let form = Element::new(Tag::Form { action: String::new(), flow: None }, "Search").with_children(vec![label, send]);
    site.pages[0].body[0].children.push(form);
    let mut harness = open(site);
    show(&mut harness, 0, Some(vec![0]));
    insert(&mut harness, "Rows of swims");
    show(&mut harness, 0, Some(vec![0, 1]));
    pick_by_pointer(&mut harness, "Which rows", "It has the words typed in find");
    let Tag::Repeat { filter: Some(filter), .. } = tag_at(&harness, &[0, 1]) else { panic!("{}", harness.state().status()) };
    assert_eq!((filter.field.as_str(), filter.finds().map(|(input, _)| input)), ("title", Some("find")));
    let order = harness.get_by_role_and_label(Role::ComboBox, "In the order");
    assert_eq!(order.accesskit_node().value().as_deref(), Some("The best match first"));
}

#[test]
fn a_count_adds_up_a_number_when_told_to() {
    let mut harness = open(swims(false));
    show(&mut harness, 0, Some(vec![0]));
    insert(&mut harness, "How many swims there are");
    show(&mut harness, 0, Some(vec![0, 0, 0]));
    pick_by_pointer(&mut harness, "Adds up", "metres");
    assert_eq!(tag_at(&harness, &[0, 0, 0]), Tag::Total { collection: "swims".to_owned(), filter: None, sum: Some("metres".to_owned()) });
}

#[test]
fn rows_for_the_people_they_name_start_with_the_readers_own() {
    let mut harness = backend_area::open_backend(swims_of_members(true), egui::vec2(1500.0, 1400.0));
    backend_area::walk_to_named(&mut harness, "swims");
    press(&mut harness, egui::Key::Enter);
    pick_by_pointer(&mut harness, "Pages may show its rows to", "Whoever its swimmer is, each only theirs");
    let named = Access::Named { fields: vec!["swimmer".to_owned()], role: None };
    assert_eq!(backend_area::backend(&harness).collections[0].shown_to, Some(named), "{}", harness.state().status());

    let mut site = harness.state().document().site().clone();
    site.pages.iter_mut().for_each(|p| p.access = Access::SignedIn);
    let mut harness = open(site);
    show(&mut harness, 0, Some(vec![0]));
    insert(&mut harness, "Rows of swims");
    let own = RepeatFilter { field: "swimmer".to_owned(), by: FilterBy::Value("person.id".to_owned()), and: None };
    let Tag::Repeat { filter, .. } = tag_at(&harness, &[0, 0]) else { panic!("a repeat") };
    assert_eq!(filter, Some(own));
}

#[test]
fn a_part_is_shown_only_when_a_value_is_what_it_should_be() {
    let mut site = swims_of_members(false);
    site.backend.collections[0].shown_to = Some(Access::SignedIn);
    site.pages[1].access = Access::SignedIn;
    site.pages[1].item = Some("swims".to_owned());
    let mut harness = open(site);
    show(&mut harness, 1, Some(vec![0]));
    insert(&mut harness, "Value: how");
    show(&mut harness, 1, Some(vec![0, 0, 0]));
    pick_by_pointer(&mut harness, "Stands here", "To show this part only when how is not Sea");
    let not_sea = FilterBy::IsNot(webcraft_model::Literal::Text("Sea".to_owned()));
    assert_eq!(
        tag_at(&harness, &[0, 0, 0]),
        Tag::Hole { name: "how".to_owned(), needed: false, when: Some(not_sea) },
        "{}",
        harness.state().status()
    );
    assert!(harness.query_by_role_and_label(Role::CheckBox, "Leave the line out when there is no value").is_none(), "it writes no value");

    // Who a row names can only be asked about.
    pick_by_pointer(&mut harness, "Shows", "swimmer");
    let theirs = Some(FilterBy::Value("person.id".to_owned()));
    assert_eq!(tag_at(&harness, &[0, 0, 0]), Tag::Hole { name: "swimmer".to_owned(), needed: false, when: theirs }, "{}", harness.state().status());
    pick_by_pointer(&mut harness, "Shows", "title");
    assert_eq!(tag_at(&harness, &[0, 0, 0]), Tag::Hole { name: "title".to_owned(), needed: false, when: None });
}

#[test]
fn a_sign_in_part_shows_its_fields_and_says_what_it_protects() {
    use webcraft_model::{Provider, ProviderKind, ServedPart, SignUp};
    let mut site = swims(false);
    site.pages[0].body[0].children = ServedPart::ALL.map(|part| Element::new(Tag::Served { part }, "")).to_vec();
    let mut harness = open(site.clone());
    // No way to sign in yet, and no form: Problems says so for each, but the canary, which needs neither.
    let problems = webcraft_export::check(harness.state().document().site());
    assert_eq!(problems.iter().filter(|p| matches!(p, webcraft_export::Problem::ServedIdle { .. })).count(), ServedPart::ALL.len() - 1);
    site.backend.auth = vec![Provider { id: "local".into(), label: "Here".into(), kind: ProviderKind::Local { sign_up: SignUp::Open } }];
    harness = open(site);
    // The page has no form that a part could call sealed.
    let problems = webcraft_export::check(harness.state().document().site());
    assert_eq!(problems.iter().filter(|p| matches!(p, webcraft_export::Problem::ServedIdle { .. })).count(), 2);
    show(&mut harness, 0, Some(vec![0, 0]));
    for words in ["Recovery code", "Your password now", "Your password"] {
        assert_eq!(places(&harness, words).len(), 1, "{words}");
    }
    let words = common::tree_text(&harness);
    assert!(words.contains("Protects: ") && words.contains("Doesn't protect: "), "{words}");
}
