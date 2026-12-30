//! The Canvas area: the open page laid out as a browser would at a chosen width (`docs/editor.md`
//! §3), drawn with egui's painter, with a handle on its right edge that is also a slider, and a
//! node for assistive technology per element.
//!
//! The boxes come from `webcraft_preview::layout_body`, once per change of document, revision,
//! page or width, and are kept in [`CanvasState`]. What a box draws (its text, colours and font
//! size) is read from the element when the page is laid out, not on every frame.

use std::collections::HashMap;

use egui::accesskit::{self, Action, Role};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, Context, CursorIcon, DragValue, EventFilter, FontId, Id, Key, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Shape, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, vec2,
};
use webcraft_edit::{Command, ElementPath};
use webcraft_model::{Alt, Breakpoint, Colour, Element, InputKind, Layout, Mode, Paint, Rect as Drawn, Scope, Site, Tag};
use webcraft_preview::{Placed, Words, layout_body};
use webcraft_style::FIELD_PADDING;

use crate::drawing::{self, Gesture, KeyRun, Tool};
use crate::layers::{element_at, excerpt};
use crate::measure::{self, EguiMeasure};
use crate::properties::number_text;
use crate::tips::Tip;
use crate::tree::Shift;
use crate::{App, tags, tr};

mod moving;
mod sample;
mod sizing;
mod text;
mod zoom;

pub(crate) use sample::said;

pub(crate) use moving::Moving;
pub(crate) use sizing::Sizing;
pub(crate) use text::Editing;

/// The narrowest and widest page the canvas shows, in CSS px.
pub(crate) const MIN_WIDTH: f64 = 240.0;
pub(crate) const MAX_WIDTH: f64 = 2560.0;
/// The width a document opens at: a phone's. Edits apply at the breakpoint the width is in, so
/// starting below every breakpoint means a first edit goes to all widths (mobile first), not
/// silently into the largest breakpoint's overrides.
const START_WIDTH: f64 = 375.0;
/// The steps of the width slider.
const STEP: f64 = 1.0;
const BIG_STEP: f64 = 16.0;
/// The room kept to the right of the page for its handle, in points.
const HANDLE: f32 = 14.0;
/// The height of the ruler above the page, in points.
const RULER: f32 = 22.0;
/// The height of a page with nothing on it, in CSS px.
const EMPTY_PAGE: f64 = 40.0;
/// The font size of the label above the selected box, in points.
const LABEL_PX: f32 = 12.0;
/// The edge of a drawn box: grey at 4.5:1 against the white page.
const DRAWN_EDGE: Color32 = Color32::from_gray(118);

/// Whether a finger is what works the page now: the screen has been touched, and no mouse is over the window. The handles then take a press beside
/// them too.
fn by_finger(ui: &Ui) -> bool {
    ui.input(|i| i.has_touch_screen() && (i.any_touches() || i.pointer.hover_pos().is_none()))
}

/// How far inside an element of `length` a finger beside its edge takes the handle there: not so far that nothing of the element is left to press.
fn inside(length: f32) -> f32 {
    (length / 3.0).min(crate::narrow::TARGET / 2.0)
}

/// Where a press on the corner of the drawn box at `rect` resizes it.
fn corner_area(rect: Rect, finger: bool) -> Rect {
    let drawn = drawing::handle_rect(rect);
    if !finger {
        return drawn;
    }
    let outside = Vec2::splat(crate::narrow::TARGET / 2.0);
    Rect::from_min_max(rect.max - vec2(inside(rect.width()), inside(rect.height())), rect.max + outside)
}

/// What the canvas remembers. It is dropped when another document opens.
pub(crate) struct CanvasState {
    /// The width of the page in CSS px, a whole number from [`MIN_WIDTH`] to [`MAX_WIDTH`]. It is
    /// also the width "Changes apply to" means.
    pub(crate) width: f64,
    /// The width while the handle is dragged, before it is rounded.
    drag: Option<f64>,
    /// The page as last laid out.
    pub(crate) laid: Option<Laid>,
    /// The selection the canvas has already scrolled to.
    revealed: Option<ElementPath>,
    /// What egui's scroll area around the page calls its background, which a drag scrolls (`scroll_by_finger`).
    scroll: Option<Id>,
    /// The press that is going on came from a finger.
    finger: bool,
    /// The scale the person chose; `None` is as large as fits. Not in the file.
    zoom: Option<f32>,
    /// What a finger moves has left the place where it was pressed (`scroll_at_the_edge`).
    travelled: bool,
    /// Two fingers have been on the page since the press: when one lifts, it is no click.
    pinch: Option<zoom::Pinch>,
    /// Where the page was drawn last, and where it is to be scrolled to in this frame.
    view: Option<zoom::View>,
    scroll_to: Option<Vec2>,
    /// The drag on the page that is going on: drawing a box, or moving or resizing one.
    gesture: Option<Gesture>,
    /// The run of arrow keys that is moving or resizing one box, so that it is one undo step.
    pub(crate) run: Option<KeyRun>,
    /// While the Lay out dialog is open: the page as Accept would leave it.
    preview: Option<Preview>,
    /// The mode the person chose to see the page in. It is not in the file; whether it applies
    /// depends on the site having dark mode (see [`App::canvas_mode`]).
    pub(crate) mode: Mode,
    /// The elements of the open page that are locked, while simple mode is on and the site is handed over: each shows a
    /// small padlock, and its node says it is locked (WC-16e).
    locks: std::collections::HashSet<ElementPath>,
    /// The text being edited on the page, if any (WC-23a), and the page laid out with it as typed.
    pub(crate) editing: Option<Editing>,
    edit_laid: Option<Laid>,
    /// The drag of a flow element that is going on (WC-23b).
    pub(crate) moving: Option<Moving>,
    /// The size or spacing handle in use (WC-23c), and the page laid out with the value it is at.
    pub(crate) sizing: Option<Sizing>,
    size_laid: Option<Laid>,
    /// The version of the site the canvas and the Code area show (WC-34b): `None` for every version's elements together, or `main` or a
    /// mirror's id. Not in the file.
    pub(crate) version: Option<String>,
}

impl Default for CanvasState {
    fn default() -> Self {
        CanvasState {
            width: START_WIDTH,
            drag: None,
            laid: None,
            revealed: None,
            scroll: None,
            finger: false,
            zoom: None,
            travelled: false,
            pinch: None,
            view: None,
            scroll_to: None,
            gesture: None,
            run: None,
            preview: None,
            mode: Mode::Light,
            locks: std::collections::HashSet::new(),
            editing: None,
            edit_laid: None,
            moving: None,
            sizing: None,
            size_laid: None,
            version: None,
        }
    }
}

/// The paths of the locked elements of `body`, walked with a stack of its own.
fn locked_paths(body: &[Element]) -> std::collections::HashSet<ElementPath> {
    let mut out = std::collections::HashSet::new();
    let mut stack: Vec<(ElementPath, &Element)> = body.iter().enumerate().rev().map(|(i, e)| (vec![i], e)).collect();
    while let Some((path, element)) = stack.pop() {
        stack.extend(element.children.iter().enumerate().rev().map(|(i, c)| ([path.as_slice(), &[i][..]].concat(), c)));
        if element.role == webcraft_model::Role::Locked {
            out.insert(path);
        }
        if out.len() > webcraft_model::limits::most(webcraft_model::limits::current().agents.elements) {
            break;
        }
    }
    out
}

/// A small padlock in the top-right corner of `rect`: a white plate, a dark body and shackle. 7:1 or better against either.
fn padlock(painter: &egui::Painter, rect: Rect) {
    let ink = Color32::from_gray(30);
    let size = vec2(14.0, 16.0);
    let top = Pos2::new((rect.right() - size.x - 2.0).max(rect.left()), rect.top() + 2.0);
    let plate = Rect::from_min_size(top, size);
    painter.rect_filled(plate, 2.0, Color32::WHITE);
    painter.rect_stroke(plate, 2.0, Stroke::new(1.0, ink), StrokeKind::Inside);
    let body = Rect::from_min_max(Pos2::new(plate.left() + 3.0, plate.top() + 8.0), Pos2::new(plate.right() - 3.0, plate.bottom() - 2.0));
    painter.rect_filled(body, 1.0, ink);
    let (l, r, t) = (plate.left() + 4.5, plate.right() - 4.5, plate.top() + 3.0);
    painter.line_segment([Pos2::new(l, body.top()), Pos2::new(l, t + 1.0)], Stroke::new(1.5, ink));
    painter.line_segment([Pos2::new(r, body.top()), Pos2::new(r, t + 1.0)], Stroke::new(1.5, ink));
    painter.line_segment([Pos2::new(l, t), Pos2::new(r, t)], Stroke::new(1.5, ink));
}

/// The page as accepting a layout proposal would leave it, laid out as any page is, and where the
/// groups the proposal makes are (path and name), so the canvas can outline them.
struct Preview {
    laid: Laid,
    groups: Vec<(Vec<usize>, String)>,
}

impl CanvasState {
    /// Sets the width, rounded and kept between [`MIN_WIDTH`] and [`MAX_WIDTH`]. Something that
    /// isn't a number changes nothing.
    pub(crate) fn set_width(&mut self, width: f64) {
        if width.is_finite() {
            self.width = width.round().clamp(MIN_WIDTH, MAX_WIDTH);
        }
    }
}

/// What a laid-out page was made from: the document, its revision, the open page and the width.
type Key4 = (u64, u64, usize, i64, bool);

pub(crate) struct Laid {
    key: Key4,
    shown: Result<Page, String>,
}

/// A laid-out page: the boxes in document order, and how tall the content is, in CSS px.
pub(crate) struct Page {
    items: Vec<Item>,
    height: f64,
    /// What is behind everything: the theme's page paint in the mode shown.
    page: Color32,
}

/// One element's box with what is needed to draw it and describe it.
struct Item {
    placed: Placed,
    /// The tag in words (`Heading 1`), and the element's name, for the label above a selection.
    kind: &'static str,
    name: String,
    /// `None` for a decorative image: it has no node for assistive technology.
    node: Option<Node>,
    /// An example that repeats another, or that the document has nothing for ([`sample`]): it is drawn, and a click on it is a click on what it
    /// stands for. It has no node either, since three of a thing would be read out where the page has one.
    again: bool,
    /// Holds examples: a dashed edge says so.
    example: bool,
    /// A drawing (a `Free` element), and the rectangle a drawn child was drawn at.
    free: bool,
    drawn: Option<Drawn>,
    /// Text colour, inherited as CSS inherits it. (Font size and where the text goes come from
    /// the preview, in `placed`.)
    color: Color32,
    background: Option<Color32>,
    content: Content,
}

