//! The Publish area (`docs/design.md` §14.5, WC-16d): connect a host, make a draft, make a draft live, put an earlier version
//! back, get the notes that came back, disconnect.
//!
//! **Only a person promotes or restores.** A draft goes live, and an earlier version comes back, from one place: the
//! confirmation that [`App::publish_panel`]'s "Make live" and "Put back" buttons open, which names what will happen ("Make
//! draft 4 of Chair Co. the live site?") and whose confirm button is the only code that makes a
//! [`webcraft_publish::Request::Promote`] or `Request::Restore`. No command, shortcut, menu item or agent tool does
//! (`App::control` has no tool for them; `webcraft-cli publish` has no action for them). Esc and Cancel close it and
//! the keyboard starts on Cancel, so a stray Enter does nothing.
//!
//! The work itself (network, keychain) is `webcraft_publish`'s, started through [`Files::publish`] off the frame, with the
//! answers collected each frame by [`App::publish_poll`]. Secrets are typed into a password field, go straight into the
//! request (a `Secret`) and are never shown again, kept in the status line, a message or the site file.

use egui::accesskit::Role;
use egui::{Button, Context, Id, Key, Modifiers, RichText, ScrollArea, TextEdit, Ui};
use webcraft_model::HostRef;
use webcraft_publish::{Can, Draft, Reply, Request, Secret, Setup, Version, capabilities_of};

use crate::files::{Answer, Ask};
use crate::listbox::{Event, ListBox};
use crate::notes::Said;
use crate::{App, tr};

/// What a request in flight is for, so its answer is told right.
#[derive(Clone, Debug)]
enum Job {
    /// The Connect dialog's test.
    Connect,
    Draft,
    /// The list of versions; the flag says whether a person asked for it (so the status line says how many).
    Versions(bool),
    Notes,
    Promote(String),
    Restore(String),
    SetUp,
    Disconnect,
    /// A secret removed that nothing waits for (a test that was left, an old host replaced), or a Connect test whose
    /// dialog was cancelled while it waited: if it comes back connected, what it kept is removed again.
    Forget,
}

/// Which host the Connect dialog is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Folder,
    Cloudflare,
}

/// The Connect dialog's fields.
pub(crate) struct ConnectDialog {
    kind: Kind,
    path: String,
    account: String,
    worker: String,
    /// Typed into a password field. Cleared, and scrubbed, once it has gone to the keychain.
    token: String,
    gate: String,
    /// The first control has not had the keyboard yet.
    fresh: bool,
    /// The host that passed the test and is waiting to be kept (its secrets are in the keychain already).
    tested: Option<HostRef>,
    /// What the test found, or why it failed.
    result: Option<(bool, String)>,
    /// A test is running.
    testing: bool,
}

/// What needs a yes first.
#[derive(Clone)]
enum What {
    /// Make this version (a draft) the live site.
    Promote(Version),
    /// Put this earlier version back.
    Restore(Version),
    Disconnect,
    /// Make the Worker, which shows a placeholder until a draft is made live.
    SetUp,
}

struct Confirm {
    what: What,
    /// The keyboard has not been put on the first control yet.
    fresh: bool,
}

/// The Publish area's own state.
#[derive(Default)]
pub(crate) struct PublishState {
    jobs: Vec<(Ask, Job)>,
    /// The folder picker's question, while it is open.
    picking: Option<Ask>,
    versions: Vec<Version>,
    draft: Option<Draft>,
    active: usize,
    focus_list: bool,
    pub(crate) connect: Option<ConnectDialog>,
    confirm: Option<Confirm>,
}

/// Overwrites a typed secret's bytes in place, then empties it. Best effort: a `String` that grew may have left older copies.
fn scrub(text: &mut String) {
    let filler = "x".repeat(text.len());
    text.replace_range(.., &filler);
    text.clear();
}

/// What a host is, in words a person reads. No secret is in a `HostRef`.
fn describe(host: &HostRef) -> String {
    match host {
        HostRef::Folder { path, .. } => format!("{} {path}", tr("the folder")),
        HostRef::Cloudflare { worker, .. } => format!("{} {worker}", tr("Cloudflare, Worker")),
    }
}

