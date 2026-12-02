//! What the driver reports about one run of a fixture in the browser, as typed data. The driver writes it
//! as JSON (`crate::driver`); a field it leaves out reads as empty, so a check that needs it comes back
//! `undecided` rather than guessing.

use std::collections::BTreeMap;

use serde::Deserialize;

/// Everything one browser session found.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Run {
    /// The browser's version string (`Chrome/156.0.8078.79`).
    #[serde(default)]
    pub browser: String,
    #[serde(default)]
    pub scenarios: Vec<Scenario>,
}

impl Run {
    pub fn scenario(&self, id: &str) -> Option<&Scenario> {
        self.scenarios.iter().find(|s| s.id == id)
    }
}

/// One page load and what was done to it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Scenario {
    pub id: String,
    /// Why the scenario stopped before its end, if it did.
    pub error: Option<String>,
    pub status: Option<u16>,
    /// The page's own `host:port`.
    pub own: String,
    pub requests: Vec<String>,
    pub failed: Vec<String>,
    pub violations: Vec<Violation>,
    pub console: Vec<String>,
    pub steps: Vec<StepResult>,
    /// By key: `load`, a step's index, `final`.
    pub measures: BTreeMap<String, Measure>,
    pub tabs: BTreeMap<String, TabWalk>,
    pub ax: BTreeMap<String, Vec<AxRow>>,
    pub states: Vec<State>,
    /// How many requests had been made when each step ended.
    #[serde(rename = "reqAt")]
    pub req_at: Vec<usize>,
    pub storage: BTreeMap<String, Storage>,
    pub cookies: Option<Vec<Cookie>>,
    pub frames: Vec<String>,
}

impl Scenario {
    /// The hosts (`host:port`) requested, other than the page's own, sorted and without repeats.
    pub fn other_hosts(&self) -> Vec<String> {
        let mut hosts: Vec<String> = self.requests.iter().filter_map(|u| host_of(u)).filter(|h| *h != self.own).collect();
        hosts.sort();
        hosts.dedup();
        hosts
    }

