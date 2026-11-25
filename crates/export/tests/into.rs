//! Export into an existing project (`export::into`, WC-14a): each rule on its own, a developer's edit kept
//! across a second export, a file the project had before never overwritten, and the refusals: paths out
//! of the project, symbolic links, broken manifests, a project that changed after the plan.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use webcraft_export::OutFile;
use webcraft_export::into::{self, Action, Beside, IntoError, Manifest, Meta};
use webcraft_export::targets::{Target, export_target};
use webcraft_model::{Element, Site, Tag};

mod common;
use common::{page, site, slice};

/// A scratch folder that is removed when the test ends (our own output only).
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("into-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("creates the scratch folder");
        Scratch(dir)
    }
    fn project(&self) -> PathBuf {
        let dir = self.0.join("project");
        std::fs::create_dir_all(&dir).expect("creates the project");
        dir
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn meta() -> Meta {
    Meta { site: "Test".into(), target: "react".into(), styles: "plain".into() }
}

fn file(path: &str, contents: &str) -> OutFile {
    OutFile { path: path.into(), contents: contents.into() }
}

/// Every file under `dir` by relative path with its bytes; links are listed, not followed.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, here: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(here).expect("reads the folder") {
            let entry = entry.expect("entry");
            let path = entry.path();
            let kind = entry.file_type().expect("type");
            let rel = path.strip_prefix(root).expect("inside").to_string_lossy().into_owned();
            if kind.is_dir() {
                walk(root, &path, out);
            } else if kind.is_symlink() {
                out.insert(format!("{rel} -> link"), Vec::new());
            } else {
                out.insert(rel, std::fs::read(&path).expect("reads"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn manifest(project: &Path) -> Manifest {
    into::read_manifest(project).expect("reads").expect("there is one")
}

fn export_into(project: &Path, files: &[OutFile]) -> into::Plan {
    let plan = into::plan_project(project, files, &meta()).expect("plans");
    into::apply(&plan).expect("applies");
    plan
}

fn action<'a>(plan: &'a into::Plan, path: &str) -> &'a Action {
    &plan.entries().iter().find(|e| e.path == path).unwrap_or_else(|| panic!("no entry for {path}")).action
}

fn no_temporary_files(project: &Path) {
    let leftovers: Vec<String> = tree(project).into_keys().filter(|p| p.ends_with(".craft_tmp") || p.ends_with(".part")).collect();
    assert!(leftovers.is_empty(), "temporary files left: {leftovers:?}");
}

#[test]
fn sha256_is_the_standard_one() {
    assert_eq!(into::sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(into::sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

// ---- each rule on its own ----

#[test]
fn a_file_that_does_not_exist_is_written_and_recorded_with_its_hash() {
    let s = Scratch::new("create");
    let project = s.project();
    let plan = export_into(&project, &[file("src/a.txt", "one\n"), file("b.txt", "two\n")]);
    assert_eq!(action(&plan, "src/a.txt"), &Action::Create);
    assert_eq!(std::fs::read_to_string(project.join("src/a.txt")).expect("a"), "one\n");
    assert_eq!(std::fs::read_to_string(project.join("b.txt")).expect("b"), "two\n");
    let m = manifest(&project);
    assert_eq!(
        (m.format.as_str(), m.version, m.site.as_str(), m.target.as_str(), m.styles.as_str()),
        ("webcraft-manifest", 1, "Test", "react", "plain")
    );
    assert_eq!(m.files.get("src/a.txt").map(String::as_str), Some(into::sha256_hex(b"one\n").as_str()));
    assert_eq!(m.files.len(), 2);
    let text = std::fs::read_to_string(project.join(".webcraft/manifest.json")).expect("manifest");
    assert!(text.ends_with("}\n"), "{text}");
    no_temporary_files(&project);
}

#[test]
fn a_project_folder_that_does_not_exist_is_created() {
    let s = Scratch::new("missing-project");
    let project = s.0.join("not-yet");
    export_into(&project, &[file("a.txt", "x")]);
    assert!(project.join("a.txt").is_file());
}

#[test]
fn a_file_webcraft_wrote_and_nobody_changed_is_rewritten() {
    let s = Scratch::new("replace");
    let project = s.project();
    export_into(&project, &[file("a.txt", "v1")]);
    let plan = export_into(&project, &[file("a.txt", "v2")]);
    assert_eq!(action(&plan, "a.txt"), &Action::Replace);
    assert_eq!(std::fs::read_to_string(project.join("a.txt")).expect("a"), "v2");
    assert_eq!(manifest(&project).files.get("a.txt").map(String::as_str), Some(into::sha256_hex(b"v2").as_str()));
    assert!(!project.join("a.txt.webcraft-new").exists());
}

#[test]
fn a_file_webcraft_wrote_and_someone_changed_is_kept_with_the_new_version_beside() {
    let s = Scratch::new("edited");
    let project = s.project();
    export_into(&project, &[file("a.txt", "v1")]);
    std::fs::write(project.join("a.txt"), "v1 and my edit").expect("edits");
    let plan = into::plan_project(&project, &[file("a.txt", "v2")], &meta()).expect("plans");
    assert_eq!(action(&plan, "a.txt"), &Action::KeepEdited(Beside::Create));
    assert_eq!(plan.writes(), 1);
    // A plan writes nothing.
    assert_eq!(std::fs::read_to_string(project.join("a.txt")).expect("a"), "v1 and my edit");
    assert!(!project.join("a.txt.webcraft-new").exists());
    into::apply(&plan).expect("applies");
    assert_eq!(std::fs::read_to_string(project.join("a.txt")).expect("a"), "v1 and my edit");
    assert_eq!(std::fs::read_to_string(project.join("a.txt.webcraft-new")).expect("new"), "v2");
    let m = manifest(&project);
    assert_eq!(
        m.files.get("a.txt").map(String::as_str),
        Some(into::sha256_hex(b"v1").as_str()),
        "the edited file keeps the hash of what WebCraft wrote"
    );
    assert_eq!(m.files.get("a.txt.webcraft-new").map(String::as_str), Some(into::sha256_hex(b"v2").as_str()));
    // Exporting again with newer output rewrites the new version beside, which is still WebCraft's.
    let plan = export_into(&project, &[file("a.txt", "v3")]);
    assert_eq!(action(&plan, "a.txt"), &Action::KeepEdited(Beside::Replace));
    assert_eq!(std::fs::read_to_string(project.join("a.txt")).expect("a"), "v1 and my edit");
    assert_eq!(std::fs::read_to_string(project.join("a.txt.webcraft-new")).expect("new"), "v3");
    // Exporting the same output again changes nothing.
    let plan = export_into(&project, &[file("a.txt", "v3")]);
    assert_eq!(action(&plan, "a.txt"), &Action::KeepEdited(Beside::Same));
    assert_eq!(plan.writes(), 0);
    no_temporary_files(&project);
}

#[test]
fn a_file_the_project_had_before_is_never_overwritten() {
    let s = Scratch::new("existing");
    let project = s.project();
    std::fs::write(project.join("package.json"), "{\"mine\": true}").expect("writes");
    std::fs::create_dir_all(project.join("src")).expect("dir");
    std::fs::write(project.join("src/App.jsx"), "my app").expect("writes");
    let before = tree(&project);
    let plan = export_into(&project, &[file("package.json", "{\"webcraft\": true}"), file("src/App.jsx", "theirs"), file("src/Other.jsx", "new")]);
    assert_eq!(action(&plan, "package.json"), &Action::KeepExisting(Beside::Create));
    assert_eq!(action(&plan, "src/Other.jsx"), &Action::Create);
    assert_eq!(std::fs::read_to_string(project.join("package.json")).expect("p"), "{\"mine\": true}");
    assert_eq!(std::fs::read_to_string(project.join("src/App.jsx")).expect("a"), "my app");
    assert_eq!(std::fs::read_to_string(project.join("package.json.webcraft-new")).expect("n"), "{\"webcraft\": true}");
    assert_eq!(std::fs::read_to_string(project.join("src/App.jsx.webcraft-new")).expect("n"), "theirs");
    for (path, bytes) in &before {
        assert_eq!(tree(&project).get(path), Some(bytes), "{path} is as it was");
    }
    let m = manifest(&project);
    assert!(!m.files.contains_key("package.json"), "a file WebCraft never wrote is not claimed");
    assert!(m.files.contains_key("src/Other.jsx"));
    // A second export still leaves it alone.
    export_into(&project, &[file("package.json", "{\"webcraft\": 2}"), file("src/App.jsx", "theirs"), file("src/Other.jsx", "new")]);
    assert_eq!(std::fs::read_to_string(project.join("package.json")).expect("p"), "{\"mine\": true}");
}

#[test]
fn a_file_that_already_holds_exactly_the_new_version_is_left_as_it_is() {
    let s = Scratch::new("same");
    let project = s.project();
    std::fs::write(project.join("a.txt"), "same").expect("writes");
    let plan = export_into(&project, &[file("a.txt", "same")]);
    assert_eq!(action(&plan, "a.txt"), &Action::Same);
    assert!(!project.join("a.txt.webcraft-new").exists());
    assert_eq!(plan.writes(), 0);
}

#[test]
fn a_projects_own_file_that_happens_to_match_is_not_claimed_and_later_exports_leave_it_alone() {
    let s = Scratch::new("same-theirs");
    let project = s.project();
    std::fs::write(project.join("a.txt"), "same").expect("writes");
    export_into(&project, &[file("a.txt", "same")]);
    let m = webcraft_export::into::read_manifest(&project).expect("reads").expect("written");
    assert!(!m.files.contains_key("a.txt"), "a file WebCraft never wrote is not claimed, even when it matches");
    let plan = export_into(&project, &[file("a.txt", "changed")]);
    assert!(matches!(action(&plan, "a.txt"), Action::KeepExisting(_)), "{:?}", action(&plan, "a.txt"));
    assert_eq!(std::fs::read_to_string(project.join("a.txt")).expect("reads"), "same", "the project's file stays");
    assert_eq!(std::fs::read_to_string(project.join("a.txt.webcraft-new")).expect("reads"), "changed");
}

#[test]
fn a_file_deleted_since_is_written_again() {
    let s = Scratch::new("deleted");
    let project = s.project();
    export_into(&project, &[file("a.txt", "v1")]);
    std::fs::remove_file(project.join("a.txt")).expect("test removes its own file");
    let plan = export_into(&project, &[file("a.txt", "v1")]);
    assert_eq!(action(&plan, "a.txt"), &Action::Create);
    assert!(project.join("a.txt").is_file());
}

#[test]
fn a_file_no_longer_written_is_left_and_reported_and_dropped_only_if_unchanged() {
    let s = Scratch::new("retired");
    let project = s.project();
    export_into(&project, &[file("keep.txt", "k"), file("gone.txt", "g"), file("edited.txt", "e"), file("vanished.txt", "v")]);
    std::fs::write(project.join("edited.txt"), "e, changed").expect("edits");
    std::fs::remove_file(project.join("vanished.txt")).expect("test removes its own file");
    let before = tree(&project);
    let plan = export_into(&project, &[file("keep.txt", "k")]);
    assert_eq!(action(&plan, "gone.txt"), &Action::NoLongerWritten { edited: false });
    assert_eq!(action(&plan, "edited.txt"), &Action::NoLongerWritten { edited: true });
    assert!(plan.entries().iter().all(|e| e.path != "vanished.txt"), "a file that is not there has nothing to report");
    // Nothing deleted, nothing changed.
    let after = tree(&project);
    for (path, bytes) in &before {
        if path != ".webcraft/manifest.json" {
            assert_eq!(after.get(path), Some(bytes), "{path} is as it was");
        }
    }
    let m = manifest(&project);
    assert!(m.files.contains_key("keep.txt"));
    assert!(!m.files.contains_key("gone.txt"), "unchanged: dropped from the manifest");
    assert!(m.files.contains_key("edited.txt"), "changed: stays");
    assert!(!m.files.contains_key("vanished.txt"));
    let sentence = plan.entries().iter().find(|e| e.path == "gone.txt").expect("entry").to_string();
    assert!(sentence.contains("no longer written by WebCraft; remove it yourself if you don't need it"), "{sentence}");
}

#[test]
fn a_new_version_beside_that_is_not_webcrafts_to_overwrite_is_not_written() {
    let s = Scratch::new("blocked");
    let project = s.project();
    std::fs::write(project.join("a.txt"), "mine").expect("writes");
    std::fs::write(project.join("a.txt.webcraft-new"), "somebody else's").expect("writes");
    let plan = export_into(&project, &[file("a.txt", "theirs")]);
    assert_eq!(action(&plan, "a.txt"), &Action::KeepExisting(Beside::Blocked));
    assert_eq!(std::fs::read_to_string(project.join("a.txt.webcraft-new")).expect("n"), "somebody else's");
    assert_eq!(plan.writes(), 0);
    assert!(!manifest(&project).files.contains_key("a.txt.webcraft-new"));
}

#[test]
fn a_folder_where_a_file_is_to_be_written_is_refused_before_anything_is_written() {
    let s = Scratch::new("folder-for-file");
    let project = s.project();
    std::fs::create_dir_all(project.join("a.txt")).expect("dir");
    let before = tree(&project);
    let err = into::plan_project(&project, &[file("b.txt", "x"), file("a.txt", "y")], &meta()).expect_err("refused");
    assert!(matches!(err, IntoError::NotAFile(ref p) if p == "a.txt"), "{err}");
    assert_eq!(tree(&project), before);
    assert!(!project.join("b.txt").exists());
    // A file where a folder is needed too.
    std::fs::write(project.join("f"), "file").expect("writes");
    let err = into::plan_project(&project, &[file("f/x.txt", "y")], &meta()).expect_err("refused");
    assert!(matches!(err, IntoError::NotAFolder(_)), "{err}");
}

// ---- a developer edits a generated component, and exports again ----

#[test]
fn a_second_export_after_an_edit_keeps_the_edit_and_writes_the_new_version_beside() {
    let s = Scratch::new("react-edit");
    let project = s.project();
    let first = export_target(&slice::slice_site(), Target::React).expect("exports");
    export_into(&project, &first);
    let component = "src/pages/About.jsx";
    let original = std::fs::read_to_string(project.join(component)).expect("component");
    let edited = format!("{original}\n// my change\n");
    std::fs::write(project.join(component), &edited).expect("edits");
    // The designer changes the site: another title for the About page, and that changes only that file.
    let mut changed = slice::slice_site();
    for p in &mut changed.pages {
        if p.slug == "about" {
            p.body.push(Element::new(Tag::P, "").with_text("A new paragraph"));
        }
    }
    let second = export_target(&changed, Target::React).expect("exports");
    let plan = export_into(&project, &second);
    assert_eq!(action(&plan, component), &Action::KeepEdited(Beside::Create));
    assert_eq!(std::fs::read_to_string(project.join(component)).expect("kept"), edited, "the edit is kept");
    let beside = std::fs::read_to_string(project.join(format!("{component}.webcraft-new"))).expect("beside");
    assert!(beside.contains("A new paragraph") && !beside.contains("my change"));
    // The files nobody touched are WebCraft's to rewrite.
    for f in &second {
        if f.path != component {
            assert_eq!(std::fs::read_to_string(project.join(&f.path)).expect("file"), f.contents, "{}", f.path);
        }
    }
}

// ---- refusals ----

#[test]
fn paths_that_leave_the_project_are_refused_and_nothing_is_written() {
    let s = Scratch::new("bad-paths");
    let project = s.project();
    let before = tree(&project);
    for bad in [
        "../escape.txt",
        "a/../../escape.txt",
        "/etc/escape.txt",
        "a//b.txt",
        "./a.txt",
        "a/./b.txt",
        "",
        "a\\b.txt",
        "C:/x.txt",
        ".webcraft/manifest.json",
        ".WebCraft/other",
        "x.txt.webcraft-new",
        "a/\u{0}b",
        "a/ b",
    ] {
        let err = into::plan_project(&project, &[file("ok.txt", "x"), file(bad, "y")], &meta()).expect_err(bad);
        assert!(matches!(err, IntoError::BadPath(_)), "{bad:?}: {err}");
    }
    let err = into::plan_project(&project, &[file("a.txt", "x"), file("a.txt", "y")], &meta()).expect_err("duplicate");
    assert!(matches!(err, IntoError::BadPath(_)), "{err}");
    assert_eq!(tree(&project), before);
    assert!(!s.0.join("escape.txt").exists());
}

#[cfg(unix)]
mod links {
    use std::os::unix::fs::symlink;

    use super::*;

    fn outside(s: &Scratch) -> PathBuf {
        let dir = s.0.join("outside");
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    #[test]
    fn a_folder_that_is_a_link_out_of_the_project_is_not_written_through() {
        let s = Scratch::new("link-dir");
        let project = s.project();
        let out = outside(&s);
        symlink(&out, project.join("src")).expect("link");
        let err = into::plan_project(&project, &[file("ok.txt", "x"), file("src/a.txt", "y")], &meta()).expect_err("refused");
        assert!(matches!(err, IntoError::Link(ref p) if p == "src"), "{err}");
        assert!(std::fs::read_dir(&out).expect("outside").next().is_none(), "nothing written outside");
        assert!(!project.join("ok.txt").exists(), "nothing at all was written");
    }

    #[test]
    fn a_link_in_the_middle_of_a_deep_path_is_found() {
        let s = Scratch::new("link-deep");
        let project = s.project();
        let out = outside(&s);
        std::fs::create_dir_all(project.join("a")).expect("dir");
        symlink(&out, project.join("a/b")).expect("link");
        let err = into::plan_project(&project, &[file("a/b/c/d.txt", "y")], &meta()).expect_err("refused");
        assert!(matches!(err, IntoError::Link(ref p) if p == "a/b"), "{err}");
        assert!(std::fs::read_dir(&out).expect("outside").next().is_none());
    }

    #[test]
    fn a_file_that_is_a_link_is_not_overwritten_or_followed() {
        let s = Scratch::new("link-file");
        let project = s.project();
        let out = outside(&s);
        std::fs::write(out.join("target.txt"), "precious").expect("writes");
        symlink(out.join("target.txt"), project.join("a.txt")).expect("link");
        let err = into::plan_project(&project, &[file("a.txt", "y")], &meta()).expect_err("refused");
        assert!(matches!(err, IntoError::Link(_)), "{err}");
        assert_eq!(std::fs::read_to_string(out.join("target.txt")).expect("t"), "precious");
        // A dangling link counts too: writing would create the file it points at.
        symlink(out.join("nothing.txt"), project.join("b.txt")).expect("link");
        let err = into::plan_project(&project, &[file("b.txt", "y")], &meta()).expect_err("refused");
        assert!(matches!(err, IntoError::Link(_)), "{err}");
        assert!(!out.join("nothing.txt").exists());
    }

    #[test]
    fn a_link_where_the_new_version_goes_is_refused() {
        let s = Scratch::new("link-beside");
        let project = s.project();
        let out = outside(&s);
        std::fs::write(project.join("a.txt"), "mine").expect("writes");
        symlink(out.join("nothing.txt"), project.join("a.txt.webcraft-new")).expect("link");
        let err = into::plan_project(&project, &[file("a.txt", "y")], &meta()).expect_err("refused");
        assert!(matches!(err, IntoError::Link(_)), "{err}");
        assert!(!out.join("nothing.txt").exists());
    }

    #[test]
    fn a_link_in_the_manifests_own_folder_or_file_is_refused() {
        let s = Scratch::new("link-manifest");
        let project = s.project();
        let out = outside(&s);
        std::fs::write(out.join("manifest.json"), "{}").expect("writes");
        symlink(&out, project.join(".webcraft")).expect("link");
        let err = into::plan_project(&project, &[file("a.txt", "y")], &meta()).expect_err("refused");
        assert!(matches!(err, IntoError::Manifest(_)), "{err}");
        std::fs::remove_file(project.join(".webcraft")).expect("test removes its own link");
        std::fs::create_dir_all(project.join(".webcraft")).expect("dir");
        symlink(out.join("manifest.json"), project.join(".webcraft/manifest.json")).expect("link");
        let err = into::plan_project(&project, &[file("a.txt", "y")], &meta()).expect_err("refused");
        assert!(matches!(err, IntoError::Manifest(_)), "{err}");
        assert_eq!(std::fs::read_to_string(out.join("manifest.json")).expect("m"), "{}");
    }

    #[test]
    fn a_link_to_a_place_inside_the_project_is_refused_too() {
        let s = Scratch::new("link-inside");
        let project = s.project();
        std::fs::create_dir_all(project.join("real")).expect("dir");
        symlink(project.join("real"), project.join("alias")).expect("link");
        let err = into::plan_project(&project, &[file("alias/a.txt", "y")], &meta()).expect_err("refused");
        assert!(matches!(err, IntoError::Link(_)), "{err}");
    }

    #[test]
    fn a_link_that_appears_after_the_plan_is_caught_when_writing() {
        let s = Scratch::new("link-after");
        let project = s.project();
        let out = outside(&s);
        let plan = into::plan_project(&project, &[file("src/a.txt", "y")], &meta()).expect("plans");
        symlink(&out, project.join("src")).expect("link");
        let err = into::apply(&plan).expect_err("refused");
        assert!(matches!(err, IntoError::Link(_)), "{err}");
        assert!(std::fs::read_dir(&out).expect("outside").next().is_none());
    }

    #[test]
    fn a_leftover_the_manifest_names_through_a_link_is_not_read() {
        let s = Scratch::new("link-leftover");
        let project = s.project();
        let out = outside(&s);
        export_into(&project, &[file("a/b.txt", "x"), file("keep.txt", "k")]);
        std::fs::remove_dir_all(project.join("a")).expect("test removes its own folder");
        symlink(&out, project.join("a")).expect("link");
        let plan = export_into(&project, &[file("keep.txt", "k")]);
        assert_eq!(action(&plan, "a/b.txt"), &Action::NoLongerWritten { edited: true }, "not read, counted as changed, kept in the manifest");
        assert!(manifest(&project).files.contains_key("a/b.txt"));
    }
}

#[test]
fn a_manifest_that_cannot_be_read_is_an_error_and_never_a_fresh_start() {
    let hash = "0".repeat(64);
    let good = |files: &str| {
        format!("{{\"format\":\"webcraft-manifest\",\"version\":1,\"site\":\"s\",\"target\":\"react\",\"styles\":\"plain\",\"files\":{{{files}}}}}")
    };
    let cases: Vec<(&str, String)> = vec![
        ("not json", "this is not json".into()),
        ("empty", String::new()),
        ("truncated", "{\"format\":\"webcraft-manifest\",\"vers".into()),
        ("wrong format", good("").replace("webcraft-manifest", "something-else")),
        ("newer version", good("").replace("\"version\":1", "\"version\":2")),
        ("no files", "{\"format\":\"webcraft-manifest\",\"version\":1,\"site\":\"s\",\"target\":\"t\",\"styles\":\"p\"}".into()),
        ("path out of the project", good(&format!("\"../x\":\"{hash}\""))),
        ("absolute path", good(&format!("\"/etc/passwd\":\"{hash}\""))),
        ("path in its own folder", good(&format!("\".webcraft/manifest.json\":\"{hash}\""))),
        ("short hash", good("\"a.txt\":\"abc\"")),
        ("upper-case hash", good(&format!("\"a.txt\":\"{}\"", "A".repeat(64)))),
        ("hash is not text", good("\"a.txt\":5")),
    ];
    for (name, text) in cases {
        let s = Scratch::new("broken");
        let project = s.project();
        std::fs::create_dir_all(project.join(".webcraft")).expect("dir");
        std::fs::write(project.join(".webcraft/manifest.json"), &text).expect("writes");
        std::fs::write(project.join("a.txt"), "mine").expect("writes");
        let before = tree(&project);
        let err = into::plan_project(&project, &[file("a.txt", "new"), file("b.txt", "new")], &meta()).expect_err(name);
        assert!(matches!(err, IntoError::Manifest(_)), "{name}: {err}");
        assert!(err.to_string().contains("nothing was written"), "{name}: {err}");
        assert_eq!(tree(&project), before, "{name}: nothing changed");
    }
}

#[test]
fn a_manifest_that_is_a_folder_or_too_large_is_an_error() {
    let s = Scratch::new("manifest-shape");
    let project = s.project();
    std::fs::create_dir_all(project.join(".webcraft/manifest.json")).expect("dir");
    let err = into::plan_project(&project, &[file("a.txt", "x")], &meta()).expect_err("folder");
    assert!(matches!(err, IntoError::Manifest(_)), "{err}");
    std::fs::remove_dir(project.join(".webcraft/manifest.json")).expect("test removes its own folder");
    std::fs::write(project.join(".webcraft/manifest.json"), vec![b' '; 5 << 20]).expect("writes");
    let err = into::plan_project(&project, &[file("a.txt", "x")], &meta()).expect_err("large");
    assert!(matches!(err, IntoError::Manifest(_)), "{err}");
    // `.webcraft` as a file.
    std::fs::remove_dir_all(project.join(".webcraft")).expect("test removes its own folder");
    std::fs::write(project.join(".webcraft"), "x").expect("writes");
    let err = into::plan_project(&project, &[file("a.txt", "x")], &meta()).expect_err("file");
    assert!(matches!(err, IntoError::Manifest(_)), "{err}");
}

// ---- plans write nothing; apply does exactly the plan ----

#[test]
fn planning_writes_nothing_even_into_a_missing_folder() {
    let s = Scratch::new("dry");
    let project = s.project();
    std::fs::write(project.join("old.txt"), "o").expect("writes");
    let before = tree(&project);
    let files = export_target(&slice::slice_site(), Target::React).expect("exports");
    let plan = into::plan_project(&project, &files, &meta()).expect("plans");
    assert!(plan.writes() > 0);
    assert_eq!(tree(&project), before);
    let missing = s.0.join("nowhere");
    let plan = into::plan_project(&missing, &files, &meta()).expect("plans");
    assert!(plan.writes() > 0);
    assert!(!missing.exists());
}

#[test]
fn apply_refuses_when_the_project_changed_since_the_plan_and_writes_nothing() {
    let s = Scratch::new("stale");
    let project = s.project();
    export_into(&project, &[file("a.txt", "v1"), file("b.txt", "b1")]);
    let plan = into::plan_project(&project, &[file("a.txt", "v2"), file("b.txt", "b2"), file("c.txt", "c")], &meta()).expect("plans");
    // Somebody edits a file WebCraft was going to rewrite, and creates one it was going to create.
    std::fs::write(project.join("a.txt"), "edited meanwhile").expect("edits");
    std::fs::write(project.join("c.txt"), "created meanwhile").expect("writes");
    let before = tree(&project);
    let err = into::apply(&plan).expect_err("stale");
    assert!(matches!(err, IntoError::Changed(_)), "{err}");
    assert_eq!(tree(&project), before, "not even the files that were still fine");
}

#[test]
fn a_whole_export_leaves_every_other_file_in_the_project_alone() {
    let s = Scratch::new("others");
    let project = s.project();
    for (path, text) in
        [("README.md", "readme"), ("src/main.jsx", "main"), ("node_modules/x/index.js", "dep"), (".git/config", "git"), ("public/logo.svg", "<svg/>")]
    {
        let p = project.join(path);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("dirs");
        std::fs::write(p, text).expect("writes");
    }
    let before = tree(&project);
    let files = export_target(&site(vec![page("index", "Home", vec![Element::new(Tag::P, "").with_text("hi")])]), Target::Vue).expect("exports");
    export_into(&project, &files);
    for (path, bytes) in &before {
        assert_eq!(tree(&project).get(path), Some(bytes), "{path} is as it was");
    }
    no_temporary_files(&project);
}

#[test]
fn the_site_and_styles_are_recorded_and_a_site_helper_plans_the_same() {
    let s = Scratch::new("site-helper");
    let project = s.project();
    let site: Site = slice::slice_site();
    let (plan, report) = into::plan_site(&site, &project, Target::Hugo, webcraft_export::Styles::Plain).expect("plans");
    assert!(report.unmapped.is_empty() && report.kept_code.is_empty());
    assert_eq!(plan.manifest().target, "hugo");
    assert_eq!(plan.manifest().styles, "plain");
    assert_eq!(plan.manifest().site, site.name);
    into::apply(&plan).expect("applies");
    // Every target and both styles plan and apply cleanly into a fresh project, and a second export of the
    // same site changes nothing.
    for target in Target::ALL {
        for styles in webcraft_export::Styles::ALL {
            let s = Scratch::new(&format!("every-{}-{}", target.id(), styles.id()));
            let project = s.project();
            let (plan, _) = into::plan_site(&site, &project, target, styles).expect("plans");
            into::apply(&plan).expect("applies");
            let after_first = tree(&project);
            let (again, _) = into::plan_site(&site, &project, target, styles).expect("plans again");
            assert_eq!(again.writes(), 0, "{} {}", target.id(), styles.id());
            into::apply(&again).expect("applies again");
            assert_eq!(tree(&project), after_first, "{} {}", target.id(), styles.id());
            let m = manifest(&project);
            assert_eq!(m.files.len(), after_first.len() - 1, "every file but the manifest is listed ({} {})", target.id(), styles.id());
            for (path, hash) in &m.files {
                assert_eq!(after_first.get(path).map(|b| into::sha256_hex(b)).as_deref(), Some(hash.as_str()), "{path}");
            }
        }
    }
}
