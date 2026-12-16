//! Island scripts under `serve`'s page policy end to end (issue #85b, `docs/design.md` §29): with `islandScripts: hashed` a page's
//! answer names the hashes of its own island scripts and no other page's; every other answer keeps the site's one policy; a changed
//! script's old hash is gone once the site is served again; a page past the limit is refused at start; and what still doesn't run is
//! said at start. Run against the contact example with islands added.

mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::{Reply, request};
use webcraft_export::island_scripts::hash;
use webcraft_model::file::from_json;
use webcraft_model::{Element, IslandScripts, IslandSyntax, MAX_ISLAND_SCRIPT_HASHES, Provider, ProviderKind, SignUp, Site, Tag};
use webcraft_serve::{Options, PAGE_CSP, Running, STATUS_PATH, start};

const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");

const HOME_SCRIPT: &str = "window.home = 1;";
const THANKS_SCRIPT: &str = "window.thanks = 2;";

fn island(name: &str, source: &str) -> Element {
    Element::new(Tag::Island { syntax: IslandSyntax::Html, source: source.into() }, name)
}

/// The contact example with one island on each page, holding one script each, and the setting given.
fn site(setting: IslandScripts, home: &str, thanks: &str) -> Site {
    let mut site: Site = from_json(CONTACT).expect("the example opens");
    site.island_scripts = setting;
    site.pages[0].body.push(island("Home script", &format!("<script>{home}</script>")));
    site.pages[1].body.push(island("Thanks script", &format!("<script>{thanks}</script>")));
    site
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("islands-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

struct Fixture {
    running: Running,
    log: Arc<Mutex<Vec<String>>>,
}

fn options(name: &str, log: &Arc<Mutex<Vec<String>>>) -> Options {
    let sink = log.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), folder(name));
    options.status = Some("127.0.0.1:0".parse().expect("an address"));
    options.log = Arc::new(move |l| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(l.to_owned());
        }
    });
    options
}

async fn launch(site: Site, name: &str) -> Fixture {
    let log = Arc::new(Mutex::new(Vec::new()));
    let running = start(site, options(name, &log)).await.expect("starts");
    Fixture { running, log }
}

async fn get(s: &Fixture, path: &str) -> Reply {
    request(s.running.addr(), "GET", path, &[], b"").await
}

fn policy(reply: &Reply) -> String {
    reply.header("content-security-policy").expect("a policy").to_owned()
}

fn logged(s: &Fixture) -> Vec<String> {
    s.log.lock().map(|l| l.clone()).unwrap_or_default()
}

/// The text of the first inline script in a served page, as the browser hashes it.
fn first_script(page: &str) -> String {
    let start = page.find("<script>").expect("a script") + "<script>".len();
    let end = page[start..].find("</script>").expect("its end") + start;
    page[start..end].to_owned()
}

#[tokio::test]
async fn an_allowed_script_is_named_on_its_own_page_and_nowhere_else() {
    let s = launch(site(IslandScripts::Hashed, HOME_SCRIPT, THANKS_SCRIPT), "allowed").await;
    let home = get(&s, "/").await;
    let thanks = get(&s, "/thanks.html").await;
    assert_eq!((home.status, thanks.status), (200, 200));
    // The hash is of the script as the page has it: worked out here from the served page, not from the island's source.
    let (home_hash, thanks_hash) = (hash(&first_script(&home.text())), hash(&first_script(&thanks.text())));
    assert_ne!(home_hash, thanks_hash);
    assert_eq!(policy(&home), PAGE_CSP.replace("script-src 'self'", &format!("script-src 'self' '{home_hash}'")));
    assert_eq!(policy(&thanks), PAGE_CSP.replace("script-src 'self'", &format!("script-src 'self' '{thanks_hash}'")));
    // The page by its file name too, and nothing that isn't a page.
    assert_eq!(policy(&get(&s, "/index.html").await), policy(&home));
    let missing = get(&s, "/nothing-here").await;
    assert_eq!(missing.status, 404);
    assert_eq!(policy(&missing), PAGE_CSP);
    let lines = logged(&s);
    assert!(lines.iter().any(|l| l == "2 island scripts on 2 pages may run (allowed by hash)"), "{lines:?}");
    let status = request(s.running.status_addr().expect("a status listener"), "GET", STATUS_PATH, &[], b"").await.json();
    assert_eq!(status["site"]["island_scripts"], serde_json::json!({ "allowed": 2, "blocked": 0 }));
    s.running.stop().await;
}

