//! SFTP: a folder on a server, reached with the computer's own `sftp` program (WC-16f1).
//!
//! WebCraft holds no SSH secret, links no SSH library and starts no async runtime. It runs the system's `sftp` in batch mode, so
//! the person's own SSH keys and settings do the signing in (`~/.ssh/config`, their agent, `known_hosts`):
//!
//! ```text
//! sftp -b - -o BatchMode=yes -o ConnectTimeout=20 -P <port> -- <user>@<host>
//! ```
//!
//! The commands go in on standard input (`-b -`), one per line. Nothing runs through a shell: the program and each argument are
//! given to the operating system separately (`std::process::Command`), the host, user and port are checked first (no leading `-`,
//! no space or control character, a port of 1 to 65535), and every path inside a command is double-quoted by `sftp`'s own rules
//! (`"` and `\` escaped) after being checked by [`quote`]:
//!
//! - a control character (a newline would end the command and start another) is refused;
//! - so is a character `sftp` expands as a pattern (`* ? [ ] { }`), because a pattern in `rm` or `get` would reach other files;
//! - and a path that begins with `-` or `~`, which `sftp` would read as an option or as someone's home folder.
//!
//! A local file named in a `put` or a `get` is one WebCraft made in a private temporary folder under a name of its own (`f0`,
//! `f1`…) and run from there, so no local path ever has to be quoted. A file is put under a temporary name and renamed over its
//! final one, which `sftp` does with the server's atomic rename (any OpenSSH server has it).
//!
//! A person who has never connected to the server has no `known_hosts` entry, and `sftp` refuses the connection (its own default
//! for `StrictHostKeyChecking`, which WebCraft doesn't change). WebCraft then says so, with the one line to run in a terminal.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use webcraft_model::HostRef;

use crate::store::{Listed, MAX_LISTED, Store, file_ok, parents, path_ok, prefix_ok};
use crate::{PublishError, random_hex};

/// The most standard error kept.
const MAX_ERROR: u64 = 64 * 1024;

/// A folder on a server, as a [`Store`].
#[derive(Debug)]
pub struct Sftp {
    program: OsString,
    /// Arguments before the batch is read: the connection.
    args: Vec<OsString>,
    search_path: Option<OsString>,
    user: String,
    host: String,
    port: u16,
    base: String,
    /// Remote folders already made by this program (so a batch doesn't repeat itself).
    made: BTreeSet<String>,
    /// Seconds the whole run of one batch may take, before it is stopped.
    limit: Duration,
}

