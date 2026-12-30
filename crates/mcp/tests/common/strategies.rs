//! Strategies for any command and any site, finite numbers only (JSON has no NaN). They make data
//! that serialises; whether the document would accept it is `apply`'s business, not theirs.

use proptest::prelude::*;
use webcraft_edit::Command;
use webcraft_model::{
    Align, Alt, Breakpoint, Colour, Direction, Element, Grid, Href, IslandSyntax, Layout, Length, Overrides, Page, PageCode, Paint, Rect, ReviewMark,
    Role, Scope, Site, Stack, Style, Tag, Theme, Token, Track,
};
use webcraft_reflow::{Item, Note, Proposal};

fn num() -> impl Strategy<Value = f64> {
    -1.0e6..1.0e6f64
}

fn text() -> impl Strategy<Value = String> {
    prop_oneof![".{0,12}", "[a-z0-9-]{0,8}"]
}

/// A backend name, which the schema gives a pattern.
fn name() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9_]{0,10}"
}

fn colour() -> impl Strategy<Value = Colour> {
    (any::<u8>(), any::<u8>(), any::<u8>(), any::<u8>()).prop_map(|(r, g, b, a)| Colour { r, g, b, a })
}

fn paint() -> impl Strategy<Value = Paint> {
    prop_oneof![colour().prop_map(Paint::Colour), text().prop_map(Paint::Token)]
}

fn path() -> impl Strategy<Value = Vec<usize>> {
    prop::collection::vec(0..6usize, 0..5)
}

fn index() -> impl Strategy<Value = usize> {
    prop_oneof![0..8usize, any::<usize>()]
}

fn group() -> impl Strategy<Value = Option<u64>> {
    prop::option::of(any::<u64>())
}

fn align() -> impl Strategy<Value = Align> {
    prop::sample::select(vec![Align::Start, Align::Center, Align::End, Align::Stretch, Align::SpaceBetween])
}

fn direction() -> impl Strategy<Value = Direction> {
    prop::sample::select(vec![Direction::Row, Direction::Column])
}

fn padding() -> impl Strategy<Value = [f64; 4]> {
    prop::array::uniform4(num())
}

pub fn length() -> impl Strategy<Value = Length> {
    prop_oneof![Just(Length::Auto), Just(Length::Fill), num().prop_map(Length::Px), num().prop_map(Length::Max)]
}

fn track() -> impl Strategy<Value = Track> {
    prop_oneof![num().prop_map(Track::Fr), num().prop_map(Track::Px), Just(Track::Auto)]
}

pub fn layout() -> impl Strategy<Value = Layout> {
    prop_oneof![
        Just(Layout::Flow),
        Just(Layout::Free),
        (direction(), num(), any::<bool>(), padding(), align(), align())
            .prop_map(|(direction, gap, wrap, padding, main, cross)| Layout::Stack(Stack { direction, gap, wrap, padding, main, cross })),
        (prop::collection::vec(track(), 0..4), num(), padding()).prop_map(|(columns, gap, padding)| Layout::Grid(Grid { columns, gap, padding })),
    ]
}

pub fn rect() -> impl Strategy<Value = Rect> {
    (num(), num(), num(), num()).prop_map(|(x, y, w, h)| Rect { x, y, w, h })
}

pub fn style() -> impl Strategy<Value = Style> {
    (prop::option::of(paint()), prop::option::of(paint()), prop::option::of(num())).prop_map(|(background, color, font_size)| Style {
        background,
        color,
        font_size,
        ..Default::default()
    })
}

fn overrides() -> impl Strategy<Value = Overrides> {
    (prop::option::of(layout()), prop::option::of(length())).prop_map(|(layout, width)| Overrides { layout, width })
}

