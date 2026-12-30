//! The Properties area: a form for the selected element (`docs/editor.md` §4). Everything it
//! changes goes through `edit` commands, so it undoes.
//!
//! The form is drawn from a copy of the selected element and says what it wants changed as a list
//! of [`Edit`]s, which [`App::properties`] then turns into commands against the document as it is
//! at that moment. So two things done in one frame (a number committed as focus leaves it, a
//! click on a radio button) both land, and neither works from a stale copy.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use egui::accesskit::Role;
use egui::text::LayoutJob;
use egui::{Button, DragValue, Id, Key, Label, RichText, ScrollArea, TextEdit, TextStyle, Ui};
use webcraft_edit::{Command, ElementPath};
use webcraft_export::runs_code;
use webcraft_model::{
    Align, Alt, Breakpoint, Direction, Element, Grid, Href, IslandSyntax, Layout, Length, MAX_DRAWN, Mode, Overrides, PageCode, Rect as Drawn, Scope,
    Site, Stack, Style, Tag, Track,
};
use webcraft_style::{effective_layout, effective_width};

use crate::canvas;
use crate::colours::{Picker, PickerState, paint_picker};
use crate::columns::{self, ColumnsError};
use crate::layers::{ImageDialog, element_at};
use crate::layout_dialog::Back;
use crate::shared_part::{self, Standing};
use crate::tips::Tip;
use crate::{App, tags, tc, tf, tr};

pub(crate) mod data_fields;
mod form_fields;
mod media_fields;
mod text_fields;
pub(crate) use media_fields::new_track;

/// The largest gap, padding or size a field takes, in px.
pub(crate) const MAX_PX: f64 = 10_000.0;
/// The range of a font size, in px.
const FONT_PX: RangeInclusive<f64> = 1.0..=400.0;
/// What a font size starts at when "Default" is unticked, and the number a size starts with when
/// it is first made fixed.
const FONT_START: f64 = 16.0;
const SIZE_START: f64 = 100.0;
/// How many lines tall a code field is before it scrolls.
const CODE_ROWS: usize = 10;
/// Lines shown of a Markdown element's source: room for a few paragraphs.
const MARKDOWN_ROWS: usize = 10;
const LEFT_QUOTE: char = '“';
const RIGHT_QUOTE: char = '”';

/// What the form remembers between frames. It is dropped when another document opens.
#[derive(Default)]
pub struct PropertiesState {
    /// The number of typing groups handed out, and the one the focused text field is in.
    groups: u64,
    pub(crate) group: u64,
    /// The value a number field is showing while it is dragged or typed into, by field.
    numbers: HashMap<Id, f64>,
    /// What a text field that applies when it is left is showing, by field.
    texts: HashMap<Id, String>,
    /// The last alt text an image had, to put back when "Decorative" is unticked.
    alt: Option<(ElementPath, String)>,
    /// The last address was refused for running code.
    url_refused: bool,
    /// The last column text could not be read.
    columns_error: Option<ColumnsError>,
    /// Give the Tag box the keyboard this frame.
    focus_tag: bool,
    /// Give the "Lay out…" button the keyboard this frame (after the Lay out dialog).
    focus_lay_out: bool,
    /// As of the last frame, the keyboard is in a field that applies as you type (Name, Text).
    live_focus: bool,
    /// The Background and Text colour pickers' own state.
    pickers: PickerState,
    /// What the above belongs to: the document, the element and the breakpoint.
    context: Option<(u64, ElementPath, Option<String>)>,
    /// Code the document refused as typed, kept so the field goes on showing it beside the sentence.
    refused: Option<Refused>,
    /// Give the Page code syntax box the keyboard this frame (after the question about removing it).
    focus_page_syntax: bool,
    /// "Include everything inside it" under Who may change this has been unticked.
    who_alone: bool,
}

/// What a code field belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Owner {
    /// The code island at this path of the open page.
    Island(ElementPath),
    /// The code of the page at this index.
    Page(usize),
}

/// Code that was typed and refused: the field shows `text` and `why` for as long as the code it
/// would have replaced, `base`, is still what the document holds.
struct Refused {
    owner: Owner,
    base: String,
    text: String,
    why: String,
}

impl PropertiesState {
    /// Gives the "Lay out…" button the keyboard on the next frame (after the Lay out dialog).
    pub(crate) fn focus_lay_out(&mut self) {
        self.focus_lay_out = true;
    }

    /// Gives the Page code syntax box the keyboard on the next frame.
    pub(crate) fn focus_page_syntax(&mut self) {
        self.focus_page_syntax = true;
    }

    /// Gives the Tag box the keyboard on the next frame (after the image question).
    pub(crate) fn focus_tag(&mut self) {
        self.focus_tag = true;
    }

    pub(crate) fn new_group(&mut self) {
        self.groups = self.groups.saturating_add(1);
        self.group = self.groups;
    }

    /// Forgets half-made edits when the form moves to another element or width.
    fn sync(&mut self, generation: u64, path: &ElementPath, scope: Option<String>) {
        let context = (generation, path.clone(), scope);
        if self.context.as_ref() != Some(&context) {
            self.numbers.clear();
            self.texts.clear();
            self.url_refused = false;
            self.columns_error = None;
            self.pickers.clear();
            self.context = Some(context);
        }
    }
}

/// Which field of an override a "Use smaller widths' value" button clears.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Layout,
    Width,
}

/// One change the form asks for.
enum Edit {
    Tag(Tag),
    /// The form (its action as it is) gets a new flow triggered by a form, and names it.
    NewFormFlow,
    /// The flow this form sends to seals what the form sends (WC-35d).
    SealForm(String),
    /// The element becomes an image once the alt text question is answered.
    AskImage,
    Name(String, u64),
    Text(Option<String>, u64),
    /// The source of the selected code island, as typed.
    Island(String, u64),
    Alt(Alt),
    Href(Href),
    Heads(Scope),
    /// Changes the layout that applies at the chosen width.
    Layout(Box<dyn FnOnce(&mut Layout)>),
    /// The element becomes a drawing, its children keeping the boxes the preview gave them.
    MakeDrawing,
    /// Opens the Lay out dialog; the keyboard comes back to the button.
    LayOut,
    /// A drawn box moved or resized from its fields, in this typing group.
    Drawn(Drawn, u64),
    /// Sets the width that applies at the chosen width.
    Width(Length),
    Height(Length),
    Style(Box<dyn FnOnce(&mut Style)>),
    /// Goes back to the value of smaller widths for one field.
    Clear(Field),
    Say(String),
    /// Who may change this part, from the designer's own choice: the role, and whether it goes to everything inside too.
    Who(webcraft_model::Role, bool),
    /// Opens the Replace picture dialog.
    ReplacePicture,
    /// Opens the confirmation to change the video's fields.
    ChangeVideo,
    /// Asks the person for a file for the selected audio or video (#196c2).
    ChooseMedia(crate::files::MediaPick),
    /// The versions of the site that show the element (WC-34b): `main` and mirrors' ids, none for every version.
    ShownOn(Vec<String>),
    /// The element becomes a part that pages share, or a copy of one stops being it.
    Share(bool),
    /// The new name of a part that pages share, in all its places.
    PartName(String),
}

/// One change the Page code group asks for.
enum PageEdit {
    /// A syntax chosen, or `None` for no code.
    Syntax(Option<IslandSyntax>),
    /// The source, as typed.
    Source(String, u64),
    /// Who may see the page: the n-th entry of `signin::access_entries` (WC-24d).
    Access(usize),
    /// The collection the page shows one row of, or none (WC-28c).
    Item(Option<String>),
}

/// What the Page code group needs to know about the open page.
struct PageFacts {
    index: usize,
    code: Option<PageCode>,
    /// The entries of the "Who may see this page" choice, which of them is chosen, and whether the site has a way to sign in.
    who: Vec<String>,
    who_at: usize,
    signing_in: bool,
    /// The collections a page may show, and the one this page shows a row of.
    shown: Vec<String>,
    item: Option<String>,
}

/// What the form needs to know about the selection.
struct Facts<'a> {
    element: &'a Element,
    /// Smallest first.
    breakpoints: &'a [Breakpoint],
    /// Each page's name and title.
    pages: &'a [(String, String)],
    open_slug: &'a str,
    /// Index into `breakpoints` of the width edits go to; `None` for all widths.
    scope: Option<usize>,
    /// For each of [`tags::all`], whether the element can become it, or why not. Empty: all can.
    tag_fits: &'a [Result<(), String>],
    /// The ids of the controls of the open page, which a label can point at.
    control_ids: &'a [String],
    /// The ids of the flows a form triggers, which a form can send to.
    form_flows: &'a [String],
    /// Whether the element is a form that a list of the page is searched by (WC-38f).
    is_search: bool,
    /// Those of them that already seal what their form sends (WC-35d).
    sealed_flows: &'a [String],
    /// Whether island scripts may run when the site is served (#85c); `None` under the onion profile.
    island_scripts: Option<webcraft_model::IslandScripts>,
    /// The site's language, which a new track of a video starts in.
    lang: &'a str,
    /// What of the site's data can be shown here (WC-28c).
    data: Option<&'a data_fields::Data>,
}

impl Facts<'_> {
    /// The breakpoints at or below the chosen width.
    fn upto(&self) -> &[Breakpoint] {
        self.scope.and_then(|at| self.breakpoints.get(..=at)).unwrap_or(&[])
    }

    fn layout(&self) -> Layout {
        effective_layout(self.element, self.upto()).clone()
    }

    fn width(&self) -> Length {
        effective_width(self.element, self.upto())
    }

    /// Where the value shown for `field` comes from, in words.
    fn source(&self, field: Field) -> String {
        let Some(breakpoint) = self.scope.and_then(|at| self.breakpoints.get(at)) else {
            return tr("Set for all widths").to_owned();
        };
        if self.overridden(field) {
            format!("{} {} {}", tr("Set from"), number_text(breakpoint.min_width), tr("px"))
        } else {
            tr("From smaller widths").to_owned()
        }
    }

    /// Whether the chosen width has its own value for `field`.
    fn overridden(&self, field: Field) -> bool {
        let Some(breakpoint) = self.scope.and_then(|at| self.breakpoints.get(at)) else { return false };
        self.element.at.get(&breakpoint.id).is_some_and(|o| match field {
            Field::Layout => o.layout.is_some(),
            Field::Width => o.width.is_some(),
        })
    }
}

