//! The bar of WC-08c: a site WebCraft exports reads back as the same site, with nothing left out of the
//! report. A property test makes the sites.
//!
//! What the generator leaves out, and why (each is something export writes that can't be read back as
//! the same site; `docs/gaps.md` WC-08c has the write-up):
//!
//! - A stack's `main: Stretch` and `cross: SpaceBetween`: they write what `Start` and `Stretch` write.
//! - Fractional font sizes: export rounds the `rem` value to four places.
//! - A page with no title (export writes the site's name), an empty or whitespace-edged text, and text
//!   with runs of spaces (HTML collapses them).
//! - Pages not in `index`-then-name order: export writes files, and a file has no place in a list.
//! - Two breakpoints at one width, and breakpoints nothing changes at: they write no rules.
//! - Tokens nothing uses: export writes only the colours in use.
//! - A `Href::Url` that is `<page>.html` of a page the site has: it reads back as `Href::Page`.
//! - An `Alt::Text("")`: it writes `alt=""`, which is `Alt::Decorative`.
//!
//! What it builds is only what `content_ok` allows (WC-10a): a `header` or `footer` is never inside
//! another, and `main` is only a child of the body. Sites that break the rules aren't exported at all.

mod common;

use common::same::normalised;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::TestRunner;
use webcraft_export::export;
use webcraft_import::import;
use webcraft_model::{
    Align, Alt, Breakpoint, Colour, Direction, Element, Grid, Href, Layout, Length, Overrides, Page, Paint, Scope, Site, Stack, Style, Tag, Theme,
    Token, Track, paints,
};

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
    let style = (prop::option::of(p()), prop::option::of(p()), prop::option::of((8u32..=64).prop_map(f64::from)))
        .prop_map(|(background, color, font_size)| Style { background, color, font_size });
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
    prop_oneof![5 => base, 4 => block, 1 => list].boxed()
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
            Page { slug: slug.clone(), title, body }
        })
        .boxed()
}

fn site() -> impl Strategy<Value = Site> {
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
        let theme = (paint(token_ids.clone()), paint(token_ids.clone()));
        (pages, tokens, theme, select(vec!["en", "fr", "pt-BR"])).prop_map(move |(pages, tokens, (page, text), lang)| {
            let tokens: Vec<Token> = token_ids
                .iter()
                .zip(tokens)
                .map(|(id, (light, dark))| Token { id: id.clone(), name: format!("Name of {id}"), light, dark })
                .collect();
            let mut site = Site {
                name: pages.first().map(|p| p.title.clone()).unwrap_or_default(),
                lang: lang.to_owned(),
                pages,
                breakpoints: bps.clone(),
                tokens,
                theme: Theme { page, text },
            };
            // Export writes only the colours in use.
            let used: std::collections::BTreeSet<String> =
                paints(&site).into_iter().filter_map(|(_, p)| if let Paint::Token(id) = p { Some(id.clone()) } else { None }).collect();
            site.tokens.retain(|t| used.contains(&t.id));
            site
        })
    })
}

fn files(site: &Site) -> (Vec<(String, String)>, String) {
    let out = export(site).expect("a generated site exports");
    let mut pages = Vec::new();
    let mut css = String::new();
    for f in out {
        if f.path == webcraft_export::STYLESHEET {
            css = f.contents;
        } else {
            pages.push((f.path, f.contents));
        }
    }
    (pages, css)
}

/// Runs the property on a thread with room for the strategy's nesting (debug builds use a lot of stack
/// to build one site).
fn on_big_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(256 << 20).spawn(f).expect("spawns").join().expect("the property holds");
}

fn count(site: &Site) -> usize {
    let mut n = 0;
    for p in &site.pages {
        let mut stack: Vec<&Element> = p.body.iter().collect();
        while let Some(e) = stack.pop() {
            n += 1;
            stack.extend(e.children.iter());
        }
    }
    n
}

#[test]
fn an_exported_site_reads_back_as_the_same_site() {
    on_big_stack(|| {
        let mut runner = TestRunner::new(ProptestConfig::default());
        let (elements, overrides, tokens) = (std::cell::Cell::new(0usize), std::cell::Cell::new(0usize), std::cell::Cell::new(0usize));
        let result = runner.run(&site(), |site| {
            elements.set(elements.get() + count(&site));
            tokens.set(tokens.get() + site.tokens.len());
            for p in &site.pages {
                let mut stack: Vec<&Element> = p.body.iter().collect();
                while let Some(e) = stack.pop() {
                    overrides.set(overrides.get() + e.at.len());
                    stack.extend(e.children.iter());
                }
            }
            let (pages, css) = files(&site);
            let (back, report) = import(&pages, &css);
            prop_assert_eq!(&report.items, &Vec::new());
            prop_assert_eq!(&back.name, &site.pages[0].title);
            prop_assert_eq!(normalised(&back), normalised(&site));
            Ok(())
        });
        if let Err(e) = result {
            panic!("{e}");
        }
        eprintln!("{} cases: {} elements, {} overrides, {} tokens", runner.config().cases, elements.get(), overrides.get(), tokens.get());
        let (elements, overrides, tokens) = (elements.get(), overrides.get(), tokens.get());
        assert!(elements > 2000 && overrides > 100 && tokens > 100, "the generator makes too little");
    });
}
