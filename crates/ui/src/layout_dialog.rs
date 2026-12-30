//! The Lay out dialog (`docs/editor.md` §8): reflow's proposal for a drawing, in words, with the
//! page behind it shown as Accept would leave it. Accept applies it as one command; Cancel leaves
//! everything as it was. When reflow can't tell, the dialog says why and can select the boxes
//! it names.
//!
//! The picture behind the dialog is not drawn here: a clone of the document takes the proposal and
//! the preview lays that page out as any page, so there is one layout code. The sentences say what
//! reflow really does (`docs/reflow.md` §4 to §6), including where that is not what the brief
//! first assumed: reflow never proposes stretched items, so the sentence says where the items sit;
//! notes inside new groups are told too; and "too many" is also reached by groups nested too deep.

use egui::accesskit::Role;
use egui::{Context, Key, Label, Modifiers};
use webcraft_edit::{Command, ElementPath};
use webcraft_model::{Align, Direction, Layout};
use webcraft_reflow::{CantTell, Item, MAX_CHILDREN, MAX_DEPTH, Note, Proposal, propose};

use crate::App;
use crate::layers::element_at;
use crate::properties::number_text;
use crate::tips::Tip;
use crate::tr;

/// How deep the sentences look into groups inside groups. Reflow stops at [`MAX_DEPTH`]; this is
/// a guard that holds whatever a proposal carries.
const LOOK: usize = 32;

/// What the dialog is about.
enum Outcome {
    /// A layout reflow can propose: its sentences, the first of which says the layout.
    Proposal { proposal: Box<Proposal>, lines: Vec<String> },
    /// Reflow can't tell: the reason, and the box it names, if it names one.
    CantTell { reason: String, select: Option<ElementPath> },
}

/// Where the keyboard goes when the dialog closes.
#[derive(Clone, Copy)]
pub(crate) enum Back {
    /// The "Lay out…" button in Properties, which opened it.
    Button,
    /// The layer tree.
    Layers,
}

/// The Lay out dialog's state.
pub(crate) struct LayoutDialog {
    path: ElementPath,
    name: String,
    outcome: Outcome,
    back: Back,
    /// The first button has not had the keyboard yet.
    fresh: bool,
}

/// What the person chose.
enum Choice {
    Accept,
    Cancel,
    Select,
}

impl App {
    /// Edit → Lay out drawing…, or the button in Properties: runs reflow on the selected drawing and
    /// opens the dialog with what it says.
    pub(crate) fn open_layout_dialog(&mut self, ctx: &Context, back: Back) {
        if !self.free_selected() {
            self.status = tr("Select a drawing to lay out.").to_owned();
            return;
        }
        let Some(path) = self.doc.selection().cloned() else { return };
        let Some(element) = self.doc.open_page().and_then(|page| element_at(&page.body, &path)).cloned() else { return };
        let name = if element.name.trim().is_empty() { tr("the drawing").to_owned() } else { element.name.clone() };
        let names: Vec<String> =
            element.children.iter().map(|c| if c.name.trim().is_empty() { tr("Box").to_owned() } else { c.name.clone() }).collect();
        let rects: Vec<_> = element.children.iter().filter_map(|c| c.drawn.clone()).collect();
        let size = self.placed_boxes(ctx).and_then(|boxes| boxes.into_iter().find(|b| b.path == path)).map(|b| (b.w, b.h));
        let outcome = match size {
            None => Outcome::CantTell { reason: tr("The page can't be shown, so the drawing can't be measured.").to_owned(), select: None },
            Some(_) if element.children.is_empty() => {
                Outcome::CantTell { reason: tr("There are no boxes in this drawing to lay out. Draw some first.").to_owned(), select: None }
            }
            Some(size) => match propose(size, &rects) {
                Ok(proposal) => self.preview_proposal(ctx, &path, proposal, &names),
                Err(why) => Outcome::CantTell { reason: cant_tell(&why, &names), select: selects(&why, &path, names.len()) },
            },
        };
        self.layout_dialog = Some(LayoutDialog { path, name, outcome, back, fresh: true });
    }

