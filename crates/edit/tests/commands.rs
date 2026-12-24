//! Each command applies and does what it says.

use webcraft_edit::{Command, Document};
use webcraft_model::{
    Align, Breakpoint, Colour, Direction, Element, IslandSyntax, Layout, Length, Overrides, Page, PageCode, Paint, Site, Stack, Style, Tag,
};

fn site() -> Site {
    let home = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Main, "Content").with_children(vec![
            Element::new(Tag::Heading(1), "Title").with_text("Hello"),
            Element::new(Tag::Section, "Box").with_children(vec![Element::new(Tag::P, "Para").with_text("One")]),
            Element::new(Tag::P, "Last").with_text("Two"),
        ])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let about = Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![Element::new(Tag::Main, "Main")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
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
        name: "Test".into(),
        lang: "en".into(),
        pages: vec![home, about],
        breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

/// The element at `path` in the first page's body (the tests only use paths that exist).
fn find<'a>(body: &'a [Element], path: &[usize]) -> &'a Element {
    let (first, rest) = path.split_first().unwrap();
    let mut el = &body[*first];
    for i in rest {
        el = &el.children[*i];
    }
    el
}

fn names(list: &[Element]) -> Vec<&str> {
    list.iter().map(|e| e.name.as_str()).collect()
}

#[test]
fn add_inserts_at_index_and_selects_the_new_element() {
    let mut doc = Document::new(site());
    let element = Element::new(Tag::P, "New").with_text("Three");
    doc.apply(Command::Add { parent: vec![0], index: 1, element }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "New", "Box", "Last"]);
    assert_eq!(doc.selection(), Some(&vec![0, 1]));
}

#[test]
fn add_to_the_page_body_with_the_empty_path() {
    let mut doc = Document::new(site());
    doc.apply(Command::Add { parent: vec![], index: 1, element: Element::new(Tag::Footer, "Foot") }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body), ["Content", "Foot"]);
    assert_eq!(doc.selection(), Some(&vec![1]));
}

#[test]
fn add_appends_at_the_length() {
    let mut doc = Document::new(site());
    doc.apply(Command::Add { parent: vec![0], index: 3, element: Element::new(Tag::P, "End") }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "Box", "Last", "End"]);
}

#[test]
fn delete_removes_the_element_and_selects_its_parent() {
    let mut doc = Document::new(site());
    doc.apply(Command::Delete { path: vec![0, 1] }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "Last"]);
    assert_eq!(doc.selection(), Some(&vec![0]));
}

#[test]
fn delete_of_a_top_level_element_selects_nothing() {
    let mut doc = Document::new(site());
    doc.apply(Command::Delete { path: vec![0] }).unwrap();
    assert!(doc.site().pages[0].body.is_empty());
    assert_eq!(doc.selection(), None);
}

#[test]
fn deleting_the_last_element_of_a_page_leaves_an_empty_body() {
    let only = Page {
        slug: "only".into(),
        title: "Only".into(),
        body: vec![Element::new(Tag::P, "Lonely").with_text("Alone")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let mut doc = Document::new(Site {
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
        name: "One".into(),
        lang: "en".into(),
        pages: vec![only],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    });
    doc.apply(Command::Delete { path: vec![0] }).unwrap();
    assert_eq!(doc.open_page().unwrap().body, Vec::<Element>::new());
}

#[test]
fn duplicate_puts_the_copy_right_after_the_original() {
    let mut doc = Document::new(site());
    doc.apply(Command::Duplicate { path: vec![0, 1] }).unwrap();
    let children = &doc.site().pages[0].body[0].children;
    assert_eq!(names(children), ["Title", "Box", "Box", "Last"]);
    assert_eq!(children[1], children[2]);
    assert_eq!(doc.selection(), Some(&vec![0, 2]));
}

#[test]
fn move_into_another_parent_selects_the_moved_element() {
    let mut doc = Document::new(site());
    doc.apply(Command::Move { path: vec![0, 2], parent: vec![0, 1], index: 0 }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "Box"]);
    assert_eq!(names(&find(&doc.site().pages[0].body, &[0, 1]).children), ["Last", "Para"]);
    assert_eq!(doc.selection(), Some(&vec![0, 1, 0]));
}

#[test]
fn move_to_the_page_body() {
    let mut doc = Document::new(site());
    doc.apply(Command::Move { path: vec![0, 0], parent: vec![], index: 1 }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body), ["Content", "Title"]);
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Box", "Last"]);
    assert_eq!(doc.selection(), Some(&vec![1]));
}

