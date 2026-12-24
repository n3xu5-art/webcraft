//! A draft carries the local files the pages refer to (WC issue 30): they reach the host, stay after make-live, and are read only
//! from inside the site's folder.

use std::fs;
use std::path::{Path, PathBuf};

use webcraft_export::{FileFault, Problem};
use webcraft_model::{Alt, Element, HostRef, Page, Site, Tag, Theme};
use webcraft_publish::{Memory, Reply, Request, Setup, assets_of, perform, read_site_file};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("webcraft-assets-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

/// Bytes that are not text, so a draft that went through `String` would show.
const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0xff, 0xfe, 0x00, 0x80];

fn site(host: Option<HostRef>, images: &[&str]) -> Site {
    let mut body = vec![Element::new(Tag::Main, "Main").with_text("Chairs")];
    for src in images {
        body.push(Element::new(Tag::Img { src: (*src).to_owned(), alt: Alt::Text("A chair".into()) }, "Picture"));
    }
    Site {
        style_island: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        name: "Chair Co.".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        fonts: vec![],
        theme: Theme::default(),
        handover: false,
        designer: None,
        handover_note: None,
        host,
    }
}

fn connect(dir: &Path, store: &Memory) -> HostRef {
    let setup = Setup::Folder { path: dir.display().to_string(), gate: None, live_at_top: false };
    match perform(Request::Connect { setup }, store, None) {
        Reply::Connected { host, .. } => host,
        Reply::Failed(e) => panic!("connect: {e}"),
        _ => panic!("connect"),
    }
}

fn draft(host: &HostRef, store: &Memory, site: &Site, folder: &Path) -> String {
    let assets = assets_of(site, |rel| read_site_file(folder, rel)).expect("assets");
    match perform(Request::Draft { host: host.clone(), site: Box::new(site.clone()), assets }, store, None) {
        Reply::Drafted(d) => d.id,
        Reply::Failed(e) => panic!("draft: {e}"),
        _ => panic!("draft"),
    }
}

#[test]
fn a_picture_is_in_the_draft_and_stays_after_make_live() {
    let (host_dir, site_dir) = (tmp("host"), tmp("site"));
    fs::create_dir_all(site_dir.join("images")).expect("mkdir");
    fs::write(site_dir.join("images/chair.png"), PNG).expect("write");
    let store = Memory::default();
    let host = connect(&host_dir, &store);
    let site = site(Some(host.clone()), &["images/chair.png", "https://cdn.example.com/never.png"]);

    let id = draft(&host, &store, &site, &site_dir);
    assert_eq!(fs::read(host_dir.join("drafts/1/images/chair.png")).expect("review copy"), PNG, "the draft shows the picture");
    assert_eq!(fs::read(host_dir.join("staged/1/images/chair.png")).expect("plain copy"), PNG, "the plain build has it too");
    assert!(!host_dir.join("drafts/1/https:").exists() && !host_dir.join("drafts/1/cdn.example.com").exists(), "a remote address is left alone");

    assert!(matches!(perform(Request::Promote { host: host.clone(), draft: id }, &store, None), Reply::Promoted(_)));
    assert_eq!(fs::read(host_dir.join("live/images/chair.png")).expect("live copy"), PNG);
    assert_eq!(fs::read(host_dir.join("versions/1/images/chair.png")).expect("kept version"), PNG);

    // The next draft names no picture: going live removes what the site no longer uses, and a draft that still names it keeps it.
    let again = draft(&host, &store, &site, &site_dir);
    assert!(matches!(perform(Request::Promote { host: host.clone(), draft: again }, &store, None), Reply::Promoted(_)));
    assert_eq!(fs::read(host_dir.join("live/images/chair.png")).expect("still live"), PNG, "make-live keeps the site's files");
    let bare = Site { pages: vec![Page { body: vec![Element::new(Tag::Main, "Main").with_text("x")], ..site.pages[0].clone() }], ..site.clone() };
    let third = draft(&host, &store, &bare, &site_dir);
    assert!(matches!(perform(Request::Promote { host: host.clone(), draft: third }, &store, None), Reply::Promoted(_)));
    assert!(!host_dir.join("live/images/chair.png").exists(), "a file no page names any more goes with the version that dropped it");
}

