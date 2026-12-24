//! The Publish area's **Status** tab (WC-22b, `docs/design.md` §16.3): the designer's view of the live site.
//!
//! **Check now** sends [`Request::Check`] to the Publish worker (`Files::publish`, off the frame), and the answer, a
//! `webcraft_check::Report`, stays on screen until the next check. The tab says in one sentence how the site is, lists the
//! pages and then the problems (each a row the keyboard reaches), says when it was checked, what is known of the certificate,
//! and which version is live. Nothing here tracks visitors: what is measured is the site.
//!
//! A site run with `webcraft-cli serve --status …` also answers its own status (`docs/status.md`). Given that address, **Read status**
//! sends [`Request::Status`] and the tab shows, in words, each flow's runs, failures and last failure, the rows of each collection, the
//! mail and outboxes waiting against their limits, and the posts the rate limit refused (issue 69). Only version 1 is read; any other
//! answer is said to be one WebCraft doesn't read.

use egui::accesskit::Role;
use egui::{Button, Context, EventFilter, Key, Modifiers, ScrollArea, Ui};
use webcraft_model::HostRef;
use webcraft_publish::{CertificateState, PageReport, Reply, Report, Request, RobotsState, ServedStatus, StatusV1, Version};

use super::Job;
use crate::listbox::{Event, ListBox};
use crate::tips::Tip;
use crate::{App, tr};

/// Which view of the Publish area is showing.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) enum Tab {
    #[default]
    Publish,
    Status,
}

/// What the last check found, as the tab shows it.
pub(crate) struct Checked {
    report: Report,
    /// When it finished, RFC 3339 in UTC.
    at: String,
    pages: Vec<String>,
    problems: Vec<String>,
}

/// What a status address last answered, as the tab shows it.
pub(crate) struct Served {
    /// The sentence first in the section, and said in the status line.
    summary: String,
    /// When it was read, RFC 3339 in UTC.
    at: String,
    /// One row for each count, in words.
    rows: Vec<String>,
}

/// The Status tab's own state.
#[derive(Default)]
pub(crate) struct StatusState {
    pub(crate) checked: Option<Checked>,
    page_row: usize,
    problem_row: usize,
    /// The address of the served site's status, as the person typed it. Kept while the document is open.
    served_address: String,
    served: Option<Served>,
    served_row: usize,
    /// The keyboard goes back to Check now once a check has finished (the button was off while it ran).
    focus_check: bool,
}

fn plural(n: usize, one: &'static str, many: &'static str) -> String {
    format!("{n} {}", if n == 1 { tr(one) } else { tr(many) })
}

fn count(n: u64, one: &'static str, many: &'static str) -> String {
    format!("{n} {}", if n == 1 { tr(one) } else { tr(many) })
}

/// The first sentence for a status answer.
fn served_summary(status: &ServedStatus) -> String {
    match status {
        ServedStatus::V1(s) => {
            let failures: u64 = s.flows.iter().map(|f| f.failures).sum();
            let mut out = if failures == 0 {
                format!("{} {}", tr("The server answered."), tr("No flow has failed since it started."))
            } else {
                format!("{} {} {}", tr("The server answered."), count(failures, "flow failure", "flow failures"), tr("since it started."))
            };
            let full =
                s.outboxes.iter().filter(|(_, waiting)| *waiting >= webcraft_publish::outbox_limit()).count() + usize::from(s.mail.0 >= s.mail.1);
            if full > 0 {
                out.push(' ');
                out.push_str(if full == 1 { tr("One place that holds messages is full.") } else { tr("Some places that hold messages are full.") });
            }
            out
        }
        ServedStatus::Failed(why) => format!("{} {why}.", tr("The server answered, but couldn't read its database:")),
        ServedStatus::NotRead(why) => format!("{} {why}.", tr("WebCraft can't read this status answer:")),
    }
}

