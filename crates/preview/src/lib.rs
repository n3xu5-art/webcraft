//! Lays out a page at one width the way a browser would, so the editor's canvas draws each element
//! where the exported page puts it.
//!
//! Each element's style comes from `webcraft_style::resolve`, the same meaning the exporter writes
//! as CSS, and goes to taffy (block, flexbox and grid). Text is measured through [`MeasureText`]:
//! the app passes egui's text layout, tests pass [`FixedMeasure`]. Nothing here draws anything.
//!
//! Positions are in page coordinates, unrounded (taffy's own rounding to whole pixels is switched
//! off, so a box at 0.5 px stays at 0.5 px).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod markdown;

use taffy::geometry::{Rect as TRect, Size as TSize};
use taffy::style::{
    AlignContent, AlignItems, AvailableSpace, Dimension, Display as TDisplay, FlexDirection, FlexWrap, GridTemplateComponent, LengthPercentage,
    MinTrackSizingFunction, Position, Style as TStyle, TrackSizingFunction,
};
use taffy::style_helpers::{auto, fr, length, minmax, percent, zero};
use taffy::tree::NodeId;
use taffy::{TaffyTree, compute_leaf_layout};
use webcraft_model::{
    Align, Breakpoint, Case, Direction, Element, InputKind, Layout, Site, Tag, TextAlign, Theme, Track, letter_spacing_ok, line_height_ok, rect_ok,
};
use webcraft_style::{
    AREA_HEIGHT, BUTTON_PADDING, Display, FIELD_HEIGHT, ISLAND_HEIGHT, ISLAND_LAYOUT, LINE_HEIGHT, LIST_INDENT, MARK_SIZE, Resolved, Size,
    StyleError, default_font_size, effective_layout, effective_width, is_island, is_replaced, number, resolve,
};

/// The deepest element tree that is laid out; deeper is refused. One value, shared with export.
pub use webcraft_style::MAX_DEPTH;

/// The size of an image that has no width or height of its own, in CSS pixels.
const IMAGE_WIDTH: f32 = 150.0;
const IMAGE_HEIGHT: f32 = 100.0;
/// The browser's own size of a video with nothing loaded, and the height of its audio player (`docs/design.md` §35.2).
const VIDEO_WIDTH: f32 = 300.0;
const VIDEO_HEIGHT: f32 = 150.0;
const AUDIO_HEIGHT: f32 = 54.0;
/// The height of a player's caption line, against its font size.
const CAPTION_LINE: f32 = 1.4;

/// The font size, in CSS pixels, a browser gives the buttons of a carousel's bar, which are the browser's own.
const CONTROL_FONT_SIZE: f64 = 40.0 / 3.0;
/// The width of a one-line field and of a text area with none of their own, about 20 characters, as a browser draws them at 16 px with the
/// padding the export gives them. Their heights are `webcraft_style`'s.
const FIELD_WIDTH: f32 = 272.0;
const AREA_WIDTH: f32 = 243.0;
/// The browser's margin around a checkbox or radio button `[top, right, bottom, left]`.
const MARK_MARGIN: [f32; 4] = [3.0, 3.0, 3.0, 4.0];
/// What a list of choices adds beside its longest choice: its padding and the arrow.
const CHOICE_ROOM: f32 = 42.0;
/// A button's border, from the browser's stylesheet, used when the designer gave it no padding of their own.
const BUTTON_BORDER: f32 = 2.0;
/// The browser's own padding of the buttons of a carousel's bar, top and bottom.
const BAR_PADDING: f32 = 1.0;

/// How an element's words are set: by its own style, by what a browser gives its tag, or by what is around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Words {
    /// In CSS pixels.
    pub size: f64,
    /// A line's height, against the size.
    pub line: f64,
    /// 1 to 1000; 700 is bold.
    pub weight: u16,
    /// Between letters, in CSS pixels: a child of another size has the same.
    pub spacing: f64,
    pub case: Case,
    pub align: TextAlign,
}

