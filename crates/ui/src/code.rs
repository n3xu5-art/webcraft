//! The Code area: the open page's HTML and the site's CSS as export writes them, side by side,
//! read-only, with the selected element's lines highlighted (`docs/editor.md` §7).
//!
//! The text and the line map both come from `webcraft_export::export_with_map`, once per change of
//! document, revision or open page, and are kept in [`CodeState`] the way the canvas keeps its
//! layout. Each pane is an egui `TextEdit` over an immutable `&str` buffer: that is what egui
//! reports as a read-only multi-line text field, and it keeps the caret, keyboard and pointer
//! selection and copying that a plain label doesn't have. Wrapping is on, so the code never needs
//! a sideways scroll; a line number is drawn beside the first row of each line.

use std::collections::BTreeMap;

use egui::text::LayoutJob;
use egui::{Align2, Frame, Rect, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, TextStyle, Ui, vec2};
use webcraft_edit::ElementPath;
use webcraft_export::{Lines, PageMap, STYLESHEET, export_version_with_map, export_with_map};

use crate::canvas::accent;
use crate::tips::Tip;
use crate::{App, tr};

/// What the area remembers. It is dropped when another document opens.
#[derive(Default)]
pub(crate) struct CodeState {
    /// The files as last written.
    shown: Option<Shown>,
    /// The selection the panes have already scrolled to (or that the HTML pane itself made).
    revealed: Option<ElementPath>,
    /// The line the caret was on in the HTML pane last frame, while that pane had the keyboard.
    caret: Option<usize>,
}

impl CodeState {
    /// Forgets the files written, so that they are written again: the version shown changed.
    pub(crate) fn forget(&mut self) {
        self.shown = None;
    }
}

/// What the files were made from: the document, its revision and the open page.
type Key3 = (u64, u64, usize);

struct Shown {
    key: Key3,
    /// The text and map, or the sentence saying why the page can't be written.
    result: Result<Texts, String>,
}

struct Texts {
    html_name: String,
    html: String,
    css: String,
    page: PageMap,
    rules: BTreeMap<String, Vec<Lines>>,
}

/// The lines to highlight for a selection.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Highlight {
    pub(crate) html: Option<Lines>,
    pub(crate) css: Vec<Lines>,
    /// Whether the selected element is in the page but has no class, so no styles of its own.
    pub(crate) unstyled: bool,
}

fn highlight(texts: &Texts, selection: Option<&ElementPath>) -> Highlight {
    let Some(path) = selection else { return Highlight::default() };
    let html = texts.page.html.get(path).copied();
    let class = texts.page.class.get(path);
    Highlight { html, css: class.and_then(|class| texts.rules.get(class)).cloned().unwrap_or_default(), unstyled: html.is_some() && class.is_none() }
}

/// The element whose lines contain `line` and are the fewest: the deepest one.
fn deepest_at(page: &PageMap, line: usize) -> Option<ElementPath> {
    page.html
        .iter()
        .filter(|(_, lines)| lines.first <= line && line <= lines.last)
        .min_by_key(|(path, lines)| (lines.last.saturating_sub(lines.first), std::cmp::Reverse(path.len())))
        .map(|(path, _)| path.clone())
}

/// What one pane did in a frame.
struct PaneOut {
    /// The line (from 1) the caret is on, while the pane has the keyboard.
    caret: Option<usize>,
    clicked: bool,
}

impl App {
    /// The lines the Code area highlights for the current selection, as of the last frame: the
    /// HTML lines of the selected element and the CSS ranges of its class. Both are empty when
    /// nothing is selected or the page can't be written.
    pub fn code_highlight(&self) -> (Option<Lines>, Vec<Lines>) {
        match self.code.shown.as_ref().map(|s| &s.result) {
            Some(Ok(texts)) => {
                let h = highlight(texts, self.doc.selection());
                (h.html, h.css)
            }
            _ => (None, Vec::new()),
        }
    }