/// What an element's node says.
struct Node {
    role: Role,
    level: Option<usize>,
    label: String,
}

enum Content {
    Nothing,
    /// A code island: only what its syntax is called, never its source.
    Code(&'static str),
    Text(String),
    /// A Markdown element's blocks, painted as the exported page shows them (#185b2), never its source.
    Markdown {
        blocks: Vec<webcraft_preview::markdown::Block>,
        gap: f64,
    },
    /// An image: its alt text, or `None` when it is decorative.
    Image(Option<String>),
    /// Audio or a video of the site's own (#196c): a dark frame with a play sign for a video, a slim bar for audio, and the title as its
    /// caption under it. The editor doesn't play media; the browser preview does.
    Player {
        video: bool,
        title: Option<String>,
    },
    /// A one-line field or a text area, as a browser draws it: its starting value, else its hint in grey.
    Field {
        text: Option<String>,
        hint: bool,
        /// Several lines, from the top; one line stands in the middle.
        lines: bool,
    },
    /// A checkbox (square) or a radio button (round).
    Mark {
        round: bool,
    },
    /// A list of choices: the first choice, which is the one shown, and an arrow.
    Choice(Option<String>),
    /// A button: its words in their own colour, on a grey face unless it has a background.
    Button {
        words: Option<String>,
        ink: Color32,
        bare: bool,
    },
    /// A carousel (§36.3): the bar its script adds, "Previous slide" and "Next slide", and which slide shows, "1 of 3". The first
    /// slide is laid out under it; the others are in the layers list.
    Carousel {
        slides: usize,
    },
}

/// The browser's own colours for a form control with none of its own (a light page's): the face, the edge, a button's
/// face, and a hint's grey.
const CONTROL_FACE: Color32 = Color32::WHITE;
const CONTROL_EDGE: Color32 = Color32::from_gray(118);
const BUTTON_FACE: Color32 = Color32::from_gray(239);
const HINT: Color32 = Color32::from_gray(117);

/// What a field shows: its starting value, else its hint, which is drawn grey.
fn field_content(value: Option<&String>, placeholder: Option<&String>, lines: bool) -> Content {
    let shown = |t: &&String| !t.is_empty();
    let value = value.filter(shown);
    Content::Field { text: value.or(placeholder.filter(shown)).cloned(), hint: value.is_none(), lines }
}

/// What the person did in one frame, applied once the page is drawn.
enum Act {
    Select(Option<ElementPath>),
    Width(f64),
    /// Enter: the keyboard goes to the Properties area.
    Properties,
    /// A box moved or resized, by the pointer or the keys. `group` is the gesture's, `keyed` says a
    /// run of keys made it.
    Drawn {
        path: ElementPath,
        rect: Drawn,
        group: u64,
        keyed: bool,
    },
    /// A box drawn in the drawing at `parent`.
    Draw {
        parent: ElementPath,
        rect: Drawn,
    },
    /// Enter or a double-click on text: the editor opens on it.
    Edit(ElementPath),
    /// The editor was finished with this text: one `SetText`.
    Text {
        path: ElementPath,
        text: Option<String>,
    },
    /// Alt and an arrow: the element moves among its siblings, out of its container or into the sibling before it.
    Shift(ElementPath, Shift),
    /// A size or spacing handle was let go, or Enter kept its value: one command, and the sentence for the status line.
    Size {
        command: Box<Command>,
        said: String,
    },
    /// A drag of an element ended over a place that takes it: one `Move`.
    Move {
        path: ElementPath,
        parent: ElementPath,
        index: usize,
    },
}

// -------------------------------------------------------------------------------------------
// Colours

/// A colour as the canvas paints it. Paints are resolved by `Site::paint`, the one resolver.
pub(crate) fn colour32(c: Colour) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// What `paint` is on the canvas in `mode`: `None` for no paint or a token the site doesn't have.
fn resolve(site: &Site, paint: Option<&Paint>, mode: Mode) -> Option<Color32> {
    paint.and_then(|p| site.paint(p, mode)).map(colour32)
}

/// Back to a model colour, for [`CanvasColours`].
fn colour_of(c: Color32) -> Colour {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Colour { r, g, b, a }
}

/// What the canvas last drew, in colours, for tests: the page behind everything, and each box's
/// path with its background and text colour, in document order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasColours {
    pub mode: Mode,
    pub page: Colour,
    pub elements: Vec<(Vec<usize>, Option<Colour>, Colour)>,
}

// -------------------------------------------------------------------------------------------
// Laying out

/// The index in `sorted` (smallest first) of the breakpoint a page `width` wide is in: the largest
/// whose minimum is at or below the width. `None` is "All widths".
pub(crate) fn scope_at(sorted: &[Breakpoint], width: f64) -> Option<usize> {
    sorted.iter().rposition(|b| b.min_width <= width)
}

/// The text colour of every element, by path, inherited as CSS inherits `color`. Font sizes are
/// inherited by the preview, which also lays the text out.
fn colours(site: &Site, mode: Mode, list: &[Element], path: &mut Vec<usize>, from: Color32, out: &mut HashMap<Vec<usize>, Color32>) {
    for (index, element) in list.iter().enumerate() {
        path.push(index);
        let color = resolve(site, element.style.color.as_ref(), mode).unwrap_or(from);
        out.insert(path.clone(), color);
        colours(site, mode, &element.children, path, color, out);
        path.pop();
    }
}

/// Lays out `site`'s page `index` as the version `version` shows it (WC-34b): the version's own plain site is laid out, and each box's path
/// is put back as a path in `site`, which holds every version's elements, so that selecting and editing work as they do for every element.
/// `None`, or a version the site no longer has, lays out every version's elements together.
pub(crate) fn lay_out(ctx: &Context, site: &Site, index: usize, width: f64, mode: Mode, version: Option<&str>) -> Result<Page, String> {
    let Some((id, plain)) = version.and_then(|id| site.version(id).map(|plain| (id, plain))) else {
        return lay_out_all(ctx, site, index, width, mode);
    };
    let mut page = lay_out_all(ctx, &plain, index, width, mode)?;
    let slug = site.pages.get(index).map(|p| p.slug.as_str()).unwrap_or_default();
    for item in &mut page.items {
        item.placed.path = site.path_in_all(id, slug, &item.placed.path);
    }
    Ok(page)
}

fn lay_out_all(ctx: &Context, site: &Site, index: usize, width: f64, mode: Mode) -> Result<Page, String> {
    let Some(page) = site.pages.get(index) else { return Err(tr("the page is gone").to_owned()) };
    let sampled = sample::sampled(site, page);
    let body = sampled.as_ref().map_or(&page.body, |s| &s.body);
    let placed = layout_body(body, &page.slug, &site.breakpoints, &Words::of_page(&site.theme), width, &EguiMeasure::new(ctx.clone()))
        .map_err(|why| why.to_string())?;
    let mut inherited = HashMap::new();
    let text = resolve(site, Some(&site.theme.text), mode).unwrap_or(Color32::BLACK);
    let page_colour = resolve(site, Some(&site.theme.page), mode).unwrap_or(Color32::WHITE);
    colours(site, mode, body, &mut Vec::new(), text, &mut inherited);

    let mut height: f64 = 0.0;
    let mut items = Vec::with_capacity(placed.len());
    for mut placed in placed {
        let (Some(element), Some(from)) = (element_at(body, &placed.path), inherited.get(&placed.path)) else { continue };
        height = height.max(placed.y + placed.h);
        let mut again = false;
        if let Some((path, another)) = sampled.as_ref().and_then(|s| s.original(&placed.path)) {
            (placed.path, again) = (path, another);
        }
        // What it is called is the document's word for it: an example of a month is drawn as boxes.
        let own = element_at(&page.body, &placed.path).unwrap_or(element);
        let kind = tags::kind_name(&own.tag).unwrap_or("");
        let content = match &element.tag {
            Tag::Island { syntax, .. } => Content::Code(tags::syntax_label(*syntax)),
            Tag::Img { alt, .. } => Content::Image(match alt {
                Alt::Text(text) => Some(text.clone()),
                Alt::Decorative => None,
            }),
            Tag::Input { kind: InputKind::Hidden, .. } => Content::Nothing,
            Tag::Input { kind: InputKind::Checkbox, .. } => Content::Mark { round: false },
            Tag::Input { kind: InputKind::Radio, .. } => Content::Mark { round: true },
            // A browser writes its own words on the button that chooses a file.
            Tag::Input { kind: InputKind::Picture, .. } => {
                Content::Button { words: Some(tr("Choose a picture").to_owned()), ink: Color32::BLACK, bare: false }
            }
            Tag::Input { placeholder, value, .. } => field_content(value.as_ref(), placeholder.as_ref(), false),
            Tag::Textarea { placeholder, value, .. } => field_content(value.as_ref(), placeholder.as_ref(), true),
            Tag::Select { rows, .. } => {
                let first = element.children.iter().find(|c| matches!(c.tag, Tag::SelectOption { .. })).and_then(|c| c.text.clone());
                Content::Choice(first.or_else(|| rows.as_ref().map(|r| r.label.clone())))
            }
            // A browser gives a button a grey face and black words unless the designer gave it their own; it doesn't take the words' colour around it.
            Tag::Submit | Tag::Button | Tag::SignOut => Content::Button {
                words: element.text.clone().filter(|t| !t.trim().is_empty()),
                ink: resolve(site, element.style.color.as_ref(), mode).unwrap_or(Color32::BLACK),
                bare: element.style.background.is_some(),
            },
            Tag::Carousel => Content::Carousel { slides: element.children.len() },
            Tag::Media { kind, .. } => {
                Content::Player { video: *kind == webcraft_model::MediaKind::Video, title: element.text.clone().filter(|t| !t.trim().is_empty()) }
            }
            Tag::Markdown { .. } => Content::Markdown {
                blocks: webcraft_preview::markdown::blocks(element.text.as_deref().unwrap_or_default()),
                gap: webcraft_preview::markdown::gap_at(element, &site.breakpoints, width),
            },
            _ => element.text.clone().filter(|t| !t.trim().is_empty()).map_or(Content::Nothing, Content::Text),
        };
        items.push(Item {
            placed,
            kind,
            name: crate::layers::called(element).to_owned(),
            node: node_of(own, kind).filter(|_| !again),
            again,
            example: !again
                && matches!(own.tag, Tag::Hole { .. } | Tag::Total { .. } | Tag::Repeat { .. } | Tag::MonthGrid { .. } | Tag::Served { .. }),
            free: element.layout == Layout::Free,
            drawn: element.drawn.clone(),
            color: *from,
            background: resolve(site, element.style.background.as_ref(), mode),
            content,
        });
    }
    Ok(Page { items, height, page: page_colour })
}

