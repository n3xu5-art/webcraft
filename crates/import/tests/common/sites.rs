//! The sites the property tests make: every shape export writes, and only what `content_ok` allows
//! (see `roundtrip.rs` for what is left out and why).

use proptest::prelude::*;
use proptest::sample::select;
use webcraft_model::{
    Align, Alt, Breakpoint, Case, Colour, Direction, Element, Font, FontFile, Generic, Grid, Href, Layout, Length, Overrides, Page, Paint, Scope,
    Site, Stack, Style, Tag, Theme, Token, Track, paints,
};

/// The ids of the fonts every generated site has (and keeps, when the page or an element uses them). `bold` and
/// `thin` are Tailwind's words for weights, so `font-<id>` could mean two things: they are written the other way.
const FONT_IDS: [&str; 5] = ["head", "body", "mono", "bold", "thin"];

/// The families each font may list, apart from the others' so a face is of one font only (the importer gives a face
/// to the first font that lists its family).
const FAMILIES: [&[&str]; 5] = [&["Barlow Condensed", "Arial Narrow"], &["Barlow"], &["IBM Plex Mono"], &["Georgia"], &["Inter", "Helvetica Neue"]];

fn font_def(index: usize) -> impl Strategy<Value = Font> {
    let pool: Vec<&'static str> = FAMILIES.get(index).copied().unwrap_or_default().to_vec();
    let len = pool.len();
    let generic = select(vec![Generic::SansSerif, Generic::Serif, Generic::Monospace, Generic::SystemUi, Generic::UiMonospace]);
    let families = prop::sample::subsequence(pool, 0..=len);
    // Per family: no face, or one or two (a weight and whether it is italic).
    let faces = prop::collection::vec(prop::sample::subsequence(vec![(400u16, false), (700, false), (400, true)], 0..=2), len..=len);
    (families, generic, faces).prop_map(move |(families, generic, faces)| {
        let id = FONT_IDS.get(index).copied().unwrap_or("head");
        let mut files = Vec::new();
        for family in &families {
            let at = FAMILIES.get(index).and_then(|p| p.iter().position(|f| f == family)).unwrap_or(0);
            for (weight, italic) in faces.get(at).cloned().unwrap_or_default() {
                let stem: String = family.chars().filter(char::is_ascii_alphanumeric).collect();
                let src = format!("fonts/{stem}-{weight}{}.woff2", if italic { "i" } else { "" });
                files.push(FontFile { family: (*family).to_owned(), src, weight, italic });
            }
        }
        Font { id: id.to_owned(), name: id.to_owned(), families: families.into_iter().map(str::to_owned).collect(), generic, files }
    })
}

/// The type of one element: a font of the site, a weight, a line height, a letter spacing (never negative: the plain
/// export refuses one) and a case, each or none.
type TypeStyle = (Option<String>, Option<u16>, Option<f64>, Option<f64>, Option<Case>);

fn type_style() -> impl Strategy<Value = TypeStyle> {
    (
        prop::option::of(select(FONT_IDS.to_vec()).prop_map(str::to_owned)),
        prop::option::of(select(vec![1u16, 100, 300, 400, 500, 650, 700, 900, 1000])),
        prop::option::of(select(vec![0.5, 1.0, 1.05, 1.6, 10.0])),
        prop::option::of(select(vec![0.0, 0.02, 0.08, 0.12, 1.0])),
        prop::option::of(select(vec![Case::AsWritten, Case::Upper, Case::Lower, Case::Capitalize])),
    )
}

const TEXT: &str = "[A-Za-z0-9&<>\"'.,;é]{1,8}( [A-Za-z0-9&<>\"'.,;é]{1,8}){0,3}";
const BREAKPOINTS: [f64; 8] = [320.0, 480.0, 600.0, 768.0, 900.0, 1024.0, 1280.0, 1440.5];

