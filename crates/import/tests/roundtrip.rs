//! The bar of WC-08c: a site WebCraft exports reads back as the same site, with nothing left out of the
//! report. A property test makes the sites.
//!
//! What the generator leaves out, and why (each is something export writes that can't be read back as
//! the same site; `docs/gaps.md` WC-08c has the write-up):
//!
//! - A stack's `main: Stretch` and `cross: SpaceBetween`: they write what `Start` and `Stretch` write.
//! - Fractional font sizes: export rounds the `rem` value to four places.
//! - A page with no title (export writes the site's name), an empty or whitespace-edged text, and text
//!   with runs of spaces (HTML collapses them).
//! - Pages not in `index`-then-name order: export writes files, and a file has no place in a list.
//! - Two breakpoints at one width, and breakpoints nothing changes at: they write no rules.
//! - Tokens nothing uses: export writes only the colours in use.
//! - A `Href::Url` that is `<page>.html` of a page the site has: it reads back as `Href::Page`.
//! - An `Alt::Text("")`: it writes `alt=""`, which is `Alt::Decorative`.
//!
//! What it builds is only what `content_ok` allows (WC-10a): a `header` or `footer` is never inside
//! another, and `main` is only a child of the body. Sites that break the rules aren't exported at all.

mod common;

use common::same::{TypeCount, normalised};
use common::sites::site;
use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use webcraft_export::export;
use webcraft_import::import;
use webcraft_model::{Element, Site};

fn files(site: &Site) -> (Vec<(String, String)>, String) {
    let out = export(site).expect("a generated site exports");
    let mut pages = Vec::new();
    let mut css = String::new();
    for f in out {
        if f.path == webcraft_export::STYLESHEET {
            css = f.contents;
        } else {
            pages.push((f.path, f.contents));
        }
    }
    (pages, css)
}

/// Runs the property on a thread with room for the strategy's nesting (debug builds use a lot of stack
/// to build one site).
fn on_big_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(256 << 20).spawn(f).expect("spawns").join().expect("the property holds");
}

fn count(site: &Site) -> usize {
    let mut n = 0;
    for p in &site.pages {
        let mut stack: Vec<&Element> = p.body.iter().collect();
        while let Some(e) = stack.pop() {
            n += 1;
            stack.extend(e.children.iter());
        }
    }
    n
}

#[test]
fn an_exported_site_reads_back_as_the_same_site() {
    on_big_stack(|| {
        let mut runner = TestRunner::new(ProptestConfig::default());
        let (elements, overrides, tokens) = (std::cell::Cell::new(0usize), std::cell::Cell::new(0usize), std::cell::Cell::new(0usize));
        let counted = std::cell::RefCell::new(TypeCount::default());
        let result = runner.run(&site(), |site| {
            counted.borrow_mut().add(&site);
            elements.set(elements.get() + count(&site));
            tokens.set(tokens.get() + site.tokens.len());
            for p in &site.pages {
                let mut stack: Vec<&Element> = p.body.iter().collect();
                while let Some(e) = stack.pop() {
                    overrides.set(overrides.get() + e.at.len());
                    stack.extend(e.children.iter());
                }
            }
            let (pages, css) = files(&site);
            let (back, report) = import(&pages, &css);
            prop_assert_eq!(&report.items, &Vec::new());
            prop_assert_eq!(&back.name, &site.pages[0].title);
            prop_assert_eq!(normalised(&back), normalised(&site));
            Ok(())
        });
        if let Err(e) = result {
            panic!("{e}");
        }
        eprintln!("{} cases: {} elements, {} overrides, {} tokens", runner.config().cases, elements.get(), overrides.get(), tokens.get());
        counted.borrow().assert_enough();
        let (elements, overrides, tokens) = (elements.get(), overrides.get(), tokens.get());
        assert!(elements > 2000 && overrides > 100 && tokens > 100, "the generator makes too little");
    });
}
