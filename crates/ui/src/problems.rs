//! The Problems area: what `check` finds, as sentences that start with the page's title, in a list
//! you can walk with the arrow keys; Enter or a click opens the problem's page and selects its
//! element (`docs/editor.md` §4).

use egui::accesskit::Role;
use egui::{ScrollArea, Ui};
use webcraft_edit::ElementPath;
use webcraft_export::{FileFault, MarkKind, Problem};
use webcraft_import::ImportReport;
use webcraft_model::{Mode, Site};

use crate::App;
use crate::canvas;
use crate::layers::element_at;
use crate::listbox::{Event, ListBox};
use crate::{tags, tr};

/// One problem, as the list shows it and as it takes you there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProblemRow {
    pub(crate) sentence: String,
    /// The index of the problem's page.
    pub(crate) page: usize,
    /// The element it is about, if it is about one.
    pub(crate) path: Option<ElementPath>,
    /// The `Send` node it is about, as its flow and its id, when it is about one: the row picks it in the Backend area.
    pub(crate) send: Option<(String, String)>,
}

/// One thing the importer or the folder read left out, as the "Not kept when opening" group shows
/// it. It is about the files as they were read, not about the model, so it names a page at most.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NotKeptRow {
    pub(crate) sentence: String,
    /// The index of the page it is on, when there is one in the site.
    page: Option<usize>,
}

impl NotKeptRow {
    /// A row about a file of a project, not about a page of the site.
    pub(crate) fn about_no_page(sentence: String) -> NotKeptRow {
        NotKeptRow { sentence, page: None }
    }
}

/// The rows for what `report` and the folder's `skipped` sentences say wasn't kept: the report's
/// first, in the order found, each as "file: what — why".
pub(crate) fn not_kept_rows(site: &Site, report: &ImportReport, skipped: &[String]) -> Vec<NotKeptRow> {
    let items = report.items.iter().map(|item| {
        let file = if item.page.is_empty() { tr("style.css") } else { item.page.as_str() };
        let page = item.page.strip_suffix(".html").and_then(|slug| site.pages.iter().position(|p| p.slug == slug));
        NotKeptRow { sentence: format!("{file}: {} — {}", item.what, item.why), page }
    });
    let skipped = skipped.iter().map(|sentence| NotKeptRow { sentence: sentence.clone(), page: None });
    items.chain(skipped).collect()
}

/// The problems of one revision of one document.
pub(crate) struct Problems {
    generation: u64,
    revision: u64,
    rows: Vec<ProblemRow>,
}

/// What the Problems area remembers. It is dropped when another document opens.
#[derive(Default)]
pub struct ProblemsState {
    pub(crate) cached: Option<Problems>,
    /// The row that has the ring.
    active: usize,
    /// What opening a folder left out, shown above the problems until another site is opened.
    /// Not part of the document, so never saved.
    pub(crate) not_kept: Vec<NotKeptRow>,
    /// The row of that group that has the ring.
    not_kept_active: usize,
    /// What the last export into a project left alone, shown until another site is opened or the next
    /// export into a project.
    pub(crate) export_report: Vec<NotKeptRow>,
    /// The row of that group that has the ring.
    export_active: usize,
}