/// `768` for 768.0, `1.5` for 1.5.
pub(crate) fn number_text(n: f64) -> String {
    n.to_string()
}

/// "From 768 px (wide)".
fn breakpoint_text(breakpoint: &Breakpoint) -> String {
    format!("{} {} {} ({})", tr("From"), number_text(breakpoint.min_width), tr("px"), breakpoint.id)
}

impl App {
    /// The Properties area's contents.
    pub(crate) fn properties(&mut self, ui: &mut Ui) {
        if self.simple {
            return self.simple_properties(ui);
        }
        self.props.live_focus = false;
        let nothing = tr("Select an element in Layers to see its properties.");
        let selected = self.doc.selection().cloned();
        let element = selected.as_ref().and_then(|path| self.doc.open_page().and_then(|page| element_at(&page.body, path))).cloned();
        let page = {
            let site = self.doc.site();
            let access = self.doc.open_page().map(|p| p.access.clone()).unwrap_or_default();
            PageFacts {
                index: self.doc.page(),
                code: self.doc.open_page().and_then(|p| p.code.clone()),
                who: crate::signin::access_entries(site),
                who_at: crate::signin::access_index(site, &access),
                signing_in: !site.backend.auth.is_empty(),
                shown: site.backend.collections.iter().filter(|c| c.shown_to.is_some()).map(|c| c.name.clone()).collect(),
                item: self.doc.open_page().and_then(|p| p.item.clone()),
            }
        };
        let (Some(path), Some(element)) = (selected, element) else {
            let mut page_edits = Vec::new();
            ScrollArea::vertical().animated(!self.still).auto_shrink([false, false]).show(ui, |ui| {
                ui.label(nothing);
                page_access_group(ui, &page, &mut page_edits);
                page_code_group(ui, &mut self.props, &page, &mut page_edits);
                crate::narrow::keep_field_in_view(ui);
            });
            for edit in page_edits {
                self.run_page_code(edit);
            }
            return;
        };
        let island = matches!(element.tag, Tag::Island { .. });
        let mut breakpoints = self.doc.site().breakpoints.clone();
        breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
        // The width the edits go to is the canvas width: the breakpoint it is in, or all widths.
        let scope = canvas::scope_at(&breakpoints, self.canvas.width);
        self.props.sync(self.generation, &path, scope.and_then(|at| breakpoints.get(at)).map(|b| b.id.clone()));
        let pages: Vec<(String, String)> = self.doc.site().pages.iter().map(|p| (p.slug.clone(), p.title.clone())).collect();
        let open_slug = self.doc.open_page().map(|p| p.slug.clone()).unwrap_or_default();
        let fits = self.fits();
        let control_ids = self.doc.open_page().map(|p| form_fields::control_ids(&p.body)).unwrap_or_default();
        let form_flows = form_fields::form_flows(self.doc.site());
        let sealed_flows = form_fields::sealed_flows(self.doc.site());
        let lang = self.doc.site().lang.clone();
        let data = data_fields::data(self.doc.site(), self.doc.open_page(), &path);
        let facts = Facts {
            element: &element,
            breakpoints: &breakpoints,
            pages: &pages,
            open_slug: &open_slug,
            scope,
            tag_fits: &fits.tags,
            control_ids: &control_ids,
            form_flows: &form_flows,
            is_search: self.doc.open_page().is_some_and(|p| webcraft_model::is_search_form(&element, &webcraft_model::search_inputs(p))),
            sealed_flows: &sealed_flows,
            island_scripts: (self.doc.site().profile != webcraft_model::Profile::Onion).then_some(self.doc.site().island_scripts),
            lang: &lang,
            data: Some(&data),
        };
        let mode = self.canvas_mode();
        let mut rating_lines = self.element_rating_lines(&path);
        // A third-party record ages: its line says how long ago it was rated (`docs/design.md` §15.3).
        if let Tag::Video { load, .. } = &element.tag
            && let Some((line, _)) = rating_lines.as_mut()
            && let Some(item) = webcraft_catalogue::get(match load {
                webcraft_model::VideoLoad::Player => "youtube-player",
                webcraft_model::VideoLoad::PosterFirst => "youtube-poster-first",
            })
            && let Some(ago) = webcraft_catalogue::words::rated_ago(item, crate::third_party::today())
        {
            line.push_str(&format!(" ({ago})"));
        }
        let site = self.doc.site();
        let versions = versions(site);
        let standing = shared_part::standing(site, self.doc.open_page().map_or(&[], |p| p.body.as_slice()), &path);

        let mut edits = Vec::new();
        let mut page_edits = Vec::new();
        let mut width = None;
        let state = &mut self.props;
        ScrollArea::vertical().animated(!self.still).auto_shrink([false, false]).show(ui, |ui| {
            width = scope_picker(ui, &facts);
            element_group(ui, state, &facts, &mut edits);
            if let Some((line, seen)) = &rating_lines {
                // Read-only, and in words: never a colour or a code alone (`docs/design.md` §15.5).
                group(ui, tr("Rating"), |ui| {
                    ui.label(line);
                    ui.label(seen);
                });
            }
            who_group(ui, state, &facts, site.handover, &mut edits);
            shown_on_group(ui, &facts, &versions, &mut edits);
            shared_group(ui, state, &standing, &mut edits);
            drawn_group(ui, state, &facts, &mut edits);
            // Code has no layout of its own and writes no style: its source is all of it.
            if !island {
                layout_group(ui, state, &facts, &mut edits);
            }
            size_group(ui, state, &facts, &mut edits);
            if !island {
                style_group(ui, state, &facts, site, mode, &mut edits);
                text_fields::text_group(ui, state, &facts, site, &mut edits);
            }
            page_access_group(ui, &page, &mut page_edits);
            page_code_group(ui, state, &page, &mut page_edits);
            crate::narrow::keep_field_in_view(ui);
        });
        if let Some(width) = width {
            self.canvas.set_width(width);
        }
        let ctx = ui.ctx().clone();
        for edit in edits {
            match edit {
                Edit::MakeDrawing => self.make_drawing(&ctx, &path),
                Edit::LayOut => self.open_layout_dialog(&ctx, Back::Button),
                Edit::Who(role, with_inside) => self.designer_sets_role(&path, role, with_inside),
                Edit::ReplacePicture => {
                    if let Err(why) = self.open_picture(&path, false) {
                        self.status = why;
                    }
                }
                Edit::ChangeVideo => self.open_third_party_for(&path, false),
                Edit::NewFormFlow => self.new_form_flow(&path),
                Edit::SealForm(flow) => self.seal_form(&flow),
                edit => self.run(&path, edit),
            }
        }
        for edit in page_edits {
            self.run_page_code(edit);
        }
    }

    /// Turns one change of the Page code group into a command on the open page.
    fn run_page_code(&mut self, edit: PageEdit) {
        let index = self.doc.page();
        if let PageEdit::Access(chosen) = edit {
            let access = crate::signin::access_of(self.doc.site(), chosen);
            let command = Command::SetPageAccess { index, access };
            let done = crate::signin::said(self.doc.site(), &command).unwrap_or_default();
            self.status = match self.apply(command) {
                Ok(()) => done,
                Err(why) => format!("{} {why}", tr("Couldn't change who may see the page:")),
            };
            return;
        }
        if let PageEdit::Item(item) = edit {
            let done = match &item {
                Some(name) => tf("The page shows one row of {name}: a link to a row opens it.", &[("name", name)]),
                None => tr("The page is an ordinary page.").to_owned(),
            };
            self.status = match self.apply(Command::SetPageItem { index, item }) {
                Ok(()) => done,
                Err(why) => format!("{} {why}", tr("Couldn't change the page:")),
            };
            return;
        }
        let Some(code) = self.doc.open_page().map(|page| page.code.clone()) else { return };
        match (edit, code) {
            // Asks first: the code is the person's work.
            (PageEdit::Syntax(None), Some(_)) => self.ask_remove_page_code(index),
            (PageEdit::Syntax(None), None) => {}
            // A first syntax starts as its marker line alone.
            (PageEdit::Syntax(Some(syntax)), None) => {
                self.set_page_code(index, Some(PageCode { syntax, source: syntax.marker().to_owned() }), None, None);
            }
            // Another syntax keeps the code and writes the new marker where the old one stood.
            (PageEdit::Syntax(Some(syntax)), Some(old)) => {
                if syntax != old.syntax {
                    let source = swap_marker(&old, syntax);
                    self.set_page_code(index, Some(PageCode { syntax, source }), None, None);
                }
            }
            (PageEdit::Source(source, group), Some(old)) => {
                let base = old.source.clone();
                self.set_page_code(index, Some(PageCode { syntax: old.syntax, source }), Some(base), Some(group));
            }
            (PageEdit::Source(..), None) | (PageEdit::Access(_) | PageEdit::Item(_), _) => {}
        }
    }

    /// Sets (`Some`) or clears (`None`) the code of the page at `index`. When the source typed is
    /// refused, `typed_over` is the source it would have replaced: the field keeps the typed text
    /// and the sentence.
    pub(crate) fn set_page_code(&mut self, index: usize, code: Option<PageCode>, typed_over: Option<String>, group: Option<u64>) {
        let typed = code.as_ref().map(|c| c.source.clone());
        let title = self.doc.site().pages.get(index).map(|p| p.title.clone()).unwrap_or_default();
        match self.apply(Command::SetPageCode { page: index, code, group }) {
            Ok(()) => {
                self.props.refused = None;
                self.status = format!("{} {title}", tr("Changed the code of page"));
            }
            Err(why) => {
                let why = why.to_string();
                if let (Some(base), Some(text)) = (typed_over, typed) {
                    self.props.refused = Some(Refused { owner: Owner::Page(index), base, text, why: why.clone() });
                }
                self.status = format!("{} {why}", tr("Couldn't change the page:"));
            }
        }
    }

