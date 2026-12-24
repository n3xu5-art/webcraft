//! WC-30, "Take the tour": a sample site and a side panel of seven short steps (`docs/alpha.md` §3).
//!
//! The tour never scripts a click. Each step says what to do, and the editor is watched for the change that step is about: the
//! selection, the words of the heading, the number of pages and forms, a form's flow, the view the Backend area shows, and an
//! export that wrote files. So every step is done with the editor's own commands, by keyboard or pointer, and the tour can't
//! drift from what the editor does.
//!
//! The sample site is built here from the model, not read from a file. It replaces the open document, so it asks first, with the
//! same question as New does, when there are unsaved changes; the person's own file is never written. The step the person has
//! reached is remembered like the agents answer is (`take_tour_change`, `consider_tour`), and Help, Take the tour picks it up
//! there, on a sample that already has what the earlier steps made.

use egui::accesskit::Role;
use egui::{Context, Id, Key, Modifiers, Ui};
use webcraft_model::{Element, Flow, Page, Site, Tag, Trigger};

use crate::app::After;
use crate::backend_area::Mode;
use crate::layers::element_at;
use crate::regions::Region;
use crate::site::blank_site;
use crate::tips::{Tip, shortcut};
use crate::{App, commands, tr};

/// How many steps the tour has.
pub(crate) const STEPS: usize = 7;

/// What the tour remembers between runs: whether the person has been offered it, and the step they reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TourProgress {
    /// The first-run offer was answered, either way.
    pub offered: bool,
    /// The step to pick up at, from 0 to 6; 0 for a tour not started or finished.
    pub step: u8,
}

/// What the editor knows about the tour.
#[derive(Default)]
pub(crate) struct TourState {
    /// The panel is open: the sample is the document and a step is being watched for.
    pub(crate) active: bool,
    /// The step now (0 is the first), or the step to pick up at while the tour is not active.
    pub(crate) step: usize,
    /// The first-run offer was answered, in this visit or before.
    offered: bool,
    /// The desktop asked to make the offer and it has not been answered.
    due: bool,
    /// The offer is open.
    pub(crate) offer: bool,
    /// Frames the offer's default button is still to be given the keyboard for: the answer to the question before it hands the
    /// keyboard to the Pages list a frame later, and this must come after that.
    fresh: u8,
    /// What the saved progress should say now, until [`App::take_tour_change`] takes it.
    changed: bool,
    /// The document the tour is in, so that another document opening ends it.
    generation: u64,
    /// What the document was like when this step began; a step is done by a change from it.
    base: Base,
    /// The Backend area has shown the flow as blocks since this step began.
    seen_blocks: bool,
    /// An export wrote files since this step began.
    pub(crate) exported: bool,
}

/// The document as the step began.
#[derive(Default)]
struct Base {
    heading: String,
    pages: usize,
    forms: usize,
    sent: usize,
}

/// One step: a sentence, and the commands whose keys it names.
struct Step {
    say: &'static str,
    keys: &'static [&'static str],
}

fn steps() -> [Step; STEPS] {
    [
        Step { say: tr("Pick the heading: move to the Layers list and choose the h1 with the arrow keys."), keys: &[commands::VIEW_NEXT_AREA] },
        Step { say: tr("Change its words: edit the Text field in Properties, then leave the field."), keys: &[commands::VIEW_NEXT_AREA] },
        Step { say: tr("Add a page: choose Site, Add page… and give it a name."), keys: &[commands::SITE_ADD_PAGE] },
        Step { say: tr("Add a form: search Insert… for Form and choose it."), keys: &[commands::INSERT_SEARCH] },
        Step { say: tr("Send it to a flow: with the form selected, choose A new flow… in Properties."), keys: &[commands::VIEW_NEXT_AREA] },
        Step {
            say: tr("See the flow as blocks, then as nodes: show the Backend area, pick the flow, then choose Blocks and then Nodes."),
            keys: &[commands::VIEW_BACKEND, commands::BACKEND_BLOCKS, commands::BACKEND_NODES],
        },
        Step { say: tr("Export the site: choose File, Export…, then a folder, and write the files."), keys: &[commands::FILE_EXPORT] },
    ]
}

