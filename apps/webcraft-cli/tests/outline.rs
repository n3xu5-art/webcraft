//! `webcraft-cli outline` (#203f): an OPML file read as commands that `apply` takes, and the list written back as the same outline.

mod common;

use common::{fresh_folder, run, site};
use webcraft_model::file::{from_json, to_json};

const SUBSCRIPTIONS: &str = include_str!("../../../crates/import/tests/opml/subscriptions.opml");

#[test]
fn an_outline_read_applied_and_written_back_is_the_same_list() {
    let folder = fresh_folder("outline-round-trip");
    let opml = folder.join("subscriptions.opml");
    std::fs::write(&opml, SUBSCRIPTIONS).expect("writes");
    let read = run(&["outline".as_ref(), "read".as_ref(), opml.as_ref()]);
    assert_eq!(read.status.code(), Some(0), "{}", String::from_utf8_lossy(&read.stderr));
    assert!(String::from_utf8_lossy(&read.stderr).contains("not kept: the \"category\" of an outline"), "{}", String::from_utf8_lossy(&read.stderr));
    let commands = folder.join("commands.json");
    std::fs::write(&commands, &read.stdout).expect("writes");
    let site_file = folder.join("site.webcraft");
    let slug = site().pages[0].slug.clone();
    std::fs::write(&site_file, to_json(&site()).expect("saves")).expect("writes");
    let applied = run(&["apply".as_ref(), site_file.as_ref(), commands.as_ref(), "--page".as_ref(), slug.as_ref()]);
    assert_eq!(applied.status.code(), Some(0), "{}", String::from_utf8_lossy(&applied.stderr));
    let changed = from_json(&std::fs::read_to_string(&site_file).expect("reads")).expect("opens");
    let list = &changed.pages[0].body[0];
    assert_eq!(list, &webcraft_import::opml::read_opml(SUBSCRIPTIONS.as_bytes()).expect("reads").list);

    let out = folder.join("out.opml");
    let wrote = run(&[
        "outline".as_ref(),
        "write".as_ref(),
        site_file.as_ref(),
        "--page".as_ref(),
        slug.as_ref(),
        "--path".as_ref(),
        "0".as_ref(),
        "--title".as_ref(),
        "Mine".as_ref(),
        "--out".as_ref(),
        out.as_ref(),
    ]);
    assert_eq!(wrote.status.code(), Some(0), "{}", String::from_utf8_lossy(&wrote.stderr));
    let back = webcraft_import::opml::read_opml(&std::fs::read(&out).expect("written")).expect("reads back");
    assert_eq!((&back.list, back.title.as_deref()), (list, Some("Mine")));

    // Something that isn't a list is refused with a sentence.
    let not = run(&["outline".as_ref(), "write".as_ref(), site_file.as_ref(), "--page".as_ref(), slug.as_ref(), "--path".as_ref(), "1".as_ref()]);
    assert_eq!(not.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&not.stderr).contains("is not a list"), "{}", String::from_utf8_lossy(&not.stderr));
}