    /// The frames whose contents the run can't read, by host: a frame from another origin, or one with no address
    /// yet (it may still load one). A frame the browser refused to load (`chrome-error:`) shows nothing of another
    /// party's, so it isn't one. Sorted, without repeats.
    pub fn unseen_frames(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .frames
            .iter()
            .filter(|u| !u.starts_with("chrome-error:"))
            .filter_map(|u| {
                if u.is_empty() {
                    return Some("a frame with no address yet".to_owned());
                }
                host_of(u).filter(|h| *h != self.own)
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// The CSP violations the browser reported, as sentences, from its events and from its console.
    pub fn violation_sentences(&self) -> Vec<String> {
        let mut out: Vec<String> =
            self.violations.iter().map(|v| format!("{} blocked {}", v.directive, if v.blocked.is_empty() { "inline" } else { &v.blocked })).collect();
        out.extend(self.console.iter().filter(|c| c.contains("Content Security Policy") || c.starts_with("error: Refused to")).cloned());
        // The browser's text goes on with the hash it would accept; the sentence says what was blocked.
        for line in &mut out {
            if line.len() > 150 {
                let cut = line.floor_char_boundary(150);
                line.truncate(cut);
                line.push_str("...");
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// Every measure with its key, load first, then steps in order, then final.
    pub fn measures_in_order(&self) -> Vec<(&String, &Measure)> {
        let mut all: Vec<(&String, &Measure)> = self.measures.iter().collect();
        all.sort_by_key(|(k, _)| order_key(k));
        all
    }
}

/// Sorts `load`, then the step indices as numbers, then `final`.
fn order_key(key: &str) -> (u8, usize) {
    match key {
        "load" => (0, 0),
        "final" => (2, 0),
        n => (1, n.parse().unwrap_or(usize::MAX)),
    }
}

/// `host:port` of an address, if it has one.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    Some(authority.rsplit('@').next().unwrap_or(authority).to_owned())
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Violation {
    pub directive: String,
    pub blocked: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct StepResult {
    pub text: String,
    pub ok: bool,
    pub note: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Scroll {
    pub sw: f64,
    pub cw: f64,
}

/// The page as measured at one moment.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Measure {
    /// Whether the page was in dark mode.
    pub dark: bool,
    pub scroll: Scroll,
    pub clipped: Vec<String>,
    pub moving: Vec<String>,
    pub drags: u32,
    /// Every piece of text with its contrast; `None` where it wasn't measured.
    pub text: Option<Vec<TextRow>>,
    pub operables: Vec<Operable>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TextRow {
    pub sel: String,
    pub text: String,
    pub size: f64,
    pub weight: u32,
    pub need: f64,
    pub ratio: f64,
    /// An image or gradient is behind the text.
    pub image: bool,
    /// Why its contrast can't be worked out.
    pub unknown: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Boundary {
    /// `border`, `fill` or `none`.
    pub kind: String,
    pub ratio: Option<f64>,
}

/// Something a reader can operate.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Operable {
    pub sel: String,
    pub tag: String,
    #[serde(rename = "tabIndex")]
    pub tab_index: i32,
    #[serde(rename = "tabindexAttr")]
    pub tabindex_attr: Option<String>,
    pub label: String,
    /// A link inside a sentence of text.
    pub inline: bool,
    /// It works with no script: a link, a summary, a form control, a submit button.
    pub native: bool,
    pub rect: Rect,
    pub boundary: Boundary,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Indicator {
    /// `ring` (the browser's own), `outline`, `shadow`, `fill` or `none`.
    pub kind: String,
    pub ratio: Option<f64>,
}

/// An element that had focus during a walk of the Tab key.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Stop {
    pub sel: String,
    pub tag: String,
    pub label: String,
    pub rect: Rect,
    #[serde(rename = "coveredHere")]
    pub covered_here: bool,
    #[serde(rename = "coveredAtTop")]
    pub covered_at_top: bool,
    pub indicator: Indicator,
    pub boundary: Boundary,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TabWalk {
    pub stops: Vec<Stop>,
    pub trapped: bool,
    pub wrapped: bool,
    pub unreached: Vec<String>,
    pub total: usize,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct AxRow {
    pub sel: String,
    pub tag: String,
    pub label: String,
    pub role: Option<String>,
    pub name: Option<String>,
    pub props: BTreeMap<String, String>,
}

/// How an element looked, for comparing before and after a press or a click.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Sig {
    pub text: String,
    pub color: String,
    #[serde(rename = "backgroundColor")]
    pub background_color: String,
    #[serde(rename = "borderColor")]
    pub border_color: String,
    #[serde(rename = "borderStyle")]
    pub border_style: String,
    #[serde(rename = "borderWidth")]
    pub border_width: String,
    #[serde(rename = "outlineStyle")]
    pub outline_style: String,
    #[serde(rename = "outlineWidth")]
    pub outline_width: String,
    #[serde(rename = "outlineColor")]
    pub outline_color: String,
    #[serde(rename = "boxShadow")]
    pub box_shadow: String,
    #[serde(rename = "textDecoration")]
    pub text_decoration: String,
    #[serde(rename = "fontWeight")]
    pub font_weight: String,
    pub w: i64,
    pub h: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct State {
    pub step: usize,
    pub sel: Option<String>,
    pub before: Option<Sig>,
    pub after: Option<Sig>,
    /// A fingerprint of the page's markup just before and just after.
    #[serde(rename = "domBefore")]
    pub dom_before: Option<String>,
    #[serde(rename = "domAfter")]
    pub dom_after: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Storage {
    pub local: Option<Vec<(String, String)>>,
    pub session: Option<Vec<(String, String)>>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Cookie {
    pub name: String,
    pub domain: String,
}