/// The sentence for `problem` on a page titled `title`.
pub(crate) fn sentence(title: &str, problem: &Problem) -> String {
    match problem {
        Problem::NoMain { .. } => format!("{title}: {}", tr("the page has no main element.")),
        Problem::NoH1 { .. } => format!("{title}: {}", tr("the page has no h1 heading.")),
        Problem::SeveralH1 { .. } => format!("{title}: {}", tr("the page has more than one h1 heading.")),
        Problem::SkippedHeading { from, to, .. } => {
            format!("{title}: {} h{from} {} h{to}, {}", tr("the page goes from an"), tr("to an"), tr("skipping a level."))
        }
        Problem::EmptyLink { .. } => format!("{title}: {}", tr("a link has no text and no image alt text.")),
        Problem::EmptyButton { .. } => format!("{title}: {}", tr("a button has no text.")),
        Problem::NotLaidOut { .. } => format!("{title}: {}", tr("a drawing isn't laid out yet.")),
        Problem::Island { syntax, .. } => format!("{title}: {} {} {}", tr("holds"), tags::syntax_label(*syntax), tr("WebCraft can't check.")),
        Problem::CodeRuns { islands, pages } => {
            let n = islands.saturating_add(*pages);
            if n == 1 {
                tr("This site holds 1 piece of code; it runs when an exported project is built.").to_owned()
            } else {
                format!("{} {n} {}", tr("This site holds"), tr("pieces of code; they run when an exported project is built."))
            }
        }
        Problem::MarkMisplaced { mark, .. } => format!(
            "{title}: {}",
            match mark {
                MarkKind::Fill => tr("a blank to fill is on something with no text."),
                MarkKind::Slot => tr("a slot for a picture is on something with text."),
                MarkKind::Ask => tr("a question for the client has things inside it."),
                MarkKind::Note => tr("a comment button is on something that isn't a section."),
            }
        ),
        Problem::DataPage { .. } => {
            format!("{title}: {}", tr("the page shows data, which only webcraft-cli serve fills: a static export leaves its holes empty."))
        }
        Problem::NoLang { .. } => format!("{title}: {}", tr("the page doesn't say what language it is written in.")),
        Problem::NoTitle { .. } => format!("{title}: {}", tr("the page has no title.")),
        Problem::BlankAlt { .. } => format!("{title}: {}", tr("an image has blank alt text; describe it, or mark it decorative.")),
        Problem::VagueLink { .. } => format!("{title}: {}", tr("a link's text doesn't say where it goes.")),
        Problem::UnlabelledControl { .. } => {
            format!("{title}: {}", tr("a form field has no label. A placeholder isn't one: put the field in a label, or point a label at it."))
        }
        Problem::EmptyLabel { .. } => format!("{title}: {}", tr("a label has no text, so it names nothing.")),
        Problem::EmptySelect { .. } => format!("{title}: {}", tr("a choice list has no choices.")),
        Problem::FormNoAction { .. } => {
            format!("{title}: {}", tr("a form has no action, so it posts to the page it is on. Set its action, a path like /contact."))
        }
        Problem::FormNoSubmit { .. } => format!("{title}: {}", tr("a form has no send button, so it can't be sent without script.")),
        Problem::FormFlow { flow, fault: webcraft_model::FormFlowFault::Missing, .. } => format!(
            "{title}: {} {flow:?}{}",
            tr("a form sends to the flow"),
            tr(", which doesn't exist yet. Make the flow in Backend, or choose another, before publishing.")
        ),
        Problem::FormFlow { flow, fault: webcraft_model::FormFlowFault::NotForm, .. } => format!(
            "{title}: {} {flow:?}{}",
            tr("a form sends to the flow"),
            tr(", which a form doesn't start. Set its trigger to a form in Backend, or choose another flow, before publishing.")
        ),
        Problem::SignOutNoProvider { .. } => {
            format!("{title}: {}", tr("a Sign out button, and the site has no way to sign in: add one in Backend \u{203a} Sign-in before publishing"))
        }
        Problem::MessageNotTaken { flow, node, message } => format!(
            "{} {node:?} {} {flow:?} {} {message:?}{}",
            tr("The node"),
            tr("of the flow"),
            tr("sends the message"),
            tr(", which no flow takes. Make a flow triggered by that message in Backend before publishing.")
        ),
        // The sentence is the export's own, so the editor, the command line and the agents' tools say the same thing; it lists the grants.
        Problem::Component { .. } => problem.to_string(),
        Problem::EmptySummary { .. } => format!("{title}: {}", tr("a disclosure's summary has no text; it needs a name.")),
        Problem::TooWide { px, .. } => format!(
            "{title}: {} {px} {}",
            tr("an element is fixed at"),
            tr("px wide, more than the 320 px of the smallest screen; it can't reflow. Use Fill or a maximum width.")
        ),
        Problem::FileUnusable { file, fault, .. } => {
            let why = match fault {
                FileFault::Missing => tr("isn't in the site's folder. Add it there, or change what refers to it.").to_owned(),
                FileFault::Outside => tr("is outside the site's folder, and only files inside it are published.").to_owned(),
                FileFault::NotPlain => tr("isn't a plain file (it is a link or a folder, and WebCraft doesn't follow links).").to_owned(),
                FileFault::TooBig => tr("is too big to publish (25 MB at most).").to_owned(),
                FileFault::Unreadable(why) => format!("{} {why}.", tr("can't be read:")),
            };
            let what = if title.is_empty() { tr("the site's fonts refer to").to_owned() } else { format!("{title}: {}", tr("a file it refers to")) };
            format!("{what} {file} {why}")
        }
        Problem::Profile { rule, page, what, .. } => {
            // What belongs to the site (a font, a sign-in) isn't on a page, whatever page the row opens.
            let place = if page.is_empty() { tr("The site has").to_owned() } else { format!("{title}: {}", tr("the page has")) };
            format!("{place} {what}. {} {}", tr("The onion profile's rule:"), rule_words(*rule))
        }
        Problem::NoteLabelRepeated { .. } => {
            format!("{title}: {}", tr("two sections ask for comments with the same name; clients' answers would be mixed up."))
        }
        Problem::LowContrast { mode, ratio, .. } => {
            let mode = match mode {
                Mode::Light => tr("light mode"),
                Mode::Dark => tr("dark mode"),
            };
            // Under 3:1 is short whatever the size; the sentence then names both limits.
            let needs = if *ratio < 300 { tr("4.5:1, or 3:1 for text of 24 px and up, or 18.66 px and up in bold") } else { tr("4.5:1") };
            format!("{title}: {} {}.{}:1 {} {mode}; {} {needs}.", tr("text has"), ratio / 100, ratio % 100 / 10, tr("contrast in"), tr("it needs"))
        }
    }
}

