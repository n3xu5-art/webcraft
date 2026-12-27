//! Drop-downs over a list of choices by their index, on the shared Select picker.

use craft_ui::contract::{Bind, Entry, Props as _, Show as _};
use craft_ui::pickers::Select;
use craft_ui::runtime::focus::FocusRequest;
use egui::{AsIdSalt, IdSalt, Response, Ui};

/// An entry for each of `labels`, standing for its index. A label that ends in "…" is an action ("A new flow…"): only
/// the open list offers it, so the arrows stepping the closed drop-down never run it in passing.
pub(crate) fn entries<S: AsRef<str>>(labels: &[S]) -> Vec<Entry<usize>> {
    labels
        .iter()
        .enumerate()
        .map(|(at, label)| {
            let label = label.as_ref();
            Entry::new(at, label.to_owned()).stepped(!label.ends_with('…'))
        })
        .collect()
}

/// A drop-down named `label` over `entries` with `current` chosen, its id from `salt`.
pub(crate) struct Pick<'a> {
    salt: IdSalt,
    label: String,
    /// Whether the label is said here, above the box or before it: not when a heading has just said it.
    seen: bool,
    entries: &'a [Entry<usize>],
    current: usize,
    focus: bool,
}

impl<'a> Pick<'a> {
    pub(crate) fn new(salt: impl AsIdSalt, label: impl Into<String>, entries: &'a [Entry<usize>], current: usize) -> Self {
        Pick { salt: IdSalt::new(("webcraft-pick", salt)), label: label.into(), seen: true, entries, current, focus: false }
    }

    /// Leaves out the label's words, which are still its name: what stands above says them already.
    pub(crate) fn headed(mut self) -> Self {
        self.seen = false;
        self
    }

    /// Takes the keyboard focus this pass when `on`.
    pub(crate) fn focus(mut self, on: bool) -> Self {
        self.focus = on;
        self
    }

    /// Shows the drop-down: its response, and the index picked this pass when it is not the one already chosen. The
    /// entries the arrows only propose while the list is open are not picks: Enter or a click on one is.
    pub(crate) fn show(self, ui: &mut Ui) -> (Response, Option<usize>) {
        let Pick { salt, label, seen, entries, current, focus } = self;
        if seen {
            ui.label(&label);
        }
        let mut select = Select::new(label, Bind::given(current), entries).id(ui.make_persistent_id(salt));
        if focus {
            select = select.request_focus(FocusRequest::Take);
        }
        let reply = select.show(ui);
        let picked = reply.events.committed().copied().filter(|at| *at != current);
        (reply.response, picked)
    }
}
