//! `webcraft_check::check` against small servers on this machine: a good site, a broken link, a missing image, a redirect (and a
//! loop), a 500, `robots.txt` refusing a path, another origin, the page cap and hostile pages. Every report is validated against the
//! published schema.

mod common;
#[path = "../../mcp/tests/common/validate.rs"]
#[allow(dead_code)]
mod validate;

use common::{Resp, Server};
use serde_json::Value;
use webcraft_check::{CertificateState, Options, PageReport, Report, RobotsState, Source, check};

fn doc(title: &str, main: &str) -> String {
    format!("<!doctype html><html lang=en><head><title>{title}</title></head><body><main>{main}</main></body></html>")
}

fn sitemap(base: &str, paths: &[&str]) -> String {
    let urls: String = paths.iter().map(|p| format!("<url><loc>{base}{p}</loc></url>")).collect();
    format!("<?xml version=\"1.0\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{urls}</urlset>")
}

/// The report, which must also be valid against the published schema.
fn run(address: &str, options: Options) -> Report {
    let report = check(address, options).expect("a report");
    let json: Value = serde_json::to_value(&report).expect("json");
    validate::validate(&webcraft_mcp::site_check_schema(), &json).unwrap_or_else(|e| panic!("the report does not match its schema: {e}\n{json:#}"));
    report
}

fn page<'a>(report: &'a Report, path: &str) -> &'a PageReport {
    report
        .pages
        .iter()
        .find(|p| p.url.ends_with(path))
        .unwrap_or_else(|| panic!("no page {path} in {:?}", report.pages.iter().map(|p| &p.url).collect::<Vec<_>>()))
}

#[test]
fn a_good_site_from_its_sitemap_has_no_problems_and_is_fetched_politely() {
    let server = Server::start(|base, _m, path| match path {
        "/sitemap.xml" => Resp::xml(&sitemap(base, &["/", "/about"])),
        "/" => Resp::html(&doc("Home", "<a href=\"/about\">About</a><img src=\"/logo.png\" alt=\"\">")),
        "/about" => Resp::html(&doc("About", "<a href=\"/\">Home</a> <a href=\"mailto:a@b.test\">mail</a> <a href=\"#top\">top</a>")),
        "/logo.png" => Resp::png(),
        _ => Resp::status(404),
    });
    let report = run(&format!("{}/", server.base), Options::default());
    assert_eq!(report.source, Source::Sitemap);
    assert_eq!(report.robots, RobotsState::Missing);
    assert_eq!(report.pages.len(), 2);
    assert!(!report.has_problems(), "{}", report.text());
    let home = page(&report, "/");
    assert_eq!((home.status, home.has_main, home.has_title), (Some(200), Some(true), Some(true)));
    assert!(home.bytes > 0 && home.total_ms >= home.ttfb_ms);
    assert_eq!(report.summary.link_checks, 2, "the one image and the one link to a page not yet read: {}", report.text());
    // Every request names WebCraft and its version, and no two were answered at once.
    let seen = server.seen();
    assert!(!seen.is_empty());
    for s in &seen {
        assert_eq!(s.user_agent, webcraft_check::user_agent());
        assert!(s.user_agent.starts_with("WebCraft/"), "{}", s.user_agent);
    }
    assert_eq!(server.most_at_once(), 1);
    assert!(seen.iter().any(|s| s.path == "/robots.txt"));
    // The address is http, so there is no certificate.
    assert_eq!(report.certificate.status, CertificateState::NotHttps);
}

#[test]
fn without_a_sitemap_it_follows_its_own_links() {
    let server = Server::start(|_b, _m, path| match path {
        "/" => Resp::html(&doc("Home", "<a href=\"/a\">a</a> <a href=\"/b#frag\">b</a>")),
        "/a" => Resp::html(&doc("A", "<a href=\"/b\">b</a> <a href=\"/\">home</a>")),
        "/b" => Resp::html(&doc("B", "")),
        _ => Resp::status(404),
    });
    let report = run(&server.base, Options::default());
    assert_eq!(report.source, Source::Links);
    let urls: Vec<&str> = report.pages.iter().map(|p| p.url.rsplit_once('/').map_or("", |(_, last)| last)).collect();
    assert_eq!(urls, ["", "a", "b"]);
    assert!(!report.has_problems(), "{}", report.text());
}