/// A profile rule in a few words, for a row of the Problems list.
pub(crate) fn rule_words(rule: webcraft_model::RuleId) -> &'static str {
    match rule {
        webcraft_model::RuleId::NoScript => tr("no script runs (noScript)."),
        webcraft_model::RuleId::NoOtherOrigin => tr("nothing is loaded from another origin (noOtherOrigin)."),
        webcraft_model::RuleId::NoClearnetSignIn => tr("no sign-in on another origin (noClearnetSignIn)."),
    }
}

/// A row for each video of the site: not a fault, but what the site asks of another party, which the designer should see
/// listed (`docs/design.md` §15.6). The row takes you to the video.
fn third_party_rows(site: &Site) -> Vec<ProblemRow> {
    webcraft_export::video::third_party(site)
        .into_iter()
        .map(|t| {
            let at = site.pages.iter().position(|p| p.slug == t.page).unwrap_or(0);
            let page = site.pages.get(at);
            let title = page.map(|p| if p.title.trim().is_empty() { p.slug.as_str() } else { p.title.as_str() }).unwrap_or_default();
            let sentence = if t.entry == webcraft_export::video::PLAYER_ENTRY {
                format!("{} {title} {}", tr("This site loads YouTube on"), tr("(a video)."))
            } else {
                format!("{} {title} {}", tr("This site can load YouTube, only when the reader chooses to play it, on"), tr("(a video)."))
            };
            ProblemRow { sentence, page: at, path: Some(t.path), send: None }
        })
        .collect()
}

/// The page and element a problem is about.
fn place(problem: &Problem) -> (&str, Option<&ElementPath>) {
    match problem {
        Problem::NoMain { page } | Problem::NoH1 { page } | Problem::NoLang { page } | Problem::NoTitle { page } => (page, None),
        Problem::SeveralH1 { page, path }
        | Problem::SkippedHeading { page, path, .. }
        | Problem::EmptyLink { page, path }
        | Problem::EmptyButton { page, path }
        | Problem::BlankAlt { page, path }
        | Problem::VagueLink { page, path }
        | Problem::LowContrast { page, path, .. }
        | Problem::Island { page, path, .. }
        | Problem::MarkMisplaced { page, path, .. }
        | Problem::NoteLabelRepeated { page, path, .. }
        | Problem::EmptySummary { page, path }
        | Problem::UnlabelledControl { page, path }
        | Problem::EmptyLabel { page, path }
        | Problem::EmptySelect { page, path }
        | Problem::FormNoAction { page, path }
        | Problem::FormNoSubmit { page, path }
        | Problem::FormFlow { page, path, .. }
        | Problem::SignOutNoProvider { page, path }
        | Problem::TooWide { page, path, .. }
        | Problem::NotLaidOut { page, path } => (page, Some(path)),
        Problem::DataPage { page } => (page, None),
        Problem::Profile { page, path, .. } => (page, Some(path).filter(|p| !p.is_empty())),
        Problem::FileUnusable { page, path, .. } => (page, Some(path).filter(|p| !p.is_empty())),
        Problem::CodeRuns { .. } | Problem::MessageNotTaken { .. } | Problem::Component { .. } => ("", None),
    }
}

