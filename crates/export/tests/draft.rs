//! The review draft (`docs/design.md` §14.4, WC-16b): a site with review marks written as plain pages with
//! `data-review` attributes and the feedback layer, with and without addresses; what it refuses; and the real
//! check, which serves the draft over HTTP and records what the layer sends (ignored unless
//! `WEBCRAFT_BUILD_TARGETS=1`, see its comment). The golden folders are `tests/golden/review/<variant>`; bless
//! them with `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test draft` and read the diff before committing.

use std::collections::BTreeMap;
use std::path::PathBuf;

use webcraft_export::{ExportError, LAYER_CSS, LAYER_JS, OutFile, ReviewOptions, export, review, write_review_to};
use webcraft_model::{Element, ReviewMark, Site, Tag};

mod common;
use common::slice::slice_site;

fn ask(id: &str, question: &str) -> Element {
    let mut el = Element::new(Tag::Div, "Question");
    el.review = Some(ReviewMark::Ask { id: id.into(), question: question.into() });
    el
}

/// The slice site with a mark of each kind on its first page and two questions, and a blank on the second page.
pub fn marked_site() -> Site {
    let mut site = slice_site();
    let home = &mut site.pages[0].body;
    home[0].review = Some(ReviewMark::Note { label: "Comment on the header".into() });
    let main = &mut home[1];
    main.children[0].review = Some(ReviewMark::Fill { id: "headline".into(), label: "Your headline".into() });
    assert!(matches!(main.children[2].tag, Tag::Img { .. }), "the slice site's third child is the hero image");
    main.children[2].review = Some(ReviewMark::Slot { id: "hero".into(), label: "A better picture".into(), ratio: Some((16, 9)) });
    let mut spot = Element::new(Tag::Div, "Photo spot");
    spot.review = Some(ReviewMark::Slot { id: "shop-front".into(), label: "The shop front".into(), ratio: None });
    main.children.push(spot);
    let cards = main.children.iter_mut().find(|c| c.name == "Cards").expect("the cards");
    cards.children.push(ask("closing-time", "What time do you close?\nAnd on Sundays?"));
    home.push(ask("opening-time", "What is your opening time?"));
    site.pages[1].body[1].children[0].review = Some(ReviewMark::Fill { id: "about-title".into(), label: "The page's title".into() });
    site
}

fn hosted() -> ReviewOptions {
    ReviewOptions { gate: Some("open sesame".into()), notes: Some("/_n3xu5/notes".into()), uploads: Some("/_n3xu5/uploads".into()) }
}

fn page<'a>(files: &'a [OutFile], path: &str) -> &'a str {
    &files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("no file {path}")).contents
}

fn golden_dir(variant: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/review").join(variant)
}

/// The files of a draft that are the site's own: the layer's two files are the assets, and are checked as that.
fn site_files(files: &[OutFile]) -> Vec<&OutFile> {
    files.iter().filter(|f| !f.path.starts_with("review/")).collect()
}

fn matches_golden(variant: &str, options: &ReviewOptions) {
    let files = review(&marked_site(), options).expect("a marked site exports as a draft");
    let dir = golden_dir(variant);
    if std::env::var_os("WEBCRAFT_BLESS").is_some() {
        let _ = std::fs::remove_dir_all(&dir);
        for f in site_files(&files) {
            std::fs::create_dir_all(&dir).expect("makes the golden folder");
            std::fs::write(dir.join(&f.path), &f.contents).expect("writes the golden file");
        }
        return;
    }
    for f in site_files(&files) {
        let want = std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("{variant}/{}: {e}", f.path));
        assert_eq!(f.contents, want, "{variant}/{} differs from its golden file", f.path);
    }
    let on_disk = common::files_under(&dir);
    assert_eq!(on_disk, site_files(&files).iter().map(|f| f.path.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>());
}

#[test]
fn a_draft_with_no_addresses_matches_its_golden_files() {
    matches_golden("saved", &ReviewOptions::default());
}

#[test]
fn a_draft_with_addresses_and_a_shared_word_matches_its_golden_files() {
    matches_golden("hosted", &hosted());
}