#[test]
fn a_broken_link_and_a_missing_image_are_named_on_their_page() {
    let server = Server::start(|_b, _m, path| match path {
        "/" => Resp::html(&doc(
            "Home",
            "<a href=\"/gone\">gone</a><a href=\"/gone\">again</a><img src=\"/missing.png\" alt=\"x\"><img src=\"/ok.png\" alt=\"\">",
        )),
        "/ok.png" => Resp::png(),
        _ => Resp::status(404),
    });
    let report = run(&server.base, Options::default());
    let home = page(&report, "/");
    assert_eq!(home.broken_links.len(), 1, "a link written twice is one problem");
    assert_eq!((home.broken_links[0].status, home.broken_links[0].problem.as_str()), (Some(404), "404"));
    assert!(home.broken_links[0].url.ends_with("/gone"));
    assert_eq!(home.broken_images.len(), 1);
    assert!(home.broken_images[0].url.ends_with("/missing.png"));
    assert!(report.has_problems());
    assert_eq!((report.summary.broken_links, report.summary.broken_images), (1, 1));
    let text = report.text();
    assert!(text.contains("broken link: ") && text.contains("broken image: "), "{text}");
}

#[test]
fn a_server_that_does_not_know_head_is_asked_with_get() {
    let server = Server::start(|_b, method, path| match (method, path) {
        (_, "/") => Resp::html(&doc("Home", "<a href=\"/x\">x</a>")),
        ("HEAD", _) => Resp::status(405),
        (_, "/x") => Resp::html(&doc("X", "")),
        _ => Resp::status(404),
    });
    let report = run(&server.base, Options::default());
    assert!(!report.has_problems(), "{}", report.text());
}

#[test]
fn a_redirect_is_followed_and_a_loop_ends_after_five() {
    let server = Server::start(|_b, _m, path| match path {
        "/" => Resp::html(&doc("Home", "<a href=\"/old\">old</a> <a href=\"/loop-a\">loop</a>")),
        "/old" => Resp::redirect("/new"),
        "/new" => Resp::html(&doc("New", "")),
        "/loop-a" => Resp::redirect("/loop-b"),
        "/loop-b" => Resp::redirect("/loop-a"),
        _ => Resp::status(404),
    });
    let report = run(&server.base, Options::default());
    let old = page(&report, "/old");
    assert_eq!((old.status, old.redirects), (Some(200), 1));
    assert!(old.redirected_to.as_deref().is_some_and(|t| t.ends_with("/new")));
    let looping = page(&report, "/loop-a");
    assert_eq!(looping.status, None);
    assert_eq!(looping.error.as_deref(), Some("too many redirects"));
    let home = page(&report, "/");
    assert_eq!(home.broken_links.len(), 1, "only the loop is broken");
    assert_eq!(home.broken_links[0].problem, "too many redirects");
    // 1 request for the page, then at most 6 per looping address (the first and five redirects) for each of the two ways in.
    let loops = server.paths().iter().filter(|p| p.starts_with("/loop-")).count();
    assert!(loops <= 16, "{loops} requests to a loop");
}

#[test]
fn a_500_page_is_reported_as_a_problem() {
    let server = Server::start(|base, _m, path| match path {
        "/sitemap.xml" => Resp::xml(&sitemap(base, &["/", "/boom"])),
        "/" => Resp::html(&doc("Home", "")),
        "/boom" => Resp::status(500),
        _ => Resp::status(404),
    });
    let report = run(&server.base, Options::default());
    let boom = page(&report, "/boom");
    assert_eq!(boom.status, Some(500));
    assert!(boom.has_problem());
    assert_eq!(report.summary.pages_with_problems, 1);
    assert!(report.text().contains("500  "), "{}", report.text());
}