pub fn tag() -> impl Strategy<Value = Tag> {
    let plain = prop::sample::select(vec![
        Tag::Header,
        Tag::Nav,
        Tag::Main,
        Tag::Section,
        Tag::Article,
        Tag::Aside,
        Tag::Footer,
        Tag::Div,
        Tag::P,
        Tag::Ul,
        Tag::Ol,
        Tag::Li,
        Tag::Button,
        Tag::Figure,
        Tag::Figcaption,
        Tag::Blockquote,
        Tag::Table,
        Tag::Caption,
        Tag::Thead,
        Tag::Tbody,
        Tag::Tr,
        Tag::Td,
        Tag::Details,
        Tag::Summary,
        Tag::Markdown { flavour: webcraft_model::MarkdownFlavour::Gfm, from: None },
        Tag::Media {
            kind: webcraft_model::MediaKind::Audio,
            sources: vec!["media/a.mp3".to_owned()],
            poster: None,
            tracks: Vec::new(),
            transcript: None,
            loops: false,
            speech: true,
        },
    ]);
    prop_oneof![
        plain,
        any::<u8>().prop_map(Tag::Heading),
        prop_oneof![
            text().prop_map(Href::Page),
            text().prop_map(Href::Url),
            text().prop_map(Href::Hole),
            (text(), text()).prop_map(|(page, row)| Href::Row { page, row })
        ]
        .prop_map(|href| Tag::A { href }),
        (text(), prop_oneof![text().prop_map(Alt::Text), Just(Alt::Decorative)]).prop_map(|(src, alt)| Tag::Img { src, alt }),
        prop::sample::select(vec![Scope::Col, Scope::Row]).prop_map(|scope| Tag::Th { scope }),
        (syntax(), text()).prop_map(|(syntax, source)| Tag::Island { syntax, source }),
        (text(), any::<bool>()).prop_map(|(name, needed)| Tag::Hole { name, needed, when: None }),
        (
            name(),
            prop::option::of((name(), name()).prop_map(|(field, value)| webcraft_model::RepeatFilter {
                field,
                by: webcraft_model::FilterBy::Value(value),
                and: None
            })),
            prop::option::of((name(), any::<bool>()).prop_map(|(field, desc)| webcraft_model::RepeatOrder { field, desc })),
            prop::option::of(1..=u32::MAX),
            prop::option::of((name(), 2u8..=6).prop_map(|(field, level)| webcraft_model::RepeatGroup {
                field,
                by: webcraft_model::GroupBy::Month,
                level
            })),
            prop::option::of(text()),
        )
            .prop_map(|(collection, filter, order, limit, group, empty)| Tag::Repeat { collection, filter, order, limit, group, empty }),
        (name(), name(), name()).prop_map(|(collection, field, title)| Tag::MonthGrid { collection, field, title }),
        prop::sample::select(webcraft_model::ServedPart::ALL.to_vec()).prop_map(|part| Tag::Served { part }),
    ]
}

fn syntax() -> impl Strategy<Value = IslandSyntax> {
    prop::sample::select(IslandSyntax::ALL.to_vec())
}

fn page_code() -> impl Strategy<Value = PageCode> {
    (syntax(), text()).prop_map(|(syntax, source)| PageCode { syntax, source })
}

pub fn role() -> impl Strategy<Value = Role> {
    prop::sample::select(vec![Role::Free, Role::Content, Role::Locked])
}

/// A review mark the schema accepts: ids and words within their limits (whether a mark sits on a
/// fitting element is the check's business, and ids unique on a page the document's).
pub fn mark() -> impl Strategy<Value = ReviewMark> {
    let id = || "[a-z0-9-]{1,12}";
    let words = || "[a-zA-Z0-9 ?.,]{1,40}";
    prop_oneof![
        (id(), words()).prop_map(|(id, label)| ReviewMark::Fill { id, label }),
        (id(), words()).prop_map(|(id, question)| ReviewMark::Ask { id, question }),
        words().prop_map(|label| ReviewMark::Note { label }),
        (id(), words(), prop::option::of((1..=u16::MAX, 1..=u16::MAX))).prop_map(|(id, label, ratio)| ReviewMark::Slot { id, label, ratio }),
    ]
}