/// One row for each count of a version 1 answer.
fn served_rows(s: &StatusV1) -> Vec<String> {
    let mut rows = Vec::new();
    for f in &s.flows {
        let failures = if f.failures == 0 { tr("no failures").to_owned() } else { count(f.failures, "failure", "failures") };
        let mut row = format!("{} {}: {}, {failures}, {} {}.", tr("Flow"), f.id, count(f.runs, "run", "runs"), f.refused, tr("refused"));
        if let Some(why) = &f.last_failure {
            row.push_str(&format!(" {} {why}.", tr("Last failure:")));
        }
        rows.push(row);
    }
    for (name, n) in &s.rows {
        rows.push(format!("{} {name}: {}", tr("Collection"), count(*n, "row", "rows")));
    }
    rows.push(format!("{} {} {} {}", tr("Mail for you:"), s.mail.0, tr("waiting, of at most"), s.mail.1));
    for (id, waiting) in &s.outboxes {
        rows.push(format!("{} {id}: {waiting} {} {}", tr("Outbox of"), tr("waiting, of at most"), webcraft_publish::outbox_limit()));
    }
    rows.push(format!("{} {}", tr("Posts refused by the rate limit:"), s.rate_limited));
    rows
}

/// "Read 3 Dec, 14:05 UTC." from an RFC 3339 time.
fn read_line(at: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(at) {
        Ok(t) => format!("{} {}.", tr("Read"), t.with_timezone(&chrono::Utc).format("%-d %b, %H:%M UTC")),
        Err(_) => format!("{}.", tr("Read")),
    }
}

/// The path of a page address, for a row.
fn short(url: &str, origin: &str) -> String {
    let rest = url.strip_prefix(origin).unwrap_or(url);
    if rest.is_empty() { "/".to_owned() } else { rest.to_owned() }
}

fn loaded(page: &PageReport) -> bool {
    !page.refused_by_robots && page.status.is_some_and(|s| s < 400)
}

fn failed(page: &PageReport) -> bool {
    !page.refused_by_robots && !loaded(page)
}

/// One sentence for the whole check, first on the tab and said in the status line.
pub(crate) fn summary_line(report: &Report) -> String {
    if report.robots == RobotsState::Unreachable {
        return tr("The site's robots.txt couldn't be read, so no page was checked.").to_owned();
    }
    let total = report.pages.len();
    let ok = report.pages.iter().filter(|p| loaded(p)).count();
    let bad = report.pages.iter().filter(|p| failed(p)).count();
    let refused = report.pages.iter().filter(|p| p.refused_by_robots).count();
    let mut out = if bad == 0 {
        format!("{} {}, {}.", tr("Your site is up."), plural(total, "page", "pages"), tr("all loaded"))
    } else if ok == 0 {
        tr("Your site didn't answer. None of its pages loaded.").to_owned()
    } else {
        format!("{} {}. {ok} {} {total} {}.", plural(bad, "page", "pages"), tr("didn't load"), tr("of"), tr("loaded"))
    };
    let links = report.summary.broken_links as usize;
    let images = report.summary.broken_images as usize;
    if links == 0 && images == 0 {
        out.push(' ');
        out.push_str(tr("No broken links or images."));
    } else {
        if links > 0 {
            out.push_str(&format!(" {}.", plural(links, "broken link", "broken links")));
        }
        if images > 0 {
            out.push_str(&format!(" {}.", plural(images, "broken image", "broken images")));
        }
    }
    let bare = report.pages.iter().filter(|p| p.has_main == Some(false) || p.has_title == Some(false)).count();
    if bare > 0 {
        out.push_str(&format!(
            " {} {}.",
            plural(bare, "page", "pages"),
            if bare == 1 { tr("lacks a main area or a title") } else { tr("lack a main area or a title") }
        ));
    }
    if refused > 0 {
        out.push_str(&format!(" {} {}.", plural(refused, "page", "pages"), tr("left out because robots.txt refuses them")));
    }
    out
}

