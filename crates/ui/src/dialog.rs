//! The box of every dialog. In a window with room it is egui's own modal, as large as what it holds. In a window of a phone's size, or over a
//! phone's keyboard (`docs/editor.md` §13.2), it is as wide as the window, its controls are high enough for a finger, what it holds scrolls,
//! and its last row, with the buttons that answer it, stays in view.

use std::hash::{DefaultHasher, Hash, Hasher};

use egui::{Align, Align2, Context, Frame, Id, Layout, Rect, RichText, ScrollArea, Ui, UiBuilder, pos2, vec2};

use crate::narrow;

/// The space between the dialog and the window's edge, and between the dialog's edge and what it holds.
const AROUND: f32 = 8.0;
const INSIDE: f32 = 10.0;

/// How the window is in this frame, for the dialogs, which know no `App`.
#[derive(Clone, Copy, Default)]
pub(crate) struct Room {
    /// The window has no room for a dialog's own size.
    pub(crate) tight: bool,
    /// What scrolls must move at once (`App::still`).
    pub(crate) still: bool,
}

fn room_id() -> Id {
    Id::unique("webcraft-dialog-room")
}

pub(crate) fn set_room(ctx: &Context, room: Room) {
    ctx.data_mut(|d| d.insert_temp(room_id(), room));
}

/// Whether dialogs have no more room than a phone's window.
pub(crate) fn is_tight(ctx: &Context) -> bool {
    room(ctx).tight
}

fn room(ctx: &Context) -> Room {
    ctx.data(|d| d.get_temp(room_id())).unwrap_or_default()
}

/// The dialog that is being drawn, for its last row.
#[derive(Clone, Copy)]
struct Open {
    id: Id,
    /// The part of the window for what it holds, with the last row.
    all: Rect,
    /// The height that the last row has below what scrolls; nothing when it is a row like the others.
    pinned: f32,
}

fn open_id() -> Id {
    Id::unique("webcraft-dialog-open")
}

/// Shows `content` in a dialog. The ids of what it holds are the same with and without room: a field that is typed in keeps the keyboard when a
/// phone turns, and when a tablet's keyboard opens.
pub(crate) fn show<T>(ctx: &Context, id: &'static str, content: impl FnOnce(&mut Ui) -> T) -> T {
    let id = Id::unique(id);
    let room = room(ctx);
    let modal = egui::Modal::new(id);
    let content = |ui: &mut Ui| ui.scope_builder(UiBuilder::new().scope_id(id.with("webcraft-dialog-content")), content).inner;
    // A dialog keeps its size, also while it is closed: after a phone's window it finds its own size again.
    let was_tight = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(id.with("tight")), room.tight));
    let keyboard = id.with("webcraft-dialog-keyboard");
    if let Some(focused) = ctx.data_mut(|d| d.remove_temp::<Option<Id>>(keyboard)).flatten() {
        ctx.memory_mut(|m| m.request_focus(focused));
    }
    if !room.tight {
        if !was_tight {
            return modal.show(ctx, content).inner;
        }
        // Nothing keeps the keyboard in the pass that finds the size: it goes back in the next one.
        let focused = ctx.memory(|m| m.focused());
        ctx.data_mut(|d| d.insert_temp(keyboard, focused));
        let inner = modal.area(egui::Modal::default_area(id).sizing_pass(true)).show(ctx, content).inner;
        ctx.request_discard("a dialog has room again");
        ctx.request_repaint();
        return inner;
    }
    let window = ctx.content_rect();
    let size = window.size() - vec2(2.0, 2.0) * (AROUND + INSIDE);
    let frame = Frame::popup(&ctx.style_of(ctx.theme())).inner_margin(INSIDE);
    let show = |ui: &mut Ui| {
        narrow::for_a_finger(ui);
        ui.set_width(size.x);
        // An area has no more height than egui's own start, or than it had before.
        ui.set_max_height(size.y);
        let pinned: f32 = ctx.data(|d| d.get_temp(id.with("pinned"))).unwrap_or(0.0);
        let all = Rect::from_min_size(ui.cursor().min, size);
        ctx.data_mut(|d| d.insert_temp(open_id(), Open { id, all, pinned }));
        let scroll = ScrollArea::vertical()
            .id_salt("webcraft-dialog-scroll")
            .animated(!room.still)
            .max_height((size.y - pinned).max(narrow::TARGET))
            .auto_shrink([false, true]);
        let inner = scroll.show(ui, |ui| {
            let inner = content(ui);
            narrow::keep_field_in_view(ui);
            keep_focus_in_view(ui);
            inner
        });
        ctx.data_mut(|d| d.remove::<Open>(open_id()));
        if pinned > 0.0 {
            // The row is drawn there already.
            ui.allocate_space(vec2(size.x, pinned - ui.spacing().item_spacing.y));
        }
        inner.inner
    };
    // At the top, so that it stays where it is when what it holds becomes longer, or the phone's keyboard opens.
    let area = egui::Modal::default_area(id).anchor(Align2::LEFT_TOP, vec2(AROUND, AROUND));
    modal.area(area).frame(frame).show(ctx, show).inner
}

