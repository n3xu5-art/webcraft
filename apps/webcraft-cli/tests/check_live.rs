//! `webcraft-cli check <URL>`: a live site's health from the command line, as lines and as JSON, against a server on this machine.

mod common;

use std::io::{Read, Write};
use std::net::TcpListener;

use common::run;
use serde_json::Value;

/// A server that answers every request with one page (no `main`, no title) and a 404 for `/robots.txt` and `/sitemap.xml`.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://127.0.0.1:{}", listener.local_addr().expect("addr").port());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).into_owned();
                let path = head.split(' ').nth(1).unwrap_or("/").to_owned();
                let (status, body) = match path.as_str() {
                    "/" => ("200 OK", "<!doctype html><p>Hello <img src=\"/gone.png\" alt=\"\">"),
                    _ => ("404 Not Found", "no"),
                };
                let text =
                    format!("HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(text.as_bytes());
            });
        }
    });
    base
}

#[test]
fn a_live_site_is_listed_as_lines() {
    let base = serve();
    let out = run(&["check".as_ref(), format!("{base}/").as_ref()]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("200  ") && text.contains("no main landmark") && text.contains("no title") && text.contains("broken image: "), "{text}");
}

#[test]
fn strict_exits_one_and_json_is_the_published_report() {
    let base = serve();
    let out = run(&["check".as_ref(), format!("{base}/").as_ref(), "--json".as_ref(), "--strict".as_ref()]);
    assert_eq!(out.status.code(), Some(1));
    let json: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(json["format"], "webcraft-site-check");
    assert_eq!(json["pages"][0]["status"], 200);
    assert_eq!(json["pages"][0]["has_main"], false);
    assert_eq!(json["summary"]["broken_images"], 1);
}

#[test]
fn external_is_for_live_sites_and_a_bad_address_is_a_sentence() {
    let out = run(&["check".as_ref(), "site.webcraft".as_ref(), "--external".as_ref()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--external"));
    let out = run(&["check".as_ref(), "https://user:pw@example.test/".as_ref()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("user name"));
}