fn colour() -> impl Strategy<Value = Colour> {
    (any::<u8>(), any::<u8>(), any::<u8>(), select(vec![255u8, 255, 128, 0])).prop_map(|(r, g, b, a)| Colour { r, g, b, a })
}

fn paint(tokens: Vec<String>) -> BoxedStrategy<Paint> {
    if tokens.is_empty() {
        colour().prop_map(Paint::Colour).boxed()
    } else {
        prop_oneof![2 => colour().prop_map(Paint::Colour), 1 => select(tokens).prop_map(Paint::Token)].boxed()
    }
}

fn length() -> impl Strategy<Value = Length> {
    prop_oneof![
        3 => Just(Length::Auto),
        2 => Just(Length::Fill),
        2 => select(vec![0.0, 40.0, 120.5, 300.0]).prop_map(Length::Px),
        2 => select(vec![320.0, 640.5]).prop_map(Length::Max),
    ]
}

fn layout() -> impl Strategy<Value = Layout> {
    let padding = select(vec![[0.0; 4], [8.0; 4], [0.0, 16.0, 0.0, 16.0], [1.0, 2.0, 3.0, 4.0], [4.0, 8.0, 4.0, 0.0]]);
    let gap = select(vec![0.0, 4.0, 8.5, 16.0]);
    let stack = (
        select(vec![Direction::Row, Direction::Column]),
        gap.clone(),
        any::<bool>(),
        padding.clone(),
        select(vec![Align::Start, Align::Center, Align::End, Align::SpaceBetween]),
        select(vec![Align::Start, Align::Center, Align::End, Align::Stretch]),
    )
        .prop_map(|(direction, gap, wrap, padding, main, cross)| Layout::Stack(Stack { direction, gap, wrap, padding, main, cross }));
    let track = prop_oneof![select(vec![1.0, 2.0, 1.5]).prop_map(Track::Fr), select(vec![100.0, 240.5]).prop_map(Track::Px), Just(Track::Auto)];
    let grid = (prop::collection::vec(track, 0..4), gap, padding).prop_map(|(columns, gap, padding)| Layout::Grid(Grid { columns, gap, padding }));
    prop_oneof![3 => Just(Layout::Flow), 3 => stack, 2 => grid]
}

/// An element of `tag` with random layout, sizes, styling and breakpoint overrides.
fn decorated(tag: Tag, text: Option<String>, tokens: Vec<String>, bps: Vec<String>) -> impl Strategy<Value = Element> {
    let p = || paint(tokens.clone());
    let style = (prop::option::of(p()), prop::option::of(p()), prop::option::of((8u32..=64).prop_map(f64::from)), type_style()).prop_map(
        |(background, color, font_size, (font, weight, line_height, letter_spacing, case))| Style {
            background,
            color,
            font_size,
            font,
            weight,
            line_height,
            letter_spacing,
            case,
        },
    );
    let overrides = bps
        .into_iter()
        .map(|id| (Just(id), prop::option::weighted(0.4, (prop::option::of(layout()), prop::option::of(length())))))
        .collect::<Vec<_>>();
    (layout(), length(), length(), style, overrides).prop_map(move |(layout, width, height, style, overrides)| {
        let mut el = Element::new(tag.clone(), "");
        el.text = text.clone();
        el.layout = layout;
        el.width = width;
        el.height = height;
        el.style = style;
        for (id, o) in overrides {
            if let Some((layout, width)) = o {
                el.at.insert(id, Overrides { layout, width });
            }
        }
        el
    })
}

struct Env {
    tokens: Vec<String>,
    bps: Vec<String>,
    pages: Vec<String>,
}

fn text() -> impl Strategy<Value = String> {
    TEXT
}