#[test]
fn robots_txt_refusing_a_path_means_it_is_never_requested() {
    let server = Server::start(|base, _m, path| match path {
        "/robots.txt" => Resp::text(&format!("User-agent: OtherBot\nDisallow: /\n\nUser-agent: *\nDisallow: /private\nSitemap: {base}/map.xml\n")),
        "/map.xml" => Resp::xml(&sitemap(base, &["/", "/private/secret"])),
        "/" => Resp::html(&doc("Home", "<a href=\"/private/other\">other</a><img src=\"/private/p.png\" alt=\"\">")),
        _ => Resp::status(200),
    });
    let report = run(&server.base, Options::default());
    assert_eq!(report.robots, RobotsState::Followed);
    let secret = page(&report, "/private/secret");
    assert!(secret.refused_by_robots && secret.status.is_none());
    assert!(server.paths().iter().all(|p| !p.starts_with("/private")), "{:?}", server.paths());
    assert_eq!(report.summary.refused_by_robots_not_checked, 2);
    assert!(report.has_problems());
}

#[test]
fn a_robots_txt_that_cannot_be_had_means_nothing_is_fetched() {
    let server = Server::start(|_b, _m, path| match path {
        "/robots.txt" => Resp::status(503),
        _ => Resp::html(&doc("Home", "")),
    });
    let report = run(&server.base, Options::default());
    assert_eq!(report.robots, RobotsState::Unreachable);
    assert!(report.pages.iter().all(|p| !p.refused_by_robots && p.error.as_deref().is_some_and(|e| e.contains("robots.txt could not be read"))));
    assert_eq!(server.paths().iter().filter(|p| *p != "/robots.txt").count(), 0, "{:?}", server.paths());
}

#[test]
fn other_origins_are_checked_only_with_external_and_never_crawled() {
    let elsewhere = Server::start(|_b, _m, path| match path {
        "/fine" => Resp::html(&doc("Fine", "<a href=\"/deeper\">deeper</a>")),
        _ => Resp::status(404),
    });
    let there = elsewhere.base.clone();
    let server = Server::start(move |_b, _m, path| match path {
        "/" => Resp::html(&doc("Home", &format!("<a href=\"{there}/fine\">fine</a><a href=\"{there}/nope\">nope</a>"))),
        _ => Resp::status(404),
    });
    let report = run(&server.base, Options::default());
    assert_eq!(report.summary.other_origin_not_checked, 2);
    assert!(elsewhere.paths().is_empty(), "{:?}", elsewhere.paths());
    assert!(!report.has_problems());

    let report = run(&server.base, Options { external: true });
    assert_eq!(report.summary.other_origin_not_checked, 0);
    assert_eq!(page(&report, "/").broken_links.len(), 1);
    assert!(page(&report, "/").broken_links[0].url.ends_with("/nope"));
    assert_eq!(report.pages.len(), 1, "another origin's pages are not crawled");
    assert!(!elsewhere.paths().iter().any(|p| p == "/deeper"));
}

#[test]
fn a_redirect_off_the_origin_is_not_followed_for_a_page() {
    let elsewhere = Server::start(|_b, _m, _p| Resp::html(&doc("There", "")));
    let there = elsewhere.base.clone();
    let server = Server::start(move |_b, _m, path| match path {
        "/" => Resp::redirect(&format!("{there}/")),
        _ => Resp::status(404),
    });
    let report = run(&server.base, Options { external: true });
    assert_eq!(page(&report, "/").status, Some(302));
    assert!(elsewhere.paths().is_empty());
}

#[test]
fn at_most_five_hundred_pages_are_read() {
    let server = Server::start(|_b, _m, path| {
        let n: usize = path.strip_prefix("/p/").and_then(|n| n.parse().ok()).unwrap_or(0);
        if path == "/" || path.starts_with("/p/") {
            Resp::html(&doc("Page", &format!("<a href=\"/p/{}\">next</a>", n + 1)))
        } else {
            Resp::status(404)
        }
    });
    let report = run(&server.base, Options::default());
    assert_eq!(report.pages.len(), 500);
    assert!(report.summary.page_limit_reached);
    assert!(report.text().contains("More pages were found"));
}