impl App {
    /// The problems of the current revision, cached per revision.
    pub(crate) fn problem_rows(&mut self) -> &[ProblemRow] {
        let key = (self.generation, self.doc.revision());
        if !self.problem_state.cached.as_ref().is_some_and(|p| (p.generation, p.revision) == key) {
            let site = self.doc.site();
            let rows = self
                .doc
                .problems()
                .iter()
                .map(|problem| {
                    let (slug, path) = place(problem);
                    let at = site.pages.iter().position(|p| p.slug == slug).unwrap_or(0);
                    let page = site.pages.get(at);
                    let title = page.map(|p| if p.title.trim().is_empty() { p.slug.as_str() } else { p.title.as_str() }).unwrap_or(slug);
                    let send = match problem {
                        Problem::MessageNotTaken { flow, node, .. } => Some((flow.clone(), node.clone())),
                        _ => None,
                    };
                    ProblemRow { sentence: sentence(title, problem), page: at, path: path.cloned(), send }
                })
                .chain(third_party_rows(site))
                .collect();
            self.problem_state.cached = Some(Problems { generation: key.0, revision: key.1, rows });
        }
        self.problem_state.cached.as_ref().map_or(&[], |p| p.rows.as_slice())
    }

    /// The problem sentences, for tests of the list's content.
    pub(crate) fn problem_sentences(&mut self) -> Vec<String> {
        self.problem_rows().iter().map(|r| r.sentence.clone()).collect()
    }

    /// The Problems area's contents: what wasn't kept when the site was opened from a folder, if
    /// anything, then what the check found.
    pub(crate) fn problems(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let sentences = self.problem_sentences();
        let rating_line = self.site_rating_line();
        let not_kept: Vec<String> = self.problem_state.not_kept.iter().map(|r| r.sentence.clone()).collect();
        let report: Vec<String> = self.problem_state.export_report.iter().map(|r| r.sentence.clone()).collect();
        // The site's rating comes first, in words (`docs/design.md` §15.5), with or without problems.
        ui.label(rating_line);
        if sentences.is_empty() && not_kept.is_empty() && report.is_empty() {
            ui.label(tr("No problems found."));
            ui.label(crate::tips::with_shortcut(&ctx, tr("When you are ready, write the site out with Export…"), crate::commands::FILE_EXPORT));
            return;
        }
        let active = self.problem_state.active.min(sentences.len().saturating_sub(1));
        self.problem_state.active = active;
        let kept_active = self.problem_state.not_kept_active.min(not_kept.len().saturating_sub(1));
        self.problem_state.not_kept_active = kept_active;
        let report_active = self.problem_state.export_active.min(report.len().saturating_sub(1));
        self.problem_state.export_active = report_active;
        let listening = self.lists_listening(&ctx);
        let (kept_events, report_events, events) = ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("webcraft-problems-scroll")
            .show(ui, |ui| {
                let mut kept_events = Vec::new();
                if !not_kept.is_empty() {
                    ui.strong(tr("Not kept when opening"));
                    kept_events = ui
                        .push_id("webcraft-not-kept", |ui| {
                            ListBox::new(tr("Not kept when opening"), &not_kept, Some(kept_active))
                                .roles(Role::List, Role::ListItem)
                                .listening(listening)
                                .reveal_active(true)
                                .show(ui)
                        })
                        .inner;
                }
                let mut report_events = Vec::new();
                if !report.is_empty() {
                    ui.strong(tr("Left alone by the last export"));
                    report_events = ui
                        .push_id("webcraft-export-report", |ui| {
                            ListBox::new(tr("Left alone by the last export"), &report, Some(report_active))
                                .roles(Role::List, Role::ListItem)
                                .listening(listening)
                                .reveal_active(true)
                                .show(ui)
                        })
                        .inner;
                }
                if !not_kept.is_empty() || !report.is_empty() {
                    ui.strong(tr("Problems in the site"));
                }
                let events = if sentences.is_empty() {
                    ui.label(tr("No problems found."));
                    ui.label(crate::tips::with_shortcut(
                        &ctx,
                        tr("When you are ready, write the site out with Export…"),
                        crate::commands::FILE_EXPORT,
                    ));
                    Vec::new()
                } else {
                    ListBox::new(tr("Problems in the site"), &sentences, Some(active))
                        .roles(Role::List, Role::ListItem)
                        .listening(listening)
                        .reveal_active(true)
                        .show(ui)
                };
                (kept_events, report_events, events)
            })
            .inner;
        for event in report_events {
            match event {
                Event::Move(index) => self.problem_state.export_active = index,
                Event::Activate(_) => self.status = tr("That is a file of the project, not a page of the site.").to_owned(),
                Event::Delete(_) | Event::Shift(..) => {}
            }
        }
        for event in kept_events {
            match event {
                Event::Move(index) => self.problem_state.not_kept_active = index,
                Event::Activate(index) => self.open_not_kept(index),
                Event::Delete(_) | Event::Shift(..) => {}
            }
        }
        for event in events {
            match event {
                Event::Move(index) => self.problem_state.active = index,
                Event::Activate(index) => self.open_problem(index),
                Event::Delete(_) | Event::Shift(..) => {}
            }
        }
    }