fn leaf(env: &Env) -> BoxedStrategy<Element> {
    let (t, b) = (env.tokens.clone(), env.bps.clone());
    let href = {
        let mut hrefs = vec![
            Href::Url("https://example.com/x?a=1&b=2".into()),
            Href::Url("#top".into()),
            Href::Url("mailto:a@b.c".into()),
            Href::Url("/x/y".into()),
        ];
        hrefs.extend(env.pages.iter().cloned().map(Href::Page));
        select(hrefs)
    };
    let img = ("[a-z]{1,6}\\.png", prop_oneof![Just(Alt::Decorative), text().prop_map(Alt::Text)]).prop_flat_map({
        let (t, b) = (t.clone(), b.clone());
        move |(src, alt)| decorated(Tag::Img { src, alt }, None, t.clone(), b.clone())
    });
    let texty = {
        let (t, b) = (t.clone(), b.clone());
        (
            prop_oneof![Just(Tag::P), Just(Tag::Button), (1u8..=6).prop_map(Tag::Heading), href.prop_map(|href| Tag::A { href }),],
            prop::option::weighted(0.85, text()),
        )
            .prop_flat_map(move |(tag, text)| decorated(tag, text, t.clone(), b.clone()))
    };
    prop_oneof![3 => texty, 1 => img].boxed()
}

fn table(env: &Env) -> BoxedStrategy<Element> {
    let (t, b) = (env.tokens.clone(), env.bps.clone());
    let cell = {
        let (t, b) = (t.clone(), b.clone());
        (prop_oneof![Just(Tag::Td), Just(Tag::Th { scope: Scope::Col }), Just(Tag::Th { scope: Scope::Row })], prop::option::of(text()))
            .prop_flat_map(move |(tag, text)| decorated(tag, text, t.clone(), b.clone()))
    };
    let row = {
        let (t, b) = (t.clone(), b.clone());
        prop::collection::vec(cell, 1..3)
            .prop_flat_map(move |cells| {
                decorated(Tag::Tr, None, t.clone(), b.clone()).prop_map(move |mut r| {
                    r.children = cells.clone();
                    r
                })
            })
            .boxed()
    };
    // At most one header, first, then bodies: a table with two headers or a header after a body is
    // not HTML (`content_ok`).
    let section = |tag: Tag| {
        let (t, b, row) = (t.clone(), b.clone(), row.clone());
        prop::collection::vec(row, 1..3).prop_flat_map(move |rows| {
            decorated(tag.clone(), None, t.clone(), b.clone()).prop_map(move |mut s| {
                s.children = rows.clone();
                s
            })
        })
    };
    let caption = prop::option::of(decorated(Tag::Caption, Some("Caption".into()), t.clone(), b.clone()));
    (prop::option::of(section(Tag::Thead)), prop::collection::vec(section(Tag::Tbody), 1..3), caption)
        .prop_flat_map(move |(head, bodies, caption)| {
            decorated(Tag::Table, None, t.clone(), b.clone()).prop_map(move |mut tb| {
                tb.children = caption.clone().into_iter().chain(head.clone()).chain(bodies.clone()).collect();
                tb
            })
        })
        .boxed()
}