#[test]
fn move_within_the_same_parent_counts_the_index_after_removal() {
    let mut doc = Document::new(site());
    doc.apply(Command::Move { path: vec![0, 0], parent: vec![0], index: 2 }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Box", "Last", "Title"]);
    assert_eq!(doc.selection(), Some(&vec![0, 2]));
}

#[test]
fn move_resolves_a_parent_that_comes_after_the_element() {
    // The parent is [0, 1] as the page is before the move. Removing [0, 0] shifts it to [0, 0]. (The
    // heading goes into the section, which holds it; it can't go into a paragraph.)
    let mut doc = Document::new(site());
    doc.apply(Command::Move { path: vec![0, 0], parent: vec![0, 1], index: 0 }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Box", "Last"]);
    assert_eq!(names(&find(&doc.site().pages[0].body, &[0, 0]).children), ["Title", "Para"]);
    assert_eq!(doc.selection(), Some(&vec![0, 0, 0]));
}

#[test]
fn set_tag_changes_the_tag() {
    let mut doc = Document::new(site());
    doc.apply(Command::SetTag { path: vec![0, 0], tag: Tag::Heading(2) }).unwrap();
    assert_eq!(find(&doc.site().pages[0].body, &[0, 0]).tag, Tag::Heading(2));
}

#[test]
fn set_name_and_set_text_change_the_element() {
    let mut doc = Document::new(site());
    doc.apply(Command::SetName { path: vec![0, 1], name: "Card".into(), group: None }).unwrap();
    doc.apply(Command::SetText { path: vec![0, 1], text: Some("Words".into()), group: None }).unwrap();
    let el = find(&doc.site().pages[0].body, &[0, 1]);
    assert_eq!(el.name, "Card");
    assert_eq!(el.text.as_deref(), Some("Words"));
    doc.apply(Command::SetText { path: vec![0, 1], text: None, group: None }).unwrap();
    assert_eq!(find(&doc.site().pages[0].body, &[0, 1]).text, None);
}

#[test]
fn set_layout_width_height_and_style_change_the_element() {
    let mut doc = Document::new(site());
    let layout = Layout::Stack(Stack { direction: Direction::Row, gap: 8.0, wrap: true, padding: [1.0; 4], main: Align::Center, cross: Align::End });
    let style = Style {
        background: Some(Paint::Colour(Colour::WHITE)),
        color: Some(Paint::Colour(Colour::rgb(0, 0, 0))),
        font_size: Some(18.0),
        ..Default::default()
    };
    doc.apply(Command::SetLayout { path: vec![0], layout: layout.clone() }).unwrap();
    doc.apply(Command::SetWidth { path: vec![0], length: Length::Max(640.0) }).unwrap();
    doc.apply(Command::SetHeight { path: vec![0], length: Length::Px(120.0) }).unwrap();
    doc.apply(Command::SetStyle { path: vec![0], style: style.clone() }).unwrap();
    let el = find(&doc.site().pages[0].body, &[0]);
    assert_eq!(el.layout, layout);
    assert_eq!(el.width, Length::Max(640.0));
    assert_eq!(el.height, Length::Px(120.0));
    assert_eq!(el.style, style);
}

#[test]
fn set_override_adds_and_clears_at_a_breakpoint() {
    let mut doc = Document::new(site());
    let overrides = Overrides { layout: None, width: Some(Length::Fill) };
    doc.apply(Command::SetOverride { path: vec![0, 1], breakpoint: "wide".into(), overrides: Some(overrides.clone()) }).unwrap();
    assert_eq!(find(&doc.site().pages[0].body, &[0, 1]).at.get("wide"), Some(&overrides));
    doc.apply(Command::SetOverride { path: vec![0, 1], breakpoint: "wide".into(), overrides: None }).unwrap();
    assert!(find(&doc.site().pages[0].body, &[0, 1]).at.is_empty());
}

#[test]
fn add_page_inserts_it_and_the_open_page_stays_open() {
    let mut doc = Document::new(site());
    doc.set_page(1).unwrap();
    let page = Page {
        slug: "news".into(),
        title: "News".into(),
        body: vec![],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    doc.apply(Command::AddPage { index: 0, page }).unwrap();
    let slugs: Vec<&str> = doc.site().pages.iter().map(|p| p.slug.as_str()).collect();
    assert_eq!(slugs, ["news", "index", "about"]);
    assert_eq!(doc.open_page().unwrap().slug, "about");
    assert_eq!(doc.page(), 2);
}

#[test]
fn edit_page_changes_title_and_slug_and_keeps_its_own_slug() {
    let mut doc = Document::new(site());
    doc.apply(Command::EditPage { index: 1, slug: "about-us".into(), title: "About us".into() }).unwrap();
    assert_eq!(doc.site().pages[1].slug, "about-us");
    assert_eq!(doc.site().pages[1].title, "About us");
    // Keeping its own slug is not a clash.
    doc.apply(Command::EditPage { index: 1, slug: "about-us".into(), title: "Again".into() }).unwrap();
    assert_eq!(doc.site().pages[1].title, "Again");
}

#[test]
fn remove_page_removes_it() {
    let mut doc = Document::new(site());
    doc.apply(Command::RemovePage { index: 1 }).unwrap();
    assert_eq!(doc.site().pages.len(), 1);
    assert_eq!(doc.site().pages[0].slug, "index");
}

#[test]
fn move_page_puts_the_page_at_the_new_index() {
    let mut doc = Document::new(site());
    let page = Page {
        slug: "news".into(),
        title: "News".into(),
        body: vec![],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    doc.apply(Command::AddPage { index: 2, page }).unwrap();
    doc.apply(Command::MovePage { from: 2, to: 0 }).unwrap();
    let slugs: Vec<&str> = doc.site().pages.iter().map(|p| p.slug.as_str()).collect();
    assert_eq!(slugs, ["news", "index", "about"]);
}

#[test]
fn add_edit_and_remove_breakpoints() {
    let mut doc = Document::new(site());
    doc.apply(Command::AddBreakpoint { breakpoint: Breakpoint { id: "narrow".into(), min_width: 0.0 } }).unwrap();
    assert_eq!(doc.site().breakpoints.len(), 2);
    doc.apply(Command::EditBreakpoint { id: "wide".into(), min_width: 1024.0 }).unwrap();
    assert_eq!(doc.site().breakpoints[0].min_width, 1024.0);
    doc.apply(Command::RemoveBreakpoint { id: "narrow".into() }).unwrap();
    assert_eq!(doc.site().breakpoints.len(), 1);
    assert_eq!(doc.site().breakpoints[0].id, "wide");
}

#[test]
fn renaming_a_page_carries_its_links_and_undoes_in_one_step() {
    use webcraft_model::{Element, Href, Page, Site, Tag};
    let link = |to: &str| Element::new(Tag::A { href: Href::Page(to.into()) }, "Link").with_text("Go");
    let home = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Nav, "Nav").with_children(vec![link("about"), link("index")])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let about = Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![link("about")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let site = Site {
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
        pages: vec![home, about],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    };
    let mut doc = webcraft_edit::Document::new(site.clone());
    doc.apply(webcraft_edit::Command::EditPage { index: 1, slug: "about-us".into(), title: "About us".into() }).expect("renamed");
    let hrefs: Vec<String> = doc
        .site()
        .pages
        .iter()
        .flat_map(|p| p.body.iter().flat_map(|e| std::iter::once(e).chain(e.children.iter())))
        .filter_map(|e| match &e.tag {
            Tag::A { href: Href::Page(to) } => Some(to.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(hrefs, ["about-us", "index", "about-us"]);
    assert!(webcraft_export::export(doc.site()).is_ok(), "the renamed site still exports");
    assert!(doc.undo());
    assert_eq!(doc.site(), &site);
}

#[test]
fn edit_site_sets_the_name_and_language_in_one_undo_step() {
    let mut doc = Document::new(site());
    for lang in ["en", "fr-CA", "zh-Hant", "de-CH-1996", "fil"] {
        doc.apply(Command::EditSite { name: "New name".into(), lang: lang.into() }).unwrap();
        assert_eq!(doc.site().lang, lang);
    }
    assert_eq!(doc.site().name, "New name");
    assert!(doc.is_dirty());
    assert!(doc.undo());
    assert_eq!(doc.site().lang, "de-CH-1996");
}

#[test]
fn a_breakpoint_id_with_digits_and_dashes_is_accepted() {
    let mut doc = Document::new(site());
    doc.apply(Command::AddBreakpoint { breakpoint: Breakpoint { id: "tablet-2".into(), min_width: 600.0 } }).unwrap();
    assert!(doc.site().breakpoints.iter().any(|b| b.id == "tablet-2"));
}

// ---- drawings (WC-07j) ----

mod drawing {
    use webcraft_edit::{Command, Document};
    use webcraft_model::{Alt, Direction, Element, Layout, Length, Page, Rect, Site, Tag, drawing_ok};
    use webcraft_reflow::propose;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    /// Applies a command that must succeed, and checks the rule for drawn elements still holds.
    fn ok(doc: &mut Document, command: Command) {
        doc.apply(command).expect("the command applies");
        assert_eq!(drawing_ok(doc.site()), Ok(()));
    }

    /// One page with a section "Canvas" at `[0]`, holding three divs A, B, C in a row at 10, 130 and 250.
    fn canvas() -> Document {
        let kids = ["A", "B", "C"].map(|n| Element::new(Tag::Div, n)).to_vec();
        let page = Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Section, "Canvas").with_children(kids)],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        };
        Document::new(Site {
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
            name: "Test".into(),
            lang: "en".into(),
            pages: vec![page],
            breakpoints: vec![],
            tokens: Vec::new(),
            theme: webcraft_model::Theme::default(),
        })
    }

    fn row_rects() -> Vec<Rect> {
        vec![rect(10.0, 10.0, 100.0, 40.0), rect(130.0, 10.0, 100.0, 40.0), rect(250.0, 10.0, 100.0, 40.0)]
    }

    fn drawn_canvas() -> Document {
        let mut doc = canvas();
        ok(&mut doc, Command::Unlayout { path: vec![0], rects: row_rects() });
        doc
    }

    fn canvas_el(doc: &Document) -> &Element {
        &doc.site().pages[0].body[0]
    }

    fn drawn(doc: &Document) -> Vec<Option<Rect>> {
        canvas_el(doc).children.iter().map(|c| c.drawn.clone()).collect()
    }

    fn names(doc: &Document) -> Vec<&str> {
        canvas_el(doc).children.iter().map(|c| c.name.as_str()).collect()
    }

    #[test]
    fn unlayout_makes_the_element_free_and_draws_its_children() {
        let mut doc = canvas();
        let before = doc.site().clone();
        ok(&mut doc, Command::Unlayout { path: vec![0], rects: row_rects() });
        assert_eq!(canvas_el(&doc).layout, Layout::Free);
        assert_eq!(drawn(&doc), row_rects().into_iter().map(Some).collect::<Vec<_>>());
        assert!(doc.undo());
        assert_eq!(doc.site(), &before);
    }

    #[test]
    fn set_layout_from_free_clears_the_drawing() {
        let mut doc = drawn_canvas();
        ok(&mut doc, Command::SetLayout { path: vec![0], layout: Layout::Flow });
        assert_eq!(drawn(&doc), vec![None, None, None]);
        assert!(doc.undo());
        assert_eq!(canvas_el(&doc).layout, Layout::Free);
        assert_eq!(drawn(&doc), row_rects().into_iter().map(Some).collect::<Vec<_>>());
    }

    #[test]
    fn set_drawn_moves_and_resizes_a_child() {
        let mut doc = drawn_canvas();
        ok(&mut doc, Command::SetDrawn { path: vec![0, 1], rect: rect(5.0, 60.0, 80.0, 20.0), group: None });
        assert_eq!(drawn(&doc)[1], Some(rect(5.0, 60.0, 80.0, 20.0)));
        assert!(doc.undo());
        assert_eq!(drawn(&doc)[1], Some(rect(130.0, 10.0, 100.0, 40.0)));
    }

    #[test]
    fn draw_adds_a_box_with_the_first_free_name() {
        let mut doc = drawn_canvas();
        ok(&mut doc, Command::Draw { parent: vec![0], rect: rect(0.0, 100.0, 50.0, 50.0) });
        ok(&mut doc, Command::Draw { parent: vec![0], rect: rect(60.0, 100.0, 50.0, 50.0) });
        assert_eq!(names(&doc), ["A", "B", "C", "Box", "Box 2"]);
        assert_eq!(canvas_el(&doc).children[4].tag, Tag::Div);
        assert_eq!(drawn(&doc)[4], Some(rect(60.0, 100.0, 50.0, 50.0)));
        assert_eq!(doc.selection(), Some(&vec![0, 4]));
        // The first name no sibling has: deleting "Box" frees it again.
        ok(&mut doc, Command::Delete { path: vec![0, 3] });
        ok(&mut doc, Command::Draw { parent: vec![0], rect: rect(0.0, 200.0, 10.0, 10.0) });
        assert_eq!(names(&doc), ["A", "B", "C", "Box 2", "Box"]);
    }

    #[test]
    fn add_into_a_drawing_draws_below_the_lowest_sibling_and_elsewhere_does_not() {
        let mut doc = canvas();
        ok(
            &mut doc,
            Command::Unlayout { path: vec![0], rects: vec![rect(0.0, 0.0, 10.0, 10.0), rect(0.0, 90.0, 10.0, 30.0), rect(0.0, 20.0, 10.0, 10.0)] },
        );
        ok(&mut doc, Command::Add { parent: vec![0], index: 1, element: Element::new(Tag::Div, "New") });
        assert_eq!(drawn(&doc)[1], Some(rect(0.0, 136.0, 160.0, 48.0)), "the largest y + h is 120, plus 16");
        // With no siblings the element is drawn at the top.
        let mut empty = Document::new(Site {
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
            name: "T".into(),
            lang: "en".into(),
            pages: vec![Page {
                slug: "index".into(),
                title: "T".into(),
                body: vec![Element::new(Tag::Div, "Empty")],
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            }],
            breakpoints: vec![],
            tokens: Vec::new(),
            theme: webcraft_model::Theme::default(),
        });
        ok(&mut empty, Command::Unlayout { path: vec![0], rects: vec![] });
        ok(&mut empty, Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::Div, "First") });
        assert_eq!(empty.site().pages[0].body[0].children[0].drawn, Some(rect(0.0, 0.0, 160.0, 48.0)));
        // Outside a drawing nothing is drawn.
        let mut plain = canvas();
        ok(&mut plain, Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::Div, "New") });
        assert_eq!(plain.site().pages[0].body[0].children[0].drawn, None);
    }

    #[test]
    fn duplicate_in_a_drawing_keeps_the_size_and_goes_below() {
        let mut doc = drawn_canvas();
        ok(&mut doc, Command::Duplicate { path: vec![0, 1] });
        assert_eq!(names(&doc), ["A", "B", "B", "C"]);
        assert_eq!(drawn(&doc)[2], Some(rect(0.0, 66.0, 100.0, 40.0)), "50 + 16 below, at the left, 100 by 40 like B");
        assert_eq!(drawn(&doc)[1], Some(rect(130.0, 10.0, 100.0, 40.0)));
        assert!(doc.undo());
        assert_eq!(drawn(&doc).len(), 3);
    }

    #[test]
    fn move_into_a_drawing_draws_the_element_and_out_of_one_clears_it() {
        let mut body = drawn_canvas().site().pages[0].body.clone();
        body.push(Element::new(Tag::Footer, "Foot"));
        let page = Page {
            slug: "index".into(),
            title: "T".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        };
        let mut doc2 = Document::new(Site {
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
            name: "Test".into(),
            lang: "en".into(),
            pages: vec![page],
            breakpoints: vec![],
            tokens: Vec::new(),
            theme: webcraft_model::Theme::default(),
        });
        ok(&mut doc2, Command::Move { path: vec![1], parent: vec![0], index: 1 });
        assert_eq!(doc2.site().pages[0].body[0].children[1].drawn, Some(rect(0.0, 66.0, 160.0, 48.0)));
        // Within the same drawing the rectangle stays.
        ok(&mut doc2, Command::Move { path: vec![0, 1], parent: vec![0], index: 3 });
        assert_eq!(doc2.site().pages[0].body[0].children[3].drawn, Some(rect(0.0, 66.0, 160.0, 48.0)));
        // Out of the drawing it is dropped.
        ok(&mut doc2, Command::Move { path: vec![0, 3], parent: vec![], index: 0 });
        assert_eq!(doc2.site().pages[0].body[0].drawn, None);
        assert_eq!(doc2.site().pages[0].body[0].name, "Foot");
        assert!(doc2.undo());
        assert_eq!(doc2.site().pages[0].body[0].children[3].drawn, Some(rect(0.0, 66.0, 160.0, 48.0)));
    }

    #[test]
    fn apply_proposal_on_three_boxes_in_a_row_gives_a_row_stack_in_drawn_order() {
        let mut doc = drawn_canvas();
        let before = doc.site().clone();
        let proposal = propose((400.0, 100.0), &row_rects()).expect("a row");
        ok(&mut doc, Command::ApplyProposal { path: vec![0], proposal });
        let el = canvas_el(&doc);
        assert!(matches!(&el.layout, Layout::Stack(s) if s.direction == Direction::Row));
        assert_eq!(names(&doc), ["A", "B", "C"]);
        assert_eq!(drawn(&doc), vec![None, None, None]);
        assert!(doc.undo());
        assert_eq!(doc.site(), &before, "undo gives the drawing back exactly");
    }

    #[test]
    fn apply_proposal_with_a_cut_makes_group_divs() {
        let mut doc = canvas();
        let rects = vec![rect(0.0, 0.0, 100.0, 40.0), rect(120.0, 0.0, 100.0, 40.0), rect(0.0, 80.0, 220.0, 40.0)];
        ok(&mut doc, Command::Unlayout { path: vec![0], rects: rects.clone() });
        let proposal = propose((220.0, 120.0), &rects).expect("a cut");
        ok(&mut doc, Command::ApplyProposal { path: vec![0], proposal });
        let el = canvas_el(&doc);
        assert_eq!(names(&doc), ["Row 1", "C"]);
        let group = &el.children[0];
        assert_eq!(group.tag, Tag::Div);
        assert!(matches!(&group.layout, Layout::Stack(s) if s.direction == Direction::Row));
        assert_eq!(group.children.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["A", "B"]);
        assert!(group.drawn.is_none() && group.children.iter().all(|c| c.drawn.is_none()));
        assert!(doc.undo());
        assert_eq!(canvas_el(&doc).layout, Layout::Free);
    }

    #[test]
    fn apply_proposal_gives_an_image_max_of_its_drawn_width() {
        let mut doc = canvas();
        let image = Element::new(Tag::Img { src: "a.png".into(), alt: Alt::Decorative }, "Pic");
        ok(&mut doc, Command::Add { parent: vec![0], index: 3, element: image });
        let rects =
            vec![rect(10.0, 10.0, 100.0, 40.0), rect(130.0, 10.0, 100.0, 40.0), rect(250.0, 10.0, 100.0, 40.0), rect(370.0, 10.0, 200.0, 40.0)];
        ok(&mut doc, Command::Unlayout { path: vec![0], rects: rects.clone() });
        let proposal = propose((600.0, 60.0), &rects).expect("a row");
        ok(&mut doc, Command::ApplyProposal { path: vec![0], proposal });
        let kids = &canvas_el(&doc).children;
        assert_eq!(kids[3].name, "Pic");
        assert_eq!(kids[3].width, Length::Max(200.0));
        assert_eq!(kids[0].width, Length::Max(100.0), "an empty box keeps its drawn width as a cap");
    }

    #[test]
    fn apply_proposal_keeps_the_drawn_size_of_empty_boxes_but_not_of_boxes_with_text() {
        let mut doc = canvas();
        let rects = vec![rect(0.0, 0.0, 100.0, 48.0), rect(120.0, 0.0, 100.0, 48.0), rect(240.0, 0.0, 100.0, 48.0)];
        ok(&mut doc, Command::Unlayout { path: vec![0], rects: rects.clone() });
        ok(&mut doc, Command::SetText { path: vec![0, 1], text: Some("Words".into()), group: None });
        let proposal = propose((340.0, 48.0), &rects).expect("a row");
        ok(&mut doc, Command::ApplyProposal { path: vec![0], proposal });
        let kids = &canvas_el(&doc).children;
        for i in [0, 2] {
            assert_eq!((kids[i].width, kids[i].height), (Length::Max(100.0), Length::Px(48.0)), "empty box {i}");
        }
        assert_eq!((kids[1].width, kids[1].height), (Length::Auto, Length::Auto), "a box with text hugs its text");
    }
}