    /// Applies `proposal` to a clone of the document and shows that page behind the dialog. When
    /// the clone refuses it (the drawing isn't what reflow was given), that is the outcome.
    fn preview_proposal(&mut self, ctx: &Context, path: &ElementPath, proposal: Proposal, names: &[String]) -> Outcome {
        let mut clone = self.doc.clone();
        if let Err(why) = clone.apply(Command::ApplyProposal { path: path.clone(), proposal: proposal.clone() }) {
            return Outcome::CantTell { reason: format!("{} {why}", tr("The layout can't be applied:")), select: None };
        }
        let mut groups = Vec::new();
        group_paths(&proposal.items, &mut path.clone(), &mut groups, 0);
        self.show_preview(ctx, clone.site(), clone.page(), groups);
        let lines = sentences(&proposal, names);
        Outcome::Proposal { proposal: Box::new(proposal), lines }
    }

    /// The Lay out dialog, while it is open (modal). A proposal: the layout, the new groups and the
    /// notes in words, with Accept (which has the keyboard first) and Cancel. Esc cancels. When
    /// reflow can't tell: the reason, Select when it names a box, and Close.
    pub(crate) fn layout_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.layout_dialog.take() else { return };
        let mut choice = None;
        crate::dialog::show(ctx, "webcraft-layout-dialog", |ui| {
            let title = tr("Lay out drawing");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(title);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                choice = Some(Choice::Cancel);
            }
            ui.set_max_width(ui.available_width().min(440.0));
            ui.heading(title);
            ui.add_space(4.0);
            let fresh = std::mem::take(&mut dialog.fresh);
            match &dialog.outcome {
                Outcome::Proposal { lines, .. } => {
                    for line in lines {
                        ui.add(Label::new(line.as_str()).wrap());
                    }
                    ui.add_space(6.0);
                    crate::dialog::last_row(ui, |ui| {
                        let accept = ui.button(tr("Accept")).tip(tr("Applies the proposed layout to the drawing."));
                        if fresh {
                            accept.request_focus();
                        }
                        if accept.clicked() {
                            choice = Some(Choice::Accept);
                        }
                        if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                            choice = Some(Choice::Cancel);
                        }
                    });
                }
                Outcome::CantTell { reason, select } => {
                    ui.add(Label::new(reason.as_str()).wrap());
                    ui.add_space(6.0);
                    crate::dialog::last_row(ui, |ui| {
                        if select.is_some() {
                            let button = ui.button(tr("Select")).tip(tr("Selects the elements that block the layout."));
                            if fresh {
                                button.request_focus();
                            }
                            if button.clicked() {
                                choice = Some(Choice::Select);
                            }
                        }
                        let close = ui.button(tr("Close")).tip(tr("Closes this window and changes nothing."));
                        if fresh && select.is_none() {
                            close.request_focus();
                        }
                        if close.clicked() {
                            choice = Some(Choice::Cancel);
                        }
                    });
                }
            }
        });
        let Some(choice) = choice else {
            self.layout_dialog = Some(dialog);
            return;
        };
        self.clear_preview();
        match (choice, dialog.outcome) {
            (Choice::Accept, Outcome::Proposal { proposal, lines }) => {
                let said = format!("{} {}: {}", tr("Laid out"), dialog.name, lines.first().map_or("", String::as_str));
                self.layers.focus = true;
                self.change(Command::ApplyProposal { path: dialog.path, proposal: *proposal }, &said);
            }
            (Choice::Select, Outcome::CantTell { select: Some(path), .. }) => {
                self.layers.focus = true;
                if let Err(why) = self.doc.select(Some(path)) {
                    self.status = format!("{} {why}", tr("Couldn't select that:"));
                }
            }
            (_, outcome) => {
                let closed = matches!(outcome, Outcome::CantTell { .. });
                match dialog.back {
                    Back::Button => self.props.focus_lay_out(),
                    Back::Layers => self.layers.focus = true,
                }
                self.status = if closed { tr("Closed.") } else { tr("Cancelled.") }.to_owned();
            }
        }
    }
}

/// The box a "can't tell" names, for Select: the first of an overlapping pair, or the box with the
/// bad rectangle. The others name no box.
fn selects(why: &CantTell, drawing: &ElementPath, children: usize) -> Option<ElementPath> {
    let index = match why {
        CantTell::Overlap(first, _) => *first,
        CantTell::BadRect(index) if *index != usize::MAX => *index,
        _ => return None,
    };
    (index < children).then(|| {
        let mut path = drawing.clone();
        path.push(index);
        path
    })
}

