//! WC-37a: a parcel made on the online side, worked here as the sidecar will, and taken back (`docs/design.md` §28). Real files, keys made
//! here, and GnuPG where it is installed (always in CI).

use std::path::{Path, PathBuf};

use webcraft_offline::{Made, check_keys, make_key, make_keys, open, read_secret, send_back};
use webcraft_parcel::{Manifest, Need, Taken, Wanted, make, take};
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
    let (taken, left) = take(&parcel, data).expect("taken");
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(taken, [Taken::Installed { list: "tips".into(), fingerprints: vec![key.fingerprint.clone(), spare.fingerprint.clone()] }]);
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
    // A second time keeps the file it replaces.
    first_keys(&dir.join("again"), &data);
    assert!(data.join("seal/tips.pub.asc.old").exists());
}

#[test]
fn a_check_says_which_keys_opened_the_test() {
    let dir = folder("check");
    let data = dir.join("data");
    let (key, spare) = first_keys(&dir, &data);
    let parcel = dir.join("check.parcel");
    let manifest = make(&parcel, "The Quiet Ledger", &data, &[Wanted::CheckKeys("tips".into())], now()).expect("made");
    let need = &manifest.needs[0];
    let (key, spare) = (read_secret(&key.secret, PASS).expect("unlocks"), read_secret(&spare.secret, SPARE).expect("unlocks"));
    let stranger = make_key("Someone else", PASS).expect("a key");
    let stranger = read_secret(&stranger.secret, PASS).expect("unlocks");
    let said = check_keys(&parcel, need, &[(&key, PASS), (&spare, SPARE), (&stranger, PASS)]).expect("checked");
    assert_eq!(said.iter().map(|(_, ok)| *ok).collect::<Vec<_>>(), [true, true, false]);
    let (taken, _) = take(&parcel, &data).expect("taken");
    let [Taken::Checked { opened, not, .. }] = taken.as_slice() else { panic!("{taken:?}") };
    assert_eq!(opened, &[key.fingerprint.clone(), spare.fingerprint.clone()]);
    assert_eq!(not.len(), 1);
    // An answer that names the right key but not what the test said is not believed.
    let line = format!("{} opened {}\n", key.fingerprint, "0".repeat(64));
    std::fs::write(parcel.join("out/tips.check.txt"), line).expect("writes");
    let (taken, _) = take(&parcel, &data).expect("taken");
    let [Taken::Checked { opened, not, .. }] = taken.as_slice() else { panic!("{taken:?}") };
    assert!(opened.is_empty() && not[0].1.contains("something else"), "{taken:?}");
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
    let why = take(&parcel, &data).expect_err("refused").to_string();
    assert!(why.contains("SECRET key"), "{why}");
    assert!(!data.join("seal/tips.pub.asc").exists());
    std::fs::write(parcel.join("out/tips.pub.asc"), format!("{}\n{}", key.public, spare.public)).expect("writes");
    let (_, left) = take(&parcel, &data).expect("taken");
    assert_eq!(left, ["stolen.txt"]);
}

#[test]
fn a_hostile_parcel_is_refused_with_a_sentence() {
    let dir = folder("hostile");
    let good = serde_json::json!({"format": "webcraft-parcel", "version": 1, "site": "S", "made": "2026-12-11T00:00:00Z", "needs": [{"kind": "makeKeys", "list": "tips"}]});
    let cases = [
        (serde_json::json!({"kind": "runThis", "command": "rm"}), "doesn't know"),
        (serde_json::json!({"kind": "makeKeys", "list": "../../etc"}), "list of keys"),
        (serde_json::json!({"kind": "checkKeys", "list": "tips", "expect": "zz"}), "64 lower-case"),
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
    for (file, says) in [(many, "1 to 64"), (twice, "twice"), (newer, "newer one")] {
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