#[test]
fn next_drawn_rect_is_16_below_the_lowest_drawn_sibling_or_at_the_top() {
    use webcraft_edit::next_drawn_rect;
    use webcraft_model::{Element, Rect, Tag};
    assert_eq!(next_drawn_rect(&[], 160.0, 48.0), Rect { x: 0.0, y: 0.0, w: 160.0, h: 48.0 });
    let mut a = Element::new(Tag::Div, "A");
    a.drawn = Some(Rect { x: 30.0, y: 10.0, w: 20.0, h: 40.0 });
    let plain = Element::new(Tag::Div, "B");
    assert_eq!(next_drawn_rect(&[a, plain], 100.0, 40.0), Rect { x: 0.0, y: 66.0, w: 100.0, h: 40.0 });
}

// ---- colours -------------------------------------------------------------------------------

fn token(id: &str, name: &str, light: Colour, dark: Option<Colour>) -> webcraft_model::Token {
    webcraft_model::Token { id: id.into(), name: name.into(), light, dark, role: Default::default() }
}

fn painted(id: &str) -> Style {
    Style { background: Some(Paint::Token(id.into())), color: Some(Paint::Token(id.into())), font_size: None, ..Default::default() }
}

/// The test site with a `brand` colour, used as the theme's page paint and by the Title and Para.
fn coloured() -> Document {
    let mut doc = Document::new(site());
    doc.apply(Command::AddToken { token: token("brand", "Brand", Colour::rgb(1, 2, 3), None) }).unwrap();
    doc.apply(Command::SetStyle { path: vec![0, 0], style: painted("brand") }).unwrap();
    doc.apply(Command::SetStyle { path: vec![0, 1, 0], style: painted("brand") }).unwrap();
    doc.apply(Command::SetTheme {
        theme: webcraft_model::Theme {
            font: None,
            line_height: None,
            remember: None,
            page: Paint::Token("brand".into()),
            text: Paint::Colour(Colour::WHITE),
        },
    })
    .unwrap();
    doc
}

