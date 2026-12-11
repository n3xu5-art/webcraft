//! The paint picker: the one widget that chooses a background or text paint, used by Properties
//! (Background, Text colour) and by Site settings (Page background, Page text). A combo box offers
//! "None" (inherit; not for the theme), each colour of the site, and "Custom colour", which shows a
//! hex field. A swatch of the colour is drawn beside it, and the combo's value says the colour's
//! name and hex, so colour is never the only cue (`docs/design.md` §9).
//!
//! Every paint is resolved with `Site::paint` and every typed colour is read with `Colour::parse`;
//! its refusal sentence is shown under the field and in the status line.

use std::collections::{HashMap, HashSet};

use egui::{Id, Key, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, vec2};
use webcraft_model::{Colour, Mode, Paint, Site, Token};

use crate::canvas::colour32;
use crate::tips::Tip;
use crate::tr;

/// The side of a swatch, in points.
const SWATCH: f32 = 18.0;

/// What the pickers remember between frames. Properties drops it when the form moves to another
/// element; the Site settings dialog has its own.
#[derive(Default)]
pub(crate) struct PickerState {
    /// What is typed in a hex field that has the keyboard, by field.
    texts: HashMap<Id, String>,
    /// Pickers where "Custom colour" was chosen but no colour typed yet, by hex field.
    custom: HashSet<Id>,
    /// The refusal under a hex field, by field.
    errors: HashMap<Id, String>,
}

impl PickerState {
    pub(crate) fn clear(&mut self) {
        self.texts.clear();
        self.custom.clear();
        self.errors.clear();
    }
}

/// One picker: what it is called, the paint it shows and how that is read.
pub(crate) struct Picker<'a> {
    /// The field's id, unique among the pickers on screen.
    pub(crate) key: &'static str,
    /// Its visible label, which its names start with.
    pub(crate) label: &'static str,
    pub(crate) site: &'a Site,
    /// The mode the swatch is drawn in.
    pub(crate) mode: Mode,
    pub(crate) current: Option<&'a Paint>,
    /// Whether "None" is offered (it isn't for the theme).
    pub(crate) none: bool,
}

/// What a frame of a picker asks for.
#[derive(Default)]
pub(crate) struct Picked {
    /// The new paint, `Some(None)` being "None".
    pub(crate) change: Option<Option<Paint>>,
    /// Text that was refused, as a sentence (also shown under the field).
    pub(crate) refusal: Option<String>,
}

/// A token as the combo shows it: its name and hex, and the dark value when there is one.
fn token_text(token: &Token) -> String {
    match token.dark {
        Some(dark) => format!("{} {}, {} {}", token.name, token.light.hex(), tr("dark"), dark.hex()),
        None => format!("{} {}", token.name, token.light.hex()),
    }
}

/// The swatch: a small square of `colour` (a slash for none) with a 1 px border in the text colour,
/// which is at least 4.5:1 against the panel. It has no node: the combo's value says the same.
fn swatch(ui: &mut Ui, colour: Option<Colour>) {
    let (rect, _) = ui.allocate_exact_size(vec2(SWATCH, SWATCH), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let ink = ui.visuals().text_color();
    match colour {
        Some(c) => {
            ui.painter().rect_filled(rect, 0.0, colour32(c));
        }
        None => {
            ui.painter().line_segment([rect.left_bottom(), rect.right_top()], Stroke::new(1.0, ink));
        }
    }
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, ink), StrokeKind::Inside);
}

