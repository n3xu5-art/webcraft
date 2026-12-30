//! The levels of a rating (`docs/design.md` §15.2): each level is a list of named checks, and a check
//! returns `pass`, `fail` or `undecided`. A digit is the highest level whose checks all pass with every lower
//! level's; a `fail` or an `undecided` stops the ladder where it is, and the record says why.
//!
//! The checks that need no browser (`static_checks`) are level 1 of both ladders and run again, with no
//! browser, in `cargo xtask ci`. The rest (`browser_checks`) read what the driver saw (`crate::observe`).
//! A check never decides from what it wasn't shown: a missing scenario, a script without the step a check
//! needs, or a page it can't read (text over an image) is `undecided`.

use std::collections::BTreeSet;

use serde::Serialize;
use webcraft_export::{OutFile, Problem, check};
use webcraft_model::Site;

use crate::catalogue::Entry;
use crate::html::{self, Scan};
use crate::observe::{Operable, Run, Scenario, Sig, host_of};
use crate::script::{Step, Steps};

/// Which ladder a check is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Axis {
    /// Accessibility, levels 1 to 5.
    A,
    /// Security and privacy, levels 1 to 4.
    S,
}

impl Axis {
    /// The top level of the ladder.
    pub fn top(self) -> u8 {
        match self {
            Axis::A => 5,
            Axis::S => 4,
        }
    }
}

/// What a check found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Pass,
    Fail,
    /// The run could not decide. It stops the ladder as a fail does.
    Undecided,
}

/// One named check and what it found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub id: String,
    pub axis: Axis,
    pub level: u8,
    /// The rule of the accessibility standard it decides, when it decides one.
    pub rule: Option<&'static str>,
    pub verdict: Verdict,
    pub sentence: String,
}

/// What the targets' exports of the hostile fragment came to: for each target, its files or why export refused.
#[derive(Clone, Debug)]
pub struct TargetExport {
    pub target: String,
    pub files: Result<Vec<OutFile>, String>,
}

/// Everything a check may read.
pub struct Facts<'a> {
    pub entry: &'a Entry,
    pub steps: &'a Steps,
    /// The fixture's site, for WebCraft's own `check`.
    pub site: &'a Site,
    /// The fixture's exported files.
    pub files: &'a [OutFile],
    /// The hostile fragment, exported in every target.
    pub exports: &'a [TargetExport],
    /// What the browser saw; `None` for the re-check with no browser.
    pub run: Option<&'a Run>,
}

fn mk(id: &str, axis: Axis, level: u8, rule: Option<&'static str>, verdict: Verdict, sentence: String) -> Check {
    Check { id: id.to_owned(), axis, level, rule, verdict, sentence }
}

fn decide(id: &str, axis: Axis, level: u8, rule: Option<&'static str>, result: Result<String, Result<String, String>>) -> Check {
    // Ok = pass; Err(Ok) = fail; Err(Err) = undecided.
    match result {
        Ok(s) => mk(id, axis, level, rule, Verdict::Pass, s),
        Err(Ok(s)) => mk(id, axis, level, rule, Verdict::Fail, s),
        Err(Err(s)) => mk(id, axis, level, rule, Verdict::Undecided, s),
    }
}

/// A fail.
fn no<T>(s: impl Into<String>) -> Result<T, Result<String, String>> {
    Err(Ok(s.into()))
}

/// Undecided.
fn unsure<T>(s: impl Into<String>) -> Result<T, Result<String, String>> {
    Err(Err(s.into()))
}

type Outcome = Result<String, Result<String, String>>;

/// The first few of `items` joined for a sentence, with how many more there were.
fn some(items: &[String]) -> String {
    let shown: Vec<&str> = items.iter().take(3).map(String::as_str).collect();
    let more = items.len().saturating_sub(3);
    if more > 0 { format!("{}, and {more} more", shown.join("; ")) } else { shown.join("; ") }
}

// ---------------------------------------------------------------------------------------------------
// The checks that need no browser: level 1 of both ladders.

/// Level 1 of the accessibility ladder and the static checks of level 1 of the security ladder.
pub fn static_checks(f: &Facts<'_>) -> Vec<Check> {
    let mut out = Vec::new();
    // A fixture that shows data is rated as `serve` fills it (#206f2): that a static export can't fill it is true and not what is rated.
    let filled = crate::data::shows_data(f.site);
    let problems: Vec<_> = check(f.site).into_iter().filter(|p| !(filled && matches!(p, webcraft_export::check::Problem::DataPage { .. }))).collect();
    let pages: Vec<Scan> = f.files.iter().filter(|p| p.path.ends_with(".html")).map(|p| html::scan(&p.contents)).collect();

    out.push(decide(
        "a1-check",
        Axis::A,
        1,
        None,
        if problems.is_empty() {
            Ok("WebCraft's check reports nothing for the fixture page".to_owned())
        } else {
            no(format!(
                "WebCraft's check reports {} problem(s): {}",
                problems.len(),
                some(&problems.iter().map(ToString::to_string).collect::<Vec<_>>())
            ))
        },
    ));
    for rule in ["AX-08", "AX-09", "AX-10", "AX-11", "AX-12", "AX-13", "AX-14", "AX-17"] {
        let id = format!("a1-{}", rule.to_ascii_lowercase());
        out.push(decide(&id, Axis::A, 1, Some(rule), rule_result(rule, &problems, &pages)));
    }

    // S1, the parts a page's text decides.
    out.push(decide("s1-escaped", Axis::S, 1, None, escaped(f)));
    out.push(decide("s1-no-inline-handlers", Axis::S, 1, None, no_handlers(f, &pages)));
    out.push(decide("s1-integrity", Axis::S, 1, None, integrity(&pages)));
    out
}

fn rule_result(rule: &'static str, problems: &[Problem], pages: &[Scan]) -> Outcome {
    let model: Vec<String> = problems.iter().filter(|p| p.ax() == Some(rule)).map(ToString::to_string).collect();
    let mut found = model;
    for scan in pages {
        match rule {
            "AX-08" if scan.headings.iter().filter(|h| **h == 1).count() != 1 => {
                found.push(format!("the exported page has {} h1 elements", scan.headings.iter().filter(|h| **h == 1).count()));
            }
            "AX-09" => {
                if let Some(w) = scan.headings.windows(2).find(|w| w[1] > w[0].saturating_add(1)) {
                    found.push(format!("the exported page goes from an h{} to an h{}", w[0], w[1]));
                }
            }
            "AX-10" if scan.lang.is_none() => found.push("the exported page has no lang attribute".to_owned()),
            "AX-11" if scan.title.is_none() => found.push("the exported page has no title".to_owned()),
            "AX-12" if !scan.images_without_alt.is_empty() => {
                found.push(format!("{} image(s) have no alt attribute: {}", scan.images_without_alt.len(), some(&scan.images_without_alt)));
            }
            "AX-13" if !scan.unlabelled.is_empty() => {
                found.push(format!("{} input(s) have no label: {}", scan.unlabelled.len(), some(&scan.unlabelled)))
            }
            "AX-14" => {
                for (href, text) in &scan.links {
                    if html::vague(text) {
                        found.push(format!("a link to {href} says {:?}", text.trim()));
                    } else if text.trim().is_empty() && !href.is_empty() {
                        found.push(format!("a link to {href} has no text"));
                    }
                }
            }
            "AX-17" if !scan.positive_tabindex.is_empty() => found.push(format!("positive tabindex: {}", some(&scan.positive_tabindex))),
            _ => {}
        }
    }
    found.sort();
    found.dedup();
    if found.is_empty() { Ok(format!("{rule} holds in the model and in the exported page")) } else { no(some(&found)) }
}