#[test]
fn a_missing_picture_is_a_problem_and_nothing_is_read_for_a_remote_one() {
    let site_dir = tmp("missing");
    let site = site(None, &["images/gone.png", "https://cdn.example.com/x.png", "http://example.com/y.png"]);
    let mut asked = Vec::new();
    let problems = assets_of(&site, |rel| {
        asked.push(rel.to_owned());
        read_site_file(&site_dir, rel)
    })
    .expect_err("a problem");
    assert_eq!(asked, vec!["images/gone.png".to_owned()], "a remote picture is never fetched or read");
    assert_eq!(problems.len(), 1);
    assert!(matches!(&problems[0], Problem::FileUnusable { file, fault: FileFault::Missing, .. } if file == "images/gone.png"), "{problems:?}");
}

#[test]
fn a_path_out_of_the_folder_and_a_link_are_refused() {
    let (site_dir, outside) = (tmp("refuse"), tmp("outside"));
    fs::write(outside.join("secret.png"), PNG).expect("write");
    fs::create_dir_all(site_dir.join("images")).expect("mkdir");
    fs::write(site_dir.join("images/ok.png"), PNG).expect("write");
    assert_eq!(read_site_file(&site_dir, "images/ok.png"), Ok(PNG.to_vec()));
    for bad in ["../x.png", "images/../../x.png", "/etc/passwd", "images\\ok.png", "images//ok.png", ""] {
        assert_eq!(read_site_file(&site_dir, bad), Err(FileFault::Outside), "{bad:?}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(outside.join("secret.png"), site_dir.join("images/link.png")).expect("link");
        symlink(&outside, site_dir.join("linked")).expect("dir link");
        assert_eq!(read_site_file(&site_dir, "images/link.png"), Err(FileFault::NotPlain), "a link to a file");
        assert_eq!(read_site_file(&site_dir, "linked/secret.png"), Err(FileFault::NotPlain), "a link on the way");
        let site = site(None, &["images/link.png", "linked/secret.png", "../secret.png"]);
        let problems = assets_of(&site, |rel| read_site_file(&site_dir, rel)).expect_err("problems");
        assert_eq!(problems.len(), 3, "{problems:?}");
    }
    assert_eq!(read_site_file(&site_dir, "images"), Err(FileFault::NotPlain), "a folder is not a file");
    assert_eq!(read_site_file(&site_dir, "images/none.png"), Err(FileFault::Missing));
}

#[test]
fn a_file_over_the_limit_is_refused() {
    let site_dir = tmp("big");
    let big = fs::File::create(site_dir.join("big.png")).expect("create");
    big.set_len(webcraft_publish::store::MAX_FILE_BYTES + 1).expect("len");
    assert_eq!(read_site_file(&site_dir, "big.png"), Err(FileFault::TooBig));
}

#[test]
fn a_file_with_the_name_of_a_pages_or_webcrafts_own_is_refused_by_the_host() {
    let host_dir = tmp("clash");
    let store = Memory::default();
    let host = connect(&host_dir, &store);
    let site = site(Some(host.clone()), &[]);
    for name in ["_webcraft/x.png", "_draft/x.png", ".webcraft-host"] {
        let assets = vec![webcraft_publish::Asset { path: name.to_owned(), bytes: vec![1] }];
        let reply = perform(Request::Draft { host: host.clone(), site: Box::new(site.clone()), assets }, &store, None);
        assert!(matches!(reply, Reply::Failed(_)), "{name}");
    }
    let page = vec![webcraft_publish::Asset { path: "index.html".to_owned(), bytes: vec![1] }];
    assert!(matches!(perform(Request::Draft { host: host.clone(), site: Box::new(site), assets: page }, &store, None), Reply::Failed(_)));
    assert!(!host_dir.join("drafts").exists(), "nothing was written");
}
