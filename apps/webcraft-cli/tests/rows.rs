//! `webcraft-cli rows` (WC-38f) on the CRM sample: contacts in from a file, out to one, and what it says when a line can't be taken.

mod common;

use std::ffi::OsStr;
use std::path::Path;

use common::{fresh_folder, run};

/// Runs `rows` over the CRM in `folder` and gives its exit code, what it printed and what it complained of.
fn rows(folder: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/crm/crm.webcraft");
    let data = folder.join("data");
    let mut all: Vec<&OsStr> = vec!["rows".as_ref(), site.as_ref(), "--data".as_ref(), data.as_ref()];
    all.extend(args.iter().map(OsStr::new));
    let out = run(&all);
    (out.status.code(), String::from_utf8(out.stdout).expect("UTF-8"), String::from_utf8(out.stderr).expect("UTF-8"))
}

#[test]
fn contacts_come_in_from_a_file_and_go_out_to_one() {
    let folder = fresh_folder("rows");
    let path = |name: &str| folder.join(name).to_str().expect("UTF-8").to_owned();
    let (code, _, why) = rows(&folder, &["export", "contacts"]);
    assert!(code != Some(0) && why.contains("when the site is first served"), "{why}");
    std::fs::create_dir(folder.join("data")).expect("makes the folder");
    std::fs::write(folder.join("data/site.db"), "").expect("an empty database");

    std::fs::write(path("in.csv"), "Name,Phone\nZoë Ng,+1 555 0100\n,1\n").expect("writes");
    let (code, said, _) = rows(&folder, &["import", "contacts", &path("in.csv")]);
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(
        said,
        "line 3: name: is required\n1 would be added, 0 would be changed, 1 refused\nnothing was brought in: mend those lines, or add --partly to leave them out\n"
    );
    let (code, said, _) = rows(&folder, &["import", "contacts", &path("in.csv"), "--partly", "--try"]);
    assert!(code == Some(1) && said.ends_with("nothing was brought in: this was only a try\n"), "{said}");
    let (code, said, _) = rows(&folder, &["import", "contacts", &path("in.csv"), "--partly"]);
    assert_eq!((code, said.as_str()), (Some(1), "line 3: name: is required\n1 added, 0 changed, 1 refused\n"));

    let (code, printed, _) = rows(&folder, &["export", "contacts"]);
    assert!(code == Some(0) && printed.starts_with("\u{feff}id,name,company,email,phone\r\n"), "{printed}");
    assert!(printed.ends_with(",Zoë Ng,,,'+1 555 0100\r\n"), "{printed}");
    let (code, said, _) = rows(&folder, &["export", "contacts", "--out", &path("out.csv")]);
    assert!(code == Some(0) && said.contains("it isn't encrypted"), "{said}");
    assert_eq!(std::fs::read_to_string(path("out.csv")).expect("reads"), printed);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path("out.csv")).expect("is there").permissions().mode();
        assert_eq!(mode & 0o077, 0, "others can read it: {mode:o}");
    }
    // A file that is there is never written over.
    let (code, _, _) = rows(&folder, &["export", "contacts", "--out", &path("out.csv")]);
    assert_ne!(code, Some(0));
    let (code, said, _) = rows(&folder, &["import", "contacts", &path("out.csv")]);
    assert_eq!((code, said.as_str()), (Some(0), "0 added, 1 changed, 0 refused\n"));

    std::fs::write(path("old.csv"), b"name\nZo\xeb\n").expect("writes");
    let (code, _, why) = rows(&folder, &["import", "contacts", &path("old.csv")]);
    assert!(code != Some(0) && why.contains("save it from the spreadsheet as \"CSV UTF-8\""), "{why}");
}