/// The marker the escaping check plants in every field a designer fills in.
pub const HOSTILE: &str = "\"><webcraft-hostile onfocus=alert(1) x=\">'&{{x}}{%x%}";

/// The name among the exports of the page `serve` would answer someone with who sent [`HOSTILE`] in every field.
pub const ANSWER: &str = "serve";

fn escaped(f: &Facts<'_>) -> Outcome {
    let mut raw = Vec::new();
    let mut refused = Vec::new();
    let mut files_seen = 0usize;
    let mut filled = 0usize;
    for export in f.exports {
        match &export.files {
            Err(why) => refused.push(format!("{}: {why}", export.target)),
            Ok(files) => {
                for file in files {
                    files_seen += 1;
                    let scan = html::scan(&file.contents);
                    filled += scan.filled_passwords;
                    if file.contents.contains("<webcraft-hostile") || scan.hostile_elements > 0 {
                        raw.push(format!("{}/{}", export.target, file.path));
                    }
                }
            }
        }
    }
    if !raw.is_empty() {
        return no(format!("hostile text came out unescaped in {}", some(&raw)));
    }
    if filled > 0 {
        return no(format!("{filled} password field(s) came back filled in, and a password must never be written into a page"));
    }
    if f.exports.is_empty() {
        return unsure("no target was exported");
    }
    if files_seen == 0 {
        return unsure(format!("export refused every target, so nothing was read: {}", some(&refused)));
    }
    let (mut fields, mut passwords) = (0usize, 0usize);
    for scan in f.files.iter().filter(|p| p.path.ends_with(".html")).map(|p| html::scan(&p.contents)) {
        fields += scan.reader_fields;
        passwords += scan.password_fields;
    }
    // Each field's text has to be there, escaped, or its absence would pass for safety.
    let came_back: usize = f
        .exports
        .iter()
        .filter(|e| e.target == ANSWER)
        .filter_map(|e| e.files.as_ref().ok())
        .flatten()
        .map(|file| file.contents.matches("&lt;webcraft-hostile").count())
        .sum();
    if came_back < fields {
        return unsure(format!("the page has {fields} field(s) a reader types into, and what was sent in them came back {came_back} time(s)"));
    }
    let typed = if fields + passwords == 0 {
        "the entry has no field a reader types into".to_owned()
    } else if passwords > 0 {
        format!(
            "and so did the same text sent in {fields} field(s) a reader types into, in the page webcraft-cli serve answers with, where the {passwords} password field(s) came back empty"
        )
    } else {
        format!("and so did the same text sent in {fields} field(s) a reader types into, in the page webcraft-cli serve answers with")
    };
    let tail = if refused.is_empty() {
        String::new()
    } else {
        format!("; export refused hostile text in {} target(s) ({}), which is also safe", refused.len(), some(&refused))
    };
    Ok(format!(
        "hostile text in every field (a closing quote, a tag, a handler, template braces) came out escaped in {} file(s) of {} target(s); {typed}{tail}",
        files_seen,
        f.exports.len() - refused.len()
    ))
}

fn no_handlers(f: &Facts<'_>, pages: &[Scan]) -> Outcome {
    let mut found: Vec<String> = Vec::new();
    for scan in pages {
        found.extend(scan.handlers.iter().map(|h| format!("fixture: inline handler {h}")));
        found.extend(scan.script_urls.iter().map(|h| format!("fixture: javascript: address in {h}")));
    }
    for export in f.exports {
        if let Ok(files) = &export.files {
            for file in files {
                let scan = html::scan(&file.contents);
                found.extend(scan.handlers.iter().map(|h| format!("{}/{}: inline handler {h}", export.target, file.path)));
                found.extend(scan.script_urls.iter().map(|h| format!("{}/{}: javascript: address in {h}", export.target, file.path)));
            }
        }
    }
    found.sort();
    found.dedup();
    if found.is_empty() {
        Ok("no inline event handler and no javascript: address in the fixture or in any target's export".to_owned())
    } else {
        no(some(&found))
    }
}

fn integrity(pages: &[Scan]) -> Outcome {
    let mut bad = Vec::new();
    let mut foreign = 0usize;
    for scan in pages {
        for script in &scan.scripts {
            if let Some(src) = &script.src
                && html::other_origin(src)
            {
                foreign += 1;
                if !script.integrity {
                    bad.push(format!("{src} has no integrity attribute"));
                }
            }
        }
    }
    if !bad.is_empty() {
        return no(some(&bad));
    }
    Ok(if foreign == 0 {
        "no script comes from another origin".to_owned()
    } else {
        format!("{foreign} script(s) from another origin, each pinned with integrity")
    })
}

// ---------------------------------------------------------------------------------------------------
// The checks that read what the browser saw.

/// The scenario `id`, or why it can't be used.
fn scenario<'a>(f: &'a Facts<'_>, id: &str) -> Result<&'a Scenario, String> {
    let run = f.run.ok_or_else(|| "no browser run".to_owned())?;
    let sc = run.scenario(id).ok_or_else(|| format!("the {id} page was not run"))?;
    if let Some(e) = &sc.error {
        return Err(format!("the {id} page stopped early: {e}"));
    }
    if sc.status != Some(200) {
        return Err(format!("the {id} page answered {:?}, not 200", sc.status));
    }
    Ok(sc)
}

/// A page of the two colour modes, the one each is read from.
const MODES: [&str; 2] = ["light", "dark"];

fn mode_name(dark: bool) -> &'static str {
    if dark { "dark" } else { "light" }
}

