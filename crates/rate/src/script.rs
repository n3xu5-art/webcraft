//! The test script of an entry (`script.json`): data, never code. A script is a list of steps, each one
//! line of text (`press Tab`, `expect focus "Menu"`), read by [`Step::parse`] into one of a fixed set. One
//! fixed driver (`crate::driver`) runs them. A step that isn't in the set is an error, not a skip, so a
//! typo can't silently turn a check into nothing.

use std::fmt;

use serde::Deserialize;

/// Longest script, in steps, and longest step, in bytes: a script is read from a file anyone can send.
pub const MAX_STEPS: usize = 200;
pub const MAX_STEP_BYTES: usize = 200;

/// The file: `{"steps": ["press Tab", ...]}`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Script {
    pub steps: Vec<String>,
}

/// One step of a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// `press Tab`, `press Shift+Tab`, `press Enter`: keys joined by `+`, the last one pressed.
    Press(String),
    /// `click "Play here"`: the element whose visible text is that, pressed with the pointer.
    Click(String),
    /// `expect focus "Menu"`: the focused element's accessible name.
    ExpectFocus(String),
    /// `expect role button`: the focused element's role in the accessibility tree.
    ExpectRole(String),
    /// `expect name "Menu"`: the focused element's accessible name (the same as `expect focus`, for a
    /// script that reads better saying it after a role).
    ExpectName(String),
    /// `expect state expanded true`: one property of the focused element in the accessibility tree
    /// (`none` when it has none).
    ExpectState(String, String),
    /// `expect origin www.example.com`: the browser has contacted that host so far.
    ExpectOrigin(String),
    /// `expect no-origin`: so far it has contacted only the page's own origin.
    ExpectNoOrigin,
    /// `scripts off`: from here the page is read with scripts off (see `crate::run`).
    ScriptsOff,
    /// `reduced motion`: the reader asks for less motion.
    ReducedMotion,
    /// `forced colours`: the reader's system colours are forced (high contrast).
    ForcedColours,
    /// `width 320`: the window is that many CSS pixels wide.
    Width(u32),
    /// `text-zoom 200`: the reader's text size is that many percent.
    TextZoom(u32),
}

/// Why a step or a script can't be used. Holds the sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptError(pub String);

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ScriptError {}

fn bad(step: &str, why: &str) -> ScriptError {
    ScriptError(format!("step {step:?}: {why}"))
}

/// The words of a step: bare words, or text in double quotes (with `\"` and `\\` inside).
fn words(step: &str) -> Result<Vec<String>, ScriptError> {
    let mut out = Vec::new();
    let mut chars = step.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut word = String::new();
            let mut closed = false;
            while let Some(c) = chars.next() {
                match c {
                    '\\' => match chars.next() {
                        Some(e @ ('"' | '\\')) => word.push(e),
                        _ => return Err(bad(step, "only \\\" and \\\\ may follow a backslash")),
                    },
                    '"' => {
                        closed = true;
                        break;
                    }
                    c => word.push(c),
                }
            }
            if !closed {
                return Err(bad(step, "a quote is never closed"));
            }
            out.push(word);
        } else {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                if c == '"' {
                    return Err(bad(step, "a quote may only start a word"));
                }
                word.push(c);
                chars.next();
            }
            out.push(word);
        }
    }
    Ok(out)
}