#[test]
fn a_draft_is_pages_then_the_stylesheet_then_the_layer_written_as_it_is() {
    let files = review(&marked_site(), &hosted()).expect("exports");
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["index.html", "about.html", "style.css", "review/review.css", "review/review.js"]);
    assert_eq!(page(&files, "review/review.css"), LAYER_CSS);
    assert_eq!(page(&files, "review/review.js"), LAYER_JS);
    assert!(LAYER_CSS.contains(".wcr-dock") && LAYER_JS.contains("webcraft-review-notes"));
    for path in ["index.html", "about.html"] {
        let html = page(&files, path);
        assert!(
            html.contains("<link rel=\"stylesheet\" href=\"review/review.css\">\n<script defer src=\"review/review.js\"></script>\n</head>"),
            "{path}"
        );
    }
}

#[test]
fn the_body_says_which_site_and_page_and_where_notes_go() {
    let files = review(&marked_site(), &hosted()).expect("exports");
    assert!(
        page(&files, "index.html").contains(
            "<body data-review-site=\"slice\" data-review-page=\"index\" data-review-notes=\"/_n3xu5/notes\" data-review-uploads=\"/_n3xu5/uploads\" data-review-gate=\"open sesame\">\n"
        ),
        "{}",
        page(&files, "index.html")
    );
    assert!(page(&files, "about.html").contains("<body data-review-site=\"slice\" data-review-page=\"about\" "));
    let bare = review(&marked_site(), &ReviewOptions::default()).expect("exports");
    assert!(page(&bare, "index.html").contains("<body data-review-site=\"slice\" data-review-page=\"index\">\n"));
    for word in ["data-review-notes", "data-review-uploads", "data-review-gate"] {
        assert!(!page(&bare, "index.html").contains(word), "{word} without an address");
    }
}

#[test]
fn every_mark_is_written_as_data_attributes_and_nothing_else() {
    let files = review(&marked_site(), &ReviewOptions::default()).expect("exports");
    let home = page(&files, "index.html");
    assert!(home.contains("<header class=\"site-header\" data-review-note=\"Comment on the header\">"), "{home}");
    assert!(home.contains("<h1 class=\"title\" data-review=\"fill\" data-review-id=\"headline\" data-review-label=\"Your headline\">"), "{home}");
    assert!(
        home.contains("<img src=\"hero.png\" alt=\"A page being drawn on a canvas\" data-review=\"slot\" data-review-id=\"hero\" data-review-label=\"A better picture\" data-review-ratio=\"16/9\">"),
        "{home}"
    );
    assert!(home.contains("<div data-review=\"slot\" data-review-id=\"shop-front\" data-review-label=\"The shop front\"></div>"), "{home}");
    // The questions stay, where their marks are, holding their words and nothing else.
    assert!(home.contains("<div data-review=\"ask\" data-review-id=\"closing-time\">What time do you close?\nAnd on Sundays?</div>"), "{home}");
    assert!(home.contains("And on Sundays?</div>\n  </section>\n  <div data-review=\"slot\""), "{home}");
    assert!(home.contains("<div data-review=\"ask\" data-review-id=\"opening-time\">What is your opening time?</div>\n</body>"), "{home}");
    // The designer's classes and rules are the live site's: a mark adds no class and no rule.
    let live = export(&marked_site()).expect("exports");
    assert_eq!(page(&files, "style.css"), page(&live, "style.css"));
    let classes =
        |html: &str| -> Vec<String> { html.split("class=\"").skip(1).filter_map(|rest| rest.split('"').next()).map(str::to_owned).collect() };
    assert_eq!(classes(home), classes(page(&live, "index.html")));
}