pub fn element() -> impl Strategy<Value = Element> {
    let leaf =
        (tag(), text(), prop::option::of(text()), layout(), length(), length(), style(), prop::option::of(rect()), prop::option::of(mark()), role())
            .prop_map(|(tag, name, text, layout, width, height, style, drawn, review, role)| {
                let mut e = Element::new(tag, name);
                e.text = text;
                e.layout = layout;
                e.width = width;
                e.height = height;
                e.style = style;
                e.drawn = drawn;
                e.review = review;
                e.role = role;
                e
            });
    leaf.prop_recursive(3, 24, 4, |inner| {
        (
            inner.clone(),
            prop::collection::vec(inner, 0..4),
            prop::collection::btree_map("[a-z]{1,4}", overrides(), 0..2),
            prop::option::of(("[a-z][a-z0-9]{0,20}", "[0-9a-f]{64}").prop_map(|(id, hash)| webcraft_model::EntryRef { id, hash })),
        )
            .prop_map(|(mut e, children, at, entry)| {
                e.children = children;
                e.at = at;
                e.entry = entry;
                e
            })
    })
}

fn page() -> impl Strategy<Value = Page> {
    (
        text(),
        text(),
        prop::collection::vec(element(), 0..3),
        prop::option::of(page_code()),
        prop::collection::vec(name().prop_map(|name| webcraft_model::Field::new(name, webcraft_model::FieldKind::Bool)), 0..3),
        prop::option::of(name()),
    )
        .prop_map(|(slug, title, body, code, inputs, item)| Page {
            slug,
            title,
            body,
            code,
            access: Default::default(),
            inputs,
            item,
            feed: None,
        })
}

fn breakpoint() -> impl Strategy<Value = Breakpoint> {
    (text(), num()).prop_map(|(id, min_width)| Breakpoint { id, min_width })
}

fn token() -> impl Strategy<Value = Token> {
    (text(), text(), colour(), prop::option::of(colour()), role()).prop_map(|(id, name, light, dark, role)| Token { id, name, light, dark, role })
}

fn theme() -> impl Strategy<Value = Theme> {
    (paint(), paint()).prop_map(|(page, text)| Theme { font: None, line_height: None, remember: None, page, text })
}