/// A block element, a list, a figure or a table, holding children from `inner`. `in_banner` says the
/// element is inside a `header` or `footer`, which may hold neither.
fn node(env: &Env, depth: u32, in_banner: bool) -> BoxedStrategy<Element> {
    let base = prop_oneof![8 => leaf(env), 1 => table(env)].boxed();
    if depth == 0 {
        return base;
    }
    let (t, b) = (env.tokens.clone(), env.bps.clone());
    let blocks = [Tag::Div, Tag::Section, Tag::Article, Tag::Aside, Tag::Header, Tag::Nav, Tag::Footer, Tag::Blockquote, Tag::Figure];
    let blocks: Vec<Tag> = blocks.into_iter().filter(|t| !(in_banner && matches!(t, Tag::Header | Tag::Footer))).collect();
    // What a block holds depends on which block it is: a `header` or `footer` holds no other.
    let inside_banner = node(env, depth - 1, true);
    let inside_other = node(env, depth - 1, in_banner);
    let inner = inside_other.clone();
    let block = {
        let (t, b) = (t.clone(), b.clone());
        (select(blocks), prop::option::weighted(0.3, text()), prop::collection::vec(inside_other, 0..4), prop::collection::vec(inside_banner, 0..4))
            .prop_flat_map(move |(tag, text, kids, banner_kids)| {
                let kids = if matches!(tag, Tag::Header | Tag::Footer) { banner_kids } else { kids };
                decorated(tag, text, t.clone(), b.clone()).prop_map(move |mut e| {
                    e.children = kids.clone();
                    e
                })
            })
    };
    let list = {
        let (t, b, inner) = (t.clone(), b.clone(), inner.clone());
        let item = {
            let (t, b) = (t.clone(), b.clone());
            (prop::option::weighted(0.5, text()), prop::collection::vec(inner, 0..3)).prop_flat_map(move |(text, kids)| {
                decorated(Tag::Li, text, t.clone(), b.clone()).prop_map(move |mut e| {
                    e.children = kids.clone();
                    e
                })
            })
        };
        (prop_oneof![Just(Tag::Ul), Just(Tag::Ol)], prop::collection::vec(item, 1..4)).prop_flat_map(move |(tag, items)| {
            decorated(tag, None, t.clone(), b.clone()).prop_map(move |mut e| {
                e.children = items.clone();
                e
            })
        })
    };
    // A details starts with its summary (WC-17b); what follows is any block's content.
    let disclosure = {
        let (t, b, inner) = (t.clone(), b.clone(), inner.clone());
        (text(), prop::collection::vec(inner, 0..3)).prop_flat_map(move |(label, kids)| {
            let (t, b) = (t.clone(), b.clone());
            (decorated(Tag::Summary, Some(label), t.clone(), b.clone()), decorated(Tag::Details, None, t, b)).prop_map(move |(summary, mut e)| {
                e.children = std::iter::once(summary).chain(kids.clone()).collect();
                e
            })
        })
    };
    prop_oneof![5 => base, 4 => block, 1 => list, 1 => disclosure].boxed()
}

fn page(env: &Env, slug: String, with_main: bool) -> BoxedStrategy<Page> {
    let (t, b) = (env.tokens.clone(), env.bps.clone());
    let body = prop::collection::vec(node(env, 2, false), 0..4);
    let main = if with_main {
        prop::option::of((prop::collection::vec(node(env, 1, false), 0..4), 0usize..4))
            .prop_flat_map(move |m| match m {
                None => Just(None).boxed(),
                Some((kids, at)) => decorated(Tag::Main, None, t.clone(), b.clone())
                    .prop_map(move |mut e| {
                        e.children = kids.clone();
                        Some((e, at))
                    })
                    .boxed(),
            })
            .boxed()
    } else {
        Just(None).boxed()
    };
    ("[A-Z][a-z]{1,8}( [a-z]{1,8}){0,2}", body, main)
        .prop_map(move |(title, mut body, main)| {
            if let Some((m, at)) = main {
                body.insert(at.min(body.len()), m);
            }
            Page { slug: slug.clone(), title, body, code: None }
        })
        .boxed()
}

