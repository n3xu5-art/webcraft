//! What each subcommand does. Each returns the exit code, or the one sentence to print after
//! `webcraft-cli: ` with exit 1.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};
use webcraft_edit::{Command, Document};
use webcraft_export::into;
use webcraft_export::targets::{Report, Target};
use webcraft_export::{ReviewOptions, Styles, check as site_problems, write_review_to, write_styled_to};
use webcraft_model::Site;
use webcraft_model::file::from_json;

use crate::folder::{open_site_folder, read_limited};
use crate::{PublishAction, Which};

type Outcome = Result<ExitCode, String>;

/// Prints `text` and a newline to stdout; a broken pipe is an error sentence, not a panic.
fn say(text: &str) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{text}").and_then(|()| out.flush()).map_err(|e| format!("could not print: {e}"))
}

/// A document from a `.webcraft` file, read within the size limit.
fn open(site: &Path) -> Result<Document, String> {
    Document::open_json(&read_limited(site)?).map_err(|e| format!("{}: {e}", site.display()))
}

/// The plain site to write or serve: the mirror `--mirror` names, else the main version (WC-34).
fn version(site: &Site, mirror: Option<&str>) -> Result<Site, String> {
    let Some(id) = mirror else { return Ok(site.published().into_owned()) };
    site.version(id).ok_or_else(|| {
        let known: Vec<&str> = site.mirrors.iter().map(|m| m.id.as_str()).collect();
        if known.is_empty() {
            "this site has no mirrors, so leave out --mirror".to_owned()
        } else {
            format!("this site has no mirror called {id:?}: its versions are {}, {}", webcraft_model::MAIN, known.join(", "))
        }
    })
}

/// Writes beside the file and renames over it, so a crash or a full disk never leaves half a site
/// where a whole one was.
fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".part");
    let temporary = PathBuf::from(temporary);
    let written = std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err() {
        // Nothing more can be done about a leftover temporary file than trying to remove it.
        let _ = std::fs::remove_file(&temporary);
    }
    written.map_err(|e| format!("{}: {e}", path.display()))
}

/// Warns, on stderr, about what the export kept back: each piece of code a target did not write as it
/// is (it stays in the site file), then each declaration that had no utility class. Warnings never
/// change the exit code, so a failed write to stderr is ignored.
fn warn_report(stderr: &mut impl std::io::Write, report: &Report) {
    for kept in &report.kept_code {
        let _ = writeln!(stderr, "warning: {kept}");
    }
    if report.tailwind_style {
        let _ = writeln!(
            stderr,
            "warning: stylesheet code is written at the end of the Tailwind input; its class names are the source's, so they won't match the utility classes"
        );
    }
    for question in &report.left_out {
        let _ = writeln!(stderr, "warning: {question}");
    }
    // What another party is asked for, and what a host's content security policy must therefore allow (WC-17c).
    for third in &report.third_party {
        let _ = writeln!(stderr, "third-party: {third}");
    }
    if !report.csp.is_empty() {
        let _ = writeln!(stderr, "third-party: content security policy additions for a host: {}", report.csp);
    }
    for page in &report.data_pages {
        let _ = writeln!(stderr, "warning: {page}");
    }
    if let Some(note) = &report.containers_skipped {
        let _ = writeln!(stderr, "note: {note}");
    }
    for entry in &report.unmapped {
        let place = if entry.page.is_empty() { "a shared part".to_owned() } else { format!("page {:?}", entry.page) };
        let _ = writeln!(stderr, "warning: {place}, element {:?}: {entry}", entry.path);
    }
}

/// Reads the site, writes its files for `target`, prints the path of each one written, then warns about each
/// problem `check` finds (on stderr).
pub fn export(site: &Path, out_dir: &Path, target: Target, styles: Styles, mirror: Option<&str>) -> Outcome {
    let text = std::fs::read_to_string(site).map_err(|e| format!("{}: {e}", site.display()))?;
    let site_file = site;
    let site = version(&from_json(&text).map_err(|e| e.to_string())?, mirror)?;
    // A site's component files are read, and their hashes checked, before anything is written: a missing or changed one stops the export.
    let folder = site_file.parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let components = webcraft_export::read_components(&site, |rel| webcraft_export::read_plain(&folder, rel, webcraft_model::MAX_COMPONENT_BYTES))
        .map_err(|e| e.to_string())?;
    let (files, report) = write_styled_to(&site, out_dir, target, styles).map_err(|e| e.to_string())?;
    let carried = webcraft_export::write_component_files(out_dir, &files, &components).map_err(|e| e.to_string())?;
    let mut stdout = std::io::stdout().lock();
    for file in &files {
        writeln!(stdout, "{}", file.path).map_err(|e| format!("could not print the list of files: {e}"))?;
    }
    for path in &carried {
        writeln!(stdout, "{path}").map_err(|e| format!("could not print the list of files: {e}"))?;
    }
    stdout.flush().map_err(|e| format!("could not print the list of files: {e}"))?;
    // Warnings never change the exit code, so a failed write to stderr is ignored too.
    let mut stderr = std::io::stderr().lock();
    for problem in site_problems(&site) {
        let _ = writeln!(stderr, "warning: {problem}");
    }
    warn_report(&mut stderr, &report);
    Ok(ExitCode::SUCCESS)
}

