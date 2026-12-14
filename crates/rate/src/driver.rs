//! The fixed driver: one piece of JavaScript (`driver.js.txt`), run by `node` with `puppeteer-core` against
//! `/usr/bin/chromium`, as `crates/export/tests/tailwind.rs` runs its browser. It reads a list of scenarios
//! (a page address, the reader's settings, the steps of a script) and writes what it saw as JSON, which
//! [`crate::observe`] reads. It never reads an entry's code, because an entry has none: the steps are data
//! (`crate::script`), and an unknown step was refused before it got here.
//!
//! `puppeteer-core` is pinned by `tools/package.json` and `tools/package-lock.json` and installed once per pinned set, see
//! [`install`].
//!
//! The browser uses an empty profile of its own, made for the run and removed after it, and is told not to
//! make requests of its own (background networking, component updates, sync). The pages it is sent to are
//! on `127.0.0.1`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::observe::Run;
use crate::script::Step;

/// The driver's JavaScript. Fixed text: nothing is added to it.
pub const DRIVER: &str = include_str!("driver.js.txt");

/// The browser the run uses, as `tailwind.rs` does.
pub const CHROMIUM: &str = "/usr/bin/chromium";

/// Makes the names of a session's files differ from one run to the next in a process.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// The longest a session may take before it is stopped.
const LIMIT: Duration = Duration::from_secs(600);

/// What a run needs: `node`, `puppeteer-core` in a folder of its own, and Chromium.
#[derive(Clone, Debug)]
pub struct Tools {
    dir: PathBuf,
}

/// One page to load, and what to do to it.
#[derive(Clone, Debug)]
pub struct ScenarioSpec {
    pub id: String,
    pub url: String,
    /// `light` or `dark`: the reader's colour setting.
    pub scheme: &'static str,
    /// Whether the browser runs the page's scripts.
    pub javascript: bool,
    pub steps: Vec<Step>,
    /// Run every step even after one fails, and note what each press or click did: for a page read with
    /// scripts off, to set beside the same steps with scripts on.
    pub keep_going: bool,
}

/// The Node packages a run uses, pinned by version and by lockfile, so every run on every machine loads the same
/// code. Changing either file gives the install a new folder (see [`install_name`]), so an older run that is still
/// using the old folder is never written over.
pub const PACKAGE_JSON: &str = include_str!("tools/package.json");
pub const PACKAGE_LOCK: &str = include_str!("tools/package-lock.json");

/// The file written last into a finished install. A folder without it was never finished and is never used.
const READY: &str = ".ready";

/// The folder installs go in: `WEBCRAFT_RATE_TOOLS`, or `target/webcraft-rate-tools`. Each pinned set of packages
/// gets a folder of its own inside it ([`install_name`]).
pub fn tools_dir() -> PathBuf {
    match std::env::var_os("WEBCRAFT_RATE_TOOLS") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/webcraft-rate-tools"),
    }
}

/// The name of the folder the pinned packages are installed in: the first twelve hex digits of the SHA-256 of the
/// two package files.
pub fn install_name() -> String {
    let digest = Sha256::new().chain_update(PACKAGE_JSON).chain_update([0u8]).chain_update(PACKAGE_LOCK).finalize();
    format!("puppeteer-{}", hex(&digest[..6]))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn works(program: &str) -> bool {
    Command::new(program).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Makes the names of staging folders differ between threads of one process.
static STAGE: AtomicU64 = AtomicU64::new(0);

/// Installs the pinned packages into a folder of their own inside `base`, once, and returns that folder.
///
/// Many tests, and more than one `cargo test` process, ask for the tools at the same moment, so this guard stays:
/// before it, each one ran `npm install` into one shared folder, and a test could start the driver while another's
/// install was half done (issue #35: "does not provide an export named 'Extension'", or a missing module). Now one
/// caller at a time installs, holding a lock file across processes; it installs from the lockfile into a staging
/// folder, checks that `puppeteer-core` loads there, marks it finished and only then renames it into place. A
/// folder that exists under the final name is therefore complete, and nobody writes into it again.
///
/// `npm` runs offline, from its own cache: a rating run contacts nothing but `127.0.0.1`. When the cache lacks a
/// package, the error says what to run once, with the network, to fill it.
pub fn install(base: &Path) -> Result<PathBuf, String> {
    let name = install_name();
    let dir = base.join(&name);
    if dir.join(READY).is_file() {
        return Ok(dir);
    }
    std::fs::create_dir_all(base).map_err(|e| format!("{}: {e}", base.display()))?;
    let lock_path = base.join(format!(".{name}.lock"));
    let lock =
        std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?;
    lock.lock().map_err(|e| format!("{}: {e}", lock_path.display()))?;
    // Another caller may have finished while this one waited for the lock.
    if dir.join(READY).is_file() {
        return Ok(dir);
    }
    if !works("npm") {
        return Err("`npm` is missing; install npm".to_owned());
    }
    // A folder under the final name without the mark can only be left from before this guard; clear it.
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let stage = base.join(format!(".{name}.{}-{}", std::process::id(), STAGE.fetch_add(1, Ordering::Relaxed)));
    let result = stage_install(&stage).and_then(|()| std::fs::rename(&stage, &dir).map_err(|e| format!("{}: {e}", dir.display())));
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&stage);
    }
    result.map(|()| dir)
}