/// Any site that serialises: not necessarily one a file would open.
/// A host with settings that pass `host_ref_ok`.
fn host() -> impl Strategy<Value = webcraft_model::HostRef> {
    prop_oneof![
        ("[a-z0-9-]{1,64}", "[a-zA-Z0-9/._ -]{1,80}", any::<bool>(), any::<bool>())
            .prop_map(|(id, path, gate, live_at_top)| webcraft_model::HostRef::Folder { id, path, gate, live_at_top, public: None }),
        (
            "[a-z0-9-]{1,64}",
            "[a-z0-9][a-z0-9.-]{0,40}",
            "[a-z][a-z0-9._-]{0,20}",
            1u16..=65535,
            "[a-zA-Z0-9/._ ][a-zA-Z0-9/._ -]{0,40}",
            any::<bool>(),
            any::<bool>()
        )
            .prop_map(|(id, host, user, port, path, gate, live_at_top)| webcraft_model::HostRef::Sftp {
                id,
                host,
                user,
                port,
                path,
                gate,
                live_at_top,
                public: None
            }),
        ("[a-z0-9-]{1,64}", "https://[a-z0-9.]{1,30}/[a-z0-9/]{0,20}", "[a-z0-9._-]{0,20}", any::<bool>(), any::<bool>())
            .prop_map(|(id, url, user, gate, live_at_top)| webcraft_model::HostRef::WebDav { id, url, user, gate, live_at_top, public: None }),
        (
            "[a-z0-9-]{1,64}",
            "https://[a-z0-9.]{1,30}",
            "[a-z0-9-]{1,20}",
            "[a-z0-9][a-z0-9-]{1,20}[a-z0-9]",
            "([a-z0-9._-]{1,10}/){0,3}[a-z0-9._-]{0,10}",
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
        )
            .prop_map(|(id, endpoint, region, bucket, prefix, path_style, gate, live_at_top)| webcraft_model::HostRef::S3 {
                id,
                endpoint,
                region,
                bucket,
                prefix,
                path_style,
                gate,
                live_at_top,
                public: None,
            }),
        ("[a-z0-9-]{1,64}", "[a-f0-9]{32}", "[a-z0-9]([a-z0-9-]{0,40}[a-z0-9])?")
            .prop_map(|(id, account, worker)| webcraft_model::HostRef::Cloudflare { id, account, worker, public: None }),
        (
            "[a-z0-9-]{1,64}",
            "[a-z0-9]([a-z0-9-]{0,20}[a-z0-9])?",
            "[a-z0-9][a-z0-9._-]{0,30}",
            "[a-z0-9][a-z0-9_-]{0,20}",
            "([a-z0-9_]{1,10}/){0,2}[a-z0-9_]{0,10}",
            any::<bool>(),
        )
            .prop_map(|(id, owner, repo, branch, folder, gate)| webcraft_model::HostRef::GitHub {
                id,
                owner,
                repo,
                branch,
                folder: folder.trim_matches('/').to_owned(),
                gate,
                public: None,
            }),
        (
            "[a-z0-9-]{1,64}",
            "https://[a-z0-9.]{1,30}",
            "[a-z0-9][a-z0-9._-]{0,20}",
            "[a-z0-9][a-z0-9._-]{0,30}",
            "[a-z0-9][a-z0-9_-]{0,20}",
            any::<bool>(),
        )
            .prop_map(|(id, base, owner, repo, branch, gate)| webcraft_model::HostRef::Forgejo {
                id,
                base,
                owner,
                repo,
                branch,
                folder: String::new(),
                gate,
                public: None,
            }),
        ("[a-z0-9-]{1,64}", "[a-z0-9][a-z0-9.-]{0,40}", any::<bool>()).prop_map(|(id, site, gate)| webcraft_model::HostRef::Netlify {
            id,
            site,
            gate,
            public: None
        }),
        ("[a-z0-9-]{1,64}", 1u64..100_000, "[a-z0-9 ]{0,20}").prop_map(|(id, site, name)| webcraft_model::HostRef::N3xu5 {
            id,
            issuer: "https://sso.n3xu5.art".to_owned(),
            api: "https://n3xu5.art".to_owned(),
            site,
            name,
            public: None,
        }),
    ]
}

fn mirror() -> impl Strategy<Value = webcraft_model::Mirror> {
    let sign_in = vec![webcraft_model::Provider {
        id: "here".to_owned(),
        kind: webcraft_model::ProviderKind::Local { sign_up: Default::default() },
        label: "Sign in".to_owned(),
    }];
    (
        "[a-z0-9-]{1,32}",
        prop::option::of("[A-Za-z ]{1,40}"),
        prop_oneof![Just(webcraft_model::Profile::None), Just(webcraft_model::Profile::Onion)],
        prop::option::of(Just(sign_in)),
        prop::option::of(prop::sample::select(vec!["https://example.org/".to_owned(), "http://abcdefghij.onion".to_owned()])),
    )
        .prop_map(|(id, name, profile, sign_in, address)| webcraft_model::Mirror { id, name, profile, sign_in, address })
}

fn island_scripts() -> impl Strategy<Value = webcraft_model::IslandScripts> {
    prop_oneof![Just(webcraft_model::IslandScripts::Blocked), Just(webcraft_model::IslandScripts::Hashed)]
}