/// One row per page: where, how it answered, how long.
fn page_row(page: &PageReport, origin: &str) -> String {
    let at = short(&page.url, origin);
    if page.refused_by_robots {
        return format!("{at}: {}", tr("left out, robots.txt refuses it"));
    }
    match (page.status, &page.error) {
        (Some(s), _) if s < 400 => format!("{at}: {}, {} ms", tr("loaded"), page.total_ms),
        (Some(s), _) => format!("{at}: {} ({s}), {} ms", tr("didn't load"), page.total_ms),
        (None, Some(why)) => format!("{at}: {} ({why})", tr("didn't load")),
        (None, None) => format!("{at}: {}", tr("didn't load")),
    }
}

/// One row per problem, each naming its page.
fn problem_rows(report: &Report) -> Vec<String> {
    let mut rows = Vec::new();
    for page in &report.pages {
        let at = short(&page.url, &report.origin);
        if failed(page) {
            rows.push(format!("{at}: {}", tr("the page didn't load")));
        }
        if page.has_main == Some(false) {
            rows.push(format!("{at}: {}", tr("no main area")));
        }
        if page.has_title == Some(false) {
            rows.push(format!("{at}: {}", tr("no title")));
        }
        for b in &page.broken_links {
            rows.push(format!("{at}: {} {} ({})", tr("broken link"), short(&b.url, &report.origin), b.problem));
        }
        for b in &page.broken_images {
            rows.push(format!("{at}: {} {} ({})", tr("broken image"), short(&b.url, &report.origin), b.problem));
        }
    }
    rows
}

/// "Checked 3 Dec, 14:05 UTC." from an RFC 3339 time; just "Checked." if the host's clock gave nothing readable.
fn checked_line(at: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(at) {
        Ok(t) => format!("{} {}.", tr("Checked"), t.with_timezone(&chrono::Utc).format("%-d %b, %H:%M UTC")),
        Err(_) => format!("{}.", tr("Checked")),
    }
}

fn certificate_line(report: &Report) -> String {
    match report.certificate.status {
        CertificateState::NotHttps => tr("Certificate: there is none, because the address is http, not https.").to_owned(),
        CertificateState::NotAvailable => {
            tr("Certificate: its expiry isn't available. WebCraft's web library checks it but doesn't hand it back.").to_owned()
        }
    }
}

/// "Version 4 is live, made 2 Dec." from the versions the area holds.
fn version_line(versions: &[Version]) -> String {
    let Some(live) = versions.iter().find(|v| v.live) else {
        return if versions.is_empty() {
            tr("Which version is live isn't known yet. Choose Refresh versions on the Publish tab.").to_owned()
        } else {
            tr("None of the host's versions is marked live.").to_owned()
        };
    };
    match chrono::DateTime::parse_from_rfc3339(&live.when) {
        Ok(t) => format!("{} {} {}, {} {}.", tr("Version"), live.label, tr("is live"), tr("made"), t.format("%-d %b")),
        Err(_) => format!("{} {} {}.", tr("Version"), live.label, tr("is live")),
    }
}

impl App {
    fn check_running(&self) -> bool {
        self.publish.jobs.iter().any(|(_, job)| matches!(job, Job::Check))
    }

    fn check_now(&mut self, address: String) {
        self.publish.status.checked = None;
        self.publish.status.page_row = 0;
        self.publish.status.problem_row = 0;
        self.publish_start(Request::Check { address }, Job::Check, tr("Checking the site…"));
    }

    /// A check came back: keep it, and say how the site is.
    pub(super) fn check_answered(&mut self, reply: Reply) {
        if let Reply::Checked { report, at } = reply {
            let report = *report;
            self.status = summary_line(&report);
            let pages = report.pages.iter().map(|p| page_row(p, &report.origin)).collect();
            let problems = problem_rows(&report);
            self.publish.status.checked = Some(Checked { report, at, pages, problems });
            self.publish.status.focus_check = true;
        }
    }

