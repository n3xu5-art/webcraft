//! The entries of the catalogue (`catalogue/<id>/`): an element entry for each tag export writes as an element,
//! code islands left out, and the widgets of WC-17b. The entries' files other than `rating.json` are written from the table below, so
//! they are one way and in one place; a test fails when a committed file differs from what the table writes
//! (`WEBCRAFT_BLESS=1 cargo test -p webcraft-rate --test catalogue` writes them; read the diff).

use std::path::PathBuf;

use webcraft_model::file::to_json;
use webcraft_model::{Alt, Direction, Element, Href, InputKind, Layout, Page, Scope, ServedPart, Site, Stack, Tag, Theme, VideoHost, VideoLoad};
use webcraft_rate::catalogue::{self, Entry, Evidence, Kind, Origin, Protection, Store, catalogue_dir, element_id};

const CARD_PHOTO: &str = "photo.svg";

fn el(tag: Tag, name: &str) -> Element {
    Element::new(tag, name)
}

fn text(tag: Tag, name: &str, text: &str) -> Element {
    Element::new(tag, name).with_text(text)
}

fn site_with(body: Vec<Element>) -> Site {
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
        name: "Catalogue fragment".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Catalogue fragment".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: Theme::default(),
    }
}

fn link() -> Element {
    text(Tag::A { href: Href::Page("index".into()) }, "Start page link", "Back to the start page")
}

fn picture() -> Element {
    el(Tag::Img { src: "photo.svg".into(), alt: Alt::Text("A blue square with a yellow disc".into()) }, "Picture")
}

fn table() -> Element {
    let row = |cells: Vec<Element>| el(Tag::Tr, "Row").with_children(cells);
    el(Tag::Table, "Opening times").with_children(vec![
        text(Tag::Caption, "Caption", "Opening times"),
        el(Tag::Thead, "Head").with_children(vec![row(vec![
            text(Tag::Th { scope: Scope::Col }, "Day heading", "Day"),
            text(Tag::Th { scope: Scope::Col }, "Hours heading", "Hours"),
        ])]),
        el(Tag::Tbody, "Body").with_children(vec![row(vec![text(Tag::Td, "Day", "Monday"), text(Tag::Td, "Hours", "9 to 5")])]),
    ])
}

fn figure() -> Element {
    el(Tag::Figure, "Figure").with_children(vec![picture(), text(Tag::Figcaption, "Caption", "A blue square with a yellow disc")])
}

/// A field of a form, as the entries place it: named by a label that wraps it.
fn input(kind: InputKind, name: &str) -> Tag {
    Tag::Input { kind, name: name.into(), id: None, required: false, placeholder: None, value: None, min: None, max: None, from: None }
}

/// A field the reader must fill in.
fn required_input(kind: InputKind, name: &str) -> Tag {
    Tag::Input { kind, name: name.into(), id: None, required: true, placeholder: None, value: None, min: None, max: None, from: None }
}

fn labelled(words: &str, control: Element) -> Element {
    el(Tag::Label { control: None }, &format!("{words} label")).with_text(words).with_children(vec![control])
}

/// A form that can be filled in and sent: a labelled field and its button, and an action to post to.
fn form_of(fields: Vec<Element>) -> Element {
    let mut kids = fields;
    kids.push(text(Tag::Submit, "Send button", "Send"));
    column(el(Tag::Form { action: "/contact".into(), flow: None }, "Form")).with_children(kids)
}

/// The fields of a form stand one above the next, as a designer lays one out.
fn column(el: Element) -> Element {
    el.with_layout(Layout::Stack(Stack { direction: Direction::Column, gap: 12.0, ..Stack::default() }))
}

fn choice_list() -> Element {
    let choices = [("tea", "Tea"), ("cake", "Cake")]
        .map(|(value, words)| text(Tag::SelectOption { value: value.into() }, &format!("{words} choice"), words))
        .to_vec();
    el(Tag::Select { name: "order".into(), id: None, required: false, from: None, rows: None }, "Order").with_children(choices)
}

/// A script for a form: Tab to the first field and read what it is called.
fn drive_field(name: &str, role: &str) -> Vec<String> {
    steps(&["press Tab", &format!("expect focus \"{name}\""), &format!("expect role {role}"), &format!("expect name \"{name}\"")])
}

