//! WC-28a: pages that show data, in the model (`docs/design.md` §24). Each rule of `data_pages_ok` is shown refused, with its
//! sentence, and its allowed shape beside it; a file without data pages is written exactly as it was, and one with them is version 2.
//! `docs/examples/wc28a/blog.webcraft` is the example site; to rewrite it after a deliberate change, run
//! `WEBCRAFT_BLESS=1 cargo test -p webcraft-model --test data_pages` and read the diff.

use std::path::PathBuf;

use webcraft_model::file::{FileError, file_version, from_json, from_json_up_to, to_json};
use webcraft_model::{
    Access, Alt, Backend, Collection, Element, Field, FieldKind, FilterBy, Flow, GroupBy, Href, Input, InputKind, Literal, Method, Node, NodeKind,
    Page, Port, Provider, ProviderKind, RepeatFilter, RepeatGroup, RepeatOrder, Response, SelectRows, Site, Tag, Trigger, backend_ok, content_ok,
    form_fields, inputs_of, page_has_data, page_title, site_has_data,
};

fn text(max: u32) -> FieldKind {
    FieldKind::Text { max }
}

fn el(tag: Tag, name: &str) -> Element {
    Element::new(tag, name)
}

fn hole(name: &str) -> Element {
    el(Tag::Hole { name: name.into(), needed: false, when: None }, "")
}

fn repeat(collection: &str, children: Vec<Element>) -> Element {
    el(Tag::Repeat { collection: collection.into(), filter: None, order: None, limit: Some(20), group: None, empty: None }, "Rows")
        .with_children(children)
}

fn page(slug: &str, access: Access, body: Vec<Element>) -> Page {
    Page { slug: slug.into(), title: slug.into(), body, code: None, access, inputs: Vec::new(), item: None, feed: None }
}

fn main_of(children: Vec<Element>) -> Vec<Element> {
    vec![el(Tag::Main, "Content").with_children(children)]
}

