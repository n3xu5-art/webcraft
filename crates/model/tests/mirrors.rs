//! WC-34: one design published more than once (`docs/design.md` §26). What a version of a site is, what is refused, and the file.

use webcraft_model::file::{FileError, file_version, from_json, from_json_up_to, to_json};
use webcraft_model::{MAIN, MAX_MIRRORS, Mirror, Profile, Site, mirrors_ok};

const LEDGER: &str = include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft");

fn ledger() -> Site {
    from_json(LEDGER).expect("opens")
}

fn mirror(id: &str) -> Mirror {
    Mirror { id: id.into(), name: None, profile: Profile::None, sign_in: None, address: None }
}

fn texts(site: &Site) -> String {
    format!("{:?}", site.pages)
}

#[test]
fn a_version_is_a_plain_site_with_only_what_it_shows() {
    let site = ledger();
    let main = site.version(MAIN).expect("the site itself");
    let onion = site.version("onion").expect("the mirror");
    for (version, has, hasnt) in [(&main, "Read it here or on our onion mirror", "on Tor"), (&onion, "on Tor", "on our onion mirror")] {
        let all = texts(version);
        assert!(all.contains(has) && !all.contains(hasnt), "{hasnt}");
        assert!(version.mirrors.is_empty() && !all.contains("shown_on: [\""));
        // It is a site like any other: it saves, and opens the same.
        let mut again = from_json(&to_json(version).expect("saves")).expect("opens");
        again.mirror.clone_from(&version.mirror);
        assert_eq!(again, *version);
    }
    assert_eq!(
        (main.name.as_str(), main.profile, main.backend.auth[0].id.as_str(), main.mirror.as_deref()),
        ("The Quiet Ledger", Profile::None, "n3xu5", None)
    );
    assert_eq!(
        (onion.name.as_str(), onion.profile, onion.backend.auth[0].id.as_str(), onion.mirror.as_deref()),
        ("The Quiet Ledger (onion)", Profile::Onion, "here", Some("onion"))
    );
    assert_eq!(onion.backend.flows, main.backend.flows, "the backend is one design");
    assert!(site.version("nope").is_none());
    // The main version is what is published; a site with no mirrors is itself, not a copy.
    assert_eq!(*site.published(), main);
    assert!(matches!(main.published(), std::borrow::Cow::Borrowed(_)));
}

#[test]
fn a_mirror_that_says_nothing_is_the_site_but_for_its_profile_and_host() {
    let mut site = ledger();
    site.profile = Profile::Onion;
    site.mirrors = vec![mirror("plain")];
    for page in &mut site.pages {
        for el in &mut page.body {
            el.children.iter_mut().for_each(|c| c.shown_on.clear());
        }
    }
    let plain = site.version("plain").expect("there");
    assert_eq!((&plain.name, &plain.backend, &plain.pages), (&site.name, &site.backend, &site.pages));
    assert_eq!(plain.profile, Profile::None, "a mirror's profile is its own, never the site's");
}

#[test]
fn a_path_in_a_version_leads_to_the_element_in_the_site() {
    let site = ledger();
    let tip = |s: &Site| s.pages.iter().position(|p| p.slug == "tipline").expect("the page");
    let onion = site.version("onion").expect("the mirror");
    // Main content, then: heading, the onion's paragraph (2 in the site), the form (3 in the site).
    let form = &onion.pages[tip(&onion)].body[1].children[2];
    assert_eq!(form.name, "Tip form");
    assert_eq!(site.path_in_all("onion", "tipline", &[1, 2, 0]), [1, 3, 0]);
    assert_eq!(site.path_in_all("onion", "tipline", &[1, 1]), [1, 2]);
    assert_eq!(site.path_in_all(MAIN, "tipline", &[1, 1]), [1, 1]);
    assert_eq!(site.path_in_all(MAIN, "tipline", &[9, 9]), [9, 9], "a path to nothing is left alone");
    assert_eq!(site.path_in_all(MAIN, "nope", &[0]), [0]);
}

/// One thing done to the ledger that breaks a rule.
type Change = Box<dyn Fn(&mut Site)>;

#[test]
fn what_cant_be_used_is_refused_by_the_file_with_a_sentence() {
    let cases: Vec<(Change, &str)> = vec![
        (Box::new(|s| s.mirrors.push(mirror("onion"))), "two mirrors are called"),
        (Box::new(|s| s.mirrors.push(mirror(MAIN))), "that is the site itself"),
        (Box::new(|s| s.mirrors.push(mirror("Tor"))), "isn't 1 to 32 of"),
        (Box::new(|s| s.mirrors.push(mirror(""))), "isn't 1 to 32 of"),
        (Box::new(|s| s.mirrors.push(mirror(&"a".repeat(33)))), "isn't 1 to 32 of"),
        (Box::new(|s| s.mirrors = (0..=MAX_MIRRORS).map(|i| mirror(&format!("m{i}"))).collect()), "at most 8 mirrors"),
        (Box::new(|s| s.mirrors[0].name = Some(" ".into())), "isn't one line"),
        (Box::new(|s| s.mirrors[0].name = Some("a\nb".into())), "isn't one line"),
        (Box::new(|s| s.mirrors[0].sign_in.as_mut().expect("has one")[0].label = String::new()), "label is one line"),
        (Box::new(|s| s.mirrors.clear()), "isn't a mirror of the site"),
        (Box::new(|s| s.pages[0].body[1].children[1].shown_on = vec![MAIN.into(), MAIN.into()]), "says twice"),
    ];
    for (change, says) in cases {
        let mut site = ledger();
        change(&mut site);
        let why = mirrors_ok(&site).expect_err(says).to_string();
        assert!(why.contains(says), "{why}");
        assert!(matches!(to_json(&site), Err(FileError::WouldNotReopen(w)) if w.contains(says)), "{says}");
    }
}

#[test]
fn a_file_with_mirrors_is_refused_by_an_older_build_and_one_without_is_as_it_was() {
    // An older build would ignore both fields and publish every version's elements together.
    assert!(matches!(from_json_up_to(LEDGER, 1), Err(FileError::TooNew(2))));
    let mut site = ledger();
    site.backend = Default::default();
    site.pages.truncate(1);
    site.pages[0].access = Default::default();
    assert_eq!(file_version(&site), 2);
    let plain = site.version(MAIN).expect("main");
    assert_eq!(file_version(&plain), 1);
    let mut plain = plain;
    plain.mirror = Some("onion".into());
    let text = to_json(&plain).expect("saves");
    for word in ["mirror", "shownOn"] {
        assert!(!text.contains(&format!("\"{word}")), "{word} is in the file");
    }
}