impl Words {
    /// What the page itself sets, for a site with this theme.
    pub fn of_page(theme: &Theme) -> Self {
        let line = theme.line_height.filter(|v| line_height_ok(*v).is_ok()).unwrap_or(LINE_HEIGHT);
        Words { size: 16.0, line, weight: 400, spacing: 0.0, case: Case::AsWritten, align: TextAlign::Start }
    }

    /// Those of `el`, inside something set as `self` says.
    fn inside(&self, el: &Element) -> Result<Self, PreviewError> {
        let mut w = *self;
        // What a browser gives the tag, over what is around it. A header cell takes a side it is given from around it, but not the start.
        match el.tag {
            Tag::Heading(_) => (w.size, w.weight) = (default_font_size(&el.tag), 700),
            Tag::Th { .. } => {
                w.weight = 700;
                if w.align == TextAlign::Start {
                    w.align = TextAlign::Center;
                }
            }
            Tag::Caption => w.align = TextAlign::Center,
            Tag::Submit | Tag::Button | Tag::SignOut => (w.spacing, w.case, w.align) = (0.0, Case::AsWritten, TextAlign::Center),
            Tag::Input { .. } | Tag::Textarea { .. } | Tag::Select { .. } => (w.spacing, w.case, w.align) = (0.0, Case::AsWritten, TextAlign::Start),
            _ => {}
        }
        let style = &el.style;
        if let Some(size) = style.font_size {
            w.size = number(size, "a font size").map_err(PreviewError::Style)?;
        }
        w.line = style.line_height.filter(|v| line_height_ok(*v).is_ok()).unwrap_or(w.line);
        w.weight = style.weight.unwrap_or(w.weight);
        w.spacing = style.letter_spacing.filter(|v| letter_spacing_ok(*v).is_ok()).map_or(w.spacing, |em| em * w.size);
        w.case = style.case.unwrap_or(w.case);
        w.align = style.align.unwrap_or(w.align);
        Ok(w)
    }

    /// The same at another size, bolder if `bold`: a heading or a header row in a Markdown element.
    pub fn sized(&self, size: f64, bold: bool) -> Self {
        Words { size, weight: if bold { self.weight.max(700) } else { self.weight }, ..*self }
    }
}

/// Measures text. The app implements this with egui's text layout; tests use [`FixedMeasure`].
pub trait MeasureText {
    /// The width and height of `text` set as `words` says, wrapped to `max_width` if given.
    fn measure(&self, text: &str, words: &Words, max_width: Option<f64>) -> (f64, f64);
}

/// A measure with fixed metrics, so tests can work out the expected boxes by hand: every character
/// is half the font size wide and its spacing, whatever its weight, and text wraps
/// between characters at `max_width`.
#[derive(Clone, Copy, Debug, Default)]
pub struct FixedMeasure;

impl MeasureText for FixedMeasure {
    fn measure(&self, text: &str, words: &Words, max_width: Option<f64>) -> (f64, f64) {
        let font_size = words.size;
        let n = text.chars().count();
        if n == 0 {
            return (0.0, 0.0);
        }
        let char_width = 0.5 * font_size;
        let per_line = match max_width {
            Some(w) if char_width > 0.0 => ((w / char_width).floor() as usize).max(1),
            _ => n,
        };
        let lines = n.div_ceil(per_line);
        let width = per_line.min(n) as f64 * char_width;
        (width, lines as f64 * words.line * font_size)
    }
}

/// One element's box on the page, in page coordinates. Text and the body have no box of their own.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// Child indices from the page body down to the element.
    pub path: Vec<usize>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// How its words are set.
    pub words: Words,
    /// Where the element's own text was laid out, in page coordinates (inside its padding and any
    /// list indent), if it has text. Draw the text here, wrapped to this width.
    pub text: Option<TextBox>,
}

