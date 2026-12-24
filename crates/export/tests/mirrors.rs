//! WC-34: what is written of a design with mirrors (`docs/design.md` §26). Nothing only one version shows is in what another writes,
//! whatever the format; and the checks say which mirror a problem is on, with a path in the whole design.

use webcraft_export::targets::{Target, export_report};
use webcraft_export::{OutFile, Problem, ReviewOptions, Styles, check, export, export_version_with_map, export_with_map, local_refs, review};
use webcraft_model::file::from_json;
use webcraft_model::{Alt, Element, MAIN, Mirror, Profile, Site, Tag};

const LEDGER: &str = include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft");
const SHOP: &str = include_str!("../../../docs/examples/wc26a/shop.webcraft");
const ONLY_MAIN: &str = "only-main-4411";
const ONLY_ONION: &str = "only-onion-5522";

fn shown_on(id: &str, el: Element) -> Element {
    Element { shown_on: vec![id.into()], ..el }
}

/// The ledger, with a paragraph holding a word and a picture in it at the start of the home page's content, for each version.
fn marked() -> Site {
    let mut site = from_json(LEDGER).expect("opens");
    for (id, word) in [(MAIN, ONLY_MAIN), ("onion", ONLY_ONION)] {
        let img = Element::new(Tag::Img { src: format!("images/{word}.png"), alt: Alt::Text("A picture".into()) }, "Picture");
        let code = Element::new(Tag::Div, word).with_children(vec![Element::new(Tag::P, "Words").with_text(word), img]);
        site.pages[0].body[1].children.insert(0, shown_on(id, code));
    }
    site
}

fn all(files: &[OutFile]) -> String {
    files.iter().map(|f| format!("{}\n{}\n", f.path, f.contents)).collect()
}

#[test]
fn nothing_only_one_version_shows_is_in_another_in_any_format() {
    let site = marked();
    let onion = site.version("onion").expect("the mirror");
    for target in Target::ALL {
        for styles in [Styles::Plain, Styles::Tailwind] {
            for (version, has, hasnt) in [(&site, ONLY_MAIN, ONLY_ONION), (&onion, ONLY_ONION, ONLY_MAIN)] {
                let (files, report) = export_report(version, target, styles).expect("exports");
                let text = format!("{}{report:?}", all(&files));
                assert!(text.contains(has), "{target:?}: {has}");
                assert!(!text.contains(hasnt), "{target:?}: {hasnt} leaked");
                assert!(!text.contains("shownOn"), "{target:?}");
            }
        }
    }
    let draft = all(&review(&site, &ReviewOptions::default()).expect("a draft"));
    assert!(draft.contains(ONLY_MAIN) && !draft.contains(ONLY_ONION));
    let files = |s: &Site| local_refs(s).into_iter().map(|r| r.file).collect::<Vec<_>>();
    assert_eq!(files(&site), [format!("images/{ONLY_MAIN}.png")], "a picture only the onion shows isn't published with the site");
    assert_eq!(files(&onion), [format!("images/{ONLY_ONION}.png")]);
}

#[test]
fn a_field_only_a_mirror_asks_for_isnt_in_the_sites_openapi() {
    let mut site = marked();
    let page = site.pages.iter_mut().find(|p| p.slug == "tipline").expect("the page");
    let form = page.body[1].children.iter_mut().find(|e| e.name == "Tip form").expect("the form");
    let contact = form.children.iter_mut().find(|e| e.name.starts_with("A way")).expect("the optional field");
    contact.shown_on = vec![MAIN.into()];
    let api = |s: &Site| export(s).expect("exports").into_iter().find(|f| f.path == "openapi.json").expect("written").contents;
    assert!(api(&site).contains("\"contact\""));
    // The flow still reads `contact`, so the onion's form can't send to it: that mirror is refused, and the site is not.
    let problems = check(&site);
    let refused: Vec<&Problem> = problems.iter().filter(|p| matches!(p, Problem::MirrorRefused { .. })).collect();
    assert_eq!(refused.len(), 1, "{problems:?}");
    assert!(refused[0].to_string().starts_with("the mirror \"onion\" can't be published: "), "{}", refused[0]);
    assert_eq!(refused[0].place(), ("", None));
}

#[test]
fn the_map_of_the_pages_leads_to_elements_of_the_whole_design() {
    let site = marked();
    let (files, map) = export_with_map(&site).expect("exports");
    let home = &files[0];
    // [1, 0] is the onion's block, which isn't written; [1, 1] is the main version's.
    assert!(!map.pages[0].html.contains_key(&vec![1, 0]));
    let lines = map.pages[0].html[&vec![1, 1]];
    let written: Vec<&str> = home.contents.lines().skip(lines.first - 1).take(lines.last + 1 - lines.first).collect();
    assert!(written.join("\n").contains(ONLY_MAIN), "{written:?}");
}