fn write_package_files(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (file, text) in [("package.json", PACKAGE_JSON), ("package-lock.json", PACKAGE_LOCK)] {
        std::fs::write(dir.join(file), text).map_err(|e| format!("{}: {e}", dir.join(file).display()))?;
    }
    Ok(())
}

fn stage_install(stage: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(stage);
    write_package_files(stage)?;
    let npm = Command::new("npm")
        .args(["ci", "--offline", "--no-audit", "--no-fund", "--ignore-scripts"])
        .current_dir(stage)
        .env("PUPPETEER_SKIP_DOWNLOAD", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("npm: {e}"))?;
    if !npm.success() {
        // Leave the two files where someone can fill the cache from them.
        let fill = stage.parent().unwrap_or(stage).join("fill-npm-cache");
        let _ = write_package_files(&fill);
        return Err(format!(
            "npm's cache doesn't have the pinned puppeteer-core and its dependencies; run `npm ci --prefix {}` once with the network on; it fills the cache",
            fill.display()
        ));
    }
    // What the driver does first: load puppeteer-core as an ES module. A broken install stops here, in words.
    let check = Command::new("node")
        .args([
            "--input-type=module",
            "-e",
            "const m = await import('puppeteer-core'); if (typeof m.default?.launch !== 'function') process.exit(3);",
        ])
        .current_dir(stage)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("node: {e}"))?;
    if !check.status.success() {
        let why = String::from_utf8_lossy(&check.stderr);
        let line = why.lines().find(|l| l.contains("Error")).unwrap_or("it exited with an error");
        return Err(format!("puppeteer-core was installed but doesn't load: {line}"));
    }
    std::fs::write(stage.join(READY), install_name()).map_err(|e| format!("{}: {e}", stage.join(READY).display()))
}

/// Writes `text` to `path` so that a reader sees either no file or all of it: a temporary file, then a rename.
fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    let temp = path.with_extension(format!("{}-{}.tmp", std::process::id(), STAGE.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&temp, text).map_err(|e| format!("{}: {e}", temp.display()))?;
    std::fs::rename(&temp, path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("{}: {e}", path.display())
    })
}

impl Tools {
    /// Finds what a run needs, or says what is missing, installing the pinned `puppeteer-core` once ([`install`]).
    pub fn find() -> Result<Tools, String> {
        if !Path::new(CHROMIUM).is_file() {
            return Err(format!("{CHROMIUM} is missing; install Chromium"));
        }
        if !works("node") {
            return Err("`node` is missing; install Node.js".to_owned());
        }
        Ok(Tools { dir: install(&tools_dir())? })
    }

