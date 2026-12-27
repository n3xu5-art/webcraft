//! A Markdown element on the canvas (#185b2, `docs/design.md` §34): its source read with craft-libs' `craft-markdown`, as
//! export reads it, and laid out as the blocks the exported page shows, so the canvas draws the result rather than the source.
//!
//! The element stays one box: the blocks are what its text leaf measures and what the canvas paints inside it, never elements
//! of their own, so picking, moving and editing it are as for any element. The layout follows the exported stylesheet: no
//! margins (the reset), the element's own gap between one block and the next when it is a column ([`gap`]: export writes it as
//! `display: flex; gap`, which spaces the blocks inside it), headings at their sizes, list items and quotes indented by
//! [`LIST_INDENT`], code in its own lines. Emphasis and links are kept as runs for the canvas to paint; they
//! are measured as plain text, so bold words can wrap a little differently on the canvas than in a browser.

use craft_flow::{FBlock, Inline, Kind};
use webcraft_model::{Breakpoint, Direction, Element, Layout, Tag};
use webcraft_style::{LIST_INDENT, default_font_size, effective_layout};

use crate::{MeasureText, Words};

/// The space between one block and the next, in CSS pixels: the element's gap when it lays its children out in a column, which
/// is what spaces the exported blocks; none otherwise, as the reset leaves them. `upto` is the breakpoints at or below the width.
pub fn gap(el: &Element, upto: &[Breakpoint]) -> f64 {
    match effective_layout(el, upto) {
        Layout::Stack(s) if s.direction == Direction::Column && s.gap.is_finite() => s.gap.max(0.0),
        _ => 0.0,
    }
}

/// [`gap`] at `width` CSS pixels of `site`'s breakpoints, for the canvas.
pub fn gap_at(el: &Element, breakpoints: &[Breakpoint], width: f64) -> f64 {
    let mut upto: Vec<Breakpoint> = breakpoints.iter().filter(|b| b.min_width <= width).cloned().collect();
    upto.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
    gap(el, &upto)
}

/// What a block is.
#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    /// A heading, 1 to 6.
    Heading(u8),
    Paragraph,
    /// A list item at a nesting level (0 is the outermost), with its marker (`•`, `1.`).
    Item {
        level: u8,
        marker: String,
    },
    /// A quoted paragraph.
    Quote,
    /// One line of a code block.
    Code,
    /// A horizontal rule.
    Rule,
    /// A table row: its cells' words, and whether it is the header row.
    Row {
        header: bool,
    },
}

/// A run of text with the formatting Markdown can say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// The run is a link's words (painted underlined; the target isn't shown).
    pub link: bool,
}

/// One block, in reading order.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    /// For a row, each cell's runs are separated by a run whose text is [`CELL_GAP`].
    pub runs: Vec<Run>,
}

/// What separates a row's cells on the canvas.
pub const CELL_GAP: &str = "   ";

impl Block {
    /// The block's words, without formatting: what is measured.
    pub fn text(&self) -> String {
        let words: String = self.runs.iter().map(|r| r.text.as_str()).collect();
        match &self.kind {
            BlockKind::Item { marker, .. } => format!("{marker} {words}"),
            BlockKind::Rule => String::new(),
            _ => words,
        }
    }

    /// The block's font size, in CSS pixels, when the element's is `base`: a heading's size scales with it.
    pub fn font_size(&self, base: f64) -> f64 {
        match self.kind {
            BlockKind::Heading(level) => base * default_font_size(&Tag::Heading(level)) / default_font_size(&Tag::P),
            _ => base,
        }
    }

    /// How far the block is indented from the element's left edge, in CSS pixels.
    pub fn indent(&self) -> f64 {
        match &self.kind {
            BlockKind::Item { level, .. } => LIST_INDENT * f64::from(level.saturating_add(1)),
            BlockKind::Quote => LIST_INDENT,
            _ => 0.0,
        }
    }

    /// Whether the block is bold throughout (headings and a header row, as browsers draw them).
    pub fn bold(&self) -> bool {
        matches!(self.kind, BlockKind::Heading(_) | BlockKind::Row { header: true })
    }
}

