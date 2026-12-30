//! The box of every dialog. In a window with room it is egui's own modal, as large as what it holds. In a window of a phone's size, or over a
//! phone's keyboard (`docs/editor.md` §13.2), it is as wide as the window, its controls are high enough for a finger, what it holds scrolls,
//! and its last row, with the buttons that answer it, stays in view.

use egui::{Align, Align2, Context, Frame, Id, Layout, Rect, ScrollArea, Ui, UiBuilder, pos2, vec2};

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
    if !room.tight {
        return modal.show(ctx, content).inner;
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
        let place = Rect::from_min_max(pos2(open.all.left(), open.all.bottom() - known), open.all.max);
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