    /// The folder the packages are installed in.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Runs `scenarios` in one browser and returns what it saw. With `network` off the browser can resolve nothing but
    /// `127.0.0.1` (every other name fails to resolve), so a rating run can't contact anyone by accident; only
    /// `cargo xtask rate --third-party` turns it on, for an entry that is a third-party feature.
    ///
    /// Two variables, for the one who runs it by hand: `WEBCRAFT_RATE_SAVE_RAW=file` keeps what the driver wrote, and
    /// `WEBCRAFT_RATE_FROM_RAW=file` reads such a file instead of starting a browser, so an entry can be judged again,
    /// offline, from what a run saw.
    pub fn run(&self, scenarios: &[ScenarioSpec], network: bool) -> Result<Run, String> {
        if let Some(raw) = std::env::var_os("WEBCRAFT_RATE_FROM_RAW") {
            let text = std::fs::read_to_string(&raw).map_err(|e| format!("{}: {e}", Path::new(&raw).display()))?;
            return serde_json::from_str(&text).map_err(|e| format!("{}: not what the driver writes: {e}", Path::new(&raw).display()));
        }
        let stamp = format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let (spec_path, out_path) = (self.dir.join(format!("spec-{stamp}.json")), self.dir.join(format!("out-{stamp}.json")));
        // Named by its text, and written whole, so a run never reads a driver another run is writing.
        let driver_path = self.dir.join(format!("driver-{}.mjs", hex(&Sha256::digest(DRIVER)[..6])));
        if !driver_path.is_file() {
            write_whole(&driver_path, DRIVER)?;
        }
        let spec = json!({ "chromium": CHROMIUM, "network": network, "scenarios": scenarios.iter().map(scenario_json).collect::<Vec<_>>() });
        std::fs::write(&spec_path, spec.to_string()).map_err(|e| format!("{}: {e}", spec_path.display()))?;
        let result = self.spawn(&driver_path, &spec_path, &out_path);
        let text = result.and_then(|()| std::fs::read_to_string(&out_path).map_err(|e| format!("the driver wrote no result: {e}")));
        let _ = std::fs::remove_file(&spec_path);
        let _ = std::fs::remove_file(&out_path);
        let text = text?;
        if let Some(keep) = std::env::var_os("WEBCRAFT_RATE_SAVE_RAW") {
            std::fs::write(&keep, &text).map_err(|e| format!("{}: {e}", Path::new(&keep).display()))?;
        }
        serde_json::from_str(&text).map_err(|e| format!("the driver's result isn't what was expected: {e}"))
    }

    fn spawn(&self, driver: &Path, spec: &Path, out: &Path) -> Result<(), String> {
        let mut child = Command::new("node")
            .arg(driver)
            .arg(spec)
            .arg(out)
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("node: {e}"))?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => return Err(format!("the driver stopped with {status}")),
                Ok(None) if started.elapsed() > LIMIT => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("the driver ran over ten minutes and was stopped".to_owned());
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(e) => return Err(format!("node: {e}")),
            }
        }
    }
}

fn step_json(step: &Step) -> Option<Value> {
    let text = step.text();
    let (op, a, b, n): (&str, Option<&str>, Option<&str>, Option<u32>) = match step {
        Step::Press(k) => ("press", Some(k), None, None),
        Step::Click(t) => ("click", Some(t), None, None),
        Step::ExpectFocus(x) => ("expect-focus", Some(x), None, None),
        Step::ExpectRole(x) => ("expect-role", Some(x), None, None),
        Step::ExpectName(x) => ("expect-name", Some(x), None, None),
        Step::ExpectState(x, y) => ("expect-state", Some(x), Some(y), None),
        Step::ExpectOrigin(x) => ("expect-origin", Some(x), None, None),
        Step::ExpectNoOrigin => ("expect-no-origin", None, None, None),
        Step::ReducedMotion => ("reduced-motion", None, None, None),
        Step::ForcedColours => ("forced-colours", None, None, None),
        Step::Width(n) => ("width", None, None, Some(*n)),
        Step::TextZoom(n) => ("text-zoom", None, None, Some(*n)),
        // The run splits a script here; the driver never sees this step.
        Step::ScriptsOff => return None,
    };
    Some(json!({ "text": text, "op": op, "a": a, "b": b, "n": n }))
}

fn scenario_json(s: &ScenarioSpec) -> Value {
    json!({ "id": s.id, "url": s.url, "scheme": s.scheme, "javascript": s.javascript, "keepGoing": s.keep_going, "steps": s.steps.iter().filter_map(step_json).collect::<Vec<_>>() })
}
