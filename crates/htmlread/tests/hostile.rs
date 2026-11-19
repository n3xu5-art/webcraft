//! Hostile input: caps, deep nesting on a small stack, and arbitrary strings.

use proptest::prelude::*;
use webcraft_htmlread::{Element, Limits, Node, Tree, is_void, parse};

/// The deepest element in the tree, counted without recursion.
fn depth(tree: &Tree) -> usize {
    let mut deepest = 0;
    let mut work: Vec<(&Node, usize)> = tree.children.iter().map(|n| (n, 1)).collect();
    while let Some((node, d)) = work.pop() {
        if let Node::Element(e) = node {
            deepest = deepest.max(d);
            work.extend(e.children.iter().map(|c| (c, d + 1)));
        }
    }
    deepest
}

fn count(tree: &Tree) -> usize {
    let mut n = 0;
    let mut work: Vec<&Node> = tree.children.iter().collect();
    while let Some(node) = work.pop() {
        n += 1;
        if let Node::Element(e) = node {
            work.extend(e.children.iter());
        }
    }
    n
}

/// Runs `f` on a thread with a stack far too small for recursion over 100 000 levels.
fn on_small_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(256 * 1024).spawn(f).expect("a thread").join().expect("no overflow, no panic");
}

#[test]
fn a_hundred_thousand_nested_divs_stop_at_the_depth_cap() {
    on_small_stack(|| {
        let html = "<div>".repeat(100_000);
        let tree = parse(&html, Limits::default());
        assert!(tree.truncated);
        assert_eq!(depth(&tree), Limits::DEFAULT.depth);
        assert_eq!(tree.elements().count(), Limits::DEFAULT.depth);
    });
}

#[test]
fn a_tree_a_hundred_thousand_deep_is_built_walked_and_dropped_without_recursion() {
    on_small_stack(|| {
        let html = format!("{}x{}", "<div>".repeat(100_000), "</div>".repeat(100_000));
        let limits = Limits { depth: 200_000, nodes: 1_000_000 };
        let tree = parse(&html, limits);
        assert!(!tree.truncated);
        assert_eq!(depth(&tree), 100_000);
        assert_eq!(tree.elements().count(), 100_000);
        drop(tree);
        // The same for a deep element dropped on its own, and a deep one made by hand.
        let mut e = Element { name: "div".into(), attrs: Vec::new(), children: Vec::new() };
        for _ in 0..100_000 {
            e = Element { name: "div".into(), attrs: Vec::new(), children: vec![Node::Element(e)] };
        }
        drop(e);
    });
}

#[test]
fn the_depth_cap_stops_the_parse_and_keeps_what_came_before() {
    let tree = parse("<a><b><c><d>x</d></c></b></a>", Limits { depth: 2, nodes: 100 });
    assert!(tree.truncated);
    assert_eq!(depth(&tree), 2);
    let names: Vec<&str> = tree.elements().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    // Exactly at the cap is fine.
    let fits = parse("<a><b>x</b></a>", Limits { depth: 2, nodes: 100 });
    assert!(!fits.truncated);
    // A void element would be a level deeper than the cap allows.
    assert!(parse("<a><br></a>", Limits { depth: 1, nodes: 100 }).truncated);
}

#[test]
fn the_node_cap_stops_the_parse_and_keeps_what_came_before() {
    let tree = parse(&"<p>a</p>".repeat(100), Limits { depth: 10, nodes: 10 });
    assert!(tree.truncated);
    assert_eq!(count(&tree), 10);
    let fits = parse("<p>a</p><p>b</p>", Limits { depth: 10, nodes: 4 });
    assert!(!fits.truncated);
    assert_eq!(count(&fits), 4);
    assert!(parse("<p>a</p><p>b</p>", Limits { depth: 10, nodes: 3 }).truncated);
    assert!(parse("<style>a{}</style>", Limits { depth: 10, nodes: 1 }).truncated);
    assert!(parse("x<br>", Limits { depth: 10, nodes: 1 }).truncated);
    assert!(parse("<p>a", Limits { depth: 10, nodes: 0 }).truncated);
    assert!(parse("<p>a", Limits { depth: 0, nodes: 10 }).truncated);
}