/// An events calendar: a section with its heading, the month grid of the sample `events`, and the same events listed by month.
fn events_calendar() -> Element {
    let hole = |name: &str| el(Tag::Hole { name: name.into(), needed: false, when: None }, "");
    let event = el(Tag::Article, "Event").with_children(vec![
        el(Tag::Heading(4), "Event title").with_children(vec![hole("title")]),
        el(Tag::P, "Event start").with_children(vec![hole("start")]),
        el(Tag::P, "Event place").with_children(vec![hole("place")]),
    ]);
    let group = webcraft_model::RepeatGroup { field: "start".into(), by: webcraft_model::GroupBy::Month, level: 3 };
    let list = el(
        Tag::Repeat { collection: "events".into(), filter: None, order: None, limit: Some(20), group: Some(group), empty: None },
        "Events by month",
    )
    .with_children(vec![event]);
    let grid = el(Tag::MonthGrid { collection: "events".into(), field: "start".into(), title: "title".into() }, "Calendar");
    el(Tag::Section, "Events").with_children(vec![text(Tag::Heading(2), "Events heading", "Events"), grid, list])
}

/// What an entry is, as the table says it: its fragment, what it follows and how it is driven.
struct Row {
    kind: Kind,
    id: &'static str,
    name: &'static str,
    pattern: Option<&'static str>,
    fragment: Vec<Element>,
    /// Steps before the common ones: how it is operated and what that must show.
    drive: Vec<String>,
    stores: Vec<Store>,
    /// A third-party feature: who provides it and what it sends and needs.
    party: Option<Party>,
    protection: Option<Protection>,
}

/// What a third-party entry says about its provider.
struct Party {
    provider: &'static str,
    origins: Vec<Origin>,
    csp: Vec<String>,
    terms: &'static str,
}

fn steps(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|s| (*s).to_owned()).collect()
}

fn quiet(id: &'static str, name: &'static str, pattern: Option<&'static str>, fragment: Vec<Element>) -> Row {
    Row { kind: Kind::Element, id, name, pattern, fragment, drive: Vec::new(), stores: Vec::new(), party: None, protection: None }
}

/// A widget: a composition Insert places (WC-17b).
fn widget(id: &'static str, name: &'static str, pattern: Option<&'static str>, fragment: Vec<Element>, drive: Vec<String>) -> Row {
    Row { kind: Kind::Widget, id, name, pattern, fragment, drive, stores: Vec::new(), party: None, protection: None }
}

/// The day the parts that `serve` draws were last read by someone who hadn't written them.
const REVIEWED: &str = "2026-12-30";

/// A part that `serve` draws (WC-36): what it is called, how it is driven, what it protects and what it doesn't, and the tests behind that.
fn served(part: ServedPart, name: &'static str, pattern: &'static str, drive: &[&str], protects: [&str; 2], tests: &[&str]) -> Row {
    let [protects, does_not_protect] = protects.map(str::to_owned);
    let evidence = Evidence { tests: tests.iter().map(|t| (*t).to_owned()).collect(), reviewed: REVIEWED.to_owned() };
    let row = widget(part.id(), name, Some(pattern), vec![el(Tag::Served { part }, name)], steps(drive));
    Row { protection: Some(Protection { protects, does_not_protect, evidence }), ..row }
}

/// The fixed public video the third-party entries are rated on: one on YouTube's own channel. The fixture's title is
/// the designer's words, not the video's own.
const TEST_VIDEO: &str = "YbJOTdZBX1g";

/// What the player's origin receives, as the entries say it. The run lists every origin it sees; this is what each is sent.
const RECEIVES: &str = "The reader's IP address and the browser's own request headers (its identity and language), and the address of this page up to its first slash (the origin), since the player is asked for with a strict-origin-when-cross-origin referrer policy. The player may also set cookies for its own domain.";

fn party(origins: Vec<Origin>) -> Party {
    Party {
        provider: "YouTube",
        origins,
        csp: vec!["frame-src https://www.youtube-nocookie.com".to_owned()],
        terms: "https://www.youtube.com/t/terms",
    }
}

/// A third-party feature: what Insert places once the designer has confirmed, and how it is driven.
fn third_party(id: &'static str, name: &'static str, load: VideoLoad, drive: Vec<String>, origins: Vec<Origin>) -> Row {
    let poster = (load == VideoLoad::PosterFirst).then(|| "poster.png".to_owned());
    let video = el(
        Tag::Video { host: VideoHost::YouTube, id: TEST_VIDEO.into(), title: "A test video from YouTube's own channel".into(), poster, load },
        "Video",
    );
    Row {
        kind: Kind::ThirdParty,
        id,
        name,
        pattern: None,
        fragment: vec![video],
        drive,
        stores: Vec::new(),
        party: Some(party(origins)),
        protection: None,
    }
}

/// A disclosure: a details with its summary and the words it shows when open.
fn disclosure(question: &str, answer: &str) -> Element {
    el(Tag::Details, "Question").with_children(vec![text(Tag::Summary, "Question", question), text(Tag::P, "Answer", answer)])
}

