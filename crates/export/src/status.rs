//! The client's status page of a review draft (`docs/design.md` §16.3, WC-22c): one plain page, `review/status.html`,
//! written when the draft is made, from what the publishing side knows then. It holds words only: no script, no
//! form, nothing that tracks the reader and nothing from another site. Every value is escaped.

use craft_html::escape;

use crate::{ExportError, OutFile};

/// Where the page is written in a review draft, and what the layer's bar links to.
pub const STATUS_PATH: &str = "review/status.html";

/// The sentence that starts the page's "this draft" line when the host hasn't numbered the draft yet.
const UNNUMBERED: &str = "This is a draft, made ";

/// The longest value written into the page.
const MAX_TEXT: usize = 2000;

/// Which version of the site is live, as far as the publishing side could tell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LiveState {
    /// The host couldn't say, so the page must not claim anything.
    #[default]
    Unknown,
    /// No version has ever been made live.
    Nothing,
    /// This version is live: what a person calls it, and since when in words, if known.
    Version { label: String, since: Option<String> },
}

/// What the status page says. The words of the controls are written by the publishing side, which knows what each host does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusFacts {
    /// The site's name.
    pub site: String,
    /// What a person calls this draft ("4"), when it is known where the page is written.
    pub draft: Option<String>,
    /// When the draft was made, as a date in words.
    pub made: String,
    /// Which version is live.
    pub live: LiveState,
    /// How many notes the draft has had.
    pub notes: u32,
    /// How the client approves this draft on this host, in plain words.
    pub approve: String,
    /// How the client puts the last version back on this host, in plain words.
    pub put_back: String,
}

/// The status page for `facts`. `review` is the review draft's files, so the page can say where the draft starts (its first
/// page); it is checked that the words are of a sensible size.
pub fn status_file(facts: &StatusFacts, review: &[OutFile]) -> Result<OutFile, ExportError> {
    for (what, text) in [("site name", &facts.site), ("date", &facts.made), ("approval words", &facts.approve), ("put-back words", &facts.put_back)] {
        if text.chars().count() > MAX_TEXT || text.chars().any(|c| c.is_control() && c != '\n') {
            return Err(ExportError::Review(format!("the status page's {what} is too long or holds a control character")));
        }
    }
    let home = review.iter().map(|f| f.path.as_str()).find(|p| p.ends_with(".html") && !p.contains('/')).unwrap_or("index.html");
    Ok(OutFile { path: STATUS_PATH.to_owned(), contents: render(facts, home) })
}

/// `files` with the status page (if there is one) saying "This is draft `label`" instead of "This is a draft", for a host that
/// only knows the number once it has chosen it. Anything else is returned as it was.
pub fn number_status(files: &[OutFile], label: &str) -> Vec<OutFile> {
    let numbered = format!("This is draft {}, made ", escape(label));
    files
        .iter()
        .map(|f| {
            if f.path == STATUS_PATH && label.chars().count() <= 64 && !label.chars().any(char::is_control) {
                OutFile { path: f.path.clone(), contents: f.contents.replacen(UNNUMBERED, &numbered, 1) }
            } else {
                f.clone()
            }
        })
        .collect()
}

fn render(f: &StatusFacts, home: &str) -> String {
    let site = escape(&f.site);
    let this = match &f.draft {
        Some(n) => format!("This is draft {}, made {}.", escape(n), escape(&f.made)),
        None => format!("{UNNUMBERED}{}.", escape(&f.made)),
    };
    let live = match &f.live {
        LiveState::Nothing => "Nothing is live yet. When this draft is approved, it becomes the live site.".to_owned(),
        LiveState::Unknown => "This page couldn't find out which version is live. Ask the designer.".to_owned(),
        LiveState::Version { label, since: Some(since) } => format!("Version {} has been live since {}.", escape(label), escape(since)),
        LiveState::Version { label, since: None } => format!("Version {} is live.", escape(label)),
    };
    let notes = match f.notes {
        1 => "This draft has had 1 note so far.".to_owned(),
        n => format!("This draft has had {n} notes so far."),
    };
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<meta name=\"color-scheme\" content=\"light dark\">\n<meta name=\"robots\" content=\"noindex\">\n<meta name=\"referrer\" content=\"no-referrer\">\n\
<title>{site}: where this draft stands</title>\n<link rel=\"stylesheet\" href=\"review.css\">\n</head>\n\
<body class=\"wcr-status-page\">\n<nav aria-label=\"Draft\">\n<a href=\"../{home}\">Back to the draft</a>\n</nav>\n<main>\n\
  <h1>{site}: where this draft stands</h1>\n\
  <h2>This draft</h2>\n<p>{this}</p>\n\
  <h2>What is live</h2>\n<p>{live}</p>\n\
  <h2>Notes</h2>\n<p>{notes} Notes you send appear on the designer's side, not on this page.</p>\n\
  <h2>What you can do</h2>\n<ul>\n<li>To approve this draft: {approve}</li>\n<li>To put the last version back: {put_back}</li>\n</ul>\n\
  <p class=\"wcr-status-foot\">This page was written when the draft was made. It does not update itself, and it does not record who reads it.</p>\n\
</main>\n</body>\n</html>\n",
        home = escape(home),
        approve = escape(&f.approve),
        put_back = escape(&f.put_back),
    )
}
