//! The editor at a phone's size and by a finger (WC-18b1, `docs/editor.md` §13): one area at a time, the bar that opens the others, controls
//! a finger can hit, and what a finger does on the page.

mod common;

use common::slice::slice_site;
use common::{editor, focused_role, has, press, press_with};
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, TouchDeviceId, TouchId, TouchPhase, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_model::{Element, Rect, Tag};
use webcraft_ui::{App, CommandRef, Region};

const PHONE: Vec2 = vec2(375.0, 667.0);
/// The smallest window with the desktop layout, which is the desktop app's smallest too.
const DESKTOP: Vec2 = vec2(720.0, 480.0);
const TITLE: &str = "Plain files you own";
const INTRO: &str = "Draw a page, get HTML & CSS that reflows.";
const H1: [usize; 2] = [1, 0];

fn at(size: Vec2) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(size);
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.run();
    harness
}

/// The areas in the accessibility tree, in F6 order.
fn areas(harness: &Harness<'_, App>) -> Vec<Region> {
    Region::ALL.into_iter().filter(|r| has(harness, Role::Region, r.name())).collect()
}

/// The bar's tabs: each one's name, and whether it is the selected one.
fn bar(harness: &Harness<'_, App>) -> Vec<(String, bool)> {
    let Some(bar) = harness.query_by_role_and_label(Role::TabList, "Areas") else { return Vec::new() };
    bar.children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::Tab)
        .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.accesskit_node().is_selected().unwrap_or(false)))
        .collect()
}

fn run(harness: &mut Harness<'_, App>, command: &str) {
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new(command));
    harness.run();
}

fn heading(harness: &Harness<'_, App>) -> Option<(Role, String)> {
    focused_role(harness)
}

// ---------------------------------------------------------------------------------------------
// A finger, as eframe's web runner sends one: the pointer's events, and the touch's.

/// One frame, a sixtieth of a second after the last: a touch is long or short by the clock, and the harness's own frames are a quarter
/// of a second apart.
fn frames(harness: &mut Harness<'_, App>, count: usize) {
    for _ in 0..count {
        let now = harness.ctx.input(|i| i.time);
        harness.input_mut().time = Some(now + 1.0 / 60.0);
        harness.step();
    }
    harness.input_mut().time = None;
}

fn touch(harness: &mut Harness<'_, App>, phase: TouchPhase, pos: Pos2) {
    let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let touch = Event::Touch { device_id: TouchDeviceId(0), id: TouchId(1), phase, pos, force: None };
    // In one frame, as one browser event is.
    let events = match phase {
        TouchPhase::Start => vec![button(true), touch],
        TouchPhase::Move => vec![Event::PointerMoved(pos), touch],
        TouchPhase::End => vec![button(false), Event::PointerGone, touch],
        // Nothing says that the button is up: the runner sends no more than this.
        TouchPhase::Cancel => vec![touch],
    };
    harness.input_mut().events.extend(events);
    frames(harness, 1);
}

/// A finger that goes down at `from`, stays there for `frames`, goes to `to` and lifts.
fn swipe(harness: &mut Harness<'_, App>, from: Pos2, still: usize, to: Pos2) {
    touch(harness, TouchPhase::Start, from);
    frames(harness, still);
    for step in 1..=10 {
        touch(harness, TouchPhase::Move, from + (to - from) * (step as f32 / 10.0));
    }
    touch(harness, TouchPhase::End, to);
    // The page goes on for a while after a swipe.
    frames(harness, 240);
    harness.run();
}

fn tap(harness: &mut Harness<'_, App>, pos: Pos2) {
    swipe(harness, pos, 2, pos);
}

/// Longer than the time after which egui calls a touch a long one.
const LONG: usize = 60;

fn rect(harness: &Harness<'_, App>, role: Role, label: &str) -> egui::Rect {
    harness.get_by_role_and_label(role, label).rect()
}

// ---------------------------------------------------------------------------------------------
// The layout

#[test]
fn a_phone_shows_one_area_and_a_desktop_window_shows_them_as_before() {
    let desktop = [Region::Pages, Region::Layers, Region::Canvas, Region::Properties, Region::Code, Region::Problems];
    for size in [DESKTOP, vec2(1100.0, 720.0)] {
        let harness = at(size);
        assert_eq!(areas(&harness), desktop, "{size}");
        assert_eq!(bar(&harness), [], "{size}: no bar");
    }
    // Upright, on its side, and one point less than the desktop's in each direction.
    for size in [PHONE, vec2(844.0, 390.0), DESKTOP - vec2(1.0, 0.0), DESKTOP - vec2(0.0, 1.0)] {
        let harness = at(size);
        assert_eq!(areas(&harness), [Region::Canvas], "{size}: the canvas first");
        let tabs: Vec<_> = desktop.iter().map(|r| (r.name().to_owned(), *r == Region::Canvas)).collect();
        assert_eq!(bar(&harness), tabs, "{size}");
        let canvas = harness.state().region_rect(Region::Canvas);
        assert!(canvas.width() > size.x * 0.9 && canvas.height() > size.y * 0.5, "{size}: the area has the room: {canvas:?}");
        assert!(!harness.state().region_rect(Region::Layers).is_positive(), "{size}: what doesn't show is nowhere");
    }
}

#[test]
fn turning_the_phone_keeps_the_area_the_selection_and_the_desktop_sizes() {
    let mut harness = at(vec2(1100.0, 720.0));
    let mut sizes = harness.state().area_sizes();
    sizes.left = 320.0;
    harness.state_mut().set_area_sizes(sizes);
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    let (sizes, left) = (harness.state().area_sizes(), harness.state().region_rect(Region::Layers));
    harness.set_size(PHONE);
    harness.run();
    press(&mut harness, Key::F6);
    assert_eq!(areas(&harness), [Region::Properties], "F6 from the canvas");
    harness.set_size(vec2(667.0, 375.0));
    harness.run();
    assert_eq!(areas(&harness), [Region::Properties], "the same area on its side");
    harness.set_size(vec2(1100.0, 720.0));
    harness.run();
    assert_eq!(harness.state().area_sizes(), sizes);
    assert_eq!(harness.state().region_rect(Region::Layers), left);
    assert_eq!(harness.state().document().selection(), Some(&H1.to_vec()));
}

#[test]
fn the_bar_opens_an_area_by_tap_and_the_keyboard_goes_to_its_heading() {
    let mut harness = at(PHONE);
    for area in [Region::Layers, Region::Pages, Region::Canvas] {
        let tab = rect(&harness, Role::Tab, area.name()).center();
        tap(&mut harness, tab);
        assert_eq!(areas(&harness), [area]);
        assert_eq!(bar(&harness).into_iter().filter(|t| t.1).map(|t| t.0).collect::<Vec<_>>(), [area.name()]);
        assert_eq!(heading(&harness), Some((Role::Heading, area.name().to_owned())));
    }
}

#[test]
fn an_area_opens_where_it_was_left_and_not_where_another_was_scrolled_to() {
    let mut harness = at(PHONE);
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    let open = |harness: &mut Harness<'_, App>, area: Region| {
        let tab = rect(harness, Role::Tab, area.name()).center();
        tap(harness, tab);
    };
    // The first field of Properties, and the first row of the tree.
    let field = |harness: &Harness<'_, App>| rect(harness, Role::ComboBox, "Changes apply to").top();
    let row = |harness: &Harness<'_, App>| harness.query_all_by_role(Role::TreeItem).next().expect("a row").rect().top();
    open(&mut harness, Region::Properties);
    let first = field(&harness);
    open(&mut harness, Region::Layers);
    let top = row(&harness);
    swipe(&mut harness, Pos2::new(200.0, 450.0), 2, Pos2::new(200.0, 250.0));
    let left = row(&harness);
    assert!(left < top - 40.0, "the tree scrolled: {top} to {left}");
    open(&mut harness, Region::Properties);
    assert_eq!(field(&harness), first);
    open(&mut harness, Region::Layers);
    assert_eq!(row(&harness), left);
}