/// A Worker name from a site's name: `a-z`, `0-9` and `-`, at most 40 characters.
fn worker_name(site: &str) -> String {
    let mut out = String::new();
    for c in site.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_end_matches('-').chars().take(40).collect();
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() { "my-site".to_owned() } else { out }
}

/// One row of the versions list, in words: the label, where it stands and when.
fn row_text(version: &Version) -> String {
    let state = if version.live {
        tr("live")
    } else if version.was_live {
        tr("was live")
    } else {
        tr("draft, waiting for approval")
    };
    if version.when.is_empty() { format!("{}: {state}", version.label) } else { format!("{}: {state} ({})", version.label, version.when) }
}

impl App {
    /// Forgets what the Publish area knew, when another document opens. A host that passed the Connect dialog's test and
    /// wasn't kept has its secrets removed again.
    pub(crate) fn reset_publish(&mut self) {
        if self.publish.connect.as_ref().is_some_and(|d| d.tested.is_some()) {
            self.forget_tested();
        }
        self.publish = PublishState::default();
    }

    /// Whether publishing work is in flight.
    pub(crate) fn publish_busy(&self) -> bool {
        self.publish.jobs.iter().any(|(_, job)| !matches!(job, Job::Forget)) || self.publish.picking.is_some()
    }

    /// Whether a Publish dialog is open.
    pub(crate) fn publish_dialog_open(&self) -> bool {
        self.publish.connect.is_some() || self.publish.confirm.is_some()
    }

    fn running(&self, wanted: fn(&Job) -> bool) -> bool {
        self.publish.jobs.iter().any(|(_, job)| wanted(job))
    }

    /// Starts a request and says what is being done.
    fn publish_start(&mut self, request: Request, job: Job, saying: &str) -> bool {
        match self.files.publish(request) {
            Some(ask) => {
                self.publish.jobs.push((ask, job));
                self.status = saying.to_owned();
                true
            }
            None => {
                self.status = tr("Publishing isn't available here.").to_owned();
                false
            }
        }
    }

    /// Removes a tested host's secrets again, without waiting for the answer.
    fn forget_tested(&mut self) {
        if let Some(dialog) = self.publish.connect.as_mut()
            && let Some(host) = dialog.tested.take()
            && let Some(ask) = self.files.publish(Request::Disconnect { host })
        {
            self.publish.jobs.push((ask, Job::Forget));
        }
    }

    // -----------------------------------------------------------------------------------------
    // Answers

