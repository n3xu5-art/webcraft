//! A row of tabs, as the WAI-ARIA tabs pattern has it: Left and Right go to the tab beside the one with the keyboard and open it, Home and End
//! to the first and the last, and a click, Enter or Space opens a tab.

use egui::accesskit::Role;
use egui::{Button, EventFilter, Key, Modifiers, Sense, Ui};

use crate::tips::Tip;

/// The tab a person opened.
pub(crate) struct Opened<T> {
    pub(crate) tab: T,
    /// An arrow key, Home or End opened it: the keyboard is on the tab, and stays there.
    pub(crate) by_keys: bool,
}

/// Draws the tabs, each with its words and its hover text, `open` as the selected one. `reveal` scrolls that one into view in the scroll area around them.
/// With `one_stop`, the Tab key stops at the open tab only, and the arrows go to the others.
/// Returns the tab a person opened, and whether the keyboard is on the tabs.
pub(crate) fn tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    tabs: &[(T, &str, &'static str)],
    open: T,
    one_stop: bool,
    reveal: bool,
) -> (Option<Opened<T>>, bool) {
    let ctx = ui.ctx().clone();
    ui.scope(|ui| {
        ctx.accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(Role::TabList);
            node.set_label(name);
        });
        ui.horizontal(|ui| {
            let mut opened = None;
            let mut focused = None;
            let mut ids = Vec::new();
            for (at, &(tab, words, tip)) in tabs.iter().enumerate() {
                let selected = tab == open;
                // Square at the least, so that a short word is no narrower a target than it is a high one.
                let least = egui::Vec2::splat(ui.spacing().interact_size.y);
                let sense = if selected || !one_stop { Sense::click() } else { Sense::CLICK };
                let response = ui.add(Button::selectable(selected, words).min_size(least).sense(sense)).tip(tip);
                ctx.accesskit_node_builder(response.id, |node| {
                    node.set_role(Role::Tab);
                    node.set_selected(selected);
                });
                if response.clicked() {
                    opened = Some(Opened { tab, by_keys: false });
                }
                if response.has_focus() {
                    focused = Some(at);
                    // Left and Right are this row's, not egui's move to the next widget.
                    ctx.memory_mut(|m| m.set_focus_lock_filter(response.id, EventFilter { horizontal_arrows: true, ..EventFilter::default() }));
                }
                if selected && reveal {
                    response.scroll_to_me(None);
                }
                ids.push(response.id);
            }
            if let Some(at) = focused {
                let (count, last) = (tabs.len(), tabs.len().saturating_sub(1));
                let to = ctx.input_mut(|input| {
                    let mut pressed = |key| input.consume_key(Modifiers::NONE, key);
                    if pressed(Key::ArrowRight) {
                        Some((at + 1) % count)
                    } else if pressed(Key::ArrowLeft) {
                        Some((at + last) % count)
                    } else if pressed(Key::Home) {
                        Some(0)
                    } else if pressed(Key::End) {
                        Some(last)
                    } else {
                        None
                    }
                });
                if let Some((&(tab, ..), &id)) = to.and_then(|to| tabs.get(to).zip(ids.get(to))) {
                    ctx.memory_mut(|m| m.request_focus(id));
                    opened = Some(Opened { tab, by_keys: true });
                }
            }
            (opened, focused.is_some())
        })
        .inner
    })
    .inner
}