/// Every check that needs the browser, with the static ones' absence noted by the caller.
pub fn browser_checks(f: &Facts<'_>) -> Vec<Check> {
    let mut out = vec![
        decide("a2-text-contrast", Axis::A, 2, Some("AX-03"), text_contrast(f)),
        decide("a2-boundaries", Axis::A, 2, Some("AX-05"), boundaries(f)),
        decide("a2-frames-checked", Axis::A, 2, None, frames_checked(f)),
        decide("a3-reachable", Axis::A, 3, Some("AX-15"), reachable(f)),
        decide("a3-tab-order", Axis::A, 3, Some("AX-15"), tab_order(f)),
        decide("a3-focus-visible", Axis::A, 3, Some("AX-16"), focus_visible(f)),
        decide("a3-no-trap", Axis::A, 3, None, no_trap(f)),
        decide("a3-script-keys", Axis::A, 3, None, script_keys(f)),
        decide("a3-reduced-motion", Axis::A, 3, Some("AX-18"), reduced_motion(f)),
        decide("a3-no-script", Axis::A, 3, Some("AX-20"), no_script(f)),
        decide("a4-names", Axis::A, 4, None, names(f)),
        decide("a4-script-tree", Axis::A, 4, None, script_tree(f)),
        decide("a4-live-region", Axis::A, 4, None, live_region(f)),
        decide("a4-reflow", Axis::A, 4, None, reflow(f)),
        decide("a4-text-zoom", Axis::A, 4, None, text_zoom(f)),
        decide("a5-target-size", Axis::A, 5, Some("AX-23"), target_size(f)),
        decide("a5-focus-not-hidden", Axis::A, 5, Some("AX-21"), focus_not_hidden(f)),
        decide("a5-drag", Axis::A, 5, Some("AX-22"), drag(f)),
        decide("a5-forced-colours", Axis::A, 5, None, forced_colours(f)),
        decide("a5-not-colour-alone", Axis::A, 5, Some("AX-19"), not_colour_alone(f)),
    ];
    out.extend([
        decide("s1-origins-declared", Axis::S, 1, None, origins_declared(f)),
        decide("s2-quiet-until-acted", Axis::S, 2, None, quiet_until_acted(f)),
        decide("s2-names-destination", Axis::S, 2, None, names_destination(f)),
        decide("s3-csp-clean", Axis::S, 3, None, csp_clean(f)),
        decide("s3-same-origin", Axis::S, 3, None, same_origin(f)),
        decide("s3-storage-listed", Axis::S, 3, None, storage_listed(f)),
        decide("s4-works-without-script", Axis::S, 4, None, works_without_script(f)),
        decide("s4-stores-nothing", Axis::S, 4, None, stores_nothing(f)),
    ]);
    out
}

/// Every check, the static ones first.
pub fn all_checks(f: &Facts<'_>) -> Vec<Check> {
    let mut checks = static_checks(f);
    checks.extend(browser_checks(f));
    checks
}

fn mode_scenarios<'a>(f: &'a Facts<'_>) -> Result<Vec<&'a Scenario>, String> {
    MODES.iter().map(|m| scenario(f, m)).collect()
}

fn text_contrast(f: &Facts<'_>) -> Outcome {
    let scenarios = mode_scenarios(f).or_else(unsure)?;
    let mut low = Vec::new();
    let mut hard = Vec::new();
    let (mut count, mut modes) = (0usize, BTreeSet::new());
    for sc in scenarios {
        for (key, m) in sc.measures_in_order() {
            let Some(rows) = &m.text else { continue };
            modes.insert(m.dark);
            for row in rows {
                if let Some(why) = &row.unknown {
                    hard.push(format!("text at {} has {why}", row.sel));
                } else if row.image {
                    hard.push(format!("{:?} sits over an image or gradient, which the run can't measure", row.text));
                } else {
                    count += 1;
                    if row.ratio < row.need {
                        low.push(format!("{:?} is {}:1 in {} mode (state {key}); it needs {}:1", row.text, row.ratio, mode_name(m.dark), row.need));
                    }
                }
            }
        }
    }
    if !low.is_empty() {
        return no(some(&low));
    }
    if !hard.is_empty() {
        return unsure(some(&hard));
    }
    if modes.len() < 2 {
        return unsure("the fixture has light and dark and only one of them was measured");
    }
    Ok(format!(
        "{count} pieces of text in light and dark mode, in every state the script reaches, are at 4.5:1, or 3:1 when large, from computed styles"
    ))
}