    /// Ctrl+Z (Cmd+Z), Ctrl+Shift+Z and Ctrl+Y while the keyboard is in the Name or Text field:
    /// those edit the page as you type, so undo and redo are the document's, not the field's own.
    /// Whether a field of Properties is live, so that `field_undo_keys` takes Undo and Redo while it is typed in.
    pub(crate) fn field_takes_undo(&self) -> bool {
        self.props.live_focus
    }

    pub(crate) fn field_undo_keys(&mut self, ctx: &egui::Context) {
        if !self.props.live_focus {
            return;
        }
        let mac = craft_keymap::egui::platform(ctx).is_mac();
        let command = if mac { egui::Modifiers::MAC_CMD } else { egui::Modifiers::CTRL };
        let other_redo = !mac && ctx.input_mut(|i| i.consume_key(command, Key::Y));
        let redo = ctx.input_mut(|i| i.consume_key(command | egui::Modifiers::SHIFT, Key::Z)) || other_redo;
        let undo = !redo && ctx.input_mut(|i| i.consume_key(command, Key::Z));
        if redo {
            self.redo();
        } else if undo {
            self.undo();
        }
    }

    /// "A new flow…" on a form: adds a flow triggered by a form, under a name nothing has, makes the form send to it and shows it in
    /// the Backend area's list. When the document refuses either step, the status line says its sentence and the flow is taken back.
    /// "Seal what this form sends": the flow seals for the list the site's seals already use, or `tips`, in one undo step.
    fn seal_form(&mut self, flow: &str) {
        let to = crate::backend_inspector::fresh_list(self.doc.site());
        self.status = match self.apply(Command::SealForm { flow: flow.to_owned(), to: to.clone() }) {
            Ok(()) => format!("{} {to}", tr("Sealed what the form sends for the list")),
            Err(why) => format!("{} {why}", tr("Couldn't seal what the form sends:")),
        };
    }

    fn new_form_flow(&mut self, path: &ElementPath) {
        let Some(Tag::Form { action, .. }) = self.doc.open_page().and_then(|p| element_at(&p.body, path)).map(|e| e.tag.clone()) else {
            return;
        };
        let id = crate::backend_area::fresh_name("form_flow", |n| self.doc.site().backend.flow(n).is_some());
        let flow = webcraft_model::Flow {
            id: id.clone(),
            trigger: webcraft_model::Trigger::Form,
            start: None,
            nodes: Vec::new(),
            access: Default::default(),
        };
        if let Err(why) = self.apply(Command::AddFlow { flow }) {
            self.status = format!("{} {why}", tr("Couldn't change the page:"));
            return;
        }
        match self.apply(Command::SetTag { path: path.clone(), tag: Tag::Form { action, flow: Some(id.clone()) } }) {
            Ok(()) => {
                self.backend.pick = Some(crate::backend_area::Pick::Flow(id.clone()));
                self.backend.reveal = true;
                self.status = format!("{} {id}", tr("Added a flow for this form:"));
            }
            Err(why) => {
                self.doc.undo();
                self.status = format!("{} {why}", tr("Couldn't change the page:"));
            }
        }
    }

    /// Turns one edit into a command on the element at `path`, as the document is now.
    fn run(&mut self, path: &ElementPath, edit: Edit) {
        let Some(element) = self.doc.open_page().and_then(|page| element_at(&page.body, path)).cloned() else { return };
        let mut breakpoints = self.doc.site().breakpoints.clone();
        breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
        let scope = canvas::scope_at(&breakpoints, self.canvas.width);
        let open_slug = self.doc.open_page().map(|p| p.slug.clone()).unwrap_or_default();
        let facts = Facts {
            element: &element,
            breakpoints: &breakpoints,
            pages: &[],
            open_slug: &open_slug,
            scope,
            tag_fits: &[],
            control_ids: &[],
            form_flows: &[],
            is_search: false,
            sealed_flows: &[],
            island_scripts: None,
            lang: "",
            data: None,
        };
        let owner = Owner::Island(path.clone());
        let path = path.clone();
        let mut replaced = None;
        let mut typed_code = None;
        let command = match edit {
            Edit::Tag(tag) => Command::SetTag { path, tag },
            Edit::AskImage => {
                self.image = Some(ImageDialog::for_element(path));
                return;
            }
            Edit::Name(name, group) => Command::SetName { path, name, group: Some(group) },
            Edit::Text(text, group) => Command::SetText { path, text, group: Some(group) },
            Edit::Island(source, group) => {
                typed_code = Some(source.clone());
                Command::SetIsland { path, source, group: Some(group) }
            }
            Edit::Alt(alt) => match &element.tag {
                Tag::Img { src, .. } => Command::SetTag { path, tag: Tag::Img { src: src.clone(), alt } },
                _ => return,
            },
            Edit::Href(href) => Command::SetTag { path, tag: Tag::A { href } },
            Edit::Heads(scope) => Command::SetTag { path, tag: Tag::Th { scope } },
            Edit::Layout(change) => {
                let mut layout = facts.layout();
                let was_drawing = layout == Layout::Free;
                change(&mut layout);
                replaced = if was_drawing { replaced_by(&layout) } else { None };
                layout_command(&facts, path, Some(layout))
            }
            Edit::MakeDrawing | Edit::LayOut => return,
            Edit::Drawn(rect, group) => {
                self.move_box(path, rect, group, false);
                return;
            }
            Edit::Width(length) => width_command(&facts, path, Some(length)),
            Edit::Height(length) => Command::SetHeight { path, length },
            Edit::Style(change) => {
                let mut style = element.style.clone();
                change(&mut style);
                Command::SetStyle { path, style }
            }
            Edit::Clear(Field::Layout) => layout_command(&facts, path, None),
            Edit::Clear(Field::Width) => width_command(&facts, path, None),
            Edit::ShownOn(on) => {
                replaced = Some(tr("Changed which versions of the site show this part."));
                Command::SetShownOn { path, on }
            }
            Edit::Share(true) => {
                replaced = Some(tr("Shared. Choose it in Insert… to add it to another page."));
                Command::SetPart { path, part: Some(shared_part::name_for(self.doc.site(), &element)) }
            }
            Edit::Share(false) => {
                replaced = Some(tr("This copy belongs to this page alone now."));
                Command::SetPart { path, part: None }
            }
            Edit::PartName(name) => Command::SetPart { path, part: Some(name) },
            Edit::Say(sentence) => {
                self.status = sentence;
                return;
            }
            Edit::ChooseMedia(pick) => {
                self.choose_media(path, pick);
                return;
            }
            Edit::Who(..) | Edit::ReplacePicture | Edit::ChangeVideo | Edit::NewFormFlow | Edit::SealForm(_) => return,
        };
        match self.apply(command) {
            Ok(()) => {
                if typed_code.is_some() {
                    self.props.refused = None;
                }
                if let Some(sentence) = replaced {
                    self.status = sentence.to_owned();
                }
            }
            Err(why) => {
                let why = why.to_string();
                if let (Some(text), Tag::Island { source, .. }) = (typed_code, &element.tag) {
                    self.props.refused = Some(Refused { owner, base: source.clone(), text, why: why.clone() });
                }
                self.status = format!("{} {why}", tr("Couldn't change the page:"));
            }
        }
    }
}

/// `old`'s source with each line that holds only its marker holding `syntax`'s marker instead,
/// at the same indent.
fn swap_marker(old: &PageCode, syntax: IslandSyntax) -> String {
    let marker = old.syntax.marker();
    old.source
        .split('\n')
        .map(|line| {
            if line.trim() == marker {
                let indent = &line[..line.len() - line.trim_start().len()];
                format!("{indent}{}", syntax.marker())
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the status line says when a drawing is given a layout and so stops being one.
fn replaced_by(layout: &Layout) -> Option<&'static str> {
    match layout {
        Layout::Flow => Some(tr("The drawing was replaced by normal flow.")),
        Layout::Stack(s) if s.direction == Direction::Row => Some(tr("The drawing was replaced by a row.")),
        Layout::Stack(_) => Some(tr("The drawing was replaced by a column.")),
        Layout::Grid(_) => Some(tr("The drawing was replaced by a grid.")),
        Layout::Free => None,
    }
}

/// Sets (`Some`) or clears (`None`) the layout at the chosen width.
fn layout_command(facts: &Facts, path: ElementPath, layout: Option<Layout>) -> Command {
    match (facts.scope.and_then(|at| facts.breakpoints.get(at)), layout) {
        (None, layout) => Command::SetLayout { path, layout: layout.unwrap_or_default() },
        (Some(breakpoint), layout) => override_command(facts, path, breakpoint, |o| o.layout = layout),
    }
}

/// Sets (`Some`) or clears (`None`) the width at the chosen width.
fn width_command(facts: &Facts, path: ElementPath, length: Option<Length>) -> Command {
    match (facts.scope.and_then(|at| facts.breakpoints.get(at)), length) {
        (None, length) => Command::SetWidth { path, length: length.unwrap_or_default() },
        (Some(breakpoint), length) => override_command(facts, path, breakpoint, |o| o.width = length),
    }
}

/// What a handle on the canvas changes (WC-23c): the width, or one side of the padding (0 top, 1 right, 2 bottom, 3 left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SizeChange {
    Width(Length),
    Padding(usize, f64),
}

/// The width and the padding the form shows for `element` at the width in `scope` (an index into `breakpoints`, smallest first;
/// `None` for all widths). The padding is `None` where the layout has none (flow, a drawing).
pub(crate) fn size_values(element: &Element, breakpoints: &[Breakpoint], scope: Option<usize>) -> (Length, Option<[f64; 4]>) {
    let facts = Facts {
        element,
        breakpoints,
        pages: &[],
        open_slug: "",
        scope,
        tag_fits: &[],
        control_ids: &[],
        form_flows: &[],
        is_search: false,
        sealed_flows: &[],
        island_scripts: None,
        lang: "",
        data: None,
    };
    let padding = match facts.layout() {
        Layout::Stack(s) => Some(s.padding),
        Layout::Grid(g) => Some(g.padding),
        Layout::Flow | Layout::Free => None,
    };
    (facts.width(), padding)
}

/// The command the form sends for `change` at that width: the same functions, so a handle and a field write the same thing.
/// `None` for a padding the layout doesn't have.
pub(crate) fn size_command(
    element: &Element,
    path: ElementPath,
    breakpoints: &[Breakpoint],
    scope: Option<usize>,
    change: SizeChange,
) -> Option<Command> {
    let facts = Facts {
        element,
        breakpoints,
        pages: &[],
        open_slug: "",
        scope,
        tag_fits: &[],
        control_ids: &[],
        form_flows: &[],
        is_search: false,
        sealed_flows: &[],
        island_scripts: None,
        lang: "",
        data: None,
    };
    match change {
        SizeChange::Width(length) => Some(width_command(&facts, path, Some(length))),
        SizeChange::Padding(side, value) => {
            let mut layout = facts.layout();
            let padding = match &mut layout {
                Layout::Stack(s) => &mut s.padding,
                Layout::Grid(g) => &mut g.padding,
                Layout::Flow | Layout::Free => return None,
            };
            *padding.get_mut(side)? = value;
            Some(layout_command(&facts, path, Some(layout)))
        }
    }
}

/// The element's override at `breakpoint` with `change` made to it (the other field kept), or no
/// override when both fields are then empty.
fn override_command(facts: &Facts, path: ElementPath, breakpoint: &Breakpoint, change: impl FnOnce(&mut Overrides)) -> Command {
    let mut overrides = facts.element.at.get(&breakpoint.id).cloned().unwrap_or_default();
    change(&mut overrides);
    let empty = overrides.layout.is_none() && overrides.width.is_none();
    Command::SetOverride { path, breakpoint: breakpoint.id.clone(), overrides: (!empty).then_some(overrides) }
}

// -------------------------------------------------------------------------------------------
// Small widgets

/// A labelled group of fields: a node for assistive technology, with a heading.
fn group(ui: &mut Ui, title: &'static str, add: impl FnOnce(&mut Ui)) {
    ui.add_space(8.0);
    ui.scope(|ui| {
        ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(Role::Group);
            node.set_label(title);
        });
        let heading = ui.add(Label::new(RichText::new(title).heading()));
        ui.ctx().accesskit_node_builder(heading.id, |node| {
            node.set_role(Role::Heading);
            node.set_level(3);
            node.set_label(title);
        });
        add(ui);
    });
}