/// The sample site, as it is when the tour has been taken as far as `done` steps: what those steps make is already there, so a
/// tour picked up another day has what the next step is about.
fn sample_site(done: usize) -> Site {
    let mut site = blank_site();
    site.name = tr("Tour sample").to_owned();
    let heading = if done >= 2 { tr("Hello from the tour") } else { tr("Welcome to the tour") };
    let mut main = Element::new(Tag::Main, "");
    main.children.push(Element::new(Tag::Heading(1), tr("Title")).with_text(heading));
    main.children
        .push(Element::new(Tag::P, tr("Intro")).with_text(tr("This sample site is made for the tour. Nothing here is a file on your computer.")));
    if done >= 4 {
        let flow = (done >= 5).then(|| "form_flow".to_owned());
        let mut form = Element::new(Tag::Form { action: String::new(), flow }, tr("Contact form"));
        form.children.push(Element::new(Tag::Submit, tr("Send")).with_text(tr("Send")));
        main.children.push(form);
    }
    if let Some(home) = site.pages.first_mut() {
        home.body = vec![main];
    }
    if done >= 3 {
        site.pages.push(Page {
            slug: "about".into(),
            title: tr("About").into(),
            body: vec![Element::new(Tag::Main, "")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        });
    }
    if done >= 5 {
        site.backend.flows.push(Flow { id: "form_flow".into(), trigger: Trigger::Form, start: None, nodes: Vec::new(), access: Default::default() });
    }
    site
}

/// The first heading of the sample's home page.
fn heading_text(site: &Site) -> String {
    fn first(body: &[Element]) -> Option<&Element> {
        body.iter().find_map(|e| if matches!(e.tag, Tag::Heading(_)) { Some(e) } else { first(&e.children) })
    }
    site.pages.first().and_then(|p| first(&p.body)).and_then(|h| h.text.clone()).unwrap_or_default()
}

/// How many forms the site has, and how many of them send to a flow.
fn forms(site: &Site) -> (usize, usize) {
    fn walk(body: &[Element], count: &mut (usize, usize)) {
        for e in body {
            if let Tag::Form { flow, .. } = &e.tag {
                count.0 += 1;
                count.1 += usize::from(flow.is_some());
            }
            walk(&e.children, count);
        }
    }
    let mut count = (0, 0);
    for page in &site.pages {
        walk(&page.body, &mut count);
    }
    count
}

/// The sentence of a step with the keys of its commands after it, as the keymap has them for this platform.
fn tour_sentence(ctx: &Context, step: &Step) -> String {
    let keys: Vec<String> = step.keys.iter().filter_map(|id| shortcut(ctx, id)).collect();
    if keys.is_empty() { step.say.to_owned() } else { format!("{} ({})", step.say, keys.join(", ")) }
}

impl App {
    /// On the desktop: what was remembered about the tour at start. The web build doesn't call this, so it makes no offer; Help,
    /// Take the tour is there on both.
    pub fn consider_tour(&mut self, progress: TourProgress) {
        self.tour.offered = progress.offered;
        self.tour.due = !progress.offered;
        self.tour.step = usize::from(progress.step).min(STEPS - 1);
    }

    /// The progress, once it changed, for the app to save. Nothing until it changes again.
    pub fn take_tour_change(&mut self) -> Option<TourProgress> {
        std::mem::take(&mut self.tour.changed).then(|| TourProgress { offered: self.tour.offered, step: u8::try_from(self.tour.step).unwrap_or(0) })
    }

    /// Whether the tour's panel is open.
    pub fn tour_active(&self) -> bool {
        self.tour.active
    }

    /// Help, Take the tour: starts it, or picks it up at the step the person reached. With unsaved changes in the open
    /// document it asks first, as New does.
    pub(crate) fn take_the_tour(&mut self, ctx: &Context) {
        if self.tour.active {
            self.status = tr("The tour is open: its steps are in the panel on the right.").to_owned();
            return;
        }
        self.guard(ctx, After::Tour);
    }

    /// Opens the sample at the remembered step.
    pub(crate) fn begin_tour(&mut self, ctx: &Context) {
        let step = self.tour.step.min(STEPS - 1);
        self.open_document(webcraft_edit::Document::new(sample_site(step)), None);
        self.tour.active = true;
        self.tour.generation = self.generation;
        self.tour.offered = true;
        self.tour.due = false;
        self.tour.changed = true;
        self.enter_step(ctx, step);
        self.pending_focus = Some(Region::Layers);
        self.focus = Some(Region::Layers);
    }

    /// Help, Skip the tour: closes the panel and remembers the step.
    pub(crate) fn skip_the_tour(&mut self) {
        if !self.tour.active {
            return;
        }
        self.tour.active = false;
        self.tour.changed = true;
        self.status = format!("{} {}", tr("Skipped the tour. Help, Take the tour picks it up at step"), self.tour.step + 1);
        self.focus_pages();
    }

    /// Starts watching for `step`: what the document is like now is what a change is measured from.
    fn enter_step(&mut self, ctx: &Context, step: usize) {
        self.tour.step = step;
        let site = self.doc.site();
        let (count, sent) = forms(site);
        self.tour.base = Base { heading: heading_text(site), pages: site.pages.len(), forms: count, sent };
        self.tour.seen_blocks = false;
        self.tour.exported = false;
        self.tour.changed = true;
        self.status = self.step_line(ctx, step);
    }

    /// The sentence of `step`, numbered, with the keys of its commands as the keymap has them for this platform.
    fn step_line(&self, ctx: &Context, step: usize) -> String {
        let steps = steps();
        let Some(step_text) = steps.get(step) else { return String::new() };
        let sentence = tour_sentence(ctx, step_text);
        format!("{} {} {} {STEPS}: {sentence}", tr("Tour, step"), step + 1, tr("of"))
    }

    /// Once a frame: ends the tour when another document opened, and moves to the next step when what the step is about
    /// has happened.
    pub(crate) fn tour_watch(&mut self, ctx: &Context) {
        if !self.tour.active {
            return;
        }
        if self.generation != self.tour.generation {
            // The person opened something of their own: the tour waits, and Help picks it up again.
            self.tour.active = false;
            self.tour.changed = true;
            self.status = tr("The tour is paused: another site was opened. Help, Take the tour picks it up again.").to_owned();
            return;
        }
        if self.tour_step_done() {
            let next = self.tour.step + 1;
            if next >= STEPS {
                self.tour.active = false;
                self.tour.step = 0;
                self.tour.changed = true;
                self.status = tr("That was the tour. Help, Take the tour starts it again.").to_owned();
            } else {
                self.enter_step(ctx, next);
            }
        }
    }

    fn tour_step_done(&mut self) -> bool {
        let site = self.doc.site();
        match self.tour.step {
            0 => {
                let page = self.doc.open_page();
                match (self.doc.selection(), page) {
                    (Some(path), Some(page)) => element_at(&page.body, path).is_some_and(|e| matches!(e.tag, Tag::Heading(_))),
                    _ => false,
                }
            }
            1 => heading_text(site) != self.tour.base.heading,
            2 => site.pages.len() > self.tour.base.pages,
            3 => forms(site).0 > self.tour.base.forms,
            4 => forms(site).1 > self.tour.base.sent,
            5 => {
                let mode = self.backend.shown_mode().filter(|_| self.show_backend);
                if mode == Some(Mode::Blocks) {
                    self.tour.seen_blocks = true;
                }
                self.tour.seen_blocks && mode == Some(Mode::Nodes)
            }
            _ => self.tour.exported,
        }
    }

    /// The first-run offer, after the agents question is answered, never on top of it or of any other question.
    pub(crate) fn tour_offer_modal(&mut self, ctx: &Context) {
        if !self.tour.offer {
            if !self.tour.due || self.dialog_open() {
                return;
            }
            self.tour.offer = true;
            self.tour.fresh = 2;
        }
        let mut choice = None;
        egui::Modal::new(Id::unique("webcraft-tour-offer")).show(ctx, |ui| {
            let title = tr("Take a short tour?");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(title);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                choice = Some(false);
            }
            ui.heading(title);
            ui.add_space(4.0);
            ui.label(tr(
                "Seven short steps on a small sample site. Your own files are not touched. You can skip it, and Help, Take the tour brings it back.",
            ));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let take = ui.button(tr("Take the tour")).tip(tr("Opens a sample site and the steps of the tour."));
                if self.tour.fresh > 0 {
                    self.tour.fresh -= 1;
                    take.request_focus();
                }
                if take.clicked() {
                    choice = Some(true);
                }
                if ui.button(tr("Not now")).tip(tr("Skips the offer. Help, Take the tour is there when you want it.")).clicked() {
                    choice = Some(false);
                }
            });
        });
        if let Some(take) = choice {
            self.tour.offer = false;
            self.tour.due = false;
            self.tour.offered = true;
            self.tour.changed = true;
            if take {
                self.take_the_tour(ctx);
            } else {
                self.focus_pages();
                self.status = tr("No tour now. Help, Take the tour is there when you want it.").to_owned();
            }
        }
    }

    /// The tour's side panel: the step, its sentence with the keys, and Skip.
    pub(crate) fn tour_panel(&mut self, ui: &mut Ui) {
        let name = tr("Tour");
        ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(Role::Region);
            node.set_label(name);
        });
        let heading = ui.heading(name);
        ui.ctx().accesskit_node_builder(heading.id, |node| {
            node.set_role(Role::Heading);
            node.set_level(2);
            node.set_label(name);
        });
        ui.label(format!("{} {} {} {STEPS}", tr("Step"), self.tour.step + 1, tr("of")));
        let steps = steps();
        if let Some(step) = steps.get(self.tour.step) {
            ui.label(tour_sentence(ui.ctx(), step));
        }
        ui.add_space(6.0);
        if ui.button(tr("Skip the tour")).tip_command(tr("Closes the tour and remembers the step."), commands::HELP_TOUR_SKIP).clicked() {
            self.skip_the_tour();
        }
    }
}