/// Whether `text` can be given to `sftp` inside double quotes, and how it is written there.
///
/// Refused: control characters, the pattern characters `* ? [ ] { }`, a leading `-` or `~`, and a backslash (WebCraft's own file
/// names never have one; a base folder with one is a mistake).
pub fn quote(path: &str) -> Result<String, PublishError> {
    if path.is_empty() {
        return Err(PublishError::new("A path was empty."));
    }
    if path.chars().any(char::is_control) {
        return Err(PublishError::new("A path has a control character in it, which sftp can't be given safely."));
    }
    if let Some(bad) = path.chars().find(|c| matches!(c, '*' | '?' | '[' | ']' | '{' | '}' | '\\')) {
        return Err(PublishError::new(format!(
            "The path {path:?} has {bad:?} in it, which sftp reads as a pattern, so WebCraft won't use it. Rename the page or the folder."
        )));
    }
    if path.starts_with('-') || path.starts_with('~') {
        return Err(PublishError::new(format!("The path {path:?} starts with - or ~, which sftp reads specially, so WebCraft won't use it.")));
    }
    let mut out = String::with_capacity(path.len() + 2);
    out.push('"');
    for c in path.chars() {
        if c == '"' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    Ok(out)
}

/// A private temporary folder for the files of one run, removed when it is dropped.
struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    fn new() -> Result<Scratch, PublishError> {
        let dir = std::env::temp_dir().join(format!("webcraft-sftp-{}", random_hex(8)?));
        fs::create_dir(&dir).map_err(|e| PublishError::clean("WebCraft couldn't make a temporary folder for sftp: ", &e.to_string(), &[]))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
                .map_err(|e| PublishError::clean("WebCraft couldn't make a private temporary folder for sftp: ", &e.to_string(), &[]))?;
        }
        Ok(Scratch { dir })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// What one run of `sftp` gave.
struct Run {
    stdout: String,
    stderr: String,
    ok: bool,
    scratch: Scratch,
}

impl Sftp {
    /// The server a [`HostRef::Sftp`] names, reached with the system's `sftp`. The settings are checked again here.
    pub fn new(host: &HostRef) -> Result<Sftp, PublishError> {
        webcraft_model::host_ref_ok(host).map_err(|e| PublishError::new(format!("The SFTP host's settings can't be used: {e}.")))?;
        let HostRef::Sftp { host: server, user, port, path, .. } = host else {
            return Err(PublishError::new("That isn't an SFTP host."));
        };
        let args = vec![
            "-b".into(),
            "-".into(),
            "-o".into(),
            "BatchMode=yes".into(),
            "-o".into(),
            "ConnectTimeout=20".into(),
            "-P".into(),
            port.to_string().into(),
            "--".into(),
            format!("{user}@{server}").into(),
        ];
        let mut base = path.clone();
        while base.contains("//") {
            base = base.replace("//", "/");
        }
        if base.len() > 1 {
            base = base.trim_end_matches('/').to_owned();
        }
        Ok(Sftp {
            program: "sftp".into(),
            args,
            search_path: None,
            user: user.clone(),
            host: server.clone(),
            port: *port,
            base,
            made: BTreeSet::new(),
            limit: Duration::from_secs(600),
        })
    }

    /// For tests: look the program up in `dirs` (a `PATH`-style list) instead of the process's own `PATH`, for this host only.
    #[doc(hidden)]
    pub fn with_search_path(mut self, dirs: OsString) -> Sftp {
        self.search_path = Some(dirs);
        self
    }

    /// For tests: a different program name.
    #[doc(hidden)]
    pub fn with_program(mut self, program: impl Into<OsString>) -> Sftp {
        self.program = program.into();
        self
    }

    /// For a check against a server on this computer that needs no SSH: `sftp -D <sftp-server> -b -`. Not used by the app.
    #[doc(hidden)]
    pub fn with_local_server(mut self, sftp_server: impl Into<OsString>) -> Sftp {
        self.args = vec!["-D".into(), sftp_server.into(), "-b".into(), "-".into()];
        self
    }

    /// For tests: how long a run may take.
    #[doc(hidden)]
    pub fn with_limit(mut self, limit: Duration) -> Sftp {
        self.limit = limit;
        self
    }

    /// The remote path of a path relative to the base.
    fn full(&self, rel: &str) -> String {
        let base = self.base.as_str();
        if rel.is_empty() {
            return if base.is_empty() { ".".to_owned() } else { base.to_owned() };
        }
        if base.is_empty() {
            format!("./{rel}")
        } else if base == "/" {
            format!("/{rel}")
        } else {
            format!("{base}/{rel}")
        }
    }

    /// The folders to make before the file at `rel` can be put there: the base's own, then each folder above the file.
    fn folders_for(&self, rel: &str) -> Vec<String> {
        let mut out = Vec::new();
        let base = self.base.as_str();
        if !base.is_empty() && base != "." && base != "/" {
            let mut acc = String::new();
            for part in base.split('/').filter(|p| !p.is_empty()) {
                if !acc.is_empty() || base.starts_with('/') {
                    acc.push('/');
                }
                acc.push_str(part);
                out.push(acc.clone());
            }
        }
        for dir in parents(rel) {
            out.push(self.full(&dir));
        }
        out
    }

    /// The one line to run in a terminal to meet the server.
    fn connect_line(&self) -> String {
        if self.port == 22 { format!("ssh {}@{}", self.user, self.host) } else { format!("ssh -p {} {}@{}", self.port, self.user, self.host) }
    }

    /// Runs `sftp` with `script` on its standard input, from a private folder holding `staged` (local name, bytes).
    fn run(&self, script: &str, staged: &[(String, &[u8])], files: usize) -> Result<Run, PublishError> {
        // A Flatpak's sandbox hides `~/.ssh` unless the person allows it, and `sftp` would then fail as if they had never met the server.
        if std::path::Path::new("/.flatpak-info").exists() && !std::env::home_dir().is_some_and(|h| h.join(".ssh").is_dir()) {
            let id = std::env::var("FLATPAK_ID").unwrap_or_else(|_| "art.n3xu5.webcraft".to_owned());
            return Err(PublishError::new(format!(
                "The Flatpak of WebCraft can't see your SSH keys, which SFTP needs. Use the AppImage or the .tar.gz for this host, or let the Flatpak read them: flatpak override --user --filesystem=~/.ssh:ro {id}",
            )));
        }
        let scratch = Scratch::new()?;
        for (name, bytes) in staged {
            fs::write(scratch.dir.join(name), bytes)
                .map_err(|e| PublishError::clean("WebCraft couldn't stage a file for sftp: ", &e.to_string(), &[]))?;
        }
        // Looked up here when a search path was given (tests), so the program is started by its full path; otherwise the
        // operating system looks `sftp` up in `PATH`.
        let program: OsString = match &self.search_path {
            Some(dirs) => {
                std::env::split_paths(dirs).map(|d| d.join(&self.program)).find(|p| p.is_file()).map_or_else(|| self.program.clone(), Into::into)
            }
            None => self.program.clone(),
        };
        let mut command = Command::new(&program);
        command.args(&self.args).current_dir(&scratch.dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if self.search_path.is_some() && program == self.program {
            // Not found in the given folders: don't fall back to the real one.
            command.env("PATH", "");
        }
        let mut child = command.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                PublishError::new(
                    "This computer has no sftp program. Windows 10 and later, macOS and Linux have one (on Windows it is the optional feature OpenSSH Client), and WebCraft uses it for SFTP.",
                )
            } else {
                PublishError::clean("sftp couldn't be started: ", &e.to_string(), &[])
            }
        })?;
        let stdin = child.stdin.take();
        let script = script.to_owned();
        let writer = std::thread::spawn(move || {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(script.as_bytes());
            }
        });
        let out = child.stdout.take();
        let err = child.stderr.take();
        let read_out = std::thread::spawn(move || read_capped(out, crate::limits::listing_bytes()));
        let read_err = std::thread::spawn(move || read_capped(err, MAX_ERROR));
        let limit = self.limit + Duration::from_secs(u64::try_from(files).unwrap_or(0).min(2_000));
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if started.elapsed() > limit => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                Err(e) => return Err(PublishError::clean("sftp couldn't be waited for: ", &e.to_string(), &[])),
            }
        };
        let Some(status) = status else {
            // The readers are let go, not joined: a program sftp started (ssh) may still hold the pipes open.
            return Err(PublishError::new(format!("sftp didn't finish within {} seconds, so WebCraft stopped it.", limit.as_secs())));
        };
        let _ = writer.join();
        let stdout = read_out.join().unwrap_or_default();
        let stderr = read_err.join().unwrap_or_default();
        Ok(Run { stdout, stderr, ok: status.success(), scratch })
    }

    /// The sentence for a run that failed.
    fn failure(&self, run: &Run, doing: &str) -> PublishError {
        let said = format!("{} {}", run.stderr, run.stdout);
        let lower = said.to_ascii_lowercase();
        if lower.contains("host key verification failed") || lower.contains("remote host identification has changed") || lower.contains("host key") {
            return PublishError::new(format!(
                "This computer doesn't recognise {}'s identity (or it has changed), so sftp refused to connect. Connect once in a terminal, check the fingerprint, and answer yes: {}",
                self.host,
                self.connect_line()
            ));
        }
        if lower.contains("permission denied") || lower.contains("too many authentication failures") {
            return PublishError::new(format!(
                "The server refused the sign-in. WebCraft uses your own SSH keys and settings (your ssh agent and ~/.ssh/config), so check that this works in a terminal without asking for a password: {}",
                self.connect_line()
            ));
        }
        let first = run
            .stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_else(|| run.stdout.lines().rev().find(|l| !l.starts_with("sftp>")).unwrap_or("it gave no reason"));
        PublishError::clean(&format!("sftp couldn't {doing}: "), first, &[])
    }

    /// One `ls -la` per folder, all in one run: the entries each listed, in order of the folders.
    fn ls(&mut self, dirs: &[String], ignore_missing_after_first: bool) -> Result<Vec<Option<Vec<Entry>>>, PublishError> {
        let mut script = String::new();
        for dir in dirs {
            let dash = if ignore_missing_after_first { "-" } else { "" };
            script.push_str(&format!("{dash}ls -la {}\n", quote(dir)?));
        }
        let run = self.run(&script, &[], dirs.len())?;
        let lines: Vec<&str> = run.stdout.lines().collect();
        let mut groups: Vec<Vec<&str>> = Vec::new();
        for line in &lines {
            if line.starts_with("sftp> ") {
                groups.push(Vec::new());
            } else if let Some(last) = groups.last_mut() {
                last.push(line);
            }
        }
        if groups.len() != dirs.len() {
            if !run.ok {
                if is_missing(&format!("{} {}", run.stderr, run.stdout)) {
                    return Ok(vec![None; dirs.len()]);
                }
                return Err(self.failure(&run, "list the folder"));
            }
            return Err(PublishError::new("sftp's answer wasn't what WebCraft expected, so it won't go on."));
        }
        if !run.ok && dirs.len() == 1 {
            if is_missing(&format!("{} {}", run.stderr, run.stdout)) {
                return Ok(vec![None]);
            }
            return Err(self.failure(&run, "list the folder"));
        }
        let mut out = Vec::new();
        for (dir, group) in dirs.iter().zip(groups) {
            if group.is_empty() && !run.ok && is_missing(&run.stderr) && ignore_missing_after_first {
                // A folder that vanished between two rounds of a listing: not there any more.
                out.push(None);
                continue;
            }
            let mut entries = Vec::new();
            for line in group {
                if let Some(entry) = parse_long(line, dir) {
                    entries.push(entry);
                }
            }
            out.push(Some(entries));
        }
        Ok(out)
    }
}

