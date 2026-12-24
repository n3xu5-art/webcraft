//! Each refusal names its reason and leaves the site exactly as it was.

use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{
    Breakpoint, Colour, Element, IslandSyntax, MAX_ISLAND_BYTES, MAX_PAGE_CODE_BYTES, Overrides, Page, PageCode, Paint, Site, Style, Tag, Theme,
    Token,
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

/// Applies `command`, which must be refused: the site, the revision and the dirty flag are
/// unchanged, and the refusal is returned for the test to check.
fn refused(doc: &mut Document, command: Command) -> EditError {
    let before = doc.site().clone();
    let revision = doc.revision();
    let err = doc.apply(command).expect_err("the command should be refused");
    assert_eq!(doc.site(), &before, "a refused command changed the site");
    assert_eq!(doc.revision(), revision, "a refused command changed the revision");
    assert!(!doc.is_dirty(), "a refused command made the document dirty");
    err
}

fn element_with_breakpoint_override(name: &str, id: &str) -> Element {
    let mut el = Element::new(Tag::P, name).with_text("Overridden");
    el.at.insert(id.to_owned(), Overrides::default());
    el
}

#[test]
fn a_path_that_does_not_exist_is_refused() {
    let mut doc = Document::new(site());
    let err = refused(&mut doc, Command::Delete { path: vec![9] });
    assert_eq!(err, EditError::NoElement(vec![9]));
    let err = refused(&mut doc, Command::SetText { path: vec![0, 9], text: None, group: None });
    assert_eq!(err, EditError::NoElement(vec![0, 9]));
    let err = refused(&mut doc, Command::SetTag { path: vec![0, 0, 0], tag: Tag::P });
    assert_eq!(err, EditError::NoElement(vec![0, 0, 0]));
}

#[test]
fn the_page_body_is_refused_where_an_element_is_needed() {
    let mut doc = Document::new(site());
    assert_eq!(refused(&mut doc, Command::Delete { path: vec![] }), EditError::BodyPath);
    assert_eq!(refused(&mut doc, Command::SetName { path: vec![], name: "x".into(), group: None }), EditError::BodyPath);
    assert_eq!(refused(&mut doc, Command::Duplicate { path: vec![] }), EditError::BodyPath);
    assert_eq!(refused(&mut doc, Command::SetOverride { path: vec![], breakpoint: "wide".into(), overrides: None }), EditError::BodyPath);
}

#[test]
fn a_parent_that_does_not_exist_is_refused() {
    let mut doc = Document::new(site());
    let element = Element::new(Tag::P, "New");
    let err = refused(&mut doc, Command::Add { parent: vec![9], index: 0, element });
    assert_eq!(err, EditError::NoElement(vec![9]));
}

#[test]
fn an_index_past_the_end_is_refused() {
    let mut doc = Document::new(site());
    let element = Element::new(Tag::P, "New");
    let err = refused(&mut doc, Command::Add { parent: vec![0], index: 4, element: element.clone() });
    assert_eq!(err, EditError::NoPosition { index: 4, len: 3 });
    let err = refused(&mut doc, Command::Add { parent: vec![], index: 2, element });
    assert_eq!(err, EditError::NoPosition { index: 2, len: 1 });
    // Moving within the same list: the element leaves first, so there are two places, not three.
    let err = refused(&mut doc, Command::Move { path: vec![0, 0], parent: vec![0], index: 3 });
    assert_eq!(err, EditError::NoPosition { index: 3, len: 2 });
}

#[test]
fn moving_an_element_into_itself_or_its_children_is_refused() {
    let mut doc = Document::new(site());
    assert_eq!(refused(&mut doc, Command::Move { path: vec![0, 1], parent: vec![0, 1], index: 0 }), EditError::MoveIntoItself);
    assert_eq!(refused(&mut doc, Command::Move { path: vec![0], parent: vec![0, 1], index: 0 }), EditError::MoveIntoItself);
    assert_eq!(refused(&mut doc, Command::Move { path: vec![0, 1], parent: vec![0, 1, 0], index: 0 }), EditError::MoveIntoItself);
}

#[test]
fn moving_into_a_parent_that_does_not_exist_is_refused() {
    let mut doc = Document::new(site());
    let err = refused(&mut doc, Command::Move { path: vec![0, 0], parent: vec![0, 9], index: 0 });
    assert_eq!(err, EditError::NoElement(vec![0, 9]));
}

#[test]
fn a_bad_page_name_is_refused() {
    let mut doc = Document::new(site());
    for slug in ["", "About", "two words", "under_score", "café"] {
        let page = Page {
            slug: slug.into(),
            title: String::new(),
            body: vec![],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        };
        let err = refused(&mut doc, Command::AddPage { index: 0, page });
        assert_eq!(err, EditError::BadSlug(slug.into()));
        let err = refused(&mut doc, Command::EditPage { index: 1, slug: slug.into(), title: String::new() });
        assert_eq!(err, EditError::BadSlug(slug.into()));
    }
}

#[test]
fn a_page_name_used_by_another_page_is_refused() {
    let mut doc = Document::new(site());
    let page = Page {
        slug: "about".into(),
        title: String::new(),
        body: vec![],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    assert_eq!(refused(&mut doc, Command::AddPage { index: 0, page }), EditError::DuplicateSlug("about".into()));
    let err = refused(&mut doc, Command::EditPage { index: 0, slug: "about".into(), title: String::new() });
    assert_eq!(err, EditError::DuplicateSlug("about".into()));
}

#[test]
fn a_page_index_that_does_not_exist_is_refused() {
    let mut doc = Document::new(site());
    let page = Page {
        slug: "news".into(),
        title: String::new(),
        body: vec![],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    assert_eq!(refused(&mut doc, Command::AddPage { index: 3, page }), EditError::NoPosition { index: 3, len: 2 });
    assert_eq!(refused(&mut doc, Command::EditPage { index: 2, slug: "x".into(), title: String::new() }), EditError::NoPage(2));
    assert_eq!(refused(&mut doc, Command::RemovePage { index: 2 }), EditError::NoPage(2));
    assert_eq!(refused(&mut doc, Command::MovePage { from: 0, to: 2 }), EditError::NoPage(2));
    assert_eq!(refused(&mut doc, Command::MovePage { from: 5, to: 0 }), EditError::NoPage(5));
}

#[test]
fn the_last_page_cannot_be_removed() {
    let only = Page {
        slug: "only".into(),
        title: String::new(),
        body: vec![],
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
    assert_eq!(refused(&mut doc, Command::RemovePage { index: 0 }), EditError::LastPage);
}

#[test]
fn a_breakpoint_id_in_use_is_refused() {
    let mut doc = Document::new(site());
    let breakpoint = Breakpoint { id: "wide".into(), min_width: 1200.0 };
    assert_eq!(refused(&mut doc, Command::AddBreakpoint { breakpoint }), EditError::BreakpointExists("wide".into()));
}

#[test]
fn a_breakpoint_that_does_not_exist_is_refused() {
    let mut doc = Document::new(site());
    assert_eq!(refused(&mut doc, Command::EditBreakpoint { id: "huge".into(), min_width: 1.0 }), EditError::NoBreakpoint("huge".into()));
    assert_eq!(refused(&mut doc, Command::RemoveBreakpoint { id: "huge".into() }), EditError::NoBreakpoint("huge".into()));
    let overrides = Some(Overrides::default());
    let err = refused(&mut doc, Command::SetOverride { path: vec![0, 0], breakpoint: "huge".into(), overrides });
    assert_eq!(err, EditError::NoBreakpoint("huge".into()));
}

#[test]
fn a_width_that_is_not_a_finite_number_of_zero_or_more_is_refused() {
    let mut doc = Document::new(site());
    for width in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let breakpoint = Breakpoint { id: "new".into(), min_width: width };
        assert_eq!(refused(&mut doc, Command::AddBreakpoint { breakpoint }), EditError::BadWidth);
        assert_eq!(refused(&mut doc, Command::EditBreakpoint { id: "wide".into(), min_width: width }), EditError::BadWidth);
    }
}

#[test]
fn removing_a_breakpoint_an_element_overrides_is_refused_naming_the_element_and_page() {
    let mut home = site();
    home.pages[0].body[0].children[1].at.insert("wide".into(), Overrides::default());
    let mut doc = Document::new(home);
    let err = refused(&mut doc, Command::RemoveBreakpoint { id: "wide".into() });
    assert_eq!(err, EditError::Overridden { breakpoint: "wide".into(), element: "Box".into(), page: "index".into() });
}

#[test]
fn the_first_overriding_element_in_document_order_is_named() {
    let mut home = site();
    home.pages[0].body[0].children[2].at.insert("wide".into(), Overrides::default());
    home.pages[0].body[0].children[0].children.push(element_with_breakpoint_override("Deep", "wide"));
    home.pages[1].body[0].at.insert("wide".into(), Overrides::default());
    let mut doc = Document::new(home);
    // Document order is Content, Title, Deep (Title's child), Box, Para, Last, so "Deep" comes
    // before "Last" even though "Last" was added to the list first.
    let err = refused(&mut doc, Command::RemoveBreakpoint { id: "wide".into() });
    assert_eq!(err, EditError::Overridden { breakpoint: "wide".into(), element: "Deep".into(), page: "index".into() });
}

#[test]
fn a_move_refused_for_its_position_leaves_the_element_in_place() {
    // The element is taken out before the position is used, so a refusal must put nothing away.
    let mut doc = Document::new(site());
    let err = refused(&mut doc, Command::Move { path: vec![0, 0], parent: vec![0, 1], index: 5 });
    assert_eq!(err, EditError::NoPosition { index: 5, len: 1 });
}

#[test]
fn a_page_with_links_to_it_is_not_removed() {
    let mut s = site();
    s.pages[0].body.push(Element::new(Tag::A { href: webcraft_model::Href::Page("about".into()) }, "To about").with_text("About"));
    let mut doc = Document::new(s);
    let err = refused(&mut doc, Command::RemovePage { index: 1 });
    assert_eq!(err, EditError::Linked { page: "about".into(), element: "To about".into(), from: "index".into() });
}

#[test]
fn a_site_needs_a_name() {
    let mut doc = Document::new(site());
    for name in ["", "   ", "\t\n"] {
        assert_eq!(refused(&mut doc, Command::EditSite { name: name.into(), lang: "en".into() }), EditError::EmptySiteName);
    }
    assert_eq!(EditError::EmptySiteName.to_string(), "a site needs a name");
}

#[test]
fn a_language_that_is_not_a_plausible_tag_is_refused() {
    let mut doc = Document::new(site());
    let long = format!("a{}", "b".repeat(35));
    for lang in ["", "e", "1en", "-en", "en-", "en--GB", "en_GB", "en GB", "français", "english", "en-toolongsubtag", long.as_str()] {
        assert_eq!(refused(&mut doc, Command::EditSite { name: "Test".into(), lang: lang.into() }), EditError::BadLanguage(lang.into()), "{lang:?}");
    }
    assert_eq!(EditError::BadLanguage("english".into()).to_string(), "\"english\" isn't a language tag like en, fr-CA or zh-Hant");
}

#[test]
fn a_breakpoint_id_that_is_not_a_page_style_name_is_refused() {
    let mut doc = Document::new(site());
    for id in ["", "Wide", "two words", "tab_let", "ünï"] {
        let breakpoint = Breakpoint { id: id.into(), min_width: 600.0 };
        assert_eq!(refused(&mut doc, Command::AddBreakpoint { breakpoint }), EditError::BadBreakpointId(id.into()), "{id:?}");
    }
}

// ---- drawings (WC-07j) ----

mod drawing {
    use super::{refused, site};
    use webcraft_edit::{Command, Document, EditError};
    use webcraft_model::{Element, Layout, Overrides, Rect, Tag, drawing_ok};
    use webcraft_reflow::{Item, MAX_DEPTH, Proposal};

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    fn ok_rect() -> Rect {
        rect(0.0, 0.0, 10.0, 10.0)
    }

    /// The test site with its "Content" element (`[0]`, three children) a drawing.
    fn drawn() -> Document {
        let mut doc = Document::new(site());
        let rects = vec![ok_rect(), rect(20.0, 0.0, 10.0, 10.0), rect(40.0, 0.0, 10.0, 10.0)];
        doc.apply(Command::Unlayout { path: vec![0], rects }).expect("unlayout applies");
        assert_eq!(drawing_ok(doc.site()), Ok(()));
        doc.mark_saved();
        doc
    }

    fn proposal(items: Vec<Item>) -> Proposal {
        Proposal { layout: Layout::Flow, items, notes: vec![] }
    }

    fn child(index: usize) -> Item {
        Item::Child { index, width: webcraft_model::Length::Auto, height: webcraft_model::Length::Auto }
    }

    #[test]
    fn unlayout_needs_one_rectangle_per_child() {
        let mut doc = Document::new(site());
        let err = refused(&mut doc, Command::Unlayout { path: vec![0], rects: vec![ok_rect()] });
        assert_eq!(err, EditError::WrongCount { expected: 3, got: 1 });
    }

    #[test]
    fn unlayout_refuses_a_bad_rectangle() {
        for bad in [rect(0.0, 0.0, 0.0, 5.0), rect(f64::NAN, 0.0, 5.0, 5.0), rect(0.0, 0.0, 5.0, f64::INFINITY), rect(100_001.0, 0.0, 5.0, 5.0)] {
            let mut doc = Document::new(site());
            let err = refused(&mut doc, Command::Unlayout { path: vec![0], rects: vec![ok_rect(), ok_rect(), bad] });
            assert_eq!(err, EditError::BadRect);
        }
    }

    #[test]
    fn unlayout_refuses_an_element_with_layout_overrides() {
        let mut doc = Document::new(site());
        doc.apply(Command::SetOverride {
            path: vec![0],
            breakpoint: "wide".into(),
            overrides: Some(Overrides { layout: Some(Layout::Flow), width: None }),
        })
        .expect("override applies");
        doc.mark_saved();
        let err = refused(&mut doc, Command::Unlayout { path: vec![0], rects: vec![ok_rect(); 3] });
        assert_eq!(err, EditError::HasLayoutOverrides("wide".into()));
        assert_eq!(err.to_string(), "clear its layout at \"wide\" first");
    }

    #[test]
    fn free_is_not_a_layout_to_choose_or_a_layout_at_a_breakpoint() {
        let mut doc = Document::new(site());
        assert_eq!(refused(&mut doc, Command::SetLayout { path: vec![0], layout: Layout::Free }), EditError::FreeNeedsRects);
        let free = Some(Overrides { layout: Some(Layout::Free), width: None });
        assert_eq!(
            refused(&mut doc, Command::SetOverride { path: vec![0], breakpoint: "wide".into(), overrides: free }),
            EditError::FreeAtBreakpoint
        );
    }

    #[test]
    fn a_drawing_takes_no_layout_at_a_breakpoint() {
        let mut doc = drawn();
        let flow = Some(Overrides { layout: Some(Layout::Flow), width: None });
        let err = refused(&mut doc, Command::SetOverride { path: vec![0], breakpoint: "wide".into(), overrides: flow });
        assert_eq!(err, EditError::DrawingAtBreakpoint("wide".into()));
        // A width at a breakpoint is fine.
        let width = Some(Overrides { layout: None, width: Some(webcraft_model::Length::Px(300.0)) });
        doc.apply(Command::SetOverride { path: vec![0], breakpoint: "wide".into(), overrides: width }).expect("a width override applies");
    }

    #[test]
    fn set_drawn_and_draw_need_a_drawing_and_a_good_rectangle() {
        let mut doc = Document::new(site());
        assert_eq!(refused(&mut doc, Command::SetDrawn { path: vec![0, 0], rect: ok_rect(), group: None }), EditError::NotDrawn);
        assert_eq!(
            refused(&mut doc, Command::SetDrawn { path: vec![0], rect: ok_rect(), group: None }),
            EditError::NotDrawn,
            "its parent is the body"
        );
        assert_eq!(refused(&mut doc, Command::Draw { parent: vec![0], rect: ok_rect() }), EditError::NotDrawn);
        assert_eq!(refused(&mut doc, Command::Draw { parent: vec![], rect: ok_rect() }), EditError::NotDrawn);
        assert_eq!(refused(&mut doc, Command::Draw { parent: vec![9], rect: ok_rect() }), EditError::NoElement(vec![9]));
        let mut doc = drawn();
        let bad = rect(0.0, 0.0, -1.0, 5.0);
        assert_eq!(refused(&mut doc, Command::SetDrawn { path: vec![0, 0], rect: bad.clone(), group: None }), EditError::BadRect);
        assert_eq!(refused(&mut doc, Command::Draw { parent: vec![0], rect: bad }), EditError::BadRect);
        assert_eq!(refused(&mut doc, Command::SetDrawn { path: vec![0, 7], rect: ok_rect(), group: None }), EditError::NoElement(vec![0, 7]));
    }

    #[test]
    fn apply_proposal_needs_a_drawing() {
        let mut doc = Document::new(site());
        let p = proposal(vec![child(0), child(1), child(2)]);
        assert_eq!(refused(&mut doc, Command::ApplyProposal { path: vec![0], proposal: p }), EditError::NotDrawn);
    }

    #[test]
    fn apply_proposal_refuses_one_that_does_not_use_each_child_once() {
        let mut doc = drawn();
        for items in [
            vec![child(0), child(1)],
            vec![child(0), child(1), child(2), child(2)],
            vec![child(0), child(0), child(2)],
            vec![child(0), child(1), child(3)],
        ] {
            let err = refused(&mut doc, Command::ApplyProposal { path: vec![0], proposal: proposal(items) });
            assert_eq!(err, EditError::StaleProposal);
        }
        let free = Proposal { layout: Layout::Free, items: vec![child(0), child(1), child(2)], notes: vec![] };
        assert_eq!(refused(&mut doc, Command::ApplyProposal { path: vec![0], proposal: free }), EditError::StaleProposal);
        assert_eq!(EditError::StaleProposal.to_string(), "the drawing changed since this proposal was made; lay it out again");
    }

    #[test]
    fn apply_proposal_refuses_groups_nested_too_deep() {
        let mut doc = drawn();
        let nested = |levels: usize| {
            let mut inner = proposal(vec![child(0), child(1), child(2)]);
            for _ in 0..levels {
                let group = Item::Group {
                    name: "G".into(),
                    rect: ok_rect(),
                    width: webcraft_model::Length::Auto,
                    height: webcraft_model::Length::Auto,
                    proposal: inner,
                };
                inner = proposal(vec![group]);
            }
            inner
        };
        let err = refused(&mut doc, Command::ApplyProposal { path: vec![0], proposal: nested(MAX_DEPTH + 1) });
        assert_eq!(err, EditError::StaleProposal);
        doc.apply(Command::ApplyProposal { path: vec![0], proposal: nested(MAX_DEPTH) }).expect("the limit itself is allowed");
        assert_eq!(drawing_ok(doc.site()), Ok(()));
    }

    #[test]
    fn an_added_element_that_breaks_the_rule_is_refused_whole() {
        let mut doc = Document::new(site());
        // A drawing whose children have no rectangles: nothing in the command's own checks sees it,
        // the rule on the finished site does.
        let bad = Element::new(Tag::Div, "Bad").with_layout(Layout::Free).with_children(vec![Element::new(Tag::P, "Kid")]);
        let err = refused(&mut doc, Command::Add { parent: vec![0], index: 0, element: bad });
        assert!(matches!(err, EditError::Drawing(_)), "{err:?}");
        assert!(err.to_string().contains("\"Kid\" on page \"index\" is inside a drawing but has no drawn rectangle"), "{err}");
    }
}

// ---- colours -------------------------------------------------------------------------------

fn token(id: &str, name: &str) -> Token {
    Token { id: id.into(), name: name.into(), light: Colour::rgb(1, 2, 3), dark: None, role: Default::default() }
}

/// The site with a `brand` colour used by the page theme and by `Title` on the first page.
fn with_brand() -> Document {
    let mut doc = Document::new(site());
    doc.apply(Command::AddToken { token: token("brand", "Brand") }).unwrap();
    doc.apply(Command::SetTheme {
        theme: Theme { font: None, line_height: None, remember: None, page: Paint::Token("brand".into()), text: Paint::Colour(Colour::WHITE) },
    })
    .unwrap();
    doc.mark_saved();
    doc
}

fn using(id: &str) -> Style {
    Style { background: None, color: Some(Paint::Token(id.into())), font_size: None, ..Default::default() }
}

#[test]
fn a_bad_or_repeated_token_id_or_an_empty_name_is_refused() {
    let mut doc = with_brand();
    for id in ["", "Brand", "two words", "a_b", "é"] {
        assert_eq!(refused(&mut doc, Command::AddToken { token: token(id, "X") }), EditError::BadTokenId(id.into()), "{id:?}");
    }
    assert_eq!(refused(&mut doc, Command::AddToken { token: token("brand", "Again") }), EditError::TokenExists("brand".into()));
    assert_eq!(refused(&mut doc, Command::AddToken { token: token("ink", "  ") }), EditError::EmptyTokenName);
    assert_eq!(EditError::TokenExists("brand".into()).to_string(), "a colour or font with the id \"brand\" already exists");
}

#[test]
fn editing_a_token_that_is_not_there_or_into_another_id_is_refused() {
    let mut doc = with_brand();
    doc.apply(Command::AddToken { token: token("ink", "Ink") }).unwrap();
    doc.mark_saved();
    assert_eq!(refused(&mut doc, Command::EditToken { id: "gone".into(), token: token("gone", "X") }), EditError::NoToken("gone".into()));
    assert_eq!(refused(&mut doc, Command::EditToken { id: "ink".into(), token: token("brand", "Ink") }), EditError::TokenExists("brand".into()));
    assert_eq!(refused(&mut doc, Command::EditToken { id: "ink".into(), token: token("Ink!", "Ink") }), EditError::BadTokenId("Ink!".into()));
    assert_eq!(refused(&mut doc, Command::EditToken { id: "ink".into(), token: token("ink", "") }), EditError::EmptyTokenName);
}

#[test]
fn removing_a_token_that_is_not_there_is_refused() {
    let mut doc = with_brand();
    assert_eq!(refused(&mut doc, Command::RemoveToken { id: "gone".into() }), EditError::NoToken("gone".into()));
}

#[test]
fn a_token_the_theme_uses_cannot_be_removed() {
    let mut doc = with_brand();
    let err = refused(&mut doc, Command::RemoveToken { id: "brand".into() });
    assert_eq!(err, EditError::TokenUsed { token: "brand".into(), element: "the page theme".into(), page: String::new() });
    assert_eq!(err.to_string(), "colour \"brand\" can't be removed: the page theme still uses it");
}

#[test]
fn a_token_an_element_uses_cannot_be_removed_and_the_first_user_is_named() {
    let mut doc = with_brand();
    doc.apply(Command::SetTheme { theme: Theme::default() }).unwrap();
    doc.apply(Command::SetStyle { path: vec![0, 2], style: using("brand") }).unwrap();
    doc.apply(Command::SetStyle { path: vec![0, 0], style: using("brand") }).unwrap();
    doc.mark_saved();
    let err = refused(&mut doc, Command::RemoveToken { id: "brand".into() });
    assert_eq!(err, EditError::TokenUsed { token: "brand".into(), element: "Title".into(), page: "index".into() }, "the first in document order");
    assert_eq!(err.to_string(), "colour \"brand\" can't be removed: element \"Title\" on page \"index\" still uses it");
}

#[test]
fn a_paint_naming_a_missing_token_is_refused() {
    let mut doc = Document::new(site());
    assert_eq!(refused(&mut doc, Command::SetStyle { path: vec![0, 0], style: using("gone") }), EditError::NoToken("gone".into()));
    let theme = Theme { font: None, line_height: None, remember: None, page: Paint::Token("gone".into()), text: Paint::Colour(Colour::WHITE) };
    assert_eq!(refused(&mut doc, Command::SetTheme { theme }), EditError::NoToken("gone".into()));
    // An element that arrives carrying such a paint is refused too, whichever command brings it.
    let mut element = Element::new(Tag::P, "New");
    element.style = using("gone");
    assert_eq!(refused(&mut doc, Command::Add { parent: vec![0], index: 0, element: element.clone() }), EditError::NoToken("gone".into()));
    let page = Page {
        slug: "more".into(),
        title: "More".into(),
        body: vec![element],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    assert_eq!(refused(&mut doc, Command::AddPage { index: 0, page }), EditError::NoToken("gone".into()));
}

// ---- what each element may hold (WC-10a) ----

mod content {
    use super::{refused, site};
    use webcraft_edit::{Command, Document, EditError};
    use webcraft_model::{Element, Layout, Length, Page, Rect, Site, Tag, content_ok};
    use webcraft_reflow::{Item, Proposal};

    /// A list of two items, then a paragraph, in a page body.
    fn listed() -> Document {
        let list = Element::new(Tag::Ul, "Menu")
            .with_children(vec![Element::new(Tag::Li, "First").with_text("a"), Element::new(Tag::Li, "Second").with_text("b")]);
        let page = Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![list, Element::new(Tag::P, "Para").with_text("c")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        };
        Document::new(Site { pages: vec![page], ..site() })
    }

    /// The error's sentence; the status line shows the whole error, which names the page.
    fn sentence(err: EditError) -> String {
        match err {
            EditError::Content(e) => {
                assert_eq!(EditError::Content(e.clone()).to_string(), e.to_string());
                e.why
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_div_cannot_be_added_to_a_paragraph() {
        let mut doc = Document::new(site());
        let err = refused(&mut doc, Command::Add { parent: vec![0, 2], index: 0, element: Element::new(Tag::Div, "Card") });
        assert_eq!(sentence(err), "\"Card\" (a div) can't be inside a paragraph: a paragraph holds only text, links, buttons and images");
        assert_eq!(content_ok(doc.site()), Ok(()));
    }

    #[test]
    fn a_list_item_cannot_be_moved_out_of_its_list() {
        let mut doc = listed();
        let err = refused(&mut doc, Command::Move { path: vec![0, 1], parent: vec![], index: 0 });
        assert_eq!(sentence(err), "\"Second\" (a list item) can't be inside the page body: a list item goes directly inside a list");
        // Into a paragraph, the paragraph's own rule says it.
        let err = refused(&mut doc, Command::Move { path: vec![0, 0], parent: vec![1], index: 0 });
        assert!(sentence(err).ends_with("a list item goes directly inside a list"));
    }

    #[test]
    fn a_lists_item_cannot_become_a_div_and_a_paragraph_cannot_become_a_list() {
        let mut doc = listed();
        let err = refused(&mut doc, Command::SetTag { path: vec![0, 0], tag: Tag::Div });
        assert_eq!(sentence(err), "\"First\" (a div) can't be inside a list: a list holds only list items");
        // The list itself becoming a div leaves list items in a div.
        let err = refused(&mut doc, Command::SetTag { path: vec![0], tag: Tag::Div });
        assert_eq!(sentence(err), "\"First\" (a list item) can't be inside a div: a list item goes directly inside a list");
        // An element with text can't become one that holds none.
        let err = refused(&mut doc, Command::SetTag { path: vec![1], tag: Tag::Ul });
        assert_eq!(sentence(err), "\"Para\" (a list) can't have text of its own: a list holds only list items");
    }

    #[test]
    fn a_duplicate_and_a_new_page_are_checked_too() {
        let mut doc = listed();
        doc.apply(Command::Duplicate { path: vec![0, 0] }).expect("a copy of a list item stays in its list");
        let bad = Page {
            slug: "more".into(),
            title: "More".into(),
            body: vec![Element::new(Tag::Li, "Stray")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        };
        doc.mark_saved();
        let err = refused(&mut doc, Command::AddPage { index: 1, page: bad });
        assert!(err.to_string().starts_with("\"Stray\" (a list item) can't be inside the page body"), "{err}");
        assert!(err.to_string().ends_with("(on page \"more\")"), "{err}");
    }

    #[test]
    fn a_reflow_proposal_that_would_put_a_group_in_a_list_is_refused() {
        let list =
            Element::new(Tag::Ul, "Menu").with_children(vec![Element::new(Tag::Li, "A").with_text("a"), Element::new(Tag::Li, "B").with_text("b")]);
        let page = Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![list],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        };
        let mut doc = Document::new(Site { pages: vec![page], ..site() });
        let rects = vec![Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 }, Rect { x: 20.0, y: 0.0, w: 10.0, h: 10.0 }];
        doc.apply(Command::Unlayout { path: vec![0], rects }).expect("a list can be drawn on");
        doc.mark_saved();
        let child = |index| Item::Child { index, width: Length::Auto, height: Length::Auto };
        let group = Item::Group {
            name: "Row".into(),
            rect: Rect { x: 0.0, y: 0.0, w: 30.0, h: 10.0 },
            width: Length::Auto,
            height: Length::Auto,
            proposal: Proposal { layout: Layout::Flow, items: vec![child(0), child(1)], notes: vec![] },
        };
        let proposal = Proposal { layout: Layout::Flow, items: vec![group], notes: vec![] };
        let err = refused(&mut doc, Command::ApplyProposal { path: vec![0], proposal });
        assert_eq!(sentence(err), "\"Row\" (a div) can't be inside a list: a list holds only list items");
        // The same two items without the group are fine.
        let proposal = Proposal { layout: Layout::Flow, items: vec![child(0), child(1)], notes: vec![] };
        doc.apply(Command::ApplyProposal { path: vec![0], proposal }).expect("items stay in the list");
    }
}

fn island(source: &str) -> Element {
    Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: source.into() }, "Loop")
}

/// The test site with `first` as the first child of the main element (path `[0, 0]`).
fn doc_with(first: Element) -> Document {
    let mut site = site();
    site.pages[0].body[0].children.insert(0, first);
    Document::new(site)
}

#[test]
fn set_island_on_another_element_is_refused() {
    let mut doc = Document::new(site());
    let err = refused(&mut doc, Command::SetIsland { path: vec![0, 0], source: "x".into(), group: None });
    assert_eq!(err, EditError::NotAnIsland(vec![0, 0]));
    assert!(err.to_string().contains("not a piece of code"));
    assert_eq!(refused(&mut doc, Command::SetIsland { path: vec![9], source: "x".into(), group: None }), EditError::NoElement(vec![9]));
}

#[test]
fn island_source_over_the_cap_is_refused_by_add_and_set_island() {
    let long = "a".repeat(MAX_ISLAND_BYTES + 1);
    let mut doc = Document::new(site());
    let err = refused(&mut doc, Command::Add { parent: vec![0], index: 0, element: island(&long) });
    assert!(matches!(err, EditError::Code(_)), "{err:?}");
    let mut doc = doc_with(island("x"));
    let err = refused(&mut doc, Command::SetIsland { path: vec![0, 0], source: long, group: None });
    assert!(matches!(&err, EditError::Code(c) if c.why.contains("65536")), "{err:?}");
}

#[test]
fn an_island_with_text_or_children_is_refused_however_it_is_made() {
    let mut doc = Document::new(site());
    let with_text = island("x").with_text("hello");
    assert!(matches!(refused(&mut doc, Command::Add { parent: vec![0], index: 0, element: with_text }), EditError::Content(_)));
    let with_kids = island("x").with_children(vec![Element::new(Tag::P, "")]);
    assert!(matches!(refused(&mut doc, Command::Add { parent: vec![0], index: 0, element: with_kids }), EditError::Content(_)));
    // A paragraph with text can't become an island and keep it.
    assert!(matches!(
        refused(&mut doc, Command::SetTag { path: vec![0, 2], tag: Tag::Island { syntax: IslandSyntax::Jsx, source: String::new() } }),
        EditError::Content(_)
    ));
    let mut doc = doc_with(island("x"));
    assert!(matches!(refused(&mut doc, Command::SetText { path: vec![0, 0], text: Some("t".into()), group: None }), EditError::Content(_)));
    let into = Command::Add { parent: vec![0, 0], index: 0, element: Element::new(Tag::P, "") };
    assert!(matches!(refused(&mut doc, into), EditError::Content(_)));
}

#[test]
fn an_island_in_an_image_is_refused() {
    let img = Element::new(Tag::Img { src: "a.png".into(), alt: webcraft_model::Alt::Decorative }, "Pic");
    let mut doc = doc_with(img);
    let err = refused(&mut doc, Command::Add { parent: vec![0, 0], index: 0, element: island("x") });
    assert!(matches!(err, EditError::Content(_)), "{err:?}");
}

#[test]
fn page_code_needs_its_page_one_marker_line_and_the_cap() {
    let mut doc = Document::new(site());
    let code = |source: &str| Some(PageCode { syntax: IslandSyntax::Jsx, source: source.into() });
    assert_eq!(refused(&mut doc, Command::SetPageCode { page: 9, code: code("{/* webcraft:content */}"), group: None }), EditError::NoPage(9));
    let err = refused(&mut doc, Command::SetPageCode { page: 0, code: code("no marker"), group: None });
    assert!(matches!(&err, EditError::Code(c) if c.why.contains("exactly one line") && c.page == "index"), "{err:?}");
    let two = "{/* webcraft:content */}\n{/* webcraft:content */}";
    assert!(matches!(refused(&mut doc, Command::SetPageCode { page: 0, code: code(two), group: None }), EditError::Code(_)));
    // The marker of another syntax is not this one's.
    assert!(matches!(refused(&mut doc, Command::SetPageCode { page: 0, code: code("<!-- webcraft:content -->"), group: None }), EditError::Code(_)));
    let long = format!("{{/* webcraft:content */}}\n{}", "a".repeat(MAX_PAGE_CODE_BYTES));
    let err = refused(&mut doc, Command::SetPageCode { page: 0, code: code(&long), group: None });
    assert!(matches!(&err, EditError::Code(c) if c.why.contains("1048576")), "{err:?}");
}

#[test]
fn add_page_with_bad_code_is_refused() {
    let mut doc = Document::new(site());
    let page = Page {
        slug: "news".into(),
        title: "News".into(),
        body: vec![],
        code: Some(PageCode { syntax: IslandSyntax::Astro, source: "---\n---\n".into() }),
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    assert!(matches!(refused(&mut doc, Command::AddPage { index: 2, page }), EditError::Code(_)));
}

// ---- WC-17b: a details and its summary ----

fn disclosure() -> Element {
    Element::new(Tag::Details, "Question")
        .with_children(vec![Element::new(Tag::Summary, "Label").with_text("When?"), Element::new(Tag::P, "Answer").with_text("At nine.")])
}

#[test]
fn a_details_is_added_with_its_summary_and_not_without_one() {
    let mut doc = Document::new(site());
    let mut added = Document::new(site());
    added.apply(Command::Add { parent: vec![0], index: 0, element: disclosure() }).expect("a details with its summary is added");
    let why = refused(&mut doc, Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::Details, "Bare") }).to_string();
    assert!(why.contains("doesn't start with a summary"), "{why}");
    let why = refused(&mut doc, Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::Summary, "Loose").with_text("x") }).to_string();
    assert!(why.contains("a summary goes directly inside a details"), "{why}");
}

#[test]
fn the_summary_cannot_be_deleted_moved_or_retagged_away_from_the_start_of_its_details() {
    let mut with = site();
    with.pages[0].body[0].children.insert(0, disclosure());
    let mut doc = Document::new(with);
    let why = refused(&mut doc, Command::Delete { path: vec![0, 0, 0] }).to_string();
    assert!(why.contains("doesn't start with a summary"), "{why}");
    let why = refused(&mut doc, Command::Move { path: vec![0, 0, 0], parent: vec![0], index: 0 }).to_string();
    assert!(why.contains("a summary goes directly inside a details"), "{why}");
    let why = refused(&mut doc, Command::SetTag { path: vec![0, 0, 0], tag: Tag::P }).to_string();
    assert!(why.contains("doesn't start with a summary"), "{why}");
    // The paragraph can't come before it either.
    let why = refused(&mut doc, Command::Move { path: vec![0, 0, 1], parent: vec![0, 0], index: 0 }).to_string();
    assert!(why.contains("doesn't start with a summary"), "{why}");
}

// ---- WC-13a: forms ----

/// Like `refused`, for a document that has been changed already: the refusal changes nothing more.
fn refused_now(doc: &mut Document, command: Command) -> EditError {
    let before = doc.site().clone();
    let revision = doc.revision();
    let err = doc.apply(command).expect_err("the command should be refused");
    assert_eq!(doc.site(), &before, "a refused command changed the site");
    assert_eq!(doc.revision(), revision, "a refused command changed the revision");
    err
}

fn contact_form() -> Element {
    let mut email = Tag::Input {
        kind: webcraft_model::InputKind::Email,
        name: "email".into(),
        id: Some("email".into()),
        required: false,
        placeholder: None,
        value: None,
        min: None,
        max: None,
        from: None,
    };
    if let Tag::Input { required, .. } = &mut email {
        *required = true;
    }
    Element::new(Tag::Form { action: "/contact".into(), flow: None }, "Contact").with_children(vec![
        Element::new(Tag::Label { control: Some("email".into()) }, "Email label").with_text("Email"),
        Element::new(email, "Email"),
        Element::new(Tag::Submit, "Send").with_text("Send"),
    ])
}

#[test]
fn a_form_is_added_and_its_fields_are_changed_by_set_tag() {
    let mut doc = Document::new(site());
    doc.apply(Command::Add { parent: vec![0], index: 0, element: contact_form() }).expect("a labelled form is added");
    // The action is a path.
    doc.apply(Command::SetTag { path: vec![0, 0], tag: Tag::Form { action: "/send".into(), flow: None } }).expect("a path is an action");
    let why = refused_now(&mut doc, Command::SetTag { path: vec![0, 0], tag: Tag::Form { action: "https://elsewhere.example/".into(), flow: None } })
        .to_string();
    assert!(why.contains("isn't a path on this site's server"), "{why}");
    // The label points at the field's id, so the id can't be taken from the field, or used by another, while it does.
    let mut email = doc.site().pages[0].body[0].children[0].children[1].tag.clone();
    if let Tag::Input { id, .. } = &mut email {
        *id = None;
    }
    let why = refused_now(&mut doc, Command::SetTag { path: vec![0, 0, 1], tag: email }).to_string();
    assert!(why.contains("no control of its form"), "{why}");
    // Nor can the field be deleted out from under the label: the label is changed first.
    let why = refused_now(&mut doc, Command::Delete { path: vec![0, 0, 1] }).to_string();
    assert!(why.contains("no control of its form"), "{why}");
    doc.apply(Command::SetTag { path: vec![0, 0, 0], tag: Tag::Label { control: None } }).expect("the label stops pointing");
    doc.apply(Command::Delete { path: vec![0, 0, 1] }).expect("and then the field goes");
}

#[test]
fn a_form_cannot_be_put_inside_a_form_and_a_field_cannot_leave_its_form() {
    let mut with = site();
    with.pages[0].body[0].children.insert(0, contact_form());
    let mut doc = Document::new(with);
    let why = refused(&mut doc, Command::Add { parent: vec![0, 0], index: 0, element: contact_form() }).to_string();
    assert!(why.contains("never inside another form"), "{why}");
    let why = refused(&mut doc, Command::Move { path: vec![0, 0, 1], parent: vec![0], index: 0 }).to_string();
    assert!(why.contains("inside a form") || why.contains("no control of its form"), "{why}");
    // A second field with the same name, or the same id, is refused with the reason.
    let field = |id: Option<&str>| {
        Element::new(
            Tag::Input {
                kind: webcraft_model::InputKind::Text,
                name: "email".into(),
                id: id.map(str::to_owned),
                required: false,
                placeholder: None,
                value: None,
                min: None,
                max: None,
                from: None,
            },
            "Again",
        )
    };
    let why = refused(&mut doc, Command::Add { parent: vec![0, 0], index: 0, element: field(None) }).to_string();
    assert!(why.contains("only radios, or only checkboxes"), "{why}");
}
