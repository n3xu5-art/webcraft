//! Carousels as export writes them (issue #206, `docs/design.md` §36.3), in every target, after the WAI-ARIA carousel pattern in its
//! simplest form: nothing moves by itself, so there is no rotation control.
//!
//! ```html
//! <section aria-roledescription="carousel" aria-label="Projects" data-carousel>
//!   <div role="group" tabindex="0" aria-label="Projects, slides" aria-live="polite" data-slides>
//!     <div role="group" aria-roledescription="slide" aria-label="1 of 3" data-slide>…</div>
//!     …
//!   </div>
//! </section>
//! ```
//!
//! The strip of slides scrolls sideways with the browser's own scroll snapping, one slide to a view, and can take focus, so arrow
//! keys scroll it with scripts off (WCAG 2.1.1). [`CAROUSEL_SCRIPT`] adds "Previous slide" and "Next slide" buttons; with scripts
//! off, or under the onion profile, every slide is still reached by scrolling and by Tab.

use webcraft_model::Site;

use crate::ir::{ElementIr, Node};

/// The file the carousel script is written to, beside the stylesheet; every page's `<head>` links it when any page of the site
/// holds a carousel.
pub const CAROUSEL_JS: &str = "carousel.js";

/// What the slides' strip is called after the carousel's label.
pub const SLIDES_AFTER: &str = ", slides";
/// The buttons' words.
pub const PREVIOUS: &str = "Previous slide";
pub const NEXT: &str = "Next slide";

/// The rules a site that holds a carousel needs, written once after the page rules and before the classes. `:where` keeps them
/// weaker than any class, so a designer's own rules win. Smooth scrolling only for readers who haven't asked for less motion.
pub const CAROUSEL_RULES: &str = "
:where([data-slides]) {
  display: flex;
  overflow-x: auto;
  scroll-snap-type: x mandatory;
  overscroll-behavior-x: contain;
}

:where([data-slide]) {
  flex: 0 0 100%;
  min-width: 0;
  scroll-snap-align: start;
}

:where([data-carousel-buttons]) {
  display: flex;
  gap: 0.5rem;
}

:where([data-carousel-step]) {
  min-block-size: 24px;
  min-inline-size: 24px;
}

@media (prefers-reduced-motion: no-preference) {
  :where([data-slides]) {
    scroll-behavior: smooth;
  }
}
";