#[test]
fn along_the_bar_by_keys_the_areas_open_and_the_keyboard_stays_on_the_tabs() {
    let mut harness = at(PHONE);
    harness.get_by_role_and_label(Role::Tab, "Canvas").focus();
    harness.run();
    for (key, area) in [
        (Key::ArrowRight, Region::Properties),
        (Key::ArrowLeft, Region::Canvas),
        (Key::End, Region::Problems),
        (Key::ArrowRight, Region::Pages),
        (Key::ArrowLeft, Region::Problems),
        (Key::Home, Region::Pages),
    ] {
        press(&mut harness, key);
        harness.run_steps(20);
        assert_eq!(areas(&harness), [area], "{key:?}");
        assert_eq!(focused_role(&harness), Some((Role::Tab, area.name().to_owned())), "{key:?}");
        let (tab, bar) = (rect(&harness, Role::Tab, area.name()), harness.ctx.content_rect());
        assert!(tab.left() >= bar.left() && tab.right() <= bar.right(), "{key:?}: the open tab is in view: {tab:?}");
    }
    press(&mut harness, Key::Enter);
    assert_eq!(heading(&harness), Some((Role::Heading, "Pages".to_owned())), "Enter goes into the area");
}

#[test]
fn f6_and_the_commands_that_go_to_an_area_show_it() {
    let mut harness = at(PHONE);
    for area in [Region::Properties, Region::Code, Region::Problems, Region::Pages, Region::Layers, Region::Canvas] {
        press(&mut harness, Key::F6);
        assert_eq!(areas(&harness), [area]);
    }
    press_with(&mut harness, Modifiers::SHIFT, Key::F6);
    assert_eq!(areas(&harness), [Region::Layers]);
    for (command, area) in [("view.notes", Region::Notes), ("view.backend", Region::Backend)] {
        run(&mut harness, command);
        assert_eq!(areas(&harness), [area], "what View turns on shows");
    }
    run(&mut harness, "view.backend");
    assert_eq!(areas(&harness), [Region::Canvas], "hidden again: the canvas takes its place");
    assert!(!bar(&harness).iter().any(|t| t.0 == "Backend"));
}

/// The first grid of the slice site, whose Columns field is words.
const CARDS: [usize; 2] = [1, 3];

/// Types a column into the Columns field of Properties, which keeps it when the keyboard leaves it.
fn type_a_column(harness: &mut Harness<'_, App>) {
    harness.state_mut().document_mut().select(Some(CARDS.to_vec())).unwrap();
    harness.run();
    if areas(harness) != [Region::Properties] && !bar(harness).is_empty() {
        harness.get_by_role_and_label(Role::Tab, "Properties").click_accesskit();
        harness.run();
        harness.run_steps(4);
    }
    harness.get_by_role_and_label(Role::TextInput, "Columns").focus();
    harness.run();
    press(harness, Key::End);
    harness.get_by_role_and_label(Role::TextInput, "Columns").type_text(" 2fr");
    harness.run();
    assert_eq!(harness.state().document().revision(), 0, "not yet in the site");
}