/// The role, level and label of an element's node. The label is its text, else its alt text, else
/// its name, else what kind of element it is (a link or button must have some name).
fn node_of(element: &Element, kind: &'static str) -> Option<Node> {
    let alt = match &element.tag {
        Tag::Img { alt: Alt::Decorative, .. } => return None,
        Tag::Img { alt: Alt::Text(text), .. } => Some(text.as_str()),
        _ => None,
    };
    let text = element.text.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let alt = alt.map(str::trim).filter(|t| !t.is_empty());
    let name = Some(element.name.trim()).filter(|t| !t.is_empty());
    let label = match &element.tag {
        // Starts with what the code is called, then the layer name; never the source.
        Tag::Island { syntax, .. } => match name {
            Some(name) => format!("{}: {name}", tags::syntax_label(*syntax)),
            None => tags::syntax_label(*syntax).to_owned(),
        },
        // The words the page shows, not the Markdown marks around them.
        Tag::Markdown { .. } => {
            let words: Vec<String> =
                webcraft_preview::markdown::blocks(text.unwrap_or_default()).iter().map(|b| b.text()).filter(|t| !t.trim().is_empty()).collect();
            if words.is_empty() { name.unwrap_or(kind).to_owned() } else { words.join(" ") }
        }
        // An example is no value: what is said is what goes there.
        Tag::Hole { .. } | Tag::Total { .. } => Some(crate::layers::called(element)).filter(|n| !n.is_empty()).unwrap_or(kind).to_owned(),
        _ => text.or(alt).or(name).unwrap_or(kind).to_owned(),
    };
    let (role, level) = match &element.tag {
        Tag::Header => (Role::Banner, None),
        Tag::Nav => (Role::Navigation, None),
        Tag::Main => (Role::Main, None),
        Tag::Footer => (Role::ContentInfo, None),
        Tag::Aside => (Role::Complementary, None),
        Tag::Section if name.is_some() => (Role::Region, None),
        // Written as a `section` with its label (§36.3), so a region named by it.
        Tag::Carousel => (Role::Region, None),
        Tag::Article => (Role::Article, None),
        Tag::Heading(level) => (Role::Heading, Some(usize::from((*level).clamp(1, 6)))),
        Tag::P => (Role::Paragraph, None),
        Tag::Ul | Tag::Ol => (Role::List, None),
        Tag::Li => (Role::ListItem, None),
        Tag::A { .. } => (Role::Link, None),
        Tag::Button | Tag::Submit | Tag::SignOut => (Role::Button, None),
        Tag::Form { .. } => (Role::Form, None),
        Tag::Label { .. } => (Role::Label, None),
        Tag::Input { kind: webcraft_model::InputKind::Checkbox, .. } => (Role::CheckBox, None),
        Tag::Input { kind: webcraft_model::InputKind::Radio, .. } => (Role::RadioButton, None),
        Tag::Input { kind: webcraft_model::InputKind::Number, .. } => (Role::SpinButton, None),
        Tag::Input { kind: webcraft_model::InputKind::Picture, .. } => (Role::Button, None),
        Tag::Input { kind: webcraft_model::InputKind::Hidden, .. } => return None,
        Tag::Input { .. } => (Role::TextInput, None),
        Tag::Textarea { .. } => (Role::MultilineTextInput, None),
        Tag::Select { .. } => (Role::ComboBox, None),
        Tag::SelectOption { .. } => (Role::ListBoxOption, None),
        Tag::Img { .. } => (Role::Image, None),
        Tag::Media { kind: webcraft_model::MediaKind::Video, .. } => (Role::Video, None),
        Tag::Media { kind: webcraft_model::MediaKind::Audio, .. } => (Role::Audio, None),
        Tag::Figure => (Role::Figure, None),
        Tag::Blockquote => (Role::Blockquote, None),
        Tag::Table => (Role::Table, None),
        Tag::Tr => (Role::Row, None),
        Tag::Th { scope: Scope::Col } => (Role::ColumnHeader, None),
        Tag::Th { scope: Scope::Row } => (Role::RowHeader, None),
        Tag::Td => (Role::Cell, None),
        _ => (Role::GenericContainer, None),
    };
    Some(Node { role, level, label })
}

/// What the status line says about a selected element: its role and name, `heading level 1, Title`.
pub(crate) fn describe(element: &Element) -> String {
    let role = match &element.tag {
        Tag::Heading(level) => format!("{} {}", tr("heading level"), (*level).clamp(1, 6)),
        tag => tags::kind_name(tag).map_or_else(String::new, str::to_lowercase),
    };
    let alt = match &element.tag {
        Tag::Img { alt: Alt::Text(text), .. } => Some(text.trim()).filter(|t| !t.is_empty()),
        _ => None,
    };
    let name = Some(element.name.trim()).filter(|t| !t.is_empty());
    let text = element.text.as_deref().map(str::trim).filter(|t| !t.is_empty());
    match alt.map(str::to_owned).or_else(|| name.map(str::to_owned)).or_else(|| text.map(excerpt)) {
        Some(name) => format!("{role}, {name}"),
        None => role,
    }
}

/// The element after (`forward`) or before the selected one in document order, wrapping. With
/// nothing selected, the first or the last.
fn step(items: &[Item], selected: Option<&ElementPath>, forward: bool) -> Option<ElementPath> {
    // Another row of examples is the first one again, and stepping into it would never come out.
    let items: Vec<&Item> = items.iter().filter(|i| !i.again).collect();
    let count = items.len();
    if count == 0 {
        return None;
    }
    let at = selected.and_then(|path| items.iter().position(|i| i.placed.path == *path));
    let next = match (at, forward) {
        (Some(i), true) => (i + 1) % count,
        (Some(i), false) => (i + count - 1) % count,
        (None, true) => 0,
        (None, false) => count - 1,
    };
    items.get(next).map(|i| i.placed.path.clone())
}

// -------------------------------------------------------------------------------------------
// The area

impl App {
    /// The mode the canvas draws the page in: the one chosen with the Light and Dark buttons when
    /// the site has dark mode, else light.
    pub fn canvas_mode(&self) -> Mode {
        if self.doc.site().has_dark_mode() { self.canvas.mode } else { Mode::Light }
    }

    /// What the canvas last drew, in colours: the page and each box's paints, resolved in the mode
    /// shown. `None` before the first frame, or when the page couldn't be laid out.
    pub fn canvas_colours(&self) -> Option<CanvasColours> {
        let page = self.canvas.laid.as_ref().and_then(|l| l.shown.as_ref().ok())?;
        let elements = page.items.iter().map(|i| (i.placed.path.clone(), i.background.map(colour_of), colour_of(i.color))).collect();
        Some(CanvasColours { mode: self.canvas_mode(), page: colour_of(page.page), elements })
    }

    /// Sets the width the canvas starts at, from the command line. A width that isn't a number
    /// from 240 to 2560 is ignored, with the reason in the status line.
    pub fn set_canvas_width(&mut self, text: &str) {
        match text.trim().parse::<f64>() {
            Ok(width) if width.is_finite() && (MIN_WIDTH..=MAX_WIDTH).contains(&width) => self.canvas.set_width(width),
            _ => {
                self.status = format!("{} {}: {}", tr("Couldn't use the width"), text, tr("it must be a number from 240 to 2560."));
            }
        }
    }

    /// Lays the open page out again when the document, its revision, the page or the width changed.
    fn refresh_canvas(&mut self, ctx: &Context) {
        let mode = self.canvas_mode();
        let key: Key4 = (self.generation, self.doc.revision(), self.doc.page(), self.canvas.width as i64, mode == Mode::Dark);
        if self.canvas.laid.as_ref().is_some_and(|l| l.key == key) {
            return;
        }
        let shown = lay_out(ctx, self.doc.site(), key.2, self.canvas.width, mode, self.canvas.version.as_deref());
        self.canvas.laid = Some(Laid { key, shown });
    }

    /// The Canvas area's contents.
    pub(crate) fn canvas(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut breakpoints = self.doc.site().breakpoints.clone();
        breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
        let room = ui.available_width();

        let mut acts = Vec::new();
        if self.narrow && self.canvas.editing.is_some() {
            self.finish_row(ui);
        } else if self.narrow {
            // One row that scrolls to the side, not two or three, so that the page gets the height.
            ScrollArea::horizontal().id_salt("webcraft-canvas-toolbar").show(ui, |ui| {
                ui.horizontal(|ui| {
                    self.toolbar(ui, &breakpoints, room, &mut acts);
                    approximate(ui);
                });
            });
        } else {
            self.toolbar(ui, &breakpoints, room, &mut acts);
            approximate(ui);
        }
        // An empty page says what to do first, with the key the keymap gives for it.
        if self.doc.open_page().is_some_and(|page| page.body.iter().all(|e| e.tag == Tag::Main && e.children.is_empty() && e.text.is_none())) {
            ui.label(crate::tips::with_shortcut(&ctx, tr("This page is empty: add the first element with Insert…"), crate::commands::INSERT_SEARCH));
        }
        self.run_acts(&ctx, std::mem::take(&mut acts));
        self.refresh_canvas(&ctx);
        self.refresh_text_edit(&ctx);
        self.refresh_sizing(&ctx);

        let fit = self.fit(ui, room);
        let busy = self.dialog_open() || craft_ui::menu::bar::is_open(&ctx) || craft_ui::menu::bar::is_focused(&ctx);
        self.zoom_by_fingers(ui, fit, busy);
        self.scroll_at_the_edge(ui);
        let scale = self.scale(ui, room);
        let laid = self.canvas.laid.take();
        // Behind the Lay out dialog the canvas shows the page as Accept would leave it.
        let preview = self.canvas.preview.take();
        let edit_laid = self.canvas.edit_laid.take();
        let size_laid = self.canvas.size_laid.take();
        let selection = self.doc.selection().cloned();
        self.canvas.locks = if self.simple && self.doc.site().handover {
            self.doc.open_page().map(|p| locked_paths(&p.body)).unwrap_or_default()
        } else {
            std::collections::HashSet::new()
        };
        let (mut page, mut corner) = (None, Pos2::ZERO);
        // A page that fits has nothing at its sides.
        let mut area = ScrollArea::new([self.canvas.zoom.is_some(), true]).animated(!self.still).auto_shrink([false, false]);
        if let Some(offset) = self.canvas.scroll_to.take() {
            area = area.scroll_offset(offset);
        }
        let scrolled = area.show(ui, |ui| {
            let shown = preview.as_ref().map(|p| &p.laid).or(edit_laid.as_ref()).or(size_laid.as_ref()).or(laid.as_ref());
            let groups = preview.as_ref().map_or(&[][..], |p| p.groups.as_slice());
            corner = ui.max_rect().min;
            page = self.surface(ui, shown, groups, &breakpoints, scale, selection.as_ref(), busy, &mut acts);
            crate::narrow::keep_field_in_view(ui);
        });
        self.canvas.scroll = Some(scrolled.id.with("area"));
        self.canvas.view = page.map(|page| zoom::View { shown: scrolled.inner_rect, page, corner, scale });
        self.finish_unseen(&mut acts);
        self.canvas.laid = laid;
        self.canvas.preview = preview;
        self.canvas.edit_laid = edit_laid.filter(|_| self.canvas.editing.is_some());
        self.canvas.size_laid = size_laid.filter(|_| self.canvas.sizing.is_some());
        self.run_acts(&ctx, acts);
    }