#[tokio::test]
async fn a_changed_script_loses_its_old_hash_when_served_again() {
    let s = launch(site(IslandScripts::Hashed, HOME_SCRIPT, THANKS_SCRIPT), "changed-1").await;
    let old = hash(&first_script(&get(&s, "/").await.text()));
    s.running.stop().await;
    let s = launch(site(IslandScripts::Hashed, "window.home = 3;", THANKS_SCRIPT), "changed-2").await;
    let home = get(&s, "/").await;
    let new = hash(&first_script(&home.text()));
    assert_ne!(old, new);
    let csp = policy(&home);
    assert!(csp.contains(&new) && !csp.contains(&old), "{csp}");
    s.running.stop().await;
}

#[tokio::test]
async fn blocked_scripts_keep_the_one_policy_and_are_said_at_start() {
    let s = launch(site(IslandScripts::Blocked, HOME_SCRIPT, HOME_SCRIPT), "blocked").await;
    assert_eq!(policy(&get(&s, "/").await), PAGE_CSP);
    assert_eq!(policy(&get(&s, "/thanks.html").await), PAGE_CSP);
    let lines = logged(&s);
    assert!(lines.iter().any(|l| l == "1 island script is blocked by the page policy; the site setting can allow them"), "{lines:?}");
    assert!(!lines.iter().any(|l| l.contains("may run")), "{lines:?}");
    let status = request(s.running.status_addr().expect("a status listener"), "GET", STATUS_PATH, &[], b"").await.json();
    assert_eq!(status["site"]["island_scripts"], serde_json::json!({ "allowed": 0, "blocked": 1 }));
    s.running.stop().await;
}

#[tokio::test]
async fn what_still_does_not_run_is_said_by_page_and_island() {
    let mut site = site(IslandScripts::Hashed, HOME_SCRIPT, THANKS_SCRIPT);
    site.pages[1].body.push(island("Button", "<button onclick=\"go()\">Go</button>"));
    let s = launch(site, "not-run").await;
    let lines = logged(&s);
    let want = "page \"thanks\": the island \"Button\" holds an event-handler attribute (like onclick), which the page policy doesn't let run";
    assert!(lines.iter().any(|l| l == want), "{lines:?}");
    // The handler's code is never quoted.
    assert!(!lines.iter().any(|l| l.contains("go()")), "{lines:?}");
    let status = request(s.running.status_addr().expect("a status listener"), "GET", STATUS_PATH, &[], b"").await.json();
    assert_eq!(status["site"]["island_scripts"], serde_json::json!({ "allowed": 2, "blocked": 1 }));
    s.running.stop().await;
}

#[tokio::test]
async fn a_page_past_the_limit_is_refused_at_start_by_name() {
    let mut site = site(IslandScripts::Hashed, HOME_SCRIPT, THANKS_SCRIPT);
    for i in 0..MAX_ISLAND_SCRIPT_HASHES {
        site.pages[1].body.push(island(&format!("More {i}"), &format!("<script>window.n{i} = {i};</script>")));
    }
    let log = Arc::new(Mutex::new(Vec::new()));
    let Err(why) = start(site.clone(), options("too-many", &log)).await else { panic!("a page past the limit starts") };
    let why = why.to_string();
    assert!(why.contains("\"thanks\"") && why.contains(&format!("{}", MAX_ISLAND_SCRIPT_HASHES + 1)), "{why}");
    // Blocked, the same site starts: nothing is allowed, so there is no policy to overflow.
    site.island_scripts = IslandScripts::Blocked;
    let s = launch(site, "too-many-blocked").await;
    assert_eq!(policy(&get(&s, "/thanks.html").await), PAGE_CSP);
    s.running.stop().await;
}

const BLOG: &str = include_str!("../../../docs/examples/wc28a/blog.webcraft");

#[tokio::test]
async fn a_page_drawn_per_request_has_its_own_policy_too() {
    // The blog's home lists its posts, so it is drawn per request (WC-28b), not served from the table of files.
    let mut site: Site = from_json(BLOG).expect("the example opens");
    site.backend.auth = vec![Provider { id: "here".into(), kind: ProviderKind::Local { sign_up: SignUp::Open }, label: "Sign in here".into() }];
    site.island_scripts = IslandScripts::Hashed;
    site.pages[0].body.push(island("Home script", &format!("<script>{HOME_SCRIPT}</script>")));
    let s = launch(site, "drawn").await;
    let home = get(&s, "/").await;
    assert_eq!(home.status, 200);
    assert_eq!(home.header("cache-control"), Some("no-store"), "drawn per request");
    let h = hash(&first_script(&home.text()));
    assert_eq!(policy(&home), PAGE_CSP.replace("script-src 'self'", &format!("script-src 'self' '{h}'")));
    s.running.stop().await;
}