fn boundaries(f: &Facts<'_>) -> Outcome {
    let scenarios = mode_scenarios(f).or_else(unsure)?;
    let mut low = Vec::new();
    let mut count = 0usize;
    for sc in scenarios {
        if let Some(m) = sc.measures.get("load") {
            for op in &m.operables {
                match (op.boundary.kind.as_str(), op.boundary.ratio) {
                    ("none", _) => {}
                    (_, Some(r)) => {
                        count += 1;
                        if r < 3.0 {
                            low.push(format!("a {} in {} mode has its edge at {r}:1; it needs 3:1", op.tag, mode_name(m.dark)));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if !low.is_empty() {
        return no(some(&low));
    }
    Ok(format!("{count} drawn control edge(s) in light and dark mode are at 3:1 or more; a control with no edge drawn is named by its text"))
}

/// Every level from 2 up reads the page in the browser, and the browser doesn't let the run read inside a frame
/// from another origin: its contrast, keys, names and reflow are the other party's and go unmeasured. So such a
/// frame, in any state the reader can reach, leaves level 2 undecided, and the digit stays at 1 (`docs/design.md`
/// §15.2).
fn frames_checked(f: &Facts<'_>) -> Outcome {
    let scenarios = all_scenarios(f).or_else(unsure)?;
    let unseen: BTreeSet<String> = scenarios.iter().flat_map(|sc| sc.unseen_frames()).collect();
    if unseen.is_empty() {
        return Ok("no state the reader reaches shows a frame the run can't look inside".to_owned());
    }
    unsure(format!(
        "a state the reader reaches shows a frame the run can't look inside ({}), so what the reader meets there goes unchecked",
        unseen.into_iter().collect::<Vec<_>>().join(", ")
    ))
}

fn walks<'a>(f: &'a Facts<'_>) -> Result<Vec<(&'a str, &'a crate::observe::TabWalk)>, String> {
    let mut out = Vec::new();
    for id in MODES {
        let sc = scenario(f, id)?;
        let walk = sc.tabs.get("final").ok_or_else(|| format!("the {id} page's Tab walk is missing"))?;
        out.push((id, walk));
    }
    Ok(out)
}

fn reachable(f: &Facts<'_>) -> Outcome {
    let walks = walks(f).or_else(unsure)?;
    let mut missed = Vec::new();
    let mut reached = 0usize;
    for (id, w) in &walks {
        reached = reached.max(w.stops.len());
        if !w.unreached.is_empty() {
            missed.push(format!("in {id} mode Tab doesn't reach {}", some(&w.unreached)));
        }
    }
    if !missed.is_empty() {
        return no(some(&missed));
    }
    Ok(if reached == 0 {
        "nothing on the page is operable, so there is nothing to reach".to_owned()
    } else {
        format!("Tab reaches every operable control ({reached}) in light and dark mode")
    })
}

fn tab_order(f: &Facts<'_>) -> Outcome {
    let walks = walks(f).or_else(unsure)?;
    for (id, w) in &walks {
        for pair in w.stops.windows(2) {
            if pair[1].rect.y + 2.0 < pair[0].rect.y {
                return no(format!("in {id} mode Tab goes up the page, from a {} to a {} above it", pair[0].tag, pair[1].tag));
            }
        }
    }
    Ok("Tab goes down the page, never back up, in light and dark mode".to_owned())
}

fn focus_visible(f: &Facts<'_>) -> Outcome {
    let walks = walks(f).or_else(unsure)?;
    let mut bad = Vec::new();
    let mut stops = 0usize;
    for (id, w) in &walks {
        for s in &w.stops {
            stops += 1;
            match (s.indicator.kind.as_str(), s.indicator.ratio) {
                ("none", _) => bad.push(format!("a {} shows no focus indicator in {id} mode", s.tag)),
                ("ring", _) => {}
                (kind, Some(r)) if r < 3.0 => bad.push(format!("a {} has a focus {kind} at {r}:1 in {id} mode; it needs 3:1", s.tag)),
                (_, None) => bad.push(format!("a {}'s focus indicator can't be measured in {id} mode", s.tag)),
                _ => {}
            }
        }
    }
    if !bad.is_empty() {
        return no(some(&bad));
    }
    Ok(if stops == 0 {
        "nothing is operable, so nothing needs a focus indicator".to_owned()
    } else {
        format!("each of {stops} focus stops shows an indicator at 3:1 or more (the browser's own two-tone ring counts)")
    })
}

fn no_trap(f: &Facts<'_>) -> Outcome {
    let walks = walks(f).or_else(unsure)?;
    if let Some((id, _)) = walks.iter().find(|(_, w)| w.trapped) {
        return no(format!("Tab can't leave the page in {id} mode"));
    }
    Ok("Tab moves on from every control and leaves the page".to_owned())
}

fn step_kind_is_tree(s: &Step) -> bool {
    matches!(s, Step::ExpectRole(_) | Step::ExpectName(_) | Step::ExpectState(..))
}

/// The scripted steps (before `scripts off`) that the light page ran, with the driver's report of each.
fn ran<'a>(f: &'a Facts<'_>) -> Result<Vec<(&'a Step, Option<&'a crate::observe::StepResult>)>, String> {
    let sc = scenario(f, "light")?;
    Ok(f.steps.with_scripts().iter().enumerate().map(|(i, s)| (s, sc.steps.get(i))).collect())
}

fn has_operable(f: &Facts<'_>) -> Result<bool, String> {
    Ok(scenario(f, "light")?.measures.get("load").is_some_and(|m| !m.operables.is_empty()))
}

fn script_keys(f: &Facts<'_>) -> Outcome {
    let steps = ran(f).or_else(unsure)?;
    let mut problems = Vec::new();
    let mut asserted = 0usize;
    for (step, result) in &steps {
        if step_kind_is_tree(step) {
            continue;
        }
        if matches!(step, Step::ExpectFocus(_) | Step::ExpectOrigin(_) | Step::ExpectNoOrigin) {
            asserted += 1;
        }
        match result {
            Some(r) if !r.ok => problems.push(format!("step `{}` failed: {}", r.text, r.note)),
            None if !matches!(step, Step::ReducedMotion | Step::ForcedColours | Step::Width(_) | Step::TextZoom(_)) => {
                return unsure(format!("step `{}` never ran", step.text()));
            }
            _ => {}
        }
    }
    if !problems.is_empty() {
        return no(some(&problems));
    }
    if has_operable(f).or_else(unsure)? && asserted == 0 {
        return unsure("the page has something to operate and the script asserts nothing about focus, so the keys it should answer aren't tested");
    }
    Ok(format!("every key and click step ran, and {asserted} focus or origin assertion(s) held"))
}

fn index_of(f: &Facts<'_>, pick: impl Fn(&Step) -> bool) -> Option<String> {
    f.steps.with_scripts().iter().position(pick).map(|i| i.to_string())
}

fn reduced_motion(f: &Facts<'_>) -> Outcome {
    let sc = scenario(f, "light").or_else(unsure)?;
    let Some(key) = index_of(f, |s| *s == Step::ReducedMotion) else {
        return unsure("the script has no `reduced motion` step, so animation under that setting wasn't looked at");
    };
    let Some(m) = sc.measures.get(&key) else { return unsure("nothing was measured at the `reduced motion` step") };
    if m.moving.is_empty() {
        Ok("with reduced motion asked for, no animation or transition is running or declared".to_owned())
    } else {
        no(format!("with reduced motion asked for, {}", some(&m.moving)))
    }
}

/// What a script's presses and clicks did to the page, and whether that was the same with scripts off.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dependence {
    /// The controls a step acted on with scripts on, whose effect (a changed look, name or state, or changed
    /// markup) the same step didn't have with scripts off.
    pub dependent: BTreeSet<String>,
    /// The controls that could need a script (not a link, summary or form control) that no step acts on, so
    /// the run has not seen what they do.
    pub unobserved: Vec<String>,
}

/// Whether the control's name or state, read from the accessibility tree, changed over this step.
fn ax_changed(sc: &Scenario, state: &crate::observe::State) -> bool {
    let key = state.step.to_string();
    let previous = sc
        .ax
        .keys()
        .filter(|k| *k != "load" && k.parse::<usize>().is_ok_and(|n| n < state.step))
        .max_by_key(|k| k.parse::<usize>().unwrap_or(0))
        .cloned()
        .unwrap_or_else(|| "load".to_owned());
    let row = |k: &str| {
        sc.ax.get(k).and_then(|rows| rows.iter().find(|r| Some(&r.sel) == state.sel.as_ref())).map(|r| {
            // Where focus is isn't something the step did to the control.
            let mut props = r.props.clone();
            props.remove("focused");
            (r.role.clone(), r.name.clone(), props)
        })
    };
    row(&key) != row(&previous)
}

/// Whether a press or click changed anything: how the control looks, its name or state, or the page's markup.
fn effect(sc: &Scenario, state: &crate::observe::State) -> bool {
    let look = matches!((&state.before, &state.after), (Some(a), Some(b)) if a != b);
    look || state.dom_before != state.dom_after || ax_changed(sc, state)
}

/// What needs script, observed: the light page's steps with scripts on, set beside the same steps with scripts
/// off. A control needs script when a step that acts on it changes something with scripts on that the same step
/// doesn't change with scripts off. `None` when either wasn't run.
pub fn dependence(run: &Run) -> Option<Dependence> {
    let on = run.scenario("light").filter(|s| s.error.is_none())?;
    let off = run.scenario("inert").filter(|s| s.error.is_none())?;
    let mut out = Dependence::default();
    let acted: BTreeSet<&String> = on.states.iter().filter_map(|s| s.sel.as_ref()).collect();
    for state in &on.states {
        let Some(sel) = &state.sel else { continue };
        if !effect(on, state) {
            continue;
        }
        let same_without = off.states.iter().find(|o| o.step == state.step).is_some_and(|o| effect(off, o));
        if !same_without {
            out.dependent.insert(sel.clone());
        }
    }
    if let Some(m) = on.measures.get("load") {
        for op in &m.operables {
            if !op.native && !acted.contains(&op.sel) {
                out.unobserved.push(format!("the {} {:?}", op.tag, op.label));
            }
        }
    }
    Some(out)
}

fn no_script(f: &Facts<'_>) -> Outcome {
    let Some(tail) = f.steps.without_scripts() else {
        return unsure("the script has no `scripts off` step, so the page wasn't read with scripts off");
    };
    let off = scenario(f, "noscript").or_else(unsure)?;
    scenario(f, "inert").or_else(unsure)?;
    let on = scenario(f, "light").or_else(unsure)?;
    let Some(dep) = f.run.and_then(dependence) else { return unsure("the steps weren't run with scripts off") };
    if !dep.unobserved.is_empty() {
        return unsure(format!("the script never acts on {}, so whether it needs a script isn't observed", some(&dep.unobserved)));
    }
    let (Some(on_m), Some(off_m)) = (on.measures.get("load"), off.measures.get("load")) else { return unsure("the pages weren't measured") };
    let mut broken = Vec::new();
    for op in &on_m.operables {
        if dep.dependent.contains(&op.sel) && off_m.operables.iter().any(|o| o.sel == op.sel) {
            broken.push(format!(
                "the {} {:?} is shown with scripts off, and what it does when you press it happens only with a script",
                op.tag, op.label
            ));
        }
    }
    let failed: Vec<String> = off.steps.iter().filter(|s| !s.ok).map(|s| format!("step `{}` failed with scripts off: {}", s.text, s.note)).collect();
    if tail.len() > off.steps.len() && failed.is_empty() {
        return unsure("the steps after `scripts off` didn't all run");
    }
    broken.extend(failed);
    if !broken.is_empty() {
        return no(some(&broken));
    }
    let hidden = on_m.operables.iter().filter(|o| !off_m.operables.iter().any(|p| p.sel == o.sel)).count();
    Ok(format!(
        "with scripts off, nothing the script does needs a script and is still shown ({} control(s) depend on script, {hidden} hidden), and the steps after `scripts off` held",
        dep.dependent.len()
    ))
}

fn all_ax(sc: &Scenario) -> impl Iterator<Item = (&String, &crate::observe::AxRow)> {
    sc.ax.iter().flat_map(|(k, rows)| rows.iter().map(move |r| (k, r)))
}

fn names(f: &Facts<'_>) -> Outcome {
    let mut bad = Vec::new();
    let mut count = 0usize;
    for id in MODES {
        let sc = scenario(f, id).or_else(unsure)?;
        for (key, row) in all_ax(sc) {
            count += 1;
            let role = row.role.as_deref().unwrap_or_default();
            let name = row.name.as_deref().unwrap_or_default();
            if role.is_empty() || ["generic", "none", "presentation", "ignored"].contains(&role) {
                bad.push(format!("a {} has no role in the accessibility tree ({id}, state {key})", row.tag));
            } else if name.trim().is_empty() {
                bad.push(format!("the {role} has no accessible name ({id}, state {key})"));
            } else if !row.label.is_empty() && !name.to_lowercase().starts_with(&row.label.to_lowercase()) {
                bad.push(format!(
                    "the {role} shows {:?} but is named {:?}; the name should start with the label ({id}, state {key})",
                    row.label, name
                ));
            }
        }
    }
    if !bad.is_empty() {
        return no(some(&bad));
    }
    Ok(if count == 0 {
        "nothing on the page is operable, so no control needs a name".to_owned()
    } else {
        format!("{count} control state(s) in the accessibility tree each have a role and a name that starts with the visible label")
    })
}

fn script_tree(f: &Facts<'_>) -> Outcome {
    let steps = ran(f).or_else(unsure)?;
    let mut read = 0usize;
    for (step, result) in &steps {
        if !step_kind_is_tree(step) {
            continue;
        }
        read += 1;
        match result {
            Some(r) if !r.ok => return no(format!("step `{}` failed: {}", r.text, r.note)),
            None => return unsure(format!("step `{}` never ran", step.text())),
            _ => {}
        }
    }
    if read == 0 && has_operable(f).or_else(unsure)? {
        return unsure("the page has something to operate and the script reads no role, name or state from the accessibility tree");
    }
    Ok(format!("{read} role, name or state step(s) read from the accessibility tree held"))
}

fn live_region(f: &Facts<'_>) -> Outcome {
    // The patterns an element follows (a link, a button, a heading, a table, a list, a note, a landmark) change nothing away from focus.
    // A disclosure's change is its own expanded state, on the control that has focus (WAI-ARIA APG, Disclosure), and an
    // article is document structure that operates nothing: neither asks for a live region (reviewer, WC-17b).
    match f.entry.pattern.as_deref() {
        None => Ok("the entry follows no pattern, so none asks for a live region".to_owned()),
        Some(p)
            if [
                "link",
                "button",
                "heading",
                "table",
                "list",
                "listitem",
                "note",
                "landmark",
                "figure",
                "img",
                "blockquote",
                "paragraph",
                "generic",
                "row",
                "cell",
                "columnheader",
                "rowheader",
                "caption",
                "rowgroup",
                "disclosure",
                "article",
                // A form without script (WC-13a): a field's value and a choice change on the control that has focus, and a
                // refused send is the browser's own message, on the field. Nothing changes away from focus.
                "form",
                "label",
                "textbox",
                "combobox",
                "option",
            ]
            .contains(&p) =>
        {
            Ok(format!("the {p} pattern announces nothing away from focus, so none asks for a live region"))
        }
        // A carousel that never moves by itself: its slides are a polite live region, so the slide a button brings in is read (WAI-ARIA
        // APG, Carousel). Read from the exported pages, where the region is written.
        Some("carousel") => {
            let pages: Vec<crate::html::Scan> =
                f.files.iter().filter(|file| file.path.ends_with(".html")).map(|file| crate::html::scan(&file.contents)).collect();
            let carousels: usize = pages.iter().map(|p| p.carousels).sum();
            if carousels == 0 {
                return unsure("the pages hold no carousel to look at");
            }
            let short: Vec<usize> = pages.iter().filter(|p| p.polite_live < p.carousels).map(|p| p.carousels - p.polite_live).collect();
            if short.is_empty() {
                Ok(format!("each of {carousels} carousel(s) has its slides in a polite live region, and none moves by itself"))
            } else {
                no(format!("{} carousel(s) have no polite live region for their slides", short.iter().sum::<usize>()))
            }
        }
        Some(p) => unsure(format!("the run can't yet say whether the {p} pattern needs a live region")),
    }
}

fn reflow(f: &Facts<'_>) -> Outcome {
    let sc = scenario(f, "light").or_else(unsure)?;
    let Some(key) = index_of(f, |s| matches!(s, Step::Width(n) if *n <= 320)) else {
        return unsure("the script has no `width 320` step, so reflow wasn't looked at");
    };
    let Some(m) = sc.measures.get(&key) else { return unsure("nothing was measured at the `width 320` step") };
    if m.scroll.sw <= m.scroll.cw + 1.0 {
        Ok(format!("at 320 CSS px the page is {} px wide in a {} px window: nothing scrolls sideways", m.scroll.sw, m.scroll.cw))
    } else {
        no(format!("at 320 CSS px the page is {} px wide in a {} px window, so it scrolls sideways", m.scroll.sw, m.scroll.cw))
    }
}

fn text_zoom(f: &Facts<'_>) -> Outcome {
    let sc = scenario(f, "light").or_else(unsure)?;
    let Some(key) = index_of(f, |s| matches!(s, Step::TextZoom(n) if *n >= 200)) else {
        return unsure("the script has no `text-zoom 200` step, so enlarged text wasn't looked at");
    };
    let Some(m) = sc.measures.get(&key) else { return unsure("nothing was measured at the `text-zoom 200` step") };
    if m.clipped.is_empty() {
        Ok("at 200 % text size nothing is clipped".to_owned())
    } else {
        no(format!("at 200 % text size {} element(s) clip their content: {}", m.clipped.len(), some(&m.clipped)))
    }
}

/// Whether a 24 px circle on `a`'s centre meets `b`'s box (or circle, when `b` is undersized too).
fn circle_meets(a: &Operable, b: &Operable) -> bool {
    let (ax, ay) = (a.rect.x + a.rect.w / 2.0, a.rect.y + a.rect.h / 2.0);
    if b.rect.w < 24.0 || b.rect.h < 24.0 {
        let (bx, by) = (b.rect.x + b.rect.w / 2.0, b.rect.y + b.rect.h / 2.0);
        return ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt() < 24.0;
    }
    let nx = ax.clamp(b.rect.x, b.rect.x + b.rect.w);
    let ny = ay.clamp(b.rect.y, b.rect.y + b.rect.h);
    ((ax - nx).powi(2) + (ay - ny).powi(2)).sqrt() < 12.0
}

fn target_size(f: &Facts<'_>) -> Outcome {
    let mut bad = Vec::new();
    let mut count = 0usize;
    for id in MODES {
        let sc = scenario(f, id).or_else(unsure)?;
        let Some(m) = sc.measures.get("load") else { return unsure("the page wasn't measured") };
        for op in &m.operables {
            count += 1;
            if op.inline || (op.rect.w >= 24.0 && op.rect.h >= 24.0) {
                continue;
            }
            if m.operables.iter().filter(|o| o.sel != op.sel).any(|o| circle_meets(op, o)) {
                bad.push(format!("the {} {:?} is {} x {} px and has another target within 24 px", op.tag, op.label, op.rect.w, op.rect.h));
            }
        }
    }
    bad.sort();
    bad.dedup();
    if !bad.is_empty() {
        return no(some(&bad));
    }
    Ok(if count == 0 {
        "nothing is operable".to_owned()
    } else {
        format!("each of {} target(s) is 24 x 24 px or more, is a link inside a sentence, or has no other target within 24 px", count / 2)
    })
}

fn focus_not_hidden(f: &Facts<'_>) -> Outcome {
    let walks = walks(f).or_else(unsure)?;
    let mut hidden = Vec::new();
    for (id, w) in &walks {
        for s in &w.stops {
            if s.covered_here || s.covered_at_top {
                hidden.push(format!(
                    "a {} is covered by something else when it has focus in {id} mode (scrolled to the top of the window: {})",
                    s.tag, s.covered_at_top
                ));
            }
        }
    }
    if !hidden.is_empty() {
        return no(some(&hidden));
    }
    Ok("a focused control is never covered, wherever the page is scrolled to, including under the sticky top bar".to_owned())
}

fn drag(f: &Facts<'_>) -> Outcome {
    let sc = scenario(f, "light").or_else(unsure)?;
    let drags = sc.measures.get("load").map_or(0, |m| m.drags);
    if drags == 0 {
        Ok("nothing on the page is dragged or slid, so no drag needs another way".to_owned())
    } else {
        unsure(format!("{drags} control(s) can be dragged and the script doesn't yet say how each is done by click and by keyboard"))
    }
}

fn forced_colours(f: &Facts<'_>) -> Outcome {
    let sc = scenario(f, "light").or_else(unsure)?;
    let Some(key) = index_of(f, |s| *s == Step::ForcedColours) else {
        return unsure("the script has no `forced colours` step, so forced colours weren't looked at");
    };
    let (Some(walk), Some(now), Some(before)) = (sc.tabs.get(&key), sc.measures.get(&key), sc.measures.get("load")) else {
        return unsure("nothing was measured at the `forced colours` step");
    };
    let mut bad = Vec::new();
    for s in &walk.stops {
        if s.indicator.kind == "none" {
            bad.push(format!("a {} shows no focus indicator under forced colours", s.tag));
        }
    }
    for op in &before.operables {
        if op.boundary.kind == "none" {
            continue;
        }
        match now.operables.iter().find(|o| o.sel == op.sel) {
            Some(o) if o.boundary.kind == "none" => bad.push(format!("the {} {:?} loses its edge under forced colours", op.tag, op.label)),
            Some(o) if o.boundary.ratio.is_some_and(|r| r < 3.0) => {
                bad.push(format!("the {} {:?} has its edge at {}:1 under forced colours", op.tag, op.label, o.boundary.ratio.unwrap_or_default()))
            }
            _ => {}
        }
    }
    if bad.is_empty() {
        Ok("under forced colours every focus stop shows an indicator and every control keeps its edge at 3:1".to_owned())
    } else {
        no(some(&bad))
    }
}

/// Whether two looks differ in something other than colour.
fn differs_beyond_colour(a: &Sig, b: &Sig) -> bool {
    a.text != b.text
        || a.text_decoration != b.text_decoration
        || a.font_weight != b.font_weight
        || a.border_style != b.border_style
        || a.border_width != b.border_width
        || a.outline_style != b.outline_style
        || a.outline_width != b.outline_width
        || a.box_shadow != b.box_shadow
        || a.w != b.w
        || a.h != b.h
}

fn colour_differs(a: &Sig, b: &Sig) -> bool {
    a.color != b.color || a.background_color != b.background_color || a.border_color != b.border_color || a.outline_color != b.outline_color
}

fn not_colour_alone(f: &Facts<'_>) -> Outcome {
    let sc = scenario(f, "light").or_else(unsure)?;
    let mut bad = Vec::new();
    let mut compared = 0usize;
    for state in &sc.states {
        let (Some(before), Some(after)) = (&state.before, &state.after) else { continue };
        compared += 1;
        if !colour_differs(before, after) {
            continue;
        }
        let ax_changed = ax_changed(sc, state);
        if !differs_beyond_colour(before, after) && !ax_changed {
            bad.push(format!("at step {} the control changes only in colour", state.step));
        }
    }
    if !bad.is_empty() {
        return no(some(&bad));
    }
    Ok(format!("{compared} state change(s) in the script each change something besides colour, or no colour at all"))
}

// ---------------------------------------------------------------------------------------------------
// Security and privacy.

fn all_scenarios<'a>(f: &'a Facts<'_>) -> Result<Vec<&'a Scenario>, String> {
    let run = f.run.ok_or_else(|| "no browser run".to_owned())?;
    let mut out = Vec::new();
    for sc in &run.scenarios {
        if let Some(e) = &sc.error {
            return Err(format!("the {} page stopped early: {e}", sc.id));
        }
        out.push(sc);
    }
    if out.is_empty() { Err("no page was run".to_owned()) } else { Ok(out) }
}

fn declared_hosts(f: &Facts<'_>) -> BTreeSet<String> {
    f.entry.origins.iter().map(|o| o.host.clone()).collect()
}

fn hostname(hostport: &str) -> &str {
    hostport.rsplit_once(':').map_or(hostport, |(h, _)| h)
}

fn origins_declared(f: &Facts<'_>) -> Outcome {
    let scenarios = all_scenarios(f).or_else(unsure)?;
    let declared = declared_hosts(f);
    let mut undeclared = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for sc in scenarios {
        for h in sc.other_hosts() {
            seen.insert(h.clone());
            if !declared.contains(hostname(&h)) && !declared.contains(&h) {
                undeclared.insert(h);
            }
        }
    }
    if !undeclared.is_empty() {
        return no(format!("the browser contacted {} that the entry doesn't list", undeclared.into_iter().collect::<Vec<_>>().join(", ")));
    }
    Ok(if seen.is_empty() {
        "in every page and state the browser contacted only the page's own origin".to_owned()
    } else {
        format!("every other origin contacted ({}) is listed in the entry", seen.into_iter().collect::<Vec<_>>().join(", "))
    })
}

fn quiet_until_acted(f: &Facts<'_>) -> Outcome {
    // The pages the reader never acts on: the dark page (no steps) and the pages read with scripts off.
    let mut checked = 0usize;
    for id in ["dark", "noscript", "shield"] {
        let Some(sc) = f.run.and_then(|r| r.scenario(id)) else { continue };
        if let Some(e) = &sc.error {
            return unsure(format!("the {id} page stopped early: {e}"));
        }
        checked += 1;
        let other = sc.other_hosts();
        if !other.is_empty() {
            return no(format!("before the reader acts, the {id} page contacts {}", other.join(", ")));
        }
        match &sc.cookies {
            Some(c) if c.iter().any(|c| !c.domain.is_empty() && hostname(&sc.own) != c.domain.trim_start_matches('.')) => {
                return no(format!("the {id} page sets a cookie for another domain"));
            }
            None => return unsure("the browser's cookies weren't readable"),
            _ => {}
        }
        if sc.frames.iter().any(|u| host_of(u).is_some_and(|h| h != sc.own)) {
            return unsure("a frame from another origin is present, whose storage the run can't read");
        }
    }
    if checked == 0 {
        return unsure("no page the reader doesn't act on was run");
    }
    Ok("until the reader acts, the browser contacts only the page's own origin, and no cookie is set for another domain".to_owned())
}

fn names_destination(f: &Facts<'_>) -> Outcome {
    if f.entry.origins.is_empty() {
        return Ok("the entry sends the reader nowhere else, so no text has to say where it goes".to_owned());
    }
    let Some(provider) = f.entry.provider.as_deref().filter(|p| !p.trim().is_empty()) else {
        return unsure("the entry lists other origins and names no provider, so there is nothing to look for in the text");
    };
    let sc = scenario(f, "light").or_else(unsure)?;
    // The controls the script acts on, up to and including the step that first contacts another origin.
    let contacted = |upto: usize| sc.requests.iter().take(upto).any(|u| host_of(u).is_some_and(|h| h != sc.own));
    let last = (0..sc.req_at.len()).find(|i| contacted(sc.req_at.get(*i).copied().unwrap_or(0))).unwrap_or(sc.req_at.len());
    let acted: Vec<&crate::observe::State> = sc.states.iter().filter(|s| s.step <= last && s.sel.is_some()).collect();
    if acted.is_empty() {
        return unsure("the script acts on no control before another origin is contacted, so there is no text the reader acts on to read");
    }
    let wanted = provider.to_lowercase();
    let mut unnamed = Vec::new();
    for state in &acted {
        let sel = state.sel.as_deref().unwrap_or_default();
        let name_of = |key: &str| sc.ax.get(key).and_then(|rows| rows.iter().find(|r| r.sel == sel)).and_then(|r| r.name.clone());
        let texts = [state.before.as_ref().map(|b| b.text.clone()), name_of("load"), name_of(&state.step.to_string())];
        if !texts.iter().flatten().any(|t| t.to_lowercase().contains(&wanted)) {
            unnamed.push(format!("the control pressed at step {} doesn't say {provider:?} in its text or its name", state.step));
        }
    }
    if !unnamed.is_empty() {
        return no(some(&unnamed));
    }
    Ok(format!("each control the reader acts on before another origin is contacted ({}) names {provider:?} in its text or its name", acted.len()))
}

fn csp_clean(f: &Facts<'_>) -> Outcome {
    // The page served with n3xu5's page CSP unchanged, and every step of the script run on it. A step that
    // fails there (a switch that is blocked and stays hidden) is a finding of the accessibility ladder's
    // scenario, which has no policy; here only what the browser reports about the policy counts.
    let sc = scenario(f, "csp").or_else(unsure)?;
    let found = sc.violation_sentences();
    if !found.is_empty() {
        return no(format!("under n3xu5's page CSP the browser reports: {}", some(&found)));
    }
    Ok("served with n3xu5's page CSP unchanged, the page and every state the script reaches caused no violation".to_owned())
}

fn same_origin(f: &Facts<'_>) -> Outcome {
    let scenarios = all_scenarios(f).or_else(unsure)?;
    for sc in scenarios {
        let other = sc.other_hosts();
        if !other.is_empty() {
            return no(format!("the {} page contacts {}", sc.id, other.join(", ")));
        }
    }
    Ok("in every page and state the browser contacts only the page's own origin".to_owned())
}

/// The keys and values stored on the device in every page and state, and the cookies.
fn stored(scenarios: &[&Scenario]) -> (BTreeSet<(String, String)>, Vec<String>, bool) {
    let mut keys = BTreeSet::new();
    let mut cookies = Vec::new();
    let mut unreadable = false;
    for sc in scenarios {
        for st in sc.storage.values() {
            for list in [&st.local, &st.session] {
                match list {
                    Some(l) => keys.extend(l.iter().cloned()),
                    None => unreadable = true,
                }
            }
        }
        match &sc.cookies {
            Some(c) => cookies.extend(c.iter().map(|c| c.name.clone())),
            None => unreadable = true,
        }
    }
    cookies.sort();
    cookies.dedup();
    (keys, cookies, unreadable)
}

/// The keys the pages stored, for the record.
pub fn storage_keys(run: &Run) -> Vec<String> {
    let scenarios: Vec<&Scenario> = run.scenarios.iter().collect();
    let (keys, cookies, _) = stored(&scenarios);
    let mut out: Vec<String> = keys.into_iter().map(|(k, _)| k).collect();
    out.extend(cookies.into_iter().map(|c| format!("cookie:{c}")));
    out.sort();
    out.dedup();
    out
}

fn storage_listed(f: &Facts<'_>) -> Outcome {
    let scenarios = all_scenarios(f).or_else(unsure)?;
    let (keys, cookies, unreadable) = stored(&scenarios);
    if !cookies.is_empty() {
        return no(format!("a cookie is set ({}); an entry stores only what its record lists, in storage the reader can clear", cookies.join(", ")));
    }
    let mut unlisted = Vec::new();
    for (key, value) in &keys {
        match f.entry.stores.iter().find(|s| s.key == *key) {
            None => unlisted.push(format!("{key} isn't in the entry's list")),
            Some(s) if !s.values.contains(value) => unlisted.push(format!("{key} holds {value:?}, which isn't one of its listed values")),
            _ => {}
        }
    }
    if !unlisted.is_empty() {
        return no(some(&unlisted));
    }
    if unreadable {
        return unsure("the browser's storage wasn't readable in one page");
    }
    Ok(if keys.is_empty() {
        "nothing is stored on the reader's device in any state".to_owned()
    } else {
        format!("only {} listed key(s) with listed values are stored (a preference, nothing that tells one reader from another)", keys.len())
    })
}

fn works_without_script(f: &Facts<'_>) -> Outcome {
    let on = scenario(f, "light").or_else(unsure)?;
    let off = scenario(f, "shield").or_else(unsure)?;
    scenario(f, "inert").or_else(unsure)?;
    let violations = off.violation_sentences();
    if !violations.is_empty() {
        return no(format!("under script-src 'none' the browser blocks something: {}", some(&violations)));
    }
    let Some(dep) = f.run.and_then(dependence) else { return unsure("the steps weren't run with scripts off") };
    if !dep.unobserved.is_empty() {
        return unsure(format!("the script never acts on {}, so whether it needs a script isn't observed", some(&dep.unobserved)));
    }
    let (Some(on_m), Some(off_m)) = (on.measures.get("load"), off.measures.get("load")) else { return unsure("the pages weren't measured") };
    let mut broken = Vec::new();
    for op in &on_m.operables {
        match off_m.operables.iter().find(|o| o.sel == op.sel) {
            None => broken.push(format!("the {} {:?} is gone without script, not working", op.tag, op.label)),
            Some(_) if dep.dependent.contains(&op.sel) => {
                broken.push(format!("the {} {:?} is there without script but what it does needs a script", op.tag, op.label))
            }
            _ => {}
        }
    }
    broken.extend(off.steps.iter().filter(|s| !s.ok).map(|s| format!("step `{}` failed without script: {}", s.text, s.note)));
    if !broken.is_empty() {
        return no(some(&broken));
    }
    Ok("served with script-src 'none', every operable control is there, nothing the script does needs a script, and the steps after `scripts off` held".to_owned())
}

fn stores_nothing(f: &Facts<'_>) -> Outcome {
    let off = scenario(f, "shield").or_else(unsure)?;
    let (keys, cookies, unreadable) = stored(&[off]);
    if !keys.is_empty() || !cookies.is_empty() {
        return no("with script-src 'none' the page still stores something on the device");
    }
    if unreadable {
        return unsure("the browser's storage wasn't readable");
    }
    Ok("with script-src 'none' nothing is stored on the reader's device".to_owned())
}

// ---------------------------------------------------------------------------------------------------
// The ladder, the code, the letters.

/// Where a ladder stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reached {
    pub digit: u8,
    /// The first check, in ladder order, that didn't pass.
    pub stopped_by: Option<String>,
}

/// The digit of one ladder: the highest level whose checks all pass, with all the levels below.
pub fn digit(checks: &[Check], axis: Axis) -> Reached {
    let mut reached = 0;
    for level in 1..=axis.top() {
        let here: Vec<&Check> = checks.iter().filter(|c| c.axis == axis && c.level == level).collect();
        if let Some(stop) = here.iter().find(|c| c.verdict != Verdict::Pass) {
            return Reached { digit: reached, stopped_by: Some(stop.id.clone()) };
        }
        reached = level;
    }
    Reached { digit: reached, stopped_by: None }
}

/// What a run saw, for the letters.
pub struct Letters<'a> {
    pub entry: &'a Entry,
    pub run: Option<&'a Run>,
    pub files: &'a [OutFile],
    pub manual: bool,
}

/// The letters, in order (`J`, `T`, `D`, `M`): facts, not grades. `J` and `D` are also shown when a frame the run
/// can't look inside could run script or store data out of its sight: a letter is left off only when the run has
/// seen that it doesn't apply.
pub fn letters(l: &Letters<'_>) -> String {
    let mut out = String::new();
    let unseen = l.run.is_some_and(|r| r.scenarios.iter().any(|s| !s.unseen_frames().is_empty()));
    let scripts = l.files.iter().filter(|f| f.path.ends_with(".html")).any(|f| !html::scan(&f.contents).scripts.is_empty());
    let needs_script = unseen || scripts || l.run.and_then(dependence).is_some_and(|d| !d.dependent.is_empty());
    if needs_script {
        out.push('J');
    }
    let contacts = !l.entry.origins.is_empty() || l.run.is_some_and(|r| r.scenarios.iter().any(|s| !s.other_hosts().is_empty()));
    if contacts {
        out.push('T');
    }
    let stores = unseen || !l.entry.stores.is_empty() || l.run.is_some_and(|r| !storage_keys(r).is_empty());
    if stores {
        out.push('D');
    }
    if l.manual {
        out.push('M');
    }
    out
}

/// The code: `AS<a><s>` and, when there are letters, `-<letters>`.
pub fn code(a: u8, s: u8, letters: &str) -> String {
    if letters.is_empty() { format!("AS{a}{s}") } else { format!("AS{a}{s}-{letters}") }
}