#[test]
fn defaults_are_the_documented_ones() {
    assert_eq!(Limits::default(), Limits { depth: 256, nodes: 1_000_000 });
}

#[test]
fn a_million_flat_nodes_and_many_stray_end_tags_are_not_slow() {
    // Not a timing assertion: these finish quickly because the work per token is bounded, and the
    // test would hang if it were quadratic in the input.
    let flat = parse(&"<b>x".repeat(300_000), Limits::default());
    assert_eq!(depth(&flat), Limits::DEFAULT.depth);
    let deep_then_stray = format!("{}{}", "<i>".repeat(200), "</p>".repeat(300_000));
    assert!(!parse(&deep_then_stray, Limits::default()).truncated);
    let ps = parse(&"<p>a".repeat(300_000), Limits::default());
    assert_eq!(ps.children.iter().filter(|n| matches!(n, Node::Element(_))).count(), 300_000);
}

fn invariants(tree: &Tree, limits: Limits) -> Result<(), TestCaseError> {
    prop_assert!(depth(tree) <= limits.depth);
    prop_assert!(count(tree) <= limits.nodes);
    let sound = tree.elements().all(|e| {
        !e.name.is_empty()
            && e.name == e.name.to_ascii_lowercase()
            && (!is_void(&e.name) || e.children.is_empty())
            && e.attrs.iter().all(|(n, _)| *n == n.to_ascii_lowercase())
    });
    prop_assert!(sound, "an element broke the rules");
    Ok(())
}

/// Pieces that make tag soup far more often than random characters do.
fn soup() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        Just("<p>"),
        Just("</p>"),
        Just("<div>"),
        Just("</div>"),
        Just("<li>"),
        Just("<ul>"),
        Just("</ul>"),
        Just("<dt>"),
        Just("<dd>"),
        Just("<table>"),
        Just("</table>"),
        Just("<tr>"),
        Just("<td>"),
        Just("</td>"),
        Just("<th>"),
        Just("<tbody>"),
        Just("<h1>"),
        Just("<h3>"),
        Just("<head>"),
        Just("</head>"),
        Just("<body>"),
        Just("<html>"),
        Just("<title>"),
        Just("</title>"),
        Just("<style>"),
        Just("</style>"),
        Just("<script>"),
        Just("</script>"),
        Just("<br>"),
        Just("<img src=a alt=\"b\">"),
        Just("<option>"),
        Just("<select>"),
        Just("<pre>"),
        Just("</pre>"),
        Just("<textarea>"),
        Just("</textarea>"),
        Just("<!--"),
        Just("-->"),
        Just("<"),
        Just(">"),
        Just("</"),
        Just("/>"),
        Just("&amp;"),
        Just("&#x1F600;"),
        Just("&bogus;"),
        Just("<a href='"),
        Just("' class=\""),
        Just("\""),
        Just(" "),
        Just("\n"),
        Just("text"),
        Just("\u{a0}"),
        Just("é"),
        Just("<b>"),
        Just("</b>"),
        Just("<SPAN>"),
    ];
    proptest::collection::vec(piece, 0..60).prop_map(|v| v.concat())
}

proptest! {
    #[test]
    fn arbitrary_strings_never_panic_and_keep_the_invariants(s in any::<String>()) {
        let limits = Limits::default();
        invariants(&parse(&s, limits), limits)?;
    }

    #[test]
    fn tag_soup_never_panics_and_keeps_the_invariants(s in soup(), depth in 0usize..8, nodes in 0usize..40) {
        let limits = Limits { depth, nodes };
        invariants(&parse(&s, limits), limits)?;
        let defaults = Limits::default();
        invariants(&parse(&s, defaults), defaults)?;
    }
}