/// The last row of a dialog: the buttons that answer it.
pub(crate) fn last_row<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    let ctx = ui.ctx().clone();
    let Some(open) = ctx.data(|d| d.get_temp::<Open>(open_id())) else { return ui.horizontal(content).inner };
    // Where the row would end if nothing scrolled, against the room there is.
    let above = ui.cursor().top() - ui.min_rect().top();
    let known: f32 = ctx.data(|d| d.get_temp(open.id.with("row"))).unwrap_or(narrow::TARGET);
    let pin = above + known > open.all.height();
    let (inner, height) = if pin {
        // One line high: a wrapped line is never less high than the space of its row.
        let place = Rect::from_min_size(pos2(open.all.left(), open.all.bottom() - known), vec2(open.all.width(), narrow::TARGET));
        let layout = Layout::left_to_right(Align::Center).with_main_wrap(true);
        let mut row = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
        row.set_clip_rect(open.all.expand(INSIDE));
        (content(&mut row), row.min_rect().height())
    } else {
        let drawn = ui.horizontal_wrapped(content);
        (drawn.inner, drawn.response.rect.height())
    };
    let pinned = if pin { height + ui.spacing().item_spacing.y } else { 0.0 };
    if (pinned - open.pinned).abs() > 0.5 || (height - known).abs() > 0.5 {
        ctx.data_mut(|d| {
            d.insert_temp(open.id.with("pinned"), pinned);
            d.insert_temp(open.id.with("row"), height);
        });
        // The frame may have had all of its passes: then the next one is right.
        ctx.request_discard("the last row of a dialog has a new place");
        ctx.request_repaint();
    }
    inner
}

/// Scrolls to the control that has just got the keyboard, when it isn't all in view: egui does so for a field that shows, and for nothing else.
fn keep_focus_in_view(ui: &Ui) {
    let ctx = ui.ctx();
    let now = ctx.memory(|m| m.focused());
    let before = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<Option<Id>>(ui.scope_id().with("webcraft-focus-in-view")), now));
    let Some(control) = now.filter(|_| now != before).and_then(|id| ctx.read_response(id)) else { return };
    // The last row is drawn over what scrolls, and is always all in view.
    let hidden = control.interact_rect.height() < control.rect.height() - 0.5;
    if hidden && control.layer_id == ui.layer_id() && control.rect.height() < ui.clip_rect().height() {
        ui.scroll_to_rect(control.rect.expand2(vec2(0.0, INSIDE)), None);
    }
}

/// What a button of the last row came to, as the last words of what scrolls: they come into view when they are new.
pub(crate) fn answer(ui: &mut Ui, text: RichText) {
    let mut words = DefaultHasher::new();
    text.text().hash(&mut words);
    let (words, pass) = (words.finish(), ui.ctx().cumulative_pass_nr());
    let label = ui.label(text);
    let key = ui.scope_id().with("webcraft-dialog-answer");
    let before: Option<(u64, u64)> = ui.ctx().data(|d| d.get_temp(key));
    ui.ctx().data_mut(|d| d.insert_temp(key, (words, pass)));
    if is_tight(ui.ctx()) && before.is_none_or(|(said, at)| said != words || at + 2 < pass) {
        ui.scroll_to_rect(label.rect.expand(INSIDE), None);
    }
}

/// Keeps a dialog no wider than `width` where the window has room for that.
pub(crate) fn set_max_width(ui: &mut Ui, width: f32) {
    if !is_tight(ui.ctx()) {
        ui.set_max_width(width);
    }
}

/// A row of a dialog that goes on below when the window is a phone's.
pub(crate) fn row<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    if is_tight(ui.ctx()) { ui.horizontal_wrapped(content).inner } else { ui.horizontal(content).inner }
}

/// The long list of a dialog, one in each, which scrolls in `area`. Where the whole dialog scrolls the list has no scroll area of its own, because a
/// finger would move the one or the other.
pub(crate) fn list<T>(ui: &mut Ui, area: ScrollArea, content: impl FnOnce(&mut Ui) -> T) -> T {
    let tight = is_tight(ui.ctx());
    let id = ui.scope_id().with("webcraft-dialog-list");
    let content = |ui: &mut Ui| ui.scope_builder(UiBuilder::new().scope_id(id), content).inner;
    ui.scope(|ui| if tight { content(ui) } else { area.show(ui, content).inner }).inner
}