    /// Takes the answers that came in, and keeps the frames coming while work is in flight.
    pub(crate) fn publish_poll(&mut self, ctx: &Context) {
        for (ask, reply) in self.files.publish_answers() {
            if let Some(at) = self.publish.jobs.iter().position(|(a, _)| *a == ask) {
                let (_, job) = self.publish.jobs.remove(at);
                self.publish_answered(job, reply);
            }
        }
        if !self.publish.jobs.is_empty() || self.publish.picking.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// The folder picker's answer, for the Connect dialog's folder field.
    pub(crate) fn host_folder_answered(&mut self, answer: Answer) {
        self.publish.picking = None;
        if let (Answer::Path(path), Some(dialog)) = (answer, self.publish.connect.as_mut()) {
            dialog.path = path.to_string_lossy().into_owned();
            dialog.tested = None;
            dialog.result = None;
        }
    }

    fn publish_answered(&mut self, job: Job, reply: Reply) {
        let reply = match reply {
            Reply::Failed(e) => return self.publish_failed(job, e),
            reply => reply,
        };
        match (job, reply) {
            (Job::Connect, Reply::Connected { host, said }) => {
                if let Some(dialog) = self.publish.connect.as_mut() {
                    dialog.testing = false;
                    dialog.tested = Some(host);
                    // The token has gone to the keychain: it is not kept here.
                    scrub(&mut dialog.token);
                    dialog.result = Some((true, said.clone()));
                }
                self.status = said;
            }
            (Job::Draft, Reply::Drafted(draft)) => {
                self.status = format!("{} {}. {} {}", tr("Made draft"), draft.label, tr("Its link:"), draft.url);
                self.publish.draft = Some(draft);
                self.publish_refresh(false);
            }
            (Job::Versions(asked), Reply::Versions(versions)) => {
                self.publish.active = self.publish.active.min(versions.len().saturating_sub(1));
                if asked {
                    self.status = match versions.len() {
                        0 => tr("The host has no versions yet.").to_owned(),
                        1 => tr("The host keeps 1 version.").to_owned(),
                        n => format!("{} {n} {}", tr("The host keeps"), tr("versions.")),
                    };
                }
                self.publish.versions = versions;
            }
            (Job::Notes, Reply::Notes { files, said: told }) => {
                let mut said = Said::default();
                said.skipped.extend(told);
                for file in &files {
                    self.open_notes_text(&file.id, &file.json, &mut said);
                }
                self.notes_state_reset();
                self.finish_opening(said);
                if files.is_empty() {
                    self.status = tr("The host has no notes.").to_owned();
                }
            }
            (Job::Promote(label), Reply::Promoted) => {
                self.status = format!("{} {label} {}", tr("Draft"), tr("is now the live site."));
                self.publish_refresh(false);
            }
            (Job::Restore(label), Reply::Restored) => {
                self.status = format!("{} {label} {}", tr("Version"), tr("is back as the live site."));
                self.publish_refresh(false);
            }
            (Job::SetUp, Reply::SetUp) => {
                self.status = tr("Made the Worker. Making the draft now.").to_owned();
                self.make_draft();
            }
            (Job::Disconnect, Reply::Disconnected) => {
                if self.doc.set_host(None).is_ok() {
                    self.publish.versions.clear();
                    self.publish.draft = None;
                    self.status = tr("Disconnected. The host's password and token are removed from this computer's keychain.").to_owned();
                } else {
                    self.status = tr("Couldn't disconnect.").to_owned();
                }
            }
            (Job::Forget, Reply::Connected { host, .. }) => {
                // A test that was cancelled while it waited has come back with a host it kept: remove what it kept.
                if let Some(ask) = self.files.publish(Request::Disconnect { host }) {
                    self.publish.jobs.push((ask, Job::Forget));
                }
            }
            _ => {}
        }
    }

    fn publish_failed(&mut self, job: Job, e: webcraft_publish::PublishError) {
        match job {
            Job::Connect => {
                if let Some(dialog) = self.publish.connect.as_mut() {
                    dialog.testing = false;
                    dialog.result = Some((false, e.sentence().to_owned()));
                }
                self.status = e.sentence().to_owned();
            }
            Job::Draft if e.needs_set_up() => {
                self.publish.confirm = Some(Confirm { what: What::SetUp, fresh: true });
                self.status = tr("This Cloudflare account has no Worker of that name yet. Confirm to make it.").to_owned();
            }
            Job::Forget => {}
            job => {
                let what = match job {
                    Job::Draft => tr("Couldn't make the draft"),
                    Job::Versions(_) => tr("Couldn't list the versions"),
                    Job::Notes => tr("Couldn't get the notes"),
                    Job::Promote(_) => tr("Couldn't make it live"),
                    Job::Restore(_) => tr("Couldn't put it back"),
                    Job::SetUp => tr("Couldn't make the Worker"),
                    Job::Disconnect => tr("Couldn't disconnect"),
                    Job::Connect | Job::Forget => tr("Couldn't publish"),
                };
                self.fail(what, e.sentence());
            }
        }
    }

    /// The notes' list starts again at the top when new ones arrive.
    fn notes_state_reset(&mut self) {
        self.notes_state = crate::notes::NotesState::default();
    }

    /// Asks the host for its versions.
    fn publish_refresh(&mut self, asked: bool) {
        let Some(host) = self.doc.site().host.clone() else { return };
        if !self.running(|j| matches!(j, Job::Versions(_))) {
            let status = std::mem::take(&mut self.status);
            self.publish_start(Request::Versions { host }, Job::Versions(asked), tr("Asking the host for its versions…"));
            if !asked {
                self.status = status;
            }
        }
    }

    fn make_draft(&mut self) {
        let Some(host) = self.doc.site().host.clone() else { return };
        let site = Box::new(self.doc.site().clone());
        self.publish_start(Request::Draft { host, site }, Job::Draft, tr("Making the draft…"));
    }

    // -----------------------------------------------------------------------------------------
    // The area

    /// The Publish area's contents.
    pub(crate) fn publish_panel(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let Some(host) = self.doc.site().host.clone() else {
            ui.label(tr("No host is connected. A host is where the site is published: a folder, or Cloudflare."));
            if ui.add_enabled(!self.publish_busy(), Button::new(tr("Connect a host…"))).clicked() {
                self.open_connect();
            }
            return;
        };
        let can = capabilities_of(&host);
        let busy = self.publish_busy();
        ScrollArea::vertical().id_salt("webcraft-publish-scroll").auto_shrink([false, true]).show(ui, |ui| {
            ui.label(format!("{} {}", tr("Published to"), describe(&host)));
            ui.horizontal_wrapped(|ui| {
                if can.draft && ui.add_enabled(!busy, Button::new(tr("Make a draft"))).clicked() {
                    self.make_draft();
                }
                if can.notes && ui.add_enabled(!busy, Button::new(tr("Get notes"))).clicked() {
                    self.publish_notes(&host);
                }
                if can.versions && ui.add_enabled(!busy, Button::new(tr("Refresh versions"))).clicked() {
                    self.publish_refresh(true);
                }
                if ui.add_enabled(!busy, Button::new(tr("Disconnect"))).clicked() {
                    self.publish.confirm = Some(Confirm { what: What::Disconnect, fresh: true });
                }
            });
            if let Some(draft) = self.publish.draft.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Label::new(format!("{} {} {} {}", tr("Draft"), draft.label, tr("link:"), draft.url)).selectable(true));
                    if ui.button(tr("Copy link")).clicked() {
                        ctx.copy_text(draft.url.clone());
                        self.status = tr("Copied the draft link.").to_owned();
                    }
                });
            }
            self.versions_list(ui, &ctx, can);
            if matches!(host, HostRef::Folder { .. }) {
                ui.label(tr(
                    "A folder takes no notes by itself. A reader's draft saves a notes file: ask them to email it, put it in the folder's notes folder, and choose Get notes.",
                ));
            } else {
                ui.label(tr(
                    "The live site is at the Worker's workers.dev address. To use your own domain, add it to the Worker in Cloudflare (Workers & Pages, the Worker, Settings, Domains & Routes); WebCraft doesn't change DNS.",
                ));
            }
        });
    }

    fn publish_notes(&mut self, host: &HostRef) {
        self.publish_start(Request::Notes { host: host.clone(), since: None }, Job::Notes, tr("Getting the notes…"));
    }

    fn versions_list(&mut self, ui: &mut Ui, ctx: &Context, can: Can) {
        if self.publish.versions.is_empty() {
            ui.label(tr("No versions listed. Make a draft, or choose Refresh versions."));
            return;
        }
        let rows: Vec<String> = self.publish.versions.iter().map(row_text).collect();
        let active = self.publish.active.min(rows.len().saturating_sub(1));
        self.publish.active = active;
        let listening = self.lists_listening(ctx);
        let focus = std::mem::take(&mut self.publish.focus_list);
        ui.strong(tr("Versions"));
        let events = ui
            .push_id("webcraft-publish-versions", |ui| {
                ListBox::new(tr("Versions"), &rows, Some(active)).listening(listening).request_focus(focus).reveal_active(true).show(ui)
            })
            .inner;
        let busy = self.publish_busy();
        let version = self.publish.versions.get(active).cloned();
        let can_promote = can.promote && !busy && version.as_ref().is_some_and(|v| !v.was_live && !v.live);
        let can_restore = can.restore && !busy && version.as_ref().is_some_and(|v| v.was_live && !v.live);
        let mut ask: Option<What> = None;
        ui.horizontal(|ui| {
            if ui.add_enabled(can_promote, Button::new(tr("Make live"))).clicked()
                && let Some(v) = &version
            {
                ask = Some(What::Promote(v.clone()));
            }
            if ui.add_enabled(can_restore, Button::new(tr("Put back"))).clicked()
                && let Some(v) = &version
            {
                ask = Some(What::Restore(v.clone()));
            }
        });
        for event in events {
            match event {
                Event::Move(index) => self.publish.active = index,
                Event::Activate(index) => {
                    self.publish.active = index;
                    if let Some(v) = self.publish.versions.get(index).cloned() {
                        if can.promote && !busy && !v.was_live && !v.live {
                            ask = Some(What::Promote(v));
                        } else if can.restore && !busy && v.was_live && !v.live {
                            ask = Some(What::Restore(v));
                        } else if v.live {
                            self.status = tr("That version is the live site already.").to_owned();
                        }
                    }
                }
                Event::Delete(_) | Event::Shift(..) => {}
            }
        }
        if let Some(what) = ask {
            self.publish.confirm = Some(Confirm { what, fresh: true });
        }
    }

    // -----------------------------------------------------------------------------------------
    // Connect a host…

    /// Opens the Connect dialog, with the Worker name made from the site's name.
    pub(crate) fn open_connect(&mut self) {
        let worker = worker_name(&self.doc.site().name);
        self.publish.connect = Some(ConnectDialog {
            kind: Kind::Folder,
            path: String::new(),
            account: String::new(),
            worker,
            token: String::new(),
            gate: String::new(),
            fresh: true,
            tested: None,
            result: None,
            testing: false,
        });
    }

    /// The Connect dialog, and the confirmation, while they are open.
    pub(crate) fn publish_modals(&mut self, ctx: &Context) {
        self.connect_modal(ctx);
        self.confirm_modal(ctx);
    }

    fn connect_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.publish.connect.take() else { return };
        let busy = dialog.testing || self.publish.picking.is_some();
        #[derive(PartialEq)]
        enum Move {
            Stay,
            Cancel,
            Test,
            Keep,
            Choose,
        }
        let mut mv = Move::Stay;
        let mut edited = false;
        let token_id = Id::unique("webcraft-publish-token");
        egui::Modal::new(Id::unique("webcraft-publish-connect")).show(ctx, |ui| {
            let name = tr("Connect a host");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                mv = Move::Cancel;
            }
            ui.heading(name);
            ui.add_space(4.0);
            let group = tr("Publish to:");
            ui.label(group);
            ui.scope(|ui| {
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                    node.set_role(Role::RadioGroup);
                    node.set_label(group);
                });
                for (kind, label) in [(Kind::Folder, tr("A folder")), (Kind::Cloudflare, tr("Cloudflare"))] {
                    let radio = ui.radio(dialog.kind == kind, label);
                    if radio.clicked() && dialog.kind != kind {
                        dialog.kind = kind;
                        edited = true;
                    }
                    if kind == dialog.kind && std::mem::take(&mut dialog.fresh) {
                        radio.request_focus();
                    }
                }
            });
            ui.add_space(4.0);
            match dialog.kind {
                Kind::Folder => {
                    ui.label(tr("Any host that syncs a folder can serve what WebCraft puts there: drafts, the live site and every version."));
                    let label = ui.label(tr("Folder"));
                    edited |= ui.add(TextEdit::singleline(&mut dialog.path).desired_width(360.0)).labelled_by(label.id).changed();
                    if ui.add_enabled(!busy, Button::new(tr("Choose folder…"))).clicked() {
                        mv = Move::Choose;
                    }
                }
                Kind::Cloudflare => {
                    ui.label(tr(
                        "In Cloudflare, make an API token for your account with these permissions: Workers Scripts Edit, Workers R2 Storage Edit and Account Settings Read. Paste it below. WebCraft keeps it in this computer's keychain and never shows it again.",
                    ));
                    let label = ui.label(tr("Account id"));
                    edited |= ui.add(TextEdit::singleline(&mut dialog.account).desired_width(360.0)).labelled_by(label.id).changed();
                    let label = ui.label(tr("Worker name"));
                    edited |= ui.add(TextEdit::singleline(&mut dialog.worker).desired_width(240.0)).labelled_by(label.id).changed();
                    let label = ui.label(tr("API token"));
                    let token = ui.add(TextEdit::singleline(&mut dialog.token).id(token_id).password(true).desired_width(360.0)).labelled_by(label.id);
                    edited |= token.changed();
                    if dialog.tested.is_some() {
                        ui.label(tr("The token is kept in the keychain."));
                    }
                }
            }
            let label = ui.label(tr("Shared word (optional)"));
            edited |= ui.add(TextEdit::singleline(&mut dialog.gate).desired_width(200.0)).labelled_by(label.id).changed();
            ui.label(tr("Drafts ask for this word before they show. It is a door, not a lock: the word is written in the draft's pages."));
            if let Some((ok, text)) = &dialog.result {
                let colour = if *ok { ui.visuals().text_color() } else { ui.visuals().error_fg_color };
                ui.label(RichText::new(text.as_str()).color(colour));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, Button::new(tr("Test the connection"))).clicked() {
                    mv = Move::Test;
                }
                if ui.add_enabled(dialog.tested.is_some() && !busy, Button::new(tr("Connect"))).clicked() {
                    mv = Move::Keep;
                }
                if ui.button(tr("Cancel")).clicked() {
                    mv = Move::Cancel;
                }
            });
        });
        if edited && dialog.tested.is_some() {
            // What was tested is not what is typed now: its secrets go, and it must be tested again.
            self.publish.connect = Some(dialog);
            self.forget_tested();
            let Some(mut d) = self.publish.connect.take() else { return };
            d.result = None;
            dialog = d;
        }
        match mv {
            Move::Stay => self.publish.connect = Some(dialog),
            Move::Choose => {
                if let Some(ask) = self.files.host_folder() {
                    self.publish.picking = Some(ask);
                    self.pending.push((ask, crate::app::Pending::HostFolder));
                } else {
                    self.status = tr("Choosing a folder isn't available here. Type its path.").to_owned();
                }
                self.publish.connect = Some(dialog);
            }
            Move::Test => {
                let gate = Some(dialog.gate.clone()).filter(|g| !g.is_empty()).map(Secret::new);
                let setup = match dialog.kind {
                    Kind::Folder => Setup::Folder { path: dialog.path.trim().to_owned(), gate },
                    Kind::Cloudflare => Setup::Cloudflare {
                        account: dialog.account.trim().to_owned(),
                        worker: dialog.worker.trim().to_owned(),
                        token: Secret::new(dialog.token.clone()),
                        gate,
                    },
                };
                dialog.testing = true;
                dialog.result = None;
                self.publish.connect = Some(dialog);
                if !self.publish_start(Request::Connect { setup }, Job::Connect, tr("Testing the connection…"))
                    && let Some(d) = self.publish.connect.as_mut()
                {
                    d.testing = false;
                }
            }
            Move::Keep => {
                let Some(host) = dialog.tested.take() else {
                    self.publish.connect = Some(dialog);
                    return;
                };
                self.finish_connect(ctx, dialog, token_id, host);
            }
            Move::Cancel => {
                let mut dialog = dialog;
                scrub(&mut dialog.token);
                scrub(&mut dialog.gate);
                self.publish.connect = Some(dialog);
                self.forget_tested();
                self.publish.connect = None;
                // A test still waiting (on the network, or on a keychain that doesn't answer) is let go: Cancel never
                // waits for it, and Connect a host works again at once. If it comes back kept, it is removed again.
                for (_, job) in self.publish.jobs.iter_mut() {
                    if matches!(job, Job::Connect) {
                        *job = Job::Forget;
                    }
                }
                self.scrub_token_field(ctx, token_id);
                self.pending_focus = Some(crate::regions::Region::Publish);
                self.status = tr("Cancelled.").to_owned();
            }
        }
    }

    /// Keeps the tested host in the site, removing the secrets of the host it replaces.
    fn finish_connect(&mut self, ctx: &Context, mut dialog: ConnectDialog, token_id: Id, host: HostRef) {
        scrub(&mut dialog.token);
        scrub(&mut dialog.gate);
        self.scrub_token_field(ctx, token_id);
        let old = self.doc.site().host.clone();
        match self.doc.set_host(Some(host.clone())) {
            Ok(()) => {
                if let Some(old) = old
                    && old != host
                    && let Some(ask) = self.files.publish(Request::Disconnect { host: old })
                {
                    self.publish.jobs.push((ask, Job::Forget));
                }
                self.show_publish = true;
                self.pending_focus = Some(crate::regions::Region::Publish);
                self.publish.versions.clear();
                self.publish.draft = None;
                self.status = format!("{} {}. {}", tr("Connected to"), describe(&host), tr("Save the site to keep the connection."));
                self.publish_refresh(false);
            }
            Err(why) => {
                // Not kept: its secrets are removed again.
                if let Some(ask) = self.files.publish(Request::Disconnect { host }) {
                    self.publish.jobs.push((ask, Job::Forget));
                }
                self.fail(tr("Couldn't connect"), why);
            }
        }
    }

    /// egui keeps a text field's undo history; the token's is dropped so no copy of it stays in the window's memory.
    fn scrub_token_field(&self, ctx: &Context, id: Id) {
        if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, id) {
            state.clear_undoer();
            state.store(ctx, id);
        }
    }

    // -----------------------------------------------------------------------------------------
    // The confirmation

    /// The one place going live and going back are asked for, and the only code that makes those requests.
    fn confirm_modal(&mut self, ctx: &Context) {
        let Some(mut confirm) = self.publish.confirm.take() else { return };
        let site = self.doc.site().name.clone();
        let (title, question, yes, detail) = match &confirm.what {
            What::Promote(v) => (
                tr("Make live"),
                format!("{} {} {} {site} {}", tr("Make draft"), v.label, tr("of"), tr("the live site?")),
                format!("{} {} {}", tr("Make draft"), v.label, tr("live")),
                tr("The version that is live now is kept, and can be put back."),
            ),
            What::Restore(v) => (
                tr("Put back"),
                format!("{} {} {} {site} {}", tr("Put version"), v.label, tr("of"), tr("back as the live site?")),
                format!("{} {} {}", tr("Put version"), v.label, tr("back")),
                tr("The version that is live now is kept."),
            ),
            What::Disconnect => (
                tr("Disconnect"),
                format!("{} {site} {}", tr("Disconnect"), tr("from its host?")),
                tr("Yes, disconnect").to_owned(),
                tr("This removes the host's password and token from this computer's keychain. What is already published stays where it is."),
            ),
            What::SetUp => (
                tr("Make the Worker"),
                tr("This Cloudflare account has no Worker of that name. Make it?").to_owned(),
                tr("Make the Worker").to_owned(),
                tr("Until a draft is made live, it shows a page that says the site isn't published yet."),
            ),
        };
        #[derive(PartialEq)]
        enum Move {
            Stay,
            Cancel,
            Yes,
        }
        let mut mv = Move::Stay;
        let mut fresh = std::mem::take(&mut confirm.fresh);
        egui::Modal::new(Id::unique("webcraft-publish-confirm")).show(ctx, |ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::AlertDialog);
                node.set_modal();
                node.set_label(title);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                mv = Move::Cancel;
            }
            ui.heading(title);
            ui.label(question.as_str());
            ui.label(detail);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                // The keyboard starts on Cancel, so a stray Enter changes nothing.
                let cancel = ui.add(Button::new(tr("Cancel")));
                if std::mem::take(&mut fresh) {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    mv = Move::Cancel;
                }
                if ui.add(Button::new(yes.as_str())).clicked() {
                    mv = Move::Yes;
                }
            });
        });
        match mv {
            Move::Stay => self.publish.confirm = Some(confirm),
            Move::Cancel => {
                self.pending_focus = Some(crate::regions::Region::Publish);
                self.status = tr("Cancelled.").to_owned();
            }
            Move::Yes => {
                self.pending_focus = Some(crate::regions::Region::Publish);
                self.confirmed(confirm.what);
            }
        }
    }

    /// What the confirmed button does. This function is the only place in the editor that makes a `Promote` or `Restore`.
    fn confirmed(&mut self, what: What) {
        let Some(host) = self.doc.site().host.clone() else { return };
        match what {
            What::Promote(version) => {
                let label = version.label.clone();
                self.publish_start(Request::Promote { host, draft: version.id }, Job::Promote(label), tr("Making the draft live…"));
            }
            What::Restore(version) => {
                let label = version.label.clone();
                self.publish_start(Request::Restore { host, version: version.id }, Job::Restore(label), tr("Putting the version back…"));
            }
            What::Disconnect => {
                self.publish_start(Request::Disconnect { host }, Job::Disconnect, tr("Disconnecting…"));
            }
            What::SetUp => {
                self.publish_start(Request::SetUp { host }, Job::SetUp, tr("Making the Worker…"));
            }
        }
    }
}
