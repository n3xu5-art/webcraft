//! `webcraft-cli serve --print-limits` (design §38): prints the limits a server on `--data` keeps to, as a `limits.toml`, and starts
//! nothing.

mod common;

use common::{fresh_folder, run};

const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");

fn say(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn print_limits_prints_todays_values_or_the_folders_and_starts_nothing() {
    let folder = fresh_folder("print-limits");
    let site = folder.join("site.webcraft");
    std::fs::write(&site, CONTACT).expect("writes the site");
    let data = folder.join("data");
    let out = run(&["serve".as_ref(), site.as_os_str(), "--data".as_ref(), data.as_os_str(), "--print-limits".as_ref()]);
    assert!(out.status.success(), "{}", say(&out.stderr));
    let text = say(&out.stdout);
    assert!(text.contains("posts.burst = 60\n") && text.contains("pages.rows = 0\n"), "{text}");
    assert!(!data.exists(), "nothing was started or made");
    // What it prints is a file the server reads back; a key it sets shows in the next print.
    std::fs::create_dir_all(&data).expect("folder");
    std::fs::write(data.join("limits.toml"), text.replace("posts.burst = 60\n", "posts.burst = 7\n")).expect("writes");
    let out = run(&["serve".as_ref(), site.as_os_str(), "--data".as_ref(), data.as_os_str(), "--print-limits".as_ref()]);
    assert!(out.status.success(), "{}", say(&out.stderr));
    assert!(say(&out.stdout).contains("posts.burst = 7\n"), "{}", say(&out.stdout));
    // A file that is wrong is refused with its line.
    std::fs::write(data.join("limits.toml"), "posts.burst = many\n").expect("writes");
    let out = run(&["serve".as_ref(), site.as_os_str(), "--data".as_ref(), data.as_os_str(), "--print-limits".as_ref()]);
    assert!(!out.status.success());
    assert!(say(&out.stderr).contains("line 1"), "{}", say(&out.stderr));
    std::fs::remove_dir_all(&folder).expect("removes the folder");
}