/// Why reflow can't tell, as a sentence. `names` are the drawing's boxes in their own order.
fn cant_tell(why: &CantTell, names: &[String]) -> String {
    let name = |index: usize| names.get(index).map_or(tr("A box"), String::as_str).to_owned();
    match why {
        CantTell::Overlap(a, b) => [name(*a).as_str(), tr("and"), name(*b).as_str(), tr("overlap. Move them apart and lay out again.")].join(" "),
        CantTell::Tangled => {
            tr("These boxes interlock, so they aren't a row, a column or a grid. Move them so they line up, or group some first.").to_owned()
        }
        // Reflow also gives this when groups inside groups go deeper than it follows.
        CantTell::TooMany => {
            [tr("A drawing can lay out at most"), &MAX_CHILDREN.to_string(), tr("boxes, in groups no more than"), &MAX_DEPTH.to_string(), tr("deep.")]
                .join(" ")
        }
        // Reflow also refuses a position that isn't a number, not only the size.
        CantTell::BadRect(index) if *index == usize::MAX => tr("The drawing's own size can't be used.").to_owned(),
        CantTell::BadRect(index) => [tr("The drawn position or size of"), name(*index).as_str(), tr("can't be used.")].join(" "),
    }
}

/// The paths of the groups a proposal makes, with their names, as they will be once it is applied
/// to the drawing at `at`. Items are in the order the children will have.
fn group_paths(items: &[Item], at: &mut ElementPath, out: &mut Vec<(ElementPath, String)>, depth: usize) {
    if depth > LOOK {
        return;
    }
    for (index, item) in items.iter().enumerate() {
        if let Item::Group { name, proposal, .. } = item {
            at.push(index);
            out.push((at.clone(), name.clone()));
            group_paths(&proposal.items, at, out, depth.saturating_add(1));
            at.pop();
        }
    }
}

/// What a proposal says, in sentences: first the layout, then the new groups by name, then each
/// note (those of groups inside it too).
fn sentences(proposal: &Proposal, names: &[String]) -> Vec<String> {
    let mut lines = vec![layout_sentence(&proposal.layout)];
    let mut groups = Vec::new();
    collect_groups(&proposal.items, &mut groups, 0);
    if !groups.is_empty() {
        let mut list = commas(&groups);
        list.push('.');
        lines.push([tr("New groups:"), list.as_str()].join(" "));
    }
    notes(proposal, names, &mut lines, 0);
    lines
}

fn collect_groups(items: &[Item], out: &mut Vec<String>, depth: usize) {
    if depth > LOOK {
        return;
    }
    for item in items {
        if let Item::Group { name, proposal, .. } = item {
            out.push(name.clone());
            collect_groups(&proposal.items, out, depth.saturating_add(1));
        }
    }
}

fn notes(proposal: &Proposal, names: &[String], out: &mut Vec<String>, depth: usize) {
    if depth > LOOK {
        return;
    }
    for note in &proposal.notes {
        out.push(note_sentence(note, proposal, names));
    }
    for item in &proposal.items {
        if let Item::Group { proposal, .. } = item {
            notes(proposal, names, out, depth.saturating_add(1));
        }
    }
}

/// The name of an item: its box's, or its group's.
fn item_name(item: &Item, names: &[String]) -> String {
    match item {
        Item::Child { index, .. } => names.get(*index).cloned().unwrap_or_else(|| tr("Box").to_owned()),
        Item::Group { name, .. } => name.clone(),
    }
}

/// One note as a sentence. `owner` is the proposal the note belongs to, which knows the gap the
/// uneven ones will be made.
fn note_sentence(note: &Note, owner: &Proposal, names: &[String]) -> String {
    match note {
        Note::UnevenGaps(gaps) => {
            let measured = numbers(gaps);
            let after = match &owner.layout {
                // Reflow turns a space-between row's gap into 0 and spreads the boxes instead.
                Layout::Stack(stack) if stack.main == Align::SpaceBetween => {
                    vec![tr("They'll be spread evenly between the ends instead.").to_owned()]
                }
                Layout::Stack(stack) => vec![tr("They'll all be").to_owned(), number_text(stack.gap.round()), tr("px.").to_owned()],
                _ => vec![tr("They'll be made even.").to_owned()],
            };
            let mut parts = vec![tr("The gaps were uneven:").to_owned(), measured, tr("px.").to_owned()];
            parts.extend(after);
            parts.join(" ")
        }
        Note::MixedAlignment => tr("The boxes don't line up on one edge, so they'll line up at the start.").to_owned(),
        Note::Reordered => {
            let order: Vec<String> = owner.items.iter().map(|item| item_name(item, names)).collect();
            let mut list = commas(&order);
            list.push(',');
            [tr("The reading order will be"), list.as_str(), tr("not the order they were drawn in.")].join(" ")
        }
        // Reflow gives each column the width of the widest box drawn in it, in pixels.
        Note::FixedColumns => tr("The grid's columns keep the width of the widest box drawn in each, so they won't change with the page.").to_owned(),
        Note::RowGapDiffers { column, row } => [
            tr("Rows were"),
            number_text(row.round()).as_str(),
            tr("px apart and columns"),
            number_text(column.round()).as_str(),
            tr("px; both will be"),
            number_text(column.round()).as_str(),
            tr("px."),
        ]
        .join(" "),
    }
}