/// The script for the first disclosure of a fragment: Tab to its summary, open it and close it by keyboard, and read
/// `expanded` in the tree each time.
fn drive_disclosure(first: &str) -> Vec<String> {
    steps(&[
        "press Tab",
        &format!("expect focus \"{first}\""),
        "expect state expanded false",
        "press Enter",
        "expect state expanded true",
        "press Enter",
        "expect state expanded false",
    ])
}

/// A script for something with a link in it: Tab to it, read what it is.
fn drive_link() -> Vec<String> {
    steps(&["press Tab", "expect focus \"Back to the start page\"", "expect role link", "expect name \"Back to the start page\""])
}

fn rows() -> Vec<Row> {
    let para = |t: &str| text(Tag::P, "Text", t);
    let list = |tag: Tag, name: &str| el(tag, name).with_children(vec![text(Tag::Li, "Item", "One"), text(Tag::Li, "Item", "Two")]);
    vec![
        quiet("header", "Page header", Some("landmark"), vec![el(Tag::Header, "Header").with_children(vec![para("A page header")])]),
        Row {
            drive: drive_link(),
            ..quiet(
                "nav",
                "Navigation",
                Some("landmark"),
                vec![
                    el(Tag::Nav, "Navigation")
                        .with_children(vec![el(Tag::Ul, "Links").with_children(vec![el(Tag::Li, "Item").with_children(vec![link()])])]),
                ],
            )
        },
        quiet("main", "Main content", Some("landmark"), vec![el(Tag::Main, "Main").with_children(vec![para("The main content of the page.")])]),
        quiet(
            "section",
            "Section",
            Some("landmark"),
            vec![el(Tag::Section, "Section").with_children(vec![text(Tag::Heading(2), "Heading", "A section"), para("What the section says.")])],
        ),
        quiet(
            "article",
            "Article",
            Some("landmark"),
            vec![el(Tag::Article, "Article").with_children(vec![text(Tag::Heading(2), "Heading", "An article"), para("What the article says.")])],
        ),
        quiet("aside", "Aside", Some("landmark"), vec![el(Tag::Aside, "Aside").with_children(vec![para("Something beside the main content.")])]),
        quiet("footer", "Page footer", Some("landmark"), vec![el(Tag::Footer, "Footer").with_children(vec![para("A page footer")])]),
        quiet("div", "Box", None, vec![el(Tag::Div, "Box").with_children(vec![para("Something in a box.")])]),
        quiet("heading", "Heading", Some("heading"), vec![text(Tag::Heading(2), "Heading", "A heading")]),
        quiet("paragraph", "Paragraph", Some("paragraph"), vec![para("A paragraph of text.")]),
        quiet("unordered-list", "Bulleted list", Some("list"), vec![list(Tag::Ul, "List")]),
        quiet("ordered-list", "Numbered list", Some("list"), vec![list(Tag::Ol, "List")]),
        quiet("list-item", "List item", Some("listitem"), vec![el(Tag::Ul, "List").with_children(vec![text(Tag::Li, "Item", "An item")])]),
        Row { drive: drive_link(), ..quiet("link", "Link", Some("link"), vec![link()]) },
        Row {
            drive: steps(&[
                "press Tab",
                "expect focus \"Save changes\"",
                "expect role button",
                "expect name \"Save changes\"",
                "press Enter",
                "expect name \"Save changes\"",
            ]),
            ..quiet("button", "Button", Some("button"), vec![text(Tag::Button, "Button", "Save changes")])
        },
        Row {
            drive: steps(&[
                "press Tab",
                "expect focus \"Switch to dark mode\"",
                "expect role button",
                "expect name \"Switch to dark mode\"",
                "press Enter",
                "expect name \"Switch to light mode\"",
                "press Enter",
                "expect name \"Switch to dark mode\"",
            ]),
            stores: vec![Store { key: "blueprint:theme".into(), values: vec!["dark".into(), "light".into()] }],
            ..quiet(
                "mode-switch",
                "Light and dark switch",
                Some("button"),
                vec![el(Tag::ModeSwitch { to_dark: "Switch to dark mode".into(), to_light: "Switch to light mode".into() }, "Mode switch")],
            )
        },
        quiet("image", "Image", Some("img"), vec![picture()]),
        quiet("figure", "Figure", Some("figure"), vec![figure()]),
        quiet("figcaption", "Figure caption", Some("figure"), vec![figure()]),
        quiet(
            "blockquote",
            "Quotation",
            Some("blockquote"),
            vec![el(Tag::Blockquote, "Quote").with_children(vec![para("A quotation from another source.")])],
        ),
        quiet("table", "Table", Some("table"), vec![table()]),
        quiet("caption", "Table caption", Some("caption"), vec![table()]),
        quiet("thead", "Table head", Some("rowgroup"), vec![table()]),
        quiet("tbody", "Table body", Some("rowgroup"), vec![table()]),
        quiet("tr", "Table row", Some("row"), vec![table()]),
        quiet("th", "Table header cell", Some("columnheader"), vec![table()]),
        quiet("td", "Table cell", Some("cell"), vec![table()]),
        Row {
            drive: drive_disclosure("When do you open?"),
            ..quiet("details", "Disclosure", Some("disclosure"), vec![disclosure("When do you open?", "We open at nine.")])
        },
        Row {
            drive: drive_disclosure("When do you open?"),
            ..quiet("summary", "Disclosure label", Some("disclosure"), vec![disclosure("When do you open?", "We open at nine.")])
        },
        // The form elements (WC-13a). Each is placed in a form that can be filled in, and driven by keyboard to the field.
        Row {
            drive: drive_field("Your name", "textbox"),
            ..quiet("form", "Form", Some("form"), vec![form_of(vec![labelled("Your name", el(input(InputKind::Text, "name"), "Name field"))])])
        },
        Row {
            drive: drive_field("Your name", "textbox"),
            ..quiet("label", "Label", Some("label"), vec![form_of(vec![labelled("Your name", el(input(InputKind::Text, "name"), "Name field"))])])
        },
        Row {
            drive: drive_field("Email address", "textbox"),
            ..quiet(
                "input",
                "Field",
                Some("textbox"),
                vec![form_of(vec![labelled("Email address", el(input(InputKind::Email, "email"), "Email field"))])],
            )
        },
        Row {
            drive: drive_field("Message", "textbox"),
            ..quiet(
                "textarea",
                "Text area",
                Some("textbox"),
                vec![form_of(vec![labelled(
                    "Message",
                    el(
                        Tag::Textarea { name: "message".into(), id: None, required: false, placeholder: None, value: None, from: None },
                        "Message field",
                    ),
                )])],
            )
        },
        Row {
            drive: drive_field("Order", "combobox"),
            ..quiet("select", "Choice list", Some("combobox"), vec![form_of(vec![labelled("Order", choice_list())])])
        },
        Row {
            drive: drive_field("Order", "combobox"),
            ..quiet("option", "Choice", Some("option"), vec![form_of(vec![labelled("Order", choice_list())])])
        },
        Row {
            drive: steps(&["press Tab", "press Tab", "expect focus \"Send\"", "expect role button", "expect name \"Send\""]),
            ..quiet(
                "submit",
                "Send button",
                Some("button"),
                vec![form_of(vec![labelled("Your name", el(input(InputKind::Text, "name"), "Name field"))])],
            )
        },
        // A carousel (§36.3, #206d): three slides, each a picture with its caption. Its script adds the two buttons before the
        // strip; Previous is unavailable on the first slide, Next moves one slide and keeps the keyboard, and the strip is next.
        Row {
            drive: steps(&[
                "press Tab",
                "expect focus \"Previous slide\"",
                "expect role button",
                "expect state disabled true",
                "press Enter",
                "expect focus \"Previous slide\"",
                "press Tab",
                "expect focus \"Next slide\"",
                "expect role button",
                "press Enter",
                "expect focus \"Next slide\"",
                "press Tab",
                "expect focus \"Projects, slides\"",
            ]),
            ..quiet(
                "carousel",
                "Carousel",
                Some("carousel"),
                vec![text(Tag::Carousel, "Carousel", "Projects").with_children(vec![figure(), figure(), figure()])],
            )
        },
        // An events calendar (§36.4, #206f2): a month grid of the sample events with the same events listed by month below it, on a
        // page filled as `serve` fills it. The month links come first, then each event's link on its day.
        Row {
            drive: steps(&[
                "press Tab",
                "expect focus \"Previous month\"",
                "expect role link",
                "press Tab",
                "expect focus \"Next month\"",
                "expect role link",
                "press Tab",
                "expect focus \"Winter market\"",
                "expect role link",
                "press Tab",
                "expect focus \"Carol singing\"",
            ]),
            ..quiet("events-calendar", "Events calendar", Some("table"), vec![events_calendar()])
        },
        // The widgets (WC-17b).
        widget(
            "navigation-bar",
            "Navigation bar",
            Some("landmark"),
            vec![el(Tag::Nav, "Main navigation").with_children(vec![el(Tag::Ul, "Links").with_children(
                ["Home", "About", "Contact"]
                    .map(|label| {
                        el(Tag::Li, "Item")
                            .with_children(vec![text(Tag::A { href: Href::Page("index".into()) }, &format!("{label} link"), label)])
                    })
                    .to_vec(),
            )])],
            steps(&[
                "press Tab",
                "expect focus \"Home\"",
                "expect role link",
                "press Tab",
                "expect focus \"About\"",
                "press Tab",
                "expect focus \"Contact\"",
                "expect role link",
            ]),
        ),
        widget(
            "card",
            "Card",
            Some("article"),
            vec![el(Tag::Article, "Card").with_children(vec![
                el(Tag::Img { src: CARD_PHOTO.into(), alt: Alt::Text("A blue square with a yellow disc".into()) }, "Picture"),
                el(Tag::Heading(2), "Card heading").with_children(vec![text(
                    Tag::A { href: Href::Page("index".into()) },
                    "Card link",
                    "Tea at the shop",
                )]),
                text(Tag::P, "Summary", "Loose leaf teas, brewed to order, and cake."),
            ])],
            steps(&["press Tab", "expect focus \"Tea at the shop\"", "expect role link", "expect name \"Tea at the shop\""]),
        ),
        widget(
            "contact-form",
            "Contact form",
            Some("form"),
            vec![el(Tag::Section, "Contact").with_children(vec![
                text(Tag::Heading(2), "Contact heading", "Contact us"),
                column(el(Tag::Form { action: "/contact".into(), flow: None }, "Contact form")).with_children(vec![
                    labelled("Name", el(required_input(InputKind::Text, "name"), "Name field")),
                    labelled("Email address", el(required_input(InputKind::Email, "email"), "Email field")),
                    labelled(
                        "Message",
                        el(
                            Tag::Textarea { name: "message".into(), id: None, required: true, placeholder: None, value: None, from: None },
                            "Message field",
                        ),
                    ),
                    text(Tag::Submit, "Send button", "Send message"),
                ]),
            ])],
            steps(&[
                "press Tab",
                "expect focus \"Name\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Email address\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Message\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Send message\"",
                "expect role button",
            ]),
        ),
        widget(
            "questions",
            "Questions",
            Some("disclosure"),
            vec![el(Tag::Section, "Questions").with_children(vec![
                text(Tag::Heading(2), "Questions heading", "Questions"),
                disclosure("When do you open?", "We open at nine, every day except Sunday."),
                disclosure("Is there parking?", "Yes, behind the shop."),
                disclosure("Can I bring a dog?", "Yes, dogs are welcome on the terrace."),
            ])],
            [
                drive_disclosure("When do you open?"),
                steps(&["press Tab", "expect focus \"Is there parking?\"", "press Tab", "expect focus \"Can I bring a dog?\""]),
            ]
            .concat(),
        ),
        served(
            ServedPart::SignIn,
            "Sign in",
            "form",
            &[
                "press Tab",
                "expect focus \"Name\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Password\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Sign in\"",
                "expect role button",
                "press Tab",
                "expect focus \"Make an account with a code\"",
                "expect role link",
                "press Tab",
                "expect focus \"I lost my password\"",
            ],
            [
                "Passwords, if someone copies the site's database: it holds only an Argon2id hash of each. After five wrong tries for a name, the next tries must wait, and the wait grows to 15 minutes.",
                "A password as you type it, from whoever controls the server, from code or styles that the designer adds to any page of the site, or from a copy of the page at another address. A weak password, if someone copies the database: they can guess as often as they like. A person who knows your name can type wrong passwords to make you wait too; your recovery code works all the same. Another provider that you sign in with learns that you use this site.",
            ],
            &["crates/serve/tests/local.rs", "crates/export/src/served.rs"],
        ),
        served(
            ServedPart::SignUp,
            "Make an account",
            "form",
            &[
                "press Tab",
                "expect focus \"Name\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Password\"",
                "press Tab",
                "expect focus \"The password again\"",
                "press Tab",
                "expect focus \"Your code\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Make the account\"",
                "expect role button",
            ],
            [
                "Who you are: the site asks for no email address and no telephone number. Passwords and recovery codes, if someone copies the site's database: it holds only a hash of each.",
                "What you type, from whoever controls the server or from code or styles that the designer adds to any page of the site. A weak password, if someone copies the database: they can guess as often as they like. A name, on a site where anyone may make an account: the form says when one is taken. The account, if you lose both the password and the recovery code: nobody can give it back.",
            ],
            &["crates/serve/tests/local.rs", "crates/export/src/served.rs"],
        ),
        served(
            ServedPart::Recover,
            "Get an account back",
            "form",
            &[
                "press Tab",
                "expect focus \"Name\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Recovery code\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"A new password\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"The new password again\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Set the new password\"",
                "expect role button",
                "press Tab",
                "expect focus \"Sign in\"",
                "expect role link",
            ],
            [
                "The account, when the password is lost: a code that nobody can guess sets a new one. The server keeps only a hash of the code. A code works once, and setting the password ends every session.",
                "From a person who has your code: they can take the account. If you lose both the password and the code, nobody can give the account back. A person who controls the server, code or styles that the designer adds to any page of the site, or a copy of the page at another address, can read what you type and the new code.",
            ],
            &["crates/serve/tests/local.rs", "crates/export/src/served.rs"],
        ),
        served(
            ServedPart::Password,
            "Change a password",
            "form",
            &[
                "press Tab",
                "expect focus \"Name\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Your password now\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"A new password\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"The new password again\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Change it\"",
                "expect role button",
                "press Tab",
                "expect focus \"Make a new recovery code only\"",
                "expect role link",
            ],
            [
                "The account, from a person who knew the old password: every other place that is signed in is signed out, and the old recovery code stops, because that person could have made one. An open session is not enough: the form asks for the password now.",
                "From a person who controls your device, or who knows the password now and changes it before you do. A person who knows your name can type wrong passwords at the sign-in and make this form wait too. A person who controls the server, code or styles that the designer adds to any page of the site, or a copy of the page at another address, can read what you type and the new code.",
            ],
            &["crates/serve/tests/local.rs", "crates/export/src/served.rs"],
        ),
        served(
            ServedPart::RecoveryCode,
            "A new recovery code",
            "form",
            &[
                "press Tab",
                "expect focus \"Name\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Your password\"",
                "expect role textbox",
                "press Tab",
                "expect focus \"Make a new code\"",
                "expect role button",
                "press Tab",
                "expect focus \"Change your password\"",
                "expect role link",
            ],
            [
                "The account, from a person who saw the old recovery code: it stops working at once. An open session is not enough: the form asks for the password. The server keeps only a hash of the new code.",
                "From a person who has your password: change the password then. Other places that are signed in stay signed in. A person who knows your name can type wrong passwords at the sign-in and make this form wait too. The new code is shown once, and nobody can show it again. A person who controls the server, code or styles that the designer adds to any page of the site, or a copy of the page at another address, can read what you type and the new code.",
            ],
            &["crates/serve/tests/local.rs", "crates/export/src/served.rs"],
        ),
        served(
            ServedPart::Sessions,
            "Where you are signed in",
            "list",
            &[
                "press Tab",
                "expect focus \"Sign out there\"",
                "expect role button",
                "press Tab",
                "expect focus \"Sign out there\"",
                "expect role button",
                "press Tab",
                "expect focus \"Sign out everywhere but here\"",
                "expect role button",
            ],
            [
                "The account, from a person who has a device where you are still signed in: you can sign out there from here. The list shows days only. The site keeps no device, browser or network address for it.",
                "It cannot say which device a place is, because the site does not know. A device that keeps your password, or that is still signed in to the other service you sign in with, can sign in here again: change the password, and sign out at that service too. A person who holds one of these devices can use this list to sign you out. A person who controls the server, or code or styles that the designer adds to any page of the site, can read the list, hide a place or sign you out.",
            ],
            &["crates/serve/tests/local.rs", "crates/export/src/served.rs"],
        ),
        served(
            ServedPart::Sealed,
            "This form is sealed",
            "note",
            // The form that it is about.
            &["press Tab", "expect focus \"Your message\"", "expect role textbox", "press Tab", "expect focus \"Send\"", "expect role button"],
            [
                "What you send, if someone copies the disk of the server or a backup of it: it is locked to the keys before it is saved.",
                "From a person who controls the server when you send it. That a message was sent, when, and about how big it is. What a key opens, if someone takes the key: old messages too. It says nothing about a person who has the key and shows the message to others.",
            ],
            &["crates/serve/tests/sealing.rs", "crates/export/src/sealed.rs"],
        ),
        served(
            ServedPart::SealedKeys,
            "This form is sealed, with its keys",
            "note",
            // The form that it is about.
            &["press Tab", "expect focus \"Your message\"", "expect role textbox", "press Tab", "expect focus \"Send\"", "expect role button"],
            [
                "What you send, if someone copies the disk of the server or a backup of it: it is locked to the keys before it is saved. You can compare the fingerprint of each key with one that its owner gave you in a different way.",
                "From a person who controls the server when you send it. That a message was sent, when, and about how big it is. What a key opens, if someone takes the key: old messages too. It says nothing about a person who has the key and shows the message to others. The owner of a key: with a fingerprint, a person can often find a name and an address on a key server.",
            ],
            &["crates/serve/tests/sealing.rs", "crates/export/src/sealed.rs"],
        ),
        served(
            ServedPart::Canary,
            "The operator's signed statement",
            "note",
            &["press Tab", "expect focus \"Read the statement\"", "expect role link"],
            [
                "You can see if the operator's key signed a statement recently. The part warns you if the statement is too old, if it is gone, or if its signature is not correct. You can check the file with the operator's key and without this site.",
                "The same site makes these words, so a person who controls it can write them too. It does not read the statement for you. It cannot show that nobody forced the operator to sign, or that a different person does not have the key.",
            ],
            &["crates/serve/tests/canary.rs", "crates/export/src/canary.rs"],
        ),
        third_party(
            "youtube-player",
            "YouTube video, plain player",
            VideoLoad::Player,
            steps(&["expect origin www.youtube-nocookie.com"]),
            origins(),
        ),
        third_party(
            "youtube-poster-first",
            "YouTube video, poster first",
            VideoLoad::PosterFirst,
            steps(&[
                "press Tab",
                "expect focus \"Watch \u{201c}A test video from YouTube's own channel\u{201d} on YouTube\"",
                "expect role link",
                "press Tab",
                "expect focus \"Play here (loads YouTube)\"",
                "expect role button",
                "expect no-origin",
                "click \"Play here (loads YouTube)\"",
                "expect origin www.youtube-nocookie.com",
            ]),
            origins(),
        ),
    ]
}

