//! Connecting a git branch or a Netlify site (WC-16f2): the token goes in the keychain (and nowhere in the site file or a sentence),
//! the test reads and commits nothing, a host that fails the test leaves nothing in the keychain, and disconnecting removes the token.

mod gitrepo;
mod standin;

use gitrepo::{Repo, TOKEN, forgejo, github};
use standin::serve;
use webcraft_model::HostRef;
use webcraft_publish::cloudflare::Endpoints;
use webcraft_publish::{Memory, Reply, Request, Secret, Setup, perform, secrets};

fn github_setup(token: &str) -> Setup {
    Setup::GitHub { owner: "doug".into(), repo: "site".into(), branch: "main".into(), folder: "docs".into(), token: Secret::new(token), gate: None }
}

#[test]
fn a_github_branch_is_connected_with_its_token_in_the_keychain_and_no_commit() {
    let repo = Repo::with_readme("main");
    let server = serve(github(repo.clone(), "doug", "site"));
    let endpoints = Endpoints::stand_in(&server.base).expect("stand-in");
    let keychain = Memory::default();
    let reply = perform(Request::Connect { setup: github_setup(TOKEN) }, &keychain, Some(endpoints.clone()));
    let Reply::Connected { host, said } = reply else { panic!("connected") };
    assert!(said.contains("doug/site") && said.contains("can be read and written"), "{said}");
    let HostRef::GitHub { id, folder, gate, .. } = &host else { panic!("a github host") };
    assert_eq!((folder.as_str(), *gate), ("docs", false));
    assert_eq!(repo.lock().expect("lock").commits.len(), 1, "connecting commits nothing");
    // GitHub Pages' address is worked out from the settings and kept.
    assert_eq!(host.public(), Some("https://doug.github.io/site/"));
    assert!(server.seen().iter().all(|r| r.method == "GET"));
    // The keychain has the token under the host's handle, and the site file's text has no token.
    use webcraft_publish::TokenStore as _;
    let handle = secrets::handle(&host, secrets::TOKEN);
    assert_eq!(handle, format!("webcraft-host:{id}:github:token"));
    assert_eq!(keychain.get(&handle).expect("get").map(|s| s.expose().to_owned()).as_deref(), Some(TOKEN));
    assert!(!serde_json::to_string(&host).expect("json").contains(TOKEN));
    // The host opens again from the settings and the keychain alone; its first draft writes the marker.
    let drafted = perform(Request::Test { host: host.clone() }, &keychain, Some(endpoints.clone()));
    assert!(matches!(drafted, Reply::Tested(_)));
    // Disconnecting removes the token.
    assert!(matches!(perform(Request::Disconnect { host: host.clone() }, &keychain, None), Reply::Disconnected));
    assert_eq!(keychain.count(), 0);
}

#[test]
fn a_branch_that_fails_the_test_leaves_nothing_in_the_keychain_and_the_token_out_of_the_sentence() {
    let repo = Repo::with_readme("main");
    let server = serve(github(repo, "doug", "site"));
    let keychain = Memory::default();
    let wrong = "ghp_not-the-token-WRONG-0123";
    let reply = perform(Request::Connect { setup: github_setup(wrong) }, &keychain, Some(Endpoints::stand_in(&server.base).expect("stand-in")));
    let Reply::Failed(e) = reply else { panic!("a refused token") };
    assert!(e.sentence().contains("didn't accept the token") && !e.sentence().contains(wrong), "{e}");
    assert_eq!(keychain.count(), 0);
    // Settings that can't be used are refused before the keychain is touched.
    let bad = Setup::GitHub {
        owner: "doug".into(),
        repo: "site".into(),
        branch: "--upload-pack=x".into(),
        folder: String::new(),
        token: Secret::new(TOKEN),
        gate: None,
    };
    let Reply::Failed(e) = perform(Request::Connect { setup: bad }, &keychain, None) else { panic!("refused") };
    assert!(e.sentence().contains("branch"), "{e}");
    assert_eq!(keychain.count(), 0);
    // No token typed: said at once.
    let Reply::Failed(e) = perform(Request::Connect { setup: github_setup("  ") }, &keychain, None) else { panic!("refused") };
    assert!(e.sentence().contains("Type the access token"), "{e}");
    assert_eq!(keychain.count(), 0);
}

#[test]
fn a_forgejo_branch_and_a_shared_word_are_kept_under_the_providers_handles() {
    let repo = Repo::with_readme("pages");
    let server = serve(forgejo(repo, "doug", "site"));
    let keychain = Memory::default();
    let setup = Setup::Forgejo {
        base: server.base.clone(),
        owner: "doug".into(),
        repo: "site".into(),
        branch: "pages".into(),
        folder: String::new(),
        token: Secret::new(TOKEN),
        gate: Some(Secret::new("blue-door")),
    };
    // The stand-in speaks `token <t>`; the base address is the host's own.
    let Reply::Connected { host, said } = perform(Request::Connect { setup }, &keychain, None) else { panic!("connected") };
    assert!(said.contains("can be read and written"), "{said}");
    assert_eq!(secrets::kept(&host), ["token", "gate"]);
    assert_eq!(keychain.count(), 2);
    // A server that isn't one whose pages address is known (Codeberg) has none to report: the person types it.
    assert_eq!(host.public(), None);
    assert!(matches!(perform(Request::Disconnect { host }, &keychain, None), Reply::Disconnected));
    assert_eq!(keychain.count(), 0);
}

#[test]
fn what_each_new_kind_keeps() {
    let nl = HostRef::Netlify { id: "n1".into(), site: "chair-co".into(), gate: true, public: None };
    assert_eq!(secrets::kept(&nl), ["token", "gate"]);
    assert_eq!(secrets::handle(&nl, "token"), "webcraft-host:n1:netlify:token");
    let fj = HostRef::Forgejo {
        id: "f1".into(),
        base: "https://codeberg.org".into(),
        owner: "d".into(),
        repo: "r".into(),
        branch: "pages".into(),
        folder: String::new(),
        gate: false,
        public: None,
    };
    assert_eq!(secrets::kept(&fj), ["token"]);
    assert!(!webcraft_publish::capabilities_of(&nl).notes);
    assert!(webcraft_publish::capabilities_of(&fj).notes);
}