#[test]
fn add_token_appends_and_undoes() {
    let mut doc = Document::new(site());
    doc.apply(Command::AddToken { token: token("brand", "Brand", Colour::rgb(1, 2, 3), None) }).unwrap();
    doc.apply(Command::AddToken { token: token("ink", "Ink", Colour::rgb(9, 9, 9), Some(Colour::WHITE)) }).unwrap();
    let ids: Vec<&str> = doc.site().tokens.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["brand", "ink"]);
    assert!(doc.undo());
    assert_eq!(doc.site().tokens.len(), 1);
    assert!(doc.undo());
    assert!(doc.site().tokens.is_empty());
}

#[test]
fn set_style_takes_a_token_the_site_has() {
    let doc = coloured();
    assert_eq!(doc.site().pages[0].body[0].children[0].style, painted("brand"));
}

#[test]
fn edit_token_changes_its_colours_and_keeps_the_references() {
    let mut doc = coloured();
    let edited = token("brand", "Brand blue", Colour::rgb(4, 5, 6), Some(Colour::rgb(7, 8, 9)));
    doc.apply(Command::EditToken { id: "brand".into(), token: edited.clone() }).unwrap();
    assert_eq!(doc.site().tokens, vec![edited]);
    assert_eq!(doc.site().pages[0].body[0].children[0].style, painted("brand"));
}