/// The carousel script: fixed text. Each carousel, as it appears (one observer, so it works for carousels a framework draws after
/// the page loads), gets "Previous slide" and "Next slide" buttons before its strip; the strip is written `aria-live="polite"`, so
/// the slide a button brings into view is read. A button moves one slide, the strip's own width, either way round in a right-to-left
/// page. At either end its button says it is unavailable (`aria-disabled`) rather than being disabled, so focus stays on it. It
/// holds none of the designer's words.
pub const CAROUSEL_SCRIPT: &str = "(function () {
  function index(strip) {
    var width = strip.clientWidth || 1;
    return Math.round(Math.abs(strip.scrollLeft) / width);
  }
  function count(strip) {
    var n = 0;
    for (var c = strip.firstElementChild; c; c = c.nextElementSibling) {
      if (c.hasAttribute(\"data-slide\")) { n++; }
    }
    return n;
  }
  function update(carousel) {
    var strip = carousel.querySelector(\"[data-slides]\");
    var bar = carousel.querySelector(\"[data-carousel-buttons]\");
    if (!strip || !bar) { return; }
    var at = index(strip), last = count(strip) - 1;
    bar.children[0].setAttribute(\"aria-disabled\", at <= 0 ? \"true\" : \"false\");
    bar.children[1].setAttribute(\"aria-disabled\", at >= last ? \"true\" : \"false\");
  }
  function button(words, step) {
    var b = document.createElement(\"button\");
    b.type = \"button\";
    b.textContent = words;
    b.setAttribute(\"data-carousel-step\", String(step));
    return b;
  }
  function setUp() {
    var all = document.querySelectorAll(\"[data-carousel]\");
    for (var i = 0; i < all.length; i++) {
      var carousel = all[i];
      if (carousel.querySelector(\"[data-carousel-buttons]\")) { continue; }
      var strip = carousel.querySelector(\"[data-slides]\");
      if (!strip) { continue; }
      var bar = document.createElement(\"div\");
      bar.setAttribute(\"data-carousel-buttons\", \"\");
      bar.appendChild(button(\"Previous slide\", -1));
      bar.appendChild(button(\"Next slide\", 1));
      carousel.insertBefore(bar, strip);
      strip.addEventListener(\"scroll\", (function (c) { return function () { update(c); }; })(carousel), { passive: true });
      update(carousel);
    }
  }
  setUp();
  if (typeof MutationObserver === \"function\") {
    new MutationObserver(setUp).observe(document.documentElement, { childList: true, subtree: true });
  }
  document.addEventListener(\"click\", function (event) {
    var target = event.target;
    var b = target && target.closest ? target.closest(\"[data-carousel-step]\") : null;
    var carousel = b && b.closest ? b.closest(\"[data-carousel]\") : null;
    var strip = carousel ? carousel.querySelector(\"[data-slides]\") : null;
    if (!strip || b.getAttribute(\"aria-disabled\") === \"true\") { return; }
    var step = b.getAttribute(\"data-carousel-step\") === \"-1\" ? -1 : 1;
    var rtl = getComputedStyle(strip).direction === \"rtl\" ? -1 : 1;
    strip.scrollBy({ left: step * rtl * strip.clientWidth });
  });
})();
";

/// Whether the site writes [`CAROUSEL_JS`]: when it holds a carousel and may run script (not under the onion profile).
pub fn has_script(site: &Site) -> bool {
    webcraft_model::has_carousel(site) && site.profile != webcraft_model::Profile::Onion
}

/// The script text, or nothing for a site that doesn't write it.
pub(crate) fn script(site: &Site) -> String {
    if has_script(site) { CAROUSEL_SCRIPT.to_owned() } else { String::new() }
}

/// The carousel's own attributes, after its class: its role description, its label and the hook the rules and script use.
pub(crate) fn attrs(label: &str) -> Vec<(String, String)> {
    vec![
        ("aria-roledescription".to_owned(), "carousel".to_owned()),
        ("aria-label".to_owned(), label.trim().to_owned()),
        ("data-carousel".to_owned(), String::new()),
    ]
}

/// What a carousel holds: its slides, each in a group named by its place, inside the strip that scrolls.
#[inline(never)]
pub(crate) fn children(slides: Vec<Node>, label: &str, path: &[usize]) -> Vec<Node> {
    let pair = |n: &str, v: String| (n.to_owned(), v);
    let total = slides.len();
    let wrapped = slides
        .into_iter()
        .enumerate()
        .map(|(i, slide)| {
            let attrs = vec![
                pair("role", "group".to_owned()),
                pair("aria-roledescription", "slide".to_owned()),
                pair("aria-label", format!("{} of {total}", i.saturating_add(1))),
                pair("data-slide", String::new()),
            ];
            Node::Element(ElementIr { tag: "div", attrs, children: vec![slide], path: path.to_vec(), void: false, data: None, inline: false })
        })
        .collect();
    let strip = vec![
        pair("role", "group".to_owned()),
        pair("tabindex", "0".to_owned()),
        pair("aria-label", format!("{}{SLIDES_AFTER}", label.trim())),
        // Nothing moves by itself, so the slides are a polite live region (APG carousel): the slide a button brings in is read.
        pair("aria-live", "polite".to_owned()),
        pair("data-slides", String::new()),
    ];
    vec![Node::Element(ElementIr { tag: "div", attrs: strip, children: wrapped, path: path.to_vec(), void: false, data: None, inline: false })]
}