/// The box an element's text was laid out in, in page coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Why a page can't be laid out.
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewError {
    /// The page index is past the last page of the site.
    NoSuchPage(usize),
    /// The page nests elements more than [`MAX_DEPTH`] deep. It holds the page's slug.
    TooDeep(String),
    /// A number the style refuses (see `webcraft_style::StyleError`).
    Style(StyleError),
    /// taffy failed. It is the debug text of taffy's error.
    Layout(String),
}

impl std::fmt::Display for PreviewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PreviewError::NoSuchPage(i) => write!(f, "there is no page {i}"),
            PreviewError::TooDeep(p) => write!(f, "page {p:?} nests elements more than {MAX_DEPTH} deep"),
            PreviewError::Style(e) => e.fmt(f),
            PreviewError::Layout(e) => write!(f, "layout failed: {e}"),
        }
    }
}

impl std::error::Error for PreviewError {}

/// What a taffy leaf is: text to measure, an image with a default size, or a form control.
enum Leaf {
    Text {
        text: String,
        words: Words,
    },
    /// A Markdown element's blocks ([`markdown`]), laid out as the exported page stacks them.
    Markdown {
        blocks: Vec<markdown::Block>,
        words: Words,
        gap: f64,
    },
    Image,
    /// Audio or a video of the site's own: the player at the browser's size, with a caption line under it when it has a title.
    Player {
        video: bool,
        caption: bool,
        font_size: f64,
    },
    Control(Control),
    /// A carousel's bar above its strip, as `carousel.js` writes it: "Previous slide" and "Next slide", a line of buttons.
    CarouselBar {
        font_size: f64,
    },
}

/// A form control the browser draws with a size of its own.
enum Control {
    /// A one-line field: text, email, a web address, a phone number, a number or a day.
    Field,
    /// A text area.
    Area,
    /// A checkbox or a radio button.
    Mark,
    /// A list of choices, as wide as its longest choice (the text, at the control's font size) and its arrow.
    Choice { longest: String, words: Words },
}

/// The control `el` is, if the browser draws it as a box of its own. A hidden field is drawn as nothing.
fn control_of(el: &Element, set: &Words) -> Option<Control> {
    match &el.tag {
        Tag::Input { kind: InputKind::Hidden, .. } => None,
        Tag::Input { kind: InputKind::Checkbox | InputKind::Radio, .. } => Some(Control::Mark),
        Tag::Input { .. } => Some(Control::Field),
        Tag::Textarea { .. } => Some(Control::Area),
        Tag::Select { .. } => {
            let words = el.children.iter().filter(|c| matches!(c.tag, Tag::SelectOption { .. })).filter_map(|c| c.text.as_deref());
            let longest = words.max_by_key(|t| t.chars().count()).unwrap_or_default().to_owned();
            Some(Control::Choice { longest, words: *set })
        }
        _ => None,
    }
}

/// One element that gets a box, in document order.
struct Entry {
    path: Vec<usize>,
    node: NodeId,
    /// The index in the entries of the element around this one (`None` for a top-level element).
    parent: Option<usize>,
    words: Words,
    /// The text's leaf node, if the element has text.
    text: Option<NodeId>,
}

/// Lays out `page` of `site` at `width` CSS pixels and returns one [`Placed`] per element, in
/// document order. The body is a block `width` wide; each element's style is resolved at this width.
pub fn layout_page(site: &Site, page: usize, width: f64, measure: &dyn MeasureText) -> Result<Vec<Placed>, PreviewError> {
    let p = site.pages.get(page).ok_or(PreviewError::NoSuchPage(page))?;
    layout_body(&p.body, &p.slug, &site.breakpoints, &Words::of_page(&site.theme), width, measure)
}