pub fn site() -> impl Strategy<Value = Site> {
    (
        text(),
        text(),
        prop::collection::vec(page(), 0..3),
        prop::collection::vec(breakpoint(), 0..3),
        prop::collection::vec(token(), 0..3),
        theme(),
        any::<bool>(),
        prop::option::of(host()),
        prop_oneof![Just(webcraft_model::Profile::None), Just(webcraft_model::Profile::Onion)],
        (
            prop_oneof![Just(webcraft_model::DEFAULT_CANARY_DAYS), 1u16..=u16::MAX],
            prop::collection::vec(mirror(), 0..3),
            island_scripts(),
            prop::option::of(prop::sample::select(vec!["UTC".to_owned(), "America/New_York".to_owned(), "Etc/GMT+5".to_owned()])),
            any::<bool>(),
        ),
    )
        .prop_map(
            |(name, lang, pages, breakpoints, tokens, theme, handover, host, profile, (canary_days, mirrors, island_scripts, time_zone, sitemap))| {
                Site {
                    style_island: None,
                    fonts: Vec::new(),
                    handover,
                    designer: None,
                    handover_note: None,
                    backend: Default::default(),
                    profile,
                    canary_days,
                    island_scripts,
                    time_zone,
                    sitemap,
                    version_address: None,
                    mirrors,
                    mirror: None,
                    host,
                    name,
                    lang,
                    pages,
                    breakpoints,
                    tokens,
                    theme,
                }
            },
        )
}

fn proposal() -> impl Strategy<Value = Proposal> {
    let note = prop_oneof![
        prop::collection::vec(num(), 0..3).prop_map(Note::UnevenGaps),
        Just(Note::MixedAlignment),
        Just(Note::Reordered),
        Just(Note::FixedColumns),
        (num(), num()).prop_map(|(column, row)| Note::RowGapDiffers { column, row }),
    ];
    let leaf = (layout(), prop::collection::vec(note, 0..3), prop::collection::vec((index(), length(), length()), 0..3)).prop_map(
        |(layout, notes, items)| Proposal {
            layout,
            notes,
            items: items.into_iter().map(|(index, width, height)| Item::Child { index, width, height }).collect(),
        },
    );
    leaf.prop_recursive(2, 8, 2, |inner| {
        (inner.clone(), text(), rect(), length(), length(), inner).prop_map(|(mut outer, name, rect, width, height, proposal)| {
            outer.items.push(Item::Group { name, rect, width, height, proposal });
            outer
        })
    })
}

