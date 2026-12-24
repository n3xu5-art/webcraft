//! Alerts' channels (WC-22e2, `docs/design.md` §30): the operator's `alerts.toml` in `--data`, the ntfy topic and its token file, the mail
//! folder `Notify` writes for the operator's mail program, the minute's check that sends what [`crate::alerts::Checker`] says is due, and
//! `serve --alerts-test`.
//!
//! The token is read from its own file, which must be the owner's alone, and again when the file changes. It is sent only as
//! `Authorization: Bearer …` to the topic's own host (no redirect is followed), and is never printed, logged, put in status or in an
//! error. Sending runs on its own task with a 10 s limit per send, so it never holds up the site.

use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use serde_json::{Value, json};

use crate::alerts::{Admit, Cap, Checker, Reading};
use crate::app::{AppState, Outbox};
use crate::{Log, ServeError};

/// The operator's alert settings, in the data folder.
pub const ALERTS_FILE: &str = "alerts.toml";
/// How long one send may take.
const SEND_TIME: Duration = Duration::from_secs(10);
/// The largest `alerts.toml` and token file read.
const MAX_SETTINGS: u64 = 16 * 1024;

/// What `alerts.toml` sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Config {
    pub ntfy: Option<Topic>,
    pub mail: bool,
    pub db_alert_mb: Option<u64>,
    /// `per_hour`: alerts a channel sends in an hour before the rest are held back; `None` (0) is no limit.
    pub per_hour: Option<u32>,
}

impl Default for Config {
    fn default() -> Self {
        Self { ntfy: None, mail: false, db_alert_mb: None, per_hour: Some(crate::alerts::MAX_PER_HOUR) }
    }
}

/// An ntfy topic: its whole address, its host (the only one its token goes to), and the token's file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Topic {
    pub url: String,
    pub host: String,
    pub token_file: Option<PathBuf>,
}

/// Reads `alerts.toml` in `data`: `None` when there is none, so alerts are off and nothing is said. Anything wrong in it stops the start,
/// with the line and why, never the value of a token.
pub(crate) fn read_config(data: &Path, onion: bool) -> Result<Option<Config>, ServeError> {
    let path = data.join(ALERTS_FILE);
    let text = match read_small(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(ServeError::new(format!("{ALERTS_FILE}: {e}"))),
    };
    parse_config(&text, data, onion).map(Some)
}

pub(crate) fn read_small(path: &Path) -> std::io::Result<String> {
    use std::io::Read as _;
    let file = std::fs::File::open(path)?;
    let mut text = String::new();
    file.take(MAX_SETTINGS + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_SETTINGS {
        return Err(std::io::Error::other(format!("bigger than {MAX_SETTINGS} bytes")));
    }
    Ok(text)
}

/// A value in `alerts.toml`: the small part of TOML the file needs (a string, true or false, a whole number), each key once.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TomlValue {
    Text(String),
    Bool(bool),
    Number(u64),
}