    /// The boxes of the open page as the preview places them now, in document order.
    pub(crate) fn placed_boxes(&mut self, ctx: &Context) -> Option<Vec<Placed>> {
        self.refresh_canvas(ctx);
        match self.canvas.laid.as_ref().map(|l| &l.shown) {
            Some(Ok(page)) => Some(page.items.iter().filter(|i| !i.again).map(|i| i.placed.clone()).collect()),
            _ => None,
        }
    }

    /// Shows `site`'s open page behind the Lay out dialog, with the groups at `groups` outlined.
    /// The page is laid out like any other, by the preview; nothing here lays anything out.
    pub(crate) fn show_preview(&mut self, ctx: &Context, site: &Site, page: usize, groups: Vec<(Vec<usize>, String)>) {
        let mode = self.canvas_mode();
        let key: Key4 = (self.generation, 0, page, self.canvas.width as i64, mode == Mode::Dark);
        let shown = lay_out(ctx, site, page, self.canvas.width, mode, self.canvas.version.as_deref());
        self.canvas.preview = Some(Preview { laid: Laid { key, shown }, groups });
    }

    /// Goes back to showing the page itself.
    pub(crate) fn clear_preview(&mut self) {
        self.canvas.preview = None;
    }

    /// The scale the page is drawn at: 1, or less when the area is narrower than the page.
    fn fit(&self, ui: &Ui, room: f32) -> f32 {
        let room = (room - HANDLE - ui.spacing().scroll.allocated_width()).max(50.0);
        (room / self.canvas.width as f32).min(1.0)
    }

    fn run_acts(&mut self, ctx: &Context, acts: Vec<Act>) {
        for act in acts {
            match act {
                Act::Select(path) => {
                    if let Err(why) = self.doc.select(path) {
                        self.status = format!("{} {why}", tr("Couldn't select that:"));
                    }
                }
                Act::Width(width) => {
                    self.canvas.set_width(width);
                    ctx.request_repaint();
                }
                Act::Properties => {
                    self.pending_focus = Some(crate::Region::Properties);
                    self.focus = Some(crate::Region::Properties);
                }
                Act::Drawn { path, rect, group, keyed } => self.move_box(path, rect, group, keyed),
                Act::Draw { parent, rect } => self.change(Command::Draw { parent, rect }, tr("Drew a box.")),
                Act::Edit(path) => self.begin_text_edit(path),
                Act::Shift(path, how) => self.shift(path, how),
                Act::Move { path, parent, index } => self.change(Command::Move { path, parent, index }, tr("Moved.")),
                Act::Size { command, said } => self.change(*command, &said),
                Act::Text { path, text } => self.change(Command::SetText { path, text, group: None }, tr("Changed the text.")),
            }
        }
    }

    /// The width field, a button per breakpoint and the scale.
    fn toolbar(&mut self, ui: &mut Ui, breakpoints: &[Breakpoint], room: f32, acts: &mut Vec<Act>) {
        let narrow = self.narrow;
        let row = |ui: &mut Ui| {
            if narrow {
                // First, because on a phone the page is smaller than it is.
                let fit = self.fit(ui, room);
                let percent = (self.canvas.zoom.unwrap_or(fit) * 100.0).round();
                ui.label(format!("{} {}", percent, tr("%")));
                self.zoom_buttons(ui, fit);
            }
            let mut width = self.canvas.width;
            let label = ui.label(tr("Width"));
            let field = DragValue::new(&mut width).range(MIN_WIDTH..=MAX_WIDTH).speed(1.0).fixed_decimals(0).update_while_editing(false);
            if ui.add(field).labelled_by(label.id).tip(tr("The width of the page on screen, in pixels, to see how it looks at that size.")).changed()
            {
                acts.push(Act::Width(width));
                width = width.round().clamp(MIN_WIDTH, MAX_WIDTH);
            }
            ui.label(tr("px"));
            if ui.button(tr("Smallest")).tip(tr("Shows the page at the narrowest width.")).clicked() {
                acts.push(Act::Width(MIN_WIDTH));
                width = MIN_WIDTH;
            }
            for breakpoint in breakpoints {
                let text = format!("{} {} ({})", number_text(breakpoint.min_width), tr("px"), breakpoint.id);
                if ui.button(text).tip(tr("Shows the page at the width where this breakpoint starts.")).clicked() {
                    acts.push(Act::Width(breakpoint.min_width));
                    width = breakpoint.min_width.round().clamp(MIN_WIDTH, MAX_WIDTH);
                }
            }
            let room = (room - HANDLE - ui.spacing().scroll.allocated_width()).max(50.0);
            let fit = (room / width as f32).min(1.0);
            if !narrow {
                let percent = (self.canvas.zoom.unwrap_or(fit) * 100.0).round();
                ui.label(format!("{} {}", percent, tr("%")));
                self.zoom_buttons(ui, fit);
            }
            // Which version of the site to show, only for a site with mirrors (WC-34b).
            let versions = crate::properties::versions(self.doc.site());
            if !versions.is_empty() {
                let mut entries = vec![tr("Everything").to_owned()];
                entries.extend(versions.iter().map(|(_, label)| label.clone()));
                let before = self.canvas.version.as_ref().and_then(|v| versions.iter().position(|(id, _)| id == v)).map_or(0, |at| at + 1);
                let list = crate::pick::entries(&entries);
                let (response, picked) = crate::pick::Pick::new("webcraft-version", tr("Version"), &list, before).show(ui);
                let _ = response.tip(tr("Shows every version's elements together, or the page as one version of the site shows it."));
                if let Some(selected) = picked {
                    self.canvas.version = selected.checked_sub(1).and_then(|at| versions.get(at)).map(|(id, _)| id.clone());
                    self.canvas.laid = None;
                    self.code.forget();
                    self.status = match selected.checked_sub(1).and_then(|at| entries.get(at + 1)) {
                        Some(label) => format!("{} {}", tr("Showing the page as this version shows it:"), label),
                        None => tr("Showing every version's elements together.").to_owned(),
                    };
                }
            }
            // Light and Dark, only for a site that has dark mode.
            if self.doc.site().has_dark_mode() {
                let mode = self.canvas.mode;
                if ui.selectable_label(mode == Mode::Light, tr("Light")).tip(tr("Shows the page with its light colours.")).clicked()
                    && mode != Mode::Light
                {
                    self.canvas.mode = Mode::Light;
                    self.status = tr("Showing the page in light mode.").to_owned();
                }
                if ui.selectable_label(mode == Mode::Dark, tr("Dark")).tip(tr("Shows the page with its dark colours.")).clicked()
                    && mode != Mode::Dark
                {
                    self.canvas.mode = Mode::Dark;
                    self.status = tr("Showing the page in dark mode.").to_owned();
                }
            }
        };
        if narrow {
            ui.horizontal(row);
        } else {
            ui.horizontal_wrapped(row);
        }
    }

