//! `webcraft-cli gather` (WC-41) on the search sample, over a small web server on this machine: pages come in, are brought up to date, and go
//! with their page or their site.

#[path = "../../../crates/check/tests/common/mod.rs"]
mod web;

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{fresh_folder, run};
use web::{Resp, Server};

struct Search {
    site: PathBuf,
    folder: PathBuf,
}

impl Search {
    fn run(&self, command: &str, args: &[&str]) -> (bool, String) {
        let (site, data) = (self.site.to_str().expect("UTF-8"), self.folder.join("data"));
        let head = [command, site, "--data", data.to_str().expect("UTF-8")];
        let all: Vec<&std::ffi::OsStr> = head.iter().chain(args).map(std::ffi::OsStr::new).collect();
        let out = run(&all);
        (out.status.success(), String::from_utf8(out.stdout).expect("UTF-8") + &String::from_utf8(out.stderr).expect("UTF-8"))
    }

    fn gather(&self) -> String {
        let (well, said) = self.run("gather", &["pages", "--wait", "0", "--near", "--most", "9"]);
        assert!(well, "{said}");
        said
    }

    fn sites(&self, csv: &str) {
        let file = self.folder.join("sites.csv");
        std::fs::write(&file, csv).expect("writes");
        let (well, said) = self.run("rows", &["import", "sites", file.to_str().expect("UTF-8")]);
        assert!(well, "{said}");
    }

    fn pages(&self) -> String {
        self.run("rows", &["export", "pages"]).1
    }
}

#[test]
fn pages_come_in_are_brought_up_to_date_and_go_with_their_page_or_their_site() {
    let visit = AtomicUsize::new(0);
    let web = Server::start(move |_, _, path| {
        let first = match path {
            "/" => visit.fetch_add(1, Ordering::SeqCst) == 0,
            _ => visit.load(Ordering::SeqCst) == 1,
        };
        match path {
            "/" => Resp::html(
                "<title>Home</title><meta name=description content='All about  lamps.'><p><a href=/one>1</a> <a href=/two>2</a><p><a href=/no>3</a>",
            ),
            "/one" if first => Resp::html(&format!("<title>One</title>{}", "Words and words. ".repeat(40))),
            "/one" => Resp::html("<title>One, again</title>Few."),
            "/two" if first => Resp::html("<title>Two</title>Soon gone."),
            "/no" => Resp::html("<meta name=robots content=noindex>Keep out."),
            _ => Resp::status(404),
        }
    });
    let s = Search { site: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/finder/finder.webcraft"), folder: fresh_folder("gather") };
    std::fs::create_dir(s.folder.join("data")).expect("makes the folder");
    std::fs::write(s.folder.join("data/site.db"), "").expect("an empty database");
    assert_eq!(s.gather(), "no site is listed to read\n");

    let base = &web.base;
    s.sites(&format!("name,address,about,listed\nLamps,{base}/,About lamps,yes\nWaiting,{base}/later/,Not looked at yet,no\n"));
    assert_eq!(s.gather(), format!("{base}/: 3 new, 0 read again, 0 removed; 1 asked not to be kept\n"));
    let kept = s.pages();
    assert!(kept.contains(&format!("{base}/,Home,All about lamps.,1 2 3,")), "{kept}");
    assert!(kept.contains("Words and words. Words and…,"), "an opening is cut between two words: {kept}");
    assert!(!kept.contains("Keep out") && !web.paths().contains(&"/later/".to_owned()), "{kept}");

    assert_eq!(s.gather(), format!("{base}/: 0 new, 2 read again, 1 removed; 1 asked not to be kept\n"));
    let kept = s.pages();
    assert!(kept.contains("\"One, again\",Few.,Few.,") && !kept.contains("Soon gone"), "{kept}");

    // Taken off the list, its pages go at the next reading, which asks it for nothing.
    let (_, sites) = s.run("rows", &["export", "sites"]);
    s.sites(&sites.replace(",yes", ",no"));
    let asked = web.paths().len();
    assert_eq!(s.gather(), format!("no site is listed to read\n{base}/: 0 new, 0 read again, 2 removed\n"));
    assert_eq!((web.paths().len(), s.pages().lines().count()), (asked, 1), "only the line of names is left");

    // It says what a collection lacks, and keeps to the internet unless told otherwise.
    let (well, said) = s.run("gather", &["asks"]);
    assert!(!well && said.contains("asks needs a field \"title\" that is a text"), "{said}");
    s.sites(&sites);
    let (well, said) = s.run("gather", &["pages", "--wait", "0"]);
    assert!(well && said.contains("0 new") && said.contains("couldn't be read"), "{said}");
    assert_eq!(web.paths().len(), asked);
}