    fn served_running(&self) -> bool {
        self.publish.jobs.iter().any(|(_, job)| matches!(job, Job::Status))
    }

    /// A status address answered: keep it, and say how the server is.
    pub(super) fn served_status_answered(&mut self, status: ServedStatus, at: String) {
        let summary = served_summary(&status);
        let rows = if let ServedStatus::V1(s) = &status { served_rows(s) } else { Vec::new() };
        self.status = summary.clone();
        self.publish.status.served = Some(Served { summary, at, rows });
        self.publish.status.served_row = 0;
    }

    /// The served site's own status: its address, Read status, and what it answered.
    fn served_section(&mut self, ui: &mut Ui, ctx: &Context) {
        let busy = self.publish_busy();
        ui.add_space(8.0);
        ui.strong(tr("Server status"));
        ui.add(
            egui::Label::new(tr(
                "If you run the site with webcraft-cli serve --status, type that status address to see its flows, rows and refused posts.",
            ))
            .wrap_mode(egui::TextWrapMode::Wrap),
        );
        super::labelled(
            ui,
            tr("Status address:"),
            tr("Where the server answers its status, such as http://127.0.0.1:8081. WebCraft asks it only when you choose Read status."),
            &mut self.publish.status.served_address,
            280.0,
            None,
        );
        let address = self.publish.status.served_address.trim().to_owned();
        let button = ui.add_enabled(!busy && !address.is_empty(), Button::new(tr("Read status"))).tip(tr("Reads the server's status now."));
        if button.clicked() {
            self.publish.status.served = None;
            self.publish_start(Request::Status { address }, Job::Status, tr("Reading the server's status…"));
        }
        if self.served_running() {
            ui.label(tr("Reading the server's status…"));
        }
        let listening = self.lists_listening(ctx);
        let Some(served) = self.publish.status.served.as_ref() else { return };
        ui.add(egui::Label::new(egui::RichText::new(&served.summary).strong()).wrap_mode(egui::TextWrapMode::Wrap));
        ui.label(read_line(&served.at));
        if served.rows.is_empty() {
            return;
        }
        let row = self.publish.status.served_row.min(served.rows.len().saturating_sub(1));
        let events = ui
            .push_id("webcraft-status-served", |ui| {
                ListBox::new(tr("Server status"), &served.rows, Some(row)).click_activates(false).listening(listening).reveal_active(true).show(ui)
            })
            .inner;
        for event in events {
            if let Event::Move(i) = event {
                self.publish.status.served_row = i;
            }
        }
    }

