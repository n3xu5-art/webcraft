//! The keychain's time limit (`secrets::Timed`) and the folder host that needs no keychain (WC-16d follow-up). No test
//! touches the real keychain or Cloudflare.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use webcraft_model::{Element, HostRef, Page, Site, Tag, Theme};
use webcraft_publish::secrets::{self, Timed, unanswered};
use webcraft_publish::{Memory, Reply, Request, Secret, Setup, TokenStore, perform};

/// A keychain that never answers, the way a locked Secret Service with no prompt doesn't.
#[derive(Clone)]
struct Hangs;

fn hang() -> ! {
    loop {
        std::thread::park();
    }
}

impl TokenStore for Hangs {
    fn available(&self) -> Result<(), String> {
        hang()
    }
    fn get(&self, _: &str) -> Result<Option<Secret>, String> {
        hang()
    }
    fn put(&self, _: &str, _: &Secret) -> Result<(), String> {
        hang()
    }
    fn remove(&self, _: &str) -> Result<(), String> {
        hang()
    }
}

/// A keychain that counts every call and fails each one: a test that must not reach the keychain checks the count is 0.
#[derive(Clone, Default)]
struct Tripwire(Arc<AtomicUsize>);

impl Tripwire {
    fn calls(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
    fn hit(&self) -> String {
        self.0.fetch_add(1, Ordering::SeqCst);
        "the keychain was used".to_owned()
    }
}

impl TokenStore for Tripwire {
    fn available(&self) -> Result<(), String> {
        Err(self.hit())
    }
    fn get(&self, _: &str) -> Result<Option<Secret>, String> {
        Err(self.hit())
    }
    fn put(&self, _: &str, _: &Secret) -> Result<(), String> {
        Err(self.hit())
    }
    fn remove(&self, _: &str) -> Result<(), String> {
        Err(self.hit())
    }
}

/// A Memory keychain that counts calls, for a folder that does keep a word.
#[derive(Clone, Default)]
struct Counted(Memory, Arc<AtomicUsize>);

impl TokenStore for Counted {
    fn available(&self) -> Result<(), String> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.available()
    }
    fn get(&self, handle: &str) -> Result<Option<Secret>, String> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.get(handle)
    }
    fn put(&self, handle: &str, token: &Secret) -> Result<(), String> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.put(handle, token)
    }
    fn remove(&self, handle: &str) -> Result<(), String> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.remove(handle)
    }
}

const SENTENCE: &str = "Your computer's keychain didn't answer within 15 seconds. It may be locked: unlock it (it may be called Passwords and Keys, KWallet or Keychain Access) and try again.";

#[test]
fn the_sentence_is_the_one_a_person_is_told() {
    assert_eq!(unanswered(15), SENTENCE);
    assert_eq!(unanswered(1), SENTENCE.replace("15 seconds", "1 second"));
    assert_eq!(secrets::KEYCHAIN_WAIT, Duration::from_secs(15), "the default");
}

fn one_second<S: TokenStore + Clone + Send + 'static>(store: S) -> Timed<S> {
    Timed::with_limit(store, Duration::from_secs(1))
}

#[test]
fn a_get_that_never_answers_gives_the_sentence() {
    let started = Instant::now();
    assert_eq!(one_second(Hangs).get("h").err(), Some(unanswered(1)));
    assert!(started.elapsed() < Duration::from_secs(5), "it waited for the limit, not for ever");
}

#[test]
fn available_put_and_remove_have_the_limit_too_and_no_secret_is_in_the_message() {
    let store = one_second(Hangs);
    assert_eq!(store.available().err(), Some(unanswered(1)));
    let word = Secret::new("hunter2-never-shown");
    let put = store.put("h", &word).err().unwrap_or_default();
    assert_eq!(put, unanswered(1));
    assert!(!put.contains("hunter2"));
    assert_eq!(store.remove("h").err(), Some(unanswered(1)));
}

#[test]
fn a_normal_store_is_not_slowed_and_gives_the_same_answers() {
    let inner = Memory::new();
    let store = Timed::new(inner.clone());
    let started = Instant::now();
    for n in 0..100 {
        let handle = format!("h{n}");
        assert!(store.put(&handle, &Secret::new(format!("v{n}"))).is_ok());
        assert_eq!(store.get(&handle).ok().flatten().map(|s| s.expose().to_owned()), Some(format!("v{n}")));
    }
    assert!(store.get("missing").ok().is_some_and(|none| none.is_none()));
    assert!(store.remove("h0").is_ok());
    assert!(!inner.has("h0"), "the call reached the real store");
    assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    // Its own answers pass through: a machine with none says so.
    assert_eq!(Timed::new(Memory::missing("no Secret Service")).available().err().as_deref(), Some("no Secret Service"));
}

