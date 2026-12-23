//! WC-37b: a key exported from GnuPG, used instead of one made here (`docs/design.md` §28.4).

use webcraft_offline::{import_key, make_key, open, public_of, read_secret};
use webcraft_seal::Recipients;

const PASS: &str = "correct horse battery 9";

/// Now, as the time a message is sealed: a key made in a test is made now, and can't seal before that.
fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[test]
fn an_exported_key_is_held_as_one_made_here_and_opens_what_is_sealed_to_it() {
    let exported = make_key("Exported", PASS).expect("a key");
    let imported = import_key(&exported.secret, PASS).expect("imported");
    assert_eq!(imported.fingerprint, exported.fingerprint);
    assert!(!imported.public.contains("PRIVATE"), "the public part holds nothing secret");
    assert!(imported.secret.contains("PRIVATE KEY"));
    // What it keeps is still protected all through, by the same passphrase.
    let secret = read_secret(&imported.secret, PASS).expect("unlocks");
    assert!(read_secret(&imported.secret, "another passphrase 7").is_err());
    let sealed = Recipients::parse(imported.public.as_bytes()).expect("serve reads it").seal("hello\n", now()).expect("sealed");
    assert_eq!(open(&secret, PASS, sealed.as_bytes()).expect("opens"), "hello\n");
    assert_eq!(public_of(&secret).as_deref(), Some(imported.public.as_str()));
}

#[test]
fn an_export_the_passphrase_doesnt_unlock_or_that_isnt_one_secret_key_is_refused() {
    let exported = make_key("Exported", PASS).expect("a key");
    let why = import_key(&exported.secret, "not the passphrase 1").expect_err("refused").to_string();
    assert!(why.contains("doesn't unlock"), "{why}");
    let why = import_key(&exported.public, PASS).expect_err("refused").to_string();
    assert!(why.contains("isn't one secret key"), "{why}");
    let two = format!("{}\n{}", exported.secret, make_key("Other", PASS).expect("a key").secret);
    assert!(import_key(&two, PASS).is_err(), "a file of several keys");
}