/// Any command, every variant. One `push` per variant reads better than one 28-element `vec!`.
#[allow(clippy::vec_init_then_push)]
pub fn command() -> impl Strategy<Value = Command> {
    let mut all: Vec<BoxedStrategy<Command>> = Vec::new();
    all.push((path(), index(), element()).prop_map(|(parent, index, element)| Command::Add { parent, index, element }).boxed());
    all.push(path().prop_map(|path| Command::Delete { path }).boxed());
    all.push(path().prop_map(|path| Command::Duplicate { path }).boxed());
    all.push((path(), path(), index()).prop_map(|(path, parent, index)| Command::Move { path, parent, index }).boxed());
    all.push((path(), tag()).prop_map(|(path, tag)| Command::SetTag { path, tag }).boxed());
    all.push((path(), text(), group()).prop_map(|(path, name, group)| Command::SetName { path, name, group }).boxed());
    all.push((path(), prop::option::of(text()), group()).prop_map(|(path, text, group)| Command::SetText { path, text, group }).boxed());
    all.push((path(), layout()).prop_map(|(path, layout)| Command::SetLayout { path, layout }).boxed());
    all.push((path(), length()).prop_map(|(path, length)| Command::SetWidth { path, length }).boxed());
    all.push((path(), length()).prop_map(|(path, length)| Command::SetHeight { path, length }).boxed());
    all.push((path(), style()).prop_map(|(path, style)| Command::SetStyle { path, style }).boxed());
    all.push(
        (path(), text(), prop::option::of(overrides()))
            .prop_map(|(path, breakpoint, overrides)| Command::SetOverride { path, breakpoint, overrides })
            .boxed(),
    );
    all.push((index(), page()).prop_map(|(index, page)| Command::AddPage { index, page }).boxed());
    all.push((index(), text(), text()).prop_map(|(index, slug, title)| Command::EditPage { index, slug, title }).boxed());
    all.push(index().prop_map(|index| Command::RemovePage { index }).boxed());
    all.push((index(), index()).prop_map(|(from, to)| Command::MovePage { from, to }).boxed());
    all.push(breakpoint().prop_map(|breakpoint| Command::AddBreakpoint { breakpoint }).boxed());
    all.push((text(), num()).prop_map(|(id, min_width)| Command::EditBreakpoint { id, min_width }).boxed());
    all.push(text().prop_map(|id| Command::RemoveBreakpoint { id }).boxed());
    all.push(token().prop_map(|token| Command::AddToken { token }).boxed());
    all.push((text(), token()).prop_map(|(id, token)| Command::EditToken { id, token }).boxed());
    all.push(text().prop_map(|id| Command::RemoveToken { id }).boxed());
    all.push(theme().prop_map(|theme| Command::SetTheme { theme }).boxed());
    all.push(
        prop_oneof![Just(webcraft_model::Profile::None), Just(webcraft_model::Profile::Onion)]
            .prop_map(|profile| Command::SetProfile { profile })
            .boxed(),
    );
    all.push((1u16..=u16::MAX).prop_map(|days| Command::SetCanaryDays { days }).boxed());
    all.push(island_scripts().prop_map(|scripts| Command::SetIslandScripts { scripts }).boxed());
    all.push(mirror().prop_map(|mirror| Command::AddMirror { mirror }).boxed());
    all.push(("[a-z0-9-]{1,32}", mirror()).prop_map(|(id, mirror)| Command::EditMirror { id, mirror }).boxed());
    all.push("[a-z0-9-]{1,32}".prop_map(|id| Command::RemoveMirror { id }).boxed());
    all.push((path(), prop::collection::vec("[a-z0-9-]{1,32}", 0..3)).prop_map(|(path, on)| Command::SetShownOn { path, on }).boxed());
    all.push((text(), text()).prop_map(|(name, lang)| Command::EditSite { name, lang }).boxed());
    all.push((path(), prop::collection::vec(rect(), 0..4)).prop_map(|(path, rects)| Command::Unlayout { path, rects }).boxed());
    all.push((path(), rect(), group()).prop_map(|(path, rect, group)| Command::SetDrawn { path, rect, group }).boxed());
    all.push((path(), rect()).prop_map(|(parent, rect)| Command::Draw { parent, rect }).boxed());
    all.push((path(), text(), group()).prop_map(|(path, source, group)| Command::SetIsland { path, source, group }).boxed());
    all.push((index(), prop::option::of(page_code()), group()).prop_map(|(page, code, group)| Command::SetPageCode { page, code, group }).boxed());
    all.push((path(), proposal()).prop_map(|(path, proposal)| Command::ApplyProposal { path, proposal }).boxed());
    all.push((path(), prop::option::of(mark())).prop_map(|(path, mark)| Command::SetReviewMark { path, mark }).boxed());
    all.push((path(), role()).prop_map(|(path, role)| Command::SetRole { path, role, designer: false }).boxed());
    all.push((text(), role()).prop_map(|(id, role)| Command::SetTokenRole { id, role, designer: false }).boxed());
    all.push(any::<bool>().prop_map(|on| Command::SetHandover { on, designer: false }).boxed());
    all.push(prop::option::of(text()).prop_map(|who| Command::SetDesigner { who, designer: false }).boxed());
    all.push(prop::option::of(text()).prop_map(|note| Command::SetHandoverNote { note, designer: false }).boxed());
    proptest::strategy::Union::new(all)
}
