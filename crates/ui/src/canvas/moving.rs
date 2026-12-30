//! Moving an element in the flow, by dragging it on the canvas (WC-23b, `docs/design.md` §16.1).
//!
//! Press on the selected element and drag: where it would land is shown, a line between siblings or
//! an outline round the container it would go into, found from the boxes the preview placed. Only
//! places the content rules allow are offered. Releasing sends the existing `Move` command, so one
//! drag is one undo step; Escape cancels; a drag shorter than a click is a click. Nothing is
//! absolute: the element is only put in another place in the order. The same moves are made without
//! a pointer by Alt and the arrow keys (`App::shift`), which the layer tree uses too.

use std::collections::HashMap;

use egui::{Color32, Pos2, Rect, Response, Stroke, StrokeKind, Ui, vec2};
use webcraft_edit::{Document, ElementPath};
use webcraft_model::{Element, Page as ModelPage, Role, page_content_ok};

use super::{Act, App, Item, Page, accent, tag_chip};
use crate::layers::{children_at, element_at};
use crate::tr;

/// A press that ends within this many CSS px of where it began was a click.
const CLICK: f64 = 8.0;
/// How far inside a box the pointer has to be for the box to take what is dropped: nearer its
/// edge it means "beside this box", not "inside it".
const EDGE: f64 = 8.0;
/// The thickness of the drop line, in points.
const LINE: f32 = 3.0;

/// A drag of the selected element that is going on.
pub(crate) struct Moving {
    path: ElementPath,
    /// Where the pointer was pressed.
    origin: Pos2,
    /// What the element is called in the label that follows the pointer.
    label: String,
    /// Where it would land if let go now, and why not where the pointer is, if that is a place it can't go.
    target: Option<Target>,
    why: Option<String>,
    /// A handover locks this element (or something inside it): no drop line, and the reason was said when the drag started.
    locked: bool,
}

/// A place to drop: the parent, and the position among its children once the element has left its old place (what `Move` takes).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Target {
    parent: ElementPath,
    index: usize,
    /// The container's box (x, y, w, h in CSS px); `None` for the page itself.
    container: Option<[f64; 4]>,
    /// The line to draw, in CSS px, where it lands among siblings; `None` in an empty container.
    line: Option<[f64; 4]>,
    /// This is where the element is already.
    same: bool,
}

/// Whether `a` and `b` share some height.
fn overlap_y(a: &webcraft_preview::Placed, b: &webcraft_preview::Placed) -> bool {
    a.y < b.y + b.h && b.y < a.y + a.h
}

/// The path of the parent of `path`, after the element at `moved` has left: an element after it in
/// the same list is one place nearer the start.
fn after_removal(path: &[usize], moved: &[usize]) -> ElementPath {
    let mut out = path.to_vec();
    if let Some((&last, list)) = moved.split_last()
        && path.len() > list.len()
        && path.starts_with(list)
        && let Some(at) = out.get_mut(list.len())
        && *at > last
    {
        *at -= 1;
    }
    out
}

/// Why the content rules (WC-10) refuse the element at `path` going to `index` in `parent`, or
/// `None`: the page as it would be, asked the one question the document asks.
fn refusal(body: &[Element], path: &[usize], parent: &[usize], index: usize) -> Option<String> {
    let mut copy = body.to_vec();
    let (&last, list) = path.split_last()?;
    let siblings = if list.is_empty() { Some(&mut copy) } else { element_mut(&mut copy, list).map(|e| &mut e.children) }?;
    if last >= siblings.len() {
        return None;
    }
    let moved = siblings.remove(last);
    let target = after_removal(parent, path);
    let kids = if target.is_empty() { Some(&mut copy) } else { element_mut(&mut copy, &target).map(|e| &mut e.children) }?;
    if index > kids.len() {
        return None;
    }
    kids.insert(index, moved);
    page_content_ok(&ModelPage {
        slug: String::new(),
        title: String::new(),
        body: copy,
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    })
    .err()
    .map(|e| e.why)
}

/// Whether `el` or anything inside it is locked. A role does not pass down, so the children are walked too.
fn holds_locked(el: &Element) -> bool {
    let mut stack = vec![el];
    while let Some(element) = stack.pop() {
        if element.role == Role::Locked {
            return true;
        }
        stack.extend(element.children.iter());
    }
    false
}