#[test]
fn a_mirrors_map_leads_to_elements_of_the_whole_design_too() {
    // WC-34b: what the editor's Code area shows for one version.
    let site = marked();
    let (files, map) = export_version_with_map(&site, "onion").expect("exports");
    let home = &files[0];
    assert!(home.contents.contains(ONLY_ONION) && !home.contents.contains(ONLY_MAIN));
    // [1, 0] is the onion's block, written here; [1, 1] is the main version's, which isn't.
    assert!(!map.pages[0].html.contains_key(&vec![1, 1]));
    let lines = map.pages[0].html[&vec![1, 0]];
    let written: Vec<&str> = home.contents.lines().skip(lines.first - 1).take(lines.last + 1 - lines.first).collect();
    assert!(written.join("\n").contains(ONLY_ONION), "{written:?}");
    // The main version, and a version the site doesn't have, are what `export_with_map` writes.
    let main = export_with_map(&site).expect("exports");
    assert_eq!(export_version_with_map(&site, MAIN).expect("exports"), main);
    assert_eq!(export_version_with_map(&site, "nowhere").expect("exports"), main);
}

#[test]
fn a_problem_of_one_mirror_names_it_and_one_of_the_design_is_said_once() {
    let mut site = marked();
    let before = check(&site);
    assert!(before.iter().all(|p| !matches!(p, Problem::Mirror { .. } | Problem::MirrorRefused { .. })), "{before:?}");
    let blank = |name: &str| Element::new(Tag::Img { src: "a.png".into(), alt: Alt::Text(" ".into()) }, name);
    // One on the onion only, at [1, 0]; one on every version, at the end.
    site.pages[0].body[1].children.insert(0, shown_on("onion", blank("Onion's")));
    let end = site.pages[0].body[1].children.len();
    site.pages[0].body[1].children.push(blank("Everyone's"));
    let new: Vec<Problem> = check(&site).into_iter().filter(|p| !before.contains(p)).collect();
    assert_eq!(new[0], Problem::BlankAlt { page: "index".into(), path: vec![1, end] });
    assert_eq!(new[1], Problem::Mirror { mirror: "onion".into(), problem: Box::new(Problem::BlankAlt { page: "index".into(), path: vec![1, 0] }) });
    assert_eq!(new.len(), 2, "{new:?}");
    assert_eq!(new[1].place(), ("index", Some(&vec![1, 0])));
    assert!(new[1].to_string().starts_with("on the mirror \"onion\", page \"index\""), "{}", new[1]);
}

#[test]
fn what_breaks_the_mirrors_profile_is_a_problem_there_and_the_site_still_exports() {
    let mut site = marked();
    // Without its own sign-in the onion mirror has the site's, which is on another origin.
    site.mirrors[0].sign_in = None;
    assert!(export(&site).is_ok());
    assert!(export(&site.version("onion").expect("there")).is_err());
    let said: Vec<String> =
        check(&site).iter().filter(|p| matches!(p, Problem::Mirror { .. } | Problem::MirrorRefused { .. })).map(ToString::to_string).collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("on the mirror \"onion\"") && said[0].contains("noClearnetSignIn"), "{said:?}");
}

#[test]
fn a_mirrors_container_serves_that_mirror() {
    let mut site = from_json(SHOP).expect("opens");
    site.mirrors = vec![Mirror { id: "second".into(), name: None, profile: Profile::None, sign_in: None, address: None }];
    let container = |s: &Site| export(s).expect("exports").into_iter().find(|f| f.path.ends_with("Containerfile")).expect("written").contents;
    assert!(container(&site.version("second").expect("there")).contains("\"0.0.0.0:8080\", \"--mirror\", \"second\"]"));
    assert!(!container(&site).contains("--mirror"));
}

#[test]
fn the_exports_report_names_places_in_the_whole_design() {
    let mut site = marked();
    // After the onion's block [1, 0] and the main version's [1, 1]: in what is written it is [1, 1], in the design [1, 2].
    let question = webcraft_model::ReviewMark::Ask { id: "q".into(), question: "When?".into() };
    site.pages[0].body[1].children.insert(2, Element { review: Some(question), ..Element::new(Tag::P, "Question") });
    let (_, report) = export_report(&site, Target::Html, Styles::Plain).expect("exports");
    assert_eq!(report.left_out[0].path, [1, 2]);
}

#[test]
fn an_edit_builds_paths_are_in_the_whole_design_so_the_change_lands_on_the_right_element() {
    // The onion's paragraph first, then the main version's: in the whole design the main one is second, in what is written it is first.
    let mut site = from_json(LEDGER).expect("opens");
    for (id, word) in [(MAIN, ONLY_MAIN), ("onion", ONLY_ONION)] {
        let el = Element::new(Tag::P, "Words").with_text(word);
        site.pages[0].body[1].children.insert(0, shown_on(id, el));
    }
    assert_eq!(site.pages[0].body[1].children[1].text.as_deref(), Some(ONLY_MAIN), "the main version's paragraph is second");
    let files = webcraft_export::edit_build(&site).expect("the main version builds for editing");
    let index = all(&files);
    assert!(index.contains(&format!("data-wce-path=\"1/1\" tabindex=\"0\">{ONLY_MAIN}")), "the path is the whole design's");
    assert!(!index.contains(ONLY_ONION));
}