/// [`layout_page`] for a body that isn't in a site as it stands, such as one with sample rows in it. `slug` names the page in an error.
pub fn layout_body(
    body: &[Element],
    slug: &str,
    breakpoints: &[Breakpoint],
    page: &Words,
    width: f64,
    measure: &dyn MeasureText,
) -> Result<Vec<Placed>, PreviewError> {
    let width = number(width, "the width").map_err(PreviewError::Style)?;
    for b in breakpoints {
        number(b.min_width, "a breakpoint's width").map_err(PreviewError::Style)?;
    }
    let mut bps: Vec<Breakpoint> = breakpoints.to_vec();
    bps.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
    let upto: Vec<Breakpoint> = bps.into_iter().filter(|b| b.min_width <= width).collect();

    let mut build = Build { tree: TaffyTree::new(), measure, upto, slug, out: Vec::new(), in_nav: false };
    build.tree.disable_rounding();
    let mut kids = Vec::with_capacity(body.len());
    for (i, el) in body.iter().enumerate() {
        kids.push(build.element(el, vec![i], None, None, page, 1)?);
    }
    let body_style = TStyle { display: TDisplay::Block, size: TSize { width: length(width), height: auto() }, ..TStyle::default() };
    let root = build.tree.new_with_children(body_style, &kids).map_err(layout_err)?;

    let available = TSize { width: AvailableSpace::Definite(width as f32), height: AvailableSpace::MaxContent };
    build
        .tree
        .compute_layout_with_measure(root, available, |inputs, _, leaf, style| {
            compute_leaf_layout(inputs, style, |_, _| 0.0, |known, space| leaf_size(measure, leaf, known, space))
        })
        .map_err(layout_err)?;

    // Entries come parents first, so each element's parent's page position is already known.
    let mut at: Vec<(f64, f64)> = Vec::with_capacity(build.out.len());
    let mut placed = Vec::with_capacity(build.out.len());
    for e in &build.out {
        let l = build.tree.layout(e.node).map_err(layout_err)?;
        let (ox, oy) = e.parent.and_then(|i| at.get(i).copied()).unwrap_or((0.0, 0.0));
        let x = ox + f64::from(l.location.x);
        let y = oy + f64::from(l.location.y);
        at.push((x, y));
        let text = match e.text {
            Some(leaf) => {
                let t = build.tree.layout(leaf).map_err(layout_err)?;
                Some(TextBox {
                    x: x + f64::from(t.location.x),
                    y: y + f64::from(t.location.y),
                    w: f64::from(t.size.width),
                    h: f64::from(t.size.height),
                })
            }
            None => None,
        };
        placed.push(Placed { path: e.path.clone(), x, y, w: f64::from(l.size.width), h: f64::from(l.size.height), words: e.words, text });
    }
    Ok(placed)
}

/// The tree being built for one page, and the entries for the elements that get a box.
struct Build<'a> {
    tree: TaffyTree<Leaf>,
    measure: &'a dyn MeasureText,
    /// The breakpoints at or below the width, sorted by width.
    upto: Vec<Breakpoint>,
    slug: &'a str,
    out: Vec<Entry>,
    /// The element being laid out is in a `nav`, where a list has no indent.
    in_nav: bool,
}

impl<'a> Build<'a> {
    /// A control's own width and height, before any size the designer gave it.
    fn control_size(&self, control: &Control) -> (f32, f32) {
        control_size(self.measure, control)
    }

    /// The leaf laid out before an element's children: its text, its Markdown, or a carousel's bar of buttons in place of its label.
    /// Out of line, so the frame of [`Build::element`], which recurses once a level, stays small.
    #[inline(never)]
    fn lead(&mut self, el: &Element, words: Words) -> Result<Option<taffy::NodeId>, PreviewError> {
        let leaf = match (&el.tag, &el.text) {
            (Tag::Carousel, _) => Leaf::CarouselBar { font_size: words.size },
            (Tag::Markdown { .. }, Some(text)) => Leaf::Markdown { blocks: markdown::blocks(text), words, gap: markdown::gap(el, &self.upto) },
            (_, Some(text)) => Leaf::Text { text: text.clone(), words },
            (_, None) => return Ok(None),
        };
        self.tree.new_leaf_with_context(TStyle::default(), leaf).map(Some).map_err(layout_err)
    }