#[test]
fn a_new_token_id_rewrites_every_reference_in_one_undo_step() {
    let mut doc = coloured();
    let before = doc.site().clone();
    doc.apply(Command::EditToken { id: "brand".into(), token: token("accent", "Accent", Colour::rgb(1, 2, 3), None) }).unwrap();
    assert_eq!(doc.site().tokens[0].id, "accent");
    assert_eq!(doc.site().pages[0].body[0].children[0].style, painted("accent"));
    assert_eq!(doc.site().pages[0].body[0].children[1].children[0].style, painted("accent"));
    assert_eq!(doc.site().theme.page, Paint::Token("accent".into()));
    assert_eq!(webcraft_model::tokens_ok(doc.site()), Ok(()));
    assert!(doc.undo());
    assert_eq!(doc.site(), &before, "one undo puts every reference back");
}

#[test]
fn remove_token_takes_an_unused_one() {
    let mut doc = Document::new(site());
    doc.apply(Command::AddToken { token: token("spare", "Spare", Colour::rgb(1, 2, 3), None) }).unwrap();
    doc.apply(Command::RemoveToken { id: "spare".into() }).unwrap();
    assert!(doc.site().tokens.is_empty());
}

#[test]
fn set_theme_sets_both_paints() {
    let mut doc = Document::new(site());
    let theme = webcraft_model::Theme {
        font: None,
        line_height: None,
        remember: None,
        page: Paint::Colour(Colour::rgb(0x12, 0x12, 0x12)),
        text: Paint::Colour(Colour::rgb(0xe8, 0xe8, 0xe8)),
    };
    doc.apply(Command::SetTheme { theme: theme.clone() }).unwrap();
    assert_eq!(doc.site().theme, theme);
    assert!(doc.undo());
    assert_eq!(doc.site().theme, webcraft_model::Theme::default());
}