#[cfg(test)]
mod tests {
    use egui::accesskit::Role;
    use egui::{Key, TextEdit, Vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    use super::*;

    #[derive(Default)]
    struct State {
        tight: bool,
        wide_name: String,
        text: String,
        said: Option<String>,
    }

    /// A dialog with a long part, two fields and three buttons.
    fn dialog(size: Vec2, tight: bool) -> Harness<'static, State> {
        let state = State { tight, wide_name: "Verbindung testen".to_owned(), ..State::default() };
        let mut harness = Harness::builder().with_size(size).build_ui_state(
            |ui, state: &mut State| {
                let ctx = &ui.ctx().clone();
                set_room(ctx, Room { tight: state.tight, still: true });
                show(ctx, "test-dialog", |ui| {
                    ui.heading("A dialog");
                    let label = ui.label("First");
                    ui.add(TextEdit::singleline(&mut state.text).desired_width(200.0)).labelled_by(label.id);
                    for line in 0..30 {
                        ui.label(format!("Line {line}"));
                    }
                    let _ = ui.button("Below");
                    if let Some(said) = &state.said {
                        answer(ui, RichText::new(said));
                    }
                    last_row(ui, |ui| {
                        for name in [state.wide_name.as_str(), "Verbinden", "Abbrechen"] {
                            if ui.button(name).clicked() {
                                state.said = Some(format!("{name}: no answer"));
                            }
                        }
                    });
                });
            },
            state,
        );
        harness.run();
        harness
    }

    fn rect(harness: &Harness<'_, State>, label: &str) -> Rect {
        harness.get_by_label(label).rect()
    }

    fn area(harness: &Harness<'_, State>) -> Rect {
        egui::AreaState::load(&harness.ctx, Id::unique("test-dialog")).unwrap().rect()
    }

    #[test]
    fn a_last_row_of_two_lines_stays_in_the_window() {
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(280.0, 400.0));
        let mut harness = dialog(window.size(), true);
        harness.run_steps(30);
        let [one, two, three] = ["Verbindung testen", "Verbinden", "Abbrechen"].map(|name| rect(&harness, name));
        assert!(three.top() > one.bottom(), "{one} {three}: two lines");
        for button in [one, two, three] {
            assert!(window.shrink(AROUND).contains_rect(button), "{button}");
        }
        assert!(three.bottom() - one.top() < 100.0);
        // A shorter word: one line again.
        harness.state_mut().wide_name = "Test".to_owned();
        harness.run_steps(10);
        assert_eq!(rect(&harness, "Test").top(), rect(&harness, "Abbrechen").top());
        assert!((area(&harness).bottom() - rect(&harness, "Test").bottom()) < 2.0 * INSIDE);
    }

    #[test]
    fn a_dialog_that_was_tight_has_its_own_size_again_and_its_field_keeps_the_keyboard() {
        let room = vec2(1000.0, 1000.0);
        let own = area(&dialog(room, false));
        let mut harness = dialog(vec2(320.0, 500.0), true);
        harness.get_by_role(Role::TextInput).focus();
        harness.run();
        harness.state_mut().tight = false;
        harness.set_size(room);
        harness.run_steps(6);
        assert_eq!(area(&harness).size(), own.size());
        harness.event(egui::Event::Text("abc".to_owned()));
        harness.run();
        assert_eq!(harness.state().text, "abc");
    }

    #[test]
    fn what_the_tab_key_goes_to_and_what_a_button_comes_to_are_in_view() {
        let mut harness = dialog(vec2(320.0, 400.0), true);
        let shows = |harness: &Harness<'_, State>, label: &str| {
            let (at, end) = (rect(harness, label), rect(harness, "Abbrechen").top());
            at.top() >= AROUND && at.bottom() <= end
        };
        assert!(!shows(&harness, "Below"));
        harness.get_by_role(Role::TextInput).focus();
        harness.run();
        harness.key_press(Key::Tab);
        harness.run();
        assert!(shows(&harness, "Below"), "{}", rect(&harness, "Below"));
        // Back to the top, and a button of the last row: its answer is below.
        harness.get_by_role(Role::TextInput).focus();
        harness.run();
        assert!(shows(&harness, "A dialog") || shows(&harness, "Line 0"));
        harness.get_by_label("Verbinden").click();
        harness.run();
        harness.run_steps(3);
        assert!(shows(&harness, "Verbinden: no answer"));
        assert_eq!(harness.get_by_label("Verbinden").accesskit_node().role(), Role::Button);
    }
}