    /// Adds `el` and its children and returns its node. `parent_layout` is the parent's layout at
    /// this width; `around` is how the parent's words are set, which the element inherits.
    fn element(
        &mut self,
        el: &'a Element,
        path: Vec<usize>,
        parent: Option<usize>,
        parent_layout: Option<&'a Layout>,
        around: &Words,
        depth: usize,
    ) -> Result<NodeId, PreviewError> {
        if depth > MAX_DEPTH {
            return Err(PreviewError::TooDeep(self.slug.to_owned()));
        }
        let words = around.inside(el)?;
        // An island holds nothing, so it is a block whatever layout it was given.
        let island = is_island(&el.tag);
        let own_layout = if island { &ISLAND_LAYOUT } else { effective_layout(el, &self.upto) };
        let resolved =
            resolve(own_layout, effective_width(el, &self.upto), el.height, parent_layout, is_replaced(&el.tag)).map_err(PreviewError::Style)?;
        let mut style = taffy_style(&resolved, matches!(el.tag, Tag::Ul | Tag::Ol) && !self.in_nav);
        if resolved.display == Display::Block && in_a_line(el) {
            // A browser runs these on from the text and from each other, as wide as their own words.
            style.display = TDisplay::Flex;
            style.flex_wrap = FlexWrap::Wrap;
            style.align_items = AlignItems::BASELINE;
            style.justify_content = match words.align {
                TextAlign::Start => AlignContent::FLEX_START,
                TextAlign::Center => AlignContent::CENTER,
                TextAlign::End => AlignContent::FLEX_END,
            };
        }
        if island && resolved.height == Size::Auto {
            // Nothing to measure: the box is as tall as the canvas draws a piece of code.
            style.size.height = length(ISLAND_HEIGHT);
        }
        if resolved.display == Display::Free && resolved.height == Size::Auto {
            // Absolute children don't grow a block, so its height is at least the lowest one's bottom.
            let bottom = el.children.iter().filter_map(|c| c.drawn.as_ref().filter(|r| rect_ok(r))).map(|r| r.y + r.h).fold(0.0, f64::max);
            style.min_size.height = length(bottom);
        }
        // A child of a drawing is placed at its drawn rectangle, from the parent's top-left corner.
        if let (Some(Layout::Free), Some(r)) = (parent_layout, el.drawn.as_ref().filter(|r| rect_ok(r))) {
            style.position = Position::Absolute;
            style.inset = TRect { left: length(r.x), top: length(r.y), right: auto(), bottom: auto() };
            style.size = TSize { width: length(r.w), height: length(r.h) };
        }

        // Outside a stack or a grid nothing stretches a control (the browser draws it inline), so its box is its own size.
        let in_flow = !matches!(parent_layout, Some(Layout::Stack(_) | Layout::Grid(_)));
        // As with a list's indent, any padding of the designer's replaces the browser's own for a button.
        let button = matches!(el.tag, Tag::Submit | Tag::Button | Tag::SignOut);
        let browser_padding = button && resolved.padding.iter().all(|v| *v <= 0.0);
        if browser_padding {
            let [block, inline] = BUTTON_PADDING.map(|v| v as f32);
            style.padding = TRect { top: length(block), right: length(inline), bottom: length(block), left: length(inline) };
            style.border =
                TRect { top: length(BUTTON_BORDER), right: length(BUTTON_BORDER), bottom: length(BUTTON_BORDER), left: length(BUTTON_BORDER) };
        }
        if let (true, true, Size::Auto, true, Some(text)) = (button, in_flow, resolved.width, el.children.is_empty(), &el.text) {
            // A button in flow is as wide as its words; taffy's block layout would stretch it across its parent.
            let (w, _) = self.measure.measure(text, &words, None);
            let edges =
                if browser_padding { 2.0 * (BUTTON_PADDING[1] as f32 + BUTTON_BORDER) } else { (resolved.padding[1] + resolved.padding[3]) as f32 };
            style.size.width = length(w as f32 + edges);
        }
        if let Tag::Input { kind: InputKind::Hidden, .. } = el.tag {
            // The browser's stylesheet hides it (`display: none`).
            style.display = TDisplay::None;
        }
        if let Some(control) = control_of(el, &words) {
            if let Control::Mark = control {
                let [top, right, bottom, left] = MARK_MARGIN;
                style.margin = TRect { top: length(top), right: length(right), bottom: length(bottom), left: length(left) };
            }
            if in_flow && resolved.width == Size::Auto {
                let (w, _) = self.control_size(&control);
                style.size.width = length(w);
            }
            // A list's choices are inside it and get no box of their own: the browser shows only the chosen one.
            let node = self.tree.new_leaf_with_context(style, Leaf::Control(control)).map_err(layout_err)?;
            self.out.push(Entry { path, node, parent, words, text: None });
            return Ok(node);
        }

        // Audio or a video is one box, the player and its caption: its title is drawn in it, not laid out as text.
        if let Tag::Media { kind, .. } = &el.tag {
            let caption = el.text.as_deref().is_some_and(|t| !t.trim().is_empty());
            let leaf = Leaf::Player { video: *kind == webcraft_model::MediaKind::Video, caption, font_size: words.size };
            let node = self.tree.new_leaf_with_context(style, leaf).map_err(layout_err)?;
            self.out.push(Entry { path, node, parent, words, text: None });
            return Ok(node);
        }
        let is_image = matches!(el.tag, Tag::Img { .. });
        let node = if is_image {
            self.tree.new_leaf_with_context(style, Leaf::Image).map_err(layout_err)?
        } else {
            self.tree.new_with_children(style, &[]).map_err(layout_err)?
        };
        let idx = self.out.len();
        self.out.push(Entry { path: path.clone(), node, parent, words, text: None });
        if is_image {
            return Ok(node);
        }

        // The text is a leaf placed before the children, as the browser's anonymous box is. A carousel's text is its label, which the
        // page doesn't show: its place holds the bar of buttons the script adds, and only the first slide is shown, as the page
        // first shows it (§36.3). The other slides have no box; the layers list has them.
        let carousel = el.tag == Tag::Carousel;
        let mut kids = Vec::with_capacity(el.children.len().saturating_add(1));
        if let Some(leaf) = self.lead(el, words)? {
            if let Some(entry) = self.out.get_mut(idx) {
                entry.text = Some(leaf);
            }
            kids.push(leaf);
        }
        let outside = self.in_nav;
        self.in_nav |= el.tag == Tag::Nav;
        for (i, child) in el.children.iter().enumerate().take(if carousel { 1 } else { usize::MAX }) {
            let mut child_path = path.clone();
            child_path.push(i);
            kids.push(self.element(child, child_path, Some(idx), Some(own_layout), &words, depth.saturating_add(1))?);
        }
        self.in_nav = outside;
        self.tree.set_children(node, &kids).map_err(layout_err)?;
        Ok(node)
    }
}

