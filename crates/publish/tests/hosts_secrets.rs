//! Where the new hosts keep their secrets (WC-16f1): a host with none never asks the keychain, a host that fails to connect leaves
//! nothing in it, and the secrets of a connected host are the ones its kind has.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use webcraft_model::HostRef;
use webcraft_publish::{Memory, Reply, Request, Secret, Setup, TokenStore, perform, secrets};

/// A keychain in memory that counts every call.
#[derive(Clone, Default)]
struct Counting {
    inner: Memory,
    calls: Arc<AtomicUsize>,
}

impl TokenStore for Counting {
    fn available(&self) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.available()
    }
    fn get(&self, handle: &str) -> Result<Option<Secret>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.get(handle)
    }
    fn put(&self, handle: &str, token: &Secret) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.put(handle, token)
    }
    fn remove(&self, handle: &str) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.remove(handle)
    }
}

fn sftp(gate: bool) -> HostRef {
    HostRef::Sftp {
        id: "h1".into(),
        host: "localhost".into(),
        user: "me".into(),
        port: 1,
        path: String::new(),
        gate,
        live_at_top: false,
        public: None,
    }
}

#[test]
fn each_kind_keeps_only_the_secrets_it_has() {
    let dav = |user: &str| HostRef::WebDav {
        id: "h2".into(),
        url: "https://d.example.test/x".into(),
        user: user.into(),
        gate: false,
        live_at_top: false,
        public: None,
    };
    let s3 = HostRef::S3 {
        id: "h3".into(),
        endpoint: "https://s3.example.test".into(),
        region: "r".into(),
        bucket: "my-bucket".into(),
        prefix: String::new(),
        path_style: false,
        gate: true,
        live_at_top: false,
        public: None,
    };
    assert!(secrets::kept(&sftp(false)).is_empty(), "SSH keys are the person's own: WebCraft holds none");
    assert_eq!(secrets::kept(&sftp(true)), ["gate"]);
    assert!(secrets::kept(&dav("")).is_empty());
    assert_eq!(secrets::kept(&dav("doug")), ["password"]);
    assert_eq!(secrets::kept(&s3), ["accesskey", "secretkey", "gate"]);
    assert_eq!(secrets::handle(&s3, "secretkey"), "webcraft-host:h3:s3:secretkey");
    assert_eq!(secrets::handle(&dav("doug"), "password"), "webcraft-host:h2:webdav:password");
}

#[test]
fn an_sftp_host_with_no_shared_word_never_asks_the_keychain() {
    let store = Counting::default();
    // Nothing listens on this computer's port 1: the connection fails, with a sentence, and the keychain was never touched.
    let reply = perform(
        Request::Connect {
            setup: Setup::Sftp { host: "localhost".into(), user: "me".into(), port: 1, path: String::new(), gate: None, live_at_top: false },
        },
        &store,
        None,
    );
    let Reply::Failed(e) = reply else { panic!("a refused connection") };
    assert!(e.sentence().contains("sftp"), "{e}");
    assert_eq!(store.calls.load(Ordering::SeqCst), 0);
    // Disconnecting it, and opening it for a read, touch it no more.
    assert!(matches!(perform(Request::Disconnect { host: sftp(false) }, &store, None), Reply::Disconnected));
    assert_eq!(store.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn a_host_that_fails_to_connect_leaves_nothing_in_the_keychain() {
    let store = Counting::default();
    let reply = perform(
        Request::Connect {
            setup: Setup::WebDav {
                url: "http://127.0.0.1:1/dav".into(),
                user: "doug".into(),
                password: Some(Secret::new("dav-pass-SECRET-123")),
                gate: Some(Secret::new("blue-door")),
                live_at_top: false,
            },
        },
        &store,
        None,
    );
    let Reply::Failed(e) = reply else { panic!("a refused connection") };
    assert!(!e.sentence().contains("dav-pass-SECRET-123") && !e.sentence().contains("blue-door"), "{e}");
    let reply = perform(
        Request::Connect {
            setup: Setup::S3 {
                endpoint: "http://127.0.0.1:1".into(),
                region: "r".into(),
                bucket: "my-bucket".into(),
                prefix: String::new(),
                path_style: true,
                key_id: Secret::new("AKIAKEYID123"),
                secret: Secret::new("s3-secret-SECRET-456"),
                gate: None,
                live_at_top: false,
            },
        },
        &store,
        None,
    );
    let Reply::Failed(e) = reply else { panic!("a refused connection") };
    assert!(!e.sentence().contains("AKIAKEYID123") && !e.sentence().contains("s3-secret-SECRET-456"), "{e}");
    // The in-memory keychain behind the counter holds nothing now.
    assert_eq!(store.inner.count(), 0);
}
