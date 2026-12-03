//! A real check of the n3xu5 host against a **local** n3xu5d (WC-16g), `#[ignore]`d: `cargo test -p webcraft-publish --test n3xu5_real --
//! --ignored`. It never runs in CI and never touches production.
//!
//! What it needs, all from the environment (nothing is typed, nothing is a password):
//!
//! - `N3XU5_LOCAL_API`: the local n3xu5d's co-op address, `http://127.0.0.1:<port>` (n3xu5-rs's `n3xu5d.test-deploy.toml`, or the
//!   test config of `~/DevOps/WORKFLOW.md` §6, started with the preview tool).
//! - `N3XU5_LOCAL_SITE`: the number of a seeded site the test account is an editor or owner of.
//! - `N3XU5_LOCAL_TOKEN`: a `webcraft` access token for that site, minted by the sign-in the reviewer did in the browser pane with the
//!   seeded account (or by n3xu5-rs's own test helper). It is read from the environment and never printed.
//!
//! An address that looks like production (`n3xu5.art`) is refused before anything is sent. The test makes a draft, lists versions,
//! reads notes, and *asks* for the draft to go live; it never approves (only a person's browser can), so the request it leaves is
//! the reviewer's to approve or decline on the local n3xu5 page.

use webcraft_model::HostRef;
use webcraft_publish::{Approve, Decision, DraftBuild, Host, OutFile, Outcome, Secret, n3xu5};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name} (see this file's header)"))
}

#[test]
#[ignore = "needs a local n3xu5d and a seeded token: see the file's header"]
fn a_local_n3xu5d_takes_a_draft_and_is_only_asked_to_make_it_live() {
    let api = env("N3XU5_LOCAL_API");
    assert!(api.starts_with("http://127.0.0.1:") && !api.contains("n3xu5.art"), "only a local n3xu5d: {api}");
    let site: u64 = env("N3XU5_LOCAL_SITE").parse().expect("a site number");
    let token = Secret::new(env("N3XU5_LOCAL_TOKEN"));
    let host = HostRef::N3xu5 { id: "real-check".into(), issuer: api.clone(), api: api.clone(), site, name: String::new(), public: None };
    let mut n = n3xu5::open(&host, token).expect("open");
    let said = n.test().expect("test");
    eprintln!("{said}");
    let file = |p: &str, t: &str| OutFile { path: p.to_owned(), contents: t.to_owned() };
    let build = DraftBuild {
        live: vec![file("index.html", "<!doctype html><title>Real check</title><h1>Real check</h1>")],
        review: vec![file("index.html", "<!doctype html><title>Real check</title><h1>Real check</h1><p>review layer</p>")],
        ..DraftBuild::default()
    };
    let draft = n.draft(&build).expect("draft");
    eprintln!("draft {} at {}", draft.label, draft.url);
    let versions = n.versions().expect("versions");
    assert!(versions.iter().any(|v| v.id == draft.id && !v.live), "the new draft is listed and not live");
    let Outcome::Asked { approve, request } = n.promote(&draft.id).expect("asked") else { panic!("must only ask") };
    eprintln!("approve it on {approve}");
    assert_eq!(n.decision(&request).expect("state"), Decision::Pending);
    let after = n.versions().expect("versions");
    assert!(after.iter().all(|v| v.id != draft.id || !v.live), "asking changed nothing that is live");
    let _ = n.notes(None).expect("notes");
}