fn parse_config(text: &str, data: &Path, onion: bool) -> Result<Config, ServeError> {
    let fail = |line: usize, why: &str| ServeError::new(format!("{ALERTS_FILE}: line {line}: {why}"));
    let mut seen: Vec<String> = Vec::new();
    let mut config = Config::default();
    let (mut ntfy, mut token_file) = (None, None);
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let content = strip_comment(raw).trim();
        if content.is_empty() {
            continue;
        }
        let Some((key, value)) = content.split_once('=') else { return Err(fail(line, "each line is key = value")) };
        let key = key.trim();
        if seen.iter().any(|k| k == key) {
            return Err(fail(line, &format!("{key} is set twice")));
        }
        seen.push(key.to_owned());
        let value = parse_value(value.trim()).ok_or_else(|| fail(line, "a value is \"text\" in quotes, true, false or a whole number"))?;
        match (key, value) {
            ("ntfy", TomlValue::Text(url)) => ntfy = Some(url),
            ("ntfy_token_file", TomlValue::Text(file)) => token_file = Some(file),
            ("mail", TomlValue::Bool(on)) => config.mail = on,
            ("db_alert_mb", TomlValue::Number(mb)) if mb > 0 => config.db_alert_mb = Some(mb),
            ("per_hour", TomlValue::Number(n)) => config.per_hour = (n > 0).then(|| u32::try_from(n).unwrap_or(u32::MAX)),
            ("ntfy" | "ntfy_token_file", _) => return Err(fail(line, &format!("{key} is text in quotes"))),
            ("mail", _) => return Err(fail(line, "mail is true or false")),
            ("db_alert_mb", _) => return Err(fail(line, "db_alert_mb is a whole number of megabytes, 1 or more")),
            ("per_hour", _) => return Err(fail(line, "per_hour is a whole number of alerts an hour; 0 is no limit")),
            _ => return Err(fail(line, &format!("{key} isn't a setting; the settings are ntfy, ntfy_token_file, mail, db_alert_mb and per_hour"))),
        }
    }
    if token_file.is_some() && ntfy.is_none() {
        return Err(ServeError::new(format!("{ALERTS_FILE}: ntfy_token_file needs ntfy, the topic it is for")));
    }
    if let Some(url) = ntfy {
        let host = topic_host(&url, onion).map_err(|why| ServeError::new(format!("{ALERTS_FILE}: ntfy {why}")))?;
        let token_file = match token_file {
            Some(file) => Some(token_path(data, &file)?),
            None => None,
        };
        if let Some(path) = &token_file {
            read_token(path)?;
        }
        config.ntfy = Some(Topic { url, host, token_file });
    }
    Ok(config)
}

/// The line without a `#` comment that is outside quotes.
pub(crate) fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

pub(crate) fn parse_value(value: &str) -> Option<TomlValue> {
    match value {
        "true" => return Some(TomlValue::Bool(true)),
        "false" => return Some(TomlValue::Bool(false)),
        _ => {}
    }
    if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    _ => return None,
                },
                '"' => return None,
                c if c.is_control() => return None,
                c => out.push(c),
            }
        }
        return Some(TomlValue::Text(out));
    }
    value.replace('_', "").parse::<u64>().ok().map(TomlValue::Number)
}

/// The host of an ntfy topic address, when the address may be used: `https://host/topic`, or `http://` to this machine; under the onion
/// profile only an `.onion` host or this machine, since `serve --onion` keeps no clearnet connection of its own. The address carries no
/// user, password, query or fragment.
fn topic_host(url: &str, onion: bool) -> Result<String, &'static str> {
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err("is an https:// address, like https://ntfy.example.org/my-site-alerts");
    };
    if rest.contains(['?', '#']) || rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("is a topic's address with no query or fragment");
    }
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    if authority.contains('@') {
        return Err("carries no user or password: put the token in ntfy_token_file");
    }
    if path.trim_matches('/').is_empty() {
        return Err("names a topic after the host, like https://ntfy.example.org/my-site-alerts");
    }
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split_once(']').map(|(h, _)| h).ok_or("has a host that can't be read")?,
        None => authority.rsplit_once(':').map_or(authority, |(h, _)| h),
    }
    .to_ascii_lowercase();
    if host.is_empty() {
        return Err("has no host");
    }
    let loopback = host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback());
    if !secure && !loopback {
        return Err("must be https:// unless the ntfy server is on this machine");
    }
    if onion && !loopback && !host.ends_with(".onion") {
        return Err("must be an .onion address or one on this machine under the onion profile: an onion site keeps no clearnet connection");
    }
    Ok(host)
}

/// The token file's path: a plain path inside `data`.
fn token_path(data: &Path, file: &str) -> Result<PathBuf, ServeError> {
    let relative = Path::new(file);
    if relative.as_os_str().is_empty() || !relative.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(ServeError::new(format!("{ALERTS_FILE}: ntfy_token_file is a file name inside the data folder, like ntfy.token")));
    }
    Ok(data.join(relative))
}