/// The blocks of `source`.
pub fn blocks(source: &str) -> Vec<Block> {
    let mut out = Vec::new();
    for block in craft_markdown::parse(source).blocks {
        match block {
            FBlock::Para(p) => {
                let runs = runs(&p.inlines);
                let kind = match (p.kind, p.list) {
                    (_, Some(list)) => {
                        let marker = if list.ordered { format!("{}.", list.start) } else { "•".to_owned() };
                        BlockKind::Item { level: list.level, marker }
                    }
                    (Kind::Heading(level), None) => BlockKind::Heading(level.clamp(1, 6)),
                    (Kind::Quote, None) => BlockKind::Quote,
                    (Kind::Code, None) => BlockKind::Code,
                    (Kind::Rule, None) => BlockKind::Rule,
                    _ => BlockKind::Paragraph,
                };
                if runs.is_empty() && !matches!(kind, BlockKind::Rule | BlockKind::Code) {
                    continue;
                }
                out.push(Block { kind, runs });
            }
            FBlock::Table(t) => {
                for row in &t.rows {
                    let header = !row.is_empty() && row.iter().all(|c| c.header);
                    let mut cells = Vec::new();
                    for (n, cell) in row.iter().enumerate() {
                        if n > 0 {
                            cells.push(Run { text: CELL_GAP.to_owned(), ..Run::default() });
                        }
                        for b in &cell.blocks {
                            if let FBlock::Para(p) = b {
                                cells.extend(runs(&p.inlines));
                            }
                        }
                    }
                    out.push(Block { kind: BlockKind::Row { header }, runs: cells });
                }
            }
        }
    }
    // Consecutive numbered items count on from their list's start, as the browser numbers them.
    let mut counts: Vec<Option<u32>> = Vec::new();
    for block in &mut out {
        if let BlockKind::Item { level, marker } = &mut block.kind {
            let level = usize::from(*level);
            counts.truncate(level.saturating_add(1));
            counts.resize(level.saturating_add(1), None);
            if let Some(start) = marker.strip_suffix('.').and_then(|n| n.parse::<u32>().ok()) {
                let n = counts.get(level).copied().flatten().map_or(start, |n| n.saturating_add(1));
                if let Some(slot) = counts.get_mut(level) {
                    *slot = Some(n);
                }
                *marker = format!("{n}.");
            }
        } else {
            counts.clear();
        }
    }
    out
}

/// Whether `text` reads as Markdown: the same reader finds a heading, a list, a quote, code, a rule or a table in it, or words in
/// emphasis, struck, in code or in a link. Plain sentences don't. Paste asks this to choose between a Markdown element and a
/// paragraph (#185b3).
pub fn reads_as_markdown(text: &str) -> bool {
    blocks(text).iter().any(|b| b.kind != BlockKind::Paragraph || b.runs.iter().any(|r| r.bold || r.italic || r.strike || r.code || r.link))
}

fn runs(inlines: &[Inline]) -> Vec<Run> {
    inlines
        .iter()
        .filter_map(|i| match i {
            Inline::Text(t, f) => {
                Some(Run { text: t.clone(), bold: f.bold, italic: f.italic, strike: f.strike, code: f.code, link: f.link.is_some() })
            }
            // A picture: its alt text, as export writes it.
            Inline::Image(img) => Some(Run { text: img.alt.clone(), ..Run::default() }),
            Inline::Figure(alt) => Some(Run { text: alt.clone(), ..Run::default() }),
            _ => None,
        })
        .collect()
}

/// Where one block sits inside the element's text box, in CSS pixels from its top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub words: Words,
}

