//! File → New from a Sample… (WC-38h1, `docs/design.md` §39.7): a list of the sites in `samples/`, simplest first, and a copy of the one chosen as a new
//! site that isn't saved anywhere yet. The samples are in the program, so this needs no network and no folder.

mod files;

use std::path::Path;

use egui::accesskit::Role;
use egui::{Context, Key, Modifiers};
use webcraft_edit::Document;

use crate::App;
use crate::app::After;
use crate::listbox::{Event, ListBox};
use crate::tips::Tip;
use crate::{tf, tr};

/// A site to start from.
pub(crate) struct Sample {
    /// What it is, and what it shows how to do.
    name: &'static str,
    what: &'static str,
    file: &'static str,
    /// What belongs beside the site's file, by its path there. Each is text: the samples' pictures are drawings.
    beside: &'static [(&'static str, &'static str)],
}

/// The samples, in the order of `samples/README.md`: one page first, the largest last.
pub(crate) fn all() -> Vec<Sample> {
    let sample = |name, what, file| Sample { name, what, file, beside: &[] };
    vec![
        sample(tr("Page of links"), tr("One page with a band's links."), files::LINKS),
        sample(tr("Event"), tr("One page about one evening, with a table and questions that open."), files::EVENT),
        Sample { beside: files::ZINE_ART, ..sample(tr("Zine"), tr("Three pages with pictures, and colours for day and night."), files::ZINE) },
        sample(tr("Repair shop"), tr("A few pages and a contact form that is kept and read on the site."), files::CYCLES),
        sample(tr("Blog"), tr("Posts with a page each, drafts, and a feed."), files::BLOG),
        sample(tr("Venue"), tr("Events by month and on a calendar, and a letter to sign up for."), files::VENUE),
        sample(tr("Club"), tr("Accounts by invite code, and entries only their writer can change."), files::CLUB),
        sample(tr("Tip line"), tr("A form that is locked as it arrives, for a site with no script."), files::TIPLINE),
        sample(tr("Help desk"), tr("A queue of requests, who has what, and notes only some people read."), files::HELPDESK),
        sample(tr("Forum"), tr("Boards, threads and answers over Tor, a search, and a desk for moderators."), files::FORUM),
        sample(tr("Search engine"), tr("A search over sites that people picked, and pages gathered by whoever runs it."), files::FINDER),
        Sample {
            beside: files::TUNNEL_SCRIPT,
            ..sample(tr("VPN service"), tr("Accounts with a few devices each, an address for every device, and its settings to copy."), files::TUNNEL)
        },
        sample(tr("Marketplace"), tr("Shops, orders, disputes and reviews, and payment held in escrow, in test coins only."), files::MARKET),
        sample(tr("Customers and deals (CRM)"), tr("Contacts, a board of deals, a calendar and a search."), files::CRM),
    ]
}

/// The list, while it is open.
pub(crate) struct SamplesDialog {
    rows: Vec<String>,
    active: usize,
    fresh: bool,
}

impl App {
    pub(crate) fn open_samples_dialog(&mut self) {
        let rows = all().iter().map(|s| tf("{name}: {what}", &[("name", s.name), ("what", s.what)])).collect();
        self.samples_dialog = Some(SamplesDialog { rows, active: 0, fresh: true });
    }

    /// The list, while it is open.
    pub(crate) fn samples_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.samples_dialog.take() else { return };
        let mut answer: Option<Option<usize>> = None;
        crate::dialog::show(ctx, "webcraft-samples-dialog", |ui| {
            let title = tr("New from a sample");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(title);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                answer = Some(None);
            }
            ui.heading(title);
            ui.add_space(4.0);
            ui.label(tr("Each is a whole site to change and make yours. The people and places in them are made up."));
            ui.add_space(4.0);
            let fresh = std::mem::take(&mut dialog.fresh);
            crate::dialog::list(ui, egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]), |ui| {
                for event in ListBox::new(tr("Samples"), &dialog.rows, Some(dialog.active)).request_focus(fresh).reveal_active(true).show(ui) {
                    match event {
                        Event::Move(index) => dialog.active = index,
                        Event::Activate(index) => answer = Some(Some(index)),
                        Event::Delete(_) | Event::Shift(..) => {}
                    }
                }
            });
            ui.add_space(4.0);
            crate::dialog::last_row(ui, |ui| {
                if ui.button(tr("Open")).tip(tr("Opens a copy of the chosen sample as a new site.")).clicked() {
                    answer = Some(Some(dialog.active));
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                    answer = Some(None);
                }
            });
        });
        match answer {
            None => self.samples_dialog = Some(dialog),
            Some(None) => self.status = tr("Cancelled.").to_owned(),
            Some(Some(index)) => self.guard(ctx, After::Sample(index)),
        }
    }

    /// Opens the sample at `index` as a new site.
    pub(crate) fn open_sample(&mut self, index: usize) {
        let Some(sample) = all().into_iter().nth(index) else { return };
        match Document::open_json(sample.file) {
            Ok(doc) => {
                self.open_document(doc, None);
                self.beside = sample.beside;
                self.status = if sample.beside.is_empty() {
                    tf("A new site from the sample {name}. It isn't saved yet.", &[("name", sample.name)])
                } else {
                    tf("A new site from the sample {name}. Save it, and the files that go with it are put beside it.", &[("name", sample.name)])
                };
            }
            Err(why) => self.fail(tr("Couldn't open the sample"), why),
        }
    }

    /// Puts what belongs beside a sample beside the file it was first saved as, at `path`. What is there already stays: it is someone's.
    pub(crate) fn write_beside(&mut self, path: &Path) {
        let Some(folder) = path.parent() else { return };
        for (name, text) in std::mem::take(&mut self.beside) {
            if let Err(why) = self.files.write_new(&folder.join(name), text) {
                return self.fail(&tf("Couldn't save {name}", &[("name", name)]), why);
            }
        }
    }
}