/// Whether `el` holds values of the site's data, with or without words and links beside them, and nothing that starts a line of its own.
fn in_a_line(el: &Element) -> bool {
    let value = |c: &Element| matches!(c.tag, Tag::Hole { .. } | Tag::Total { .. });
    let link = |c: &Element| matches!(c.tag, Tag::A { .. });
    el.children.iter().any(|c| value(c) || link(c) && c.children.iter().any(value)) && el.children.iter().all(|c| value(c) || link(c))
}

/// The taffy size of a leaf: its known size, else what it measures (an image's default size).
fn leaf_size(measure: &dyn MeasureText, leaf: Option<&mut Leaf>, known: TSize<Option<f32>>, space: TSize<AvailableSpace>) -> TSize<f32> {
    match leaf {
        Some(Leaf::Text { text, words }) => {
            let max_width = match (known.width, space.width) {
                (Some(w), _) => Some(f64::from(w)),
                (None, AvailableSpace::Definite(w)) => Some(f64::from(w)),
                (None, AvailableSpace::MinContent) => Some(0.0),
                (None, AvailableSpace::MaxContent) => None,
            };
            let (w, h) = measure.measure(text.as_str(), words, max_width);
            TSize { width: known.width.unwrap_or(w as f32), height: known.height.unwrap_or(h as f32) }
        }
        Some(Leaf::Markdown { blocks, words, gap }) => {
            let max_width = match (known.width, space.width) {
                (Some(w), _) => Some(f64::from(w)),
                (None, AvailableSpace::Definite(w)) => Some(f64::from(w)),
                (None, AvailableSpace::MinContent) => Some(0.0),
                (None, AvailableSpace::MaxContent) => None,
            };
            let (_, w, h) = markdown::lay_out(blocks, words, *gap, max_width, measure);
            TSize { width: known.width.unwrap_or(w as f32), height: known.height.unwrap_or(h as f32) }
        }
        Some(Leaf::Image) => TSize { width: known.width.unwrap_or(IMAGE_WIDTH), height: known.height.unwrap_or(IMAGE_HEIGHT) },
        Some(Leaf::Player { video, caption, font_size }) => {
            let width = known.width.unwrap_or(VIDEO_WIDTH);
            let player = if *video { width * VIDEO_HEIGHT / VIDEO_WIDTH } else { AUDIO_HEIGHT };
            let caption = if *caption { *font_size as f32 * CAPTION_LINE } else { 0.0 };
            TSize { width, height: known.height.unwrap_or(player + caption) }
        }
        Some(Leaf::CarouselBar { font_size }) => {
            // A line of buttons at the browser's control size, with a little room under it before the strip.
            let height = CONTROL_FONT_SIZE as f32 * CAPTION_LINE + 2.0 * (BAR_PADDING + BUTTON_BORDER) + *font_size as f32 * 0.5;
            let width = match (known.width, space.width) {
                (Some(w), _) => w,
                (None, AvailableSpace::Definite(w)) => w,
                _ => 0.0,
            };
            TSize { width, height: known.height.unwrap_or(height) }
        }
        Some(Leaf::Control(control)) => {
            let (w, h) = control_size(measure, control);
            TSize { width: known.width.unwrap_or(w), height: known.height.unwrap_or(h) }
        }
        None => TSize { width: known.width.unwrap_or(0.0), height: known.height.unwrap_or(0.0) },
    }
}

