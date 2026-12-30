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
use std::time::{Duration, Instant};
use webcraft_model::HostRef;

use webcraft_publish::{Can, Decision, Draft, Outcome, Reply, Request, Secret, Setup, Version, capabilities_of};

mod status;

use crate::files::{Answer, Ask};
use crate::listbox::{Event, ListBox};
use crate::notes::Said;
use crate::tips::Tip;
use crate::{App, tr};

/// What a request in flight is for, so its answer is told right.
#[derive(Clone, Debug)]
pub(crate) enum Job {
    /// The Connect dialog's test.
    Connect,
    Draft,
    /// The list of versions; the flag says whether a person asked for it (so the status line says how many).
    Versions(bool),
    Notes,
    /// A check of the live site (the Status tab, WC-22b).
    Check,
    /// A read of a served site's own status (the Status tab, issue 69).
    Status,
    Promote(String),
    Restore(String),
    SetUp,
    /// A look at where n3xu5's request to make a version live stands.
    Decision,
    /// Signing in to n3xu5 again.
    SignIn,
    Disconnect,
    /// The Files area's list of the host's files, and the one file it was asked to read or write.
    FilesList,
    FilesGet {
        path: String,
        /// The person was asked about replacing the file in the site's folder.
        replace: bool,
    },
    FilesPut(String),
    /// A secret removed that nothing waits for (a test that was left, an old host replaced), or a Connect test whose
    /// dialog was cancelled while it waited: if it comes back connected, what it kept is removed again.
    Forget,
}

/// Which host the Connect dialog is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Folder,
    Sftp,
    WebDav,
    S3,
    GitHub,
    Forgejo,
    Netlify,
    N3xu5,
    Cloudflare,
}

/// How often the window looks at a request n3xu5 was asked to make live, and how long it keeps looking (MEMBER-SITES §11).
const DECISION_EVERY: Duration = Duration::from_secs(5);
const DECISION_FOR: Duration = Duration::from_secs(600);
/// The sign-in and co-op addresses the Connect dialog starts with.
const N3XU5_ISSUER: &str = "https://sso.n3xu5.art";
const N3XU5_API: &str = "https://n3xu5.art";

/// A request n3xu5 was asked to make live, while the window waits for an owner to decide it on n3xu5.art.
struct Waiting {
    /// "Draft 4 is" or "Version 3 is back": what the version is called in the sentences.
    label: String,
    /// Whether it was put back (restore) and not made live (promote).
    back: bool,
    request: String,
    started: Instant,
    last: Instant,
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
    /// SFTP: the server, the user name, the port (as typed) and the folder on the server.
    sftp_host: String,
    sftp_user: String,
    sftp_port: String,
    sftp_path: String,
    /// WebDAV: the folder's address, the user name and the password (scrubbed like the token).
    dav_url: String,
    dav_user: String,
    dav_password: String,
    /// S3: the service, the region, the bucket, the key prefix, path-style addressing, the access key id and the secret.
    s3_endpoint: String,
    s3_region: String,
    s3_bucket: String,
    s3_prefix: String,
    s3_path_style: bool,
    s3_key: String,
    s3_secret: String,
    /// A git host: the server (Forgejo or Gitea only), the owner, the repository, the branch and the folder of the repository the site is at the
    /// top of. The access token (git and Netlify) is `token`, and Netlify's site is `netlify_site`.
    git_base: String,
    git_owner: String,
    git_repo: String,
    git_branch: String,
    git_folder: String,
    netlify_site: String,
    /// n3xu5: where people sign in and the co-op's address, folded under Advanced.
    n3xu5_issuer: String,
    n3xu5_api: String,
    /// The live site is at the top of the folder (or prefix), with WebCraft's other parts under `_webcraft/`.
    live_at_top: bool,
    /// The public address as typed (WC-22b2), and whether the person chose "Use another address" over the one the host reported.
    public: String,
    public_other: bool,
    /// The first control has not had the keyboard yet.
    fresh: bool,
    /// The host that passed the test and is waiting to be kept (its secrets are in the keychain already).
    tested: Option<HostRef>,
    /// What the test found, or why it failed.
    result: Option<(bool, String)>,
    /// A test is running.
    testing: bool,
}

impl ConnectDialog {
    /// Overwrites every typed secret and empties it.
    fn scrub_all(&mut self) {
        scrub(&mut self.token);
        scrub(&mut self.gate);
        scrub(&mut self.dav_password);
        scrub(&mut self.s3_key);
        scrub(&mut self.s3_secret);
    }
}

/// The ids of the password fields, so their undo history can be dropped too.
fn secret_field_ids() -> [Id; 3] {
    [Id::unique("webcraft-publish-dav-password"), Id::unique("webcraft-publish-s3-key"), Id::unique("webcraft-publish-s3-secret")]
}

/// A labelled one-line field; its label is its accessible name. Returns whether it changed.
fn labelled(ui: &mut Ui, label: &str, tip: &'static str, value: &mut String, width: f32, secret: Option<Id>) -> bool {
    let label = ui.label(label);
    let mut edit = TextEdit::singleline(value).desired_width(width);
    if let Some(id) = secret {
        edit = edit.id(id).password(true);
    }
    ui.add(edit).labelled_by(label.id).tip(tip).changed()
}

/// Which address shows the site and which shows drafts, in words, for the choice made now. `random_drafts` is whether a
/// draft's folder has a random name in it: a folder kept by WebCraft in its own live folder does not (it is on this computer,
/// and nobody reaches it by address), every other choice does.
fn where_it_shows(top: bool, noun: &str, random_drafts: bool) -> String {
    let drafts = if random_drafts {
        tr("A draft's link has a random name in it, and anyone you give the link to can see the draft.")
    } else {
        tr("A draft's folder is named by its number, with no random name, so anyone who can reach the folder can see the drafts.")
    };
    if top {
        format!(
            "{} {noun} {} {drafts}",
            tr("The address of the"),
            tr("itself shows the site. Drafts and earlier versions are kept in its _webcraft folder."),
        )
    } else {
        let at = if random_drafts { tr("drafts/<number>-<random name>") } else { tr("drafts/<number>") };
        format!("{} {noun} {} {at}. {drafts}", tr("The web address of the"), tr("shows the site at its live folder, and drafts at"))
    }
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
    /// An agent asked for this question (`ask_to_publish`, `ask_to_put_back`): the window says "Claude asks:" and the
    /// answer is reported to it. The question, its default (Cancel) and what confirming does are the same as ever.
    by_claude: bool,
}

pub(crate) use crate::asked::{AgentVersion, AskAnswer, Asked};

/// The Publish area's own state.
#[derive(Default)]
pub(crate) struct PublishState {
    pub(crate) jobs: Vec<(Ask, Job)>,
    /// The Files area's own state.
    pub(crate) files: crate::files_area::FilesState,
    /// The folder picker's question, while it is open.
    picking: Option<Ask>,
    versions: Vec<Version>,
    pub(crate) draft: Option<Draft>,
    active: usize,
    focus_list: bool,
    pub(crate) connect: Option<ConnectDialog>,
    confirm: Option<Confirm>,
    /// The last question an agent asked, and how it was answered.
    pub(crate) asked: Option<Asked>,
    /// A request to make a version live that n3xu5 is waiting on an owner for.
    waiting: Option<Waiting>,
    /// How often that request is looked at (tests shorten it).
    decision_every: Option<Duration>,
    /// Which view of the area shows, and the Status tab's check.
    tab: status::Tab,
    status: status::StatusState,
    /// The host details dialog (WC-22b2), while it is open.
    details: Option<DetailsDialog>,
}