#[test]
fn a_draft_is_the_live_site_with_the_marks_added() {
    let (site, plain) = (marked_site(), export(&marked_site()).expect("exports"));
    let files = review(&site, &ReviewOptions::default()).expect("exports");
    // Take out what a draft adds (the layer's link and script, the body's attributes, the data attributes and the
    // two questions) and the page is the live one's.
    let strip = |html: &str| -> String {
        let mut out = html.replace("<link rel=\"stylesheet\" href=\"review/review.css\">\n<script defer src=\"review/review.js\"></script>\n", "");
        out = out
            .replace(" data-review-site=\"slice\" data-review-page=\"index\"", "")
            .replace(" data-review-site=\"slice\" data-review-page=\"about\"", "");
        let mut kept = String::new();
        let mut in_question = false;
        for line in out.lines() {
            if line.contains("data-review=\"ask\"") {
                in_question = !line.contains("</div>");
                continue;
            }
            if in_question {
                in_question = !line.contains("</div>");
                continue;
            }
            let mut line = line.to_owned();
            while let Some(at) = line.find(" data-review") {
                let rest = &line[at + 1..];
                let end = rest.find("=\"").and_then(|e| rest[e + 2..].find('"').map(|q| e + 2 + q + 1)).expect("an attribute");
                line.replace_range(at..at + 1 + end, "");
            }
            kept.push_str(&line);
            kept.push('\n');
        }
        kept
    };
    for path in ["index.html", "about.html"] {
        assert_eq!(strip(page(&files, path)), page(&plain, path), "{path}");
    }
    assert_eq!(page(&files, "style.css"), page(&plain, "style.css"));
}

#[test]
fn a_draft_of_a_site_with_no_marks_is_the_site_and_the_layer() {
    let files = review(&slice_site(), &ReviewOptions::default()).expect("exports");
    let plain = export(&slice_site()).expect("exports");
    assert!(!page(&files, "index.html").contains("data-review=\""));
    assert_eq!(page(&files, "style.css"), page(&plain, "style.css"));
}

#[test]
fn a_question_with_things_inside_it_is_written_as_its_words_alone() {
    let mut site = marked_site();
    let first = &mut site.pages[0].body.last_mut().expect("the question");
    first.children.push(Element::new(Tag::Heading(1), "Never shown").with_text("Not in the draft"));
    first.text = Some("Not this either".into());
    let files = review(&site, &ReviewOptions::default()).expect("exports");
    let home = page(&files, "index.html");
    assert!(!home.contains("Not in the draft") && !home.contains("Not this either"), "{home}");
    assert!(home.contains(">What is your opening time?</div>"));
}

#[test]
fn a_question_is_the_element_it_was_drawn_as_when_that_holds_words() {
    let mut site = marked_site();
    for (tag, written) in [(Tag::P, "p"), (Tag::Heading(3), "h3"), (Tag::Section, "section"), (Tag::Blockquote, "blockquote"), (Tag::Div, "div")] {
        let last = site.pages[0].body.last_mut().expect("the question");
        last.tag = tag;
        let files = review(&site, &ReviewOptions::default()).expect("exports");
        let want = format!("<{written} data-review=\"ask\" data-review-id=\"opening-time\">What is your opening time?</{written}>");
        assert!(page(&files, "index.html").contains(&want), "{written}");
    }
    let last = site.pages[0].body.last_mut().expect("the question");
    last.tag = Tag::Img { src: "x.png".into(), alt: webcraft_model::Alt::Decorative };
    let files = review(&site, &ReviewOptions::default()).expect("exports");
    assert!(page(&files, "index.html").contains("<div data-review=\"ask\" data-review-id=\"opening-time\">What is your opening time?</div>"));
}

#[test]
fn marks_text_goes_through_the_writers_escaping() {
    let mut site = marked_site();
    let nasty = "Say \"hi\" <b>& 'bye' {{ x }}";
    site.pages[0].body[0].review = Some(ReviewMark::Note { label: nasty.into() });
    site.pages[0].body[1].children[0].review = Some(ReviewMark::Fill { id: "headline".into(), label: nasty.into() });
    site.pages[0].body.last_mut().expect("the question").review = Some(ReviewMark::Ask { id: "opening-time".into(), question: nasty.into() });
    let files = review(&site, &ReviewOptions::default()).expect("exports");
    let home = page(&files, "index.html");
    let escaped = "Say &quot;hi&quot; &lt;b&gt;&amp; 'bye' {{ x }}";
    assert!(home.contains(&format!("data-review-note=\"{escaped}\"")), "{home}");
    assert!(home.contains(&format!("data-review-label=\"{escaped}\"")), "{home}");
    assert!(home.contains(&format!(">{escaped}</div>")), "{home}");
    assert!(!home.contains("<b>"), "{home}");
}

fn refused(options: ReviewOptions) -> String {
    match review(&marked_site(), &options) {
        Err(ExportError::Review(why)) => why,
        other => panic!("{options:?} should be refused, got {:?}", other.map(|f| f.len())),
    }
}

