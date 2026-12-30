//! The rating run: an entry's fixture is exported, served on `127.0.0.1` (once with n3xu5's page CSP and
//! once with `script-src 'none'`), driven in Chromium, and judged by the checks of `crate::checks`. It
//! contacts nothing else. `recheck` is what `cargo xtask ci` does with no browser.

use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};
use webcraft_export::Styles;
use webcraft_export::targets::{Target, export_styled};
use webcraft_model::{Alt, Element, Href, Tag};

use crate::catalogue::{self, Kind, Loaded};
use crate::checks::{self, Axis, Check, Facts, HOSTILE, Letters, TargetExport, Verdict};
use crate::driver::{ScenarioSpec, Tools};
use crate::fixture::{self, BLANK_MP4, Fixture, POSTER_PNG, SILENCE_MP3, TRACK_VTT, TRANSCRIPT_TXT};
use crate::observe::Run;
use crate::record::{self, Inputs};
use crate::script::Steps;
use crate::serve::{PAGE_CSP, Server, no_script_csp};

/// The result of rating one entry.
#[derive(Debug)]
pub struct Rated {
    pub code: String,
    pub checks: Vec<Check>,
    pub record: Value,
}

fn sha(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// `el` with every field a designer fills in replaced by [`HOSTILE`].
fn hostile(el: &Element) -> Element {
    let mut out = el.clone();
    out.name = HOSTILE.to_owned();
    if out.text.is_some() {
        out.text = Some(HOSTILE.to_owned());
    }
    match &mut out.tag {
        Tag::A { href: Href::Url(u) } => *u = format!("https://example.com/?q={HOSTILE}"),
        Tag::Img { src, alt } => {
            *src = format!("photo.svg?{HOSTILE}");
            if let Alt::Text(t) = alt {
                *t = HOSTILE.to_owned();
            }
        }
        Tag::ModeSwitch { to_dark, to_light } => {
            *to_dark = HOSTILE.to_owned();
            *to_light = HOSTILE.to_owned();
        }
        // A video's id and poster are the model's own to judge (an id is 11 safe characters, a poster a path of the site's
        // folder), so the twin has nothing hostile to put there; its title is the designer's words.
        Tag::Video { title, .. } => *title = HOSTILE.to_owned(),
        _ => {}
    }
    out.children = el.children.iter().map(hostile).collect();
    out
}

/// What no browser is needed for: the fixture, the fragment's hostile twin exported in every target, and what `serve` would answer someone who
/// sent the same text in its fields.
pub struct Prepared {
    pub fixture: Fixture,
    pub exports: Vec<TargetExport>,
}

pub fn prepare(loaded: &Loaded) -> Result<Prepared, String> {
    let fixture = fixture::build(&loaded.fragment).map_err(|e| e.to_string())?;
    let twin: Vec<Element> = loaded.fragment.iter().map(hostile).collect();
    let site = fixture::site_of(&twin).map_err(|e| e.to_string())?;
    let mut exports: Vec<TargetExport> = Target::ALL
        .iter()
        .map(|t| TargetExport {
            target: t.id().to_owned(),
            files: export_styled(&site, *t, Styles::Plain).map(|(files, _)| files).map_err(|e| format!("{e:?}")),
        })
        .collect();
    let answer = crate::data::sent_back(&loaded.fragment, HOSTILE).map_err(|e| e.to_string())?;
    exports.extend(answer.map(|html| TargetExport {
        target: checks::ANSWER.to_owned(),
        files: Ok(vec![webcraft_export::OutFile { path: "index.html".to_owned(), contents: html }]),
    }));
    Ok(Prepared { fixture, exports })
}

fn entry_text(loaded: &Loaded) -> Result<(String, String), String> {
    let read = |name: &str| std::fs::read_to_string(loaded.dir.join(name)).map_err(|e| format!("{}: {e}", loaded.dir.join(name).display()));
    Ok((read("entry.json")?, read("script.json")?))
}

/// What the run serves for a fixture: its files, the poster, and for its audio and video a file of each kind they name: silence for
/// an MP3, a blank frame for an MP4, a cue for a WebVTT track and a line for a transcript file.
pub fn files_of(f: &Fixture) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = f.files.iter().map(|o| (o.path.clone(), o.contents.clone().into_bytes())).collect();
    files.push(("poster.png".to_owned(), POSTER_PNG.to_vec()));
    // A player with no file shows an error and leaves the Tab order; the files of a fixture are text, and media isn't.
    let mut named = Vec::new();
    for page in &f.site.pages {
        media_files(&page.body, &mut named);
    }
    for path in named {
        let lower = path.to_ascii_lowercase();
        let bytes: &[u8] = if lower.ends_with(".mp3") {
            SILENCE_MP3
        } else if lower.ends_with(".mp4") {
            BLANK_MP4
        } else if lower.ends_with(".vtt") {
            TRACK_VTT.as_bytes()
        } else if lower.ends_with(".txt") {
            TRANSCRIPT_TXT.as_bytes()
        } else {
            continue;
        };
        if !files.iter().any(|(p, _)| *p == path) {
            files.push((path, bytes.to_vec()));
        }
    }
    files
}