fn columns(harness: &Harness<'_, App>) -> usize {
    match &harness.state().document().site().pages[0].body[CARDS[0]].children[CARDS[1]].layout {
        webcraft_model::Layout::Grid(grid) => grid.columns.len(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_was_typed_in_a_field_is_kept_when_another_area_opens() {
    for way in ["tap", "F6", "command"] {
        let mut harness = at(PHONE);
        type_a_column(&mut harness);
        match way {
            "tap" => {
                let tab = rect(&harness, Role::Tab, "Canvas").center();
                tap(&mut harness, tab);
            }
            "F6" => press(&mut harness, Key::F6),
            _ => run(&mut harness, "view.backend"),
        }
        harness.run_steps(2);
        assert_ne!(areas(&harness), [Region::Properties], "{way}");
        assert_eq!(areas(&harness).len(), 1, "{way}");
        assert_eq!(columns(&harness), 2, "{way}");
        assert_eq!(harness.state().document().revision(), 1, "{way}: one command");
    }
}

#[test]
fn what_was_typed_in_a_field_is_kept_when_the_window_changes_its_layout() {
    let wide = vec2(1100.0, 1700.0);
    for (from, to) in [(PHONE, wide), (wide, PHONE)] {
        let mut harness = at(from);
        let sizes = harness.state().area_sizes();
        type_a_column(&mut harness);
        harness.set_size(to);
        harness.run();
        harness.run_steps(2);
        assert_eq!(columns(&harness), 2, "{from} to {to}");
        assert_eq!(bar(&harness).is_empty(), to == wide, "{to}: its layout");
        assert_eq!(focused_role(&harness), Some((Role::Heading, "Properties".to_owned())), "{to}: the keyboard is in the same area");
        harness.set_size(wide);
        harness.run();
        assert_eq!(harness.state().area_sizes(), sizes, "{from} to {to}: the desktop's sizes stay");
    }
    // On its side it is the same layout: the field keeps the keyboard.
    let mut harness = at(PHONE);
    type_a_column(&mut harness);
    harness.set_size(vec2(667.0, 375.0));
    harness.run();
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Columns".to_owned())));
}

#[test]
fn a_text_open_on_the_page_is_kept_when_another_area_opens() {
    let mut harness = at(PHONE);
    edit_the_title(&mut harness);
    let tab = rect(&harness, Role::Tab, "Properties").center();
    tap(&mut harness, tab);
    assert_eq!(areas(&harness), [Region::Properties]);
    assert_eq!(title_text(&harness), format!("{TITLE}!"));
    assert!(harness.state().is_edited());
}

/// Two taps, one soon after the other, which open the text there.
fn two_taps(harness: &mut Harness<'_, App>, pos: Pos2) {
    for _ in 0..2 {
        touch(harness, TouchPhase::Start, pos);
        frames(harness, 2);
        touch(harness, TouchPhase::End, pos);
        frames(harness, 3);
    }
    harness.run();
}

/// Two taps on the title, and "!" at its end.
fn edit_the_title(harness: &mut Harness<'_, App>) {
    let title = rect(harness, Role::Heading, TITLE).center();
    two_taps(harness, title);
    assert!(matches!(focused_role(harness), Some((Role::TextInput | Role::MultilineTextInput, _))), "{:?}", focused_role(harness));
    press(harness, Key::End);
    harness.event(Event::Text("!".to_owned()));
    harness.run();
    assert_eq!(harness.state().document().revision(), 0, "not yet in the site");
}

fn title_text(harness: &Harness<'_, App>) -> String {
    harness.state().document().site().pages[0].body[H1[0]].children[H1[1]].text.clone().unwrap_or_default()
}

#[test]
fn the_open_tab_is_in_view_after_a_turn() {
    let mut harness = at(vec2(844.0, 390.0));
    let tab = rect(&harness, Role::Tab, "Problems").center();
    tap(&mut harness, tab);
    harness.set_size(vec2(390.0, 844.0));
    harness.run();
    harness.run_steps(20);
    let tab = rect(&harness, Role::Tab, "Problems");
    assert!(tab.left() >= 0.0 && tab.right() <= 390.0, "{tab:?}");
}

#[test]
fn the_bar_is_one_stop_of_the_tab_key_and_takes_no_keys_of_the_area_it_opens() {
    let mut harness = at(PHONE);
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.get_by_role_and_label(Role::Tab, "Canvas").focus();
    harness.run();
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(focused_role(&harness), Some((Role::Tab, "Layers".to_owned())));
    press(&mut harness, Key::Delete);
    assert_eq!(harness.state().document().revision(), 0, "Delete is the tree's, and the keyboard is on the tab");
    press(&mut harness, Key::Tab);
    assert!(!matches!(focused_role(&harness), Some((Role::Tab, _))), "{:?}", focused_role(&harness));
}

#[test]
fn a_dialog_that_closes_leaves_the_same_area_open_with_the_keyboard_in_it() {
    let mut harness = at(PHONE);
    run(&mut harness, "insert.search");
    assert!(has(&harness, Role::Dialog, "Insert"));
    press(&mut harness, Key::Enter);
    harness.run();
    assert!(!has(&harness, Role::Dialog, "Insert"));
    assert_ne!(harness.state().document().revision(), 0, "it was added");
    assert_eq!(areas(&harness), [Region::Canvas]);
    assert_eq!(heading(&harness), Some((Role::Heading, "Canvas".to_owned())));
}

#[test]
fn every_control_of_the_areas_is_high_enough_for_a_finger() {
    let mut harness = at(PHONE);
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    let controls = [
        Role::Button,
        Role::Tab,
        Role::CheckBox,
        Role::RadioButton,
        Role::ComboBox,
        Role::SpinButton,
        Role::TextInput,
        Role::TreeItem,
        Role::ListBoxOption,
    ];
    let mut seen = 0;
    let mut low = Vec::new();
    for area in [Region::Pages, Region::Layers, Region::Canvas, Region::Properties, Region::Problems] {
        let open = harness.get_by_role_and_label(Role::Tab, area.name());
        open.click_accesskit();
        harness.run();
        harness.run_steps(4);
        assert_eq!(areas(&harness), [area]);
        for node in harness.root().children_recursive() {
            let role = node.accesskit_node().role();
            // The page's own elements are as high as the page has them.
            let on_the_page = area == Region::Canvas
                && !matches!(role, Role::Tab | Role::SpinButton)
                && node.accesskit_node().label().is_none_or(|l| l != "Smallest");
            let Some(bounds) = node.accesskit_node().raw_bounds() else { continue };
            // Nothing of it shows: it is scrolled away.
            if !controls.contains(&role) || on_the_page || bounds.y1 <= bounds.y0 {
                continue;
            }
            seen += 1;
            if bounds.y1 - bounds.y0 < 43.5 {
                low.push(format!("{area:?}: {role:?} {:?} {}", node.accesskit_node().label(), bounds.y1 - bounds.y0));
            }
        }
    }
    assert!(seen > 30, "{seen}");
    assert_eq!(low, Vec::<String>::new());
}

#[test]
fn the_tour_shows_above_the_area() {
    let mut harness = at(PHONE);
    run(&mut harness, "help.tour");
    harness.run_steps(4);
    let (tour, canvas) = (rect(&harness, Role::Heading, "Tour"), harness.state().region_rect(harness.state().focused_region().unwrap()));
    assert!(tour.bottom() <= canvas.top(), "{tour:?} {canvas:?}");
    assert!(canvas.height() > PHONE.y * 0.3, "{canvas:?}");
}

// ---------------------------------------------------------------------------------------------
// A finger on the page

/// Where the page is: its top on the screen, which goes up as it scrolls.
fn page_top(harness: &Harness<'_, App>) -> f32 {
    rect(harness, Role::Group, "Page at 375 px").top()
}

#[test]
fn a_tap_selects_and_a_finger_that_drags_scrolls_the_page_and_changes_nothing() {
    let mut harness = at(vec2(375.0, 500.0));
    let title = rect(&harness, Role::Heading, TITLE).center();
    tap(&mut harness, title);
    assert_eq!(harness.state().document().selection(), Some(&H1.to_vec()));
    let (top, title) = (page_top(&harness), rect(&harness, Role::Heading, TITLE).center());
    // It begins on the selected element, which a mouse would move.
    swipe(&mut harness, title, 2, title - vec2(0.0, 100.0));
    assert!(page_top(&harness) < top - 60.0, "it went up: {top} to {}", page_top(&harness));
    let up = page_top(&harness);
    swipe(&mut harness, Pos2::new(180.0, 250.0), 2, Pos2::new(180.0, 330.0));
    assert!(page_top(&harness) > up + 40.0, "and back down");
    assert_eq!(harness.state().document().revision(), 0, "nothing in the site changed");
    assert_eq!(harness.state().document().selection(), Some(&H1.to_vec()), "nor what is selected");
}

#[test]
fn a_long_touch_then_a_drag_moves_the_selected_element_at_every_window_size() {
    for size in [PHONE, vec2(1100.0, 1200.0)] {
        let mut harness = at(size);
        harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
        harness.run();
        let before = harness.state().document().site().clone();
        let from = rect(&harness, Role::Heading, TITLE).center();
        let intro = rect(&harness, Role::Paragraph, INTRO);
        swipe(&mut harness, from, LONG, Pos2::new(from.x, intro.bottom() - 3.0));
        assert_eq!(harness.state().status(), "Moved.", "{size}");
        assert_eq!(harness.state().document().selection(), Some(&vec![1, 1]), "{size}");
        assert_eq!(harness.state().document().revision(), 1, "{size}: one command");
        press_with(&mut harness, Modifiers::CTRL, Key::Z);
        assert_eq!(harness.state().document().site(), &before, "{size}: one undo");
    }
}

#[test]
fn a_long_touch_with_nothing_to_move_scrolls_and_one_that_lifts_changes_nothing() {
    let mut harness = at(vec2(375.0, 500.0));
    let title = rect(&harness, Role::Heading, TITLE).center();
    let top = page_top(&harness);
    swipe(&mut harness, title, LONG, title - vec2(0.0, 100.0));
    assert!(page_top(&harness) < top - 60.0, "nothing is selected, so it scrolls");
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    let title = rect(&harness, Role::Heading, TITLE).center();
    swipe(&mut harness, title, LONG, title);
    assert_eq!(harness.state().document().revision(), 0);
    assert_eq!(harness.state().document().selection(), Some(&H1.to_vec()));
}

#[test]
fn a_long_touch_then_a_drag_draws_a_box_in_a_drawing() {
    let mut site = slice_site();
    site.pages[0].body = vec![Element::new(Tag::Div, "Area")];
    let mut doc = Document::new(site);
    doc.apply(Command::Unlayout { path: vec![0], rects: Vec::new() }).unwrap();
    doc.apply(Command::Draw { parent: vec![0], rect: Rect { x: 0.0, y: 0.0, w: 300.0, h: 100.0 } }).unwrap();
    doc.select(Some(vec![0])).unwrap();
    let mut harness = at(PHONE);
    harness.state_mut().open_document(doc, None);
    harness.run();
    let page = rect(&harness, Role::Group, "Page at 375 px");
    let boxes = |h: &Harness<'_, App>| h.state().document().site().pages[0].body[0].children.len();
    // Beside the box there is, in the part of the drawing with nothing in it.
    let from = Pos2::new(page.right() - 50.0, page.top() + 5.0);
    swipe(&mut harness, from, 2, from + vec2(30.0, 60.0));
    assert_eq!(boxes(&harness), 1, "at once: it scrolls");
    swipe(&mut harness, from, LONG, from + vec2(30.0, 60.0));
    assert_eq!(boxes(&harness), 2);
}

#[test]
fn the_corner_of_a_drawn_box_resizes_it_at_once() {
    let mut site = slice_site();
    site.pages[0].body = vec![Element::new(Tag::Div, "Area")];
    let mut doc = Document::new(site);
    doc.apply(Command::Unlayout { path: vec![0], rects: Vec::new() }).unwrap();
    doc.apply(Command::Draw { parent: vec![0], rect: Rect { x: 0.0, y: 0.0, w: 100.0, h: 80.0 } }).unwrap();
    doc.select(Some(vec![0, 0])).unwrap();
    let mut harness = at(PHONE);
    harness.state_mut().open_document(doc, None);
    harness.run();
    let page = rect(&harness, Role::Group, "Page at 375 px");
    let scale = page.width() / 375.0;
    let corner = page.min + vec2(100.0, 80.0) * scale - vec2(3.0, 3.0);
    swipe(&mut harness, corner, 2, corner + vec2(50.0, 40.0) * scale);
    let drawn = harness.state().document().site().pages[0].body[0].children[0].drawn.clone().unwrap();
    assert_eq!((drawn.w, drawn.h), (150.0, 120.0));
}

#[test]
fn a_finger_that_scrolls_leaves_a_text_open_on_the_page() {
    let mut harness = at(vec2(375.0, 560.0));
    edit_the_title(&mut harness);
    let top = page_top(&harness);
    swipe(&mut harness, Pos2::new(180.0, 430.0), 2, Pos2::new(180.0, 330.0));
    assert!(page_top(&harness) < top - 40.0, "it scrolled");
    assert_eq!(harness.state().document().revision(), 0, "still open");
    press(&mut harness, Key::Enter);
    assert_eq!(title_text(&harness), format!("{TITLE}!"));
}

#[test]
fn a_touch_the_system_takes_away_edits_nothing_then_or_later() {
    for held in [2, LONG] {
        let mut harness = at(vec2(375.0, 500.0));
        harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
        harness.run();
        let title = rect(&harness, Role::Heading, TITLE).center();
        touch(&mut harness, TouchPhase::Start, title);
        frames(&mut harness, held);
        touch(&mut harness, TouchPhase::Cancel, title);
        frames(&mut harness, LONG);
        assert!(!harness.state().status().starts_with("Dragging. ") || held == LONG, "{}", harness.state().status());
        let top = page_top(&harness);
        swipe(&mut harness, title, 2, title - vec2(0.0, 100.0));
        assert_eq!(harness.state().document().revision(), 0, "held for {held}");
        assert!(page_top(&harness) < top - 60.0, "held for {held}: the next one scrolls");
    }
}

#[test]
fn a_second_finger_that_rests_starts_no_move() {
    let mut harness = at(vec2(375.0, 500.0));
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    let title = rect(&harness, Role::Heading, TITLE).center();
    touch(&mut harness, TouchPhase::Start, title);
    let second = Event::Touch { device_id: TouchDeviceId(0), id: TouchId(2), phase: TouchPhase::Start, pos: title + vec2(60.0, 60.0), force: None };
    harness.input_mut().events.push(second);
    frames(&mut harness, LONG);
    assert!(!harness.state().status().starts_with("Dragging"), "{}", harness.state().status());
}

#[test]
fn a_mouse_that_drags_where_nothing_is_selected_does_not_scroll() {
    let mut harness = at(vec2(375.0, 500.0));
    // The window has had a touch, as a laptop with a touch screen has.
    tap(&mut harness, Pos2::new(5.0, 495.0));
    let (from, top) = (rect(&harness, Role::Heading, TITLE).center(), page_top(&harness));
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run();
    harness.hover_at(from - vec2(0.0, 80.0));
    harness.run();
    harness.drop_at(from - vec2(0.0, 80.0));
    harness.run();
    assert_eq!(page_top(&harness), top);
}

#[test]
fn a_mouse_moves_the_selected_element_at_once_on_a_phone_sized_window_too() {
    let mut harness = at(PHONE);
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    let from = rect(&harness, Role::Heading, TITLE).center();
    let to = Pos2::new(from.x, rect(&harness, Role::Paragraph, INTRO).bottom() - 3.0);
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run();
    for step in 1..=6 {
        harness.hover_at(from + (to - from) * (step as f32 / 6.0));
        harness.run();
    }
    harness.drop_at(to);
    harness.run();
    assert_eq!(harness.state().status(), "Moved.");
}

// ---------------------------------------------------------------------------------------------
// A phone's keyboard

/// The keyboard opens over the lower part of the window, or closes: the web build gives the editor the part that shows, and the size of all of it.
/// What the first frame after that shows is what counts. The browser closes the keyboard as soon as a frame has no text that is typed in.
fn keyboard(harness: &mut Harness<'_, App>, window: Vec2, covered: f32) {
    harness.state_mut().set_whole_size(Some(window));
    let typed_in = harness.output().platform_output.ime.is_some();
    // The page says it first, and the canvas has its new size one frame later.
    frames(harness, 1);
    harness.set_size(window - vec2(0.0, covered));
    frames(harness, 1);
    assert_eq!(harness.output().platform_output.ime.is_some(), typed_in, "{window} less {covered}: the browser keeps the keyboard open");
}

/// Opens the text of the title in Properties with a tap, and types "!" at its end.
fn type_in_properties(harness: &mut Harness<'_, App>) {
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    if has(harness, Role::Tab, "Properties") {
        let tab = rect(harness, Role::Tab, "Properties").center();
        tap(harness, tab);
    }
    let field = rect(harness, Role::MultilineTextInput, "Text").center();
    tap(harness, field);
    press_with(harness, Modifiers::CTRL, Key::End);
    harness.event(Event::Text("!".to_owned()));
    harness.run();
}

/// The line that is typed in, which is what the browser is told too.
fn line(harness: &Harness<'_, App>) -> egui::Rect {
    harness.output().platform_output.ime.as_ref().expect("a field is typed in").cursor_rect
}

fn button(harness: &mut Harness<'_, App>, label: &str) {
    let at = rect(harness, Role::Button, label).center();
    tap(harness, at);
    harness.run();
}

#[test]
fn done_keeps_a_text_and_cancel_puts_it_back() {
    let mut harness = at(PHONE);
    assert!(!has(&harness, Role::Button, "Done") && has(&harness, Role::Button, "Smallest"));
    let top = page_top(&harness);
    edit_the_title(&mut harness);
    assert!(harness.state().status().contains("Done"), "{}", harness.state().status());
    assert!(!has(&harness, Role::Button, "Smallest"), "in the place of the toolbar");
    assert_eq!(page_top(&harness), top, "so the page stays where it was");
    for label in ["Done", "Cancel"] {
        let button = rect(&harness, Role::Button, label);
        assert!(button.height() >= 44.0 && button.width() >= 44.0 && button.bottom() <= top, "{label}: {button:?}");
    }
    button(&mut harness, "Cancel");
    assert_eq!(harness.state().document().revision(), 0);
    assert_eq!(harness.state().status(), "Editing cancelled; the text is unchanged.");
    assert!(has(&harness, Role::Button, "Smallest") && !has(&harness, Role::Button, "Cancel"));
    // The page has the keyboard again, as after Escape.
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::End);
    harness.event(Event::Text("?".to_owned()));
    harness.run();
    button(&mut harness, "Done");
    assert_eq!(title_text(&harness), format!("{TITLE}?"));
    assert_eq!(harness.state().document().revision(), 1, "one command");
}

#[test]
fn the_desktop_layout_has_no_done_or_cancel() {
    let mut harness = at(vec2(1100.0, 1200.0));
    edit_the_title(&mut harness);
    assert!(!has(&harness, Role::Button, "Done") && !has(&harness, Role::Button, "Cancel"));
    assert_eq!(harness.state().status(), "Editing the text. Enter finishes, Escape cancels.");
}

#[test]
fn done_keeps_a_word_the_phone_has_not_finished() {
    let mut harness = at(PHONE);
    edit_the_title(&mut harness);
    harness.event(Event::Ime(egui::ImeEvent::Preedit { text: " toda".to_owned(), active_range_chars: None }));
    harness.run();
    button(&mut harness, "Done");
    assert_eq!(title_text(&harness), format!("{TITLE}! toda"));
}

/// The part of the window the open area has.
fn shown(harness: &Harness<'_, App>, area: Region) -> egui::Rect {
    harness.state().region_rect(area)
}

#[test]
fn the_keyboard_opens_and_the_text_on_the_page_stays_in_view() {
    let mut harness = at(PHONE);
    // The last text of the page, near the bottom of the window.
    let last = harness
        .root()
        .children_recursive()
        .filter(|n| matches!(n.accesskit_node().role(), Role::Paragraph | Role::Heading))
        .map(|n| n.rect())
        .filter(|r| r.bottom() < shown(&harness, Region::Canvas).bottom())
        .max_by(|a, b| a.bottom().total_cmp(&b.bottom()))
        .unwrap();
    two_taps(&mut harness, last.center());
    let field = |h: &Harness<'_, App>| h.root().children_recursive().find(|n| n.accesskit_node().is_focused()).map(|n| n.rect()).unwrap();
    assert!(field(&harness).bottom() > 400.0, "{:?}", field(&harness));
    keyboard(&mut harness, PHONE, 300.0);
    let (line, area) = (line(&harness), shown(&harness, Region::Canvas));
    assert!(line.height() > 5.0 && line.top() >= area.top() && line.bottom() <= area.bottom(), "{line:?} in {area:?}");
    assert!(has(&harness, Role::Button, "Done"));
    assert_eq!(harness.state().document().revision(), 0);
    keyboard(&mut harness, PHONE, 0.0);
    button(&mut harness, "Done");
    assert_eq!(harness.state().status(), "The text is unchanged.");
}

#[test]
fn the_keyboard_opens_and_a_field_of_properties_stays_in_view() {
    let mut harness = at(PHONE);
    type_in_properties(&mut harness);
    assert!(line(&harness).top() > PHONE.y - 360.0, "under the keyboard: {:?}", line(&harness));
    keyboard(&mut harness, PHONE, 360.0);
    assert_eq!(focused_role(&harness), Some((Role::MultilineTextInput, "Text".to_owned())), "it is still typed in");
    let (line, area) = (line(&harness), shown(&harness, Region::Properties));
    assert!(line.top() >= area.top() && line.bottom() <= area.bottom(), "{line:?} in {area:?}");
    assert!(bar(&harness).is_empty(), "the bar of areas waits: there is little room");
    keyboard(&mut harness, PHONE, 0.0);
    assert!(!bar(&harness).is_empty());
}

#[test]
fn a_phone_on_its_side_gives_the_room_above_the_keyboard_to_the_text() {
    let side = vec2(844.0, 390.0);
    let mut harness = at(side);
    edit_the_title(&mut harness);
    keyboard(&mut harness, side, 200.0);
    let (line, area) = (line(&harness), shown(&harness, Region::Canvas));
    assert!(area.contains_rect(line), "{line:?} in {area:?}");
    assert!(area.height() > 130.0, "{area:?}");
    button(&mut harness, "Done");
    keyboard(&mut harness, side, 0.0);
    assert!(!bar(&harness).is_empty() && has(&harness, Role::MenuItem, "Edit"));
    assert_eq!(title_text(&harness), format!("{TITLE}!"));
}

#[test]
fn a_tablet_keeps_its_layout_its_text_and_its_sizes_when_its_keyboard_opens_and_closes() {
    for tablet in [vec2(1024.0, 690.0), vec2(1180.0, 700.0), vec2(800.0, 1200.0)] {
        for place in [Region::Canvas, Region::Properties] {
            let mut harness = at(tablet);
            harness.state_mut().set_whole_size(Some(tablet));
            harness.run();
            let (open, sizes) = (areas(&harness), harness.state().area_sizes());
            let rects = open.iter().map(|area| shown(&harness, *area)).collect::<Vec<_>>();
            if place == Region::Canvas {
                edit_the_title(&mut harness);
            } else {
                type_in_properties(&mut harness);
            }
            let revision = harness.state().document().revision();
            // Its rows are about as high as the ones of a keyboard on a table.
            keyboard(&mut harness, tablet, 420.0);
            frames(&mut harness, 10);
            let (line, area) = (line(&harness), shown(&harness, place));
            assert!(area.contains_rect(line), "{tablet} {place:?}: {line:?} in {area:?}");
            assert!(bar(&harness).is_empty());
            assert_eq!(harness.state().area_sizes(), sizes, "{tablet} {place:?}: what is kept for the next visit");
            keyboard(&mut harness, tablet, 0.0);
            assert_eq!(harness.state().document().revision(), revision, "{tablet} {place:?}: the text is still open");
            frames(&mut harness, 10);
            assert_eq!(areas(&harness), open, "{tablet} {place:?}");
            assert_eq!(harness.state().area_sizes(), sizes, "{tablet} {place:?}");
            assert_eq!(open.iter().map(|area| shown(&harness, *area)).collect::<Vec<_>>(), rects, "{tablet} {place:?}");
        }
    }
}

#[test]
fn a_phone_that_turns_does_not_show_the_desktop_layout_between() {
    let mut harness = at(vec2(844.0, 390.0));
    type_a_column(&mut harness);
    // The page has its new size, and the canvas has the old one.
    harness.state_mut().set_whole_size(Some(vec2(390.0, 844.0)));
    frames(&mut harness, 1);
    assert!(!bar(&harness).is_empty());
    harness.set_size(vec2(390.0, 844.0));
    frames(&mut harness, 1);
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Columns".to_owned())));
}

#[test]
fn done_and_cancel_end_a_text_that_the_page_does_not_show() {
    let mut site = slice_site();
    site.mirrors =
        vec![webcraft_model::Mirror { id: "onion".to_owned(), name: None, profile: webcraft_model::Profile::None, sign_in: None, address: None }];
    site.pages[0].body[1].children[1].shown_on = vec!["onion".to_owned()];
    let mut harness = at(vec2(1400.0, 1200.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    common::pick_by_pointer(&mut harness, "Version", "The site");
    harness.set_size(PHONE);
    harness.run();
    for label in ["Done", "Cancel"] {
        harness.state_mut().document_mut().select(Some(vec![1, 1])).unwrap();
        // The page has the keyboard, and Enter opens the text of what is selected.
        harness.get_by_role_and_label(Role::Group, "Page at 375 px").focus();
        harness.run();
        press(&mut harness, Key::Enter);
        assert!(has(&harness, Role::Button, label), "{:?}", harness.state().status());
        button(&mut harness, label);
        assert!(!has(&harness, Role::Button, label) && has(&harness, Role::Button, "Smallest"));
        assert_eq!(harness.state().document().revision(), 0);
    }
}

// ---------------------------------------------------------------------------------------------
// Menus, Undo and Redo, and the Code area

#[test]
fn the_rows_of_the_menus_are_high_enough_for_a_finger_only_on_a_phone() {
    for (size, least, most) in [(PHONE, 43.5, 50.0), (vec2(1100.0, 720.0), 18.0, 30.0)] {
        let mut harness = at(size);
        press(&mut harness, Key::F10);
        press(&mut harness, Key::ArrowDown);
        harness.run_steps(4);
        let rows: Vec<f32> = common::menu_rows(&harness).iter().map(|(name, _)| rect(&harness, Role::MenuItem, name).height()).collect();
        assert!(rows.len() > 5 && rows.iter().all(|h| (least..=most).contains(h)), "{size}: {rows:?}");
    }
}

#[test]
fn undo_and_redo_are_one_tap_away_and_take_what_was_typed() {
    let mut harness = at(PHONE);
    let enabled = |h: &Harness<'_, App>, name: &str| !h.get_by_role_and_label(Role::Button, name).accesskit_node().is_disabled();
    assert!(!enabled(&harness, "Undo") && !enabled(&harness, "Redo"));
    edit_the_title(&mut harness);
    button(&mut harness, "Done");
    button(&mut harness, "Undo");
    assert_eq!(title_text(&harness), TITLE);
    button(&mut harness, "Redo");
    assert_eq!(title_text(&harness), format!("{TITLE}!"));
    // A field that is typed in gives its text first, and that is what Undo takes back.
    type_in_properties(&mut harness);
    button(&mut harness, "Undo");
    assert_eq!(title_text(&harness), format!("{TITLE}!"));
    button(&mut harness, "Redo");
    assert_eq!(title_text(&harness), format!("{TITLE}!!"));
    harness.set_size(vec2(1100.0, 720.0));
    harness.run();
    assert!(!has(&harness, Role::Button, "Undo"), "the desktop has the menu and the keys");
}

#[test]
fn the_two_files_of_the_code_area_are_one_above_the_other_on_a_phone() {
    for (size, stacked) in [(PHONE, true), (vec2(844.0, 390.0), false)] {
        let mut harness = at(size);
        harness.get_by_role_and_label(Role::Tab, "Code").click_accesskit();
        harness.run();
        harness.run_steps(4);
        let pane = |label: &str| harness.get_by_label(label).rect();
        let (html, css) = (pane("HTML (index.html)"), pane("CSS (style.css)"));
        assert_eq!(css.top() > html.top() + 100.0, stacked, "{size}: {html:?} {css:?}");
        assert_eq!(css.left() > html.left() + 100.0, !stacked, "{size}: {html:?} {css:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// Dialogs. The others are checked where they are opened: `common::fits_a_phone`.

#[test]
fn the_dialogs_with_long_lists_fit_a_phone() {
    for command in ["insert.search", "insert.widget", "file.new_from_sample"] {
        let mut harness = at(vec2(1100.0, 720.0));
        harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
        run(&mut harness, command);
        common::fits_a_phone(&mut harness);
        if command == "insert.widget" {
            harness.get_by_role_and_label(Role::Button, "Details").click();
            harness.run();
            common::fits_a_phone(&mut harness);
        }
    }
}

#[test]
fn a_dialog_is_right_as_soon_as_nothing_moves() {
    let mut harness = at(PHONE);
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("file.new_from_sample"));
    // Only the frames that are asked for: a browser draws no more than these.
    let mut left = 30;
    loop {
        frames(&mut harness, 1);
        left -= 1;
        if left == 0 || !harness.ctx.has_requested_repaint() {
            break;
        }
    }
    let area = egui::AreaState::load(&harness.ctx, egui::Id::unique("webcraft-samples-dialog")).unwrap().rect();
    let cancel = rect(&harness, Role::Button, "Cancel");
    assert!(area.contains_rect(cancel) && area.bottom() < PHONE.y && area.bottom() > PHONE.y - 12.0, "{cancel:?} in {area:?}");
}

#[test]
fn a_finger_scrolls_a_long_list_in_a_dialog_and_taps_a_row_at_its_end() {
    for size in [vec2(320.0, 568.0), vec2(568.0, 320.0)] {
        let mut harness = at(size);
        run(&mut harness, "insert.search");
        let list = |harness: &Harness<'_, App>| rect(harness, Role::ListBox, "Items to insert");
        let (top, middle) = (list(&harness).top(), size / 2.0);
        for _ in 0..3 {
            swipe(&mut harness, middle.to_pos2(), 0, middle.to_pos2() - vec2(0.0, 100.0));
        }
        frames(&mut harness, 60);
        assert!(list(&harness).top() < top - 250.0, "{size}: {top} to {}", list(&harness).top());
        let at_rest = list(&harness);
        // The row in the middle, far from the first.
        tap(&mut harness, middle.to_pos2());
        let row = ((middle.y - at_rest.top()) / 44.0) as usize;
        assert!(row > 4, "{size}: {row}");
        // It is taken, and the dialog closes (some rows then ask for more in one of their own).
        assert!(!has(&harness, Role::ListBox, "Items to insert"), "{size}");
    }
}

// ---------------------------------------------------------------------------------------------
// Zoom, and the handles

/// Two fingers that go from `from` to `to` in twenty frames, and lift one after the other.
fn two_fingers(harness: &mut Harness<'_, App>, from: [Pos2; 2], to: [Pos2; 2]) {
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let finger = |id, phase, pos| Event::Touch { device_id: TouchDeviceId(0), id: TouchId(id), phase, pos, force: None };
    let send = |harness: &mut Harness<'_, App>, events: Vec<Event>| {
        harness.input_mut().events.extend(events);
        frames(harness, 1);
    };
    send(harness, vec![button(from[0], true), finger(1, TouchPhase::Start, from[0])]);
    frames(harness, 2);
    send(harness, vec![finger(2, TouchPhase::Start, from[1])]);
    for step in 1..=20 {
        let at = |i: usize| from[i] + (to[i] - from[i]) * (step as f32 / 20.0);
        send(harness, vec![Event::PointerMoved(at(0)), finger(1, TouchPhase::Move, at(0)), finger(2, TouchPhase::Move, at(1))]);
    }
    frames(harness, 5);
    send(harness, vec![finger(2, TouchPhase::End, to[1])]);
    frames(harness, 5);
    send(harness, vec![button(to[0], false), Event::PointerGone, finger(1, TouchPhase::End, to[0])]);
    frames(harness, 120);
    harness.run();
}

fn percent(harness: &Harness<'_, App>) -> f32 {
    let labels = harness.root().children_recursive().filter_map(|n| n.accesskit_node().value());
    labels.filter_map(|l| l.strip_suffix(" %")?.parse().ok()).next().unwrap()
}

fn page(harness: &Harness<'_, App>) -> egui::Rect {
    rect(harness, Role::Group, "Page at 375 px")
}

/// The point of the page, in its own pixels, that is at `pos` on the screen.
fn on_the_page(harness: &Harness<'_, App>, pos: Pos2) -> Vec2 {
    (pos - page(harness).min) / (page(harness).width() / 375.0)
}

#[test]
fn two_fingers_zoom_the_page_round_what_is_between_them() {
    for size in [PHONE, vec2(1100.0, 1000.0)] {
        let mut harness = at(size);
        let before = page(&harness);
        let middle = Pos2::new(before.left() + 150.0, before.top() + 120.0);
        let what = on_the_page(&harness, middle);
        let apart = |by: f32| [middle - vec2(by, 0.0), middle + vec2(by, 0.0)];
        two_fingers(&mut harness, apart(40.0), apart(100.0));
        let ratio = page(&harness).width() / before.width();
        assert!((ratio - 2.5).abs() < 0.05, "{size}: {ratio}");
        assert!((on_the_page(&harness, middle) - what).length() < 2.0, "{size}: {what} to {}", on_the_page(&harness, middle));
        assert_eq!(harness.state().document().revision(), 0, "{size}: the site is the same");
        assert_eq!(harness.state().document().selection(), None, "{size}: and nothing was tapped");
        // Side by side they move it, in both directions.
        let at = page(&harness);
        two_fingers(&mut harness, apart(40.0), apart(40.0).map(|p| p - vec2(60.0, 50.0)));
        let moved = page(&harness).min - at.min;
        assert!((moved - vec2(-60.0, -50.0)).length() < 3.0, "{size}: {moved}");
        assert!((page(&harness).width() - at.width()).abs() < 1.0, "{size}");
        // Together again: no smaller than a quarter, and never lost at a side.
        two_fingers(&mut harness, apart(120.0), apart(5.0));
        two_fingers(&mut harness, apart(120.0), apart(5.0));
        assert_eq!(percent(&harness), 25.0, "{size}");
        assert_eq!(page(&harness).left(), before.left(), "{size}");
    }
}

#[test]
fn a_tap_on_a_zoomed_page_selects_what_is_under_the_finger_and_a_finger_scrolls_it_to_the_side() {
    let mut harness = at(PHONE);
    for _ in 0..3 {
        button(&mut harness, "Zoom in");
    }
    assert!(page(&harness).width() > 500.0, "{}", percent(&harness));
    let left = page(&harness).left();
    swipe(&mut harness, Pos2::new(250.0, 400.0), 2, Pos2::new(150.0, 400.0));
    assert!(page(&harness).left() < left - 60.0);
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    harness.run_steps(20);
    let intro = rect(&harness, Role::Paragraph, INTRO).intersect(shown(&harness, Region::Canvas)).center();
    tap(&mut harness, intro);
    assert_eq!(harness.state().document().selection(), Some(&vec![1, 1]));
}

#[test]
fn each_zoom_command_works_without_a_gesture() {
    let mut harness = at(PHONE);
    let fit = percent(&harness);
    let on = |harness: &Harness<'_, App>, name: &str| harness.get_by_role_and_label(Role::Button, name).accesskit_node().is_focused();
    harness.get_by_role_and_label(Role::Button, "Zoom out").focus();
    harness.run();
    press(&mut harness, Key::Tab);
    for size in [100.0, 125.0, 150.0, 200.0, 300.0, 400.0, 400.0] {
        press(&mut harness, Key::Enter);
        assert_eq!(percent(&harness), size);
        assert_eq!(harness.state().status(), format!("The page is shown at {size} %"));
        assert!(on(&harness, "Zoom in"), "{size}: the keyboard stays");
    }
    press_with(&mut harness, Modifiers::SHIFT, Key::Tab);
    for size in [300.0, 200.0, 150.0, 125.0, 100.0, 75.0, 67.0, 50.0, 33.0, 25.0, 25.0] {
        press(&mut harness, Key::Enter);
        assert_eq!(percent(&harness), size);
    }
    assert!(on(&harness, "Zoom out"));
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::Tab);
    for _ in 0..2 {
        press(&mut harness, Key::Enter);
        assert_eq!(percent(&harness), fit);
        assert!(on(&harness, "Fit"));
    }
    assert!(!harness.state().is_edited(), "zoom is not in the file");
}

#[test]
fn a_wide_window_shows_the_zoom_buttons_only_where_the_screen_has_been_touched() {
    let mut harness = at(vec2(1100.0, 1000.0));
    assert!(!has(&harness, Role::Button, "Zoom in"));
    let middle = page(&harness).center();
    tap(&mut harness, middle);
    assert!(has(&harness, Role::Button, "Zoom in"));
    two_fingers(&mut harness, [middle - vec2(30.0, 0.0), middle + vec2(30.0, 0.0)], [middle - vec2(60.0, 0.0), middle + vec2(60.0, 0.0)]);
    assert_eq!(percent(&harness), 200.0);
    button(&mut harness, "Fit");
    assert_eq!(percent(&harness), 100.0);
}

#[test]
fn two_fingers_that_only_move_leave_the_page_fitting() {
    let mut harness = at(PHONE);
    let from = [Pos2::new(120.0, 450.0), Pos2::new(220.0, 450.0)];
    let top = page(&harness).top();
    two_fingers(&mut harness, from, from.map(|p| p - vec2(0.0, 80.0)));
    assert!(page(&harness).top() < top - 60.0);
    harness.set_size(vec2(320.0, 667.0));
    harness.run();
    assert!(page(&harness).right() < 320.0, "it fits the smaller window: {}", page(&harness));
}

#[test]
fn two_fingers_on_the_handles_zoom_and_size_nothing() {
    let mut harness = at(PHONE);
    let section = Some(vec![1]);
    harness.state_mut().document_mut().select(section.clone()).unwrap();
    harness.run();
    // The left edge of the section, where a handle is, and the right one.
    let at = shown(&harness, Region::Canvas).intersect(page(&harness));
    let y = at.center().y;
    for x in [30.0, 10.0] {
        two_fingers(
            &mut harness,
            [Pos2::new(at.left() + x, y), Pos2::new(at.left() + 100.0, y)],
            [Pos2::new(at.left() + x, y), Pos2::new(at.left() + 180.0, y)],
        );
        assert_eq!(harness.state().document().revision(), 0, "{x}");
        assert_eq!(harness.state().document().selection(), section.as_ref(), "{x}");
        assert!(percent(&harness) > 130.0, "{x}: {} {:?} {:?}", percent(&harness), handles(&harness), harness.state().status());
        button(&mut harness, "Fit");
    }
}

#[test]
fn a_second_finger_while_an_element_moves_changes_nothing() {
    let mut harness = at(PHONE);
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    let from = rect(&harness, Role::Heading, TITLE).center();
    let size = page(&harness).size();
    touch(&mut harness, TouchPhase::Start, from);
    frames(&mut harness, LONG);
    touch(&mut harness, TouchPhase::Move, from + vec2(0.0, 30.0));
    let second = |phase, pos| Event::Touch { device_id: TouchDeviceId(0), id: TouchId(2), phase, pos, force: None };
    for (phase, x) in [(TouchPhase::Start, 40.0), (TouchPhase::Move, 80.0), (TouchPhase::Move, 140.0), (TouchPhase::End, 140.0)] {
        harness.input_mut().events.push(second(phase, from + vec2(x, 0.0)));
        frames(&mut harness, 2);
    }
    assert_eq!(page(&harness).size(), size);
    let to = Pos2::new(from.x, rect(&harness, Role::Paragraph, INTRO).bottom() - 3.0);
    touch(&mut harness, TouchPhase::Move, to);
    touch(&mut harness, TouchPhase::End, to);
    harness.run();
    assert_eq!(harness.state().status(), "Moved.");
}

#[test]
fn an_element_held_at_the_edge_scrolls_the_page_as_far_as_it_goes() {
    let mut harness = at(vec2(375.0, 500.0));
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    let (from, top) = (rect(&harness, Role::Heading, TITLE).center(), page_top(&harness));
    let window = shown(&harness, Region::Canvas);
    touch(&mut harness, TouchPhase::Start, from);
    frames(&mut harness, LONG);
    let hold = |harness: &mut Harness<'_, App>, y: f32, count: usize| {
        touch(harness, TouchPhase::Move, Pos2::new(from.x, y));
        frames(harness, count);
        page(harness)
    };
    hold(&mut harness, from.y + 20.0, 1);
    let end = hold(&mut harness, window.bottom() - 6.0, 400);
    assert!(end.top() < top - 80.0, "{top} to {end}");
    assert!((window.bottom() - end.bottom()).abs() < 16.0, "the end of the page is at the end of {window}: {end}");
    assert_eq!(hold(&mut harness, window.bottom() - 6.0, 100), end, "and stays there");
    let start = hold(&mut harness, window.top() + 6.0, 400);
    assert_eq!(start.top(), top);
    assert_eq!(hold(&mut harness, window.top() + 6.0, 100), start);
    hold(&mut harness, window.bottom() - 6.0, 30);
    touch(&mut harness, TouchPhase::End, Pos2::new(from.x, window.bottom() - 6.0));
    harness.run();
    assert_eq!(harness.state().status(), "Moved.");
}

#[test]
fn a_finger_that_rests_near_the_edge_scrolls_nothing_and_selects_what_it_is_on() {
    let mut harness = at(vec2(568.0, 320.0));
    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    harness.run_steps(20);
    let window = shown(&harness, Region::Canvas);
    let title = rect(&harness, Role::Heading, TITLE).intersect(window);
    let near = Pos2::new(title.center().x, title.bottom().min(window.bottom()) - 4.0);
    let before = page(&harness);
    touch(&mut harness, TouchPhase::Start, near);
    frames(&mut harness, LONG + 60);
    assert_eq!(page(&harness), before);
    touch(&mut harness, TouchPhase::End, near);
    harness.run();
    assert_eq!((page(&harness), harness.state().document().revision()), (before, 0));
    assert_eq!(harness.state().document().selection(), Some(&H1.to_vec()));
}

#[test]
fn a_small_drawn_box_can_be_moved_and_resized_by_a_finger() {
    let mut site = slice_site();
    site.pages[0].body = vec![Element::new(Tag::Div, "Area")];
    let mut doc = Document::new(site);
    doc.apply(Command::Unlayout { path: vec![0], rects: Vec::new() }).unwrap();
    doc.apply(Command::Draw { parent: vec![0], rect: Rect { x: 100.0, y: 80.0, w: 24.0, h: 24.0 } }).unwrap();
    doc.select(Some(vec![0, 0])).unwrap();
    let mut harness = at(PHONE);
    harness.state_mut().open_document(doc, None);
    harness.run();
    let scale = page(&harness).width() / 375.0;
    let on = page(&harness).min + vec2(105.0, 85.0) * scale;
    // A tap first: a finger is what works the page.
    tap(&mut harness, on);
    let drawn = |harness: &Harness<'_, App>| harness.state().document().site().pages[0].body[0].children[0].drawn.clone().unwrap();
    touch(&mut harness, TouchPhase::Start, on);
    frames(&mut harness, LONG);
    touch(&mut harness, TouchPhase::Move, on + vec2(40.0, 0.0) * scale);
    touch(&mut harness, TouchPhase::End, on + vec2(40.0, 0.0) * scale);
    harness.run();
    let moved = drawn(&harness);
    assert!((moved.x - 140.0).abs() <= 1.0 && moved.w == 24.0, "{moved:?}");
    // Outside of it, beside the corner.
    let corner = page(&harness).min + vec2(moved.x as f32 + 24.0 + 12.0, 80.0 + 24.0 - 3.0) * scale;
    swipe(&mut harness, corner, 2, corner + vec2(30.0, 10.0) * scale);
    let sized = drawn(&harness);
    assert!((sized.w - 54.0).abs() <= 1.0 && (sized.h - 34.0).abs() <= 1.0 && sized.x == moved.x, "{sized:?}");
}

#[test]
fn two_taps_on_a_wide_text_of_a_zoomed_page_edit_that_text() {
    let mut harness = at(PHONE);
    for _ in 0..3 {
        button(&mut harness, "Zoom in");
    }
    let title = rect(&harness, Role::Heading, TITLE);
    let window = shown(&harness, Region::Canvas);
    assert!(title.width() > window.width());
    // With the start of the text out of view, above the canvas and at its side.
    let fingers = [window.center() - vec2(40.0, 0.0), window.center() + vec2(40.0, 0.0)];
    two_fingers(&mut harness, fingers, fingers.map(|p| p - vec2(40.0, 60.0)));
    let (before, title) = (page(&harness), rect(&harness, Role::Heading, TITLE));
    let at = Pos2::new(window.center().x, title.bottom() - 10.0);
    tap(&mut harness, at);
    assert_eq!(harness.state().document().selection(), Some(&H1.to_vec()));
    assert_eq!(page(&harness), before, "the page stays where it was tapped");
    two_taps(&mut harness, at);
    assert!(has(&harness, Role::Button, "Done"), "{}", harness.state().status());
}

/// The handles that show, each with where it is and its value.
fn handles(harness: &Harness<'_, App>) -> Vec<(String, egui::Rect, f64)> {
    let names = ["Width handle", "Padding top handle", "Padding right handle", "Padding bottom handle", "Padding left handle"];
    let one = |name: &&str| {
        let node = harness.query_by_role_and_label(Role::Slider, name)?;
        Some(((*name).to_owned(), node.rect(), node.accesskit_node().numeric_value()?))
    };
    names.iter().filter_map(one).collect()
}

#[test]
fn a_finger_beside_a_handle_takes_the_nearer_one() {
    let mut harness = at(PHONE);
    // The section round the title: large enough for all of its handles, once the screen has been touched.
    let section = Some(vec![1]);
    // From where the page starts, which is below the toolbar.
    let mut window = shown(&harness, Region::Canvas);
    window.min.y = page(&harness).top();
    tap(&mut harness, window.center());
    let select = |harness: &mut Harness<'_, App>| {
        harness.state_mut().document_mut().select(section.clone()).unwrap();
        harness.run();
        harness.run_steps(4);
    };
    select(&mut harness);
    let grips = handles(&harness);
    let window = window.intersect(page(&harness));
    let mut taken = Vec::new();
    // On each handle and on its four sides, where no other one is nearer.
    for (name, grip, _) in &grips {
        for by in [vec2(-18.0, 0.0), vec2(18.0, 0.0), vec2(0.0, -18.0), vec2(0.0, 18.0), vec2(0.0, 0.0)] {
            let beside = grip.center() + by;
            if !window.shrink(2.0).contains(beside) {
                continue;
            }
            let nearest = grips.iter().min_by(|a, b| a.1.distance_to_pos(beside).total_cmp(&b.1.distance_to_pos(beside))).unwrap();
            if nearest.0 != *name {
                continue;
            }
            let sideways = !name.contains("top") && !name.contains("bottom");
            let to = beside + if sideways { vec2(if beside.x > 180.0 { -12.0 } else { 12.0 }, 0.0) } else { vec2(0.0, 12.0) };
            let before = handles(&harness);
            touch(&mut harness, TouchPhase::Start, beside);
            touch(&mut harness, TouchPhase::Move, beside + (to - beside) * 0.7);
            touch(&mut harness, TouchPhase::Move, to);
            frames(&mut harness, 2);
            assert!(harness.state().status().contains("size handle"), "{name} {by}: {}", harness.state().status());
            let changed: Vec<_> = handles(&harness).into_iter().zip(before).filter(|(now, was)| now.2 != was.2).map(|(now, _)| now.0).collect();
            assert_eq!(changed, std::slice::from_ref(name), "{by}");
            taken.push(name.clone());
            press(&mut harness, Key::Escape);
            touch(&mut harness, TouchPhase::End, to);
            harness.run();
            assert_eq!(harness.state().document().revision(), 0, "{name}: Escape");
            // A tap there is on the page: it changes no size, and it selects what is under it.
            touch(&mut harness, TouchPhase::Start, beside);
            touch(&mut harness, TouchPhase::Move, beside + vec2(2.0, 1.0));
            touch(&mut harness, TouchPhase::End, beside + vec2(2.0, 1.0));
            harness.run();
            assert_eq!(harness.state().document().revision(), 0, "{name} {by}: a tap {:?}", harness.state().status());
            assert!(harness.state().document().selection().is_some_and(|path| path[0] == 1), "{name}: {:?}", harness.state().document().selection());
            select(&mut harness);
        }
    }
    taken.dedup();
    assert!(taken.len() >= 3, "{taken:?} of {grips:?}");
}

#[test]
fn a_mouse_on_a_computer_with_a_touch_screen_takes_only_the_handle_it_is_on() {
    let mut harness = at(vec2(1100.0, 1000.0));
    let title = rect(&harness, Role::Heading, TITLE);
    tap(&mut harness, title.center());
    harness.state_mut().document_mut().select(Some(vec![1])).unwrap();
    harness.hover_at(title.center());
    harness.run();
    let (_, grip, _) = handles(&harness).remove(0);
    let beside = grip.center() - vec2(15.0, 0.0);
    harness.drag_at(beside);
    harness.run_steps(2);
    harness.hover_at(beside - vec2(20.0, 0.0));
    harness.run_steps(2);
    let status = harness.state().status().to_owned();
    assert!(status.starts_with("Dragging. Let go to drop it"), "it moves the element: {status}");
    harness.drop_at(beside - vec2(20.0, 0.0));
    harness.run();
}

/// The menu bar becomes higher some frames after the layout changes. If the editor draws none of them, a phone shows the menus cut off until it
/// is touched.
#[test]
fn the_layout_is_whole_without_a_touch() {
    let (mut harness, _log) = editor();
    for size in [PHONE, DESKTOP, PHONE] {
        harness.set_size(size);
        harness.run();
        let clips = |harness: &Harness<'_, App>| harness.output().shapes.iter().map(|s| s.clip_rect).collect::<Vec<_>>();
        let shown = clips(&harness);
        harness.step();
        assert_eq!(shown, clips(&harness), "{size:?}");
        let file = rect(&harness, Role::MenuItem, "File");
        assert!(shown[0].contains_rect(file), "{size:?}: the bar shows {:?} of {file:?}", shown[0]);
    }
}