#[test]
fn an_address_a_draft_may_not_send_to_is_refused_with_a_sentence() {
    for bad in [
        "http://example.com/notes",
        "ftp://example.com/notes",
        "javascript:alert(1)",
        "data:text/plain,hi",
        "//example.com/notes",
        "notes",
        "./notes",
        "",
        "https://",
        "https:///notes",
        "http://localhost.example.com/n",
        "http://127.0.0.1.example.com/n",
        "http://localhost:abc/n",
        "http://localhost:/n",
        "https://example.com/a b",
        "https://example.com/\"onload=x",
        "/path with space",
        "/\\example.com",
        "/n\u{0}",
        &format!("https://example.com/{}", "a".repeat(2000)),
    ] {
        let why = refused(ReviewOptions { notes: Some(bad.into()), ..ReviewOptions::default() });
        assert!(why.starts_with("the notes address"), "{why}");
        assert!(why.contains("https address") && why.contains("localhost or 127.0.0.1"), "a sentence that says what is allowed: {why}");
        let why = refused(ReviewOptions { notes: Some("/n".into()), uploads: Some(bad.into()), ..ReviewOptions::default() });
        assert!(why.starts_with("the uploads address"), "{why}");
    }
}

#[test]
fn the_addresses_a_draft_may_send_to_are_accepted() {
    for good in [
        "https://notes.example.com/n",
        "HTTPS://notes.example.com",
        "https://notes.example.com:8443/a?b=c#d",
        "http://localhost/n",
        "http://localhost:8787/n",
        "http://127.0.0.1:3000/notes?x=1",
        "/_n3xu5/notes",
        "/",
    ] {
        let options = ReviewOptions { notes: Some(good.into()), uploads: Some(good.into()), ..ReviewOptions::default() };
        let files = review(&marked_site(), &options).unwrap_or_else(|e| panic!("{good}: {e}"));
        assert!(page(&files, "index.html").contains(&format!("data-review-notes=\"{good}\"")), "{good}");
    }
}

#[test]
fn uploads_without_notes_is_refused() {
    let why = refused(ReviewOptions { uploads: Some("/u".into()), ..ReviewOptions::default() });
    assert!(why.contains("needs a notes address"), "{why}");
}

#[test]
fn a_shared_word_that_cannot_be_typed_or_sent_is_refused() {
    for bad in ["", " leading", "trailing ", "tab\there", "caf\u{e9}", "new\nline", &"x".repeat(65)] {
        let why = refused(ReviewOptions { gate: Some(bad.into()), ..ReviewOptions::default() });
        assert!(why.starts_with("the shared word must be 1 to 64"), "{bad:?}: {why}");
    }
    for good in ["a", "open sesame", "Sok!ka-2012 ~", &"x".repeat(64)] {
        let options = ReviewOptions { gate: Some(good.into()), ..ReviewOptions::default() };
        assert!(review(&marked_site(), &options).is_ok(), "{good}");
    }
}

#[test]
fn a_site_that_cannot_export_cannot_be_a_draft_either() {
    let mut site = marked_site();
    site.pages[1].slug = "../etc".into();
    assert!(matches!(review(&site, &ReviewOptions::default()), Err(ExportError::BadSlug(_))));
}