/// The origins the entries list: every one the rating runs saw, each with what it is sent. The player's page asks for the
/// rest, so what each receives is what any request carries, and the provider says what it is used for.
fn origins() -> Vec<Origin> {
    let asked = "Asked for by the player's own page, not by this one: the reader's IP address, the browser's own request headers (its identity and language) and the address of the player's page. What it is used for is the provider's to say.";
    let origin = |host: &str, receives: &str| Origin { host: host.to_owned(), receives: receives.to_owned() };
    vec![
        origin("fonts.gstatic.com", &format!("{asked} It serves the player's own fonts, inside the player.")),
        origin("jnn-pa.googleapis.com", asked),
        origin("ssl.gstatic.com", asked),
        origin("www.google.com", asked),
        origin("www.youtube-nocookie.com", RECEIVES),
    ]
}

/// The steps every entry ends with: what the reader's settings change, then the page with scripts off.
const COMMON: [&str; 5] = ["reduced motion", "forced colours", "width 320", "text-zoom 200", "scripts off"];

fn pretty(value: &impl serde::Serialize) -> String {
    let mut s = serde_json::to_string_pretty(value).unwrap_or_default();
    s.push('\n');
    s
}

fn files_of(row: &Row) -> [(&'static str, String); 3] {
    let entry = Entry {
        id: row.id.into(),
        kind: row.kind,
        name: row.name.into(),
        pattern: row.pattern.map(Into::into),
        provider: row.party.as_ref().map(|p| p.provider.to_owned()),
        origins: row.party.as_ref().map(|p| p.origins.clone()).unwrap_or_default(),
        stores: row.stores.clone(),
        csp: row.party.as_ref().map(|p| p.csp.clone()).unwrap_or_default(),
        terms: row.party.as_ref().map(|p| p.terms.to_owned()),
        protection: row.protection.clone(),
    };
    let mut all = row.drive.clone();
    all.extend(COMMON.iter().map(|s| (*s).to_owned()));
    let script = serde_json::json!({ "steps": all });
    let mut site = site_with(row.fragment.clone());
    // A fragment that shows data holds the sample it is shown with, so the file opens (#206f2).
    if webcraft_rate::data::shows_data(&site) {
        webcraft_rate::data::add_sample(&mut site);
    }
    let mut fragment = to_json(&site).expect("a fragment saves");
    fragment.push('\n');
    [("entry.json", pretty(&entry)), ("fragment.webcraft", fragment), ("script.json", pretty(&script))]
}

#[test]
fn the_table_has_one_entry_for_each_element_tag_and_none_for_islands() {
    use webcraft_model::IslandSyntax;
    let tags = [
        Tag::Header,
        Tag::Nav,
        Tag::Main,
        Tag::Section,
        Tag::Article,
        Tag::Aside,
        Tag::Footer,
        Tag::Div,
        Tag::Heading(2),
        Tag::P,
        Tag::Ul,
        Tag::Ol,
        Tag::Li,
        Tag::A { href: Href::Page("index".into()) },
        Tag::Button,
        Tag::ModeSwitch { to_dark: "a".into(), to_light: "b".into() },
        Tag::Img { src: "a".into(), alt: Alt::Decorative },
        Tag::Figure,
        Tag::Figcaption,
        Tag::Blockquote,
        Tag::Table,
        Tag::Caption,
        Tag::Thead,
        Tag::Tbody,
        Tag::Tr,
        Tag::Th { scope: Scope::Col },
        Tag::Td,
        Tag::Details,
        Tag::Summary,
        Tag::Form { action: String::new(), flow: None },
        Tag::Label { control: None },
        input(InputKind::Text, "a"),
        Tag::Textarea { name: "a".into(), id: None, required: false, placeholder: None, value: None, from: None },
        Tag::Select { name: "a".into(), id: None, required: false, from: None, rows: None },
        Tag::SelectOption { value: "a".into() },
        Tag::Submit,
        Tag::Carousel,
        Tag::MonthGrid { collection: "events".into(), field: "start".into(), title: "title".into() },
    ];
    let mut ids: Vec<&str> = tags.iter().filter_map(element_id).collect();
    assert_eq!(ids.len(), tags.len(), "every element tag has an id");
    ids.sort_unstable();
    let mut have: Vec<&str> = rows().iter().filter(|r| r.kind == Kind::Element).map(|r| r.id).collect();
    have.sort_unstable();
    assert_eq!(have, ids, "the table has exactly one entry for each tag");
    assert_eq!(element_id(&Tag::Island { syntax: IslandSyntax::Jsx, source: String::new() }), None, "an island is X by definition");
}

#[test]
fn every_part_that_serve_draws_says_what_it_protects_and_its_tests_are_there() {
    let root = catalogue_dir().join("..");
    for part in ServedPart::ALL {
        let row = rows().into_iter().find(|r| r.id == part.id()).unwrap_or_else(|| panic!("{} has no entry", part.id()));
        let said = row.protection.unwrap_or_else(|| panic!("{} doesn't say what it protects", part.id()));
        assert!(!said.protects.is_empty() && !said.does_not_protect.is_empty() && !said.evidence.tests.is_empty(), "{}", part.id());
        for test in &said.evidence.tests {
            assert!(
                std::fs::read_to_string(root.join(test)).is_ok_and(|t| t.contains("test]") || t.contains("::test(")),
                "{}: {test} holds no test",
                part.id()
            );
        }
    }
}

#[test]
fn each_entry_folder_holds_what_the_table_writes() {
    let root: PathBuf = catalogue_dir();
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for row in rows() {
        let dir = root.join(row.id);
        for (name, want) in files_of(&row) {
            let path = dir.join(name);
            if bless {
                std::fs::create_dir_all(&dir).expect("makes the folder");
                std::fs::write(&path, &want).expect("writes the file");
                continue;
            }
            let got = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}; bless with WEBCRAFT_BLESS=1 cargo test -p webcraft-rate --test catalogue", path.display()));
            assert_eq!(got, want, "{} differs from what the table writes; bless it and read the diff", path.display());
        }
    }
}