    /// Opens the page that row `index` of "Not kept when opening" names. It selects no element:
    /// the row's place is in the file as read, which the model's tree doesn't always match.
    fn open_not_kept(&mut self, index: usize) {
        let Some(page) = self.problem_state.not_kept.get(index).map(|r| r.page) else { return };
        let Some(page) = page else {
            self.status = tr("That isn't on a page of the site.").to_owned();
            return;
        };
        if let Err(why) = self.doc.set_page(page) {
            self.fail(tr("Couldn't open the page"), why);
            return;
        }
        let title = self.doc.open_page().map(|p| p.title.clone()).unwrap_or_default();
        self.status = format!("{}: {title}", tr("Opened page"));
    }

    /// Shows the Backend area with a `Send` node picked, for the problem that its message is taken by no flow (WC-26e).
    fn pick_send(&mut self, flow: String, node: String) {
        if self.simple {
            self.status = tr("Switch off simple mode to open the Backend area and mend this.").to_owned();
            return;
        }
        self.show_backend = true;
        self.backend.pick = Some(crate::backend_area::Pick::Node(flow.clone(), node.clone()));
        self.backend.reveal = true;
        self.backend.focus = true;
        self.pending_focus = Some(crate::regions::Region::Backend);
        self.focus = Some(crate::regions::Region::Backend);
        self.status = format!("{} {node} {} {flow}", tr("Picked"), tr("of the flow"));
    }

    /// Opens the page of problem `index` and selects its element, or the page's first element.
    fn open_problem(&mut self, index: usize) {
        let Some(row) = self.problem_rows().get(index).cloned() else { return };
        if let Some((flow, node)) = row.send {
            self.pick_send(flow, node);
            return;
        }
        if let Err(why) = self.doc.set_page(row.page) {
            self.fail(tr("Couldn't open the page"), why);
            return;
        }
        let first = self.doc.open_page().is_some_and(|p| !p.body.is_empty()).then(|| vec![0]);
        let path = row.path.or(first);
        if let Err(why) = self.doc.select(path.clone()) {
            self.status = format!("{} {why}", tr("Couldn't select that:"));
            return;
        }
        // Said here because the page may have changed too, which the selection's own
        // announcement doesn't mention.
        let page = self.doc.open_page();
        let title = page.map(|p| p.title.clone()).unwrap_or_default();
        let element = path.as_ref().and_then(|p| page.and_then(|page| element_at(&page.body, p)));
        self.status = match element {
            Some(element) => format!("{}: {title}. {}: {}", tr("Opened page"), tr("Selected"), canvas::describe(element)),
            None => format!("{}: {title}", tr("Opened page")),
        };
    }
}