/// A control's own width and height, as a browser draws it with no size set.
fn control_size(measure: &dyn MeasureText, control: &Control) -> (f32, f32) {
    match control {
        Control::Field => (FIELD_WIDTH, FIELD_HEIGHT as f32),
        Control::Area => (AREA_WIDTH, AREA_HEIGHT as f32),
        Control::Mark => (MARK_SIZE as f32, MARK_SIZE as f32),
        Control::Choice { longest, words } => {
            let (w, _) = measure.measure(longest, words, None);
            (w as f32 + CHOICE_ROOM, FIELD_HEIGHT as f32)
        }
    }
}

/// The taffy style for a resolved element, `indented` when it is a list whose items are.
fn taffy_style(r: &Resolved, indented: bool) -> TStyle {
    let mut s = TStyle::default();
    match &r.display {
        Display::Block | Display::Free => s.display = TDisplay::Block,
        Display::Flex { direction, wrap, justify, align, gap } => {
            let (justify, align) = (*justify, *align);
            s.display = TDisplay::Flex;
            s.flex_direction = match direction {
                Direction::Row => FlexDirection::Row,
                Direction::Column => FlexDirection::Column,
            };
            s.flex_wrap = if *wrap { FlexWrap::Wrap } else { FlexWrap::NoWrap };
            // `None` is the browser's default (start, or stretch across), as `resolve` says.
            s.justify_content = justify.map_or(AlignContent::NORMAL, content_alignment);
            s.align_items = align.map_or(AlignItems::STRETCH, item_alignment);
            s.gap = gap_size(*gap);
        }
        Display::Grid { columns, gap } => {
            s.display = TDisplay::Grid;
            s.grid_template_columns = columns.iter().map(|t| GridTemplateComponent::Single(track(t))).collect();
            s.gap = gap_size(*gap);
        }
    }
    // A list is indented by `LIST_INDENT` unless its own padding says otherwise (the class rule
    // beats the `ul` rule in CSS, so any padding above 0 replaces the indent).
    let [top, right, bottom, left] = r.padding;
    let indent = indented && r.padding.iter().all(|v| *v <= 0.0);
    let left = if indent { LIST_INDENT } else { left };
    s.padding = TRect { top: length(top), right: length(right), bottom: length(bottom), left: length(left) };

    let mut grows = false;
    for (size, prop) in [(r.width, Axis::Width), (r.height, Axis::Height)] {
        match size {
            Size::Auto => {}
            Size::Grow => grows = true,
            Size::Full => match prop {
                Axis::Width => s.size.width = percent(1.0),
                Axis::Height => s.size.height = percent(1.0),
            },
            Size::Px(p) => match prop {
                Axis::Width => s.size.width = length(p),
                Axis::Height => s.size.height = length(p),
            },
            Size::Max(p) => match prop {
                Axis::Width => s.max_size.width = length(p),
                Axis::Height => s.max_size.height = length(p),
            },
            Size::RowMax(p) => {
                // `flex: 0 1 <p>px`: starts at p, shrinks when the row runs short, never grows.
                s.flex_grow = 0.0;
                s.flex_shrink = 1.0;
                s.flex_basis = length::<f64, Dimension>(p);
            }
            Size::FullMax(p) => match prop {
                Axis::Width => {
                    s.size.width = percent(1.0);
                    s.max_size.width = length(p);
                }
                Axis::Height => {
                    s.size.height = percent(1.0);
                    s.max_size.height = length(p);
                }
            },
        }
    }
    if grows {
        // `flex: 1 1 0`: the element shares the parent's main axis.
        s.flex_grow = 1.0;
        s.flex_shrink = 1.0;
        s.flex_basis = length::<f64, Dimension>(0.0);
    }
    s
}

