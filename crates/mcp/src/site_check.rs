//! The schema of what `webcraft-cli check <url> --json` prints (`docs/design.md` §16.3, WC-22a): a live site's health. The report
//! itself is built by `webcraft-check`; the schema is written here with the others so there is one place that publishes them.

use serde_json::{Value, json};

use crate::parts::{DIALECT, array, boolean, constant, def, defs, integer, obj, one_of_strings, without_empty_descriptions};

/// The JSON Schema of a live-site check's report.
pub fn site_check_schema() -> Value {
    let uri = |desc: &str| json!({"type": "string", "format": "uri", "description": desc});
    let mut schema = obj(
        json!({
            "format": constant("webcraft-site-check"),
            "version": {"const": 1, "description": "The format version; this release writes 1."},
            "url": uri("The address that was checked, as WebCraft read it."),
            "origin": uri("The origin whose pages were checked: scheme, host and port."),
            "source": one_of_strings(&["sitemap", "links"], "Where the pages came from: the site's sitemap.xml, or its own links followed from the address."),
            "robots": one_of_strings(
                &["followed", "missing", "unreachable"],
                "followed: robots.txt was read and obeyed. missing: the site has none, so every page may be fetched. unreachable: it could not be had (a server error or no answer), so nothing was fetched."
            ),
            "certificate": def("certificate"),
            "pages": array(def("page"), "The pages checked, in the order they were read. At most 500."),
            "summary": def("summary"),
        }),
        &["format", "version", "url", "origin", "source", "robots", "certificate", "pages", "summary"],
        "The result of `webcraft-cli check <url> --json`: how a live site answers, page by page.",
    );
    schema["$schema"] = json!(DIALECT);
    schema["title"] = json!("WebCraft live-site check");
    schema["$defs"] = defs(vec![
        (
            "certificate",
            obj(
                json!({
                    "status": one_of_strings(
                        &["not-available", "not-https"],
                        "not-https: the address is http, so there is no certificate. not-available: the address is https and its certificate was accepted by the operating system's check, but the HTTP library does not hand the certificate back, so its expiry is not known."
                    ),
                    "note": {"type": "string", "description": "The same, in a sentence."},
                }),
                &["status", "note"],
                "What is known of the origin's certificate. Its expiry is not read yet; this says so instead of guessing.",
            ),
        ),
        (
            "broken",
            obj(
                json!({
                    "url": uri("The address, resolved against its page."),
                    "status": {"type": ["integer", "null"], "minimum": 0, "description": "The status code, or null when nothing answered."},
                    "problem": {"type": "string", "description": "What is wrong, in words: a status code, `timed out`, `too many redirects`."},
                }),
                &["url", "status", "problem"],
                "A link or image that is not whole.",
            ),
        ),
        (
            "page",
            obj(
                json!({
                    "url": uri("The page's address."),
                    "status": {"type": ["integer", "null"], "minimum": 0, "description": "The final status code, or null when nothing answered or robots.txt refused the page."},
                    "error": {"type": ["string", "null"], "description": "Why nothing answered, in words; null otherwise."},
                    "refused_by_robots": boolean("robots.txt refuses this page, so it was not fetched."),
                    "redirected_to": {"type": ["string", "null"], "description": "Where the page's redirects ended; null when it did not redirect."},
                    "redirects": integer("How many redirects were followed (at most 5)."),
                    "ttfb_ms": integer("Milliseconds to the first byte of the answer, redirects included."),
                    "total_ms": integer("Milliseconds to the whole page, redirects included."),
                    "bytes": integer("Bytes of the page read (at most 5 MiB)."),
                    "truncated": boolean("The page is longer than the limit read."),
                    "has_main": {"type": ["boolean", "null"], "description": "Whether an HTML page has a main landmark; null for anything else."},
                    "has_title": {"type": ["boolean", "null"], "description": "Whether an HTML page has a title with words in it; null for anything else."},
                    "broken_links": array(def("broken"), "Links on the same origin (and others with --external) that do not answer or answer 400 or more."),
                    "broken_images": array(def("broken"), "Images, checked the same way."),
                }),
                &[
                    "url",
                    "status",
                    "error",
                    "refused_by_robots",
                    "redirected_to",
                    "redirects",
                    "ttfb_ms",
                    "total_ms",
                    "bytes",
                    "truncated",
                    "has_main",
                    "has_title",
                    "broken_links",
                    "broken_images",
                ],
                "One page of the site.",
            ),
        ),
        (
            "summary",
            obj(
                json!({
                    "pages": integer("Pages checked."),
                    "pages_with_problems": integer("Pages with a status of 400 or more, no answer, a refusal, no main landmark, no title, or a broken link or image."),
                    "broken_links": integer("Broken links over all pages."),
                    "broken_images": integer("Broken images over all pages."),
                    "link_checks": integer("Requests made to check links and images, each address once."),
                    "other_origin_not_checked": integer("Links and images on other origins, left unchecked (--external checks them)."),
                    "refused_by_robots_not_checked": integer("Links and images robots.txt refuses, left unchecked."),
                    "over_limit_not_checked": integer("Links and images left unchecked because a run makes at most 2000 link checks."),
                    "page_limit_reached": boolean("More pages were found than the 500 a run reads."),
                }),
                &[
                    "pages",
                    "pages_with_problems",
                    "broken_links",
                    "broken_images",
                    "link_checks",
                    "other_origin_not_checked",
                    "refused_by_robots_not_checked",
                    "over_limit_not_checked",
                    "page_limit_reached",
                ],
                "Totals over the pages.",
            ),
        ),
    ]);
    without_empty_descriptions(schema)
}