fn key_ok(key: &str) -> bool {
    !key.is_empty() && key.split('+').all(|k| !k.is_empty() && k.len() <= 16 && k.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn host_ok(host: &str) -> bool {
    !host.is_empty() && host.len() <= 253 && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn number(step: &str, text: &str, low: u32, high: u32) -> Result<u32, ScriptError> {
    match text.parse::<u32>() {
        Ok(n) if (low..=high).contains(&n) => Ok(n),
        _ => Err(bad(step, &format!("the number must be a whole number from {low} to {high}"))),
    }
}

impl Step {
    /// Reads one step.
    pub fn parse(step: &str) -> Result<Step, ScriptError> {
        if step.len() > MAX_STEP_BYTES {
            return Err(bad(&step[..step.floor_char_boundary(40)], "a step is at most 200 bytes"));
        }
        let w = words(step)?;
        let w: Vec<&str> = w.iter().map(String::as_str).collect();
        let one_more = |n: usize, what: &str| -> Result<(), ScriptError> { if w.len() == n { Ok(()) } else { Err(bad(step, what)) } };
        match w.as_slice() {
            ["press", key, ..] => {
                one_more(2, "press takes one key, like Tab or Shift+Tab")?;
                if !key_ok(key) {
                    return Err(bad(step, "a key is letters and digits, joined by + for a combination"));
                }
                Ok(Step::Press((*key).to_owned()))
            }
            ["click", text, ..] => {
                one_more(2, "click takes the visible text of what to click, in quotes")?;
                Ok(Step::Click((*text).to_owned()))
            }
            ["expect", "focus", name, ..] => one_more(3, "expect focus takes a name, in quotes").map(|()| Step::ExpectFocus((*name).to_owned())),
            ["expect", "role", role, ..] => one_more(3, "expect role takes one role").map(|()| Step::ExpectRole((*role).to_owned())),
            ["expect", "name", name, ..] => one_more(3, "expect name takes a name, in quotes").map(|()| Step::ExpectName((*name).to_owned())),
            ["expect", "state", name, value, ..] => {
                one_more(4, "expect state takes a property and a value")?;
                Ok(Step::ExpectState((*name).to_owned(), (*value).to_owned()))
            }
            ["expect", "origin", host, ..] => {
                one_more(3, "expect origin takes one host")?;
                if !host_ok(host) {
                    return Err(bad(step, "a host is letters, digits, dots and hyphens"));
                }
                Ok(Step::ExpectOrigin((*host).to_owned()))
            }
            ["expect", "no-origin"] => Ok(Step::ExpectNoOrigin),
            ["scripts", "off"] => Ok(Step::ScriptsOff),
            ["reduced", "motion"] => Ok(Step::ReducedMotion),
            ["forced", "colours"] => Ok(Step::ForcedColours),
            ["width", n] => number(step, n, 200, 4000).map(Step::Width),
            ["text-zoom", n] => number(step, n, 100, 500).map(Step::TextZoom),
            _ => Err(bad(step, "not a step this driver knows")),
        }
    }

    /// The step as it is written, so a record can name it.
    pub fn text(&self) -> String {
        let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        match self {
            Step::Press(k) => format!("press {k}"),
            Step::Click(t) => format!("click {}", q(t)),
            Step::ExpectFocus(n) => format!("expect focus {}", q(n)),
            Step::ExpectRole(r) => format!("expect role {r}"),
            Step::ExpectName(n) => format!("expect name {}", q(n)),
            Step::ExpectState(n, v) => format!("expect state {n} {v}"),
            Step::ExpectOrigin(h) => format!("expect origin {h}"),
            Step::ExpectNoOrigin => "expect no-origin".to_owned(),
            Step::ScriptsOff => "scripts off".to_owned(),
            Step::ReducedMotion => "reduced motion".to_owned(),
            Step::ForcedColours => "forced colours".to_owned(),
            Step::Width(n) => format!("width {n}"),
            Step::TextZoom(n) => format!("text-zoom {n}"),
        }
    }
}

/// A script read from its file: every step valid, at most one `scripts off`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Steps(pub Vec<Step>);

impl Steps {
    /// Reads the text of a `script.json`.
    pub fn from_json(text: &str) -> Result<Steps, ScriptError> {
        let script: Script = serde_json::from_str(text).map_err(|e| ScriptError(format!("script.json: {e}")))?;
        Steps::new(&script.steps)
    }

    pub fn new(lines: &[String]) -> Result<Steps, ScriptError> {
        if lines.len() > MAX_STEPS {
            return Err(ScriptError(format!("a script has at most {MAX_STEPS} steps")));
        }
        let steps = lines.iter().map(|l| Step::parse(l)).collect::<Result<Vec<_>, _>>()?;
        if steps.iter().filter(|s| **s == Step::ScriptsOff).count() > 1 {
            return Err(ScriptError("a script says `scripts off` once".to_owned()));
        }
        Ok(Steps(steps))
    }

    /// The steps before `scripts off` (all of them when there is none), which run with scripts on.
    pub fn with_scripts(&self) -> &[Step] {
        let end = self.0.iter().position(|s| *s == Step::ScriptsOff).unwrap_or(self.0.len());
        &self.0[..end]
    }

    /// The steps after `scripts off`, which run with scripts off; `None` when the script has no
    /// `scripts off`.
    pub fn without_scripts(&self) -> Option<&[Step]> {
        let at = self.0.iter().position(|s| *s == Step::ScriptsOff)?;
        Some(&self.0[at + 1..])
    }

    /// Whether the steps before `scripts off` include one that satisfies `f`.
    pub fn has(&self, f: impl Fn(&Step) -> bool) -> bool {
        self.with_scripts().iter().any(f)
    }
}