/// The layout in one sentence: "A column, 24 px apart, 16 px padding, items at the start."
fn layout_sentence(layout: &Layout) -> String {
    let mut parts: Vec<String> = Vec::new();
    match layout {
        Layout::Flow | Layout::Free => return tr("Normal flow.").to_owned(),
        Layout::Stack(stack) => {
            parts.push(
                match stack.direction {
                    Direction::Row => tr("A row"),
                    Direction::Column => tr("A column"),
                }
                .to_owned(),
            );
            // Reflow's "space between" has no gap of its own.
            parts.push(if stack.main == Align::SpaceBetween {
                tr("spread between the ends").to_owned()
            } else {
                [number_text(stack.gap.round()).as_str(), tr("px apart")].join(" ")
            });
            if let Some(text) = padding_text(&stack.padding) {
                parts.push(text);
            }
            parts.push(
                match stack.cross {
                    Align::Start => tr("items at the start"),
                    Align::Center => tr("items centred"),
                    Align::End => tr("items at the end"),
                    Align::Stretch | Align::SpaceBetween => tr("items stretched"),
                }
                .to_owned(),
            );
        }
        Layout::Grid(grid) => {
            let columns = grid.columns.len();
            parts.push([tr("A grid of"), columns.to_string().as_str(), if columns == 1 { tr("column") } else { tr("columns") }].join(" "));
            parts.push([number_text(grid.gap.round()).as_str(), tr("px apart")].join(" "));
            if let Some(text) = padding_text(&grid.padding) {
                parts.push(text);
            }
        }
    }
    let mut text = parts.join(", ");
    text.push('.');
    text
}

/// "16 px padding", or the four sides when they differ; `None` when there is none.
fn padding_text(padding: &[f64; 4]) -> Option<String> {
    if padding.iter().all(|p| p.round() == 0.0) {
        return None;
    }
    let first = padding.first().copied().unwrap_or(0.0).round();
    if padding.iter().all(|p| p.round() == first) {
        return Some([number_text(first).as_str(), tr("px padding")].join(" "));
    }
    let sides: Vec<String> = padding.iter().map(|p| number_text(p.round())).collect();
    Some([tr("padding"), commas(&sides).as_str(), tr("px")].join(" "))
}