/// An entry of a long listing.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    name: String,
    dir: bool,
    link: bool,
    size: u64,
    /// The path as sftp printed it, to tell a folder's own line from its children's.
    whole: String,
}

fn is_missing(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("not found") || lower.contains("no such file")
}

fn read_capped(from: Option<impl Read>, cap: u64) -> String {
    let Some(from) = from else { return String::new() };
    let mut bytes = Vec::new();
    let _ = from.take(cap).read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The next whitespace-separated word of `text` and what follows its separators.
fn word(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start_matches(' ');
    if text.is_empty() {
        return None;
    }
    match text.find(' ') {
        Some(i) => Some((text.get(..i)?, text.get(i..)?.trim_start_matches(' '))),
        None => Some((text, "")),
    }
}

/// One line of `ls -la` (`-rw-r--r--  1 user group  1234 Nov 30 12:00 name`): the entry, if it is one under `dir`. `.` and `..`
/// are not entries.
fn parse_long(line: &str, dir: &str) -> Option<Entry> {
    let (perms, mut rest) = word(line)?;
    let kind = perms.chars().next()?;
    if !matches!(kind, '-' | 'd' | 'l' | 'c' | 'b' | 'p' | 's') || perms.len() < 9 {
        return None;
    }
    let mut size = 0;
    for field in 1..8 {
        let (w, after) = word(rest)?;
        if field == 4 {
            size = w.parse::<u64>().ok()?;
        }
        rest = after;
    }
    let whole = rest.to_owned();
    let prefix = format!("{}/", dir.trim_end_matches('/'));
    let name = whole.strip_prefix(&prefix).or_else(|| if whole.contains('/') { None } else { Some(whole.as_str()) })?;
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.chars().any(char::is_control) {
        return None;
    }
    Some(Entry { name: name.to_owned(), dir: kind == 'd', link: !matches!(kind, '-' | 'd'), size, whole })
}

impl Store for Sftp {
    fn describe(&self) -> String {
        let at = if self.base.is_empty() { "the login folder".to_owned() } else { self.base.clone() };
        format!("the SFTP folder {}@{}:{at}", self.user, self.host)
    }

    fn noun(&self) -> &'static str {
        "SFTP folder"
    }

    fn address(&self, path: &str) -> String {
        format!("{}@{}:{}", self.user, self.host, self.full(path))
    }

    fn list(&mut self, prefix: &str) -> Result<Vec<Listed>, PublishError> {
        prefix_ok(prefix)?;
        let prefix = prefix.trim_end_matches('/');
        let mut out: Vec<Listed> = Vec::new();
        let mut round: Vec<String> = vec![prefix.to_owned()];
        let mut first = true;
        for _depth in 0..=crate::limits::listing_depth() {
            if round.is_empty() {
                break;
            }
            let remote: Vec<String> = round.iter().map(|d| self.full(d)).collect();
            let answers = self.ls(&remote, !first)?;
            let mut next = Vec::new();
            for (dir, answer) in round.iter().zip(answers) {
                let Some(entries) = answer else {
                    if first {
                        return Ok(Vec::new());
                    }
                    continue;
                };
                // Listing a file prints the file itself.
                if first && entries.len() == 1 && entries.first().is_some_and(|e| !e.dir && e.whole == self.full(dir)) && !prefix.is_empty() {
                    return Err(PublishError::new(format!("{prefix} is a file where a folder belongs.")));
                }
                for entry in entries {
                    let path = if dir.is_empty() { entry.name.clone() } else { format!("{dir}/{}", entry.name) };
                    if entry.dir {
                        next.push(path);
                    } else {
                        out.push(Listed { path, size: Some(entry.size), modified: None, link: entry.link });
                    }
                    if out.len() + next.len() > MAX_LISTED {
                        return Err(PublishError::new("The folder holds too many files for WebCraft to list."));
                    }
                }
            }
            first = false;
            round = next;
        }
        if !round.is_empty() {
            return Err(PublishError::new("A folder is nested too deeply."));
        }
        out.retain(|l| path_ok(&l.path).is_ok());
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    fn get(&mut self, path: &str) -> Result<Option<Vec<u8>>, PublishError> {
        let mut got = self.get_many(&[path.to_owned()])?;
        Ok(got.pop().flatten())
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<(), PublishError> {
        self.put_many(&[(path.to_owned(), bytes.to_vec())])
    }

    fn delete(&mut self, path: &str) -> Result<(), PublishError> {
        self.delete_many(&[path.to_owned()])
    }

    fn exists(&mut self, path: &str) -> Result<bool, PublishError> {
        path_ok(path)?;
        let remote = self.full(path);
        let script = format!("ls -la {}\n", quote(&remote)?);
        let run = self.run(&script, &[], 1)?;
        if run.ok {
            return Ok(true);
        }
        if is_missing(&format!("{} {}", run.stderr, run.stdout)) {
            return Ok(false);
        }
        Err(self.failure(&run, "look for a file"))
    }

    fn put_many(&mut self, files: &[(String, Vec<u8>)]) -> Result<(), PublishError> {
        if files.is_empty() {
            return Ok(());
        }
        for (path, bytes) in files {
            file_ok(path, bytes.len())?;
        }
        let mut script = String::new();
        let mut wanted: BTreeSet<String> = BTreeSet::new();
        for (path, _) in files {
            wanted.extend(self.folders_for(path));
        }
        let mut folders: Vec<String> = wanted.into_iter().filter(|d| !self.made.contains(d)).collect();
        folders.sort_by_key(|d| (d.matches('/').count(), d.clone()));
        for dir in &folders {
            script.push_str(&format!("-mkdir {}\n", quote(dir)?));
        }
        let mut staged: Vec<(String, &[u8])> = Vec::new();
        let tag = random_hex(4)?;
        for (i, (path, bytes)) in files.iter().enumerate() {
            let local = format!("f{i}");
            let final_path = self.full(path);
            let temporary = format!("{final_path}.webcraft-tmp-{tag}");
            script.push_str(&format!("put {local} {}\n", quote(&temporary)?));
            script.push_str(&format!("rename {} {}\n", quote(&temporary)?, quote(&final_path)?));
            staged.push((local, bytes.as_slice()));
        }
        let run = self.run(&script, &staged, files.len())?;
        if !run.ok {
            return Err(self.failure(&run, "put the files"));
        }
        self.made.extend(folders);
        Ok(())
    }

    fn delete_many(&mut self, paths: &[String]) -> Result<(), PublishError> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut script = String::new();
        for path in paths {
            path_ok(path)?;
            script.push_str(&format!("-rm {}\n", quote(&self.full(path))?));
        }
        let run = self.run(&script, &[], paths.len())?;
        if !run.ok {
            return Err(self.failure(&run, "remove the files"));
        }
        Ok(())
    }

    fn get_many(&mut self, paths: &[String]) -> Result<Vec<Option<Vec<u8>>>, PublishError> {
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        // One run per file would sign in per file; one run takes them all, each as `-get` so a missing one doesn't stop the rest.
        let mut script = String::new();
        for (i, path) in paths.iter().enumerate() {
            path_ok(path)?;
            script.push_str(&format!("-get {} f{i}\n", quote(&self.full(path))?));
        }
        let run = self.run(&script, &[], paths.len())?;
        let hard_failure = !run.ok && {
            let said = format!("{} {}", run.stderr, run.stdout).to_ascii_lowercase();
            said.contains("permission denied") || said.contains("host key") || said.contains("connection") || said.contains("could not")
        };
        if hard_failure {
            return Err(self.failure(&run, "read the files"));
        }
        let mut out = Vec::new();
        for (i, path) in paths.iter().enumerate() {
            let local = run.scratch.dir.join(format!("f{i}"));
            match fs::symlink_metadata(&local) {
                Err(_) => out.push(None),
                Ok(meta) if !meta.is_file() => out.push(None),
                Ok(meta) if meta.len() > crate::limits::file_bytes() => {
                    return Err(PublishError::new(format!("{path} is too large to be WebCraft's.")));
                }
                Ok(_) => out.push(Some(
                    fs::read(&local)
                        .map_err(|e| PublishError::clean(&format!("{path} couldn't be read from the staging folder: "), &e.to_string(), &[]))?,
                )),
            }
        }
        Ok(out)
    }
}