/// A line of explanation under a field.
fn note(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).weak()));
}

/// A question with a radio button for each answer. Returns the answer picked now, if it is not the
/// one already chosen.
fn radios(ui: &mut Ui, question: &'static str, tip: &'static str, answers: &[&'static str], selected: usize) -> Option<usize> {
    let mut picked = None;
    ui.scope(|ui| {
        ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(Role::RadioGroup);
            node.set_label(question);
        });
        ui.label(question);
        ui.horizontal_wrapped(|ui| {
            for (index, answer) in answers.iter().enumerate() {
                if ui.radio(index == selected, *answer).tip(tip).clicked() && index != selected {
                    picked = Some(index);
                }
            }
        });
    });
    picked
}

/// What a text field returned this frame.
struct Typed {
    /// The text, once it is to be applied.
    commit: Option<String>,
    /// What the field shows.
    text: String,
    focused: bool,
}

/// A single-line text field that applies when it is left (Enter, Tab or a click elsewhere) and
/// not when Esc leaves it. While it has the keyboard it keeps what is typed; otherwise it shows
/// `current`.
fn text_on_leave(state: &mut PropertiesState, ui: &mut Ui, key: &'static str, label: &'static str, current: &str, enabled: bool) -> Typed {
    lines_on_leave(state, ui, key, label, current, enabled, 1)
}

/// [`text_on_leave`] with `rows` lines: more than one makes it a multi-line field, where Enter starts a new line and Tab still
/// leaves the field (egui's multi-line field doesn't hold on to the keyboard unless asked to), which applies what was typed.
fn lines_on_leave(
    state: &mut PropertiesState,
    ui: &mut Ui,
    key: &'static str,
    label: &'static str,
    current: &str,
    enabled: bool,
    rows: usize,
) -> Typed {
    let id = ui.make_persistent_id(("webcraft-text", key));
    let had_focus = ui.memory(|m| m.has_focus(id));
    let mut text = if had_focus { state.texts.get(&id).cloned().unwrap_or_else(|| current.to_owned()) } else { current.to_owned() };
    let name = ui.label(label);
    let field = if rows > 1 { TextEdit::multiline(&mut text).desired_rows(rows).lock_focus(false) } else { TextEdit::singleline(&mut text) };
    let response = ui.add_enabled(enabled, field.id(id).desired_width(f32::INFINITY)).labelled_by(name.id).tip(leave_tip(key));
    let mut commit = None;
    if response.lost_focus() {
        let kept = state.texts.remove(&id).unwrap_or_else(|| text.clone());
        if !ui.input(|i| i.key_pressed(Key::Escape)) && kept != current {
            commit = Some(kept);
        }
    } else if response.has_focus() {
        state.texts.insert(id, text.clone());
    }
    Typed { commit, text, focused: response.has_focus() }
}

/// A text field that applies as you type. Each time it gains the keyboard it starts a typing
/// group, so that one stay in the field is one undo step.
fn text_as_typed(state: &mut PropertiesState, ui: &mut Ui, key: &'static str, label: &'static str, current: &str, rows: usize) -> Option<String> {
    let id = ui.make_persistent_id(("webcraft-text", key));
    let mut text = current.to_owned();
    let name = ui.label(label);
    let field = if rows > 1 { TextEdit::multiline(&mut text).desired_rows(rows) } else { TextEdit::singleline(&mut text) };
    let response = ui.add(field.id(id).desired_width(f32::INFINITY)).labelled_by(name.id).tip(typed_tip(key));
    if response.gained_focus() {
        state.new_group();
    }
    state.live_focus = state.live_focus || response.has_focus();
    response.changed().then_some(text)
}

/// A multi-line field for code, in the monospace font, without wrapping (a sideways scroll instead:
/// where a line breaks is part of the code). It applies as you type, as the Text field does; when
/// the document refuses what was typed, the field goes on showing it, with the sentence under it.
/// The text is never read, only shown.
fn code_field(state: &mut PropertiesState, ui: &mut Ui, key: &'static str, label: &'static str, owner: &Owner, current: &str) -> Option<String> {
    let kept = state.refused.as_ref().filter(|r| r.owner == *owner && r.base == current);
    let (mut text, why) = match kept {
        Some(r) => (r.text.clone(), Some(r.why.clone())),
        None => (current.to_owned(), None),
    };
    let id = ui.make_persistent_id(("webcraft-text", key));
    let name = ui.label(label);
    let font = TextStyle::Monospace.resolve(ui.style());
    let ink = ui.visuals().text_color();
    let wide = ui.available_width();
    let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
        let job = LayoutJob::simple(buf.as_str().to_owned(), font.clone(), ink, f32::INFINITY);
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let response = ScrollArea::horizontal()
        .id_salt(("webcraft-code-scroll", key))
        .show(ui, |ui| {
            ui.add(
                TextEdit::multiline(&mut text).id(id).font(TextStyle::Monospace).layouter(&mut layouter).desired_rows(CODE_ROWS).desired_width(wide),
            )
        })
        .inner
        .labelled_by(name.id)
        .tip(code_tip(key));
    // Each stay in the field is one typing group: one undo step, as for text.
    if response.gained_focus() {
        state.new_group();
    }
    if let Some(why) = why {
        ui.label(RichText::new(why).color(ui.visuals().error_fg_color));
    }
    state.live_focus = state.live_focus || response.has_focus();
    response.changed().then_some(text)
}

/// A number field: type, use the arrow keys or drag. The edit is returned once, on Enter, when
/// the keyboard leaves it, at the end of a drag, or for each arrow key step; while it is dragged
/// the field shows the value being dragged.
fn number(
    state: &mut PropertiesState,
    ui: &mut Ui,
    key: &'static str,
    label: &'static str,
    current: f64,
    range: RangeInclusive<f64>,
    enabled: bool,
) -> Option<f64> {
    let id = ui.make_persistent_id(("webcraft-number", key));
    let mut value = state.numbers.get(&id).copied().unwrap_or(current);
    let name = ui.label(label);
    // A hundredth at a time where the whole of the range is a few steps of one.
    let speed = if range.end() - range.start() <= 20.0 { 0.01 } else { 1.0 };
    let response = ui
        .add_enabled(enabled, DragValue::new(&mut value).range(range).speed(speed).update_while_editing(false))
        .labelled_by(name.id)
        .tip(number_tip(key));
    // Each stay in a field, and each drag, is one typing group (the "Drawn at" fields use it).
    if response.gained_focus() || response.drag_started() {
        state.new_group();
    }
    if response.changed() {
        state.numbers.insert(id, value);
    }
    let done = response.drag_stopped() || response.lost_focus() || (response.changed() && !response.dragged());
    if !done {
        return None;
    }
    let shown = state.numbers.remove(&id).unwrap_or(value);
    (shown != current).then_some(shown)
}

// -------------------------------------------------------------------------------------------
// The groups

/// "Changes apply to": All widths, or one breakpoint. It shows the one the canvas width is in, and
/// choosing another returns the width to set: that breakpoint's minimum, or the narrowest for
/// "All widths".
fn scope_picker(ui: &mut Ui, facts: &Facts) -> Option<f64> {
    let mut entries = vec![tr("All widths").to_owned()];
    entries.extend(facts.breakpoints.iter().map(breakpoint_text));
    let before = facts.scope.map_or(0, |at| at + 1);
    let list = crate::pick::entries(&entries);
    let (response, picked) = crate::pick::Pick::new("webcraft-scope", tr("Changes apply to"), &list, before).show(ui);
    let _ = response.tip(tr("Chooses whether the changes below are for every width or only from one breakpoint up."));
    if let Some(selected) = picked {
        return Some(selected.checked_sub(1).and_then(|at| facts.breakpoints.get(at)).map_or(canvas::MIN_WIDTH, |b| b.min_width));
    }
    None
}