    /// Writes the files again when the document, its revision or the open page changed.
    fn refresh_code(&mut self) {
        let key: Key3 = (self.generation, self.doc.revision(), self.doc.page());
        if self.code.shown.as_ref().is_some_and(|s| s.key == key) {
            return;
        }
        // A version chosen beside the canvas width is what the Code area shows too (WC-34b).
        let written = match &self.canvas.version {
            Some(version) => export_version_with_map(self.doc.site(), version),
            None => export_with_map(self.doc.site()),
        };
        let result = match written {
            Ok((files, map)) => {
                let page = files.get(key.2);
                let css = files.iter().find(|f| f.path == STYLESHEET);
                match (page, css, map.pages.get(key.2)) {
                    (Some(page), Some(css), Some(map_of_page)) => Ok(Texts {
                        html_name: page.path.clone(),
                        html: page.contents.clone(),
                        css: css.contents.clone(),
                        page: map_of_page.clone(),
                        rules: map.css,
                    }),
                    _ => Ok(Texts {
                        html_name: String::new(),
                        html: String::new(),
                        css: css.map(|f| f.contents.clone()).unwrap_or_default(),
                        page: PageMap::default(),
                        rules: map.css,
                    }),
                }
            }
            Err(why) => Err(why.to_string()),
        };
        // The text is new: a caret on another line now is not a move of the caret.
        self.code.caret = None;
        self.code.shown = Some(Shown { key, result });
    }

    /// The open page's HTML file name and text and the stylesheet's text, as the Code area shows
    /// them (written once per revision), or the sentence saying why the page can't be written.
    pub(crate) fn code_texts(&mut self) -> Result<(String, String, String), String> {
        self.refresh_code();
        match self.code.shown.as_ref().map(|s| &s.result) {
            Some(Ok(texts)) => Ok((texts.html_name.clone(), texts.html.clone(), texts.css.clone())),
            Some(Err(why)) => Err(why.clone()),
            None => Err(tr("The page can't be written yet.").to_owned()),
        }
    }

    /// The Code area's contents.
    pub(crate) fn code(&mut self, ui: &mut Ui) {
        self.refresh_code();
        let Some(shown) = self.code.shown.take() else { return };
        let selection = self.doc.selection().cloned();
        match &shown.result {
            Err(why) => {
                ui.label(format!("{} {why}.", tr("The page can't be written yet:")));
            }
            Ok(texts) => self.panes(ui, texts, selection.as_ref()),
        }
        self.code.shown = Some(shown);
    }

    fn panes(&mut self, ui: &mut Ui, texts: &Texts, selection: Option<&ElementPath>) {
        let marks = highlight(texts, selection);
        let reveal = selection.is_some() && self.code.revealed.as_ref() != selection;
        let mut html_out = None;
        // One above the other where the window has no room for the two side by side.
        let stacked = self.narrow && ui.available_width() < crate::narrow::ROOM.x;
        let mut both = |html: &mut Ui, css: &mut Ui| {
            let name = format!("{} ({})", tr("HTML"), texts.html_name);
            let first = marks.html.map(|l| l.first);
            let to = if reveal { first } else { None };
            html_out = Some(pane(html, "webcraft-code-html", &name, None, &texts.html, marks.html.as_slice(), to));
            let name = format!("{} ({})", tr("CSS"), STYLESHEET);
            let note = marks.unstyled.then(|| tr("This element has no styles of its own."));
            let to = if reveal { marks.css.first().map(|l| l.first) } else { None };
            pane(css, "webcraft-code-css", &name, note, &texts.css, &marks.css, to);
        };
        if stacked {
            let room = ui.available_rect_before_wrap();
            let (upper, lower) = room.split_top_bottom_at_fraction(0.5);
            let gap = ui.spacing().item_spacing.y / 2.0;
            let part = |rect: egui::Rect| egui::UiBuilder::new().max_rect(rect);
            let (mut html, mut css) =
                (ui.new_child(part(upper.with_max_y(upper.bottom() - gap))), ui.new_child(part(lower.with_min_y(lower.top() + gap))));
            both(&mut html, &mut css);
            ui.advance_cursor_after_rect(room);
        } else {
            ui.columns(2, |columns| {
                if let [html, css] = columns {
                    both(html, css);
                }
            });
        }
        self.code.revealed = selection.cloned();
        let Some(out) = html_out else { return };
        // The caret moving onto another line, or a click, selects that line's element.
        let moved = out.caret.is_some() && self.code.caret.is_some() && out.caret != self.code.caret;
        self.code.caret = out.caret;
        if let Some(line) = out.caret.filter(|_| moved || out.clicked)
            && let Some(path) = deepest_at(&texts.page, line)
            && selection != Some(&path)
        {
            self.code.revealed = Some(path.clone());
            if let Err(why) = self.doc.select(Some(path)) {
                self.status = format!("{} {why}", tr("Couldn't select that:"));
            }
        }
    }
}

