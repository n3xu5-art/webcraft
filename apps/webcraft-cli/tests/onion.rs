//! `webcraft-cli serve --onion` (WC-25b) from the command line: `--print-torrc` prints and starts nothing, and the flag rules are
//! refused with a sentence before anything is served.

mod common;

use common::{fresh_folder, run};
use webcraft_model::Profile;
use webcraft_model::file::{from_json, to_json};

const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");

fn site_file(folder: &std::path::Path, profile: Profile) -> std::path::PathBuf {
    let mut site = from_json(CONTACT).expect("the example opens");
    site.profile = profile;
    let path = folder.join("site.webcraft");
    std::fs::write(&path, to_json(&site).expect("saves")).expect("writes the site");
    path
}

fn say(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn print_torrc_prints_the_lines_and_starts_nothing() {
    let folder = fresh_folder("torrc");
    let site = site_file(&folder, Profile::Onion);
    let out = run(&["serve".as_ref(), site.as_os_str(), "--onion".as_ref(), "--print-torrc".as_ref(), "/var/lib/tor/webcraft-site".as_ref()]);
    assert!(out.status.success(), "{}", say(&out.stderr));
    let text = say(&out.stdout);
    assert!(text.contains("HiddenServiceDir /var/lib/tor/webcraft-site\n"), "{text}");
    assert!(text.contains("HiddenServicePort 80 127.0.0.1:8080\n"), "{text}");
    assert!(text.contains("HiddenServiceExportCircuitID haproxy\n") && text.contains("0.4.8"), "{text}");
    assert!(out.stderr.is_empty(), "{}", say(&out.stderr));
    assert!(!folder.join("webcraft-data").exists(), "nothing was started or made");
    std::fs::remove_dir_all(&folder).expect("removes the folder");
}

#[test]
fn print_torrc_needs_onion() {
    let folder = fresh_folder("torrc-alone");
    let site = site_file(&folder, Profile::Onion);
    let out = run(&["serve".as_ref(), site.as_os_str(), "--print-torrc".as_ref(), "/var/lib/tor/x".as_ref()]);
    assert!(!out.status.success());
    assert!(say(&out.stderr).contains("--onion"), "{}", say(&out.stderr));
    std::fs::remove_dir_all(&folder).expect("removes the folder");
}

#[test]
fn the_flag_and_the_profile_go_together_and_nothing_starts_without_them() {
    let folder = fresh_folder("flags");
    let data = folder.join("data");
    let plain = site_file(&folder, Profile::None);
    let out = run(&["serve".as_ref(), plain.as_os_str(), "--onion".as_ref(), "--data".as_ref(), data.as_os_str()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(say(&out.stderr).contains("--onion needs a site with the onion profile"), "{}", say(&out.stderr));
    let onion = site_file(&folder, Profile::Onion);
    let out = run(&["serve".as_ref(), onion.as_os_str(), "--data".as_ref(), data.as_os_str()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(say(&out.stderr).contains("only with --onion"), "{}", say(&out.stderr));
    let out = run(&[
        "serve".as_ref(),
        onion.as_os_str(),
        "--onion".as_ref(),
        "--listen".as_ref(),
        "0.0.0.0:8080".as_ref(),
        "--data".as_ref(),
        data.as_os_str(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(say(&out.stderr).contains("--onion listens on this machine only"), "{}", say(&out.stderr));
    assert!(!data.join("site.db").exists());
    std::fs::remove_dir_all(&folder).expect("removes the folder");
}