/// The token in `path`, after checking that only its owner can read it. Errors name the file and its mode, never what it holds.
fn read_token(path: &Path) -> Result<String, ServeError> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let meta = std::fs::symlink_metadata(path).map_err(|e| ServeError::new(format!("the ntfy token file {name}: {e}")))?;
    if !meta.is_file() {
        return Err(ServeError::new(format!("the ntfy token file {name} isn't a plain file")));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(ServeError::new(format!(
                "the ntfy token file {name} can be read by others (mode {mode:04o}): make it the owner's alone, with chmod 600 {name}"
            )));
        }
    }
    let token = read_small(path).map_err(|e| ServeError::new(format!("the ntfy token file {name}: {e}")))?.trim().to_owned();
    if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(ServeError::new(format!("the ntfy token file {name} holds no token, or more than one line")));
    }
    Ok(token)
}

/// The token as last read, read again when its file's modification time changes (the canary's rule).
struct Token {
    path: PathBuf,
    modified: Option<SystemTime>,
    value: Option<String>,
}

impl Token {
    fn current(&mut self) -> Result<String, &'static str> {
        let modified = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if self.value.is_none() || modified != self.modified {
            self.value = read_token(&self.path).ok();
            self.modified = modified;
        }
        self.value.clone().ok_or("the ntfy token file can't be used")
    }
}

/// One channel's counts, for status.
#[derive(Default)]
pub(crate) struct ChannelCounts {
    pub on: AtomicBool,
    pub sent: AtomicU64,
    pub failed: AtomicU64,
    pub held_back: AtomicU64,
}

impl ChannelCounts {
    fn json(&self) -> Value {
        json!({
            "on": self.on.load(Ordering::Relaxed),
            "sent": self.sent.load(Ordering::Relaxed),
            "failed": self.failed.load(Ordering::Relaxed),
            "held_back": self.held_back.load(Ordering::Relaxed),
        })
    }
}

/// Both channels' counts.
#[derive(Default)]
pub(crate) struct AlertCounts {
    pub ntfy: ChannelCounts,
    pub mail: ChannelCounts,
}

impl AlertCounts {
    /// The status document's `alerts`.
    pub(crate) fn json(&self) -> Value {
        json!({ "ntfy": self.ntfy.json(), "mail": self.mail.json() })
    }
}

/// Sends to the ntfy topic.
struct Ntfy {
    topic: Topic,
    token: Option<Token>,
    agent: ureq::Agent,
}

impl Ntfy {
    fn new(topic: Topic) -> Self {
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_global(Some(SEND_TIME))
            // A redirect could take the token to another host: none is followed.
            .max_redirects(0)
            .http_status_as_error(false)
            .build();
        let token = topic.token_file.clone().map(|path| Token { path, modified: None, value: None });
        Self { topic, token, agent: ureq::Agent::new_with_config(config) }
    }

    /// Posts `text` to the topic. The error is a few fixed words: never the token, never what the server said.
    fn send(&mut self, text: &str) -> Result<(), &'static str> {
        let token = match &mut self.token {
            Some(token) => Some(token.current()?),
            None => None,
        };
        let mut request = self.agent.post(self.topic.url.as_str()).header("Content-Type", "text/plain; charset=utf-8");
        if let Some(token) = &token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let response = request.send(text.as_bytes()).map_err(|_| "the ntfy server couldn't be reached")?;
        let status = response.status();
        match status.as_u16() {
            200..=299 => Ok(()),
            300..=399 => Err("the ntfy server answered with a redirect, which isn't followed"),
            401 | 403 if token.is_some() => Err("the ntfy server refused the token"),
            401 | 403 => Err("the ntfy server wants a token: set ntfy_token_file"),
            _ => Err("the ntfy server refused the alert"),
        }
    }
}

/// Where alerts go, as set up.
struct Channels {
    ntfy: Option<(Ntfy, Cap)>,
    mail: Option<Cap>,
}

/// An alert that failed once, to be tried again.
struct Retry {
    ntfy: bool,
    text: String,
    due: DateTime<Utc>,
}

/// The time from the server's clock.
fn now_of(clock: &crate::Clock) -> DateTime<Utc> {
    DateTime::from_timestamp(clock(), 0).unwrap_or_default()
}

/// What is said at start about where alerts go, or nothing when they are off.
pub(crate) fn start_line(config: &Config) -> Option<String> {
    let mut to = Vec::new();
    if let Some(topic) = &config.ntfy {
        to.push(format!("the ntfy server at {}", topic.host));
    }
    if config.mail {
        to.push("the mail folder".to_owned());
    }
    (!to.is_empty()).then(|| format!("alerts go to {}", to.join(" and ")))
}