fn element_group(ui: &mut Ui, state: &mut PropertiesState, facts: &Facts, edits: &mut Vec<Edit>) {
    group(ui, tr("Element"), |ui| {
        note(ui, tr("Same at every width."));
        let element = facts.element;
        let island = matches!(element.tag, Tag::Island { .. });
        // A code island is never chosen as a tag and never turns into another: its box lists only itself.
        let video = matches!(element.tag, Tag::Video { .. });
        // Nor is a part that shows the site's data: what it shows is chosen under it.
        let data = tags::data_name(&element.tag);
        let entries = if island {
            vec![(tags::island_name(), element.tag.clone())]
        } else if video {
            // A video is never chosen as a tag and never turns into another: its box lists only itself.
            vec![(tags::video_name(), element.tag.clone())]
        } else if let Some(name) = data {
            vec![(name, element.tag.clone())]
        } else {
            tags::all(facts.open_slug)
        };
        let before = entries.iter().position(|(_, tag)| tags::same_kind(tag, &element.tag)).unwrap_or(0);
        // A tag the element can't become stays in the list, said as well as greyed.
        let list: Vec<craft_ui::contract::Entry<usize>> = entries
            .iter()
            .enumerate()
            .map(|(i, (label, _))| {
                let entry = craft_ui::contract::Entry::new(i, (*label).to_owned());
                match facts.tag_fits.get(i).filter(|_| !island && !video && data.is_none()).and_then(|answer| answer.as_ref().err()) {
                    Some(why) => entry.enabled(false).disabled_reason(why.clone()),
                    None => entry,
                }
            })
            .collect();
        let focus = std::mem::take(&mut state.focus_tag);
        let (response, picked) = crate::pick::Pick::new("webcraft-tag", tr("Tag"), &list, before).focus(focus).show(ui);
        let _ = response.tip(tr("Changes what kind of part this is, such as a paragraph or a heading."));
        if let Some(selected) = picked
            && let Some((_, tag)) = entries.get(selected)
        {
            match tag {
                Tag::Img { .. } => edits.push(Edit::AskImage),
                Tag::A { .. } => {
                    edits.push(Edit::Tag(tag.clone()));
                    edits.push(Edit::Say(tr("The link goes to this page; change it under Link.").to_owned()));
                }
                _ => edits.push(Edit::Tag(tag.clone())),
            }
        }
        if let Some(name) = text_as_typed(state, ui, "name", tr("Name"), &element.name, 1) {
            edits.push(Edit::Name(name, state.group));
        }
        if let Tag::Markdown { flavour, from } = &element.tag
            && let Some(from) = data_fields::written_by(ui, facts, from)
        {
            edits.push(Edit::Tag(Tag::Markdown { flavour: *flavour, from }));
        }
        if let Tag::Markdown { from: None, .. } = element.tag
            && let Some(text) = text_as_typed(state, ui, "markdown", tr("Markdown"), element.text.as_deref().unwrap_or_default(), MARKDOWN_ROWS)
        {
            edits.push(Edit::Text((!text.is_empty()).then_some(text), state.group));
        }
        if !matches!(
            element.tag,
            Tag::Img { .. }
                | Tag::Island { .. }
                | Tag::Video { .. }
                | Tag::Input { .. }
                | Tag::Textarea { .. }
                | Tag::Select { .. }
                | Tag::Markdown { .. }
                | Tag::Media { .. }
                | Tag::Carousel
                | Tag::Hole { .. }
                | Tag::Total { .. }
                | Tag::MonthGrid { .. }
                | Tag::Served { .. }
        ) && let Some(text) = text_as_typed(state, ui, "text", tr("Text"), element.text.as_deref().unwrap_or_default(), 3)
        {
            edits.push(Edit::Text((!text.is_empty()).then_some(text), state.group));
        }
        match &element.tag {
            Tag::Island { syntax, source } => {
                ui.label(format!("{}: {}", tr("Syntax"), tags::syntax_name(*syntax)));
                let owner = state.context.as_ref().map(|c| Owner::Island(c.1.clone()));
                if let Some(owner) = owner
                    && let Some(typed) = code_field(state, ui, "island", tr("Island source"), &owner, source)
                {
                    edits.push(Edit::Island(typed, state.group));
                }
                if *syntax == webcraft_model::IslandSyntax::Html {
                    for line in crate::island::served_lines(source, facts.island_scripts) {
                        ui.label(line);
                    }
                }
            }
            Tag::Img { src, alt } => {
                if let Some(src) = data_fields::picture_of(ui, facts, src) {
                    edits.push(Edit::Tag(Tag::Img { src, alt: alt.clone() }));
                }
                alt_fields(ui, state, alt, edits);
                if webcraft_model::hole_of_src(src).is_some() {
                    note(ui, tr("A name between braces, such as {title}, is that value of the same row."));
                }
            }
            Tag::Video { id, title, poster, load, .. } => {
                let how = match load {
                    webcraft_model::VideoLoad::Player => tr("a plain player, loaded with the page"),
                    webcraft_model::VideoLoad::PosterFirst => tr("poster first, loaded when the reader asks"),
                };
                ui.label(format!("{}: {id}", tr("YouTube video")));
                ui.label(format!("{}: {title}", tr("Title")));
                ui.label(format!("{}: {how}", tr("Loads")));
                if let Some(poster) = poster {
                    ui.label(format!("{}: {poster}", tr("Poster")));
                }
                if ui.button(tr("Change the video…")).tip(tr("Opens a window to change the video's address, title or loading.")).clicked() {
                    edits.push(Edit::ChangeVideo);
                }
            }
            Tag::Media { .. } => media_fields::fields(ui, state, element, facts.lang, edits),
            // A carousel's text is its label: screen readers say it, the page doesn't show it (§36.3).
            Tag::Carousel => {
                if let Some(text) = text_as_typed(state, ui, "label", tr("Label"), element.text.as_deref().unwrap_or_default(), 1) {
                    edits.push(Edit::Text((!text.is_empty()).then_some(text), state.group));
                }
                ui.label(tr("Screen readers say the label; the page doesn't show it. Name what the slides are, such as Projects."));
            }
            Tag::A { href } => link_fields(ui, state, facts, href, edits),
            Tag::Form { .. } | Tag::Label { .. } | Tag::Input { .. } | Tag::Textarea { .. } | Tag::Select { .. } | Tag::SelectOption { .. } => {
                form_fields::fields(ui, state, facts, edits)
            }
            Tag::Hole { .. } | Tag::Total { .. } | Tag::Repeat { .. } | Tag::MonthGrid { .. } => data_fields::fields(ui, state, facts, edits),
            Tag::Served { part } => {
                ui.label(tr("The server draws this part. Its fields and its words are fixed, so what a person types there goes nowhere else."));
                for line in webcraft_catalogue::get(part.id()).map(|i| webcraft_catalogue::words::protection_lines(&i.entry)).unwrap_or_default() {
                    ui.label(line);
                }
            }
            Tag::Th { scope } => {
                let heads = [tr("A column"), tr("A row")];
                let selected = usize::from(*scope == Scope::Row);
                if let Some(picked) = radios(ui, tr("Heads"), tr("Says whether this cell heads a column or a row."), &heads, selected) {
                    edits.push(Edit::Heads(if picked == 0 { Scope::Col } else { Scope::Row }));
                }
            }
            _ => {}
        }
    });
}

/// The versions of the site, the site itself first, each as its id and the words that name it; none when the site has no mirrors.
pub(crate) fn versions(site: &webcraft_model::Site) -> Vec<(String, String)> {
    if site.mirrors.is_empty() {
        return Vec::new();
    }
    let mut out = vec![(webcraft_model::MAIN.to_owned(), tr("The site").to_owned())];
    out.extend(site.mirrors.iter().map(|m| (m.id.clone(), mirror_label(m))));
    out
}

/// What a mirror is called in the editor: its name and id, or its id alone.
pub(crate) fn mirror_label(mirror: &webcraft_model::Mirror) -> String {
    match &mirror.name {
        Some(name) => format!("{} ({})", name, mirror.id),
        None => mirror.id.clone(),
    }
}

/// "Shown on" (WC-34b, `docs/design.md` §26): a check box for the site and for each mirror, only when the site has mirrors. Every box
/// ticked is written as no list at all; the last ticked box can't be cleared, since an element is shown somewhere.
fn shown_on_group(ui: &mut Ui, facts: &Facts, versions: &[(String, String)], edits: &mut Vec<Edit>) {
    if versions.is_empty() {
        return;
    }
    let element = facts.element;
    let shown: Vec<bool> = versions.iter().map(|(id, _)| element.shows_on(id)).collect();
    let count = shown.iter().filter(|s| **s).count();
    group(ui, tr("Shown on"), |ui| {
        for (i, (_, label)) in versions.iter().enumerate() {
            let mut ticked = shown.get(i).copied().unwrap_or(true);
            let last = ticked && count == 1;
            let tip = if last {
                tr("This part is shown only here; tick another version before clearing this one.")
            } else {
                tr("Whether this version of the site shows this part and everything inside it.")
            };
            let response = ui.add_enabled(!last, egui::Checkbox::new(&mut ticked, label.as_str())).tip(tip);
            if response.changed() {
                let mut now = shown.clone();
                if let Some(slot) = now.get_mut(i) {
                    *slot = ticked;
                }
                let on: Vec<String> = if now.iter().all(|s| *s) {
                    Vec::new()
                } else {
                    versions.iter().zip(&now).filter(|(_, s)| **s).map(|((v, _), _)| v.clone()).collect()
                };
                edits.push(Edit::ShownOn(on));
            }
        }
    });
}

/// "Shared part" (`docs/design.md` §40): whether other pages have this too, and a button to share it or to stop.
fn shared_group(ui: &mut Ui, state: &mut PropertiesState, standing: &Standing, edits: &mut Vec<Edit>) {
    group(ui, tr("Shared part"), |ui| {
        ui.label(shared_part::sentence(standing));
        if let Standing::Copy(name, _) = standing
            && let Some(name) = text_on_leave(state, ui, "part", tr("Shared as"), name, true).commit
        {
            edits.push(Edit::PartName(name));
        }
        if shared_part::button(ui, standing) {
            edits.push(Edit::Share(matches!(standing, Standing::Own(_))));
        }
    });
}

