//! What an agent's tool call does in the open window (`docs/design.md` §11.2, WC-11b).
//!
//! [`App::control`] takes a tool's name and its arguments as JSON and answers with JSON or one
//! sentence. It is a plain function of the editor: no socket, no thread, no file. The desktop app
//! hands it each request that arrives on craft-control's loopback channel, on the window's own
//! thread, so a tool runs exactly as the person's own command would. There is one judge: changes
//! go through [`App::apply`] to `Document::apply`, the same call the menus and the panels make, and
//! what fits where is answered by the same trial the Insert menu uses. Nothing here opens, saves,
//! exports or imports a file, and no argument is a file path (a `path` is the child indices of an
//! element, as in the commands).
//!
//! Every change an agent makes is said in the status line, which is a live region, so the person
//! is told what happened, and is one undo step per command like any other change.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use webcraft_edit::{Command, Document, ElementPath};
use webcraft_model::Element;

use crate::fits::{Answers, Where};
use crate::layers::{children_at, element_at, excerpt, tag_name};
use crate::{App, canvas, tags, tr};

/// The most commands one `apply` takes. A longer list is refused whole.
pub const MAX_COMMANDS: usize = 500;

/// The tools the window answers, in the order the README lists them. The three of the rated catalogue (WC-17b) come last.
/// Of the ones before them, the last eleven speak in the client's terms
/// (`docs/design.md` §14.6, WC-16e). None of them sets `designer`, hands over or takes back, sets a role, goes live, puts a
/// version back, or names a file: `ask_to_publish` and `ask_to_put_back` only raise the window's own question, and
/// `replace_picture` opens a picker the person uses.
pub const TOOLS: [&str; 26] = [
    "outline",
    "get_element",
    "apply",
    "undo",
    "redo",
    "select",
    "check",
    "fits",
    "page_html",
    "review_notes",
    "accept_note",
    "dismiss_note",
    "pages",
    "find",
    "change_text",
    "replace_picture",
    "add_section_like",
    "make_draft",
    "ask_to_publish",
    "publish_status",
    "ask_to_put_back",
    "versions",
    "site_guide",
    "list_widgets",
    "insert_widget",
    "site_rating",
];

/// The arguments of a tool that takes none.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