#[test]
fn a_draft_is_written_to_a_folder_with_its_layer_folder() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("draft-write-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let files = write_review_to(&marked_site(), &dir, &hosted()).expect("writes");
    assert_eq!(files.len(), 5);
    assert_eq!(std::fs::read_to_string(dir.join("review/review.js")).expect("the script"), LAYER_JS);
    assert_eq!(std::fs::read_to_string(dir.join("review/review.css")).expect("the stylesheet"), LAYER_CSS);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_notes_of_a_site_are_named_by_a_slug_of_its_name() {
    let name = |n: &str| {
        let mut site = marked_site();
        site.name = n.into();
        let files = review(&site, &ReviewOptions::default()).expect("exports");
        let html = page(&files, "index.html");
        html.split("data-review-site=\"").nth(1).and_then(|r| r.split('"').next()).map(str::to_owned).unwrap_or_default()
    };
    assert_eq!(name("Slice"), "slice");
    assert_eq!(name("  The  Corner Bakery & Café! "), "the-corner-bakery-caf");
    assert_eq!(name("日本語"), "site");
    assert_eq!(name(""), "site");
    assert_eq!(name(&"ab ".repeat(40)), "ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-a");
}

#[test]
fn the_layer_keeps_to_its_rules() {
    // Its classes are its own, it reaches nowhere but the two addresses, and it is plain script.
    for class in LAYER_JS.split("class: \"").skip(1).filter_map(|r| r.split('"').next()) {
        assert!(class.split(' ').all(|c| c.starts_with("wcr-")), "class {class:?} is not prefixed");
    }
    for word in ["eval(", "new Function", "document.write", "innerHTML", "insertAdjacentHTML", "importScripts", "import(", "WebSocket", "sendBeacon"]
    {
        assert!(!LAYER_JS.contains(word), "the layer uses {word}");
    }
    assert!(!LAYER_JS.contains("http://") && !LAYER_JS.contains("https://"), "the layer names no address of its own");
    assert!(!LAYER_CSS.contains("@import") && !LAYER_CSS.contains("url("), "the stylesheet loads nothing");
    for property in ["prefers-reduced-motion", "prefers-color-scheme", "forced-colors"] {
        assert!(LAYER_CSS.contains(property), "{property}");
    }
}

#[test]
fn two_sections_asking_for_comments_under_one_name_are_a_problem() {
    use webcraft_export::{Problem, check};
    let mut site = marked_site();
    assert_eq!(check(&site).into_iter().filter(|p| matches!(p, Problem::NoteLabelRepeated { .. })).count(), 0);
    let footer = &mut site.pages[0].body[2];
    footer.review = Some(ReviewMark::Note { label: "Comment on the header".into() });
    let found: Vec<Problem> = check(&site).into_iter().filter(|p| matches!(p, Problem::NoteLabelRepeated { .. })).collect();
    assert_eq!(found, vec![Problem::NoteLabelRepeated { page: "index".into(), path: vec![2], label: "Comment on the header".into() }]);
    assert_eq!(
        found[0].to_string(),
        "page \"index\": two sections on this page ask for comments with the same name; clients' answers would be mixed up"
    );
    // The same name on another page is another page's comment; a different name is fine.
    let mut site = marked_site();
    site.pages[1].body[0].review = Some(ReviewMark::Note { label: "Comment on the header".into() });
    assert!(!check(&site).iter().any(|p| matches!(p, Problem::NoteLabelRepeated { .. })));
    let mut site = marked_site();
    site.pages[0].body[2].review = Some(ReviewMark::Note { label: "Comment on the footer".into() });
    assert!(!check(&site).iter().any(|p| matches!(p, Problem::NoteLabelRepeated { .. })));
}

// ---- the real check ----------------------------------------------------------------------------------------------

mod served {
    //! A test-only HTTP server on `std::net`: it serves a draft, and records the `PUT` of an upload and the `POST` of
    //! the notes the layer sends. Nothing here is shipped.
    use std::collections::BTreeMap;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    /// What the layer sent.
    #[derive(Default, Debug)]
    pub struct Seen {
        /// Each `POST` to the notes address: its gate header and its body.
        pub notes: Vec<(Option<String>, String)>,
        /// Each `PUT` to the uploads address: the name and note it asked, its gate header, its content type and its body.
        pub uploads: Vec<Upload>,
    }

    /// One recorded upload: its name, its note, its gate header, its content type and its body.
    pub type Upload = (String, String, Option<String>, Option<String>, Vec<u8>);

    pub struct Draft {
        /// The path prefix the draft is served under (`/` or `/saved/`) and its files by path.
        pub prefix: &'static str,
        pub files: BTreeMap<String, (String, Vec<u8>)>,
    }

    pub fn content_type(path: &str) -> &'static str {
        match path.rsplit('.').next().unwrap_or("") {
            "html" => "text/html; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "js" => "text/javascript; charset=utf-8",
            _ => "application/octet-stream",
        }
    }

    pub struct Server {
        pub url: String,
        pub seen: Arc<Mutex<Seen>>,
    }

    /// Starts serving `drafts` on a free port of this machine. `gate` is the shared word the notes and uploads
    /// addresses want in `X-Review-Key`.
    pub fn start(drafts: Vec<Draft>, gate: Option<String>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").expect("binds a free port");
        let port = listener.local_addr().expect("an address").port();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let drafts = Arc::new(drafts);
        let (accept_seen, accept_drafts) = (Arc::clone(&seen), Arc::clone(&drafts));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (seen, drafts, gate) = (Arc::clone(&accept_seen), Arc::clone(&accept_drafts), gate.clone());
                std::thread::spawn(move || {
                    let _ = handle(stream, &drafts, &seen, gate.as_deref());
                });
            }
        });
        Server { url: format!("http://127.0.0.1:{port}"), seen }
    }

    struct Request {
        method: String,
        target: String,
        headers: BTreeMap<String, String>,
        body: Vec<u8>,
    }

    fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<Request>> {
        let mut data = Vec::new();
        let mut chunk = [0u8; 8192];
        let end = loop {
            if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                break at;
            }
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                return Ok(None);
            }
            data.extend_from_slice(&chunk[..n]);
            if data.len() > 1 << 20 {
                return Ok(None);
            }
        };
        let head = String::from_utf8_lossy(&data[..end]).into_owned();
        let mut lines = head.lines();
        let mut first = lines.next().unwrap_or("").split(' ');
        let (method, target) = (first.next().unwrap_or("").to_owned(), first.next().unwrap_or("").to_owned());
        let headers: BTreeMap<String, String> =
            lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned())).collect();
        let want: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
        let mut body = data[end + 4..].to_vec();
        if want > 100 << 20 {
            return Ok(None);
        }
        while body.len() < want {
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..n]);
        }
        Ok(Some(Request { method, target, headers, body }))
    }

    fn reply(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            body.len()
        )?;
        stream.write_all(body)?;
        stream.flush()
    }

    fn query(target: &str, key: &str) -> String {
        let q = target.split_once('?').map_or("", |(_, q)| q);
        for pair in q.split('&') {
            if let Some((k, v)) = pair.split_once('=')
                && k == key
            {
                return percent_decode(v);
            }
        }
        String::new()
    }

    fn percent_decode(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'%' if bytes.get(i + 1..i + 3).is_some() => {
                    let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                    if let Ok(b) = u8::from_str_radix(hex, 16) {
                        out.push(b);
                        i += 3;
                        continue;
                    }
                    out.push(b'%');
                    i += 1;
                }
                b'+' => {
                    out.push(b' ');
                    i += 1;
                }
                b => {
                    out.push(b);
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    fn handle(mut stream: TcpStream, drafts: &[Draft], seen: &Mutex<Seen>, gate: Option<&str>) -> std::io::Result<()> {
        let Some(request) = read_request(&mut stream)? else { return Ok(()) };
        let path = request.target.split(['?', '#']).next().unwrap_or("/").to_owned();
        let allowed = gate.is_none_or(|g| request.headers.get("x-review-key").map(String::as_str) == Some(g));
        match (request.method.as_str(), path.as_str()) {
            ("POST", "/_n3xu5/notes") | ("PUT", "/_n3xu5/uploads") if !allowed => {
                reply(&mut stream, "403 Forbidden", "application/json", b"{\"error\":\"forbidden\"}")
            }
            ("POST", "/_n3xu5/notes") => {
                let body = String::from_utf8_lossy(&request.body).into_owned();
                let mut seen = seen.lock().map_err(|_| std::io::Error::other("poisoned"))?;
                seen.notes.push((request.headers.get("x-review-key").cloned(), body));
                reply(&mut stream, "200 OK", "application/json", b"{\"ok\":true}")
            }
            ("PUT", "/_n3xu5/uploads") => {
                let (name, note) = (query(&request.target, "name"), query(&request.target, "note"));
                let mut seen = seen.lock().map_err(|_| std::io::Error::other("poisoned"))?;
                let key = format!("uploads/{}-{}", seen.uploads.len() + 1, name.replace(['/', '\\'], "_"));
                seen.uploads.push((
                    name,
                    note,
                    request.headers.get("x-review-key").cloned(),
                    request.headers.get("content-type").cloned(),
                    request.body,
                ));
                reply(&mut stream, "200 OK", "application/json", format!("{{\"key\":\"{key}\"}}").as_bytes())
            }
            ("GET", p) => {
                for draft in drafts {
                    let Some(rest) = p.strip_prefix(draft.prefix) else { continue };
                    let file = if rest.is_empty() { "index.html" } else { rest };
                    if let Some((kind, body)) = draft.files.get(file) {
                        return reply(&mut stream, "200 OK", kind, body);
                    }
                }
                reply(&mut stream, "404 Not Found", "text/plain", b"not found")
            }
            _ => reply(&mut stream, "405 Method Not Allowed", "text/plain", b"no"),
        }
    }

    /// One HTTP request to `url` (the server's own), answered with its status line and body: what a test
    /// does in place of a browser.
    pub fn call(url: &str, method: &str, target: &str, headers: &[(&str, &str)], body: &[u8]) -> (String, Vec<u8>) {
        let host = url.trim_start_matches("http://");
        let mut stream = TcpStream::connect(host).expect("connects");
        let mut head = format!("{method} {target} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
        for (k, v) in headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).expect("sends");
        stream.write_all(body).expect("sends");
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).expect("reads");
        let split = answer.windows(4).position(|w| w == b"\r\n\r\n").map_or(answer.len(), |i| i + 4);
        let status = String::from_utf8_lossy(&answer[..split]).lines().next().unwrap_or("").to_owned();
        (status, answer[split..].to_vec())
    }
}