/// The blocks laid out at `max_width` (unwrapped when `None`) with the element's words set as `base` says and `gap` between blocks: each
/// block's place, and the width and height of them all.
pub fn lay_out(blocks: &[Block], base: &Words, gap: f64, max_width: Option<f64>, measure: &dyn MeasureText) -> (Vec<Laid>, f64, f64) {
    let mut laid = Vec::with_capacity(blocks.len());
    let (mut y, mut widest) = (0.0_f64, 0.0_f64);
    for (n, block) in blocks.iter().enumerate() {
        let words = base.sized(block.font_size(base.size), block.bold());
        let line = words.line * words.size;
        if n > 0 {
            y += gap;
        }
        let x = block.indent();
        let room = max_width.map(|w| (w - x).max(0.0));
        let (w, h) = match block.kind {
            // A rule is a line, half a line tall.
            BlockKind::Rule => (room.unwrap_or(0.0), 0.5 * line),
            _ => {
                let text = block.text();
                if text.is_empty() { (0.0, line) } else { measure.measure(&text, &words, room) }
            }
        };
        laid.push(Laid { x, y, w, h, words });
        widest = widest.max(x + w);
        y += h;
    }
    (laid, widest, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FixedMeasure;
    use webcraft_style::LINE_HEIGHT;

    fn base() -> Words {
        Words::of_page(&webcraft_model::Theme::default())
    }

    #[test]
    fn each_construct_is_a_block_of_its_kind() {
        let b = blocks(
            "# Title\n\nSome *words* and a [link](https://e.com).\n\n- one\n  - two\n\n3. three\n4. four\n\n> said\n\n```\na\nb\n```\n\n---\n\n| A | B |\n|---|---|\n| 1 | 2 |\n",
        );
        let kinds: Vec<&BlockKind> = b.iter().map(|b| &b.kind).collect();
        assert_eq!(kinds[0], &BlockKind::Heading(1));
        assert_eq!(kinds[1], &BlockKind::Paragraph);
        assert_eq!(kinds[2], &BlockKind::Item { level: 0, marker: "•".into() });
        assert_eq!(kinds[3], &BlockKind::Item { level: 1, marker: "•".into() });
        assert_eq!(kinds[4], &BlockKind::Item { level: 0, marker: "3.".into() });
        assert_eq!(kinds[5], &BlockKind::Item { level: 0, marker: "4.".into() });
        assert_eq!(kinds[6], &BlockKind::Quote);
        assert_eq!((kinds[7], kinds[8]), (&BlockKind::Code, &BlockKind::Code));
        assert_eq!(kinds[9], &BlockKind::Rule);
        assert_eq!(kinds[10], &BlockKind::Row { header: true });
        assert_eq!(b[10].text(), format!("A{CELL_GAP}B"));
        assert!(b[1].runs.iter().any(|r| r.italic && r.text == "words"));
        assert!(b[1].runs.iter().any(|r| r.link && r.text == "link"));
    }

    #[test]
    fn blocks_stack_with_the_gap_and_headings_are_larger() {
        let b = blocks("# Big\n\nsmall\n");
        let (laid, _, height) = lay_out(&b, &base(), 12.0, Some(1000.0), &FixedMeasure);
        assert_eq!(laid[0].words.size, 32.0);
        assert_eq!(laid[0].h, LINE_HEIGHT * 32.0);
        assert_eq!(laid[1].y, LINE_HEIGHT * 32.0 + 12.0);
        assert_eq!(height, laid[1].y + LINE_HEIGHT * 16.0);
        // A list item is indented by the list indent for each level.
        let (laid, _, _) = lay_out(&blocks("- a\n  - b\n"), &base(), 0.0, Some(1000.0), &FixedMeasure);
        assert_eq!(laid[1].y, laid[0].h, "no gap: the reset leaves none");
        assert_eq!((laid[0].x, laid[1].x), (LIST_INDENT, 2.0 * LIST_INDENT));
    }

    #[test]
    fn what_reads_as_markdown_and_what_doesnt() {
        for md in [
            "# Notes",
            "- milk\n- eggs",
            "1. one",
            "> quoted",
            "```\ncode\n```",
            "Some **bold** words",
            "see [here](https://e.com)",
            "| a | b |\n|---|---|\n| 1 | 2 |",
        ] {
            assert!(reads_as_markdown(md), "{md:?}");
        }
        for plain in ["Hello there.", "Two lines\nof plain text.", "Price: 5 * 3 = 15", "", "first para\n\nsecond para"] {
            assert!(!reads_as_markdown(plain), "{plain:?}");
        }
    }

    #[test]
    fn raw_html_is_words_on_the_canvas_too() {
        let b = blocks("<script>alert(1)</script>\n");
        assert_eq!(b[0].text(), "<script>alert(1)</script>");
    }
}