/// Draws the picker and returns what it asks for.
pub(crate) fn paint_picker(ui: &mut Ui, state: &mut PickerState, picker: &Picker<'_>) -> Picked {
    let Picker { key, label, site, mode, current, none } = *picker;
    let hex_id = ui.make_persistent_id(("webcraft-paint-hex", key));
    let offset = usize::from(none);
    let custom_at = offset + site.tokens.len();
    let typed_custom = state.custom.contains(&hex_id);

    // Which entry is showing: None, a colour of the site, or Custom.
    let selected = match current {
        _ if typed_custom => custom_at,
        None if none => 0,
        Some(Paint::Token(id)) => site.tokens.iter().position(|t| t.id == *id).map_or(custom_at, |at| at + offset),
        _ => custom_at,
    };
    let value = match current {
        _ if typed_custom => tr("Custom colour").to_owned(),
        None if none => tr("None").to_owned(),
        Some(Paint::Token(id)) => site.tokens.iter().find(|t| t.id == *id).map(token_text).unwrap_or_default(),
        Some(Paint::Colour(c)) => format!("{} {}", tr("Custom colour"), c.hex()),
        None => tr("Custom colour").to_owned(),
    };

    let mut out = Picked::default();
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        swatch(ui, current.and_then(|p| site.paint(p, mode)));
        craft_ui::ComboBox::new(("webcraft-paint", key), label)
            .selected_text(value)
            .show_ui(ui, |ui| {
                if none && ui.selectable_label(selected == 0, tr("None")).clicked() {
                    picked = Some(0);
                }
                for (at, token) in site.tokens.iter().enumerate() {
                    if ui.selectable_label(selected == at + offset, token_text(token)).clicked() {
                        picked = Some(at + offset);
                    }
                }
                if ui.selectable_label(selected == custom_at, tr("Custom colour")).clicked() {
                    picked = Some(custom_at);
                }
            })
            .response
            .tip(tr("Chooses one of the site\'s colours, or a custom colour."));
        let mut focus_hex = false;
        if let Some(at) = picked {
            if at == custom_at {
                // A colour that is already custom has its field showing; nothing else to do.
                if !matches!(current, Some(Paint::Colour(_))) {
                    focus_hex = state.custom.insert(hex_id);
                }
            } else {
                state.custom.remove(&hex_id);
                state.errors.remove(&hex_id);
                let paint = (at >= offset).then(|| site.tokens.get(at - offset)).flatten().map(|t| Paint::Token(t.id.clone()));
                if paint.as_ref() != current {
                    out.change = Some(paint);
                }
            }
        }

        // The hex field, for a custom colour.
        let shown = match current {
            Some(Paint::Colour(c)) => Some(c.hex()),
            _ => None,
        };
        if shown.is_some() || state.custom.contains(&hex_id) {
            let was = shown.unwrap_or_default();
            let had_focus = ui.memory(|m| m.has_focus(hex_id));
            let mut text = if had_focus { state.texts.get(&hex_id).cloned().unwrap_or_else(|| was.clone()) } else { was.clone() };
            let name = ui.label(format!("{label} {}", tr("hex")));
            let field = ui
                .add(TextEdit::singleline(&mut text).id(hex_id).desired_width(90.0))
                .labelled_by(name.id)
                .tip(tr("The colour written in hex, like #1a2b3c."));
            if focus_hex {
                field.request_focus();
            }
            if field.lost_focus() {
                let kept = state.texts.remove(&hex_id).unwrap_or_else(|| text.clone());
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    state.errors.remove(&hex_id);
                } else if kept.trim() != was {
                    if kept.trim().is_empty() && none {
                        state.errors.remove(&hex_id);
                        state.custom.remove(&hex_id);
                        out.change = Some(None);
                    } else {
                        match Colour::parse(&kept) {
                            Ok(colour) => {
                                state.errors.remove(&hex_id);
                                state.custom.remove(&hex_id);
                                out.change = Some(Some(Paint::Colour(colour)));
                            }
                            Err(why) => {
                                let sentence = why.to_string();
                                state.errors.insert(hex_id, sentence.clone());
                                out.refusal = Some(sentence);
                            }
                        }
                    }
                }
            } else if field.has_focus() {
                state.texts.insert(hex_id, text);
            }
        }
    });
    if let Some(why) = state.errors.get(&hex_id) {
        ui.label(RichText::new(why.as_str()).color(ui.visuals().error_fg_color));
    }
    out
}