/// The host details' public-address field: which host it is for, the text, whether the person chose "Use another address" for a host
/// that reported its own, whether the keyboard still has to be moved in, and why the last save was refused.
struct DetailsDialog {
    host: String,
    text: String,
    other: bool,
    fresh: bool,
    error: Option<String>,
}

/// Whether the provider reports where people see the site (so the person isn't asked): a git host's pages address is worked out from
/// its settings, Netlify, n3xu5 and Cloudflare say when they are connected. A folder, SFTP, WebDAV or S3 host can't know.
fn provider_knows(kind: Kind) -> bool {
    matches!(kind, Kind::GitHub | Kind::Forgejo | Kind::Netlify | Kind::N3xu5 | Kind::Cloudflare)
}

fn host_knows(host: &HostRef) -> bool {
    matches!(host, HostRef::GitHub { .. } | HostRef::Forgejo { .. } | HostRef::Netlify { .. } | HostRef::N3xu5 { .. } | HostRef::Cloudflare { .. })
}

/// What a public address field holds, made into an address to keep: empty is none, anything else must pass the model's check.
fn typed_public(text: &str) -> Result<Option<String>, String> {
    let text = text.trim();
    if text.is_empty() {
        Ok(None)
    } else if webcraft_model::public_address_ok(text) {
        Ok(Some(text.to_owned()))
    } else {
        let mut why = tr("The public address can't be used: ").to_owned();
        why.push_str(webcraft_model::PUBLIC_ADDRESS_SENTENCE);
        Err(why)
    }
}

/// Overwrites a typed secret's bytes in place, then empties it. Best effort: a `String` that grew may have left older copies.
fn scrub(text: &mut String) {
    let filler = "x".repeat(text.len());
    text.replace_range(.., &filler);
    text.clear();
}

