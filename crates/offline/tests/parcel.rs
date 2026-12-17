//! WC-37a: a parcel made on the online side, worked here as the sidecar will, and taken back (`docs/design.md` §28). Real files, keys made
//! here, and GnuPG where it is installed (always in CI).

use std::path::{Path, PathBuf};

use webcraft_offline::{Made, check_keys, make_key, make_keys, open, read_secret, send_back};
use webcraft_parcel::{Manifest, Need, Taken, Wanted, make, take, test_file};
use webcraft_seal::Recipients;

const PASS: &str = "correct horse battery 9";
const SPARE: &str = "another long passphrase 7";

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("parcel-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("makes it");
    dir
}

fn keys() -> (Made, Made) {
    (make_key("Tips 2027", PASS).expect("a key"), make_key("Tips 2027 spare", SPARE).expect("a spare"))
}

/// Makes keys through a parcel and takes them back, as an operator would the first time.
fn first_keys(dir: &Path, data: &Path) -> (Made, Made) {
    let parcel = dir.join("first.parcel");
    let manifest = make(&parcel, "The Quiet Ledger", data, &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    let (key, spare) = keys();
    make_keys(&parcel, &manifest.needs[0], &[&key, &spare]).expect("sent back");
    let fingerprints = vec![key.fingerprint.clone(), spare.fingerprint.clone()];
    // Not put in place until the operator says each fingerprint is the one the sidecar showed.
    let before = std::fs::read(data.join("seal/tips.pub.asc")).ok();
    let (taken, left) = take(&parcel, data, &[], now()).expect("taken");
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(taken, [Taken::ToConfirm { list: "tips".into(), fingerprints: fingerprints.clone() }]);
    assert_eq!(std::fs::read(data.join("seal/tips.pub.asc")).ok(), before, "nothing changed");
    let (taken, _) = take(&parcel, data, &[key.fingerprint.to_lowercase(), spare.fingerprint.clone()], now()).expect("taken");
    assert_eq!(taken, [Taken::Installed { list: "tips".into(), fingerprints }]);
    (key, spare)
}

#[test]
fn keys_made_offline_are_put_in_place_and_open_what_the_server_seals() {
    let dir = folder("round");
    let data = dir.join("data");
    let (key, spare) = first_keys(&dir, &data);
    let installed = std::fs::read(data.join("seal/tips.pub.asc")).expect("in place");
    assert!(!String::from_utf8_lossy(&installed).contains("PRIVATE"));
    let sealed = Recipients::parse(&installed).expect("serve reads it").seal("message:\n    hello\n", now()).expect("sealed");
    for (made, pass) in [(&key, PASS), (&spare, SPARE)] {
        let secret = read_secret(&made.secret, pass).expect("unlocks");
        assert_eq!(open(&secret, pass, sealed.as_bytes()).expect("opens"), "message:\n    hello\n");
    }
    // Again, twice: every file replaced is kept, none written over. (The review of #130 found the first one lost.)
    first_keys(&dir.join("again"), &data);
    first_keys(&dir.join("and-again"), &data);
    let kept: Vec<Vec<u8>> = std::fs::read_dir(data.join("seal"))
        .expect("reads")
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".old"))
        .map(|e| std::fs::read(e.path()).expect("reads"))
        .collect();
    assert_eq!(kept.len(), 2);
    assert!(kept.contains(&installed), "the first keys are among those kept");
}

