//! `webcraft_check::gather` against small servers on this machine: which pages of a site a search keeps, what it keeps of them, and the ways a site
//! says no.

mod common;

use std::time::{Duration, Instant};

use common::{Resp, Server};
use webcraft_check::{Gather, Gathered, gather};

fn how() -> Gather {
    Gather { most: 50, apart: Duration::ZERO, about: Some("https://find.example.org/about.html".to_owned()), near: true }
}

fn paths(server: &Server, found: &Gathered) -> Vec<String> {
    found.pages.iter().map(|p| p.address.strip_prefix(&server.base).expect("the site's own").to_owned()).collect()
}

fn page(title: &str, body: &str) -> Resp {
    Resp::html(&format!("<!doctype html><html lang=en><head><title>{title}</title><style>p {{}}</style></head><body>{body}</body></html>"))
}

#[test]
fn the_words_of_a_page_are_what_a_person_reads_in_its_main_part() {
    let server = Server::start(|_, _, path| match path {
        "/" => page(
            " Lamps\n &amp; light ",
            "<nav><a href=/two>Menu words</a></nav><main><h1>Lamps</h1><p>It <b>hum</b>s.</p><p>Fix\n it</p><script>no()</script></main><footer>Foot</footer>",
        ),
        "/two" => Resp::html("<header>Top</header><h1>Second</h1><ul><li>One<li>Two</ul>"),
        _ => Resp::status(404),
    });
    let found = gather(&server.base, &how()).expect("gathers");
    let kept: Vec<(&str, &str)> = found.pages.iter().map(|p| (p.title.as_str(), p.words.as_str())).collect();
    assert_eq!(kept, [("Lamps & light", "Lamps It hums. Fix it"), ("Second", "Second One Two")]);
    assert!(found.whole() && found.declined == 0);
    assert!(
        server.seen().iter().all(|s| s.user_agent.ends_with("(webcraft-cli gather; +https://find.example.org/about.html)")),
        "{:?}",
        server.seen()
    );
    assert_eq!(server.most_at_once(), 1);
}

#[test]
fn a_page_is_kept_only_where_the_site_lets_it_be() {
    let server = Server::start(|_, _, path| match path {
        "/robots.txt" => Resp::text("User-agent: *\nDisallow: /private\n\nUser-agent: OtherBot\nDisallow: /"),
        "/" => page(
            "Home",
            "<a href=/private/one>1</a><a href=/meta>2</a><a href=/header>3</a><a href=/other>4</a><a rel='x nofollow' href=/unfollowed>5</a><a href=/quiet>6</a>",
        ),
        "/meta" => page("Meta", "<meta name=Robots content='NoIndex, follow'><a href=/after-meta>on</a>"),
        "/header" => {
            let mut r = page("Header", "x");
            r.headers.push(("X-Robots-Tag".into(), "none".into()));
            r
        }
        "/other" => {
            let mut r = page("Other", "for another reader");
            r.headers.push(("X-Robots-Tag".into(), "otherbot: noindex".into()));
            r
        }
        "/quiet" => page("Quiet", "<meta name=webcraft content=nofollow><a href=/unfollowed>on</a>"),
        _ => page("Page", "x"),
    });
    let found = gather(&server.base, &how()).expect("gathers");
    assert_eq!(paths(&server, &found), ["/", "/other", "/quiet", "/after-meta"]);
    assert_eq!((found.declined, found.whole()), (3, true));
    let asked = server.paths();
    assert!(!asked.iter().any(|p| p.starts_with("/private") || p == "/unfollowed"), "{asked:?}");
}

#[test]
fn it_stays_on_the_site_and_in_the_folder_it_was_given_and_keeps_each_page_once() {
    let away = Server::start(|_, _, _| page("Away", "x"));
    let far = away.base.clone();
    let server = Server::start(move |_, _, path| match path {
        "/notes/" => page(
            "Notes",
            &format!(
                "<a href='{far}/x'>away</a><a href=../shop/>shop</a><a href=one#a>1</a><a href=one#b>1</a><a href=old>old</a><a href=gone>g</a><a href=mailto:a@example.org>m</a><a href=pic.png>p</a>"
            ),
        ),
        "/notes/one" => page("One", "x"),
        "/notes/old" => Resp::redirect("/notes/one"),
        "/notes/pic.png" => Resp::png(),
        "/shop/" => page("Shop", "x"),
        _ => Resp::status(404),
    });
    let found = gather(&format!("{}/notes/", server.base), &how()).expect("gathers");
    assert_eq!(paths(&server, &found), ["/notes/", "/notes/one"]);
    assert!(found.whole(), "a page that is gone or moved is no fault");
    assert!(away.paths().is_empty() && !server.paths().contains(&"/shop/".to_owned()));
}

#[test]
fn a_sitemap_says_which_pages_there_are_and_the_most_asked_for_is_kept_to() {
    let server = Server::start(|base, _, path| match path {
        "/sitemap.xml" => {
            let urls: String = (0..9).map(|n| format!("<url><loc>{base}/p{n}</loc></url>")).collect();
            Resp::xml(&format!("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{urls}</urlset>"))
        }
        "/p1" => Resp::status(503),
        _ => page("Page", "<a href=/not-in-it>x</a>"),
    });
    let found = gather(&server.base, &Gather { most: 4, ..how() }).expect("gathers");
    assert_eq!(paths(&server, &found), ["/p0", "/p2", "/p3"]);
    assert!(found.more && found.failed == 1 && !found.whole());
    assert!(gather(&server.base, &how()).expect("gathers").pages.len() == 8 && !server.paths().contains(&"/not-in-it".to_owned()));
}

#[test]
fn a_site_whose_rules_cant_be_read_or_that_isnt_out_on_the_internet_is_not_read() {
    let server = Server::start(|_, _, path| if path == "/robots.txt" { Resp::status(500) } else { page("Page", "x") });
    let found = gather(&server.base, &how()).expect("gathers");
    assert!(found.pages.is_empty() && !found.whole());
    assert!(server.paths().iter().all(|p| p == "/robots.txt"), "{:?}", server.paths());

    let near = Server::start(|_, _, _| page("Router", "the password is on the box"));
    for address in [near.base.clone(), near.base.replace("127.0.0.1", "localhost")] {
        let found = gather(&address, &Gather { near: false, ..how() }).expect("gathers");
        assert!(found.pages.is_empty() && !found.whole(), "{address}");
    }
    assert!(near.seen().is_empty());
    assert!(gather("ftp://example.org/", &how()).is_err());
}

#[test]
fn it_waits_between_two_requests() {
    let server = Server::start(|_, _, path| if path == "/" { page("Home", "<a href=/two>2</a>") } else { Resp::status(404) });
    let began = Instant::now();
    gather(&server.base, &Gather { apart: Duration::from_millis(200), ..how() }).expect("gathers");
    // The rules, the sitemap, the page and the one it links to: a wait before each but the first.
    assert_eq!(server.paths().len(), 4);
    assert!(began.elapsed() >= Duration::from_millis(600));
}