    /// The two tabs of the area. Left and Right move between them, Enter or Space chooses one.
    pub(super) fn publish_tabs(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let name = tr("Publish views");
        let mut chosen: Option<Tab> = None;
        let mut move_focus: Option<egui::Id> = None;
        ui.scope(|ui| {
            ctx.accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::TabList);
                node.set_label(name);
            });
            ui.horizontal(|ui| {
                let tabs = [(Tab::Publish, tr("Publish")), (Tab::Status, tr("Status"))];
                let mut ids = Vec::new();
                let mut focused = None;
                for (i, (tab, label)) in tabs.into_iter().enumerate() {
                    let selected = self.publish.tab == tab;
                    let response = ui.selectable_label(selected, label).tip(match tab {
                        Tab::Publish => tr("Shows the controls for putting the site on a host."),
                        Tab::Status => tr("Shows whether the live site is up and which version it is."),
                    });
                    ctx.accesskit_node_builder(response.id, |node| {
                        node.set_role(Role::Tab);
                        node.set_selected(selected);
                    });
                    if response.clicked() {
                        chosen = Some(tab);
                    }
                    if response.has_focus() {
                        focused = Some(i);
                        // Left and Right are this tab list's, not egui's move to the next widget.
                        ctx.memory_mut(|m| m.set_focus_lock_filter(response.id, EventFilter { horizontal_arrows: true, ..EventFilter::default() }));
                    }
                    ids.push((tab, response.id));
                }
                if let Some(i) = focused {
                    let step = ctx.input_mut(|input| {
                        if input.consume_key(Modifiers::NONE, Key::ArrowRight) {
                            Some(1)
                        } else if input.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                            Some(ids.len() - 1)
                        } else {
                            None
                        }
                    });
                    if let Some(step) = step
                        && let Some((tab, id)) = ids.get((i + step) % ids.len())
                    {
                        chosen = Some(*tab);
                        move_focus = Some(*id);
                    }
                }
            });
        });
        if let Some(id) = move_focus {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        if let Some(tab) = chosen {
            self.publish.tab = tab;
        }
    }

    /// The Status tab's contents.
    pub(super) fn status_tab(&mut self, ui: &mut Ui, host: &HostRef) {
        let ctx = ui.ctx().clone();
        let address = host.public_address();
        let running = self.check_running();
        let busy = self.publish_busy();
        ScrollArea::vertical().id_salt("webcraft-status-scroll").auto_shrink([false, true]).show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                let Some(address) = address else {
                    ui.label(tr(
                        "Nothing is live yet, or WebCraft doesn't know where this host shows the live site. Type its public address in the host details on the Publish tab, and its health shows here.",
                    ));
                    self.version_summary(ui);
                    self.served_section(ui, &ctx);
                    return;
                };
                ui.add(egui::Label::new(format!("{} {address}", tr("Live address:"))).wrap_mode(egui::TextWrapMode::Wrap));
                let button = ui.add_enabled(!busy, Button::new(tr("Check now"))).tip(tr("Checks the live site now."));
                if std::mem::take(&mut self.publish.status.focus_check) && !busy {
                    button.request_focus();
                }
                if button.clicked() {
                    self.check_now(address);
                }
                if running {
                    ui.label(tr("Checking the site…"));
                }
                self.check_results(ui, &ctx);
                self.version_summary(ui);
                self.served_section(ui, &ctx);
            });
        });
    }

    fn version_summary(&self, ui: &mut Ui) {
        ui.label(version_line(&self.publish.versions));
    }

    fn check_results(&mut self, ui: &mut Ui, ctx: &Context) {
        let listening = self.lists_listening(ctx);
        let Some(checked) = self.publish.status.checked.as_ref() else {
            if !self.check_running() {
                ui.label(tr("Not checked yet. Choose Check now."));
            }
            return;
        };
        ui.add_space(4.0);
        ui.add(egui::Label::new(egui::RichText::new(summary_line(&checked.report)).strong()).wrap_mode(egui::TextWrapMode::Wrap));
        ui.label(checked_line(&checked.at));
        ui.label(certificate_line(&checked.report));
        let mut page_events = Vec::new();
        let mut problem_events = Vec::new();
        ui.strong(tr("Pages"));
        let page_row = self.publish.status.page_row.min(checked.pages.len().saturating_sub(1));
        page_events.extend(
            ui.push_id("webcraft-status-pages", |ui| {
                ListBox::new(tr("Pages"), &checked.pages, Some(page_row)).click_activates(false).listening(listening).reveal_active(true).show(ui)
            })
            .inner,
        );
        ui.strong(tr("Problems"));
        if checked.problems.is_empty() {
            ui.label(tr("No problems found."));
        } else {
            let problem_row = self.publish.status.problem_row.min(checked.problems.len().saturating_sub(1));
            problem_events.extend(
                ui.push_id("webcraft-status-problems", |ui| {
                    ListBox::new(tr("Problems"), &checked.problems, Some(problem_row))
                        .click_activates(false)
                        .listening(listening)
                        .reveal_active(true)
                        .show(ui)
                })
                .inner,
            );
        }
        for event in page_events {
            if let Event::Move(i) = event {
                self.publish.status.page_row = i;
            }
        }
        for event in problem_events {
            if let Event::Move(i) = event {
                self.publish.status.problem_row = i;
            }
        }
    }
}