#[test]
fn a_check_says_which_keys_opened_the_test() {
    let dir = folder("check");
    let data = dir.join("data");
    let (key, spare) = first_keys(&dir, &data);
    let parcel = dir.join("check.parcel");
    let manifest = make(&parcel, "The Quiet Ledger", &data, &[Wanted::CheckKeys("tips".into())], now()).expect("made");
    let need = &manifest.needs[0];
    assert_eq!(need, &Need::CheckKeys { list: "tips".into(), keys: vec![key.fingerprint.clone(), spare.fingerprint.clone()] });
    let (key, spare) = (read_secret(&key.secret, PASS).expect("unlocks"), read_secret(&spare.secret, SPARE).expect("unlocks"));
    let stranger = make_key("Someone else", PASS).expect("a key");
    let stranger = read_secret(&stranger.secret, PASS).expect("unlocks");
    let said = check_keys(&parcel, need, &[(&key, PASS), (&spare, SPARE), (&stranger, PASS)]).expect("checked");
    assert_eq!(said.iter().map(|(_, ok)| *ok).collect::<Vec<_>>(), [true, true, false]);
    // Judged before it is taken: a key that opened it is believed only with what the test said, which only the online side knows.
    let answer = std::fs::read_to_string(parcel.join("out/tips.check.txt")).expect("reads");
    assert!(
        !std::fs::read_to_string(parcel.join("parcel.json"))
            .expect("reads")
            .contains(answer.lines().next().unwrap_or("").split(' ').nth(2).unwrap_or("-"))
    );
    // Made up, without a key (found in the reviews of #130): another value, a stranger's key, nothing at all; and the key's own value
    // copied to the spare's line, which must answer its own test.
    let first = answer.lines().next().expect("a line").to_owned();
    let value = first.rsplit(' ').next().expect("a value").to_owned();
    let copied = format!("{first}\n{} opened {value}\n", spare.fingerprint);
    for (fake, opens) in [
        (format!("{} opened {}\n", key.fingerprint, "0".repeat(64)), 0),
        (format!("{} opened {value}\n", stranger.fingerprint), 0),
        (String::new(), 0),
        (copied, 1),
    ] {
        std::fs::write(parcel.join("out/tips.check.txt"), &fake).expect("writes");
        let (taken, _) = take(&parcel, &data, &[], now()).expect("taken");
        let [Taken::Checked { opened, not, .. }] = taken.as_slice() else { panic!("{taken:?}") };
        assert!(opened.len() == opens && not.len() == 2 - opens && !taken[0].settled(), "{fake:?}: {taken:?}");
    }
    // Anything but the strict lines is refused whole.
    std::fs::write(parcel.join("out/tips.check.txt"), "DEADBEEF opened x\n").expect("writes");
    assert!(take(&parcel, &data, &[], now()).expect_err("refused").to_string().contains("only a line for each key"));
    std::fs::write(parcel.join("out/tips.check.txt"), &answer).expect("writes");
    let (taken, _) = take(&parcel, &data, &[], now()).expect("taken");
    let [Taken::Checked { opened, not, .. }] = taken.as_slice() else { panic!("{taken:?}") };
    assert_eq!(opened, &[key.fingerprint.clone(), spare.fingerprint.clone()]);
    assert!(not.is_empty(), "the stranger's line names no key the test was sealed to: {not:?}");
    // Settled, so it is done with: it can't be taken twice.
    assert!(take(&parcel, &data, &[], now()).expect_err("once").to_string().contains("taken back already"));
}

