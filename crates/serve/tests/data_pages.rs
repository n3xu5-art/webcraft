//! WC-28b: `serve` fills pages that show data (`docs/design.md` §24.1), against a real server on a free port and the
//! `docs/examples/wc28a/blog.webcraft` example. Each test is a browser speaking raw HTTP; rows are put in the database the way a flow
//! would leave them (32 hex digits for an id), so a test can say exactly what is stored.

mod common;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::{Reply, request};
use webcraft_model::file::from_json;
use webcraft_model::{Access, Element, FieldKind, Href, Input, NodeKind, Provider, ProviderKind, RepeatFilter, Response, SignUp, Site, Tag};
use webcraft_serve::{Options, Running, start};

const BLOG: &str = include_str!("../../../docs/examples/wc28a/blog.webcraft");
const SHOP: &str = include_str!("../../../docs/examples/wc26a/shop.webcraft");
const PASSWORD: &str = "correct horse battery staple";

impl Reply {
    fn sets(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
            .filter(|(_, c)| !c.contains("Max-Age=0"))
            .filter_map(|(_, c)| c.split(';').next())
            .find_map(|pair| pair.strip_prefix(&format!("{name}=")).map(str::to_owned))
    }
    /// The `href` of every link (`a`) in the body, `None` for an `a` with none.
    fn links(&self) -> Vec<Option<String>> {
        let text = self.text();
        let mut out = Vec::new();
        let mut rest = text.as_str();
        while let Some(at) = rest.find("<a") {
            rest = &rest[at + 2..];
            let Some(end) = rest.find('>') else { break };
            let tag = &rest[..end];
            if !(tag.is_empty() || tag.starts_with(' ')) {
                continue;
            }
            out.push(tag.split_once("href=\"").and_then(|(_, v)| v.split('"').next()).map(str::to_owned));
        }
        out
    }
}

async fn get(s: &Server, path: &str) -> Reply {
    request(s.addr, "GET", path, &[], b"").await
}

fn form(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut s = form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        s.append_pair(k, v);
    }
    s.finish().into_bytes()
}

/// The blog with local accounts in place of its n3xu5 sign-in, so a test can sign in with no provider.
fn blog() -> Site {
    let mut site = from_json(BLOG).expect("the example opens");
    site.backend.auth = vec![Provider { id: "here".into(), kind: ProviderKind::Local { sign_up: SignUp::Open }, label: "Sign in here".into() }];
    site
}

struct Server {
    running: Running,
    addr: SocketAddr,
    data: PathBuf,
    log: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn log(&self) -> String {
        self.log.lock().map(|l| l.join("\n")).unwrap_or_default()
    }

    async fn db(&self, service: Option<&str>) -> sqlx::SqlitePool {
        let file = match service {
            Some(s) => self.data.join("services").join(s).join("site.db"),
            None => self.data.join("site.db"),
        };
        sqlx::SqlitePool::connect(&format!("sqlite://{}", file.display())).await.expect("opens")
    }
}