fn island(source: &str) -> Element {
    Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: source.into() }, "Loop")
}

fn source_at(doc: &Document, path: &[usize]) -> String {
    match &find(&doc.site().pages[0].body, path).tag {
        Tag::Island { source, .. } => source.clone(),
        other => panic!("not an island: {other:?}"),
    }
}

#[test]
fn an_island_is_added_moved_duplicated_and_deleted_like_any_element() {
    let mut doc = Document::new(site());
    doc.apply(Command::Add { parent: vec![0], index: 1, element: island("{a.map(f)}") }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "Loop", "Box", "Last"]);
    assert_eq!(doc.selection(), Some(&vec![0, 1]));
    doc.apply(Command::Duplicate { path: vec![0, 1] }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "Loop", "Loop", "Box", "Last"]);
    assert_eq!(source_at(&doc, &[0, 2]), "{a.map(f)}");
    doc.apply(Command::Move { path: vec![0, 2], parent: vec![0, 3], index: 1 }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "Loop", "Box", "Last"]);
    assert_eq!(source_at(&doc, &[0, 2, 1]), "{a.map(f)}");
    doc.apply(Command::Delete { path: vec![0, 1] }).unwrap();
    assert_eq!(names(&doc.site().pages[0].body[0].children), ["Title", "Box", "Last"]);
}

