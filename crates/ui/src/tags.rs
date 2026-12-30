//! The tags a person can choose, in plain words: the list behind both the Insert menu and the
//! Tag box of the properties. One list, so the two never disagree.

use webcraft_model::{Alt, Direction, Element, Href, InputKind, IslandSyntax, Layout, Scope, ServedPart, Stack, Tag};

use crate::tr;

/// The index in [`all`] of the first item whose tag `is` says, the number of its Insert command.
pub fn index_of(is: impl Fn(&Tag) -> bool) -> Option<usize> {
    all("").iter().position(|(_, tag)| is(tag))
}

/// Every tag a person can choose, in the order of `Tag`'s variants: the words people read and the tag an element
/// starts as. A code island is not among them: no element turns into one or back (it would lose
/// its text or its source), and Insert → Code island… asks for its syntax first. `slug` is the open page's, which a new link points at. An image
/// starts with a placeholder: it is only inserted once its alt text has been decided.
pub fn all(slug: &str) -> Vec<(&'static str, Tag)> {
    vec![
        (tr("Header"), Tag::Header),
        (tr("Navigation"), Tag::Nav),
        (tr("Main content"), Tag::Main),
        (tr("Section"), Tag::Section),
        (tr("Article"), Tag::Article),
        (tr("Aside"), Tag::Aside),
        (tr("Footer"), Tag::Footer),
        (tr("Box"), Tag::Div),
        (tr("Heading 1"), Tag::Heading(1)),
        (tr("Heading 2"), Tag::Heading(2)),
        (tr("Heading 3"), Tag::Heading(3)),
        (tr("Heading 4"), Tag::Heading(4)),
        (tr("Heading 5"), Tag::Heading(5)),
        (tr("Heading 6"), Tag::Heading(6)),
        (tr("Paragraph"), Tag::P),
        (tr("Bulleted list"), Tag::Ul),
        (tr("Numbered list"), Tag::Ol),
        (tr("List item"), Tag::Li),
        (tr("Link"), Tag::A { href: Href::Page(slug.to_owned()) }),
        (tr("Button"), Tag::Button),
        (tr("Image"), Tag::Img { src: String::new(), alt: Alt::Decorative }),
        (tr("Figure"), Tag::Figure),
        (tr("Caption"), Tag::Figcaption),
        (tr("Quote"), Tag::Blockquote),
        (tr("Table"), Tag::Table),
        (tr("Table caption"), Tag::Caption),
        (tr("Table head"), Tag::Thead),
        (tr("Table body"), Tag::Tbody),
        (tr("Table row"), Tag::Tr),
        (tr("Header cell"), Tag::Th { scope: Scope::Col }),
        (tr("Cell"), Tag::Td),
        (tr("Disclosure"), Tag::Details),
        (tr("Disclosure label"), Tag::Summary),
        (tr("Form"), Tag::Form { action: String::new(), flow: None }),
        (tr("Label"), Tag::Label { control: None }),
        (tr("Field"), field()),
        (tr("Text area"), Tag::Textarea { name: "message".to_owned(), id: None, required: false, placeholder: None, value: None, from: None }),
        (tr("Choice list"), Tag::Select { name: "choice".to_owned(), id: None, required: false, from: None, rows: None }),
        (tr("Choice"), Tag::SelectOption { value: "choice".to_owned() }),
        (tr("Send button"), Tag::Submit),
        (tr("Sign out button"), Tag::SignOut),
        // Last, so every entry before it keeps its number (`insert.N`); its group puts it under Text.
        (tr("Markdown text"), Tag::Markdown { flavour: webcraft_model::MarkdownFlavour::Gfm, from: None }),
        // Audio and video of the site's own files (§35), last for the same reason; their group puts them under Media. Each starts
        // with a file in `media/` that the checks report missing until it is there, or the designer names another under Properties.
        (tr("Audio"), media(webcraft_model::MediaKind::Audio, "media/audio.mp3")),
        (tr("Video file"), media(webcraft_model::MediaKind::Video, "media/video.mp4")),
        // A carousel (§36.3), last for the same reason; its group puts it under Media. It starts with its label and three slides.
        (tr("Carousel"), Tag::Carousel),
    ]
}

/// Audio or a video playing `file`, with speech, and nothing else yet.
fn media(kind: webcraft_model::MediaKind, file: &str) -> Tag {
    Tag::Media { kind, sources: vec![file.to_owned()], poster: None, tracks: Vec::new(), transcript: None, loops: false, speech: true }
}

/// A single-line text field, which a person then gives another type under Properties.
fn field() -> Tag {
    Tag::Input {
        kind: InputKind::Text,
        name: "field".to_owned(),
        id: None,
        required: false,
        placeholder: None,
        value: None,
        min: None,
        max: None,
        from: None,
    }
}