fn data_dir(name: &str) -> PathBuf {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("data-pages-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    data
}

async fn launch(name: &str, site: Site) -> Server {
    launch_with(name, site, |_| {}).await
}

/// As [`launch`], with the options changed by `change` first.
async fn launch_with(name: &str, site: Site, change: impl FnOnce(&mut Options)) -> Server {
    let data = data_dir(name);
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.limits.set_posts(0, 0);
    options.log = Arc::new(move |line: &str| {
        if let Ok(mut l) = sink.lock() {
            l.push(line.to_owned());
        }
    });
    change(&mut options);
    let running = start(site, options).await.expect("starts");
    let addr = running.addr();
    Server { running, addr, data, log }
}

/// The id of the `n`th row a test makes: 32 lower-case hex digits, so a later row has a larger one.
fn id(n: u32) -> String {
    format!("{n:032x}")
}

async fn add_post(pool: &sqlx::SqlitePool, n: u32, title: &str, body: &str, path: &str) {
    sqlx::query("INSERT INTO \"posts\" (\"id\", \"title\", \"body\", \"path\") VALUES (?1, ?2, ?3, ?4)")
        .bind(id(n))
        .bind(title)
        .bind(body)
        .bind(path)
        .execute(pool)
        .await
        .expect("a row");
}

fn order(text: &str, titles: &[&str]) -> Vec<Option<usize>> {
    titles.iter().map(|t| text.find(&format!(">{t}<"))).collect()
}

fn in_order(positions: &[Option<usize>]) -> bool {
    positions.iter().all(Option::is_some) && positions.windows(2).all(|w| w[0] < w[1])
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Rendering.

#[tokio::test]
async fn the_index_lists_the_posts_newest_first_and_an_item_page_shows_one() {
    let s = launch("list", blog()).await;
    let pool = s.db(None).await;
    for (n, title) in [(1, "First"), (2, "Second"), (3, "Third")] {
        add_post(&pool, n, title, &format!("Body of {title}"), &format!("/post/{}", id(n))).await;
    }
    let r = get(&s, "/").await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.header("content-type"), Some("text/html; charset=utf-8"));
    assert_eq!(r.header("cache-control"), Some("no-store"));
    assert!(r.header("content-security-policy").is_some_and(|c| c.contains("script-src 'self'")));
    assert!(in_order(&order(&r.text(), &["Third", "Second", "First"])), "newest first: {}", r.text());
    assert_eq!(r.links(), [Some(format!("/post/{}", id(3))), Some(format!("/post/{}", id(2))), Some(format!("/post/{}", id(1)))]);
    assert_eq!(get(&s, "/index.html").await.body, r.body);
    let item = get(&s, &format!("/post/{}", id(2))).await;
    assert_eq!(item.status, 200, "{}", item.text());
    assert!(item.text().contains(">Second<") && item.text().contains("Body of Second") && !item.text().contains("Third"), "{}", item.text());
    let head = request(s.addr, "HEAD", "/", &[], b"").await;
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-length").and_then(|n| n.parse::<usize>().ok()), Some(r.body.len()));
    assert!(head.body.is_empty());
    pool.close().await;
    s.running.stop().await;
}

#[tokio::test]
async fn an_unknown_or_malformed_id_gets_the_not_found_every_unknown_path_gets() {
    let s = launch("ids", blog()).await;
    let pool = s.db(None).await;
    add_post(&pool, 1, "Only", "Body", "/").await;
    let nothing = get(&s, "/nothing-here").await;
    assert_eq!(nothing.status, 404);
    for path in [
        format!("/post/{}", id(99)),
        "/post/".to_owned(),
        "/post".to_owned(),
        "/post.html".to_owned(),
        "/post/1".to_owned(),
        format!("/post/{}", "A".repeat(32)),
        format!("/post/{}/more", id(1)),
        "/post/%27%20OR%201%3D1".to_owned(),
        format!("/post/{}%00", id(1)),
        "/post/..%2f..%2fsite.db".to_owned(),
    ] {
        let r = get(&s, &path).await;
        assert_eq!(r.status, 404, "{path}");
        assert_eq!(r.body, nothing.body, "{path}: the same answer as a path the site doesn't have");
    }
    assert_eq!(get(&s, &format!("/post/{}", id(1))).await.status, 200);
    assert_eq!(request(s.addr, "POST", "/index.html", &[], b"").await.status, 405);
    pool.close().await;
    s.running.stop().await;
}

fn paged(limit: u32) -> Site {
    let mut site = blog();
    let index = site.pages.iter_mut().find(|p| p.slug == "index").expect("a page");
    for el in &mut index.body[0].children {
        if let Tag::Repeat { limit: Some(l), .. } = &mut el.tag {
            *l = limit;
        }
    }
    site
}

#[tokio::test]
async fn paging_with_more_is_stable_when_new_rows_arrive_between_requests() {
    let s = launch("paging", paged(2)).await;
    let pool = s.db(None).await;
    for n in 1..=5 {
        add_post(&pool, n, &format!("Post {n}"), "", "/").await;
    }
    let first = get(&s, "/").await;
    assert!(in_order(&order(&first.text(), &["Post 5", "Post 4"])) && !first.text().contains("Post 3"), "{}", first.text());
    let more = first.links().into_iter().flatten().find(|l| l.starts_with('?')).expect("a More link");
    assert_eq!(more, format!("?after={}", id(4)));
    add_post(&pool, 6, "Post 6", "", "/").await;
    add_post(&pool, 7, "Post 7", "", "/").await;
    let second = get(&s, &format!("/{more}")).await;
    assert!(in_order(&order(&second.text(), &["Post 3", "Post 2"])), "{}", second.text());
    assert!(!second.text().contains("Post 6") && !second.text().contains("Post 4"));
    let more = second.links().into_iter().flatten().find(|l| l.starts_with('?')).expect("a More link");
    assert_eq!(more, format!("?after={}", id(2)));
    let third = get(&s, &format!("/{more}")).await;
    assert!(third.text().contains(">Post 1<") && !third.text().contains("More"), "{}", third.text());
    let top = get(&s, "/").await;
    assert!(in_order(&order(&top.text(), &["Post 7", "Post 6"])), "{}", top.text());
    for bad in ["?after=junk", "?after=", "?after=%27%3B%20DROP%20TABLE%20posts"] {
        let r = get(&s, &format!("/{bad}")).await;
        assert!(r.status == 200 && r.text().contains("Post 7"), "{bad}");
    }
    let none = get(&s, &format!("/?after={}", id(500))).await;
    assert!(none.status == 200 && !none.text().contains("Post "), "{}", none.text());
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM posts").fetch_one(&pool).await.expect("counts");
    assert_eq!(n, 7);
    pool.close().await;
    s.running.stop().await;
}

/// The blog whose thanks page also lists the orders for the item ordered: a repeat of `orders` filtered by the page input `wanted`.
fn filtered() -> Site {
    let mut site = blog();
    let thanks = site.pages.iter_mut().find(|p| p.slug == "thanks").expect("a page");
    thanks.inputs.push(webcraft_model::Field { name: "wanted".into(), kind: FieldKind::Text { max: 100 }, required: false });
    let template = thanks.body[0].children[0].clone();
    let hole = Element { tag: Tag::Hole { name: "item".into() }, text: None, children: vec![], ..template.clone() };
    let line = Element { tag: Tag::P, text: None, children: vec![hole], ..template.clone() };
    let repeat = Element {
        tag: Tag::Repeat {
            collection: "orders".into(),
            filter: Some(RepeatFilter { field: "item".into(), value: "wanted".into() }),
            order: None,
            limit: Some(10),
            group: None,
        },
        text: None,
        children: vec![line],
        ..template
    };
    thanks.body[0].children.push(repeat);
    site.backend.collections.iter_mut().find(|c| c.name == "orders").expect("a collection").shown_to = Some(Access::Anyone);
    let flow = site.backend.flows.iter_mut().find(|f| f.id == "order").expect("a flow");
    for node in &mut flow.nodes {
        if let NodeKind::Respond { response: Response::Page { values, .. } } = &mut node.kind {
            values.insert("wanted".into(), Input::Wire { node: "trigger".into(), output: "item".into() });
        }
    }
    site
}

#[tokio::test]
async fn a_flows_answer_page_shows_its_values_and_a_filter_keeps_the_rows_that_match() {
    let s = launch("answer", filtered()).await;
    let order = |item: &'static str| {
        let addr = s.addr;
        async move { request(addr, "POST", "/order", &[("Content-Type", "application/x-www-form-urlencoded")], &form(&[("item", item)])).await }
    };
    let apple = order("apple").await;
    assert_eq!(apple.status, 200, "{}", apple.text());
    assert_eq!(apple.header("cache-control"), Some("no-store"));
    order("banana").await;
    let last = order("apple").await;
    let pool = s.db(None).await;
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM orders ORDER BY rowid").fetch_all(&pool).await.expect("rows");
    assert_eq!(ids.len(), 3);
    // An id is one long word, so it holds a place where it may be broken.
    let shown = last.text().replace("<wbr>", "");
    assert!(shown.contains(&ids[2]) && !shown.contains(&ids[0]), "{shown}");
    assert_eq!(last.text().matches("apple").count(), 2, "{}", last.text());
    assert!(!last.text().contains("banana"));
    // Asked for with no answer behind it, the page has no values, so a filter matches nothing.
    let bare = get(&s, "/thanks.html").await;
    assert_eq!(bare.status, 200);
    assert!(!bare.text().contains("apple") && !bare.text().contains(&ids[0]), "{}", bare.text());
    pool.close().await;
    s.running.stop().await;
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Access.

async fn sign_up(s: &Server, name: &str) -> String {
    let page = request(s.addr, "GET", "/_webcraft/auth/local/sign-up", &[], b"").await;
    assert_eq!(page.status, 200, "{}", page.text());
    let signin = page.sets("webcraft-signin").expect("a sign-in cookie");
    let text = page.text();
    let at = text.find("name=\"t\" value=\"").expect("a token") + "name=\"t\" value=\"".len();
    let token = text[at..].split('"').next().expect("a token").to_owned();
    let body = form(&[("t", &token), ("name", name), ("password", PASSWORD), ("again", PASSWORD)]);
    let made = request(
        s.addr,
        "POST",
        "/_webcraft/auth/local/sign-up",
        &[("Cookie", &format!("webcraft-signin={signin}")), ("Sec-Fetch-Site", "same-origin"), ("Content-Type", "application/x-www-form-urlencoded")],
        &body,
    )
    .await;
    assert_eq!(made.status, 200, "{}", made.text());
    format!("webcraft-session={}", made.sets("webcraft-session").expect("a session"))
}

#[tokio::test]
async fn the_tips_inbox_is_for_editors_and_for_nobody_else() {
    let s = launch("inbox", blog()).await;
    let pool = s.db(None).await;
    sqlx::query("INSERT INTO \"tips\" (\"id\", \"message\", \"contact\") VALUES (?1, ?2, ?3)")
        .bind(id(1))
        .bind("A secret tip about the mayor")
        .bind("x")
        .execute(&pool)
        .await
        .expect("a row");
    let out = get(&s, "/inbox.html").await;
    assert_eq!(out.status, 303);
    assert!(out.header("location").is_some_and(|l| l.starts_with("/_webcraft/auth/sign-in?next=")));
    assert!(!out.text().contains("secret"));
    let ada = sign_up(&s, "ada").await;
    let wrong = request(s.addr, "GET", "/inbox.html", &[("Cookie", &ada)], b"").await;
    assert_eq!(wrong.status, 403);
    assert!(!wrong.text().contains("secret"));
    let data = s.data.clone();
    let who = tokio::task::spawn_blocking(move || webcraft_serve::admin::list(&data)).await.expect("joins").expect("lists");
    let person = who.iter().find(|e| e.name.as_deref() == Some("ada")).expect("ada").id.clone();
    let data = s.data.clone();
    tokio::task::spawn_blocking(move || webcraft_serve::admin::grant(&data, &["editor".to_owned()], &person, "editor"))
        .await
        .expect("joins")
        .expect("granted");
    let editor = request(s.addr, "GET", "/inbox.html", &[("Cookie", &ada)], b"").await;
    assert_eq!(editor.status, 200, "{}", editor.text());
    assert!(editor.text().contains("A secret tip about the mayor"));
    assert_eq!(editor.header("cache-control"), Some("no-store"));
    assert!(!get(&s, "/").await.text().contains("secret"));
    pool.close().await;
    s.running.stop().await;
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Escaping: no stored value is ever interpreted.

#[tokio::test]
async fn a_stored_value_is_text_and_never_markup() {
    let s = launch("escape", blog()).await;
    let pool = s.db(None).await;
    let titles = ["<script>alert(1)</script>", "\"><img src=x onerror=1>", "</p><p>", "Tom & 'Jerry' <b>"];
    for (n, t) in titles.iter().enumerate() {
        add_post(&pool, n as u32 + 1, t, "", "/").await;
    }
    let text = get(&s, "/").await.text();
    assert!(!text.contains("<script>alert") && !text.contains("<img src=x") && !text.contains("</p><p>") && !text.contains("<b>"), "{text}");
    for escaped in [
        "&lt;script&gt;alert(1)&lt;/script&gt;",
        "&quot;&gt;&lt;img src=x onerror=1&gt;",
        "&lt;/p&gt;&lt;p&gt;",
        "Tom &amp; &#39;Jerry&#39; &lt;b&gt;",
    ] {
        assert!(text.contains(escaped), "{escaped} in {text}");
    }
    let drawn = [
        "!doctype", "html", "/html", "head", "/head", "meta", "title", "/title", "link", "body", "/body", "main", "/main", "div", "/div", "h1",
        "/h1", "h2", "/h2", "article", "/article", "a", "/a",
    ];
    for tag in text.split('<').skip(1) {
        let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '/' || *c == '!').collect();
        assert!(drawn.contains(&name.as_str()), "a tag the designer didn't draw: <{name} in {text}");
    }
    pool.close().await;
    s.running.stop().await;
}

#[tokio::test]
async fn a_link_is_drawn_with_an_address_only_if_it_passes_the_rule() {
    let s = launch("addresses", blog()).await;
    let pool = s.db(None).await;
    let paths = [
        ("good path", "/post/abc?x=1&y=\"2\""),
        ("good https", "https://example.org/a?b=1&c=2"),
        ("javascript", "javascript:alert(1)"),
        ("protocol relative", "//evil.test"),
        ("backslash", "/\\evil"),
        ("leading space", " https://x"),
        ("data", "data:text/html,<script>alert(1)</script>"),
        ("plain http", "http://insecure.test/"),
        ("newline", "/ok\n//evil.test"),
        ("tab", "/\t/evil.test"),
        ("not a url", "https://"),
        ("uppercase scheme", "JAVASCRIPT:alert(1)"),
        ("empty", ""),
    ];
    for (n, (title, path)) in paths.iter().enumerate() {
        add_post(&pool, n as u32 + 1, title, "", path).await;
    }
    let r = get(&s, "/").await;
    let links: Vec<Option<String>> = r.links().into_iter().rev().collect();
    assert_eq!(links.len(), paths.len());
    let shown: Vec<(&str, Option<&str>)> = paths.iter().map(|(t, _)| *t).zip(links.iter().map(Option::as_deref)).collect();
    let allowed = |name: &str| shown.iter().find(|(t, _)| *t == name).and_then(|(_, l)| *l);
    assert_eq!(allowed("good path"), Some("/post/abc?x=1&amp;y=&quot;2&quot;"));
    assert_eq!(allowed("good https"), Some("https://example.org/a?b=1&amp;c=2"));
    for refused in [
        "javascript",
        "protocol relative",
        "backslash",
        "leading space",
        "data",
        "plain http",
        "newline",
        "tab",
        "not a url",
        "uppercase scheme",
        "empty",
    ] {
        assert_eq!(allowed(refused), None, "{refused}");
    }
    let text = r.text().to_lowercase();
    for never in ["javascript:", "//evil", "\\evil", "data:text", "http://insecure"] {
        assert!(!text.contains(never), "{never} is in the page: {text}");
    }
    let log = s.log();
    assert!(log.contains("page index:") && log.contains("left out"), "{log}");
    assert!(!log.contains("evil") && !log.contains("javascript"), "{log}");
    pool.close().await;
    s.running.stop().await;
}

#[tokio::test]
async fn a_long_text_keeps_its_line_breaks_and_nothing_else() {
    let s = launch("long", blog()).await;
    let pool = s.db(None).await;
    add_post(&pool, 1, "T", "one <b>bold</b>\ntwo\r\nthree\rfour <i onclick=x>&amp;</i>\n\nsix", "/").await;
    let text = get(&s, &format!("/post/{}", id(1))).await.text();
    assert!(text.contains("one &lt;b&gt;bold&lt;/b&gt;<br>two<br>three<br>four &lt;i onclick=x&gt;&amp;amp;&lt;/i&gt;<br><br>six"), "{text}");
    assert!(!text.contains("<b>") && !text.contains("<i "));
    pool.close().await;
    s.running.stop().await;
}

#[tokio::test]
async fn an_image_source_is_a_file_of_the_site_or_nothing() {
    let mut site = blog();
    let post = site.pages.iter_mut().find(|p| p.slug == "post").expect("a page");
    let template = post.body[0].children[0].clone();
    let image =
        Element { tag: Tag::Img { src: "hole:path".into(), alt: webcraft_model::Alt::Decorative }, text: None, children: vec![], ..template.clone() };
    let link = Element { tag: Tag::A { href: Href::Hole("path".into()) }, text: Some("Go".into()), children: vec![], ..template };
    // A page names the file, so the site serves it; an image whose source is a hole may name only files the site serves.
    let named =
        Element { tag: Tag::Img { src: "images/a.png".into(), alt: webcraft_model::Alt::Decorative }, text: None, children: vec![], ..image.clone() };
    post.body[0].children.push(named);
    post.body[0].children.push(image);
    post.body[0].children.push(link);
    let folder = data_dir("img-site");
    std::fs::create_dir_all(folder.join("images")).expect("a folder");
    std::fs::write(folder.join("images/a.png"), b"\x89PNG").expect("a file");
    let data = data_dir("img");
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.assets = Some(folder.clone());
    let running = start(site, options).await.expect("starts");
    let addr = running.addr();
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", data.join("site.db").display())).await.expect("opens");
    let sources = ["/images/a.png", "/images/missing.png", "https://example.org/a.png", "/images/a.png?x=1", "/", "/../site.db", "javascript:x"];
    for (n, path) in sources.iter().enumerate() {
        add_post(&pool, n as u32 + 1, "T", "", path).await;
    }
    let mut got = Vec::new();
    for n in 1..=sources.len() as u32 {
        let r = request(addr, "GET", &format!("/post/{}", id(n)), &[], b"").await;
        assert_eq!(r.status, 200);
        let text = r.text();
        got.push(text.rsplit_once("<img").and_then(|(_, v)| v.split_once("src=\"")).and_then(|(_, v)| v.split('"').next()).map(str::to_owned));
    }
    assert_eq!(got, [Some("/images/a.png".to_owned()), None, None, None, None, None, None]);
    pool.close().await;
    running.stop().await;
    let _ = std::fs::remove_dir_all(&folder);
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Limits.

#[tokio::test]
async fn a_page_past_a_megabyte_is_cut_short_and_says_so() {
    let mut site = paged(100);
    site.backend.collections.iter_mut().find(|c| c.name == "posts").expect("a collection").fields[1].kind = FieldKind::LongText { max: 100_000 };
    let post_body = site.pages.iter().find(|p| p.slug == "post").expect("a page").body[0].children[1].clone();
    let index = site.pages.iter_mut().find(|p| p.slug == "index").expect("a page");
    let repeat = index.body[0].children.iter_mut().find(|e| matches!(e.tag, Tag::Repeat { .. })).expect("a repeat");
    repeat.children[0].children.push(post_body);
    let s = launch("cut", site).await;
    let pool = s.db(None).await;
    let big = "x".repeat(20_000);
    for n in 1..=100 {
        add_post(&pool, n, &format!("Post {n}"), &big, "/").await;
    }
    let r = get(&s, "/").await;
    assert_eq!(r.status, 200);
    let text = r.text();
    assert!(text.contains("it was cut short."), "the sentence is there");
    assert!(r.body.len() < 1024 * 1024 + 64 * 1024, "{} bytes", r.body.len());
    let rows = text.matches("<article>").count();
    assert!((40..100).contains(&rows), "{rows} rows");
    let more = r.links().into_iter().flatten().find(|l| l.starts_with('?')).expect("a More link");
    assert_eq!(more, format!("?after={}", id(101 - rows as u32)));
    assert!(s.log().contains("page index: it was cut short"));
    sqlx::query("DELETE FROM posts WHERE rowid <= 90").execute(&pool).await.expect("deleted");
    let small = get(&s, "/").await;
    assert!(!small.text().contains("cut short") && !small.links().iter().flatten().any(|l| l.starts_with('?')));
    pool.close().await;
    s.running.stop().await;
}

#[tokio::test]
async fn a_repeat_draws_its_limit_or_every_row_and_the_operator_may_set_a_limit_of_their_own() {
    // The designer's limit.
    let s = launch("limit", paged(3)).await;
    let pool = s.db(None).await;
    for n in 1..=10 {
        add_post(&pool, n, &format!("Post {n}"), "", "/").await;
    }
    assert_eq!(get(&s, "/").await.text().matches("<article>").count(), 3);
    pool.close().await;
    s.running.stop().await;

    // No limit: every row (Nova, 2026-12-23: the only limits are the machine's). And any number of repeats on a page.
    let mut site = blog();
    let main = &mut site.pages.iter_mut().find(|p| p.slug == "index").expect("a page").body[0];
    for el in &mut main.children {
        if let Tag::Repeat { limit, .. } = &mut el.tag {
            *limit = None;
        }
    }
    let repeat = main.children.iter().find(|e| matches!(e.tag, Tag::Repeat { .. })).expect("a repeat").clone();
    for _ in 0..19 {
        main.children.push(repeat.clone());
    }
    let s = launch("no-limit", site.clone()).await;
    let pool = s.db(None).await;
    for n in 1..=150 {
        add_post(&pool, n, &format!("Post {n}"), "", "/").await;
    }
    let text = get(&s, "/").await.text();
    assert_eq!(text.matches("<article>").count(), 150 * 20, "twenty repeats, every row in each");
    assert!(!text.contains(">More<"), "nothing left over");
    pool.close().await;
    s.running.stop().await;

    // The operator's limit (`pages.rows` in `limits.toml`): the rest are a More link away.
    let s = launch_with("max-rows", site, |o| o.limits.page_rows = Some(4)).await;
    let pool = s.db(None).await;
    for n in 1..=10 {
        add_post(&pool, n, &format!("Post {n}"), "", "/").await;
    }
    let text = get(&s, "/").await.text();
    assert_eq!(text.matches("<article>").count(), 4 * 20, "four rows in each repeat");
    assert!(text.contains(">More<"), "the rest are a More link away");
}

/// The blog with a required `when` (a date and time) on its posts, its index's repeat grouped by the month of it, in `zone`.
fn by_month(lang: &str, zone: Option<&str>) -> Site {
    let mut site = blog();
    site.lang = lang.to_owned();
    site.time_zone = zone.map(str::to_owned);
    let posts = site.backend.collections.iter_mut().find(|c| c.name == "posts").expect("posts");
    posts.fields.push(webcraft_model::Field { name: "when".into(), kind: FieldKind::DateTime, required: true });
    let index = site.pages.iter_mut().find(|p| p.slug == "index").expect("a page");
    for el in &mut index.body[0].children {
        if let Tag::Repeat { group, .. } = &mut el.tag {
            *group = Some(webcraft_model::RepeatGroup { field: "when".into(), by: webcraft_model::GroupBy::Month, level: 3 });
        }
    }
    site
}

async fn add_event(pool: &sqlx::SqlitePool, n: u32, title: &str, when: &str) {
    sqlx::query("INSERT INTO \"posts\" (\"id\", \"title\", \"body\", \"path\", \"when\") VALUES (?1, ?2, '', '/', ?3)")
        .bind(id(n))
        .bind(title)
        .bind(when)
        .execute(pool)
        .await
        .expect("a row");
}

#[tokio::test]
async fn a_grouped_repeat_puts_its_rows_under_their_months_in_the_site_time_zone() {
    let s = launch("months", by_month("en", Some("America/New_York"))).await;
    let pool = s.db(None).await;
    // Stored out of date order; the page reads them earliest first.
    add_event(&pool, 1, "Carols", "2026-12-15T12:00:00-05:00").await;
    add_event(&pool, 2, "New Year", "2027-01-02T00:00:00Z").await;
    add_event(&pool, 3, "Harvest", "2026-11-30T12:00:00Z").await;
    // 10 pm on 30 November in New York, although it is December in UTC.
    add_event(&pool, 4, "Late", "2026-12-01T03:00:00Z").await;
    let r = get(&s, "/").await;
    assert_eq!(r.status, 200, "{}", r.text());
    let text = r.text();
    let order = |marks: &[&str]| marks.iter().map(|m| text.find(m)).collect::<Vec<_>>();
    assert!(
        in_order(&order(&[
            "<h3>November 2026</h3>",
            ">Harvest<",
            ">Late<",
            "<h3>December 2026</h3>",
            ">Carols<",
            "<h3>January 2027</h3>",
            ">New Year<"
        ])),
        "{text}"
    );
    assert_eq!(text.matches("<h3>").count(), 3, "one heading a month: {text}");
    pool.close().await;
    s.running.stop().await;

    // The same rows in UTC: "Late" is in December.
    let s = launch("months-utc", by_month("en", None)).await;
    let pool = s.db(None).await;
    add_event(&pool, 3, "Harvest", "2026-11-30T12:00:00Z").await;
    add_event(&pool, 4, "Late", "2026-12-01T03:00:00Z").await;
    let text = get(&s, "/").await.text();
    assert!(in_order(&order_of(&text, &["<h3>November 2026</h3>", ">Harvest<", "<h3>December 2026</h3>", ">Late<"])), "{text}");
    pool.close().await;
    s.running.stop().await;
}

fn order_of(text: &str, marks: &[&str]) -> Vec<Option<usize>> {
    marks.iter().map(|m| text.find(m)).collect()
}

#[tokio::test]
async fn month_headings_are_in_the_site_language_and_a_month_continues_after_more() {
    let mut site = by_month("fr", None);
    let index = site.pages.iter_mut().find(|p| p.slug == "index").expect("a page");
    for el in &mut index.body[0].children {
        if let Tag::Repeat { limit, order, .. } = &mut el.tag {
            *limit = Some(2);
            // Latest first: an order by the grouped field may say desc.
            *order = Some(webcraft_model::RepeatOrder { field: "when".into(), desc: true });
        }
    }
    let s = launch("months-fr", site).await;
    let pool = s.db(None).await;
    for (n, day) in [(1, "01"), (2, "02"), (3, "03")] {
        add_event(&pool, n, &format!("Fête {n}"), &format!("2026-12-{day}T12:00:00Z")).await;
    }
    add_event(&pool, 4, "Janvier", "2027-01-05T12:00:00Z").await;
    let first = get(&s, "/").await.text();
    assert!(in_order(&order_of(&first, &["<h3>janvier 2027</h3>", ">Janvier<", "<h3>décembre 2026</h3>", ">Fête 3<"])), "{first}");
    let more = get(&s, &format!("/?after={}", id(3))).await.text();
    assert!(in_order(&order_of(&more, &["<h3>décembre 2026</h3>", ">Fête 2<", ">Fête 1<"])), "the month's heading again: {more}");
    assert!(!s.log().contains("English"), "{}", s.log());
    pool.close().await;
    s.running.stop().await;

    // A language with no month names of its own is written in English, and the start says so once.
    let s = launch("months-qaa", by_month("qaa", None)).await;
    let pool = s.db(None).await;
    add_event(&pool, 1, "One", "2026-12-01T12:00:00Z").await;
    assert!(get(&s, "/").await.text().contains("<h3>December 2026</h3>"));
    assert_eq!(s.log().matches("month headings are in English").count(), 1, "{}", s.log());
    pool.close().await;
    s.running.stop().await;
}

#[tokio::test]
async fn a_time_zone_the_database_lacks_refuses_the_start() {
    let site = by_month("en", Some("Mars/Olympus_Mons"));
    let why = start(site, Options::new("127.0.0.1:0".parse().expect("an address"), data_dir("no-zone"))).await.err().expect("refused").to_string();
    assert!(why.contains("Mars/Olympus_Mons") && why.contains("time-zone database"), "{why}");
}

/// The blog with a required `when` on its posts and a month grid of them on its index, in `zone`, its clock at `now` (Unix seconds).
async fn launch_grid(name: &str, zone: Option<&str>, now: i64) -> Server {
    let mut site = by_month("en", zone);
    let index = site.pages.iter_mut().find(|p| p.slug == "index").expect("a page");
    let grid = Element::new(Tag::MonthGrid { collection: "posts".into(), field: "when".into(), title: "title".into() }, "Calendar");
    index.body[0].children.insert(1, grid);
    let data = data_dir(name);
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.limits.set_posts(0, 0);
    options.clock = Arc::new(move || now);
    options.log = Arc::new(move |line: &str| {
        if let Ok(mut l) = sink.lock() {
            l.push(line.to_owned());
        }
    });
    let running = start(site, options).await.expect("starts");
    let addr = running.addr();
    Server { running, addr, data, log }
}

/// 2026-12-10T12:00:00Z.
const DEC_10: i64 = 1_796_904_000;

#[tokio::test]
async fn the_operators_max_rows_bounds_a_month_grid_and_says_so() {
    let mut s = launch_grid("grid-max", Some("UTC"), DEC_10).await;
    s.running.stop().await;
    let mut site = by_month("en", Some("UTC"));
    let index = site.pages.iter_mut().find(|p| p.slug == "index").expect("a page");
    let grid = Element::new(Tag::MonthGrid { collection: "posts".into(), field: "when".into(), title: "title".into() }, "Calendar");
    index.body[0].children.insert(1, grid);
    s = launch_with("grid-max", site, |o| {
        o.limits.page_rows = Some(3);
        o.clock = Arc::new(|| DEC_10);
    })
    .await;
    let pool = s.db(None).await;
    for n in 1..=5 {
        add_event(&pool, n, &format!("Talk {n}"), "2026-12-12T10:00:00Z").await;
    }
    let text = get(&s, "/").await.text();
    let grid = text.split("<table>").nth(1).unwrap_or_default();
    assert_eq!(grid.split("</table>").next().unwrap_or_default().matches("<a href=\"/post/").count(), 3, "{text}");
    assert!(s.log.lock().expect("log").iter().any(|l| l.contains("pages.rows")), "the log says the operator's limit was reached");
}

#[tokio::test]
async fn a_month_grid_shows_every_event_of_a_busy_month_past_one_batch() {
    let s = launch_grid("grid-busy", Some("UTC"), DEC_10).await;
    let pool = s.db(None).await;
    // More than two batches, all on one day, plus one on the last day: every one is on the grid, and nothing is logged as left out.
    let busy = webcraft_serve::GRID_BATCH * 2 + 7;
    for n in 1..=busy {
        add_event(&pool, n, &format!("Talk {n}"), "2026-12-12T10:00:00Z").await;
    }
    add_event(&pool, busy + 1, "Last", "2026-12-31T20:00:00Z").await;
    let text = get(&s, "/").await.text();
    for n in 1..=busy + 1 {
        assert!(text.contains(&format!("<a href=\"/post/{}\">", id(n))), "event {n} is on the grid");
    }
    assert_eq!(text.matches("<a href=\"/post/").count(), usize::try_from(busy + 1).expect("fits"), "each once");
    assert!(!s.log.lock().expect("log").iter().any(|l| l.contains("month grid")), "nothing left out");
}

#[tokio::test]
async fn a_month_grid_is_a_table_of_the_month_with_links_to_each_event() {
    let s = launch_grid("grid", Some("America/New_York"), DEC_10).await;
    let pool = s.db(None).await;
    add_event(&pool, 1, "Carols <live>", "2026-12-15T19:00:00-05:00").await;
    for n in 2..=5 {
        add_event(&pool, n, &format!("Fair {n}"), "2026-12-20T15:00:00Z").await;
    }
    // 10 pm on 30 November in New York.
    add_event(&pool, 6, "Late", "2026-12-01T03:00:00Z").await;
    add_event(&pool, 7, "New Year", "2027-01-01T17:00:00Z").await;
    let r = get(&s, "/").await;
    assert_eq!(r.status, 200, "{}", r.text());
    let text = r.text();
    assert!(text.contains("<caption>December 2026</caption>"), "{text}");
    assert!(text.contains("<a href=\"?month=2026-11\">Previous month</a> <a href=\"?month=2027-01\">Next month</a>"), "{text}");
    // English (the United States) starts its week on Sunday; 1 December 2026 is a Tuesday.
    assert!(
        text.contains("<thead><tr><th scope=\"col\"><abbr title=\"Sunday\">Sun</abbr></th><th scope=\"col\"><abbr title=\"Monday\">Mon</abbr></th>"),
        "{text}"
    );
    assert!(text.contains("<tr>\n          <td></td>\n          <td></td>\n          <td>1</td>\n"), "{text}");
    assert!(text.contains("<td aria-current=\"date\">10</td>"), "today: {text}");
    let carols = format!("<td>15<ul><li><a href=\"/post/{}\">Carols &lt;live&gt;</a></li></ul></td>", id(1));
    assert!(text.contains(&carols), "{text}");
    let fair = format!(
        "<td>20<ul><li><a href=\"/post/{}\">Fair 2</a></li><li><a href=\"/post/{}\">Fair 3</a></li><li><a href=\"/post/{}\">Fair 4</a></li><li><a href=\"/post/{}\">Fair 5</a></li></ul></td>",
        id(2),
        id(3),
        id(4),
        id(5)
    );
    assert!(text.contains(&fair), "every event on the day, each linked: {text}");
    assert!(text.contains("<td>1</td>") && !text.contains(&format!("/post/{}\"", id(6))), "Late is in November in New York: {text}");
    let november = get(&s, "/?month=2026-11").await.text();
    assert!(
        november.contains("<caption>November 2026</caption>") && november.contains(&format!("<td>30<ul><li><a href=\"/post/{}\">Late</a>", id(6))),
        "{november}"
    );
    assert!(!november.contains("aria-current"), "today isn't in November");
    let january = get(&s, "/?month=2027-01").await.text();
    assert!(january.contains(&format!("<td>1<ul><li><a href=\"/post/{}\">New Year</a>", id(7))), "{january}");
    for bad in ["?month=junk", "?month=2026-13", "?month=0000-01", "?month=2026-1", "?month=%27"] {
        let r = get(&s, &format!("/{bad}")).await;
        assert!(r.status == 200 && r.text().contains("<caption>December 2026</caption>"), "{bad}: this month");
    }
    // The link leads to the event's item page.
    let item = get(&s, &format!("/post/{}", id(1))).await;
    assert!(item.status == 200 && item.text().contains("Carols &lt;live&gt;"), "{}", item.text());
    pool.close().await;
    s.running.stop().await;
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Status, and services.

#[tokio::test]
async fn status_counts_each_data_pages_renders_and_refusals() {
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data_dir("status"));
    options.status = Some("127.0.0.1:0".parse().expect("an address"));
    let running = start(blog(), options).await.expect("starts");
    let (addr, status) = (running.addr(), running.status_addr().expect("a status address"));
    for _ in 0..3 {
        assert_eq!(request(addr, "GET", "/", &[], b"").await.status, 200);
    }
    assert_eq!(request(addr, "GET", "/inbox.html", &[], b"").await.status, 303);
    assert_eq!(request(addr, "GET", &format!("/post/{}", id(7)), &[], b"").await.status, 404);
    let body = request(status, "GET", "/.well-known/webcraft-status", &[], b"").await;
    let json: serde_json::Value = serde_json::from_slice(&body.body).expect("json");
    assert_eq!(json["pages"]["index"], serde_json::json!({"renders": 3, "refused": 0}));
    assert_eq!(json["pages"]["inbox"], serde_json::json!({"renders": 0, "refused": 1}));
    assert_eq!(json["pages"]["post"], serde_json::json!({"renders": 0, "refused": 0}));
    assert!(!json.to_string().contains(&id(7)));
    running.stop().await;
}

/// The shop with a page that lists its orders, which live in the `orders` service.
fn shop_with_a_list() -> Site {
    let mut site = from_json(SHOP).expect("the example opens");
    site.backend.collections[0].shown_to = Some(Access::Anyone);
    let mut page = site.pages[0].clone();
    page.slug = "list".into();
    page.title = "list".into();
    let template = page.body[0].children[0].clone();
    let hole = Element { tag: Tag::Hole { name: "item".into() }, text: None, children: vec![], ..template.clone() };
    let line = Element { tag: Tag::P, text: None, children: vec![hole], ..template.clone() };
    let repeat = Element {
        tag: Tag::Repeat { collection: "orders".into(), filter: None, order: None, limit: Some(10), group: None },
        text: None,
        children: vec![line],
        ..template
    };
    page.body = vec![Element { tag: Tag::Main, text: None, children: vec![repeat], ..page.body[0].clone() }];
    site.pages.push(page);
    webcraft_model::backend_ok(&site).expect("valid");
    site
}

#[tokio::test]
async fn rows_of_another_service_are_read_in_one_process_and_refused_when_run_apart() {
    let s = launch("shop", shop_with_a_list()).await;
    let pool = s.db(Some("orders")).await;
    sqlx::query("INSERT INTO \"orders\" (\"id\", \"item\", \"email\") VALUES (?1, ?2, ?3)")
        .bind(id(1))
        .bind("a kettle")
        .bind("a@b.test")
        .execute(&pool)
        .await
        .expect("a row");
    let r = get(&s, "/list.html").await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(r.text().contains("a kettle"), "{}", r.text());
    pool.close().await;
    s.running.stop().await;

    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data_dir("apart"));
    options.service = Some("web".into());
    let why = start(shop_with_a_list(), options).await.err().expect("refused").to_string();
    assert!(why.contains("\"list\"") && why.contains("shows data from service \"orders\"") && why.contains("WC-28d"), "{why}");
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Atom feeds (#203g).

/// The blog with an optional `when` (a date and time) on its posts, a public address, and a feed on its index: each post's title,
/// dated by `when`, with its body as the summary.
fn with_feed() -> Site {
    let mut site = blog();
    site.host = Some(webcraft_model::HostRef::Folder {
        id: "live".into(),
        path: "/srv/blog".into(),
        gate: false,
        live_at_top: false,
        public: Some("https://blog.example.org/".into()),
    });
    let posts = site.backend.collections.iter_mut().find(|c| c.name == "posts").expect("posts");
    posts.fields.push(webcraft_model::Field { name: "when".into(), kind: FieldKind::DateTime, required: false });
    let index = site.pages.iter_mut().find(|p| p.slug == "index").expect("a page");
    index.title = "Notes & news".into();
    index.feed = Some(webcraft_model::PageFeed {
        collection: "posts".into(),
        title: "title".into(),
        date: "when".into(),
        summary: Some("body".into()),
        audio: None,
        transcript: None,
    });
    site
}

/// What breaks RFC 4287's rules in `xml`, the ones a validator checks: the root, the elements a feed and each entry must have exactly
/// once, whole addresses for ids, RFC 3339 dates, an author for every entry, an alternate link for an entry with no content, no two
/// entries with one id, and no two links of a feed or an entry with the same `rel` and `type`. Empty when it keeps them all.
fn atom_problems(xml: &[u8]) -> Vec<String> {
    let mut problems = Vec::new();
    let options = craft_xml::Options { doctype: craft_xml::Doctype::Reject, ..craft_xml::Options::default() };
    let root = match options.parse(xml) {
        Ok(root) => root,
        Err(e) => return vec![format!("not well-formed: {e:?}")],
    };
    if root.name != "feed" || root.attr("xmlns") != Some(webcraft_export::atom::NAMESPACE) {
        problems.push(format!("the root is {} in {:?}, not feed in the Atom namespace", root.name, root.attr("xmlns")));
    }
    if root.descendants().any(|el| !el.prefix().is_empty()) {
        problems.push("an element outside the Atom namespace".into());
    }
    let once = |el: &craft_xml::El, of: &str, problems: &mut Vec<String>| {
        for name in ["id", "title", "updated"] {
            let n = el.children(name).count();
            if n != 1 {
                problems.push(format!("{of} has {n} {name} elements, not one"));
            }
        }
        if let Some(id) = el.child_text("id")
            && !(id.starts_with("https://") || id.starts_with("http://") || id.starts_with("tag:") || id.starts_with("urn:"))
        {
            problems.push(format!("{of}'s id {id:?} isn't a whole IRI"));
        }
        if let Some(updated) = el.child_text("updated")
            && chrono::DateTime::parse_from_rfc3339(&updated).is_err()
        {
            problems.push(format!("{of}'s updated {updated:?} isn't an RFC 3339 date"));
        }
        let mut links: Vec<(&str, &str)> =
            el.children("link").map(|l| (l.attr("rel").unwrap_or("alternate"), l.attr("type").unwrap_or(""))).collect();
        if el.children("link").any(|l| l.attr("href").is_none()) {
            problems.push(format!("{of} has a link with no href"));
        }
        let n = links.len();
        links.sort_unstable();
        links.dedup();
        if links.len() != n {
            problems.push(format!("{of} has two links with the same rel and type"));
        }
    };
    once(&root, "the feed", &mut problems);
    let feed_author = root.child("author").is_some_and(|a| a.child("name").is_some());
    let mut ids = std::collections::HashSet::new();
    for (n, entry) in root.children("entry").enumerate() {
        let of = format!("entry {n}");
        once(entry, &of, &mut problems);
        if !feed_author && entry.child("author").is_none() {
            problems.push(format!("{of} has no author, and nor has the feed"));
        }
        let alternate = entry.children("link").any(|l| l.attr("rel").unwrap_or("alternate") == "alternate");
        if entry.child("content").is_none() && !alternate {
            problems.push(format!("{of} has neither content nor an alternate link"));
        }
        if let Some(id) = entry.child_text("id")
            && !ids.insert(id.into_owned())
        {
            problems.push(format!("{of} has an id another entry has"));
        }
    }
    problems
}

#[test]
fn the_atom_rules_catch_what_they_are_for() {
    let good = br#"<feed xmlns="http://www.w3.org/2005/Atom"><id>https://a.example/f</id><title>T</title><updated>2026-12-01T00:00:00Z</updated><author><name>A</name></author></feed>"#;
    assert_eq!(atom_problems(good), Vec::<String>::new());
    for (bad, says) in [
        (&br#"<feed><id>https://a.example/f</id><title>T</title><updated>2026-12-01T00:00:00Z</updated><author><name>A</name></author></feed>"#[..], "namespace"),
        (br#"<feed xmlns="http://www.w3.org/2005/Atom"><title>T</title><updated>2026-12-01T00:00:00Z</updated><author><name>A</name></author></feed>"#, "0 id"),
        (br#"<feed xmlns="http://www.w3.org/2005/Atom"><id>/f</id><title>T</title><updated>2026-12-01T00:00:00Z</updated><author><name>A</name></author></feed>"#, "whole IRI"),
        (br#"<feed xmlns="http://www.w3.org/2005/Atom"><id>https://a.example/f</id><title>T</title><updated>1 Dec 2026</updated><author><name>A</name></author></feed>"#, "RFC 3339"),
        (br#"<feed xmlns="http://www.w3.org/2005/Atom"><id>https://a.example/f</id><title>T</title><updated>2026-12-01T00:00:00Z</updated><entry><id>https://a.example/1</id><title>E</title><updated>2026-12-01T00:00:00Z</updated><link href="https://a.example/1"/></entry></feed>"#, "no author"),
        (br#"<feed xmlns="http://www.w3.org/2005/Atom"><id>https://a.example/f</id><title>T</title><updated>2026-12-01T00:00:00Z</updated><author><name>A</name></author><entry><id>https://a.example/1</id><title>E</title><updated>2026-12-01T00:00:00Z</updated></entry></feed>"#, "neither content"),
        (br#"<feed xmlns="http://www.w3.org/2005/Atom"><id>https://a.example/f</id><title>T</title><updated>2026-12-01T00:00:00Z</updated><author><name>A</name></author><entry><id>https://a.example/1</id><title>E</title><updated>2026-12-01T00:00:00Z</updated><link href="https://a.example/1"/></entry><entry><id>https://a.example/1</id><title>F</title><updated>2026-12-01T00:00:00Z</updated><link href="https://a.example/1"/></entry></feed>"#, "another entry"),
    ] {
        let found = atom_problems(bad);
        assert!(found.iter().any(|p| p.contains(says)), "{says}: {found:?}");
    }
}

async fn add_dated(pool: &sqlx::SqlitePool, n: u32, title: &str, body: &str, when: Option<&str>) {
    sqlx::query("INSERT INTO \"posts\" (\"id\", \"title\", \"body\", \"path\", \"when\") VALUES (?1, ?2, ?3, '/', ?4)")
        .bind(id(n))
        .bind(title)
        .bind(body)
        .bind(when)
        .execute(pool)
        .await
        .expect("a row");
}

#[tokio::test]
async fn a_page_with_a_feed_links_to_it_and_the_feed_keeps_the_atom_rules() {
    let s = launch("feed", with_feed()).await;
    let pool = s.db(None).await;
    add_dated(&pool, 1, "Older", "The first <b>one</b>", Some("2026-11-30T12:00:00-05:00")).await;
    add_dated(&pool, 2, "Newer & better", "", Some("2026-12-20T09:30:00Z")).await;
    add_dated(&pool, 3, "Undated", "No date, no entry", None).await;
    let page = get(&s, "/").await;
    assert_eq!(page.status, 200, "{}", page.text());
    assert!(
        page.text().contains(r#"<link rel="alternate" type="application/atom+xml" title="Notes &amp; news" href="/index.atom">"#),
        "{}",
        page.text()
    );
    let r = get(&s, "/index.atom").await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.header("content-type"), Some("application/atom+xml; charset=utf-8"));
    assert_eq!(atom_problems(&r.body), Vec::<String>::new(), "{}", r.text());
    let root = craft_xml::Options::default().parse(&r.body).expect("well-formed");
    assert_eq!(root.child_text("id").as_deref(), Some("https://blog.example.org/index.atom"));
    assert_eq!(root.child_text("title").as_deref(), Some("Notes & news"));
    assert_eq!(root.child("author").and_then(|a| a.child_text("name")).as_deref(), Some(blog().name.as_str()));
    assert_eq!(root.child_text("updated").as_deref(), Some("2026-12-20T09:30:00Z"), "the newest entry's date");
    let self_link = root.children("link").find(|l| l.attr("rel") == Some("self")).and_then(|l| l.attr("href"));
    assert_eq!(self_link, Some("https://blog.example.org/index.atom"));
    let entries: Vec<_> = root.children("entry").collect();
    let titles: Vec<String> = entries.iter().filter_map(|e| e.child_text("title").map(|t| t.into_owned())).collect();
    assert_eq!(titles, ["Newer & better", "Older"], "newest first; a row with no date isn't an entry");
    assert_eq!(entries[0].child_text("id").as_deref(), Some(format!("https://blog.example.org/post/{}", id(2)).as_str()));
    assert_eq!(entries[1].child_text("updated").as_deref(), Some("2026-11-30T12:00:00-05:00"), "kept with its own offset");
    assert_eq!(entries[1].child_text("summary").as_deref(), Some("The first <b>one</b>"), "text, never markup");
    let head = request(s.addr, "HEAD", "/index.atom", &[], b"").await;
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty());
    assert_eq!(head.header("content-length").and_then(|n| n.parse::<usize>().ok()), Some(r.body.len()));
    // Only a page with a feed has one, and only at its own address.
    for no in ["/thanks.atom", "/post.atom", "/index.atom/", "/nothing.atom", "/inbox.atom"] {
        assert_eq!(get(&s, no).await.status, 404, "{no}");
    }
    pool.close().await;
    s.running.stop().await;
}

#[tokio::test]
async fn a_feed_with_no_rows_is_still_a_feed_and_a_date_is_the_start_of_its_day_in_the_site_zone() {
    let mut site = with_feed();
    site.time_zone = Some("America/New_York".into());
    let posts = site.backend.collections.iter_mut().find(|c| c.name == "posts").expect("posts");
    posts.fields.retain(|f| f.name != "when");
    posts.fields.push(webcraft_model::Field { name: "when".into(), kind: FieldKind::Date, required: false });
    let s = launch("feed-dates", site).await;
    let empty = get(&s, "/index.atom").await;
    assert_eq!(empty.status, 200, "{}", empty.text());
    assert_eq!(atom_problems(&empty.body), Vec::<String>::new(), "{}", empty.text());
    let pool = s.db(None).await;
    add_dated(&pool, 1, "Winter", "", Some("2026-12-21")).await;
    let r = get(&s, "/index.atom").await;
    assert_eq!(atom_problems(&r.body), Vec::<String>::new(), "{}", r.text());
    let root = craft_xml::Options::default().parse(&r.body).expect("well-formed");
    let entry = root.child("entry").expect("an entry");
    assert_eq!(entry.child_text("updated").as_deref(), Some("2026-12-21T00:00:00-05:00"));
    pool.close().await;
    s.running.stop().await;
}

#[tokio::test]
async fn without_a_public_address_there_is_no_feed_and_no_link_to_one() {
    let mut site = with_feed();
    site.host = None;
    let s = launch("feed-nowhere", site).await;
    assert_eq!(get(&s, "/index.atom").await.status, 404);
    let page = get(&s, "/").await;
    assert_eq!(page.status, 200);
    assert!(!page.text().contains("application/atom+xml"), "{}", page.text());
    s.running.stop().await;
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Podcasts (#203h).

/// [`with_feed`] as a podcast: each post names its audio and its transcript, files of the site's `media/` folder.
fn with_podcast() -> Site {
    let mut site = with_feed();
    let posts = site.backend.collections.iter_mut().find(|c| c.name == "posts").expect("posts");
    posts.fields.push(webcraft_model::Field { name: "audio".into(), kind: FieldKind::Text { max: 200 }, required: false });
    posts.fields.push(webcraft_model::Field { name: "transcript".into(), kind: FieldKind::Text { max: 200 }, required: false });
    let index = site.pages.iter_mut().find(|p| p.slug == "index").expect("a page");
    if let Some(feed) = &mut index.feed {
        feed.audio = Some("audio".into());
        feed.transcript = Some("transcript".into());
    }
    site
}

/// The audio of the one episode whose file is there.
const EPISODE: &[u8] = b"ID3 not really an mp3, but the server never looks inside";

/// A site folder with one episode's audio and transcript, an audio file no row names, and a text file.
fn podcast_folder(name: &str) -> PathBuf {
    let folder = data_dir(&format!("{name}-site"));
    std::fs::create_dir_all(folder.join("media")).expect("a folder");
    std::fs::write(folder.join("media/one.mp3"), EPISODE).expect("the audio");
    std::fs::write(folder.join("media/one.vtt"), b"WEBVTT\n").expect("the transcript");
    std::fs::write(folder.join("media/unpublished.mp3"), b"not yet").expect("another audio file");
    std::fs::write(folder.join("media/notes.txt"), b"notes").expect("a text file");
    folder
}

async fn add_episode(pool: &sqlx::SqlitePool, n: u32, title: &str, when: &str, audio: Option<&str>, transcript: Option<&str>) {
    sqlx::query(
        "INSERT INTO \"posts\" (\"id\", \"title\", \"body\", \"path\", \"when\", \"audio\", \"transcript\") VALUES (?1, ?2, 'Show notes', '/', ?3, ?4, ?5)",
    )
    .bind(id(n))
    .bind(title)
    .bind(when)
    .bind(audio)
    .bind(transcript)
    .execute(pool)
    .await
    .expect("a row");
}

/// What breaks RSS 2.0's rules, and the podcast conventions apps rely on, in `xml`: the root and its version; one channel with one
/// title, link and description; RFC 822 dates; an item with a title or a description; at most one enclosure an item, with a whole
/// address, a length in bytes and a type; unique guids; the feed's own `atom:link rel="self"`; a transcript with an address and a type.
/// Empty when it keeps them all.
fn rss_problems(xml: &[u8]) -> Vec<String> {
    let mut problems = Vec::new();
    let options = craft_xml::Options { doctype: craft_xml::Doctype::Reject, ..craft_xml::Options::default() };
    let root = match options.parse(xml) {
        Ok(root) => root,
        Err(e) => return vec![format!("not well-formed: {e:?}")],
    };
    if root.name != "rss" || root.attr("version") != Some("2.0") {
        problems.push(format!("the root is {} version {:?}, not rss 2.0", root.name, root.attr("version")));
    }
    let channels: Vec<_> = root.children("channel").collect();
    let [channel] = channels.as_slice() else { return [problems, vec![format!("{} channels, not one", channels.len())]].concat() };
    for name in ["title", "link", "description"] {
        let n = channel.children(name).count();
        if n != 1 {
            problems.push(format!("the channel has {n} {name} elements, not one"));
        }
    }
    let whole = |url: &str| url.starts_with("https://") || url.starts_with("http://");
    let date = |el: &craft_xml::El, name: &str, of: &str, problems: &mut Vec<String>| {
        if let Some(d) = el.child_text(name)
            && chrono::DateTime::parse_from_rfc2822(&d).is_err()
        {
            problems.push(format!("{of}'s {name} {d:?} isn't an RFC 822 date"));
        }
    };
    date(channel, "lastBuildDate", "the channel", &mut problems);
    let own = channel.elements().filter(|el| el.prefix() == "atom" && el.local() == "link").find(|l| l.attr("rel") == Some("self"));
    if !own.and_then(|l| l.attr("href")).is_some_and(whole) {
        problems.push("the channel has no atom:link rel=\"self\" with a whole address".into());
    }
    let mut guids = std::collections::HashSet::new();
    for (n, item) in channel.children("item").enumerate() {
        let of = format!("item {n}");
        if item.child("title").is_none() && item.child("description").is_none() {
            problems.push(format!("{of} has neither a title nor a description"));
        }
        date(item, "pubDate", &of, &mut problems);
        if let Some(guid) = item.child_text("guid")
            && !guids.insert(guid.into_owned())
        {
            problems.push(format!("{of} has a guid another item has"));
        }
        let enclosures: Vec<_> = item.children("enclosure").collect();
        if enclosures.len() > 1 {
            problems.push(format!("{of} has {} enclosures; podcast apps play one", enclosures.len()));
        }
        for e in enclosures {
            if !e.attr("url").is_some_and(whole) {
                problems.push(format!("{of}'s enclosure has no whole url"));
            }
            if e.attr("length").and_then(|l| l.parse::<u64>().ok()).is_none() {
                problems.push(format!("{of}'s enclosure has no length in bytes"));
            }
            if e.attr("type").is_none_or(str::is_empty) {
                problems.push(format!("{of}'s enclosure has no type"));
            }
        }
        for t in item.elements().filter(|el| el.prefix() == "podcast" && el.local() == "transcript") {
            if !t.attr("url").is_some_and(whole) || t.attr("type").is_none() {
                problems.push(format!("{of}'s transcript has no whole url or no type"));
            }
        }
    }
    problems
}

#[test]
fn the_rss_rules_catch_what_they_are_for() {
    const HEAD: &str = r#"<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom"><channel><title>T</title><link>https://a.example/</link><description>D</description><atom:link href="https://a.example/f.rss" rel="self" type="application/rss+xml"/>"#;
    let good = format!(
        "{HEAD}<item><title>E</title><guid>https://a.example/1</guid><pubDate>Mon, 21 Dec 2026 09:30:00 +0000</pubDate><enclosure url=\"https://a.example/media/1.mp3\" length=\"10\" type=\"audio/mpeg\"/></item></channel></rss>"
    );
    assert_eq!(rss_problems(good.as_bytes()), Vec::<String>::new());
    for (bad, says) in [
        (good.replace("version=\"2.0\"", "version=\"0.91\""), "not rss 2.0"),
        (good.replace("<description>D</description>", ""), "0 description"),
        (good.replace("Mon, 21 Dec 2026 09:30:00 +0000", "2026-12-21T09:30:00Z"), "RFC 822"),
        (good.replace("rel=\"self\"", "rel=\"alternate\""), "rel=\"self\""),
        (good.replace("length=\"10\"", ""), "length in bytes"),
        (good.replace("https://a.example/media/1.mp3", "/media/1.mp3"), "whole url"),
        (good.replace("<title>E</title>", ""), "neither a title"),
        (good.replace("</item>", "</item><item><title>F</title><guid>https://a.example/1</guid></item>"), "another item"),
        (
            good.replace("</enclosure>", "").replace(
                "type=\"audio/mpeg\"/>",
                "type=\"audio/mpeg\"/><enclosure url=\"https://a.example/2.mp3\" length=\"1\" type=\"audio/mpeg\"/>",
            ),
            "enclosures",
        ),
    ] {
        let found = rss_problems(bad.as_bytes());
        assert!(found.iter().any(|p| p.contains(says)), "{says}: {found:?}");
    }
}

#[tokio::test]
async fn a_podcast_is_rss_with_one_enclosure_an_episode_and_only_the_files_its_rows_name_are_served() {
    let folder = podcast_folder("podcast");
    let s = launch_with("podcast", with_podcast(), |o| o.assets = Some(folder.clone())).await;
    let pool = s.db(None).await;
    add_episode(&pool, 1, "Pilot & more", "2026-12-01T10:00:00Z", Some("media/one.mp3"), Some("/media/one.vtt")).await;
    // Newer, but its audio isn't there, or isn't audio, or isn't in media/: none of these is an episode.
    add_episode(&pool, 2, "Gone", "2026-12-10T10:00:00Z", Some("media/two.mp3"), None).await;
    add_episode(&pool, 3, "Notes", "2026-12-11T10:00:00Z", Some("media/notes.txt"), None).await;
    add_episode(&pool, 4, "Climbing", "2026-12-12T10:00:00Z", Some("../site.db"), None).await;
    let page = get(&s, "/").await;
    assert_eq!(page.status, 200, "{}", page.text());
    assert!(
        page.text().contains(r#"<link rel="alternate" type="application/rss+xml" title="Notes &amp; news" href="/index.rss">"#),
        "{}",
        page.text()
    );
    assert_eq!(get(&s, "/index.atom").await.status, 404, "a podcast's feed is at one address");
    let r = get(&s, "/index.rss").await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.header("content-type"), Some("application/rss+xml; charset=utf-8"));
    assert_eq!(rss_problems(&r.body), Vec::<String>::new(), "{}", r.text());
    let root = craft_xml::Options::default().parse(&r.body).expect("well-formed");
    let channel = root.child("channel").expect("a channel");
    assert_eq!(channel.child_text("title").as_deref(), Some("Notes & news"));
    assert_eq!(channel.child_text("link").as_deref(), Some("https://blog.example.org/"));
    assert_eq!(channel.child_text("language").as_deref(), Some(blog().lang.as_str()));
    let items: Vec<_> = channel.children("item").collect();
    assert_eq!(items.len(), 1, "only the episode with audio to play: {}", r.text());
    let item = items[0];
    assert_eq!(item.child_text("title").as_deref(), Some("Pilot & more"));
    assert_eq!(item.child_text("guid").as_deref(), Some(format!("https://blog.example.org/post/{}", id(1)).as_str()));
    assert_eq!(item.child_text("pubDate").as_deref(), Some("Tue, 1 Dec 2026 10:00:00 +0000"));
    assert_eq!(item.child_text("description").as_deref(), Some("Show notes"));
    let enclosure = item.child("enclosure").expect("an enclosure");
    assert_eq!(enclosure.attr("url"), Some("https://blog.example.org/media/one.mp3"));
    assert_eq!(enclosure.attr("length"), Some(EPISODE.len().to_string().as_str()));
    assert_eq!(enclosure.attr("type"), Some("audio/mpeg"));
    let transcript = item.elements().find(|el| el.local() == "transcript").expect("a transcript");
    assert_eq!(transcript.attr("url"), Some("https://blog.example.org/media/one.vtt"));
    assert_eq!(transcript.attr("type"), Some("text/vtt"));
    assert!(s.log().contains("3 episode(s) left out"), "{}", s.log());
    // The files a row names are served; nothing else of the folder is.
    let audio = get(&s, "/media/one.mp3").await;
    assert_eq!(audio.status, 200);
    assert_eq!(audio.header("content-type"), Some("audio/mpeg"));
    assert_eq!(audio.body, EPISODE);
    let part = request(s.addr, "GET", "/media/one.mp3", &[("range", "bytes=0-2")], b"").await;
    assert_eq!(part.status, 206);
    assert_eq!(part.body, &EPISODE[..3]);
    assert_eq!(get(&s, "/media/one.vtt").await.status, 200);
    for no in ["/media/unpublished.mp3", "/media/notes.txt", "/media/two.mp3", "/media/", "/media/../site.db"] {
        assert_eq!(get(&s, no).await.status, 404, "{no}");
    }
    // A row taken away takes its file with it.
    sqlx::query("DELETE FROM \"posts\" WHERE \"id\" = ?1").bind(id(1)).execute(&pool).await.expect("deleted");
    assert_eq!(get(&s, "/media/one.mp3").await.status, 404);
    pool.close().await;
    s.running.stop().await;
}