/// The arguments of `outline` and `page_html`: a page by its number, or the open page.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageArgs {
    page: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ElementArgs {
    page: Option<usize>,
    path: ElementPath,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ApplyArgs {
    commands: Vec<Command>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SelectArgs {
    page: Option<usize>,
    path: Option<ElementPath>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FitsArgs {
    path: Option<ElementPath>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindArgs {
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeTextArgs {
    page: Option<usize>,
    path: ElementPath,
    text: Option<String>,
    href: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartArgs {
    page: Option<usize>,
    path: ElementPath,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskPublishArgs {
    draft: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskPutBackArgs {
    version: String,
}

/// One element as the client's tools tell of it: where it is, what to call it, what kind of thing it is, its words, and what
/// may be changed about it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Part {
    path: ElementPath,
    name: String,
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    /// A picture's description.
    #[serde(skip_serializing_if = "Option::is_none")]
    alt: Option<String>,
    /// Where a link goes: a page's name, or an address.
    #[serde(skip_serializing_if = "Option::is_none")]
    goes_to: Option<String>,
    /// `anything`, `words_and_pictures` or `nothing`.
    may_change: &'static str,
    children: Vec<Part>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PagesOut {
    pages: Vec<PageParts>,
    open_page: usize,
    truncated: bool,
    said: String,
}

#[derive(Serialize)]
struct PageParts {
    index: usize,
    slug: String,
    title: String,
    elements: Vec<Part>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    page: usize,
    slug: String,
    #[serde(flatten)]
    part: Part,
}

#[derive(Serialize)]
struct FindOut {
    count: usize,
    found: Vec<Found>,
    truncated: bool,
    said: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Outline {
    site: SiteInfo,
    pages: Vec<PageInfo>,
    open_page: usize,
    /// The page the elements are of.
    page: usize,
    selection: Option<ElementPath>,
    elements: Vec<Node>,
    /// The page has more elements than are listed.
    truncated: bool,
}

#[derive(Serialize)]
struct SiteInfo {
    name: String,
    lang: String,
}

#[derive(Serialize)]
struct PageInfo {
    index: usize,
    slug: String,
    title: String,
}

#[derive(Serialize)]
struct Node {
    path: ElementPath,
    tag: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    /// The part that pages share which this is a copy of: a change in it is a change on every page that has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    part: Option<String>,
    children: Vec<Node>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Applied {
    /// How many commands were applied: all of them, or the call is refused whole.
    applied: usize,
    selection: Option<ElementPath>,
    open_page: usize,
    said: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    /// Whether anything was undone (or redone): `false` when there was nothing to do.
    changed: bool,
    selection: Option<ElementPath>,
    open_page: usize,
    said: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Selected {
    open_page: usize,
    selection: Option<ElementPath>,
    said: String,
}

#[derive(Serialize)]
struct Problems {
    count: usize,
    problems: Vec<ProblemOut>,
}

#[derive(Serialize)]
struct ProblemOut {
    /// The slug of the page it is on.
    page: String,
    /// The element it is about; `null` when it is about the whole page.
    path: Option<ElementPath>,
    /// The sentence the Problems area shows.
    problem: String,
}

#[derive(Serialize)]
struct Fits {
    selection: Option<ElementPath>,
    /// What Insert offers, in the menu's order.
    insert: Vec<Choice>,
    /// Delete, Duplicate and the four moves; empty with nothing selected.
    element: Vec<Choice>,
    /// What the selected element can become; empty with nothing selected.
    tag: Vec<Choice>,
}

#[derive(Serialize)]
struct Choice {
    name: String,
    /// The HTML tag, where the choice is a tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<String>,
    fits: bool,
    /// For an Insert item that fits: `after` the selection, `inside` it, or `end` of the page.
    #[serde(skip_serializing_if = "Option::is_none")]
    place: Option<&'static str>,
    /// When it doesn't fit: the document's own sentence.
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PageHtml {
    /// The page's slug.
    page: String,
    html_file: String,
    html: String,
    css_file: &'static str,
    css: String,
}

/// The arguments of a call, or the sentence saying what is wrong with them.
pub(crate) fn arguments<T: DeserializeOwned>(params: &Value) -> Result<T, String> {
    let params = if params.is_null() { Value::Object(serde_json::Map::new()) } else { params.clone() };
    serde_json::from_value(params).map_err(|why| format!("{}: {why}", tr("The arguments aren't right")))
}

pub(crate) fn json(value: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|why| why.to_string())
}

/// A page's number within the site, or the sentence saying there is no such page.
fn page_index(doc: &Document, page: Option<usize>) -> Result<usize, String> {
    let index = page.unwrap_or_else(|| doc.page());
    if index < doc.site().pages.len() { Ok(index) } else { Err(format!("{} {index}", tr("There is no page number"))) }
}

/// The name a person gives `element`: its layer name, else its kind of tag in plain words.
fn name_of(element: &Element) -> String {
    if !element.name.is_empty() {
        return element.name.clone();
    }
    tags::kind_name(&element.tag).map_or_else(|| tag_name(&element.tag), str::to_owned)
}

/// The name of the element at `path` of the open page, or nothing when there is none.
fn name_at(doc: &Document, path: &[usize]) -> String {
    doc.open_page().and_then(|page| element_at(&page.body, path)).map(name_of).unwrap_or_default()
}

/// The name of the command, as `"command"` in its JSON (`setText`).
fn command_name(command: &Command) -> String {
    serde_json::to_value(command).ok().and_then(|v| v.get("command").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default()
}

/// What the status line says an agent's `command` did, worked out before it runs, from the
/// document as it is then.
fn says(doc: &Document, command: &Command) -> String {
    let of = |path: &[usize]| name_at(doc, path);
    match command {
        Command::Add { parent, index, element } => {
            let label = name_of(element);
            let before = index.checked_sub(1).and_then(|i| {
                let siblings = if parent.is_empty() {
                    doc.open_page().map(|p| p.body.as_slice())
                } else {
                    doc.open_page().and_then(|p| children_at(&p.body, parent))
                };
                siblings.and_then(|list| list.get(i)).map(name_of)
            });
            match (before, parent.is_empty()) {
                (Some(sibling), _) => format!("{}: {label} ({} {sibling})", tr("Added"), tr("after")),
                (None, false) => format!("{}: {label} ({} {})", tr("Added"), tr("inside"), of(parent)),
                (None, true) => format!("{}: {label}", tr("Added")),
            }
        }
        // The window refuses these from an agent; the status line names them for the case it is asked anyway.
        Command::AddThirdParty { .. } | Command::SetVideo { .. } => tr("Tried to change a video.").to_owned(),
        Command::Delete { path } => format!("{}: {}", tr("Deleted"), of(path)),
        Command::Duplicate { path } => format!("{}: {}", tr("Duplicated"), of(path)),
        Command::Move { path, .. } => format!("{}: {}", tr("Moved"), of(path)),
        Command::SetTag { path, .. } => format!("{} {}", tr("Changed the tag of"), of(path)),
        Command::SetName { path, name, .. } => format!("{} {} {} {name}", tr("Renamed"), of(path), tr("to")),
        Command::SetText { path, .. } => format!("{} {}", tr("Changed the text of"), of(path)),
        Command::SetIsland { path, .. } => format!("{} {}", tr("Changed the code of"), of(path)),
        Command::SetPageCode { page, .. } => {
            let title = doc.site().pages.get(*page).map(|p| p.title.clone()).unwrap_or_default();
            format!("{} {title}", tr("Changed the code of page"))
        }
        Command::SetLayout { path, .. } | Command::Unlayout { path, .. } | Command::ApplyProposal { path, .. } => {
            format!("{} {}", tr("Changed the layout of"), of(path))
        }
        Command::SetWidth { path, .. } | Command::SetHeight { path, .. } => format!("{} {}", tr("Changed the size of"), of(path)),
        Command::SetStyle { path, .. } | Command::SetOverride { path, .. } => format!("{} {}", tr("Changed the style of"), of(path)),
        Command::SetDrawn { path, .. } => format!("{} {}", tr("Moved or resized"), of(path)),
        Command::Draw { parent, .. } => format!("{} {}", tr("Drew a box in"), of(parent)),
        Command::AddPage { page, .. } => format!("{}: {}", tr("Added page"), page.title),
        Command::EditPage { title, .. } => format!("{}: {title}", tr("Changed page")),
        Command::RemovePage { index } => {
            let title = doc.site().pages.get(*index).map(|p| p.title.clone()).unwrap_or_default();
            format!("{}: {title}", tr("Removed page"))
        }
        Command::MovePage { .. } => tr("Moved a page.").to_owned(),
        Command::AddBreakpoint { .. } | Command::EditBreakpoint { .. } | Command::RemoveBreakpoint { .. } => {
            tr("Changed the breakpoints.").to_owned()
        }
        Command::AddToken { .. } | Command::EditToken { .. } | Command::RemoveToken { .. } | Command::SetTheme { .. } => {
            tr("Changed the colours.").to_owned()
        }
        Command::AddFont { .. } | Command::EditFont { .. } | Command::RemoveFont { .. } => tr("Changed the fonts.").to_owned(),
        Command::EditSite { .. } => tr("Changed the site's name or language.").to_owned(),
        Command::SetStyleIsland { .. } => tr("Changed the stylesheet code.").to_owned(),
        Command::SetProfile { .. } => tr("Changed the site's profile.").to_owned(),
        Command::AddMirror { .. } | Command::EditMirror { .. } | Command::RemoveMirror { .. } => tr("Changed the site's mirrors.").to_owned(),
        Command::SetShownOn { path, .. } => format!("{} {}", tr("Changed which mirrors show"), of(path)),
        Command::SetPart { path, .. } => format!("{} {}", tr("Changed which part is shared:"), of(path)),
        Command::SetCanaryDays { .. } => tr("Changed when the canary is called stale.").to_owned(),
        Command::SetIslandScripts { .. } => tr("Changed whether island scripts may run when served.").to_owned(),
        Command::SetSitemap { on: true } => tr("The site writes a sitemap.").to_owned(),
        Command::SetSitemap { on: false } => tr("The site writes no sitemap.").to_owned(),
        // Review marks and who may change what have no panel in the editor yet (WC-16); until they do,
        // an agent's change to one is only named.
        Command::SetReviewMark { path, .. } => format!("{} {}", tr("Changed the review mark of"), of(path)),
        Command::SetRole { .. } | Command::SetTokenRole { .. } | Command::SetHandover { .. } => tr("Changed who may change what.").to_owned(),
        Command::SetDesigner { .. } | Command::SetHandoverNote { .. } => tr("Changed who to ask or the note to the client.").to_owned(),
        // An agent's change to the backend is only named.
        Command::AddCollection { .. }
        | Command::RenameCollection { .. }
        | Command::RemoveCollection { .. }
        | Command::AddField { .. }
        | Command::RenameField { .. }
        | Command::RemoveField { .. }
        | Command::AddFlow { .. }
        | Command::RenameFlow { .. }
        | Command::RemoveFlow { .. }
        | Command::AddNode { .. }
        | Command::RenameNode { .. }
        | Command::RemoveNode { .. }
        | Command::WireInput { .. }
        | Command::SetNext { .. }
        | Command::SetStart { .. }
        | Command::SetField { .. }
        | Command::SetTrigger { .. }
        | Command::SetNodeKind { .. }
        | Command::SetComponent { .. }
        | Command::SetGrants { .. }
        | Command::InsertNode { .. }
        | Command::LiftNode { .. }
        | Command::MoveNode { .. }
        | Command::SealForm { .. }
        | Command::SetPageInputs { .. }
        | Command::SetPageItem { .. }
        | Command::SetPageFeed { .. }
        | Command::SetShownTo { .. }
        | Command::AddService { .. }
        | Command::RemoveService { .. }
        | Command::RenameService { .. }
        | Command::MoveToService { .. }
        | Command::SetFront { .. } => tr("Changed the backend.").to_owned(),
        // Sign-in is said as the Backend area says it (`signin.rs`).
        Command::AddProvider { .. }
        | Command::RemoveProvider { .. }
        | Command::SetProvider { .. }
        | Command::AddRole { .. }
        | Command::RemoveRole { .. }
        | Command::RenameRole { .. }
        | Command::KeepRoleApart { .. }
        | Command::SetFlowAccess { .. }
        | Command::SetPageAccess { .. } => {
            crate::signin::said(doc.site(), command).unwrap_or_else(|| tr("Changed who may sign in or see what.").to_owned())
        }
    }
}

/// "An agent: Added: Box (after Intro)", for one command or a few.
fn agent_said(told: &[String]) -> String {
    const SHOWN: usize = 3;
    let mut said = told.iter().take(SHOWN).cloned().collect::<Vec<_>>().join("; ");
    let more = told.len().saturating_sub(SHOWN);
    if more > 0 {
        said = format!("{said}; {more} {}", tr("more changes"));
    }
    format!("{}: {said}", tr("An agent"))
}

impl App {
    /// Runs the tool `method` with `params` on the open document, as the person's own command
    /// would run. The error is one sentence an agent can read. See the module docs; the tools are
    /// [`TOOLS`].
    pub fn control(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        match method {
            "outline" => self.tool_outline(params),
            "get_element" => self.tool_get_element(params),
            "apply" => self.tool_apply(params),
            "undo" => self.tool_history(params, true),
            "redo" => self.tool_history(params, false),
            "select" => self.tool_select(params),
            "check" => self.tool_check(params),
            "fits" => self.tool_fits(params),
            "page_html" => self.tool_page_html(params),
            "review_notes" => {
                let NoArgs {} = arguments(params)?;
                self.tool_review_notes()
            }
            "accept_note" => self.tool_accept_note(params),
            "dismiss_note" => self.tool_dismiss_note(params),
            "pages" => {
                let NoArgs {} = arguments(params)?;
                self.tool_pages()
            }
            "find" => self.tool_find(params),
            "change_text" => self.tool_change_text(params),
            "replace_picture" => self.tool_replace_picture(params),
            "add_section_like" => self.tool_add_section_like(params),
            "make_draft" => {
                let NoArgs {} = arguments(params)?;
                self.tool_make_draft()
            }
            "ask_to_publish" => self.tool_ask_to_publish(params),
            "publish_status" => {
                let NoArgs {} = arguments(params)?;
                self.tool_publish_status()
            }
            "ask_to_put_back" => self.tool_ask_to_put_back(params),
            "versions" => {
                let NoArgs {} = arguments(params)?;
                self.tool_versions()
            }
            "site_guide" => {
                let NoArgs {} = arguments(params)?;
                self.tool_site_guide()
            }
            "list_widgets" => self.tool_list_widgets(params),
            "insert_widget" => self.tool_insert_widget(params),
            "site_rating" => self.tool_site_rating(params),
            other => Err(format!("{} {other}", tr("WebCraft has no tool called"))),
        }
    }

    /// The tools that change the document or what is open wait while the person has a question
    /// open, so a dialog never changes under them.
    pub(crate) fn refuse_while_asking(&self) -> Result<(), String> {
        if self.dialog_open() { Err(tr("The person has a dialog open in WebCraft. Try again when it is closed.").to_owned()) } else { Ok(()) }
    }

    /// Says what an agent did, in the status line.
    pub(crate) fn agent_status(&mut self, sentence: String) {
        self.status = sentence;
        // The selection's own announcement would say it again, without who did it.
        self.announced = (self.generation, self.doc.selection().cloned());
    }

    fn tool_outline(&mut self, params: &Value) -> Result<Value, String> {
        let PageArgs { page } = arguments(params)?;
        let index = page_index(&self.doc, page)?;
        let site = self.doc.site();
        // Every element: there is no limit of taste on what an agent is told (Nova, 2026-12-23), so `truncated` stays false.
        let mut left = usize::MAX;
        let elements = site.pages.get(index).map(|p| nodes(&p.body, &mut Vec::new(), &mut left, 0)).unwrap_or_default();
        json(Outline {
            site: SiteInfo { name: site.name.clone(), lang: site.lang.clone() },
            pages: site.pages.iter().enumerate().map(|(index, p)| PageInfo { index, slug: p.slug.clone(), title: p.title.clone() }).collect(),
            open_page: self.doc.page(),
            page: index,
            selection: self.doc.selection().cloned(),
            elements,
            truncated: left == 0,
        })
    }

    fn tool_get_element(&mut self, params: &Value) -> Result<Value, String> {
        let ElementArgs { page, path } = arguments(params)?;
        let index = page_index(&self.doc, page)?;
        let element = self.doc.site().pages.get(index).and_then(|p| element_at(&p.body, &path));
        match element {
            Some(element) => json(element),
            None => Err(format!("{} {path:?}", tr("There is no element at"))),
        }
    }

    fn tool_apply(&mut self, params: &Value) -> Result<Value, String> {
        self.refuse_while_asking()?;
        let ApplyArgs { commands } = arguments(params)?;
        if commands.is_empty() {
            return Err(tr("There are no commands to apply.").to_owned());
        }
        if commands.len() > MAX_COMMANDS {
            return Err(format!("{} {MAX_COMMANDS} {}", tr("At most"), tr("commands go in one call; send them in several calls.")));
        }
        let (applied, said) = self.agent_apply(commands)?;
        json(Applied { applied, selection: self.doc.selection().cloned(), open_page: self.doc.page(), said })
    }

    /// Applies an agent's commands, all or nothing, through `App::apply` to `Document::apply`: the one judge, with no designer
    /// flag (`designer` is false in every command an agent can build, and never read from JSON). Says what was done in the
    /// status line; the sentence is also the answer.
    pub(crate) fn agent_apply(&mut self, commands: Vec<Command>) -> Result<(usize, String), String> {
        // All or nothing: the document as it was, kept to put back if one command is refused.
        let before = self.doc.clone();
        let mut told = Vec::with_capacity(commands.len());
        for (at, command) in commands.into_iter().enumerate() {
            let (said, name) = (says(&self.doc, &command), command_name(&command));
            if let Err(why) = self.apply(command) {
                self.doc = before;
                self.layers.forget_rows();
                self.agent_status(format!("{}: {} {why}", tr("An agent"), tr("Couldn't change the page:")));
                return Err(format!("{} {at} ({name}) {} {why}; {}", tr("Command"), tr("was refused:"), tr("nothing was changed.")));
            }
            told.push(said);
        }
        if let Err(why) = webcraft_edit::agent_keeps_sealing(before.site(), self.doc.site()) {
            self.doc = before;
            self.layers.forget_rows();
            self.agent_status(format!("{}: {} {why}", tr("An agent"), tr("Couldn't change the page:")));
            return Err(format!("{} {}", why, tr("Nothing was changed.")));
        }
        let said = agent_said(&told);
        self.agent_status(said.clone());
        Ok((told.len(), said))
    }

    fn tool_history(&mut self, params: &Value, undo: bool) -> Result<Value, String> {
        self.refuse_while_asking()?;
        let NoArgs {} = arguments(params)?;
        let changed = if undo { self.doc.can_undo() } else { self.doc.can_redo() };
        let before = self.doc.site().clone();
        if undo {
            self.undo();
        } else {
            self.redo();
        }
        // Taking back the designer's sealing is as much the designer's as removing it.
        if let Err(why) = webcraft_edit::agent_keeps_sealing(&before, self.doc.site()) {
            if undo {
                self.redo();
            } else {
                self.undo();
            }
            return Err(format!("{} {}", why, tr("Nothing was changed.")));
        }
        let said = format!("{}: {}", tr("An agent"), self.status);
        self.agent_status(said.clone());
        json(Done { changed, selection: self.doc.selection().cloned(), open_page: self.doc.page(), said })
    }

    fn tool_select(&mut self, params: &Value) -> Result<Value, String> {
        self.refuse_while_asking()?;
        let SelectArgs { page, path } = arguments(params)?;
        if let Some(page) = page {
            let index = page_index(&self.doc, Some(page))?;
            if index != self.doc.page() {
                self.doc.set_page(index).map_err(|why| why.to_string())?;
                self.layers.forget_rows();
            }
        }
        if let Err(why) = self.doc.select(path.clone()) {
            return Err(format!("{} {why}", tr("Couldn't select that:")));
        }
        let said = match path.as_ref().and_then(|p| self.doc.open_page().and_then(|page| element_at(&page.body, p))) {
            Some(element) => format!("{}: {}: {}", tr("An agent"), tr("Selected"), canvas::describe(element)),
            None => format!("{}: {}", tr("An agent"), tr("Nothing selected.")),
        };
        self.agent_status(said.clone());
        json(Selected { open_page: self.doc.page(), selection: self.doc.selection().cloned(), said })
    }

    fn tool_check(&mut self, params: &Value) -> Result<Value, String> {
        let NoArgs {} = arguments(params)?;
        let rows: Vec<(String, usize, Option<ElementPath>)> =
            self.problem_rows().iter().map(|r| (r.sentence.clone(), r.page, r.path.clone())).collect();
        let site = self.doc.site();
        let problems: Vec<ProblemOut> = rows
            .into_iter()
            .map(|(problem, page, path)| ProblemOut { page: site.pages.get(page).map(|p| p.slug.clone()).unwrap_or_default(), path, problem })
            .collect();
        json(Problems { count: problems.len(), problems })
    }

    fn tool_fits(&mut self, params: &Value) -> Result<Value, String> {
        let FitsArgs { path } = arguments(params)?;
        let answers = match &path {
            None => self.fits(),
            Some(path) => {
                if self.doc.open_page().and_then(|p| element_at(&p.body, path)).is_none() {
                    return Err(format!("{} {path:?}", tr("There is no element at")));
                }
                std::rc::Rc::new(Answers::work_out(self.doc.site(), self.doc.page(), Some(path)))
            }
        };
        let selection = path.or_else(|| self.doc.selection().cloned());
        let slug = self.doc.open_page().map(|p| p.slug.clone()).unwrap_or_default();
        let entries = tags::all(&slug);
        let insert = entries
            .iter()
            .zip(&answers.inserts)
            .map(|((label, tag), answer)| match answer {
                Ok(at) => Choice {
                    name: (*label).to_owned(),
                    tag: Some(tag_name(tag)),
                    fits: true,
                    place: Some(match at {
                        Where::After => "after",
                        Where::Inside => "inside",
                        Where::End => "end",
                    }),
                    why: None,
                },
                Err(why) => Choice { name: (*label).to_owned(), tag: Some(tag_name(tag)), fits: false, place: None, why: Some(why.clone()) },
            })
            .collect();
        let element = [
            (tr("Delete"), &answers.delete),
            (tr("Duplicate"), &answers.duplicate),
            (tr("Move Up"), &answers.up),
            (tr("Move Down"), &answers.down),
            (tr("Move Out"), &answers.out),
            (tr("Move In"), &answers.into),
        ]
        .into_iter()
        .filter_map(|(name, answer)| answer.as_ref().map(|a| choice(name, None, a)))
        .collect();
        let tag = entries.iter().zip(&answers.tags).map(|((label, tag), answer)| choice(label, Some(tag_name(tag)), answer)).collect();
        json(Fits { selection, insert, element, tag })
    }

    fn tool_page_html(&mut self, params: &Value) -> Result<Value, String> {
        let PageArgs { page } = arguments(params)?;
        let index = page_index(&self.doc, page)?;
        let (html_file, html, css) = if index == self.doc.page() {
            self.code_texts().map_err(|why| format!("{} {why}", tr("The page can't be written yet:")))?
        } else {
            // Another page: written from the site in memory, as the open page is.
            let files = webcraft_export::export(self.doc.site()).map_err(|why| format!("{} {why}", tr("The page can't be written yet:")))?;
            let page = files.get(index).ok_or_else(|| tr("The page can't be written yet.").to_owned())?;
            let css = files.iter().find(|f| f.path == webcraft_export::STYLESHEET).map(|f| f.contents.clone()).unwrap_or_default();
            (page.path.clone(), page.contents.clone(), css)
        };
        let slug = self.doc.site().pages.get(index).map(|p| p.slug.clone()).unwrap_or_default();
        json(PageHtml { page: slug, html_file, html, css_file: webcraft_export::STYLESHEET, css })
    }
}

// ---------------------------------------------------------------------------------------------
// The client's tools (WC-16e)

/// The element's words, as `Part` tells them.
fn part_of(site: &webcraft_model::Site, element: &Element, path: ElementPath, children: Vec<Part>) -> Part {
    use webcraft_edit::guide::{change_of, kind_word};
    let text = element.text.as_deref().map(excerpt).filter(|t| !t.is_empty());
    let alt = match &element.tag {
        webcraft_model::Tag::Img { alt: webcraft_model::Alt::Text(text), .. } => Some(excerpt(text)).filter(|t| !t.is_empty()),
        _ => None,
    };
    let goes_to = match &element.tag {
        webcraft_model::Tag::A { href: webcraft_model::Href::Url(url) } => Some(excerpt(url)),
        webcraft_model::Tag::A { href } => href.page().map(str::to_owned),
        _ => None,
    };
    Part {
        path,
        name: element.name.clone(),
        kind: kind_word(&element.tag),
        text,
        alt,
        goes_to,
        may_change: change_of(site, element).name(),
        children,
    }
}

/// The elements of `list` as `Part`s, nested, at most `left` of them in all and no deeper than the export's own limit.
fn parts(site: &webcraft_model::Site, list: &[Element], at: &mut Vec<usize>, left: &mut usize, depth: usize) -> Vec<Part> {
    let mut out = Vec::new();
    for (index, element) in list.iter().enumerate() {
        if *left == 0 {
            break;
        }
        *left -= 1;
        at.push(index);
        let children =
            if depth < webcraft_export::MAX_DEPTH { parts(site, &element.children, at, left, depth.saturating_add(1)) } else { Vec::new() };
        out.push(part_of(site, element, at.clone(), children));
        at.pop();
    }
    out
}

/// Every element of `list` with its path, in document order, walked with its own stack.
fn flat(list: &[Element]) -> Vec<(ElementPath, &Element)> {
    let mut out = Vec::new();
    let mut stack: Vec<(ElementPath, &Element)> = list.iter().enumerate().rev().map(|(i, e)| (vec![i], e)).collect();
    while let Some((path, element)) = stack.pop() {
        stack.extend(element.children.iter().enumerate().rev().map(|(i, c)| ([path.as_slice(), &[i][..]].concat(), c)));
        out.push((path, element));
        if out.len() > webcraft_model::limits::most(webcraft_model::limits::current().agents.elements) {
            break;
        }
    }
    out
}

impl App {
    /// Opens `page` for an agent that named one, as `select` does.
    fn agent_page(&mut self, page: Option<usize>) -> Result<(), String> {
        if let Some(page) = page {
            let index = page_index(&self.doc, Some(page))?;
            if index != self.doc.page() {
                self.doc.set_page(index).map_err(|why| why.to_string())?;
                self.layers.forget_rows();
            }
        }
        Ok(())
    }

    fn tool_pages(&mut self) -> Result<Value, String> {
        let site = self.doc.site();
        // Every element, as `outline` (no limit of taste, Nova, 2026-12-23).
        let mut left = usize::MAX;
        let pages: Vec<PageParts> = site
            .pages
            .iter()
            .enumerate()
            .map(|(index, p)| PageParts {
                index,
                slug: p.slug.clone(),
                title: p.title.clone(),
                elements: parts(site, &p.body, &mut Vec::new(), &mut left, 0),
            })
            .collect();
        let said = match pages.len() {
            1 => tr("The site has 1 page.").to_owned(),
            n => format!("{} {n} {}", tr("The site has"), tr("pages.")),
        };
        let said = if site.handover { format!("{said} {}", tr("It has been handed over, so mayChange says what you may change.")) } else { said };
        json(PagesOut { pages, open_page: self.doc.page(), truncated: left == 0, said })
    }

    fn tool_find(&mut self, params: &Value) -> Result<Value, String> {
        let FindArgs { text } = arguments(params)?;
        let wanted = text.trim().to_lowercase();
        if wanted.is_empty() {
            return Err(tr("Say which words to look for.").to_owned());
        }
        let most = webcraft_model::limits::most(webcraft_model::limits::current().agents.query_chars);
        if wanted.chars().count() > most {
            return Err(format!("{} {most} {}", tr("Look for at most"), tr("characters at a time.")));
        }
        let site = self.doc.site();
        let mut found = Vec::new();
        let mut count = 0usize;
        for (index, page) in site.pages.iter().enumerate() {
            for (path, element) in flat(&page.body) {
                let hit = element.text.as_deref().is_some_and(|t| t.to_lowercase().contains(&wanted));
                if hit {
                    count += 1;
                    found.push(Found { page: index, slug: page.slug.clone(), part: part_of(site, element, path, Vec::new()) });
                }
            }
        }
        let said = match count {
            0 => tr("Nothing on the site says that.").to_owned(),
            1 => tr("Found it in 1 place.").to_owned(),
            n => format!("{} {n} {}", tr("Found it in"), tr("places.")),
        };
        json(FindOut { count, found, truncated: false, said })
    }

    fn tool_change_text(&mut self, params: &Value) -> Result<Value, String> {
        self.refuse_while_asking()?;
        let ChangeTextArgs { page, path, text, href } = arguments(params)?;
        if text.is_none() && href.is_none() {
            return Err(tr("Say the new words (text), or for a link its new address (href).").to_owned());
        }
        let most = webcraft_model::limits::most(webcraft_model::limits::current().agents.text_chars);
        if text.as_ref().is_some_and(|t| t.chars().count() > most) {
            return Err(format!("{} {most} {}", tr("The words can be at most"), tr("characters.")));
        }
        self.agent_page(page)?;
        let element = self
            .doc
            .open_page()
            .and_then(|p| element_at(&p.body, &path))
            .cloned()
            .ok_or_else(|| format!("{} {path:?}", tr("There is no element at")))?;
        let kind = webcraft_edit::guide::kind_word(&element.tag);
        let mut commands = Vec::new();
        if let Some(text) = text {
            if !webcraft_model::may_have_text(&element.tag) {
                return Err(format!(
                    "{} {kind}{}",
                    tr("That is a"),
                    tr(", which has no words to change. A picture's file is changed with replace_picture.")
                ));
            }
            commands.push(Command::SetText { path: path.clone(), text: Some(text).filter(|t| !t.is_empty()), group: None });
        }
        if let Some(href) = href {
            if !matches!(element.tag, webcraft_model::Tag::A { .. }) {
                return Err(format!("{} {kind}{}", tr("That is a"), tr(", not a link, so it has no address to change.")));
            }
            let href = href.trim();
            if href.is_empty() {
                return Err(tr("Say where the link goes: a page of this site, or an address.").to_owned());
            }
            if webcraft_export::runs_code(href) {
                return Err(tr("A link can't run code, so that address isn't allowed.").to_owned());
            }
            let page_slug = href.strip_suffix(".html").unwrap_or(href);
            let goes = if self.doc.site().pages.iter().any(|p| p.slug == page_slug) {
                webcraft_model::Href::Page(page_slug.to_owned())
            } else {
                webcraft_model::Href::Url(href.to_owned())
            };
            commands.push(Command::SetTag { path: path.clone(), tag: webcraft_model::Tag::A { href: goes } });
        }
        let (_, said) = self.agent_apply(commands)?;
        let _ = self.doc.select(Some(path.clone()));
        self.announced = (self.generation, self.doc.selection().cloned());
        json(Selected2 { changed: true, path, open_page: self.doc.page(), said })
    }

    fn tool_replace_picture(&mut self, params: &Value) -> Result<Value, String> {
        self.refuse_while_asking()?;
        let PartArgs { page, path } = arguments(params)?;
        self.agent_page(page)?;
        self.open_picture(&path, true)?;
        let _ = self.doc.select(Some(path.clone()));
        let said =
            tr("Claude asks you to choose a new picture. The window is showing the question; nothing changes until you choose one.").to_owned();
        self.agent_status(format!("{}: {said}", tr("An agent")));
        json(Asked2 { asked: true, said })
    }

    fn tool_add_section_like(&mut self, params: &Value) -> Result<Value, String> {
        self.refuse_while_asking()?;
        let PartArgs { page, path } = arguments(params)?;
        self.agent_page(page)?;
        if path.is_empty() || self.doc.open_page().and_then(|p| element_at(&p.body, &path)).is_none() {
            return Err(format!("{} {path:?}", tr("There is no element at")));
        }
        let (_, said) = self.agent_apply(vec![Command::Duplicate { path: path.clone() }])?;
        // The copy goes right after the original.
        let mut copy = path;
        if let Some(last) = copy.last_mut() {
            *last = last.saturating_add(1);
        }
        let _ = self.doc.select(Some(copy.clone()));
        self.announced = (self.generation, self.doc.selection().cloned());
        json(Selected2 { changed: true, path: copy, open_page: self.doc.page(), said })
    }

    fn tool_make_draft(&mut self) -> Result<Value, String> {
        self.refuse_while_asking()?;
        self.agent_make_draft()?;
        let said = tr("WebCraft is making the draft. Call publish_status in a moment for its link.").to_owned();
        self.agent_status(format!("{}: {said}", tr("An agent")));
        json(Asked2 { asked: true, said })
    }

    fn tool_ask_to_publish(&mut self, params: &Value) -> Result<Value, String> {
        let AskPublishArgs { draft } = arguments(params)?;
        let label = self.claude_asks(false, draft.as_deref())?;
        let said = format!(
            "{} {label} {}. {}",
            tr("Claude asks you to make draft"),
            tr("the live site"),
            tr("The window is showing the question; the decision is yours.")
        );
        json(AskedOut { asked: true, version: label, said })
    }

    fn tool_ask_to_put_back(&mut self, params: &Value) -> Result<Value, String> {
        let AskPutBackArgs { version } = arguments(params)?;
        let label = self.claude_asks(true, Some(&version))?;
        let said =
            format!("{} {label}. {}", tr("Claude asks you to put back version"), tr("The window is showing the question; the decision is yours."));
        json(AskedOut { asked: true, version: label, said })
    }

    fn tool_publish_status(&mut self) -> Result<Value, String> {
        use crate::asked::AskAnswer;
        let (asked, draft) = self.publish_status_parts();
        let (status, outcome) = match &asked {
            None => ("none", None),
            Some(a) => (
                match a.answer {
                    AskAnswer::Waiting => "waiting",
                    // The person said yes and n3xu5 now waits for an owner: not approved until the owner decides there.
                    AskAnswer::Requested => "waiting",
                    AskAnswer::Confirmed => "approved",
                    AskAnswer::Declined => "declined",
                },
                a.outcome.clone(),
            ),
        };
        let said = match status {
            "waiting" if matches!(asked.as_ref().map(|a| a.answer), Some(AskAnswer::Requested)) => {
                tr("The person said yes. n3xu5 now waits for an owner to make it live on n3xu5.art.").to_owned()
            }
            "waiting" => tr("The person is still deciding.").to_owned(),
            "approved" => outcome.clone().unwrap_or_else(|| tr("The person said yes. WebCraft is making it happen.").to_owned()),
            "declined" => outcome.clone().unwrap_or_else(|| tr("The person said no. Nothing was changed.").to_owned()),
            _ => tr("Nothing has been asked yet.").to_owned(),
        };
        let draft = draft.map(|(label, url)| DraftOut { label, url });
        json(StatusOut { asked: status, what: asked.map(|a| a.what), outcome, draft, working: self.publish_busy(), said })
    }

    fn tool_versions(&mut self) -> Result<Value, String> {
        let (list, refreshing) = self.agent_versions()?;
        let said = match list.len() {
            0 if refreshing => tr("WebCraft is asking the host. Call versions again in a moment.").to_owned(),
            0 => tr("The host has no versions yet.").to_owned(),
            1 => tr("The host keeps 1 version.").to_owned(),
            n => format!("{} {n} {}", tr("The host keeps"), tr("versions.")),
        };
        let versions = list.into_iter().map(|v| VersionOut { id: v.id, label: v.label, state: v.state, when: v.when }).collect();
        json(VersionsOut { versions, refreshing, said })
    }

    fn tool_site_guide(&mut self) -> Result<Value, String> {
        let site = self.doc.site();
        json(GuideOut {
            guide: webcraft_edit::guide::site_guide(site),
            file: webcraft_edit::guide::GUIDE_FILE,
            handed_over: site.handover,
            said: tr("This is the site guide: what the site is, what may be changed, and who to ask.").to_owned(),
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Selected2 {
    changed: bool,
    path: ElementPath,
    open_page: usize,
    said: String,
}

#[derive(Serialize)]
struct Asked2 {
    asked: bool,
    said: String,
}

#[derive(Serialize)]
struct AskedOut {
    asked: bool,
    version: String,
    said: String,
}

#[derive(Serialize)]
struct DraftOut {
    label: String,
    url: String,
}

#[derive(Serialize)]
struct StatusOut {
    /// `none`, `waiting`, `approved` or `declined`.
    asked: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    what: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<String>,
    draft: Option<DraftOut>,
    working: bool,
    said: String,
}

#[derive(Serialize)]
struct VersionOut {
    id: String,
    label: String,
    state: &'static str,
    when: String,
}

#[derive(Serialize)]
struct VersionsOut {
    versions: Vec<VersionOut>,
    refreshing: bool,
    said: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GuideOut {
    guide: String,
    file: &'static str,
    handed_over: bool,
    said: String,
}

/// One answer of the trial, as the tool reports it.
fn choice(name: &str, tag: Option<String>, answer: &Result<(), String>) -> Choice {
    match answer {
        Ok(()) => Choice { name: name.to_owned(), tag, fits: true, place: None, why: None },
        Err(why) => Choice { name: name.to_owned(), tag, fits: false, place: None, why: Some(why.clone()) },
    }
}

/// The elements of `list`, each with its path, in document order, at most `left` of them in all
/// and no deeper than the export's own limit.
fn nodes(list: &[Element], at: &mut Vec<usize>, left: &mut usize, depth: usize) -> Vec<Node> {
    let mut out = Vec::new();
    for (index, element) in list.iter().enumerate() {
        if *left == 0 {
            break;
        }
        *left -= 1;
        at.push(index);
        let children = if depth < webcraft_export::MAX_DEPTH { nodes(&element.children, at, left, depth.saturating_add(1)) } else { Vec::new() };
        out.push(Node {
            path: at.clone(),
            tag: tag_name(&element.tag),
            name: element.name.clone(),
            text: element.text.as_deref().map(excerpt).filter(|t| !t.is_empty()),
            part: element.part.clone(),
            children,
        });
        at.pop();
    }
    out
}