/// The element Insert places for an entry of [`all`]: named after it, and a disclosure with the label it must
/// start with (a `details` without one is refused), so the label is there to be typed over.
pub fn fresh(label: &str, tag: Tag) -> Element {
    let mut element = Element::new(tag, label);
    if matches!(element.tag, Tag::Form { .. }) {
        // Fields one above the next, which is how a form is read and tabbed through.
        element.layout = Layout::Stack(Stack { direction: Direction::Column, gap: 12.0, ..Stack::default() });
    }
    match element.tag {
        Tag::Details => element.children.push(Element::new(Tag::Summary, tr("Disclosure label")).with_text(tr("Details"))),
        // A carousel starts with its label, which screen readers say and the page doesn't show, and three slides to fill: it needs
        // two at least, and three show what the buttons do.
        Tag::Carousel => {
            element.text = Some(tr("Slides").to_owned());
            for n in 1..=3 {
                let words = crate::i18n::tf("Slide {n}", &[("n", &crate::i18n::ltr(&n.to_string()))]);
                let text = Element::new(Tag::P, tr("Paragraph")).with_text(&words);
                element.children.push(Element::new(Tag::Div, &words).with_children(vec![text]));
            }
        }
        // Audio or a video starts titled as what it is, to be typed over: a player with no name is a problem the checks report.
        Tag::Media { .. } => element.text = Some(label.to_owned()),
        // Markdown starts with a line that shows what it is for, to be typed over (`docs/design.md` §34).
        Tag::Markdown { .. } => {
            element.text = Some(tr("Write *Markdown* here: **bold**, [links](https://example.com) and lists.").to_owned());
            // A column with a gap, so its paragraphs and lists are spaced on the page (the reset leaves them none).
            element.layout = Layout::Stack(Stack { direction: Direction::Column, gap: 12.0, ..Stack::default() });
        }
        // A form starts empty but for its Send button: what to ask is the designer's, and a name field would be the wrong
        // default for most forms (a tip line, a search). Its action is for the designer to set, and the check says so until
        // they do.
        Tag::Form { .. } => {
            element.children.push(Element::new(Tag::Submit, tr("Send button")).with_text(tr("Send")));
        }
        // A control starts inside the label that names it, so the page it is put on is labelled by construction.
        Tag::Label { .. } => element.children.push(Element::new(field(), tr("Field"))),
        Tag::Input { .. } | Tag::Textarea { .. } | Tag::Select { .. } => {
            let (name, tag) = (element.name.clone(), element.tag.clone());
            element = labelled(&name, tr("Label"), tag);
        }
        _ => {}
    }
    if let Tag::Label { .. } = element.tag {
        element.text = Some(tr("Label").to_owned());
    }
    if matches!(element.tag, Tag::SelectOption { .. }) {
        element.text = Some(tr("Choice").to_owned());
    }
    if element.tag == Tag::Submit {
        element.text = Some(tr("Send").to_owned());
    }
    if element.tag == Tag::SignOut {
        element.text = Some(tr("Sign out").to_owned());
    }
    element
}

/// A text field called `words`, for an example of a form.
pub fn field_called(words: &str) -> Element {
    labelled(words, words, field())
}

/// A label with these words that wraps `control`: what a labelled field is. A choice list gets two choices to start from.
fn labelled(name: &str, words: &str, control: Tag) -> Element {
    let mut inner = Element::new(control, name);
    if matches!(inner.tag, Tag::Select { .. }) {
        for choice in [tr("First choice"), tr("Second choice")] {
            inner.children.push(Element::new(Tag::SelectOption { value: choice.to_lowercase().replace(' ', "-") }, choice).with_text(choice));
        }
    }
    Element::new(Tag::Label { control: None }, name).with_text(words).with_children(vec![inner])
}

/// Whether two tags are the same kind of element: the same variant, and for a heading the same
/// level. What a link points at, an image's alt text and a header cell's scope don't count.
pub fn same_kind(a: &Tag, b: &Tag) -> bool {
    match (a, b) {
        (Tag::Heading(x), Tag::Heading(y)) => x.clamp(&1, &6) == y.clamp(&1, &6),
        // Audio and a video are two entries, so each is named for what it is.
        (Tag::Media { kind: x, .. }, Tag::Media { kind: y, .. }) => x == y,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

/// What a code island is called wherever a kind of element is named (the Tag box, the status line,
/// the selection's label on the canvas).
pub fn island_name() -> &'static str {
    tr("Code island")
}

/// The words for an element's kind: the entry of [`all`] it matches, or "Code island".
pub fn kind_name(tag: &Tag) -> Option<&'static str> {
    if matches!(tag, Tag::Island { .. }) {
        return Some(island_name());
    }
    if matches!(tag, Tag::Video { .. }) {
        return Some(video_name());
    }
    if let Some(name) = data_name(tag) {
        return Some(name);
    }
    all("").into_iter().find(|(_, t)| same_kind(t, tag)).map(|(name, _)| name)
}

