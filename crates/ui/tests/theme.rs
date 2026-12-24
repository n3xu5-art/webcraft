//! The menu bar follows the window's light or dark: its names can be read in both. It draws from the Craft runtime's own theme, which
//! is light unless it is told, so in a dark window the names were almost black on almost black.

mod common;

use common::editor;
use egui::epaint::Shape;
use egui::{Color32, Theme};
use webcraft_model::{Colour, contrast};

fn colour(c: Color32) -> Colour {
    let [red, green, blue, _] = c.to_array();
    Colour::rgb(red, green, blue)
}

/// The colour that `words` were drawn in.
fn ink(shape: &Shape, words: &str) -> Option<Color32> {
    match shape {
        Shape::Text(text) if text.galley.text() == words => {
            let own = text.galley.job.sections[0].format.color;
            Some(text.override_text_color.unwrap_or(if own == Color32::PLACEHOLDER { text.fallback_color } else { own }))
        }
        Shape::Vec(shapes) => shapes.iter().find_map(|s| ink(s, words)),
        // The runtime keeps the bar's drawing as one piece.
        Shape::PaintChunk(chunk) => chunk.iter().find_map(|s| ink(&s.shape, words)),
        _ => None,
    }
}

#[test]
fn the_menu_names_can_be_read_in_a_light_and_in_a_dark_window() {
    for theme in [Theme::Light, Theme::Dark] {
        let (mut harness, _log) = editor();
        harness.ctx.set_theme(theme);
        harness.run();
        let ground = harness.ctx.global_style().visuals.panel_fill;
        for name in ["File", "Help"] {
            let ink = harness.output().shapes.iter().find_map(|s| ink(&s.shape, name)).expect("the menu's name is drawn");
            let ratio = contrast(colour(ink), colour(ground));
            assert!(ratio >= 4.5, "{name} in {theme:?}: {ink:?} on {ground:?} is {ratio:.1}:1");
        }
    }
}