/// "Who may change this": the designer's own choice for the selected part, once the site is handed over. It is a command of the
/// designer's (`SetRole`, with the designer's say-so), built by the window and by nothing else.
fn who_group(ui: &mut Ui, state: &mut PropertiesState, facts: &Facts, handed_over: bool, edits: &mut Vec<Edit>) {
    let element = facts.element;
    group(ui, tr("Who may change this"), |ui| {
        let names = crate::handover::who_names();
        let order = crate::handover::who_order();
        let selected = order.iter().position(|w| *w == element.role).unwrap_or(0);
        let mut with_inside = !state.who_alone;
        if let Some(picked) =
            radios(ui, tr("Who may change this part"), tr("Sets who may change this part once the site is handed over."), &names, selected)
        {
            edits.push(Edit::Who(order[picked], with_inside));
        }
        if !element.children.is_empty()
            && ui
                .checkbox(&mut with_inside, tr("Include everything inside it"))
                .tip(tr("Applies the choice above to every part inside this one too."))
                .changed()
        {
            state.who_alone = !with_inside;
        }
        note(
            ui,
            if handed_over {
                tr("The site is handed over, so this is in force.")
            } else {
                tr("This takes effect when the site is handed over (Site, Hand over…).")
            },
        );
    });
}

impl App {
    /// The Properties area in simple mode: the words of the selected part, a picture's description (and a way to replace it)
    /// or a link's words and address, and nothing about layout, size or style. A part that is locked, or whose words aren't
    /// the client's to change, is greyed out with the reason beside it.
    fn simple_properties(&mut self, ui: &mut Ui) {
        use webcraft_edit::guide::{Change, change_of, label};
        self.props.live_focus = false;
        let selected = self.doc.selection().cloned();
        let element = selected.as_ref().and_then(|path| self.doc.open_page().and_then(|page| element_at(&page.body, path))).cloned();
        let (Some(path), Some(element)) = (selected, element) else {
            ui.label(tr("Select a part of the page to change its words, pictures and links."));
            return;
        };
        self.props.sync(self.generation, &path, None);
        let pages: Vec<(String, String)> = self.doc.site().pages.iter().map(|p| (p.slug.clone(), p.title.clone())).collect();
        let open_slug = self.doc.open_page().map(|p| p.slug.clone()).unwrap_or_default();
        let change = change_of(self.doc.site(), &element);
        let designer = self.designer_name();
        let facts = Facts {
            element: &element,
            breakpoints: &[],
            pages: &pages,
            open_slug: &open_slug,
            scope: None,
            tag_fits: &[],
            control_ids: &[],
            form_flows: &[],
            is_search: false,
            sealed_flows: &[],
            island_scripts: None,
            lang: "",
            data: None,
        };
        let mut edits = Vec::new();
        let state = &mut self.props;
        ScrollArea::vertical().animated(!self.still).auto_shrink([false, false]).show(ui, |ui| {
            group(ui, tr("This part"), |ui| {
                ui.label(label(&element));
                match change {
                    Change::Nothing => note(
                        ui,
                        &format!("{} {designer} {}", tr("This part is locked. It is part of the design"), tr("made; ask them to change it.")),
                    ),
                    Change::WordsAndPictures => note(ui, tr("You can change its words, pictures and links, not how it looks.")),
                    Change::Anything => {}
                }
                let enabled = change != Change::Nothing;
                ui.add_enabled_ui(enabled, |ui| {
                    let island = matches!(element.tag, Tag::Island { .. });
                    let mut any = false;
                    if !matches!(element.tag, Tag::Img { .. }) && !island && webcraft_model::may_have_text(&element.tag) {
                        any = true;
                        if let Some(text) = text_as_typed(state, ui, "text", tr("Words"), element.text.as_deref().unwrap_or_default(), 3) {
                            edits.push(Edit::Text((!text.is_empty()).then_some(text), state.group));
                        }
                    }
                    match &element.tag {
                        Tag::Img { alt, .. } => {
                            any = true;
                            alt_fields(ui, state, alt, &mut edits);
                            if ui.button(tr("Replace picture…")).tip(tr("Opens a window to choose another picture for this part.")).clicked() {
                                edits.push(Edit::ReplacePicture);
                            }
                        }
                        Tag::A { href } => {
                            any = true;
                            link_fields(ui, state, &facts, href, &mut edits);
                        }
                        _ => {}
                    }
                    if !any {
                        note(ui, tr("This part has no words of its own. Select a heading, paragraph, picture or link inside it."));
                    }
                });
            });
            crate::narrow::keep_field_in_view(ui);
        });
        for edit in edits {
            match edit {
                Edit::ReplacePicture => {
                    if let Err(why) = self.open_picture(&path, false) {
                        self.status = why;
                    }
                }
                edit => self.run(&path, edit),
            }
        }
    }
}

/// Who may see the open page (WC-24d): anyone, signed-in people, or a role by name. While the site has no way to sign in the choice
/// is there but greyed out, and the words say what to do first.
fn page_access_group(ui: &mut Ui, page: &PageFacts, edits: &mut Vec<PageEdit>) {
    group(ui, tr("Who may see this page"), |ui| {
        let list = crate::pick::entries(&page.who);
        let picked = ui
            .add_enabled_ui(page.signing_in, |ui| {
                let (response, picked) =
                    crate::pick::Pick::new("webcraft-page-access", tr("Who may see this page"), &list, page.who_at).headed().show(ui);
                let _ = response.tip(tr("Chooses who may open this page: everyone, or only people who sign in."));
                picked
            })
            .inner;
        if !page.signing_in {
            note(ui, tr("Add a way to sign in first"));
        }
        if let Some(selected) = picked {
            edits.push(PageEdit::Access(selected));
        }
        if !page.shown.is_empty() || page.item.is_some() {
            let mut entries = vec![(tr("Nothing: an ordinary page").to_owned(), None)];
            entries.extend(page.shown.iter().map(|name| (name.clone(), Some(name.clone()))));
            let tip = tr("Makes this the page that each row of a collection opens on, with that row's values.");
            if let Some(item) = data_fields::choose(ui, "webcraft-page-item", tr("Shows one row of"), tip, entries, &page.item) {
                edits.push(PageEdit::Item(item));
            }
        }
    });
}

/// The open page's own section: the code around its content, with the syntax it is written in (or
/// none) and the source.
fn page_code_group(ui: &mut Ui, state: &mut PropertiesState, page: &PageFacts, edits: &mut Vec<PageEdit>) {
    group(ui, tr("Page code"), |ui| {
        note(
            ui,
            tr(
                "The text around this page's content in a framework's file, kept as it is. The line with the marker is where the page's content goes.",
            ),
        );
        // HTML islands are elements only, so the page's code can't be HTML.
        let syntaxes: Vec<IslandSyntax> = IslandSyntax::ALL.into_iter().filter(|syntax| syntax.for_page()).collect();
        let mut entries = vec![tr("None")];
        entries.extend(syntaxes.iter().map(|syntax| tags::syntax_name(*syntax)));
        let before = page.code.as_ref().and_then(|c| syntaxes.iter().position(|s| *s == c.syntax)).map_or(0, |at| at.saturating_add(1));
        let list = crate::pick::entries(&entries);
        let focus = std::mem::take(&mut state.focus_page_syntax);
        let (response, picked) = crate::pick::Pick::new("webcraft-page-code-syntax", tr("Page code syntax"), &list, before).focus(focus).show(ui);
        let _ = response.tip(tr("Chooses the framework syntax the code around this page is written in."));
        if let Some(selected) = picked {
            edits.push(PageEdit::Syntax(selected.checked_sub(1).and_then(|at| syntaxes.get(at)).copied()));
        }
        if let Some(code) = &page.code {
            ui.label(format!("{}: {}", tr("The marker line"), code.syntax.marker()));
            if let Some(typed) = code_field(state, ui, "page-code", tr("Page code source"), &Owner::Page(page.index), &code.source) {
                edits.push(PageEdit::Source(typed, state.group));
            }
        }
    });
}

fn alt_fields(ui: &mut Ui, state: &mut PropertiesState, alt: &Alt, edits: &mut Vec<Edit>) {
    let Some(path) = state.context.as_ref().map(|c| c.1.clone()) else { return };
    let decorative = matches!(alt, Alt::Decorative);
    if let Alt::Text(text) = alt
        && !text.is_empty()
    {
        state.alt = Some((path.clone(), text.clone()));
    }
    let current = match alt {
        Alt::Text(text) => text.as_str(),
        Alt::Decorative => "",
    };
    let typed = text_on_leave(state, ui, "alt", tr("Alt text"), current, !decorative);
    if let Some(text) = typed.commit {
        let text = text.trim().to_owned();
        if text.is_empty() {
            edits.push(Edit::Say(tr("Write what the image shows, or keep it decorative.").to_owned()));
        } else {
            edits.push(Edit::Alt(Alt::Text(text)));
        }
    }
    let mut ticked = decorative;
    if ui
        .checkbox(&mut ticked, tr("Decorative"))
        .tip(tr("Marks the image as only decoration, so screen readers skip it and it needs no alt text."))
        .changed()
    {
        if ticked {
            edits.push(Edit::Alt(Alt::Decorative));
        } else {
            let remembered = state.alt.as_ref().filter(|(at, _)| *at == path).map(|(_, text)| text.clone());
            match remembered {
                Some(text) => edits.push(Edit::Alt(Alt::Text(text))),
                None => edits.push(Edit::Say(tr("Write what the image shows, or keep it decorative.").to_owned())),
            }
        }
    }
}