/// One pane: its heading, an optional line of words under it, and the read-only text with line
/// numbers and `marks` highlighted. `reveal` is a line to scroll into view.
fn pane(ui: &mut Ui, id: &'static str, name: &str, note: Option<&'static str>, text: &str, marks: &[Lines], reveal: Option<usize>) -> PaneOut {
    let heading = ui.add(egui::Label::new(egui::RichText::new(name).strong()).truncate());
    if let Some(note) = note {
        ui.label(note);
    }
    let font = TextStyle::Monospace.resolve(ui.style());
    let ink = ui.visuals().text_color();
    let digits = text.lines().count().max(1).to_string().len();
    let digit_w = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
    let gutter_w = digit_w * (digits as f32 + 1.0);
    let tint = accent(ui).gamma_multiply(0.3);
    let weak = ui.visuals().weak_text_color();
    let mut out = PaneOut { caret: None, clicked: false };

    ScrollArea::vertical().id_salt((id, 0u8)).auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (gutter, _) = ui.allocate_exact_size(vec2(gutter_w, 0.0), Sense::hover());
            let behind = ui.painter().add(Shape::Noop);
            let mut buffer: &str = text;
            let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                let job = LayoutJob::simple(buf.as_str().to_owned(), font.clone(), ink, wrap);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let shown = TextEdit::multiline(&mut buffer)
                .id_salt((id, 1u8))
                .font(TextStyle::Monospace)
                .frame(Frame::NONE)
                .layouter(&mut layouter)
                .desired_width(ui.available_width())
                .desired_rows(1)
                .cursor_at_end(false)
                .show(ui);
            shown
                .response
                .response
                .clone()
                .labelled_by(heading.id)
                .tip(tr("The code of the page, shown for reading. It changes when the page changes."));

            // Where each line is: the top of its first row to the bottom of its last.
            let mut spans: Vec<(f32, f32)> = Vec::new();
            let mut continues = false;
            for row in &shown.galley.rows {
                let rect = row.rect().translate(shown.galley_pos.to_vec2());
                match (continues, spans.last_mut()) {
                    (true, Some(span)) => span.1 = rect.bottom(),
                    _ => spans.push((rect.top(), rect.bottom())),
                }
                continues = !row.ends_with_newline;
            }
            let span_of = |line: usize| line.checked_sub(1).and_then(|i| spans.get(i)).copied();
            let across = |(top, bottom): (f32, f32)| Rect::from_x_y_ranges(shown.response.response.rect.x_range(), top..=bottom);

            let mut shapes = Vec::new();
            for lines in marks {
                if let (Some((top, _)), Some((_, bottom))) = (span_of(lines.first), span_of(lines.last)) {
                    shapes.push(Shape::rect_filled(across((top, bottom)), 0.0, tint));
                }
            }
            ui.painter().set(behind, Shape::Vec(shapes));

            let visible = ui.clip_rect();
            for (i, (top, bottom)) in spans.iter().enumerate() {
                if *bottom < visible.top() || *top > visible.bottom() {
                    continue;
                }
                let at = egui::pos2(gutter.right() - digit_w * 0.5, *top);
                ui.painter().text(at, Align2::RIGHT_TOP, (i + 1).to_string(), font.clone(), weak);
            }
            if let Some(span) = reveal.and_then(span_of) {
                ui.scroll_to_rect(across(span), None);
            }
            if shown.response.response.has_focus() {
                let ring = shown.response.response.rect.expand(2.0);
                ui.painter().rect_stroke(ring, 2.0, Stroke::new(2.0, accent(ui)), StrokeKind::Outside);
            }

            out.clicked = shown.response.response.clicked();
            out.caret = shown.cursor_range.map(|range| {
                let before = text.chars().take(range.primary.index.into()).filter(|c| *c == '\n').count();
                before + 1
            });
        });
    });
    out
}