/// Why moving the element at `path` is refused, when a handover locks it or something inside it.
/// `None` when the move is not locked: the content rules still judge the landing place.
/// The sentence is the document's own, from a move that is not applied to `doc`.
pub(super) fn locked_move_reason(doc: &Document, path: &[usize]) -> Option<String> {
    if !doc.site().handover {
        return None;
    }
    let body = &doc.open_page()?.body;
    if !element_at(body, path).is_some_and(holds_locked) {
        return None;
    }
    let parent = path.split_last().map(|(_, parents)| parents.to_vec()).unwrap_or_default();
    let index = path.last().copied().unwrap_or(0);
    let mut probe = doc.clone();
    match probe.apply(webcraft_edit::Command::Move { path: path.to_vec(), parent, index }) {
        Err(why) => Some(format!("{} {why}", tr("Couldn't change the page:"))),
        Ok(()) => None,
    }
}

fn element_mut<'a>(body: &'a mut [Element], path: &[usize]) -> Option<&'a mut Element> {
    let (first, rest) = path.split_first()?;
    let mut element = body.get_mut(*first)?;
    for index in rest {
        element = element.children.get_mut(*index)?;
    }
    Some(element)
}

/// Whether the point is in the box.
fn inside(b: &webcraft_preview::Placed, (x, y): (f64, f64)) -> bool {
    x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h
}

/// Where the element at `moving` would land with the pointer at `at` (CSS px on the page): in the
/// deepest box under the pointer that may hold it (not too near that box's edge), else in a box
/// around that, else in the page. Among the children it is put before the first one the pointer
/// has not passed, in reading order. The second is why the deepest place was refused, if it was.
pub(super) fn drop_target(body: &[Element], items: &[Item], moving: &[usize], at: (f64, f64)) -> (Option<Target>, Option<String>) {
    let boxes: HashMap<&[usize], &Item> = items.iter().filter(|i| !i.again).map(|i| (i.placed.path.as_slice(), i)).collect();
    // The boxes under the pointer, deepest first (later in the document first among equals).
    let mut around: Vec<&Item> = items
        .iter()
        .filter(|i| !i.placed.path.starts_with(moving) && !i.free && inside(&i.placed, at))
        .filter(|i| {
            let p = &i.placed;
            let edge = EDGE.min(p.w / 4.0).min(p.h / 4.0);
            at.0 >= p.x + edge && at.0 < p.x + p.w - edge && at.1 >= p.y + edge && at.1 < p.y + p.h - edge
        })
        .collect();
    around.sort_by_key(|i| std::cmp::Reverse(i.placed.path.len()));
    let mut parents: Vec<Vec<usize>> = around.iter().map(|i| i.placed.path.clone()).collect();
    parents.push(Vec::new());

    let mut first_why = None;
    for parent in parents {
        let Some(kids) = children_at(body, &parent) else { continue };
        // The children that stay where they are, with the box each has.
        let rest: Vec<(usize, Option<&Item>)> = (0..kids.len())
            .filter(|i| {
                let mut p = parent.clone();
                p.push(*i);
                p != moving
            })
            .map(|i| {
                let mut p = parent.clone();
                p.push(i);
                (i, boxes.get(p.as_slice()).copied())
            })
            .collect();
        let placed: Vec<&webcraft_preview::Placed> = rest.iter().filter_map(|(_, i)| i.map(|i| &i.placed)).collect();
        // A child is beside another when the two share some height; before the pointer when the
        // pointer is below it, or level with it and past its middle (beside), or past its middle (alone).
        let beside = |b: &webcraft_preview::Placed| placed.iter().any(|o| !std::ptr::eq(*o, b) && overlap_y(o, b));
        let passed = |b: &webcraft_preview::Placed| {
            if beside(b) { at.1 > b.y + b.h || (at.1 >= b.y && at.0 >= b.x + b.w / 2.0) } else { at.1 >= b.y + b.h / 2.0 }
        };
        let mut index = rest.len();
        let mut line = None;
        let mut before_first = None;
        for (position, (_, item)) in rest.iter().enumerate() {
            let Some(item) = item else { continue };
            if !passed(&item.placed) {
                index = position;
                before_first = Some(&item.placed);
                break;
            }
        }
        match before_first {
            Some(b) if beside(b) => line = Some([b.x, b.y, 0.0, b.h]),
            Some(b) => line = Some([b.x, b.y, b.w, 0.0]),
            None => {
                if let Some(b) = placed.last() {
                    line = if beside(b) { Some([b.x + b.w, b.y, 0.0, b.h]) } else { Some([b.x, b.y + b.h, b.w, 0.0]) };
                }
            }
        }
        if let Some(why) = refusal(body, moving, &parent, index) {
            first_why.get_or_insert(why);
            continue;
        }
        let container = boxes.get(parent.as_slice()).map(|i| [i.placed.x, i.placed.y, i.placed.w, i.placed.h]);
        let same = moving.split_last().is_some_and(|(&last, list)| list == parent.as_slice() && last == index);
        return (Some(Target { parent, index, container, line, same }), first_why);
    }
    (None, first_why)
}