/// Reads the site, which must be one that opens (the file's checks are the model's) and exports, warns on stderr about what
/// `check` finds (they never stop it), and serves it until Ctrl+C.
#[allow(clippy::too_many_arguments)] // one argument per flag of `serve`
pub fn serve(
    site_file: &Path,
    listen: std::net::SocketAddr,
    data: &Path,
    status: Option<std::net::SocketAddr>,
    status_public: bool,
    public_url: Option<String>,
    owners: &[String],
    onion: bool,
    service: Option<String>,
    peers: &[String],
    private_network: bool,
    mirror: Option<&str>,
) -> Outcome {
    let text = read_limited(site_file)?;
    let site = version(&from_json(&text).map_err(|e| format!("{}: {e}", site_file.display()))?, mirror)?;
    {
        let mut stderr = std::io::stderr().lock();
        for problem in site_problems(&site) {
            let _ = writeln!(stderr, "warning: {problem}");
        }
    }
    // Parsed here, and not by the argument parser, so a refusal never repeats what was typed (it holds a `sub`).
    let owners = owners.iter().map(|o| webcraft_serve::Owner::parse(o)).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    let mut options = webcraft_serve::Options::new(listen, data);
    options.owners = owners;
    options.assets = Some(webcraft_serve::assets_of(site_file));
    options.status = status;
    options.status_public = status_public;
    options.public_url = public_url;
    options.onion = onion;
    options.service = service;
    options.private_network = private_network;
    options.peers = peers.iter().map(|p| webcraft_serve::parse_peer(p)).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    webcraft_serve::run_blocking(site, options).map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

/// `serve --alerts-test`: one test alert through each channel in `data`'s `alerts.toml`, a line for each, and exit 1 if any failed.
/// Starts no server.
pub fn alerts_test(site_file: &Path, data: &Path, onion: bool, mirror: Option<&str>) -> Outcome {
    let text = read_limited(site_file)?;
    let site = version(&from_json(&text).map_err(|e| format!("{}: {e}", site_file.display()))?, mirror)?;
    let lines = webcraft_serve::alerts_test(&site, data, onion).map_err(|e| e.to_string())?;
    let mut all_sent = true;
    for (line, sent) in lines {
        println!("{}", plain(&line));
        all_sent &= sent;
    }
    Ok(if all_sent { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

/// `serve --onion --print-torrc DIR`: the lines to add to Tor's `torrc`, on standard output. Starts nothing and reads no site.
/// Prints the limits a server on `data` keeps to, as a `limits.toml` (design §38).
pub fn print_limits(data: &Path) -> Outcome {
    let limits = webcraft_serve::read_limits(data, webcraft_serve::Limits::default()).map_err(|e| e.to_string())?;
    print!("{}", limits.to_file());
    Ok(ExitCode::SUCCESS)
}

pub fn print_torrc(dir: &Path, listen: std::net::SocketAddr) -> Outcome {
    let lines = webcraft_serve::torrc(dir, listen).map_err(|e| e.to_string())?;
    print!("{lines}");
    Ok(ExitCode::SUCCESS)
}

/// A provider's display name with anything that could move a terminal's cursor taken out.
fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// `people`: list, grant, revoke and forget, on the data folder's `site.db`. The roles that can be granted are the site file's.
/// The site's local provider's sign-up setting, `None` when it has no local accounts.
fn local_sign_up(site: &Site) -> Option<webcraft_model::SignUp> {
    site.backend.auth.iter().find_map(|p| match p.kind {
        webcraft_model::ProviderKind::Local { sign_up } => Some(sign_up),
        _ => None,
    })
}

pub fn people(site_file: &Path, data: &Path, action: crate::PeopleAction, mirror: Option<&str>) -> Outcome {
    use crate::PeopleAction;
    use webcraft_serve::admin;
    let site = version(&from_json(&read_limited(site_file)?).map_err(|e| format!("{}: {e}", site_file.display()))?, mirror)?;
    // With services (WC-26b) the people are in the front service's database, not the data folder's own.
    let data = &admin::people_dir(&site, data);
    let changed = |done: admin::Change, did: &str, nothing: &str| say(if done == admin::Change::Done { did } else { nothing });
    match action {
        PeopleAction::List { json } => {
            let all = admin::list(data).map_err(|e| e.to_string())?;
            if json {
                let rows: Vec<Value> = all.iter().map(|p| json!({"id": p.id, "name": p.name, "provider": p.provider, "roles": p.roles})).collect();
                say(&serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?)?;
            } else {
                for p in &all {
                    let name = p.name.as_deref().map(plain).filter(|n| !n.is_empty()).unwrap_or_else(|| "-".to_owned());
                    let provider = if p.provider.is_empty() { "-" } else { &p.provider };
                    let roles = if p.roles.is_empty() { "-".to_owned() } else { p.roles.join(",") };
                    say(&format!("{}  {name}  {provider}  {roles}", p.id))?;
                }
            }
        }
        PeopleAction::Grant { id, role } => {
            let done = admin::grant(data, &site.backend, &id, &role).map_err(|e| e.to_string())?;
            changed(done, "granted: they have the role from their next request", "they already have that role; nothing changed")?;
        }
        PeopleAction::Revoke { id, role } => {
            let done = admin::revoke(data, &site.backend, &id, &role).map_err(|e| e.to_string())?;
            changed(done, "revoked: they lose the role from their next request", "they don't have that role; nothing changed")?;
        }
        PeopleAction::Add { name, roles: given } => {
            let code = admin::code(data, local_sign_up(&site), &site.backend, &given, admin::CodeFor::Name(&name)).map_err(|e| e.to_string())?;
            let with = if given.is_empty() { String::new() } else { format!(", and gives them the role {}", given.join(", ")) };
            say(&format!("{code}\nhand this code to the person who will be {name}: it works once, for 7 days, and only for that name{with}"))?;
        }
        PeopleAction::Invite => {
            let code = admin::code(data, local_sign_up(&site), &site.backend, &[], admin::CodeFor::Anyone).map_err(|e| e.to_string())?;
            say(&format!("{code}\nthis code lets one person make an account: it works once, for 7 days"))?;
        }
        PeopleAction::Forget { id } => {
            admin::forget(data, &id).map_err(|e| e.to_string())?;
            say("forgotten: the person and their sessions are deleted; rows they wrote keep the id, which no longer names anyone")?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `gather`: the pages of the sites a collection lists, kept as rows. A site that can't be read is said and passed over.
pub fn gather(site_file: &Path, data: &Path, pages: &str, most: usize, wait: f64, about: Option<String>, near: bool) -> Outcome {
    use webcraft_check::{Gather, Gathered};
    use webcraft_serve::gathered::{Page, keep, sites};
    let site = from_json(&read_limited(site_file)?).map_err(|e| format!("{}: {e}", site_file.display()))?;
    let apart = std::time::Duration::try_from_secs_f64(wait).map_err(|_| "--wait is a number of seconds".to_owned())?;
    let how = Gather { most, apart, about: about.map(|a| plain(&a)), near };
    let all = sites(&site, data, pages).map_err(|e| e.to_string())?;
    if !all.iter().any(|(.., listed)| *listed) {
        say("no site is listed to read")?;
    }
    for (id, address, listed) in all {
        // A site that isn't listed has nothing to keep, and so whatever was kept of it goes.
        let found = if listed { webcraft_check::gather(&address, &how) } else { Ok(Gathered::default()) };
        let found = match found {
            Ok(found) => found,
            Err(why) => {
                say(&plain(&why))?;
                continue;
            }
        };
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let of: Vec<Page<'_>> =
            found.pages.iter().map(|p| Page { address: &p.address, title: &p.title, opening: &p.opening, words: &p.words }).collect();
        let kept = keep(&site, data, pages, &id, &of, found.whole(), &now).map_err(|e| e.to_string())?;
        if !listed && kept.removed == 0 {
            continue;
        }
        let mut said = format!("{}: {} new, {} read again, {} removed", plain(&address), kept.added, kept.again, kept.removed);
        for (n, what) in [
            (found.declined, "asked not to be kept"),
            (kept.refused, "had no place in the collection"),
            (found.failed, "couldn't be read, so none was removed"),
        ] {
            if n > 0 {
                said.push_str(&format!("; {n} {what}"));
            }
        }
        if found.more {
            said.push_str("; it has more pages than --most lets be read, so none was removed");
        }
        say(&said)?;
    }
    Ok(ExitCode::SUCCESS)
}

/// `rows`: a collection's rows out to a CSV file and in from one.
pub fn rows(site_file: &Path, data: &Path, action: crate::RowsAction) -> Outcome {
    use crate::RowsAction;
    use webcraft_serve::rows;
    let site = from_json(&read_limited(site_file)?).map_err(|e| format!("{}: {e}", site_file.display()))?;
    match action {
        RowsAction::Export { collection, out } => {
            let text = rows::export(&site, data, &collection).map_err(|e| e.to_string())?;
            let Some(out) = out else {
                return std::io::stdout().write_all(text.as_bytes()).map(|()| ExitCode::SUCCESS).map_err(|e| e.to_string());
            };
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            // For the person who runs the site alone, as what is in it is.
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let done = options.open(&out).and_then(|mut f| f.write_all(text.as_bytes()));
            done.map_err(|e| format!("{}: {e}", out.display()))?;
            say(&format!("saved in {}; it isn't encrypted, so delete it when you are done with it", out.display()))?;
        }
        RowsAction::Import { collection, file, partly, only_try } => {
            let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let text =
                String::from_utf8(bytes).map_err(|_| format!("{}: it isn't UTF-8: save it from the spreadsheet as \"CSV UTF-8\"", file.display()))?;
            let done = rows::import(&site, data, &collection, &text, partly, only_try).map_err(|e| format!("{}: {e}", file.display()))?;
            for (line, why) in &done.refused {
                say(&format!("line {line}: {}", plain(why)))?;
            }
            let of = if done.written { "" } else { "would be " };
            say(&format!("{} {of}added, {} {of}changed, {} refused", done.added, done.changed, done.refused.len()))?;
            if !done.written {
                say(if only_try {
                    "nothing was brought in: this was only a try"
                } else {
                    "nothing was brought in: mend those lines, or add --partly to leave them out"
                })?;
            }
            if !done.refused.is_empty() {
                return Ok(ExitCode::FAILURE);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `messages`: list, retry and drop the messages between services that gave up, in each service's outbox in the data folder. Nothing it
/// prints is a message's data.
pub fn messages(site_file: &Path, data: &Path, action: crate::MessagesAction) -> Outcome {
    use crate::MessagesAction;
    use webcraft_serve::admin;
    let site = from_json(&read_limited(site_file)?).map_err(|e| format!("{}: {e}", site_file.display()))?;
    match action {
        MessagesAction::List { json } => {
            let all = admin::dead_messages(&site, data).map_err(|e| e.to_string())?;
            if json {
                let rows: Vec<Value> = all
                    .iter()
                    .map(|m| json!({"id": m.id, "service": m.service, "message": m.message, "attempts": m.attempts, "reason": m.reason}))
                    .collect();
                say(&serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?)?;
            } else {
                for m in &all {
                    say(&format!("{}  {}  {}  {}  {}", m.id, m.service, m.message, m.attempts, plain(&m.reason)))?;
                }
            }
        }
        MessagesAction::Retry { id } => {
            let now =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
            admin::retry_message(&site, data, &id, now).map_err(|e| e.to_string())?;
            say("retried: it is back in the outbox, with a fresh 7 days; a running server takes it at its next look")?;
        }
        MessagesAction::Drop { id } => {
            admin::drop_message(&site, data, &id).map_err(|e| e.to_string())?;
            say("dropped: the message is deleted")?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Reads the site, writes it as a review draft, prints the path of each file written, then warns about each
/// problem `check` finds (on stderr).
/// `outline read` and `outline write` (#203f): an OPML outline as commands that add a nested list, and a list of a page as OPML.
pub fn outline(action: crate::OutlineAction) -> Outcome {
    use std::io::Read as _;
    match action {
        crate::OutlineAction::Read { file } => {
            // One byte past the limit, so the reader can say the file is too big.
            let most = webcraft_model::limits::most_bytes(webcraft_model::limits::current().import.outline_bytes);
            let mut bytes = Vec::new();
            let opened = std::fs::File::open(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            opened.take(most.saturating_add(1)).read_to_end(&mut bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            let outline = webcraft_import::opml::read_opml(&bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            let add = webcraft_edit::Command::Add { parent: Vec::new(), index: 0, element: outline.list };
            say(&serde_json::to_string_pretty(&[add]).map_err(|e| e.to_string())?)?;
            for (what, why) in &outline.not_kept {
                eprintln!("not kept: {what}: {why}");
            }
            Ok(ExitCode::SUCCESS)
        }
        crate::OutlineAction::Write { site, page, path, title, out } => {
            let doc = open(&site)?;
            let Some(at) = doc.site().pages.iter().find(|p| p.slug == page) else {
                return Err(format!("{}: there is no page {page:?}", site.display()));
            };
            let mut level: &[webcraft_model::Element] = &at.body;
            let mut found = None;
            for &index in &path {
                found = level.get(index);
                level = found.map_or(&[][..], |el| &el.children);
            }
            let Some(list) = found else { return Err(format!("{}: nothing is at {path:?} on the page {page:?}", site.display())) };
            let title = title.unwrap_or_else(|| at.title.clone());
            let Some(text) = webcraft_import::opml::write_opml(list, &title) else {
                return Err(format!("{}: the element at {path:?} is not a list, so it can't be an outline", site.display()));
            };
            match out {
                Some(out) => write_whole(&out, &text)?,
                None => say(text.trim_end())?,
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// The most bytes of a key file `seal check` reads: as `serve` reads one.
const MAX_KEY_FILE: u64 = 1024 * 1024;

/// `seal check <FILE>` (WC-35c): whether a file of public keys can be sealed to, by the checks `serve` makes at the start.
pub fn seal_check(file: &Path, json: bool) -> Outcome {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    let opened = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    opened.take(MAX_KEY_FILE.saturating_add(1)).read_to_end(&mut bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    if u64::try_from(bytes.len()).map_or(true, |n| n > MAX_KEY_FILE) {
        return Err(format!("{}: the file is too big to be a file of public keys", file.display()));
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    let keys = webcraft_serve::check_seal_keys(&bytes, now).map_err(|why| format!("{} {why}", file.display()))?;
    let usable = |k: &Value| k.get("usable").and_then(Value::as_bool).unwrap_or(false);
    let all_usable = keys.iter().all(usable);
    if json {
        say(&serde_json::to_string_pretty(&keys).map_err(|e| e.to_string())?)?;
    } else {
        for key in &keys {
            let fingerprint = key.get("fingerprint").and_then(Value::as_str).unwrap_or("?");
            let line = if usable(key) {
                match key.get("ends").and_then(Value::as_str) {
                    Some(ends) => format!("{fingerprint}  can be used, until {ends}"),
                    None => format!("{fingerprint}  can be used, and doesn't end"),
                }
            } else {
                let why = key.get("reason").and_then(Value::as_str).unwrap_or("it can't be encrypted to");
                format!("{fingerprint}  can't be used: {}", plain(why))
            };
            say(&line)?;
        }
        if keys.len() == 1 {
            say("One key: if it is lost, everything sealed to it is lost. Add a spare, kept somewhere else")?;
        }
        if keys.iter().any(|k| !k.get("post_quantum").and_then(Value::as_bool).unwrap_or(false)) {
            say(
                "Not post-quantum: what is sealed is safe from anyone today, but someone who keeps a copy could open it with a large quantum computer one day",
            )?;
        }
        say(if all_usable {
            "serve can seal to this file"
        } else {
            "serve won't start with this file: mend or take away the keys that can't be used"
        })?;
    }
    Ok(if all_usable { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

pub fn export_review(site: &Path, out_dir: &Path, options: ReviewOptions, mirror: Option<&str>) -> Outcome {
    let text = std::fs::read_to_string(site).map_err(|e| format!("{}: {e}", site.display()))?;
    let site = version(&from_json(&text).map_err(|e| e.to_string())?, mirror)?;
    let files = write_review_to(&site, out_dir, &options).map_err(|e| e.to_string())?;
    let mut stdout = std::io::stdout().lock();
    for file in &files {
        writeln!(stdout, "{}", file.path).map_err(|e| format!("could not print the list of files: {e}"))?;
    }
    stdout.flush().map_err(|e| format!("could not print the list of files: {e}"))?;
    let mut stderr = std::io::stderr().lock();
    for problem in site_problems(&site) {
        let _ = writeln!(stderr, "warning: {problem}");
    }
    Ok(ExitCode::SUCCESS)
}

/// Reads the site, plans writing it as `target` into the existing `project` (`webcraft_export::into`), prints
/// the plan one line a path, and writes it unless `dry_run`. Warnings go to stderr as for `export`.
pub fn export_into(site: &Path, project: &Path, target: Target, styles: Styles, dry_run: bool, mirror: Option<&str>) -> Outcome {
    let text = std::fs::read_to_string(site).map_err(|e| format!("{}: {e}", site.display()))?;
    let site = version(&from_json(&text).map_err(|e| e.to_string())?, mirror)?;
    let (plan, report) = into::plan_site(&site, project, target, styles).map_err(|e| e.to_string())?;
    let mut lines = Vec::new();
    for entry in plan.entries() {
        lines.push(entry.to_string());
    }
    let count = plan.writes();
    let summary = if dry_run {
        format!("dry run: {count} {} would be written into {}; nothing was written", if count == 1 { "file" } else { "files" }, project.display())
    } else {
        let written = into::apply(&plan).map_err(|e| e.to_string())?;
        let n = written.files.len();
        format!("wrote {n} {} into {}; the manifest is {}", if n == 1 { "file" } else { "files" }, project.display(), into::MANIFEST_PATH)
    };
    for line in &lines {
        say(line)?;
    }
    say(&summary)?;
    let mut stderr = std::io::stderr().lock();
    for problem in site_problems(&site) {
        let _ = writeln!(stderr, "warning: {problem}");
    }
    warn_report(&mut stderr, &report);
    Ok(ExitCode::SUCCESS)
}

pub fn check(site: &Path, json: bool, strict: bool) -> Outcome {
    let problems = open(site)?.problems();
    if json {
        let rows: Vec<Value> = problems
            .iter()
            .map(|p| {
                let (page, path) = p.place();
                json!({"page": page, "path": path, "problem": p.to_string()})
            })
            .collect();
        say(&serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?)?;
    } else {
        for p in &problems {
            say(&p.to_string())?;
        }
    }
    Ok(if strict && !problems.is_empty() { ExitCode::from(1) } else { ExitCode::SUCCESS })
}

/// `check <URL>`: a live site's health, as lines or as the JSON `schema site-check` describes.
pub fn check_live(address: &str, json: bool, strict: bool, external: bool) -> Outcome {
    let report = webcraft_check::check(address, webcraft_check::Options { external })?;
    if json {
        say(&serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?)?;
    } else {
        let text = report.text();
        say(text.trim_end())?;
    }
    Ok(if strict && report.has_problems() { ExitCode::from(1) } else { ExitCode::SUCCESS })
}

/// How the site rates, in words (the same words as the editor's Problems area), or as JSON.
pub fn rating(site: &Path, json: bool) -> Outcome {
    use webcraft_catalogue::{Part, PartKind, page_sees, rate_site, site_sees, words};
    let doc = open(site)?;
    let rated = rate_site(doc.site());
    let said = words::site_line(doc.site(), &rated);
    let seen = site_sees(doc.site());
    let nothing = rated.parts == 0;
    if json {
        let part = |sets: &str, by: &Part| {
            let kind = match by.kind {
                PartKind::Widget { .. } => "widget",
                PartKind::Element { .. } => "element",
                PartKind::Island => "code",
                PartKind::PageCode => "page code",
                PartKind::StyleIsland => "stylesheet code",
                PartKind::Component { .. } => "component",
                PartKind::SignIn { .. } => "sign-in",
            };
            json!({"sets": sets, "page": by.page, "path": by.path, "kind": kind, "name": by.name})
        };
        let parts: Vec<Value> =
            rated.rated.a_by.iter().map(|by| part("accessibility", by)).chain(rated.rated.s_by.iter().map(|by| part("security", by))).collect();
        // The rating's pages are the site's, in order.
        let seen_on = doc.site().pages.iter().map(|p| words::sees_words(page_sees(p).sees));
        let pages: Vec<Value> = rated
            .pages
            .iter()
            .zip(seen_on)
            .map(|(p, sees)| json!({"page": p.page, "code": p.rated.rating.to_string(), "visitorsData": sees}))
            .collect();
        let code = (!nothing).then(|| rated.rated.rating.to_string());
        let meaning = (!nothing).then(|| words::meaning(&rated.rated.rating));
        let data = json!({"sees": words::sees_words(seen.sees), "said": words::site_sees_line(doc.site(), &seen), "by": seen.by.iter().map(|by| part("visitorsData", by)).next()});
        let out = json!({"code": code, "meaning": meaning, "said": said, "parts": parts, "pages": pages, "visitorsData": data, "protection": words::site_protection(doc.site())});
        say(&serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?)?;
    } else {
        if !nothing {
            say(&words::told(&rated.rated.rating))?;
        }
        say(&said)?;
        say(&words::site_sees_line(doc.site(), &seen))?;
        words::site_protection(doc.site()).iter().try_for_each(|line| say(line))?;
    }
    Ok(ExitCode::SUCCESS)
}

pub fn apply(site: &Path, commands: &Path, out: Option<&Path>, page: Option<&str>) -> Outcome {
    let mut doc = open(site)?;
    if let Some(slug) = page {
        let index = doc.site().pages.iter().position(|p| p.slug == slug).ok_or_else(|| format!("the site has no page named {slug:?}"))?;
        doc.set_page(index).map_err(|e| e.to_string())?;
    }
    // From text, not from a parsed `Value`: the parser stops at a depth of 128, so a file nested to
    // the sky is an error and not a stack overflow.
    let before = doc.site().clone();
    let list: Vec<Command> = serde_json::from_str(&read_limited(commands)?)
        .map_err(|e| format!("{}: not an array of commands ({e}); `webcraft-cli schema command` prints what one looks like", commands.display()))?;
    for (i, command) in list.into_iter().enumerate() {
        let name = serde_json::to_value(&command).ok().and_then(|v| v["command"].as_str().map(str::to_owned)).unwrap_or_default();
        // The document judges every command; the first refusal stops everything and nothing is written.
        doc.apply(command).map_err(|e| format!("command {i} ({name}) was refused: {e}; nothing was written"))?;
    }
    webcraft_edit::agent_keeps_sealing(&before, doc.site()).map_err(|e| format!("{e} Nothing was written"))?;
    let target = out.unwrap_or(site);
    let text = doc.to_json().map_err(|e| e.to_string())?;
    write_whole(target, &text)?;
    say(&format!("wrote {}", target.display()))?;
    Ok(ExitCode::SUCCESS)
}

pub fn import(folder: &Path, out: &Path, json: bool) -> Outcome {
    if out.exists() {
        return Err(format!("{} already exists; choose another name", out.display()));
    }
    let opened = open_site_folder(folder)?;
    let (mut site, report, skipped) = (opened.site, opened.report, opened.skipped);
    if site.pages.is_empty() {
        let why = report.items.first().map_or_else(|| "there are no pages in it".to_owned(), |item| format!("{}: {}", item.page, item.why));
        return Err(format!("could not open {}: {why}", folder.display()));
    }
    if site.name.trim().is_empty() {
        site.name = folder.file_name().map_or_else(|| folder.display().to_string(), |n| n.to_string_lossy().into_owned());
    }
    let pages = site.pages.len();
    let text = Document::new(site).to_json().map_err(|e| e.to_string())?;
    write_whole(out, &text)?;
    if json {
        let not_kept: Vec<Value> = report.items.iter().map(|i| json!({"page": i.page, "path": i.path, "what": i.what, "why": i.why})).collect();
        let doc = json!({"site": out.display().to_string(), "pages": pages, "notKept": not_kept, "skipped": skipped});
        say(&serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?)?;
    } else {
        say(&format!("wrote {}: {pages} {}", out.display(), if pages == 1 { "page" } else { "pages" }))?;
        for item in &report.items {
            let place = if item.path.is_empty() { item.page.clone() } else { format!("{} at {:?}", item.page, item.path) };
            say(&format!("not kept: {place}: {}: {}", item.what, item.why))?;
        }
        for sentence in &skipped {
            say(&format!("not read: {sentence}"))?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Serves the MCP tools on stdin and stdout until the client closes them. Only protocol messages
/// go to stdout; anything else goes to stderr.
pub fn mcp(headless: bool) -> Outcome {
    let tools = if headless {
        webcraft_mcp::WebTools::headless()
    } else {
        let dir =
            webcraft_mcp::settings_dir().ok_or("WebCraft keeps no settings here (WEBCRAFT_CONFIG_DIR is empty), so there is no window to find")?;
        let cli = std::env::current_exe().unwrap_or_default();
        webcraft_mcp::WebTools::new(webcraft_mcp::Config::from_environment(dir, &cli))
    };
    webcraft_mcp::serve(tools, std::io::stdin().lock(), std::io::stdout().lock()).map_err(|e| format!("the MCP session ended: {e}"))?;
    Ok(ExitCode::SUCCESS)
}

pub fn schema(which: Which) -> Outcome {
    let schema = match which {
        Which::Command => webcraft_mcp::command_schema(),
        Which::File => webcraft_mcp::file_schema(),
        Which::Notes => webcraft_mcp::review_notes_schema(),
        Which::SiteCheck => webcraft_mcp::site_check_schema(),
    };
    say(&serde_json::to_string_pretty(&schema).map_err(|e| e.to_string())?)?;
    Ok(ExitCode::SUCCESS)
}

/// The largest translation file `strings --compare` reads: `files.catalog_bytes` in `[limits]` (`u64::MAX` for no limit).
fn max_catalog() -> u64 {
    webcraft_model::limits::most_bytes(webcraft_model::limits::current().files.catalog_bytes)
}

/// `strings [--compare FILE]`: the editor's English as a webcraft.tsv, or what a translation file has, lacks and gets wrong.
pub fn strings(compare: Option<&Path>, json: bool) -> Outcome {
    let Some(file) = compare else {
        let template = webcraft_strings::template(env!("CARGO_PKG_VERSION"));
        // The last row ends in a tab, its empty translation: only the line break `say` adds again comes off.
        say(template.strip_suffix('\n').unwrap_or(&template))?;
        return Ok(ExitCode::SUCCESS);
    };
    use std::io::Read as _;
    let mut bytes = Vec::new();
    let opened = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    opened.take(max_catalog().saturating_add(1)).read_to_end(&mut bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    if u64::try_from(bytes.len()).map_or(true, |n| n > max_catalog()) {
        return Err(format!("{}: the file is too big to be a translation file", file.display()));
    }
    let text = String::from_utf8(bytes).map_err(|_| format!("{}: the file isn't UTF-8 text", file.display()))?;
    let c = webcraft_strings::check(&text);
    if json {
        let texts =
            |texts: &[(&str, &str)]| texts.iter().map(|(context, english)| json!({"context": context, "english": english})).collect::<Vec<_>>();
        let rows = |rows: &[(usize, String)], what: &str| rows.iter().map(|(line, text)| json!({"line": line, what: text})).collect::<Vec<_>>();
        let (unused, problems) = (rows(&c.unused, "english"), rows(&c.problems, "why"));
        let out = json!({"translated": c.translated, "missing": texts(&c.missing), "unused": unused, "problems": problems});
        say(&serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?)?;
    } else {
        for (context, english) in &c.missing {
            let context = if context.is_empty() { String::new() } else { format!(" ({context})") };
            say(&format!("not translated{context}: {english:?}"))?;
        }
        for (line, english) in &c.unused {
            say(&format!("line {line}: the editor shows no text that reads exactly {english:?}"))?;
        }
        for (line, why) in &c.problems {
            say(&format!("line {line}: {why}"))?;
        }
        let all = webcraft_strings::strings().len();
        say(&format!("{} of {all} translated, {} unused, {} that can't be read", c.translated, c.unused.len(), c.problems.len()))?;
    }
    Ok(if c.unused.is_empty() && c.problems.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

/// `publish draft|versions|notes`: what anyone may do with the host the site names. The host is opened through
/// `open_for_reading`, whose result has no way to go live or put a version back, and the keychain is the system's: a machine with
/// none is told so, and nothing is read from the command line or the environment.
pub fn publish(action: PublishAction, site: &Path, since: Option<&str>, out: Option<&Path>) -> Outcome {
    let site_file = site;
    let document = open(site)?;
    let site = document.site();
    let Some(host_ref) = site.host.clone() else {
        return Err("this site has no host. Connect one in the editor (Publish, Connect a host) and save the site".to_owned());
    };
    // A keychain that never answers (locked, no prompt) ends in a sentence after 15 seconds, not a hang.
    let store = webcraft_publish::Timed::new(webcraft_publish::Keychain);
    let mut host = webcraft_publish::open_for_reading(&host_ref, &store, None).map_err(|e| e.to_string())?;
    match action {
        PublishAction::Draft => {
            // The files the pages refer to are read from the folder the site file is in, with the rules of the editor's Files area.
            let folder = site_file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
            let assets = webcraft_publish::assets_of(site, |rel| webcraft_publish::read_site_file(folder, rel))
                .map_err(|problems| problems.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))?;
            let draft = webcraft_publish::make_draft(&mut *host, &store, &host_ref, site, assets).map_err(|e| e.to_string())?;
            say(&format!("Draft {}: {}", draft.label, draft.url))?;
        }
        PublishAction::Versions => {
            let versions = host.versions().map_err(|e| e.to_string())?;
            if versions.is_empty() {
                say("No versions yet.")?;
            }
            for v in versions {
                let state = if v.live {
                    "live"
                } else if v.was_live {
                    "was live"
                } else {
                    "draft"
                };
                say(&format!("{}\t{}\t{}", v.label, state, v.when))?;
            }
        }
        PublishAction::Notes => {
            let (files, said) = webcraft_publish::notes::fetch(&mut *host, since).map_err(|e| e.to_string())?;
            for sentence in &said {
                eprintln!("warning: {sentence}");
            }
            match out {
                Some(dir) => {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                    for file in &files {
                        let path = dir.join(format!("{}.json", file.id));
                        let mut f =
                            std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                        f.write_all(file.json.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
                        say(&path.display().to_string())?;
                    }
                }
                None => {
                    for file in &files {
                        say(&file.id)?;
                    }
                }
            }
            if files.is_empty() {
                say("No notes.")?;
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `open-tips=LIST:COLLECTION.FIELD[:before=ID]` (WC-37c): the newest sealed values of a sealed field, for a parcel. `LIST` must be a list a seal node of
/// the site seals to; the values are read from the database of the service that owns the collection, and only sealed messages are taken.
fn open_tips_wanted(site: &webcraft_model::Site, data: &Path, what: &str, notes: &mut Vec<String>) -> Result<webcraft_parcel::Wanted, String> {
    let usage =
        || format!("--need open-tips={what:?} isn't LIST:COLLECTION.FIELD or LIST:COLLECTION.FIELD:before=ID, like open-tips=tips:tips.message");
    let (list, place) = what.split_once(':').ok_or_else(usage)?;
    let (place, before) = match place.split_once(':') {
        Some((place, start)) => (place, Some(start.strip_prefix("before=").filter(|id| webcraft_model::tip_id_ok(id)).ok_or_else(usage)?)),
        None => (place, None),
    };
    let (collection, field) = place.split_once('.').ok_or_else(usage)?;
    let seals_to =
        site.backend.flows.iter().flat_map(|f| &f.nodes).any(|n| matches!(&n.kind, webcraft_model::NodeKind::Seal { to, .. } if to == list));
    if !seals_to {
        return Err(format!("no seal node of the site seals to {list:?}: name the list its seal node names"));
    }
    // Each tip must be sealed to a key of that list, as the data folder holds them now: a field sealed to another list, or to keys since
    // replaced, would make a parcel no key offline opens.
    webcraft_model::name_ok("list of keys", list)?;
    let keys_file = data.join("seal").join(format!("{list}.pub.asc"));
    let keys = std::fs::read(&keys_file)
        .map_err(|e| format!("{}: {e}; the list's public keys are read to check each tip is sealed to them", keys_file.display()))?;
    let keys = webcraft_seal::Recipients::parse(&keys).map_err(|e| format!("{}: {e}", keys_file.display()))?;
    let found = webcraft_serve::admin::sealed_values(site, data, collection, field, webcraft_parcel::MAX_TIPS, before).map_err(|e| e.to_string())?;
    let (tips, others): (Vec<_>, Vec<_>) = found.values.into_iter().partition(|(_, sealed)| keys.sealed_to_these(sealed));
    if !others.is_empty() {
        let (n, tips, are) = if others.len() == 1 { (1, "tip", "is") } else { (others.len(), "tips", "are") };
        notes.push(format!(
            "{list}: {n} {tips} of {collection}.{field} {are} sealed to no key in {}, so no key of {list} would open them; left out",
            keys_file.display()
        ));
    }
    if found.skipped > 0 {
        let (rows, are) = if found.skipped == 1 { ("row", "isn't a sealed message, or has") } else { ("rows", "aren't sealed messages, or have") };
        notes.push(format!("{list}: {} {rows} of {collection}.{field} {are} an id no file can have; left out", found.skipped));
    }
    let Some((oldest, _)) = tips.last() else {
        return Err(format!(
            "{collection}.{field} has no tips sealed to {list} to open: {} rows aren't sealed messages or have an id no file can have, and {} are sealed to other keys",
            found.skipped,
            others.len()
        ));
    };
    if found.left > 0 {
        notes.push(format!(
            "{list}: {} older rows wait; carry them in another parcel with --need open-tips={list}:{collection}.{field}:before={oldest}",
            found.left
        ));
    }
    Ok(webcraft_parcel::Wanted::OpenTips { list: list.to_owned(), tips })
}

/// `parcel make|take` (WC-37a, `docs/design.md` §28.2).
pub fn parcel(action: crate::ParcelAction) -> Outcome {
    use webcraft_parcel::{Taken, Wanted};
    match action {
        crate::ParcelAction::Make { site, data, needs, out } => {
            let site = version(&from_json(&read_limited(&site)?).map_err(|e| format!("{}: {e}", site.display()))?, None)?;
            let mut notes = Vec::new();
            let wanted = needs
                .iter()
                .map(|n| match n.split_once('=') {
                    Some(("make-keys", list)) => Ok(Wanted::MakeKeys(list.to_owned())),
                    Some(("check-keys", list)) => Ok(Wanted::CheckKeys(list.to_owned())),
                    Some(("open-tips", what)) => open_tips_wanted(&site, &data, what, &mut notes),
                    _ => Err(format!("--need {n:?} isn't one of make-keys=LIST, check-keys=LIST or open-tips=LIST:COLLECTION.FIELD[:before=ID]")),
                })
                .collect::<Result<Vec<_>, _>>()?;
            let now = chrono::Utc::now().timestamp();
            let manifest = webcraft_parcel::make(&out, &site.name, &data, &wanted, now).map_err(|e| format!("the parcel {e}"))?;
            let (n, word) = (manifest.needs.len(), if manifest.needs.len() == 1 { "need" } else { "needs" });
            say(&format!("made {} with {n} {word}. Carry it to the offline machine and open it with WebCraft Offline.", out.display()))?;
            for note in notes {
                say(&note)?;
            }
        }
        crate::ParcelAction::Take { parcel, data, accept } => {
            let now = chrono::Utc::now().timestamp();
            let (done, left) = webcraft_parcel::take(&parcel, &data, &accept, now).map_err(|e| format!("the parcel {e}"))?;
            let settled = done.iter().all(webcraft_parcel::Taken::settled);
            for taken in done {
                say(&match taken {
                    Taken::Installed { list, fingerprints } => format!(
                        "{list}: new keys in seal/{list}.pub.asc ({}). A running server takes them up within a minute; the old file is kept beside it",
                        fingerprints.join(", ")
                    ),
                    Taken::ToConfirm { list, fingerprints } => {
                        // Only enough to find each key on the sidecar's screen, never the whole: the fingerprint given with --accept is typed from
                        // the offline machine, so the comparison is made by typing it, not by pasting what came back.
                        let mut line = format!(
                            "{list}: new keys came back and were NOT put in place. Find each on WebCraft Offline's screen; if they are the ones it made, take the parcel again with --accept and each whole fingerprint, typed from that screen:"
                        );
                        for f in fingerprints {
                            line.push_str(&format!("\n  {} … {}", &f[..4.min(f.len())], &f[f.len().saturating_sub(4)..]));
                        }
                        line
                    }
                    Taken::Checked { list, opened, not } => {
                        let mut line = format!("{list}: {} of {} keys opened the test", opened.len(), opened.len() + not.len());
                        for (key, why) in not {
                            line.push_str(&format!("\n  {key}: {}", plain(&why)));
                        }
                        line
                    }
                    Taken::Opened { list, read } if read.is_empty() => {
                        format!("{list}: the tips were opened on the offline machine; it didn't say which were read")
                    }
                    Taken::Opened { list, read } => format!("{list}: the tips were opened on the offline machine; marked read: {}", read.join(", ")),
                    Taken::NotDone { list, file } => format!("{list}: not done yet (no out/{file})"),
                })?;
            }
            for name in left {
                say(&format!("left alone: out/{} isn't something this parcel brings back", plain(&name)))?;
            }
            if !settled {
                return Ok(ExitCode::from(1));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
