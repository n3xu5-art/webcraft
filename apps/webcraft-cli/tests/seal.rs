//! `webcraft-cli seal check <FILE>` (WC-35c): whether a file of public keys can be sealed to, judged by the code `serve` uses at the start. Each
//! case runs the built binary on a key file of the sealing tests' own.

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{fresh_folder, run};

/// The sealing tests' keys: in `webcraft-serve`'s tests today, and in `webcraft-seal`'s once that crate holds the module (WC-37a).
fn keys() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    ["crates/serve/tests/data/seal-keys", "crates/seal/tests/keys"]
        .iter()
        .map(|p| root.join(p))
        .find(|p| p.join("good.asc").is_file())
        .expect("the sealing tests' key files are in the workspace")
}

fn check(file: &Path, json: bool) -> Output {
    let mut args: Vec<&std::ffi::OsStr> = vec!["seal".as_ref(), "check".as_ref(), file.as_ref()];
    if json {
        args.push("--json".as_ref());
    }
    run(&args)
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_good_key_can_be_used_and_one_key_asks_for_a_spare() {
    let done = check(&keys().join("good.asc"), false);
    assert!(done.status.success(), "{}", err(&done));
    let said = out(&done);
    assert!(said.contains("BAF8CAAE93D6C4442350BD288A74C91DA0D65F98  can be used"), "{said}");
    assert!(said.contains("Add a spare"), "one key asks for a spare: {said}");
    assert!(said.contains("Not post-quantum"), "it says it isn't post-quantum: {said}");
    assert!(said.contains("serve can seal to this file"), "{said}");
}

#[test]
fn two_keys_need_no_spare_and_print_as_the_status_does() {
    let dir = fresh_folder("seal-two");
    let both = dir.join("both.asc");
    let read = |name: &str| std::fs::read_to_string(keys().join(name)).expect("reads a key file");
    std::fs::write(&both, format!("{}\n{}", read("good.asc"), read("rsa.asc"))).expect("writes the pair");
    let text = check(&both, false);
    assert!(text.status.success(), "{}", err(&text));
    assert!(!out(&text).contains("Add a spare"), "{}", out(&text));

    let json = check(&both, true);
    assert!(json.status.success(), "{}", err(&json));
    let keys: serde_json::Value = serde_json::from_slice(&json.stdout).expect("prints JSON");
    let keys = keys.as_array().expect("an array");
    assert_eq!(keys.len(), 2);
    for key in keys {
        assert_eq!(key["usable"], true);
        assert_eq!(key["post_quantum"], false);
        assert!(key["reason"].is_null());
        assert!(key["fingerprint"].as_str().is_some_and(|f| f.len() == 40));
    }
}

#[test]
fn a_key_that_cant_be_used_says_why_and_fails() {
    for (file, why) in [
        ("expiredprimary.asc", "it has expired"),
        ("revokedprimary.asc", "it was revoked"),
        ("signonly.asc", "no part of it can be encrypted to now"),
    ] {
        let done = check(&keys().join(file), false);
        assert_eq!(done.status.code(), Some(1), "{file}: {}", out(&done));
        let said = out(&done);
        assert!(said.contains(&format!("can't be used: {why}")), "{file}: {said}");
        assert!(said.contains("serve won't start with this file"), "{file}: {said}");
    }
}

#[test]
fn a_file_that_cant_be_read_whole_is_refused() {
    let done = check(&keys().join("ed448.asc"), false);
    assert_eq!(done.status.code(), Some(1));
    assert!(err(&done).contains("Nothing in it was left out quietly"), "{}", err(&done));

    let dir = fresh_folder("seal-garbage");
    let nothing = dir.join("nothing.asc");
    std::fs::write(&nothing, "not a key\n").expect("writes");
    let done = check(&nothing, false);
    assert_eq!(done.status.code(), Some(1));
    assert!(err(&done).contains("holds no armoured public key"), "{}", err(&done));
}

#[test]
fn a_secret_key_is_refused_with_what_to_do() {
    let dir = fresh_folder("seal-secret");
    let secret = dir.join("secret.asc");
    std::fs::write(&secret, "-----BEGIN PGP PRIVATE KEY BLOCK-----\n\nxVgEZ\n-----END PGP PRIVATE KEY BLOCK-----\n").expect("writes");
    let done = check(&secret, false);
    assert_eq!(done.status.code(), Some(1));
    let said = err(&done);
    assert!(said.contains("holds a SECRET key") && said.contains("make a new key"), "{said}");
    assert!(out(&done).is_empty(), "nothing goes to standard output: {}", out(&done));
}

#[test]
fn a_file_too_big_is_refused_before_it_is_read() {
    let dir = fresh_folder("seal-big");
    let big = dir.join("big.asc");
    std::fs::write(&big, vec![b'a'; 1024 * 1024 + 1]).expect("writes");
    let done = check(&big, false);
    assert_eq!(done.status.code(), Some(1));
    assert!(err(&done).contains("too big"), "{}", err(&done));
}
