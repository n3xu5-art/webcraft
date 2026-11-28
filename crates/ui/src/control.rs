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

/// The most elements `outline` lists; a bigger page says it was cut short.
const MAX_ELEMENTS: usize = 5000;

/// The tools the window answers, in the order the README lists them.
pub const TOOLS: [&str; 12] =
    ["outline", "get_element", "apply", "undo", "redo", "select", "check", "fits", "page_html", "review_notes", "accept_note", "dismiss_note"];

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

fn json(value: impl Serialize) -> Result<Value, String> {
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
        // Review marks and who may change what have no panel in the editor yet (WC-16); until they do,
        // an agent's change to one is only named.
        Command::SetReviewMark { path, .. } => format!("{} {}", tr("Changed the review mark of"), of(path)),
        Command::SetRole { .. } | Command::SetTokenRole { .. } | Command::SetHandover { .. } => tr("Changed who may change what.").to_owned(),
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
        let mut left = MAX_ELEMENTS;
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
        let said = agent_said(&told);
        self.agent_status(said.clone());
        json(Applied { applied: told.len(), selection: self.doc.selection().cloned(), open_page: self.doc.page(), said })
    }

    fn tool_history(&mut self, params: &Value, undo: bool) -> Result<Value, String> {
        self.refuse_while_asking()?;
        let NoArgs {} = arguments(params)?;
        let changed = if undo { self.doc.can_undo() } else { self.doc.can_redo() };
        if undo {
            self.undo();
        } else {
            self.redo();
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
            children,
        });
        at.pop();
    }
    out
}
