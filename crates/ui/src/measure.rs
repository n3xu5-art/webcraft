//! Measuring text for the page preview with egui's own text layout.

use egui::text::{LayoutJob, TextFormat};
use egui::{Context, FontId};
use webcraft_preview::MeasureText;
use webcraft_style::LINE_HEIGHT;

/// The smallest and largest font size measured, in CSS px: egui's layout is only asked for sizes it
/// can draw.
const FONT_PX: (f64, f64) = (1.0, 1000.0);

/// Measures text with the proportional font at the given size in CSS px, wrapped at `max_width`,
/// with a line [`LINE_HEIGHT`] times the size high. One CSS px is one egui point, so the result is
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
    fn measure(&self, text: &str, font_size: f64, max_width: Option<f64>) -> (f64, f64) {
        if text.is_empty() {
            return (0.0, 0.0);
        }
        let size = font_size.clamp(FONT_PX.0, FONT_PX.1) as f32;
        let format = TextFormat { font_id: FontId::proportional(size), line_height: Some(size * LINE_HEIGHT as f32), ..TextFormat::default() };
        let mut job = LayoutJob::single_section(text.to_owned(), format);
        job.wrap.max_width = max_width.map_or(f32::INFINITY, |w| w.max(0.0) as f32);
        let galley = self.ctx.fonts_mut(|fonts| fonts.layout_job(job));
        let size = galley.size();
        (f64::from(size.x), f64::from(size.y))
    }
}