/// What a host is, in words a person reads. No secret is in a `HostRef`.
pub(crate) fn describe(host: &HostRef) -> String {
    match host {
        HostRef::Folder { path, .. } => format!("{} {path}", tr("the folder")),
        HostRef::Cloudflare { worker, .. } => format!("{} {worker}", tr("Cloudflare, Worker")),
        HostRef::Sftp { user, host, .. } => format!("{} {user}@{host}", tr("the SFTP server")),
        HostRef::WebDav { url, .. } => format!("{} {url}", tr("the WebDAV folder")),
        HostRef::S3 { bucket, .. } => format!("{} {bucket}", tr("the bucket")),
        HostRef::GitHub { owner, repo, branch, .. } => format!("{} {owner}/{repo}, {} {branch}", tr("GitHub, the repository"), tr("branch")),
        HostRef::Forgejo { base, owner, repo, branch, .. } => format!("{base}, {} {owner}/{repo}, {} {branch}", tr("the repository"), tr("branch")),
        HostRef::Netlify { site, .. } => format!("{} {site}", tr("Netlify, the site")),
        HostRef::N3xu5 { name, site, .. } => {
            if name.is_empty() {
                format!("{} {site}", tr("n3xu5, the site"))
            } else {
                format!("{} {name}", tr("n3xu5, the site"))
            }
        }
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
    // 63 characters: one DNS label (RFC 1035 §2.3.4), which a host may make of the name. It was 40, for taste.
    let out: String = out.trim_end_matches('-').chars().take(63).collect();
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

    /// The last question an agent asked, and the draft's label and address, for `publish_status`.
    pub(crate) fn publish_status_parts(&self) -> (Option<Asked>, Option<(String, String)>) {
        (self.publish.asked.clone(), self.publish.draft.as_ref().map(|d| (d.label.clone(), d.url.clone())))
    }

    /// Whether publishing work is in flight.
    pub(crate) fn publish_busy(&self) -> bool {
        self.publish.jobs.iter().any(|(_, job)| !matches!(job, Job::Forget)) || self.publish.picking.is_some()
    }

    /// Whether a Publish dialog is open.
    pub(crate) fn publish_dialog_open(&self) -> bool {
        self.publish.connect.is_some() || self.publish.confirm.is_some() || self.publish.details.is_some() || self.publish.files.confirm.is_some()
    }

    fn running(&self, wanted: fn(&Job) -> bool) -> bool {
        self.publish.jobs.iter().any(|(_, job)| wanted(job))
    }

    /// Starts a request and says what is being done.
    pub(crate) fn publish_start(&mut self, request: Request, job: Job, saying: &str) -> bool {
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
        self.decision_poll();
        if !self.publish.jobs.is_empty() || self.publish.picking.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else if self.publish.waiting.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// While a request n3xu5 was asked to make live is open, looks at where it stands every few seconds, for at most ten minutes.
    /// It reads; it changes nothing on n3xu5.
    fn decision_poll(&mut self) {
        let every = self.publish.decision_every.unwrap_or(DECISION_EVERY);
        let Some(waiting) = self.publish.waiting.as_ref() else { return };
        if waiting.started.elapsed() > DECISION_FOR {
            self.publish.waiting = None;
            self.status = tr("n3xu5 hasn't had an answer in ten minutes. The request stays open on n3xu5.art: choose Refresh versions later to see whether it was made live.").to_owned();
            let outcome = self.status.clone();
            self.tell_asker(outcome);
            return;
        }
        if self.running(|j| matches!(j, Job::Decision)) || waiting.last.elapsed() < every {
            return;
        }
        let request = waiting.request.clone();
        let Some(host) = self.doc.site().host.clone() else { return };
        if let Some(w) = self.publish.waiting.as_mut() {
            w.last = Instant::now();
        }
        if let Some(ask) = self.files.publish(Request::Decision { host, request }) {
            self.publish.jobs.push((ask, Job::Decision));
        }
    }

    /// Tests look at a request sooner than every five seconds.
    #[doc(hidden)]
    pub fn set_decision_every(&mut self, every: Duration) {
        self.publish.decision_every = Some(every);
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
            (Job::Check, reply @ Reply::Checked { .. }) => self.check_answered(reply),
            (Job::Status, Reply::Status { status, at }) => self.served_status_answered(status, at),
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
            (Job::Promote(label), Reply::Promoted(Outcome::Live)) => {
                self.status = format!("{} {label} {}", tr("Draft"), tr("is now the live site."));
                self.tell_asker(self.status.clone());
                self.publish_refresh(false);
            }
            (Job::Restore(label), Reply::Restored(Outcome::Live)) => {
                self.status = format!("{} {label} {}", tr("Version"), tr("is back as the live site."));
                self.tell_asker(self.status.clone());
                self.publish_refresh(false);
            }
            (Job::Promote(label), Reply::Promoted(Outcome::Asked { approve, request })) => self.asked_to_go_live(label, false, approve, request),
            (Job::Restore(label), Reply::Restored(Outcome::Asked { approve, request })) => self.asked_to_go_live(label, true, approve, request),
            (Job::Decision, Reply::Decided(decision)) => self.decided(decision),
            (Job::SignIn, Reply::SignedIn(said)) => {
                self.status = format!("{said} {}", tr("You are signed in to n3xu5 again."));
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
                    self.publish.files.forget_host();
                    self.status = tr("Disconnected. The host's password and token are removed from this computer's keychain.").to_owned();
                } else {
                    self.status = tr("Couldn't disconnect.").to_owned();
                }
            }
            (Job::FilesList, Reply::HostFiles(files)) => self.files_listed(files),
            (Job::FilesGet { path, replace }, Reply::HostGot { bytes, .. }) => self.files_got(path, replace, bytes),
            (Job::FilesPut(path), Reply::HostPut { replaced, .. }) => self.files_put_done(path, replaced),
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
                self.publish.confirm = Some(Confirm { what: What::SetUp, fresh: true, by_claude: false });
                self.status = tr("This Cloudflare account has no Worker of that name yet. Confirm to make it.").to_owned();
            }
            Job::Forget => {}
            // A look that failed ends the wait: the person can choose Refresh versions to see where things stand.
            Job::Decision => {
                self.publish.waiting = None;
                let outcome = format!("{}: {}", tr("Couldn't look at the request on n3xu5"), e.sentence());
                self.tell_asker(outcome);
                self.fail(tr("Couldn't look at the request on n3xu5"), e.sentence());
            }
            job => {
                let what = match job {
                    Job::Draft => tr("Couldn't make the draft"),
                    Job::Versions(_) => tr("Couldn't list the versions"),
                    Job::Notes => tr("Couldn't get the notes"),
                    Job::Check => tr("Couldn't check the site"),
                    Job::Status => tr("Couldn't read the server's status"),
                    Job::Promote(_) => tr("Couldn't make it live"),
                    Job::Restore(_) => tr("Couldn't put it back"),
                    Job::SetUp => tr("Couldn't make the Worker"),
                    Job::SignIn => tr("Couldn't sign in to n3xu5"),
                    Job::Disconnect => tr("Couldn't disconnect"),
                    Job::FilesList => tr("Couldn't list the host's files"),
                    Job::FilesGet { .. } => tr("Couldn't get the file"),
                    Job::FilesPut(_) => tr("Couldn't put the file"),
                    Job::Connect | Job::Forget | Job::Decision => tr("Couldn't publish"),
                };
                if matches!(job, Job::FilesList) {
                    self.files_list_failed(e.sentence());
                }
                if matches!(job, Job::Promote(_) | Job::Restore(_)) {
                    self.tell_asker(format!("{what}: {}", e.sentence()));
                }
                self.fail(what, e.sentence());
            }
        }
    }

    /// Records what came of a question an agent asked and the person confirmed.
    fn tell_asker(&mut self, outcome: String) {
        if let Some(asked) = self.publish.asked.as_mut()
            && asked.answer == AskAnswer::Confirmed
        {
            asked.outcome = Some(outcome);
        }
    }

    /// n3xu5 took the request and changed nothing: opens the page where an owner decides, and starts looking at the request.
    fn asked_to_go_live(&mut self, label: String, back: bool, approve: String, request: String) {
        let opened = self.files.open_link(&approve);
        self.status = if opened {
            tr("n3xu5 opened a page in your browser. Make it live there.").to_owned()
        } else {
            format!("{} {approve}", tr("WebCraft couldn't open your browser. An owner makes it live on this page:"))
        };
        if let Some(asked) = self.publish.asked.as_mut()
            && asked.answer == AskAnswer::Confirmed
        {
            asked.answer = AskAnswer::Requested;
            asked.outcome = Some(self.status.clone());
        }
        let now = Instant::now();
        self.publish.waiting = Some(Waiting { label, back, request, started: now, last: now });
    }

    /// Where the request n3xu5 was asked to make live stands, in words; a decision ends the wait.
    fn decided(&mut self, decision: Decision) {
        let Some(waiting) = self.publish.waiting.as_ref() else { return };
        let label = waiting.label.clone();
        let back = waiting.back;
        let (said, ended) = match decision {
            Decision::Pending => return,
            Decision::Approved => (
                if back {
                    format!("{} {label} {}", tr("Version"), tr("is back as the live site on n3xu5."))
                } else {
                    format!("{} {label} {}", tr("Draft"), tr("is now the live site on n3xu5."))
                },
                Some(true),
            ),
            Decision::Declined => (tr("An owner said not yet on n3xu5. Nothing was changed.").to_owned(), Some(false)),
            Decision::Superseded => {
                (tr("A newer request for this site took its place on n3xu5. Nothing was changed by this one.").to_owned(), Some(false))
            }
            Decision::Expired => {
                (tr("Nobody decided on n3xu5 in time, so the request ended. Ask again when an owner is ready.").to_owned(), Some(false))
            }
        };
        self.publish.waiting = None;
        self.status = said.clone();
        if let Some(asked) = self.publish.asked.as_mut()
            && asked.answer == AskAnswer::Requested
        {
            asked.answer = if ended == Some(true) { AskAnswer::Confirmed } else { AskAnswer::Declined };
            asked.outcome = Some(said);
        }
        if ended == Some(true) {
            self.publish_refresh(false);
        }
    }

    /// The notes' list starts again at the top when new ones arrive.
    fn notes_state_reset(&mut self) {
        self.notes_state = crate::notes::NotesState::default();
    }

    /// Asks the host for its versions.
    pub(crate) fn publish_refresh(&mut self, asked: bool) {
        let Some(host) = self.doc.site().host.clone() else { return };
        if !self.running(|j| matches!(j, Job::Versions(_))) {
            let status = std::mem::take(&mut self.status);
            self.publish_start(Request::Versions { host }, Job::Versions(asked), tr("Asking the host for its versions…"));
            if !asked {
                self.status = status;
            }
        }
    }

    pub(crate) fn make_draft(&mut self) {
        let Some(host) = self.doc.site().host.clone() else { return };
        let site = Box::new(self.doc.site().clone());
        let assets = match self.draft_assets(&site) {
            Ok(assets) => assets,
            Err(why) => return self.fail(tr("Can't make the draft yet"), why),
        };
        self.publish_start(Request::Draft { host, site, assets }, Job::Draft, tr("Making the draft…"));
    }

    /// Reads the local files the site's pages refer to (pictures, a video's poster, font files, files a link points at) from the
    /// site's folder, through `Files`, so the draft carries them. A file that can't be used is a Problem, named by its page, and
    /// nothing is sent. A site that refers to no local file needs no folder.
    fn draft_assets(&mut self, site: &webcraft_model::Site) -> Result<Vec<webcraft_publish::Asset>, String> {
        if webcraft_export::local_refs(site).is_empty() {
            return Ok(Vec::new());
        }
        let Some(dir) = self.site_dir() else {
            return Err(tr("The pages refer to files in the site's folder. Save the site first, so it has a folder.").to_owned());
        };
        let files = &mut self.files;
        webcraft_publish::assets_of(site, |rel| files.site_asset_read(&dir, rel)).map_err(|problems| {
            let lines: Vec<String> = problems
                .iter()
                .map(|problem| {
                    let title = match problem {
                        webcraft_export::Problem::FileUnusable { page, .. } => site
                            .pages
                            .iter()
                            .find(|p| p.slug == *page)
                            .map(|p| if p.title.trim().is_empty() { p.slug.clone() } else { p.title.clone() })
                            .unwrap_or_default(),
                        _ => String::new(),
                    };
                    crate::problems::sentence(&title, problem)
                })
                .collect();
            lines.join("\n")
        })
    }

    // -----------------------------------------------------------------------------------------
    // What an agent may do here: make a draft, list versions, and ask. Nothing in this section goes live or puts back.

    /// Starts making a draft, for the agent tool `make_draft`. The link comes with the host's answer, which `publish_status`
    /// reports. `Err` is the sentence for why it can't start.
    pub(crate) fn agent_make_draft(&mut self) -> Result<(), String> {
        let Some(host) = self.doc.site().host.clone() else {
            return Err(tr("No host is connected. The person connects one in the Publish area (Connect a host…).").to_owned());
        };
        if !capabilities_of(&host).draft {
            return Err(tr("This host can't hold drafts.").to_owned());
        }
        if self.publish_busy() {
            return Err(tr("WebCraft is still working with the host. Try again in a moment.").to_owned());
        }
        self.publish.draft = None;
        self.make_draft();
        Ok(())
    }

    /// The versions the window knows of, and whether it has started asking the host for them again.
    pub(crate) fn agent_versions(&mut self) -> Result<(Vec<AgentVersion>, bool), String> {
        if self.doc.site().host.is_none() {
            return Err(tr("No host is connected. The person connects one in the Publish area (Connect a host…).").to_owned());
        }
        let refreshing = !self.publish_busy();
        if refreshing {
            self.publish_refresh(false);
        }
        let list = self
            .publish
            .versions
            .iter()
            .map(|v| AgentVersion {
                id: v.id.clone(),
                label: v.label.clone(),
                state: if v.live {
                    "live"
                } else if v.was_live {
                    "was_live"
                } else {
                    "draft"
                },
                when: v.when.clone(),
            })
            .collect();
        Ok((list, refreshing))
    }

    /// Shows the person the confirmation that "Make live" (`put_back` false) or "Put back" (true) shows, with "Claude asks:"
    /// in front. It changes nothing itself: the keyboard starts on Cancel, Esc declines, and only the confirm button, pressed by
    /// the person, does anything (`confirmed`). `which` is a version's id or label; for going live it may be left out, which
    /// means the newest draft. `Err` is the sentence for the agent. A second ask while one is open is refused.
    pub(crate) fn claude_asks(&mut self, put_back: bool, which: Option<&str>) -> Result<String, String> {
        if self.publish.confirm.is_some() {
            return Err(tr("The person is still deciding about the last one.").to_owned());
        }
        self.refuse_while_asking()?;
        let Some(host) = self.doc.site().host.clone() else {
            return Err(tr("No host is connected. The person connects one in the Publish area (Connect a host…).").to_owned());
        };
        let can = capabilities_of(&host);
        let versions = &self.publish.versions;
        let chosen = match which {
            Some(name) => versions.iter().find(|v| v.id == name || v.label == name),
            // The newest draft: the list is newest first, as the host gives it.
            None if !put_back => versions.iter().find(|v| !v.live && !v.was_live),
            None => None,
        };
        let Some(version) = chosen.cloned() else {
            return Err(if versions.is_empty() {
                tr("WebCraft doesn't know of any versions yet. Make a draft, or call versions, then ask again.").to_owned()
            } else {
                tr("There is no such version. Call versions to see what there is.").to_owned()
            });
        };
        let (what, sentence) = if put_back {
            if !can.restore {
                return Err(tr("This host can't put an earlier version back.").to_owned());
            }
            if !version.was_live || version.live {
                return Err(tr("Only a version that was live and isn't now can be put back.").to_owned());
            }
            (What::Restore(version.clone()), format!("{} {} {}", tr("put version"), version.label, tr("back as the live site")))
        } else {
            if !can.promote {
                return Err(tr("This host can't make a draft the live site.").to_owned());
            }
            if version.live || version.was_live {
                return Err(tr("Only a draft that has never been live can be made the live site.").to_owned());
            }
            (What::Promote(version.clone()), format!("{} {} {}", tr("make draft"), version.label, tr("the live site")))
        };
        self.publish.confirm = Some(Confirm { what, fresh: true, by_claude: true });
        self.publish.asked = Some(Asked { answer: AskAnswer::Waiting, what: sentence.clone(), outcome: None });
        self.status = format!("{} {sentence}?", tr("Claude asks:"));
        Ok(version.label)
    }

    // -----------------------------------------------------------------------------------------
    // The area

    /// The Publish area's contents.
    pub(crate) fn publish_panel(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let Some(host) = self.doc.site().host.clone() else {
            ui.label(tr("No host is connected. A host is where the site is published: a folder, a server over SFTP, a WebDAV folder, an S3-style bucket, or Cloudflare."));
            if ui
                .add_enabled(!self.publish_busy(), Button::new(tr("Connect a host…")))
                .tip(tr("Opens a window to choose where the site is published."))
                .clicked()
            {
                self.open_connect();
            }
            return;
        };
        let can = capabilities_of(&host);
        let busy = self.publish_busy();
        self.publish_tabs(ui);
        if self.publish.tab == status::Tab::Status {
            self.status_tab(ui, &host);
            return;
        }
        ScrollArea::vertical().id_salt("webcraft-publish-scroll").auto_shrink([false, true]).show(ui, |ui| {
            // Left-aligned and not justified: a long path that can't wrap would otherwise be spread out letter by letter.
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                let mut line = format!("{} {}", tr("Published to"), describe(&host));
                if let Some(address) = host.public_address() {
                    line = format!("{} {} {}", line, tr("Public address:"), address);
                }
                ui.add(egui::Label::new(line).wrap_mode(egui::TextWrapMode::Wrap));
            });

            ui.horizontal_wrapped(|ui| {
                if can.draft && ui.add_enabled(!busy, Button::new(tr("Make a draft"))).tip(tr("Publishes a copy for people to look at, without changing the live site.")).clicked() {
                    self.make_draft();
                }
                if can.notes && ui.add_enabled(!busy, Button::new(tr("Get notes"))).tip(tr("Fetches the notes people left on the draft.")).clicked() {
                    self.publish_notes(&host);
                }
                if can.versions && ui.add_enabled(!busy, Button::new(tr("Refresh versions"))).tip(tr("Asks the host for its list of published versions again.")).clicked() {
                    self.publish_refresh(true);
                }
                if matches!(host, HostRef::N3xu5 { .. }) && ui.add_enabled(!busy, Button::new(tr("Sign in to n3xu5 again"))).tip(tr("Opens your browser to sign in again, because the last sign-in ended.")).clicked() {
                    self.publish_start(Request::SignIn { host: host.clone() }, Job::SignIn, tr("Signing in to n3xu5: finish in your browser…"));
                }
                if ui.add_enabled(!busy, Button::new(tr("Host details…"))).tip(tr("Shows and changes the public address of this host.")).clicked() {
                    self.open_host_details(&host);
                }
                if ui.add_enabled(!busy, Button::new(tr("Disconnect"))).tip(tr("Forgets this host, after asking you first.")).clicked() {
                    self.publish.confirm = Some(Confirm { what: What::Disconnect, fresh: true, by_claude: false });
                }
            });
            if self.publish.waiting.is_some() {
                ui.label(tr("n3xu5 opened a page in your browser. Make it live there. WebCraft looks at the request every few seconds and says when an owner has decided."));
            }
            if let Some(draft) = self.publish.draft.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Label::new(format!("{} {} {} {}", tr("Draft"), draft.label, tr("link:"), draft.url)).selectable(true));
                    if ui.button(tr("Copy link")).tip(tr("Copies the draft's link, so you can send it to people.")).clicked() {
                        ctx.copy_text(draft.url.clone());
                        self.status = tr("Copied the draft link.").to_owned();
                    }
                });
            }
            self.versions_list(ui, &ctx, can);
            if matches!(host, HostRef::N3xu5 { .. }) {
                ui.label(tr(
                    "A draft's link is private to whoever has it: anyone you give it to can see the draft and leave notes. Making a draft live is approved on n3xu5.art by an owner of the site, in their own browser; WebCraft can only ask.",
                ));
            } else if !matches!(host, HostRef::Cloudflare { .. }) {
                ui.label(tr(
                    "A host that only holds files takes no notes by itself. A reader's draft saves a notes file: ask them to email it, put it in the host's notes folder, and choose Get notes.",
                ));
            } else {
                ui.label(tr(
                    "The live site is at the Worker's workers.dev address. To use your own domain, add it to the Worker in Cloudflare (Workers & Pages, the Worker, Settings, Domains & Routes); WebCraft doesn't change DNS.",
                ));
            }
        });
    }

    /// Opens the host details (WC-22b2), where the public address is edited.
    fn open_host_details(&mut self, host: &HostRef) {
        self.publish.details = Some(DetailsDialog {
            host: host.id().to_owned(),
            text: host.public().unwrap_or_default().to_owned(),
            other: false,
            fresh: true,
            error: None,
        });
    }

    /// The host details: the public address, shown, and editable. A provider that reports its own address keeps it until the person
    /// chooses "Use another address".
    fn details_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.publish.details.take() else { return };
        let Some(host) = self.doc.site().host.clone().filter(|h| h.id() == dialog.host) else {
            return;
        };
        #[derive(PartialEq)]
        enum Move {
            Stay,
            Cancel,
            Save,
        }
        let mut mv = Move::Stay;
        let current = host.public_address();
        let known = host_knows(&host) && current.is_some() && !dialog.other;
        let mut fresh = std::mem::take(&mut dialog.fresh);
        crate::dialog::show(ctx, "webcraft-publish-details", |ui| {
            let name = tr("Host details");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                mv = Move::Cancel;
            }
            ui.heading(name);
            ui.add(egui::Label::new(format!("{} {}", tr("Published to"), describe(&host))).wrap_mode(egui::TextWrapMode::Wrap));
            if known {
                ui.add(
                    egui::Label::new(format!("{} {}", tr("Public address:"), current.clone().unwrap_or_default()))
                        .wrap_mode(egui::TextWrapMode::Wrap),
                );
                ui.label(tr("WebCraft filled this in from the host. Where people see the site, so Status can check it."));
                let other = ui.button(tr("Use another address")).tip(tr("Lets you type a different public address."));
                if std::mem::take(&mut fresh) {
                    other.request_focus();
                }
                if other.clicked() {
                    dialog.other = true;
                    dialog.fresh = true;
                    dialog.text = host.public().map(str::to_owned).or(current.clone()).unwrap_or_default();
                }
            } else {
                let label = ui.label(tr("Public address (optional)"));
                let field = ui
                    .add(TextEdit::singleline(&mut dialog.text).desired_width(360.0))
                    .labelled_by(label.id)
                    .tip(tr("The address where people see the site, so Status can check it."));
                if std::mem::take(&mut fresh) {
                    field.request_focus();
                }
                if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    mv = Move::Save;
                }
                ui.label(tr("Where people see the site, so Status can check it. WebCraft can't tell where this host shows it."));
            }
            if let Some(why) = &dialog.error {
                crate::dialog::answer(ui, RichText::new(why.as_str()).color(ui.visuals().error_fg_color));
            }
            ui.add_space(6.0);
            crate::dialog::last_row(ui, |ui| {
                if !known && ui.button(tr("Save address")).tip(tr("Keeps this public address for the host.")).clicked() {
                    mv = Move::Save;
                }
                if ui
                    .button(if known { tr("Close") } else { tr("Cancel") })
                    .tip(if known { tr("Closes this window.") } else { tr("Closes this window and keeps no address.") })
                    .clicked()
                {
                    mv = Move::Cancel;
                }
            });
        });
        match mv {
            Move::Stay => self.publish.details = Some(dialog),
            Move::Cancel => {
                self.pending_focus = Some(crate::regions::Region::Publish);
            }
            Move::Save => match typed_public(&dialog.text) {
                Err(why) => {
                    dialog.error = Some(why.clone());
                    self.status = why;
                    self.publish.details = Some(dialog);
                }
                Ok(address) => {
                    let mut changed = host.clone();
                    changed.set_public(address);
                    match self.doc.set_host(Some(changed)) {
                        Ok(()) => {
                            self.status = tr("Saved the public address. Save the site to keep it.").to_owned();
                            self.pending_focus = Some(crate::regions::Region::Publish);
                        }
                        Err(why) => {
                            dialog.error = Some(why.to_string());
                            self.publish.details = Some(dialog);
                        }
                    }
                }
            },
        }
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
                ListBox::new(tr("Versions"), &rows, Some(active))
                    .click_activates(false)
                    .listening(listening)
                    .request_focus(focus)
                    .reveal_active(true)
                    .show(ui)
            })
            .inner;
        let busy = self.publish_busy();
        let version = self.publish.versions.get(active).cloned();
        let can_promote = can.promote && !busy && version.as_ref().is_some_and(|v| !v.was_live && !v.live);
        let can_restore = can.restore && !busy && version.as_ref().is_some_and(|v| v.was_live && !v.live);
        let mut ask: Option<What> = None;
        ui.horizontal(|ui| {
            if ui.add_enabled(can_promote, Button::new(tr("Make live"))).tip(tr("Makes the chosen version the one people see.")).clicked()
                && let Some(v) = &version
            {
                ask = Some(What::Promote(v.clone()));
            }
            if ui
                .add_enabled(can_restore, Button::new(tr("Put back")))
                .tip(tr("Makes the chosen earlier version the one people see again."))
                .clicked()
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
            self.publish.confirm = Some(Confirm { what, fresh: true, by_claude: false });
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
            sftp_host: String::new(),
            sftp_user: String::new(),
            sftp_port: "22".to_owned(),
            sftp_path: String::new(),
            dav_url: String::new(),
            dav_user: String::new(),
            dav_password: String::new(),
            s3_endpoint: String::new(),
            s3_region: String::new(),
            s3_bucket: String::new(),
            s3_prefix: String::new(),
            s3_path_style: false,
            s3_key: String::new(),
            s3_secret: String::new(),
            git_base: "https://codeberg.org".to_owned(),
            git_owner: String::new(),
            git_repo: String::new(),
            git_branch: "main".to_owned(),
            git_folder: String::new(),
            netlify_site: String::new(),
            n3xu5_issuer: N3XU5_ISSUER.to_owned(),
            n3xu5_api: N3XU5_API.to_owned(),
            live_at_top: false,
            public: String::new(),
            public_other: false,
            fresh: true,
            tested: None,
            result: None,
            testing: false,
        });
    }

    /// The Connect dialog, and the confirmation, while they are open.
    pub(crate) fn publish_modals(&mut self, ctx: &Context) {
        self.connect_modal(ctx);
        self.details_modal(ctx);
        self.confirm_modal(ctx);
        self.files_modal(ctx);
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
        crate::dialog::show(ctx, "webcraft-publish-connect", |ui| {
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
                // Side by side, wrapping: eight choices in a column would push the buttons off a small window.
                ui.horizontal_wrapped(|ui| {
                    for (kind, label) in [
                        (Kind::Folder, tr("A folder")),
                        (Kind::Sftp, tr("A server over SFTP")),
                        (Kind::WebDav, tr("A WebDAV folder")),
                        (Kind::S3, tr("An S3-style bucket")),
                        (Kind::GitHub, tr("A GitHub Pages branch")),
                        (Kind::Forgejo, tr("A Forgejo or Gitea Pages branch")),
                        (Kind::Netlify, tr("Netlify")),
                        (Kind::N3xu5, tr("n3xu5")),
                        (Kind::Cloudflare, tr("Cloudflare")),
                    ] {
                        let radio = ui.radio(dialog.kind == kind, label).tip(tr("Chooses the kind of host the site is published to."));
                        if radio.clicked() && dialog.kind != kind {
                            dialog.kind = kind;
                            edited = true;
                        }
                        if kind == dialog.kind && std::mem::take(&mut dialog.fresh) {
                            radio.request_focus();
                        }
                    }
                });
            });
            ui.add_space(4.0);
            match dialog.kind {
                Kind::Folder => {
                    ui.label(tr("Any host that syncs a folder can serve what WebCraft puts there: drafts, the live site and every version."));
                    let label = ui.label(tr("Folder"));
                    edited |= ui
                        .add(TextEdit::singleline(&mut dialog.path).desired_width(360.0))
                        .labelled_by(label.id)
                        .tip(tr("The folder on this computer the site is published into."))
                        .changed();
                    if ui.add_enabled(!busy, Button::new(tr("Choose folder…"))).tip(tr("Opens a window to pick the folder.")).clicked() {
                        mv = Move::Choose;
                    }
                }
                Kind::Sftp => {
                    ui.label(tr(
                        "WebCraft uses this computer's own sftp program and your own SSH keys and settings (your ssh agent and ~/.ssh/config). It holds no SSH password or key. If you have never connected to the server, run the ssh line it shows once in a terminal.",
                    ));
                    edited |= labelled(ui, tr("Server"), tr("The name or address of the server to connect to."), &mut dialog.sftp_host, 300.0, None);
                    edited |= labelled(ui, tr("User name"), tr("The name you sign in to the server with."), &mut dialog.sftp_user, 200.0, None);
                    edited |= labelled(ui, tr("Port"), tr("The number of the port the server listens on."), &mut dialog.sftp_port, 80.0, None);
                    edited |= labelled(
                        ui,
                        tr("Folder on the server (empty: the login folder)"),
                        tr("The folder on the server the site goes into."),
                        &mut dialog.sftp_path,
                        300.0,
                        None,
                    );
                }
                Kind::WebDav => {
                    ui.label(tr(
                        "A folder on a web server that speaks WebDAV. The password is sent only over https and is kept in this computer's keychain.",
                    ));
                    edited |= labelled(ui, tr("Folder address"), tr("The web address of the WebDAV folder."), &mut dialog.dav_url, 360.0, None);
                    edited |= labelled(
                        ui,
                        tr("User name (empty: none)"),
                        tr("The name you sign in to the folder with, if it needs one."),
                        &mut dialog.dav_user,
                        200.0,
                        None,
                    );
                    edited |= labelled(
                        ui,
                        tr("Password"),
                        tr("The password for the folder. It is kept in this computer\'s keychain."),
                        &mut dialog.dav_password,
                        240.0,
                        Some(secret_field_ids()[0]),
                    );
                    if dialog.tested.is_some() {
                        ui.label(tr("The password is kept in the keychain."));
                    }
                }
                Kind::S3 => {
                    ui.label(tr(
                        "Any bucket that speaks the S3 protocol (Amazon S3, Cloudflare R2, Backblaze B2, MinIO and others). Make an access key that can read, write and delete in this bucket only. WebCraft keeps it in this computer's keychain and never shows it again.",
                    ));
                    edited |=
                        labelled(ui, tr("Service address"), tr("The web address of the storage service."), &mut dialog.s3_endpoint, 360.0, None);
                    edited |= labelled(ui, tr("Region"), tr("The region the bucket is in."), &mut dialog.s3_region, 160.0, None);
                    edited |= labelled(ui, tr("Bucket"), tr("The name of the bucket the site goes into."), &mut dialog.s3_bucket, 240.0, None);
                    edited |= labelled(
                        ui,
                        tr("Folder inside the bucket (empty: the top)"),
                        tr("The folder inside the bucket the site goes into."),
                        &mut dialog.s3_prefix,
                        240.0,
                        None,
                    );
                    edited |= ui
                        .checkbox(&mut dialog.s3_path_style, tr("Put the bucket in the address path (for MinIO and servers on an IP address)"))
                        .tip(tr("Writes the bucket into the address path, which some servers need."))
                        .changed();
                    edited |= labelled(
                        ui,
                        tr("Access key id"),
                        tr("The id of the access key. It is kept in this computer\'s keychain."),
                        &mut dialog.s3_key,
                        240.0,
                        Some(secret_field_ids()[1]),
                    );
                    edited |= labelled(
                        ui,
                        tr("Secret access key"),
                        tr("The secret part of the access key. It is kept in this computer\'s keychain."),
                        &mut dialog.s3_secret,
                        240.0,
                        Some(secret_field_ids()[2]),
                    );
                    if dialog.tested.is_some() {
                        ui.label(tr("The access key is kept in the keychain."));
                    }
                }
                Kind::GitHub | Kind::Forgejo => {
                    if dialog.kind == Kind::GitHub {
                        ui.label(tr(
                            "A branch of a GitHub repository that GitHub Pages serves. Make a fine-grained personal access token (GitHub, Settings, Developer settings, Personal access tokens, Fine-grained tokens) for this one repository only, with the permission Contents set to Read and write and nothing else. WebCraft keeps it in this computer's keychain and never shows it again.",
                        ));
                        ui.label(tr(
                            "Turning on Pages is your job: in the repository's Settings, Pages, choose this branch. WebCraft changes no setting of the repository. Choose a private repository if your plan allows private Pages.",
                        ));
                    } else {
                        ui.label(tr(
                            "A branch of a repository on a Forgejo or Gitea server, such as Codeberg or your own. In the server's settings, Applications, make an access token that can read and write repositories. WebCraft keeps it in this computer's keychain and never shows it again.",
                        ));
                        ui.label(tr(
                            "Turning on the server's pages is your job (on Codeberg, a branch named pages, or a pages repository); WebCraft changes no setting of the repository.",
                        ));
                        edited |= labelled(
                            ui,
                            tr("Server address"),
                            tr("The web address of the server that holds the repository."),
                            &mut dialog.git_base,
                            360.0,
                            None,
                        );
                    }
                    edited |= labelled(ui, tr("Owner"), tr("The person or group that owns the repository."), &mut dialog.git_owner, 240.0, None);
                    edited |= labelled(ui, tr("Repository"), tr("The name of the repository."), &mut dialog.git_repo, 240.0, None);
                    edited |= labelled(ui, tr("Branch"), tr("The branch the site is written to."), &mut dialog.git_branch, 200.0, None);
                    edited |= labelled(
                        ui,
                        tr("Folder in the repository (empty: the top)"),
                        tr("The folder in the repository the site goes into."),
                        &mut dialog.git_folder,
                        240.0,
                        None,
                    );
                    let label = ui.label(tr("Access token"));
                    let token = ui
                        .add(TextEdit::singleline(&mut dialog.token).id(token_id).password(true).desired_width(360.0))
                        .labelled_by(label.id)
                        .tip(tr("The access token. It is kept in this computer's keychain."));
                    edited |= token.changed();
                    if dialog.tested.is_some() {
                        ui.label(tr("The token is kept in the keychain."));
                    }
                    ui.label(tr(
                        "Every change WebCraft makes is one commit on this branch; it never force-pushes and never touches a file it didn't write, so a README or CNAME stays. Drafts are kept in the _webcraft folder of the same branch, so the same Pages site serves them: anyone with a draft's link can see it, and anyone who can read the repository can find it. Test the connection reads the branch and makes no commit.",
                    ));
                }
                Kind::Netlify => {
                    ui.label(tr(
                        "Netlify's tokens can't be limited to one site: this token can do everything your Netlify account can. Make a separate Netlify account for this site and make the token there (User settings, Applications, Personal access tokens). WebCraft keeps it in this computer's keychain and never shows it again.",
                    ));
                    edited |=
                        labelled(ui, tr("Site id or name"), tr("The id or name of the site on this host."), &mut dialog.netlify_site, 300.0, None);
                    let label = ui.label(tr("Access token"));
                    let token = ui
                        .add(TextEdit::singleline(&mut dialog.token).id(token_id).password(true).desired_width(360.0))
                        .labelled_by(label.id)
                        .tip(tr("The access token. It is kept in this computer's keychain."));
                    edited |= token.changed();
                    if dialog.tested.is_some() {
                        ui.label(tr("The token is kept in the keychain."));
                    }
                    ui.label(tr(
                        "A draft is a Netlify deploy that isn't published, with its own address; anyone with the address can see it. Making a draft live replaces everything on the site with the draft's files. Netlify allows 3 deploys a minute and 100 a day, and a draft takes two.",
                    ));
                }
                Kind::N3xu5 => {
                    ui.label(tr(
                        "A member site on n3xu5. WebCraft opens your browser so you sign in on n3xu5's own page and choose the site there, or make a new one. WebCraft never sees your password: it gets a token for that one site, keeps it in this computer's keychain, and it ends after an hour (sign in again then).",
                    ));
                    ui.label(tr(
                        "A draft's link is private to whoever has it. Going live is approved on n3xu5.art by an owner of the site; an editor can make drafts and ask.",
                    ));
                    egui::CollapsingHeader::new(tr("Advanced")).id_salt("webcraft-publish-n3xu5-advanced").show(ui, |ui| {
                        edited |= labelled(
                            ui,
                            tr("Sign-in address"),
                            tr("The web address of the page where you sign in."),
                            &mut dialog.n3xu5_issuer,
                            360.0,
                            None,
                        );
                        edited |= labelled(ui, tr("n3xu5 address"), tr("The web address of the n3xu5 server."), &mut dialog.n3xu5_api, 360.0, None);
                    });
                    if dialog.tested.is_some() {
                        ui.label(tr("The sign-in is kept in the keychain."));
                    }
                }
                Kind::Cloudflare => {
                    ui.label(tr(
                        "In Cloudflare, make an API token for your account with these permissions: Workers Scripts Edit, Workers R2 Storage Edit and Account Settings Read. Paste it below. WebCraft keeps it in this computer's keychain and never shows it again.",
                    ));
                    let label = ui.label(tr("Account id"));
                    edited |= ui
                        .add(TextEdit::singleline(&mut dialog.account).desired_width(360.0))
                        .labelled_by(label.id)
                        .tip(tr("The id of your account on this host."))
                        .changed();
                    let label = ui.label(tr("Worker name"));
                    edited |= ui
                        .add(TextEdit::singleline(&mut dialog.worker).desired_width(240.0))
                        .labelled_by(label.id)
                        .tip(tr("The name of the worker that serves the site."))
                        .changed();
                    let label = ui.label(tr("API token"));
                    let token = ui
                        .add(TextEdit::singleline(&mut dialog.token).id(token_id).password(true).desired_width(360.0))
                        .labelled_by(label.id)
                        .tip(tr("The API token. It is kept in this computer's keychain."));
                    edited |= token.changed();
                    if dialog.tested.is_some() {
                        ui.label(tr("The token is kept in the keychain."));
                    }
                }
            }
            let reported = dialog.tested.as_ref().and_then(|h| h.public().map(str::to_owned));
            if provider_knows(dialog.kind) && reported.is_none() && dialog.tested.is_none() {
                ui.label(tr("Public address: WebCraft fills this in when you test the connection, so Status can check the site."));
            } else if let Some(address) = reported.as_ref().filter(|_| provider_knows(dialog.kind)) {
                ui.add(egui::Label::new(format!("{} {}", tr("Public address:"), address)).wrap_mode(egui::TextWrapMode::Wrap));
                if ui
                    .checkbox(&mut dialog.public_other, tr("Use another address"))
                    .tip(tr("Lets you type a different public address from the one the host reported."))
                    .changed()
                    && dialog.public_other
                    && dialog.public.is_empty()
                {
                    dialog.public = address.clone();
                }
            }
            if !provider_knows(dialog.kind) || reported.is_none() && dialog.tested.is_some() || dialog.public_other {
                // Typing here changes nothing that was tested, so the test stands.
                labelled(
                    ui,
                    tr("Public address (optional)"),
                    tr("The address where people see the site, so Status can check it."),
                    &mut dialog.public,
                    360.0,
                    None,
                );
                ui.label(tr("Where people see the site, so Status can check it. WebCraft can't tell where this host shows it."));
            }
            if !matches!(dialog.kind, Kind::Cloudflare | Kind::GitHub | Kind::Forgejo | Kind::Netlify | Kind::N3xu5) {
                edited |= ui
                    .checkbox(&mut dialog.live_at_top, tr("Show the site at the top of the folder"))
                    .tip(tr("Puts the live site at the top of the folder, not in a folder of its own."))
                    .changed();
                let noun = match dialog.kind {
                    Kind::S3 => tr("bucket folder"),
                    Kind::Cloudflare | Kind::Folder | Kind::Sftp | Kind::WebDav | Kind::GitHub | Kind::Forgejo | Kind::Netlify | Kind::N3xu5 => {
                        tr("folder")
                    }
                };
                ui.label(where_it_shows(dialog.live_at_top, noun, dialog.live_at_top || dialog.kind != Kind::Folder));
            }
            if dialog.kind != Kind::N3xu5 {
                let label = ui.label(tr("Shared word (optional)"));
                edited |= ui
                    .add(TextEdit::singleline(&mut dialog.gate).desired_width(200.0))
                    .labelled_by(label.id)
                    .tip(tr("A word people must type before a draft shows."))
                    .changed();
                ui.label(tr("Drafts ask for this word before they show. It is a door, not a lock: the word is written in the draft's pages."));
            }
            if let Some((ok, text)) = &dialog.result {
                let colour = if *ok { ui.visuals().text_color() } else { ui.visuals().error_fg_color };
                crate::dialog::answer(ui, RichText::new(text.as_str()).color(colour));
            }
            ui.add_space(6.0);
            crate::dialog::last_row(ui, |ui| {
                let test = if dialog.kind == Kind::N3xu5 { tr("Sign in with n3xu5") } else { tr("Test the connection") };
                if ui
                    .add_enabled(!busy, Button::new(test))
                    .tip(if dialog.kind == Kind::N3xu5 {
                        tr("Opens your browser so you can sign in.")
                    } else {
                        tr("Tries the connection and does not publish anything.")
                    })
                    .clicked()
                {
                    mv = Move::Test;
                }
                if ui
                    .add_enabled(dialog.tested.is_some() && !busy, Button::new(tr("Connect")))
                    .tip(tr("Keeps this host for the site. It works once the connection test has passed."))
                    .clicked()
                {
                    mv = Move::Keep;
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and connects nothing.")).clicked() {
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
                    Kind::Folder => Setup::Folder { path: dialog.path.trim().to_owned(), gate, live_at_top: dialog.live_at_top },
                    Kind::Sftp => Setup::Sftp {
                        host: dialog.sftp_host.trim().to_owned(),
                        user: dialog.sftp_user.trim().to_owned(),
                        port: dialog.sftp_port.trim().parse::<u16>().unwrap_or(0),
                        path: dialog.sftp_path.trim().to_owned(),
                        gate,
                        live_at_top: dialog.live_at_top,
                    },
                    Kind::WebDav => Setup::WebDav {
                        url: dialog.dav_url.trim().to_owned(),
                        user: dialog.dav_user.trim().to_owned(),
                        password: Some(dialog.dav_password.clone()).filter(|p| !p.is_empty()).map(Secret::new),
                        gate,
                        live_at_top: dialog.live_at_top,
                    },
                    Kind::S3 => Setup::S3 {
                        endpoint: dialog.s3_endpoint.trim().to_owned(),
                        region: dialog.s3_region.trim().to_owned(),
                        bucket: dialog.s3_bucket.trim().to_owned(),
                        prefix: dialog.s3_prefix.trim().trim_matches('/').to_owned(),
                        path_style: dialog.s3_path_style,
                        key_id: Secret::new(dialog.s3_key.trim().to_owned()),
                        secret: Secret::new(dialog.s3_secret.trim().to_owned()),
                        gate,
                        live_at_top: dialog.live_at_top,
                    },
                    Kind::GitHub => Setup::GitHub {
                        owner: dialog.git_owner.trim().to_owned(),
                        repo: dialog.git_repo.trim().to_owned(),
                        branch: dialog.git_branch.trim().to_owned(),
                        folder: dialog.git_folder.trim().trim_matches('/').to_owned(),
                        token: Secret::new(dialog.token.trim().to_owned()),
                        gate,
                    },
                    Kind::Forgejo => Setup::Forgejo {
                        base: dialog.git_base.trim().trim_end_matches('/').to_owned(),
                        owner: dialog.git_owner.trim().to_owned(),
                        repo: dialog.git_repo.trim().to_owned(),
                        branch: dialog.git_branch.trim().to_owned(),
                        folder: dialog.git_folder.trim().trim_matches('/').to_owned(),
                        token: Secret::new(dialog.token.trim().to_owned()),
                        gate,
                    },
                    Kind::Netlify => {
                        Setup::Netlify { site: dialog.netlify_site.trim().to_owned(), token: Secret::new(dialog.token.trim().to_owned()), gate }
                    }
                    Kind::N3xu5 => Setup::N3xu5 {
                        issuer: dialog.n3xu5_issuer.trim().trim_end_matches('/').to_owned(),
                        api: dialog.n3xu5_api.trim().trim_end_matches('/').to_owned(),
                    },
                    Kind::Cloudflare => Setup::Cloudflare {
                        account: dialog.account.trim().to_owned(),
                        worker: dialog.worker.trim().to_owned(),
                        token: Secret::new(dialog.token.clone()),
                        gate,
                    },
                };
                dialog.testing = true;
                dialog.result = None;
                let saying =
                    if dialog.kind == Kind::N3xu5 { tr("Signing in to n3xu5: finish in your browser…") } else { tr("Testing the connection…") };
                self.publish.connect = Some(dialog);
                if !self.publish_start(Request::Connect { setup }, Job::Connect, saying)
                    && let Some(d) = self.publish.connect.as_mut()
                {
                    d.testing = false;
                }
            }
            Move::Keep => {
                let Some(mut host) = dialog.tested.take() else {
                    self.publish.connect = Some(dialog);
                    return;
                };
                // A typed address is used when the provider can't say, or the person chose to use another one.
                if !provider_knows(dialog.kind) || host.public().is_none() || dialog.public_other {
                    match typed_public(&dialog.public) {
                        Ok(Some(address)) => host.set_public(Some(address)),
                        Ok(None) => {}
                        Err(why) => {
                            dialog.tested = Some(host);
                            dialog.result = Some((false, why));
                            self.publish.connect = Some(dialog);
                            return;
                        }
                    }
                }
                self.finish_connect(ctx, dialog, token_id, host);
            }
            Move::Cancel => {
                let mut dialog = dialog;
                dialog.scrub_all();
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
        dialog.scrub_all();
        self.scrub_token_field(ctx, token_id);
        let old = self.doc.site().host.clone();
        self.publish.files.forget_host();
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
                self.status =
                    format!("{} {} {}", tr("Connected to"), crate::i18n::stop(&describe(&host)), tr("Save the site to keep the connection."));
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
        for id in std::iter::once(id).chain(secret_field_ids()) {
            if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, id) {
                state.clear_undoer();
                state.store(ctx, id);
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // The confirmation

    /// The one place going live and going back are asked for, and the only code that makes those requests. An agent's
    /// `ask_to_publish` and `ask_to_put_back` open this same question (`claude_asks`); they change nothing themselves.
    fn confirm_modal(&mut self, ctx: &Context) {
        let Some(mut confirm) = self.publish.confirm.take() else { return };
        let site = self.doc.site().name.clone();
        // n3xu5 makes a version live only when an owner approves it on n3xu5.art: the confirmation says what happens next.
        let asks = matches!(self.doc.site().host, Some(HostRef::N3xu5 { .. }));
        let (title, question, yes, detail) = match &confirm.what {
            What::Promote(v) if asks => (
                tr("Ask to make live"),
                format!("{} {} {} {site} {}", tr("Ask n3xu5 to make draft"), v.label, tr("of"), tr("the live site?")),
                format!("{} {} {}", tr("Ask n3xu5 to make draft"), v.label, tr("live")),
                tr(
                    "WebCraft will ask n3xu5. An owner makes it live on n3xu5.art: WebCraft opens that page in your browser. Nothing changes until they do.",
                ),
            ),
            What::Restore(v) if asks => (
                tr("Ask to put back"),
                format!("{} {} {} {site} {}", tr("Ask n3xu5 to put version"), v.label, tr("of"), tr("back as the live site?")),
                format!("{} {} {}", tr("Ask n3xu5 to put version"), v.label, tr("back")),
                tr(
                    "WebCraft will ask n3xu5. An owner makes it live on n3xu5.art: WebCraft opens that page in your browser. Nothing changes until they do.",
                ),
            ),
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
        // An agent's question says so, in the title and the question: the person decides, not the agent.
        let (title, question) = if confirm.by_claude {
            (format!("{} {title}", tr("Claude asks:")), format!("{} {question}", tr("Claude asks:")))
        } else {
            (title.to_owned(), question)
        };
        crate::dialog::show(ctx, "webcraft-publish-confirm", |ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::AlertDialog);
                node.set_modal();
                node.set_label(title.as_str());
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                mv = Move::Cancel;
            }
            ui.heading(title.as_str());
            ui.label(question.as_str());
            ui.label(detail);
            ui.add_space(6.0);
            crate::dialog::last_row(ui, |ui| {
                // The keyboard starts on Cancel, so a stray Enter changes nothing.
                let cancel = ui.add(Button::new(tr("Cancel"))).tip(tr("Closes this window and changes nothing."));
                if std::mem::take(&mut fresh) {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    mv = Move::Cancel;
                }
                if ui.add(Button::new(yes.as_str())).tip(tr("Goes ahead as the question says.")).clicked() {
                    mv = Move::Yes;
                }
            });
        });
        match mv {
            Move::Stay => self.publish.confirm = Some(confirm),
            Move::Cancel => {
                self.pending_focus = Some(crate::regions::Region::Publish);
                self.status = tr("Cancelled.").to_owned();
                if confirm.by_claude
                    && let Some(asked) = self.publish.asked.as_mut()
                {
                    asked.answer = AskAnswer::Declined;
                }
            }
            Move::Yes => {
                self.pending_focus = Some(crate::regions::Region::Publish);
                if confirm.by_claude
                    && let Some(asked) = self.publish.asked.as_mut()
                {
                    asked.answer = AskAnswer::Confirmed;
                }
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