/// What an element that shows the site's data is called (WC-28c). It is never one of the tags Insert or the Tag box offers, since it needs to say
/// which data: Insert… lists each with its own.
pub fn data_name(tag: &Tag) -> Option<&'static str> {
    match tag {
        Tag::Hole { .. } => Some(tr("Value")),
        Tag::Total { .. } => Some(tr("Total")),
        Tag::Repeat { .. } => Some(tr("Rows")),
        Tag::MonthGrid { .. } => Some(tr("Month")),
        Tag::Served { part: ServedPart::SignIn } => Some(tr("Sign-in")),
        Tag::Served { part: ServedPart::SignUp } => Some(tr("Sign-up")),
        Tag::Served { part: ServedPart::Recover } => Some(tr("Lost password")),
        Tag::Served { part: ServedPart::Password } => Some(tr("New password")),
        Tag::Served { part: ServedPart::RecoveryCode } => Some(tr("New recovery code")),
        Tag::Served { part: ServedPart::Sessions } => Some(tr("Where you are signed in")),
        Tag::Served { part: ServedPart::Sealed } => Some(tr("This form is sealed")),
        Tag::Served { part: ServedPart::SealedKeys } => Some(tr("This form is sealed, with its keys")),
        Tag::Served { part: ServedPart::Canary } => Some(tr("The operator's signed statement")),
        _ => None,
    }
}

/// What a video from another party is called; it is never one of the tags Insert or the Tag box offers.
pub fn video_name() -> &'static str {
    tr("Video")
}

/// What the language of an island or of a page's code is called: "JSX", "Vue template".
pub fn syntax_name(syntax: IslandSyntax) -> &'static str {
    match syntax {
        IslandSyntax::Jsx => tr("JSX"),
        IslandSyntax::Tsx => tr("TSX"),
        IslandSyntax::SolidJsx => tr("Solid JSX"),
        IslandSyntax::SolidTsx => tr("Solid TSX"),
        IslandSyntax::Vue => tr("Vue template"),
        IslandSyntax::Svelte => tr("Svelte"),
        IslandSyntax::Astro => tr("Astro"),
        IslandSyntax::Nunjucks => tr("Nunjucks"),
        IslandSyntax::Liquid => tr("Liquid"),
        IslandSyntax::GoTemplate => tr("Go template"),
        IslandSyntax::Jinja => tr("Jinja"),
        IslandSyntax::Html => tr("HTML"),
    }
}

/// What an island of this syntax is called on the canvas and in Problems: "JSX code". The one
/// place these words are made, so the box, its node and the sentences never disagree.
pub fn syntax_label(syntax: IslandSyntax) -> &'static str {
    match syntax {
        IslandSyntax::Jsx => tr("JSX code"),
        IslandSyntax::Tsx => tr("TSX code"),
        IslandSyntax::SolidJsx => tr("Solid JSX code"),
        IslandSyntax::SolidTsx => tr("Solid TSX code"),
        IslandSyntax::Vue => tr("Vue template code"),
        IslandSyntax::Svelte => tr("Svelte code"),
        IslandSyntax::Astro => tr("Astro code"),
        IslandSyntax::Nunjucks => tr("Nunjucks code"),
        IslandSyntax::Liquid => tr("Liquid code"),
        IslandSyntax::GoTemplate => tr("Go template code"),
        IslandSyntax::Jinja => tr("Jinja code"),
        IslandSyntax::Html => tr("HTML code"),
    }
}

/// Whether an element of this tag is a container: a place Insert puts a new element *inside* (last), not after. Text, links, buttons,
/// images and the parts of a table or list that hold one thing are not.
pub fn is_container(tag: &Tag) -> bool {
    matches!(
        tag,
        Tag::Header
            | Tag::Nav
            | Tag::Main
            | Tag::Section
            | Tag::Article
            | Tag::Aside
            | Tag::Footer
            | Tag::Div
            | Tag::Ul
            | Tag::Ol
            | Tag::Figure
            | Tag::Blockquote
            | Tag::Table
            | Tag::Thead
            | Tag::Tbody
            | Tag::Tr
            | Tag::Details
            | Tag::Carousel
            | Tag::Repeat { .. }
            | Tag::Form { .. }
            | Tag::Select { .. }
    )
}

/// The Insert submenu an entry of [`all`] sits in: 0 Structure, 1 Text, 2 Media, 3 Tables, 4 Forms ([`group_name`] says which).
pub fn group(tag: &Tag) -> usize {
    match tag {
        Tag::Header | Tag::Nav | Tag::Main | Tag::Section | Tag::Article | Tag::Aside | Tag::Footer | Tag::Div | Tag::Details | Tag::Summary => 0,
        Tag::Img { .. } | Tag::Figure | Tag::Figcaption | Tag::Video { .. } | Tag::Media { .. } | Tag::Carousel => 2,
        Tag::Table | Tag::Caption | Tag::Thead | Tag::Tbody | Tag::Tr | Tag::Th { .. } | Tag::Td => 3,
        Tag::Form { .. }
        | Tag::Label { .. }
        | Tag::Input { .. }
        | Tag::Textarea { .. }
        | Tag::Select { .. }
        | Tag::SelectOption { .. }
        | Tag::Submit
        | Tag::SignOut => 4,
        _ => 1,
    }
}

/// The name of Insert submenu `index`, in words.
pub fn group_name(index: usize) -> &'static str {
    match index {
        0 => tr("Structure"),
        1 => tr("Text"),
        2 => tr("Media"),
        3 => tr("Tables"),
        _ => tr("Forms"),
    }
}
