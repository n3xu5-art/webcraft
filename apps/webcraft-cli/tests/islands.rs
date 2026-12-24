//! `export` and `export --into` warn once for each piece of code the target did not write as it is
//! (it stays in the site file), and say nothing about it for a target of the code's own syntax.

mod common;

use std::ffi::OsStr;

use common::{fresh_folder, run};
use webcraft_model::file::to_json;
use webcraft_model::{Element, IslandSyntax, Page, PageCode, Site, Tag};

/// A page with two JSX islands and JSX page code, and a page with a Vue island.
fn site_with_islands() -> Site {
    let island = |syntax, source: &str, name: &str| Element::new(Tag::Island { syntax, source: source.to_owned() }, name);
    let home = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Main, "").with_children(vec![
            Element::new(Tag::Heading(1), "").with_text("Home"),
            island(IslandSyntax::Jsx, "{items.map(i => <li>{i}</li>)}", "Items"),
            island(IslandSyntax::Jsx, "<Counter />", "Counter"),
        ])],
        code: Some(PageCode {
            syntax: IslandSyntax::Jsx,
            source: "export default function Home() {\n  return (\n    {/* webcraft:content */}\n  );\n}".into(),
        }),
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: "Islands".into(),
        lang: "en".into(),
        pages: vec![home],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

fn kept_warnings(stderr: &str) -> Vec<&str> {
    stderr.lines().filter(|line| line.starts_with("warning: ") && line.contains("this target doesn't")).collect()
}

#[test]
fn exporting_islands_to_plain_html_warns_once_for_each() {
    let folder = fresh_folder("islands-html");
    let input = folder.join("islands.webcraft");
    std::fs::write(&input, to_json(&site_with_islands()).expect("saves")).expect("writes");
    let out = folder.join("out");
    let run = run(&["export".as_ref(), input.as_ref(), out.as_ref()]);
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    let stderr = String::from_utf8_lossy(&run.stderr);
    let kept = kept_warnings(&stderr);
    // Two islands and one page's code, each once.
    assert_eq!(kept.len(), 3, "stderr: {stderr}");
    assert_eq!(kept.iter().filter(|line| line.contains("piece of JSX code")).count(), 2, "stderr: {stderr}");
    assert_eq!(kept.iter().filter(|line| line.contains("around its content")).count(), 1, "stderr: {stderr}");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn exporting_islands_to_their_own_target_warns_of_nothing_kept() {
    let folder = fresh_folder("islands-react");
    let input = folder.join("islands.webcraft");
    std::fs::write(&input, to_json(&site_with_islands()).expect("saves")).expect("writes");
    let out = folder.join("out");
    let run = run(&["export".as_ref(), "--target".as_ref(), "react".as_ref(), input.as_ref(), out.as_ref()]);
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(kept_warnings(&stderr).is_empty(), "stderr: {stderr}");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn exporting_into_a_project_warns_the_same_way() {
    let folder = fresh_folder("islands-into");
    let input = folder.join("islands.webcraft");
    std::fs::write(&input, to_json(&site_with_islands()).expect("saves")).expect("writes");
    let project = folder.join("project");
    std::fs::create_dir(&project).expect("creates the project");
    for (target, want) in [("vue", 3usize), ("react", 0)] {
        let args: [&OsStr; 6] = ["export".as_ref(), "--target".as_ref(), target.as_ref(), "--into".as_ref(), project.as_ref(), input.as_ref()];
        let run = run(&[args[0], args[1], args[2], args[3], args[4], args[5], "--dry-run".as_ref()]);
        assert!(run.status.success(), "{target}: stderr: {}", String::from_utf8_lossy(&run.stderr));
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert_eq!(kept_warnings(&stderr).len(), want, "{target}: stderr: {stderr}");
    }
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn exporting_a_video_prints_each_third_party_and_the_csp_line() {
    use webcraft_model::{Element, Tag, VideoHost, VideoLoad};
    let mut site = site_with_islands();
    let tag = |load| Tag::Video { host: VideoHost::YouTube, id: "YbJOTdZBX1g".into(), title: "A video".into(), poster: None, load };
    if let Some(page) = site.pages.first_mut() {
        page.body.push(Element::new(tag(VideoLoad::Player), "Player"));
        page.body.push(Element::new(tag(VideoLoad::PosterFirst), "Poster"));
    }
    let folder = fresh_folder("third-party");
    let input = folder.join("videos.webcraft");
    std::fs::write(&input, to_json(&site).expect("saves")).expect("writes");
    let run = run(&["export".as_ref(), input.as_ref(), folder.join("out").as_ref()]);
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    let stderr = String::from_utf8_lossy(&run.stderr);
    let lines: Vec<&str> = stderr.lines().filter(|l| l.starts_with("third-party: ")).collect();
    assert_eq!(lines.len(), 3, "{stderr}");
    assert!(lines[0].contains("as the page loads") && lines[1].contains("only when the reader chooses"), "{stderr}");
    assert!(lines[2].ends_with("frame-src https://www.youtube-nocookie.com"), "{stderr}");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}