fn site(host: Option<HostRef>) -> Site {
    Site {
        style_island: None,
        name: "Chair Co.".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Heading(1), "").with_text("Chairs")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        fonts: vec![],
        theme: Theme::default(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host,
    }
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("webcraft-publish-timed-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    dir
}

fn connect(dir: &Path, word: Option<&str>, store: &dyn TokenStore) -> Reply {
    perform(
        Request::Connect { setup: Setup::Folder { path: dir.display().to_string(), gate: word.map(Secret::new), live_at_top: false } },
        store,
        None,
    )
}

#[test]
fn a_folder_with_no_shared_word_never_touches_the_keychain() {
    let dir = scratch("gateless");
    let store = Tripwire::default();
    let Reply::Connected { host, .. } = connect(&dir, None, &store) else { panic!("connect") };
    assert!(matches!(host, HostRef::Folder { gate: false, .. }), "{host:?}");
    // A host that only holds files can't know where people see the site: it has no public address until the person types one.
    assert_eq!(host.public(), None);
    assert_eq!(host.public_address(), None);
    // An empty word is no word.
    let other = scratch("empty-word");
    assert!(matches!(connect(&other, Some(""), &store), Reply::Connected { host: HostRef::Folder { gate: false, .. }, .. }));

    assert!(matches!(perform(Request::Test { host: host.clone() }, &store, None), Reply::Tested(_)));
    let Reply::Drafted(draft) =
        perform(Request::Draft { host: host.clone(), site: Box::new(site(Some(host.clone()))), assets: Vec::new() }, &store, None)
    else {
        panic!("draft")
    };
    assert!(matches!(
        perform(Request::Promote { host: host.clone(), draft: draft.id.clone() }, &store, None),
        Reply::Promoted(webcraft_publish::Outcome::Live)
    ));
    assert!(matches!(perform(Request::Versions { host: host.clone() }, &store, None), Reply::Versions(_)));
    assert!(matches!(
        perform(Request::Restore { host: host.clone(), version: "1".into() }, &store, None),
        Reply::Restored(webcraft_publish::Outcome::Live)
    ));
    assert!(matches!(perform(Request::Notes { host: host.clone(), since: None }, &store, None), Reply::Notes { .. }));
    assert!(matches!(perform(Request::Disconnect { host }, &store, None), Reply::Disconnected));
    assert_eq!(store.calls(), 0, "no keychain call for a folder with no shared word");
    let page = std::fs::read_to_string(dir.join("drafts/1/index.html")).unwrap_or_default();
    assert!(!page.contains("data-review-gate"), "no word, no gate in the draft");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&other);
}

#[test]
fn a_folder_with_a_shared_word_does_use_the_keychain() {
    let dir = scratch("gated");
    // With a keychain that fails, Connect says so and kept nothing.
    let broken = Tripwire::default();
    assert!(matches!(connect(&dir, Some("blue-door"), &broken), Reply::Failed(_)));
    assert!(broken.calls() > 0);

    let store = Counted::default();
    let Reply::Connected { host, .. } = connect(&dir, Some("blue-door"), &store) else { panic!("connect") };
    assert!(matches!(host, HostRef::Folder { gate: true, .. }), "{host:?}");
    assert_eq!(store.0.count(), 1);
    let before = store.1.load(Ordering::SeqCst);
    let Reply::Drafted(_) =
        perform(Request::Draft { host: host.clone(), site: Box::new(site(Some(host.clone()))), assets: Vec::new() }, &store, None)
    else {
        panic!("draft")
    };
    assert!(store.1.load(Ordering::SeqCst) > before, "the draft asked the keychain for the word");
    let page = std::fs::read_to_string(dir.join("drafts/1/index.html")).unwrap_or_default();
    assert!(page.contains("data-review-gate=\"blue-door\""));
    assert!(matches!(perform(Request::Disconnect { host }, &store, None), Reply::Disconnected));
    assert_eq!(store.0.count(), 0, "disconnect removed the word");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_locked_keychain_gives_the_sentence_where_it_is_needed() {
    let dir = scratch("locked");
    let locked = one_second(Hangs);
    // Connect with a shared word needs the keychain: the sentence, whole.
    let Reply::Failed(e) = connect(&dir, Some("blue-door"), &locked) else { panic!("connect fails") };
    assert_eq!(e.sentence(), unanswered(1));
    // Connect with none does not.
    assert!(matches!(connect(&dir, None, &locked), Reply::Connected { .. }));
    // Cloudflare needs its token.
    let cloudflare =
        HostRef::Cloudflare { id: "chairs".into(), account: "0123456789abcdef0123456789abcdef".into(), worker: "chair-co".into(), public: None };
    let Reply::Failed(e) = perform(Request::Versions { host: cloudflare }, &locked, None) else { panic!("cloudflare fails") };
    assert_eq!(e.sentence(), unanswered(1));
    let _ = std::fs::remove_dir_all(&dir);
}