/// The task that checks every `every` and sends what is due, until the server stops.
pub(crate) async fn runner(state: Weak<AppState>, config: Config, every: Duration, log: Log) {
    let Some(st) = state.upgrade() else { return };
    let site = st.site.name.clone();
    let counts = st.alerts.clone();
    let clock = st.clock.clone();
    let waiting = st.limits.messages_waiting;
    drop(st);
    let mut checker = Checker::new(&site, config.db_alert_mb).outboxes_hold(waiting);
    let channels = Arc::new(tokio::sync::Mutex::new(Channels {
        ntfy: config.ntfy.clone().map(|topic| (Ntfy::new(topic), Cap::holding(config.per_hour))),
        mail: config.mail.then(|| Cap::holding(config.per_hour)),
    }));
    counts.ntfy.on.store(config.ntfy.is_some(), Ordering::Relaxed);
    counts.mail.on.store(config.mail, Ordering::Relaxed);
    let mut retries: Vec<Retry> = Vec::new();
    loop {
        tokio::time::sleep(every).await;
        let Some(st) = state.upgrade() else { return };
        let now = now_of(&clock);
        let Some(status) = st.status.body(&st).await else { continue };
        let alerts = checker.check(now, Reading::from_status(&status, now));
        let mut due: Vec<Retry> = Vec::new();
        retries.retain(|r| {
            if r.due <= now {
                due.push(Retry { ntfy: r.ntfy, text: r.text.clone(), due: r.due });
                false
            } else {
                true
            }
        });
        for retry in due {
            if let Err(why) = deliver(&st, &channels, retry.ntfy, &retry.text).await {
                let counts = if retry.ntfy { &counts.ntfy } else { &counts.mail };
                counts.failed.fetch_add(1, Ordering::Relaxed);
                log(&format!("an alert couldn't be sent through {}, and was dropped: {why}", if retry.ntfy { "ntfy" } else { "mail" }));
            }
        }
        for alert in alerts {
            for ntfy in [true, false] {
                let admitted = {
                    let mut ch = channels.lock().await;
                    let cap = if ntfy { ch.ntfy.as_mut().map(|(_, cap)| cap) } else { ch.mail.as_mut() };
                    let Some(cap) = cap else { continue };
                    cap.admit(&site, now)
                };
                let counts = if ntfy { &counts.ntfy } else { &counts.mail };
                let text = match admitted {
                    Admit::Send => alert.text.clone(),
                    Admit::Pause(text) => {
                        counts.held_back.fetch_add(1, Ordering::Relaxed);
                        text
                    }
                    Admit::Hold => {
                        counts.held_back.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                };
                match deliver(&st, &channels, ntfy, &text).await {
                    Ok(()) => {}
                    Err(why) => {
                        log(&format!(
                            "an alert couldn't be sent through {}, and is tried once more at the next check: {why}",
                            if ntfy { "ntfy" } else { "mail" }
                        ));
                        retries.push(Retry { ntfy, text, due: now + chrono::Duration::from_std(every).unwrap_or_default() });
                    }
                }
            }
        }
    }
}

/// Sends one text through one channel, and counts it when it went.
async fn deliver(st: &AppState, channels: &Arc<tokio::sync::Mutex<Channels>>, ntfy: bool, text: &str) -> Result<(), &'static str> {
    if ntfy {
        let channels = channels.clone();
        let text = text.to_owned();
        let sent = tokio::task::spawn_blocking(move || {
            let mut ch = channels.blocking_lock();
            match ch.ntfy.as_mut() {
                Some((ntfy, _)) => ntfy.send(&text),
                None => Ok(()),
            }
        })
        .await
        .map_err(|_| "the send stopped")?;
        sent?;
        st.alerts.ntfy.sent.fetch_add(1, Ordering::Relaxed);
    } else {
        st.outbox_alert(text)?;
        st.alerts.mail.sent.fetch_add(1, Ordering::Relaxed);
    }
    Ok(())
}