    /// The ruler, the page and its handle, inside the scroll area. `groups` are the paths (and
    /// names) of the groups a proposal would make, outlined when the page is the preview of one.
    #[allow(clippy::too_many_arguments)]
    fn surface(
        &mut self,
        ui: &mut Ui,
        laid: Option<&Laid>,
        groups: &[(Vec<usize>, String)],
        breakpoints: &[Breakpoint],
        scale: f32,
        selection: Option<&ElementPath>,
        busy: bool,
        acts: &mut Vec<Act>,
    ) -> Option<Rect> {
        let laid = laid?;
        let page = match &laid.shown {
            Ok(page) => page,
            Err(why) => {
                ui.label(format!("{} {}", tr("The page can't be shown:"), why));
                return None;
            }
        };
        let ctx = ui.ctx().clone();
        let width = self.canvas.width;
        self.ruler(ui, breakpoints, scale);

        let page_w = width as f32 * scale;
        let page_h = (page.height.max(EMPTY_PAGE) as f32 * scale).max(1.0);
        let (area, _) = ui.allocate_exact_size(vec2(page_w + HANDLE, page_h), Sense::hover());
        let page_rect = Rect::from_min_size(area.min, vec2(page_w, page_h));
        let at = |x: f64, y: f64| page_rect.min + vec2(x as f32 * scale, y as f32 * scale);
        let rect_of = |p: &Placed| Rect::from_min_max(at(p.x, p.y), at(p.x + p.w, p.y + p.h));

        // The page: one surface the keyboard can be on, a group for assistive technology.
        let page_id = ui.scope_id().with("webcraft-canvas-page");
        let surface = ui.interact(page_rect, page_id, Sense::click_and_drag());
        let label = format!("{} {} {}", tr("Page at"), width, tr("px"));
        ctx.accesskit_node_builder(page_id, |node| {
            node.set_role(Role::Group);
            node.set_label(label);
            node.set_bounds(bounds(page_rect));
        });

        // The selected box, when it is a drawn child: what the keys and the pointer move.
        let drawn_box = if busy { None } else { self.selected_drawn() };

        // Keys, while the keyboard is on the page.
        let focused = surface.has_focus() && !busy;
        if focused {
            let arrows = drawn_box.is_some() || self.sizing_by_keys();
            let filter = EventFilter { tab: true, horizontal_arrows: arrows, vertical_arrows: arrows, ..EventFilter::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(page_id, filter));
            let back = ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab));
            let forward = !back && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab));
            if back || forward {
                acts.push(Act::Select(step(&page.items, selection, forward)));
            }
            // H goes to a size or spacing handle of a flow element, and the arrows and Enter then work it (WC-23c); Alt and the arrows are the move's.
            if drawn_box.is_none() && self.canvas.editing.is_none() {
                self.size_keys(ui, page, acts);
            }
            // Enter edits the text of an element that has some, on the page; else it goes to Properties.
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                match selection {
                    Some(path) if self.editable_text(path) => acts.push(Act::Edit(path.clone())),
                    _ => acts.push(Act::Properties),
                }
            }
            // Alt and the arrows move a flow element, as in the layer tree; on a drawn box they resize it.
            if drawn_box.is_none()
                && self.canvas.editing.is_none()
                && let Some(path) = self.flow_selected()
            {
                for (key, how) in
                    [(Key::ArrowUp, Shift::Up), (Key::ArrowDown, Shift::Down), (Key::ArrowLeft, Shift::Out), (Key::ArrowRight, Shift::In)]
                {
                    while ui.input_mut(|i| i.consume_key(Modifiers::ALT, key)) {
                        // A handover lock is said before the move is tried, so the status line has the reason at once.
                        if let Some(reason) = moving::locked_move_reason(&self.doc, &path) {
                            self.status = reason;
                        } else {
                            acts.push(Act::Shift(path.clone(), how));
                        }
                    }
                }
            }
            if let Some((path, rect)) = &drawn_box
                && let Some(next) = ui.input_mut(|i| drawing::keys(i, rect))
            {
                let group = self.key_group(path);
                acts.push(Act::Drawn { path: path.clone(), rect: next, group, keyed: true });
            }
        }

        // The pointer.
        let hover = ui.input(|i| i.pointer.hover_pos()).filter(|p| page_rect.contains(*p) && ui.rect_contains_pointer(page_rect));
        let deepest = |pos: Pos2| page.items.iter().rposition(|item| rect_of(&item.placed).contains(pos));
        let hovered = hover.and_then(deepest);
        // A click or a drag on the page puts the keyboard on it, so the arrows that follow move
        // the box just pressed rather than whatever had the keyboard before.
        let corner = drawn_box.as_ref().and_then(|(path, _)| page.items.iter().find(|i| i.placed.path == *path)).map(|i| rect_of(&i.placed));
        let began = !busy && self.drag_began(ui, &surface, corner.map(|rect| corner_area(rect, by_finger(ui))));
        if began || (surface.clicked() && !busy) {
            surface.request_focus();
        }
        let mut tapped = None;
        if surface.clicked()
            && self.canvas.pinch.is_none()
            && let Some(pos) = surface.interact_pointer_pos()
        {
            let under = deepest(pos).and_then(|i| page.items.get(i)).map(|i| i.placed.path.clone());
            // It shows where it was tapped. A page that moves would put something else under a second tap.
            tapped = by_finger(ui).then(|| under.clone());
            acts.push(Act::Select(under));
        }
        if surface.double_clicked()
            && !busy
            && self.canvas.pinch.is_none()
            && let Some(path) = surface.interact_pointer_pos().and_then(deepest).and_then(|i| page.items.get(i)).map(|i| i.placed.path.clone())
            && self.editable_text(&path)
        {
            acts.push(Act::Edit(path));
        }
        let mut rubber = None;
        // The page scrolls under a drag too: what the drag remembers of the screen goes with it.
        if let Some(by) = self.canvas.view.map(|view| page_rect.min - view.page.min) {
            if let Some(gesture) = self.canvas.gesture.as_mut() {
                gesture.origin += by;
                gesture.area += by;
            }
            if let Some(moving) = self.canvas.moving.as_mut() {
                moving.scrolled(by);
            }
        }
        if !busy {
            if began && let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
                self.canvas.gesture = self.start_gesture(origin, page, &rect_of, drawn_box.as_ref());
            }
            if let Some(gesture) = self.canvas.gesture.clone() {
                let now = ui.input(|i| i.pointer.interact_pos()).unwrap_or(gesture.origin);
                let wanted = gesture.rect_at(now, scale);
                if surface.dragged() {
                    match gesture.tool {
                        Tool::Draw => {
                            rubber = Some(Rect::from_min_size(
                                gesture.area + vec2(wanted.x as f32 * scale, wanted.y as f32 * scale),
                                vec2(wanted.w as f32 * scale, wanted.h as f32 * scale),
                            ))
                        }
                        Tool::Move | Tool::Resize => {
                            if drawn_box.as_ref().is_some_and(|(_, current)| *current != wanted) {
                                acts.push(Act::Drawn { path: gesture.path.clone(), rect: wanted.clone(), group: gesture.group, keyed: false });
                            }
                        }
                    }
                }
                if surface.drag_stopped() {
                    self.canvas.gesture = None;
                    if gesture.tool == Tool::Draw {
                        if gesture.is_click(now, scale) {
                            // A short drag is a click: it selects, as a click does.
                            acts.push(Act::Select(deepest(gesture.origin).and_then(|i| page.items.get(i)).map(|i| i.placed.path.clone())));
                        } else {
                            acts.push(Act::Draw { parent: gesture.path.clone(), rect: wanted });
                        }
                    }
                }
            }
            self.flow_drag(ui, page, &surface, began, page_rect, scale, acts);
            if began && self.canvas.gesture.is_none() && self.canvas.moving.is_none() {
                self.scroll_by_finger(ui);
            }
        } else {
            self.canvas.gesture = None;
            self.canvas.moving = None;
        }

        // Boxes and text.
        let painter = ui.painter_at(page_rect);
        painter.rect_filled(page_rect, 0.0, page.page);
        let visible = ui.clip_rect();
        let edited = self.canvas.editing.as_ref().map(|e| e.path.clone());
        for item in &page.items {
            let rect = rect_of(&item.placed);
            if !rect.intersects(visible) {
                continue;
            }
            if let Some(background) = item.background {
                painter.rect_filled(rect, 0.0, background);
            }
            // The text being edited is the editor's to draw.
            if edited.as_ref() != Some(&item.placed.path) {
                draw_content(&painter, item, rect, scale, item.background.unwrap_or(page.page));
            }
        }

        // Outlines and the label above the selection.
        let accent = accent(ui);
        // A drawing is dashed and says so; so is each group a proposal would make, with its name.
        for item in &page.items {
            // A drawn box gets a faint dashed edge, so an empty one can be seen on a white page.
            if item.drawn.is_some() || item.example {
                dashed(&painter, rect_of(&item.placed), DRAWN_EDGE);
            }
            let name = groups.iter().find(|(path, _)| *path == item.placed.path).map(|(_, name)| name.as_str());
            let label = if item.free { Some(tr("Not laid out yet")) } else { name };
            if let Some(label) = label {
                let rect = rect_of(&item.placed);
                dashed(&painter, rect, accent);
                tag_chip(ui, &painter, rect.min, label, accent);
            }
        }
        // A locked part shows a small padlock, in simple mode.
        for item in &page.items {
            if self.canvas.locks.contains(&item.placed.path) {
                let rect = rect_of(&item.placed);
                if rect.is_positive() {
                    padlock(&painter, rect);
                }
            }
        }
        if let Some(item) = hovered.and_then(|i| page.items.get(i))
            && selection != Some(&item.placed.path)
        {
            painter.rect_stroke(rect_of(&item.placed), 0.0, Stroke::new(1.0, accent), StrokeKind::Inside);
        }
        let selected = selection.and_then(|path| page.items.iter().find(|i| i.placed.path == *path));
        if let Some(item) = selected {
            let rect = rect_of(&item.placed);
            painter.rect_stroke(rect, 0.0, Stroke::new(2.0, accent), StrokeKind::Inside);
            if item.drawn.is_some() && !busy {
                painter.rect_filled(drawing::handle_rect(rect), 0.0, accent);
            }
            self.selection_label(ui, &painter, page_rect, rect, item, accent);
            if self.canvas.revealed.as_ref() != selection {
                ui.scroll_to_rect(rect, None);
            }
        }
        self.paint_move(ui, &painter, page_rect, scale);
        self.size_handles(ui, page, page_rect, scale, busy, focused, acts);
        if let Some(rubber) = rubber {
            painter.rect_stroke(rubber, 0.0, Stroke::new(1.5, accent), StrokeKind::Inside);
        }
        self.canvas.revealed = tapped.unwrap_or_else(|| selection.cloned());
        if focused {
            painter.rect_stroke(page_rect.expand(3.0), 0.0, Stroke::new(2.0, accent), StrokeKind::Outside);
        }

        // The nodes for assistive technology.
        self.publish(ui, page, page_id, selection, &rect_of, acts);

        // The text editor, over the page, with the nodes under it.
        self.text_editor(ui, page, page_id, &surface, scale, page_rect.min, acts);

        // The handle.
        // For a finger it is wider to the outside only: it is as high as the page, and a finger beside it on the page scrolls.
        let wide = if by_finger(ui) { (ui.clip_rect().right() - page_rect.right()).clamp(HANDLE, crate::narrow::TARGET) } else { HANDLE };
        let handle = Rect::from_min_size(Pos2::new(page_rect.right(), page_rect.top()), vec2(wide, page_h.max(40.0)));
        self.handle(ui, handle, scale, busy, acts);
        Some(page_rect)
    }

    /// Whether a drag on the page that edits it begins now. A mouse's begins when it moves. A finger's begins after a long touch, because a finger
    /// that moves at once scrolls the page, as it does everywhere else on a touch screen (`docs/editor.md` §13.3). On `corner`, the handle of a
    /// drawn box, it begins at once, as on the other handles.
    fn drag_began(&mut self, ui: &Ui, surface: &egui::Response, corner: Option<Rect>) -> bool {
        let (touches, fingers, down, origin) =
            ui.input(|i| (i.any_touches(), i.multi_touch().map_or(1, |m| m.num_touches), i.pointer.any_down(), i.pointer.press_origin()));
        self.canvas.finger = touches || (self.canvas.finger && down);
        if !self.canvas.finger {
            return surface.drag_started();
        }
        if !touches {
            // The system took the touch away (a browser's `touchcancel`), and nothing says that the press ended: it does here, and edits nothing.
            self.canvas.moving = None;
            self.canvas.gesture = None;
            if surface.dragged() || surface.drag_started() {
                ui.ctx().stop_dragging();
            }
            return false;
        }
        if self.canvas.pinch.is_some() {
            // One of two fingers is still there. It neither scrolls nor moves an element: it is about to lift.
            return false;
        }
        if surface.long_touched() && fingers == 1 {
            // egui ends the press here, as a click with the other button: it goes on, as a drag of the page.
            ui.ctx().set_dragged_id(surface.id);
            return true;
        }
        if surface.drag_started() {
            if corner.zip(origin).is_some_and(|(corner, origin)| corner.contains(origin)) {
                return true;
            }
            self.scroll_by_finger(ui);
        }
        false
    }

    /// Gives the drag that is going on to the scroll area around the page.
    fn scroll_by_finger(&self, ui: &Ui) {
        if let Some(scroll) = self.canvas.scroll.filter(|_| ui.input(|i| i.any_touches())) {
            ui.ctx().set_dragged_id(scroll);
        }
    }

    /// Decides what a drag that starts at `origin` does: resizes the selected box from its handle,
    /// moves it from anywhere else in it, or draws a new box where no box is, inside a drawing that
    /// is selected or holds the selected box. Anything else is no gesture.
    fn start_gesture(
        &mut self,
        origin: Pos2,
        page: &Page,
        rect_of: &dyn Fn(&Placed) -> Rect,
        drawn_box: Option<&(ElementPath, Drawn)>,
    ) -> Option<Gesture> {
        if let Some((path, rect)) = drawn_box {
            let item = page.items.iter().find(|i| i.placed.path == *path)?;
            let on_screen = rect_of(&item.placed);
            let tool = if corner_area(on_screen, self.canvas.finger).contains(origin) {
                Some(Tool::Resize)
            } else if on_screen.contains(origin) {
                Some(Tool::Move)
            } else {
                None
            };
            if let Some(tool) = tool {
                self.props.new_group();
                return Some(Gesture {
                    tool,
                    path: path.clone(),
                    origin,
                    start: rect.clone(),
                    group: self.props.group,
                    area: on_screen.min,
                    free_w: 0.0,
                });
            }
        }
        let free = self.drawing_of()?;
        let item = page.items.iter().find(|i| i.placed.path == free)?;
        let on_screen = rect_of(&item.placed);
        // Only where no box is: the drawing itself is the deepest thing under the pointer.
        let top = page.items.iter().rposition(|i| rect_of(&i.placed).contains(origin))?;
        if page.items.get(top)?.placed.path != free {
            return None;
        }
        Some(Gesture {
            tool: Tool::Draw,
            path: free,
            origin,
            start: Drawn { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
            group: 0,
            area: on_screen.min,
            free_w: item.placed.w,
        })
    }

    fn selection_label(&self, ui: &Ui, painter: &egui::Painter, page: Rect, rect: Rect, item: &Item, accent: Color32) {
        let text = if item.name.is_empty() { item.kind.to_owned() } else { format!("{}: {}", item.kind, item.name) };
        let galley = ui.painter().layout_no_wrap(text, FontId::proportional(LABEL_PX), Color32::WHITE);
        let size = galley.size() + vec2(6.0, 2.0);
        // Above the top-left corner, or just inside it when that is above the page.
        let top = if rect.top() - size.y >= page.top() { rect.top() - size.y } else { rect.top() };
        let chip = Rect::from_min_size(Pos2::new(rect.left(), top), size);
        painter.rect_filled(chip, 2.0, accent);
        painter.galley(chip.min + vec2(3.0, 1.0), galley, Color32::WHITE);
    }

    /// The ruler above the page, with a mark and the id of each breakpoint at its width.
    fn ruler(&self, ui: &mut Ui, breakpoints: &[Breakpoint], scale: f32) {
        // Over all of the page, where that is wider than what shows of it.
        let page = if self.canvas.zoom.is_some() { self.canvas.width as f32 * scale + HANDLE } else { 0.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(page), RULER), Sense::hover());
        let painter = ui.painter_at(rect);
        let ink = ui.visuals().weak_text_color();
        let font = FontId::proportional(LABEL_PX);
        painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, ink));
        for breakpoint in breakpoints {
            let x = rect.left() + breakpoint.min_width as f32 * scale;
            if x > rect.right() {
                continue;
            }
            painter.vline(x, rect.y_range(), Stroke::new(1.0, ink));
            painter.text(Pos2::new(x + 3.0, rect.top()), egui::Align2::LEFT_TOP, &breakpoint.id, font.clone(), ink);
        }
    }

    /// One node per element, each under the node of the element around it, the first level under
    /// the page. `Click` selects the element.
    #[allow(clippy::too_many_arguments)]
    fn publish(
        &mut self,
        ui: &mut Ui,
        page: &Page,
        page_id: Id,
        selection: Option<&ElementPath>,
        rect_of: &dyn Fn(&Placed) -> Rect,
        acts: &mut Vec<Act>,
    ) {
        let ctx = ui.ctx().clone();
        let id_of = |path: &[usize]| box_id(page_id, path);
        for item in &page.items {
            let Some(node) = &item.node else { continue };
            let path = item.placed.path.as_slice();
            let parent = path.split_last().map_or(page_id, |(_, parents)| if parents.is_empty() { page_id } else { id_of(parents) });
            let rect = rect_of(&item.placed);
            // An element with no size still gets a node a pointer can be aimed at.
            let reach = if rect.is_positive() { rect } else { Rect::from_center_size(rect.center(), vec2(1.0, 1.0)) };
            let id = id_of(path);
            let child = ui.new_child(UiBuilder::new().id_salt(("webcraft-canvas-node", path)).max_rect(reach).accessibility_parent(parent));
            child.interact(reach, id, Sense::hover());
            let selected = selection == Some(&item.placed.path);
            let description = match (&item.drawn, item.free) {
                (Some(drawn), _) => Some(format!("{} {}", tr("Drawn at"), drawing::rect_text(drawn))),
                (None, true) => Some(tr("Not laid out yet").to_owned()),
                (None, false) => item.example.then(|| tr("Shown with an example").to_owned()),
            };
            let description = if self.canvas.locks.contains(&item.placed.path) {
                Some(match description {
                    Some(d) => format!("{}. {d}", tr("Locked: part of the design")),
                    None => tr("Locked: part of the design").to_owned(),
                })
            } else {
                description
            };
            ctx.accesskit_node_builder(id, |n| {
                if let Some(description) = description {
                    n.set_description(description);
                }
                n.set_role(node.role);
                n.set_label(node.label.as_str());
                n.set_bounds(bounds(rect));
                n.set_selected(selected);
                n.add_action(Action::Click);
                if let Some(level) = node.level {
                    n.set_level(level);
                }
            });
            if !selected && ui.input(|i| i.has_accesskit_action_request(id, Action::Click)) {
                acts.push(Act::Select(Some(item.placed.path.clone())));
            }
        }
    }

    /// The handle on the page's right edge: drag it to resize, or use it as a slider with the
    /// keyboard and assistive technology.
    fn handle(&mut self, ui: &mut Ui, rect: Rect, scale: f32, busy: bool, acts: &mut Vec<Act>) {
        let id = ui.scope_id().with("webcraft-canvas-handle");
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let width = self.canvas.width;
        let mut next = width;

        if response.dragged() {
            let grown = self.canvas.drag.unwrap_or(width) + f64::from(response.drag_delta().x / scale.max(0.01));
            let grown = grown.clamp(MIN_WIDTH, MAX_WIDTH);
            self.canvas.drag = Some(grown);
            next = grown;
        } else {
            self.canvas.drag = None;
        }
        if response.has_focus() && !busy {
            ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, ..EventFilter::default() }));
            let keys = [(Key::ArrowRight, STEP), (Key::ArrowLeft, -STEP), (Key::PageUp, BIG_STEP), (Key::PageDown, -BIG_STEP)];
            for (key, by) in keys {
                while ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                    next = (next + by).clamp(MIN_WIDTH, MAX_WIDTH);
                }
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Home)) {
                next = MIN_WIDTH;
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::End)) {
                next = MAX_WIDTH;
            }
        }
        // Assistive technology: one step per request, or the value it names.
        let more = ui.input(|i| i.num_accesskit_action_requests(id, Action::Increment));
        let less = ui.input(|i| i.num_accesskit_action_requests(id, Action::Decrement));
        next = (next + STEP * (more as f64 - less as f64)).clamp(MIN_WIDTH, MAX_WIDTH);
        let named = ui.input(|i| {
            i.accesskit_action_requests(id, Action::SetValue)
                .filter_map(|request| match request.data {
                    Some(accesskit::ActionData::NumericValue(value)) => Some(value),
                    _ => None,
                })
                .last()
        });
        if let Some(value) = named.filter(|v| v.is_finite()) {
            next = value.clamp(MIN_WIDTH, MAX_WIDTH);
        }
        if next != width {
            acts.push(Act::Width(next));
        }

        let shown = next.round();
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_role(Role::Slider);
            node.set_label(tr("Page width"));
            node.set_numeric_value(shown);
            node.set_min_numeric_value(MIN_WIDTH);
            node.set_max_numeric_value(MAX_WIDTH);
            node.set_numeric_value_step(STEP);
            node.set_numeric_value_jump(BIG_STEP);
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
            node.add_action(Action::SetValue);
            node.set_bounds(bounds(rect));
        });
        response
            .clone()
            .tip(tr("Drag, or press the arrow keys, to change the width the page is shown at. Home and End go to the smallest and the largest."));
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        let colour = if response.has_focus() || response.dragged() { accent(ui) } else { ui.visuals().weak_text_color() };
        let bar = Rect::from_center_size(rect.center_top() + vec2(0.0, 20.0), vec2(4.0, 32.0));
        ui.painter().rect_filled(bar, 2.0, colour);
        if response.has_focus() {
            ui.painter().rect_stroke(rect, 2.0, Stroke::new(2.0, accent(ui)), StrokeKind::Inside);
        }
    }
}

