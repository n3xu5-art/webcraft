//! The fixed driver: one piece of JavaScript (`driver.js.txt`), run by `node` with `puppeteer-core` against
//! `/usr/bin/chromium`, as `crates/export/tests/tailwind.rs` runs its browser. It reads a list of scenarios
//! (a page address, the reader's settings, the steps of a script) and writes what it saw as JSON, which
//! [`crate::observe`] reads. It never reads an entry's code, because an entry has none: the steps are data
//! (`crate::script`), and an unknown step was refused before it got here.
//!
//! The browser uses an empty profile of its own, made for the run and removed after it, and is told not to
//! make requests of its own (background networking, component updates, sync). The pages it is sent to are
//! on `127.0.0.1`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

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

/// The folder `puppeteer-core` is installed in: `WEBCRAFT_RATE_TOOLS`, or `target/webcraft-rate-tools`.
pub fn tools_dir() -> PathBuf {
    match std::env::var_os("WEBCRAFT_RATE_TOOLS") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/webcraft-rate-tools"),
    }
}

fn works(program: &str) -> bool {
    Command::new(program).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

impl Tools {
    /// Finds what a run needs, or says what is missing. `puppeteer-core` is installed from npm's own cache
    /// (`--offline`): a rating run contacts nothing but `127.0.0.1`, so it never fetches it. When the cache
    /// has no copy, the sentence says what to run once.
    pub fn find() -> Result<Tools, String> {
        if !Path::new(CHROMIUM).is_file() {
            return Err(format!("{CHROMIUM} is missing; install Chromium"));
        }
        if !works("node") {
            return Err("`node` is missing; install Node.js".to_owned());
        }
        let dir = tools_dir();
        if !dir.join("node_modules/puppeteer-core/package.json").is_file() {
            if !works("npm") {
                return Err("`npm` is missing; install npm".to_owned());
            }
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            std::fs::write(
                dir.join("package.json"),
                "{\n  \"private\": true,\n  \"type\": \"module\",\n  \"dependencies\": {\n    \"puppeteer-core\": \"^25.0.0\"\n  }\n}\n",
            )
            .map_err(|e| format!("{}: {e}", dir.display()))?;
            let status = Command::new("npm")
                .args(["install", "--offline", "--no-audit", "--no-fund"])
                .current_dir(&dir)
                .env("PUPPETEER_SKIP_DOWNLOAD", "1")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|e| format!("npm: {e}"))?;
            if !status.success() || !dir.join("node_modules/puppeteer-core/package.json").is_file() {
                return Err(format!(
                    "puppeteer-core isn't in {} and npm's cache has no copy; run `npm install --prefix {} puppeteer-core@^25` once, or set WEBCRAFT_RATE_TOOLS to a folder that has it",
                    dir.display(),
                    dir.display()
                ));
            }
        }
        Ok(Tools { dir })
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
        let driver_path = self.dir.join("driver.mjs");
        if std::fs::read_to_string(&driver_path).ok().as_deref() != Some(DRIVER) {
            std::fs::write(&driver_path, DRIVER).map_err(|e| format!("{}: {e}", driver_path.display()))?;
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