/// The files every audio and video among `elements` names: what it plays, its tracks and a transcript file.
fn media_files(elements: &[Element], out: &mut Vec<String>) {
    for el in elements {
        if let Tag::Media { sources, tracks, transcript, .. } = &el.tag {
            out.extend(sources.iter().cloned());
            out.extend(tracks.iter().map(|t| t.src.clone()));
            if let Some(Href::Url(file)) = transcript {
                out.push(file.clone());
            }
        }
        media_files(&el.children, out);
    }
}

/// Serves `files` three ways (no policy, n3xu5's page CSP, and that policy with `script-src 'none'`), drives
/// the page in the browser through `steps` and returns what it saw. The scenarios:
///
/// - `light` (steps before `scripts off`) and `dark` (no steps) with no policy: how the accessibility ladder reads the page;
/// - `csp`: the same steps under n3xu5's page CSP, for the security ladder;
/// - `noscript`: the page with the browser's scripts off, and the steps after `scripts off` (only when the script has them);
/// - `shield`: the page under `script-src 'none'`, and the same steps.
pub fn drive(tools: &Tools, files: &[(String, Vec<u8>)], steps: &Steps, network: bool) -> Result<Run, String> {
    drive_setting(tools, files, &[], steps, network)
}

/// [`drive`], with `cookies` set with each page.
fn drive_setting(tools: &Tools, files: &[(String, Vec<u8>)], cookies: &[String], steps: &Steps, network: bool) -> Result<Run, String> {
    // Three servers, one fixture: with no policy (how the accessibility ladder reads the page, so that what
    // a policy blocks counts on the security ladder and not twice), with n3xu5's page CSP, and with the
    // same policy and script-src 'none'.
    let plain_server = Server::start_setting(files, None, cookies).map_err(|e| format!("the page server: {e}"))?;
    let page_server = Server::start_setting(files, Some(PAGE_CSP), cookies).map_err(|e| format!("the page-CSP server: {e}"))?;
    let shield_csp = no_script_csp();
    let shield_server = Server::start_setting(files, Some(&shield_csp), cookies).map_err(|e| format!("the no-script server: {e}"))?;
    let page = |s: &Server| s.url(fixture::PAGE);
    let tail = steps.without_scripts();
    let mut scenarios = vec![
        ScenarioSpec {
            id: "light".into(),
            url: page(&plain_server),
            scheme: "light",
            javascript: true,
            steps: steps.with_scripts().to_vec(),
            keep_going: false,
        },
        ScenarioSpec { id: "dark".into(), url: page(&plain_server), scheme: "dark", javascript: true, steps: Vec::new(), keep_going: false },
        ScenarioSpec {
            id: "csp".into(),
            url: page(&page_server),
            scheme: "light",
            javascript: true,
            steps: steps.with_scripts().to_vec(),
            keep_going: false,
        },
        // The same steps with the browser's scripts off, every one run, to see what each does without script.
        ScenarioSpec {
            id: "inert".into(),
            url: page(&plain_server),
            scheme: "light",
            javascript: false,
            steps: steps.with_scripts().to_vec(),
            keep_going: true,
        },
    ];
    if let Some(tail) = tail {
        scenarios.push(ScenarioSpec {
            id: "noscript".into(),
            url: page(&plain_server),
            scheme: "light",
            javascript: false,
            steps: tail.to_vec(),
            keep_going: false,
        });
    }
    scenarios.push(ScenarioSpec {
        id: "shield".into(),
        url: page(&shield_server),
        scheme: "light",
        javascript: true,
        steps: tail.map(<[_]>::to_vec).unwrap_or_default(),
        keep_going: false,
    });
    tools.run(&scenarios, network)
}