/// Says once that the page here is not to the pixel what a browser shows.
fn approximate(ui: &mut Ui) {
    ui.label(RichText::new(tr("Preview: text widths are approximate.")).weak());
}

/// The colour of outlines drawn on the white page: the selection colour that stands out from
/// white in the current theme.
pub(crate) fn accent(ui: &Ui) -> Color32 {
    let selection = ui.visuals().selection;
    if ui.visuals().dark_mode { selection.bg_fill } else { selection.stroke.color }
}

/// The darker and the paler ink of a code island's edge and label.
const CODE_INK_DARK: Color32 = Color32::from_rgb(0x2a, 0x10, 0x60);
const CODE_INK_PALE: Color32 = Color32::from_rgb(0xef, 0xe6, 0xff);

/// The ink a code island is drawn in on `ground`: whichever of two violets contrasts more, which
/// is at least 3:1 on any ground, so the edge reads in both themes.
pub(crate) fn code_ink(ground: Color32) -> Color32 {
    let ground = colour_of(ground);
    let ratio = |ink: Color32| webcraft_model::contrast(colour_of(ink), ground);
    if ratio(CODE_INK_DARK) >= ratio(CODE_INK_PALE) { CODE_INK_DARK } else { CODE_INK_PALE }
}

/// A dashed outline.
fn dashed(painter: &egui::Painter, rect: Rect, colour: Color32) {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
    painter.extend(Shape::dashed_line(&corners, Stroke::new(1.5, colour), 6.0, 4.0));
}