/// Whole pixels as a list: "20, 20 and 36".
fn numbers(values: &[f64]) -> String {
    let texts: Vec<String> = values.iter().map(|v| number_text(v.round())).collect();
    match texts.split_last() {
        Some((last, rest)) if !rest.is_empty() => [commas(rest).as_str(), tr("and"), last.as_str()].join(" "),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

fn commas(items: &[String]) -> String {
    items.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use webcraft_model::{Rect, Stack};

    fn names() -> Vec<String> {
        ["Title", "Hero", "Intro"].iter().map(|n| (*n).to_owned()).collect()
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn a_row_is_a_sentence_with_its_gap_padding_and_where_the_items_sit() {
        let p = propose((400.0, 64.0), &[rect(20.0, 20.0, 80.0, 24.0), rect(120.0, 20.0, 80.0, 24.0), rect(220.0, 20.0, 80.0, 24.0)]).unwrap();
        assert_eq!(layout_sentence(&p.layout), "A row, 20 px apart, 20 px padding, items at the start.");
    }

    #[test]
    fn a_column_with_different_sides_lists_them_and_stretch_is_told_if_a_layout_has_it() {
        let stack = Stack { direction: Direction::Column, gap: 24.0, padding: [16.0, 8.0, 16.0, 8.0], cross: Align::Stretch, ..Stack::default() };
        assert_eq!(layout_sentence(&Layout::Stack(stack)), "A column, 24 px apart, padding 16, 8, 16, 8 px, items stretched.");
    }

    #[test]
    fn a_grid_and_normal_flow_have_their_own_sentences() {
        let rects: Vec<Rect> = (0..6).map(|i| rect(f64::from(i % 3) * 340.0, f64::from(i / 3) * 260.0, 320.0, 240.0)).collect();
        let p = propose((1000.0, 500.0), &rects).unwrap();
        assert_eq!(layout_sentence(&p.layout), "A grid of 3 columns, 20 px apart.");
        assert_eq!(layout_sentence(&Layout::Flow), "Normal flow.");
    }

    #[test]
    fn uneven_gaps_name_the_measured_gaps_and_the_gap_they_become() {
        let rects = [rect(20.0, 20.0, 80.0, 24.0), rect(120.0, 20.0, 80.0, 24.0), rect(220.0, 20.0, 80.0, 24.0), rect(336.0, 20.0, 80.0, 24.0)];
        let p = propose((500.0, 64.0), &rects).unwrap();
        let lines = sentences(&p, &names());
        assert!(lines.contains(&"The gaps were uneven: 20, 20 and 36 px. They'll all be 20 px.".to_owned()), "{lines:?}");
    }

    #[test]
    fn reordered_names_the_boxes_in_their_new_order() {
        let rects = [rect(16.0, 160.0, 100.0, 40.0), rect(16.0, 64.0, 268.0, 80.0), rect(16.0, 16.0, 268.0, 32.0)];
        let p = propose((300.0, 216.0), &rects).unwrap();
        let lines = sentences(&p, &names());
        assert!(lines.contains(&"The reading order will be Intro, Hero, Title, not the order they were drawn in.".to_owned()), "{lines:?}");
    }

    #[test]
    fn new_groups_are_listed_by_name_and_their_notes_are_told() {
        // Docs example 6's shape: a hero row above three cards makes groups.
        let rects = [
            rect(40.0, 40.0, 440.0, 60.0),
            rect(40.0, 120.0, 440.0, 80.0),
            rect(520.0, 40.0, 440.0, 300.0),
            rect(40.0, 400.0, 293.0, 160.0),
            rect(353.0, 400.0, 293.0, 160.0),
            rect(667.0, 400.0, 293.0, 160.0),
        ];
        let p = propose((1000.0, 600.0), &rects).unwrap();
        let lines = sentences(&p, &["A", "B", "C", "D", "E", "F"].map(String::from));
        assert!(lines.iter().any(|l| l == "New groups: Row 1, Column 1, Row 2."), "{lines:?}");
    }

    #[test]
    fn reasons_are_sentences_that_name_the_boxes() {
        assert_eq!(cant_tell(&CantTell::Overlap(1, 2), &names()), "Hero and Intro overlap. Move them apart and lay out again.");
        assert!(cant_tell(&CantTell::Tangled, &names()).starts_with("These boxes interlock"));
        assert_eq!(cant_tell(&CantTell::TooMany, &names()), "A drawing can lay out at most 500 boxes, in groups no more than 16 deep.");
        assert_eq!(cant_tell(&CantTell::BadRect(0), &names()), "The drawn position or size of Title can't be used.");
        assert_eq!(cant_tell(&CantTell::BadRect(usize::MAX), &names()), "The drawing's own size can't be used.");
    }

    #[test]
    fn select_names_the_first_of_an_overlapping_pair_and_nothing_for_the_rest() {
        let drawing = vec![0, 3];
        assert_eq!(selects(&CantTell::Overlap(1, 2), &drawing, 3), Some(vec![0, 3, 1]));
        assert_eq!(selects(&CantTell::BadRect(2), &drawing, 3), Some(vec![0, 3, 2]));
        assert_eq!(selects(&CantTell::BadRect(usize::MAX), &drawing, 3), None);
        assert_eq!(selects(&CantTell::Tangled, &drawing, 3), None);
        assert_eq!(selects(&CantTell::Overlap(5, 6), &drawing, 3), None, "an index that isn't a box names nothing");
    }

    #[test]
    fn group_paths_follow_the_order_the_children_will_have() {
        let rects = [rect(40.0, 40.0, 440.0, 60.0), rect(40.0, 120.0, 440.0, 80.0), rect(520.0, 40.0, 440.0, 300.0)];
        let p = propose((1000.0, 400.0), &rects).unwrap();
        let mut out = Vec::new();
        group_paths(&p.items, &mut vec![0, 1], &mut out, 0);
        assert_eq!(out.first().map(|(path, _)| path.clone()), Some(vec![0, 1, 0]));
    }
}