/// `serve --alerts-test`: one "test alert from <site name>" through each channel set up in `data`'s `alerts.toml`, and what came of each,
/// one line each. Starts no server.
pub fn alerts_test(site: &webcraft_model::Site, data: &Path, onion: bool) -> Result<Vec<(String, bool)>, ServeError> {
    let config = read_config(data, onion)?.ok_or_else(|| ServeError::new(format!("there is no {ALERTS_FILE} in {}", data.display())))?;
    if config.ntfy.is_none() && !config.mail {
        return Err(ServeError::new(format!("{ALERTS_FILE} sets up no channel: set ntfy, or mail = true")));
    }
    let text = format!("test alert from {}", site.name);
    let mut out = Vec::new();
    if let Some(topic) = config.ntfy {
        let host = topic.host.clone();
        out.push(match Ntfy::new(topic).send(&text) {
            Ok(()) => (format!("ntfy: sent to {host}"), true),
            Err(why) => (format!("ntfy: not sent: {why}"), false),
        });
    }
    if config.mail {
        let outbox = Outbox::open(data.join("outbox"))?;
        out.push(match outbox.write_alert(&site.name, &text) {
            Ok(name) => (format!("mail: written to outbox/{name}"), true),
            Err(why) => (format!("mail: not written: {why}"), false),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, String> {
        parse_config(text, Path::new("/nonexistent"), false).map_err(|e| e.to_string())
    }

    #[test]
    fn the_file_takes_its_four_settings_and_refuses_the_rest() {
        let config = parse("# alerts\nntfy = \"https://ntfy.example.org/my-site\"  # the topic\nmail = true\ndb_alert_mb = 1_000\n").expect("reads");
        assert_eq!(config.ntfy.map(|t| t.host), Some("ntfy.example.org".to_owned()));
        assert!(config.mail);
        assert_eq!(config.db_alert_mb, Some(1000));
        assert!(parse("mail = yes").unwrap_err().contains("line 1"));
        assert!(parse("mail = true\nmail = false").unwrap_err().contains("set twice"));
        assert!(parse("smtp = \"x\"").unwrap_err().contains("isn't a setting"));
        assert!(parse("ntfy_token_file = \"t\"").unwrap_err().contains("needs ntfy"));
        assert_eq!(parse("").expect("an empty file"), Config::default());
    }

    #[test]
    fn a_topic_is_https_or_this_machine_and_onion_keeps_off_the_clearnet() {
        assert!(topic_host("https://ntfy.sh/x", false).is_ok());
        assert_eq!(topic_host("http://127.0.0.1:8090/x", false), Ok("127.0.0.1".to_owned()));
        assert_eq!(topic_host("http://[::1]:8090/x", false), Ok("::1".to_owned()));
        assert!(topic_host("http://ntfy.sh/x", false).is_err());
        assert!(topic_host("https://ntfy.sh/", false).is_err(), "a topic is named");
        assert!(topic_host("https://me:pw@ntfy.sh/x", false).is_err());
        assert!(topic_host("https://ntfy.sh/x?auth=abc", false).is_err());
        assert!(topic_host("ftp://ntfy.sh/x", false).is_err());
        assert!(topic_host("https://ntfy.sh/x", true).is_err());
        assert!(topic_host("http://abcdefghijklmnop.onion/x", true).is_err(), "http only to this machine");
        assert!(topic_host("https://abcdefghijklmnop.onion/x", true).is_ok());
        assert!(topic_host("http://127.0.0.1:1/x", true).is_ok());
    }

    #[test]
    fn the_token_file_is_a_name_inside_the_data_folder() {
        let data = Path::new("/data");
        assert_eq!(token_path(data, "ntfy.token").ok(), Some(PathBuf::from("/data/ntfy.token")));
        assert!(token_path(data, "../ntfy.token").is_err());
        assert!(token_path(data, "/etc/passwd").is_err());
        assert!(token_path(data, "").is_err());
    }

    #[test]
    fn a_comment_inside_quotes_is_text() {
        assert_eq!(strip_comment("ntfy = \"https://h/a#b\" # c"), "ntfy = \"https://h/a#b\" ");
        assert_eq!(parse_value("\"a \\\"b\\\"\""), Some(TomlValue::Text("a \"b\"".into())));
        assert_eq!(parse_value("\"a\\nb\""), None);
    }
}