/// A small label at `at`, just inside the top-left corner of a box.
fn tag_chip(ui: &Ui, painter: &egui::Painter, at: Pos2, text: &str, colour: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(LABEL_PX), Color32::WHITE);
    let size = galley.size() + vec2(6.0, 2.0);
    painter.rect_filled(Rect::from_min_size(at, size), 2.0, colour);
    painter.galley(at + vec2(3.0, 1.0), galley, Color32::WHITE);
}

/// The node of the element at `path` on the page whose node is `page_id`.
fn box_id(page_id: Id, path: &[usize]) -> Id {
    page_id.with(("webcraft-canvas-box", path))
}

fn bounds(rect: Rect) -> accesskit::Rect {
    accesskit::Rect { x0: rect.min.x.into(), y0: rect.min.y.into(), x1: rect.max.x.into(), y1: rect.max.y.into() }
}

/// Where the words of a field drawn in `rect` stand: inside the padding the export gives it, from the top or, for one line, in the middle.
fn in_a_field(rect: Rect, scale: f32, line: f32, lines: bool) -> Rect {
    let across = FIELD_PADDING as f32 * scale;
    let down = if lines { across } else { ((rect.height() - line) / 2.0).max(0.0) };
    rect.shrink2(vec2(across, down))
}

/// An element's text, or an image's grey box and alt text, in `rect` (already scaled).
fn draw_content(painter: &egui::Painter, item: &Item, rect: Rect, scale: f32, ground: Color32) {
    let size = (item.placed.words.size as f32 * scale).max(1.0);
    let line = size * item.placed.words.line as f32;
    match &item.content {
        Content::Nothing => {}
        Content::Code(label) => {
            // A tinted box with a solid double edge (a drawn box's edge is dashed), and what the
            // code is called. Nothing of its source reaches the canvas.
            let ink = code_ink(ground);
            painter.rect_filled(rect, 0.0, ink.gamma_multiply(0.08));
            painter.rect_stroke(rect, 0.0, Stroke::new(2.0, ink), StrokeKind::Inside);
            let inner = rect.shrink(4.0 * scale.max(0.5));
            if inner.is_positive() {
                painter.rect_stroke(inner, 0.0, Stroke::new(1.0, ink), StrokeKind::Inside);
            }
            let margin = 8.0 * scale.max(0.5);
            paint_text(
                painter,
                label,
                rect.min + vec2(margin, margin),
                (rect.width() - 2.0 * margin).max(0.0),
                size.max(8.0),
                line.max(10.0),
                ink,
                false,
            );
        }
        Content::Text(text) => paint_laid_out(painter, item, rect, scale, text, size, item.color),
        Content::Markdown { blocks, gap } => paint_markdown(painter, item, rect, scale, blocks, *gap),
        Content::Field { text, hint, lines } => {
            painter.rect_filled(rect, 2.0 * scale, CONTROL_FACE);
            painter.rect_stroke(rect, 2.0 * scale, Stroke::new(1.0, CONTROL_EDGE), StrokeKind::Inside);
            if let Some(text) = text {
                let inner = in_a_field(rect, scale, line, *lines);
                let colour = if *hint { HINT } else { Color32::BLACK };
                let painter = painter.with_clip_rect(inner.intersect(painter.clip_rect()));
                // One line runs on past the end of the field, where it is cut.
                let wrap = if *lines { inner.width().max(0.0) } else { f32::INFINITY };
                paint_text(&painter, text, inner.min, wrap, size, line, colour, false);
            }
        }
        Content::Mark { round } => {
            let stroke = Stroke::new(1.0, CONTROL_EDGE);
            if *round {
                let radius = rect.width().min(rect.height()) / 2.0;
                painter.circle(rect.center(), radius, CONTROL_FACE, stroke);
            } else {
                painter.rect_filled(rect, 2.0 * scale, CONTROL_FACE);
                painter.rect_stroke(rect, 2.0 * scale, stroke, StrokeKind::Inside);
            }
        }
        Content::Choice(first) => {
            painter.rect_filled(rect, 2.0 * scale, CONTROL_FACE);
            painter.rect_stroke(rect, 2.0 * scale, Stroke::new(1.0, CONTROL_EDGE), StrokeKind::Inside);
            // The arrow: a small triangle pointing down, at the right.
            let arrow = 4.0 * scale;
            let tip = Pos2::new(rect.max.x - 8.0 * scale, rect.center().y + arrow / 2.0);
            let points = vec![tip + vec2(-arrow, -arrow), tip + vec2(arrow, -arrow), tip];
            painter.add(Shape::convex_polygon(points, Color32::BLACK, Stroke::NONE));
            if let Some(first) = first {
                let mut inner = in_a_field(rect, scale, line, false);
                inner.max.x = tip.x - 2.0 * arrow;
                if inner.is_positive() {
                    paint_text(
                        &painter.with_clip_rect(inner.intersect(painter.clip_rect())),
                        first,
                        inner.min,
                        f32::INFINITY,
                        size,
                        line,
                        Color32::BLACK,
                        false,
                    );
                }
            }
        }
        Content::Button { words, ink, bare } => {
            if !bare {
                painter.rect_filled(rect, 2.0 * scale, BUTTON_FACE);
            }
            painter.rect_stroke(rect, 2.0 * scale, Stroke::new(1.0, CONTROL_EDGE), StrokeKind::Inside);
            if let Some(words) = words {
                paint_laid_out(painter, item, rect, scale, words, size, *ink);
            }
        }
        Content::Player { video, title } => paint_player(painter, rect, scale, *video, title.as_deref(), size, line),
        Content::Carousel { slides } => paint_carousel_bar(painter, item, rect, scale, *slides, size, line),
        Content::Image(alt) => {
            painter.rect_filled(rect, 0.0, Color32::from_gray(224));
            let (text, italics) = match alt {
                Some(alt) => (alt.as_str(), false),
                None => (tr("Decorative image"), true),
            };
            let margin = 4.0 * scale;
            paint_text(painter, text, rect.min + vec2(margin, margin), (rect.width() - 2.0 * margin).max(0.0), size, line, Color32::BLACK, italics);
        }
    }
}

/// What the player's frame is drawn in: near black for a video, the light grey of a browser's audio bar.
const VIDEO_FRAME: Color32 = Color32::from_gray(24);
const AUDIO_BAR: Color32 = Color32::from_gray(241);

/// Audio or a video in `rect`: the player at the top (a dark frame with a play sign, or a rounded bar with one), and the title under it,
/// where the export's caption is. The caption line is the preview's own height for it, so the drawing matches the laid-out box.
fn paint_player(painter: &egui::Painter, rect: Rect, scale: f32, video: bool, title: Option<&str>, size: f32, line: f32) {
    let caption = if title.is_some() { line.min(rect.height()) } else { 0.0 };
    let player = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.max.y - caption));
    let (face, sign, corner) = if video { (VIDEO_FRAME, Color32::WHITE, 0.0) } else { (AUDIO_BAR, Color32::from_gray(40), player.height() / 2.0) };
    painter.rect_filled(player, corner, face);
    // The play sign: a triangle pointing right, in the middle of a video and at the left of an audio bar.
    let arrow = (player.height().min(player.width()) * if video { 0.15 } else { 0.25 }).max(3.0 * scale);
    let centre = if video { player.center() } else { Pos2::new(player.min.x + player.height() / 2.0 + arrow, player.center().y) };
    let points = vec![centre + vec2(-arrow * 0.6, -arrow), centre + vec2(-arrow * 0.6, arrow), centre + vec2(arrow, 0.0)];
    painter.add(Shape::convex_polygon(points, sign, Stroke::NONE));
    if let Some(title) = title {
        let at = Pos2::new(rect.min.x, player.max.y);
        paint_text(&painter.with_clip_rect(rect.intersect(painter.clip_rect())), title, at, rect.width().max(0.0), size, line, Color32::BLACK, false);
    }
}

/// A carousel's bar where the preview laid it out (in place of its label, which the page doesn't show): two buttons, then "1 of n".
fn paint_carousel_bar(painter: &egui::Painter, item: &Item, rect: Rect, scale: f32, slides: usize, size: f32, line: f32) {
    let Some(bar) = item.placed.text else { return };
    let s = f64::from(scale);
    let top_left = rect.min + vec2(((bar.x - item.placed.x) * s) as f32, ((bar.y - item.placed.y) * s) as f32);
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let (pad_x, pad_y, gap) = (6.0 * scale, 1.0 * scale, 6.0 * scale);
    let mut x = top_left.x;
    for words in [tr("Previous slide"), tr("Next slide")] {
        let galley = painter.layout_no_wrap(words.to_owned(), FontId::proportional(size), Color32::BLACK);
        let face = Rect::from_min_size(Pos2::new(x, top_left.y), vec2(galley.size().x + 2.0 * pad_x, line + 2.0 * pad_y + 4.0 * scale));
        painter.rect_filled(face, 2.0 * scale, BUTTON_FACE);
        painter.rect_stroke(face, 2.0 * scale, Stroke::new(1.0, CONTROL_EDGE), StrokeKind::Inside);
        paint_text(&painter, words, face.min + vec2(pad_x, pad_y + 2.0 * scale), f32::INFINITY, size, line, Color32::BLACK, false);
        x = face.max.x + gap;
    }
    let shown = crate::i18n::tf("1 of {n}", &[("n", &crate::i18n::ltr(&slides.to_string()))]);
    paint_text(&painter, &shown, Pos2::new(x, top_left.y + pad_y + 2.0 * scale), f32::INFINITY, size, line, item.color, false);
}