#[test]
fn hostile_pages_never_panic_it() {
    let huge = format!("<!doctype html><title>t</title><main>{}", "<div>".repeat(2_000_000));
    let server = Server::start(move |base, _m, path| match path {
        "/sitemap.xml" => Resp::xml(&sitemap(base, &["/huge", "/binary", "/messy", "/deep", "/json", "/long"])),
        "/huge" => Resp::html(&huge),
        "/binary" => Resp::html(&String::from_utf8_lossy(&[0u8, 159, 146, 150, 255, 60, 97, 32, 104, 114, 101, 102, 61, 34])),
        "/messy" => Resp::html(
            "<a href=\"http://[::1\"><a href=\"//\"><img src=\"\"><a href=\"https://\"><a href='javascript:alert(1)'><base href=\"::\"><</a></main></title><p/<<",
        ),
        "/deep" => Resp::html(&"<b><i>".repeat(100_000)),
        "/json" => Resp { status: 200, headers: vec![("Content-Type".into(), "application/json".into())], body: b"{\"a\": \"<main>\"}".to_vec() },
        "/long" => Resp::html(&format!("<a href=\"/{}\">x</a>", "a".repeat(100_000))),
        _ => Resp::status(404),
    });
    let report = run(&server.base, Options::default());
    assert_eq!(report.pages.len(), 6);
    let huge = page(&report, "/huge");
    assert_eq!(huge.status, Some(200));
    assert!(huge.truncated && huge.bytes == 5 * 1024 * 1024, "{} {}", huge.truncated, huge.bytes);
    // Something that is not HTML is not read for a landmark.
    assert_eq!((page(&report, "/json").has_main, page(&report, "/json").has_title), (None, None));
    // A link longer than any address is left alone.
    assert!(page(&report, "/long").broken_links.is_empty());
}

#[test]
fn a_site_that_does_not_answer_is_a_report_that_says_so() {
    // Nothing listens on this port (it was bound and let go).
    let port = std::net::TcpListener::bind("127.0.0.1:0").expect("bind").local_addr().expect("addr").port();
    let report = run(&format!("https://127.0.0.1:{port}/"), Options::default());
    assert_eq!(report.robots, RobotsState::Unreachable);
    assert_eq!(report.pages.len(), 1);
    assert!(report.pages[0].error.is_some());
    assert!(report.has_problems());
    // An https address says what it cannot say: the certificate's expiry.
    assert_eq!(report.certificate.status, CertificateState::NotAvailable);
    assert!(report.certificate.note.contains("not available"), "{}", report.certificate.note);
}

#[test]
fn addresses_that_are_not_a_site_are_refused_with_a_sentence() {
    for bad in ["ftp://example.test/", "file:///etc/passwd", "not an address", "https://user:pw@example.test/", "https://"] {
        assert!(check(bad, Options::default()).is_err(), "{bad}");
    }
    assert!(check(&format!("http://example.test/{}", "a".repeat(5000)), Options::default()).is_err());
}

#[test]
fn the_text_names_each_page_with_its_times_and_its_problems() {
    let server = Server::start(|_b, _m, path| match path {
        "/" => Resp::html("<!doctype html><title></title><p><a href=\"/gone\">gone</a>"),
        _ => Resp::status(404),
    });
    let text = run(&server.base, Options::default()).text();
    assert!(text.contains("200  http://127.0.0.1:"), "{text}");
    assert!(text.contains("first byte") && text.contains("total") && text.contains("B"), "{text}");
    assert!(text.contains("no main landmark") && text.contains("no title") && text.contains("broken link: "), "{text}");
    assert!(text.contains("certificate: none, the address is http"), "{text}");
}