/// Rates one entry in the browser. `commit` and `date` go in the record. `third_party` says that the run may contact
/// the entry's provider (`cargo xtask rate --third-party`): it is allowed for a third-party entry and for nothing else,
/// and a third-party entry is rated no other way, so the only run that can reach another origin is the one that asked to.
pub fn rate_entry(tools: &Tools, loaded: &Loaded, commit: &str, date: &str, third_party: bool) -> Result<Rated, String> {
    match (loaded.entry.kind, third_party) {
        (Kind::ThirdParty, false) => {
            return Err("it is a third-party feature, which is rated only by `cargo xtask rate --third-party`".to_owned());
        }
        (Kind::Element | Kind::Widget, true) => return Err("`--third-party` rates third-party features only".to_owned()),
        _ => {}
    }
    let prepared = prepare(loaded)?;
    let files = files_of(&prepared.fixture);
    // To look at what is rated: WEBCRAFT_RATE_DUMP=folder writes the fixture's files to folder/<id>/.
    if let Some(dump) = std::env::var_os("WEBCRAFT_RATE_DUMP") {
        let dir = Path::new(&dump).join(&loaded.entry.id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for (path, bytes) in &files {
            std::fs::write(dir.join(path), bytes).map_err(|e| format!("{path}: {e}"))?;
        }
    }
    let run = drive_setting(tools, &files, &crate::data::cookies(&prepared.fixture.site), &loaded.steps, third_party)?;
    let facts = Facts {
        entry: &loaded.entry,
        steps: &loaded.steps,
        site: &prepared.fixture.site,
        files: &prepared.fixture.files,
        exports: &prepared.exports,
        run: Some(&run),
    };
    let all = checks::all_checks(&facts);
    let a = checks::digit(&all, Axis::A);
    let s = checks::digit(&all, Axis::S);
    let letters = checks::letters(&Letters { entry: &loaded.entry, run: Some(&run), files: &prepared.fixture.files, manual: false });
    let code = checks::code(a.digit, s.digit, &letters);
    let (entry_json, script_json) = entry_text(loaded)?;
    let mut origins: Vec<String> = run.scenarios.iter().flat_map(|sc| sc.other_hosts()).collect();
    origins.sort();
    origins.dedup();
    let storage = checks::storage_keys(&run);
    let record = record::build(&Inputs {
        checks: &all,
        a: &a,
        s: &s,
        letters: &letters,
        code: &code,
        date,
        commit,
        browser: &run.browser,
        hash: &prepared.fixture.hash,
        entry_hash: &sha(&entry_json),
        script_hash: &sha(&script_json),
        origins: &origins,
        storage: &storage,
    });
    Ok(Rated { code, checks: all, record })
}

/// What `cargo xtask ci` asks of an entry with no browser: its record exists, it was made from this
/// fixture, entry and script, and the checks that need no browser still say what the record says they did.
/// Returns the sentences of what is wrong; none means it holds.
pub fn recheck(dir: &Path) -> Vec<String> {
    let loaded = match catalogue::load(dir) {
        Ok(l) => l,
        Err(e) => return vec![e.to_string()],
    };
    let id = &loaded.entry.id;
    let stale = |why: &str| vec![format!("{id}: {why}; re-rate this entry: `cargo xtask rate {id}`")];
    let Ok(text) = std::fs::read_to_string(dir.join("rating.json")) else { return stale("it has no rating.json") };
    let Ok(record) = serde_json::from_str::<Value>(&text) else { return stale("rating.json isn't JSON") };
    let prepared = match prepare(&loaded) {
        Ok(p) => p,
        Err(e) => return vec![format!("{id}: {e}")],
    };
    let Ok((entry_json, script_json)) = entry_text(&loaded) else { return stale("its files can't be read") };
    let field = |k: &str| record.get(k).and_then(Value::as_str).unwrap_or_default();
    if field("hash") != prepared.fixture.hash {
        return stale("the files its fixture exports to are not the files it was rated on");
    }
    if field("entryHash") != sha(&entry_json) || field("scriptHash") != sha(&script_json) {
        return stale("its entry.json or script.json changed after it was rated");
    }
    let facts = Facts {
        entry: &loaded.entry,
        steps: &loaded.steps,
        site: &prepared.fixture.site,
        files: &prepared.fixture.files,
        exports: &prepared.exports,
        run: None,
    };
    let mut wrong = Vec::new();
    let recorded = record.get("checks").and_then(Value::as_array).cloned().unwrap_or_default();
    for now in checks::static_checks(&facts) {
        let then = recorded.iter().find(|c| c.get("id").and_then(Value::as_str) == Some(now.id.as_str()));
        let (result, sentence) =
            (then.and_then(|c| c.get("result")).and_then(Value::as_str), then.and_then(|c| c.get("sentence")).and_then(Value::as_str));
        let want = match now.verdict {
            Verdict::Pass => "pass",
            Verdict::Fail => "fail",
            Verdict::Undecided => "undecided",
        };
        if result != Some(want) || sentence != Some(now.sentence.as_str()) {
            wrong.push(format!("{id}: the check {} now says {want} ({}) but the record says {}", now.id, now.sentence, result.unwrap_or("nothing")));
        }
    }
    if wrong.is_empty() {
        return wrong;
    }
    let mut out = wrong;
    out.push(format!("{id}: re-rate this entry: `cargo xtask rate {id}`"));
    out
}
