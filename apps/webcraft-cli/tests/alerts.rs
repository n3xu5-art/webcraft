//! `webcraft-cli serve --alerts-test` (WC-22e2): one test alert through each channel in `--data/alerts.toml`, a line for each, and the
//! exit code says whether all went. Uses the mail folder only, so no network is needed.

mod common;

use std::path::Path;

use common::{fresh_folder, run};

const CONTACT: &str = "docs/examples/wc13b1/contact.webcraft";

fn site() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(CONTACT)
}

#[test]
fn the_test_writes_one_alert_to_the_mail_folder_and_starts_nothing() {
    let data = fresh_folder("alerts-test-mail");
    std::fs::write(data.join("alerts.toml"), "mail = true\n").expect("written");
    let out = run(&["serve".as_ref(), site().as_os_str(), "--data".as_ref(), data.as_os_str(), "--alerts-test".as_ref()]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
    assert!(said.starts_with("mail: written to outbox/"), "{said}");
    let files: Vec<_> = std::fs::read_dir(data.join("outbox")).expect("the outbox").collect();
    assert_eq!(files.len(), 1);
}

#[test]
fn with_no_alerts_file_the_test_says_so_and_fails() {
    let data = fresh_folder("alerts-test-none");
    let out = run(&["serve".as_ref(), site().as_os_str(), "--data".as_ref(), data.as_os_str(), "--alerts-test".as_ref()]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("there is no alerts.toml"));
}