#[path = "../../mcp/tests/common/validate.rs"]
mod validate;

fn draft_files(files: &[OutFile], prefix: &'static str) -> served::Draft {
    let files: BTreeMap<String, (String, Vec<u8>)> =
        files.iter().map(|f| (f.path.clone(), (served::content_type(&f.path).to_owned(), f.contents.clone().into_bytes()))).collect();
    served::Draft { prefix, files }
}

/// `extra` and the shared word's header.
fn keyed<'a>(extra: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    extra.iter().copied().chain([("X-Review-Key", "open sesame")]).collect()
}

fn notes_schema() -> serde_json::Value {
    let text =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/schema/review-notes.schema.json")).expect("the published schema");
    serde_json::from_str(&text).expect("the schema is JSON")
}

/// The draft of the fixture served over HTTP, and a snapshot validated against the schema.
///
/// Set `WEBCRAFT_BUILD_TARGETS=1` to run it (`cargo test -p webcraft-export --test draft -- --ignored --nocapture`).
/// By itself it checks what it serves and plays the layer's two requests with a plain client. Set
/// `WEBCRAFT_REVIEW_HOLD=1` as well and it keeps serving so a person can drive the draft in a browser: the page
/// it prints is the draft with addresses and a shared word (open sesame), `…/saved/` the same with no addresses,
/// whose Save my notes button gives a file. It stops when the file `WEBCRAFT_REVIEW_SAVED` names (default
/// `<target tmp dir>/review-saved-notes.json`) appears, or after `WEBCRAFT_REVIEW_MINUTES` (default 30), then validates
/// what it recorded, and the file, against the schema.
#[test]
#[ignore = "serves the draft over HTTP; set WEBCRAFT_BUILD_TARGETS=1 (and WEBCRAFT_REVIEW_HOLD=1 to drive it in a browser)"]
fn the_draft_is_served_and_what_the_layer_sends_matches_the_schema() {
    if !common::wanted() {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS is needed");
        return;
    }
    let hosted_files = review(&marked_site(), &hosted()).expect("exports");
    let mut saved_site = marked_site();
    saved_site.name = "Slice saved".into();
    let saved_files = review(&saved_site, &ReviewOptions::default()).expect("exports");
    let server = served::start(vec![draft_files(&saved_files, "/saved/"), draft_files(&hosted_files, "/")], Some("open sesame".into()));

    // What is served is the files, byte for byte.
    for (prefix, files) in [("/", &hosted_files), ("/saved/", &saved_files)] {
        for f in files {
            let (status, body) = served::call(&server.url, "GET", &format!("{prefix}{}", f.path), &[], &[]);
            assert_eq!(status, "HTTP/1.1 200 OK", "{prefix}{}", f.path);
            assert_eq!(body, f.contents.as_bytes(), "{prefix}{}", f.path);
        }
    }

    // What the layer sends, played with a plain client: a file, then the snapshot that names it.
    let key = keyed;
    let (status, _) = served::call(&server.url, "PUT", "/_n3xu5/uploads?name=a.png&note=For%3A%20x", &[("X-Review-Key", "wrong")], b"png");
    assert_eq!(status, "HTTP/1.1 403 Forbidden", "the shared word is asked for");
    let (status, answer) = served::call(
        &server.url,
        "PUT",
        "/_n3xu5/uploads?name=shop%20front.png&note=For%3A%20The%20shop%20front",
        &key(&[("Content-Type", "image/png")]),
        b"\x89PNG",
    );
    assert_eq!(status, "HTTP/1.1 200 OK");
    let uploaded: serde_json::Value = serde_json::from_slice(&answer).expect("JSON");
    let snapshot = serde_json::json!({
        "format": "webcraft-review-notes", "version": 1, "site": "slice", "page": "index", "sentAt": "2026-11-28T09:30:00.000Z",
        "name": "A reader", "general": "Nice.", "fills": {"headline": "Plain files you keep"}, "answers": {"closing-time": "Six.\nSeven on Sundays."},
        "notes": {"Comment on the header": "Bigger logo."},
        "uploads": [{"slot": "shop-front", "name": "shop front.png", "note": "For: The shop front", "key": uploaded["key"]}]
    });
    let (status, answer) =
        served::call(&server.url, "POST", "/_n3xu5/notes", &key(&[("Content-Type", "application/json")]), snapshot.to_string().as_bytes());
    assert_eq!((status.as_str(), answer.as_slice()), ("HTTP/1.1 200 OK", b"{\"ok\":true}".as_slice()));
    {
        let seen = server.seen.lock().expect("the record");
        assert_eq!(seen.uploads.len(), 1, "only the allowed upload was kept");
        assert_eq!((seen.uploads[0].0.as_str(), seen.uploads[0].1.as_str()), ("shop front.png", "For: The shop front"));
        assert_eq!(seen.uploads[0].3.as_deref(), Some("image/png"));
        assert_eq!(seen.uploads[0].4, b"\x89PNG");
    }

    let hold = std::env::var_os("WEBCRAFT_REVIEW_HOLD").is_some();
    let saved_path = std::env::var_os("WEBCRAFT_REVIEW_SAVED")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("review-saved-notes.json"));
    if hold {
        let minutes: u64 = std::env::var("WEBCRAFT_REVIEW_MINUTES").ok().and_then(|m| m.parse().ok()).unwrap_or(30);
        let _ = std::fs::remove_file(&saved_path);
        eprintln!("\nreview draft with addresses (shared word: open sesame): {}/", server.url);
        eprintln!("review draft with no addresses (Save my notes):        {}/saved/", server.url);
        eprintln!("holding for {minutes} minutes, or until this file appears: {}\n", saved_path.display());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(minutes * 60);
        while std::time::Instant::now() < until && !saved_path.exists() {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        if saved_path.exists() {
            // The browser may still be writing it.
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }

    // Everything recorded, and the saved file if there is one, matches the schema.
    let schema = notes_schema();
    validate::validate(&schema, &snapshot).expect("the snapshot the test sent matches the schema");
    let seen = server.seen.lock().expect("the record");
    let mut checked = 0;
    for (key, body) in &seen.notes {
        assert_eq!(key.as_deref(), Some("open sesame"));
        let value: serde_json::Value = serde_json::from_str(body).expect("a snapshot is JSON");
        validate::validate(&schema, &value).unwrap_or_else(|why| panic!("a recorded snapshot breaks the schema: {why}\n{body}"));
        checked += 1;
    }
    eprintln!("{checked} snapshot(s) recorded and valid; {} upload(s) recorded", seen.uploads.len());
    if hold {
        assert!(checked >= 2, "send from the hosted draft: the test's own snapshot and yours");
        let text = std::fs::read_to_string(&saved_path).unwrap_or_else(|e| panic!("no saved file at {}: {e}", saved_path.display()));
        let value: serde_json::Value = serde_json::from_str(&text).expect("the saved file is JSON");
        validate::validate(&schema, &value).unwrap_or_else(|why| panic!("the saved file breaks the schema: {why}"));
        eprintln!("the saved file is valid: {}", saved_path.display());
    }
}