/// `text` where the preview laid the element's text out, moved into the element's scaled rectangle.
fn paint_laid_out(painter: &egui::Painter, item: &Item, rect: Rect, scale: f32, text: &str, size: f32, colour: Color32) {
    let Some(boxed) = item.placed.text else { return };
    let origin = rect.min + vec2(((boxed.x - item.placed.x) * f64::from(scale)) as f32, ((boxed.y - item.placed.y) * f64::from(scale)) as f32);
    let words = &item.placed.words;
    let job = LayoutJob::single_section(words.case.apply(text), measure::format(words, size, colour));
    measure::paint(painter, job, words, size, origin, (boxed.w as f32 * scale).max(0.0), colour);
}

/// A Markdown element's blocks where the preview laid them out ([`webcraft_preview::markdown::lay_out`], measured again here
/// at the same width and size, so the places match the element's box): headings larger, list markers, a bar beside a quote, a
/// tinted band behind code, a line for a rule; emphasis in italics, struck words struck, links underlined, code in a fixed
/// width. A heading is bold; bold words inside a line aren't, since a line is drawn at once.
#[inline(never)]
fn paint_markdown(painter: &egui::Painter, item: &Item, rect: Rect, scale: f32, blocks: &[webcraft_preview::markdown::Block], gap: f64) {
    use webcraft_preview::markdown::{BlockKind, lay_out};
    let Some(boxed) = item.placed.text else { return };
    let (laid, _, _) = lay_out(blocks, &item.placed.words, gap, Some(boxed.w), &EguiMeasure::new(painter.ctx().clone()));
    let s = f64::from(scale);
    let origin = rect.min + vec2(((boxed.x - item.placed.x) * s) as f32, ((boxed.y - item.placed.y) * s) as f32);
    let colour = item.color;
    let faint = colour.gamma_multiply(0.35);
    for (block, at) in blocks.iter().zip(&laid) {
        let top_left = origin + vec2((at.x * s) as f32, (at.y * s) as f32);
        let (w, h) = ((at.w * s) as f32, (at.h * s) as f32);
        let room = ((boxed.w - at.x).max(0.0) * s) as f32;
        let size = (at.words.size as f32 * scale).max(1.0);
        match &block.kind {
            BlockKind::Rule => {
                let y = top_left.y + h / 2.0;
                painter.hline(top_left.x..=top_left.x + room, y, Stroke::new(1.0, faint));
                continue;
            }
            BlockKind::Quote => {
                let bar = (LIST_INDENT_PX * scale / 3.0).max(1.0);
                let x = top_left.x - LIST_INDENT_PX * scale + bar;
                painter.vline(x, top_left.y..=top_left.y + h, Stroke::new(bar, faint));
            }
            BlockKind::Code => {
                painter.rect_filled(Rect::from_min_size(top_left, vec2(room, h)), 0.0, colour.gamma_multiply(0.06));
            }
            _ => {}
        }
        let mut job = LayoutJob::default();
        let base = measure::format(&at.words, size, colour);
        if let BlockKind::Item { marker, .. } = &block.kind {
            let mut prefix = marker.clone();
            prefix.push(' ');
            job.append(&prefix, 0.0, base.clone());
        }
        let whole_code = matches!(block.kind, BlockKind::Code);
        for run in &block.runs {
            let mut f = base.clone();
            if run.code || whole_code {
                f.font_id = FontId::monospace(size);
            }
            f.italics = run.italic;
            if run.strike {
                f.strikethrough = Stroke::new(1.0, colour);
            }
            if run.link {
                f.underline = Stroke::new(1.0, colour);
            }
            job.append(&at.words.case.apply(&run.text), 0.0, f);
        }
        measure::paint(painter, job, &at.words, size, top_left, room.max(w), colour);
    }
}

/// [`webcraft_style::LIST_INDENT`] as the canvas's float.
const LIST_INDENT_PX: f32 = webcraft_style::LIST_INDENT as f32;

#[allow(clippy::too_many_arguments)]
fn paint_text(painter: &egui::Painter, text: &str, at: Pos2, wrap: f32, size: f32, line: f32, color: Color32, italics: bool) {
    let format = TextFormat { font_id: FontId::proportional(size), color, line_height: Some(line), italics, ..TextFormat::default() };
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = wrap;
    let galley = painter.layout_job(job);
    painter.galley(at, galley, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paints_are_resolved_by_the_site() {
        use webcraft_model::Token;
        let mut site = Site {
            style_island: None,
            fonts: Vec::new(),
            handover: false,
            designer: None,
            handover_note: None,
            backend: Default::default(),
            profile: Default::default(),
            canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
            island_scripts: Default::default(),
            time_zone: None,
            sitemap: true,
            version_address: None,
            mirrors: Vec::new(),
            mirror: None,
            host: None,
            name: String::new(),
            lang: "en".into(),
            pages: vec![],
            breakpoints: vec![],
            tokens: vec![Token {
                id: "brand".into(),
                name: "Brand".into(),
                light: Colour::rgb(0x1d, 0x2a, 0x3a),
                dark: Some(Colour::WHITE),
                role: Default::default(),
            }],
            theme: webcraft_model::Theme::default(),
        };
        assert_eq!(resolve(&site, Some(&Paint::Colour(Colour::rgb(0x1d, 0x2a, 0x3a))), Mode::Light), Some(Color32::from_rgb(0x1d, 0x2a, 0x3a)));
        assert_eq!(resolve(&site, Some(&Paint::Token("brand".into())), Mode::Light), Some(Color32::from_rgb(0x1d, 0x2a, 0x3a)), "light mode");
        assert_eq!(resolve(&site, Some(&Paint::Token("brand".into())), Mode::Dark), Some(Color32::WHITE), "dark mode");
        assert_eq!(resolve(&site, Some(&Paint::Token("gone".into())), Mode::Light), None);
        assert_eq!(resolve(&site, None, Mode::Light), None);
        site.tokens.clear();
        assert_eq!(resolve(&site, Some(&Paint::Token("brand".into())), Mode::Light), None);
    }

    #[test]
    fn a_code_islands_ink_has_three_to_one_on_every_ground() {
        let mut worst = f64::MAX;
        for grey in 0..=255u8 {
            let ground = Color32::from_gray(grey);
            let ratio = webcraft_model::contrast(colour_of(code_ink(ground)), colour_of(ground));
            worst = worst.min(ratio);
        }
        assert!(worst >= 3.0, "the worst grey gives {worst}");
        let white = webcraft_model::contrast(colour_of(code_ink(Color32::WHITE)), colour_of(Color32::WHITE));
        let dark = webcraft_model::contrast(colour_of(code_ink(Color32::from_gray(0x12))), colour_of(Color32::from_gray(0x12)));
        assert!(white >= 4.5 && dark >= 4.5, "{white} {dark}");
    }

    #[test]
    fn the_breakpoint_a_width_is_in_is_the_largest_one_at_or_below_it() {
        let at = |id: &str, min_width: f64| Breakpoint { id: id.to_owned(), min_width };
        let sorted = [at("wide", 768.0), at("huge", 1400.0)];
        assert_eq!(scope_at(&sorted, 240.0), None);
        assert_eq!(scope_at(&sorted, 767.0), None);
        assert_eq!(scope_at(&sorted, 768.0), Some(0));
        assert_eq!(scope_at(&sorted, 1399.0), Some(0));
        assert_eq!(scope_at(&sorted, 2560.0), Some(1));
        assert_eq!(scope_at(&[], 1024.0), None);
    }

    #[test]
    fn setting_the_width_rounds_and_stays_in_range() {
        let mut state = CanvasState::default();
        assert_eq!(state.width, 375.0);
        state.set_width(10.0);
        assert_eq!(state.width, 240.0);
        state.set_width(99999.0);
        assert_eq!(state.width, 2560.0);
        state.set_width(800.4);
        assert_eq!(state.width, 800.0);
        state.set_width(f64::NAN);
        assert_eq!(state.width, 800.0, "not a number changes nothing");
    }

    #[test]
    fn tab_steps_through_the_elements_and_wraps() {
        let item = |path: Vec<usize>| Item {
            placed: Placed { path, x: 0.0, y: 0.0, w: 1.0, h: 1.0, words: Words::of_page(&Default::default()), text: None },
            kind: "",
            name: String::new(),
            node: None,
            again: false,
            example: false,
            free: false,
            drawn: None,
            color: Color32::BLACK,
            background: None,
            content: Content::Nothing,
        };
        let items = [item(vec![0]), item(vec![0, 0]), item(vec![1])];
        assert_eq!(step(&items, None, true), Some(vec![0]));
        assert_eq!(step(&items, None, false), Some(vec![1]));
        assert_eq!(step(&items, Some(&vec![0, 0]), true), Some(vec![1]));
        assert_eq!(step(&items, Some(&vec![1]), true), Some(vec![0]));
        assert_eq!(step(&items, Some(&vec![0]), false), Some(vec![1]));
        assert_eq!(step(&[], None, true), None);
    }

    #[test]
    fn the_status_names_the_role_and_the_name() {
        use webcraft_model::Href;
        let mut title = Element::new(Tag::Heading(1), "Title").with_text("Plain files you own");
        assert_eq!(describe(&title), "heading level 1, Title");
        title.name.clear();
        assert_eq!(describe(&title), "heading level 1, Plain files you own");
        let hero = Element::new(Tag::Img { src: String::new(), alt: Alt::Text("A page".into()) }, "Hero");
        assert_eq!(describe(&hero), "image, A page");
        let link = Element::new(Tag::A { href: Href::Page("index".into()) }, "");
        assert_eq!(describe(&link), "link");
    }
}
