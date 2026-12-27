//! Setting text in egui as the page's words are set: measured for the page preview, and drawn on the canvas in the same way.

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Color32, Context, FontId, Painter, Pos2, vec2};
use webcraft_model::TextAlign;
use webcraft_preview::{MeasureText, Words};

/// The smallest and largest font size measured, in CSS px: egui's layout is only asked for sizes it
/// can draw.
const FONT_PX: (f64, f64) = (1.0, 1000.0);
/// From this weight on, words are drawn bold. egui has one weight, so bold is the letters drawn twice, this much of their size apart, and that
/// much further from each other.
const BOLD: u16 = 600;
const STROKE: f32 = 0.04;

/// `size`, the words' own size or that size as the canvas scales it, set as `words` says. Not the case, which changes the text.
pub(crate) fn format(words: &Words, size: f32, colour: Color32) -> TextFormat {
    let scale = if words.size > 0.0 { size / words.size as f32 } else { 1.0 };
    let bold = if words.weight >= BOLD { size * STROKE } else { 0.0 };
    TextFormat {
        font_id: FontId::proportional(size),
        color: colour,
        line_height: Some(size * words.line as f32),
        extra_letter_spacing: words.spacing as f32 * scale + bold,
        ..TextFormat::default()
    }
}

/// The side `words` stand against, as egui says it.
pub(crate) fn side(words: &Words) -> Align {
    match words.align {
        TextAlign::Start => Align::Min,
        TextAlign::Center => Align::Center,
        TextAlign::End => Align::Max,
    }
}

/// Draws `job` in the `room` right of `at`, against the side `words` stand at and bold if they are. egui places lines about the point they
/// are drawn at.
pub(crate) fn paint(painter: &Painter, mut job: LayoutJob, words: &Words, size: f32, at: Pos2, room: f32, colour: Color32) {
    let side = side(words);
    job.halign = side;
    job.wrap.max_width = room;
    let at = at + vec2(room * side.to_factor(), 0.0);
    let galley = painter.layout_job(job);
    if words.weight >= BOLD {
        painter.galley(at + vec2(size * STROKE, 0.0), galley.clone(), colour);
    }
    painter.galley(at, galley, colour);
}

/// Measures text with the proportional font as [`format`] sets it. One CSS px is one egui point, so the result is
/// the page's own size; the canvas scales what it draws.
pub struct EguiMeasure {
    ctx: Context,
}

impl EguiMeasure {
    pub fn new(ctx: Context) -> Self {
        EguiMeasure { ctx }
    }
}

impl MeasureText for EguiMeasure {
    fn measure(&self, text: &str, words: &Words, max_width: Option<f64>) -> (f64, f64) {
        if text.is_empty() {
            return (0.0, 0.0);
        }
        let size = words.size.clamp(FONT_PX.0, FONT_PX.1) as f32;
        let mut job = LayoutJob::single_section(words.case.apply(text), format(words, size, Color32::BLACK));
        job.wrap.max_width = max_width.map_or(f32::INFINITY, |w| w.max(0.0) as f32);
        let galley = self.ctx.fonts_mut(|fonts| fonts.layout_job(job));
        let size = galley.size();
        (f64::from(size.x), f64::from(size.y))
    }
}