impl Moving {
    /// Where the pointer was pressed, where that place of the page is now.
    pub(super) fn origin(&self) -> Pos2 {
        self.origin
    }

    /// The page scrolled under the drag by `by`.
    pub(super) fn scrolled(&mut self, by: egui::Vec2) {
        self.origin += by;
    }
}

impl App {
    /// Starts (when a drag has `began`), follows and ends a drag of the selected flow element, with the pointer on `surface`. A drag of a drawn box is the
    /// drawing's (`drawing.rs`), not this.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn flow_drag(&mut self, ui: &Ui, page: &Page, surface: &Response, began: bool, page_rect: Rect, scale: f32, acts: &mut Vec<Act>) {
        let to_css = |p: Pos2| ((f64::from(p.x - page_rect.min.x)) / f64::from(scale), (f64::from(p.y - page_rect.min.y)) / f64::from(scale));
        if began
            && self.canvas.gesture.is_none()
            && self.canvas.editing.is_none()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            && let Some(path) = self.doc.selection().cloned()
            && let Some(item) = page.items.iter().find(|i| i.placed.path == path)
            && item.drawn.is_none()
            && inside(&item.placed, to_css(origin))
            // On the element or what is inside it (a link fills its list item), but not inside a drawing, whose boxes are the
            // drawing's own to press and drag.
            && (!item.free || page.items.iter().rev().find(|i| inside(&i.placed, to_css(origin))).is_some_and(|i| i.placed.path == path))
        {
            let label = if item.name.is_empty() { item.kind.to_owned() } else { format!("{}: {}", item.kind, item.name) };
            let reason = locked_move_reason(&self.doc, &path);
            let locked = reason.is_some();
            self.canvas.moving = Some(Moving { path, origin, label, target: None, why: None, locked });
            self.status = match reason {
                Some(reason) => reason,
                None => tr("Dragging. Let go to drop it, Escape cancels. Without a pointer: Alt with the arrow keys.").to_owned(),
            };
        }
        // Where it was let go, too: a finger that lifts has no latest position.
        let now = ui.input(|i| i.pointer.interact_pos());
        let Some(moving) = self.canvas.moving.as_mut() else { return };
        let Some(body) = self.doc.open_page().map(|p| &p.body) else {
            self.canvas.moving = None;
            return;
        };
        let origin = moving.origin;
        let far = |p: Pos2| {
            let (dx, dy) = (f64::from(p.x - origin.x) / f64::from(scale.max(0.01)), f64::from(p.y - origin.y) / f64::from(scale.max(0.01)));
            dx.abs().max(dy.abs()) >= CLICK
        };
        // A locked element never gets a landing place, so no drop line is drawn.
        if !moving.locked && (surface.dragged() || surface.drag_stopped()) {
            match now.filter(|p| far(*p)) {
                Some(p) => {
                    let (target, why) = drop_target(body, &page.items, &moving.path, to_css(p));
                    moving.target = target;
                    moving.why = why;
                }
                None => {
                    moving.target = None;
                    moving.why = None;
                }
            }
        }
        if !surface.drag_stopped() {
            return;
        }
        let Some(done) = self.canvas.moving.take() else { return };
        let travelled = now.is_some_and(far);
        // A locked element was refused when the drag started. Letting go changes nothing.
        if !done.locked {
            if !travelled {
                // A short drag is a click: it selects what is under the pointer, as a click does.
                let to = to_css(done.origin);
                let hit = page.items.iter().rev().find(|i| inside(&i.placed, to)).map(|i| i.placed.path.clone());
                acts.push(Act::Select(hit));
                self.status = String::new();
            } else if let Some(target) = done.target {
                if target.same {
                    self.status = tr("It stays where it was.").to_owned();
                } else {
                    acts.push(Act::Move { path: done.path, parent: target.parent, index: target.index });
                }
            } else {
                self.status = match done.why {
                    Some(why) => format!("{} {why}", tr("It can't go there:")),
                    None => tr("It can't go there.").to_owned(),
                };
            }
        }
    }

    /// Escape while dragging: the element stays where it was.
    pub(crate) fn cancel_move(&mut self) -> bool {
        let was = self.canvas.moving.take().is_some();
        if was {
            self.status = tr("Move cancelled.").to_owned();
        }
        was
    }

    /// The drop line or outline, and the label that follows the pointer, while dragging.
    pub(super) fn paint_move(&self, ui: &Ui, painter: &egui::Painter, page_rect: Rect, scale: f32) {
        let Some(moving) = self.canvas.moving.as_ref() else { return };
        let accent = accent(ui);
        let at = |x: f64, y: f64| page_rect.min + vec2(x as f32 * scale, y as f32 * scale);
        // Below the pointer, or above a finger, which covers what is under it.
        let beside = if ui.input(|i| i.any_touches()) { vec2(-20.0, -56.0) } else { vec2(12.0, 12.0) };
        if moving.locked {
            if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                let text = format!("{} ({})", moving.label, tr("locked"));
                tag_chip(ui, painter, pos + beside, &text, Color32::from_gray(90));
            }
            return;
        }
        if let Some(target) = &moving.target {
            let container = match target.container {
                Some([x, y, w, h]) => Rect::from_min_max(at(x, y), at(x + w, y + h)),
                None => page_rect,
            };
            painter.rect_stroke(container, 0.0, Stroke::new(2.0, accent), StrokeKind::Inside);
            if let Some([x, y, w, h]) = target.line {
                let line = Rect::from_min_max(at(x, y), at(x + w, y + h))
                    .expand2(vec2(if w == 0.0 { LINE / 2.0 } else { 0.0 }, if h == 0.0 { LINE / 2.0 } else { 0.0 }));
                painter.rect_filled(line, 0.0, accent);
            }
        }
        if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
            let text = if moving.target.is_some() { moving.label.clone() } else { format!("{} ({})", moving.label, tr("can't drop here")) };
            let colour = if moving.target.is_some() { accent } else { Color32::from_gray(90) };
            tag_chip(ui, painter, pos + beside, &text, colour);
        }
    }

    /// Whether the selected element is a flow element that Alt and the arrows move on the canvas: not a drawn box (the arrows
    /// move and resize those).
    pub(super) fn flow_selected(&self) -> Option<ElementPath> {
        let path = self.doc.selection()?;
        let element = element_at(&self.doc.open_page()?.body, path)?;
        element.drawn.is_none().then(|| path.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::super::Content;
    use super::*;
    use webcraft_model::Tag;
    use webcraft_preview::Placed;

    fn item(path: &[usize], x: f64, y: f64, w: f64, h: f64) -> Item {
        Item {
            placed: Placed { path: path.to_vec(), x, y, w, h, words: webcraft_preview::Words::of_page(&Default::default()), text: None },
            kind: "Box",
            name: String::new(),
            node: None,
            again: false,
            example: false,
            free: false,
            drawn: None,
            color: Color32::BLACK,
            background: None,
            content: Content::Nothing,
        }
    }

    /// A page of a main holding three paragraphs one above the other, and a heading after the main.
    fn column() -> (Vec<Element>, Vec<Item>) {
        let p = |t: &str| Element::new(Tag::P, "").with_text(t);
        let body = vec![Element::new(Tag::Main, "").with_children(vec![p("a"), p("b"), p("c")]), Element::new(Tag::Heading(1), "").with_text("h")];
        let items = vec![
            item(&[0], 0.0, 0.0, 300.0, 150.0),
            item(&[0, 0], 0.0, 0.0, 300.0, 50.0),
            item(&[0, 1], 0.0, 50.0, 300.0, 50.0),
            item(&[0, 2], 0.0, 100.0, 300.0, 50.0),
            item(&[1], 0.0, 150.0, 300.0, 30.0),
        ];
        (body, items)
    }

    #[test]
    fn among_stacked_siblings_the_pointer_picks_the_gap_by_the_middle_of_each() {
        let (body, items) = column();
        // The heading dragged over the lower half of the first paragraph: the paragraph can't hold it, so the main does, after "a".
        let (target, _) = drop_target(&body, &items, &[1], (150.0, 40.0));
        let target = target.expect("a place");
        assert_eq!((target.parent.clone(), target.index), (vec![0], 1));
        assert_eq!(target.line, Some([0.0, 50.0, 300.0, 0.0]), "a horizontal line along the top of the paragraph it goes before");
        assert_eq!(target.container, Some([0.0, 0.0, 300.0, 150.0]));
        // Over the upper half of the first: before it.
        let (target, _) = drop_target(&body, &items, &[1], (150.0, 10.0));
        assert_eq!(target.map(|t| t.index), Some(0));
        // Past the last: at the end, the line along its bottom.
        let (target, _) = drop_target(&body, &items, &[1], (150.0, 140.0));
        let target = target.expect("a place");
        assert_eq!((target.index, target.line), (3, Some([0.0, 150.0, 300.0, 0.0])));
    }

    #[test]
    fn side_by_side_siblings_are_ordered_by_x_and_get_a_vertical_line() {
        let body = vec![
            Element::new(Tag::Div, "").with_children(vec![Element::new(Tag::P, "").with_text("a"), Element::new(Tag::P, "").with_text("b")]),
            Element::new(Tag::Heading(1), "").with_text("h"),
        ];
        let items = vec![
            item(&[0], 0.0, 0.0, 300.0, 50.0),
            item(&[0, 0], 0.0, 0.0, 150.0, 50.0),
            item(&[0, 1], 150.0, 0.0, 150.0, 50.0),
            item(&[1], 0.0, 50.0, 300.0, 30.0),
        ];
        let (target, _) = drop_target(&body, &items, &[1], (200.0, 25.0));
        let target = target.expect("a place");
        assert_eq!(target.index, 1, "left of the middle of the second");
        assert_eq!(target.line, Some([150.0, 0.0, 0.0, 50.0]), "a vertical line at its left edge");
        let (target, _) = drop_target(&body, &items, &[1], (280.0, 25.0));
        assert_eq!(target.map(|t| t.index), Some(2));
    }

    #[test]
    fn an_empty_container_takes_it_inside_with_no_line_and_the_moved_element_is_never_a_target() {
        let body = vec![Element::new(Tag::Div, ""), Element::new(Tag::P, "").with_text("p")];
        let items = vec![item(&[0], 0.0, 0.0, 300.0, 60.0), item(&[1], 0.0, 60.0, 300.0, 20.0)];
        let (target, _) = drop_target(&body, &items, &[1], (150.0, 30.0));
        let target = target.expect("a place");
        assert_eq!((target.parent.clone(), target.index, target.line), (vec![0], 0, None));
        // Over itself, a paragraph's own box is not a place for itself: the page takes it, where it is.
        let (target, _) = drop_target(&body, &items, &[1], (150.0, 70.0));
        assert!(target.is_some_and(|t| t.parent.is_empty() && t.same));
    }

    #[test]
    fn a_place_the_content_rules_refuse_is_not_offered_and_says_why() {
        // A list item over a section: nothing around holds an item.
        let body = vec![Element::new(Tag::Ul, "").with_children(vec![Element::new(Tag::Li, "").with_text("x")]), Element::new(Tag::Section, "")];
        let items = vec![item(&[0], 0.0, 0.0, 300.0, 40.0), item(&[0, 0], 0.0, 0.0, 300.0, 40.0), item(&[1], 0.0, 40.0, 300.0, 100.0)];
        let (target, why) = drop_target(&body, &items, &[0, 0], (150.0, 90.0));
        assert_eq!(target, None);
        assert!(why.is_some_and(|w| w.contains("list item")));
        // Over the list itself it goes back in the list.
        let (target, _) = drop_target(&body, &items, &[0, 0], (150.0, 20.0));
        assert!(target.is_some_and(|t| t.parent == vec![0]));
    }

    #[test]
    fn what_is_after_a_removed_element_shifts_down_one() {
        assert_eq!(after_removal(&[1, 3, 0], &[1, 0]), vec![1, 2, 0]);
        assert_eq!(after_removal(&[1, 0, 2], &[1, 3]), vec![1, 0, 2]);
        assert_eq!(after_removal(&[2], &[1]), vec![1]);
        assert_eq!(after_removal(&[], &[1]), Vec::<usize>::new());
    }
}