fn base(backend: Backend, pages: Vec<Page>) -> Site {
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        backend,
        host: None,
        name: "Quiet Ledger".into(),
        lang: "en".into(),
        pages,
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn refused(site: &Site) -> String {
    backend_ok(site).expect_err("refused").to_string()
}

fn posts(shown_to: Option<Access>) -> Collection {
    Collection {
        name: "posts".into(),
        fields: vec![
            Field::new("title", text(200)).required(),
            Field::new("body", FieldKind::LongText { max: 10_000 }),
            Field::new("path", text(100)),
        ],
        shown_to,
    }
}

/// A site with a provider, the role `editor`, a collection `posts` shown to these people, and this one page.
fn site_with(shown_to: Option<Access>, page: Page) -> Site {
    let backend = Backend {
        collections: vec![posts(shown_to)],
        auth: vec![Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in".into() }],
        roles: vec!["editor".into(), "writer".into()],
        ..Default::default()
    };
    base(backend, vec![page])
}

fn list_page(access: Access) -> Page {
    page(
        "index",
        access,
        main_of(vec![repeat("posts", vec![el(Tag::Article, "Row").with_children(vec![el(Tag::P, "").with_children(vec![hole("title")])])])]),
    )
}

// ---- the example -----------------------------------------------------------------------------------------------------------

/// The Quiet Ledger's blog: public posts with an index and an item page, an editors' inbox of tips, and an order answered with a thanks
/// page that carries the order's code.
fn blog() -> Site {
    let orders = Collection { name: "orders".into(), fields: vec![Field::new("item", text(100)).required()], shown_to: None };
    let tips = Collection {
        name: "tips".into(),
        fields: vec![Field::new("message", FieldKind::LongText { max: 2000 }).required(), Field::new("contact", text(200))],
        shown_to: Some(Access::Role { name: "editor".into() }),
    };
    let order = Flow {
        id: "order".into(),
        trigger: Trigger::Request { method: Method::Post, path: "/order".into(), fields: vec![Field::new("item", text(100)).required()] },
        start: Some("store".into()),
        nodes: vec![
            Node::new("store", NodeKind::Store { collection: "orders".into() })
                .with_input("item", Input::wire("trigger", "item"))
                .then(Port::Next, "thanks"),
            Node::new(
                "thanks",
                NodeKind::Respond {
                    response: Response::Page {
                        page: "thanks".into(),
                        values: [("order".to_owned(), Input::wire("store", "id"))].into_iter().collect(),
                    },
                },
            ),
        ],
        access: Access::Anyone,
    };
    let backend = Backend {
        collections: vec![posts(Some(Access::Anyone)), tips, orders],
        flows: vec![order],
        auth: vec![Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in with n3xu5".into() }],
        roles: vec!["editor".into()],
        ..Default::default()
    };
    let index = page(
        "index",
        Access::Anyone,
        main_of(vec![
            el(Tag::Heading(1), "Title").with_text("The Quiet Ledger"),
            repeat(
                "posts",
                vec![el(Tag::Article, "Post").with_children(vec![
                    el(Tag::Heading(2), "Post title").with_children(vec![hole("title")]),
                    el(Tag::A { href: Href::Hole("path".into()) }, "Read").with_text("Read the post"),
                ])],
            ),
        ]),
    );
    let mut post = page(
        "post",
        Access::Anyone,
        main_of(vec![el(Tag::Heading(1), "Title").with_children(vec![hole("title")]), el(Tag::P, "Body").with_children(vec![hole("body")])]),
    );
    post.item = Some("posts".into());
    let inbox = page(
        "inbox",
        Access::Role { name: "editor".into() },
        main_of(vec![
            el(Tag::Heading(1), "Title").with_text("Tips"),
            repeat("tips", vec![el(Tag::Article, "Tip").with_children(vec![el(Tag::P, "Message").with_children(vec![hole("message")])])]),
        ]),
    );
    let mut thanks = page(
        "thanks",
        Access::Anyone,
        main_of(vec![
            el(Tag::Heading(1), "Title").with_text("Thank you"),
            el(Tag::P, "Code").with_text("Your order code is ").with_children(vec![hole("order")]),
        ]),
    );
    thanks.inputs = vec![Field::new("order", FieldKind::Ref { collection: "orders".into() }).required()];
    base(backend, vec![index, post, inbox, thanks])
}

#[test]
fn the_example_site_is_valid_and_is_its_file() {
    let site = blog();
    backend_ok(&site).expect("the example is valid");
    content_ok(&site).expect("and its elements are where HTML allows them");
    let text = to_json(&site).expect("saves");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc28a/blog.webcraft");
    if std::env::var_os("WEBCRAFT_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folder");
        std::fs::write(&path, &text).expect("writes");
    }
    let file = std::fs::read_to_string(&path).expect("the example file; bless with WEBCRAFT_BLESS=1");
    assert_eq!(file, text, "the example differs from what the test builds; bless it and read the diff");
    assert_eq!(from_json(&file).expect("opens"), site);
}

// ---- files without data pages are as they were -----------------------------------------------------------------------------

#[test]
fn a_site_without_data_pages_is_written_with_none_of_its_words_and_is_version_1() {
    let site = base(Backend::default(), vec![page("index", Access::Anyone, main_of(vec![el(Tag::P, "").with_text("Hello")]))]);
    assert!(!site_has_data(&site));
    assert_eq!(file_version(&site), 1);
    let text = to_json(&site).expect("saves");
    for word in ["inputs", "item", "shownTo", "values", "hole", "repeat"] {
        assert!(!text.contains(word), "{word} is in {text}");
    }
    assert!(text.contains("\"version\": 1"));
    // A collection that nobody shows, and a respond with no values, are written as before too.
    let mut with_backend = site_with(None, page("index", Access::Anyone, main_of(vec![])));
    with_backend.backend.flows.push(Flow {
        id: "f".into(),
        trigger: Trigger::Form,
        start: Some("r".into()),
        nodes: vec![Node::new("r", NodeKind::Respond { response: Response::Page { page: "index".into(), values: Default::default() } })],
        access: Access::Anyone,
    });
    let text = to_json(&with_backend).expect("saves");
    for word in ["inputs", "item", "shownTo", "values"] {
        assert!(!text.contains(word), "{word} is in {text}");
    }
    assert_eq!(file_version(&with_backend), 1);
}

#[test]
fn every_example_written_before_is_read_and_written_back_byte_for_byte() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut seen = 0;
    for dir in std::fs::read_dir(&root).expect("the examples folder").flatten() {
        if dir.file_name() == "wc28a" {
            continue;
        }
        for file in std::fs::read_dir(dir.path()).expect("an example folder").flatten() {
            if file.path().extension().is_some_and(|e| e == "webcraft") {
                let text = std::fs::read_to_string(file.path()).expect("reads");
                let site = from_json(&text).expect("opens");
                assert!(!site_has_data(&site), "{}", file.path().display());
                assert_eq!(to_json(&site).expect("saves"), text, "{} is not written back as it was", file.path().display());
                seen += 1;
            }
        }
    }
    assert!(seen >= 3, "found {seen} example files");
}

#[test]
fn a_site_that_shows_data_is_version_2_and_an_older_build_refuses_it() {
    let site = blog();
    assert!(site_has_data(&site));
    assert_eq!(file_version(&site), 2);
    let text = to_json(&site).expect("saves");
    assert!(text.contains("\"version\": 2"), "{text}");
    assert_eq!(from_json_up_to(&text, 1), Err(FileError::TooNew(2)), "an older build must refuse it, not drop what it can't see");
    // Each thing that an older build would ignore, alone, is enough: the new tags are refused by serde, the rest only by the version.
    let mut only_shown_to = site_with(Some(Access::Anyone), page("index", Access::Anyone, main_of(vec![])));
    assert_eq!(file_version(&only_shown_to), 2);
    only_shown_to.backend.collections[0].shown_to = None;
    assert_eq!(file_version(&only_shown_to), 1);
    let mut inputs = page("index", Access::Anyone, main_of(vec![]));
    inputs.inputs = vec![Field::new("code", FieldKind::Bool)];
    assert_eq!(file_version(&base(Backend::default(), vec![inputs])), 2);
    let mut item = site_with(Some(Access::Anyone), page("index", Access::Anyone, main_of(vec![])));
    item.backend.collections[0].shown_to = None;
    item.pages[0].item = Some("posts".into());
    assert_eq!(file_version(&item), 2);
    let src = page("index", Access::Anyone, main_of(vec![el(Tag::Img { src: "hole:path".into(), alt: Alt::Decorative }, "Picture")]));
    assert_eq!(file_version(&base(Backend::default(), vec![src])), 2);
    // Even with the version header changed to 1, a build that doesn't know the new tags can't read them (serde's own refusal).
    let lie = text.replace("\"version\": 2", "\"version\": 1").replace("\"type\": \"hole\"", "\"type\": \"mystery\"");
    assert!(matches!(from_json(&lie), Err(FileError::Json(_))));
}

// ---- what a hole names ------------------------------------------------------------------------------------------------------

#[test]
fn a_hole_names_by_its_place_a_field_of_the_repeat_an_item_field_or_a_page_input() {
    // Inside a repeat: a field of its collection, or id.
    for name in ["title", "body", "id"] {
        let site = site_with(
            Some(Access::Anyone),
            page("index", Access::Anyone, main_of(vec![repeat("posts", vec![el(Tag::P, "").with_children(vec![hole(name)])])])),
        );
        backend_ok(&site).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let why = refused(&site_with(
        Some(Access::Anyone),
        page("index", Access::Anyone, main_of(vec![repeat("posts", vec![el(Tag::P, "").with_children(vec![hole("colour")])])])),
    ));
    assert!(
        why.contains("\"colour\"") && why.contains("no field of \"posts\"") && why.contains("inside a repeat") && why.contains("page \"index\""),
        "{why}"
    );
    // On an item page: a field of the item collection, or id.
    let mut item = page(
        "post",
        Access::Anyone,
        main_of(vec![el(Tag::P, "").with_children(vec![hole("title")]), el(Tag::P, "").with_children(vec![hole("id")])]),
    );
    item.item = Some("posts".into());
    backend_ok(&site_with(Some(Access::Anyone), item.clone())).expect("an item page's holes name its row");
    item.body = main_of(vec![el(Tag::P, "").with_children(vec![hole("price")])]);
    let why = refused(&site_with(Some(Access::Anyone), item));
    assert!(why.contains("\"price\"") && why.contains("on an item page"), "{why}");
    // Elsewhere: an input of the page, and nothing else (not a collection's field, not id).
    let mut thanks = page("thanks", Access::Anyone, main_of(vec![el(Tag::P, "").with_children(vec![hole("code")])]));
    thanks.inputs = vec![Field::new("code", text(10))];
    backend_ok(&site_with(None, thanks.clone())).expect("a hole names an input of its page");
    for name in ["title", "id", "ghost"] {
        thanks.body = main_of(vec![el(Tag::P, "").with_children(vec![hole(name)])]);
        let why = refused(&site_with(None, thanks.clone()));
        assert!(why.contains(&format!("{name:?}")) && why.contains("no input of the page"), "{name}: {why}");
    }
    // A hole in a site with no backend at all is refused the same way.
    let lone = base(Backend::default(), vec![page("index", Access::Anyone, main_of(vec![el(Tag::P, "").with_children(vec![hole("x")])]))]);
    assert!(refused(&lone).contains("no input of the page"));
}

#[test]
fn a_hole_in_an_address_or_a_picture_source_must_resolve_too() {
    let linked = |href: Href, src: &str| {
        let mut p = page(
            "thanks",
            Access::Anyone,
            main_of(vec![el(Tag::A { href }, "Go").with_text("Go"), el(Tag::Img { src: src.into(), alt: Alt::Text("A picture".into()) }, "Picture")]),
        );
        p.inputs = vec![Field::new("to", text(100)), Field::new("picture", text(100))];
        site_with(None, p)
    };
    backend_ok(&linked(Href::Hole("to".into()), "hole:picture")).expect("both resolve");
    backend_ok(&linked(Href::Url("https://example.org".into()), "pictures/a.png")).expect("an ordinary address and source are as they were");
    let why = refused(&linked(Href::Hole("nowhere".into()), "hole:picture"));
    assert!(why.contains("\"nowhere\"") && why.contains("no input of the page"), "{why}");
    let why = refused(&linked(Href::Hole("to".into()), "hole:nowhere"));
    assert!(why.contains("\"nowhere\""), "{why}");
    // Inside a repeat, an address names a field of the row.
    let row = |name: &str| {
        site_with(
            Some(Access::Anyone),
            page(
                "index",
                Access::Anyone,
                main_of(vec![repeat("posts", vec![el(Tag::A { href: Href::Hole(name.into()) }, "Read").with_text("Read")])]),
            ),
        )
    };
    backend_ok(&row("path")).expect("a field of the row");
    assert!(refused(&row("to")).contains("no field of \"posts\""));
}

// ---- rows that know each other (WC-38b) -------------------------------------------------------------------------------------

/// `posts`, and `notes` that each refer to one, with a page that shows one post, one that shows one note, and this page.
fn related(notes_for: Access, shown: Page) -> Site {
    let mut site = site_with(Some(Access::Anyone), shown);
    let about = Field::new("about", FieldKind::Ref { collection: "posts".into() }).required();
    let fields = vec![about, Field::new("words", text(100)), Field::new("done", FieldKind::Bool)];
    site.backend.collections.push(Collection { name: "notes".into(), fields, shown_to: Some(notes_for.clone()) });
    let item = |slug: &str, of: &str, access| Page { item: Some(of.into()), ..page(slug, access, main_of(vec![])) };
    site.pages.push(item("post", "posts", Access::Anyone));
    site.pages.push(item("note", "notes", notes_for));
    site
}

fn row_link(page: &str, row: &str) -> Element {
    el(Tag::A { href: Href::Row { page: page.into(), row: row.into() } }, "Open").with_text("Open")
}

/// An index that repeats `collection` and draws `inside` for each row.
fn listing(collection: &str, inside: Element) -> Page {
    page("index", Access::Anyone, main_of(vec![repeat(collection, vec![el(Tag::P, "").with_children(vec![inside])])]))
}

#[test]
fn a_link_goes_to_the_page_of_its_own_row_or_of_the_row_it_refers_to() {
    let site = related(Access::Anyone, listing("notes", row_link("note", "id")));
    backend_ok(&site).expect("the note's own page");
    assert!(page_has_data(&site.pages[0]));
    let text = to_json(&site).expect("saves");
    assert!(!text.contains("\"row\": \"id\""), "its own row is left out of the file");
    assert_eq!(from_json(&text).expect("opens"), site);
    backend_ok(&related(Access::Anyone, listing("notes", row_link("post", "about")))).expect("the page of the post it is about");
    for (link, said) in [
        (row_link("post", "id"), "no page \"post\" shows one row of it"),
        (row_link("index", "id"), "no page \"index\" shows one row of it"),
        (row_link("note", "words"), "takes id or a reference"),
        (row_link("note", "ghost"), "names no field of \"notes\""),
    ] {
        let why = refused(&related(Access::Anyone, listing("notes", link)));
        assert!(why.contains(said), "{said}: {why}");
    }
    // Outside every repeat and item page there is no row to go to.
    assert!(refused(&related(Access::Anyone, page("index", Access::Anyone, main_of(vec![row_link("note", "id")])))).contains("no input of the page"));
    // Nobody is offered a page they may not open.
    let mut site = related(Access::Anyone, listing("notes", row_link("note", "id")));
    site.pages[2].access = Access::Role { name: "desk".into() };
    site.backend.roles = vec!["desk".into()];
    let why = refused(&site);
    assert!(why.contains("seen by anyone") && why.contains("only for people with the role"), "{why}");
    // One that only asks them to sign in is offered: they come back to the row.
    site.pages[2].access = Access::SignedIn;
    backend_ok(&site).expect("a page behind a sign-in");
}

#[test]
fn a_hole_follows_one_reference_and_its_page_is_as_strict_as_what_it_shows() {
    backend_ok(&related(Access::Anyone, listing("notes", hole("about.title")))).expect("the title of the post it is about");
    for (name, said) in [
        ("words.title", "isn't a reference"),
        ("about.colour", "names no field of \"posts\""),
        ("about.about.title", "names no field of \"posts\""),
        ("id.words", "refers to no other row"),
    ] {
        let why = refused(&related(Access::Anyone, listing("notes", hole(name))));
        assert!(why.contains(said), "{name}: {why}");
    }
    let mut site = related(Access::Anyone, listing("notes", hole("about.title")));
    site.pages.truncate(1);
    site.backend.collections[0].shown_to = Some(Access::SignedIn);
    let why = refused(&site);
    assert!(why.contains("rows of \"posts\"") && why.contains("signed-in people"), "{why}");
    site.backend.collections[0].shown_to = None;
    assert!(refused(&site).contains("isn't shown to anyone"));
}

#[test]
fn an_item_page_repeats_the_rows_that_refer_to_its_row_and_its_form_says_which_row_it_is_for() {
    let with = |filter: (&str, &str), from: &str| {
        let hidden = Tag::Input {
            kind: webcraft_model::InputKind::Hidden,
            name: "about".into(),
            id: None,
            required: false,
            placeholder: None,
            value: None,
            min: None,
            max: None,
            from: Some(from.into()),
        };
        let form = el(Tag::Form { action: "/note".into(), flow: None }, "Form").with_children(vec![el(hidden, "")]);
        let mut rows = repeat_tag("notes", Some(filter), None, None);
        rows.children = vec![el(Tag::P, "").with_children(vec![hole("words")])];
        related(Access::Anyone, Page { item: Some("posts".into()), ..page("index", Access::Anyone, main_of(vec![rows, form])) })
    };
    let site = with(("about", "id"), "id");
    backend_ok(&site).expect("the notes about this post, and a form about it");
    assert_eq!(from_json(&to_json(&site).expect("saves")).expect("opens"), site);
    backend_ok(&with(("words", "path"), "title")).expect("by a field of the row, and a field's value");
    assert!(refused(&with(("words", "id"), "id")).contains("which is a reference"));
    assert!(refused(&with(("about", "ghost"), "id")).contains("isn't id or a field of \"posts\""));
    assert!(refused(&with(("about", "id"), "ghost")).contains("no field of \"posts\""));
    assert!(refused(&with(("about", "id"), "body")).contains("one short value"));
}

#[test]
fn markdown_is_read_from_a_text_of_the_row_and_from_nothing_else() {
    let written = |from: &str| Tag::Markdown { flavour: webcraft_model::MarkdownFlavour::Gfm, from: Some(from.into()) };
    let with = |from: &str| {
        let mut site = about_a_post(Vec::new(), |c| c.fields.push(Field::new("day", FieldKind::Date)));
        site.pages[0].body[0].children.push(el(written(from), "Words"));
        site
    };
    let good = with("body");
    backend_ok(&good).expect("a long text");
    assert!(webcraft_model::page_has_data(&good.pages[0]));
    assert_eq!((file_version(&good), from_json(&to_json(&good).expect("saves")).expect("opens")), (4, good), "an older build would drop it");
    assert!(refused(&with("day")).contains("Markdown is read from a text"), "{}", refused(&with("day")));
    assert!(refused(&with("ghost")).contains("ghost"));
    // In a table's caption or header cell the designer may write Markdown, and a visitor may not: it may be a heading.
    for holder in [Tag::Caption, Tag::Th { scope: webcraft_model::Scope::Col }] {
        let table = |tag: Tag| {
            let mut words = el(holder.clone(), "Head").with_children(vec![el(tag, "Words")]);
            if holder != Tag::Caption {
                words = el(Tag::Tr, "Row").with_children(vec![words]);
            }
            webcraft_model::content_ok(&about_a_post(vec![el(Tag::Table, "Table").with_children(vec![words])], |_| {}))
        };
        assert!(table(Tag::Markdown { flavour: webcraft_model::MarkdownFlavour::Gfm, from: None }).is_ok());
        assert!(table(written("body")).is_err_and(|why| why.to_string().contains("when visitors write it")));
    }
}

#[test]
fn a_picture_is_shown_by_an_image_and_goes_nowhere_that_reads_or_compares() {
    let picture = || FieldKind::Picture { side: Some(800) };
    let image = |src: &str, alt: &str| el(Tag::Img { src: src.into(), alt: Alt::Text(alt.into()) }, "Photo");
    let with = |inside: Vec<Element>| about_a_post(inside, |c| c.fields.push(Field::new("photo", picture())));
    let good = with(vec![image("hole:photo", "{title}: a boat")]);
    backend_ok(&good).expect("a picture, and words for it");
    assert_eq!((file_version(&good), from_json(&to_json(&good).expect("saves")).expect("opens")), (4, good), "an older build doesn't know it");
    for (words, why) in [("{ghost}", "names no field"), ("{photo}", "which is a picture")] {
        let said = refused(&with(vec![image("hole:photo", words)]));
        assert!(said.contains("the words for the picture \"photo\"") && said.contains(why), "{said}");
    }
    // An image of the designer's own may say what it likes.
    backend_ok(&with(vec![image("boat.png", "{ghost}")])).expect("a brace is a brace");
    let hole = Tag::Hole { name: "photo".into(), needed: false, when: None };
    assert!(refused(&with(vec![el(hole, "Photo")])).contains("an image shows one"));

    let repeat = |field: &str, by: Option<FilterBy>| {
        let filter = by.map(|by| RepeatFilter { field: field.into(), by, and: None });
        let order = filter.is_none().then(|| RepeatOrder { field: field.into(), desc: false });
        el(Tag::Repeat { collection: "posts".into(), filter, order, limit: None, group: None, empty: None }, "Rows")
    };
    for rows in [repeat("photo", None), repeat("photo", Some(FilterBy::Is(Literal::Text("x".into()))))] {
        assert!(refused(&with(vec![rows])).contains("is a picture, so the repeat can't find or order rows by it"));
    }
    let mut asked = with(Vec::new());
    asked.pages[0].item = None;
    asked.pages[0].inputs = vec![Field::new("photo", picture())];
    assert!(refused(&asked).contains("a page isn't given a picture"));

    // Its address is the site's own, so an onion site may show one.
    let mut onion = with(vec![image("hole:photo", "{title}")]);
    onion.profile = webcraft_model::Profile::Onion;
    assert!(webcraft_model::profile::check(&onion).iter().all(|f| !f.to_string().contains("hole:photo")));
}

/// An item page of the posts, with this in it.
fn about_a_post(inside: Vec<Element>, change: impl FnOnce(&mut Collection)) -> Site {
    let mut page = page("index", Access::Anyone, main_of(vec![el(Tag::Form { action: "/save".into(), flow: None }, "Form").with_children(inside)]));
    page.item = Some("posts".into());
    let mut site = site_with(Some(Access::Anyone), page);
    change(&mut site.backend.collections[0]);
    site
}

#[test]
fn a_field_starts_from_what_it_can_hold_whole_so_a_form_sent_as_it_was_opened_changes_nothing() {
    use InputKind as I;
    let input = |kind, from: &str| {
        let value = matches!(kind, I::Radio).then(|| "New".to_owned());
        let name = "f".to_owned();
        Tag::Input { kind, name, id: None, required: false, placeholder: None, value, min: None, max: None, from: Some(from.into()) }
    };
    let area = |from: &str| Tag::Textarea { name: "f".into(), id: None, required: false, placeholder: None, value: None, from: Some(from.into()) };
    let list = |from: &str| Tag::Select { name: "f".into(), id: None, required: false, from: Some(from.into()), rows: None };
    let choices = |of: &[&str]| -> Vec<Element> {
        of.iter().map(|v| el(Tag::SelectOption { value: (*v).into() }, "").with_text(format!("Is {v}").trim())).collect()
    };
    let site = |tag: Tag| {
        let of = if matches!(tag, Tag::Select { .. }) { choices(&["New", "Won"]) } else { Vec::new() };
        about_a_post(vec![el(tag, "Field").with_children(of)], |c| {
            let stage = || FieldKind::Choice { options: vec!["New".into(), "Won".into()] };
            let number = FieldKind::Number { min: None, max: None, whole: false };
            for (name, kind) in
                [("mail", FieldKind::Email), ("web", FieldKind::Url), ("n", number), ("day", FieldKind::Date), ("yes", FieldKind::Bool)]
            {
                c.fields.push(Field::new(name, kind));
            }
            c.fields.extend([Field::new("stage", stage()).required(), Field::new("maybe", stage())]);
        })
    };
    let names = ["title", "body", "mail", "web", "n", "day", "yes", "stage", "maybe"];
    // Each control, the fields of the row it may start from, and what the sentence says of the others.
    type Case<'a> = (&'a dyn Fn(&str) -> Tag, &'a [&'a str], &'a str);
    let cases: [Case<'_>; 11] = [
        (&|f| input(I::Hidden, f), &["title", "mail", "web", "n", "day", "stage", "maybe"], "one short value"),
        (&|f| input(I::Text, f), &["title", "mail", "web"], "one line of text"),
        (&|f| input(I::Tel, f), &["title", "mail", "web"], "one line of text"),
        (&|f| input(I::Email, f), &["mail"], "holds an email"),
        (&|f| input(I::Url, f), &["web"], "holds a web address"),
        (&|f| input(I::Number, f), &["n"], "holds a number"),
        (&|f| input(I::Date, f), &["day"], "holds a day"),
        (&|f| input(I::Checkbox, f), &["yes"], "a yes or no"),
        (&|f| input(I::Radio, f), &["stage", "maybe"], "start from a choice"),
        (&area, &["title", "body"], "holds text"),
        (&list, &["stage"], "a "),
    ];
    for (tag, fits, why) in cases {
        for name in names {
            let site = site(tag(name));
            match backend_ok(&site) {
                Ok(()) => assert!(fits.contains(&name), "{:?} started from {name:?}", tag(name)),
                Err(e) => assert!(!fits.contains(&name) && e.to_string().contains(why), "{:?}: {e}", tag(name)),
            }
        }
    }
    // A list of choices has one chosen always, so a field that may be empty needs an empty choice, and any field every choice it may hold.
    assert!(refused(&site(list("maybe"))).contains("which may be empty"));
    let empty = about_a_post(vec![el(list("maybe"), "Field").with_children([choices(&[""]), choices(&["New"])].concat())], |c| {
        c.fields.push(Field::new("maybe", FieldKind::Choice { options: vec!["New".into()] }));
    });
    backend_ok(&empty).expect("an empty choice for a value left out");
    let short = about_a_post(vec![el(list("stage"), "Field").with_children(choices(&["New"]))], |c| {
        c.fields.push(Field::new("stage", FieldKind::Choice { options: vec!["New".into(), "Won".into()] }).required());
    });
    assert!(refused(&short).contains("may be \"Won\", and that isn't one of the choices"));

    // An older build would open such a form and drop what it starts from, so it is told not to. A hidden field it refuses by itself.
    let site = site(area("body"));
    let text = to_json(&site).expect("saves");
    assert_eq!((file_version(&site), from_json(&text).expect("opens")), (3, site));
    assert_eq!(from_json_up_to(&text, 2), Err(FileError::TooNew(3)));
    assert_eq!(file_version(&about_a_post(vec![el(input(I::Hidden, "id"), "")], |_| {})), 2);
}

#[test]
fn a_choice_list_offers_rows_that_its_page_may_show_and_names_them_by_words_every_row_has() {
    let blank = |value: &str| el(Tag::SelectOption { value: value.into() }, "").with_text("Choose one");
    let list = |collection: &str, label: &str, from: Option<&str>, own: Vec<Element>| {
        let rows = Some(SelectRows { collection: collection.into(), label: label.into() });
        el(Tag::Select { name: "who".into(), id: None, required: false, from: from.map(str::to_owned), rows }, "List").with_children(own)
    };
    let site = |list: Element| {
        let mut site = about_a_post(vec![list], |c| {
            let people = || FieldKind::Ref { collection: "people".into() };
            c.fields.extend([Field::new("by", people()).required(), Field::new("with", people())]);
        });
        let fields = vec![
            Field::new("name", text(80)).required(),
            Field::new("nick", text(80)),
            Field::new("bio", FieldKind::LongText { max: 100 }).required(),
        ];
        site.backend.collections.push(Collection { name: "people".into(), fields, shown_to: Some(Access::Anyone) });
        site
    };
    let good = site(list("people", "name", Some("by"), vec![]));
    backend_ok(&good).expect("the people, by name");
    backend_ok(&site(list("people", "name", None, vec![blank("")]))).expect("nobody first");
    backend_ok(&site(list("people", "name", Some("with"), vec![blank("")]))).expect("maybe somebody");
    assert!(page_has_data(&good.pages[0]) && webcraft_model::collections_shown(&good, &good.pages[0]).contains(&"people"));
    for (list, why) in [
        (list("ghosts", "name", None, vec![]), "which the site doesn't have"),
        (list("people", "ghost", None, vec![]), "isn't a field of it"),
        (list("people", "nick", None, vec![]), "must be required"),
        (list("people", "bio", None, vec![]), "one short value"),
        (list("people", "name", None, vec![blank("ada")]), "an empty value"),
        (list("people", "name", Some("with"), vec![]), "which may be empty"),
        (list("people", "name", Some("title"), vec![]), "starts from a row of \"people\""),
        (list("people", "name", Some("id"), vec![]), "starts from a row of \"people\""),
    ] {
        let said = refused(&site(list));
        assert!(said.contains(why), "{why}: {said}");
    }
    // The rows are shown to whoever sees the page, so it is as strict as they are.
    let mut staff = good.clone();
    staff.backend.collections.last_mut().expect("people").shown_to = Some(Access::SignedIn);
    assert!(refused(&staff).contains("make the page at least as strict"));
    staff.backend.collections.last_mut().expect("people").shown_to = None;
    assert!(refused(&staff).contains("isn't shown to anyone"));

    // What it sends is a reference, and an older build is told not to open the file.
    assert_eq!(form_fields(&good.pages[0].body[0].children[0]).expect("fields")[0].kind, FieldKind::Ref { collection: "people".into() });
    assert_eq!((file_version(&good), from_json(&to_json(&good).expect("saves")).expect("opens")), (3, good));
}

#[test]
fn an_update_takes_the_row_and_any_of_its_fields_and_a_delete_only_the_row() {
    let run = |node: Node| {
        let mut site = blog();
        let fields = vec![Field::new("order", FieldKind::Ref { collection: "orders".into() }).required(), Field::new("item", text(100))];
        site.backend.flows = vec![Flow {
            id: "change".into(),
            trigger: Trigger::Request { method: Method::Post, path: "/change".into(), fields },
            start: Some("node".into()),
            nodes: vec![node],
            access: Access::Anyone,
        }];
        site
    };
    let of = |kind: &NodeKind, input: &str, from: &str| run(Node::new("node", kind.clone()).with_input(input, Input::wire("trigger", from)));
    let update = NodeKind::Update { collection: "orders".into() };
    let sockets: Vec<(String, bool)> = inputs_of(&update, &blog()).expect("sockets").into_iter().map(|s| (s.name, s.required)).collect();
    assert_eq!(sockets, [("id".to_owned(), true), ("item".to_owned(), false)], "a field that isn't wired stays, so none has to be");
    for with_referrers in [false, true] {
        let delete = NodeKind::Delete { collection: "orders".into(), with_referrers };
        for kind in [&update, &delete] {
            let site = of(kind, "id", "order");
            backend_ok(&site).expect("a row of its collection");
            assert_eq!(from_json(&to_json(&site).expect("saves")).expect("opens"), site);
            assert!(refused(&of(kind, "id", "item")).contains("the input \"id\" takes"));
        }
        assert!(refused(&of(&delete, "item", "item")).contains("a delete node has no input \"item\""));
    }
    backend_ok(&of(&update, "item", "item")).expect("a field to change");
    // Nothing, written in the site, empties a field of any kind that may be empty, and no other.
    let emptied = |kind: &FieldKind, required: bool, value: Literal| {
        let mut site =
            run(Node::new("node", update.clone()).with_input("id", Input::wire("trigger", "order")).with_input("item", Input::Literal(value)));
        let field = &mut site.backend.collections.iter_mut().find(|c| c.name == "orders").expect("orders").fields[0];
        (field.kind, field.required) = (kind.clone(), required);
        backend_ok(&site)
    };
    for kind in [FieldKind::Person, FieldKind::Date, FieldKind::Ref { collection: "orders".into() }, FieldKind::Bool, text(5)] {
        emptied(&kind, false, Literal::Text(String::new())).unwrap_or_else(|why| panic!("{kind:?}: {why}"));
        if !matches!(kind, FieldKind::Text { .. }) {
            assert!(emptied(&kind, true, Literal::Text(String::new())).is_err(), "{kind:?} must have a value");
            assert!(emptied(&kind, false, Literal::Text(" ".into())).is_err(), "{kind:?} takes no made-up value");
        }
    }
    // A link on another site could ask for a get, with the cookie of whoever follows it.
    for kind in [update.clone(), NodeKind::Delete { collection: "orders".into(), with_referrers: false }] {
        let mut site = of(&kind, "id", "order");
        site.backend.flows[0].trigger = Trigger::Request { method: Method::Get, path: "/change".into(), fields: Vec::new() };
        site.backend.flows[0].nodes[0].inputs.clear();
        assert!(refused(&site).contains("a get only reads"));
    }
    assert!(refused(&run(Node::new("node", NodeKind::Update { collection: "ghost".into() }))).contains("no collection \"ghost\""));
}

// ---- repeats ----------------------------------------------------------------------------------------------------------------

fn repeat_tag(collection: &str, filter: Option<(&str, &str)>, order: Option<(&str, bool)>, limit: impl Into<Option<u32>>) -> Element {
    el(
        Tag::Repeat {
            collection: collection.into(),
            filter: filter.map(|(field, value)| RepeatFilter { field: field.into(), by: webcraft_model::FilterBy::Value(value.into()), and: None }),
            order: order.map(|(field, desc)| RepeatOrder { field: field.into(), desc }),
            limit: limit.into(),
            group: None,
            empty: None,
        },
        "Rows",
    )
    .with_children(vec![el(Tag::P, "").with_children(vec![hole("title")])])
}

fn repeating(row: Element, inputs: Vec<Field>) -> Site {
    let mut p = page("index", Access::Anyone, main_of(vec![row]));
    p.inputs = inputs;
    site_with(Some(Access::Anyone), p)
}

#[test]
fn a_repeat_names_a_collection_a_filter_an_order_and_a_limit_that_make_sense() {
    backend_ok(&repeating(repeat_tag("posts", None, None, 1), vec![])).expect("the smallest limit");
    backend_ok(&repeating(repeat_tag("posts", None, Some(("title", true)), u32::MAX), vec![])).expect("any limit the number holds, and an order");
    backend_ok(&repeating(repeat_tag("posts", None, None, None), vec![])).expect("no limit: every row");
    backend_ok(&repeating(repeat_tag("posts", Some(("title", "wanted")), None, 10), vec![Field::new("wanted", text(200))])).expect("a filter");
    let why = refused(&repeating(repeat_tag("ghosts", None, None, 5), vec![]));
    assert!(why.contains("\"ghosts\"") && why.contains("doesn't have"), "{why}");
    let why = refused(&repeating(repeat_tag("posts", None, None, 0), vec![]));
    assert!(why.contains("at least 1 row"), "{why}");
    let why = refused(&repeating(repeat_tag("posts", Some(("colour", "wanted")), None, 5), vec![Field::new("wanted", text(200))]));
    assert!(why.contains("\"colour\"") && why.contains("isn't a field"), "{why}");
    let why = refused(&repeating(repeat_tag("posts", Some(("title", "nothing")), None, 5), vec![]));
    assert!(why.contains("\"nothing\"") && why.contains("doesn't declare"), "{why}");
    let why = refused(&repeating(repeat_tag("posts", Some(("title", "wanted")), None, 5), vec![Field::new("wanted", FieldKind::Bool)]));
    assert!(why.contains("by the page input \"wanted\""), "{why}");
    let why = refused(&repeating(repeat_tag("posts", None, Some(("colour", false)), 5), vec![]));
    assert!(why.contains("ordered by \"colour\"") && why.contains("isn't a field"), "{why}");
}

#[test]
fn rows_are_kept_by_a_value_of_the_filters_own_when_their_field_can_hold_it() {
    use webcraft_model::{FilterBy, Literal};
    let of = |field: &str, value: Literal| {
        let mut row = repeat_tag("posts", None, None, None);
        if let Tag::Repeat { filter, .. } = &mut row.tag {
            *filter = Some(RepeatFilter { field: field.into(), by: FilterBy::Is(value), and: None });
        }
        let mut site = repeating(row, vec![]);
        site.backend.collections[0].fields.push(Field::new("stage", FieldKind::Choice { options: vec!["New".into()] }));
        site
    };
    let good = of("stage", Literal::Text("New".into()));
    backend_ok(&good).expect("one of its choices");
    let text = to_json(&good).expect("saves");
    assert!(text.split_whitespace().collect::<String>().contains(r#"{"field":"stage","is":"New"}"#), "{text}");
    assert_eq!(from_json(&text).expect("opens"), good);
    assert!(refused(&of("stage", Literal::Text("Old".into()))).contains("a value it can't have"));
    assert!(refused(&of("stage", Literal::Number(1.0))).contains("a value it can't have"));
    assert!(refused(&of("ghost", Literal::Text("New".into()))).contains("isn't a field of it"));
}

#[test]
fn rows_are_kept_for_whoever_is_signed_in_and_by_more_than_one_thing() {
    use webcraft_model::{ASKING, FilterBy, Literal};
    let site = |access: Access, field: &str, and: Option<RepeatFilter>| {
        let mut row = repeat_tag("posts", None, None, None);
        if let Tag::Repeat { filter, .. } = &mut row.tag {
            *filter = Some(RepeatFilter { field: field.into(), by: FilterBy::Value(ASKING.into()), and: and.map(Box::new) });
        }
        let mut site = repeating(row, vec![]);
        site.pages[0].access = access;
        site.backend.collections[0].fields.push(Field::new("owner", FieldKind::Person));
        site
    };
    let by_title = |value| Some(RepeatFilter { field: "title".into(), by: FilterBy::Is(value), and: None });
    let good = site(Access::SignedIn, "owner", None);
    backend_ok(&good).expect("mine");
    assert_eq!(file_version(&good), 2, "an older build refuses it by itself");
    assert!(refused(&site(Access::Anyone, "owner", None)).contains("the page is for anyone"));
    assert!(refused(&site(Access::SignedIn, "title", None)).contains("not a person"));

    let both = site(Access::SignedIn, "owner", by_title(Literal::Text("a".into())));
    backend_ok(&both).expect("mine, and with that title");
    assert_eq!((file_version(&both), from_json(&to_json(&both).expect("saves")).expect("opens")), (3, both));
    assert!(refused(&site(Access::SignedIn, "owner", by_title(Literal::Bool(true)))).contains("a value it can't have"));
}

#[test]
fn a_total_in_a_flow_takes_every_filter_but_one_of_a_page_and_a_text_has_an_input_for_each_name() {
    use webcraft_model::{FilterBy, Literal, text_names, text_parts};
    let flow = |by: FilterBy, field: &str, sum: Option<&str>, text: &str| {
        let mut site = blog();
        let day = Field::new("day", FieldKind::Date);
        site.backend.collections[0].fields.extend([day, Field::new("price", FieldKind::Number { min: None, max: None, whole: false })]);
        let filter = Some(RepeatFilter { field: field.into(), by, and: None });
        let names: Vec<String> = text_names(text).into_iter().map(str::to_owned).collect();
        let words =
            names.iter().fold(Node::new("words", NodeKind::Text { text: text.into() }), |n, name| n.with_input(name, Input::wire("count", "total")));
        site.backend.flows = vec![Flow {
            id: "late".into(),
            trigger: Trigger::Schedule { every: webcraft_model::Every::Day },
            start: Some("count".into()),
            nodes: vec![
                Node::new("count", NodeKind::Total { collection: "posts".into(), filter, sum: sum.map(str::to_owned) }).then(Port::Next, "words"),
                words.then(Port::Next, "tell"),
                Node::new("tell", NodeKind::Notify { subject: "Late".into() }).with_input("message", Input::wire("words", "text")),
            ],
            access: Access::Anyone,
        }];
        site
    };
    let good = flow(FilterBy::BeforeDay(0), "day", Some("price"), "{late} are late");
    backend_ok(&good).expect("a day, a sum and a name");
    assert_eq!(from_json(&to_json(&good).expect("saves")).expect("opens"), good);
    backend_ok(&flow(FilterBy::IsNot(Literal::Text("a".into())), "title", None, "{a} and {b}")).expect("anything but");
    for (site, why) in [
        (flow(FilterBy::FromDay(1), "title", None, "x"), "compares \"title\" with a day"),
        (flow(FilterBy::IsNot(Literal::Bool(true)), "title", None, "x"), "a value it can't have"),
        (flow(FilterBy::Value("The title".into()), "title", None, "x"), "an input of the node"),
        (flow(FilterBy::Value(webcraft_model::ASKING.into()), "title", None, "x"), "Wire a value such as person.id into it"),
        (flow(finds("find", &[]), "title", None, "x"), "looks for what a visitor typed on a page"),
        (flow(FilterBy::BeforeDay(0), "day", Some("title"), "x"), "isn't a number field"),
        (flow(FilterBy::BeforeDay(0), "day", None, " "), "a text is 1 to"),
    ] {
        let said = refused(&site);
        assert!(said.contains(why), "{why}: {said}");
    }
    assert_eq!(text_names("{b} {a} {b} {Not} {} { a} {a"), ["b", "a"]);
    assert_eq!(text_parts("{{a}} is {b}!"), [Ok("{"), Err("a"), Ok("} is "), Err("b"), Ok("!")]);
    assert_eq!(text_parts("{x and {y}"), [Ok("{x and "), Err("y")]);
    assert!(text_parts("").is_empty());
}

fn finds(input: &str, also: &[&str]) -> webcraft_model::FilterBy {
    webcraft_model::FilterBy::Finds(webcraft_model::Finds { input: input.into(), also: also.iter().map(|&f| f.to_owned()).collect() })
}

#[test]
fn a_search_is_of_text_by_an_empty_text_input_of_a_form_that_sends_to_nothing() {
    use webcraft_model::{InputKind, is_search_form, search_inputs, searched};
    let input = |name: &str, kind: InputKind, value: Option<&str>| {
        let value = value.map(str::to_owned);
        el(Tag::Input { kind, name: name.into(), id: None, required: false, placeholder: None, value, min: None, max: None, from: None }, "")
    };
    let form = |action: &str, kids: Vec<Element>| el(Tag::Form { action: action.into(), flow: None }, "").with_children(kids);
    let page_of = |form: Element, by: webcraft_model::FilterBy, field: &str, more: Vec<Element>| {
        let filter = Some(webcraft_model::RepeatFilter { field: field.into(), by, and: None });
        let rows = Tag::Repeat { collection: "posts".into(), filter, order: None, limit: None, group: None, empty: None };
        let mut site = site_with(
            Some(Access::Anyone),
            page("index", Access::Anyone, main_of([vec![form, el(rows, "").with_children(vec![hole("title")])], more].concat())),
        );
        site.backend.collections[0]
            .fields
            .extend([Field::new("day", FieldKind::Date), Field::new("price", FieldKind::Number { min: None, max: None, whole: false })]);
        site
    };
    let find = |name: &str| form("", vec![input(name, InputKind::Text, None)]);
    let good = page_of(find("find"), finds("find", &["body"]), "title", vec![]);
    backend_ok(&good).expect("a title and a body");
    assert_eq!(from_json(&to_json(&good).expect("saves")).expect("opens"), good);
    let names = search_inputs(&good.pages[0]);
    assert!(names.iter().eq(&["find"]) && is_search_form(&find("find"), &names) && !is_search_form(&find("else"), &names));
    assert_eq!(
        searched(&good).into_iter().map(|(c, f)| (c, f.into_iter().collect())).collect::<Vec<(_, Vec<_>)>>(),
        [("posts", vec!["body", "title"])]
    );
    for (site, why) in [
        (page_of(find("find"), finds("find", &["nothing"]), "title", vec![]), "\"nothing\", which isn't a field of it"),
        (page_of(find("find"), finds("find", &["day"]), "title", vec![]), "looks for words in \"day\""),
        (page_of(find("find"), finds("find", &[]), "price", vec![]), "looks for words in \"price\""),
        (page_of(find("other"), finds("find", &[]), "title", vec![]), "which the page doesn't have"),
        (page_of(find("after2"), finds("after2", &[]), "title", vec![]), "a name the page's own links use"),
        (page_of(find("month"), finds("month", &[]), "title", vec![]), "a name the page's own links use"),
        (page_of(find("find"), finds("find", &[]), "title", vec![find("find")]), "more than one"),
        (page_of(form("/send", vec![input("find", InputKind::Text, None)]), finds("find", &[]), "title", vec![]), "no action and no flow"),
        (page_of(form("", vec![input("find", InputKind::Email, None)]), finds("find", &[]), "title", vec![]), "a text input that starts empty"),
        (page_of(form("", vec![input("find", InputKind::Text, Some("a"))]), finds("find", &[]), "title", vec![]), "a text input that starts empty"),
    ] {
        let said = refused(&site);
        assert!(said.contains(why), "{why}: {said}");
    }
}

#[test]
fn a_total_counts_or_adds_up_what_its_page_may_show_outside_every_repeat() {
    use webcraft_model::{FilterBy, Literal};
    let total = |collection: &str, by: Option<FilterBy>, sum: Option<&str>| {
        let filter = by.map(|by| RepeatFilter { field: "title".into(), by, and: None });
        el(Tag::Total { collection: collection.into(), filter, sum: sum.map(str::to_owned) }, "")
    };
    let site = |total: Element| {
        let mut site = repeating(el(Tag::P, "").with_children(vec![total]), vec![Field::new("wanted", text(200))]);
        site.backend.collections[0].fields.push(Field::new("price", FieldKind::Number { min: None, max: None, whole: false }));
        site
    };
    let input = |name: &str| Some(FilterBy::Value(name.into()));
    let good = site(total("posts", None, None));
    assert!(page_has_data(&good.pages[0]) && webcraft_model::collections_shown(&good, &good.pages[0]).contains(&"posts"));
    for total in [
        total("posts", None, None),
        total("posts", input("wanted"), Some("price")),
        total("posts", Some(FilterBy::Is(Literal::Text("a".into()))), None),
    ] {
        let site = site(total);
        backend_ok(&site).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(from_json(&to_json(&site).expect("saves")).expect("opens"), site);
    }
    for (total, why) in [
        (total("ghosts", None, None), "which the site doesn't have"),
        (total("posts", None, Some("title")), "isn't a number field of it"),
        (total("posts", None, Some("ghost")), "isn't a number field of it"),
        (total("posts", input("nothing"), None), "doesn't declare"),
    ] {
        assert!(refused(&site(total)).contains(why), "{why}");
    }
    let mut private = good;
    private.backend.collections[0].shown_to = Some(Access::SignedIn);
    assert!(refused(&private).contains("make the page at least as strict"));
    let mut rows = repeat_tag("posts", None, None, None);
    rows.children[0].children.push(total("posts", None, None));
    assert!(refused(&repeating(rows, vec![])).contains("a total stands inside a repeat"));
}

#[test]
fn words_for_no_rows_are_one_line_and_a_needed_hole_takes_one_line_with_it() {
    let empty = |words: &str| {
        let mut row = repeat_tag("posts", None, None, None);
        if let Tag::Repeat { empty, .. } = &mut row.tag {
            *empty = Some(words.into());
        }
        repeating(row, vec![])
    };
    backend_ok(&empty("Nothing yet.")).expect("words");
    assert_eq!(file_version(&empty("Nothing yet.")), 3, "an older build would drop them");
    for words in ["", " a", "a\nb"] {
        assert!(refused(&empty(words)).contains("one line"), "{words:?}");
    }
    let needed = || el(Tag::Hole { name: "title".into(), needed: true, when: None }, "");
    let mut row = repeat_tag("posts", None, None, None);
    row.children = vec![el(Tag::P, "").with_text("Title: ").with_children(vec![needed()])];
    let good = repeating(row.clone(), vec![]);
    backend_ok(&good).expect("in a paragraph");
    assert_eq!(file_version(&good), 3);
    row.children = vec![needed()];
    assert!(refused(&repeating(row, vec![])).contains("leaves out what holds it"));
}

#[test]
fn no_repeat_stands_inside_another() {
    let inner = repeat_tag("posts", None, None, 5);
    let outer = el(Tag::Repeat { collection: "posts".into(), filter: None, order: None, limit: Some(5), group: None, empty: None }, "Outer")
        .with_children(vec![inner]);
    let why = refused(&repeating(outer, vec![]));
    assert!(why.contains("inside another repeat"), "{why}");
}

// ---- grouping by month (#206e) ------------------------------------------------------------------------------------------------

/// The repeating site, with `posts` also holding a required date `day`, a date and time `at`, and a date `maybe` that isn't required.
fn grouped(group: (&str, u8), order: Option<(&str, bool)>) -> Site {
    let mut row = repeat_tag("posts", None, order, 20);
    if let Tag::Repeat { group: g, .. } = &mut row.tag {
        *g = Some(RepeatGroup { field: group.0.into(), by: GroupBy::Month, level: group.1 });
    }
    let mut site = repeating(row, vec![]);
    let fields = &mut site.backend.collections[0].fields;
    fields.push(Field::new("day", FieldKind::Date).required());
    fields.push(Field::new("at", FieldKind::DateTime).required());
    fields.push(Field::new("maybe", FieldKind::Date));
    site
}

#[test]
fn a_repeat_is_grouped_by_the_month_of_a_required_date_and_ordered_by_it_if_at_all() {
    backend_ok(&grouped(("day", 2), None)).expect("a date");
    backend_ok(&grouped(("at", 6), Some(("at", true)))).expect("a date and time, latest first");
    let why = refused(&grouped(("title", 2), None));
    assert!(why.contains("month of \"title\"") && why.contains("a date or a date and time"), "{why}");
    let why = refused(&grouped(("when", 2), None));
    assert!(why.contains("\"when\"") && why.contains("isn't a field"), "{why}");
    let why = refused(&grouped(("maybe", 2), None));
    assert!(why.contains("isn't required") && why.contains("no month"), "{why}");
    let why = refused(&grouped(("day", 2), Some(("title", false))));
    assert!(why.contains("ordered by \"title\"") && why.contains("the field it groups by"), "{why}");
    for level in [0, 1, 7] {
        let why = refused(&grouped(("day", level), None));
        assert!(why.contains("level 2 to 6") && why.contains(&level.to_string()), "{why}");
    }
}

#[test]
fn a_site_time_zone_is_shaped_like_an_iana_name() {
    for good in ["UTC", "America/New_York", "America/Argentina/Buenos_Aires", "Etc/GMT+5", "Etc/GMT-14", "Europe/Paris"] {
        assert!(webcraft_model::time_zone_ok(good), "{good}");
        let mut site = grouped(("at", 2), None);
        site.time_zone = Some(good.into());
        backend_ok(&site).expect(good);
    }
    let long = "A".repeat(65);
    for bad in ["", "/", "America/", "/UTC", "America//New_York", "../etc/passwd", "UTC ", "Europe/Paris\n", "+05:00", "1UTC", long.as_str()] {
        assert!(!webcraft_model::time_zone_ok(bad), "{bad:?}");
        let mut site = grouped(("at", 2), None);
        site.time_zone = Some(bad.into());
        let why = refused(&site);
        assert!(why.contains("time zone") && why.contains("IANA"), "{why}");
    }
}

#[test]
fn a_group_and_a_time_zone_are_left_out_of_the_file_when_unset_and_kept_when_set() {
    let plain = repeating(repeat_tag("posts", None, None, 5), vec![]);
    let json = to_json(&plain).expect("writes");
    assert!(!json.contains("\"group\"") && !json.contains("timeZone"), "{json}");
    let mut site = grouped(("day", 2), None);
    site.time_zone = Some("Europe/Paris".into());
    let json = to_json(&site).expect("writes");
    assert!(json.contains("\"group\"") && json.contains("\"by\": \"month\"") && !json.contains("\"level\""), "level 2 is left out: {json}");
    assert!(json.contains("\"timeZone\": \"Europe/Paris\""), "{json}");
    assert_eq!(from_json(&json).expect("reads"), site);
    let deeper = grouped(("day", 4), None);
    let json = to_json(&deeper).expect("writes");
    assert!(json.contains("\"level\": 4"), "{json}");
    assert_eq!(from_json(&json).expect("reads"), deeper);
}

// ---- the month grid (#206f) -------------------------------------------------------------------------------------------------

/// The grouped site, with an item page for `posts` and `grid` on its index page beside the repeat.
fn with_grid(grid: Element) -> Site {
    let mut site = grouped(("day", 2), None);
    site.pages[0].body[0].children.push(grid);
    let mut item = page("post", Access::Anyone, main_of(vec![el(Tag::P, "").with_children(vec![hole("title")])]));
    item.item = Some("posts".into());
    site.pages.push(item);
    site
}

fn grid(field: &str, title: &str) -> Element {
    el(Tag::MonthGrid { collection: "posts".into(), field: field.into(), title: title.into() }, "Calendar")
}

#[test]
fn a_month_grid_shows_a_required_date_of_a_collection_an_item_page_shows() {
    backend_ok(&with_grid(grid("day", "title"))).expect("a date");
    backend_ok(&with_grid(grid("at", "id"))).expect("a date and time, links named by id");
    assert!(page_has_data(&with_grid(grid("day", "title")).pages[0]));
    let why = refused(&with_grid(grid("title", "title")));
    assert!(why.contains("days of \"title\"") && why.contains("a date or a date and time"), "{why}");
    let why = refused(&with_grid(grid("maybe", "title")));
    assert!(why.contains("isn't required") && why.contains("no day"), "{why}");
    let why = refused(&with_grid(grid("day", "colour")));
    assert!(why.contains("names its links by \"colour\""), "{why}");
    let mut no_item = with_grid(grid("day", "title"));
    no_item.pages.pop();
    let why = refused(&no_item);
    assert!(why.contains("item page") && why.contains("\"posts\""), "{why}");
    let mut two = with_grid(grid("day", "title"));
    two.pages[0].body[0].children.push(grid("day", "title"));
    assert!(refused(&two).contains("two month grids"));
    let inside = repeat("posts", vec![grid("day", "title")]);
    let mut in_repeat = with_grid(el(Tag::Div, "Box"));
    in_repeat.pages[0].body[0].children.push(inside);
    assert!(refused(&in_repeat).contains("inside a repeat"));
    let mut ghosts = with_grid(el(Tag::MonthGrid { collection: "ghosts".into(), field: "day".into(), title: "title".into() }, "Calendar"));
    assert!(refused(&ghosts).contains("\"ghosts\""));
    ghosts.pages[0].body[0].children.pop();
    backend_ok(&ghosts).expect("without it");
}

#[test]
fn a_month_grid_holds_nothing_and_never_stands_in_a_link() {
    let mut site = with_grid(grid("day", "title"));
    content_ok(&site).expect("it stands where a div may");
    let link = el(Tag::A { href: Href::Page("post".into()) }, "Link").with_children(vec![grid("day", "title")]);
    site.pages[0].body[0].children.push(link);
    let why = content_ok(&site).expect_err("refused").to_string();
    assert!(why.contains("links of its own"), "{why}");
    assert!(!webcraft_model::may_have_text(&Tag::MonthGrid { collection: "posts".into(), field: "day".into(), title: "title".into() }));
}

// ---- who may see it ---------------------------------------------------------------------------------------------------------

#[test]
fn a_page_shows_a_collection_only_if_it_is_shown_to_someone_and_the_page_is_at_least_as_strict() {
    use Access::{Anyone, SignedIn};
    let role = |n: &str| Access::Role { name: n.into() };
    // (collection shown to, page is for, allowed)
    let table = [
        (Anyone, Anyone, true),
        (Anyone, SignedIn, true),
        (Anyone, role("editor"), true),
        (SignedIn, Anyone, false),
        (SignedIn, SignedIn, true),
        (SignedIn, role("editor"), true),
        (role("editor"), Anyone, false),
        (role("editor"), SignedIn, false),
        (role("editor"), role("editor"), true),
        (role("editor"), role("writer"), false),
    ];
    for (shown_to, page_for, allowed) in table {
        let site = site_with(Some(shown_to.clone()), list_page(page_for.clone()));
        let result = backend_ok(&site);
        assert_eq!(result.is_ok(), allowed, "{shown_to:?} / {page_for:?}: {result:?}");
        if !allowed {
            let why = result.expect_err("refused").to_string();
            assert!(why.contains("at least as strict") && why.contains("\"posts\"") && why.contains("page \"index\""), "{why}");
        }
    }
    // The sentence names both.
    let why = refused(&site_with(Some(role("editor")), list_page(Anyone)));
    assert!(why.contains("for anyone") && why.contains("people with the role \"editor\""), "{why}");
    // A collection nobody shows can't be shown by a repeat, or by an item page, whoever the page is for.
    for access in [Anyone, SignedIn, role("editor")] {
        let why = refused(&site_with(None, list_page(access.clone())));
        assert!(why.contains("isn't shown to anyone") && why.contains("\"posts\""), "{why}");
        let mut item = page("post", access, main_of(vec![el(Tag::P, "").with_children(vec![hole("title")])]));
        item.item = Some("posts".into());
        assert!(refused(&site_with(None, item)).contains("isn't shown to anyone"));
    }
    // An item page is judged as a repeat is.
    let mut item = page("post", Anyone, main_of(vec![el(Tag::P, "").with_children(vec![hole("title")])]));
    item.item = Some("posts".into());
    backend_ok(&site_with(Some(Anyone), item.clone())).expect("a public collection on a public item page");
    assert!(refused(&site_with(Some(SignedIn), item)).contains("at least as strict"));
}

/// A collection shown to the people its rows name: `posts` with a `writer` and a `reader`, and a role that sees every row.
#[test]
fn rows_for_the_people_they_name_are_shown_to_nobody_else() {
    let named = |fields: &[&str], role: Option<&str>| Access::Named {
        fields: fields.iter().map(|f| (*f).to_owned()).collect(),
        role: role.map(str::to_owned),
    };
    let role = |n: &str| Access::Role { name: n.into() };
    let site = |page: Page| {
        let mut site = site_with(Some(named(&["writer", "reader"], Some("editor"))), page);
        site.backend.collections[0].fields.extend(["writer", "reader", "other"].map(|f| Field::new(f, FieldKind::Person)));
        site
    };
    let asks = |field: &str| RepeatFilter { field: field.into(), by: FilterBy::Value("person.id".into()), and: None };
    let list = |access: Access, filter: Option<RepeatFilter>| {
        let mut page = list_page(access);
        let Tag::Repeat { filter: f, .. } = &mut page.body[0].children[0].tag else { panic!("a repeat") };
        *f = filter;
        page
    };
    let open = RepeatFilter { field: "title".into(), by: FilterBy::Is(Literal::Text("Open".into())), and: Some(Box::new(asks("reader"))) };
    for good in [list(Access::SignedIn, Some(asks("writer"))), list(Access::SignedIn, Some(open)), list(role("editor"), None)] {
        backend_ok(&site(good)).expect("theirs, or the role's");
    }
    for bad in [list(Access::SignedIn, None), list(Access::SignedIn, Some(asks("other"))), list(role("writer"), None)] {
        let why = refused(&site(bad));
        assert!(why.contains("the people each row names in writer and reader"), "{why}");
    }
    assert!(refused(&site(list(Access::Anyone, None))).contains("at least as strict"));
    // One row is judged when it is asked for; a count of them is judged as a list is.
    let mut item = page("post", Access::SignedIn, main_of(vec![el(Tag::P, "").with_children(vec![hole("title")])]));
    item.item = Some("posts".into());
    let good = site(item);
    backend_ok(&good).expect("an item page");
    assert_eq!(from_json(&to_json(&good).expect("writes")).expect("reads"), good);
    let count = el(Tag::Total { collection: "posts".into(), filter: None, sum: None }, "");
    let all = page("index", Access::SignedIn, main_of(vec![el(Tag::P, "").with_children(vec![count])]));
    assert!(refused(&site(all)).contains("the people each row names"));

    // It names fields that hold a person, a role the site has, and only a collection has it.
    for fields in [&[][..], &["title"], &["writer", "gone"]] {
        let mut site = site(page("index", Access::Anyone, main_of(vec![])));
        site.backend.collections[0].shown_to = Some(named(fields, None));
        assert!(refused(&site).contains("which of its fields hold a person"), "{fields:?}");
    }
    let mut ghost = site(page("index", Access::Anyone, main_of(vec![])));
    ghost.backend.collections[0].shown_to = Some(named(&["writer"], Some("ghost")));
    assert!(refused(&ghost).contains("\"ghost\""));
    assert!(refused(&site(page("index", named(&["writer"], None), main_of(vec![])))).contains("only a collection has rows"));

    let row = |f: &str| (f == "writer").then_some("w1");
    let judge = |to: &Access, id: &str, roles: &[&str]| to.row_is_for(id, &roles.iter().map(|r| (*r).to_owned()).collect::<Vec<_>>(), row);
    let to = named(&["writer", "reader"], Some("editor"));
    assert!(judge(&to, "w1", &[]) && judge(&to, "x", &["editor"]) && !judge(&to, "x", &["writer"]) && !judge(&to, "", &[]));
    assert!(judge(&Access::SignedIn, "x", &[]), "any other is the page's to judge");
}

/// A hole with `when` stands beside what is there only for some rows, or for one person.
#[test]
fn what_stands_beside_a_condition_is_judged_with_it() {
    let site = |access: Access, name: &str, by: FilterBy| {
        let when = el(Tag::Hole { name: name.into(), needed: false, when: Some(by) }, "");
        let mut item = page("post", access, main_of(vec![el(Tag::Section, "").with_children(vec![when, el(Tag::P, "").with_text("Yours")])]));
        item.item = Some("posts".into());
        let mut site = site_with(Some(Access::Anyone), item);
        site.backend.collections[0].fields.push(Field::new("writer", FieldKind::Person));
        site
    };
    let text = |t: &str| Literal::Text(t.into());
    let asking = || FilterBy::Value("person.id".into());
    for (access, name, by) in [
        (Access::Anyone, "title", FilterBy::Is(text("Paid"))),
        (Access::Anyone, "title", FilterBy::IsNot(text(""))),
        (Access::SignedIn, "writer", asking()),
    ] {
        let good = site(access, name, by);
        backend_ok(&good).expect("a condition it can meet");
        content_ok(&good).expect("a section holds it");
        assert_eq!(file_version(&good), 3, "an older build would show it to everyone");
        assert_eq!(from_json(&to_json(&good).expect("writes")).expect("reads"), good);
    }
    for (access, name, by, says) in [
        (Access::Anyone, "title", FilterBy::Is(Literal::Bool(true)), "a value it can't have"),
        (Access::Anyone, "writer", asking(), "the page is for anyone"),
        (Access::SignedIn, "title", asking(), "not a person"),
        (Access::SignedIn, "title", FilterBy::Value("path".into()), "one of is, isNot"),
        (Access::Anyone, "title", FilterBy::BeforeDay(1), "one of is, isNot"),
        (Access::Anyone, "gone", FilterBy::Is(text("x")), "gone"),
    ] {
        let why = refused(&site(access, name, by));
        assert!(why.contains(says), "{why}");
    }
}

#[test]
fn shown_to_names_a_role_the_site_has_and_needs_a_way_to_sign_in() {
    let mut site = site_with(Some(Access::Role { name: "ghost".into() }), page("index", Access::Anyone, main_of(vec![])));
    let why = refused(&site);
    assert!(why.contains("\"ghost\"") && why.contains("collection posts"), "{why}");
    site.backend.collections[0].shown_to = Some(Access::Role { name: "editor".into() });
    backend_ok(&site).expect("a role the site has");
    site.backend.auth.clear();
    let why = refused(&site);
    assert!(why.contains("no way to sign in"), "{why}");
    site.backend.collections[0].shown_to = Some(Access::Anyone);
    backend_ok(&site).expect("anyone needs no sign-in");
}

// ---- item pages -------------------------------------------------------------------------------------------------------------

#[test]
fn an_item_page_names_a_collection_that_exists_and_has_no_inputs() {
    let mut item = page("post", Access::Anyone, main_of(vec![el(Tag::P, "").with_children(vec![hole("title")])]));
    item.item = Some("ghosts".into());
    let why = refused(&site_with(Some(Access::Anyone), item.clone()));
    assert!(why.contains("\"ghosts\"") && why.contains("doesn't have"), "{why}");
    item.item = Some("posts".into());
    item.inputs = vec![Field::new("x", text(10))];
    let why = refused(&site_with(Some(Access::Anyone), item));
    assert!(why.contains("no inputs"), "{why}");
}

// ---- page inputs and a flow's answer ----------------------------------------------------------------------------------------

#[test]
fn a_page_has_at_most_sixteen_inputs_judged_as_fields_are() {
    let many = |n: usize| {
        let mut p = page("thanks", Access::Anyone, main_of(vec![]));
        p.inputs = (0..n).map(|i| Field::new(format!("v{i}"), text(10))).collect();
        site_with(None, p)
    };
    backend_ok(&many(16)).expect("sixteen");
    assert!(refused(&many(17)).contains("at most 16 inputs"));
    let mut twice = page("thanks", Access::Anyone, main_of(vec![]));
    twice.inputs = vec![Field::new("a", text(10)), Field::new("a", text(10))];
    assert!(refused(&site_with(None, twice)).contains("there twice"));
    let mut id = page("thanks", Access::Anyone, main_of(vec![]));
    id.inputs = vec![Field::new("id", text(10))];
    assert!(refused(&site_with(None, id)).contains("can't be called id"));
    let mut dangling = page("thanks", Access::Anyone, main_of(vec![]));
    dangling.inputs = vec![Field::new("who", FieldKind::Ref { collection: "ghosts".into() })];
    assert!(refused(&site_with(None, dangling)).contains("no collection \"ghosts\""));
}

/// The blog with its answer's values changed.
fn answering(values: Vec<(&str, Input)>) -> Site {
    let mut site = blog();
    if let Some(node) = site.backend.flows[0].nodes.iter_mut().find(|n| n.id == "thanks") {
        node.kind = NodeKind::Respond {
            response: Response::Page { page: "thanks".into(), values: values.into_iter().map(|(k, v)| (k.to_owned(), v)).collect() },
        };
    }
    site
}

#[test]
fn a_respond_gives_exactly_the_inputs_of_its_page() {
    backend_ok(&answering(vec![("order", Input::wire("store", "id"))])).expect("the example");
    let why = refused(&answering(vec![]));
    assert!(why.contains("needs the input \"order\"") && why.contains("doesn't give it"), "{why}");
    let why = refused(&answering(vec![("order", Input::wire("store", "id")), ("extra", Input::Literal(webcraft_model::Literal::Text("x".into())))]));
    assert!(why.contains("no input \"extra\""), "{why}");
    // Wiring is checked as any node's is: the input's kind must be one the wire can fill.
    let why = refused(&answering(vec![("order", Input::wire("trigger", "item"))]));
    assert!(why.contains("\"order\""), "{why}");
    let why = refused(&answering(vec![("order", Input::wire("ghost", "id"))]));
    assert!(why.contains("isn't one of the flow's nodes"), "{why}");
    // An input that is not required may be left out.
    let mut site = blog();
    site.pages[3].inputs = vec![Field::new("order", FieldKind::Ref { collection: "orders".into() })];
    if let Some(node) = site.backend.flows[0].nodes.iter_mut().find(|n| n.id == "thanks") {
        node.kind = NodeKind::Respond { response: Response::Page { page: "thanks".into(), values: Default::default() } };
    }
    backend_ok(&site).expect("an optional input may be left out");
}

#[test]
fn a_respond_takes_its_values_in_values_and_its_sockets_are_the_pages_inputs() {
    let site = blog();
    let flow = &site.backend.flows[0];
    let thanks = flow.node("thanks").expect("the node");
    let sockets = inputs_of(&thanks.kind, &site).expect("sockets");
    assert_eq!(sockets.len(), 1);
    assert_eq!(sockets[0].name, "order");
    assert!(sockets[0].required);
    // Wires written the old way, as `inputs`, are refused for a page answer: there is one place for them.
    let mut doubled = blog();
    if let Some(node) = doubled.backend.flows[0].nodes.iter_mut().find(|n| n.id == "thanks") {
        node.inputs.insert("order".into(), Input::wire("store", "id"));
    }
    assert!(refused(&doubled).contains("in its values"));
    // A page that doesn't exist has no sockets, and the node's own check says so.
    let mut ghost = blog();
    if let Some(node) = ghost.backend.flows[0].nodes.iter_mut().find(|n| n.id == "thanks") {
        node.kind = NodeKind::Respond { response: Response::Page { page: "ghost".into(), values: Default::default() } };
    }
    assert!(refused(&ghost).contains("doesn't have"));
}

#[test]
fn a_flow_answers_with_an_item_page_by_giving_it_a_row_of_its_collection() {
    // The order's flow stores the order, and answers with the page of the row it stored.
    let answer = |values: Vec<(&str, Input)>| {
        let mut site = answering(values);
        site.backend.collections[2].shown_to = Some(Access::Anyone);
        site.pages[3].inputs = Vec::new();
        site.pages[3].body = main_of(vec![el(Tag::P, "").with_children(vec![hole("item")])]);
        site.pages[3].item = Some("orders".into());
        site
    };
    backend_ok(&answer(vec![("id", Input::wire("store", "id"))])).expect("a row it stored");
    let why = refused(&answer(vec![]));
    assert!(why.contains("shows one row") && why.contains("\"id\""), "{why}");
    let why = refused(&answer(vec![("id", Input::wire("trigger", "item"))]));
    assert!(why.contains("a reference to orders"), "text from a request is no row: {why}");
    let why = refused(&answer(vec![("id", Input::wire("store", "id")), ("item", Input::wire("trigger", "item"))]));
    assert!(why.contains("no input \"item\""), "{why}");
}

// ---- where the elements may stand ------------------------------------------------------------------------------------------

fn content_of(body: Vec<Element>) -> Result<(), String> {
    content_ok(&base(Backend::default(), vec![page("index", Access::Anyone, body)])).map_err(|e| e.to_string())
}

#[test]
fn a_hole_stands_where_text_does_and_holds_nothing_and_a_repeat_stands_where_a_div_does() {
    // Holes: in a paragraph, a heading, a button, a link, a label of a form, a plain box.
    for parent in [Tag::P, Tag::Heading(2), Tag::Button, Tag::Div, Tag::Blockquote, Tag::Li] {
        let list = matches!(parent, Tag::Li);
        let inside = el(parent, "Parent").with_children(vec![hole("x")]);
        let body = if list { vec![el(Tag::Ul, "").with_children(vec![inside])] } else { vec![inside] };
        content_of(body).unwrap_or_else(|e| panic!("{e}"));
    }
    content_of(vec![
        el(Tag::P, "").with_children(vec![el(Tag::A { href: Href::Url("https://example.org".into()) }, "").with_children(vec![hole("x")])]),
    ])
    .expect("in a link in a paragraph");
    // Not where text may not be: a list, a table row, a select.
    let select = el(Tag::Select { name: "s".into(), id: None, required: false, from: None, rows: None }, "Parent").with_children(vec![hole("x")]);
    let bodies = [
        vec![el(Tag::Ul, "Parent").with_children(vec![hole("x")])],
        vec![el(Tag::Table, "T").with_children(vec![el(Tag::Tr, "Parent").with_children(vec![hole("x")])])],
        vec![el(Tag::Form { action: String::new(), flow: None }, "").with_children(vec![select])],
    ];
    for body in bodies {
        let why = content_of(body).expect_err("refused");
        assert!(why.contains("hole"), "{why}");
    }
    // A hole holds nothing, not text and not children.
    let why = content_of(vec![el(Tag::P, "").with_children(vec![hole("x").with_text("words")])]).expect_err("refused");
    assert!(why.contains("can't have text of its own"), "{why}");
    let why = content_of(vec![el(Tag::P, "").with_children(vec![hole("x").with_children(vec![el(Tag::P, "inner")])])]).expect_err("refused");
    assert!(why.contains("holds nothing"), "{why}");
    // A repeat holds what a div holds and stands where a div does.
    content_of(vec![
        el(Tag::Section, "").with_children(vec![repeat("posts", vec![el(Tag::Article, "").with_children(vec![el(Tag::P, "").with_text("x")])])]),
    ])
    .expect("in a section");
    let why = content_of(vec![el(Tag::P, "").with_children(vec![repeat("posts", vec![])])]).expect_err("refused");
    assert!(why.contains("a repeat") && why.contains("paragraph"), "{why}");
    let why = content_of(vec![el(Tag::Ul, "").with_children(vec![repeat("posts", vec![])])]).expect_err("refused");
    assert!(why.contains("a repeat"), "{why}");
    // What a div refuses, a repeat refuses: a list item outside a list.
    let why = content_of(vec![repeat("posts", vec![el(Tag::Li, "")])]).expect_err("refused");
    assert!(why.contains("list item"), "{why}");
}

// ---- the helpers ------------------------------------------------------------------------------------------------------------

#[test]
fn a_page_shows_data_when_it_has_a_hole_a_repeat_or_an_item_and_not_for_inputs_alone() {
    let site = blog();
    let shows: Vec<bool> = site.pages.iter().map(page_has_data).collect();
    assert_eq!(shows, [true, true, true, true]);
    let mut plain = page("about", Access::Anyone, main_of(vec![el(Tag::P, "").with_text("About")]));
    assert!(!page_has_data(&plain));
    plain.inputs = vec![Field::new("a", text(10))];
    assert!(!page_has_data(&plain), "inputs alone show nothing");
    plain.item = Some("posts".into());
    assert!(page_has_data(&plain));
}

#[test]
fn a_title_takes_values_of_the_page_and_reads_well_without_them() {
    let title = |words: &str, item: Option<&str>, values: &[(&str, &str)]| {
        let mut site = blog();
        site.name = "The site".into();
        site.pages[0].title = words.into();
        site.pages[0].item = item.map(str::to_owned);
        site.pages[0].inputs = vec![Field::new("who", text(80))];
        page_title(&site, &site.pages[0], |name| values.iter().find(|(n, _)| *n == name).map(|(_, v)| (*v).to_owned()))
    };
    let orders = Some("orders");
    assert_eq!(title("{item}: Orders", orders, &[("item", "Two\n teapots")]), "Two teapots: Orders", "on one line");
    assert_eq!(title("Hello {who}", None, &[("who", "Ada")]), "Hello Ada");
    // Without a value, nothing is left hanging, and there is always a title.
    assert_eq!(title("{item}: Orders", orders, &[]), "Orders");
    assert_eq!(title("Orders | {item}", orders, &[]), "Orders");
    assert_eq!((title("{item}", orders, &[]), title("", None, &[])), ("The site".to_owned(), "The site".to_owned()));
    // A value is only ever a value: braces in it name nothing.
    assert_eq!(title("{who}", None, &[("who", "{item} {who}")]), "{item} {who}");
    // What names no value of this page stays as it was written, spaces and all.
    for plain in ["{item}: Orders", "Sets {a, b}  - ", "{ who }", "{}", "{who"] {
        assert_eq!(title(plain, None, &[("who", "Ada"), ("item", "Teapot")]), plain);
    }
}