#[test]
fn set_island_changes_the_source_and_undoes() {
    let mut doc = Document::new(site());
    doc.apply(Command::Add { parent: vec![0], index: 0, element: island("one") }).unwrap();
    doc.apply(Command::SetIsland { path: vec![0, 0], source: "{two}\n  <b/>".into(), group: None }).unwrap();
    assert_eq!(source_at(&doc, &[0, 0]), "{two}\n  <b/>");
    // The syntax stays.
    assert!(matches!(&find(&doc.site().pages[0].body, &[0, 0]).tag, Tag::Island { syntax: IslandSyntax::Jsx, .. }));
    assert!(doc.undo());
    assert_eq!(source_at(&doc, &[0, 0]), "one");
}

#[test]
fn set_page_code_sets_replaces_and_clears_a_pages_code() {
    let mut doc = Document::new(site());
    let code = PageCode { syntax: IslandSyntax::Svelte, source: "<script>let n = 0;</script>\n<!-- webcraft:content -->\n".into() };
    doc.apply(Command::SetPageCode { page: 1, code: Some(code.clone()), group: None }).unwrap();
    assert_eq!(doc.site().pages[1].code, Some(code));
    assert_eq!(doc.site().pages[0].code, None);
    doc.apply(Command::SetPageCode { page: 1, code: None, group: None }).unwrap();
    assert_eq!(doc.site().pages[1].code, None);
    assert!(doc.undo());
    assert!(doc.site().pages[1].code.is_some());
}