#[test]
fn nothing_but_what_the_table_names_goes_back_and_never_a_secret() {
    let dir = folder("refusals");
    let data = dir.join("data");
    let parcel = dir.join("p.parcel");
    let manifest = make(&parcel, "Site", &data, &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    let need = &manifest.needs[0];
    let (key, spare) = keys();
    // A secret key, alone or among public ones; a file the need doesn't send; a need the parcel doesn't hold; one key with no spare.
    let refused = |what: Result<(), webcraft_offline::OfflineError>, says: &str| {
        let why = what.expect_err(says).to_string();
        assert!(why.contains(says), "wanted {says:?}: {why}");
    };
    refused(send_back(&parcel, need, "tips.pub.asc", key.secret.as_bytes()), "secret key");
    refused(send_back(&parcel, need, "tips.pub.asc", format!("{}\n{}", key.public, spare.secret).as_bytes()), "secret key");
    refused(send_back(&parcel, need, "notes.txt", b"hello"), "isn't something this need sends back");
    refused(send_back(&parcel, &Need::MakeKeys { list: "other".into() }, "other.pub.asc", key.public.as_bytes()), "doesn't ask for that");
    refused(make_keys(&parcel, need, &[&key]), "Make a spare too");
    assert!(std::fs::read_dir(parcel.join("out")).expect("reads").next().is_none(), "nothing was written");
    // What the online side takes back is judged again: a secret key planted in out/ is refused, and anything else is left alone.
    std::fs::write(parcel.join("out/tips.pub.asc"), &key.secret).expect("plants it");
    std::fs::write(parcel.join("out/stolen.txt"), "x").expect("plants it");
    let why = take(&parcel, &data, &[], now()).expect_err("refused").to_string();
    assert!(why.contains("SECRET key"), "{why}");
    assert!(!data.join("seal/tips.pub.asc").exists());
    std::fs::write(parcel.join("out/tips.pub.asc"), &key.public).expect("writes");
    assert!(take(&parcel, &data, std::slice::from_ref(&key.fingerprint), now()).expect_err("one key").to_string().contains("a key and a spare"));
    std::fs::write(parcel.join("out/tips.pub.asc"), format!("{}\n{}", key.public, spare.public)).expect("writes");
    let (_, left) = take(&parcel, &data, &[], now()).expect("taken");
    assert_eq!(left, ["stolen.txt"]);
}

#[test]
fn a_hostile_parcel_is_refused_with_a_sentence() {
    let dir = folder("hostile");
    let good = serde_json::json!({"format": "webcraft-parcel", "version": 1, "id": "0123456789abcdef0123456789abcdef", "site": "S", "made": "2026-12-11T00:00:00Z", "needs": [{"kind": "makeKeys", "list": "tips"}]});
    let cases = [
        (serde_json::json!({"kind": "runThis", "command": "rm"}), "doesn't know"),
        (serde_json::json!({"kind": "makeKeys", "list": "../../etc"}), "list of keys"),
    ];
    for (need, says) in cases {
        let mut file = good.clone();
        file["needs"] = serde_json::json!([need]);
        std::fs::write(dir.join("parcel.json"), file.to_string()).expect("writes");
        let why = Manifest::read(&dir).expect_err(says).to_string();
        assert!(why.contains(says), "{says}: {why}");
    }
    let mut many = good.clone();
    many["needs"] = serde_json::json!((0..65).map(|i| serde_json::json!({"kind": "makeKeys", "list": format!("l{i}")})).collect::<Vec<_>>());
    let mut twice = good.clone();
    twice["needs"] = serde_json::json!([{"kind": "makeKeys", "list": "tips"}, {"kind": "makeKeys", "list": "tips"}]);
    let mut newer = good.clone();
    newer["version"] = serde_json::json!(2);
    let mut versionless = good.clone();
    versionless.as_object_mut().expect("an object").remove("version");
    let mut no_id = good.clone();
    no_id["id"] = serde_json::json!("../x");
    for (file, says) in [(many, "1 to 64"), (twice, "twice"), (newer, "newer one"), (versionless, "no version"), (no_id, "id")] {
        std::fs::write(dir.join("parcel.json"), file.to_string()).expect("writes");
        assert!(Manifest::read(&dir).expect_err(says).to_string().contains(says), "{says}");
    }
    #[cfg(unix)]
    {
        std::fs::write(dir.join("real.json"), good.to_string()).expect("writes");
        std::fs::remove_file(dir.join("parcel.json")).expect("removes");
        std::os::unix::fs::symlink(dir.join("real.json"), dir.join("parcel.json")).expect("links");
        assert!(Manifest::read(&dir).expect_err("a link").to_string().contains("isn't a plain file"));
    }
}

#[test]
fn a_key_is_made_only_with_a_long_passphrase_and_unlocks_only_with_it() {
    assert!(make_key("Tips", "short").expect_err("refused").to_string().contains("at least 12"));
    assert!(make_key("  ", PASS).is_err());
    let made = make_key("Tips", PASS).expect("a key");
    assert!(made.secret.contains("PRIVATE KEY BLOCK") && !made.public.contains("PRIVATE"));
    assert!(read_secret(&made.secret, "wrong passphrase!!").expect_err("refused").to_string().contains("doesn't unlock"));
    assert!(read_secret(&made.public, PASS).is_err());
    assert!(!format!("{made:?}").contains("PRIVATE"));
}

/// GnuPG opens what is sealed to keys made here, and what GnuPG seals, compressed as it does, opens here. In CI it must be there.
#[test]
fn gnupg_and_the_sidecar_read_each_others_keys_and_messages() {
    use std::process::Command;
    let home = std::env::temp_dir().join(format!("wcp{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).expect("makes it");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700)).expect("only ours");
    }
    std::fs::write(home.join("gpg-agent.conf"), "default-cache-ttl 0\nmax-cache-ttl 0\n").expect("writes");
    let gpg = |pass: &str, args: &[&str]| {
        Command::new("gpg")
            .env("GNUPGHOME", &home)
            .args(["--batch", "--quiet", "--yes", "--pinentry-mode", "loopback", "--passphrase", pass])
            .args(args)
            .output()
    };
    match gpg("", &["--version"]) {
        Ok(out) if out.status.success() => {}
        _ if std::env::var_os("CI").is_some() && cfg!(target_os = "linux") => panic!("GnuPG has to be there in CI"),
        _ => {
            eprintln!("skipped: GnuPG isn't installed");
            return;
        }
    }
    let made = make_key("Tips 2027", PASS).expect("a key");
    std::fs::write(home.join("secret.asc"), &made.secret).expect("writes");
    assert!(gpg(PASS, &["--import", &home.join("secret.asc").display().to_string()]).expect("runs").status.success());
    let sealed = Recipients::parse(made.public.as_bytes()).expect("reads").seal("from serve\n", now()).expect("sealed");
    std::fs::write(home.join("m.asc"), sealed).expect("writes");
    let kill = || Command::new("gpgconf").env("GNUPGHOME", &home).args(["--kill", "gpg-agent"]).output();
    let _ = kill();
    let opened = gpg(PASS, &["--decrypt", &home.join("m.asc").display().to_string()]).expect("runs");
    assert_eq!(String::from_utf8_lossy(&opened.stdout), "from serve\n", "{}", String::from_utf8_lossy(&opened.stderr));
    let _ = kill();
    assert!(!gpg("not the passphrase", &["--decrypt", &home.join("m.asc").display().to_string()]).expect("runs").status.success());
    let by_gnupg = home.join("g.asc");
    let out = gpg(
        "",
        &[
            "--trust-model",
            "always",
            "-a",
            "-e",
            "-r",
            &made.fingerprint,
            "-o",
            &by_gnupg.display().to_string(),
            &home.join("secret.asc").display().to_string(),
        ],
    );
    assert!(out.expect("runs").status.success());
    let secret = read_secret(&made.secret, PASS).expect("unlocks");
    let opened = open(&secret, PASS, &std::fs::read(&by_gnupg).expect("reads")).expect("opens what GnuPG compressed");
    assert_eq!(opened, made.secret);
    let _ = Command::new("gpgconf").env("GNUPGHOME", &home).args(["--kill", "all"]).output();
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_parcel_changed_on_the_way_or_made_elsewhere_is_not_believed() {
    // Found in the review of #130: a check-only parcel, a makeKeys need added on the way and an attacker's key put in out/.
    let dir = folder("changed");
    let data = dir.join("data");
    first_keys(&dir, &data);
    let parcel = dir.join("check.parcel");
    make(&parcel, "Site", &data, &[Wanted::CheckKeys("tips".into())], now()).expect("made");
    let mut manifest: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(parcel.join("parcel.json")).expect("reads")).expect("json");
    manifest["needs"].as_array_mut().expect("needs").push(serde_json::json!({"kind": "makeKeys", "list": "tips"}));
    std::fs::write(parcel.join("parcel.json"), manifest.to_string()).expect("writes");
    let (attacker, other) = keys();
    std::fs::write(parcel.join("out/tips.pub.asc"), format!("{}\n{}", attacker.public, other.public)).expect("writes");
    let accept = [attacker.fingerprint.clone(), other.fingerprint.clone()];
    let why = take(&parcel, &data, &accept, now()).expect_err("refused").to_string();
    assert!(why.contains("changed on the way"), "{why}");
    let elsewhere = folder("elsewhere");
    let why = take(&parcel, &elsewhere, &accept, now()).expect_err("refused").to_string();
    assert!(why.contains("wasn't made here"), "{why}");
}

#[test]
fn a_key_is_believed_only_when_all_of_it_opens_with_the_passphrase() {
    use pgp::composed::Deserializable;
    use pgp::composed::{ArmorOptions, SignedSecretKey};
    let made = make_key("Tips", PASS).expect("a key");
    let (mut key, _) = SignedSecretKey::from_armor_single(std::io::Cursor::new(made.secret.as_bytes())).expect("reads");
    let pass = pgp::types::Password::from(PASS);
    // Its subkey under another passphrase: the primary opens, the part that decrypts doesn't. (Found in the review of #130.)
    let mut other = key.clone();
    for s in &mut other.secret_subkeys {
        s.key.remove_password(&pass).expect("removes");
        s.key.set_password(rand08::rngs::OsRng, &pgp::types::Password::from("a different passphrase")).expect("sets");
    }
    let other = other.to_armored_string(ArmorOptions::default()).expect("armours");
    assert!(read_secret(&other, PASS).expect_err("refused").to_string().contains("doesn't unlock all"));
    // No passphrase at all, on any part.
    key.primary_key.remove_password(&pass).expect("removes");
    for s in &mut key.secret_subkeys {
        s.key.remove_password(&pass).expect("removes");
    }
    let bare = key.to_armored_string(ArmorOptions::default()).expect("armours");
    for pass in [PASS, "", "anything at all"] {
        assert!(read_secret(&bare, pass).expect_err("refused").to_string().contains("isn't protected"), "{pass}");
    }
    // Two keys in one file.
    let two = format!("{}\n{}", made.secret, make_key("Another", PASS).expect("a key").secret);
    assert!(read_secret(&two, PASS).expect_err("refused").to_string().contains("one secret key"));
    // What a sender is told to use, so GnuPG doesn't warn.
    let public = pgp::composed::SignedPublicKey::from_armor_single(std::io::Cursor::new(made.public.as_bytes())).expect("reads").0;
    let prefs = public.details.users[0].signatures[0].preferred_symmetric_algs();
    assert!(prefs.contains(&pgp::crypto::sym::SymmetricKeyAlgorithm::AES256), "{prefs:?}");
}

#[test]
fn a_message_that_says_too_much_is_refused_and_not_opened_in_full() {
    use pgp::composed::{ArmorOptions, MessageBuilder};
    let made = make_key("Tips", PASS).expect("a key");
    use pgp::composed::Deserializable as _;
    let public = pgp::composed::SignedPublicKey::from_armor_single(std::io::Cursor::new(made.public.as_bytes())).expect("reads").0;
    // 64 MiB of one letter, compressed to almost nothing. (The review of #130 opened 512 MiB from 700 KB.)
    let mut builder = MessageBuilder::from_bytes("", vec![b'a'; 64 * 1024 * 1024]);
    builder.compression(pgp::types::CompressionAlgorithm::ZLIB);
    let mut builder = builder.seipd_v1(rand08::rngs::OsRng, pgp::crypto::sym::SymmetricKeyAlgorithm::AES256);
    builder.encrypt_to_key(rand08::rngs::OsRng, &public.public_subkeys[0]).expect("seals");
    let sealed = builder.to_armored_string(rand08::rngs::OsRng, ArmorOptions::default()).expect("armours");
    assert!(sealed.len() < 1024 * 1024, "{}", sealed.len());
    let secret = read_secret(&made.secret, PASS).expect("unlocks");
    assert!(open(&secret, PASS, sealed.as_bytes()).expect_err("refused").to_string().contains("says more than"));
}

#[cfg(unix)]
#[test]
fn nothing_is_written_through_a_link_on_either_side() {
    let dir = folder("links");
    let data = dir.join("data");
    let parcel = dir.join("p.parcel");
    let manifest = make(&parcel, "Site", &data, &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    let (key, spare) = keys();
    // A link planted in out/ by whoever made the stick: the file it points at is never written. (Found in the review of #130.)
    let victim = dir.join("victim.txt");
    std::fs::write(&victim, "mine").expect("writes");
    std::os::unix::fs::symlink(&victim, parcel.join("out/tips.pub.asc")).expect("links");
    make_keys(&parcel, &manifest.needs[0], &[&key, &spare]).expect("sent back");
    assert_eq!(std::fs::read_to_string(&victim).expect("reads"), "mine");
    assert!(std::fs::read_to_string(parcel.join("out/tips.pub.asc")).expect("reads").contains("PUBLIC KEY"));
    // out/ itself a link: refused.
    std::fs::remove_dir_all(parcel.join("out")).expect("removes");
    std::os::unix::fs::symlink(&dir, parcel.join("out")).expect("links");
    assert!(make_keys(&parcel, &manifest.needs[0], &[&key, &spare]).expect_err("refused").to_string().contains("folder of its own"));
    // On the online side, a seal/ that is a link is refused.
    std::fs::remove_file(parcel.join("out")).expect("removes");
    std::fs::create_dir(parcel.join("out")).expect("makes");
    make_keys(&parcel, &manifest.needs[0], &[&key, &spare]).expect("sent back");
    std::fs::create_dir_all(dir.join("elsewhere")).expect("makes");
    std::os::unix::fs::symlink(dir.join("elsewhere"), data.join("seal")).expect("links");
    let accept = [key.fingerprint.clone(), spare.fingerprint.clone()];
    assert!(take(&parcel, &data, &accept, now()).expect_err("refused").to_string().contains("isn't a folder of its own"));
}

#[test]
fn a_checks_answer_carries_nothing_but_what_each_key_did() {
    let dir = folder("answers");
    let data = dir.join("data");
    first_keys(&dir, &data);
    let parcel = dir.join("c.parcel");
    let manifest = make(&parcel, "Site", &data, &[Wanted::CheckKeys("tips".into())], now()).expect("made");
    for bad in ["the tip said: meet at nine\n", "ABCD opened\n", &format!("{} opened {} and more\n", "A".repeat(40), "0".repeat(64))] {
        let why = send_back(&parcel, &manifest.needs[0], "tips.check.txt", bad.as_bytes()).expect_err("refused").to_string();
        assert!(why.contains("only a line for each key"), "{why}");
    }
}

#[test]
fn a_sealed_tip_put_in_a_tests_place_sends_nothing_of_itself_back() {
    // Found in the second review of #130: a server that isn't trusted puts a captured tip where a test goes, to learn its digest.
    let dir = folder("tip");
    let data = dir.join("data");
    let (key, _) = first_keys(&dir, &data);
    let parcel = dir.join("c.parcel");
    let manifest = make(&parcel, "Site", &data, &[Wanted::CheckKeys("tips".into())], now()).expect("made");
    let installed = std::fs::read(data.join("seal/tips.pub.asc")).expect("in place");
    let tip = Recipients::parse(&installed)
        .expect("reads")
        .only(&key.fingerprint)
        .expect("the key")
        .seal("message:\n    meet at nine\n", now())
        .expect("sealed");
    std::fs::write(parcel.join("in").join(test_file("tips", &key.fingerprint)), tip).expect("writes");
    let secret = read_secret(&key.secret, PASS).expect("unlocks");
    let said = check_keys(&parcel, &manifest.needs[0], &[(&secret, PASS)]).expect("checked");
    assert_eq!(said, [(key.fingerprint.clone(), false)]);
    assert_eq!(std::fs::read_to_string(parcel.join("out/tips.check.txt")).expect("reads"), format!("{} not opened\n", key.fingerprint));
}

#[test]
fn keys_for_several_lists_are_accepted_together_and_a_stray_fingerprint_is_refused() {
    // Found in the second review of #130: --accept had to equal one list's keys, so a parcel of two could never be settled.
    let dir = folder("lists");
    let data = dir.join("data");
    let parcel = dir.join("two.parcel");
    let manifest = make(&parcel, "Site", &data, &[Wanted::MakeKeys("tips".into()), Wanted::MakeKeys("orders".into())], now()).expect("made");
    let (a, a2) = keys();
    let (b, b2) = keys();
    make_keys(&parcel, &manifest.needs[0], &[&a, &a2]).expect("sent back");
    make_keys(&parcel, &manifest.needs[1], &[&b, &b2]).expect("sent back");
    let (stranger, _) = keys();
    let mut accept = vec![a.fingerprint.clone(), a2.fingerprint.clone(), b.fingerprint.clone(), b2.fingerprint.clone()];
    let mut stray = accept.clone();
    stray.push(stranger.fingerprint.clone());
    assert!(take(&parcel, &data, &stray, now()).expect_err("refused").to_string().contains("brought back no key"));
    assert!(!data.join("seal/tips.pub.asc").exists(), "nothing put in place");
    // One list's keys alone: that list goes in, the other waits.
    let (taken, _) = take(&parcel, &data, &accept[..2], now()).expect("taken");
    assert!(matches!(&taken[..], [Taken::Installed { .. }, Taken::ToConfirm { .. }]), "{taken:?}");
    let tips = std::fs::read(data.join("seal/tips.pub.asc")).expect("in place");
    accept.reverse();
    let (taken, _) = take(&parcel, &data, &accept, now()).expect("taken");
    assert!(taken.iter().all(Taken::settled), "{taken:?}");
    // Taken again, the list already in place isn't put in twice (found in the third review of #130).
    assert_eq!(std::fs::read(data.join("seal/tips.pub.asc")).expect("in place"), tips);
    assert!(!std::fs::read_dir(data.join("seal")).expect("reads").flatten().any(|e| e.file_name().to_string_lossy().ends_with(".old")));
    for bad in ["", "0x1234", "ABCD EFGH"] {
        let why = take(&parcel, &data, &[bad.to_owned()], now()).expect_err("refused").to_string();
        assert!(why.contains("40 or 64 hexadecimal digits") || why.contains("taken back already"), "{why}");
    }
    assert!(take(&parcel, &data, &accept, now()).expect_err("once").to_string().contains("taken back already"));
}

#[test]
fn one_take_at_a_time() {
    let dir = folder("lock");
    let data = dir.join("data");
    let parcel = dir.join("p.parcel");
    let manifest = make(&parcel, "Site", &data, &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    let _ = manifest;
    std::fs::write(data.join("parcels/.take.lock"), "process 1, from then\n").expect("writes");
    let why = take(&parcel, &data, &[], now()).expect_err("refused").to_string();
    assert!(why.contains("another take is running") && why.contains("process 1, from then"), "{why}");
}

#[cfg(unix)]
#[test]
fn a_test_is_never_found_through_a_link() {
    // Found in the second review of #130: in/ a link to somewhere else on the offline machine.
    let dir = folder("in-link");
    let data = dir.join("data");
    let (key, _) = first_keys(&dir, &data);
    let parcel = dir.join("c.parcel");
    let manifest = make(&parcel, "Site", &data, &[Wanted::CheckKeys("tips".into())], now()).expect("made");
    let elsewhere = dir.join("elsewhere");
    std::fs::rename(parcel.join("in"), &elsewhere).expect("moves");
    std::os::unix::fs::symlink(&elsewhere, parcel.join("in")).expect("links");
    let secret = read_secret(&key.secret, PASS).expect("unlocks");
    let why = check_keys(&parcel, &manifest.needs[0], &[(&secret, PASS)]).expect_err("refused").to_string();
    assert!(why.contains("folder of its own"), "{why}");
    // A test file that is a link is refused too.
    std::fs::remove_file(parcel.join("in")).expect("removes");
    std::fs::create_dir(parcel.join("in")).expect("makes");
    std::os::unix::fs::symlink(elsewhere.join(test_file("tips", &key.fingerprint)), parcel.join("in").join(test_file("tips", &key.fingerprint)))
        .expect("links");
    assert!(check_keys(&parcel, &manifest.needs[0], &[(&secret, PASS)]).is_err());
}

#[test]
fn an_older_parcel_never_puts_back_keys_a_newer_one_replaced() {
    // Found in the third review of #130: two parcels made from the same keys, the newer taken first.
    let dir = folder("older");
    let data = dir.join("data");
    first_keys(&dir, &data);
    let older = dir.join("older.parcel");
    let made = make(&older, "Site", &data, &[Wanted::MakeKeys("tips".into())], now()).expect("made");
    let (a, a2) = keys();
    make_keys(&older, &made.needs[0], &[&a, &a2]).expect("sent back");
    first_keys(&dir.join("newer"), &data);
    let now_there = std::fs::read(data.join("seal/tips.pub.asc")).expect("in place");
    let why = take(&older, &data, &[a.fingerprint.clone(), a2.fingerprint.clone()], now()).expect_err("refused").to_string();
    assert!(why.contains("make a new parcel"), "{why}");
    assert_eq!(std::fs::read(data.join("seal/tips.pub.asc")).expect("in place"), now_there);
}

#[test]
fn a_parcel_is_never_made_through_a_link() {
    let dir = folder("make-link");
    let elsewhere = dir.join("elsewhere");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&elsewhere, dir.join("p.parcel")).expect("links");
        let why = make(&dir.join("p.parcel"), "Site", &dir.join("data"), &[Wanted::MakeKeys("tips".into())], now()).expect_err("refused").to_string();
        assert!(why.contains("there already"), "{why}");
        assert!(!elsewhere.exists(), "nothing made where it leads");
    }
}

#[cfg(unix)]
#[test]
fn a_fifo_in_a_parcel_is_refused_without_waiting() {
    // Found in the third review of #130: a FIFO where a test goes would block a read that waits for a writer.
    let dir = folder("fifo");
    let data = dir.join("data");
    let (key, _) = first_keys(&dir, &data);
    let parcel = dir.join("c.parcel");
    let manifest = make(&parcel, "Site", &data, &[Wanted::CheckKeys("tips".into())], now()).expect("made");
    let test = parcel.join("in").join(test_file("tips", &key.fingerprint));
    std::fs::remove_file(&test).expect("removes");
    let made = std::process::Command::new("mkfifo").arg(&test).status().expect("mkfifo runs");
    assert!(made.success());
    let secret = read_secret(&key.secret, PASS).expect("unlocks");
    assert!(check_keys(&parcel, &manifest.needs[0], &[(&secret, PASS)]).is_err());
}

#[test]
fn tips_are_read_offline_and_only_which_were_read_comes_back() {
    use webcraft_offline::{open_tips, save_tip, send_read};
    let dir = folder("tips");
    let data = dir.join("data");
    let (key, spare) = first_keys(&dir, &data);
    let keys = Recipients::parse(&std::fs::read(data.join("seal/tips.pub.asc")).expect("in place")).expect("serve reads it");
    let stranger = make_key("Someone else", PASS).expect("a key");
    let to_stranger = Recipients::parse(stranger.public.as_bytes()).expect("reads");
    let said = ["message:\n    The ledger is kept in the cellar.\n", "message:\n    Ask for Ruth.\n"];
    let tips = vec![
        ("a1".to_owned(), keys.seal(said[0], now()).expect("sealed")),
        ("b-2".to_owned(), keys.seal(said[1], now()).expect("sealed")),
        ("x_9".to_owned(), to_stranger.seal("message:\n    not ours\n", now()).expect("sealed")),
    ];
    // Only sealed values travel, and only under ids that can name a file.
    let refused = |tips: Vec<(String, String)>, says: &str| {
        let parcel = dir.join(format!("refused-{}.parcel", says.len()));
        let why = make(&parcel, "Site", &data, &[Wanted::OpenTips { list: "tips".into(), tips }], now()).expect_err(says).to_string();
        assert!(why.contains(says), "{says}: {why}");
        assert!(!parcel.exists(), "nothing was made");
    };
    refused(vec![("p1".into(), "message: plain words".into())], "would travel readable");
    // Armoured like a sealed message, but its words are in the clear: it isn't sealed, whatever its armour says.
    let clear = pgp::composed::MessageBuilder::from_bytes("", "message:\n    in the clear\n".as_bytes().to_vec())
        .to_armored_string(rand08::rngs::OsRng, Default::default())
        .expect("armours");
    assert!(webcraft_model::sealed_ok(&clear), "the armour alone passes");
    refused(vec![("p2".into(), clear.clone())], "would travel readable");
    refused(vec![("../x".into(), tips[0].1.clone())], "letters, digits");
    let parcel = dir.join("tips.parcel");
    let manifest = make(&parcel, "The Quiet Ledger", &data, &[Wanted::OpenTips { list: "tips".into(), tips: tips.clone() }], now()).expect("made");
    let need = &manifest.needs[0];
    assert_eq!(need, &Need::OpenTips { list: "tips".into(), tips: vec!["a1".into(), "b-2".into(), "x_9".into()] });
    for entry in std::fs::read_dir(parcel.join("in")).expect("reads").flatten() {
        let text = std::fs::read_to_string(entry.path()).expect("reads");
        assert!(text.starts_with("-----BEGIN PGP MESSAGE-----") && !text.contains("cellar") && !text.contains("Ruth"));
    }
    // Opened with either key: the stranger's tip is said, not opened.
    for (made, pass) in [(&key, PASS), (&spare, SPARE)] {
        let secret = read_secret(&made.secret, pass).expect("unlocks");
        let opened = open_tips(&parcel, need, &[(&secret, pass)]).expect("opened");
        assert_eq!(opened.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a1", "b-2", "x_9"]);
        assert_eq!(opened[0].text.as_deref().ok(), Some(said[0]));
        assert_eq!(opened[1].text.as_deref().ok(), Some(said[1]));
        assert!(opened[2].text.as_ref().is_err_and(|e| e.0.contains("sealed to other keys")));
        assert!(!format!("{opened:?}").contains("cellar"), "a tip's words never reach a log");
    }
    let secret = read_secret(&key.secret, PASS).expect("unlocks");
    let opened = open_tips(&parcel, need, &[(&secret, PASS)]).expect("opened");
    // Saved outside the parcel only, never over a file.
    for inside in [parcel.clone(), parcel.join("out"), parcel.join("in")] {
        let why = save_tip(&inside, &parcel, "tips", &opened[0]).expect_err("refused").to_string();
        assert!(why.contains("never saved in the parcel"), "{why}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(parcel.join("out"), dir.join("link-to-out")).expect("links");
        assert!(save_tip(&dir.join("link-to-out"), &parcel, "tips", &opened[0]).is_err(), "a link to the parcel is refused");
    }
    assert!(save_tip(&dir.join("kept"), &parcel, "tips", &opened[0]).expect_err("no folder").to_string().contains("isn't there"));
    std::fs::create_dir(dir.join("kept")).expect("makes it");
    let first = save_tip(&dir.join("kept"), &parcel, "tips", &opened[0]).expect("saved");
    let second = save_tip(&dir.join("kept"), &parcel, "tips", &opened[0]).expect("saved again");
    assert!(first.ends_with("tips-a1.txt") && second.ends_with("tips-a1-2.txt"), "{first:?} {second:?}");
    assert_eq!(std::fs::read_to_string(&first).expect("reads"), said[0]);
    assert!(save_tip(&dir.join("kept"), &parcel, "tips", &opened[2]).expect_err("not opened").to_string().contains("nothing to save"));
    assert!(std::fs::read_dir(parcel.join("out")).expect("reads").next().is_none(), "nothing went into out/");
    // Only ids of the tips it carried go back, each once.
    for bad in [vec!["zz".to_owned()], vec!["a1".to_owned(), "a1".to_owned()], vec!["b-2".to_owned(), "a1".to_owned()], vec!["The ledger".to_owned()]]
    {
        assert!(send_read(&parcel, need, &bad).expect_err("refused").to_string().contains("only the ids"), "{bad:?}");
    }
    // Made up on the way back, the online side refuses it too.
    // Out of order too: an order chosen offline could carry what a tip said, a little at a time.
    for forged in ["zz\n", "a1\na1\n", "b-2\na1\n", "a1", "a1\r\n", "The ledger is kept in the cellar.\n"] {
        std::fs::write(parcel.join("out/tips.read.txt"), forged).expect("writes");
        let why = take(&parcel, &data, &[], now()).expect_err(forged).to_string();
        assert!(why.contains("isn't only ids of the tips it carried"), "{forged:?}: {why}");
    }
    std::fs::remove_file(parcel.join("out/tips.read.txt")).expect("removes");
    let (taken, _) = take(&parcel, &data, &[], now()).expect("taken");
    assert_eq!(taken, [Taken::NotDone { list: "tips".into(), file: "tips.read.txt".into() }], "not done until the sidecar says so");
    send_read(&parcel, need, &["b-2".to_owned()]).expect("sent");
    assert_eq!(std::fs::read_to_string(parcel.join("out/tips.read.txt")).expect("reads"), "b-2\n");
    let (taken, _) = take(&parcel, &data, &[], now()).expect("taken");
    assert_eq!(taken, [Taken::Opened { list: "tips".into(), read: vec!["b-2".into()] }]);
    assert!(taken[0].settled());
    assert!(take(&parcel, &data, &[], now()).expect_err("once").to_string().contains("taken back already"));
    // A tip swapped on the way for one in the clear is said, not shown.
    let swapped = dir.join("swapped.parcel");
    let manifest = make(&swapped, "Site", &data, &[Wanted::OpenTips { list: "tips".into(), tips: tips[..2].to_vec() }], now()).expect("made");
    std::fs::write(swapped.join("in/tips.tip.b-2.asc"), &clear).expect("swaps it");
    let opened = open_tips(&swapped, &manifest.needs[0], &[(&secret, PASS)]).expect("opened");
    assert_eq!(opened[0].text.as_deref().ok(), Some(said[0]));
    assert!(opened[1].text.as_ref().is_err_and(|e| e.0.contains("isn't a sealed tip")), "{:?}", opened[1]);
    // A wrong passphrase opens nothing.
    assert!(
        open_tips(&swapped, &manifest.needs[0], &[(&secret, "not the passphrase at all")])
            .expect_err("locked")
            .to_string()
            .contains("doesn't unlock")
    );
    // Saying nothing is an empty file: opened, and no ids.
    let quiet = dir.join("quiet.parcel");
    let manifest = make(&quiet, "Site", &data, &[Wanted::OpenTips { list: "tips".into(), tips: tips[..1].to_vec() }], now()).expect("made");
    send_read(&quiet, &manifest.needs[0], &[]).expect("sent");
    assert_eq!(std::fs::read(quiet.join("out/tips.read.txt")).expect("reads"), b"");
    let (taken, _) = take(&quiet, &data, &[], now()).expect("taken");
    assert_eq!(taken, [Taken::Opened { list: "tips".into(), read: Vec::new() }]);
}