fn link_fields(ui: &mut Ui, state: &mut PropertiesState, facts: &Facts, href: &Href, edits: &mut Vec<Edit>) {
    let first = |links: Option<Vec<(String, Href)>>| links.and_then(|l| l.into_iter().next()).map(|(_, href)| href);
    // Each kind of place it can go, with where a link of that kind first goes. The two that the site's data fills in are there when it has some.
    let mut kinds = vec![(tr("A page of this site"), Href::Page(facts.open_slug.to_owned())), (tr("An address"), Href::Url(String::new()))];
    let data = [
        (tr("The page of one row"), first(facts.data.map(data_fields::Data::row_links))),
        (tr("An address that a row holds"), first(facts.data.map(data_fields::address_links))),
    ];
    kinds.extend(data.into_iter().filter_map(|(words, first)| Some((words, first?))));
    let same = |a: &Href| std::mem::discriminant(a) == std::mem::discriminant(href);
    let selected = kinds.iter().position(|(_, first)| same(first)).unwrap_or(kinds.len());
    let answers: Vec<&str> = kinds.iter().map(|(words, _)| *words).collect();
    if let Some(picked) = radios(ui, tr("Goes to"), tr("Says whether the link goes to a page of this site or to an address."), &answers, selected)
        && let Some((_, to)) = kinds.get(picked)
    {
        edits.push(Edit::Href(to.clone()));
    }
    match href {
        Href::Page(slug) => {
            let mut pages: Vec<(&str, &str)> = facts.pages.iter().map(|(slug, title)| (slug.as_str(), title.as_str())).collect();
            // A link to a page that is gone still shows where it points.
            if !pages.iter().any(|(page, _)| page == slug) {
                pages.push((slug, slug));
            }
            let before = pages.iter().position(|(page, _)| page == slug).unwrap_or(0);
            let labels: Vec<&str> = pages.iter().map(|(_, label)| *label).collect();
            let list = crate::pick::entries(&labels);
            let (response, picked) = crate::pick::Pick::new("webcraft-page", tr("Page"), &list, before).show(ui);
            let _ = response.tip(tr("Chooses the page of this site that the link goes to."));
            if let Some(chosen) = picked
                && let Some((page, _)) = pages.get(chosen)
            {
                edits.push(Edit::Href(Href::Page((*page).to_owned())));
            }
        }
        Href::Hole(_) | Href::Row { .. } => {
            if let Some(to) = facts.data.and_then(|data| data_fields::link_choice(ui, data, href)) {
                edits.push(Edit::Href(to));
            }
        }
        Href::Url(url) => {
            let typed = text_on_leave(state, ui, "url", tr("Address"), url, true);
            if let Some(text) = typed.commit {
                if runs_code(&text) {
                    state.url_refused = true;
                } else {
                    state.url_refused = false;
                    edits.push(Edit::Href(Href::Url(text)));
                }
            }
            if typed.focused {
                state.url_refused = false;
            }
            if (typed.focused && runs_code(&typed.text)) || state.url_refused {
                note(ui, tr("Export refuses links that run code."));
            }
        }
    }
}

/// The "Drawn at" group of a box in a drawing: its X, Y, Width and Height, so it can be placed
/// without dragging. Each field is a typing group, so a stay in one is one undo step.
fn drawn_group(ui: &mut Ui, state: &mut PropertiesState, facts: &Facts, edits: &mut Vec<Edit>) {
    let Some(drawn) = &facts.element.drawn else { return };
    group(ui, tr("Drawn at"), |ui| {
        note(ui, tr("In pixels, from the drawing's top-left corner."));
        let fields = [
            ("drawn-x", tr("Drawn X"), drawn.x, -MAX_DRAWN..=MAX_DRAWN),
            ("drawn-y", tr("Drawn Y"), drawn.y, -MAX_DRAWN..=MAX_DRAWN),
            ("drawn-width", tr("Drawn width"), drawn.w, 1.0..=MAX_PX),
            ("drawn-height", tr("Drawn height"), drawn.h, 1.0..=MAX_PX),
        ];
        for (side, (key, label, value, range)) in fields.into_iter().enumerate() {
            if let Some(value) = ui.horizontal(|ui| number(state, ui, key, label, value, range, true)).inner {
                let mut rect = drawn.clone();
                match side {
                    0 => rect.x = value,
                    1 => rect.y = value,
                    2 => rect.w = value,
                    _ => rect.h = value,
                }
                edits.push(Edit::Drawn(rect, state.group));
            }
        }
    });
}

fn layout_group(ui: &mut Ui, state: &mut PropertiesState, facts: &Facts, edits: &mut Vec<Edit>) {
    group(ui, tr("Layout"), |ui| {
        let layout = facts.layout();
        let kinds = [tr("In normal flow"), tr("In a row or column"), tr("In a grid"), tr("Drawn (not laid out)")];
        let kind = match layout {
            Layout::Flow => 0,
            Layout::Stack(_) => 1,
            Layout::Grid(_) => 2,
            Layout::Free => 3,
        };
        // A drawing is offered under "All widths" (it has no layout at a breakpoint), and listed
        // whenever the element already is one.
        let shown = if kind == 3 || facts.scope.is_none() { kinds.len() } else { 3 };
        match radios(
            ui,
            tr("Arrange children"),
            tr("Chooses how the parts inside this one are laid out."),
            kinds.get(..shown).unwrap_or_default(),
            kind,
        ) {
            Some(3) => edits.push(Edit::MakeDrawing),
            Some(picked) => edits.push(Edit::Layout(Box::new(move |layout| *layout = switch(layout, picked)))),
            None => {}
        }
        if kind == 3 {
            let button = ui.button(tr("Lay out…")).tip_command(tr("Works out a tidy layout for the drawn boxes."), crate::commands::EDIT_LAY_OUT);
            if std::mem::take(&mut state.focus_lay_out) {
                button.request_focus();
            }
            if button.clicked() {
                edits.push(Edit::LayOut);
            }
        }
        match &layout {
            Layout::Flow | Layout::Free => {}
            Layout::Stack(stack) => stack_fields(ui, state, stack, edits),
            Layout::Grid(grid) => grid_fields(ui, state, grid, edits),
        }
        note(ui, &facts.source(Field::Layout));
        if facts.scope.is_some() {
            clear_button(ui, facts, Field::Layout, tr("layout"), edits);
        }
    });
}

/// The layout of another kind, keeping the gap and padding the two have in common.
fn switch(layout: &Layout, kind: usize) -> Layout {
    let (gap, padding) = match layout {
        Layout::Flow | Layout::Free => (0.0, [0.0; 4]),
        Layout::Stack(s) => (s.gap, s.padding),
        Layout::Grid(g) => (g.gap, g.padding),
    };
    match (kind, layout) {
        (0, _) => Layout::Flow,
        (1, Layout::Stack(_)) | (2, Layout::Grid(_)) => layout.clone(),
        (1, _) => Layout::Stack(Stack { gap, padding, ..Stack::default() }),
        _ => Layout::Grid(Grid { columns: vec![Track::Fr(1.0)], gap, padding }),
    }
}

fn stack_fields(ui: &mut Ui, state: &mut PropertiesState, stack: &Stack, edits: &mut Vec<Edit>) {
    let directions = [tr("Row"), tr("Column")];
    if let Some(picked) = radios(
        ui,
        tr("Direction"),
        tr("Puts the parts side by side in a row, or one under another in a column."),
        &directions,
        usize::from(stack.direction == Direction::Column),
    ) {
        let direction = if picked == 0 { Direction::Row } else { Direction::Column };
        edits.push(stack_edit(move |s| s.direction = direction));
    }
    gap_field(ui, state, stack.gap, edits);
    let mut wrap = stack.wrap;
    if ui.checkbox(&mut wrap, tr("Wrap")).tip(tr("Lets parts move to the next line when they do not fit.")).changed() {
        edits.push(stack_edit(move |s| s.wrap = wrap));
    }
    padding_fields(ui, state, stack.padding, edits);
    let main = [tc("alignment", "Start"), tr("Centre"), tc("alignment", "End"), tr("Space between")];
    let main_values = [Align::Start, Align::Center, Align::End, Align::SpaceBetween];
    let selected = main_values.iter().position(|a| *a == stack.main).unwrap_or(0);
    if let Some(picked) = radios(ui, tr("Align along"), tr("Sets how the parts sit along the direction of the stack."), &main, selected)
        .and_then(|at| main_values.get(at).copied())
    {
        edits.push(stack_edit(move |s| s.main = picked));
    }
    let cross = [tc("alignment", "Start"), tr("Centre"), tc("alignment", "End"), tr("Stretch")];
    let cross_values = [Align::Start, Align::Center, Align::End, Align::Stretch];
    let selected = cross_values.iter().position(|a| *a == stack.cross).unwrap_or(0);
    if let Some(picked) = radios(ui, tr("Align across"), tr("Sets how the parts sit across the direction of the stack."), &cross, selected)
        .and_then(|at| cross_values.get(at).copied())
    {
        edits.push(stack_edit(move |s| s.cross = picked));
    }
}

fn grid_fields(ui: &mut Ui, state: &mut PropertiesState, grid: &Grid, edits: &mut Vec<Edit>) {
    let typed = text_on_leave(state, ui, "columns", tr("Columns"), &columns::format(&grid.columns), true);
    if let Some(text) = typed.commit {
        match columns::parse(&text) {
            Ok(tracks) => {
                state.columns_error = None;
                edits.push(Edit::Layout(Box::new(move |layout| {
                    if let Layout::Grid(grid) = layout {
                        grid.columns = tracks;
                    }
                })));
            }
            Err(why) => state.columns_error = Some(why),
        }
    }
    if typed.focused {
        state.columns_error = None;
    }
    let shown = if typed.focused { columns::parse(&typed.text).err() } else { state.columns_error.clone() };
    if let Some(why) = shown {
        note(ui, &columns_message(&why));
    }
    gap_field(ui, state, grid.gap, edits);
    padding_fields(ui, state, grid.padding, edits);
}

/// What is wrong with the text of a Columns field, as a sentence.
fn columns_message(why: &ColumnsError) -> String {
    match why {
        ColumnsError::Empty => tr("Write at least one column, like 1fr.").to_owned(),
        ColumnsError::TooMany => tr("A grid can have at most 12 columns.").to_owned(),
        ColumnsError::BadSize(word) => {
            let mut text = String::new();
            text.push(LEFT_QUOTE);
            text.push_str(word);
            text.push(RIGHT_QUOTE);
            text.push(' ');
            text.push_str(tr("isn't a column size. Use fr, px or auto."));
            text
        }
    }
}