#[test]
fn every_entry_loads_with_its_fragment_and_steps_and_its_folder_is_its_id() {
    for dir in catalogue::folders(&catalogue_dir()).expect("the catalogue") {
        let loaded = catalogue::load(&dir).unwrap_or_else(|e| panic!("{e}"));
        assert!(!loaded.fragment.is_empty());
        match loaded.entry.kind {
            Kind::Element => assert!(
                loaded.fragment.iter().any(|e| contains(e, &|t| element_id(t) == Some(loaded.entry.id.as_str()))),
                "{}'s fragment holds the element it rates",
                loaded.entry.id
            ),
            Kind::Widget => {
                assert_eq!(loaded.fragment.len(), 1, "{} is one element with everything in it, so it can carry one `entry`", loaded.entry.id);
                assert!(
                    loaded.fragment.iter().all(|e| !contains_entry(e)),
                    "{}: an entry is set on a placed copy, never in the catalogue",
                    loaded.entry.id
                );
            }
            Kind::ThirdParty => {
                assert_eq!(loaded.fragment.len(), 1, "{} is one element", loaded.entry.id);
                assert!(matches!(loaded.fragment[0].tag, Tag::Video { .. }), "{}'s fragment is the video it rates", loaded.entry.id);
                assert_eq!(element_id(&loaded.fragment[0].tag), Some(loaded.entry.id.as_str()), "a video rates as the entry of its form");
                assert!(
                    loaded.entry.provider.is_some()
                        && loaded.entry.terms.is_some()
                        && !loaded.entry.csp.is_empty()
                        && !loaded.entry.origins.is_empty()
                );
            }
        }
    }
}

fn contains(e: &Element, f: &dyn Fn(&Tag) -> bool) -> bool {
    f(&e.tag) || e.children.iter().any(|c| contains(c, f))
}

fn contains_entry(e: &Element) -> bool {
    e.entry.is_some() || e.children.iter().any(contains_entry)
}