/// Sites of every shape export writes, for the property tests.
pub fn site() -> impl Strategy<Value = Site> {
    let ids = prop::sample::subsequence(vec!["brand", "accent", "muted"], 0..=3);
    let widths = prop::sample::subsequence(BREAKPOINTS.to_vec(), 0..=3);
    let others = prop::sample::subsequence(vec!["about", "blog", "contact"], 0..=2);
    (ids, widths, others, any::<bool>()).prop_flat_map(|(ids, widths, others, with_main)| {
        let token_ids: Vec<String> = ids.iter().map(|s| (*s).to_owned()).collect();
        let bps: Vec<Breakpoint> = widths.iter().enumerate().map(|(i, w)| Breakpoint { id: format!("bp{i}"), min_width: *w }).collect();
        let mut slugs = vec!["index".to_owned()];
        slugs.extend(others.iter().map(|s| (*s).to_owned()));
        let env = Env { tokens: token_ids.clone(), bps: bps.iter().map(|b| b.id.clone()).collect(), pages: slugs.clone() };
        let pages: Vec<BoxedStrategy<Page>> = slugs.iter().map(|s| page(&env, s.clone(), with_main)).collect();
        let tokens = prop::collection::vec((colour(), prop::option::of(colour())), token_ids.len()..=token_ids.len());
        let theme = (
            paint(token_ids.clone()),
            paint(token_ids.clone()),
            prop::option::of(select(FONT_IDS.to_vec()).prop_map(str::to_owned)),
            prop::option::of(select(vec![1.0, 1.4, 1.6])),
        );
        let fonts = (font_def(0), font_def(1), font_def(2), font_def(3), font_def(4));
        (pages, tokens, theme, fonts, select(vec!["en", "fr", "pt-BR"])).prop_map(
            move |(pages, tokens, (page, text, font, line_height), fonts, lang)| {
                let tokens: Vec<Token> = token_ids
                    .iter()
                    .zip(tokens)
                    .map(|(id, (light, dark))| Token { id: id.clone(), name: format!("Name of {id}"), light, dark, role: Default::default() })
                    .collect();
                let mut site = Site {
                    fonts: vec![fonts.0, fonts.1, fonts.2, fonts.3, fonts.4],
                    handover: false,
                    designer: None,
                    handover_note: None,
                    host: None,
                    name: pages.first().map(|p| p.title.clone()).unwrap_or_default(),
                    lang: lang.to_owned(),
                    pages,
                    breakpoints: bps.clone(),
                    tokens,
                    theme: Theme { font, line_height, remember: None, page, text },
                };
                // Export writes only the fonts in use.
                let mut used_fonts: std::collections::BTreeSet<String> = site.theme.font.iter().cloned().collect();
                for p in &site.pages {
                    let mut stack: Vec<&Element> = p.body.iter().collect();
                    while let Some(e) = stack.pop() {
                        used_fonts.extend(e.style.font.iter().cloned());
                        stack.extend(e.children.iter());
                    }
                }
                site.fonts.retain(|f| used_fonts.contains(&f.id));
                // Export writes only the colours in use.
                let used: std::collections::BTreeSet<String> =
                    paints(&site).into_iter().filter_map(|(_, p)| if let Paint::Token(id) = p { Some(id.clone()) } else { None }).collect();
                site.tokens.retain(|t| used.contains(&t.id));
                site
            },
        )
    })
}

/// A small site with two colours that have dark values, used by two elements, and a row layout.
pub fn site_with_colours() -> Site {
    let tokens: Vec<Token> = [("brand", Colour::rgb(1, 2, 3), Colour::rgb(4, 5, 6)), ("lg", Colour::rgb(7, 8, 9), Colour::rgb(10, 11, 12))]
        .into_iter()
        .map(|(id, light, dark)| Token { id: id.into(), name: id.into(), light, dark: Some(dark), role: Default::default() })
        .collect();
    let mut a = Element::new(Tag::Div, "");
    a.layout = Layout::Stack(Stack { direction: Direction::Row, gap: 12.0, wrap: true, padding: [8.0; 4], main: Align::Center, cross: Align::Start });
    a.style.background = Some(Paint::Token("brand".into()));
    a.style.color = Some(Paint::Token("lg".into()));
    a.text = Some("Hello".into());
    Site {
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        host: None,
        name: String::new(),
        lang: "en".into(),
        pages: vec![Page { slug: "index".into(), title: "Home".into(), body: vec![a], code: None }],
        breakpoints: Vec::new(),
        tokens,
        theme: Theme { font: None, line_height: None, remember: None, page: Paint::Token("brand".into()), text: Paint::Token("lg".into()) },
    }
}