/// An edit to the stack of a layout that is one (a layout of another kind is left alone).
fn stack_edit(change: impl FnOnce(&mut Stack) + 'static) -> Edit {
    Edit::Layout(Box::new(move |layout| {
        if let Layout::Stack(stack) = layout {
            change(stack);
        }
    }))
}

fn gap_field(ui: &mut Ui, state: &mut PropertiesState, gap: f64, edits: &mut Vec<Edit>) {
    let changed = ui.horizontal(|ui| number(state, ui, "gap", tr("Gap"), gap, 0.0..=MAX_PX, true)).inner;
    if let Some(gap) = changed {
        edits.push(Edit::Layout(Box::new(move |layout| match layout {
            Layout::Stack(s) => s.gap = gap,
            Layout::Grid(g) => g.gap = gap,
            Layout::Flow | Layout::Free => {}
        })));
    }
}

fn padding_fields(ui: &mut Ui, state: &mut PropertiesState, padding: [f64; 4], edits: &mut Vec<Edit>) {
    let sides = [
        ("padding-top", tr("Padding top")),
        ("padding-right", tr("Padding right")),
        ("padding-bottom", tr("Padding bottom")),
        ("padding-left", tr("Padding left")),
    ];
    for (side, (key, label)) in sides.into_iter().enumerate() {
        let changed = ui.horizontal(|ui| number(state, ui, key, label, padding.get(side).copied().unwrap_or(0.0), 0.0..=MAX_PX, true)).inner;
        if let Some(value) = changed {
            edits.push(Edit::Layout(Box::new(move |layout| {
                let padding = match layout {
                    Layout::Stack(s) => &mut s.padding,
                    Layout::Grid(g) => &mut g.padding,
                    Layout::Flow | Layout::Free => return,
                };
                if let Some(slot) = padding.get_mut(side) {
                    *slot = value;
                }
            })));
        }
    }
}

/// "Use smaller widths' value", for a field that the chosen width sets itself. Its name says which
/// field, so that the two buttons are told apart.
fn clear_button(ui: &mut Ui, facts: &Facts, field: Field, what: &'static str, edits: &mut Vec<Edit>) {
    let label = tr("Use smaller widths' value");
    let response = ui
        .add_enabled(facts.overridden(field), Button::new(label))
        .tip(tr("Removes the value set for this width, so the value of the smaller widths applies."));
    let name = format!("{} ({})", label, what);
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(name));
    if response.clicked() {
        edits.push(Edit::Clear(field));
    }
}

fn size_group(ui: &mut Ui, state: &mut PropertiesState, facts: &Facts, edits: &mut Vec<Edit>) {
    group(ui, tr("Size"), |ui| {
        if let Some(length) = length_fields(ui, state, "width", tr("Width"), tr("Width in px"), facts.width()) {
            edits.push(Edit::Width(length));
        }
        note(ui, &facts.source(Field::Width));
        if facts.scope.is_some() {
            clear_button(ui, facts, Field::Width, tr("width"), edits);
        }
        if let Some(length) = length_fields(ui, state, "height", tr("Height"), tr("Height in px"), facts.element.height) {
            edits.push(Edit::Height(length));
        }
        note(ui, tr("Same at every width."));
    });
}

/// A size: how it is decided (Natural size, Fill, Fixed, Fill up to) and, for the last two, the
/// number of px. Returns the new size.
fn length_fields(
    ui: &mut Ui,
    state: &mut PropertiesState,
    key: &'static str,
    label: &'static str,
    px_label: &'static str,
    current: Length,
) -> Option<Length> {
    let kinds = [tr("Natural size"), tc("size", "Fill"), tr("Fixed"), tr("Fill up to")];
    let (kind, px) = match current {
        Length::Auto => (0, None),
        Length::Fill => (1, None),
        Length::Px(n) => (2, Some(n)),
        Length::Max(n) => (3, Some(n)),
    };
    let list = crate::pick::entries(&kinds);
    let (response, picked) = crate::pick::Pick::new(("webcraft-length", key), label, &list, kind).show(ui);
    let _ = response.tip(length_tip(key));
    let mut result = None;
    if let Some(selected) = picked {
        let n = px.unwrap_or(SIZE_START);
        result = Some(match selected {
            0 => Length::Auto,
            1 => Length::Fill,
            2 => Length::Px(n),
            _ => Length::Max(n),
        });
    }
    if let Some(n) = px
        && let Some(value) = ui.horizontal(|ui| number(state, ui, key, px_label, n, 0.0..=MAX_PX, true)).inner
    {
        result = Some(if kind == 2 { Length::Px(value) } else { Length::Max(value) });
    }
    result
}

fn style_group(ui: &mut Ui, state: &mut PropertiesState, facts: &Facts, site: &Site, mode: Mode, edits: &mut Vec<Edit>) {
    group(ui, tr("Style"), |ui| {
        note(ui, tr("Same at every width."));
        let style = &facts.element.style;
        let background = Picker { key: "background", label: tr("Background"), site, mode, current: style.background.as_ref(), none: true };
        let picked = paint_picker(ui, &mut state.pickers, &background);
        if let Some(paint) = picked.change {
            edits.push(Edit::Style(Box::new(move |s| s.background = paint)));
        }
        edits.extend(picked.refusal.map(Edit::Say));
        let text = Picker { key: "color", label: tr("Text colour"), site, mode, current: style.color.as_ref(), none: true };
        let picked = paint_picker(ui, &mut state.pickers, &text);
        if let Some(paint) = picked.change {
            edits.push(Edit::Style(Box::new(move |s| s.color = paint)));
        }
        edits.extend(picked.refusal.map(Edit::Say));
        let default = style.font_size.is_none();
        let size = style.font_size.unwrap_or(FONT_START);
        if let Some(value) = ui.horizontal(|ui| number(state, ui, "font-size", tr("Font size"), size, FONT_PX, !default)).inner {
            edits.push(Edit::Style(Box::new(move |s| s.font_size = Some(value))));
        }
        let mut ticked = default;
        if ui.checkbox(&mut ticked, tr("Default")).tip(tr("Uses the usual text size instead of one set for this part.")).changed() {
            edits.push(Edit::Style(Box::new(move |s| s.font_size = if ticked { None } else { Some(FONT_START) })));
        }
    });
}

/// What a field that applies when it is left does, by its key.
fn leave_tip(key: &str) -> &'static str {
    match key {
        "alt" => tr("Words that say what the image shows, for people who cannot see it."),
        "url" => tr("The web address the link goes to."),
        "part" => tr("What this shared part is called in Insert… and in the site's file: small letters, digits and -."),
        "columns" => tr("The width of each column, like 1fr 2fr or 200px auto."),
        "form-action" => tr("The path the form sends what people fill in to."),
        "field-name" => tr("The name the field\'s value is sent under."),
        "field-id" => tr("A name that a label can point at to describe this field."),
        "field-placeholder" => tr("A hint shown in the empty field."),
        "field-value" => tr("The value the field starts with, or sends when chosen."),
        "field-lines" => tr("The text the field starts with. Enter starts a new line; Tab leaves the field and keeps it."),
        "field-min" => tr("The lowest value the field accepts."),
        "field-max" => tr("The highest value the field accepts."),
        "option-value" => tr("The value sent when a reader chooses this choice."),
        "media-files" => tr("The files it plays, one path in the site's folder to a line, like media/talk.mp4."),
        "media-poster" => tr("A picture in the site's folder shown before the video plays, like media/talk.jpg."),
        "media-transcript" => tr("Where the words are written out: a page of this site, like /talk-transcript, or a file in its folder."),
        k if k.starts_with("track-file") => tr("The track's WebVTT file in the site's folder, like media/talk.en.vtt."),
        k if k.starts_with("track-lang") => tr("The language of the track, as a short code like en or fr-CA."),
        k if k.starts_with("track-label") => tr("What the player calls the track in its menu, like English."),
        _ => tr("Sets this property of the selected part."),
    }
}

/// What a field that applies as you type does, by its key.
fn typed_tip(key: &str) -> &'static str {
    match key {
        "name" => tr("The name of this part in the layer list. Readers do not see it."),
        "markdown" => tr("The Markdown this part shows, kept as you write it: headings, lists, links, tables and more."),
        "media-title" => tr("What the audio or video is called: shown under it, and said to people who can't see it."),
        _ => tr("The words this part shows on the page."),
    }
}

/// What a code field holds, by its key.
fn code_tip(key: &str) -> &'static str {
    match key {
        "island" => tr("The code of this island, kept exactly as you write it."),
        _ => tr("The code around this page\'s content, kept exactly as you write it."),
    }
}

/// What a number field sets, by its key.
fn number_tip(key: &str) -> &'static str {
    match key {
        "drawn-x" => tr("How far the box is from the left edge of the drawing, in pixels."),
        "drawn-y" => tr("How far the box is from the top edge of the drawing, in pixels."),
        "drawn-width" => tr("How wide the box is, in pixels."),
        "drawn-height" => tr("How tall the box is, in pixels."),
        "gap" => tr("The space between the parts inside, in pixels."),
        "padding-top" => tr("The space between the top edge and the parts inside, in pixels."),
        "padding-right" => tr("The space between the right edge and the parts inside, in pixels."),
        "padding-bottom" => tr("The space between the bottom edge and the parts inside, in pixels."),
        "padding-left" => tr("The space between the left edge and the parts inside, in pixels."),
        "width" => tr("The width of this part, in pixels."),
        "height" => tr("The height of this part, in pixels."),
        "font-size" => tr("The size of the text, in pixels."),
        "line-height" => tr("How tall each line is, against the size of the letters: 1.5 is half as much again."),
        "letter-spacing" => tr("How far apart the letters are, against their size: 0.1 is a tenth of it."),
        _ => tr("A number, in pixels."),
    }
}

/// What the choice of a size does, by its key.
fn length_tip(key: &str) -> &'static str {
    match key {
        "width" => tr("Chooses how the width is decided: by the content, to fill the room, fixed, or filling up to a limit."),
        _ => tr("Chooses how the height is decided: by the content, to fill the room, fixed, or filling up to a limit."),
    }
}