#[derive(Clone, Copy)]
enum Axis {
    Width,
    Height,
}

fn content_alignment(a: Align) -> AlignContent {
    match a {
        Align::Start => AlignContent::FLEX_START,
        Align::End => AlignContent::FLEX_END,
        Align::Center => AlignContent::CENTER,
        Align::Stretch => AlignContent::STRETCH,
        Align::SpaceBetween => AlignContent::SPACE_BETWEEN,
    }
}

fn item_alignment(a: Align) -> AlignItems {
    match a {
        Align::Start => AlignItems::FLEX_START,
        Align::End => AlignItems::FLEX_END,
        Align::Center => AlignItems::CENTER,
        // Stretch is the default, and `resolve` never passes space-between across the cross axis.
        Align::Stretch | Align::SpaceBetween => AlignItems::STRETCH,
    }
}

/// A grid column as taffy sizes it: `minmax(0, Nfr)`, a fixed length, or `auto`.
fn track(t: &Track) -> TrackSizingFunction {
    match t {
        Track::Fr(f) => minmax::<TrackSizingFunction>(zero::<MinTrackSizingFunction>(), fr(*f)),
        Track::Px(p) => length::<f64, TrackSizingFunction>(*p),
        Track::Auto => auto::<TrackSizingFunction>(),
    }
}

fn gap_size(g: f64) -> TSize<LengthPercentage> {
    TSize { width: length(g), height: length(g) }
}

fn layout_err(e: taffy::TaffyError) -> PreviewError {
    PreviewError::Layout(format!("{e:?}"))
}