#[test]
fn the_commands_are_data_in_the_shape_agents_write() {
    let value = serde_json::json!({"command": "setIsland", "path": [0, 1], "source": "x"});
    assert_eq!(serde_json::from_value::<Command>(value).unwrap(), Command::SetIsland { path: vec![0, 1], source: "x".into(), group: None });
    let value = serde_json::json!({"command": "setPageCode", "page": 0, "code": {"syntax": "vue", "source": "<!-- webcraft:content -->"}});
    assert_eq!(
        serde_json::from_value::<Command>(value).unwrap(),
        Command::SetPageCode { page: 0, code: Some(PageCode { syntax: IslandSyntax::Vue, source: "<!-- webcraft:content -->".into() }), group: None }
    );
}

#[test]
fn typing_in_code_with_one_group_is_one_undo_step() {
    let mut doc = Document::new(site());
    doc.apply(Command::Add { parent: vec![0], index: 0, element: island("") }).unwrap();
    for source in ["{", "{a", "{a}"] {
        doc.apply(Command::SetIsland { path: vec![0, 0], source: source.into(), group: Some(7) }).unwrap();
    }
    assert!(doc.undo());
    assert_eq!(source_at(&doc, &[0, 0]), "");
    let marker = "<!-- webcraft:content -->";
    doc.apply(Command::SetPageCode { page: 1, code: Some(PageCode { syntax: IslandSyntax::Vue, source: marker.into() }), group: None }).unwrap();
    for script in ["<p>", "<p>1</p>"] {
        let source = format!("{script}\n{marker}");
        doc.apply(Command::SetPageCode { page: 1, code: Some(PageCode { syntax: IslandSyntax::Vue, source }), group: Some(8) }).unwrap();
    }
    assert!(doc.undo());
    assert_eq!(doc.site().pages[1].code.as_ref().map(|c| c.source.as_str()), Some(marker));
}
